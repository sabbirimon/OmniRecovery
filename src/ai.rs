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

#[derive(Debug, Serialize)]
pub struct LocalModel {
    pub name: String,
    pub bytes: u64,
}

pub fn local_models(tags: &Value) -> Vec<LocalModel> {
    let mut models: Vec<_> = tags["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let name = entry["name"].as_str()?;
            let bytes = entry["size"].as_u64()?;
            let valid = !name.is_empty()
                && name.len() <= 160
                && !name.chars().any(char::is_control)
                && !name.to_ascii_lowercase().contains("cloud")
                && bytes > 0
                && entry.get("remote_host").is_none()
                && entry.get("remote_model").is_none();
            valid.then(|| LocalModel {
                name: name.to_owned(),
                bytes,
            })
        })
        .collect();
    models.sort_by(|a, b| (a.bytes, &a.name).cmp(&(b.bytes, &b.name)));
    models
}

pub fn installed_local_models() -> io::Result<Vec<LocalModel>> {
    let tags = curl_json("http://127.0.0.1:11434/api/tags", false, None, None)
        .map_err(|_| invalid("Start Ollama on this computer and refresh the installed models."))?;
    Ok(local_models(&tags))
}

/// Only scalar counters reach the local reviewer. Evidence paths, names and raw findings
/// cannot be serialized through this interface.
#[derive(Serialize, Default)]
pub struct InvestigationCounts {
    pub disk_image: bool,
    pub checks_with_matches: usize,
    pub incomplete_checks: usize,
    pub unavailable_checks: usize,
    pub verified_copies: u64,
}

fn review_options(facts: &InvestigationCounts) -> Vec<&'static str> {
    let mut options = Vec::new();
    if facts.verified_copies > 0 {
        options.push("verify_copies");
    }
    if facts.incomplete_checks > 0 || facts.unavailable_checks > 0 {
        options.push("inspect_coverage");
    }
    if facts.checks_with_matches > 0 {
        options.push("review_matches");
    }
    if !facts.disk_image {
        options.push("look_for_image_or_backup");
    }
    options.push("compare_independent_capture");
    options
}

pub fn local_investigation_review(
    model: &str,
    facts: &InvestigationCounts,
) -> io::Result<Vec<String>> {
    let options = review_options(facts);
    let messages = [
        json!({"role":"system","content":"Prioritize up to two available follow-up checks for an examiner based on the measured counts. Return a JSON object with a checks array. You have no tools."}),
        json!({"role":"user","content":json!({"counts":facts,"available_checks":options}).to_string()}),
    ];
    let schema = check_schema(&options, 2.min(options.len()));
    let (_, reply) = model_message(model, None, None, &messages, Some(&schema))?;
    let content = reply
        .pointer("/message/content")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("local model did not return review priorities"))?;
    let result = checked_plan(content, &options)?;
    if result.len() > 2 {
        return Err(invalid("review exceeded its two-check limit"));
    }
    Ok(result)
}

fn check_schema(allowed: &[&str], limit: usize) -> Value {
    json!({"type":"object","additionalProperties":false,"required":["checks"],"properties":{
        "checks":{"type":"array","minItems":1,"maxItems":limit,"items":{"type":"string","enum":allowed}}
    }})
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
        None,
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
    ordered_tools(model, endpoint, token, &messages, allowed)
}

/// Delegate only the workers approved for this run. Counts are the entire case context.
pub fn local_worker_plan(
    model: &str,
    facts: &InvestigationCounts,
    workers: &[&str],
) -> io::Result<Vec<String>> {
    if workers.is_empty()
        || workers
            .iter()
            .any(|id| !matches!(*id, "verify_outputs" | "lookup_reference"))
    {
        return Err(invalid("No supported follow-up workers were approved."));
    }
    let messages = [
        json!({"role":"system","content":"Coordinate the approved recovery workers. Order the supplied checks after examining the measured counts. The verifier rereads recovered bytes. The reference worker retrieves a public manual. Return JSON with a checks array."}),
        json!({"role":"user","content":json!({"counts":facts,"available_checks":workers}).to_string()}),
    ];
    ordered_tools(model, None, None, &messages, workers)
}

