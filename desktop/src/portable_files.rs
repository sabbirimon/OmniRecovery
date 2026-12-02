use super::*;
use omnirecovery::{PortableDevice, PortableEntry, PortableTransport};
use serde_json::json;

#[tauri::command]
pub(super) async fn portable_devices(
    transport: PortableTransport,
) -> Result<Vec<PortableDevice>, String> {
    work(move || transport.devices().map_err(error)).await
}

#[tauri::command]
pub(super) async fn portable_list(
    transport: PortableTransport,
    device: String,
    folder: String,
) -> Result<Vec<PortableEntry>, String> {
    work(move || transport.list(&device, &folder).map_err(error)).await
}

#[tauri::command]
pub(super) async fn portable_save(
    app: AppHandle,
    transport: PortableTransport,
    device: String,
    file: String,
    name: String,
    size: Option<u64>,
) -> Result<Value, String> {
    work(move || {
        let filename = if name.is_empty() || name == "." || name == ".." || name.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c)) { "device-file" } else { &name };
        let Some(target) = picked(app.dialog().file().set_title("Save a copy from this phone").set_file_name(filename).blocking_save_file())? else { return Ok(Value::Null) };
        workflows::tracked(&app, "portable_file_export", || {
            let saved = transport.save(&device, &file, &target, size).map_err(error)?;
            Ok(json!({"transport":transport,"output":target,"bytes":saved.length,"sha256":saved.sha256}))
        })
    }).await
}

#[tauri::command]
pub(super) async fn ios_create_folder(
    app: AppHandle,
    device: String,
    folder: String,
    name: String,
) -> Result<Value, String> {
    work(move || {
        workflows::tracked(&app, "ios_create_folder", || {
            omnirecovery::portable_ios::create_folder(&device, &folder, &name)
                .map(|entry| json!(entry))
                .map_err(error)
        })
    })
    .await
}

#[tauri::command]
pub(super) async fn ios_import_file(
    app: AppHandle,
    device: String,
    folder: String,
) -> Result<Value, String> {
    work(move || {
        let dialog = app
            .dialog()
            .file()
            .set_title("Choose a file to copy to the selected iPhone or iPad");
        let Some(source) = picked(dialog.blocking_pick_file())? else {
            return Ok(Value::Null);
        };
        workflows::tracked(&app, "ios_import_file", || {
            omnirecovery::portable_ios::import_file(&device, &folder, &source)
                .map(|entry| json!(entry))
                .map_err(error)
        })
    })
    .await
}
