//! System controls for the quick menu: brightness (WMI, works without admin rights, probed on the Claw
//! 2026-12-06), volume (Core Audio), battery, refresh rate of the current display mode.
use serde::Serialize;
use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::{ChangeDisplaySettingsExW, EnumDisplaySettingsW, CDS_TYPE, DEVMODEW, DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE};
use wmi::{Variant, WMIConnection};

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
    /// Remaining minutes on battery, when Windows knows them.
    pub minutes: Option<u32>,
}

/// True on the power supply (and on devices without a battery).
pub fn on_ac() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.is_err() || s.ACLineStatus != 0
}

pub fn battery() -> Option<Battery> {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    battery_from(s.ACLineStatus, s.BatteryFlag, s.BatteryLifePercent, s.BatteryLifeTime)
}

/// SYSTEM_POWER_STATUS fields: 255 / u32::MAX mean unknown, flag 128 = no battery.
pub fn battery_from(ac: u8, flag: u8, percent: u8, seconds: u32) -> Option<Battery> {
    if flag & 128 != 0 || percent > 100 {
        return None;
    }
    let charging = ac == 1;
    let minutes = (!charging && seconds != u32::MAX).then_some(seconds / 60);
    Some(Battery { percent, charging, minutes })
}

pub fn brightness() -> Result<u8, String> {
    let con = WMIConnection::with_namespace_path("ROOT\\WMI").map_err(|e| e.to_string())?;
    let rows: Vec<std::collections::HashMap<String, Variant>> =
        con.raw_query("SELECT CurrentBrightness FROM WmiMonitorBrightness").map_err(|e| e.to_string())?;
    match rows.into_iter().next().and_then(|mut r| r.remove("CurrentBrightness")) {
        Some(Variant::UI1(v)) => Ok(v),
        other => Err(format!("Helligkeit unbekannt: {other:?}")),
    }
}

pub fn set_brightness(value: u8) -> Result<(), String> {
    let e = |e: wmi::WMIError| format!("Helligkeit: {e}");
    let con = WMIConnection::with_namespace_path("ROOT\\WMI").map_err(e)?;
    let rows: Vec<std::collections::HashMap<String, Variant>> = con.raw_query("SELECT InstanceName FROM WmiMonitorBrightnessMethods").map_err(e)?;
    let Some(Variant::String(instance)) = rows.into_iter().next().and_then(|mut r| r.remove("InstanceName")) else {
        return Err("Display ohne Helligkeitsregelung".into());
    };
    let path = format!("WmiMonitorBrightnessMethods.InstanceName=\"{}\"", instance.replace('\\', "\\\\"));
    let params = con.get_object("WmiMonitorBrightnessMethods").map_err(e)?.get_method("WmiSetBrightness").map_err(e)?.ok_or("Methode fehlt")?.spawn_instance().map_err(e)?;
    params.put_property("Timeout", Variant::UI4(0)).map_err(e)?;
    params.put_property("Brightness", Variant::UI1(value.min(100))).map_err(e)?;
    con.exec_method(&path, "WmiSetBrightness", Some(&params)).map_err(e)?;
    Ok(())
}

/// Total CPU load in %, measured since the previous call (the first call has no reference and reports None).
pub fn cpu_load() -> Option<f32> {
    static SYS: std::sync::Mutex<Option<sysinfo::System>> = std::sync::Mutex::new(None);
    let mut guard = SYS.lock().ok()?;
    if guard.is_none() {
        let mut sys = sysinfo::System::new().ok()?;
        sys.refresh_cpu_usage();
        *guard = Some(sys);
        return None;
    }
    let sys = guard.as_mut()?;
    sys.refresh_cpu_usage();
    Some(sys.global_cpu_usage())
}

/// Battery power in W: discharge rate on battery, charge rate on the power supply (WMI BatteryStatus, mW).
/// Energy left in the battery (Wh).
pub fn battery_left() -> Option<f32> {
    let con = WMIConnection::with_namespace_path("ROOT\\WMI").ok()?;
    let rows: Vec<std::collections::HashMap<String, Variant>> = con.raw_query("SELECT RemainingCapacity FROM BatteryStatus").ok()?;
    match rows.into_iter().next()?.get("RemainingCapacity") {
        Some(Variant::UI4(v)) => Some(*v as f32 / 1000.0),
        Some(Variant::I4(v)) => Some(*v as f32 / 1000.0),
        _ => None,
    }
}

