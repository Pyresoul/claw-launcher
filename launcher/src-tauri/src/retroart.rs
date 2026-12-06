//! Box art and screenshots for ROM games from libretro-thumbnails (GitHub, no key needed).
//! Lookup is by the ROM file name, which for No-Intro/Redump dumps is the database name.
use std::path::Path;

/// libretro-thumbnails repository for a ROM folder (see phase 6 spec); Switch has none.
pub fn libretro_repo(system: &str, rom: &Path) -> Option<&'static str> {
    let gbc = rom.extension().is_some_and(|e| e.eq_ignore_ascii_case("gbc"));
    Some(match system {
        "psx" => "Sony_-_PlayStation",
        "ps2" => "Sony_-_PlayStation_2",
        "psp" => "Sony_-_PlayStation_Portable",
        "gba" => "Nintendo_-_Game_Boy_Advance",
        "gb" if gbc => "Nintendo_-_Game_Boy_Color",
        "gb" => "Nintendo_-_Game_Boy",
        "nds" => "Nintendo_-_Nintendo_DS",
        "3ds" => "Nintendo_-_Nintendo_3DS",
        "dreamcast" => "Sega_-_Dreamcast",
        "xbox" => "Microsoft_-_Xbox",
        _ => return None,
    })
}

/// File name libretro uses: ROM name without extension, `&*/:`<>?\|"` replaced by `_`.
pub fn thumb_name(rom: &Path) -> String {
    let stem = rom.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let name: String = stem.chars().map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c }).collect();
    // "." and ".." would point the cache folder at its parent.
    if name.chars().all(|c| c == '.') { "_".into() } else { name }
}

/// Raw URL of `<repo>/<kind>/<name>.png`; kind is Named_Boxarts or Named_Snaps.
pub fn thumb_url(repo: &str, kind: &str, name: &str) -> String {
    format!("https://raw.githubusercontent.com/libretro-thumbnails/{repo}/master/{kind}/{}.png", encode_path(name))
}

/// Like artwork::encode but keeps characters that are safe in a URL path segment.
fn encode_path(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_per_system_and_extension() {
        assert_eq!(libretro_repo("ps2", Path::new("a.iso")), Some("Sony_-_PlayStation_2"));
        assert_eq!(libretro_repo("gb", Path::new("Tetris.gb")), Some("Nintendo_-_Game_Boy"));
        assert_eq!(libretro_repo("gb", Path::new("Pokemon.GBC")), Some("Nintendo_-_Game_Boy_Color"));
        assert_eq!(libretro_repo("switch", Path::new("a.nsp")), None);
    }

    #[test]
    fn thumb_name_replaces_reserved_characters() {
        assert_eq!(thumb_name(Path::new(r"C:\ROMs\gba\Mario & Luigi - Superstar Saga (USA).gba")), "Mario _ Luigi - Superstar Saga (USA)");
        assert_eq!(thumb_name(Path::new("Who? Me.iso")), "Who_ Me");
    }

    #[test]
    fn dot_only_names_stay_in_their_folder() {
        assert_eq!(thumb_name(Path::new("...chd")), "_");
    }

    #[test]
    fn thumb_url_encodes_name() {
        assert_eq!(
            thumb_url("Sony_-_PlayStation", "Named_Boxarts", "Crash Bandicoot (USA)"),
            "https://raw.githubusercontent.com/libretro-thumbnails/Sony_-_PlayStation/master/Named_Boxarts/Crash%20Bandicoot%20%28USA%29.png"
        );
    }
}
