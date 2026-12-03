//! Compare committed MediaStore row identities in a previously acquired SQLite database/WAL pair.
use crate::acquisition::{finish, now_ms, stage};
use crate::source::{invalid, open_image, same_file_state};
use rusqlite::{Connection, OpenFlags, limits::Limit, types::ValueRef};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

const MIB: usize = 1024 * 1024;
const MAX_DB: usize = 128 * MIB;
const MAX_WAL: usize = 96 * MIB;
const SNAPSHOT_WORK: usize = 512 * MIB;
const MAX_COMMITS: usize = 64;
const MAX_IDS: usize = 50_000;
const MAX_ROWS: usize = 5_000;
const MAX_TEXT: usize = 4096;
const MAX_OUTPUT_TEXT: usize = 16 * MIB;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().expect("validated header"))
}

fn sqlite_page_size(db: &[u8]) -> io::Result<usize> {
    if db.len() < 100 || &db[..16] != b"SQLite format 3\0" {
        return Err(invalid("expected an ordinary unencrypted SQLite database"));
    }
    let size = match u16::from_be_bytes([db[16], db[17]]) {
        1 => 65536,
        s => usize::from(s),
    };
    if !(512..=65536).contains(&size)
        || !size.is_power_of_two()
        || !matches!(db[18], 1 | 2)
        || !matches!(db[19], 1 | 2)
        || db[21..24] != [64, 32, 32]
    {
        return Err(invalid("invalid SQLite database header or page size"));
    }
    Ok(size)
}

/// Read header declarations from the selected database snapshot without opening it for SQL.
pub fn database_header_summary(bytes: &[u8]) -> io::Result<String> {
    let size = sqlite_page_size(bytes)?;
    if !bytes.len().is_multiple_of(size) {
        return Err(invalid("Incomplete database page"));
    }
    Ok(format!(
        "SQLite database\nPage size: {size} bytes\nPages in this file: {}\nFirst freelist trunk page (header): {}\nFreelist pages (header): {}\nUser version: {}",
        bytes.len() / size,
        word(bytes, 32),
        word(bytes, 36),
        word(bytes, 60)
    ))
}

fn checksum(bytes: &[u8], little: bool, mut sum: [u32; 2]) -> [u32; 2] {
    for pair in bytes.chunks_exact(8) {
        let read = |s: &[u8]| {
            let v = s.try_into().expect("four bytes");
            if little {
                u32::from_le_bytes(v)
            } else {
                u32::from_be_bytes(v)
            }
        };
        sum[0] = sum[0].wrapping_add(read(&pair[..4])).wrapping_add(sum[1]);
        sum[1] = sum[1].wrapping_add(read(&pair[4..])).wrapping_add(sum[0]);
    }
    sum
}

