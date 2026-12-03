use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::rc::Rc;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use super::{
    stage_raw_image_progress, tsk_deleted_entries, tsk_image_args, wait_recovery_helper,
    write_analysis,
};
use crate::acquisition::{adapter_command, finish, now_ms, run_adapter_bytes, stage};
use crate::fat32::staged_candidates;
use crate::source::{Layout, invalid, open_image};

const MAX_ENTRIES: usize = 4096;
const MAX_VOLUMES: usize = 128;
const ANALYSIS_TIME: Duration = Duration::from_secs(30 * 60);

#[derive(Serialize)]
pub struct DeletedBatchReport {
    pub source: PathBuf,
    pub source_sha256: String,
    pub output: PathBuf,
    pub manifest: PathBuf,
    pub recovered: usize,
    pub hidden: usize,
    pub items: Vec<DeletedBatchItem>,
    pub skipped: usize,
    pub partial: bool,
    pub volumes: Vec<DeletedVolume>,
}

#[derive(Serialize)]
pub struct DeletedVolume {
    pub offset: u64,
    pub engine: &'static str,
    pub status: &'static str,
}

#[derive(Clone, Serialize)]
pub struct DeletedBatchItem {
    pub(super) provenance: &'static str,
    pub(super) volume_offset: u64,
    pub(super) address: String,
    pub(super) original_path: String,
    pub(super) status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) saved: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) sha256: Option<String>,
    pub(super) bytes: u64,
}

enum Source {
    Inode,
    AllocatedClusters {
        volume: Rc<crate::fat32::FatVolume>,
        first: u32,
        length: u64,
    },
    FreeSpan {
        start: u64,
        length: u64,
    },
}

struct Candidate {
    provenance: &'static str,
    address: String,
    path: String,
    source: Source,
}

pub(super) use crate::catalogue::media_group;

fn safe_extension(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, ext)| ext)
        .filter(|ext| {
            !ext.is_empty() && ext.len() <= 12 && ext.bytes().all(|b| b.is_ascii_alphanumeric())
        })
        .unwrap_or("bin")
        .to_ascii_lowercase()
}

struct Volume {
    offset: u64,
    end: u64,
    sector_size: u32,
}

fn volumes(
    file: &mut File,
    size: u64,
    custom: Option<u64>,
    sector_size: u32,
) -> io::Result<(Vec<Volume>, bool)> {
    let layout = Layout::read(file, size)?;
    let map = crate::partitions::inspect_with_sector_size(&layout, file, size, sector_size.into())?;
    if let Some(map) = map {
        let selected: Vec<_> = map
            .partitions
            .iter()
            .filter(|p| custom.is_none_or(|offset| offset == p.offset))
            .map(|p| Volume {
                offset: p.offset,
                end: p.offset + p.length,
                sector_size: map.sector_bytes as u32,
            })
            .collect();
        let skipped_extended =
            custom.is_none() && map.primary_status == "extended_partition_requires_offset";
        if !selected.is_empty() || skipped_extended {
            return Ok((selected, skipped_extended));
        }
    }
    let offset = custom.unwrap_or(0);
    if !offset.is_multiple_of(sector_size.into()) || offset >= size {
        return Err(invalid(
            "choose a sector-aligned filesystem byte offset inside the image",
        ));
    }
    Ok((
        vec![Volume {
            offset,
            end: size,
            sector_size,
        }],
        false,
    ))
}

