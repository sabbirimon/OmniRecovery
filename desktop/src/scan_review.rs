//! Review handles bind selected indices to one scan and its original source.
use super::*;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
};

#[derive(Clone, Serialize)]
struct Item {
    name: String,
    evidence: BTreeSet<String>,
    recoverable: bool,
    bytes: Option<u64>,
    sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    observations: Option<Value>,
    #[serde(skip)]
    path: String,
}
enum SourceData {
    Image {
        _work: tempfile::TempDir,
        data: PathBuf,
    },
    Phone {
        transport: omnirecovery::Transport,
        id: String,
        volume: String,
    },
}
struct Review {
    source: SourceData,
    label: String,
    items: Vec<Item>,
    partial: bool,
}
#[derive(Default)]
pub(super) struct Reviews(Mutex<HashMap<String, Arc<Review>>>);

impl Reviews {
    fn insert(&self, review: Review) -> Result<Value, String> {
        let mut key = [0; 16];
        getrandom::fill(&mut key).map_err(error)?;
        let token: String = key.iter().map(|b| format!("{b:02x}")).collect();
        let summary = json!({"token":token,"source":review.label,"partial":review.partial,"items":review.items});
        self.0
            .lock()
            .map_err(error)?
            .insert(token, Arc::new(review));
        Ok(summary)
    }
}

pub(super) fn image_review(
    reviews: &Reviews,
    work: tempfile::TempDir,
    report: &Value,
    source: &Path,
) -> Result<Value, String> {
    let data = Path::new(report["output"].as_str().ok_or("Missing scan directory")?).join("data");
    let rows = if report["method"] == "carve" {
        report["details"]["items"].clone()
    } else {
        let file = fs::File::open(data.join("omnirecovery-analysis.json")).map_err(error)?;
        let mut manifest: Value = serde_json::from_reader(file).map_err(error)?;
        manifest["items"].take()
    };
    let mut items = Vec::new();
    for row in rows.as_array().ok_or("Missing scan findings")? {
        let saved = row["saved"].as_str().unwrap_or_default();
        let path = if report["method"] == "carve" {
            saved.strip_prefix("data/").ok_or("Invalid scan path")?
        } else {
            saved
        };
        if !Path::new(path)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return Err("Invalid scan path".into());
        }
        let mut evidence = BTreeSet::new();
        let obs = row["observations"].as_array().into_iter().flatten();
        let mut name = row["original_path"].as_str();
        for r in std::iter::once(row).chain(obs) {
            name = name.or(r["original_path"].as_str());
            match r["provenance"].as_str() {
                Some("deleted_record") => {
                    evidence.insert("Deleted record".into());
                }
                Some(
                    "allocated_existing" | "allocated_hidden_attribute" | "allocated_dot_path",
                ) => {
                    evidence.insert("Present".into());
                }
                Some("signature_candidate" | "reassembled_candidate") => {
                    evidence.insert("Signature or fragment".into());
                }
                _ => {}
            }
        }
        if evidence.is_empty() {
            evidence.insert("Unknown".into());
        }
        items.push(Item {
            recoverable: !saved.is_empty(),
            name: name.unwrap_or(path).into(),
            observations: Some(
                row.get("observations")
                    .cloned()
                    .unwrap_or_else(|| json!([row])),
            ),
            path: path.into(),
            evidence,
            bytes: row["bytes"].as_u64(),
            sha256: if saved.is_empty() {
                None
            } else {
                Some(
                    row["sha256"]
                        .as_str()
                        .ok_or("Missing finding digest")?
                        .into(),
                )
            },
        });
    }
    reviews.insert(Review {
        source: SourceData::Image { _work: work, data },
        label: source.display().to_string(),
        items,
        partial: report["details"]["partial"] == true || report["failed"].as_u64().unwrap_or(0) > 0,
    })
}

