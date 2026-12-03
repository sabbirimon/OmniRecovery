#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analysis_suite;
mod destination;
mod devices;
mod file_preview;
mod investigation;
mod issue_report;
mod model_manager;
mod model_profile;
mod phone_copies;
mod portable_files;
mod portable_parser;
mod records;
mod scan_review;
mod security;
mod tool_window;
mod updates;
mod workflows;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use omnirecovery::{Catalogue, MediaType, RepairReport, ScanOptions, ScanReport, StorageProfile};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};
use zeroize::Zeroizing;

type Shared = Arc<Mutex<Workspace>>;

#[derive(Clone, Copy, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Source {
    Image,
    DeletedImage,
    ComposerImage,
    Damaged,
    BeforeImage,
    AfterImage,
    BeforeFolder,
    AfterFolder,
    Transfer,
    Folder,
    File,
    Volume,
    AndroidExport,
    IosExport,
    CaptureFolder,
    CaptureImage,
    BackupHistory,
    Evidence,
    LeappExport,
    LeappCheckout,
    LeappPython,
    FqliteReport,
    ForemostConfig,
    ScalpelConfig,
    Artifact,
    ChatBackup,
    ChatKey,
    Firmware,
    Security,
}

impl Source {
    fn folder(self) -> bool {
        matches!(
            self,
            Self::BeforeFolder
                | Self::AfterFolder
                | Self::Transfer
                | Self::Folder
                | Self::Volume
                | Self::AndroidExport
                | Self::IosExport
                | Self::CaptureFolder
                | Self::BackupHistory
                | Self::LeappExport
                | Self::LeappCheckout
        )
    }
}

#[derive(Clone, Copy, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "snake_case")]
enum ReportKind {
    Scan,
    Repair,
    Compare,
    Catalogue,
    Evidence,
    ForensicScan,
    KeywordSearch,
    FatListing,
    EvidenceClone,
    Security,
    Sanitize,
    Artifact,
    DeviceDoctor,
}

#[derive(Serialize)]
struct Selection {
    name: String,
    bytes: Option<u64>,
}

struct Scanned {
    source: PathBuf,
    report: ScanReport,
}
struct Repaired {
    source: PathBuf,
    expected: Option<String>,
    report: RepairReport,
}

struct Catalogued {
    source: PathBuf,
    report: Catalogue,
}

struct PhoneBrowse {
    transport: omnirecovery::Transport,
    id: String,
    report: Arc<omnirecovery::LivePhoneFiles>,
}

struct Workspace {
    paths: HashMap<Source, PathBuf>,
    reports: HashMap<ReportKind, Arc<Value>>,
    scan: Option<Arc<Scanned>>,
    repair: Option<Arc<Repaired>>,
    catalogues: HashMap<Source, Arc<Catalogued>>,
    disks: Vec<devices::Disk>,
    active_volume: Option<devices::Volume>,
    phone_browse: Option<PhoneBrowse>,
    recent_capture: Option<(Source, PathBuf)>,
    transfer_files: Vec<PathBuf>,
    demo: tempfile::TempDir,
}

fn lock(state: &Shared) -> Result<MutexGuard<'_, Workspace>, String> {
    state
        .lock()
        .map_err(|_| "Workspace is unavailable. Reopen OmniRecovery.".into())
}

fn selected(state: &Shared, source: Source) -> Result<PathBuf, String> {
    lock(state)?
        .paths
        .get(&source)
        .cloned()
        .ok_or_else(|| "Choose a source first.".into())
}

fn set_source(state: &Shared, slot: Source, path: PathBuf) -> Result<Selection, String> {
    let metadata = if slot == Source::LeappPython {
        path.metadata()
    } else {
        path.symlink_metadata()
    }
    .map_err(error)?;
    if (slot.folder() && !metadata.is_dir()) || (!slot.folder() && !metadata.is_file()) {
        return Err("Choose an ordinary file or directory for this workflow.".into());
    }
    let selection = Selection {
        name: label(&path),
        bytes: metadata.is_file().then_some(metadata.len()),
    };
    let mut workspace = lock(state)?;
    workspace.paths.insert(slot, path);
    workspace.catalogues.remove(&slot);
    match slot {
        Source::Image => {
            workspace.scan = None;
            workspace.reports.remove(&ReportKind::Scan);
        }
        Source::Damaged => {
            workspace.repair = None;
            workspace.reports.remove(&ReportKind::Repair);
        }
        Source::Artifact => {
            workspace.reports.remove(&ReportKind::Artifact);
        }
        Source::BeforeImage | Source::AfterImage | Source::BeforeFolder | Source::AfterFolder => {
            workspace.reports.remove(&ReportKind::Compare);
        }
        Source::Evidence => {
            for kind in [
                ReportKind::Evidence,
                ReportKind::ForensicScan,
                ReportKind::KeywordSearch,
                ReportKind::FatListing,
                ReportKind::EvidenceClone,
            ] {
                workspace.reports.remove(&kind);
            }
        }
        _ => {}
    }
    Ok(selection)
}