struct Frame<'a> {
    number: usize,
    db_pages: usize,
    data: &'a [u8],
}
struct Wal<'a> {
    frames: Vec<Frame<'a>>,
    commits: Vec<usize>,
    matching_base: HashSet<usize>,
    tail: Option<&'static str>,
    page_size: usize,
}
fn parse_wal<'a>(
    bytes: &'a [u8],
    base: &[u8],
    mut progress: impl FnMut(u64, u64),
) -> io::Result<Wal<'a>> {
    let size = sqlite_page_size(base)?;
    if !base.len().is_multiple_of(size) || bytes.len() < 32 {
        return Err(invalid("incomplete database page or WAL header"));
    }
    let little = match word(bytes, 0) {
        0x377f0682 => true,
        0x377f0683 => false,
        _ => return Err(invalid("invalid SQLite WAL magic")),
    };
    if word(bytes, 4) != 3007000 || word(bytes, 8) as usize != size {
        return Err(invalid(
            "WAL version or page size is incompatible with the selected database",
        ));
    }
    let mut sum = checksum(&bytes[..24], little, [0, 0]);
    if sum != [word(bytes, 24), word(bytes, 28)] {
        return Err(invalid("invalid SQLite WAL header checksum"));
    }
    let mut wal = Wal {
        frames: Vec::new(),
        commits: Vec::new(),
        matching_base: HashSet::new(),
        tail: None,
        page_size: size,
    };
    let stride = size + 24;
    let mut at = 32;
    progress(at as u64, bytes.len() as u64);
    let mut last = Instant::now();
    while at < bytes.len() {
        let Some(f) = bytes.get(at..at + stride) else {
            wal.tail = Some("torn trailing frame");
            break;
        };
        if f[8..16] != bytes[16..24] {
            wal.tail = Some("frame salt differs from this WAL generation");
            break;
        }
        let n = word(f, 0) as usize;
        let pages = word(f, 4) as usize;
        if n == 0 {
            wal.tail = Some("zero page number in WAL frame");
            break;
        }
        sum = checksum(&f[..8], little, sum);
        sum = checksum(&f[24..], little, sum);
        if sum != [word(f, 16), word(f, 20)] {
            wal.tail = Some("invalid rolling frame checksum");
            break;
        }
        if n > MAX_DB / size || pages > MAX_DB / size {
            return Err(invalid("WAL snapshot exceeds the 128 MiB page limit"));
        }
        let data = &f[24..];
        if n == 1 {
            if sqlite_page_size(data)? != size
                || data[20..24] != base[20..24]
                || [56, 68].iter().any(|&i| {
                    word(data, i) != 0 && word(base, i) != 0 && word(data, i) != word(base, i)
                })
            {
                return Err(invalid(
                    "WAL database header conflicts with the main database",
                ));
            }
        }
        if base.get((n - 1) * size..n * size) == Some(data) {
            wal.matching_base.insert(n);
        }
        wal.frames.push(Frame {
            number: n,
            db_pages: pages,
            data,
        });
        if pages != 0 {
            wal.commits.push(wal.frames.len());
        }
        at += stride;
        if last.elapsed() >= Duration::from_millis(200) {
            progress(at as u64, bytes.len() as u64);
            last = Instant::now();
        }
    }
    progress(at as u64, bytes.len() as u64);
    let Some(&last_commit) = wal.commits.last() else {
        return Err(invalid("no complete checksummed commit in this WAL"));
    };
    if wal.tail.is_none() && last_commit < wal.frames.len() {
        wal.tail = Some("uncommitted trailing frames");
    }
    Ok(wal)
}

enum SnapshotState {
    Complete { self_contained: bool },
    CheckpointAmbiguous,
}
// SQLite checkpoints copy newer page versions back to the base. If a required base
// page matches a frame whose first appearance follows this view, its older value is unknown.
fn snapshot(wal: &Wal, base: &[u8], commit: usize, path: &Path) -> io::Result<SnapshotState> {
    let mut pages: Vec<_> = base
        .chunks_exact(wal.page_size)
        .map(|p| Some((p, false)))
        .collect();
    let mut allocation_steps = 0;
    for f in &wal.frames[..wal.commits[commit - 1]] {
        allocation_steps += f.number.max(f.db_pages).saturating_sub(pages.len());
        if allocation_steps > 16 * MAX_DB / wal.page_size + wal.frames.len() {
            return Err(invalid(
                "WAL page expansion exceeds the bounded replay workload",
            ));
        }
        if pages.len() < f.number {
            pages.resize(f.number, None);
        }
        pages[f.number - 1] = Some((f.data, true));
        if f.db_pages != 0 {
            pages.resize(f.db_pages, None);
        }
    }
    let mut self_contained = true;
    for (i, p) in pages.iter().enumerate() {
        match p {
            None => return Ok(SnapshotState::CheckpointAmbiguous),
            Some((_, false)) => {
                if wal.matching_base.contains(&(i + 1)) {
                    return Ok(SnapshotState::CheckpointAmbiguous);
                }
                self_contained = false;
            }
            _ => {}
        }
    }
    let mut out = io::BufWriter::new(File::create(path)?);
    for (i, page) in pages.into_iter().enumerate() {
        let (data, _) = page.expect("all snapshot pages present");
        if i == 0 {
            // This private derivative already contains the selected WAL pages.
            // Single-file rollback mode prevents SQLite from looking for a sidecar.
            out.write_all(&data[..18])?;
            out.write_all(&[1, 1])?;
            out.write_all(&data[20..])?;
        } else {
            out.write_all(data)?;
        }
    }
    out.flush()?;
    Ok(SnapshotState::Complete { self_contained })
}

