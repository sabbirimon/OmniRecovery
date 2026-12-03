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
        #[serde(default)]
        first_cache_success: bool,
    },
}

#[derive(Deserialize)]
pub(super) struct Model {
    name: String,
    endpoint: Option<String>,
    token: Option<String>,
}

#[derive(Default, Deserialize, serde::Serialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct WorkerPermissions {
    verify_outputs: bool,
    lookup_reference: bool,
}

enum Receipt {
    File(PathBuf, String),
    Capture(PathBuf, usize),
}

fn check_receipts(receipts: &[Receipt]) -> Value {
    let mut checked = 0;
    let mut failures = Vec::new();
    for receipt in receipts {
        let (path, result) = match receipt {
            Receipt::File(path, expected) => (
                path,
                omnirecovery::verify_file(path)
                    .map_err(error)
                    .and_then(|file| {
                        if file.sha256 == *expected {
                            Ok(1)
                        } else {
                            Err("SHA-256 mismatch".into())
                        }
                    }),
            ),
            Receipt::Capture(path, count) => (
                path,
                omnirecovery::verify_acquisition(path)
                    .map(|_| *count)
                    .map_err(error),
            ),
        };
        match result {
            Ok(n) => checked += n,
            Err(reason) => failures.push(json!({"entry":path.file_name(),"reason":reason})),
        }
    }
    json!({"status":if failures.is_empty() {"verified"} else {"verification_failed"}, "copies":checked,"failures":failures})
}

fn investigation_steps(image: bool, recover: bool) -> &'static [&'static str] {
    if image && recover {
        &["deleted_filesystem_files", "validated_media"]
    } else if image {
        &["validated_media", "fat32_deleted_at_offset_zero"]
    } else {
        &[
            "shared_files",
            "hidden_files",
            "shared_trash",
            "encrypted_names",
            "cache_recovery",
        ]
    }
}

fn validated_selection(checks: Vec<String>, allowed: &[&str]) -> Result<Vec<String>, String> {
    if checks.is_empty()
        || checks.len() > allowed.len()
        || checks
            .iter()
            .enumerate()
            .any(|(i, v)| !allowed.contains(&v.as_str()) || checks[..i].contains(v))
    {
        return Err("Choose distinct supported checks for the current source.".into());
    }
    Ok(checks)
}

fn plan_investigation(
    allowed: &[&str],
    model: Option<Model>,
) -> Result<(Vec<String>, Option<String>), String> {
    let standard = || allowed.iter().map(|s| s.to_string()).collect();
    let Some(model) = model else {
        return Ok((standard(), None));
    };
    let token = model.token.map(Zeroizing::new);
    match omnirecovery::investigation_plan(
        &model.name,
        model.endpoint.as_deref(),
        token.as_ref().map(|s| s.as_str()),
        allowed,
    ) {
        Ok(plan) => Ok((plan, None)),
        Err(e) if model.endpoint.is_none() => Ok((standard(), Some(e.to_string()))),
        Err(e) => Err(error(e)),
    }
}

#[tauri::command]
pub(super) async fn preview_investigation_plan(
    image: bool,
    recover: bool,
    model: Option<Model>,
) -> Result<Value, String> {
    work(move || {
        let (checks, warning) = plan_investigation(investigation_steps(image, recover), model)?;
        Ok(json!({"checks":checks,"warning":warning}))
    })
    .await
}

#[tauri::command]
pub(super) async fn list_local_investigation_models()
-> Result<Vec<omnirecovery::LocalModel>, String> {
    work(|| omnirecovery::installed_local_models().map_err(error)).await
}

