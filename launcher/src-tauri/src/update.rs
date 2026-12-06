//! Update check against the public release repository (GitHub Releases with the installer and latest.json).
//! The updater only accepts installers signed with the project's private key (pubkey in tauri.conf.json). Installing needs the installer's admin prompt (perMachine install).
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

/// Owner/name of the public release repository.
pub const REPO: &str = "Pyresoul/claw-launcher-releases";

pub fn endpoint(repo: &str) -> Option<String> {
    (!repo.starts_with("OWNER/")).then(|| format!("https://github.com/{repo}/releases/latest/download/latest.json"))
}

async fn find(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Update>, String> {
    let Some(url) = endpoint(REPO) else { return Ok(None) };
    let url = url.parse().map_err(|e| format!("Update-Adresse: {e}"))?;
    let updater = app.updater_builder().endpoints(vec![url]).map_err(|e| e.to_string())?.build().map_err(|e| e.to_string())?;
    updater.check().await.map_err(|e| format!("Update-Prüfung: {e}"))
}

/// Newer version, if there is one.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<String>, String> {
    let found = find(&app).await?;
    crate::msi::log(&format!("update check -> {:?}", found.as_ref().map(|u| &u.version)));
    Ok(found.map(|u| u.version))
}

/// Downloads, verifies the signature and starts the installer; the launcher closes for it.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let update = find(&app).await?.ok_or("Kein Update gefunden")?;
    crate::msi::log(&format!("update install {}", update.version));
    update.download_and_install(|_, _| {}, || {}).await.map_err(|e| format!("Update fehlgeschlagen: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_only_with_a_real_repo() {
        assert_eq!(endpoint("OWNER/claw-launcher-releases"), None);
        assert_eq!(endpoint("max/claw-launcher-releases").unwrap(), "https://github.com/max/claw-launcher-releases/releases/latest/download/latest.json");
    }
}
