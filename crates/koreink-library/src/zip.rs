// SPDX-License-Identifier: MIT OR Apache-2.0
//! Just enough ZIP reading for EPUB and CBZ details: the central directory, and stored or
//! deflated entries, with size limits so a broken or hostile file cannot fill memory.

use std::io::{Read, Seek, SeekFrom};

/// Largest entry read into memory.
pub const MAX_ENTRY: u64 = 16 * 1024 * 1024;
/// Most entries looked at.
const MAX_ENTRIES: usize = 65_536;

/// Why a ZIP could not be read.
#[derive(Debug)]
pub enum ZipError {
    /// Reading the file failed.
    Io(std::io::Error),
    /// The file is not a ZIP, or is damaged.
    Broken(&'static str),
    /// No entry with that name.
    Missing,
    /// The entry is larger than [`MAX_ENTRY`] or uses an unknown compression.
    Unsupported,
}

impl std::fmt::Display for ZipError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ZipError::Io(e) => e.fmt(f),
            ZipError::Broken(why) => f.write_str(why),
            ZipError::Missing => f.write_str("no such entry"), // text-check: not for people
            ZipError::Unsupported => f.write_str("entry too large or compressed in an unknown way"), // text-check: not for people
        }
    }
}

impl std::error::Error for ZipError {}

impl From<std::io::Error> for ZipError {
    fn from(e: std::io::Error) -> Self {
        ZipError::Io(e)
    }
}

#[derive(Debug, Clone)]
struct Entry {
    name: String,
    method: u16,
    compressed: u64,
    size: u64,
    local: u64,
}

/// An open ZIP file.
#[derive(Debug)]
pub struct Zip<R> {
    file: R,
    entries: Vec<Entry>,
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

impl<R: Read + Seek> Zip<R> {
    /// Read the central directory.
    pub fn new(mut file: R) -> Result<Zip<R>, ZipError> {
        let len = file.seek(SeekFrom::End(0))?;
        // The end record is in the last 64 KiB + 22 bytes.
        let tail_len = len.min(65_557);
        file.seek(SeekFrom::Start(len - tail_len))?;
        let mut tail = vec![0u8; usize::try_from(tail_len).map_err(|_| ZipError::Broken("size"))?];
        file.read_exact(&mut tail)?;
        let end = (0..tail.len().saturating_sub(21))
            .rev()
            .find(|&i| tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
            .ok_or(ZipError::Broken("no end record"))?;
        let count = usize::from(u16_at(&tail, end + 10));
        let dir_size = u64::from(u32_at(&tail, end + 12));
        let dir_start = u64::from(u32_at(&tail, end + 16));
        if dir_start.checked_add(dir_size).is_none_or(|e| e > len) || dir_size > 64 * 1024 * 1024 {
            return Err(ZipError::Broken("directory outside the file"));
        }
        file.seek(SeekFrom::Start(dir_start))?;
        let mut dir = vec![0u8; usize::try_from(dir_size).map_err(|_| ZipError::Broken("size"))?];
        file.read_exact(&mut dir)?;
        let mut entries = Vec::new();
        let mut i = 0;
        while i + 46 <= dir.len() && entries.len() < count.min(MAX_ENTRIES) {
            if u32_at(&dir, i) != 0x0201_4b50 {
                return Err(ZipError::Broken("bad directory entry"));
            }
            let name_len = usize::from(u16_at(&dir, i + 28));
            let extra_len = usize::from(u16_at(&dir, i + 30));
            let comment_len = usize::from(u16_at(&dir, i + 32));
            let next = i + 46 + name_len + extra_len + comment_len;
            if next > dir.len() {
                return Err(ZipError::Broken("bad directory entry"));
            }
            entries.push(Entry {
                name: String::from_utf8_lossy(&dir[i + 46..i + 46 + name_len]).into_owned(),
                method: u16_at(&dir, i + 10),
                compressed: u64::from(u32_at(&dir, i + 20)),
                size: u64::from(u32_at(&dir, i + 24)),
                local: u64::from(u32_at(&dir, i + 42)),
            });
            i = next;
        }
        Ok(Zip { file, entries })
    }

    /// Names of all entries, in the file's order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.name.as_str())
    }

