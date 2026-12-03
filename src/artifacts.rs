use std::io::{self, Read, Write};
use std::path::Path;

use rusqlite::{Connection, OpenFlags, limits::Limit};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::source::{invalid, open_image, same_file_state};

const MAX_DATABASE: u64 = 512 * 1024 * 1024;
const MAX_CHAT: u64 = 8 * 1024 * 1024;
const MAX_ROWS: usize = 1_000;

#[derive(Clone, Copy, Debug, serde::Deserialize, Serialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    AndroidSms,
    AndroidCalls,
    IosSms,
    IosCalls,
    AndroidContactNames,
    IosContactNames,
    SqliteSchema,
    ChromiumHistory,
    FirefoxHistory,
    IosBackupManifest,
    AndroidTrashedMedia,
    WhatsappExport,
    WhatsappDatabase,
    TelegramExport,
    MessengerExport,
    SnapchatExport,
    ChatTranscript,
    CompanionInspection,
    AndroidRecoverySummary,
    PirogueMetadata,
    PirogueHar,
    PiroguePcapng,
    AfLogicalCsv,
    OpenMfTsv,
    AndroidqfPackages,
    RecoverkitOutputs,
    OmniforensixCase,
    AutopsyFiles,
}

#[derive(Debug, Serialize)]
pub struct ArtifactReport {
    pub kind: ArtifactKind,
    pub source_sha256: String,
    pub has_more: bool,
    pub time_encoding: &'static str,
    pub records: Vec<Value>,
}

fn query_for(kind: ArtifactKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        ArtifactKind::AndroidSms => (
            "sms",
            "SELECT _id AS id, date AS time, address AS party, type AS direction, substr(body,1,4096) AS text FROM main.sms ORDER BY _id LIMIT ?1",
            "unix_milliseconds",
        ),
        ArtifactKind::AndroidCalls => (
            "calls",
            "SELECT _id AS id, date AS time, number AS party, type AS direction, duration AS duration_seconds FROM main.calls ORDER BY _id LIMIT ?1",
            "unix_milliseconds",
        ),
        ArtifactKind::IosSms => (
            "message",
            "SELECT ROWID AS id, date AS time, handle_id AS party_id, is_from_me AS outgoing, substr(text,1,4096) AS text FROM main.message ORDER BY ROWID LIMIT ?1",
            "apple_epoch_raw_value",
        ),
        ArtifactKind::IosCalls => (
            "ZCALLRECORD",
            "SELECT Z_PK AS id, ZDATE AS time, ZADDRESS AS party, ZORIGINATED AS outgoing, ZDURATION AS duration_seconds FROM main.ZCALLRECORD ORDER BY Z_PK LIMIT ?1",
            "apple_epoch_seconds",
        ),
        ArtifactKind::AndroidContactNames => (
            "raw_contacts",
            "SELECT _id AS id, contact_id, substr(display_name,1,1024) AS name FROM main.raw_contacts ORDER BY _id LIMIT ?1",
            "none",
        ),
        ArtifactKind::IosContactNames => (
            "ABPerson",
            "SELECT ROWID AS id, substr(First,1,1024) AS first_name, substr(Last,1,1024) AS last_name, substr(Organization,1,1024) AS organization FROM main.ABPerson ORDER BY ROWID LIMIT ?1",
            "none",
        ),
        ArtifactKind::ChromiumHistory => (
            "urls",
            "SELECT id, substr(url,1,4096) AS url, substr(title,1,1024) AS title, visit_count, last_visit_time FROM main.urls ORDER BY last_visit_time DESC, id LIMIT ?1",
            "microseconds_since_1601_utc",
        ),
        ArtifactKind::FirefoxHistory => (
            "moz_places",
            "SELECT id, substr(url,1,4096) AS url, substr(title,1,1024) AS title, visit_count, last_visit_date FROM main.moz_places ORDER BY last_visit_date DESC,id LIMIT ?1",
            "unix_microseconds",
        ),
        ArtifactKind::IosBackupManifest => (
            "Files",
            "SELECT fileID AS file_id, domain, substr(relativePath,1,4096) AS relative_path, flags FROM main.Files ORDER BY domain, relativePath,fileID LIMIT ?1",
            "none",
        ),
        ArtifactKind::AndroidTrashedMedia => (
            "files",
            "SELECT _id AS id, substr(_display_name,1,1024) AS display_name, substr(relative_path,1,4096) AS relative_path, mime_type, date_expires FROM main.files WHERE is_trashed=1 ORDER BY _id LIMIT ?1",
            "unix_seconds",
        ),
        ArtifactKind::AutopsyFiles => (
            "tsk_files",
            "SELECT obj_id, name, parent_path, size, meta_flags, mtime FROM main.tsk_files ORDER BY obj_id LIMIT ?1",
            "unix_seconds",
        ),
        ArtifactKind::SqliteSchema => (
            "",
            "SELECT name, type, ncol AS columns FROM pragma_table_list WHERE schema = 'main' AND name NOT LIKE 'sqlite_%' ORDER BY name LIMIT ?1",
            "none",
        ),
        ArtifactKind::WhatsappDatabase => (
            "message",
            "SELECT _id AS id, timestamp AS time, chat_row_id AS conversation_id, from_me AS outgoing, substr(text_data,1,4096) AS text FROM main.message ORDER BY _id LIMIT ?1",
            "unix_milliseconds",
        ),
        ArtifactKind::WhatsappExport
        | ArtifactKind::MessengerExport
        | ArtifactKind::SnapchatExport
        | ArtifactKind::ChatTranscript
        | ArtifactKind::TelegramExport
        | ArtifactKind::AfLogicalCsv
        | ArtifactKind::AndroidRecoverySummary
        | ArtifactKind::PirogueMetadata
        | ArtifactKind::PirogueHar
        | ArtifactKind::PiroguePcapng
        | ArtifactKind::OpenMfTsv
        | ArtifactKind::AndroidqfPackages
        | ArtifactKind::RecoverkitOutputs
        | ArtifactKind::OmniforensixCase
        | ArtifactKind::CompanionInspection => {
            unreachable!("text export uses a separate reader")
        }
    }
}