#[tauri::command]
pub(super) async fn run_investigation(
    app: AppHandle,
    state: State<'_, Shared>,
    startup: State<'_, tool_window::Startup>,
    target: Target,
    model: Option<Model>,
    recover: bool,
    approved_checks: Option<Vec<String>>,
    workers: Option<WorkerPermissions>,
) -> Result<Value, String> {
    let image = match &target {
        Target::Image => Some(selected(&state, Source::Image)?),
        Target::Android { transport, id, .. } => {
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
        workflows::tracked(&app, "assisted_investigation", || {
            run_approved(
                &target,
                image.as_deref(),
                &folder,
                model,
                recover,
                approved_checks,
                workers.unwrap_or_default(),
            )
        })
    })
    .await
}

fn run_approved(
    target: &Target,
    image: Option<&Path>,
    folder: &Path,
    model: Option<Model>,
    recover: bool,
    approved_checks: Option<Vec<String>>,
    workers: WorkerPermissions,
) -> Result<Value, String> {
    let automated_local =
        approved_checks.is_none() && model.as_ref().is_some_and(|m| m.endpoint.is_none());
    if (workers.verify_outputs || workers.lookup_reference) && !automated_local
        || workers.verify_outputs && !recover
    {
        return Err("Follow-up workers require an automatic local-model run. Output verification also requires saving copies.".into());
    }
    let allowed = investigation_steps(image.is_some(), recover);
    let local_model = model
        .as_ref()
        .filter(|m| m.endpoint.is_none())
        .map(|m| m.name.clone());
    let (plan, planning_error) = match approved_checks {
        Some(checks) => (validated_selection(checks, allowed)?, None),
        None => plan_investigation(allowed, model)?,
    };
    let mut receipts = Vec::new();
    let mut result = execute_inner(
        target,
        image,
        folder,
        &plan,
        recover,
        workers.verify_outputs.then_some(&mut receipts),
    )?;
    if let Some(name) = local_model {
        let mut review = json!({"model":name,"provider":"ollama_loopback","executed_checks":plan});
        if let Some(reason) = planning_error {
            review["status"] = json!("built_in_fallback");
            review["message"] = json!(reason);
        } else {
            let checks = result["checks"]
                .as_array()
                .ok_or("Missing investigation summary")?;
            let counts = omnirecovery::InvestigationCounts {
                disk_image: image.is_some(),
                checks_with_matches: checks
                    .iter()
                    .filter(|s| s["matches"].as_u64().is_some_and(|n| n > 0))
                    .count(),
                incomplete_checks: checks.iter().filter(|s| s["partial"] == true).count(),
                unavailable_checks: checks
                    .iter()
                    .filter(|s| s["status"] == "unavailable")
                    .count(),
                verified_copies: result["verified_copies"].as_u64().unwrap_or_default(),
            };
            match follow_up(&name, &counts, &workers, &receipts) {
                Ok((field, value)) => {
                    review["status"] = json!(if field == "jobs" {
                        "workers_ran"
                    } else {
                        "reviewed"
                    });
                    review[field] = value;
                }
                Err(e) => {
                    review["status"] = json!("review_unavailable");
                    review["message"] = json!(e.to_string());
                }
            }
            review["counts"] = json!(counts);
        }
        // The primary investigation has already been committed. Losing the
        // advisory sidecar must never invalidate completed recovery work.
        let output = Path::new(
            result["output"]
                .as_str()
                .ok_or("Missing output directory")?,
        );
        review["permissions"] = json!(workers);
        let saved = (|| -> std::io::Result<()> {
            let mut file = tempfile::NamedTempFile::new_in(output)?;
            serde_json::to_writer_pretty(file.as_file_mut(), &review)?;
            file.persist_noclobber(output.join("local-model-review.json"))?;
            Ok(())
        })();
        if saved.is_err() {
            review["save_warning"] =
                json!("Could not save the model review beside investigation.json.");
        }
        result["assistant"] = review;
    }
    Ok(result)
}

