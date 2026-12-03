//! Recover readable media copies from a prior logical phone capture or Finder backup.
use crate::acquisition::{copy_image, finish, now_ms, stage};
use crate::source::{invalid, is_reparse_point, open_image, same_file_state};
use crate::{catalogue, catalogue_file, inventory, verify_acquisition};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

mod android_case;
pub(crate) mod cache_objects;

const MAX_MEDIA: usize = 25_000;
const MAX_APPLE_ROWS: usize = 1_000_000;

struct Entry {
    logical: String,
    domain: String,
    physical: String,
    collector: Option<android_case::Attribution>,
}

fn group(path: &str) -> &'static str {
    crate::catalogue::media_group(
        &Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase(),
    )
}
fn directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !is_reparse_point(&m))
}

fn apple_root(root: &Path) -> io::Result<Option<PathBuf>> {
    let markers = |p: &Path| {
        ["Manifest.db", "Manifest.mbdb", "Manifest.plist"]
            .iter()
            .any(|m| p.join(m).symlink_metadata().is_ok())
    };
    if markers(root) {
        return Ok(Some(root.into()));
    }
    let mut found = None;
    for child in fs::read_dir(root)? {
        let child = child?.path();
        if directory(&child) && markers(&child) {
            if found.is_some() {
                return Err(invalid(
                    "Several device backups were found. Choose a single device backup folder.",
                ));
            }
            found = Some(child);
        }
    }
    Ok(found)
}

fn apple_entries(root: &Path) -> io::Result<(Vec<Entry>, String, bool)> {
    let db_path = root.join("Manifest.db");
    let mut magic = [0; 16];
    if !open_image(&db_path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_ok()
        || &magic != b"SQLite format 3\0"
    {
        return Err(invalid(
            "The iPhone backup needs a readable Manifest.db. Choose an unencrypted modern backup or an already decrypted working copy.",
        ));
    }
    let (_snapshot, db, hash) = crate::artifacts::readonly_database_snapshot(&db_path)?;
    let table:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_list WHERE schema='main' AND type='table' AND name='Files')",[],|r|r.get(0)).map_err(io::Error::other)?;
    if !table {
        return Err(invalid("The iPhone backup has no regular Files table."));
    }
    let mut statement = db
        .prepare("SELECT fileID,domain,relativePath FROM main.Files WHERE flags=1 LIMIT ?1")
        .map_err(io::Error::other)?;
    let mut rows = statement
        .query([(MAX_APPLE_ROWS + 1) as i64])
        .map_err(io::Error::other)?;
    let mut entries = Vec::new();
    let mut seen = 0;
    let mut partial = false;
    while let Some(row) = rows.next().map_err(io::Error::other)? {
        seen += 1;
        if seen > MAX_APPLE_ROWS || entries.len() == MAX_MEDIA {
            partial = true;
            break;
        }
        let path: String = row.get(2).map_err(io::Error::other)?;
        if group(&path).is_empty() {
            continue;
        }
        let id: String = row.get(0).map_err(io::Error::other)?;
        let domain: String = row.get(1).map_err(io::Error::other)?;
        if id.len() != 40
            || !id.bytes().all(|b| b.is_ascii_hexdigit())
            || path.len() > 4096
            || domain.len() > 512
        {
            partial = true;
            continue;
        }
        // The logical path is evidence, never a destination or a host lookup path.
        entries.push(Entry {
            logical: path,
            collector: None,
            domain,
            physical: format!("{}/{}", &id[..2], id),
        });
    }
    Ok((entries, hash, partial))
}

