//! Read-only examination of user-selected computer and mobile evidence.
use std::io::{self, Read};
use std::path::Path;

use memchr::memmem;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::source::{invalid, open_image, same_file_state};

#[derive(Serialize)]
pub struct KeywordReport {
    pub query: String,
    pub encoding: &'static str,
    pub bytes_examined: u64,
    pub matches: u64,
    pub offsets: Vec<u64>,
    pub source_sha256: String,
}

/// Store a bounded preview while counting even overlapping matches across read boundaries.
pub fn search_evidence(path: &Path, query: &str, utf16: bool) -> io::Result<KeywordReport> {
    if query.is_empty() || query.len() > 1024 {
        return Err(invalid("enter a search term of 1–1024 UTF-8 bytes"));
    }
    let needle = if utf16 {
        query.encode_utf16().flat_map(u16::to_le_bytes).collect()
    } else {
        query.as_bytes().to_vec()
    };
    let mut file = open_image(path)?;
    let original = file.metadata()?;
    let finder = memmem::Finder::new(&needle);
    let mut buffer = vec![0; 256 * 1024 + needle.len()];
    let mut sha = Sha256::new();
    let mut bytes = 0u64;
    let mut matches = 0;
    let mut offsets = vec![];
    let mut carry = 0;
    loop {
        let n = file.read(&mut buffer[carry..])?;
        if n == 0 {
            break;
        }
        let end = carry + n;
        sha.update(&buffer[carry..end]);
        let mut cursor = 0;
        while let Some(delta) = finder.find(&buffer[cursor..end]) {
            let hit = cursor + delta;
            if offsets.len() < 1000 {
                offsets.push(bytes - carry as u64 + hit as u64);
            }
            matches += 1;
            cursor = hit + 1;
        }
        bytes += n as u64;
        carry = (needle.len() - 1).min(end);
        buffer.copy_within(end - carry..end, 0);
    }
    if !same_file_state(&original, &file.metadata()?) || bytes != original.len() {
        return Err(invalid("source changed during keyword search"));
    }
    Ok(KeywordReport {
        query: query.into(),
        encoding: if utf16 { "UTF-16LE" } else { "UTF-8" },
        bytes_examined: bytes,
        matches,
        offsets,
        source_sha256: hex::encode(sha.finalize()),
    })
}

pub fn forensic_helpers() -> Vec<(&'static str, bool)> {
    [
        "bulk_extractor",
        "scalpel",
        "foremost",
        "fls",
        "icat",
        if cfg!(windows) {
            "testdisk_win"
        } else {
            "testdisk"
        },
        if cfg!(windows) {
            "photorec_win"
        } else {
            "photorec"
        },
        "vol",
        "adb",
        "idevicebackup2",
        "gphoto2",
        "wadecrypt",
        "pcapng_to_har",
        "tshark",
    ]
    .into_iter()
    .map(|name| (name, crate::acquisition::find_helper(name).is_ok()))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_cross_chunk_and_overlapping_terms() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("evidence");
        let mut data = vec![0; 256 * 1024 + 2];
        let start = data.len() - 2;
        data[start..].fill(b'a');
        data.extend_from_slice(b"aaa");
        std::fs::write(&path, &data).unwrap();
        let report = search_evidence(&path, "aaa", false).unwrap();
        assert_eq!(
            report.offsets,
            vec![start as u64, start as u64 + 1, start as u64 + 2]
        );
        assert_eq!(report.source_sha256, hex::encode(Sha256::digest(&data)));
        std::fs::write(&path, [0, 0x3d, 0xd8, 0x00, 0xde]).unwrap();
        assert_eq!(search_evidence(&path, "😀", true).unwrap().offsets, vec![1]);
    }
}