// Sleuth Kit assigns FAT short-directory entries metadata addresses starting
// at 3, with 32 bytes per entry after the last FAT. Verify classic FAT BPB
// fields first: numeric addresses have different meanings on other filesystems.
fn fat_root_offset(file: &mut File, volume: &Volume) -> io::Result<Option<u64>> {
    file.seek(SeekFrom::Start(volume.offset))?;
    let mut boot = [0; 512];
    file.read_exact(&mut boot)?;
    let sector = u64::from(u16::from_le_bytes([boot[11], boot[12]]));
    let reserved = u64::from(u16::from_le_bytes([boot[14], boot[15]]));
    let copies = u64::from(boot[16]);
    let size16 = u16::from_le_bytes([boot[22], boot[23]]);
    let fat_size = if size16 == 0 && &boot[82..90] == b"FAT32   " {
        u64::from(u32::from_le_bytes(boot[36..40].try_into().unwrap()))
    } else if size16 > 0 && matches!(&boot[54..62], b"FAT12   " | b"FAT16   " | b"FAT     ") {
        u64::from(size16)
    } else {
        return Ok(None);
    };
    if boot[510..] != [0x55, 0xaa]
        || !matches!(sector, 512 | 1024 | 2048 | 4096)
        || !boot[13].is_power_of_two()
        || reserved == 0
        || !matches!(copies, 1 | 2)
        || fat_size == 0
    {
        return Ok(None);
    }
    Ok(volume
        .offset
        .checked_add((reserved + copies * fat_size) * sector)
        .filter(|&n| n < volume.end))
}

fn list_allocated(
    file: &mut File,
    path: &Path,
    vol: &Volume,
    filter: &str,
    include_hidden: bool,
    include_existing: bool,
) -> io::Result<Vec<Candidate>> {
    let fat_root = fat_root_offset(file, vol)?;
    let mut cmd = adapter_command("fls")?;
    cmd.args(["-u", "-r", "-p"]); // Include attributed directories so their children inherit hidden visibility.
    tsk_image_args(
        &mut cmd,
        path,
        vol.offset / u64::from(vol.sector_size),
        vol.sector_size,
    );
    let bytes = run_adapter_bytes(&mut cmd, Duration::from_secs(120), None, 16 * 1024 * 1024)?;
    let listing = String::from_utf8_lossy(&bytes);
    let mut hidden_dirs = HashSet::new();
    let mut result = Vec::new();
    for line in listing.lines() {
        let Some((header, name)) = line.split_once(":	") else {
            continue;
        };
        let mut fields = header.split_whitespace();
        let (Some(kind), Some(address)) = (fields.next(), fields.next()) else {
            continue;
        };
        if fields.next().is_some()
            || !super::valid_tsk_address(address)
            || !matches!(kind, "d/d" | "r/r" | "-/r")
        {
            continue;
        }
        let directory = kind == "d/d";
        if !directory && !matches_filter(filter, &safe_extension(name)) {
            continue;
        }
        let dot = name
            .split('/')
            .any(|part| part.starts_with('.') && part != "." && part != "..");
        let mut hidden = name
            .rsplit_once('/')
            .is_some_and(|(p, _)| hidden_dirs.contains(p));
        if !hidden
            && let Some(start) = fat_root
            && let Some(offset) = address
                .parse::<u64>()
                .ok()
                .and_then(|v| v.checked_sub(3))
                .and_then(|v| v.checked_mul(32))
                .and_then(|v| start.checked_add(v))
            && offset <= vol.end.saturating_sub(32)
        {
            file.seek(SeekFrom::Start(offset))?;
            let mut entry = [0; 32];
            file.read_exact(&mut entry)?;
            hidden = entry[0] != 0
                && entry[0] != 0xe5
                && entry[11] & 0x08 == 0
                && (entry[11] & 0x10 != 0) == directory
                && entry[11] & 2 != 0;
        }
        if hidden && directory {
            hidden_dirs.insert(name.to_owned());
        }
        if !directory
            && (if hidden || dot {
                include_hidden
            } else {
                include_existing
            })
        {
            result.push(Candidate {
                address: address.into(),
                path: name.into(),
                source: Source::Inode,
                provenance: if hidden {
                    "allocated_hidden_attribute"
                } else if dot {
                    "allocated_dot_path"
                } else {
                    "allocated_existing"
                },
            });
        }
    }
    Ok(result)
}

fn matches_filter(filter: &str, extension: &str) -> bool {
    let group = media_group(extension);
    filter == "all" || filter == group || filter == "media" && !group.is_empty()
}

