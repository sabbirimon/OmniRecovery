use super::{error, picked, tool_window, work};
use omnirecovery::{ExportFile, Transport};
use serde_json::Value;
use std::sync::Mutex;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

struct Scan {
    transport: Transport,
    id: String,
    volume: String,
    items: Vec<Value>,
}

#[derive(Default)]
pub(super) struct SearchState(Mutex<(u64, Option<Scan>)>);

#[tauri::command]
pub(super) async fn find_phone_media_copies(
    state: State<'_, SearchState>,
    startup: State<'_, tool_window::Startup>,
    transport: Transport,
    id: String,
    volume: Option<String>,
    folder: Option<String>,
    name: Option<String>,
    sha256: Option<String>,
    bytes: Option<u64>,
) -> Result<Value, String> {
    startup.check_phone(transport, &id)?;
    let ticket = {
        let mut state = state.0.lock().map_err(error)?;
        state.0 += 1;
        state.1 = None;
        state.0
    };
    let volume = volume.unwrap_or_else(|| "internal".into());
    let device = id.clone();
    let storage = volume.clone();
    let mut report = work(move || {
        let reference = match (sha256.as_deref(), bytes) {
            (Some(digest), Some(length)) => Some((digest, length)),
            (None, None) => None,
            _ => return Err("Enter both the original SHA-256 and its size in bytes.".into()),
        };
        omnirecovery::find_android_media_copies(
            transport,
            &device,
            &storage,
            folder.as_deref(),
            name.as_deref(),
            reference,
        )
        .map_err(error)
    })
    .await?;
    let mut state = state.0.lock().map_err(error)?;
    if state.0 != ticket {
        return Err("A newer phone search has replaced this one.".into());
    }
    let items = report["items"]
        .as_array()
        .ok_or("Missing phone search results.")?
        .clone();
    state.1 = Some(Scan {
        transport,
        id,
        volume,
        items,
    });
    report["receipt"] = Value::String(ticket.to_string());
    Ok(report)
}

#[tauri::command]
pub(super) async fn save_phone_media_copy(
    app: AppHandle,
    state: State<'_, SearchState>,
    startup: State<'_, tool_window::Startup>,
    transport: Transport,
    id: String,
    receipt: String,
    index: usize,
) -> Result<Option<ExportFile>, String> {
    startup.check_phone(transport, &id)?;
    let (volume, item) = search_item(&state, transport, &id, &receipt, index)?;
    work(move || {
        let file = item["path"].as_str().ok_or("Missing phone path.")?;
        let name = file.rsplit('/').next().ok_or("Missing filename.")?;
        let dialog = app
            .dialog()
            .file()
            .set_title("Save this phone file to the computer")
            .set_file_name(name);
        let Some(output) = picked(dialog.blocking_save_file())? else {
            return Ok(None);
        };
        omnirecovery::export_verified_volume_file(
            transport,
            &id,
            &volume,
            file,
            &output,
            item["sha256"].as_str(),
            item["bytes"].as_u64(),
        )
        .map(Some)
        .map_err(error)
    })
    .await
}

fn search_item(
    state: &SearchState,
    transport: Transport,
    id: &str,
    receipt: &str,
    index: usize,
) -> Result<(String, Value), String> {
    let state = state.0.lock().map_err(error)?;
    let scan = state
        .1
        .as_ref()
        .filter(|s| s.transport == transport && s.id == id && receipt == state.0.to_string())
        .ok_or("The phone search changed. Search the selected phone again.")?;
    Ok((
        scan.volume.clone(),
        scan.items
            .get(index)
            .ok_or("Choose an item from this search.")?
            .clone(),
    ))
}

#[tauri::command]
pub(super) async fn preview_phone_media_copy(
    state: State<'_, SearchState>,
    startup: State<'_, tool_window::Startup>,
    transport: Transport,
    id: String,
    receipt: String,
    index: usize,
) -> Result<Value, String> {
    startup.check_phone(transport, &id)?;
    let (volume, item) = search_item(&state, transport, &id, &receipt, index)?;
    work(move || {
        super::file_preview::from_phone(
            transport,
            &id,
            &volume,
            item["path"].as_str().ok_or("Missing phone path")?,
            item["sha256"].as_str(),
            item["bytes"].as_u64(),
        )
    })
    .await
}
