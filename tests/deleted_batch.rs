use omnirecovery::recover_deleted_batch;
use std::fs::{self, File};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

// A FAT32 partition in an MBR image. Populate normal reachable directory
// entries first, then mark the deleted ones and release their allocation.
fn card(path: &Path) -> io::Result<Vec<u8>> {
    const BPS: u32 = 512;
    const FATSZ: u32 = 512;
    const SECTORS: u32 = 1 + FATSZ + 65525;
    let mut f = File::create_new(path)?;
    let start = u64::from(BPS);
    f.set_len(start + u64::from(SECTORS) * u64::from(BPS))?;
    let mut mbr = [0u8; 512];
    mbr[450] = 0x0c;
    mbr[454..458].copy_from_slice(&1u32.to_le_bytes());
    mbr[458..462].copy_from_slice(&SECTORS.to_le_bytes());
    mbr[510..].copy_from_slice(&[0x55, 0xaa]);
    f.write_all(&mbr)?;
    let mut boot = [0u8; 512];
    boot[..3].copy_from_slice(&[0xeb, 0x58, 0x90]);
    boot[3..11].copy_from_slice(b"MSDOS5.0");
    boot[11..13].copy_from_slice(&(BPS as u16).to_le_bytes());
    boot[13] = 1;
    boot[14] = 1;
    boot[16] = 1;
    boot[21] = 0xf8;
    boot[32..36].copy_from_slice(&SECTORS.to_le_bytes());
    boot[36..40].copy_from_slice(&FATSZ.to_le_bytes());
    boot[44] = 2;
    boot[82..90].copy_from_slice(b"FAT32   ");
    boot[510..512].copy_from_slice(&[0x55, 0xaa]);
    f.seek(SeekFrom::Start(start))?;
    f.write_all(&boot)?;
    let fat = start + u64::from(BPS);
    f.seek(SeekFrom::Start(fat))?;
    for value in [
        0xffffff8u32,
        0xfffffff,
        0xfffffff,
        0xfffffff,
        0xfffffff,
        0xfffffff,
        0xfffffff,
    ] {
        f.write_all(&value.to_le_bytes())?;
    }
    f.seek(SeekFrom::Start(fat + 7 * 4))?;
    f.write_all(&0x0fff_ffffu32.to_le_bytes())?;
    let root = start + u64::from((FATSZ + 1) * BPS);
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(2, 3, image::Rgb([17, 128, 230]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png = png.into_inner();
    let names: [&[u8; 11]; 5] = [
        b"PHOTO   PNG",
        b"KEEP    WAV",
        b"ZERO    MP4",
        b"DOC     PDF",
        b"PRIVATE PNG",
    ];
    let mut wav = Vec::new();
    let sample_count = 32_u32;
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + sample_count).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&8000u32.to_le_bytes());
    wav.extend_from_slice(&8000u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&8u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&sample_count.to_le_bytes());
    wav.extend_from_slice(&[128; 32]);
    let payloads: [&[u8]; 5] = [&png, &wav, &[0; 32], b"%PDF-1.4", &png];
    for (i, (name, bytes)) in names.into_iter().zip(payloads).enumerate() {
        let cluster = i as u16 + 3;
        let mut entry = [0u8; 32];
        entry[..11].copy_from_slice(name);
        entry[11] = if i == 4 { 0x22 } else { 0x20 };
        entry[26..28].copy_from_slice(&cluster.to_le_bytes());
        entry[28..32].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
        f.seek(SeekFrom::Start(root + i as u64 * 32))?;
        f.write_all(&entry)?;
        f.seek(SeekFrom::Start(
            root + u64::from(cluster - 2) * u64::from(BPS),
        ))?;
        f.write_all(bytes)?;
        if i != 1 && i != 4 {
            f.seek(SeekFrom::Start(root + i as u64 * 32))?;
            f.write_all(&[0xe5])?;
            f.seek(SeekFrom::Start(fat + u64::from(cluster) * 4))?;
            f.write_all(&0u32.to_le_bytes())?;
        }
    }
    Ok(png)
}

