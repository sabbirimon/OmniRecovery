use super::deleted::{
    AllocatedFiles, DeletedBatchProgress, DeletedVolume, collect_filesystem, media_group,
};
use super::{photorec_filter, run_photorec_staged, stage_image_progress, write_analysis};
use crate::acquisition::{adapter_command, finish, now_ms, stage};
use crate::source::{invalid, open_image};
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MAX_SIGNATURES: usize = 4096;

#[derive(Serialize)]
pub struct CombinedMediaReport {
    pub source: PathBuf,
    pub source_sha256: String,
    pub container: &'static str,
    pub output: PathBuf,
    pub manifest: PathBuf,
    pub existing: usize,
    pub deleted: usize,
    pub hidden: usize,
    pub signatures: usize,
    pub unique: usize,
    pub reassembled: usize,
    pub skipped: usize,
    pub signature_only: usize,
    pub duplicates: usize,
    pub partial: bool,
    pub stages: Vec<Coverage>,
    pub volumes: Vec<DeletedVolume>,
    pub items: Vec<CombinedItem>,
}

#[derive(Serialize)]
pub struct Coverage {
    pub phase: &'static str,
    pub engine: &'static str,
    pub status: &'static str,
    pub message: String,
}

#[derive(Serialize)]
pub struct Observation {
    pub provenance: &'static str,
    pub original_path: Option<String>,
    pub volume_offset: Option<u64>,
    pub address: Option<String>,
    pub offset: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extents: Vec<crate::fragmented_png::FragmentExtent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carving_path: Option<String>,
}

#[derive(Serialize)]
pub struct CombinedItem {
    pub saved: String,
    pub sha256: String,
    pub bytes: u64,
    pub observations: Vec<Observation>,
    pub observation_count: usize,
}

struct Collection<'a> {
    data: &'a Path,
    hashes: BTreeMap<String, CombinedItem>,
}

impl Collection<'_> {
    // Inputs are generated in the verified, private staging directory. Keep one payload per hash.
    fn add(
        &mut self,
        candidate: &Path,
        hash: String,
        length: u64,
        observation: Observation,
    ) -> io::Result<()> {
        if let Some(existing) = self.hashes.get_mut(&hash) {
            if existing.bytes != length {
                return Err(io::Error::other(
                    "candidate length differs for the same hash",
                ));
            }
            existing.observations.push(observation);
            existing.observation_count += 1;
            fs::remove_file(candidate)?;
        } else {
            let extension = candidate
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("bin")
                .to_ascii_lowercase();
            if media_group(&extension).is_empty() {
                return Err(invalid("unexpected media candidate extension"));
            }
            let saved = format!("media-{:06}.{extension}", self.hashes.len() + 1);
            fs::rename(candidate, self.data.join(&saved))?;
            self.hashes.insert(
                hash.clone(),
                CombinedItem {
                    saved,
                    sha256: hash,
                    bytes: length,
                    observations: vec![observation],
                    observation_count: 1,
                },
            );
        }
        Ok(())
    }
}

fn event(
    progress: &mut impl FnMut(DeletedBatchProgress),
    phase: &'static str,
    completed: u64,
    total: Option<u64>,
    unit: &'static str,
) {
    progress(DeletedBatchProgress {
        phase,
        completed,
        total,
        unit,
    })
}

fn in_scope(extension: &str, filter: &str) -> bool {
    let group = media_group(extension);
    !group.is_empty() && (group == filter || filter == "media")
}

struct CarvedFiles {
    files: Vec<PathBuf>,
    report: bool,
}

fn carved_files(directory: &Path, budget: u64) -> io::Result<CarvedFiles> {
    let mut result = CarvedFiles {
        files: Vec::new(),
        report: false,
    };
    let mut size = 0u64;
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().starts_with("carved.") {
            continue;
        }
        if !entry.file_type()?.is_dir() {
            return Err(invalid("unexpected PhotoRec output directory"));
        }
        for file in fs::read_dir(entry.path())? {
            let file = file?;
            if !file.file_type()?.is_file() {
                return Err(invalid("unexpected PhotoRec output entry"));
            }
            if file.file_name() == "report.xml" {
                result.report = true;
                continue;
            }
            result.files.push(file.path());
            size = size.saturating_add(file.metadata()?.len());
            if result.files.len() > MAX_SIGNATURES || size > budget {
                return Err(invalid("PhotoRec candidate limit reached"));
            }
        }
    }
    Ok(result)
}

