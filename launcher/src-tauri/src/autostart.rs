//! Windows integration: autostart (HKCU Run\ClawLauncher) and the msi-mcm link of the Claw button.
use std::path::Path;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "ClawLauncher";

pub fn run_value(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

pub fn open_command(exe: &Path) -> String {
    format!("{} \"%1\"", run_value(exe))
}

/// MSI opens its own window via msi-mcm: links when the Claw button is pressed. With the MSI Center M app
/// uninstalled, HKCU\Software\Classes\msi-mcm sends those links to the launcher instead (single instance shows it).
pub fn claim_msi_protocol() -> std::io::Result<()> {
    if !crate::device::supported() {
        return Ok(());
    }
    let exe = std::env::current_exe()?;
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(r"Software\Classes\msi-mcm")?;
    key.set_value("", &"URL:msi-mcm")?;
    key.set_value("URL Protocol", &"")?;
    let (cmd, _) = key.create_subkey(r"shell\open\command")?;
    cmd.set_value("", &open_command(&exe))
}

/// Marker file: autostart switched off in the settings page.
fn off_marker() -> std::path::PathBuf {
    crate::store::data_dir().join("autostart-off")
}

pub fn enabled() -> bool {
    !off_marker().exists()
}

/// Settings page switch: stores the choice and applies it at once.
pub fn set_enabled(on: bool) -> std::io::Result<()> {
    if on {
        let _ = std::fs::remove_file(off_marker());
    } else {
        std::fs::write(off_marker(), b"")?;
    }
    ensure()
}

/// Points the Run entry at the running exe (rewritten only when it differs), or removes it when switched off.
pub fn ensure() -> std::io::Result<()> {
    let (key, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(RUN_KEY)?;
    if !enabled() {
        return match key.delete_value(NAME) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let want = run_value(&std::env::current_exe()?);
    if key.get_value::<String, _>(NAME).ok().as_deref() != Some(want.as_str()) {
        key.set_value(NAME, &want)?;
    }
    Ok(())
}

/// AnyFSE (home app of the Windows full screen experience) starts the launcher from a fixed path. After an install
/// or move, point its Launcher entry at `exe`: only when that entry is already ours (claw-launcher.exe) and differs.
/// Returns the new JSON text, or None when nothing changes.
pub fn anyfse_retarget(json: &str, exe: &str) -> Option<String> {
    let mut v: serde_json::Value = serde_json::from_str(json).ok()?;
    let l = v.get_mut("Launcher")?.as_object_mut()?;
    let ours = l.get("Path").and_then(|p| p.as_str()).is_some_and(|p| p.to_lowercase().ends_with("claw-launcher.exe"));
    if !ours || l.get("Path").and_then(|p| p.as_str()) == Some(exe) {
        return None;
    }
    l.insert("Path".into(), exe.into());
    l.insert("IconFile".into(), exe.into());
    // Started through explorer.exe so the launcher runs without admin rights (docs/hardware.md).
    l.insert("StartArg".into(), format!("\"{exe}\"").into());
    serde_json::to_string_pretty(&v).ok()
}

/// Applies anyfse_retarget to AnyFSE's settings file, if AnyFSE is installed.
pub fn fix_anyfse() -> std::io::Result<bool> {
    let Some(path) = dirs::data_local_dir().map(|d| d.join(r"Packages\ArtemShpynov.AnyFSE_by4wjhxmygwn4\LocalState\AnyFSE.json")) else { return Ok(false) };
    let Ok(json) = std::fs::read_to_string(&path) else { return Ok(false) };
    let exe = std::env::current_exe()?.to_string_lossy().into_owned();
    match anyfse_retarget(json.trim_start_matches('\u{feff}'), &exe) {
        Some(new) => std::fs::write(&path, new).map(|_| true),
        None => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anyfse_points_at_the_installed_exe() {
        let json = r#"{"Launcher":{"Path":"C:\\ClawLauncher\\claw-launcher.exe","IconFile":"x","StartArg":"\"C:\\ClawLauncher\\claw-launcher.exe\"","StartCommand":"C:\\Windows\\explorer.exe"},"QuickStart":false}"#;
        let exe = r"C:\Program Files\Claw Launcher\claw-launcher.exe";
        let v: serde_json::Value = serde_json::from_str(&anyfse_retarget(json, exe).unwrap()).unwrap();
        assert_eq!(v["Launcher"]["Path"], exe);
        assert_eq!(v["Launcher"]["StartArg"], format!("\"{exe}\""));
        assert_eq!(v["Launcher"]["StartCommand"], r"C:\Windows\explorer.exe");
        assert_eq!(v["QuickStart"], false, "other settings kept");
        assert_eq!(anyfse_retarget(json, r"C:\ClawLauncher\claw-launcher.exe"), None, "already right");
        assert_eq!(anyfse_retarget(r#"{"Launcher":{"Path":"C:\\Steam\\steam.exe"}}"#, exe), None, "not ours");
    }

    #[test]
    fn open_command_passes_the_link() {
        assert_eq!(open_command(Path::new(r"C:\ClawLauncher\claw-launcher.exe")), r#""C:\ClawLauncher\claw-launcher.exe" "%1""#);
    }

    #[test]
    fn run_value_is_quoted_path() {
        assert_eq!(run_value(Path::new(r"C:\ClawLauncher\claw-launcher.exe")), r#""C:\ClawLauncher\claw-launcher.exe""#);
    }
}