fn list(
    file: &mut File,
    path: &Path,
    vol: &Volume,
    filter: &str,
    include_hidden: bool,
    include_existing: bool,
) -> io::Result<(Vec<Candidate>, &'static str, bool)> {
    let tsk = || -> io::Result<Vec<Candidate>> {
        adapter_command("icat")?;
        let mut cmd = adapter_command("fls")?;
        cmd.args(["-d", "-F", "-r", "-p"]);
        tsk_image_args(
            &mut cmd,
            path,
            vol.offset / u64::from(vol.sector_size),
            vol.sector_size,
        );
        let bytes = run_adapter_bytes(&mut cmd, Duration::from_secs(120), None, 16 * 1024 * 1024)?;
        Ok(tsk_deleted_entries(&String::from_utf8_lossy(&bytes))
            .map(|e| Candidate {
                address: e.address.into(),
                path: e.path.into(),
                source: Source::Inode,
                provenance: "deleted_record",
            })
            .collect())
    };
    if let Ok(mut entries) = tsk() {
        let mut complete = true;
        if include_hidden || include_existing {
            match list_allocated(file, path, vol, filter, include_hidden, include_existing) {
                Ok(hidden) => entries.extend(hidden),
                Err(_) => complete = false,
            }
        }
        return Ok((entries, "sleuth_kit", complete));
    }
    let (fat, deleted, hidden, existing) =
        staged_candidates(file, vol.end, vol.offset, include_hidden, include_existing)?;
    let fat = Rc::new(fat);
    let mut entries: Vec<_> = deleted
        .into_iter()
        .map(|e| Candidate {
            address: e.directory_entry_offset.to_string(),
            path: e.observed_short_name,
            source: Source::FreeSpan {
                start: e.assumed_data_offset,
                length: e.length,
            },
            provenance: "deleted_record",
        })
        .collect();
    let allocated = hidden
        .into_iter()
        .map(|e| (e, "allocated_hidden_attribute"))
        .chain(existing.into_iter().map(|e| (e, "allocated_existing")));
    entries.extend(allocated.map(|(e, provenance)| Candidate {
        address: e.directory_entry_offset.to_string(),
        path: e.observed_short_name,
        source: Source::AllocatedClusters {
            volume: Rc::clone(&fat),
            first: e.first_cluster,
            length: e.length,
        },
        provenance,
    }));
    Ok((entries, "fat32_free_span", true))
}

#[derive(Serialize)]
pub struct DeletedBatchProgress {
    pub phase: &'static str,
    pub completed: u64,
    pub total: Option<u64>,
    pub unit: &'static str,
}
fn byte_progress(
    phase: &'static str,
    progress: &mut impl FnMut(DeletedBatchProgress),
) -> impl FnMut(u64, u64) {
    let mut last = Instant::now();
    move |completed, total| {
        if completed == 0 || completed == total || last.elapsed() >= Duration::from_millis(200) {
            progress(DeletedBatchProgress {
                phase,
                completed,
                total: Some(total),
                unit: "bytes",
            });
            last = Instant::now();
        }
    }
}
struct Batch<'a> {
    staged: &'a Path,
    output: &'a Path,
    remaining_bytes: u64,
    deadline: Instant,
    items: Vec<DeletedBatchItem>,
}