#[tauri::command]
pub(super) async fn scan_phone_for_review(
    reviews: State<'_, Arc<Reviews>>,
    startup: State<'_, tool_window::Startup>,
    transport: omnirecovery::Transport,
    id: String,
    volume: String,
    method: String,
) -> Result<Value, String> {
    startup.check_phone(transport, &id)?;
    let reviews = reviews.inner().clone();
    work(move || {
        use omnirecovery::PhoneCategory::{CacheRemnants, Files, Trash};
        let categories = match method.as_str() {
            "existing" => vec![Files],
            "remnants" => vec![Trash, CacheRemnants],
            "combined" => vec![Files, Trash, CacheRemnants],
            _ => return Err("Choose a supported phone scan method.".into()),
        };
        let results = omnirecovery::scan_android_categories(transport, &id, &volume, &categories)
            .map_err(error)?;
        let mut entries = BTreeMap::<String, BTreeSet<String>>::new();
        let mut partial = false;
        let mut successful = 0;
        for (category, result) in categories.into_iter().zip(results) {
            let Ok(report) = result else {
                partial = true;
                continue;
            };
            successful += 1;
            partial |= report.partial;
            for row in report.entries {
                let labels = entries.entry(row.path).or_default();
                labels.insert(
                    match category {
                        Files => "Present",
                        Trash if row.media_store_id.is_some() => "In trash",
                        Trash => "Trash candidate",
                        _ => "Cache candidate",
                    }
                    .into(),
                );
            }
        }
        if successful == 0 {
            return Err("No selected phone checks could read this volume.".into());
        }
        let items = entries
            .into_iter()
            .map(|(name, evidence)| Item {
                path: name.clone(),
                name,
                evidence,
                recoverable: true,
                bytes: None,
                observations: None,
                sha256: None,
            })
            .collect();
        reviews.insert(Review {
            label: format!("{id} · {volume}"),
            source: SourceData::Phone {
                transport,
                id,
                volume,
            },
            items,
            partial,
        })
    })
    .await
}

#[tauri::command]
pub(super) fn close_scan_review(
    reviews: State<'_, Arc<Reviews>>,
    token: String,
) -> Result<(), String> {
    let old = reviews.0.lock().map_err(error)?.remove(&token);
    drop(old);
    Ok(())
}

#[tauri::command]
pub(super) async fn save_review_selection(
    app: AppHandle,
    reviews: State<'_, Arc<Reviews>>,
    token: String,
    indices: Vec<usize>,
) -> Result<Option<Value>, String> {
    let scan = reviews
        .0
        .lock()
        .map_err(error)?
        .get(&token)
        .cloned()
        .ok_or("Scan results have expired.")?;
    let indices: BTreeSet<_> = indices.into_iter().collect();
    if indices.is_empty()
        || indices
            .iter()
            .any(|i| !scan.items.get(*i).is_some_and(|item| item.recoverable))
    {
        return Err("Select valid findings from the scan.".into());
    }
    work(move || {
        let Some(folder) = picked(
            app.dialog()
                .file()
                .set_title("Save selected recovery results")
                .blocking_pick_folder(),
        )?
        else {
            return Ok(None);
        };
        save_selection(&scan, &indices, &folder).map(Some)
    })
    .await
}

