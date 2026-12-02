//! Combined analysis of acquired exports and raw images.
use crate::acquisition::{finish, now_ms, stage};
use crate::external_analysis::{analyze_staged_features, stage_raw_image};
use crate::source::invalid;
use crate::{AcquisitionReport, ArtifactKind, ImageEngine, inspect_artifact, inventory};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::Path;

fn save(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let file = File::create_new(path)?;
    serde_json::to_writer(&file, value)?;
    file.sync_all()
}

fn profile(relative: &str) -> Option<ArtifactKind> {
    use ArtifactKind::*;
    let lower = relative.to_ascii_lowercase();
    let name = lower.rsplit('/').next()?;
    Some(match name {
        "mmssms.db" => AndroidSms,
        "calllog.db" => AndroidCalls,
        "contacts2.db" => AndroidContactNames,
        "external.db" | "external_primary.db" => AndroidTrashedMedia,
        "sms.db" | "3d0d7e5fb2ce288813306e4d4636395e047a3d28" => IosSms,
        "callhistory.storedata" => IosCalls,
        "addressbook.sqlitedb" => IosContactNames,
        "manifest.db" => IosBackupManifest,
        "msgstore.db" => WhatsappDatabase,
        "_chat.txt" => WhatsappExport,
        "result.json" => TelegramExport,
        "packages.json" => AndroidqfPackages,
        "summary.json" if lower.ends_with("metadata/summary.json") => AndroidRecoverySummary,
        "history" => ChromiumHistory,
        "places.sqlite" => FirefoxHistory,
        "inspection.json" => CompanionInspection,
        _ if name.ends_with(".metadata.json") => PirogueMetadata,
        _ if name.ends_with(".har") => PirogueHar,
        _ if name.ends_with(".csv") && lower.split('/').any(|part| part.contains("aflogical")) => {
            AfLogicalCsv
        }
        _ if name.ends_with(".tsv") && lower.split('/').any(|part| part.contains("openmf")) => {
            OpenMfTsv
        }
        _ => return None,
    })
}

