use super::{Buffer, View};
use rustix::fs::{self as sys, OFlags, XattrFlags};
use rustix::io::Errno;
use std::fs::{self, File, Metadata, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Largest file read into an editor buffer, including reloads. Keeps a huge
/// sparse or fast-growing file from exhausting memory before it is rejected.
pub const MAX_FILE_BYTES: u64 = 256 << 20;

/// Fingerprint of a regular file's identity, size and modification time.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Stamp {
    dev: u64,
    ino: u64,
    len: u64,
    sec: i64,
    nanos: i64,
}
impl Stamp {
    /// Stamp of a regular file, or `None` when metadata cannot be read or the
    /// path is not a regular file.
    pub fn read(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        meta.is_file().then(|| meta.into())
    }
}
impl From<Metadata> for Stamp {
    fn from(m: Metadata) -> Self {
        Self {
            dev: m.dev(),
            ino: m.ino(),
            len: m.len(),
            sec: m.mtime(),
            nanos: m.mtime_nsec(),
        }
    }
}

fn stamp(path: &Path) -> io::Result<Option<Stamp>> {
    match fs::metadata(path) {
        Ok(m) if m.is_file() => Ok(Some(m.into())),
        Ok(_) => Err(io::Error::other("expected a regular file")),
        Err(e) if e.kind() == io::ErrorKind::NotFound && !path.is_symlink() => Ok(None),
        Err(e) => Err(e),
    }
}

/// Spare capacity, which becomes the gap, so the first edits after a read do
/// not reallocate and fault in the whole storage again.
fn slack(len: usize) -> usize {
    (len / 8).clamp(4096, 1 << 20)
}

/// File contents read off the event thread, to be applied with
/// `Document::apply_read`.
pub struct DiskRead {
    path: PathBuf,
    data: Vec<u8>,
    stamp: Stamp,
}

pub fn read_disk(path: &Path) -> io::Result<DiskRead> {
    let (data, stamp) = read(path)?;
    Ok(DiskRead {
        path: path.to_owned(),
        data,
        stamp,
    })
}

fn read(path: &Path) -> io::Result<(Vec<u8>, Stamp)> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits() as i32)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::other("expected a regular file"));
    }
    let before = Stamp::from(meta);
    if before.len > MAX_FILE_BYTES {
        return Err(io::Error::other("file is too large"));
    }
    let mut data = Vec::new();
    let len = usize::try_from(before.len).map_err(io::Error::other)?;
    data.try_reserve_exact(len.saturating_add(slack(len)))
        .map_err(io::Error::other)?;
    (&file).take(MAX_FILE_BYTES + 1).read_to_end(&mut data)?;
    if data.len() as u64 > MAX_FILE_BYTES {
        return Err(io::Error::other("file is too large"));
    }
    if before != file.metadata()?.into() || before.len != data.len() as u64 {
        return Err(io::Error::other("file changed during read"));
    }
    Ok((data, before))
}