pub(crate) fn readonly_database_snapshot(
    path: &Path,
) -> io::Result<(tempfile::TempDir, Connection, String)> {
    for suffix in ["-wal", "-journal"] {
        let mut sidecar = path.as_os_str().to_owned();
        sidecar.push(suffix);
        match std::fs::symlink_metadata(sidecar) {
            Ok(_) => {
                return Err(invalid(
                    "SQLite sidecar present; provide a standalone database backup",
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    let mut input = open_image(path)?;
    let before = input.metadata()?;
    if !(100..=MAX_DATABASE).contains(&before.len()) {
        return Err(invalid(
            "SQLite database is outside the supported size range",
        ));
    }
    // SQLite only opens the private working copy. Original evidence and its directory
    // remain read-only throughout SQLite recovery or schema inspection.
    let private = tempfile::tempdir()?;
    let copy_path = private.path().join("artifact.sqlite");
    let mut copy = std::fs::File::create_new(&copy_path)?;
    let mut digest = Sha256::new();
    let mut remaining = before.len();
    let mut bytes = [0_u8; 64 * 1024];
    while remaining != 0 {
        let count = remaining.min(bytes.len() as u64) as usize;
        input.read_exact(&mut bytes[..count])?;
        digest.update(&bytes[..count]);
        copy.write_all(&bytes[..count])?;
        remaining -= count as u64;
    }
    drop(copy);
    if !same_file_state(&before, &input.metadata()?) {
        return Err(invalid("database changed while it was being copied"));
    }
    let db = Connection::open_with_flags(
        copy_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| invalid("could not open the supported SQLite export"))?;
    db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")
        .map_err(|_| invalid("could not initialize read-only SQLite inspection"))?;
    db.set_limit(Limit::SQLITE_LIMIT_LENGTH, 1_048_576)
        .map_err(|_| invalid("could not limit SQLite values"))?;
    Ok((private, db, format!("{:x}", digest.finalize())))
}

fn sqlite_records(path: &Path, kind: ArtifactKind, limit: usize) -> io::Result<ArtifactReport> {
    let (_snapshot, db, source_sha256) = readonly_database_snapshot(path)?;
    let (mut table, mut sql, time_encoding) = query_for(kind);
    if matches!(kind, ArtifactKind::WhatsappDatabase) {
        let legacy: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_list WHERE schema='main' AND type='table' AND name='messages')",
            [], |row| row.get(0),
        ).map_err(|_| invalid("could not inspect WhatsApp database schema"))?;
        if legacy {
            table = "messages";
            sql = "SELECT _id AS id, timestamp AS time, key_remote_jid AS conversation_id, key_from_me AS outgoing, substr(data,1,4096) AS text FROM main.messages ORDER BY _id LIMIT ?1";
        }
    }
    // Enrich conversations only from ordinary tables that exist in this snapshot.
    let has_table = |name: &str| {
        db.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_list WHERE schema='main' AND type='table' AND name=?1)",[name],|row|row.get::<_,bool>(0)).unwrap_or(false)
    };
    let enriched = match kind {
        ArtifactKind::AndroidSms => Some(
            "SELECT _id AS id, date AS time, address AS party, thread_id AS conversation_id, type AS direction, substr(body,1,4096) AS text FROM main.sms ORDER BY date,_id LIMIT ?1",
        ),
        ArtifactKind::IosSms
            if has_table("chat_message_join") && has_table("chat") && has_table("handle") =>
        {
            Some(
                "SELECT m.ROWID AS id,m.date AS time,m.handle_id AS party_id,h.id AS party,m.is_from_me AS outgoing,c.ROWID AS conversation_id,coalesce(nullif(c.display_name,''),c.chat_identifier) AS conversation,substr(m.text,1,4096) AS text FROM main.message m LEFT JOIN main.handle h ON h.ROWID=m.handle_id LEFT JOIN main.chat_message_join j ON j.message_id=m.ROWID LEFT JOIN main.chat c ON c.ROWID=j.chat_id ORDER BY m.date,m.ROWID LIMIT ?1",
            )
        }
        ArtifactKind::WhatsappDatabase
            if table == "message" && has_table("chat") && has_table("jid") =>
        {
            Some(
                "SELECT m._id AS id,m.timestamp AS time,m.chat_row_id AS conversation_id,coalesce(nullif(c.subject,''),j.raw_string) AS conversation,j.raw_string AS conversation_address,s.raw_string AS sender,m.from_me AS outgoing,substr(m.text_data,1,4096) AS text FROM main.message m LEFT JOIN main.chat c ON c._id=m.chat_row_id LEFT JOIN main.jid j ON j._id=c.jid_row_id LEFT JOIN main.jid s ON s._id=m.sender_jid_row_id ORDER BY m.timestamp,m._id LIMIT ?1",
            )
        }
        _ => None,
    };
    if let Some(query) = enriched
        && has_table(table)
        && db.prepare(query).is_ok()
    {
        sql = query;
    }
    if !table.is_empty() {
        let ordinary: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_list WHERE schema='main' AND type='table' AND name=?1 COLLATE NOCASE)",
            [table], |row| row.get(0),
        ).map_err(|_| invalid("could not read SQLite table metadata"))?;
        if !ordinary {
            return Err(invalid(
                "the selected artifact table is missing or unsupported",
            ));
        }
    }
    let mut statement = db
        .prepare(sql)
        .map_err(|_| invalid("SQLite schema is incompatible with the selected artifact"))?;
    let names: Vec<String> = statement
        .column_names()
        .into_iter()
        .map(str::to_owned)
        .collect();
    let rows = statement
        .query_map([(limit + 1) as i64], |row| {
            use rusqlite::types::ValueRef;
            let mut record = serde_json::Map::new();
            for (index, name) in names.iter().enumerate() {
                let value = match row.get_ref(index)? {
                    ValueRef::Null | ValueRef::Blob(_) => Value::Null,
                    ValueRef::Integer(value) => Value::from(value),
                    ValueRef::Real(value) => Value::from(value),
                    ValueRef::Text(value) => {
                        Value::from(String::from_utf8_lossy(value).into_owned())
                    }
                };
                record.insert(name.clone(), value);
            }
            Ok(Value::Object(record))
        })
        .map_err(|_| invalid("could not query SQLite export"))?;
    let mut records = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| invalid("could not decode SQLite records"))?;
    let has_more = records.len() > limit;
    records.truncate(limit);
    Ok(ArtifactReport {
        kind,
        source_sha256,
        has_more,
        time_encoding,
        records,
    })
}

