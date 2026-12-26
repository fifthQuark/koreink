// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading an update file packed as a zip archive (D89).
//!
//! A zip update holds the same files as a tar one: `update.toml`, `update.toml.sig` and the
//! packages. They may sit at the top of the archive or all inside one folder, as when a folder is
//! zipped. A public key file (ending in `.pub`) may sit beside them, so the same zip can be used to
//! trust a test key by hand; it is skipped here and never trusted. Only stored and deflated files
//! are read; encrypted entries, links, nested folders and ZIP64 archives make it not an update.

use std::collections::BTreeMap;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use crate::{Contents, MANIFEST, MAX_ARCHIVE, MAX_MANIFEST, MAX_SIGNATURE, Problem, SIGNATURE};

/// The first bytes of a zip archive: a local file header.
pub const MAGIC: [u8; 4] = [0x50, 0x4b, 0x03, 0x04];
const END: u32 = 0x0605_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;
/// The end record is 22 bytes, followed by a comment of up to 65535 bytes.
const END_SEARCH: u64 = 22 + 65_535;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
const UNIX: u8 = 3;
const KEY_END: &str = ".pub"; // text-check: not for people (a file name ending)

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// One file named in the central directory.
struct Entry {
    name: String,
    method: u16,
    crc: u32,
    packed: u64,
    size: u64,
    offset: u64,
}

/// Where the central directory starts, and how many entries it has.
fn find_end(f: &mut (impl Read + Seek)) -> Result<(u64, u64, usize), Problem> {
    let len = f.seek(SeekFrom::End(0)).map_err(|_| Problem::Unreadable)?;
    if len > MAX_ARCHIVE {
        return Err(Problem::TooLarge);
    }
    let from = len.saturating_sub(END_SEARCH);
    f.seek(SeekFrom::Start(from))
        .map_err(|_| Problem::Unreadable)?;
    let mut tail = Vec::new();
    f.take(END_SEARCH)
        .read_to_end(&mut tail)
        .map_err(|_| Problem::Unreadable)?;
    let at = (0..tail.len().saturating_sub(21))
        .rev()
        .find(|&i| u32_at(&tail, i) == Some(END))
        .ok_or(Problem::NotAnUpdate)?;
    let disk = u16_at(&tail, at + 4).ok_or(Problem::NotAnUpdate)?;
    let start_disk = u16_at(&tail, at + 6).ok_or(Problem::NotAnUpdate)?;
    let here = u16_at(&tail, at + 8).ok_or(Problem::NotAnUpdate)?;
    let total = u16_at(&tail, at + 10).ok_or(Problem::NotAnUpdate)?;
    let size = u32_at(&tail, at + 12).ok_or(Problem::NotAnUpdate)?;
    let offset = u32_at(&tail, at + 16).ok_or(Problem::NotAnUpdate)?;
    // One disk only, and no ZIP64: an update is far smaller than 4 GiB.
    if disk != 0 || start_disk != 0 || here != total || total == u16::MAX || offset == u32::MAX {
        return Err(Problem::NotAnUpdate);
    }
    let end = u64::from(offset) + u64::from(size);
    if end > from + at as u64 {
        return Err(Problem::NotAnUpdate);
    }
    Ok((u64::from(offset), u64::from(size), usize::from(total)))
}

fn entries(f: &mut (impl Read + Seek)) -> Result<Vec<Entry>, Problem> {
    let (offset, size, total) = find_end(f)?;
    f.seek(SeekFrom::Start(offset))
        .map_err(|_| Problem::Unreadable)?;
    let mut dir = Vec::new();
    f.take(size)
        .read_to_end(&mut dir)
        .map_err(|_| Problem::Unreadable)?;
    let mut out = Vec::with_capacity(total.min(1024));
    let mut at = 0usize;
    for _ in 0..total {
        let bad = || Problem::NotAnUpdate;
        if u32_at(&dir, at) != Some(CENTRAL) {
            return Err(bad());
        }
        let made_on = *dir.get(at + 5).ok_or_else(bad)?;
        let flags = u16_at(&dir, at + 8).ok_or_else(bad)?;
        let method = u16_at(&dir, at + 10).ok_or_else(bad)?;
        let crc = u32_at(&dir, at + 16).ok_or_else(bad)?;
        let packed = u32_at(&dir, at + 20).ok_or_else(bad)?;
        let size = u32_at(&dir, at + 24).ok_or_else(bad)?;
        let name_len = usize::from(u16_at(&dir, at + 28).ok_or_else(bad)?);
        let extra_len = usize::from(u16_at(&dir, at + 30).ok_or_else(bad)?);
        let comment_len = usize::from(u16_at(&dir, at + 32).ok_or_else(bad)?);
        let outside = u32_at(&dir, at + 38).ok_or_else(bad)?;
        let local = u32_at(&dir, at + 42).ok_or_else(bad)?;
        let name = dir.get(at + 46..at + 46 + name_len).ok_or_else(bad)?;
        let name = std::str::from_utf8(name).map_err(|_| bad())?.to_owned();
        // Encrypted entries, and sizes too large for the plain fields, are not read.
        if flags & 1 != 0 || packed == u32::MAX || size == u32::MAX || local == u32::MAX {
            return Err(bad());
        }
        // A link or a device, as Unix tools mark it.
        if made_on == UNIX {
            let kind = (outside >> 16) & 0o170_000;
            if kind != 0 && kind != 0o100_000 && kind != 0o040_000 {
                return Err(bad());
            }
        }
        out.push(Entry {
            name,
            method,
            crc,
            packed: u64::from(packed),
            size: u64::from(size),
            offset: u64::from(local),
        });
        at += 46 + name_len + extra_len + comment_len;
    }
    Ok(out)
}

