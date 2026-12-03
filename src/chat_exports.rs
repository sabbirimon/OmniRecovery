use crate::source::{invalid, open_image, same_file_state};
use crate::{ArtifactKind, ArtifactReport};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{self, Read};
use std::path::Path;

const MAX_BYTES: u64 = 32 * 1024 * 1024;

fn field(row: &Value, keys: &[&str]) -> Value {
    for key in keys {
        match &row[key] {
            Value::String(s) => return json!(s.chars().take(4096).collect::<String>()),
            n @ Value::Number(_) => return n.clone(),
            _ => {}
        }
    }
    Value::Null
}

pub(crate) fn inspect(path: &Path, kind: ArtifactKind, limit: usize) -> io::Result<ArtifactReport> {
    let mut file = open_image(path)?;
    let before = file.metadata()?;
    let mut bytes = Vec::new();
    (&mut file).take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES || !same_file_state(&before, &file.metadata()?) {
        return Err(invalid(
            "Chat export exceeds 32 MiB or changed during reading.",
        ));
    }
    let mut records = Vec::new();
    let mut more = false;
    let mut add = |record: Value| {
        if records.len() == limit {
            more = true;
            false
        } else {
            records.push(record);
            true
        }
    };
    match kind {
        ArtifactKind::ChatTranscript => {
            let text = std::str::from_utf8(&bytes)
                .map_err(|_| invalid("Choose an extracted UTF-8 text transcript."))?;
            if text
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
            {
                return Err(invalid("Choose a plain-text transcript."));
            }
            for (i, line) in text
                .lines()
                .enumerate()
                .filter(|(_, s)| !s.trim().is_empty())
            {
                if !add(
                    json!({"source_line":i+1,"transcript_text":line.chars().take(4096).collect::<String>()}),
                ) {
                    break;
                }
            }
        }
        ArtifactKind::MessengerExport => {
            let chat: Value = serde_json::from_slice(&bytes)?;
            let rows = chat["messages"]
                .as_array()
                .ok_or_else(|| invalid("Choose a Messenger conversation message JSON file."))?;
            for r in rows {
                if !r["sender_name"].is_string() || !r["timestamp_ms"].is_number() {
                    return Err(invalid("Unsupported Messenger message."));
                }
                let attachment_count = ["photos", "videos", "audio_files", "files", "gifs"]
                    .iter()
                    .filter_map(|key| r[*key].as_array())
                    .map(Vec::len)
                    .sum::<usize>();
                if !add(
                    json!({"conversation":field(&chat,&["title"]),"sender":field(r,&["sender_name"]),"timestamp_ms":r["timestamp_ms"],"text":field(r,&["content"]),"attachment_count":attachment_count}),
                ) {
                    break;
                }
            }
        }
        ArtifactKind::SnapchatExport => {
            let chat: Value = serde_json::from_slice(&bytes)?;
            let groups = chat
                .as_object()
                .ok_or_else(|| invalid("Choose the Snapchat chat_history JSON from My Data."))?;
            let mut recognized = false;
            'groups: for (group, value) in groups {
                let Some(rows) = value.as_array() else {
                    continue;
                };
                recognized |= group.contains("Saved Chat History");
                for r in rows {
                    if !(r["From"].is_string() || r["To"].is_string())
                        || !(r["Created"].is_string() || r["Created(microseconds)"].is_number())
                    {
                        continue;
                    }
                    recognized = true;
                    if !add(
                        json!({"group":group.chars().take(1024).collect::<String>(),"from":field(r,&["From"]),"to":field(r,&["To"]),"created":field(r,&["Created","Created(microseconds)"]),"media_type":field(r,&["Media Type"]),"text":field(r,&["Content"])}),
                    ) {
                        break 'groups;
                    }
                }
            }
            if !recognized {
                return Err(invalid(
                    "No recognized Snapchat chat-history section in this export.",
                ));
            }
        }
        _ => return Err(invalid("Unsupported chat export.")),
    }
    Ok(ArtifactReport {
        kind,
        source_sha256: format!("{:x}", Sha256::digest(bytes)),
        has_more: more,
        time_encoding: match kind {
            ArtifactKind::MessengerExport => "unix_milliseconds",
            ArtifactKind::SnapchatExport => "snapchat_export_raw",
            _ => "source_text",
        },
        records,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_chat_exports_with_source_hash_and_limits() {
        for (kind, input, column, expected) in [
            (
                ArtifactKind::MessengerExport,
                r#"{"messages":[{"sender_name":"Sam","timestamp_ms":100,"content":"hello"}]}"#,
                "text",
                "hello",
            ),
            (
                ArtifactKind::SnapchatExport,
                r#"{"Received Saved Chat History":[{"From":"Sam","Created":"2026-12-01","Content":"hello"}]}"#,
                "text",
                "hello",
            ),
            (
                ArtifactKind::ChatTranscript,
                "hello\nnext",
                "transcript_text",
                "hello",
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("export");
            std::fs::write(&path, input).unwrap();
            let report = inspect(&path, kind, 1).unwrap();
            assert_eq!(report.records[0][column], expected);
            assert_eq!(report.source_sha256, format!("{:x}", Sha256::digest(input)));
            assert_eq!(
                report.has_more,
                matches!(kind, ArtifactKind::ChatTranscript)
            );
        }
    }
}