impl Batch<'_> {
    fn extract(
        &mut self,
        file: &mut File,
        volume: &Volume,
        candidate: &Candidate,
        extension: &str,
        progress: &mut impl FnMut(DeletedBatchProgress),
    ) -> io::Result<(String, String, u64)> {
        let mut tmp = tempfile::NamedTempFile::new_in(self.output)?;
        let limit = self.remaining_bytes.min(volume.end - volume.offset);
        match candidate.source {
            Source::AllocatedClusters {
                ref volume,
                first,
                length,
            } => {
                if length > limit {
                    return Err(invalid("candidate exceeds output budget"));
                }
                volume.copy_allocated(
                    file,
                    first,
                    length,
                    &mut tmp,
                    byte_progress("copying_candidate", progress),
                )?;
            }
            Source::FreeSpan { start, length } => {
                if length > limit {
                    return Err(invalid("candidate exceeds output budget"));
                }
                file.seek(SeekFrom::Start(start))?;
                let mut notify = byte_progress("copying_candidate", progress);
                let mut copied = 0;
                let mut buf = vec![0; 128 * 1024];
                notify(0, length);
                while copied < length {
                    let count = (length - copied).min(buf.len() as u64) as usize;
                    file.read_exact(&mut buf[..count])?;
                    tmp.write_all(&buf[..count])?;
                    copied += count as u64;
                    notify(copied, length);
                }
            }
            Source::Inode => {
                let mut icat = adapter_command("icat")?;
                if candidate.provenance == "deleted_record" {
                    icat.arg("-r");
                }
                tsk_image_args(
                    &mut icat,
                    self.staged,
                    volume.offset / u64::from(volume.sector_size),
                    volume.sector_size,
                );
                icat.arg(&candidate.address)
                    .stdout(Stdio::from(tmp.reopen()?));
                let timeout = self
                    .deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_secs(300));
                let mut last = Instant::now();
                let mut notify = |bytes| {
                    progress(DeletedBatchProgress {
                        phase: "copying_candidate",
                        completed: bytes,
                        total: None,
                        unit: "bytes",
                    })
                };
                notify(0);
                wait_recovery_helper(&mut icat, timeout, || {
                    let bytes = tmp.as_file().metadata()?.len();
                    if last.elapsed() >= Duration::from_millis(200) {
                        notify(bytes);
                        last = Instant::now();
                    }
                    Ok(bytes <= limit)
                })?;
                notify(tmp.as_file().metadata()?.len());
            }
        }
        let bytes = tmp.as_file().metadata()?.len();
        if bytes == 0 || bytes > limit {
            return Err(invalid("empty or excessive candidate"));
        }
        tmp.as_file_mut().rewind()?;
        let mut digest = Sha256::new();
        let mut has_data = false;
        let mut buf = vec![0; 128 * 1024];
        loop {
            let n = tmp.read(&mut buf)?;
            if n == 0 {
                break;
            }
            has_data = has_data || buf[..n].iter().any(|b| *b != 0);
            digest.update(&buf[..n]);
        }
        if !has_data {
            return Err(invalid("only zero bytes remain"));
        }
        tmp.as_file().sync_all()?;
        let filename = format!("candidate-{:06}.{extension}", self.items.len() + 1);
        tmp.persist_noclobber(self.output.join(&filename))
            .map_err(|e| e.error)?;
        self.remaining_bytes -= bytes;
        Ok((filename, format!("{:x}", digest.finalize()), bytes))
    }
}

pub(super) struct AllocatedFiles {
    pub hidden: bool,
    pub existing: bool,
}