#[test]
fn extracts_unlinked_file_from_partition_and_reports_zeroed_extents() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let source = tmp.path().join("card.dd");
    let original = card(&source)?;
    let report = recover_deleted_batch(&source, tmp.path(), "media", None, 512)?;
    assert_eq!(
        report.recovered,
        1,
        "{:?}",
        fs::read_to_string(&report.manifest)
    );
    assert_eq!(report.skipped, 1);
    assert!(report.partial);
    assert_eq!(report.volumes.len(), 1);
    assert_eq!(report.volumes[0].offset, 512);
    let details: serde_json::Value = serde_json::from_reader(File::open(report.manifest)?)?;
    let entries = details["items"].as_array().unwrap();
    let saved = entries
        .iter()
        .find(|item| item["saved"].is_string())
        .unwrap();
    let path = report
        .output
        .join("data")
        .join(saved["saved"].as_str().unwrap());
    assert_eq!(fs::read(path)?, original);
    assert!(
        entries
            .iter()
            .all(|item| !item["original_path"].as_str().unwrap().contains("KEEP"))
    );
    assert!(
        entries
            .iter()
            .any(|item| item["status"] == "only zero bytes remain")
    );
    let mut progress = Vec::new();
    let opt_in = omnirecovery::recover_deleted_batch_with_progress(
        &source,
        tmp.path(),
        "media",
        None,
        512,
        true,
        |p| progress.push((p.phase, p.completed, p.total)),
    )?;
    assert_eq!((opt_in.recovered, opt_in.hidden, opt_in.skipped), (1, 1, 1));
    let manifest: serde_json::Value = serde_json::from_reader(File::open(opt_in.manifest)?)?;
    let hidden = manifest["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["provenance"] == "allocated_hidden_attribute")
        .unwrap();
    assert_eq!(hidden["original_path"], "PRIVATE.PNG");
    assert_eq!(
        fs::read(
            opt_in
                .output
                .join("data")
                .join(hidden["saved"].as_str().unwrap())
        )?,
        original
    );
    assert!(
        progress
            .iter()
            .any(|(phase, done, total)| *phase == "staging" && *done > 0 && *total == Some(*done))
    );
    assert!(
        progress
            .iter()
            .any(|(phase, done, total)| *phase == "recovering" && *done == 3 && *total == Some(3))
    );
    assert!(
        progress.iter().any(|(phase, done, _)| *phase == "copying_candidate" && *done == original.len() as u64)
    );
    assert_eq!(progress.last().unwrap().0, "complete");
    let evidence = omnirecovery::verify_file(&source)?;
    assert_eq!(evidence.sha256, report.source_sha256);
    Ok(())
}