pub fn battery_watts() -> Option<f32> {
    let con = WMIConnection::with_namespace_path("ROOT\\WMI").ok()?;
    let rows: Vec<std::collections::HashMap<String, Variant>> = con.raw_query("SELECT DischargeRate, ChargeRate, Discharging FROM BatteryStatus").ok()?;
    let row = rows.into_iter().next()?;
    let num = |k: &str| match row.get(k) { Some(Variant::I4(v)) => Some(*v as f32), Some(Variant::UI4(v)) => Some(*v as f32), _ => None };
    let discharging = matches!(row.get("Discharging"), Some(Variant::Bool(true)));
    let mw = if discharging { num("DischargeRate")? } else { num("ChargeRate")? };
    (mw > 0.0).then_some(mw / 1000.0)
}

/// Radio kinds the quick menu switches.
#[derive(serde::Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RadioKind {
    Wlan,
    Bluetooth,
}

fn radio(kind: RadioKind) -> Option<windows::Devices::Radios::Radio> {
    use windows::Devices::Radios::{Radio, RadioKind as K};
    let want = match kind {
        RadioKind::Wlan => K::WiFi,
        RadioKind::Bluetooth => K::Bluetooth,
    };
    Radio::GetRadiosAsync().ok()?.join().ok()?.into_iter().find(|r| r.Kind().is_ok_and(|k| k == want))
}

/// On/off of a radio; None when the device has none.
pub fn radio_on(kind: RadioKind) -> Option<bool> {
    radio(kind)?.State().ok().map(|s| s == windows::Devices::Radios::RadioState::On)
}

pub fn set_radio(kind: RadioKind, on: bool) -> Result<(), String> {
    use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioState};
    let access = Radio::RequestAccessAsync().and_then(|a| a.join()).map_err(|e| e.to_string())?;
    if access != RadioAccessStatus::Allowed {
        return Err("Windows erlaubt das Schalten nicht (Datenschutz-Einstellung Funkempfang)".into());
    }
    let r = radio(kind).ok_or("Kein solcher Funk im Gerät")?;
    let status = r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).and_then(|a| a.join()).map_err(|e| e.to_string())?;
    if status != RadioAccessStatus::Allowed {
        return Err(format!("Windows hat abgelehnt ({status:?})"));
    }
    Ok(())
}

/// Battery wear: (design capacity, full charge capacity) in mWh from the Windows battery report (works without
/// admin rights; WMI BatteryStaticData does not). On the Claw 2026-12-06: 76162 / 68046.
pub fn battery_health() -> Option<(u32, u32)> {
    use std::os::windows::process::CommandExt;
    let out = std::env::temp_dir().join("claw-battery-report.xml");
    let ok = std::process::Command::new("powercfg").arg("/batteryreport").arg("/xml").arg("/output").arg(&out).creation_flags(0x0800_0000).output().is_ok_and(|o| o.status.success());
    let xml = ok.then(|| std::fs::read_to_string(&out).ok()).flatten();
    let _ = std::fs::remove_file(&out);
    health_from(&xml?)
}

pub fn health_from(xml: &str) -> Option<(u32, u32)> {
    let tag = |name: &str| xml.split(&format!("<{name}>")).nth(1)?.split('<').next()?.trim().parse::<u32>().ok();
    let (design, full) = (tag("DesignCapacity")?, tag("FullChargeCapacity")?);
    (design > 0).then_some((design, full))
}

fn endpoint() -> Result<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume, String> {
    use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED); // already initialised on this thread is fine
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).map_err(|e| format!("Kein Audiogerät: {e}"))?;
        dev.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string())
    }
}

pub fn volume() -> Result<u8, String> {
    let v = unsafe { endpoint()?.GetMasterVolumeLevelScalar() }.map_err(|e| e.to_string())?;
    Ok((v * 100.0).round() as u8)
}

