//! Extract checksummed Gallery2 thumbnails from saved BlobCache regions.
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::Path;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::acquisition::{finish, now_ms, stage};
use crate::media::{MAX_CANDIDATE_BYTES, signatures};
use crate::source::{invalid, open_image, same_file_state};
use crate::{AcquisitionReport, inventory};

const DATA_MAGIC: u32 = 0xbd248510;
const INDEX_MAGIC: u32 = 0xb3273030;
const MAX_REFERENCE: usize = 16 * 1024;
const MAX_RECORDS: usize = 100_000;

fn read_bounded(path: &Path, max: usize) -> io::Result<Vec<u8>> {
    let mut file = open_image(path)?;
    let before = file.metadata()?;
    if before.len() > max as u64 {
        return Err(invalid("Gallery cache exceeds the supported input size"));
    }
    let mut data = Vec::with_capacity(before.len() as usize);
    (&mut file).take(max as u64 + 1).read_to_end(&mut data)?;
    if before.len() != data.len() as u64 || !same_file_state(&before, &file.metadata()?) {
        return Err(invalid("Gallery cache changed during acquisition"));
    }
    Ok(data)
}

fn word(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    b << 16 | a
}

struct Index {
    offsets: BTreeMap<usize, u64>,
    end: usize,
    sha256: String,
}

fn parse_index(bytes: &[u8], region: usize, data_len: usize) -> io::Result<Index> {
    if bytes.len() < 32 || word(bytes, 0) != INDEX_MAGIC || adler32(&bytes[..28]) != word(bytes, 28)
    {
        return Err(invalid("Gallery index header or checksum is invalid"));
    }
    let slots = word(bytes, 4) as usize;
    let max_bytes = word(bytes, 8) as usize;
    let active = word(bytes, 12) as usize;
    let used = word(bytes, 20) as usize;
    if slots == 0
        || slots > MAX_RECORDS
        || bytes.len() != 32 + slots * 24
        || active > 1
        || word(bytes, 16) as usize > slots
        || !(4..=max_bytes).contains(&used)
    {
        return Err(invalid("Gallery index geometry is invalid"));
    }
    let end = if active == region { used } else { data_len };
    if end > data_len || end > max_bytes {
        return Err(invalid("Gallery region is incomplete"));
    }
    let start = 32 + region * slots * 12;
    let mut offsets = BTreeMap::new();
    for slot in bytes[start..start + slots * 12].as_chunks::<12>().0 {
        let at = word(slot, 8) as usize;
        let key = u64::from_le_bytes(slot[..8].try_into().unwrap());
        if at != 0 && offsets.insert(at, key).is_some() {
            return Err(invalid("Duplicate Gallery index offset"));
        }
    }
    Ok(Index {
        offsets,
        end,
        sha256: hex::encode(Sha256::digest(bytes)),
    })
}

fn inspect_record(
    bytes: &[u8],
    at: usize,
    expected_key: Option<u64>,
    dest: &Path,
    checksum_budget: &mut usize,
) -> io::Result<Option<(usize, Option<Value>)>> {
    let Some(header) = bytes.get(at..).and_then(|tail| tail.get(..20)) else {
        return Ok(None);
    };
    let key = u64::from_le_bytes(header[..8].try_into().unwrap());
    let length = word(header, 16) as usize;
    if word(header, 12) as usize != at || expected_key.is_some_and(|k| k != key) || length == 0 {
        return Ok(None);
    }
    let start = at + 20;
    let Some(payload) = bytes[start..].get(..length) else {
        return Ok(None);
    };
    *checksum_budget = checksum_budget
        .checked_sub(length)
        .ok_or_else(|| invalid("Gallery index contains excessive overlapping payloads"))?;
    if adler32(payload) != word(header, 8) {
        return Ok(None);
    }
    let end = start + length;
    if length > MAX_CANDIDATE_BYTES + MAX_REFERENCE {
        return Ok(Some((end, None)));
    }
    let prefix_end = length.min(MAX_REFERENCE + 18);
    let candidate = signatures(&payload[..prefix_end], prefix_end, None)
        .find(|(pos, kind)| *pos <= MAX_REFERENCE && kind.is_photo());
    let Some((offset, kind)) = candidate else {
        return Ok(Some((end, None)));
    };
    let Ok(image) = kind.validate(&payload[offset..]) else {
        return Ok(Some((end, None)));
    };
    let suffix = kind.extension();
    let filename = format!("thumbnail-{at:08x}.{suffix}");
    fs::write(dest.join(&filename), &image.bytes)?;
    let prefix = &payload[..offset];
    let reference: Option<String> = if prefix.len().is_multiple_of(2) {
        char::decode_utf16(
            prefix
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]])),
        )
        .collect::<Result<String, _>>()
        .ok()
    } else {
        None
    };
    Ok(Some((
        end,
        Some(
            json!({"file": filename, "record_offset": at, "record_key":format!("{key:016x}"),
        "image_offset":start+offset,"image_bytes": image.bytes.len(),"width":image.width,"height":image.height,
        "cache_reference":reference,"payload_adler32":format!("{:08x}",word(header,8))}),
        ),
    )))
}