fn follow_up(
    model: &str,
    counts: &omnirecovery::InvestigationCounts,
    permissions: &WorkerPermissions,
    receipts: &[Receipt],
) -> std::io::Result<(&'static str, Value)> {
    let mut available = Vec::new();
    if permissions.verify_outputs && counts.verified_copies > 0 {
        available.push("verify_outputs");
    }
    if permissions.lookup_reference {
        available.push("lookup_reference");
    }
    if available.is_empty() {
        let priorities = omnirecovery::local_investigation_review(model, counts)?;
        return Ok(("priorities", json!(priorities)));
    }
    let assignments = omnirecovery::local_worker_plan(model, counts, &available)?;
    let mut jobs = Vec::new();
    for worker in assignments {
        let outcome = match worker.as_str() {
            "verify_outputs" if permissions.verify_outputs => check_receipts(receipts),
            "lookup_reference" if permissions.lookup_reference => {
                let topic = if counts.disk_image {
                    "recovery"
                } else {
                    "android"
                };
                match omnirecovery::composer::reference(topic) {
                    Ok(reference) => {
                        let status = if reference["live"] == true {
                            "live_reference"
                        } else {
                            "saved_note"
                        };
                        json!({"status":status,"reference":reference})
                    }
                    Err(e) => json!({"status":"unavailable","reason":e.to_string()}),
                }
            }
            _ => return Err(std::io::Error::other("Unsupported worker assignment.")),
        };
        jobs.push(json!({"worker":worker,"outcome":outcome}));
    }
    Ok(("jobs", json!(jobs)))
}

fn execute(
    target: &Target,
    image: Option<&Path>,
    folder: &Path,
    plan: &[String],
    recover: bool,
) -> Result<Value, String> {
    execute_inner(target, image, folder, plan, recover, None)
}

