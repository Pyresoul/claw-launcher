//! Device lock: fan curve, power limits, charge limit and the Claw button only work (and were only tested) on the
//! MSI Claw 8 AI+ A2VM. On any other device nothing is read from or written to MSI's interfaces.
use std::sync::OnceLock;

pub const ERROR: &str = "Nur auf dem MSI Claw 8 AI+ verfügbar";

/// Both names come from the firmware: product "Claw 8 AI+ A2VM", mainboard "MS-1T52" (BIOS E1T52IMS).
pub fn is_claw8(manufacturer: &str, product: &str, board: &str) -> bool {
    manufacturer.to_lowercase().starts_with("micro-star") && (product.starts_with("Claw 8 AI+ A2VM") || board == "MS-1T52")
}

/// HKLM\HARDWARE is rebuilt by Windows at every boot and only writable by the system.
pub fn supported() -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        let Ok(key) = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(r"HARDWARE\DESCRIPTION\System\BIOS") else { return false };
        let get = |name: &str| key.get_value::<String, _>(name).unwrap_or_default().trim().to_string();
        let (manufacturer, product, board) = (get("SystemManufacturer"), get("SystemProductName"), get("BaseBoardProduct"));
        let ok = is_claw8(&manufacturer, &product, &board);
        if !ok {
            crate::msi::log(&format!("device: {manufacturer} / {product} / {board} is not a Claw 8 AI+, hardware features off"));
        }
        ok
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_tested_claw_counts() {
        let msi = "Micro-Star International Co., Ltd.";
        assert!(is_claw8(msi, "Claw 8 AI+ A2VM", "MS-1T52"));
        assert!(is_claw8(msi, "", "MS-1T52"));
        assert!(!is_claw8(msi, "Claw 7 AI+ A2VM", "MS-1T42"));
        assert!(!is_claw8(msi, "Claw A1M", "MS-1T41"));
        assert!(!is_claw8(msi, "Claw A8 BZ2EM", "MS-1T8K"));
        assert!(!is_claw8("ASUSTeK COMPUTER INC.", "Claw 8 AI+ A2VM", "MS-1T52"));
        assert!(!is_claw8("", "", ""));
    }
}
