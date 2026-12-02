use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tauri::Manager;

const ISSUE_BASE: &str = "https://github.com/sabbirimon/OmniRecovery/issues/";

fn gh_binary() -> Option<PathBuf> {
    let name = if cfg!(windows) { "gh.exe" } else { "gh" };
    let mut dirs: Vec<_> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .collect();
    dirs.extend(
        ["/opt/homebrew/bin", "/usr/local/bin"]
            .into_iter()
            .map(PathBuf::from),
    );
    if let Some(dir) = std::env::var_os("ProgramFiles") {
        dirs.push(PathBuf::from(dir).join("GitHub CLI"));
    }
    dirs.into_iter().map(|p| p.join(name)).find(|p| p.is_file())
}

fn publish(title: &str, body: &str) -> Result<String, String> {
    let gh = gh_binary().ok_or("Install and sign in to GitHub CLI, or choose Review on GitHub.")?;
    let mut child = Command::new(gh)
        .args([
            "api",
            "--hostname",
            "github.com",
            "--method",
            "POST",
            "repos/sabbirimon/OmniRecovery/issues",
            "--input",
            "-",
            "--jq",
            ".html_url",
        ])
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not start GitHub CLI.")?;
    let json = serde_json::json!({"title": title, "body": body}).to_string();
    let sent = child.stdin.take().unwrap().write_all(json.as_bytes());
    let start = Instant::now();
    while matches!(child.try_wait(), Ok(None)) && start.elapsed() < Duration::from_secs(45) {
        std::thread::sleep(Duration::from_millis(100));
    }
    if !matches!(child.try_wait(), Ok(Some(_))) {
        let _ = child.kill();
    }
    let out = child
        .wait_with_output()
        .map_err(|_| "Unable to confirm submission. Check the issue list before retrying.")?;
    let link = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if sent.is_err()
        || !out.status.success()
        || !link
            .strip_prefix(ISSUE_BASE)
            .is_some_and(|s| s.parse::<u64>().is_ok())
    {
        return Err("Submission was not confirmed. Check GitHub sign-in, Issues access and the issue list before retrying.".into());
    }
    Ok(link)
}

fn consent(dir: &Path) -> bool {
    dir.join("enabled").is_file()
}

fn remember(dir: &Path, category: &str) {
    if consent(dir) {
        let _ = fs::write(dir.join("pending"), category);
    }
}

pub fn install(app: &tauri::App) {
    if let Ok(dir) = app.path().app_local_data_dir() {
        let dir = dir.join("issue-reporting");
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            remember(&dir, "Native panic");
            previous(info);
        }));
    }
}

#[tauri::command]
pub async fn issue_report(
    app: tauri::AppHandle,
    action: String,
    title: String,
    body: String,
) -> Result<String, String> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|_| "App storage unavailable.")?
        .join("issue-reporting");
    tauri::async_runtime::spawn_blocking(move || dispatch(&dir, &action, &title, &body))
        .await
        .map_err(|_| "Report worker stopped.")?
}

fn dispatch(dir: &Path, action: &str, title: &str, body: &str) -> Result<String, String> {
    match action {
        "status" => Ok(consent(dir).to_string()),
        "enable" => {
            fs::create_dir_all(dir)
                .and_then(|_| fs::write(dir.join("enabled"), b"1"))
                .map_err(|_| "Could not save preference.")?;
            Ok("true".into())
        }
        "disable" => {
            for file in ["enabled", "pending", "attempt"] {
                match fs::remove_file(dir.join(file)) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        return Err("Could not clear reporting preference.".into());
                    }
                    _ => {}
                }
            }
            Ok("false".into())
        }
        "ui-fault" => {
            remember(dir, "Interface failure");
            Ok(String::new())
        }
        "flush" => {
            // Serialize windows and keep at most one attempt per day, including ambiguous network failures.
            static FLUSH: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let _guard = FLUSH.lock().map_err(|_| "Crash reporter unavailable.")?;
            if !consent(dir) || gh_binary().is_none() {
                return Ok(String::new());
            }
            let Ok(category) = fs::read_to_string(dir.join("pending")) else {
                return Ok(String::new());
            };
            if !matches!(category.as_str(), "Native panic" | "Interface failure") {
                return Ok(String::new());
            }
            if fs::metadata(dir.join("attempt"))
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age.as_secs() < 86400)
            {
                return Ok(String::new());
            }
            fs::write(dir.join("attempt"), b"1")
                .and_then(|_| fs::remove_file(dir.join("pending")))
                .map_err(|_| "Could not record crash report attempt.")?;
            if !consent(dir) {
                return Ok(String::new());
            }
            publish(
                "Automatic crash report",
                &format!(
                    "OmniRecovery {}\nPlatform: {}\nCategory: {category}",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::OS
                ),
            )
        }
        "submit" | "browser" => {
            if title.trim().is_empty()
                || title.chars().count() > 180
                || body.trim().is_empty()
                || body.len() > 50000
            {
                return Err("Enter a title and description within the displayed limits.".into());
            }
            if action == "submit" {
                return publish(title, body);
            }
            let mut url = tauri::Url::parse(&format!("{ISSUE_BASE}new")).unwrap();
            url.query_pairs_mut()
                .append_pair("title", title)
                .append_pair("body", body);
            if url.as_str().len() > 7000 {
                return Err("For a long report, copy the details and open the issue tracker, or submit here with GitHub CLI.".into());
            }
            open(url.as_str())
        }
        "tracker" => open(&format!("{ISSUE_BASE}new")),
        _ => Err("Unknown reporting action.".into()),
    }
}

fn open(url: &str) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    let mut command = Command::new("/usr/bin/open");
    #[cfg(target_os = "linux")]
    let mut command = Command::new("xdg-open");
    #[cfg(windows)]
    let mut command = {
        let mut c = Command::new("rundll32.exe");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    command
        .arg(url)
        .spawn()
        .map_err(|_| "Could not open your browser.")?;
    Ok("Review the draft and submit it on GitHub.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crash_recording_is_opt_in_and_revocable() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        assert_eq!(dispatch(dir, "status", "", "").unwrap(), "false");
        dispatch(dir, "ui-fault", "private title", "private details").unwrap();
        assert!(!dir.join("pending").exists());
        dispatch(dir, "enable", "", "").unwrap();
        dispatch(dir, "ui-fault", "private title", "private details").unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("pending")).unwrap(),
            "Interface failure"
        );
        dispatch(dir, "disable", "", "").unwrap();
        assert!(!consent(dir) && !dir.join("pending").exists());
        assert!(dispatch(dir, "submit", "", "details").is_err());
    }
}
