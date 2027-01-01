// SPDX-License-Identifier: MIT OR Apache-2.0
//! Unpacking a plugin package made as a `.zip` (D93), with the same rules as a tar
//! (`install`): only plain files and folders with plain names, nothing outside the folder, no
//! links or devices, at most [`MAX_UNPACKED`] bytes and [`MAX_ENTRIES`] entries. Only stored and
//! deflated entries are read; encrypted entries, archives over several disks and ZIP64 are
//! refused. Every file's size and CRC-32 are checked as it is written, so an archive that lies
//! about its sizes stops at the size it gave.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::install::{InstallError, MAX_ENTRIES, MAX_UNPACKED, io, make_runnable};

const END: u32 = 0x0605_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;
/// The end record is 22 bytes, followed by a comment of up to 65535 bytes.
const END_SEARCH: u64 = 22 + 65_535;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
/// "Made by" a Unix system: the top 16 bits of the outside attributes are the file's mode.
const UNIX: u8 = 3;
const TYPE_MASK: u32 = 0o170_000;
const REGULAR: u32 = 0o100_000;
const FOLDER: u32 = 0o040_000;

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// One entry from the central directory.
#[derive(Debug)]
struct Entry {
    /// Where it goes, under the folder unpacked into.
    path: PathBuf,
    folder: bool,
    runs: bool,
    method: u16,
    crc: u32,
    packed: u64,
    size: u64,
    local: u64,
}

const fn bad() -> InstallError {
    InstallError::NotAPlugin
}

/// Where the central directory starts, its length, and how many entries it has.
fn find_end(f: &mut (impl Read + Seek)) -> Result<(u64, u64, usize), InstallError> {
    let len = f
        .seek(SeekFrom::End(0))
        .map_err(|_| InstallError::Unreadable)?;
    // A package is never larger packed than unpacked, give or take its headers.
    if len > MAX_UNPACKED + END_SEARCH {
        return Err(InstallError::TooLarge);
    }
    let from = len.saturating_sub(END_SEARCH);
    f.seek(SeekFrom::Start(from))
        .map_err(|_| InstallError::Unreadable)?;
    let mut tail = Vec::new();
    f.take(END_SEARCH)
        .read_to_end(&mut tail)
        .map_err(|_| InstallError::Unreadable)?;
    let at = (0..tail.len().saturating_sub(21))
        .rev()
        .find(|&i| u32_at(&tail, i) == Some(END))
        .ok_or_else(bad)?;
    let disk = u16_at(&tail, at + 4).ok_or_else(bad)?;
    let start_disk = u16_at(&tail, at + 6).ok_or_else(bad)?;
    let here = u16_at(&tail, at + 8).ok_or_else(bad)?;
    let total = u16_at(&tail, at + 10).ok_or_else(bad)?;
    let size = u32_at(&tail, at + 12).ok_or_else(bad)?;
    let offset = u32_at(&tail, at + 16).ok_or_else(bad)?;
    if disk != 0 || start_disk != 0 || here != total || total == u16::MAX || offset == u32::MAX {
        return Err(bad());
    }
    if usize::from(total) > MAX_ENTRIES {
        return Err(InstallError::TooLarge);
    }
    let end_at = from + at as u64;
    if u64::from(offset) + u64::from(size) > end_at {
        return Err(bad());
    }
    Ok((u64::from(offset), u64::from(size), usize::from(total)))
}

/// The path an entry's name stands for, or why it is refused: no absolute names, no `..`, no
/// backslashes or control characters, nothing empty between slashes.
pub(crate) fn plain_path(name: &str) -> Result<(PathBuf, bool), InstallError> {
    let folder = name.ends_with('/');
    let name = name.strip_suffix('/').unwrap_or(name);
    if name.starts_with('/') || name.contains('\\') || name.chars().any(char::is_control) {
        return Err(bad());
    }
    let mut path = PathBuf::new();
    for part in name.split('/') {
        match part {
            "" if name.is_empty() => {}
            "" | ".." => return Err(bad()),
            "." => {}
            p => path.push(p),
        }
    }
    Ok((path, folder))
}

