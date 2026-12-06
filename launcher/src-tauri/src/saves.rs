//! Backup of emulator saves: the known save folders of the catalog's emulators plus .sav/.srm files next to the
//! ROMs, as dated snapshots per source: `ClawLauncher Saves\<source>\<stamp>\...` in Documents (OneDrive when set
//! up). A snapshot is only made when that source changed. Runs when an emulator game ends and on demand.
use std::path::{Path, PathBuf};

/// Kept per source: the newest KEEP snapshots, and the last one of each of the newest KEEP_DAYS days, so one evening
/// with a wiped or damaged save cannot push out all good copies.
pub const KEEP: usize = 5;
pub const KEEP_DAYS: usize = 10;
/// More than this is not saves (e.g. installed games): the source is skipped with an error.
const MAX_BYTES: u64 = 1 << 30;

pub struct Source {
    pub name: &'static str,
    pub dir: PathBuf,
    /// Which files (path relative to `dir`) are saves.
    pub keep: fn(&Path) -> bool,
}

fn everything(_: &Path) -> bool {
    true
}

fn rom_save(p: &Path) -> bool {
    p.extension().is_some_and(|e| ["sav", "srm", "dsv"].contains(&e.to_string_lossy().to_lowercase().as_str()))
}

fn has_folder(p: &Path, names: &[&str]) -> bool {
    p.parent().is_some_and(|d| d.components().any(|c| names.iter().any(|n| c.as_os_str().eq_ignore_ascii_case(n))))
}

/// `<id0>\<id1>\title\..\data` and `extdata`; the rest of the SD card is installed games and updates.
fn save_3ds(p: &Path) -> bool {
    has_folder(p, &["data", "extdata"])
}

/// Content type 00000001 = saved games; the others are DLC and title updates.
fn save_xenia(p: &Path) -> bool {
    has_folder(p, &["00000001"])
}

