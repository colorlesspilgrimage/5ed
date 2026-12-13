use super::{Buffer, View};
use rustix::fs::{self as sys, OFlags, XattrFlags};
use rustix::io::Errno;
use std::fs::{self, File, Metadata, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

#[derive(PartialEq, Eq, Clone, Copy)]
struct Stamp {
    dev: u64,
    ino: u64,
    len: u64,
    sec: i64,
    nanos: i64,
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

fn read(path: &Path) -> io::Result<(Vec<u8>, Stamp)> {
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits() as i32)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::other("expected a regular file"));
    }
    let before = Stamp::from(meta);
    let mut data = Vec::new();
    data.try_reserve_exact(usize::try_from(before.len).map_err(io::Error::other)?)
        .map_err(io::Error::other)?;
    file.read_to_end(&mut data)?;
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

pub struct Document {
    path: Option<PathBuf>,
    disk: Option<Stamp>,
    pub buffer: Buffer,
}

impl Document {
    pub fn scratch() -> Self {
        Self {
            path: None,
            disk: None,
            buffer: Buffer::new(vec![]),
        }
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
            path: Some(path),
            disk,
            buffer: Buffer::new(data),
        })
    }
    pub fn reload(&mut self, force: bool, views: &mut [View]) -> io::Result<bool> {
        let Some(path) = self.path() else {
            return Ok(false);
        };
        if !force && (self.buffer.is_dirty() || stamp(path)? == self.disk) {
            return Ok(false);
        }
        let (data, s) = read(path)?;
        self.buffer.reload(&data, force, views);
        self.disk = Some(s);
        Ok(true)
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
    pub fn save(&mut self) -> io::Result<()> {
        let path = self
            .path()
            .ok_or_else(|| io::Error::other("choose a file name first"))?;
        let current = stamp(path)?;
        if current.is_some() && current != self.disk {
            return Err(io::Error::other("file changed on disk"));
        }
        if current.is_some() && !self.buffer.is_dirty() {
            return Ok(());
        }
        let target = if current.is_some() {
            path.canonicalize()?
        } else {
            path.to_owned()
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
        self.disk = Some(new);
        self.buffer.saved = self.buffer.state;
        // Make the new directory entry durable as well as the contents. The
        // file is already replaced, so a failure here cannot be reported as
        // a failed save.
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
        Ok(())
    }
}