fn permissions(original: &File, pending: &File) -> io::Result<()> {
    let meta = original.metadata()?;
    let tmp = pending.metadata()?;
    if (tmp.uid(), tmp.gid()) != (meta.uid(), meta.gid()) {
        sys::fchown(
            pending,
            Some(sys::Uid::from_raw(meta.uid())),
            Some(sys::Gid::from_raw(meta.gid())),
        )?;
    }
    pending.set_permissions(Permissions::from_mode(meta.mode() & 0o777))?;
    const ACL: &str = "system.posix_acl_access";
    match sys::fgetxattr_query(original, ACL) {
        Ok(len) => {
            let mut acl = vec![0; len];
            if sys::fgetxattr(original, ACL, &mut acl[..])? != len {
                return Err(io::Error::other("access list changed"));
            }
            sys::fsetxattr(pending, ACL, &acl, XattrFlags::empty())?;
        }
        Err(Errno::NODATA | Errno::OPNOTSUPP) => match sys::fremovexattr(pending, ACL) {
            Ok(()) | Err(Errno::NODATA | Errno::OPNOTSUPP) => (),
            Err(e) => return Err(e.into()),
        },
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

static NEXT_DOCUMENT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn next_document_id() -> u64 {
    NEXT_DOCUMENT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

pub struct Document {
    id: u64,
    path: Option<PathBuf>,
    disk: Option<Stamp>,
    pub buffer: Buffer,
}

impl Document {
    pub fn scratch() -> Self {
        Self {
            id: next_document_id(),
            path: None,
            disk: None,
            buffer: Buffer::new(vec![]),
        }
    }
    /// Process-wide unique identity for this document instance, never reused.
    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    pub fn open(path: &Path) -> io::Result<Self> {
        let path = std::path::absolute(path)?;
        let (data, disk) = if stamp(&path)?.is_some() {
            let (data, s) = read(&path)?;
            (data, Some(s))
        } else {
            (vec![], None)
        };
        Ok(Self {
            id: next_document_id(),
            path: Some(path),
            disk,
            buffer: Buffer::new(data),
        })
    }
    /// Single reload policy shared by synchronous reloads, the poll check and
    /// background reads: a clean document accepts a disk state whose stamp
    /// differs from the one it last loaded; `force` overrides both checks.
    fn accepts(&self, disk: Option<Stamp>, force: bool) -> bool {
        force || (!self.buffer.is_dirty() && self.disk != disk)
    }
    fn apply_disk(&mut self, data: &[u8], stamp: Stamp, force: bool, views: &mut [View]) {
        self.buffer.reload(data, force, views);
        self.disk = Some(stamp);
    }
    pub fn reload(&mut self, force: bool, views: &mut [View]) -> io::Result<bool> {
        let Some(path) = self.path().map(Path::to_owned) else {
            return Ok(false);
        };
        if !force {
            // Keep the short-circuit order: a dirty buffer never stats the
            // file on an unforced reload.
            if self.buffer.is_dirty() || !self.accepts(stamp(&path)?, false) {
                return Ok(false);
            }
        }
        let (applied, data) = self.apply_read_inner(read_disk(&path)?, force, views);
        drop(data);
        Ok(applied)
    }
    /// Whether an unforced `reload` would read the file.
    pub fn needs_reload(&self) -> io::Result<bool> {
        let Some(path) = self.path() else {
            return Ok(false);
        };
        if self.buffer.is_dirty() {
            return Ok(false);
        }
        Ok(self.accepts(stamp(path)?, false))
    }
    /// Apply a read made by `read_disk` like an unforced `reload`, unless the
    /// document was renamed, edited or already reloaded in the meantime. The
    /// data comes back to be freed elsewhere; the flag says it was applied.
    pub fn apply_read(&mut self, read: DiskRead, views: &mut [View]) -> (bool, Vec<u8>) {
        self.apply_read_inner(read, false, views)
    }
    fn apply_read_inner(
        &mut self,
        read: DiskRead,
        force: bool,
        views: &mut [View],
    ) -> (bool, Vec<u8>) {
        let DiskRead { path, data, stamp } = read;
        if self.path() != Some(&path) || !self.accepts(Some(stamp), force) {
            return (false, data);
        }
        self.apply_disk(&data, stamp, force, views);
        (true, data)
    }
    // Use the directory entry itself. Never turn operations on a symlink
    // into a destructive operation on the file it points to.
    fn unchanged_entry(&self) -> io::Result<&Path> {
        let path = self
            .path()
            .ok_or_else(|| io::Error::other("No file path"))?;
        let entry = fs::symlink_metadata(path)?;
        if !entry.is_file() || Some(Stamp::from(entry)) != self.disk {
            return Err(io::Error::other("Expected an unchanged regular file"));
        }
        Ok(path)
    }
    pub fn rename(&mut self, target: &Path) -> io::Result<()> {
        let target = std::path::absolute(target)?;
        let source = self.unchanged_entry()?;
        sys::renameat_with(
            sys::CWD,
            source,
            sys::CWD,
            &target,
            sys::RenameFlags::NOREPLACE,
        )?;
        self.path = Some(target);
        Ok(())
    }
    pub fn delete(&mut self) -> io::Result<()> {
        fs::remove_file(self.unchanged_entry()?)?;
        self.path = None;
        self.disk = None;
        Ok(())
    }
    /// Shared validation for `save`: unchanged disk stamp, clean no-op, and
    /// the canonical target for an existing file.
    fn preflight(&self) -> io::Result<Option<(PathBuf, Option<Stamp>)>> {
        let path = self
            .path()
            .ok_or_else(|| io::Error::other("choose a file name first"))?;
        let current = stamp(path)?;
        if current.is_some() && current != self.disk {
            return Err(io::Error::other("file changed on disk"));
        }
        if current.is_some() && !self.buffer.is_dirty() {
            return Ok(None);
        }
        let target = if current.is_some() {
            path.canonicalize()?
        } else {
            path.to_owned()
        };
        Ok(Some((target, current)))
    }
    pub fn save(&mut self) -> io::Result<()> {
        let Some((target, current)) = self.preflight()? else {
            return Ok(());
        };
        self.persist(&target, current)
    }
    pub fn save_new(&mut self, path: &Path) -> io::Result<()> {
        let path = std::path::absolute(path)?;
        self.persist(&path, None)?;
        self.path = Some(path);
        Ok(())
    }
    fn persist(&mut self, target: &Path, current: Option<Stamp>) -> io::Result<()> {
        let parent = target
            .parent()
            .ok_or_else(|| io::Error::other("missing parent"))?;
        let mut builder = tempfile::Builder::new();
        builder.prefix(".5ed-save.");
        if current.is_none() {
            // A new file gets the mode that open(2) would give it under the
            // umask, not the private mode of a temporary file. An existing
            // file's owner, mode and access list are copied below.
            builder.permissions(Permissions::from_mode(0o666));
        }
        let mut tmp = builder.tempfile_in(parent)?;
        tmp.write_all(&self.buffer.storage[..self.buffer.gap.start])?;
        tmp.write_all(&self.buffer.storage[self.buffer.gap.end..])?;
        if let Some(expected) = current {
            let original = OpenOptions::new()
                .write(true)
                .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
                .open(target)?;
            if Stamp::from(original.metadata()?) != expected {
                return Err(io::Error::other("file changed during save"));
            }
            permissions(&original, tmp.as_file())?;
        }
        tmp.as_file().sync_all()?;
        let new = tmp.as_file().metadata()?.into();
        if current.is_some() {
            if stamp(target)? != current {
                return Err(io::Error::other("file changed during save"));
            }
            tmp.persist(target)?;
        } else {
            tmp.persist_noclobber(target)?;
        }
        // Make the new directory entry durable as well as the contents. The
        // file is already replaced, so a failure here cannot be reported as
        // a failed save.
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
        self.disk = Some(new);
        self.buffer.saved = self.buffer.state;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Edit;

    #[test]
    fn reads_leave_room_for_the_first_edits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        fs::write(&path, vec![b'a'; 100_000]).unwrap();
        let mut d = Document::open(&path).unwrap();
        let capacity = d.buffer.storage.capacity();
        assert!(capacity >= 100_000 + slack(100_000));
        for at in [0, 500, 99_000] {
            let edit = Edit {
                range: at..at,
                text: b"x",
            };
            d.buffer.edit(&[edit], &mut []).unwrap();
        }
        assert_eq!(d.buffer.storage.capacity(), capacity);
        assert_eq!(slack(0), 4096);
        assert_eq!(slack(usize::MAX), 1 << 20);
    }
}