fn signature_observation(offset: Option<u64>, carving_path: Option<String>) -> Observation {
    Observation {
        provenance: "signature_candidate",
        original_path: None,
        volume_offset: None,
        address: None,
        offset,
        extents: Vec::new(),
        carving_path,
    }
}

fn external_signatures(
    path: &Path,
    scratch: &Path,
    filter: &str,
    output: &mut Collection,
    progress: &mut impl FnMut(DeletedBatchProgress),
) -> io::Result<()> {
    let mut cmd = adapter_command(if cfg!(windows) {
        "photorec_win"
    } else {
        "photorec"
    })
    .map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            io::Error::new(io::ErrorKind::Unsupported, error)
        } else {
            error
        }
    })?;
    let mut last = Instant::now();
    let budget = fs::metadata(path)?.len();
    event(progress, "carving", 0, None, "files");
    run_photorec_staged(
        &mut cmd,
        path,
        scratch,
        scratch,
        &photorec_filter(filter)?,
        || {
            if last.elapsed() >= Duration::from_secs(1) {
                let live = carved_files(scratch, budget)?;
                event(progress, "carving", live.files.len() as u64, None, "files");
                last = Instant::now();
            }
            Ok(true)
        },
    )?;
    let mut carved = carved_files(scratch, budget)?;
    if carved.files.is_empty() && !carved.report {
        return Err(invalid("PhotoRec did not produce a completion report"));
    }
    carved.files.sort();
    let total = Some(carved.files.len() as u64);
    for (index, file) in carved.files.into_iter().enumerate() {
        let extension = file
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if in_scope(&extension, filter) {
            let verified = crate::verify_file(&file)?;
            let relative = file
                .strip_prefix(scratch)
                .map_err(|_| invalid("invalid PhotoRec staging path"))?
                .to_string_lossy()
                .into_owned();
            output.add(
                &file,
                verified.sha256,
                verified.length,
                signature_observation(None, Some(relative)),
            )?;
        }
        event(progress, "indexing", index as u64 + 1, total, "files");
    }
    Ok(())
}

struct SignatureStats {
    complete: bool,
    rejected: usize,
    observed_bytes: u64,
    skipped_fill_bytes: u64,
    skipped_unspecified_bytes: u64,
}

fn builtin_signatures(
    path: &Path,
    hash: &str,
    scratch: &Path,
    filter: &str,
    output: &mut Collection,
    progress: &mut impl FnMut(DeletedBatchProgress),
) -> io::Result<SignatureStats> {
    let scan = crate::scan_selected_media_with_progress(
        path,
        crate::ScanOptions::default(),
        None,
        |phase, n, total, _| {
            if phase == "scan" {
                event(progress, "carving", n, total, "bytes");
            }
        },
    )?;
    if scan.source_sha256 != hash {
        return Err(io::Error::other(
            "signature scan used different source bytes",
        ));
    }
    let mut input = open_image(path)?;
    let size = input.metadata()?.len();
    let layout = crate::source::Layout::read(&mut input, size)?;
    for finding in scan.findings {
        let ext = finding.media_type.extension();
        if !in_scope(ext, filter) {
            continue;
        }
        let candidate = scratch.join(format!("offset-{}.{ext}", finding.offset));
        let mut file = File::create_new(&candidate)?;
        for physical in layout.physical_ranges(finding.offset, finding.offset + finding.length)? {
            input.seek(SeekFrom::Start(physical.start))?;
            let length = physical.end - physical.start;
            if io::copy(&mut (&mut input).take(length), &mut file)? != length {
                return Err(invalid("incomplete observed extent"));
            }
        }
        drop(file);
        if crate::verify_file(&candidate)?.sha256 != finding.sha256 {
            return Err(io::Error::other(
                "signature candidate differs from the scan",
            ));
        }
        output.add(
            &candidate,
            finding.sha256,
            finding.length,
            signature_observation(Some(finding.offset), None),
        )?;
    }
    Ok(SignatureStats {
        complete: scan.observed_ranges_fully_scanned,
        rejected: scan
            .rejected
            .iter()
            .filter(|c| in_scope(c.media_type.extension(), filter))
            .count(),
        observed_bytes: scan.observed_bytes_scanned,
        skipped_fill_bytes: scan.fill_bytes_skipped,
        skipped_unspecified_bytes: scan.unspecified_bytes_skipped,
    })
}

