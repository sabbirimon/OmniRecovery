#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analysis_suite;
mod destination;
mod devices;
mod investigation;
mod issue_report;
mod portable_files;
mod portable_parser;
mod records;
mod security;
mod tool_window;
mod workflows;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use omnirecovery::{Catalogue, MediaType, RepairReport, ScanOptions, ScanReport, StorageProfile};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};
use zeroize::Zeroizing;

type Shared = Arc<Mutex<Workspace>>;

#[derive(Clone, Copy, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Source {
    Image,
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

#[tauri::command]
async fn scan_image(
    app: AppHandle,
    state: State<'_, Shared>,
    storage: StorageProfile,
    offset: u64,
    length: Option<u64>,
    media: Option<MediaType>,
) -> Result<Value, String> {
    let source = selected(&state, Source::Image)?;
    let state = state.inner().clone();
    work(move || {
        workflows::tracked(&app, "image_scan", || {
            let report = omnirecovery::scan_selected_media(
                &source,
                ScanOptions {
                    storage,
                    offset,
                    length,
                },
                media,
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
            Some(MediaType::Jpeg) => "jpg",
            Some(MediaType::Png) => "png",
            Some(MediaType::Mp4) => "mp4",
            Some(MediaType::Mov) => "mov",
            Some(MediaType::Wav) => "wav",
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
        let mime = match media.media_type() {
            Some(MediaType::Jpeg) => Some("image/jpeg"),
            Some(MediaType::Png) => Some("image/png"),
            _ => None,
        };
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
) -> Result<Option<String>, String> {
    let media = Media::select(&state, repair, index)?;
    work(move || {
        let extension = media.extension();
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
        match &media {
            Media::Repair(job) => {
                let digest = &job
                    .report
                    .result
                    .as_ref()
                    .ok_or("Repair digest unavailable.")?
                    .sha256;
                omnirecovery::write_verified_new(&path, &media.read()?, digest).map_err(error)?;
            }
            Media::Scan(_, _) => destination::save_media(media.source(), &path, || media.read())?,
        }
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
            tool_window::tool_startup,
            tool_window::open_tool_window,
            tool_window::open_phone_window,
            pick_source,
            demo_image,
            scan_image,
            repair_file,
            compare_sources,
            create_transfer,
            pick_transfer_files,
            phone_volumes,
            browse_phone,
            save_phone_file,
            preview_phone_photo,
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
            }
        });
}
