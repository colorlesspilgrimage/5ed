use super::RECENTS_FILE;
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

/// How many recent projects are kept.
pub(crate) const RECENTS_CAP: usize = 12;
/// Bounds for the recent-projects state file (user-writable, parsed on start).
const RECENTS_MAX_BYTES: usize = 1 << 20;
const RECENTS_MAX_LINES: usize = 512;
const RECENTS_MAX_PATH: usize = 4096;
#[cfg(target_os = "linux")]
const O_NOFOLLOW: i32 = 0o400000;
#[cfg(target_os = "linux")]
const O_NONBLOCK: i32 = 0o4000;
#[cfg(target_os = "macos")]
const O_NOFOLLOW: i32 = 0x0100;
#[cfg(target_os = "macos")]
const O_NONBLOCK: i32 = 0x0004;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const O_NOFOLLOW: i32 = 0;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const O_NONBLOCK: i32 = 0;

/// One remembered project root and the unix second it was last opened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Recent {
    pub path: PathBuf,
    pub opened: u64,
}

/// Parse `path<TAB>unix_secs` lines, tolerating corrupt lines. Most recent
/// first, deduplicated by path and capped.
pub(crate) fn parse_recents(text: &str) -> Vec<Recent> {
    let mut list: Vec<Recent> = vec![];
    for line in text.lines().take(RECENTS_MAX_LINES) {
        let Some((path, secs)) = line.rsplit_once('\t') else {
            continue;
        };
        let path = path.trim();
        let Ok(opened) = secs.trim().parse::<u64>() else {
            continue;
        };
        if path.is_empty() || path.len() > RECENTS_MAX_PATH {
            continue;
        }
        let path = PathBuf::from(path);
        match list.iter_mut().find(|r| r.path == path) {
            Some(existing) => existing.opened = existing.opened.max(opened),
            None => list.push(Recent { path, opened }),
        }
    }
    list.sort_by(|a, b| b.opened.cmp(&a.opened));
    list.truncate(RECENTS_CAP);
    list
}

pub(crate) fn format_recents(recents: &[Recent]) -> String {
    let mut out = String::new();
    for r in recents.iter().take(RECENTS_CAP) {
        let path = r.path.to_string_lossy();
        if path.is_empty() || path.chars().any(|c| matches!(c, '\t' | '\n' | '\r')) {
            continue;
        }
        out.push_str(&path);
        out.push('\t');
        out.push_str(&r.opened.to_string());
        out.push('\n');
    }
    out
}

pub(crate) fn recents_path(user_directory: Option<&Path>) -> Option<PathBuf> {
    user_directory.map(|dir| dir.join(RECENTS_FILE))
}