async fn work<T: Send + 'static>(
    run: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(run)
        .await
        .map_err(error)?
}

fn label(path: &Path) -> String {
    path.file_name().map_or_else(
        || "Selected location".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn error(value: impl std::fmt::Display) -> String {
    value.to_string()
}

fn picked(path: Option<FilePath>) -> Result<Option<PathBuf>, String> {
    path.map(|path| path.into_path().map_err(error)).transpose()
}

#[tauri::command]
async fn pick_source(
    app: AppHandle,
    state: State<'_, Shared>,
    slot: Source,
) -> Result<Option<Selection>, String> {
    let state = state.inner().clone();
    work(move || {
        let dialog = app.dialog().file().set_title(if slot.folder() {
            "Choose source folder"
        } else {
            "Choose source file"
        });
        let path = if slot.folder() {
            dialog.blocking_pick_folder()
        } else {
            dialog.blocking_pick_file()
        };
        picked(path)?
            .map(|path| set_source(&state, slot, path))
            .transpose()
    })
    .await
}

#[tauri::command]
async fn composer_assist(
    state: State<'_, Shared>,
    message: String,
    model: String,
    image: bool,
    observation: Option<omnirecovery::composer::PhoneObservation>,
) -> Result<Value, String> {
    let path = if image {
        Some(selected(&state, Source::ComposerImage)?)
    } else {
        None
    };
    work(move || {
        let picture = path
            .map(|p| omnirecovery::composer::thumbnail(&p).map(|bytes| STANDARD.encode(bytes)))
            .transpose()
            .map_err(error)?;
        omnirecovery::composer::assist_with_phone(&message, &model, picture, observation)
            .map_err(error)
    })
    .await
}

#[tauri::command]
async fn composer_phone_trash(
    startup: State<'_, tool_window::Startup>,
    transport: omnirecovery::Transport,
    id: String,
) -> Result<omnirecovery::composer::PhoneObservation, String> {
    startup.check_phone(transport, &id)?;
    work(move || {
        let listing =
            omnirecovery::browse_android_files(transport, &id, omnirecovery::PhoneCategory::Trash)
                .map_err(error)?;
        let coverage = listing.media_store;
        Ok(omnirecovery::composer::PhoneObservation::SharedTrash {
            listed_items: listing.entries.len(),
            catalogue_queried: coverage.as_ref().is_some_and(|c| c.queried),
            catalogue_rows_without_file: coverage.map_or(0, |c| c.without_readable_path),
            partial: listing.partial,
        })
    })
    .await
}

#[tauri::command]
async fn composer_reference(topic: String) -> Result<Value, String> {
    work(move || omnirecovery::composer::reference(&topic).map_err(error)).await
}

#[tauri::command]
async fn demo_image(state: State<'_, Shared>) -> Result<Selection, String> {
    let state = state.inner().clone();
    work(move || {
        let path = lock(&state)?.demo.path().join("demo-memory-card.dd");
        if !path.is_file() {
            let mut image = vec![0; 4096];
            image.extend_from_slice(include_bytes!("../assets/demo.png"));
            image.resize(8192, 0);
            image.extend_from_slice(include_bytes!("../assets/demo.jpg"));
            image.resize(16384, 0);
            image.extend_from_slice(include_bytes!("../assets/demo.mp4"));
            image.resize(20480, 0);
            image.extend_from_slice(include_bytes!("../assets/demo.wav"));
            image.resize(24576, 0);
            std::fs::write(&path, image).map_err(error)?;
        }
        set_source(&state, Source::Image, path)
    })
    .await
}

/// Progress is advisory. A closed webview must not interrupt a verified output.
struct JobProgress<'a> {
    app: &'a AppHandle,
    event: &'static str,
    job: Option<&'a str>,
}
impl JobProgress<'_> {
    fn notify(&self, phase: &str, message: &str, completed: u64, total: Option<u64>, unit: &str) {
        if let Some(id) = self.job.filter(|id| !id.is_empty() && id.len() <= 100) {
            let _ = self.app.emit_to("main", self.event, serde_json::json!({
                "jobId":id, "phase":phase, "message":message, "completed":completed, "total":total, "unit":unit
            }));
        }
    }
}
#[tauri::command]
async fn recover_android_media_history(
    app: AppHandle,
    job_id: Option<String>,
) -> Result<Option<Value>, String> {
    work(move || {
        let picker = app
            .dialog()
            .file()
            .set_title("Choose the copied Android MediaStore SQLite database");
        let Some(db) = picked(picker.blocking_pick_file())? else {
            return Ok(None);
        };
        let mut picker = app
            .dialog()
            .file()
            .set_title("Choose the matching copied SQLite WAL (database-name-wal)");
        if let Some(folder) = db.parent() {
            picker = picker.set_directory(folder);
        }
        let Some(wal) = picked(picker.blocking_pick_file())? else {
            return Ok(None);
        };
        let Some(dest) = picked(
            app.dialog()
                .file()
                .set_title("Choose where to save the Android media history report")
                .blocking_pick_folder(),
        )?
        else {
            return Ok(None);
        };
        let progress = JobProgress {
            app: &app,
            event: "android-media-history-progress",
            job: job_id.as_deref(),
        };
        workflows::tracked(&app, "recover_android_media_history", || {
            omnirecovery::android_media_history::recover_android_media_history(
                &db,
                &wal,
                &dest,
                |phase, done, total| {
                    let (message, unit) = match phase {
                        "reading" => ("Reading copied sources", "bytes"),
                        "validating_wal" => ("Validating WAL frames", "bytes"),
                        "snapshots" => ("Comparing committed database snapshots", "commits"),
                        "publishing" => ("Writing media history reports", "files"),
                        _ => (phase, ""),
                    };
                    progress.notify(phase, message, done, total, unit);
                },
            )
            .map_err(error)
        })
        .map(Some)
    })
    .await
}

