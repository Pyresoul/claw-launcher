use std::path::{Path, PathBuf};

/// Unpacks a .zip or .7z archive into `dest` (created if missing).
pub fn extract(archive: &Path, dest: &Path) -> Result<(), String> {
    let ext = archive.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    match ext.as_str() {
        // ZipArchive::extract only writes entries enclosed in `dest` (no path traversal).
        "zip" => std::fs::File::open(archive)
            .map_err(|e| e.to_string())
            .and_then(|f| zip::ZipArchive::new(f).map_err(|e| e.to_string()))
            .and_then(|mut z| z.extract(dest).map_err(|e| e.to_string())),
        "7z" => sevenz_rust2::decompress_file(archive, dest).map_err(|e| e.to_string()),
        other => Err(format!("Archivformat .{other} wird nicht unterstützt")),
    }
}

/// If `dir` holds exactly one folder and no files, moves that folder's content up one level.
pub fn flatten_single_root(dir: &Path) -> std::io::Result<()> {
    let entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    let [only] = entries.as_slice() else { return Ok(()) };
    if !only.file_type()?.is_dir() {
        return Ok(());
    }
    let root = only.path();
    for child in std::fs::read_dir(&root)? {
        let child = child?;
        std::fs::rename(child.path(), dir.join(child.file_name()))?;
    }
    std::fs::remove_dir(root)
}

/// Recursive, case-insensitive; among .exe files starting with `prefix` the shortest file name wins.
pub fn find_exe(dir: &Path, prefix: &str) -> Option<PathBuf> {
    fn walk(dir: &Path, prefix: &str, best: &mut Option<(usize, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                walk(&path, prefix, best);
                continue;
            }
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".exe") && name.starts_with(prefix) && best.as_ref().is_none_or(|(len, _)| name.len() < *len) {
                *best = Some((name.len(), path));
            }
        }
    }
    let mut best = None;
    walk(dir, &prefix.to_lowercase(), &mut best);
    best.map(|(_, p)| p)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    pub fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("claw-emu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Writes a zip with the given (path, content) entries.
    pub fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, data) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn extract_zip_and_flatten() {
        let d = tmp("zip");
        make_zip(&d.join("a.zip"), &[("Cemu_2.6/Cemu.exe", b"x"), ("Cemu_2.6/resources/r.txt", b"r")]);
        let out = d.join("out");
        extract(&d.join("a.zip"), &out).unwrap();
        flatten_single_root(&out).unwrap();
        assert!(out.join("Cemu.exe").is_file());
        assert!(out.join("resources").join("r.txt").is_file());
        assert!(!out.join("Cemu_2.6").exists());
    }

    #[test]
    fn flatten_keeps_layout_with_files_at_root() {
        let d = tmp("noflat");
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::write(d.join("readme.txt"), b"x").unwrap();
        flatten_single_root(&d).unwrap();
        assert!(d.join("bin").is_dir());
    }

    #[test]
    fn extract_7z() {
        let d = tmp("7z");
        let src = d.join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("mgba.exe"), b"x").unwrap();
        std::fs::write(src.join("mgba-sdl.exe"), b"y").unwrap();
        sevenz_rust2::compress_to_path(&src, d.join("a.7z")).unwrap();
        let out = d.join("out");
        extract(&d.join("a.7z"), &out).unwrap();
        assert_eq!(find_exe(&out, "mgba").unwrap().file_name().unwrap(), "mgba.exe");
    }

    #[test]
    fn find_exe_prefers_shortest() {
        let d = tmp("short");
        std::fs::write(d.join("azahar-room.exe"), b"x").unwrap();
        std::fs::write(d.join("Azahar.exe"), b"x").unwrap();
        assert_eq!(find_exe(&d, "azahar").unwrap(), d.join("Azahar.exe"));
    }

    #[test]
    fn find_exe_in_subfolder() {
        let d = tmp("sub");
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::write(d.join("bin").join("rpcs3.exe"), b"x").unwrap();
        std::fs::write(d.join("rpcs3.txt"), b"x").unwrap();
        assert_eq!(find_exe(&d, "rpcs3").unwrap(), d.join("bin").join("rpcs3.exe"));
        assert_eq!(find_exe(&d, "nothing"), None);
    }

    #[test]
    fn unknown_format_is_error() {
        let d = tmp("rar");
        std::fs::write(d.join("a.rar"), b"x").unwrap();
        assert!(extract(&d.join("a.rar"), &d.join("out")).is_err());
    }
}