pub(crate) fn load_recents(user_directory: Option<&Path>) -> Vec<Recent> {
    let Some(path) = recents_path(user_directory) else {
        return vec![];
    };
    let Ok(file) = crate::themes::open_regular(
        &path,
        "Expected the recent-projects file to be a regular file",
        false,
    ) else {
        return vec![];
    };
    let mut bytes = Vec::new();
    let mut limited = file.take((RECENTS_MAX_BYTES + 1) as u64);
    match limited.read_to_end(&mut bytes) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => return vec![],
        Err(_) => return vec![],
    }
    bytes.truncate(RECENTS_MAX_BYTES);
    parse_recents(&String::from_utf8_lossy(&bytes))
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Removes a temporary state file unless the rename succeeded.
struct TempEntry {
    path: PathBuf,
    keep: bool,
}
impl Drop for TempEntry {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn create_temp(parent: &Path) -> io::Result<(fs::File, PathBuf)> {
    let pid = std::process::id();
    for _ in 0..64 {
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let path = parent.join(format!(".{RECENTS_FILE}.{pid}.{counter}.{nanos}.tmp"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(O_NOFOLLOW | O_NONBLOCK)
            .open(&path)
        {
            Ok(file) => return Ok((file, path)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(
        "Could not create a temporary recent-projects file",
    ))
}

/// Write the recents state atomically in the same directory: a private
/// temporary file (0600 for new state, existing mode preserved), fsync, then
/// rename over the destination. Existing symlinks/FIFOs/directories are
/// refused and any error leaves the old state untouched.
fn try_save_recents(path: &Path, recents: &[Recent]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing recent-projects directory"))?;
    fs::create_dir_all(parent)?;
    let expected = "Expected the recent-projects file to be a regular file";
    let existing_mode = match fs::symlink_metadata(path) {
        Ok(meta) => {
            if !meta.file_type().is_file() {
                return Err(io::Error::other(expected));
            }
            Some(meta.mode() & 0o777)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let (mut file, tmp_path) = create_temp(parent)?;
    let mut guard = TempEntry {
        path: tmp_path.clone(),
        keep: false,
    };
    file.write_all(format_recents(recents).as_bytes())?;
    file.set_permissions(fs::Permissions::from_mode(existing_mode.unwrap_or(0o600)))?;
    file.sync_all()?;
    drop(file);
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.file_type().is_file() => return Err(io::Error::other(expected)),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    fs::rename(&tmp_path, path)?;
    guard.keep = true;
    // Make the new directory entry durable as well; the state is already
    // replaced, so a failure here is not reported as a failed save.
    if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

pub(crate) fn save_recents(user_directory: Option<&Path>, recents: &[Recent]) {
    let Some(path) = recents_path(user_directory) else {
        return;
    };
    let _ = try_save_recents(&path, recents);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::FileTypeExt;
    use std::sync::mpsc as std_mpsc;
    use std::time::Duration;

    #[test]
    fn recents_fifo_and_symlink_are_refused_without_blocking() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user");
        fs::create_dir_all(&user).unwrap();
        let path = user.join(RECENTS_FILE);
        let mkfifo = |path: &Path| {
            std::process::Command::new("mkfifo")
                .arg(path)
                .status()
                .is_ok_and(|s| s.success())
        };
        if mkfifo(&path) {
            let (tx, rx) = std_mpsc::channel();
            let dir = user.clone();
            std::thread::spawn(move || {
                let _ = tx.send(load_recents(Some(&dir)).is_empty());
            });
            assert_eq!(
                rx.recv_timeout(Duration::from_secs(2)),
                Ok(true),
                "a FIFO recents file must not block loading"
            );
            // Saving to a FIFO must not block or replace it.
            let (tx, rx) = std_mpsc::channel();
            let dir = user.clone();
            std::thread::spawn(move || {
                save_recents(Some(&dir), &[]);
                let _ = tx.send(true);
            });
            assert_eq!(
                rx.recv_timeout(Duration::from_secs(2)),
                Ok(true),
                "a FIFO recents file must not block saving"
            );
            assert!(fs::symlink_metadata(&path).unwrap().file_type().is_fifo());
            assert!(try_save_recents(&path, &[]).is_err());
            fs::remove_file(&path).unwrap();
        }
        // Ordinary files round-trip, and symlinks are refused.
        fs::write(&path, "/a/one\t10\n").unwrap();
        assert_eq!(load_recents(Some(&user)).len(), 1);
        let real = dir.path().join("real.txt");
        fs::write(&real, "/a/two\t20\n").unwrap();
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        assert!(load_recents(Some(&user)).is_empty());
        assert!(try_save_recents(&path, &[]).is_err());
        assert!(
            fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_symlink(),
            "saving must refuse, not replace, a symlink"
        );
        assert_eq!(fs::read_to_string(&real).unwrap(), "/a/two\t20\n");
    }

    #[test]
    fn atomic_save_sets_private_mode_and_preserves_existing_mode() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user");
        let path = user.join(RECENTS_FILE);
        let recents = [Recent {
            path: PathBuf::from("/tmp/project"),
            opened: 42,
        }];
        try_save_recents(&path, &recents).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().mode() & 0o077,
            0,
            "a new recents file must not be group/other accessible"
        );
        assert_eq!(load_recents(Some(&user)), recents);

        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        let updated = [Recent {
            path: PathBuf::from("/tmp/other"),
            opened: 43,
        }];
        try_save_recents(&path, &updated).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o640);
        assert_eq!(load_recents(Some(&user)), updated);
        let leftovers: Vec<_> = fs::read_dir(&user)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(&format!(".{RECENTS_FILE}.")))
            .collect();
        assert!(leftovers.is_empty(), "temporary files left: {leftovers:?}");
    }

    #[test]
    fn failed_atomic_save_keeps_the_old_state() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user");
        fs::create_dir_all(&user).unwrap();
        let path = user.join(RECENTS_FILE);
        fs::write(&path, "/old/one\t1\n").unwrap();
        // A directory or symlink at the destination is refused without
        // touching its target.
        let real_dir = dir.path().join("real-dir");
        fs::create_dir(&real_dir).unwrap();
        let dir_target = user.join("dir-target");
        std::os::unix::fs::symlink(&real_dir, &dir_target).unwrap();
        assert!(try_save_recents(&dir_target, &[]).is_err());
        assert!(
            fs::symlink_metadata(&dir_target)
                .unwrap()
                .file_type()
                .is_symlink()
        );

        if is_root() {
            // Root can write into a read-only directory; the type checks above
            // still cover refusal and no data is lost.
            return;
        }
        fs::set_permissions(&user, fs::Permissions::from_mode(0o555)).unwrap();
        let result = try_save_recents(
            &path,
            &[Recent {
                path: PathBuf::from("/new/two"),
                opened: 2,
            }],
        );
        fs::set_permissions(&user, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "/old/one\t1\n");
        let leftovers: Vec<_> = fs::read_dir(&user)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(&format!(".{RECENTS_FILE}.")))
            .collect();
        assert!(leftovers.is_empty(), "temporary files left: {leftovers:?}");
    }

    fn is_root() -> bool {
        fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|status| {
                status
                    .lines()
                    .find_map(|line| line.strip_prefix("Uid:"))
                    .and_then(|rest| rest.split_whitespace().next())
                    .map(|uid| uid == "0")
            })
            .unwrap_or(false)
    }
}
