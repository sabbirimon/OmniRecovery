use super::*;
use serde_json::json;
use std::fs;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Target {
    Image,
    Android {
        transport: omnirecovery::Transport,
        id: String,
    },
}

#[derive(Deserialize)]
pub(super) struct Model {
    name: String,
    endpoint: Option<String>,
    token: Option<String>,
}

#[tauri::command]
pub(super) async fn run_investigation(
    app: AppHandle,
    state: State<'_, Shared>,
    startup: State<'_, tool_window::Startup>,
    target: Target,
    model: Option<Model>,
    recover: bool,
) -> Result<Value, String> {
    let image = match &target {
        Target::Image => Some(selected(&state, Source::Image)?),
        Target::Android { transport, id } => {
            startup.check_phone(*transport, id)?;
            if !matches!(
                transport,
                omnirecovery::Transport::Android | omnirecovery::Transport::AndroidWireless
            ) {
                return Err("Select an authorized Android phone.".into());
            }
            None
        }
    };
    work(move || {
        let dialog = app
            .dialog()
            .file()
            .set_title("Save investigation output")
            .blocking_pick_folder();
        let Some(folder) = picked(dialog)? else {
            return Ok(Value::Null);
        };
        let allowed: &[&str] = if image.is_some() {
            &["validated_media", "fat32_deleted_at_offset_zero"]
        } else {
            &[
                "shared_files",
                "hidden_files",
                "shared_trash",
                "encrypted_names",
            ]
        };
        let plan = if let Some(model) = model {
            let token = model.token.map(Zeroizing::new);
            omnirecovery::investigation_plan(
                &model.name,
                model.endpoint.as_deref(),
                token.as_ref().map(|s| s.as_str()),
                allowed,
            )
            .map_err(error)?
        } else {
            allowed.iter().map(|s| s.to_string()).collect()
        };
        workflows::tracked(&app, "assisted_investigation", || {
            execute(&target, image.as_deref(), &folder, &plan, recover)
        })
    })
    .await
}

