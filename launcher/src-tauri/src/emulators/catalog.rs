use serde::{Deserialize, Serialize};

pub struct EmuDef {
    pub id: &'static str,
    pub name: &'static str,
    pub system: &'static str,
    /// GitHub owner/name; empty = no online source.
    pub repo: &'static str,
    /// Every pattern must occur in the asset name (case-insensitive).
    pub include: &'static [&'static str],
    /// No pattern may occur in the asset name (case-insensitive).
    pub exclude: &'static [&'static str],
    /// The shortest .exe whose name starts with this prefix is the emulator.
    pub exe_prefix: &'static str,
}

const fn emu(
    id: &'static str,
    name: &'static str,
    system: &'static str,
    repo: &'static str,
    include: &'static [&'static str],
    exclude: &'static [&'static str],
    exe_prefix: &'static str,
) -> EmuDef {
    EmuDef { id, name, system, repo, include, exclude, exe_prefix }
}

/// Checked against GitHub releases/latest on 2026-12-05.
pub const CATALOG: &[EmuDef] = &[
    emu("duckstation", "DuckStation", "PlayStation", "stenzek/duckstation", &["windows-x64-release.zip"], &["sse2"], "duckstation-qt"),
    emu("pcsx2", "PCSX2", "PlayStation 2", "PCSX2/pcsx2", &["windows-x64-qt.7z"], &[], "pcsx2-qt"),
    emu("rpcs3", "RPCS3", "PlayStation 3", "RPCS3/rpcs3-binaries-win", &["_win64_msvc.7z"], &[".sha256"], "rpcs3"),
    emu("shadps4", "shadPS4", "PlayStation 4", "shadps4-emu/shadPS4", &["win64-sdl", ".zip"], &[], "shadps4"),
    emu("ppsspp", "PPSSPP", "PSP", "hrydgard/ppsspp", &["windows-x64.zip"], &[], "ppssppwindows64"),
    emu("mgba", "mGBA", "Game Boy Advance", "mgba-emu/mgba", &["win64.7z"], &[], "mgba"),
    emu("melonds", "melonDS", "Nintendo DS", "melonDS-emu/melonDS", &["windows-x86_64.zip"], &[], "melonds"),
    emu("azahar", "Azahar", "Nintendo 3DS", "azahar-emu/azahar", &["windows-msvc", ".zip"], &["installer", "libretro"], "azahar"),
    emu("cemu", "Cemu", "Wii U", "cemu-project/Cemu", &["windows-x64.zip"], &[], "cemu"),
    emu("flycast", "Flycast", "Dreamcast", "flyinghead/flycast", &["win64", ".zip"], &[], "flycast"),
    emu("xemu", "xemu", "Xbox", "xemu-project/xemu", &["windows-x86_64.zip"], &["dbg"], "xemu"),
    emu("xenia", "Xenia Canary", "Xbox 360", "xenia-canary/xenia-canary-releases", &["windows", ".zip"], &[], "xenia_canary"),
    // Switch emulators: no download from here (empty repo), only started when the user installed them.
    emu("ryubing", "Ryubing", "Nintendo Switch", "", &[], &[], "ryujinx"),
    emu("eden", "Eden", "Nintendo Switch", "", &[], &[], "eden"),
];

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct Release {
    pub tag_name: String,
    pub assets: Vec<Asset>,
}

pub fn parse_release(json: &str) -> Option<Release> {
    serde_json::from_str(json).ok()
}

pub fn pick_asset<'a>(def: &EmuDef, release: &'a Release) -> Option<&'a Asset> {
    release.assets.iter().find(|a| {
        let name = a.name.to_lowercase();
        def.include.iter().all(|p| name.contains(&p.to_lowercase())) && !def.exclude.iter().any(|p| name.contains(&p.to_lowercase()))
    })
}

pub fn release_url(def: &EmuDef) -> String {
    format!("https://api.github.com/repos/{}/releases/latest", def.repo)
}

pub fn find(id: &str) -> Option<&'static EmuDef> {
    CATALOG.iter().find(|e| e.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(names: &[&str]) -> Release {
        Release {
            tag_name: "v1".into(),
            assets: names
                .iter()
                .map(|n| Asset { name: n.to_string(), browser_download_url: format!("https://x/{n}"), size: 1, digest: None })
                .collect(),
        }
    }

    #[test]
    fn catalog_has_fourteen_unique_ids() {
        let mut ids: Vec<_> = CATALOG.iter().map(|e| e.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 14);
        assert!(find("cemu").is_some());
        assert!(find("nope").is_none());
    }

    #[test]
    fn release_url_is_github() {
        assert_eq!(release_url(find("cemu").unwrap()), "https://api.github.com/repos/cemu-project/Cemu/releases/latest");
    }

    #[test]
    fn pick_duckstation_skips_sse2() {
        let r = rel(&["duckstation-windows-x64-installer.exe", "duckstation-windows-x64-sse2-release.zip", "duckstation-windows-x64-release.zip"]);
        assert_eq!(pick_asset(find("duckstation").unwrap(), &r).unwrap().name, "duckstation-windows-x64-release.zip");
    }

    #[test]
    fn pick_xemu_skips_dbg() {
        let r = rel(&["xemu-0.8.139-dbg-windows-x86_64.zip", "xemu-0.8.139-windows-x86_64.zip"]);
        assert_eq!(pick_asset(find("xemu").unwrap(), &r).unwrap().name, "xemu-0.8.139-windows-x86_64.zip");
    }

    #[test]
    fn pick_azahar_skips_installer_and_libretro() {
        let r = rel(&[
            "azahar-libretro-windows-x86_64-2127.1.zip",
            "azahar-windows-msvc-2127.1-installer.exe",
            "azahar-windows-msvc-2127.1.zip",
        ]);
        assert_eq!(pick_asset(find("azahar").unwrap(), &r).unwrap().name, "azahar-windows-msvc-2127.1.zip");
    }

    #[test]
    fn pick_pcsx2_ignores_case() {
        let r = rel(&["pcsx2-v2.8.2-windows-x64-installer.exe", "pcsx2-v2.8.2-windows-x64-Qt.7z"]);
        assert_eq!(pick_asset(find("pcsx2").unwrap(), &r).unwrap().name, "pcsx2-v2.8.2-windows-x64-Qt.7z");
    }

    #[test]
    fn no_matching_asset() {
        let r = rel(&["DuckStation-x64.AppImage"]);
        assert_eq!(pick_asset(find("duckstation").unwrap(), &r), None);
    }

    #[test]
    fn parse_release_reads_digest() {
        let json = r#"{"tag_name":"v2.6","assets":[{"name":"cemu-2.6-windows-x64.zip","browser_download_url":"https://x/c.zip","size":25,"digest":"sha256:abc"},{"name":"m.dmg","browser_download_url":"https://x/m","size":1,"digest":null}]}"#;
        let r = parse_release(json).unwrap();
        assert_eq!(r.tag_name, "v2.6");
        assert_eq!(r.assets[0].digest.as_deref(), Some("sha256:abc"));
        assert_eq!(r.assets[1].digest, None);
        assert_eq!(parse_release("{}"), None);
    }
}
