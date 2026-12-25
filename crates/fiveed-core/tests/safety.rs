//! File safety: saves replace files atomically, keep metadata and links,
//! refuse to overwrite external changes and never leave temporary files.
use fiveed_core::*;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::Path;

fn insert(d: &mut Document, at: usize, text: &[u8]) {
    d.buffer
        .edit(
            &[Edit {
                range: at..at,
                text,
            }],
            &mut [],
        )
        .unwrap();
}
fn leftovers(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".5ed-save."))
        .collect()
}
fn status(key: &str) -> String {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with(key)).unwrap();
    line[key.len()..]
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned()
}
fn is_root() -> bool {
    status("Uid:") == "0"
}

#[test]
fn save_replaces_the_inode_and_leaves_no_temporary_files() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("f.c");
    fs::write(&p, b"old").unwrap();
    let before = fs::metadata(&p).unwrap().ino();
    let mut d = Document::open(&p).unwrap();
    insert(&mut d, 3, b" new");
    d.save().unwrap();
    assert_eq!(fs::read(&p).unwrap(), b"old new");
    assert_ne!(
        fs::metadata(&p).unwrap().ino(),
        before,
        "save must not write in place"
    );
    assert!(leftovers(dir.path()).is_empty());
    // Saving a clean buffer does not touch the file.
    let stamp = fs::metadata(&p).unwrap().ino();
    d.save().unwrap();
    assert_eq!(fs::metadata(&p).unwrap().ino(), stamp);
}

#[test]
fn failed_saves_keep_the_original_and_clean_up() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("f");
    fs::write(&p, b"original").unwrap();
    let mut d = Document::open(&p).unwrap();
    insert(&mut d, 0, b"mine ");
    // Changed on disk: refuse.
    fs::write(&p, b"theirs").unwrap();
    assert!(d.save().is_err());
    assert_eq!(fs::read(&p).unwrap(), b"theirs");
    assert!(d.buffer.is_dirty());
    // Replaced by a directory: refuse without touching it.
    fs::remove_file(&p).unwrap();
    fs::create_dir(&p).unwrap();
    assert!(d.save().is_err());
    assert!(p.is_dir());
    fs::remove_dir(&p).unwrap();
    // Parent directory gone: an error, not a crash, and edits stay.
    let sub = dir.path().join("sub");
    fs::create_dir(&sub).unwrap();
    let q = sub.join("g");
    fs::write(&q, b"x").unwrap();
    let mut e = Document::open(&q).unwrap();
    insert(&mut e, 0, b"y");
    fs::remove_dir_all(&sub).unwrap();
    assert!(e.save().is_err());
    assert!(e.buffer.is_dirty());
    assert_eq!(&*e.buffer.bytes(), b"yx");
    assert!(leftovers(dir.path()).is_empty());
}

#[test]
fn unwritable_targets_fail_without_data_loss() {
    if is_root() {
        eprintln!("skipped: root bypasses file permissions");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ro");
    fs::write(&p, b"keep").unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o444)).unwrap();
    let mut d = Document::open(&p).unwrap();
    insert(&mut d, 0, b"lost? ");
    assert!(d.save().is_err());
    assert_eq!(fs::read(&p).unwrap(), b"keep");
    assert!(leftovers(dir.path()).is_empty());
    fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
    let locked = dir.path().join("locked");
    fs::create_dir(&locked).unwrap();
    let q = locked.join("f");
    fs::write(&q, b"keep").unwrap();
    let mut e = Document::open(&q).unwrap();
    insert(&mut e, 0, b"x");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    assert!(e.save().is_err());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(fs::read(&q).unwrap(), b"keep");
    assert!(leftovers(&locked).is_empty());
}

#[test]
fn saves_keep_mode_and_new_files_follow_the_umask() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("script.sh");
    fs::write(&p, b"#!/bin/sh\n").unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o741)).unwrap();
    let mut d = Document::open(&p).unwrap();
    insert(&mut d, 10, b"true\n");
    d.save().unwrap();
    assert_eq!(fs::metadata(&p).unwrap().mode() & 0o7777, 0o741);

    // A new file gets the same mode a shell redirection would create.
    let umask = u32::from_str_radix(&status("Umask:"), 8).unwrap();
    let expected = 0o666 & !umask;
    let fresh = dir.path().join("fresh");
    let mut n = Document::open(&fresh).unwrap();
    insert(&mut n, 0, b"x");
    n.save().unwrap();
    assert_eq!(fs::metadata(&fresh).unwrap().mode() & 0o777, expected);
    let mut s = Document::scratch();
    insert(&mut s, 0, b"y");
    let named = dir.path().join("named");
    s.save_new(&named).unwrap();
    assert_eq!(fs::metadata(&named).unwrap().mode() & 0o777, expected);
}