fn entries(f: &mut (impl Read + Seek)) -> Result<Vec<Entry>, InstallError> {
    let (offset, size, total) = find_end(f)?;
    f.seek(SeekFrom::Start(offset))
        .map_err(|_| InstallError::Unreadable)?;
    let mut dir = Vec::new();
    f.take(size)
        .read_to_end(&mut dir)
        .map_err(|_| InstallError::Unreadable)?;
    let mut out = Vec::with_capacity(total);
    let mut at = 0usize;
    let mut sum = 0u64;
    for _ in 0..total {
        if u32_at(&dir, at) != Some(CENTRAL) {
            return Err(bad());
        }
        let made_on = *dir.get(at + 5).ok_or_else(bad)?;
        let flags = u16_at(&dir, at + 8).ok_or_else(bad)?;
        let method = u16_at(&dir, at + 10).ok_or_else(bad)?;
        let crc = u32_at(&dir, at + 16).ok_or_else(bad)?;
        let packed = u32_at(&dir, at + 20).ok_or_else(bad)?;
        let unpacked = u32_at(&dir, at + 24).ok_or_else(bad)?;
        let name_len = usize::from(u16_at(&dir, at + 28).ok_or_else(bad)?);
        let extra_len = usize::from(u16_at(&dir, at + 30).ok_or_else(bad)?);
        let comment_len = usize::from(u16_at(&dir, at + 32).ok_or_else(bad)?);
        let outside = u32_at(&dir, at + 38).ok_or_else(bad)?;
        let local = u32_at(&dir, at + 42).ok_or_else(bad)?;
        let name = dir.get(at + 46..at + 46 + name_len).ok_or_else(bad)?;
        let name = std::str::from_utf8(name).map_err(|_| bad())?;
        // Encrypted entries and ZIP64 sizes are not read.
        if flags & 1 != 0 || packed == u32::MAX || unpacked == u32::MAX || local == u32::MAX {
            return Err(bad());
        }
        let (path, mut folder) = plain_path(name)?;
        let mut runs = false;
        if made_on == UNIX {
            let mode = outside >> 16;
            match mode & TYPE_MASK {
                0 | REGULAR => runs = mode & 0o111 != 0,
                FOLDER => folder = true,
                // A link, a device or a pipe.
                _ => return Err(bad()),
            }
        }
        if !folder && method != STORED && method != DEFLATED {
            return Err(bad());
        }
        sum = sum.saturating_add(u64::from(unpacked));
        if sum > MAX_UNPACKED {
            return Err(InstallError::TooLarge);
        }
        out.push(Entry {
            path,
            folder,
            runs,
            method,
            crc,
            packed: u64::from(packed),
            size: u64::from(unpacked),
            local: u64::from(local),
        });
        at += 46 + name_len + extra_len + comment_len;
    }
    Ok(out)
}

/// Write entry `e`'s file to `dest`, checking its size and CRC-32.
fn write(f: &mut (impl Read + Seek), e: &Entry, dest: &Path) -> Result<(), InstallError> {
    f.seek(SeekFrom::Start(e.local))
        .map_err(|_| InstallError::Unreadable)?;
    let mut head = [0u8; 30];
    f.read_exact(&mut head).map_err(|_| bad())?;
    if u32_at(&head, 0) != Some(LOCAL) {
        return Err(bad());
    }
    let skip = u64::from(u16_at(&head, 26).ok_or_else(bad)?)
        + u64::from(u16_at(&head, 28).ok_or_else(bad)?);
    f.seek(SeekFrom::Current(i64::try_from(skip).map_err(|_| bad())?))
        .map_err(|_| bad())?;
    let raw = f.take(e.packed);
    let reader: Box<dyn Read + '_> = match e.method {
        STORED => Box::new(raw),
        DEFLATED => Box::new(flate2::read::DeflateDecoder::new(raw)),
        _ => return Err(bad()),
    };
    let mut crc = flate2::CrcReader::new(reader);
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .map_err(|err| {
            if err.kind() == std::io::ErrorKind::AlreadyExists {
                bad()
            } else {
                io(&err)
            }
        })?;
    let n = std::io::copy(&mut (&mut crc).take(e.size + 1), &mut out).map_err(|err| {
        if err.kind() == std::io::ErrorKind::InvalidInput
            || err.kind() == std::io::ErrorKind::InvalidData
            || err.kind() == std::io::ErrorKind::UnexpectedEof
        {
            bad()
        } else {
            io(&err)
        }
    })?;
    if n != e.size || crc.crc().sum() != e.crc {
        return Err(bad());
    }
    Ok(())
}