#[tauri::command]
async fn recover_live_gallery_cache(
    app: AppHandle,
    startup: State<'_, tool_window::Startup>,
    transport: omnirecovery::Transport,
    id: String,
    region_path: String,
    job_id: Option<String>,
) -> Result<Option<Value>, String> {
    startup.check_phone(transport, &id)?;
    if !matches!(
        transport,
        omnirecovery::Transport::Android | omnirecovery::Transport::AndroidWireless
    ) {
        return Err("Select a connected Android phone.".into());
    }
    work(move || {
        let Some(dest) = picked(
            app.dialog()
                .file()
                .set_title("Save verified Gallery cache evidence and previews")
                .blocking_pick_folder(),
        )?
        else {
            return Ok(None);
        };
        let progress = JobProgress {
            app: &app,
            event: "live-gallery-cache-progress",
            job: job_id.as_deref(),
        };
        workflows::tracked(&app, "recover_live_gallery_cache", || {
            omnirecovery::recover_live_gallery_cache(
                transport,
                &id,
                &region_path,
                &dest,
                |phase, done, total| {
                    let (message, unit) = match phase {
                        "verifying" => ("Verifying the selected phone and cache", ""),
                        "region" => ("Copying the selected cache region", "bytes"),
                        "index" => ("Checking the matching cache index", "bytes"),
                        "extracting" => ("Extracting verified cached previews", ""),
                        "completed" => ("Cache acquisition complete", ""),
                        _ => (phase, ""),
                    };
                    progress.notify(phase, message, done, total, unit);
                },
            )
            .map_err(error)
        })
        .map(Some)
    })
    .await
}

#[tauri::command]
async fn recover_android_thumbnail_cache(
    app: AppHandle,
    job_id: Option<String>,
) -> Result<Option<Value>, String> {
    work(move || {
        let Some(cache) = picked(
            app.dialog()
                .file()
                .set_title("Choose a copied Android .thumbdata3 cache file")
                .blocking_pick_file(),
        )?
        else {
            return Ok(None);
        };
        let Some(dest) = picked(
            app.dialog()
                .file()
                .set_title("Choose where to save recovered thumbnail previews")
                .blocking_pick_folder(),
        )?
        else {
            return Ok(None);
        };
        let progress = JobProgress {
            app: &app,
            event: "android-thumbnail-progress",
            job: job_id.as_deref(),
        };
        workflows::tracked(&app, "recover_android_thumbnail_cache", || {
            omnirecovery::thumbdata::recover_thumbdata_v3(&cache, &dest, |phase, done, total| {
                if phase == "reading" {
                    progress.notify(
                        phase,
                        "Reading cached thumbnail slots",
                        done,
                        total,
                        "bytes",
                    );
                } else {
                    progress.notify(phase, "Publishing verified previews", done, total, "files");
                }
            })
            .map_err(error)
        })
        .map(Some)
    })
    .await
}