pub fn set_volume(value: u8) -> Result<(), String> {
    unsafe { endpoint()?.SetMasterVolumeLevelScalar(f32::from(value.min(100)) / 100.0, std::ptr::null()) }.map_err(|e| format!("Lautstärke: {e}"))
}

fn devmode() -> DEVMODEW {
    DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() }
}

fn current_mode() -> Result<DEVMODEW, String> {
    let mut dm = devmode();
    if !unsafe { EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut dm) }.as_bool() {
        return Err("Displaymodus nicht lesbar".into());
    }
    Ok(dm)
}

pub fn refresh_rate() -> Result<u32, String> {
    Ok(current_mode()?.dmDisplayFrequency)
}

/// Rates the display offers at the current resolution and colour depth, ascending.
pub fn refresh_rates() -> Vec<u32> {
    let Ok(cur) = current_mode() else { return vec![] };
    let mut rates = vec![];
    let mut dm = devmode();
    let mut i = 0;
    while unsafe { EnumDisplaySettingsW(PCWSTR::null(), ENUM_DISPLAY_SETTINGS_MODE(i), &mut dm) }.as_bool() {
        if dm.dmPelsWidth == cur.dmPelsWidth && dm.dmPelsHeight == cur.dmPelsHeight && dm.dmBitsPerPel == cur.dmBitsPerPel && dm.dmDisplayFrequency > 1 {
            rates.push(dm.dmDisplayFrequency);
        }
        i += 1;
    }
    useful_rates(rates)
}

/// For the tiles: 40 Hz and up, without the NTSC twins (59 next to 60, 119 next to 120), ascending.
pub fn useful_rates(mut rates: Vec<u32>) -> Vec<u32> {
    rates.sort_unstable();
    rates.dedup();
    let all = rates.clone();
    rates.retain(|&r| r >= 40 && !all.contains(&(r + 1)));
    rates
}

/// Changes only the refresh rate, for this session (not saved in the registry).
pub fn set_refresh_rate(hz: u32) -> Result<(), String> {
    let mut dm = current_mode()?;
    dm.dmDisplayFrequency = hz;
    dm.dmFields = DM_DISPLAYFREQUENCY;
    let r = unsafe { ChangeDisplaySettingsExW(PCWSTR::null(), Some(&dm), None, CDS_TYPE(0), None) };
    if r != DISP_CHANGE_SUCCESSFUL {
        return Err(format!("Display lehnt {hz} Hz ab ({})", r.0));
    }
    crate::msi::log(&format!("hz: set {hz} -> now {:?}", refresh_rate()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_from_battery_report() {
        let xml = "<Batteries><Battery><Id>BIF0_9</Id><DesignCapacity>76162</DesignCapacity><FullChargeCapacity>68046</FullChargeCapacity><CycleCount>0</CycleCount></Battery></Batteries>";
        assert_eq!(health_from(xml), Some((76162, 68046)));
        assert_eq!(health_from("<x/>"), None);
        assert_eq!(health_from("<DesignCapacity>0</DesignCapacity><FullChargeCapacity>5</FullChargeCapacity>"), None);
    }

    #[test]
    fn battery_fields() {
        assert_eq!(battery_from(0, 0, 37, 7800), Some(Battery { percent: 37, charging: false, minutes: Some(130) }));
        assert_eq!(battery_from(1, 8, 80, u32::MAX), Some(Battery { percent: 80, charging: true, minutes: None }));
        assert_eq!(battery_from(0, 0, 50, u32::MAX).unwrap().minutes, None);
        assert_eq!(battery_from(1, 128, 255, u32::MAX), None, "no battery");
    }

    #[test]
    fn useful_rates_drop_low_and_ntsc_twins() {
        assert_eq!(useful_rates(vec![120, 23, 24, 25, 29, 30, 50, 59, 60, 100, 119, 120]), vec![50, 60, 100, 120]);
        assert_eq!(useful_rates(vec![48, 120]), vec![48, 120]);
    }

    /// Real values on the device. Run with `-- --ignored`.
    #[test]
    #[ignore]
    fn live_read() {
        println!("{:?} {:?} {:?} {:?} {:?}", battery(), brightness(), volume(), refresh_rate(), refresh_rates());
    }
}