pub(super) fn collect_filesystem(
    path: &Path,
    data: &Path,
    filter: &str,
    volume_offset: Option<u64>,
    sector_size: u32,
    allocated: AllocatedFiles,
    progress: &mut impl FnMut(DeletedBatchProgress),
) -> io::Result<(Vec<DeletedBatchItem>, Vec<DeletedVolume>, bool)> {
    let AllocatedFiles {
        hidden: include_hidden,
        existing: include_existing,
    } = allocated;
    let mut file = open_image(path)?;
    let size = file.metadata()?.len();
    let (candidates, skipped_extended) = volumes(&mut file, size, volume_offset, sector_size)?;

    let mut batch = Batch {
        staged: path,
        output: data,
        remaining_bytes: size,
        deadline: Instant::now() + ANALYSIS_TIME,
        items: Vec::new(),
    };
    let mut partial = skipped_extended || candidates.len() > MAX_VOLUMES;
    let mut scanned = Vec::new();
    if skipped_extended {
        scanned.push(DeletedVolume {
            offset: 0,
            engine: "mbr",
            status: "extended_partition_requires_filesystem_offset",
        });
    }
    for (index, volume) in candidates.iter().take(MAX_VOLUMES).enumerate() {
        progress(DeletedBatchProgress {
            phase: "listing",
            completed: index as u64,
            total: Some(candidates.len() as u64),
            unit: "volumes",
        });
        if batch.items.len() >= MAX_ENTRIES || Instant::now() >= batch.deadline {
            partial = true;
            break;
        }
        let Ok((mut entries, engine, allocated_available)) = list(
            &mut file,
            path,
            volume,
            filter,
            include_hidden,
            include_existing,
        ) else {
            scanned.push(DeletedVolume {
                offset: volume.offset,
                engine: "none",
                status: "filesystem_unreadable_or_helpers_unavailable",
            });
            partial = true;
            continue;
        };
        let mut status = if allocated_available {
            "examined"
        } else {
            partial = true;
            "allocated_listing_unavailable"
        };
        let mut seen = HashSet::new();
        entries.retain(|e| {
            matches_filter(filter, &safe_extension(&e.path))
                && seen.insert((e.provenance, e.address.clone(), e.path.clone()))
        });
        let total = entries.len() as u64;
        progress(DeletedBatchProgress {
            phase: "recovering",
            completed: 0,
            total: Some(total),
            unit: "files",
        });
        for (index, entry) in entries.into_iter().enumerate() {
            let extension = safe_extension(&entry.path);
            if batch.items.len() >= MAX_ENTRIES
                || batch.remaining_bytes == 0
                || Instant::now() >= batch.deadline
            {
                status = "output_or_time_limit";
                partial = true;
                break;
            }
            let extraction = batch.extract(&mut file, volume, &entry, &extension, progress);
            let mut item = DeletedBatchItem {
                provenance: entry.provenance,
                volume_offset: volume.offset,
                address: entry.address,
                original_path: entry.path,
                status: "candidate".to_owned(),
                saved: None,
                sha256: None,
                bytes: 0,
            };
            match extraction {
                Ok((name, hash, bytes)) => {
                    item.saved = Some(name);
                    item.sha256 = Some(hash);
                    item.bytes = bytes;
                }
                Err(e) if !super::recoverable_scan_error(&e) => return Err(e),
                Err(e) => {
                    item.status = e.to_string();
                    partial = true;
                }
            }
            batch.items.push(item);
            progress(DeletedBatchProgress {
                phase: "recovering",
                completed: index as u64 + 1,
                total: Some(total),
                unit: "files",
            });
        }
        scanned.push(DeletedVolume {
            offset: volume.offset,
            engine,
            status,
        });
    }
    Ok((batch.items, scanned, partial))
}

/// Recover regular files named by deleted filesystem records from a single staged raw image.
/// Every output is a candidate; returned bytes can have been reused after deletion.
pub fn recover_deleted_batch(
    image: &Path,
    output_parent: &Path,
    filter: &str,
    volume_offset: Option<u64>,
    sector_size: u32,
) -> io::Result<DeletedBatchReport> {
    recover_deleted_batch_with_progress(
        image,
        output_parent,
        filter,
        volume_offset,
        sector_size,
        false,
        |_| {},
    )
}