#[tauri::command]
async fn scan_phone_backup_media(
    app: AppHandle,
    job_id: Option<String>,
) -> Result<Option<Value>, String> {
    work(move || {
        let progress = JobProgress {
            app: &app,
            event: "phone-backup-media-progress",
            job: job_id.as_deref(),
        };
        let Some(source) = picked(
            app.dialog()
                .file()
                .set_title("Choose a phone capture, iPhone backup or Android Recovery case folder")
                .blocking_pick_folder(),
        )?
        else {
            return Ok(None);
        };
        let Some(output) = picked(
            app.dialog()
                .file()
                .set_title("Save recovered media outside the source backup")
                .blocking_pick_folder(),
        )?
        else {
            return Ok(None);
        };
        workflows::tracked(&app, "recover_phone_backup_media", || {
            omnirecovery::phone_media::recover_backup_media(
                &source,
                &output,
                |phase, done, total| progress.notify(phase, phase, done, total, "files"),
            )
            .map_err(error)
        })
        .map(Some)
    })
    .await
}
#[tauri::command]
async fn scan_image(
    app: AppHandle,
    state: State<'_, Shared>,
    storage: StorageProfile,
    offset: u64,
    length: Option<u64>,
    media: Option<MediaType>,
    job_id: Option<String>,
) -> Result<Value, String> {
    let source = selected(&state, Source::Image)?;
    let state = state.inner().clone();
    work(move || {
        workflows::tracked(&app, "image_scan", || {
            let progress = JobProgress {
                app: &app,
                event: "media-scan-progress",
                job: job_id.as_deref(),
            };
            let report = omnirecovery::scan_selected_media_with_progress(
                &source,
                ScanOptions {
                    storage,
                    offset,
                    length,
                },
                media,
                |phase, completed, total, findings| {
                    let message = match phase {
                        "hash_source" => "Reading and hashing the source image".to_owned(),
                        "verify" => format!(
                            "Verifying the source after scanning · {findings} validated findings"
                        ),
                        _ => format!("Checking media signatures · {findings} validated findings"),
                    };
                    progress.notify(phase, &message, completed, total, "bytes");
                },
            )
            .map_err(error)?;
            let json = serde_json::to_value(&report).map_err(error)?;
            let mut workspace = lock(&state)?;
            workspace.scan = Some(Arc::new(Scanned { source, report }));
            workspace
                .reports
                .insert(ReportKind::Scan, Arc::new(json.clone()));
            Ok(json)
        })
    })
    .await
}

#[tauri::command]
async fn repair_file(state: State<'_, Shared>, expected: Option<String>) -> Result<Value, String> {
    let source = selected(&state, Source::Damaged)?;
    let state = state.inner().clone();
    work(move || {
        let report = omnirecovery::preview_repair(&source, expected.as_deref())
            .map_err(error)?
            .report;
        let json = serde_json::to_value(&report).map_err(error)?;
        let mut workspace = lock(&state)?;
        workspace.repair = Some(Arc::new(Repaired {
            source,
            expected,
            report,
        }));
        workspace
            .reports
            .insert(ReportKind::Repair, Arc::new(json.clone()));
        Ok(json)
    })
    .await
}

#[tauri::command]
async fn compare_sources(state: State<'_, Shared>, folders: bool) -> Result<Value, String> {
    let (before, after) = if folders {
        (Source::BeforeFolder, Source::AfterFolder)
    } else {
        (Source::BeforeImage, Source::AfterImage)
    };
    let before = selected(&state, before)?;
    let after = selected(&state, after)?;
    let state = state.inner().clone();
    work(move || {
        let json = if folders {
            serde_json::to_value(omnirecovery::compare_exports(&before, &after).map_err(error)?)
        } else {
            serde_json::to_value(omnirecovery::compare(&before, &after).map_err(error)?)
        }
        .map_err(error)?;
        lock(&state)?
            .reports
            .insert(ReportKind::Compare, Arc::new(json.clone()));
        Ok(json)
    })
    .await
}

#[tauri::command]
async fn phone_volumes(
    startup: State<'_, tool_window::Startup>,
    transport: omnirecovery::Transport,
    id: String,
) -> Result<Vec<String>, String> {
    startup.check_phone(transport, &id)?;
    work(move || omnirecovery::android_shared_volumes(transport, &id).map_err(error)).await
}

