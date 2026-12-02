use std::io::{self, Read};
use std::path::Path;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::source::{invalid, open_image, same_file_state};
use crate::{ArtifactKind, ArtifactReport};

/// Parse Telegram Desktop JSON exports. Attachment paths remain untrusted references.
pub(crate) fn inspect_telegram(path: &Path, limit: usize) -> io::Result<ArtifactReport> {
    const MAX_BYTES: u64 = 32 * 1024 * 1024;
    let mut input = open_image(path)?;
    let before = input.metadata()?;
    let mut bytes = Vec::new();
    (&mut input).take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES || !same_file_state(&before, &input.metadata()?) {
        return Err(invalid(
            "Telegram export exceeds 32 MiB or changed while reading",
        ));
    }
    let document: Value = serde_json::from_slice(&bytes)?;
    let chats: Vec<&Value> = if document["messages"].is_array() {
        vec![&document]
    } else {
        document
            .pointer("/chats/list")
            .and_then(Value::as_array)
            .ok_or_else(|| invalid("choose a Telegram Desktop JSON chat or account export"))?
            .iter()
            .collect()
    };
    let mut records = Vec::new();
    let mut has_more = false;
    'chats: for chat in chats {
        let messages = chat["messages"]
            .as_array()
            .ok_or_else(|| invalid("Telegram chat is missing its message array"))?;
        for message in messages {
            if !matches!(message["type"].as_str(), Some("message" | "service"))
                || !message["id"].is_i64()
            {
                return Err(invalid(
                    "Telegram export contains an unsupported message record",
                ));
            }
            if records.len() == limit {
                has_more = true;
                break 'chats;
            }
            let text = message_text(&message["text"])?;
            records.push(json!({
                "id": message["id"],
                "conversation_id": bounded(&chat["id"]),
                "conversation": bounded(&chat["name"]),
                "record_type": bounded(&message["type"]),
                "time_raw": bounded(&message["date"]),
                "unix_time_raw": bounded(&message["date_unixtime"]),
                "sender": bounded(&message["from"]),
                "sender_id": bounded(&message["from_id"]),
                "text": text,
                "attachment_reference": attachment(message),
                "self_destruct_period_seconds": message["self_destruct_period_seconds"].as_u64(),
                "reply_to_message_id": message["reply_to_message_id"].as_i64(),
            }));
        }
    }
    Ok(ArtifactReport {
        kind: ArtifactKind::TelegramExport,
        source_sha256: format!("{:x}", Sha256::digest(&bytes)),
        has_more,
        time_encoding: "telegram_export_local_date_and_unix_seconds_raw",
        records,
    })
}

fn bounded(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(text.chars().take(1024).collect()),
        Value::Number(_) => value.clone(),
        _ => Value::Null,
    }
}

fn message_text(value: &Value) -> io::Result<String> {
    if value.is_null() {
        return Ok(String::new());
    }
    if let Some(text) = value.as_str() {
        return Ok(text.chars().take(4096).collect());
    }
    let fragments = value
        .as_array()
        .ok_or_else(|| invalid("unsupported Telegram message text encoding"))?;
    let mut text = String::new();
    let mut remaining = 4096;
    for fragment in fragments {
        let part = fragment
            .as_str()
            .or_else(|| fragment["text"].as_str())
            .ok_or_else(|| invalid("unsupported Telegram text entity"))?;
        for character in part.chars().take(remaining) {
            text.push(character);
            remaining -= 1;
        }
        if remaining == 0 {
            break;
        }
    }
    Ok(text)
}

fn attachment(message: &Value) -> Option<String> {
    ["file", "photo"]
        .into_iter()
        .find_map(|field| message[field].as_str())
        .filter(|reference| {
            reference.len() <= 4096
                && !reference.contains(['\\', ':'])
                && !reference.chars().any(char::is_control)
                && reference
                    .split('/')
                    .all(|part| !matches!(part, "" | "." | ".."))
        })
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_multi_chat_rich_text_without_following_attachment_paths() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("result.json");
        let source = br#"{"chats":{"list":[
          {"id":1,"name":"Group","messages":[
            {"id":4,"type":"message","date":"2026-12-01T12:00:00","date_unixtime":"1796126400","from":"Example",
             "text":["hello ",{"type":"bold","text":"world"}],"file":"../private.txt"}]},
          {"id":2,"name":"Other","messages":[{"id":4,"type":"message","text":"reply","photo":"photos/a.jpg","self_destruct_period_seconds":15}]}
        ]}}"#;
        std::fs::write(&path, source)?;
        let report = inspect_telegram(&path, 100)?;
        assert_eq!(report.records.len(), 2);
        assert_eq!(report.records[1]["self_destruct_period_seconds"], 15);
        assert_eq!(report.records[0]["text"], "hello world");
        assert_eq!(report.records[0]["attachment_reference"], Value::Null);
        assert_eq!(report.records[1]["attachment_reference"], "photos/a.jpg");
        assert_ne!(
            report.records[0]["conversation_id"],
            report.records[1]["conversation_id"]
        );
        assert!(inspect_telegram(&path, 1)?.has_more);
        assert_eq!(std::fs::read(&path)?, source);
        Ok(())
    }
}
