use std::fs;

use omnirecovery::{MediaType, ScanOptions, recover_candidate, scan_selected_media};
use tempfile::tempdir;

// A 3x2 BI_RGB bitmap, with a nonzero padding byte in each 24-bit row.
fn bitmap(bits: u16, height: i32) -> Vec<u8> {
    let stride = (3 * usize::from(bits)).div_ceil(32) * 4;
    let bytes = 54 + stride * height.unsigned_abs() as usize;
    let mut image = vec![0; bytes];
    image[..2].copy_from_slice(b"BM");
    image[2..6].copy_from_slice(&(bytes as u32).to_le_bytes());
    image[10..14].copy_from_slice(&54u32.to_le_bytes());
    image[14..18].copy_from_slice(&40u32.to_le_bytes());
    image[18..22].copy_from_slice(&3u32.to_le_bytes());
    image[22..26].copy_from_slice(&height.to_le_bytes());
    image[26..28].copy_from_slice(&1u16.to_le_bytes());
    image[28..30].copy_from_slice(&bits.to_le_bytes());
    image[54..].fill(0x84);
    image
}

#[test]
fn recovers_complete_bottom_up_and_top_down_bitmaps_at_exact_offsets() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("storage.img");
    let photos = [bitmap(24, 2), bitmap(32, -2)];
    let mut image = vec![0; 1024 * 1024 - 1];
    let mut offsets = Vec::new();
    for photo in &photos {
        offsets.push(image.len() as u64);
        image.extend(photo);
        image.extend(b"trailing storage data");
    }
    fs::write(&path, &image).unwrap();
    let report = scan_selected_media(&path, ScanOptions::default(), Some(MediaType::Bmp)).unwrap();
    assert_eq!(report.findings.len(), photos.len());
    for ((photo, &offset), finding) in photos.iter().zip(&offsets).zip(&report.findings) {
        assert_eq!(
            (finding.offset, finding.length),
            (offset, photo.len() as u64)
        );
        assert_eq!((finding.width, finding.height), (3, 2));
        assert_eq!(finding.media_type.photo_mime(), Some("image/bmp"));
        assert_eq!(finding.media_type.extension(), "bmp");
        assert_eq!(
            &recover_candidate(&path, &report.source_sha256, finding).unwrap(),
            photo
        );
    }
}

#[test]
fn rejects_incomplete_pixel_rows_inconsistent_lengths_and_unsupported_compression() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("bad.img");
    for corruption in [0, 2, 10, 22, 30, 34] {
        let mut bytes = bitmap(24, 2);
        if corruption == 0 {
            bytes.pop();
        } else {
            bytes[corruption..corruption + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        }
        fs::write(&path, &bytes).unwrap();
        let report =
            scan_selected_media(&path, ScanOptions::default(), Some(MediaType::Bmp)).unwrap();
        assert!(report.findings.is_empty());
        assert_eq!(report.rejected.len(), 1);
    }
}