fn whatsapp_line(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start_matches(['\u{feff}', '\u{200e}', '\u{200f}']);
    let (timestamp, body) = if let Some(line) = line.strip_prefix('[') {
        line.split_once("] ")?
    } else {
        line.split_once(" - ")?
    };
    let digits = timestamp.bytes().filter(u8::is_ascii_digit).count();
    (digits >= 6
        && timestamp.contains(':')
        && timestamp.contains(['/', '.', '-'])
        && timestamp.len() <= 80)
        .then_some((timestamp, body))
}

fn whatsapp_records(path: &Path, limit: usize) -> io::Result<ArtifactReport> {
    let mut input = open_image(path)?;
    let state = input.metadata()?;
    let mut bytes = Vec::new();
    (&mut input).take(MAX_CHAT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_CHAT || !same_file_state(&state, &input.metadata()?) {
        return Err(invalid(
            "WhatsApp export exceeded its size limit or changed while reading",
        ));
    }
    let text =
        std::str::from_utf8(&bytes).map_err(|_| invalid("WhatsApp text export must be UTF-8"))?;
    let mut records = Vec::new();
    let mut has_more = false;
    for line in text.lines() {
        if let Some((time, body)) = whatsapp_line(line) {
            if records.len() == limit {
                has_more = true;
                break;
            }
            let (sender, message) = body
                .split_once(": ")
                .map_or((None, body), |(sender, message)| (Some(sender), message));
            records.push(serde_json::json!({
                "time_raw": time,
                "sender": sender.map(|name| name.chars().take(1024).collect::<String>()),
                "text": message.chars().take(4096).collect::<String>(),
            }));
        } else if let Some(record) = records.last_mut() {
            let message = record["text"].as_str().unwrap_or_default();
            if message.len() < 4096 {
                record["text"] = Value::from(format!(
                    "{message}\n{}",
                    line.chars().take(4096 - message.len()).collect::<String>()
                ));
            }
        }
    }
    if records.is_empty() {
        return Err(invalid("no supported WhatsApp text-export records found"));
    }
    Ok(ArtifactReport {
        kind: ArtifactKind::WhatsappExport,
        source_sha256: format!("{:x}", Sha256::digest(&bytes)),
        has_more,
        time_encoding: "export_locale_raw_text",
        records,
    })
}

/// Read supported records from a user-supplied exported SQLite database or WhatsApp text file.
pub fn inspect_artifact(
    path: &Path,
    kind: ArtifactKind,
    limit: usize,
) -> io::Result<ArtifactReport> {
    if !(1..=MAX_ROWS).contains(&limit) {
        return Err(invalid("choose between 1 and 1,000 records"));
    }
    read_profile(path, kind, limit)
}

pub fn inspect_conversation_history(path: &Path, kind: ArtifactKind) -> io::Result<ArtifactReport> {
    if !matches!(
        kind,
        ArtifactKind::AndroidSms
            | ArtifactKind::IosSms
            | ArtifactKind::WhatsappDatabase
            | ArtifactKind::WhatsappExport
            | ArtifactKind::TelegramExport
            | ArtifactKind::MessengerExport
            | ArtifactKind::SnapchatExport
            | ArtifactKind::ChatTranscript
    ) {
        return Err(invalid("Choose a supported conversation profile."));
    }
    read_profile(path, kind, 20_000)
}

fn read_profile(path: &Path, kind: ArtifactKind, limit: usize) -> io::Result<ArtifactReport> {
    match kind {
        ArtifactKind::MessengerExport
        | ArtifactKind::SnapchatExport
        | ArtifactKind::ChatTranscript => crate::chat_exports::inspect(path, kind, limit),
        ArtifactKind::WhatsappExport => whatsapp_records(path, limit),
        ArtifactKind::AfLogicalCsv
        | ArtifactKind::AndroidRecoverySummary
        | ArtifactKind::PirogueMetadata
        | ArtifactKind::PirogueHar
        | ArtifactKind::PiroguePcapng
        | ArtifactKind::OpenMfTsv
        | ArtifactKind::AndroidqfPackages
        | ArtifactKind::RecoverkitOutputs
        | ArtifactKind::OmniforensixCase => crate::upstream_reports::inspect(path, kind, limit),
        ArtifactKind::CompanionInspection => companion_records(path, limit),
        ArtifactKind::TelegramExport => crate::telegram::inspect_telegram(path, limit),
        _ => sqlite_records(path, kind, limit),
    }
}

fn companion_records(path: &Path, limit: usize) -> io::Result<ArtifactReport> {
    let mut input = open_image(path)?;
    let state = input.metadata()?;
    let mut bytes = vec![];
    (&mut input).take(MAX_CHAT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_CHAT || !same_file_state(&state, &input.metadata()?) {
        return Err(invalid(
            "inspection report exceeded its size limit or changed while reading",
        ));
    }
    let doc: Value = serde_json::from_slice(&bytes)?;
    if doc["engine"] != "OmniRecovery Android"
        || !matches!(doc["schema_version"].as_u64(), Some(1 | 2))
    {
        return Err(invalid(
            "choose a supported OmniRecovery Android inspection report",
        ));
    }
    let rows = doc["records"]
        .as_array()
        .filter(|r| r.len() <= 128)
        .ok_or_else(|| invalid("invalid inspection records"))?;
    if rows
        .iter()
        .any(|r| !r["name"].is_string() || !r["observed_bytes"].is_u64() || !r["state"].is_string())
    {
        return Err(invalid("invalid file inspection record"));
    }
    let records = rows.iter().take(limit).map(|r| serde_json::json!({
        "name":r["name"],"kind":r["kind"],"state":r["state"],"observed_bytes":r["observed_bytes"],
        "reported_sha256":r["sha256"],"exact_duplicate":r["exact_duplicate"],"keyword_utf8":doc["keyword_utf8"],
        "keyword_matches":r["keyword_matches"],"byte_offsets":r["byte_offsets"]
    })).collect();
    Ok(ArtifactReport {
        kind: ArtifactKind::CompanionInspection,
        source_sha256: hex::encode(Sha256::digest(&bytes)),
        has_more: rows.len() > limit,
        time_encoding: "none",
        records,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_android_inspection_formats() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("inspection.json");
        for version in [1, 2] {
            let mut doc = serde_json::json!({"engine":"OmniRecovery Android","schema_version":version,"records":[{"name":"sample", "observed_bytes":8,"state":"read"}]});
            if version == 2 {
                doc["records"][0]["byte_offsets"] = serde_json::json!([0, 3]);
            }
            std::fs::write(&path, serde_json::to_vec(&doc)?)?;
            let report = inspect_artifact(&path, ArtifactKind::CompanionInspection, 10)?;
            assert_eq!(report.records.len(), 1);
            assert_eq!(
                report.records[0]["byte_offsets"],
                doc["records"][0]["byte_offsets"]
            );
        }
        Ok(())
    }

    #[test]
    fn sqlite_extracts_bounded_records_and_rejects_views() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("sms.sqlite");
        let database = Connection::open(&path).unwrap();
        database.execute_batch("CREATE TABLE sms(_id INTEGER, date INTEGER, address TEXT, type INTEGER, body TEXT);
            INSERT INTO sms VALUES(1,0,'example',1,'hello'),(2,1,'example',2,'reply');").unwrap();
        drop(database);
        let report = inspect_artifact(&path, ArtifactKind::AndroidSms, 1)?;
        assert!(report.has_more);
        assert_eq!(report.records[0]["text"], "hello");
        Connection::open(&path)
            .unwrap()
            .execute_batch("DROP TABLE sms; CREATE VIEW sms AS SELECT 0;")
            .unwrap();
        assert!(inspect_artifact(&path, ArtifactKind::AndroidSms, 1).is_err());
        Ok(())
    }

    #[test]
    fn examines_computer_and_mobile_sources() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("fixtures.sqlite");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE urls(id,url,title,visit_count,last_visit_time); INSERT INTO urls VALUES(1,'example','Title',2,17);
            CREATE TABLE moz_places(id,url,title,visit_count,last_visit_date); INSERT INTO moz_places VALUES(2,'example','Title',3,18);
            CREATE TABLE files(_id,_display_name,relative_path,mime_type,date_expires,is_trashed);
            INSERT INTO files VALUES(1,'keep','DCIM/','image/png',NULL,0),(2,'trash','Pictures/','image/png',100,1);").unwrap();
        drop(db);
        for (kind, column, expected) in [
            (ArtifactKind::ChromiumHistory, "last_visit_time", 17),
            (ArtifactKind::FirefoxHistory, "last_visit_date", 18),
            (ArtifactKind::AndroidTrashedMedia, "id", 2),
        ] {
            let result = inspect_artifact(&path, kind, 10)?;
            assert_eq!(result.records.len(), 1);
            assert_eq!(result.records[0][column], expected);
        }
        let manifest = temp.path().join("Manifest.db");
        Connection::open(&manifest).unwrap().execute_batch("CREATE TABLE Files(fileID,domain,relativePath,flags); INSERT INTO Files VALUES('test','HomeDomain','Library/SMS/sms.db',1);").unwrap();
        assert_eq!(
            inspect_artifact(&manifest, ArtifactKind::IosBackupManifest, 10)?.records[0]["relative_path"],
            "Library/SMS/sms.db"
        );
        Ok(())
    }

    #[test]
    fn whatsapp_reads_android_and_ios_text_formats() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("_chat.txt");
        std::fs::write(
            &path,
            "12/11/2026, 10:05 - Person: message\ncontinued\n[12/11/2026, 10:07:59] Other: reply\n",
        )?;
        let report = inspect_artifact(&path, ArtifactKind::WhatsappExport, 2)?;
        assert_eq!(report.records[0]["text"], "message\ncontinued");
        assert_eq!(report.records[1]["sender"], "Other");
        assert!(!report.has_more);
        Ok(())
    }

    #[test]
    fn whatsapp_database_reads_legacy_and_current_text_schemas() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        for (name, schema) in [
            (
                "legacy",
                "CREATE TABLE messages(_id INTEGER,timestamp INTEGER,key_remote_jid TEXT,key_from_me INTEGER,data TEXT); INSERT INTO messages VALUES(1,1000,'example',0,'hello');",
            ),
            (
                "current",
                "CREATE TABLE message(_id INTEGER,timestamp INTEGER,chat_row_id INTEGER,from_me INTEGER,text_data TEXT); INSERT INTO message VALUES(1,1000,5,0,'hello');",
            ),
        ] {
            let path = directory.path().join(name);
            Connection::open(&path)
                .unwrap()
                .execute_batch(schema)
                .unwrap();
            let before = crate::verify_file(&path)?;
            let report = inspect_artifact(&path, ArtifactKind::WhatsappDatabase, 10)?;
            assert_eq!(report.records[0]["text"], "hello");
            assert_eq!(report.time_encoding, "unix_milliseconds");
            assert_eq!(crate::verify_file(&path)?.sha256, before.sha256);
        }
        Ok(())
    }
}