fn execute_inner(
    target: &Target,
    image: Option<&Path>,
    folder: &Path,
    plan: &[String],
    recover: bool,
    mut receipts: Option<&mut Vec<Receipt>>,
) -> Result<Value, String> {
    let stage = tempfile::Builder::new()
        .prefix("OmniRecovery-investigation-")
        .tempdir_in(&folder)
        .map_err(error)?;
    let phone_scans = if let Target::Android { transport, id, .. } = target {
        let categories = plan
            .iter()
            .map(|step| match step.as_str() {
                "cache_recovery" => Ok(omnirecovery::PhoneCategory::CacheRemnants),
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
                match omnirecovery::scan(path) {
                    Ok(scan) => {
                        let mut saved_signatures = 0;
                        let mut failure = None;
                        if recover {
                            for finding in &scan.findings {
                                let filename =
                                    format!("offset-{}.{:?}", finding.offset, finding.media_type)
                                        .to_lowercase();
                                match omnirecovery::export_recovery(
                                    path,
                                    &scan.source_sha256,
                                    finding.media_type,
                                    finding.offset,
                                    finding.length,
                                    &finding.sha256,
                                    &stage.path().join(&filename),
                                ) {
                                    Ok(_) => {
                                        if let Some(list) = receipts.as_deref_mut() {
                                            list.push(Receipt::File(
                                                stage.path().join(&filename),
                                                finding.sha256.clone(),
                                            ));
                                        }
                                        saved += 1;
                                        saved_signatures += 1;
                                    }
                                    Err(e) => {
                                        failure = Some(e.to_string());
                                        break;
                                    }
                                }
                            }
                        }
                        json!({"matches":scan.findings.len(),"saved":saved_signatures,"export_error":failure,
                            "partial":failure.is_some() || !scan.observed_ranges_fully_scanned || scan.candidate_limit_reached || scan.validation_budget_reached,"report":scan})
                    }
                    Err(e) => json!({"status":"unavailable","reason":e.to_string()}),
                }
            }
            (Target::Image, "deleted_filesystem_files") if recover => {
                let path = image.ok_or("Select a disk image.")?;
                match omnirecovery::recover_deleted_batch(path, stage.path(), "all", None, 512) {
                    Ok(report) => {
                        let available = report.volumes.iter().any(|v| v.engine != "none");
                        if report.recovered > 0
                            && let Some(list) = receipts.as_deref_mut()
                        {
                            list.push(Receipt::Capture(report.output.clone(), report.recovered));
                        }
                        saved += report.recovered;
                        json!({
                            "matches": available.then_some(report.recovered + report.skipped),
                            "partial":report.partial,
                            "status":if available { None } else { Some("unavailable") },
                            "saved_candidates":report.recovered, "skipped_candidates":report.skipped,
                            "output":report.output.file_name().and_then(|s| s.to_str()), "volumes":report.volumes,
                            "source_sha256":report.source_sha256,
                            "interpretation":"Deleted records name these candidates. Hashes verify the saved bytes; reused clusters can contain different content."
                        })
                    }
                    Err(e) => json!({"status":"unavailable","reason":e.to_string()}),
                }
            }
            (Target::Image, "fat32_deleted_at_offset_zero") => {
                match omnirecovery::scan_fat32_deleted(image.ok_or("Select a disk image.")?, 0) {
                    Ok(report) => json!({"matches":report.candidates.len(),"report":report}),
                    Err(e) => json!({"status":"unavailable","reason":e.to_string()}),
                }
            }
            (
                Target::Android {
                    transport,
                    id,
                    first_cache_success,
                },
                "cache_recovery",
            ) => {
                let mut volumes = Vec::new();
                let mut hits = 0;
                let mut available = false;
                let mut partial = false;
                let mut cache_saved = 0;
                for (i, (volume, reports)) in phone_scans.iter().enumerate() {
                    let listing = match reports.as_ref().and_then(|r| r[step_index].as_ref()) {
                        Ok(v) => v,
                        Err(e) => {
                            partial = true;
                            volumes.push(json!({"volume":volume,"error":e.to_string()}));
                            continue;
                        }
                    };
                    let name = format!("cache-volume-{i}");
                    let dest = stage.path().join(&name);
                    let save_here = recover && !(*first_cache_success && cache_saved > 0);
                    if save_here {
                        fs::create_dir(&dest).map_err(error)?;
                    }
                    let mut outcome = omnirecovery::recover_cache_candidates(
                        *transport,
                        id,
                        listing,
                        save_here.then_some(dest.as_path()),
                        *first_cache_success,
                    )
                    .map_err(error)?;
                    available = true;
                    if save_here {
                        outcome.report["output_folder"] = json!(name);
                    }
                    hits += listing.entries.len();
                    partial |= outcome.report["partial"] == true;
                    cache_saved += outcome.saved;
                    if let Some(list) = receipts.as_deref_mut() {
                        list.extend(outcome.files.into_iter().map(|(p, h)| Receipt::File(p, h)));
                        list.extend(
                            outcome
                                .captures
                                .into_iter()
                                .map(|(p, n)| Receipt::Capture(p, n)),
                        );
                    }
                    volumes.push(outcome.report);
                }
                saved += cache_saved;
                json!({"matches":available.then_some(hits),"saved":cache_saved,"status":(!available).then_some("unavailable"),"partial":partial||!available,"volumes":volumes})
            }
            (
                Target::Android { transport, id, .. },
                "shared_files" | "hidden_files" | "shared_trash" | "encrypted_names",
            ) => {
                let mut results = vec![];
                let mut matches = 0;
                let mut partial = false;
                let mut examined = 0;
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
                    examined += 1;
                    partial |= result.partial;
                    matches += result.entries.len();
                    let mut copies = vec![];
                    if recover && step == "shared_trash" {
                        for entry in &result.entries {
                            let name = format!("trash-{saved:06}.bin");
                            match omnirecovery::export_volume_file(
                                *transport,
                                id,
                                volume,
                                &entry.path,
                                &stage.path().join(&name),
                            ) {
                                Ok(file) => {
                                    if let Some(list) = receipts.as_deref_mut() {
                                        list.push(Receipt::File(
                                            stage.path().join(&name),
                                            file.sha256.clone(),
                                        ));
                                    }
                                    copies.push(json!({"original":entry.path,"saved":name,"sha256":file.sha256}));
                                    saved += 1;
                                }
                                Err(e) => {
                                    partial = true;
                                    copies
                                        .push(json!({"original":entry.path,"error":e.to_string()}));
                                }
                            }
                        }
                    }
                    results.push(json!({"volume":volume,"inventory":result,"copies":copies}));
                }
                json!({"matches":(examined > 0).then_some(matches),"status":if examined == 0 {Some("unavailable")} else {None}, "report":{"partial":partial || examined == 0,"volumes":results}})
            }
            _ => return Err("Invalid investigation step.".into()),
        };
        checks.push(json!({"check":step,"detail":detail}));
    }
    let summary:Vec<_>=checks.iter().map(|s|json!({"check":s["check"],"matches":s["detail"]["matches"],"status":s["detail"]["status"],"partial":s["detail"].get("partial").unwrap_or(&s["detail"]["report"]["partial"])})).collect();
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
    fn manual_selection_only_runs_supported_distinct_source_checks() {
        let allowed = investigation_steps(true, false);
        assert_eq!(
            validated_selection(vec!["validated_media".into()], allowed).unwrap(),
            ["validated_media"]
        );
        for invalid in [
            vec![],
            vec!["shared_trash".into()],
            vec!["validated_media".into(), "validated_media".into()],
        ] {
            assert!(validated_selection(invalid, allowed).is_err());
        }
    }
    #[test]
    fn worker_grants_require_the_appropriate_mode_and_saving_scope() {
        let tmp = tempfile::tempdir().unwrap();
        for (model, approved, recover, verify, lookup) in [
            (None, None, true, false, true),
            (
                Some(Model {
                    name: "local".into(),
                    endpoint: None,
                    token: None,
                }),
                None,
                false,
                true,
                false,
            ),
            (
                Some(Model {
                    name: "local".into(),
                    endpoint: None,
                    token: None,
                }),
                Some(vec!["validated_media".into()]),
                true,
                true,
                false,
            ),
            (
                Some(Model {
                    name: "remote".into(),
                    endpoint: Some("https://example.invalid".into()),
                    token: None,
                }),
                None,
                true,
                false,
                true,
            ),
        ] {
            assert!(
                run_approved(
                    &Target::Image,
                    None,
                    tmp.path(),
                    model,
                    recover,
                    approved,
                    WorkerPermissions {
                        verify_outputs: verify,
                        lookup_reference: lookup
                    }
                )
                .unwrap_err()
                .contains("workers require")
            );
        }
        assert_eq!(tmp.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn verification_detects_changed_and_missing_outputs() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("artifact");
        fs::write(&path, b"original").unwrap();
        let receipt = [Receipt::File(
            path.clone(),
            omnirecovery::verify_file(&path).unwrap().sha256,
        )];
        assert_eq!(check_receipts(&receipt)["copies"], 1);
        fs::write(&path, b"modified").unwrap();
        assert_eq!(check_receipts(&receipt)["status"], "verification_failed");
        fs::remove_file(path).unwrap();
        assert_eq!(check_receipts(&receipt)["copies"], 0);
    }

    #[test]
    #[ignore = "requires Python 3, an installed Ollama model and public manual access"]
    fn local_model_recovers_deleted_png_and_delegates_workers() {
        let tmp = tempfile::tempdir().unwrap();
        let generator = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/recovery-acceptance.py");
        let setup = r#"import sys,runpy
from pathlib import Path
fixture=runpy.run_path(sys.argv[1])
root=Path(sys.argv[2])
original=fixture['png'](bytes([2,4,8]))
(root/'original.png').write_bytes(original)
fixture['deleted_volume'](root/'deleted.dd',original)"#;
        assert!(
            std::process::Command::new("python3")
                .arg("-c")
                .arg(setup)
                .arg(generator)
                .arg(tmp.path())
                .status()
                .unwrap()
                .success()
        );
        let source = tmp.path().join("deleted.dd");
        let original = fs::read(tmp.path().join("original.png")).unwrap();
        let model = Model {
            name: std::env::var("OMNIRECOVERY_QA_MODEL").unwrap(),
            endpoint: None,
            token: None,
        };
        let report = run_approved(
            &Target::Image,
            Some(&source),
            tmp.path(),
            Some(model),
            true,
            None,
            WorkerPermissions {
                verify_outputs: true,
                lookup_reference: true,
            },
        )
        .unwrap();
        let folder = Path::new(report["output"].as_str().unwrap());
        let saved: Value =
            serde_json::from_slice(&fs::read(folder.join("investigation.json")).unwrap()).unwrap();
        let deleted = saved["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["check"] == "deleted_filesystem_files")
            .unwrap();
        let data = folder
            .join(deleted["detail"]["output"].as_str().unwrap())
            .join("data");
        let analysis: Value =
            serde_json::from_slice(&fs::read(data.join("omnirecovery-analysis.json")).unwrap())
                .unwrap();
        let record = analysis["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["provenance"] == "deleted_record" && r["saved"].is_string())
            .unwrap();
        assert_eq!(
            fs::read(data.join(record["saved"].as_str().unwrap())).unwrap(),
            original
        );
        let review: Value =
            serde_json::from_slice(&fs::read(folder.join("local-model-review.json")).unwrap())
                .unwrap();
        assert_eq!(review, report["assistant"]);
        assert_eq!(review["status"], "workers_ran", "{review}");
        let jobs = review["jobs"].as_array().unwrap();
        let outcome =
            |worker: &str| &jobs.iter().find(|j| j["worker"] == worker).unwrap()["outcome"];
        assert_eq!(outcome("verify_outputs")["status"], "verified");
        assert_eq!(
            outcome("verify_outputs")["copies"],
            report["verified_copies"]
        );
        assert_eq!(outcome("lookup_reference")["status"], "live_reference");
        eprintln!(
            "{} recovered the deleted PNG; {} copies independently verified; {} fetched.",
            review["model"],
            report["verified_copies"],
            outcome("lookup_reference")["reference"]["title"]
        );
    }

    #[test]
    #[ignore = "requires a specifically selected authorized USB phone and installed Ollama model"]
    fn local_model_scans_authorized_phone_without_exports_or_network_workers() {
        let output = tempfile::tempdir().unwrap();
        let model = Model {
            name: std::env::var("OMNIRECOVERY_QA_MODEL").unwrap(),
            endpoint: None,
            token: None,
        };
        let target = Target::Android {
            transport: omnirecovery::Transport::Android,
            id: std::env::var("OMNIRECOVERY_QA_PHONE").unwrap(),
            first_cache_success: false,
        };
        let report = run_approved(
            &target,
            None,
            output.path(),
            Some(model),
            false,
            None,
            WorkerPermissions::default(),
        )
        .unwrap();
        let review = &report["assistant"];
        assert_eq!(review["status"], "reviewed", "{}", review["message"]);
        assert_eq!(report["verified_copies"], 0);
        assert!(review["jobs"].is_null());
        for step in investigation_steps(false, false) {
            let check = report["checks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["check"] == *step)
                .unwrap();
            assert!(
                check["matches"].is_number(),
                "Unavailable phone check: {step}"
            );
        }
        let folder = Path::new(report["output"].as_str().unwrap());
        assert_eq!(fs::read_dir(folder).unwrap().count(), 2);
        eprintln!(
            "All configured phone checks returned measurements. Incomplete checks: {}. Saved copies: 0.",
            review["counts"]["incomplete_checks"]
        );
    }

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
                first_cache_success: false,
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