pub fn recover_backup_media(
    source: &Path,
    destination: &Path,
    mut progress: impl FnMut(&str, u64, Option<u64>),
) -> io::Result<Value> {
    if !directory(source) {
        return Err(invalid(
            "Choose an Android export or an iPhone backup folder.",
        ));
    }
    let source = fs::canonicalize(source)?;
    let destination = fs::canonicalize(destination)?;
    if destination.starts_with(&source) {
        return Err(invalid(
            "Choose an output folder outside the source backup.",
        ));
    }
    progress("Checking the backup source", 0, None);
    let verified = if source.join("acquisition.json").exists() {
        Some(verify_acquisition(&source)?)
    } else {
        None
    };
    let payload = if verified.is_some() {
        source.join("data")
    } else {
        source.clone()
    };
    if payload.join("capture.dd").is_file() {
        return Err(invalid(
            "Choose Combined media scan for the capture.dd raw image.",
        ));
    }
    let apple = apple_root(&payload)?;
    let root = apple.as_deref().unwrap_or(&payload);
    let case = if apple.is_none() {
        android_case::load(root)?
    } else {
        None
    };
    let mut collector_reports = None;
    let (entries, index_hash, mut partial) = if let Some(case) = case {
        collector_reports = Some(case.reports);
        (case.entries, None, case.partial)
    } else if apple.is_some() {
        let (entries, hash, truncated) = apple_entries(root)?;
        (entries, Some(hash), truncated)
    } else {
        let files = catalogue(root, None, "")?;
        let incomplete = files.limit_reached || files.skipped != 0;
        (
            files
                .entries
                .into_iter()
                .filter(|f| {
                    !group(&f.path).is_empty()
                        || cache_objects::candidate(
                            &Path::new(root.file_name().unwrap_or_default()).join(&f.path),
                        )
                })
                .map(|f| Entry {
                    collector: None,
                    physical: f.path.clone(),
                    logical: f.path,
                    domain: String::new(),
                })
                .collect(),
            None,
            incomplete,
        )
    };
    let started = now_ms();
    let (staging, data) = stage(&destination)?;
    let mut items = Vec::new();
    let mut copies: BTreeMap<String, (String, u64)> = BTreeMap::new();
    let mut skipped = 0usize;
    let mut cache_objects_checked = 0u64;
    let mut cache_objects_unrecognized = 0u64;
    let mut cache_objects_saved = 0u64;
    let mut cache_budget: u64 = 2 * 1024 * 1024 * 1024;
    let mut last = std::time::Instant::now();
    let total = entries.len() as u64;
    progress("Recovering media from the backup", 0, Some(total));
    for (i, entry) in entries.iter().enumerate() {
        let path = &entry.logical;
        let media_name = if entry.collector.is_some() {
            &entry.physical
        } else {
            path
        };
        let kind = if let Some(c) = &entry.collector {
            c.provenance
        } else if crate::phone_browse::trash_candidate(path) {
            "retained_trash_path"
        } else if path.split('/').any(|p| p.starts_with('.') && p.len() > 1) {
            "hidden_backup_path"
        } else {
            "existing_in_backup"
        };
        // Unavailable source objects are reported. Output I/O failures abort the staged job.
        let opened = catalogue_file(root, &entry.physical).and_then(|path| open_image(&path));
        let mut result = json!({"original_path":path,"domain":entry.domain,"backup_object":entry.physical,"provenance":kind,"category":group(media_name)});
        if let Some(c) = &entry.collector {
            result["collector"] = c.metadata.clone();
            result["collector_sha256"] = json!(c.sha256);
        }
        let inspect_cache =
            apple.is_none() && entry.collector.is_none() && group(media_name).is_empty();
        match opened {
            Ok(mut file) if file.metadata()?.len() > 0 => {
                let before = file.metadata()?;
                if inspect_cache {
                    if before.len() > 128 * 1024 * 1024 || before.len() > cache_budget {
                        partial = true;
                        skipped += 1;
                        result["status"] = json!("cache_scan_limit");
                        items.push(result);
                        continue;
                    }
                    cache_budget -= before.len();
                    cache_objects_checked += 1;
                }
                let mut tmp = tempfile::NamedTempFile::new_in(&data)?;
                let sha = copy_image(&mut file, tmp.as_file_mut(), before.len(), |_, _| {})?;
                if !same_file_state(&before, &file.metadata()?) {
                    return Err(invalid("A backup file changed during copying."));
                }
                if entry
                    .collector
                    .as_ref()
                    .is_some_and(|c| c.sha256 != sha || c.size.is_some_and(|s| s != before.len()))
                {
                    return Err(invalid(
                        "The collected media differs from its Android Recovery report. No files were published.",
                    ));
                }
                if let Some(v) = &verified {
                    let rel = root
                        .strip_prefix(&payload)
                        .map_err(io::Error::other)?
                        .join(&entry.physical)
                        .to_string_lossy()
                        .replace('\\', "/");
                    if !v
                        .files
                        .get(&rel)
                        .is_some_and(|old| old.sha256 == sha && old.length == before.len())
                    {
                        return Err(invalid(
                            "The backup no longer matches its verified acquisition manifest.",
                        ));
                    }
                }
                let cache_ext = if inspect_cache {
                    let Some(ext) = cache_objects::validate(tmp.as_file_mut(), before.len())?
                    else {
                        cache_objects_unrecognized += 1;
                        continue;
                    };
                    result["category"] = json!(crate::catalogue::media_group(ext));
                    result["provenance"] = json!("validated_app_cache_object");
                    result["detected_extension"] = json!(ext);
                    cache_objects_saved += 1;
                    Some(ext)
                } else {
                    None
                };
                let name = if let Some((name, _)) = copies.get(&sha) {
                    name.clone()
                } else {
                    let ext = cache_ext
                        .or_else(|| Path::new(media_name).extension().and_then(|e| e.to_str()))
                        .unwrap_or("bin")
                        .to_ascii_lowercase();
                    let name = format!("media-{:06}.{ext}", copies.len() + 1);
                    tmp.persist_noclobber(data.join(&name))
                        .map_err(|e| e.error)?;
                    copies.insert(sha.clone(), (name.clone(), before.len()));
                    name
                };
                result["saved"] = json!(name);
                result["sha256"] = json!(sha);
                result["bytes"] = json!(before.len());
            }
            _ => {
                partial = true;
                skipped += 1;
                result["status"] = json!("missing_unreadable_or_empty");
            }
        }
        items.push(result);
        if last.elapsed().as_millis() >= 200 || i + 1 == entries.len() {
            progress(
                "Recovering media from the backup",
                (i + 1) as u64,
                Some(total),
            );
            last = std::time::Instant::now();
        }
    }
    progress("Verifying recovered copies", 0, None);
    let platform = if collector_reports.is_some() {
        "android_recovery_case"
    } else if apple.is_some() {
        "ios_backup"
    } else {
        "logical_file_export"
    };
    let report = json!({"platform":platform,"manifest_db_sha256":index_hash,"collector_reports":collector_reports,"verified_acquisition":verified.is_some(),"unique":copies.len(),"observations":items.len(),"cache_objects_checked":cache_objects_checked,"cache_objects_unrecognized":cache_objects_unrecognized,"cache_objects_saved":cache_objects_saved,"partial":partial,"skipped":skipped,"items":items,"scope":"Files present in this backup. Comparison with the phone's current contents was not performed."});
    let mut manifest = fs::File::create_new(data.join("phone-media.json"))?;
    serde_json::to_writer_pretty(&mut manifest, &report)?;
    manifest.write_all(b"\n")?;
    manifest.sync_all()?;
    drop(manifest);
    let files = inventory(&data)?;
    for (hash, (name, size)) in &copies {
        if !files
            .files
            .get(name)
            .is_some_and(|file| file.sha256 == *hash && file.length == *size)
        {
            return Err(invalid("A saved media file failed verification."));
        }
    }
    let acquisition = finish(
        staging,
        files,
        "phone_backup_media",
        source.display().to_string(),
        platform,
        started,
        "source_read_and_saved_copy_sha256",
    )?;
    Ok(
        json!({"output":acquisition.output,"manifest":acquisition.output.join("data/phone-media.json"),"unique":copies.len(),"observations":items.len(),"cache_objects_checked":cache_objects_checked,"cache_objects_unrecognized":cache_objects_unrecognized,"cache_objects_saved":cache_objects_saved,"skipped":skipped,"partial":partial,"platform":platform}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovers_complete_cache_objects_with_misleading_names_and_rejects_posters_as_video() {
        use std::io::Cursor;
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let cache = src.path().join("cache");
        fs::create_dir(&cache).unwrap();
        let jpg = include_bytes!("../desktop/assets/demo.jpg");
        let png = include_bytes!("../desktop/assets/demo.png");
        let mp4 = include_bytes!("../desktop/assets/demo.mp4");
        fs::write(cache.join("picture-object"), png).unwrap();
        fs::write(cache.join("photo.cnt"), jpg).unwrap();
        fs::write(cache.join("browser.1.epoch.exo"), mp4).unwrap();
        fs::write(cache.join("video-poster.exo"), jpg).unwrap();
        fs::write(cache.join("truncated.cnt"), &jpg[..463]).unwrap();
        fs::write(cache.join("fragment.exo"), &mp4[..80]).unwrap();
        let mut webp = Cursor::new(Vec::new());
        image::load_from_memory(png)
            .unwrap()
            .write_to(&mut webp, image::ImageFormat::WebP)
            .unwrap();
        fs::write(cache.join("webpic.cnt"), webp.get_ref()).unwrap();
        let r = recover_backup_media(src.path(), dst.path(), |_, _, _| {}).unwrap();
        assert_eq!(r["unique"], 4);
        assert_eq!(r["cache_objects_saved"], 5);
        assert_eq!(r["cache_objects_unrecognized"], 2);
        let receipt: Value =
            serde_json::from_slice(&fs::read(r["manifest"].as_str().unwrap()).unwrap()).unwrap();
        for (path, ext, reference) in [
            ("cache/picture-object", "png", png.as_slice()),
            ("cache/photo.cnt", "jpg", jpg.as_slice()),
            ("cache/browser.1.epoch.exo", "mp4", mp4.as_slice()),
            ("cache/video-poster.exo", "jpg", jpg.as_slice()),
            ("cache/webpic.cnt", "webp", webp.get_ref().as_slice()),
        ] {
            let item = receipt["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["original_path"] == path)
                .unwrap();
            assert_eq!(item["detected_extension"], ext);
            assert_eq!(item["provenance"], "validated_app_cache_object");
            let saved = Path::new(r["output"].as_str().unwrap())
                .join("data")
                .join(item["saved"].as_str().unwrap());
            assert_eq!(fs::read(saved).unwrap(), reference);
        }
    }

    #[test]
    fn restores_hashed_iphone_objects_and_records_missing_payloads() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let id = "1234567890123456789012345678901234567890";
        let db = rusqlite::Connection::open(src.path().join("Manifest.db")).unwrap();
        db.execute_batch(
            "CREATE TABLE Files(fileID TEXT,domain TEXT,relativePath TEXT,flags INTEGER)",
        )
        .unwrap();
        for (key, path) in [
            (id, "Media/DCIM/1.HEIC"),
            (id, "Media/DCIM/2.HEIC"),
            (
                "2234567890123456789012345678901234567890",
                "Library/Voice/a.m4a",
            ),
        ] {
            db.execute(
                "INSERT INTO Files VALUES (?1,'CameraRollDomain',?2,1)",
                [key, path],
            )
            .unwrap();
        }
        drop(db);
        fs::create_dir(src.path().join("12")).unwrap();
        fs::write(src.path().join("12").join(id), b"known fixture payload").unwrap();
        let result = recover_backup_media(src.path(), dst.path(), |_, _, _| {}).unwrap();
        assert_eq!(result["unique"], 1);
        assert_eq!(result["observations"], 3);
        assert_eq!(result["skipped"], 1);
        let report: Value =
            serde_json::from_reader(fs::File::open(result["manifest"].as_str().unwrap()).unwrap())
                .unwrap();
        assert_eq!(report["items"][0]["saved"], report["items"][1]["saved"]);
        assert_eq!(
            fs::read(Path::new(result["output"].as_str().unwrap()).join("data/media-000001.heic"))
                .unwrap(),
            b"known fixture payload"
        );
    }
    #[test]
    fn records_retained_android_media_without_claiming_permanent_deletion() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        fs::write(src.path().join(".trashed-123-memo.amr"), b"voice fixture").unwrap();
        let result = recover_backup_media(src.path(), dst.path(), |_, _, _| {}).unwrap();
        let report: Value =
            serde_json::from_reader(fs::File::open(result["manifest"].as_str().unwrap()).unwrap())
                .unwrap();
        assert_eq!(report["items"][0]["provenance"], "retained_trash_path");
        assert_eq!(report["items"][0]["category"], "audio");
        assert!(recover_backup_media(src.path(), src.path(), |_, _, _| {}).is_err());
    }
}
