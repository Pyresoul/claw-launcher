//! Light of the Claw's sticks and buttons in the colour of the game. The controller's vendor HID interface takes
//! reports of 64 bytes; layout and addresses as in the Linux driver hid-msi (2026), read back on the Claw 2026-12-07.
//! Only the controller's working memory is written, never its flash: after a restart MSI's own setting is back.
use std::sync::Mutex;
use std::time::Duration;

/// Lighting block (first frame) in the active profile, for controller firmware 1.66, 2.17 and newer.
const ADDR: u16 = 0x024A;
const FRAME: u8 = 0x24;
/// Frame count, state, speed, brightness, then 9 zones of RGB.
type Data = [u8; 31];

static LOCK: Mutex<()> = Mutex::new(());

pub fn firmware_ok(version: u16) -> bool {
    match version >> 8 {
        1 => version & 0xFF >= 0x66,
        2 => version & 0xFF >= 0x17,
        major => major >= 3,
    }
}

fn report(command: u8, data: Option<&Data>) -> [u8; 64] {
    let mut r = [0u8; 64];
    r[0] = 0x0F;
    r[3] = 0x3C;
    r[4] = command;
    r[5] = 1; // profile
    r[6..8].copy_from_slice(&ADDR.to_be_bytes());
    r[8] = FRAME;
    if let Some(d) = data {
        r[10..41].copy_from_slice(d);
    }
    r
}

/// Lighting data from a read answer; None for any other report. State 0x09 marks a lighting block.
fn parse(r: &[u8]) -> Option<Data> {
    let a = ADDR.to_be_bytes();
    (r.len() >= 41 && r[0] == 0x10 && r[3..9] == [0x3C, 5, 1, a[0], a[1], FRAME] && r[11] == 9 && (1..=8).contains(&r[10])).then(|| r[10..41].try_into().expect("31 bytes"))
}

/// One colour on all zones.
fn solid(rgb: [u8; 3]) -> Data {
    let mut d = [0u8; 31];
    d[..4].copy_from_slice(&[1, 9, 3, 100]);
    for zone in d[4..].chunks_mut(3) {
        zone.copy_from_slice(&rgb);
    }
    d
}

/// Path of the controller's vendor interface.
fn path() -> Option<String> {
    use windows::Win32::Devices::DeviceAndDriverInstallation::{CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CR_SUCCESS};
    let hid = windows::core::GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);
    let mut len = 0u32;
    if unsafe { CM_Get_Device_Interface_List_SizeW(&mut len, &hid, None, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) } != CR_SUCCESS {
        return None;
    }
    let mut buf = vec![0u16; len as usize];
    if unsafe { CM_Get_Device_Interface_ListW(&hid, None, &mut buf, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) } != CR_SUCCESS {
        return None;
    }
    String::from_utf16_lossy(&buf).split('\0').find(|p| p.to_lowercase().contains("vid_0db0&pid_1901&mi_01")).map(String::from)
}

fn open() -> Result<std::fs::File, String> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Devices::HumanInterfaceDevice::{HIDD_ATTRIBUTES, HidD_GetAttributes};
    if !crate::device::supported() {
        return Err(crate::device::ERROR.into());
    }
    let path = path().ok_or("Controller-Licht nicht gefunden")?;
    let f = std::fs::OpenOptions::new().read(true).write(true).open(path).map_err(|e| format!("Controller-Licht: {e}"))?;
    let mut a = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
    let ok = unsafe { HidD_GetAttributes(windows::Win32::Foundation::HANDLE(f.as_raw_handle()), &mut a) } != 0;
    if !ok || !firmware_ok(a.VersionNumber) {
        return Err(format!("Controller-Licht: Firmware {:x} wird nicht unterstützt", a.VersionNumber));
    }
    Ok(f)
}

/// Current lighting; also the proof that the address really holds lighting data before anything is written.
// shortcut: without an answer the reader thread stays blocked until the controller sends any report; harmless.
fn read(f: &std::fs::File) -> Result<Data, String> {
    use std::io::{Read, Write};
    let mut r = f.try_clone().map_err(|e| e.to_string())?;
    let (tx, rx) = std::sync::mpsc::channel();
    let mut w = f;
    w.write_all(&report(0x04, None)).map_err(|e| format!("Controller-Licht: {e}"))?;
    std::thread::spawn(move || {
        let mut b = [0u8; 64];
        for _ in 0..5 {
            match r.read(&mut b) {
                Ok(n) => {
                    if let Some(d) = parse(&b[..n]) {
                        let _ = tx.send(d);
                        return;
                    }
                }
                Err(_) => return,
            }
        }
    });
    rx.recv_timeout(Duration::from_millis(600)).map_err(|_| "Controller-Licht antwortet nicht".into())
}

fn write(f: &std::fs::File, d: &Data) -> Result<(), String> {
    use std::io::Write;
    let mut w = f;
    w.write_all(&report(0x21, Some(d))).map_err(|e| format!("Controller-Licht: {e}"))
}

/// The user's own lighting, saved before the first change.
fn original() -> std::path::PathBuf {
    crate::store::data_dir().join("light-original.json")
}

pub fn set(rgb: [u8; 3]) -> Result<(), String> {
    let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let f = open()?;
    let now = read(&f)?;
    if !original().exists() {
        std::fs::write(original(), serde_json::to_vec(&now.to_vec()).map_err(|e| e.to_string())?).map_err(|e| format!("Nicht gespeichert: {e}"))?;
    }
    write(&f, &solid(rgb))
}

/// Puts the user's own lighting back.
pub fn restore() -> Result<(), String> {
    let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let saved = std::fs::read(original()).ok().and_then(|b| serde_json::from_slice::<Vec<u8>>(&b).ok()).and_then(|v| Data::try_from(v).ok());
    let Some(d) = saved else { return Ok(()) };
    let f = open()?;
    read(&f)?;
    write(&f, &d)?;
    let _ = std::fs::remove_file(original());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_match_the_driver() {
        let r = report(0x21, Some(&solid([255, 10, 0])));
        assert_eq!(&r[..17], &[0x0F, 0, 0, 0x3C, 0x21, 1, 0x02, 0x4A, 0x24, 0, 1, 9, 3, 100, 255, 10, 0]);
        assert_eq!(&r[38..42], &[255, 10, 0, 0], "9 zones, then nothing");
        assert_eq!(&report(0x04, None)[4..10], &[4, 1, 0x02, 0x4A, 0x24, 0]);
    }

    #[test]
    fn only_lighting_answers_count() {
        // Read on the Claw (lights off).
        let mut a = [0u8; 64];
        a[..13].copy_from_slice(&[0x10, 0, 0, 0x3C, 5, 1, 0x02, 0x4A, 0x24, 0, 1, 9, 1]);
        assert_eq!(parse(&a).unwrap()[..4], [1, 9, 1, 0]);
        a[11] = 0;
        assert_eq!(parse(&a), None);
        assert_eq!(parse(&[0x10; 5]), None);
    }

    #[test]
    fn firmware_versions() {
        assert!(firmware_ok(0x0230) && firmware_ok(0x0166) && firmware_ok(0x0300));
        assert!(!firmware_ok(0x0216) && !firmware_ok(0x0165) && !firmware_ok(0));
    }
}