#[tauri::command]
async fn browse_phone(
    state: State<'_, Shared>,
    startup: State<'_, tool_window::Startup>,
    transport: omnirecovery::Transport,
    id: String,
    category: omnirecovery::PhoneCategory,
    folder: Option<String>,
    volume: Option<String>,
    quick: Option<bool>,
) -> Result<Value, String> {
    startup.check_phone(transport, &id)?;
    lock(&state)?.phone_browse = None;
    let state = state.inner().clone();
    work(move || {
        let dir = if matches!(category, omnirecovery::PhoneCategory::Files) {
            folder.as_deref()
        } else {
            None
        };
        let report = Arc::new(
            omnirecovery::scan_android_volume(
                transport,
                &id,
                category,
                volume.as_deref().unwrap_or("internal"),
                dir,
                quick.unwrap_or(false),
            )
            .map_err(error)?,
        );
        lock(&state)?.phone_browse = Some(PhoneBrowse {
            transport,
            id,
            report: report.clone(),
        });
        serde_json::to_value(report.as_ref()).map_err(error)
    })
    .await
}

fn selected_phone_file(
    state: &Shared,
    index: usize,
) -> Result<(omnirecovery::Transport, String, String, String), String> {
    let workspace = lock(state)?;
    let browse = workspace
        .phone_browse
        .as_ref()
        .ok_or("Browse the phone first.")?;
    let entry = browse
        .report
        .entries
        .get(index)
        .ok_or("Select a file from the current results.")?;
    Ok((
        browse.transport,
        browse.id.clone(),
        browse.report.volume.clone(),
        entry.path.clone(),
    ))
}