fn execute(
    target: &Target,
    image: Option<&Path>,
    folder: &Path,
    plan: &[String],
    recover: bool,
) -> Result<Value, String> {
    let stage = tempfile::Builder::new()
        .prefix("OmniRecovery-investigation-")
        .tempdir_in(&folder)
        .map_err(error)?;
    let phone_scans = if let Target::Android { transport, id } = target {
        let categories = plan
            .iter()
            .map(|step| match step.as_str() {
                "shared_files" => Ok(omnirecovery::PhoneCategory::Files),
                "hidden_files" => Ok(omnirecovery::PhoneCategory::Hidden),
                "shared_trash" => Ok(omnirecovery::PhoneCategory::Trash),
                "encrypted_names" => Ok(omnirecovery::PhoneCategory::Encrypted),
                _ => Err("Invalid phone investigation step."),
            })
            .collect::<Result<Vec<_>, _>>()?;
        omnirecovery::android_shared_volumes(*transport, id)
            .map_err(error)?
            .into_iter()
            .map(|volume| {
                let reports =
                    omnirecovery::scan_android_categories(*transport, id, &volume, &categories);
                (volume, reports)
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let mut checks = vec![];
    let mut saved = 0usize;
    for (step_index, step) in plan.iter().enumerate() {
        let detail = match (target, step.as_str()) {
            (Target::Image, "validated_media") => {
                let path = image.ok_or("Select a disk image.")?;
                let scan = omnirecovery::scan(path).map_err(error)?;
                if recover {
                    for finding in &scan.findings {
                        let filename =
                            format!("offset-{}.{:?}", finding.offset, finding.media_type)
                                .to_lowercase();
                        omnirecovery::export_recovery(
                            path,
                            &scan.source_sha256,
                            finding.media_type,
                            finding.offset,
                            finding.length,
                            &finding.sha256,
                            &stage.path().join(filename),
                        )
                        .map_err(error)?;
                        saved += 1;
                    }
                }
                json!({"matches":scan.findings.len(),"report":scan})
            }
            (Target::Image, "fat32_deleted_at_offset_zero") => {
                match omnirecovery::scan_fat32_deleted(image.ok_or("Select a disk image.")?, 0) {
                    Ok(report) => json!({"matches":report.candidates.len(),"report":report}),
                    Err(e) => json!({"status":"unavailable","reason":e.to_string()}),
                }
            }
            (
                Target::Android { transport, id },
                "shared_files" | "hidden_files" | "shared_trash" | "encrypted_names",
            ) => {
                let mut results = vec![];
                let mut matches = 0;
                let mut partial = false;
                for (volume, reports) in &phone_scans {
                    let result = match reports
                        .as_ref()
                        .and_then(|reports| reports[step_index].as_ref())
                    {
                        Ok(result) => result,
                        Err(e) => {
                            partial = true;
                            results.push(json!({"volume":volume,"error":e.to_string()}));
                            continue;
                        }
                    };
                    partial |= result.partial;
                    matches += result.entries.len();
                    let mut copies = vec![];
                    if recover && step == "shared_trash" {
                        for entry in &result.entries {
                            let name = format!("trash-{saved:06}.bin");
                            let file = omnirecovery::export_volume_file(
                                *transport,
                                id,
                                volume,
                                &entry.path,
                                &stage.path().join(&name),
                            )
                            .map_err(error)?;
                            copies.push(
                                json!({"original":entry.path,"saved":name,"sha256":file.sha256}),
                            );
                            saved += 1;
                        }
                    }
                    results.push(json!({"volume":volume,"inventory":result,"copies":copies}));
                }
                json!({"matches":matches,"report":{"partial":partial,"volumes":results}})
            }
            _ => return Err("Invalid investigation step.".into()),
        };
        checks.push(json!({"check":step,"detail":detail}));
    }
    let summary:Vec<_>=checks.iter().map(|s|json!({"check":s["check"],"matches":s["detail"]["matches"],"status":s["detail"]["status"],"partial":s["detail"]["report"]["partial"]})).collect();
    let source = match target {
        Target::Image => image.ok_or("Select a disk image.")?.display().to_string(),
        Target::Android { id, .. } => id.clone(),
    };
    let bytes = serde_json::to_vec_pretty(
        &json!({"source":source,"checks":checks,"verified_copies":saved}),
    )
    .map_err(error)?;
    fs::write(stage.path().join("investigation.json"), bytes).map_err(error)?;
    Ok(json!({"output":stage.keep(),"checks":summary,"verified_copies":saved}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_recovery_creates_verified_file_and_report() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("sample.dd");
        let sample = include_bytes!("../assets/demo.jpg");
        std::fs::write(&source, sample).unwrap();
        let report = execute(
            &Target::Image,
            Some(&source),
            tmp.path(),
            &["validated_media".into()],
            true,
        )
        .unwrap();
        let folder = Path::new(report["output"].as_str().unwrap());
        assert_eq!(report["verified_copies"], 1);
        assert_eq!(std::fs::read(folder.join("offset-0.jpeg")).unwrap(), sample);
        assert!(folder.join("investigation.json").is_file());
    }
}

#[derive(Clone, Copy, Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum BatchOperation {
    Backup,
    Scan,
    Recover,
}

#[derive(Deserialize)]
pub(super) struct BatchDevice {
    transport: omnirecovery::Transport,
    id: String,
    model: String,
}

fn folder_label(value: &str) -> String {
    let clean: String = value
        .chars()
        .take(48)
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean = clean.trim_matches('_');
    if clean.is_empty() {
        "unknown".into()
    } else {
        clean.into()
    }
}

fn batch_device(
    phone: &BatchDevice,
    operation: BatchOperation,
    root: &Path,
    date: &str,
    index: usize,
) -> Result<Value, String> {
    use omnirecovery::Transport;
    let ios = phone.transport == Transport::Ios;
    let (vendor, model) = if ios {
        (
            "Apple".to_owned(),
            omnirecovery::device_terminal(phone.transport, &phone.id, "ProductType")
                .unwrap_or_else(|_| phone.model.clone()),
        )
    } else {
        match omnirecovery::inspect_android_details(phone.transport, &phone.id) {
            Ok(details) => (
                details
                    .properties
                    .get("manufacturer")
                    .cloned()
                    .unwrap_or_default(),
                details
                    .properties
                    .get("model")
                    .cloned()
                    .unwrap_or_else(|| phone.model.clone()),
            ),
            Err(_) => ("unknown".to_owned(), phone.model.clone()),
        }
    };
    let platform = if ios { "iOS" } else { "Android" };
    let folder = root.join(format!(
        "{platform}_{}_{}_{date}_{:02}",
        folder_label(&vendor),
        folder_label(model.trim()),
        index + 1
    ));
    fs::create_dir(&folder).map_err(error)?;
    let result = match operation {
        BatchOperation::Backup => omnirecovery::acquire_device(
            phone.transport,
            &phone.id,
            omnirecovery::AndroidScope::Shared,
            &folder,
        )
        .map(|r| json!({"output":r.output,"files":r.files.files.len(),"bytes":r.bytes}))
        .map_err(error),
        _ => execute(
            &Target::Android {
                transport: phone.transport,
                id: phone.id.clone(),
            },
            None,
            &folder,
            &[
                "shared_trash".into(),
                "hidden_files".into(),
                "encrypted_names".into(),
            ],
            operation == BatchOperation::Recover,
        ),
    };
    let mut row = json!({"id":phone.id,"platform":platform,"model":model.trim(),"vendor":vendor,"folder":folder,"operation":operation});
    match result {
        Ok(report) => {
            row["status"] = json!(if report["checks"].as_array().is_some_and(|c| c
                .iter()
                .any(|r| r["partial"] == true || r["status"] == "unavailable"))
            {
                "partial"
            } else {
                "completed"
            });
            row["result"] = report;
        }
        Err(reason) => {
            row["status"] = json!("failed");
            row["error"] = json!(reason);
        }
    };
    fs::write(
        folder.join("result.json"),
        serde_json::to_vec_pretty(&row).map_err(error)?,
    )
    .map_err(error)?;
    Ok(row)
}

fn execute_batch(
    phones: &[BatchDevice],
    operation: BatchOperation,
    parent: &Path,
) -> Result<Value, String> {
    let date = time::OffsetDateTime::now_utc().date().to_string();
    let job = tempfile::Builder::new()
        .prefix(&format!("OmniRecovery-{date}-"))
        .tempdir_in(parent)
        .map_err(error)?
        .keep();
    let mut results = vec![];
    for (chunk_index, chunk) in phones.chunks(2).enumerate() {
        std::thread::scope(|scope| {
            let workers: Vec<_> = chunk
                .iter()
                .enumerate()
                .map(|(offset, phone)| {
                    let index = chunk_index * 2 + offset;
                    let (job, date) = (&job, &date);
                    scope.spawn(move || batch_device(phone, operation, job, date, index))
                })
                .collect();
            for (phone, worker) in chunk.iter().zip(workers) {
                results.push(worker.join().unwrap_or_else(|_|Err("Device worker interrupted".into()))
                    .unwrap_or_else(|e|json!({"id":phone.id,"model":phone.model,"status":"failed","error":e})));
            }
        });
        let mut file = tempfile::NamedTempFile::new_in(&job).map_err(error)?;
        serde_json::to_writer_pretty(file.as_file_mut(),&json!({"operation":operation,"date_utc":date,"selected":phones.len(),"devices":results})).map_err(error)?;
        file.as_file().sync_all().map_err(error)?;
        file.persist(job.join("batch.json")).map_err(error)?;
    }
    Ok(json!({"output":job,"devices":results}))
}

#[tauri::command]
pub(super) async fn batch_devices(
    app: AppHandle,
    startup: State<'_, tool_window::Startup>,
    phones: Vec<BatchDevice>,
    operation: BatchOperation,
) -> Result<Value, String> {
    if phones.is_empty() || phones.len() > 32 {
        return Err("Select between 1 and 32 devices.".into());
    }
    for (index, p) in phones.iter().enumerate() {
        startup.check_phone(p.transport, &p.id)?;
        if p.id.is_empty()
            || p.id.len() > 256
            || p.model.len() > 256
            || phones[..index].iter().any(|other| other.id == p.id)
            || p.transport == omnirecovery::Transport::Camera
            || (p.transport == omnirecovery::Transport::Ios && operation != BatchOperation::Backup)
        {
            return Err("Choose distinct, supported devices for this operation.".into());
        }
    }
    work(move || {
        let Some(parent) = picked(
            app.dialog()
                .file()
                .set_title("Save group recovery results")
                .blocking_pick_folder(),
        )?
        else {
            return Ok(Value::Null);
        };
        workflows::tracked(&app, "batch_devices", || {
            execute_batch(&phones, operation, &parent)
        })
    })
    .await
}

#[cfg(test)]
mod batch_tests {
    use super::*;

    #[test]
    fn folder_labels_cannot_escape_device_directory() {
        assert_eq!(folder_label("../test/phone"), "test_phone");
        assert_eq!(folder_label("...."), "unknown");
        assert!(folder_label(&"x".repeat(100)).len() <= 48);
    }

    #[test]
    #[ignore = "requires two explicitly selected authorized test phones"]
    fn two_phone_scan_keeps_separate_results() {
        let phones: Vec<BatchDevice> =
            serde_json::from_str(&std::env::var("OMNIRECOVERY_QA_BATCH_DEVICES").unwrap()).unwrap();
        assert_eq!(phones.len(), 2);
        let destination = std::env::var("OMNIRECOVERY_QA_BATCH_FOLDER").unwrap();
        let operation = match std::env::var("OMNIRECOVERY_QA_BATCH_OPERATION").as_deref() {
            Ok("backup") => BatchOperation::Backup,
            Ok("recover") => BatchOperation::Recover,
            _ => BatchOperation::Scan,
        };
        let group = execute_batch(&phones, operation, Path::new(&destination)).unwrap();
        let devices = group["devices"].as_array().unwrap();
        assert_eq!(devices.len(), 2);
        assert_ne!(devices[0]["folder"], devices[1]["folder"]);
        for d in devices {
            assert!(matches!(
                d["status"].as_str(),
                Some("completed" | "partial")
            ));
            assert!(
                Path::new(d["folder"].as_str().unwrap())
                    .join("result.json")
                    .exists()
            );
        }
        assert!(
            Path::new(group["output"].as_str().unwrap())
                .join("batch.json")
                .exists()
        );
    }
}
