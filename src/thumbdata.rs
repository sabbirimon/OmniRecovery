//! Extract intact encoded previews from the AOSP MiniThumbFile v3 slot format.
//! Format source: https://android.googlesource.com/platform/frameworks/base/+/fe81d38/media/java/android/media/MiniThumbFile.java
use crate::acquisition::{finish, now_ms, stage};
use crate::media::MediaType;
use crate::source::{invalid, open_image, same_file_state};
use crate::{inventory, write_verified_new};
use image::{ImageFormat, ImageReader};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, BufReader, Cursor, Read};
use std::path::Path;

const SLOT: usize = 10_000;
const HEADER: usize = 13;
const MAX_SOURCE_BYTES: u64 = 8 << 30;
const MAX_OUTPUTS: usize = 10_000;
const MAX_DECODE_PIXELS: u64 = 512_000_000;
const MAX_PREVIEW_PIXELS: u64 = 1_048_576;

fn named_v3(source: &Path) -> bool {
    source
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix(".thumbdata3-"))
        .is_some_and(|hash| {
            hash.parse::<i32>()
                .is_ok_and(|value| value.to_string() == hash)
        })
}

struct Preview<'a> {
    kind: MediaType,
    data: &'a [u8],
    width: u32,
    height: u32,
    magic: u64,
}

fn preview<'a>(slot: &'a [u8], remaining_pixels: &mut u64) -> Result<Preview<'a>, &'static str> {
    let fields = slot.get(..HEADER).ok_or("truncated_header")?;
    let length = u32::from_be_bytes(fields[9..13].try_into().expect("length field")) as usize;
    if !(1..=SLOT - HEADER).contains(&length) {
        return Err("invalid_length");
    }
    let data = slot
        .get(HEADER..HEADER + length)
        .ok_or("truncated_payload")?;
    let (kind, format) = match MediaType::detect(data) {
        Some(MediaType::Png) => (MediaType::Png, ImageFormat::Png),
        Some(MediaType::Jpeg) => (MediaType::Jpeg, ImageFormat::Jpeg),
        _ => return Err("unsupported_payload"),
    };
    let (width, height) = ImageReader::with_format(Cursor::new(data), format)
        .into_dimensions()
        .map_err(|_| "invalid_dimensions")?;
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > MAX_PREVIEW_PIXELS {
        return Err("preview_dimensions_outside_bounds");
    }
    if pixels > *remaining_pixels {
        return Err("decode_budget");
    }
    *remaining_pixels -= pixels;
    let decoded = kind.validate(data).map_err(|_| "decode_failed")?;
    if decoded.bytes.len() != data.len() {
        return Err("length_disagrees_with_payload");
    }
    Ok(Preview {
        kind,
        data,
        width: decoded.width,
        height: decoded.height,
        magic: u64::from_be_bytes(fields[1..9].try_into().expect("magic field")),
    })
}