pub fn analyze_mobile_export(source: &Path, destination: &Path) -> io::Result<AcquisitionReport> {
    let started = now_ms();
    if fs::canonicalize(destination)?.starts_with(fs::canonicalize(source)?) {
        return Err(invalid(
            "choose a destination outside the acquired phone export",
        ));
    }
    let inputs = inventory(source)?;
    let (job, data) = stage(destination)?;
    let mut results = Vec::new();
    for (relative, file) in &inputs.files {
        let path = source.join(relative);
        let gallery = matches!(path.extension().and_then(|v| v.to_str()), Some("0" | "1"))
            && matches!(
                path.file_stem().and_then(|v| v.to_str()),
                Some("imgcache" | "micro" | "mini" | "nano")
            );
        if gallery {
            let mut entry =
                json!({"parser":"gallery2", "source":relative, "source_sha256":file.sha256});
            match crate::extract_gallery_cache(&path, &data) {
                Ok(report) => {
                    let details: Value = serde_json::from_reader(File::open(
                        report.output.join("data/gallery-records.json"),
                    )?)?;
                    if details["source_sha256"].as_str() != Some(file.sha256.as_str()) {
                        return Err(invalid("Gallery cache changed since inventory"));
                    }
                    entry["status"] = json!("parsed");
                    entry["report"] = json!(report.output.file_name().and_then(|v| v.to_str()));
                    entry["previews"] = details["thumbnails"].clone();
                    entry["partial"] = details["partial"].clone();
                }
                Err(error) => {
                    entry["status"] = json!("failed");
                    entry["error"] = json!(error.to_string());
                }
            }
            results.push(entry);
            continue;
        }
        let Some(kind) = profile(relative) else {
            continue;
        };
        let mut entry = json!({"source":relative,"source_sha256":file.sha256,"parser":kind});
        match inspect_artifact(&source.join(relative), kind, 1000) {
            Ok(report) if report.source_sha256 == file.sha256 => {
                let name = format!("artifact-{}.json", results.len() + 1);
                save(&data.join(&name), &report)?;
                entry["report"] = json!(name);
                entry["records"] = json!(report.records.len());
                entry["has_more"] = json!(report.has_more);
                entry["status"] = json!("parsed");
            }
            Ok(_) => entry["error"] = json!("source changed since inventory"),
            Err(error) => entry["error"] = json!(error.to_string()),
        }
        if entry.get("error").is_some() {
            entry["status"] = json!("failed");
        }
        results.push(entry);
    }
    save(&data.join("inventory.json"), &inputs)?;
    save(
        &data.join("summary.json"),
        &json!({"schema_version":1,"files_inventoried":inputs.files.len(),
        "skipped_paths":inputs.skipped.len(),"matched_sources":results.len(),"results":results}),
    )?;
    finish(
        job,
        inventory(&data)?,
        "mobile_export_analysis",
        source.display().to_string(),
        "recognized mobile and collector artifacts",
        started,
        "source_hashes_and_hashed_reports",
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, clap::ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageCheck {
    Media,
    Partitions,
    Photorec,
    BulkExtractor,
    Foremost,
    Scalpel,
}

pub fn analyze_image_suite(
    image: &Path,
    destination: &Path,
    checks: &[ImageCheck],
) -> io::Result<AcquisitionReport> {
    if checks.is_empty() || checks.iter().collect::<HashSet<_>>().len() != checks.len() {
        return Err(invalid(
            "select at least one engine and select each engine once",
        ));
    }
    let started = now_ms();
    let (_stage, path, hash) = stage_raw_image(image, destination, 0, 512)?;
    let (job, data) = stage(destination)?;
    let mut results = Vec::new();
    for &check in checks {
        let result: io::Result<Value> = (|| {
            let engine = match check {
                ImageCheck::BulkExtractor => Some(ImageEngine::BulkExtractor),
                ImageCheck::Foremost => Some(ImageEngine::Foremost),
                ImageCheck::Scalpel => Some(ImageEngine::Scalpel),
                _ => None,
            };
            if check == ImageCheck::Media {
                let report = crate::scan(&path)?;
                save(&data.join("media.json"), &report)?;
                return Ok(
                    json!({"report":"media.json","findings":report.findings.len(),"coverage_complete":report.observed_ranges_fully_scanned}),
                );
            }
            let report = match engine {
                Some(engine) => analyze_staged_features(engine, image, &path, &hash, &data, None)?,
                None if check == ImageCheck::Partitions => crate::testdisk_list(&path, &data)?,
                None => crate::photorec_carve(&path, &data)?,
            };
            Ok(
                json!({"report":report.output.file_name().and_then(|p|p.to_str()),"files":report.files.files.len()}),
            )
        })();
        results.push(match result {
            Ok(value) => json!({"engine":check,"status":"completed","result":value}),
            Err(e) => json!({"engine":check,"status":"failed","error":e.to_string()}),
        });
    }
    if crate::verify_file(&path)?.sha256 != hash {
        return Err(invalid("working image changed during analysis"));
    }
    save(
        &data.join("summary.json"),
        &json!({"schema_version":1,"source_sha256":hash,"results":results}),
    )?;
    finish(
        job,
        inventory(&data)?,
        "combined_image_analysis",
        image.display().to_string(),
        "selected image engines",
        started,
        "verified_staging_and_hashed_reports",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn mobile_summary_preserves_partial_results_and_manifest() -> io::Result<()> {
        let source = tempdir()?;
        let out = tempdir()?;
        fs::write(
            source.path().join("packages.json"),
            br#"[{"name":"org.example.fixture","uid":10001}]"#,
        )?;
        fs::write(source.path().join("sms.db"), b"damaged")?;
        fs::write(source.path().join("untouched.bin"), b"intact")?;
        let report = analyze_mobile_export(source.path(), out.path())?;
        let summary: Value =
            serde_json::from_reader(File::open(report.output.join("data/summary.json"))?)?;
        assert_eq!(summary["files_inventoried"], 3);
        assert_eq!(summary["matched_sources"], 2);
        assert_eq!(summary["results"][0]["records"], 1);
        assert_eq!(summary["results"][1]["status"], "failed");
        crate::verify_acquisition(&report.output)?;
        assert!(analyze_mobile_export(source.path(), source.path()).is_err());
        Ok(())
    }

    #[test]
    fn image_suite_records_identifiable_input_even_with_zero_matches() -> io::Result<()> {
        let out = tempdir()?;
        let path = out.path().join("sd.img");
        fs::write(&path, [0; 8192])?;
        let report = analyze_image_suite(&path, out.path(), &[ImageCheck::Media])?;
        let summary: Value =
            serde_json::from_reader(File::open(report.output.join("data/summary.json"))?)?;
        assert_eq!(summary["source_sha256"], crate::verify_file(&path)?.sha256);
        assert_eq!(summary["results"][0]["result"]["findings"], 0);
        crate::verify_acquisition(&report.output)?;
        assert!(
            analyze_image_suite(&path, out.path(), &[ImageCheck::Media, ImageCheck::Media])
                .is_err()
        );
        Ok(())
    }
}