fn sql<T>(v: rusqlite::Result<T>) -> io::Result<T> {
    v.map_err(|e| {
        use rusqlite::ErrorCode;
        let kind = match e.sqlite_error_code() {
            Some(ErrorCode::OutOfMemory) => io::ErrorKind::OutOfMemory,
            Some(ErrorCode::DiskFull) => io::ErrorKind::StorageFull,
            Some(ErrorCode::ReadOnly | ErrorCode::PermissionDenied) => {
                io::ErrorKind::PermissionDenied
            }
            Some(ErrorCode::SystemIoFailure | ErrorCode::CannotOpen) => io::ErrorKind::Other,
            _ => io::ErrorKind::InvalidData,
        };
        io::Error::new(kind, e)
    })
}
fn connect(path: &Path) -> io::Result<Connection> {
    let db = sql(Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ))?;
    sql(db.execute_batch(
        "PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; PRAGMA temp_store=MEMORY;",
    ))?;
    sql(db.set_limit(Limit::SQLITE_LIMIT_LENGTH, 4 * MIB as i32))?;
    let mut ticks = 0u32;
    let start = Instant::now();
    sql(db.progress_handler(
        10_000,
        Some(move || {
            ticks += 1;
            ticks >= 4_000 || start.elapsed() > Duration::from_secs(3)
        }),
    ))?;
    Ok(db)
}

struct Table {
    name: &'static str,
    columns: BTreeSet<String>,
    root_page: i64,
    definition_hash: [u8; 32],
}

impl Table {
    fn matches(&self, other: &Self) -> bool {
        self.name == other.name
            && self.root_page == other.root_page
            && self.definition_hash == other.definition_hash
    }
}
fn tables(db: &Connection) -> io::Result<Vec<Table>> {
    let mut found = Vec::new();
    for name in ["files", "images", "video", "audio_meta"] {
        let ordinary: bool = sql(db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_list WHERE schema='main' AND type='table' AND name=?1)",
            [name], |r|r.get(0),
        ))?;
        if !ordinary {
            continue;
        }
        let mut stmt =
            sql(db.prepare("SELECT name,type,pk FROM pragma_table_xinfo(?1) WHERE hidden=0"))?;
        let mut rows = sql(stmt.query([name]))?;
        let mut cols = BTreeSet::new();
        let mut identity = false;
        let mut pk_columns = 0;
        while let Some(r) = sql(rows.next())? {
            let col: String = sql(r.get(0))?;
            let pk = sql(r.get::<_, i64>(2))?;
            if pk > 0 {
                pk_columns += 1;
            }
            if col == "_id"
                && sql(r.get::<_, String>(1))?.eq_ignore_ascii_case("INTEGER")
                && pk == 1
            {
                identity = true;
            }
            cols.insert(col);
        }
        if identity
            && pk_columns == 1
            && ["_data", "_display_name", "relative_path"]
                .iter()
                .any(|&c| cols.contains(c))
        {
            let (root_page, definition): (i64, String) = sql(db.query_row(
                "SELECT rootpage,sql FROM main.sqlite_schema WHERE type='table' AND name=?1",
                [name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            ))?;
            found.push(Table {
                name,
                columns: cols,
                root_page,
                definition_hash: Sha256::digest(definition.as_bytes()).into(),
            });
        }
    }
    Ok(found)
}
type Key = (&'static str, i64);
#[derive(Serialize)]
struct MediaRow {
    table: &'static str,
    id: i64,
    name: Option<String>,
    path: Option<String>,
    relative_path: Option<String>,
    size: Option<i64>,
    mime_type: Option<String>,
    media_type: Option<i64>,
    last_seen_commit: usize,
    latest_commit: usize,
    provenance: &'static str,
    payload_recovered: bool,
}
fn str_field(row: &rusqlite::Row, index: usize) -> io::Result<Option<String>> {
    Ok(match sql(row.get_ref(index))? {
        ValueRef::Text(v) if v.len() <= MAX_TEXT => std::str::from_utf8(v).ok().map(str::to_owned),
        _ => None,
    })
}
fn number(row: &rusqlite::Row, index: usize) -> io::Result<Option<i64>> {
    Ok(match sql(row.get_ref(index))? {
        ValueRef::Integer(v) => Some(v),
        _ => None,
    })
}
fn media(row: &MediaRow) -> bool {
    row.table != "files"
        || matches!(row.media_type, Some(1..=3))
        || row.mime_type.as_deref().is_some_and(|m| {
            ["image/", "audio/", "video/"]
                .iter()
                .any(|s| m.starts_with(s))
        })
        || [row.name.as_deref(), row.path.as_deref()]
            .into_iter()
            .flatten()
            .any(|p| {
                p.rsplit_once('.').is_some_and(|(_, ext)| {
                    !crate::catalogue::media_group(&ext.to_ascii_lowercase()).is_empty()
                })
            })
}
fn integrity(db: &Connection) -> io::Result<()> {
    let ok: String = sql(db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0)))?;
    if ok != "ok" {
        return Err(invalid("SQLite structural integrity check failed"));
    }
    Ok(())
}
fn ids(db: &Connection, tables: &[Table]) -> io::Result<HashSet<Key>> {
    let mut out = HashSet::new();
    for table in tables {
        let mut stmt = sql(db.prepare(&format!("SELECT _id FROM main.\"{}\"", table.name)))?;
        let mut rows = sql(stmt.query([]))?;
        while let Some(row) = sql(rows.next())? {
            if out.len() >= MAX_IDS {
                return Err(invalid(
                    "latest MediaStore identity inventory exceeds the 50000-row limit",
                ));
            }
            if !out.insert((table.name, sql(row.get(0))?)) {
                return Err(invalid("non-unique MediaStore id"));
            }
        }
    }
    Ok(out)
}
struct History {
    missing: BTreeMap<Key, MediaRow>,
    text_bytes: usize,
    capped: bool,
}
fn historical(
    db: &Connection,
    source_tables: &[Table],
    latest_tables: &[Table],
    current: &HashSet<Key>,
    commit: usize,
    latest: usize,
    history: &mut History,
) -> io::Result<()> {
    let mut examined = 0;
    let mut buffered = Vec::new();
    let mut added_text = 0;
    for table in source_tables
        .iter()
        .filter(|old| latest_tables.iter().any(|t| t.matches(old)))
    {
        // Names come from these static lists, never from image-provided SQL text.
        let fields = [
            "_display_name",
            "_data",
            "relative_path",
            "_size",
            "mime_type",
            "media_type",
        ]
        .map(|f| if table.columns.contains(f) { f } else { "NULL" });
        let query = format!(
            "SELECT _id,{} FROM main.\"{}\"",
            fields.join(","),
            table.name
        );
        let mut stmt = sql(db.prepare(&query))?;
        let mut rows = sql(stmt.query([]))?;
        while let Some(row) = sql(rows.next())? {
            examined += 1;
            if examined > MAX_IDS {
                return Err(invalid("historical table exceeds the identity scan limit"));
            }
            let id = sql(row.get(0))?;
            let key = (table.name, id);
            if current.contains(&key) || history.missing.contains_key(&key) {
                continue;
            }
            let candidate = MediaRow {
                table: table.name,
                id,
                name: str_field(row, 1)?,
                path: str_field(row, 2)?,
                relative_path: str_field(row, 3)?,
                size: number(row, 4)?,
                mime_type: str_field(row, 5)?,
                media_type: number(row, 6)?,
                last_seen_commit: commit,
                latest_commit: latest,
                provenance: "missing_mediastore_row",
                payload_recovered: false,
            };
            if !media(&candidate) {
                continue;
            }
            let bytes = [
                &candidate.name,
                &candidate.path,
                &candidate.relative_path,
                &candidate.mime_type,
            ]
            .iter()
            .filter_map(|s| s.as_ref())
            .map(String::len)
            .sum::<usize>();
            if history.missing.len() + buffered.len() >= MAX_ROWS
                || history.text_bytes + added_text + bytes > MAX_OUTPUT_TEXT
            {
                history.capped = true;
                continue;
            }
            added_text += bytes;
            buffered.push((key, candidate));
        }
    }
    // Only retain rows from completely queried snapshots.
    history.text_bytes += added_text;
    history.missing.extend(buffered);
    Ok(())
}

