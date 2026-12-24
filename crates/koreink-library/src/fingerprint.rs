// SPDX-License-Identifier: MIT OR Apache-2.0
//! A book's fingerprint, the way KOReader makes it (`util.partialMD5`): MD5 of 1 KiB samples at
//! offsets 0, 1 KiB, 4 KiB, 16 KiB and on, each four times the last, up to 1 GiB. KOReader stores
//! it as `partial_md5_checksum` and KOSync uses it, so the same book is the same book everywhere,
//! wherever it moves (docs/19).

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::md5::Md5;

/// The fingerprint of the file at `path`.
pub fn fingerprint(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    let mut m = Md5::new();
    let mut buf = vec![0u8; 1024];
    // KOReader's first offset is LuaJIT's `lshift(1024, -2)`, which is 0.
    let offsets = std::iter::once(0u64).chain((0..=10).map(|i| 1024u64 << (2 * i)));
    for offset in offsets {
        if offset >= len {
            break;
        }
        f.seek(SeekFrom::Start(offset))?;
        let mut got = 0;
        while got < buf.len() {
            let n = f.read(&mut buf[got..])?;
            if n == 0 {
                break;
            }
            got += n;
        }
        m.update(&buf[..got]);
    }
    Ok(m.hex())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_as_koreader_takes_them() {
        let dir = std::env::temp_dir().join(format!("koreink-fp-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // 20 KiB: samples at 0, 1024, 4096 and 16384 (the last one short).
        let data: Vec<u8> = (0..20_000u32).map(|i| (i % 251) as u8).collect();
        let f = dir.join("book.epub");
        let _ = std::fs::write(&f, &data);
        let mut m = Md5::new();
        for (start, end) in [(0, 1024), (1024, 2048), (4096, 5120), (16384, 17408)] {
            m.update(&data[start..end]);
        }
        assert_eq!(fingerprint(&f).ok(), Some(m.hex()));
        let _ = std::fs::write(&f, b"");
        assert_eq!(
            fingerprint(&f).ok().as_deref(),
            Some("d41d8cd98f00b204e9800998ecf8427e")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
