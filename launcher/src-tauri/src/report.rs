//! Report for bug hunting: version, device, switches and the end of the launcher's logs in one text file that the user
//! reads and sends themselves. User and computer name are blanked; settings.json (keys) is never included.
use std::path::{Path, PathBuf};

const LINES: usize = 300;

/// Blanks private words (whatever the case) and everything that looks like an e-mail address or a long key.
pub fn redact(text: &str, words: &[String]) -> String {
    let mut out = text.to_string();
    for w in words.iter().filter(|w| w.len() >= 3) {
        let (mut rest, mut done) = (out.as_str(), String::with_capacity(out.len()));
        // Same length in lower case, so the positions fit.
        while let Some(i) = rest.to_ascii_lowercase().find(&w.to_ascii_lowercase()) {
            done.push_str(&rest[..i]);
            done.push('…');
            rest = &rest[i + w.len()..];
        }
        done.push_str(rest);
        out = done;
    }
    let secret = |t: &str| {
        let t = t.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        (t.contains('@') && t.contains('.')) || (t.len() >= 24 && t.bytes().all(|b| b.is_ascii_alphanumeric()) && t.bytes().any(|b| b.is_ascii_digit()))
    };
    out.lines().map(|l| l.split(' ').map(|t| if secret(t) { "…" } else { t }).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
}

fn tail(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(LINES)..].join("\n")
}

fn reg(path: &str, name: &str) -> String {
    winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(path).and_then(|k| k.get_value::<String, _>(name)).unwrap_or_default()
}

/// Writes the report to Documents\Claw Launcher and returns its path.
pub fn write(version: &str) -> Result<PathBuf, String> {
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let words = [env("USERNAME"), env("COMPUTERNAME"), env("USERDOMAIN")];
    let bios = r"HARDWARE\DESCRIPTION\System\BIOS";
    let nt = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let msi = r"SOFTWARE\WOW6432Node\MSI\MSI Center M";
    let mut t = format!(
        "Claw Launcher {version}\nDevice: {} / {} / BIOS {}\nSupported: {}\nWindows: {} build {}\nMSI Center M: {}\nMSI answers: {}\n",
        reg(bios, "SystemProductName"),
        reg(bios, "BaseBoardProduct"),
        reg(bios, "BIOSVersion"),
        crate::device::supported(),
        reg(nt, "DisplayVersion"),
        reg(nt, "CurrentBuildNumber"),
        reg(msi, "Package_Version"),
        crate::msi::answers(),
    );
    for (name, ok) in crate::tasks::status() {
        t += &format!("Task {name}: {ok}\n");
    }
    t += &format!("Autostart: {}, right key: {}, overlay: {}\n", crate::autostart::enabled(), crate::quickkey::enabled(), crate::overlay::enabled(&crate::overlay::path()));
    let local = dirs::data_local_dir().unwrap_or_default().join("ClawLauncher");
    for (name, path) in [("power.log", local.join("power.log")), ("input.log", local.join("input.log")), ("startup.log", local.join("startup.log")), ("helper.log", crate::store::helper_dir().join("helper.log"))] {
        t += &format!("\n===== {name}\n{}\n", tail(&path));
    }
    let dir = dirs::document_dir().ok_or("Ordner Dokumente nicht gefunden")?.join("Claw Launcher");
    let file = dir.join("claw-launcher-report.txt");
    std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, redact(&t, &words))).map_err(|e| format!("Nicht gespeichert: {e}"))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_words_are_blanked() {
        let words = ["Anna".to_string(), "PC".to_string(), "ANNA-PC".to_string()];
        assert_eq!(redact(r"C:\Users\anna\x ANNA-PC PC ü", &words), r"C:\Users\…\x …-PC PC ü", "two letters are too common to blank");
        assert_eq!(redact("mail a.b@example.com, key abcdef0123456789abcdef0123", &[]), "mail … key …");
        assert_eq!(redact("1796600594173 freeze: 2 processes\nIDXGISwapChain_Present/Start", &[]), "1796600594173 freeze: 2 processes\nIDXGISwapChain_Present/Start");
    }
}