#[test]
fn combined_scan_deduplicates_existing_deleted_hidden_and_signature_observations() -> io::Result<()>
{
    let temp = tempfile::tempdir()?;
    let image = temp.path().join("card.dd");
    let png = card(&image)?;
    let report = omnirecovery::combined_media_scan_with_progress(
        &image,
        temp.path(),
        "media",
        None,
        512,
        true,
        |_| {},
    )?;
    assert_eq!((report.existing, report.deleted, report.hidden), (1, 1, 1));
    assert!(report.signatures >= 1);
    assert!(report.duplicates >= 2);
    let manifest: serde_json::Value = serde_json::from_reader(File::open(report.manifest)?)?;
    let png_item = manifest["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["bytes"] == png.len() as u64)
        .unwrap();
    let observations = png_item["observations"].as_array().unwrap();
    assert!(
        observations
            .iter()
            .any(|v| v["provenance"] == "deleted_record"
                && v["original_path"].as_str().unwrap().ends_with(".PNG"))
    );
    assert!(
        observations
            .iter()
            .any(|v| v["provenance"] == "allocated_hidden_attribute"
                && v["original_path"] == "PRIVATE.PNG")
    );
    assert!(
        observations
            .iter()
            .any(|v| v["provenance"] == "signature_candidate" && v["original_path"].is_null())
    );
    let exported = report
        .output
        .join("data")
        .join(png_item["saved"].as_str().unwrap());
    assert_eq!(fs::read(exported)?, png);
    assert_eq!(manifest["items"].as_array().unwrap().len(), report.unique);
    assert_eq!(
        report.source_sha256,
        omnirecovery::verify_file(&image)?.sha256
    );
    Ok(())
}

#[test]
fn combined_carves_surviving_payload_without_ascribing_its_format_history() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let image = temp.path().join("quick-format.dd");
    let mut source = File::create_new(&image)?;
    source.set_len(1024 * 1024)?;
    source.seek(SeekFrom::Start(32768))?;
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(3, 2, image::Rgb([81, 32, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    source.write_all(png.get_ref())?;
    // Replace the original volume header; the payload survives outside the replaced region.
    source.seek(SeekFrom::Start(0))?;
    source.write_all(&[0; 16384])?;
    drop(source);
    let report = omnirecovery::combined_media_scan_with_progress(
        &image,
        temp.path(),
        "photos",
        None,
        512,
        false,
        |_| {},
    )?;
    assert_eq!(
        (
            report.existing,
            report.deleted,
            report.hidden,
            report.unique,
            report.signature_only
        ),
        (0, 0, 0, 1, 1)
    );
    let manifest: serde_json::Value = serde_json::from_reader(File::open(report.manifest)?)?;
    let item = &manifest["items"][0];
    assert_eq!(item["observations"][0]["provenance"], "signature_candidate");
    assert!(item["observations"][0]["original_path"].is_null());
    assert_eq!(
        fs::read(
            report
                .output
                .join("data")
                .join(item["saved"].as_str().unwrap())
        )?,
        png.into_inner()
    );
    Ok(())
}

#[test]
fn combined_export_keeps_both_extents_for_a_reassembled_screenshot() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let image = temp.path().join("fragmented.dd");
    let mut rng = 0xab935721u32;
    let pixels = image::RgbImage::from_fn(96, 64, |_, _| {
        let mut values = [0; 3];
        for value in &mut values {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            *value = rng as u8;
        }
        image::Rgb(values)
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    pixels
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let png = bytes.into_inner();
    let (first, cut, second) = (1024, 1536, 8192);
    let mut disk = vec![0x77; (second + png.len()).next_multiple_of(512)];
    disk[first..first + cut].copy_from_slice(&png[..cut]);
    disk[second..second + png.len() - cut].copy_from_slice(&png[cut..]);
    let size = disk.len() as u64;
    fs::write(&image, disk)?;
    let mut fragment_progress = Vec::new();
    let report = omnirecovery::combined_media_scan_with_progress(
        &image,
        temp.path(),
        "photos",
        None,
        512,
        true,
        |p| {
            if p.phase == "fragmented_png" {
                fragment_progress.push((p.unit, p.completed, p.total))
            }
        },
    )?;
    assert!(fragment_progress.contains(&("bytes", size, Some(size))));
    assert!(fragment_progress.contains(&("headers", 1, Some(1))));
    assert_eq!(report.reassembled, 1);
    let manifest: serde_json::Value = serde_json::from_reader(File::open(report.manifest)?)?;
    let item = manifest["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| {
            item["observations"]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["provenance"] == "reassembled_candidate")
        })
        .unwrap();
    let observation = item["observations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["provenance"] == "reassembled_candidate")
        .unwrap();
    assert_eq!(
        observation["extents"],
        serde_json::json!([{"offset":first,"length":cut},{"offset":second,"length":png.len()-cut}])
    );
    assert_eq!(
        fs::read(
            report
                .output
                .join("data")
                .join(item["saved"].as_str().unwrap())
        )?,
        png
    );
    assert!(manifest["fragmented_png"]["bounds"].is_object());
    Ok(())
}