/// Save validated previews with exact slot offsets and digests. The input filename
/// identifies the layout because v3 slots contain no distinguishing version field.
pub fn recover_thumbdata_v3(
    source: &Path,
    destination: &Path,
    mut progress: impl FnMut(&str, u64, Option<u64>),
) -> io::Result<Value> {
    if !named_v3(source) {
        return Err(invalid(
            "Choose a copied AOSP v3 cache with its original .thumbdata3-<signed URI hash> filename.",
        ));
    }
    let started = now_ms();
    let file = open_image(source)?;
    let before = file.metadata()?;
    let length = before.len();
    if length == 0 || length > MAX_SOURCE_BYTES {
        return Err(invalid(
            "Choose a nonempty v3 thumbnail cache no larger than 8 GiB.",
        ));
    }
    let (staging, data_dir) = stage(destination)?;
    let mut source_hash = Sha256::new();
    let mut reader = BufReader::with_capacity(256 * 1024, file);
    let mut slot = vec![0; SLOT];
    let mut items = Vec::new();
    let mut reasons = std::collections::BTreeMap::<&'static str, usize>::new();
    let mut remaining_pixels = MAX_DECODE_PIXELS;
    let mut empty = 0u64;
    let mut offset = 0;
    progress("reading", 0, Some(length));
    while offset < length {
        let count = (length - offset).min(SLOT as u64) as usize;
        let record = &mut slot[..count];
        reader.read_exact(record)?;
        source_hash.update(&*record);
        let index = offset / (SLOT as u64);
        match record[0] {
            0 => empty += 1,
            1 if items.len() >= MAX_OUTPUTS => *reasons.entry("output_limit").or_default() += 1,
            1 => match preview(record, &mut remaining_pixels) {
                Ok(image) => {
                    let sha256 = hex::encode(Sha256::digest(image.data));
                    let filename = format!("preview-{index:08}.{}", image.kind.extension());
                    write_verified_new(&data_dir.join(&filename), image.data, &sha256)?;
                    items.push(json!({"slot":index,"slot_offset":offset,"payload_offset":offset+HEADER as u64,
                        "bytes":image.data.len(),"sha256":sha256,"saved":filename,"width":image.width,"height":image.height,
                        "magic_hex":format!("{:016x}",image.magic),"provenance":"cached_thumbnail","original_association":"unknown","deletion_status":"unknown"}));
                }
                Err(reason) => *reasons.entry(reason).or_default() += 1,
            },
            _ => *reasons.entry("unrecognized_status").or_default() += 1,
        }
        offset += count as u64;
        if index.is_multiple_of(128) || offset == length {
            progress("reading", offset, Some(length));
        }
    }
    if !same_file_state(&before, &reader.get_ref().metadata()?)
        || !same_file_state(&before, &fs::symlink_metadata(source)?)
    {
        return Err(invalid("Thumbnail cache changed during recovery."));
    }
    let skipped: usize = reasons.values().sum();
    let mut report = json!({"schema_version":1,"cache_format":"AOSP MiniThumbFile v3","source":source,"source_sha256":hex::encode(source_hash.finalize()),
        "source_bytes":length,"slots_examined":length.div_ceil(SLOT as u64),"empty_slots":empty,"recovered":items.len(),"skipped":skipped,
        "partial":skipped>0,"skipped_reasons":reasons,"items":items,"bounds":{"slot_bytes":SLOT,"header_bytes":HEADER,"max_payload_bytes":SLOT-HEADER,
        "max_outputs":MAX_OUTPUTS,"max_preview_pixels":MAX_PREVIEW_PIXELS,"max_total_decode_pixels":MAX_DECODE_PIXELS},
        "interpretation":"Each output contains the exact encoded preview bytes from its active cache slot. Original media identity, availability and deletion status are unknown."});
    progress("publishing", 0, None);
    let manifest = "thumbdata-v3.json";
    fs::write(data_dir.join(manifest), serde_json::to_vec_pretty(&report)?)?;
    let verified = inventory(&data_dir)?;
    let published = finish(
        staging,
        verified,
        "android_thumbdata_v3",
        source.display().to_string(),
        "Encoded Android v3 cache previews",
        started,
        "decoded_previews_and_hashed_outputs",
    )?;
    report["output"] = json!(published.output);
    report["manifest"] = json!(published.output.join("data").join(manifest));
    report["items"]
        .as_array_mut()
        .expect("report items")
        .truncate(100);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    const JPG: &[u8] = include_bytes!("../desktop/assets/demo.jpg");
    const PNG: &[u8] = include_bytes!("../desktop/assets/demo.png");
    fn write_slot(bytes: &mut Vec<u8>, index: usize, status: u8, magic: u64, payload: &[u8]) {
        let at = index * SLOT;
        bytes.resize(at + HEADER + payload.len(), 0);
        bytes[at] = status;
        bytes[at + 1..at + 9].copy_from_slice(&magic.to_be_bytes());
        bytes[at + 9..at + 13].copy_from_slice(&(payload.len() as u32).to_be_bytes());
        bytes[at + 13..].copy_from_slice(payload);
    }
    #[test]
    fn preserves_exact_jpeg_and_png_with_holes_and_unpadded_final_slot() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join(".thumbdata3--1234");
        let mut bytes = Vec::new();
        write_slot(&mut bytes, 2, 1, 0x1122334455667788, JPG);
        write_slot(&mut bytes, 4, 1, 0, PNG);
        fs::write(&source, &bytes).unwrap();
        let mut last = 0;
        let report = recover_thumbdata_v3(&source, tmp.path(), |phase, n, _| {
            if phase == "reading" {
                last = n
            }
        })
        .unwrap();
        assert_eq!(last, bytes.len() as u64);
        assert_eq!(report["source_sha256"], hex::encode(Sha256::digest(&bytes)));
        assert_eq!(report["slots_examined"], 5);
        assert_eq!(report["empty_slots"], 3);
        assert_eq!(report["recovered"], 2);
        assert_eq!(report["partial"], false);
        let output = Path::new(report["output"].as_str().unwrap()).join("data");
        for (entry, expected) in report["items"].as_array().unwrap().iter().zip([JPG, PNG]) {
            let start = entry["payload_offset"].as_u64().unwrap() as usize;
            assert_eq!(&bytes[start..start + expected.len()], expected);
            assert_eq!(
                fs::read(output.join(entry["saved"].as_str().unwrap())).unwrap(),
                expected
            );
            assert_eq!(entry["sha256"], hex::encode(Sha256::digest(expected)));
            assert_eq!(entry["deletion_status"], "unknown");
        }
        assert_eq!(report["items"][0]["magic_hex"], "1122334455667788");
        assert_eq!(fs::read(&source).unwrap(), bytes);
    }
    #[test]
    fn rejects_invalid_status_truncated_oversized_wrong_crc_and_mislabeled_versions() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join(".thumbdata3-42");
        let mut bytes = Vec::new();
        write_slot(&mut bytes, 0, 0, 0, JPG);
        write_slot(&mut bytes, 1, 7, 0, PNG);
        write_slot(&mut bytes, 2, 1, 0, b"");
        bytes[2 * SLOT + 9..2 * SLOT + 13].copy_from_slice(&u32::MAX.to_be_bytes());
        let mut bad = PNG.to_vec();
        bad[16] ^= 7;
        write_slot(&mut bytes, 3, 1, 0, &bad);
        write_slot(&mut bytes, 4, 1, 0, &[JPG, b"extra"].concat());
        write_slot(&mut bytes, 5, 1, 0, JPG);
        bytes.truncate(bytes.len() - 1);
        fs::write(&source, &bytes).unwrap();
        let report = recover_thumbdata_v3(&source, tmp.path(), |_, _, _| {}).unwrap();
        assert_eq!(report["recovered"], 0);
        assert_eq!(report["empty_slots"], 1);
        assert_eq!(report["skipped"], 5);
        assert_eq!(report["partial"], true);
        assert_eq!(report["skipped_reasons"]["truncated_payload"], 1);
        for name in [
            ".thumbdata4-42",
            ".thumbdata5-42",
            "other.dat",
            ".thumbdata3-abc",
        ] {
            let path = tmp.path().join(name);
            fs::write(&path, &bytes).unwrap();
            assert!(recover_thumbdata_v3(&path, tmp.path(), |_, _, _| {}).is_err());
        }
    }
}
