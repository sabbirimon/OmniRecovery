//! Read documented interchange formats from previously collected evidence.
use crate::artifacts::{ArtifactKind, ArtifactReport};
use crate::source::{invalid, open_image, same_file_state};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::{self, Read};
use std::path::Path;

const MAX_REPORT_BYTES: u64 = 16 * 1024 * 1024;

fn table(data: &[u8], kind: ArtifactKind, limit: usize) -> io::Result<(Vec<Value>, bool)> {
    let csv = matches!(kind, ArtifactKind::AfLogicalCsv);
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(if csv { b',' } else { b'\t' })
        .quoting(csv)
        .from_reader(data);
    let headers = reader.headers()?.clone();
    if headers.is_empty()
        || headers.len() > 256
        || headers.iter().any(|h| h.is_empty() || h.len() > 512)
        || headers.iter().collect::<BTreeSet<_>>().len() != headers.len()
    {
        return Err(invalid("choose an export with distinct, named columns"));
    }
    let mut records = vec![];
    for row in reader.records().take(limit + 1) {
        let row = row?;
        if records.len() == limit {
            return Ok((records, true));
        }
        let cells: Map<String, Value> = headers
            .iter()
            .zip(row.iter())
            .map(|(key, cell)| (key.to_owned(), Value::String(cell.to_owned())))
            .collect();
        records.push(Value::Object(cells));
    }
    Ok((records, false))
}

fn json_rows(doc: &Value, kind: ArtifactKind, limit: usize) -> io::Result<(Vec<Value>, bool)> {
    use ArtifactKind::*;
    if matches!(kind, AndroidRecoverySummary) {
        let fields = [
            "trash_candidate_count",
            "trash_captured_count",
            "trash_failed_count",
            "deleted_preview_candidate_count",
            "unique_recovered_preview_count",
        ];
        if doc["application"] != "Android Recovery"
            || !doc["case_id"].is_string()
            || !doc["status"].is_string()
            || fields.iter().any(|f| !doc[f].is_u64())
        {
            return Err(invalid("choose Android Recovery metadata/summary.json"));
        }
        let mut record = json!({"case_id":doc["case_id"],"status":doc["status"],
            "completed_at_utc":doc["completed_at_utc"].as_str()});
        for field in fields {
            record[field] = doc[field].clone();
        }
        return Ok((vec![record], false));
    }
    if matches!(kind, PirogueMetadata) {
        let valid_digest = doc["sha256"]
            .as_str()
            .is_some_and(|v| v.len() == 64 && v.bytes().all(|c| c.is_ascii_hexdigit()));
        if !(valid_digest
            && doc["size"].is_u64()
            && doc["filename"].is_string()
            && doc["extraction_date"].is_string())
        {
            return Err(invalid(
                "choose a PiRogue evidence collector metadata sidecar",
            ));
        }
        return Ok((
            vec![json!({"filename":doc["filename"], "size":doc["size"],
            "extraction_date":doc["extraction_date"], "reported_sha256":doc["sha256"],
            "media_type":doc["resolved_type"].as_str()})],
            false,
        ));
    }
    let list = match kind {
        PirogueHar if doc["log"]["version"] == "1.2" => &doc["log"]["entries"],
        AndroidqfPackages => doc,
        RecoverkitOutputs if doc["tool"] == "recoverkit" && doc["schema_version"] == 1 => {
            &doc["outputs"]
        }
        OmniforensixCase if doc["case_id"].is_string() && doc["examiner"].is_string() => {
            &doc["evidence_digests"]
        }
        _ => {
            return Err(invalid(
                "the report does not match the selected export profile",
            ));
        }
    }
    .as_array()
    .ok_or_else(|| invalid("missing report records"))?;
    let mut records = Vec::new();
    for row in list.iter().take(limit) {
        let item = match kind {
            PirogueHar
                if row["request"]["method"].is_string()
                    && row["response"]["status"].is_u64()
                    && row["startedDateTime"].is_string() =>
            {
                json!({"entry": records.len() + 1, "start": row["startedDateTime"],
                    "method": row["request"]["method"], "status": row["response"]["status"],
                    "response_bytes": row["response"]["bodySize"].as_i64(),
                    "elapsed_ms": row["time"].as_f64()})
            }
            AndroidqfPackages if row["name"].is_string() && row["uid"].is_i64() => json!({
                "name":row["name"],"uid":row["uid"],"user_id":row["user_id"],"installer":row["installer"],
                "system":row["system"],"disabled":row["disabled"],"installed":row["installed"],
                "reported_files":row["files"].as_array().map(Vec::len)
            }),
            RecoverkitOutputs
                if row["path"].is_string() && row["size"].is_u64() && row["sha256"].is_string() =>
            {
                json!({"run_id":doc["run_id"],"case_id":doc["case_id"],"path":row["path"],"size":row["size"],"reported_sha256":row["sha256"]})
            }
            OmniforensixCase
                if row["relative_path"].is_string()
                    && row["size_bytes"].is_u64()
                    && row["sha256"].is_string() =>
            {
                json!({"case_id":doc["case_id"],"relative_path":row["relative_path"],"size_bytes":row["size_bytes"],"reported_sha256":row["sha256"],"reported_sha512":row["sha512"]})
            }
            _ => return Err(invalid("unexpected record in the selected export")),
        };
        records.push(item);
    }
    Ok((records, list.len() > limit))
}

