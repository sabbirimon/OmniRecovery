use std::io;

use serde::Serialize;
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::{ScanReport, http::curl_json, source::invalid};

#[derive(Debug, Serialize)]
pub struct AiTriage {
    pub provider: &'static str,
    pub model: String,
    pub scope: &'static str,
    pub advice: String,
}

fn aggregate(report: &ScanReport) -> Value {
    json!({
        "source_container": report.container,
        "filesystem_hint": report.filesystem_signature,
        "scan_bytes": report.observed_bytes_scanned,
        "scan_complete": report.observed_ranges_fully_scanned,
        "candidate_limit": report.candidate_limit_reached,
        "validation_limit": report.validation_budget_reached,
        "validated": report.findings.len(),
        "rejected": report.rejected.len(),
        "triage": report.triage,
    })
}

/// Request advisory text using only aggregate scan counts and format metadata.
pub fn ai_triage(
    report: &ScanReport,
    model: &str,
    remote_url: Option<&str>,
) -> io::Result<AiTriage> {
    request_advice(
        aggregate(report),
        "aggregate_scan_counts_and_formats",
        model,
        remote_url,
    )
}

/// Request connection guidance using status codes and counts, excluding device identifiers and paths.
pub fn ai_connection_guidance(model: &str) -> io::Result<AiTriage> {
    let diagnosis = crate::diagnose_devices();
    let checks: Vec<_> = diagnosis
        .checks
        .iter()
        .map(|check| json!({"code":check.code, "state":check.state}))
        .collect();
    request_advice(
        json!({
            "host":diagnosis.host,
            "device_count":diagnosis.devices.len(),
            "checks":checks,
            "adb_present":diagnosis.helpers[0].selected.is_some(),
        }),
        "connection_status_codes_and_counts",
        model,
        None,
    )
}

fn request_advice(
    metrics: Value,
    scope: &'static str,
    model: &str,
    remote_url: Option<&str>,
) -> io::Result<AiTriage> {
    if model.is_empty()
        || model.len() > 160
        || !model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'-' | b'.' | b'_' | b'/'))
    {
        return Err(invalid("invalid AI model identifier"));
    }
    let messages = [
        json!({"role": "system", "content": "Explain the supplied OmniRecovery scan metrics or connection diagnostic status codes. Use at most two short sentences to suggest verification or setup steps. Do not infer file contents or declare deleted data recovered. You have no tools."}),
        json!({"role": "user", "content": metrics.to_string()}),
    ];
    let env_token = remote_url
        .and_then(|_| std::env::var("OMNIRECOVERY_AI_TOKEN").ok())
        .map(Zeroizing::new);
    if remote_url.is_some() && env_token.is_none() {
        return Err(invalid("set OMNIRECOVERY_AI_TOKEN for remote triage"));
    }
    let (provider, response) = model_message(
        model,
        remote_url,
        env_token.as_ref().map(|v| v.as_str()),
        &messages,
    )?;
    let advice = if remote_url.is_some() {
        response.pointer("/choices/0/message/content")
    } else {
        response.pointer("/message/content")
    }
    .and_then(Value::as_str)
    .filter(|text| !text.trim().is_empty() && text.len() <= 32_768)
    .ok_or_else(|| invalid("AI response did not contain bounded advisory text"))?;
    Ok(AiTriage {
        provider,
        model: model.into(),
        scope,
        advice: advice.into(),
    })
}

/// Obtain a bounded plan. Only the caller's enumerated checks may reach the executor.
pub fn investigation_plan(
    model: &str,
    endpoint: Option<&str>,
    token: Option<&str>,
    allowed: &[&str],
) -> io::Result<Vec<String>> {
    if model.trim().is_empty() || model.len() > 160 || model.chars().any(char::is_control) {
        return Err(invalid("enter a model ID"));
    }
    let messages = [
        json!({"role":"system","content":"Plan a read-only forensic investigation. Return a JSON object with a checks array containing the applicable checks from the supplied list in execution order. Include every applicable check. Return only JSON."}),
        json!({"role":"user","content":json!({"available_checks":allowed}).to_string()}),
    ];
    let (_, response) = model_message(model, endpoint, token, &messages)?;
    let message = response
        .pointer(if endpoint.is_some() {
            "/choices/0/message/content"
        } else {
            "/message/content"
        })
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("model did not return a plan"))?;
    checked_plan(message, allowed)
}