#[tauri::command]
async fn read_screen_frame(
    startup: State<'_, tool_window::Startup>,
    transport: omnirecovery::Transport,
    id: String,
    edge: Option<u32>,
) -> Result<String, String> {
    startup.check_phone(transport, &id)?;
    work(move || {
        let bytes = omnirecovery::device_screen_frame_sized(transport, &id, edge.unwrap_or(720))
            .map_err(error)?;
        Ok(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
    })
    .await
}

#[tauri::command]
async fn preview_phone_photo(state: State<'_, Shared>, index: usize) -> Result<String, String> {
    let (transport, id, volume, path) = selected_phone_file(&state, index)?;
    work(move || {
        let bytes =
            omnirecovery::preview_volume_photo(transport, &id, &volume, &path).map_err(error)?;
        Ok(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
    })
    .await
}

#[tauri::command]
async fn save_phone_file(
    app: AppHandle,
    state: State<'_, Shared>,
    index: usize,
) -> Result<Option<omnirecovery::ExportFile>, String> {
    let (transport, id, volume, path) = selected_phone_file(&state, index)?;
    work(move || {
        let name = path.rsplit('/').next().ok_or("Missing file name.")?;
        let selected = app
            .dialog()
            .file()
            .set_title("Save selected phone file")
            .set_file_name(name)
            .blocking_save_file();
        let Some(destination) = picked(selected)? else {
            return Ok(None);
        };
        omnirecovery::export_volume_file(transport, &id, &volume, &path, &destination)
            .map(Some)
            .map_err(error)
    })
    .await
}

#[tauri::command]
async fn pick_transfer_files(
    app: AppHandle,
    state: State<'_, Shared>,
    dropped: Option<Vec<PathBuf>>,
) -> Result<Option<usize>, String> {
    let state = state.inner().clone();
    work(move || {
        let paths = match dropped {
            Some(paths) => paths,
            None => {
                let Some(files) = app
                    .dialog()
                    .file()
                    .set_title("Choose files for the phone")
                    .blocking_pick_files()
                else {
                    return Ok(None);
                };
                files
                    .into_iter()
                    .map(|file| file.into_path().map_err(error))
                    .collect::<Result<Vec<_>, _>>()?
            }
        };
        if paths.is_empty()
            || paths.len() > 20_000
            || paths.iter().any(|path| {
                !path.is_absolute()
                    || !path
                        .symlink_metadata()
                        .is_ok_and(|metadata| metadata.is_file())
            })
        {
            return Err("Choose 1–20,000 ordinary local files.".into());
        }
        let count = paths.len();
        lock(&state)?.transfer_files = paths;
        Ok(Some(count))
    })
    .await
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum TransferSource {
    Files,
    Export {
        selection: Option<Vec<usize>>,
    },
    Android {
        id: String,
        folders: Vec<omnirecovery::PhoneFolder>,
    },
}

#[derive(Serialize)]
struct TransferResult {
    backup: omnirecovery::BackupReport,
    unavailable_folders: Vec<&'static str>,
    path: String,
    delivery: Option<omnirecovery::PhoneDelivery>,
}

#[tauri::command]
async fn create_transfer(
    app: AppHandle,
    state: State<'_, Shared>,
    password: String,
    source: TransferSource,
    target: Option<String>,
) -> Result<Option<TransferResult>, String> {
    let password = Zeroizing::new(password);
    if let TransferSource::Android { id, .. } = &source
        && target.as_ref() == Some(id)
    {
        return Err("Choose different source and target phones.".into());
    }
    let export = match &source {
        TransferSource::Export { selection } => {
            let directory = selected(&state, Source::Transfer)?;
            let paths = selection
                .as_ref()
                .map(|indices| workflows::selected_paths(&state, Source::Transfer, indices))
                .transpose()?;
            Some((directory, paths))
        }
        TransferSource::Android { .. } | TransferSource::Files => None,
    };
    let picked_files = if matches!(source, TransferSource::Files) {
        lock(&state)?.transfer_files.clone()
    } else {
        Vec::new()
    };
    work(move || {
        use omnirecovery::TransferProtection;
        let protection = if password.is_empty() {
            TransferProtection::Unencrypted
        } else {
            TransferProtection::Passphrase(&password)
        };
        let temporary = target
            .as_ref()
            .map(|_| {
                tempfile::Builder::new()
                    .prefix("omnirecovery-transfer-")
                    .tempdir()
            })
            .transpose()
            .map_err(error)?;
        let path = if let Some(temporary) = &temporary {
            temporary.path().join("phone-transfer.omnibackup")
        } else {
            let path = app
                .dialog()
                .file()
                .set_title("Save phone-transfer archive")
                .set_file_name("phone-transfer.omnibackup")
                .add_filter("OmniRecovery archive", &["omnibackup"])
                .blocking_save_file();
            let Some(path) = picked(path)? else {
                return Ok(None);
            };
            path
        };
        let (backup, unavailable_folders) = match source {
            TransferSource::Files => {
                let backup =
                    omnirecovery::package_selected_computer_files(&picked_files, &path, protection)
                        .map_err(error)?;
                (backup, Vec::new())
            }
            TransferSource::Android { id, folders } => {
                let result =
                    omnirecovery::package_android_folders(&id, &folders, &path, protection)
                        .map_err(error)?;
                (result.backup, result.unavailable_folders)
            }
            TransferSource::Export { .. } => {
                let (directory, paths) = export.ok_or("Choose a source first.")?;
                let backup =
                    omnirecovery::package_transfer(&directory, &path, protection, paths.as_deref())
                        .map_err(error)?;
                (backup, Vec::new())
            }
        };
        let delivery = target
            .map(|id| omnirecovery::deliver_phone_archive(&path, &id))
            .transpose()
            .map_err(error)?;
        let path = delivery
            .as_ref()
            .map_or_else(|| path.display().to_string(), |report| report.path.clone());
        Ok(Some(TransferResult {
            backup,
            unavailable_folders,
            path,
            delivery,
        }))
    })
    .await
}

enum Media {
    Scan(Arc<Scanned>, usize),
    Repair(Arc<Repaired>),
}

impl Media {
    fn select(state: &Shared, repair: bool, index: usize) -> Result<Self, String> {
        let workspace = lock(state)?;
        if repair {
            return workspace
                .repair
                .clone()
                .filter(|job| job.report.status == "repair_available")
                .map(Self::Repair)
                .ok_or_else(|| "There is no verified repair to preview.".into());
        }
        let job = workspace.scan.clone().ok_or("Scan an image first.")?;
        if index >= job.report.findings.len() {
            return Err("Choose a valid finding.".into());
        }
        Ok(Self::Scan(job, index))
    }

    fn source(&self) -> &Path {
        match self {
            Self::Scan(job, _) => &job.source,
            Self::Repair(job) => &job.source,
        }
    }

    fn media_type(&self) -> Option<MediaType> {
        match self {
            Self::Scan(job, index) => Some(job.report.findings[*index].media_type),
            Self::Repair(job) => job.report.media_type,
        }
    }

    fn extension(&self) -> &'static str {
        match self.media_type() {
            Some(kind) => kind.extension(),
            None => match self {
                Self::Repair(job) => job.report.document_type.expect("verified document format"),
                Self::Scan(_, _) => unreachable!(),
            },
        }
    }

    fn read(&self) -> Result<Vec<u8>, String> {
        match self {
            Self::Scan(job, index) => omnirecovery::recover_candidate(
                &job.source,
                &job.report.source_sha256,
                &job.report.findings[*index],
            )
            .map_err(error),
            Self::Repair(job) => {
                let updated = omnirecovery::preview_repair(&job.source, job.expected.as_deref())
                    .map_err(error)?;
                let old_digest = job.report.result.as_ref().map(|result| &result.sha256);
                let new_digest = updated.report.result.as_ref().map(|result| &result.sha256);
                if updated.report.source_sha256 != job.report.source_sha256
                    || old_digest != new_digest
                {
                    return Err("The repair source changed. Run the assessment again.".into());
                }
                updated
                    .repaired_bytes
                    .ok_or_else(|| "The repair could not be re-verified.".into())
            }
        }
    }
}

#[derive(Serialize)]
struct MediaPreview {
    url: Option<String>,
    hex: String,
}

#[tauri::command]
async fn preview_media(
    state: State<'_, Shared>,
    repair: bool,
    index: usize,
) -> Result<MediaPreview, String> {
    let media = Media::select(&state, repair, index)?;
    work(move || {
        let bytes = media.read()?;
        let mime = media
            .media_type()
            .and_then(|kind| match kind {
                MediaType::Mp4 => Some("video/mp4"),
                MediaType::Mov => Some("video/quicktime"),
                MediaType::Wav => Some("audio/wav"),
                photo => photo.photo_mime(),
            })
            .filter(|_| bytes.len() <= 32 * 1024 * 1024);
        Ok(MediaPreview {
            url: mime.map(|mime| format!("data:{mime};base64,{}", STANDARD.encode(&bytes))),
            hex: hex_rows(0, &bytes[..bytes.len().min(256)]),
        })
    })
    .await
}

fn hex_rows(start: u64, bytes: &[u8]) -> String {
    bytes
        .chunks(16)
        .enumerate()
        .map(|(index, row)| {
            let offset = start + index as u64 * 16;
            let cells = row
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<Vec<_>>()
                .join(" ");
            format!("{offset:08x}  {cells}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[tauri::command]
async fn inspect_bytes(
    state: State<'_, Shared>,
    offset: u64,
    length: usize,
) -> Result<String, String> {
    let job = lock(&state)?.scan.clone().ok_or("Scan an image first.")?;
    work(move || {
        let bytes = omnirecovery::inspect_image_bytes(
            &job.source,
            &job.report.source_sha256,
            offset,
            length,
        )
        .map_err(error)?;
        Ok(hex_rows(offset, &bytes))
    })
    .await
}

#[tauri::command]
fn media_saving_available() -> bool {
    cfg!(target_os = "macos")
}

#[tauri::command]
async fn save_media(
    app: AppHandle,
    state: State<'_, Shared>,
    repair: bool,
    index: usize,
    job_id: Option<String>,
) -> Result<Option<String>, String> {
    let media = Media::select(&state, repair, index)?;
    work(move || {
        let progress = JobProgress {
            app: &app,
            event: "media-recovery-progress",
            job: job_id.as_deref(),
        };
        let extension = media.extension();
        progress.notify(
            "destination",
            "Choose where to save the verified copy",
            0,
            None,
            "files",
        );
        let path = app
            .dialog()
            .file()
            .set_title(if repair {
                "Save a repaired copy"
            } else {
                "Save to a different physical drive"
            })
            .set_file_name(format!(
                "omnirecovery-{}-{index}.{extension}",
                if repair { "repair" } else { "recovered" }
            ))
            .add_filter("Verified file", &[extension])
            .blocking_save_file();
        let Some(path) = picked(path)? else {
            return Ok(None);
        };
        progress.notify(
            "verify",
            "Re-reading the source and verifying the selected file",
            0,
            None,
            "files",
        );
        let read = || {
            let bytes = media.read()?;
            progress.notify(
                "write",
                "Writing the copy and checking its saved contents",
                0,
                None,
                "bytes",
            );
            Ok(bytes)
        };
        match &media {
            Media::Repair(job) => {
                let digest = &job
                    .report
                    .result
                    .as_ref()
                    .ok_or("Repair digest unavailable.")?
                    .sha256;
                omnirecovery::write_verified_new(&path, &read()?, digest).map_err(error)?;
            }
            Media::Scan(_, _) => destination::save_media(media.source(), &path, read)?,
        }
        progress.notify("saved", "Verified the saved copy", 1, Some(1), "files");
        Ok(Some(label(&path)))
    })
    .await
}

#[tauri::command]
async fn save_report(
    app: AppHandle,
    state: State<'_, Shared>,
    kind: ReportKind,
) -> Result<Option<String>, String> {
    let report = lock(&state)?
        .reports
        .get(&kind)
        .cloned()
        .ok_or("Run the analysis first.")?;
    work(move || {
        let path = app
            .dialog()
            .file()
            .set_title("Save analysis report")
            .set_file_name("omnirecovery-report.json")
            .add_filter("JSON report", &["json"])
            .blocking_save_file();
        let Some(path) = picked(path)? else {
            return Ok(None);
        };
        destination::save_report(
            &path,
            &serde_json::to_vec_pretty(&report.as_ref()).map_err(error)?,
        )
        .map_err(error)?;
        Ok(Some(label(&path)))
    })
    .await
}

fn main() {
    let startup = tool_window::startup();
    let workspace = Workspace {
        paths: HashMap::new(),
        reports: HashMap::new(),
        scan: None,
        repair: None,
        catalogues: HashMap::new(),
        disks: Vec::new(),
        active_volume: None,
        phone_browse: None,
        recent_capture: None,
        transfer_files: Vec::new(),
        demo: tempfile::tempdir().expect("temporary directory unavailable"),
    };
    tauri::Builder::default()
        .manage(startup.clone())
        .manage(Arc::new(scan_review::Reviews::default()))
        .manage(phone_copies::SearchState::default())
        .manage(model_manager::ModelJobs::default())
        .manage(workflows::MirrorSession::default())
        .setup(move |app| {
            issue_report::install(app);
            tool_window::set_title(app, &startup)?;
            Ok(())
        })
        .manage(Arc::new(Mutex::new(workspace)))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            issue_report::issue_report,
            updates::desktop_update,
            tool_window::tool_startup,
            tool_window::open_tool_window,
            tool_window::open_phone_window,
            composer_assist,
            composer_phone_trash,
            composer_reference,
            pick_source,
            workflows::select_deleted_image,
            workflows::run_deleted_recovery,
            scan_review::scan_phone_for_review,
            scan_review::save_review_selection,
            scan_review::close_scan_review,
            scan_phone_backup_media,
            recover_android_media_history,
            recover_android_thumbnail_cache,
            recover_live_gallery_cache,
            demo_image,
            scan_image,
            repair_file,
            compare_sources,
            create_transfer,
            pick_transfer_files,
            phone_volumes,
            phone_copies::find_phone_media_copies,
            phone_copies::save_phone_media_copy,
            browse_phone,
            save_phone_file,
            preview_phone_photo,
            file_preview::preview_phone_file,
            phone_copies::preview_phone_media_copy,
            read_screen_frame,
            preview_media,
            inspect_bytes,
            media_saving_available,
            workflows::discover_devices,
            workflows::list_acquisition_devices,
            workflows::backup_history,
            workflows::verify_history_item,
            workflows::fastboot_devices,
            workflows::ios_recovery_device,
            workflows::change_ios_recovery,
            workflows::android_details,
            workflows::terminal_menu,
            workflows::device_terminal,
            investigation::batch_devices,
            workflows::firmware_preflight,
            workflows::phone_wipe_plan,
            workflows::mirror_android,
            workflows::mirror_active,
            workflows::stop_mirror,
            workflows::capture_usb_device,
            workflows::choose_volume,
            workflows::discover_phones,
            workflows::pair_wireless_android,
            workflows::connect_wireless_android,
            workflows::scan_catalogue,
            workflows::inspect_catalogue_entry,
            workflows::copy_catalogue_entry,
            workflows::take_capture,
            workflows::capture_status,
            workflows::compare_saved,
            workflows::clone_image,
            workflows::inspect_export_records,
            workflows::device_doctor,
            workflows::local_ai_advice,
            investigation::list_local_investigation_models,
            investigation::preview_investigation_plan,
            model_profile::local_model_fit,
            model_manager::inspect_local_models,
            model_manager::pull_local_model,
            model_manager::cancel_local_model_pull,
            model_manager::delete_local_model,
            investigation::run_investigation,
            workflows::decrypt_whatsapp,
            workflows::verify_evidence,
            workflows::analyze_phone_artifacts,
            portable_parser::portable_parser_status,
            portable_parser::launch_portable_parser,
            workflows::list_deleted_evidence,
            workflows::recover_deleted_evidence,
            analysis_suite::run_analysis_suite,
            portable_files::portable_devices,
            portable_files::portable_list,
            portable_files::portable_save,
            portable_files::ios_create_folder,
            portable_files::ios_import_file,
            workflows::analyze_image,
            workflows::carve_scan_image,
            workflows::import_fqlite,
            workflows::forensic_tool_status,
            workflows::list_fat_candidates,
            workflows::recover_fat_candidate,
            workflows::filesystem_timeline,
            workflows::search_evidence,
            workflows::examine_memory,
            workflows::select_recent_capture,
            workflows::scan_evidence,
            workflows::clone_evidence,
            workflows::security_scan,
            workflows::activity_logs,
            workflows::move_activity_log,
            workflows::export_activity_log,
            workflows::sanitize_plan,
            save_media,
            save_report
        ])
        .build(tauri::generate_context!())
        .expect("failed to launch OmniRecovery")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<workflows::MirrorSession>().stop_on_exit();
                #[cfg(target_os = "macos")]
                omnirecovery::android_usb::stop_private_usb();
            }
        });
}
