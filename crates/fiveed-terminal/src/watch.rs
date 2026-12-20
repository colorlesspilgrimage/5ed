//! Report text files that a program finishes writing under its directory.
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use std::{
    collections::{HashMap, VecDeque},
    ffi::OsStr,
    fs,
    io::{self, Read},
    mem::MaybeUninit,
    os::{fd::OwnedFd, unix::ffi::OsStrExt, unix::fs::OpenOptionsExt},
    path::{Path, PathBuf},
};

const MAX_DIRS: usize = 4096;
const MAX_DEPTH: usize = 32;
const MAX_FILE_SIZE: u64 = 2 * 1024 * 1024;
/// A directory can hold an unbounded number of files; only this many
/// finished files are queued for opening before the watcher reports truncation.
const MAX_PENDING: usize = 1024;
/// Bound the directory entries one add/drain pass inspects, so a huge tree or
/// event burst cannot keep the watch thread busy indefinitely.
const MAX_SCAN_ENTRIES: usize = 65_536;

/// Dot directories, `node_modules` and `__pycache__` are not watched.
fn skip_dir(name: &OsStr) -> bool {
    let name = name.as_bytes();
    name.starts_with(b".") || name == b"node_modules" || name == b"__pycache__"
}

/// A regular file of at most 2 MiB with no NUL byte in its first 8 KiB.
/// Names that start with `.` or end with `~` are left out.
pub fn is_text_file(path: &Path) -> bool {
    let Some(name) = path.file_name().map(OsStr::as_bytes) else {
        return false;
    };
    if name.starts_with(b".") || name.ends_with(b"~") {
        return false;
    }
    let Ok(file) = fs::OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)
    else {
        return false;
    };
    match file.metadata() {
        Ok(m) if m.is_file() && m.len() <= MAX_FILE_SIZE => {}
        _ => return false,
    }
    let mut head = Vec::with_capacity(8192);
    if Read::take(&file, 8192).read_to_end(&mut head).is_err() {
        return false;
    }
    !head.contains(&0)
}

pub struct DirWatch {
    fd: OwnedFd,
    dirs: HashMap<i32, (PathBuf, usize)>,
    pending: VecDeque<PathBuf>,
    buf: Box<[MaybeUninit<u8>]>,
    /// More than 4096 directories: some are not watched.
    pub truncated: bool,
}

impl DirWatch {
    pub fn open(root: &Path) -> io::Result<Self> {
        let fd = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
        let mut watch = Self {
            fd,
            dirs: HashMap::new(),
            pending: VecDeque::new(),
            buf: vec![MaybeUninit::uninit(); 16384].into_boxed_slice(),
            truncated: false,
        };
        watch.add(root.to_owned(), 0, false);
        if watch.dirs.is_empty() {
            return Err(io::Error::other("Cannot watch the directory"));
        }
        Ok(watch)
    }

    /// Watch `root` and the directories below it. Files already in a
    /// directory that appeared after the watch started are reported too,
    /// since they may have been written before the new watch was added.
    fn add(&mut self, root: PathBuf, depth: usize, report_files: bool) {
        let mut inspected = 0usize;
        self.add_with_budget(root, depth, report_files, &mut inspected);
    }