fn collect_fragments(
    path: &Path,
    scratch: &Path,
    index: &mut Collection,
    progress: &mut impl FnMut(DeletedBatchProgress),
) -> io::Result<(bool, serde_json::Value)> {
    let fragments = crate::fragmented_png::reconstruct_fragmented_pngs_with_progress(
        path,
        |unit, n, total| event(progress, "fragmented_png", n, Some(total), unit),
    )?;
    let mut source = open_image(path)?;
    let total = fragments.items.len() as u64;
    for (i, png) in fragments.items.into_iter().enumerate() {
        let candidate = scratch.join(format!("reassembled-{i}.png"));
        let mut output = File::create_new(&candidate)?;
        let mut copied = 0u64;
        for extent in &png.extents {
            source.seek(SeekFrom::Start(extent.offset))?;
            let n = io::copy(&mut (&mut source).take(extent.length), &mut output)?;
            if n != extent.length {
                return Err(invalid("short PNG extent"));
            }
            copied = copied
                .checked_add(n)
                .ok_or_else(|| invalid("excessive PNG extent size"))?;
        }
        drop(output);
        if copied != png.bytes || crate::verify_file(&candidate)?.sha256 != png.sha256 {
            return Err(io::Error::other(
                "reassembled PNG did not match its validated ranges",
            ));
        }
        index.add(
            &candidate,
            png.sha256,
            png.bytes,
            Observation {
                provenance: "reassembled_candidate",
                original_path: None,
                address: None,
                volume_offset: None,
                offset: None,
                extents: png.extents.into(),
                carving_path: None,
            },
        )?;
        event(progress, "indexing", i as u64 + 1, Some(total), "files");
    }
    let stats = json!({"sectors_examined":fragments.sectors_examined,"bytes_examined":fragments.bytes_examined,
       "candidate_pairs":fragments.candidate_pairs,"work_bytes":fragments.work_bytes,"decode_pixels":fragments.decode_pixels,"ambiguous":fragments.ambiguous,"bounds":fragments.bounds});
    Ok((fragments.partial, stats))
}

