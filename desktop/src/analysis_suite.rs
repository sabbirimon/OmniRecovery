use super::*;
use serde_json::json;

#[tauri::command]
pub(super) async fn run_analysis_suite(
    app: AppHandle,
    state: State<'_, Shared>,
    checks: Option<Vec<omnirecovery::ImageCheck>>,
) -> Result<Value, String> {
    let slot = if checks.is_some() {
        Source::Evidence
    } else {
        Source::LeappExport
    };
    let source = selected(&state, slot)?;
    work(move || {
        let Some(destination) = picked(app.dialog().file().set_title("Save analysis results").blocking_pick_folder())? else {return Ok(Value::Null)};
        workflows::tracked(&app, "analysis_suite", || {
            let report = match checks {
                Some(checks) => omnirecovery::analyze_image_suite(&source,&destination,&checks),
                None => omnirecovery::analyze_mobile_export(&source,&destination),
            }.map_err(error)?;
            let file = std::fs::File::open(report.output.join("data/summary.json")).map_err(error)?;
            let summary:Value = serde_json::from_reader(file).map_err(error)?;
            let rows=summary["results"].as_array().ok_or("Missing analysis results")?;
            let failures=rows.iter().filter(|r|r["status"]=="failed").count();
            Ok(json!({"output":report.output,"completed":rows.len()-failures,"failed":failures,
                "files_inventoried":summary.get("files_inventoried"),"skipped_paths":summary.get("skipped_paths"),
                "engines":rows.iter().filter(|r|r.get("engine").is_some()).collect::<Vec<_>>() }))
        })
    }).await
}