/// Save folders that exist on this device (probed on the Claw 2026-12-06: Eden, Ryubing, shadPS4).
pub fn sources() -> Vec<Source> {
    let appdata = dirs::config_dir().unwrap_or_default();
    let docs = dirs::document_dir().unwrap_or_default();
    let emu = crate::emulators::commands::root();
    let all: [(&'static str, PathBuf, fn(&Path) -> bool); 13] = [
        ("Switch (Eden)", appdata.join(r"eden\nand\user\save"), everything),
        ("Switch (Ryubing)", appdata.join(r"Ryujinx\bis\user\save"), everything),
        ("PS1 (DuckStation)", docs.join(r"DuckStation\memcards"), everything),
        ("PS2 (PCSX2)", docs.join(r"PCSX2\memcards"), everything),
        ("PS3 (RPCS3)", emu.join(r"rpcs3\dev_hdd0\home\00000001\savedata"), everything),
        ("PS4 (shadPS4)", appdata.join(r"shadPS4\user\savedata"), everything),
        ("PSP (PPSSPP)", emu.join(r"ppsspp\memstick\PSP\SAVEDATA"), everything),
        ("PSP (PPSSPP Dokumente)", docs.join(r"PPSSPP\PSP\SAVEDATA"), everything),
        ("3DS (Azahar)", appdata.join(r"Azahar\sdmc\Nintendo 3DS"), save_3ds),
        ("Wii U (Cemu)", appdata.join(r"Cemu\mlc01\usr\save"), everything),
        ("Wii U (Cemu portabel)", emu.join(r"cemu\mlc01\usr\save"), everything),
        ("Xbox 360 (Xenia)", docs.join(r"Xenia\content"), save_xenia),
        ("ROM-Spielstände", dirs::home_dir().unwrap_or_default().join("ROMs"), rom_save),
    ];
    all.into_iter().filter(|(_, d, _)| d.is_dir()).map(|(name, dir, keep)| Source { name, dir, keep }).collect()
}

pub fn target_root() -> PathBuf {
    let base = std::env::var_os("OneDrive").map(PathBuf::from).filter(|p| p.is_dir()).or_else(dirs::document_dir).unwrap_or_default();
    base.join("ClawLauncher Saves")
}

/// Save files of a source, relative to its folder; links are not followed. An unreadable folder is an error:
/// a snapshot without it would look complete.
fn files(src: &Source) -> std::io::Result<Vec<PathBuf>> {
    let mut out = vec![];
    let mut stack = vec![src.dir.clone()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir)? {
            let e = e?;
            let t = e.file_type()?;
            let p = e.path();
            if t.is_dir() {
                stack.push(p);
            } else if let (true, Ok(rel)) = (t.is_file(), p.strip_prefix(&src.dir)) {
                if (src.keep)(rel) {
                    out.push(rel.to_path_buf());
                }
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Snapshots the source when it changed since its last snapshot; true when one was made. A source without any
/// files (wiped, emulator reset) never replaces older snapshots.
fn backup_source(src: &Source, root: &Path, stamp: &str) -> std::io::Result<bool> {
    let list = files(src)?;
    if list.is_empty() {
        return Ok(false);
    }
    let (mut bytes, mut hash) = (0u64, 0xcbf29ce484222325u64);
    for rel in &list {
        let m = std::fs::metadata(src.dir.join(rel))?;
        bytes += m.len();
        for b in format!("{}|{}|{:?}", rel.display(), m.len(), m.modified()?).bytes() {
            hash = (hash ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    if bytes > MAX_BYTES {
        return Err(std::io::Error::other(format!("{} MB sind zu viel für Spielstände", bytes >> 20)));
    }
    let dir = root.join(src.name);
    let (marker, partial) = (dir.join("last.txt"), dir.join("unfertig"));
    let print = format!("{hash:016x}");
    if !snapshots(&dir).is_empty() && std::fs::read_to_string(&marker).is_ok_and(|s| s.trim() == print) {
        return Ok(false);
    }
    // Copied aside and renamed when complete, so a locked file or a shutdown never leaves half a snapshot.
    if partial.exists() {
        std::fs::remove_dir_all(&partial)?;
    }
    let copied = list.iter().try_for_each(|rel| {
        let dst = partial.join(rel);
        std::fs::create_dir_all(dst.parent().unwrap_or(&partial))?;
        std::fs::copy(src.dir.join(rel), dst).map(|_| ())
    });
    if let Err(e) = copied.and_then(|_| std::fs::rename(&partial, dir.join(stamp))) {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(e);
    }
    std::fs::write(&marker, print)?;
    for old in to_prune(&snapshots(&dir), stamp) {
        let _ = std::fs::remove_dir_all(dir.join(old));
    }
    Ok(true)
}

/// Backs up every source on its own, so one failing source does not stop the others. Number of new snapshots.
pub fn backup(sources: &[Source], root: &Path, stamp: &str) -> Result<usize, String> {
    let (mut made, mut errors) = (0, vec![]);
    for s in sources {
        match backup_source(s, root, stamp) {
            Ok(new) => made += usize::from(new),
            Err(e) => errors.push(format!("{}: {e}", s.name)),
        }
    }
    if errors.is_empty() { Ok(made) } else { Err(format!("Nicht gesichert: {}", errors.join("; "))) }
}

/// Exactly `YYYY-MM-DD_HH-MM-SS`: anything else in the folder belongs to the user and is never touched.
fn is_stamp(name: &str) -> bool {
    name.len() == 19 && name.bytes().zip(b"0000-00-00_00-00-00").all(|(c, p)| if *p == b'0' { c.is_ascii_digit() } else { c == *p })
}

/// Snapshot names in a source's folder, newest first.
fn snapshots(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|r| r.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| is_stamp(n)).collect())
        .unwrap_or_default();
    names.sort_by(|a, b| b.cmp(a));
    names
}

/// Newest snapshot of any source, for the settings page.
pub fn last(sources: &[Source], root: &Path) -> Option<String> {
    sources.iter().filter_map(|s| snapshots(&root.join(s.name)).into_iter().next()).max()
}

/// Snapshots (newest first) that may go; never `made`, which a clock set back can sort last.
fn to_prune(names: &[String], made: &str) -> Vec<String> {
    let mut days: Vec<&str> = vec![];
    let mut old = vec![];
    for (i, n) in names.iter().enumerate() {
        let last_of_day = !days.contains(&&n[..10]);
        if last_of_day {
            days.push(&n[..10]);
        }
        if i >= KEEP && !(last_of_day && days.len() <= KEEP_DAYS) && n != made {
            old.push(n.clone());
        }
    }
    old
}

/// Sortable local stamp, e.g. 2026-12-06_16-05-09.
pub fn stamp() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("claw-saves-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn only_changes_make_snapshots_and_foreign_folders_stay() {
        let (src, root) = (dir("src"), dir("root"));
        let file = src.join("0100A").join("save.bin");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "v").unwrap();
        let s = [Source { name: "Switch", dir: src.clone(), keep: everything }];
        for own in ["1-alt", "Zelda fertig"] {
            std::fs::create_dir_all(root.join("Switch").join(own)).unwrap();
        }
        assert_eq!(backup(&s, &root, "2026-12-06_10-00-00"), Ok(1));
        assert_eq!(backup(&s, &root, "2026-12-06_10-05-00"), Ok(0), "unchanged");
        for i in 0..7 {
            std::fs::write(&file, "v".repeat(i + 2)).unwrap();
            assert_eq!(backup(&s, &root, &format!("2026-12-06_11-0{i}-00")), Ok(1));
        }
        let snaps = snapshots(&root.join("Switch"));
        assert_eq!((snaps.len(), snaps[0].as_str()), (KEEP, "2026-12-06_11-06-00"));
        assert_eq!(std::fs::read(root.join("Switch").join(&snaps[0]).join("0100A").join("save.bin")).unwrap().len(), 8);
        assert!(root.join("Switch").join("1-alt").is_dir() && root.join("Switch").join("Zelda fertig").is_dir());
        // Wiped saves: no empty snapshot pushes the good ones out.
        std::fs::remove_file(&file).unwrap();
        assert_eq!(backup(&s, &root, "2026-12-07_10-00-00"), Ok(0));
        assert_eq!(last(&s, &root).as_deref(), Some("2026-12-06_11-06-00"));
    }

    #[test]
    fn locked_file_leaves_no_snapshot_and_other_sources_go_on() {
        use std::os::windows::fs::OpenOptionsExt;
        let (a, b, root) = (dir("locked"), dir("free"), dir("lockroot"));
        std::fs::write(a.join("a.bin"), "1").unwrap();
        std::fs::write(a.join("b.bin"), "1").unwrap();
        std::fs::write(b.join("c.bin"), "1").unwrap();
        let _lock = std::fs::File::options().read(true).share_mode(0).open(a.join("b.bin")).unwrap();
        let s = [Source { name: "A", dir: a, keep: everything }, Source { name: "B", dir: b, keep: everything }];
        assert!(backup(&s, &root, "2026-12-06_10-00-00").unwrap_err().contains("A:"));
        assert!(snapshots(&root.join("A")).is_empty() && !root.join("A").join("unfertig").exists());
        assert_eq!(snapshots(&root.join("B")).len(), 1);
    }

    #[test]
    fn prune_keeps_newest_and_one_per_day_and_never_the_new_one() {
        let names: Vec<String> = ["2026-12-06_20", "2026-12-06_19", "2026-12-06_18", "2026-12-06_17", "2026-12-06_16", "2026-12-06_15", "2026-12-05_22", "2026-12-05_21"].iter().map(|n| format!("{n}-00-00")).collect();
        assert_eq!(to_prune(&names, &names[0]), ["2026-12-06_15-00-00", "2026-12-05_21-00-00"]);
        assert_eq!(to_prune(&names, "2026-12-05_21-00-00"), ["2026-12-06_15-00-00"], "clock set back");
        assert!(is_stamp(&stamp()) && !is_stamp("2026-12-06_16-00-0x") && !is_stamp("2025 Zelda"));
    }

    #[test]
    fn only_saves_not_games() {
        assert!(rom_save(Path::new(r"gba\Zelda.SAV")) && !rom_save(Path::new(r"gba\Zelda.gba")));
        assert!(save_3ds(Path::new(r"0\0\title\00040000\0a\data\00000001\main")) && save_3ds(Path::new(r"0\0\extdata\0\1\x")));
        assert!(!save_3ds(Path::new(r"0\0\title\00040000\0a\content\00000000.app")));
        assert!(save_xenia(Path::new(r"4D5307E6\00000001\save\x")) && !save_xenia(Path::new(r"4D5307E6\000B0000\tu")));
    }
}