/// The plain names of the files, with the folder they all sit in taken off, or why they are not
/// an update. Folders and public keys give `None`.
fn plain_names(entries: &[Entry]) -> Result<Vec<Option<String>>, Problem> {
    let folder: Option<&str> = entries
        .iter()
        .find_map(|e| e.name.split_once('/').map(|(f, _)| f));
    if let Some(f) = folder
        && (f == "." || f == ".." || !crate::valid_word(f))
    {
        return Err(Problem::NotAnUpdate);
    }
    entries
        .iter()
        .map(|e| {
            let rest = match folder {
                Some(f) => e
                    .name
                    .strip_prefix(f)
                    .and_then(|r| r.strip_prefix('/'))
                    .ok_or(Problem::NotAnUpdate)?,
                None => e.name.as_str(),
            };
            if rest.is_empty() {
                // The folder itself.
                return Ok(None);
            }
            if rest.contains('/') || rest.contains('\\') || !crate::valid_word(rest) {
                return Err(Problem::NotAnUpdate);
            }
            if rest.ends_with(KEY_END) && rest != MANIFEST && rest != SIGNATURE {
                return Ok(None);
            }
            Ok(Some(rest.to_owned()))
        })
        .collect()
}

/// A reader of one entry's data, as stored, of `packed` bytes from `offset`.
fn data<'a, R: Read + Seek>(f: &'a mut R, e: &Entry) -> Result<io::Take<&'a mut R>, Problem> {
    f.seek(SeekFrom::Start(e.offset))
        .map_err(|_| Problem::Unreadable)?;
    let mut head = [0u8; 30];
    f.read_exact(&mut head).map_err(|_| Problem::NotAnUpdate)?;
    if u32_at(&head, 0) != Some(LOCAL) {
        return Err(Problem::NotAnUpdate);
    }
    let name_len = u64::from(u16_at(&head, 26).ok_or(Problem::NotAnUpdate)?);
    let extra_len = u64::from(u16_at(&head, 28).ok_or(Problem::NotAnUpdate)?);
    f.seek(SeekFrom::Current((name_len + extra_len) as i64))
        .map_err(|_| Problem::NotAnUpdate)?;
    Ok(f.take(e.packed))
}

/// Read entry `e` through `use_it`, unpacked, and check its size and CRC-32. `use_it` returns
/// what it made of the bytes and how many it read.
fn unpack<T>(
    f: &mut (impl Read + Seek),
    e: &Entry,
    use_it: impl FnOnce(&mut dyn Read) -> Result<(T, u64), Problem>,
) -> Result<T, Problem> {
    let raw = data(f, e)?;
    let mut crc = flate2::CrcReader::new(match e.method {
        STORED => Box::new(raw) as Box<dyn Read + '_>,
        DEFLATED => Box::new(flate2::read::DeflateDecoder::new(raw)),
        _ => return Err(Problem::NotAnUpdate),
    });
    let (got, n) = {
        let mut limited = (&mut crc).take(e.size + 1);
        use_it(&mut limited)?
    };
    if n != e.size || crc.crc().sum() != e.crc {
        return Err(Problem::NotAnUpdate);
    }
    Ok(got)
}

/// Read a zip update file, as [`crate::read`] reads a tar one.
pub fn read(f: &mut (impl Read + Seek), unpack_to: Option<&Path>) -> Result<Contents, Problem> {
    let list = entries(f)?;
    let names = plain_names(&list)?;
    let mut contents = Contents {
        files: BTreeMap::new(),
        ..Contents::default()
    };
    let mut total = 0u64;
    for (e, name) in list.iter().zip(names) {
        let Some(name) = name else { continue };
        total = total.saturating_add(e.size);
        if total > MAX_ARCHIVE {
            return Err(Problem::TooLarge);
        }
        if name == MANIFEST || name == SIGNATURE {
            let limit = if name == MANIFEST {
                MAX_MANIFEST
            } else {
                MAX_SIGNATURE
            };
            if e.size > limit {
                return Err(Problem::NotAnUpdate);
            }
            let bytes = unpack(f, e, |r| {
                let mut b = Vec::new();
                r.read_to_end(&mut b).map_err(|_| Problem::NotAnUpdate)?;
                let n = b.len() as u64;
                Ok((b, n))
            })?;
            let slot = if name == MANIFEST {
                &mut contents.manifest
            } else {
                &mut contents.signature
            };
            if !slot.is_empty() {
                return Err(Problem::NotAnUpdate);
            }
            *slot = bytes;
            continue;
        }
        if contents.files.contains_key(&name) {
            return Err(Problem::NotAnUpdate);
        }
        let mut out = match unpack_to {
            Some(dir) => Some(
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(dir.join(&name))
                    .map_err(|e| crate::write_problem(&e))?,
            ),
            None => None,
        };
        let writing = out.is_some();
        let got = unpack(f, e, |r| {
            let got = crate::hash_copy(r, out.as_mut()).map_err(|err| {
                if writing {
                    crate::write_problem(&err)
                } else {
                    Problem::NotAnUpdate
                }
            })?;
            Ok((got.0, got.1))
        })?;
        contents.files.insert(name, (got, e.size));
    }
    if contents.manifest.is_empty() {
        return Err(Problem::NotAnUpdate);
    }
    Ok(contents)
}