/// Unpack the zip `f` into `to`, an empty folder.
pub fn unpack(f: &mut (impl Read + Seek), to: &Path) -> Result<(), InstallError> {
    let list = entries(f)?;
    for e in &list {
        if e.path.as_os_str().is_empty() {
            continue;
        }
        let dest = to.join(&e.path);
        if e.folder {
            std::fs::create_dir_all(&dest).map_err(|err| io(&err))?;
            continue;
        }
        if let Some(d) = dest.parent() {
            std::fs::create_dir_all(d).map_err(|err| {
                // A file where a folder should be: two entries that disagree.
                if err.kind() == std::io::ErrorKind::AlreadyExists
                    || err.kind() == std::io::ErrorKind::NotADirectory
                {
                    bad()
                } else {
                    io(&err)
                }
            })?;
        }
        write(f, e, &dest)?;
        if e.runs {
            make_runnable(&dest);
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use std::io::Write;

    /// One entry for [`make`].
    pub(crate) struct Item<'a> {
        pub name: &'a str,
        pub data: &'a [u8],
        /// Unix mode, or `None` for an archive made elsewhere.
        pub mode: Option<u32>,
        pub deflate: bool,
        pub flags: u16,
        /// Size written in the headers in place of the real one.
        pub claim: Option<u32>,
    }

    impl<'a> Item<'a> {
        pub(crate) fn file(name: &'a str, data: &'a [u8]) -> Item<'a> {
            Item {
                name,
                data,
                mode: Some(0o100_644),
                deflate: true,
                flags: 0,
                claim: None,
            }
        }
    }

    /// A zip archive of `items`.
    pub(crate) fn make(items: &[Item<'_>]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for it in items {
            let packed = if it.deflate {
                let mut e =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                e.write_all(it.data).unwrap();
                e.finish().unwrap()
            } else {
                it.data.to_vec()
            };
            let mut crc = flate2::Crc::new();
            crc.update(it.data);
            let method: u16 = if it.deflate { DEFLATED } else { STORED };
            let size = it.claim.unwrap_or(it.data.len() as u32);
            let local = out.len() as u32;
            out.extend_from_slice(&LOCAL.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&it.flags.to_le_bytes());
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&[0; 4]);
            out.extend_from_slice(&crc.sum().to_le_bytes());
            out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&(it.name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(it.name.as_bytes());
            out.extend_from_slice(&packed);
            central.extend_from_slice(&CENTRAL.to_le_bytes());
            central.push(20);
            central.push(if it.mode.is_some() { UNIX } else { 0 });
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&it.flags.to_le_bytes());
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&[0; 4]);
            central.extend_from_slice(&crc.sum().to_le_bytes());
            central.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&(it.name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0; 8]);
            central.extend_from_slice(&(it.mode.unwrap_or(0) << 16).to_le_bytes());
            central.extend_from_slice(&local.to_le_bytes());
            central.extend_from_slice(it.name.as_bytes());
        }
        let at = out.len() as u32;
        let n = items.len() as u16;
        out.extend_from_slice(&central);
        out.extend_from_slice(&END.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&n.to_le_bytes());
        out.extend_from_slice(&n.to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&at.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn names_are_plain() {
        assert_eq!(plain_path("a/./b").unwrap(), (PathBuf::from("a/b"), false));
        assert_eq!(plain_path("a/").unwrap(), (PathBuf::from("a"), true));
        for name in ["../x", "a/../../x", "/etc/x", "a\\..\\x", "a//b", "a/\u{7}"] {
            assert_eq!(plain_path(name), Err(InstallError::NotAPlugin), "{name}");
        }
    }
}
