use futures_util::future::{AbortHandle, Abortable};
use reqwest::{Client, Method, Response, redirect::Policy};
use serde_json::{Value, json};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, State};

const BASE: &str = "http://127.0.0.1:11434/api";
const MAX_LINE: usize = 32 * 1024;
#[derive(Default)]
pub(super) struct ModelJobs(Mutex<Option<(String, Option<AbortHandle>)>>);

impl ModelJobs {
    fn reserve(
        &self,
        key: &str,
        handle: Option<AbortHandle>,
    ) -> Result<ModelReservation<'_>, String> {
        let mut active = self.0.lock().map_err(super::error)?;
        if active.is_some() {
            return Err("A model operation is already running.".into());
        }
        *active = Some((key.to_owned(), handle));
        Ok(ModelReservation(self))
    }
}
struct ModelReservation<'a>(&'a ModelJobs);
impl Drop for ModelReservation<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.0.0.lock() {
            *guard = None;
        }
    }
}

fn client() -> Result<Client, String> {
    Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(4))
        .read_timeout(Duration::from_secs(180))
        .build()
        .map_err(super::error)
}

fn downloadable(name: &str) -> bool {
    let mut parts = name.split(':');
    let valid = |part: &str| {
        !part.is_empty()
            && part.as_bytes()[0].is_ascii_alphanumeric()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    name.len() <= 160
        && !name.to_ascii_lowercase().contains("cloud")
        && parts.next().is_some_and(valid)
        && parts.next().is_none_or(valid)
        && parts.next().is_none()
}

async fn bounded(mut response: Response, limit: usize) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(super::error)? {
        if data.len() + chunk.len() > limit {
            return Err("Ollama returned an oversized response.".into());
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

async fn accepted(response: Response) -> Result<Response, String> {
    if response.status().is_success() {
        return Ok(response);
    }
    let status = response.status();
    let data = bounded(response, MAX_LINE).await?;
    let details = serde_json::from_slice::<Value>(&data).ok();
    let reason = details
        .as_ref()
        .and_then(|v| v["error"].as_str())
        .unwrap_or(status.as_str());
    Err(format!("Ollama returned {status}: {reason}"))
}

async fn tags(http: &Client, base: &str) -> Result<Vec<omnirecovery::LocalModel>, String> {
    let response = http
        .get(format!("{base}/tags"))
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|_| {
            "Ollama did not respond on this computer. Start Ollama and refresh.".to_owned()
        })?;
    let data = bounded(accepted(response).await?, 1_048_576).await?;
    let parsed: Value = serde_json::from_slice(&data).map_err(super::error)?;
    if !parsed["models"].is_array() {
        return Err("Ollama returned an invalid model list.".into());
    }
    Ok(omnirecovery::local_models(&parsed))
}

async fn change(
    http: &Client,
    base: &str,
    method: Method,
    route: &str,
    data: Value,
) -> Result<Response, String> {
    let response = http
        .request(method, format!("{base}/{route}"))
        .header("Content-Type", "application/json")
        .body(data.to_string())
        .send()
        .await
        .map_err(super::error)?;
    accepted(response).await
}

fn progress_line(line: &[u8], mut notify: impl FnMut(&Value)) -> Result<bool, String> {
    let record: Value = serde_json::from_slice(line).map_err(super::error)?;
    if let Some(error) = record["error"].as_str() {
        return Err(format!("Download failed: {error}"));
    }
    let status = record["status"]
        .as_str()
        .ok_or("Missing Ollama download status.")?;
    notify(
        &json!({"status":status,"completed":record["completed"].as_u64(),"total":record["total"].as_u64()}),
    );
    Ok(status == "success")
}

async fn pull(
    http: &Client,
    base: &str,
    name: &str,
    mut notify: impl FnMut(&Value),
) -> Result<(), String> {
    let mut response = change(
        http,
        base,
        Method::POST,
        "pull",
        json!({"model":name,"stream":true}),
    )
    .await?;
    let mut line = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(super::error)? {
        for bytes in chunk.split_inclusive(|b| *b == b'\n') {
            if line.len() + bytes.len() > MAX_LINE {
                return Err("Oversized Ollama progress record.".into());
            }
            line.extend_from_slice(bytes);
            if line.last() == Some(&b'\n') {
                if !line.iter().all(u8::is_ascii_whitespace) && progress_line(&line, &mut notify)? {
                    return Ok(());
                }
                line.clear();
            }
        }
    }
    if !line.is_empty() && progress_line(&line, notify)? {
        return Ok(());
    }
    Err("Ollama stopped before confirming download completion.".into())
}

#[tauri::command]
pub(super) async fn inspect_local_models() -> Result<Vec<omnirecovery::LocalModel>, String> {
    tags(&client()?, BASE).await
}

#[tauri::command]
pub(super) async fn pull_local_model(
    app: AppHandle,
    jobs: State<'_, ModelJobs>,
    model: String,
    job_id: String,
) -> Result<(), String> {
    if !downloadable(&model) {
        return Err("Enter a local Ollama library model ID, such as qwen2.5:1.5b.".into());
    }
    if job_id.is_empty() || job_id.len() > 100 {
        return Err("Invalid download ID.".into());
    }
    let http = client()?;
    let (abort, reg) = AbortHandle::new_pair();
    let _reservation = jobs.reserve(&job_id, Some(abort))?;
    let mut last_status = String::new();
    let mut last_emit = Instant::now();
    Abortable::new(
        pull(&http, BASE, &model, |record| {
            let status = record["status"].as_str().unwrap_or("");
            if status != last_status
                || last_emit.elapsed() >= Duration::from_millis(120)
                || (record["total"].is_u64() && record["completed"] == record["total"])
            {
                let _ = app.emit_to(
                    "main",
                    "model-download-progress",
                    json!({"jobId":job_id,"model":model,"progress":record}),
                );
                last_status.clear();
                last_status.push_str(status);
                last_emit = Instant::now();
            }
        }),
        reg,
    )
    .await
    .map_err(|_| "Download canceled.".to_owned())?
}

#[tauri::command]
pub(super) fn cancel_local_model_pull(
    jobs: State<'_, ModelJobs>,
    job_id: String,
) -> Result<bool, String> {
    let active = jobs.0.lock().map_err(super::error)?;
    if let Some((id, Some(abort))) = active.as_ref()
        && *id == job_id
    {
        abort.abort();
        return Ok(true);
    }
    Ok(false)
}

async fn remove(http: &Client, base: &str, name: &str) -> Result<(), String> {
    if !tags(http, base).await?.iter().any(|m| m.name == name) {
        return Err("Select an installed local model and refresh the list.".into());
    }
    change(http, base, Method::DELETE, "delete", json!({"model":name})).await?;
    Ok(())
}

#[tauri::command]
pub(super) async fn delete_local_model(
    jobs: State<'_, ModelJobs>,
    model: String,
) -> Result<(), String> {
    let _reservation = jobs.reserve("remove", None)?;
    remove(&client()?, BASE, &model).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn model_registry_ids_and_transfer_records() {
        for name in ["qwen2.5:1.5b", "gemma4:e4b", "llama3"] {
            assert!(downloadable(name));
        }
        for name in [
            "",
            "../name",
            "test:cloud",
            "http://remote",
            "model:",
            "a:b:c",
            "a\n",
        ] {
            assert!(!downloadable(name));
        }
        assert!(progress_line(br#"{"status":"success"}"#, |_| {}).unwrap());
        assert!(
            !progress_line(
                br#"{"status":"downloading","completed":3,"total":10}"#,
                |v| assert_eq!(v["completed"], 3)
            )
            .unwrap()
        );
        assert!(
            progress_line(br#"{"error":"disk full"}"#, |_| {})
                .unwrap_err()
                .contains("disk full")
        );
    }

    #[test]
    fn mocked_provider_streams_download_and_removes_only_installed_local_model() {
        let listen = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/api", listen.local_addr().unwrap());
        let worker = std::thread::spawn(move || {
            let list = r#"{"models":[{"name":"qa:tiny","size":42},{"name":"qa:cloud","size":12}]}"#;
            let messages = [
                ("GET /api/tags", list),
                (
                    "POST /api/pull",
                    "{\"status\":\"downloading\",\"completed\":3,\"total\":7}\n{\"status\":\"success\"}\n",
                ),
                ("GET /api/tags", list),
                ("GET /api/tags", list),
                ("DELETE /api/delete", "{}"),
            ];
            for (request, payload) in messages {
                let (mut conn, _) = listen.accept().unwrap();
                let mut reader = BufReader::new(conn.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                assert!(first.starts_with(request), "{first}");
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':')
                        && name.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse().unwrap();
                    }
                }
                if length > 0 {
                    let mut bytes = vec![0; length];
                    reader.read_exact(&mut bytes).unwrap();
                    let body: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(body["model"], "qa:tiny");
                    if request.starts_with("POST") {
                        assert_eq!(body["stream"], true);
                    }
                }
                write!(
                    conn,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                    payload.len()
                )
                .unwrap();
                conn.write_all(payload.as_bytes()).unwrap();
            }
        });
        tauri::async_runtime::block_on(async {
            let http = client().unwrap();
            let models = tags(&http, &base).await.unwrap();
            assert_eq!(models.len(), 1);
            assert_eq!(models[0].bytes, 42);
            let mut records = Vec::new();
            pull(&http, &base, "qa:tiny", |r| records.push(r.clone()))
                .await
                .unwrap();
            assert_eq!(records.len(), 2);
            assert_eq!(records[0]["total"], 7);
            assert!(remove(&http, &base, "other:tiny").await.is_err());
            remove(&http, &base, "qa:tiny").await.unwrap();
        });
        worker.join().unwrap();
    }

    #[test]
    fn jobs_release_on_cancel_and_error() {
        let jobs = ModelJobs::default();
        let (abort, reg) = AbortHandle::new_pair();
        let reservation = jobs.reserve("one", Some(abort.clone())).unwrap();
        assert!(jobs.reserve("two", None).is_err());
        abort.abort();
        assert!(
            tauri::async_runtime::block_on(Abortable::new(std::future::pending::<()>(), reg))
                .is_err()
        );
        drop(reservation);
        assert!(jobs.reserve("two", None).is_ok());
    }

    #[test]
    #[ignore = "read-only inventory from an explicitly started local Ollama runtime"]
    fn installed_local_ollama_dashboard_read_only() {
        let models = tauri::async_runtime::block_on(tags(&client().unwrap(), BASE)).unwrap();
        assert!(models.iter().all(|m| m.bytes > 0));
        eprintln!("Local Ollama reported {} installed entries.", models.len());
    }
}