/// Stage only the selected offline capture so optional adjacent files are never included.
fn convert_pcapng(data: &[u8], limit: usize) -> io::Result<(Vec<Value>, bool)> {
    use crate::acquisition::{adapter_command, run_adapter};
    if !data.starts_with(&[0x0a, 0x0d, 0x0d, 0x0a]) {
        return Err(invalid("choose a PCAPNG capture with a section header"));
    }
    let scratch = tempfile::tempdir()?;
    let input = scratch.path().join("capture.pcapng");
    let output = scratch.path().join("capture.har");
    std::fs::write(&input, data)?;
    let mut tool = adapter_command("pcapng_to_har")?;
    let tshark = crate::acquisition::find_helper("tshark")?;
    let directory = tshark
        .parent()
        .ok_or_else(|| invalid("invalid TShark path"))?;
    let path = std::env::var_os("PATH").unwrap_or_default();
    let search = std::env::join_paths(
        std::iter::once(directory.to_owned()).chain(std::env::split_paths(&path)),
    )
    .map_err(|_| invalid("invalid helper search path"))?;
    run_adapter(
        tool.current_dir(scratch.path())
            .env("PATH", search)
            .args(["-c", "tshark -n"])
            .arg("-i")
            .arg(&input)
            .arg("-o")
            .arg(&output),
        std::time::Duration::from_secs(120),
    )?;
    let har = inspect(&output, ArtifactKind::PirogueHar, limit)?;
    Ok((har.records, har.has_more))
}

pub(crate) fn inspect(path: &Path, kind: ArtifactKind, limit: usize) -> io::Result<ArtifactReport> {
    let mut file = open_image(path)?;
    let before = file.metadata()?;
    if before.len() > MAX_REPORT_BYTES {
        return Err(invalid("choose a report of 16 MiB or smaller"));
    }
    let mut data = vec![];
    (&mut file)
        .take(MAX_REPORT_BYTES + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > MAX_REPORT_BYTES || !same_file_state(&before, &file.metadata()?) {
        return Err(invalid("report changed during examination"));
    }
    let (records, has_more) = match kind {
        ArtifactKind::PiroguePcapng => convert_pcapng(&data, limit)?,
        ArtifactKind::AfLogicalCsv | ArtifactKind::OpenMfTsv => table(&data, kind, limit)?,
        _ => json_rows(&serde_json::from_slice(&data)?, kind, limit)?,
    };
    Ok(ArtifactReport {
        kind,
        source_sha256: hex::encode(Sha256::digest(data)),
        records,
        has_more,
        time_encoding: "as_reported_by_export",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delimited_reports_preserve_quoted_messages_and_tsv_literals() {
        let (rows, more) = table(
            b"_id,body\r\n1,\"hello,\n\"\"world\"\"\"\r\n2,next\r\n",
            ArtifactKind::AfLogicalCsv,
            1,
        )
        .unwrap();
        assert!(more);
        assert_eq!(rows[0]["body"], "hello,\n\"world\"");
        let (rows, _) = table(b"name\tvalue\na\t\"b\"\n", ArtifactKind::OpenMfTsv, 5).unwrap();
        assert_eq!(rows[0]["value"], "\"b\"");
        assert!(table(b"id\tid\n1\t2", ArtifactKind::OpenMfTsv, 1).is_err());
    }
    #[test]
    fn only_accepts_records_for_the_selected_upstream_profile() {
        let apps = json!([{"name":"org.example","uid":123,"files":[]}]);
        assert_eq!(
            json_rows(&apps, ArtifactKind::AndroidqfPackages, 1)
                .unwrap()
                .0[0]["uid"],
            123
        );
        let output = json!({"tool":"recoverkit","schema_version":1,"outputs":[{"path":"image","size":4,"sha256":"reported"}]});
        assert_eq!(
            json_rows(&output, ArtifactKind::RecoverkitOutputs, 1)
                .unwrap()
                .0[0]["path"],
            "image"
        );
        let case = json!({"case_id":"demo","examiner":"test","evidence_digests":[{"relative_path":"file","size_bytes":4,"sha256":"reported"}]});
        assert_eq!(
            json_rows(&case, ArtifactKind::OmniforensixCase, 1)
                .unwrap()
                .0[0]["case_id"],
            "demo"
        );
        assert!(json_rows(&case, ArtifactKind::RecoverkitOutputs, 1).is_err());
    }
}