#[test]
fn links_are_kept_and_never_followed_destructively() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    let link = dir.path().join("link");
    fs::write(&real, b"abc").unwrap();
    symlink("real", &link).unwrap();
    let mut d = Document::open(&link).unwrap();
    insert(&mut d, 3, b"d");
    d.save().unwrap();
    assert!(link.is_symlink());
    assert_eq!(fs::read(&real).unwrap(), b"abcd");
    // Rename and delete act on the directory entry, which is a link here.
    assert!(d.rename(&dir.path().join("moved")).is_err());
    assert!(d.delete().is_err());
    assert!(real.is_file() && link.is_symlink());
    // A dangling link is not silently replaced by a regular file.
    let dangling = dir.path().join("dangling");
    symlink("nowhere/file", &dangling).unwrap();
    assert!(Document::open(&dangling).is_err());
    assert!(leftovers(dir.path()).is_empty());
}

#[test]
fn special_files_are_refused_without_blocking() {
    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("fifo");
    rustix::fs::mknodat(
        rustix::fs::CWD,
        &fifo,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
    assert!(Document::open(&fifo).is_err());
    let real = dir.path().join("real");
    fs::write(&real, b"x").unwrap();
    let mut d = Document::open(&real).unwrap();
    insert(&mut d, 0, b"y");
    fs::remove_file(&real).unwrap();
    symlink(&fifo, &real).unwrap();
    assert!(d.save().is_err());
    assert!(d.reload(true, &mut []).is_err());
    assert_eq!(&*d.buffer.bytes(), b"yx");
}

#[test]
fn reload_follows_truncation_replacement_deletion_and_binary_data() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("f");
    fs::write(&p, b"line one\nline two\n").unwrap();
    let mut d = Document::open(&p).unwrap();
    let mut views = [View {
        cursor: 14,
        mark: Some(18),
    }];
    // Truncated in place.
    fs::OpenOptions::new()
        .write(true)
        .open(&p)
        .unwrap()
        .set_len(4)
        .unwrap();
    assert!(d.reload(false, &mut views).unwrap());
    assert_eq!(&*d.buffer.bytes(), b"line");
    assert!(views[0].cursor <= 4 && views[0].mark.unwrap() <= 4);
    // Replaced by a new inode with binary content.
    let tmp = dir.path().join("t");
    fs::write(&tmp, b"\0\xff\r\x80").unwrap();
    fs::rename(&tmp, &p).unwrap();
    assert!(d.reload(false, &mut views).unwrap());
    assert_eq!(&*d.buffer.bytes(), b"\0\xff\r\x80");
    // Deleted: the buffer stays, then follows the file when it returns.
    fs::remove_file(&p).unwrap();
    assert!(d.reload(false, &mut views).is_err());
    assert_eq!(&*d.buffer.bytes(), b"\0\xff\r\x80");
    fs::write(&p, b"back").unwrap();
    assert!(d.reload(false, &mut views).unwrap());
    assert_eq!(&*d.buffer.bytes(), b"back");
    // Each reload is one undoable step and the buffer counts as clean.
    assert!(!d.buffer.is_dirty());
    assert!(d.buffer.undo(&mut views));
    assert_eq!(&*d.buffer.bytes(), b"\0\xff\r\x80");
}

