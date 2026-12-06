//! EC fan curve through WMI root\WMI:MSI_ACPI Get_Fan/Set_Fan. Both take `Data` = Package_32 (Bytes: u8[32])
//! and answer one; byte 0 of the answer is 01 on success. Format verified on the Claw 2026-12-06
//! (docs/hardware.md): table sub 0x01/0x02, curve in bytes 2..9, Set request = [sub, 0, k0..k6].
use crate::fan::Curve;
use wmi::{Variant, WMIConnection};

/// Set_Fan request for one table.
pub fn set_request(table: u8, curve: Curve) -> [u8; 32] {
    let mut b = [0u8; 32];
    b[0] = table;
    b[2..9].copy_from_slice(&curve);
    b
}

/// Get_Fan request for one table.
pub fn get_request(table: u8) -> [u8; 32] {
    let mut b = [0u8; 32];
    b[0] = table;
    b
}

/// Curve from a Get_Fan answer; refuses answers without the success byte.
pub fn parse_curve(answer: &[u8]) -> Result<Curve, String> {
    if answer.len() < 9 || answer[0] != 1 {
        return Err(format!("EC-Antwort unerwartet: {:02X?}", &answer[..answer.len().min(9)]));
    }
    Ok(answer[2..9].try_into().expect("7 bytes"))
}

pub fn get_curve(table: u8) -> Result<Curve, String> {
    parse_curve(&call("Get_Fan", get_request(table))?)
}

pub fn set_curve(table: u8, curve: Curve) -> Result<(), String> {
    let answer = call("Set_Fan", set_request(table, curve))?;
    if answer.first() != Some(&1) {
        return Err("EC hat die Lüfterkurve abgelehnt".into());
    }
    // The EC answers 01 even for values it might clamp; the read-back tells.
    let back = get_curve(table)?;
    crate::msi::log(&format!("fan: set table {table} {curve:?} -> EC {back:?}"));
    if back != curve {
        return Err("EC hat die Lüfterkurve nicht übernommen".into());
    }
    Ok(())
}

/// CPU temperature in °C: `Get_Temperature 0x00`, byte 1 (docs/hardware.md). Needs admin rights.
pub fn cpu_temp() -> Result<u8, String> {
    let answer = call("Get_Temperature", get_request(0))?;
    match answer.as_slice() {
        [1, t, ..] if (1..120).contains(t) => Ok(*t),
        other => Err(format!("Temperatur unerwartet: {:02X?}", &other[..other.len().min(4)])),
    }
}

/// Battery charge limit: Get_Data/Set_Data at address 0xD7, value `0x80 | percent` (Linux msi-wmi-platform
/// charge_threshold patch, 2025). Read on the Claw 2026-12-06: 0x5A.
const BAT_ADDR: u8 = 0xD7;

/// Bit 7 is the "limit active" flag: without it the EC charges to 100 % whatever percent is stored
/// (Claw factory state 0x5A; a set from here reads back 0x80 | percent, tested 2026-12-06).
pub fn charge_limit_from(answer: &[u8]) -> Result<u8, String> {
    match answer {
        [1, v, ..] if v & 0x80 == 0 => Ok(100),
        [1, v, ..] if v & 0x7F <= 100 => Ok(v & 0x7F),
        other => Err(format!("Ladegrenze unerwartet: {:02X?}", &other[..other.len().min(4)])),
    }
}

pub fn charge_limit() -> Result<u8, String> {
    let mut req = [0u8; 32];
    req[0] = BAT_ADDR;
    charge_limit_from(&call("Get_Data", req)?)
}

/// Sets the limit and reads it back. Needs admin rights.
pub fn set_charge_limit(percent: u8) -> Result<u8, String> {
    let mut req = [0u8; 32];
    req[0] = BAT_ADDR;
    req[1] = 0x80 | percent.min(100);
    let answer = call("Set_Data", req)?;
    if answer.first() != Some(&1) {
        return Err("EC hat die Ladegrenze abgelehnt".into());
    }
    let back = charge_limit()?;
    crate::msi::log(&format!("battery: set {percent} % -> EC {back} %"));
    if back != percent {
        return Err(format!("EC meldet {back} % statt {percent} %"));
    }
    Ok(back)
}

/// One MSI_ACPI method call with a Package_32 in and out.
fn call(method: &str, data: [u8; 32]) -> Result<Vec<u8>, String> {
    if !crate::device::supported() {
        return Err(crate::device::ERROR.into());
    }
    let e = |e: wmi::WMIError| format!("MSI-WMI: {e}");
    let con = WMIConnection::with_namespace_path("ROOT\\WMI").map_err(e)?;
    let rows: Vec<std::collections::HashMap<String, Variant>> = con.raw_query("SELECT InstanceName FROM MSI_ACPI").map_err(e)?;
    let Some(Variant::String(instance)) = rows.into_iter().next().and_then(|mut r| r.remove("InstanceName")) else {
        return Err("MSI_ACPI nicht gefunden".into());
    };
    let path = format!("MSI_ACPI.InstanceName=\"{}\"", instance.replace('\\', "\\\\"));
    let pkg = con.get_object("Package_32").map_err(e)?.spawn_instance().map_err(e)?;
    pkg.put_property("Bytes", Variant::Array(data.iter().map(|b| Variant::UI1(*b)).collect())).map_err(e)?;
    let params = con.get_object("MSI_ACPI").map_err(e)?.get_method(method).map_err(e)?.ok_or("Methode fehlt")?.spawn_instance().map_err(e)?;
    params.put_property("Data", Variant::Object(pkg)).map_err(e)?;
    let out = con.exec_method(&path, method, Some(&params)).map_err(e)?.ok_or("keine Antwort")?;
    let Variant::Object(answer) = out.get_property("Data").map_err(e)? else { return Err("Antwort ohne Data".into()) };
    match answer.get_property("Bytes").map_err(e)? {
        Variant::Array(bytes) => Ok(bytes.into_iter().filter_map(|v| if let Variant::UI1(b) = v { Some(b) } else { None }).collect()),
        other => Err(format!("Antwort-Bytes unerwartet: {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_match_the_tested_format() {
        let r = set_request(1, [0, 40, 55, 58, 67, 75, 75]);
        assert_eq!(&r[..9], &[1, 0, 0, 40, 55, 58, 67, 75, 75]);
        assert!(r[9..].iter().all(|&b| b == 0));
        assert_eq!(&get_request(2)[..2], &[2, 0]);
    }

    #[test]
    fn parse_answers() {
        assert_eq!(parse_curve(&[1, 0, 0, 0x28, 0x31, 0x3A, 0x43, 0x4B, 0x4B, 0]).unwrap(), [0, 40, 49, 58, 67, 75, 75]);
        assert!(parse_curve(&[0, 0, 0, 0x28, 0x31, 0x3A, 0x43, 0x4B, 0x4B]).is_err());
        assert!(parse_curve(&[1, 0]).is_err());
    }

    /// Real EC read on the Claw. Run with `-- --ignored`.
    #[test]
    #[ignore]
    fn live_read() {
        println!("{:?} {:?}", get_curve(1), get_curve(2));
    }
}