/// Inspect a saved Gallery2 region. A matching sibling .idx selects indexed records for this region.
pub fn extract_gallery_cache(source: &Path, output_parent: &Path) -> io::Result<AcquisitionReport> {
    extract_gallery_cache_as(
        source,
        output_parent,
        source.display().to_string(),
        None,
        now_ms(),
        |_, _| {},
    )
    .map(|(report, _)| report)
}

pub(crate) const REGION_LIMIT: usize = 256 * 1024 * 1024;
pub(crate) const INDEX_LIMIT: usize = 32 + MAX_RECORDS * 24;

pub(crate) fn extract_gallery_cache_as(
    source: &Path,
    output_parent: &Path,
    source_label: String,
    origin: Option<Value>,
    started: u64,
    mut progress: impl FnMut(u64, u64),
) -> io::Result<(AcquisitionReport, Value)> {
    let region = match source.extension().and_then(|s| s.to_str()) {
        Some("0") => 0,
        Some("1") => 1,
        _ => {
            return Err(invalid(
                "Choose a Gallery2 cache data file ending in .0 or .1",
            ));
        }
    };
    let bytes = read_bounded(source, REGION_LIMIT)?;
    if bytes.len() < 4 || word(&bytes, 0) != DATA_MAGIC {
        return Err(invalid("Invalid Gallery2 data magic"));
    }
    let index = match read_bounded(&source.with_extension("idx"), INDEX_LIMIT) {
        Ok(data) => Some(parse_index(&data, region, bytes.len())?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let (staging, data) = stage(output_parent)?;
    let mut position = 4;
    let mut records = vec![];
    let mut checksum_budget = bytes.len() * 2;
    let mut examined = 0;
    let mut rejected = 0;
    let mut indexed = index.as_ref().map(|idx| idx.offsets.iter());
    let end = index.as_ref().map_or(bytes.len(), |idx| idx.end);
    loop {
        let (at, key) = if let Some(iterator) = &mut indexed {
            match iterator.next() {
                Some((&at, &key)) => (at, Some(key)),
                None => break,
            }
        } else if position < end {
            (position, None)
        } else {
            break;
        };
        examined += 1;
        if examined == 1 || examined % 128 == 0 {
            progress(position as u64, end as u64);
        }
        if examined > MAX_RECORDS {
            return Err(invalid("Gallery cache record limit exceeded"));
        }
        if at < position {
            rejected += 1;
            continue;
        }
        match inspect_record(&bytes[..end], at, key, &data, &mut checksum_budget)? {
            Some((next, image)) => {
                position = next;
                if let Some(image) = image {
                    records.push(image);
                }
            }
            None => {
                rejected += 1;
                if indexed.is_none() {
                    break;
                }
            }
        }
    }
    progress(position as u64, end as u64);
    let mut details = json!({"source_sha256":hex::encode(Sha256::digest(&bytes)), "region":region,
        "index_sha256":index.as_ref().map(|idx| &idx.sha256), "source_bytes":bytes.len(),
        "mode":if index.is_some() {"indexed"} else {"sequential"},
        "records_examined":examined, "rejected_records":rejected, "partial":rejected>0, "thumbnails":records.len(),
        "interpretation":"Gallery cache previews. The original media's availability and deletion time are unknown.",
        "records":records});
    if let Some(origin) = origin {
        details["phone_source"] = origin;
    }
    fs::write(
        data.join("gallery-records.json"),
        serde_json::to_vec_pretty(&details)?,
    )?;
    details.as_object_mut().unwrap().remove("records");
    let files = inventory(&data)?;
    let report = finish(
        staging,
        files,
        "gallery2_thumbnails",
        source_label,
        "Android Gallery2 cache region",
        started,
        "checksummed_records_and_hashed_outputs",
    )?;
    Ok((report, details))
}

#[cfg(test)]
mod tests {
    use super::*;
    const PNG: &[u8] = include_bytes!("../desktop/assets/demo.png");
    const JPEG: &[u8] = include_bytes!("../desktop/assets/demo.jpg");

    fn append(region: &mut Vec<u8>, key: u64, image: &[u8]) -> usize {
        let at = region.len();
        let mut payload: Vec<u8> = "/local/image/item/77+1"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        payload.extend_from_slice(image);
        region.extend(key.to_le_bytes());
        region.extend(adler32(&payload).to_le_bytes());
        region.extend((at as u32).to_le_bytes());
        region.extend((payload.len() as u32).to_le_bytes());
        region.extend(payload);
        at
    }

    fn index(entries: &[(u64, usize)], active_length: usize) -> Vec<u8> {
        let slots = entries.len();
        let mut data: Vec<u8> = [
            INDEX_MAGIC,
            slots as u32,
            1_000_000,
            0,
            slots as u32,
            active_length as u32,
            3,
        ]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
        data.extend(adler32(&data).to_le_bytes());
        for &(key, at) in entries {
            data.extend(key.to_le_bytes());
            data.extend((at as u32).to_le_bytes());
        }
        data.resize(32 + slots * 24, 0);
        data
    }

    #[test]
    fn extracts_exact_images_and_attributes_them_to_source_offsets() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("imgcache.0");
        let mut region = DATA_MAGIC.to_le_bytes().to_vec();
        append(&mut region, 9, PNG);
        let second = append(&mut region, 11, JPEG);
        fs::write(&source, &region).unwrap();
        let report = extract_gallery_cache(&source, dir.path()).unwrap();
        let data = report.output.join("data");
        let rows: Value =
            serde_json::from_slice(&fs::read(data.join("gallery-records.json")).unwrap()).unwrap();
        assert_eq!(rows["source_sha256"], hex::encode(Sha256::digest(&region)));
        assert_eq!(rows["mode"], "sequential");
        assert_eq!(rows["thumbnails"], 2);
        assert_eq!(
            rows["records"][0]["cache_reference"],
            "/local/image/item/77+1"
        );
        assert_eq!(rows["records"][1]["record_offset"], second);
        assert_eq!(fs::read(data.join("thumbnail-00000004.png")).unwrap(), PNG);
        assert_eq!(
            fs::read(data.join(format!("thumbnail-{second:08x}.jpg"))).unwrap(),
            JPEG
        );
    }

    #[test]
    fn indexed_mode_recovers_later_record_and_rejects_mismatched_key_and_checksum() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("imgcache.0");
        let mut region = DATA_MAGIC.to_le_bytes().to_vec();
        region.extend([0xff; 15]);
        let a = append(&mut region, 9, PNG);
        let b = append(&mut region, 10, PNG);
        let c = append(&mut region, 11, JPEG);
        region[b + 8] ^= 1;
        let idx = index(&[(8, a), (10, b), (11, c)], region.len());
        fs::write(&source, &region).unwrap();
        fs::write(source.with_extension("idx"), &idx).unwrap();
        let report = extract_gallery_cache(&source, dir.path()).unwrap();
        let rows: Value = serde_json::from_slice(
            &fs::read(report.output.join("data/gallery-records.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(rows["mode"], "indexed");
        assert_eq!(rows["index_sha256"], hex::encode(Sha256::digest(idx)));
        assert_eq!(rows["thumbnails"], 1);
        assert_eq!(rows["rejected_records"], 2);
        assert_eq!(rows["partial"], true);
        assert_eq!(rows["records"][0]["record_offset"], c);
    }

    #[test]
    fn preserves_empty_report_and_refuses_an_invalid_index() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("imgcache.1");
        fs::write(&source, DATA_MAGIC.to_le_bytes()).unwrap();
        let report = extract_gallery_cache(&source, dir.path()).unwrap();
        assert_eq!(report.files.files.len(), 1);
        fs::write(source.with_extension("idx"), [0u8; 32]).unwrap();
        assert!(extract_gallery_cache(&source, dir.path()).is_err());
        assert_eq!(adler32(b"123456789"), 0x091e01de);
    }
}