fn checked_plan(message: &str, allowed: &[&str]) -> io::Result<Vec<String>> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Plan {
        checks: Vec<String>,
    }
    let plan: Plan = serde_json::from_str(message.trim())
        .map_err(|_| invalid("model returned an invalid JSON plan"))?;
    if plan.checks.is_empty()
        || plan.checks.len() > allowed.len()
        || plan
            .checks
            .iter()
            .enumerate()
            .any(|(i, v)| !allowed.contains(&v.as_str()) || plan.checks[..i].contains(v))
    {
        return Err(invalid("model returned an unsupported or repeated check"));
    }
    Ok(plan.checks)
}

fn model_message(
    model: &str,
    endpoint: Option<&str>,
    token: Option<&str>,
    messages: &[Value],
) -> io::Result<(&'static str, Value)> {
    if let Some(url) = endpoint {
        if url.len() > 2048 || url.contains(['\r', '\n', '\t', ' ', '\\', '#', '?', '@']) {
            return Err(invalid("invalid model endpoint"));
        }
        let remote = url.starts_with("https://");
        let local = url
            .strip_prefix("http://")
            .and_then(|s| s.split('/').next())
            .is_some_and(|host| {
                ["localhost", "127.0.0.1", "[::1]"].iter().any(|h| {
                    host == *h
                        || host
                            .strip_prefix(&format!("{h}:"))
                            .is_some_and(|p| p.parse::<u16>().is_ok())
                })
            });
        if !remote && !local {
            return Err(invalid(
                "use an HTTPS endpoint or a loopback HTTP model server",
            ));
        }
        return Ok((
            "compatible_chat_endpoint",
            curl_json(
                url,
                remote,
                token,
                Some(&json!({"model":model,"messages":messages,"stream":false,"max_tokens":384})),
            )?,
        ));
    }
    let installed = curl_json("http://127.0.0.1:11434/api/tags", false, None, None)?;
    if model.to_ascii_lowercase().contains("cloud")
        || !installed["models"].as_array().is_some_and(|models| {
            models.iter().any(|entry| {
                entry["name"].as_str() == Some(model)
                    && entry["size"].as_u64().unwrap_or(0) > 0
                    && entry.get("remote_host").is_none()
                    && entry.get("remote_model").is_none()
            })
        })
    {
        return Err(invalid("select an installed local Ollama model"));
    }
    Ok((
        "ollama_loopback",
        curl_json(
            "http://127.0.0.1:11434/api/chat",
            false,
            None,
            Some(
                &json!({"model":model,"messages":messages,"stream":false,"think":false,"options":{"num_predict":384}}),
            ),
        )?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_are_limited_to_the_offered_checks() {
        let allowed = ["hidden", "trash"];
        assert!(checked_plan(r#"{"checks":["hidden","trash"]}"#, &allowed).is_ok());
        for invalid in [
            r#"{"checks":[]}"#,
            r#"{"checks":["shell"]}"#,
            r#"{"checks":["hidden","hidden"]}"#,
            r#"{"checks":["hidden"],"path":"x"}"#,
        ] {
            assert!(checked_plan(invalid, &allowed).is_err());
        }
    }
    #[test]
    fn sends_aggregate_counts_without_paths_hashes_or_offsets() -> io::Result<()> {
        let tmp = tempfile::tempdir()?;
        let source = tmp.path().join("private-name.dd");
        std::fs::write(&source, include_bytes!("../desktop/assets/demo.jpg"))?;
        let report = crate::scan(&source)?;
        let data = aggregate(&report).to_string();
        assert!(!data.contains("private-name"));
        assert!(!data.contains(&report.source_sha256));
        assert!(!data.contains("offset"));
        assert_eq!(aggregate(&report)["validated"], 1);
        assert!(ai_triage(&report, "model:cloud", None).is_err());
        assert!(ai_triage(&report, "model", Some("http://example.invalid/")).is_err());
        Ok(())
    }
}