fn read_bytes(
    file: &mut File,
    size: u64,
    limit: usize,
    mut update: impl FnMut(u64),
) -> io::Result<Vec<u8>> {
    if size == 0 || size > limit as u64 {
        return Err(invalid(
            "database or WAL exceeds its bounded input size, or is empty",
        ));
    }
    let mut bytes = vec![0; size as usize];
    let mut done = 0;
    for block in bytes.chunks_mut(MIB) {
        file.read_exact(block)?;
        done += block.len() as u64;
        update(done);
    }
    Ok(bytes)
}

/// Export metadata for media IDs present in older retained commits and absent
/// from the latest verified commit. The two inputs must be from the same acquisition.
pub fn recover_android_media_history(
    database: &Path,
    wal_path: &Path,
    dest: &Path,
    mut progress: impl FnMut(&str, u64, Option<u64>),
) -> io::Result<Value> {
    let started = now_ms();
    let mut db_source = open_image(database)?;
    let mut wal_source = open_image(wal_path)?;
    let db_before = db_source.metadata()?;
    let wal_before = wal_source.metadata()?;
    if db_before.len() > MAX_DB as u64 || wal_before.len() > MAX_WAL as u64 {
        return Err(invalid(
            "MediaStore inputs exceed the 128 MiB database or 96 MiB WAL limit",
        ));
    }
    let total_bytes = Some(db_before.len() + wal_before.len());
    progress("reading", 0, total_bytes);
    let base = read_bytes(&mut db_source, db_before.len(), MAX_DB, |n| {
        progress("reading", n, total_bytes)
    })?;
    let bytes = read_bytes(&mut wal_source, wal_before.len(), MAX_WAL, |n| {
        progress("reading", db_before.len() + n, total_bytes)
    })?;
    let db_hash = hex::encode(Sha256::digest(&base));
    let wal_hash = hex::encode(Sha256::digest(&bytes));
    let wal = parse_wal(&bytes, &base, |n, t| progress("validating_wal", n, Some(t)))?;
    let latest = wal.commits.len();
    let largest = wal
        .commits
        .iter()
        .map(|i| wal.frames[i - 1].db_pages * wal.page_size)
        .max()
        .unwrap_or(base.len());
    let snapshots = (SNAPSHOT_WORK / (largest.max(base.len()) + bytes.len()))
        .clamp(1, MAX_COMMITS)
        .min(latest);
    let mut warnings = Vec::new();
    let mut partial = false;
    if let Some(tail) = wal.tail {
        warnings.push(format!(
            "Stopped at the valid WAL prefix: {tail}. Comparison uses its last complete commit."
        ));
        partial = true;
    }
    if snapshots < latest {
        warnings.push(format!(
            "Examined the {snapshots} most recent candidate snapshots within the work limit."
        ));
        partial = true;
    }
    let working = tempfile::tempdir_in(dest)?;
    let path = working.path().join("view.sqlite");
    {
        let mut file = File::create_new(&path)?;
        file.write_all(&base[..18])?;
        file.write_all(&[1, 1])?;
        file.write_all(&base[20..])?;
    }
    let base_db = connect(&path)?;
    let base_tables = tables(&base_db)?;
    let user_schema:bool=sql(base_db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name NOT GLOB 'sqlite_*')",
        [],|r|r.get(0),
    ))?;
    drop(base_db);
    if base_tables.is_empty() && user_schema {
        return Err(invalid(
            "selected main database has no supported MediaStore files, images, video or audio table",
        ));
    }
    progress("snapshots", 0, Some(snapshots as u64));
    let SnapshotState::Complete { self_contained } = snapshot(&wal, &base, latest, &path)? else {
        return Err(invalid(
            "latest committed snapshot is missing pages or has ambiguous checkpoint provenance",
        ));
    };
    if base_tables.is_empty() && !self_contained {
        return Err(invalid(
            "no MediaStore schema in the base and the latest WAL commit does not supply every page",
        ));
    }
    let latest_db = connect(&path)?;
    integrity(&latest_db)?;
    let latest_tables = tables(&latest_db)?;
    if latest_tables.is_empty()
        || (!base_tables.is_empty()
            && !base_tables
                .iter()
                .any(|b| latest_tables.iter().any(|t| t.matches(b))))
    {
        return Err(invalid(
            "selected WAL and main database lack a compatible MediaStore table identity",
        ));
    }
    let current = ids(&latest_db, &latest_tables)?;
    drop(latest_db);
    let pairing = if self_contained {
        "latest_commit_fully_wal_backed"
    } else {
        "compatible_schema_and_page_geometry"
    };
    warnings.push("SQLite WAL salts link frames to a WAL generation. They do not link it uniquely to this main database. Both files must come from the same captured database.".to_owned());
    let mut history = History {
        missing: BTreeMap::new(),
        text_bytes: 0,
        capped: false,
    };
    let mut examined = 1;
    let boundary = |commit: usize| {
        let frame = wal.commits[commit - 1];
        json!({"commit":commit,"last_frame":frame,"wal_end_offset":32+frame*(24+wal.page_size),"database_pages":wal.frames[frame-1].db_pages})
    };
    let mut verified_commits = vec![boundary(latest)];
    let mut excluded = Vec::new();
    progress("snapshots", 1, Some(snapshots as u64));
    for offset in 1..snapshots {
        let commit = latest - offset;
        match snapshot(&wal, &base, commit, &path)? {
            SnapshotState::CheckpointAmbiguous => {
                excluded.push(json!({"commit":commit,"reason":"incomplete pages or ambiguous checkpoint state"}));
            }
            SnapshotState::Complete { self_contained }
                if !self_contained && base_tables.is_empty() =>
            {
                excluded.push(json!({"commit":commit,"reason":"unverified base schema for incomplete WAL coverage"}));
            }
            SnapshotState::Complete { .. } => {
                let db = connect(&path)?;
                let result = (|| {
                    integrity(&db)?;
                    let known = tables(&db)?;
                    if !known
                        .iter()
                        .any(|old| latest_tables.iter().any(|t| t.matches(old)))
                    {
                        return Err(invalid("no comparable MediaStore table in commit"));
                    }
                    historical(
                        &db,
                        &known,
                        &latest_tables,
                        &current,
                        commit,
                        latest,
                        &mut history,
                    )
                })();
                match result {
                    Ok(()) => {
                        examined += 1;
                        verified_commits.push(boundary(commit));
                    }
                    Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                        excluded.push(json!({"commit":commit,"reason":error.to_string()}));
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        progress("snapshots", (offset + 1) as u64, Some(snapshots as u64));
    }
    if !excluded.is_empty() {
        partial = true;
        warnings.push(format!("{} historical snapshots had ambiguous pages, unsupported schemas, or failed validation.",excluded.len()));
    }
    if history.capped {
        partial = true;
        warnings.push("The historical row or metadata size limit was reached.".to_owned());
    }
    if latest == 1 {
        warnings.push("Only one committed WAL snapshot survived. No earlier WAL commit was available for comparison.".to_owned());
    }
    if !same_file_state(&db_before, &db_source.metadata()?)
        || !same_file_state(&wal_before, &wal_source.metadata()?)
    {
        return Err(invalid(
            "database or WAL changed during examination; capture a consistent pair",
        ));
    }
    let (staging, data) = stage(dest)?;
    let manifest = data.join("mediastore-history.json");
    let tsv = data.join("mediastore-history.tsv");
    let items: Vec<_> = history.missing.into_values().collect();
    progress("publishing", 0, Some(2));
    let mut writer = csv::WriterBuilder::new()
        .delimiter(b'\t')
        .has_headers(false)
        .from_writer(File::create_new(&tsv)?);
    writer.write_record([
        "table",
        "id",
        "name",
        "path",
        "relative_path",
        "size",
        "mime_type",
        "media_type",
        "last_seen_commit",
        "latest_commit",
        "provenance",
        "payload_recovered",
    ])?;
    for row in &items {
        writer.serialize(row)?;
    }
    writer.flush()?;
    writer.get_ref().sync_all()?;
    drop(writer);
    progress("publishing", 1, Some(2));
    let mut report = json!({
        "schema_version":1,"database":database,"wal":wal_path,"database_sha256":db_hash,"wal_sha256":wal_hash,
        "output":staging.path(),"manifest":manifest,"tsv":tsv,"recovered":items.len(),"payload_recovered":false,
        "valid_frames":wal.frames.len(),"valid_commits":latest,"snapshots_examined":examined,"latest_commit":latest,
        "partial":partial,"pairing":pairing,"warnings":warnings,"excluded_snapshots":excluded,
        "page_size":wal.page_size, "verified_commit_boundaries":verified_commits,
        "limits":{
            "max_database_bytes":MAX_DB, "max_wal_bytes":MAX_WAL, "max_snapshots":MAX_COMMITS,
            "max_ids_per_snapshot":MAX_IDS, "max_export_rows":MAX_ROWS, "max_text_field_bytes":MAX_TEXT
        },
        "latest_ids_examined":current.len(), "items":items,
        "interpretation":"Each ID was present in a retained committed snapshot and absent from the latest verified commit of the same supported table. A missing catalog row alone cannot establish file deletion or recover photo, audio or video bytes."
    });
    let mut out = io::BufWriter::new(File::create_new(&manifest)?);
    serde_json::to_writer_pretty(&mut out, &report)?;
    out.write_all(b"\n")?;
    out.flush()?;
    out.get_ref().sync_all()?;
    drop(out);
    let inventory = crate::inventory(&data)?;
    finish(
        staging,
        inventory,
        "android_mediastore_wal_history",
        database.display().to_string(),
        "MediaStore metadata from verified SQLite WAL commits",
        started,
        "hashed_inputs_and_readback",
    )?;
    progress("publishing", 2, Some(2));
    report["items"]
        .as_array_mut()
        .expect("serialized entries")
        .truncate(100);
    Ok(report)
}