fn save_selection(
    scan: &Review,
    indices: &BTreeSet<usize>,
    folder: &Path,
) -> Result<Value, String> {
    let stage = tempfile::Builder::new()
        .prefix("OmniRecovery-selected-")
        .tempdir_in(folder)
        .map_err(error)?;
    let mut outcomes = Vec::new();
    let mut saved = 0;
    for &idx in indices {
        let item = &scan.items[idx];
        let ext = Path::new(&item.path)
            .extension()
            .and_then(|s| s.to_str())
            .filter(|s| s.len() <= 12 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
            .unwrap_or("bin");
        let name = format!("item-{:06}.{ext}", idx + 1);
        let dest = stage.path().join(&name);
        let result = (|| -> Result<omnirecovery::ExportFile, String> {
            match &scan.source {
                SourceData::Phone {
                    transport,
                    id,
                    volume,
                } => omnirecovery::export_volume_file(*transport, id, volume, &item.path, &dest)
                    .map_err(error),
                SourceData::Image { data, .. } => {
                    let path = data.join(&item.path).canonicalize().map_err(error)?;
                    if !path.starts_with(data.canonicalize().map_err(error)?) {
                        return Err("Finding escaped scan folder".into());
                    }
                    fs::copy(path, &dest).map_err(error)?;
                    let verified = omnirecovery::verify_file(&dest).map_err(error)?;
                    if Some(&verified.sha256) != item.sha256.as_ref() {
                        return Err("Finding SHA-256 changed since the scan.".into());
                    }
                    Ok(verified)
                }
            }
        })();
        match result {
            Ok(file) => {
                saved += 1;
                outcomes.push(
                    json!({"finding":item,"saved":name,"sha256":file.sha256,"bytes":file.length}),
                );
            }
            Err(e) => {
                if dest.exists() {
                    fs::remove_file(&dest).map_err(error)?;
                }
                outcomes.push(json!({"finding":item,"error":e}));
            }
        }
    }
    let summary =
        json!({"source":scan.label,"saved":saved,"failed":indices.len()-saved,"items":outcomes});
    fs::write(
        stage.path().join("selection.json"),
        serde_json::to_vec_pretty(&summary).map_err(error)?,
    )
    .map_err(error)?;
    Ok(json!({"saved":saved,"failed":indices.len()-saved,"output":stage.keep()}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_retains_metadata_and_exports_only_verified_selections() {
        let work = tempfile::tempdir().unwrap();
        let parent = work.path().to_owned();
        let data = parent.join("scan/data");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("copy.dat"), b"original").unwrap();
        let digest = omnirecovery::verify_file(&data.join("copy.dat"))
            .unwrap()
            .sha256;
        let rows = json!([
            {"saved":"copy.dat","sha256":digest,"bytes":8,"observations":[
             {"original_path":"picture.dat","provenance":"deleted_record","address":"31"},
             {"provenance":"signature_candidate","offset":900}]},
            {"original_path":"missing.dat","provenance":"deleted_record","status":"overwritten"},
            {"saved":"copy.dat","sha256":"incorrect","provenance":"allocated_existing"}
        ]);
        fs::write(
            data.join("omnirecovery-analysis.json"),
            json!({"items":rows}).to_string(),
        )
        .unwrap();
        let report =
            json!({"method":"combined","output":parent.join("scan"),"details":{"partial":true}});
        let reviews = Reviews::default();
        let result = image_review(&reviews, work, &report, Path::new("source.img")).unwrap();
        assert_eq!(
            result["items"][0]["evidence"],
            json!(["Deleted record", "Signature or fragment"])
        );
        assert_eq!(result["items"][1]["recoverable"], false);
        assert_eq!(result["partial"], true);
        let scan = reviews
            .0
            .lock()
            .unwrap()
            .remove(result["token"].as_str().unwrap())
            .unwrap();
        let dest = tempfile::tempdir().unwrap();
        let exported = save_selection(&scan, &BTreeSet::from([0, 2]), dest.path()).unwrap();
        let out = Path::new(exported["output"].as_str().unwrap());
        assert_eq!(exported["saved"], 1);
        assert_eq!(exported["failed"], 1);
        assert_eq!(fs::read(out.join("item-000001.dat")).unwrap(), b"original");
        assert!(!out.join("item-000003.dat").exists());
        let manifest: Value =
            serde_json::from_slice(&fs::read(out.join("selection.json")).unwrap()).unwrap();
        assert_eq!(
            manifest["items"][0]["finding"]["observations"][1]["offset"],
            900
        );
        drop(scan);
        assert!(!parent.exists());
    }
}