#[test]
fn line_endings_and_raw_bytes_round_trip_byte_exact() {
    let dir = tempfile::tempdir().unwrap();
    let samples: [&[u8]; 5] = [
        b"a\r\nb\r\nc",
        b"a\nb\n",
        b"mixed\r\nlf\nlone\rcr\r\n",
        b"\0\xff\xfe\xc3\x28 invalid utf8\r",
        b"",
    ];
    for (i, sample) in samples.iter().enumerate() {
        let p = dir.path().join(format!("s{i}"));
        fs::write(&p, sample).unwrap();
        let mut d = Document::open(&p).unwrap();
        // An edit that is undone leaves the buffer clean, so force a write
        // of the identical bytes through a real edit pair.
        insert(&mut d, 0, b"!");
        d.buffer
            .edit(
                &[Edit {
                    range: 0..1,
                    text: b"",
                }],
                &mut [],
            )
            .unwrap();
        d.save().unwrap();
        assert_eq!(fs::read(&p).unwrap(), *sample, "sample {i}");
        let mut again = Document::open(&p).unwrap();
        assert_eq!(&*again.buffer.bytes(), *sample);
        assert!(!again.reload(false, &mut []).unwrap());
    }
}

#[test]
fn large_files_save_and_reload_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("big");
    let mut data = Vec::with_capacity(24 << 20);
    let mut x = 7u32;
    while data.len() < 24 << 20 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        data.push(if x.is_multiple_of(61) { b'\n' } else { x as u8 });
    }
    fs::write(&p, &data).unwrap();
    let mut d = Document::open(&p).unwrap();
    assert_eq!(d.buffer.len(), data.len());
    let mid = data.len() / 2;
    insert(&mut d, mid, b"<inserted>");
    d.save().unwrap();
    data.splice(mid..mid, b"<inserted>".iter().copied());
    assert!(fs::read(&p).unwrap() == data);
    assert!(leftovers(dir.path()).is_empty());
}

#[test]
fn background_read_applies_like_reload() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("f");
    fs::write(&p, b"one\ntwo\n").unwrap();
    let mut d = Document::open(&p).unwrap();
    assert!(!d.needs_reload().unwrap());
    let mut views = [View {
        cursor: 4,
        mark: None,
    }];
    fs::write(&p, b"one\nTWO\nthree\n").unwrap();
    assert!(d.needs_reload().unwrap());
    let read = std::thread::spawn({
        let p = p.clone();
        move || read_disk(&p)
    })
    .join()
    .unwrap()
    .unwrap();
    let (applied, data) = d.apply_read(read, &mut views);
    assert!(applied);
    assert_eq!(data, b"one\nTWO\nthree\n");
    assert_eq!(&*d.buffer.bytes(), b"one\nTWO\nthree\n");
    assert!(!d.buffer.is_dirty() && !d.needs_reload().unwrap());
    // A stale read of an already applied state changes nothing.
    let again = read_disk(&p).unwrap();
    assert!(!d.apply_read(again, &mut views).0);
    // Missing files are an error, as for reload.
    fs::remove_file(&p).unwrap();
    assert!(d.needs_reload().unwrap());
    assert!(read_disk(&p).is_err());
    assert!(!Document::scratch().needs_reload().unwrap());
    assert!(d.buffer.undo(&mut views));
    assert_eq!(&*d.buffer.bytes(), b"one\ntwo\n");
}

#[test]
fn background_read_is_discarded_after_edits_or_rename() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("f");
    fs::write(&p, b"abc").unwrap();
    let mut d = Document::open(&p).unwrap();
    fs::write(&p, b"abcdef").unwrap();
    let read = read_disk(&p).unwrap();
    insert(&mut d, 0, b"x");
    assert!(!d.needs_reload().unwrap());
    let (applied, data) = d.apply_read(read, &mut []);
    assert!(!applied);
    assert_eq!(data, b"abcdef");
    assert_eq!(&*d.buffer.bytes(), b"xabc");
    // The newer disk state stays detectable once the edit is saved over it.
    assert!(d.save().is_err());

    let q = dir.path().join("g");
    fs::write(&p, b"abc").unwrap();
    let mut d = Document::open(&p).unwrap();
    fs::write(&p, b"changed").unwrap();
    let read = read_disk(&p).unwrap();
    // Another file with its own state never takes the read.
    fs::write(&q, b"other").unwrap();
    let mut d2 = Document::open(&q).unwrap();
    let (applied, _) = d2.apply_read(read, &mut []);
    assert!(!applied);
    assert_eq!(&*d2.buffer.bytes(), b"other");
    // Renamed while the read was in flight.
    let read = read_disk(&p).unwrap();
    d.reload(true, &mut []).unwrap();
    d.rename(&dir.path().join("h")).unwrap();
    fs::write(dir.path().join("h"), b"newer").unwrap();
    let (applied, _) = d.apply_read(read, &mut []);
    assert!(!applied);
    assert_eq!(&*d.buffer.bytes(), b"changed");
    assert!(d.needs_reload().unwrap());
}