    fn add_with_budget(
        &mut self,
        root: PathBuf,
        depth: usize,
        report_files: bool,
        inspected: &mut usize,
    ) {
        let mut stack = vec![(root, depth)];
        while let Some((dir, depth)) = stack.pop() {
            if self.dirs.len() >= MAX_DIRS {
                self.truncated = true;
                return;
            }
            let flags = WatchFlags::CLOSE_WRITE
                | WatchFlags::MOVED_TO
                | WatchFlags::CREATE
                | WatchFlags::ONLYDIR
                | WatchFlags::DONT_FOLLOW;
            let Ok(wd) = inotify::add_watch(&self.fd, &dir, flags) else {
                continue;
            };
            if self.dirs.insert(wd, (dir.clone(), depth)).is_some() {
                continue;
            }
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                if *inspected >= MAX_SCAN_ENTRIES {
                    self.truncated = true;
                    return;
                }
                *inspected += 1;
                let Ok(ty) = entry.file_type() else { continue };
                let path = entry.path();
                if ty.is_dir() {
                    if !skip_dir(&entry.file_name()) && depth < MAX_DEPTH {
                        if self.dirs.len() + stack.len() >= MAX_DIRS {
                            self.truncated = true;
                        } else {
                            stack.push((path, depth + 1))
                        }
                    }
                } else if report_files {
                    if self.pending.len() >= MAX_PENDING {
                        self.truncated = true;
                        break;
                    }
                    if is_text_file(&path) {
                        self.pending.push_back(path)
                    }
                }
            }
        }
    }

    fn drain(&mut self) {
        let mut found = vec![];
        let mut reader = inotify::Reader::new(&self.fd, &mut self.buf);
        loop {
            let event = match reader.next() {
                Ok(event) => event,
                Err(rustix::io::Errno::INTR) => continue,
                Err(_) => break,
            };
            let Some(name) = event.file_name() else {
                continue;
            };
            found.push((
                event.wd(),
                event.events(),
                OsStr::from_bytes(name.to_bytes()).to_owned(),
            ));
        }
        let mut inspected = 0usize;
        for (wd, mask, name) in found {
            if inspected >= MAX_SCAN_ENTRIES {
                self.truncated = true;
                break;
            }
            inspected += 1;
            let Some((dir, depth)) = self.dirs.get(&wd) else {
                continue;
            };
            let (path, depth) = (dir.join(&name), *depth);
            if mask.contains(ReadFlags::ISDIR) {
                if mask.intersects(ReadFlags::CREATE | ReadFlags::MOVED_TO)
                    && !skip_dir(&name)
                    && depth < MAX_DEPTH
                {
                    self.add_with_budget(path, depth + 1, true, &mut inspected)
                }
            } else if mask.intersects(ReadFlags::CLOSE_WRITE | ReadFlags::MOVED_TO) {
                if self.pending.len() >= MAX_PENDING {
                    self.truncated = true;
                } else if is_text_file(&path) {
                    self.pending.push_back(path)
                }
            }
        }
    }

    /// The next text file that was written or moved into place, if any.
    pub fn next_file(&mut self) -> Option<PathBuf> {
        if self.pending.is_empty() {
            self.drain()
        }
        self.pending.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(w: &mut DirWatch) -> Vec<String> {
        let mut names: Vec<String> = std::iter::from_fn(|| w.next_file())
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn reports_written_and_renamed_text_files_only() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir(root.join("sub")).unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        fs::create_dir(root.join("node_modules")).unwrap();
        fs::write(root.join("before.txt"), "old").unwrap();
        let mut w = DirWatch::open(&root).unwrap();
        assert!(w.next_file().is_none(), "existing files are not reported");
        fs::write(root.join("new.rs"), "fn main() {}").unwrap();
        fs::write(root.join("sub/deep.c"), "int x;").unwrap();
        fs::write(root.join(".hidden"), "x").unwrap();
        fs::write(root.join("backup~"), "x").unwrap();
        fs::write(root.join("binary"), b"a\0b").unwrap();
        fs::write(root.join("big"), vec![b'a'; 3 * 1024 * 1024]).unwrap();
        fs::write(root.join(".git/HEAD"), "ref").unwrap();
        fs::write(root.join("node_modules/x.js"), "x").unwrap();
        // A rename across filesystems would copy, so stage in the same tree.
        let staging = root.join(".staging");
        fs::create_dir(&staging).unwrap();
        fs::write(staging.join("t"), "moved").unwrap();
        fs::rename(staging.join("t"), root.join("renamed.md")).unwrap();
        assert_eq!(collect(&mut w), ["deep.c", "new.rs", "renamed.md"]);
    }

    #[test]
    fn a_directory_with_too_many_files_is_bounded_and_reported() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let mut w = DirWatch::open(&root).unwrap();
        let made = root.join("flood");
        fs::create_dir(&made).unwrap();
        for i in 0..(MAX_PENDING + 64) {
            fs::write(made.join(format!("f{i}.txt")), "x").unwrap();
        }
        let mut count = 0usize;
        while w.next_file().is_some() {
            count += 1;
            assert!(count <= MAX_PENDING, "pending files exceeded the cap");
        }
        assert_eq!(count, MAX_PENDING);
        assert!(w.truncated);
    }

    #[test]
    fn the_directory_budget_is_checked_before_pushing_entries() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let mut w = DirWatch::open(&root).unwrap();
        let tree = root.join("tree");
        fs::create_dir(&tree).unwrap();
        fs::create_dir(tree.join("a")).unwrap();
        fs::create_dir(tree.join("b")).unwrap();
        // Fill the watch table up to one below the limit so adding `tree`
        // reaches it while its children are still pending.
        let mut fake = i32::MIN;
        while w.dirs.len() < MAX_DIRS - 1 {
            w.dirs.insert(fake, (PathBuf::from("/nonexistent"), 0));
            fake += 1;
        }
        w.add(tree, 0, false);
        assert!(w.truncated);
        assert_eq!(w.dirs.len(), MAX_DIRS);
    }

    #[test]
    fn scanning_entries_stops_at_the_budget() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let mut w = DirWatch::open(&root).unwrap();
        let tree = root.join("tree");
        fs::create_dir(&tree).unwrap();
        fs::create_dir(tree.join("a")).unwrap();
        fs::create_dir(tree.join("b")).unwrap();
        let mut inspected = MAX_SCAN_ENTRIES - 1;
        w.add_with_budget(tree, 0, false, &mut inspected);
        assert!(w.truncated);
        assert_eq!(inspected, MAX_SCAN_ENTRIES);
    }

    #[test]
    fn a_new_directory_is_watched_and_its_files_reported() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let mut w = DirWatch::open(&root).unwrap();
        fs::create_dir(root.join("made")).unwrap();
        fs::write(root.join("made/early.txt"), "a").unwrap();
        let first = collect(&mut w);
        fs::write(root.join("made/late.txt"), "b").unwrap();
        let mut all = first;
        all.extend(collect(&mut w));
        all.sort();
        all.dedup();
        assert_eq!(all, ["early.txt", "late.txt"]);
    }
}