fn ordered_tools(
    model: &str,
    endpoint: Option<&str>,
    token: Option<&str>,
    messages: &[Value],
    allowed: &[&str],
) -> io::Result<Vec<String>> {
    let schema = check_schema(allowed, allowed.len());
    let (_, response) = model_message(model, endpoint, token, messages, Some(&schema))?;
    let message = response
        .pointer(if endpoint.is_some() {
            "/choices/0/message/content"
        } else {
            "/message/content"
        })
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("model did not return a plan"))?;
    let mut ordered = checked_plan(message, allowed)?;
    for check in allowed {
        if !ordered.iter().any(|item| item == check) {
            ordered.push((*check).to_string());
        }
    }
    Ok(ordered)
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

pub(crate) fn model_message(
    model: &str,
    endpoint: Option<&str>,
    token: Option<&str>,
    messages: &[Value],
    schema: Option<&Value>,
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
    if !installed_local_models()?
        .iter()
        .any(|entry| entry.name == model)
    {
        return Err(invalid("select an installed local Ollama model"));
    }
    // Some Ollama releases list a cloud alias without remote_host in /api/tags.
    let details = curl_json(
        "http://127.0.0.1:11434/api/show",
        false,
        None,
        Some(&json!({"model":model})),
    )?;
    if details.get("remote_model").is_some() || details.get("remote_host").is_some() {
        return Err(invalid("choose a local model rather than a cloud alias"));
    }
    if messages.iter().any(|m| m.get("images").is_some())
        && !details["capabilities"]
            .as_array()
            .is_some_and(|caps| caps.iter().any(|c| c.as_str() == Some("vision")))
    {
        return Err(invalid(
            "Select an installed vision model for an attached picture.",
        ));
    }
    let mut body = json!({"model":model,"messages":messages,"stream":false,"think":false,"options":{"temperature":0,"num_predict":384}});
    if let Some(format) = schema {
        // The composer returns one short note and at most one action.
        if format.pointer("/properties/reply").is_some() {
            body["options"]["num_predict"] = json!(160);
        }
        body["format"] = format.clone();
    }
    Ok((
        "ollama_loopback",
        curl_json("http://127.0.0.1:11434/api/chat", false, None, Some(&body))?,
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
    fn local_picker_excludes_remote_entries_and_orders_by_download_size() {
        let tags = json!({"models":[{"name":"large","size":999},{"name":"small","size":150},
            {"name":"alias","size":5,"remote_host":"https://example.invalid"},{"name":"heavy-cloud","size":654},
            {"name":"empty","size":0},{"name":"redirect","size":22,"remote_model":"remote:latest"}]});
        let list = local_models(&tags);
        assert_eq!(
            list.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
            ["small", "large"]
        );
    }

    #[test]
    fn review_options_follow_measured_counts() {
        let mut facts = InvestigationCounts {
            disk_image: true,
            ..Default::default()
        };
        assert_eq!(review_options(&facts), ["compare_independent_capture"]);
        facts.disk_image = false;
        facts.unavailable_checks = 1;
        facts.verified_copies = 1;
        facts.checks_with_matches = 2;
        assert_eq!(
            review_options(&facts),
            [
                "verify_copies",
                "inspect_coverage",
                "review_matches",
                "look_for_image_or_backup",
                "compare_independent_capture"
            ]
        );
        assert_eq!(
            check_schema(&["a"], 1)["properties"]["checks"]["items"]["enum"],
            json!(["a"])
        );
    }

    #[test]
    #[ignore = "requires local Ollama with qwen2.5:0.5b installed"]
    fn small_local_model_orders_image_checks_and_reviews_facts() -> io::Result<()> {
        let model = "qwen2.5:0.5b";
        let checks = ["validated_media", "fat32_deleted_at_offset_zero"];
        let plan = investigation_plan(model, None, None, &checks)?;
        assert_eq!(plan.len(), checks.len());
        assert!(checks.iter().all(|s| plan.iter().any(|item| item == s)));
        let facts = InvestigationCounts {
            disk_image: true,
            verified_copies: 1,
            checks_with_matches: 1,
            ..Default::default()
        };
        let next = local_investigation_review(model, &facts)?;
        assert!(
            !next.is_empty()
                && next.len() <= 2
                && next
                    .iter()
                    .all(|s| review_options(&facts).contains(&s.as_str()))
        );
        Ok(())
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