pub fn recover_deleted_batch_with_progress(
    image: &Path,
    output_parent: &Path,
    filter: &str,
    volume_offset: Option<u64>,
    sector_size: u32,
    include_hidden: bool,
    mut progress: impl FnMut(DeletedBatchProgress),
) -> io::Result<DeletedBatchReport> {
    if !matches!(filter, "media" | "photos" | "videos" | "audio" | "all") {
        return Err(invalid("unknown deleted file filter"));
    }
    if !matches!(sector_size, 512 | 4096) {
        return Err(invalid("sector size must be 512 or 4096"));
    }
    let offset = volume_offset.unwrap_or(0);
    if !offset.is_multiple_of(sector_size.into()) {
        return Err(invalid("the filesystem byte offset must be sector aligned"));
    }
    let started = now_ms();
    progress(DeletedBatchProgress {
        phase: "staging",
        completed: 0,
        total: None,
        unit: "bytes",
    });
    let (_evidence, path, hash) = stage_raw_image_progress(
        image,
        output_parent,
        offset / u64::from(sector_size),
        sector_size,
        byte_progress("staging", &mut progress),
    )?;
    let (result, data) = stage(output_parent)?;
    let (items, scanned, partial) = collect_filesystem(
        &path,
        &data,
        filter,
        volume_offset,
        sector_size,
        AllocatedFiles {
            hidden: include_hidden,
            existing: false,
        },
        &mut progress,
    )?;
    let mut file = open_image(&path)?;
    let size = file.metadata()?.len();
    progress(DeletedBatchProgress {
        phase: "verifying",
        completed: 0,
        total: None,
        unit: "bytes",
    });
    let before = file.metadata()?;
    {
        let mut notify = byte_progress("verifying", &mut progress);
        if crate::source::hash_image_with(&mut file, size, |at, bytes| {
            notify(at + bytes.len() as u64, size)
        })? != hash
            || !crate::source::same_file_state(&before, &file.metadata()?)
        {
            return Err(invalid("the staged image changed during analysis"));
        }
    }
    let recovered = items
        .iter()
        .filter(|i| i.saved.is_some() && i.provenance == "deleted_record")
        .count();
    let hidden = items
        .iter()
        .filter(|i| i.saved.is_some() && i.provenance != "deleted_record")
        .count();
    let skipped = items.len() - recovered - hidden;
    write_analysis(
        &data,
        &json!({
            "schema_version":1, "source_sha256":hash, "filter":filter, "volumes":scanned, "items":items,
            "recovered":recovered,"hidden":hidden,"include_hidden":include_hidden,"skipped":skipped,"partial":partial,
            "interpretation":"Deleted records and explicitly requested allocated hidden files are tagged separately. Data can be incomplete or reused. Media filters use the recorded file extension. FAT32 fallback assumes contiguous, currently unallocated clusters. Hashes identify the exported bytes."
        }),
    )?;
    let files = crate::inventory(&data)?;
    for item in items.iter().filter(|i| i.saved.is_some()) {
        let verified = item.saved.as_ref().and_then(|name| files.files.get(name));
        if !verified
            .is_some_and(|f| Some(&f.sha256) == item.sha256.as_ref() && f.length == item.bytes)
        {
            return Err(invalid("candidate readback differs from extracted bytes"));
        }
    }
    let acquisition = finish(
        result,
        files,
        "deleted_filesystem_batch",
        image.display().to_string(),
        filter,
        started,
        "verified_staging_and_hashed_candidates",
    )?;
    progress(DeletedBatchProgress {
        phase: "complete",
        completed: items.len() as u64,
        total: Some(items.len() as u64),
        unit: "files",
    });
    Ok(DeletedBatchReport {
        source: image.to_owned(),
        source_sha256: hash,
        manifest: acquisition.output.join("data/omnirecovery-analysis.json"),
        output: acquisition.output,
        recovered,
        hidden,
        items: items.into_iter().take(100).collect(),
        skipped,
        partial,
        volumes: scanned,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn honors_4kn_mbr_partition_lbas_and_standalone_custom_offsets() -> io::Result<()> {
        let mut file = tempfile::tempfile()?;
        file.set_len(32 * 4096)?;
        let mut mbr = [0; 512];
        mbr[450] = 7;
        mbr[454..458].copy_from_slice(&2u32.to_le_bytes());
        mbr[458..462].copy_from_slice(&8u32.to_le_bytes());
        mbr[510..512].copy_from_slice(&[0x55, 0xaa]);
        file.write_all(&mbr)?;
        let (map, _) = volumes(&mut file, 32 * 4096, None, 4096)?;
        assert_eq!(map.len(), 1);
        assert_eq!(
            (map[0].offset, map[0].end, map[0].sector_size),
            (8192, 40960, 4096)
        );
        let (custom, _) = volumes(&mut file, 32 * 4096, Some(4096), 4096)?;
        assert_eq!(custom[0].sector_size, 4096);
        assert!(volumes(&mut file, 32 * 4096, Some(512), 4096).is_err());
        Ok(())
    }
}