/// Scan an acquired raw image by directory metadata and whole-image signatures.
/// Counts describe observations; the output stores each distinct SHA-256 once.
pub fn combined_media_scan_with_progress(
    image: &Path,
    output_parent: &Path,
    filter: &str,
    volume_offset: Option<u64>,
    sector_size: u32,
    include_hidden: bool,
    mut progress: impl FnMut(DeletedBatchProgress),
) -> io::Result<CombinedMediaReport> {
    if !matches!(filter, "media" | "photos" | "videos" | "audio") {
        return Err(invalid("choose media, photos, videos or audio"));
    }
    if volume_offset.is_some() {
        return Err(invalid(
            "combined scans examine the entire raw image; select a volume image to limit the scan",
        ));
    }
    let started = now_ms();
    let mut last = Instant::now();
    let (working, path, hash) =
        stage_image_progress(image, output_parent, 0, sector_size, true, |n, t| {
            if n == 0 || n == t || last.elapsed() >= Duration::from_millis(200) {
                event(&mut progress, "staging", n, Some(t), "bytes");
                last = Instant::now();
            }
        })?;
    let sparse = crate::source::is_sparse_image(&mut open_image(&path)?)?;
    // Keep every payload inside the private working directory until all bytes are verified.
    let payload = tempfile::tempdir_in(working.path())?;
    let data = payload.path();
    let fs_work = tempfile::tempdir_in(working.path())?;
    let mut index = Collection {
        data,
        hashes: BTreeMap::new(),
    };
    let mut stages = Vec::new();
    let mut skips = Vec::new();
    let mut volumes = Vec::new();
    let filesystem = if sparse {
        Err(invalid(
            "Sparse image: filesystem reconstruction across unknown blocks is unavailable.",
        ))
    } else {
        collect_filesystem(
            &path,
            fs_work.path(),
            filter,
            None,
            sector_size,
            AllocatedFiles {
                hidden: include_hidden,
                existing: true,
            },
            &mut progress,
        )
    };
    match filesystem {
        Ok((entries, scanned, partial)) => {
            let readable = scanned
                .iter()
                .any(|v| matches!(v.engine, "fat32_free_span" | "sleuth_kit"));
            for record in entries {
                if let (Some(saved), Some(sha)) = (&record.saved, &record.sha256) {
                    index.add(
                        &fs_work.path().join(saved),
                        sha.clone(),
                        record.bytes,
                        Observation {
                            provenance: record.provenance,
                            original_path: Some(record.original_path),
                            volume_offset: Some(record.volume_offset),
                            address: Some(record.address),
                            offset: None,
                            extents: Vec::new(),
                            carving_path: None,
                        },
                    )?;
                } else {
                    skips.push(record);
                }
            }
            stages.push(Coverage {
                phase: "filesystem",
                engine: "directory_records",
                status: if !readable {
                    "unavailable"
                } else if partial {
                    "partial"
                } else {
                    "complete"
                },
                message: if readable {
                    "See per-volume coverage and skipped records."
                } else {
                    "No readable filesystem records were available."
                }
                .into(),
            });
            volumes = scanned;
        }
        Err(e) if !super::recoverable_scan_error(&e) => return Err(e),
        Err(e) => stages.push(Coverage {
            phase: "filesystem",
            engine: "directory_records",
            status: "unavailable",
            message: e.to_string(),
        }),
    }
    let carve_work = tempfile::tempdir_in(working.path())?;
    let external = if sparse {
        Err(invalid("Sparse images require the observed-range scanner."))
    } else {
        external_signatures(&path, carve_work.path(), filter, &mut index, &mut progress)
    };
    let mut signature_stats = None;
    let mut skipped = skips.len();
    let coverage = match external {
        Ok(()) => Coverage {
            phase: "signatures",
            engine: "photorec",
            status: "complete",
            message: "Whole-image media signature search completed.".into(),
        },
        Err(e) if !super::recoverable_scan_error(&e) => return Err(e),
        Err(err) => {
            let native = tempfile::tempdir_in(working.path())?;
            match builtin_signatures(
                &path,
                &hash,
                native.path(),
                filter,
                &mut index,
                &mut progress,
            ) {
                Ok(stats) => {
                    skipped += stats.rejected;
                    signature_stats = Some(json!({
                        "observed_bytes": stats.observed_bytes,
                        "rejected_signatures": stats.rejected,
                        "skipped_fill_bytes": stats.skipped_fill_bytes,
                        "skipped_unspecified_bytes": stats.skipped_unspecified_bytes
                    }));
                    Coverage {
                        phase: "signatures",
                        engine: "built_in",
                        status: "partial",
                        message: format!(
                            "PhotoRec: {err}. Used built-in JPEG, PNG, BMP, MP4, MOV and WAV signatures. {}",
                            if stats.complete {
                                "All available bytes examined."
                            } else {
                                "Scan budget reached."
                            }
                        ),
                    }
                }
                Err(e) if e.kind() != io::ErrorKind::InvalidData => return Err(e),
                Err(e) => Coverage {
                    phase: "signatures",
                    engine: "built_in",
                    status: "unavailable",
                    message: format!("PhotoRec: {err}. Built-in scan: {e}"),
                },
            }
        }
    };
    stages.push(coverage);
    let mut fragment_stats = None;

    if sparse && matches!(filter, "photos" | "media") {
        stages.push(Coverage{
            phase: "fragmented_png", engine:"two_extent_png", status:"unavailable",
            message:"Fragment reconstruction requires a raw image. Sparse FILL and DONT_CARE ranges are excluded.".into(),
        });
    } else if matches!(filter, "photos" | "media") {
        let fragments = tempfile::tempdir_in(working.path())?;
        let stage = match collect_fragments(&path, fragments.path(), &mut index, &mut progress) {
            Ok((partial, details)) => {
                skipped += details["ambiguous"].as_u64().unwrap_or(0) as usize;
                fragment_stats = Some(details);
                Coverage{
                    phase:"fragmented_png",engine:"two_extent_png", status:if partial{"partial"}else{"complete"},
                    message:"Validated two-extent sector-aligned PNG reconstructions. The manifest contains the scan bounds.".into(),
                }
            }
            Err(e) if e.kind() != io::ErrorKind::InvalidData => return Err(e),
            Err(e) => Coverage {
                phase: "fragmented_png",
                engine: "two_extent_png",
                status: "unavailable",
                message: e.to_string(),
            },
        };
        stages.push(stage);
    }
    if stages.iter().all(|s| s.status == "unavailable") {
        return Err(io::Error::other("No scan engine could examine this image."));
    }
    let mut source = open_image(&path)?;
    let before = source.metadata()?;
    let size = before.len();
    event(&mut progress, "verifying", 0, Some(size), "bytes");
    let mut last = Instant::now();
    let readback = crate::source::hash_image_with(&mut source, size, |at, bytes| {
        let done = at + bytes.len() as u64;
        if done == size || last.elapsed() >= Duration::from_millis(200) {
            event(&mut progress, "verifying", done, Some(size), "bytes");
            last = Instant::now();
        }
    })?;
    if readback != hash || !crate::source::same_file_state(&before, &source.metadata()?) {
        return Err(invalid("staged source changed during combined scan"));
    }
    let mut items: Vec<_> = index.hashes.into_values().collect();
    items.sort_by(|a, b| a.saved.cmp(&b.saved));
    let (staging, published_data) = stage(output_parent)?;
    let mut report = CombinedMediaReport {
        source: image.to_owned(),
        source_sha256: hash,
        container: if sparse { "android_sparse_v1" } else { "raw" },
        output: staging.path().to_owned(),
        manifest: published_data.join("omnirecovery-analysis.json"),
        existing: 0,
        deleted: 0,
        hidden: 0,
        signatures: 0,
        unique: items.len(),
        reassembled: 0,
        skipped,
        signature_only: 0,
        duplicates: 0,
        partial: stages.iter().any(|stage| stage.status != "complete"),
        stages,
        volumes,
        items,
    };
    for item in &report.items {
        let only_signatures = item.observations.iter().all(|o| {
            matches!(
                o.provenance,
                "signature_candidate" | "reassembled_candidate"
            )
        });
        report.signature_only += usize::from(only_signatures);
        report.duplicates += item.observations.len() - 1;
        for observation in &item.observations {
            match observation.provenance {
                "allocated_existing" => report.existing += 1,
                "deleted_record" => report.deleted += 1,
                "signature_candidate" => report.signatures += 1,
                "reassembled_candidate" => report.reassembled += 1,
                _ => report.hidden += 1,
            }
        }
    }
    let mut manifest = serde_json::to_value(&report)?;
    manifest["schema_version"] = json!(1);
    manifest["filter"] = json!(filter);
    manifest["offset_basis"] = json!("zero_based_logical_image_bytes");
    manifest["include_hidden"] = json!(include_hidden);
    manifest["skipped_records"] = json!(skips);
    manifest["fragmented_png"] = json!(fragment_stats);
    manifest["signature_scan"] = json!(signature_stats);
    manifest["signature_interpretation"] = json!(
        "Signatures cannot establish deletion, original paths, or whether media predates formatting."
    );
    write_analysis(data, &manifest)?;
    let inventory = crate::inventory(data)?;
    for item in &report.items {
        if !inventory
            .files
            .get(&item.saved)
            .is_some_and(|f| f.sha256 == item.sha256 && f.length == item.bytes)
        {
            return Err(invalid("combined export readback failed"));
        }
    }
    // stage() reserves this destination exclusively. Publish the complete verified data
    // directory in one same-volume rename, then commit the acquisition manifest.
    fs::remove_dir(&published_data)?;
    fs::rename(payload.path(), &published_data)?;
    finish(
        staging,
        inventory,
        "combined_media_scan",
        image.display().to_string(),
        filter,
        started,
        "hashed_source_and_deduplicated_outputs",
    )?;
    event(
        &mut progress,
        "complete",
        report.unique as u64,
        Some(report.unique as u64),
        "files",
    );
    report.items.truncate(100);
    for item in &mut report.items {
        item.observations.truncate(100);
    }
    Ok(report)
}