#[test]
fn background_save_matches_save_and_only_cleans_its_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("f");
    fs::write(&p, b"one\n").unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o640)).unwrap();
    let mut d = Document::open(&p).unwrap();
    insert(&mut d, 0, b"pre ");
    let save = d.prepare_save().unwrap().unwrap();
    let saved = std::thread::spawn(move || save_disk(save))
        .join()
        .unwrap()
        .unwrap();
    assert_eq!(saved.path(), p.as_path());
    assert!(d.apply_save(saved));
    assert!(!d.buffer.is_dirty());
    assert_eq!(fs::read(&p).unwrap(), b"pre one\n");
    assert_eq!(fs::metadata(&p).unwrap().mode() & 0o777, 0o640);
    assert!(d.prepare_save().unwrap().is_none());
    // Another write of the same clean file is skipped like sync save.
    assert!(leftovers(dir.path()).is_empty());
    // An edit after the snapshot stays dirty after applying the save.
    insert(&mut d, 0, b"a ");
    let save = d.prepare_save().unwrap().unwrap();
    insert(&mut d, 0, b"b ");
    let saved = save_disk(save).unwrap();
    assert!(d.apply_save(saved));
    assert_eq!(fs::read(&p).unwrap(), b"a pre one\n");
    assert!(d.buffer.is_dirty());
    assert_eq!(&*d.buffer.bytes(), b"b a pre one\n");
    // A save prepared from another document is never applied to this one.
    let other = Document::open(&p).unwrap();
    let saved = save_disk(other.prepare_save_new(&dir.path().join("g")).unwrap()).unwrap();
    assert!(!d.apply_save(saved));
    // External change between prepare and write fails cleanly.
    let mut e = Document::open(&p).unwrap();
    insert(&mut e, 0, b"edit ");
    let save = e.prepare_save().unwrap().unwrap();
    fs::write(&p, b"external").unwrap();
    assert!(save_disk(save).is_err());
    assert_eq!(fs::read(&p).unwrap(), b"external");
    assert!(leftovers(dir.path()).is_empty());
    // New files are persisted with no-clobber semantics.
    let mut scratch = Document::scratch();
    insert(&mut scratch, 0, b"fresh");
    let target = dir.path().join("new");
    let saved = save_disk(scratch.prepare_save_new(&target).unwrap()).unwrap();
    assert!(scratch.apply_save(saved));
    assert_eq!(scratch.path(), Some(target.as_path()));
    assert_eq!(fs::read(&target).unwrap(), b"fresh");
    let mut again = Document::scratch();
    insert(&mut again, 0, b"other");
    assert!(save_disk(again.prepare_save_new(&target).unwrap()).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"fresh");
    assert!(leftovers(dir.path()).is_empty());
}

#[test]
fn oversized_files_are_refused_before_reading_their_body() {
    let dir = tempfile::tempdir().unwrap();
    let huge = dir.path().join("huge");
    let f = fs::File::create(&huge).unwrap();
    // A sparse file whose metadata length is over the open cap.
    f.set_len(MAX_FILE_BYTES + 1).unwrap();
    drop(f);
    let start = std::time::Instant::now();
    let err = match Document::open(&huge) {
        Ok(_) => panic!("oversized file accepted"),
        Err(e) => e,
    };
    assert!(err.to_string().contains("too large"), "{err}");
    assert!(read_disk(&huge).is_err());
    assert!(start.elapsed() < std::time::Duration::from_secs(2));
    // A normal file under the cap still opens and reloads.
    let small = dir.path().join("small");
    fs::write(&small, b"ok").unwrap();
    let mut d = Document::open(&small).unwrap();
    assert_eq!(&*d.buffer.bytes(), b"ok");
    fs::write(&small, b"ok again").unwrap();
    assert!(d.reload(true, &mut []).unwrap());
    assert_eq!(&*d.buffer.bytes(), b"ok again");
}