    /// The contents of the entry called `name`.
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, ZipError> {
        let e = self
            .entries
            .iter()
            .find(|e| e.name == name)
            .cloned()
            .ok_or(ZipError::Missing)?;
        if e.size > MAX_ENTRY || e.compressed > MAX_ENTRY {
            return Err(ZipError::Unsupported);
        }
        self.file.seek(SeekFrom::Start(e.local))?;
        let mut head = [0u8; 30];
        self.file.read_exact(&mut head)?;
        if u32_at(&head, 0) != 0x0403_4b50 {
            return Err(ZipError::Broken("bad local entry"));
        }
        let skip = i64::from(u16_at(&head, 26)) + i64::from(u16_at(&head, 28));
        self.file.seek(SeekFrom::Current(skip))?;
        let raw = (&mut self.file).take(e.compressed);
        let mut out = Vec::new();
        match e.method {
            0 => {
                raw.take(MAX_ENTRY).read_to_end(&mut out)?;
            }
            8 => {
                flate2::read::DeflateDecoder::new(raw)
                    .take(MAX_ENTRY + 1)
                    .read_to_end(&mut out)?;
                if out.len() as u64 > MAX_ENTRY {
                    return Err(ZipError::Unsupported);
                }
            }
            _ => return Err(ZipError::Unsupported),
        }
        Ok(out)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    /// A small ZIP writer for tests: stored or deflated entries.
    pub(crate) fn make(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut dir = Vec::new();
        for (name, data, deflate) in files {
            let body = if *deflate {
                let mut e =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                let _ = e.write_all(data);
                e.finish().unwrap_or_default()
            } else {
                data.to_vec()
            };
            let method: u16 = if *deflate { 8 } else { 0 };
            let at = u32::try_from(out.len()).unwrap_or(0);
            let crc = 0u32; // Not checked by the reader.
            let n = u16::try_from(name.len()).unwrap_or(0);
            let c = u32::try_from(body.len()).unwrap_or(0);
            let s = u32::try_from(data.len()).unwrap_or(0);
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&[20, 0, 0, 0]);
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&[0; 4]);
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&c.to_le_bytes());
            out.extend_from_slice(&s.to_le_bytes());
            out.extend_from_slice(&n.to_le_bytes());
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&body);
            dir.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            dir.extend_from_slice(&[20, 0, 20, 0, 0, 0]);
            dir.extend_from_slice(&method.to_le_bytes());
            dir.extend_from_slice(&[0; 4]);
            dir.extend_from_slice(&crc.to_le_bytes());
            dir.extend_from_slice(&c.to_le_bytes());
            dir.extend_from_slice(&s.to_le_bytes());
            dir.extend_from_slice(&n.to_le_bytes());
            dir.extend_from_slice(&[0; 12]);
            dir.extend_from_slice(&at.to_le_bytes());
            dir.extend_from_slice(name.as_bytes());
        }
        let start = u32::try_from(out.len()).unwrap_or(0);
        let count = u16::try_from(files.len()).unwrap_or(0);
        let size = u32::try_from(dir.len()).unwrap_or(0);
        out.extend_from_slice(&dir);
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&start.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out
    }

    #[test]
    fn reads_stored_and_deflated() {
        let big = "words ".repeat(5000);
        let z = make(&[
            ("mimetype", b"application/epub+zip", false),
            ("a/b.txt", big.as_bytes(), true),
        ]);
        let mut zip = Zip::new(Cursor::new(z)).ok();
        let zip = zip.as_mut().map(|z| {
            let names: Vec<String> = z.names().map(str::to_owned).collect();
            (
                names,
                z.read("mimetype").ok(),
                z.read("a/b.txt").ok(),
                z.read("nope").is_err(),
            )
        });
        assert_eq!(
            zip,
            Some((
                vec!["mimetype".to_owned(), "a/b.txt".to_owned()],
                Some(b"application/epub+zip".to_vec()),
                Some(big.into_bytes()),
                true
            ))
        );
    }

    #[test]
    fn broken_files_are_errors() {
        assert!(Zip::new(Cursor::new(b"not a zip".to_vec())).is_err());
        let mut z = make(&[("x", b"y", false)]);
        let n = z.len();
        z[n - 6] = 0xff; // Directory start far past the end.
        assert!(Zip::new(Cursor::new(z)).is_err());
        // Every truncation is an error or a clean read, never a panic.
        let z = make(&[("x", b"hello", true)]);
        for cut in 0..z.len() {
            if let Ok(mut zip) = Zip::new(Cursor::new(z[..cut].to_vec())) {
                let _ = zip.read("x");
            }
        }
    }
}
