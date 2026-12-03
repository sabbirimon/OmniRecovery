use omnirecovery::recover_android_media_history;
use rusqlite::Connection;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

fn pair(dir: &Path, legacy: bool) -> io::Result<(PathBuf, PathBuf)> {
    let live = dir.join("live.sqlite");
    let db = Connection::open(&live).unwrap();
    let table = if legacy { "images" } else { "files" };
    db.execute_batch(&format!(
        "PRAGMA page_size=1024;
         CREATE TABLE {table}(_id INTEGER PRIMARY KEY, _data TEXT, _display_name TEXT, relative_path TEXT, _size INTEGER, mime_type TEXT, media_type INTEGER, is_trashed INTEGER DEFAULT 0);
         PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
         BEGIN;
         INSERT INTO {table} VALUES(41,'/storage/emulated/0/DCIM/lost.jpg','lost.jpg','DCIM/',987,'image/jpeg',1,0);
         INSERT INTO {table} VALUES(42,'/storage/emulated/0/DCIM/old.png','old.png','DCIM/',222,'image/png',1,0);
         INSERT INTO {table} VALUES(43,'/storage/emulated/0/Movies/kept.mp4','kept.mp4','Movies/',12345,'video/mp4',3,0);
         COMMIT;
         UPDATE {table} SET _display_name='renamed.png' WHERE _id=42;
         UPDATE {table} SET is_trashed=1 WHERE _id=43;
         DELETE FROM {table} WHERE _id=41;"
    )).unwrap();
    let captured = dir.join("captured");
    fs::create_dir(&captured)?;
    let main = captured.join("external.db");
    let wal = captured.join("external.db-wal");
    fs::copy(&live, &main)?;
    fs::copy(dir.join("live.sqlite-wal"), &wal)?;
    drop(db);
    Ok((main, wal))
}

#[test]
fn committed_disappearance_excludes_renames_and_trash_and_preserves_both_inputs() -> io::Result<()>
{
    for legacy in [false, true] {
        let dir = tempfile::tempdir()?;
        let (main, wal) = pair(dir.path(), legacy)?;
        let before = (fs::read(&main)?, fs::read(&wal)?);
        let mut phases = Vec::new();
        let report = recover_android_media_history(&main, &wal, dir.path(), |p, _, _| {
            phases.push(p.to_owned())
        })?;
        assert_eq!(report["recovered"], 1);
        assert_eq!(report["partial"], false);
        assert_eq!(report["valid_commits"], 4);
        assert_eq!(report["snapshots_examined"], 4);
        let row = &report["items"][0];
        assert_eq!(row["table"], if legacy { "images" } else { "files" });
        assert_eq!(row["id"], 41);
        assert_eq!(row["path"], "/storage/emulated/0/DCIM/lost.jpg");
        assert_eq!(row["name"], "lost.jpg");
        assert_eq!(row["size"], 987);
        assert_eq!(row["mime_type"], "image/jpeg");
        assert_eq!(row["last_seen_commit"], 3);
        assert_eq!(row["latest_commit"], 4);
        assert_eq!(row["payload_recovered"], false);
        assert_eq!(row["provenance"], "missing_mediastore_row");
        assert_eq!(before, (fs::read(&main)?, fs::read(&wal)?));
        assert_eq!(fs::read_dir(main.parent().unwrap())?.count(), 2);
        assert!(fs::read_to_string(report["tsv"].as_str().unwrap())?.contains("lost.jpg"));
        assert!(Path::new(report["manifest"].as_str().unwrap()).is_file());
        assert_eq!(phases.last().unwrap(), "publishing");
    }
    Ok(())
}

#[test]
fn torn_tail_and_corrupt_last_commit_only_compare_the_valid_prefix() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let (main, wal) = pair(dir.path(), false)?;
    let original = fs::read(&wal)?;
    let mut torn = original.clone();
    torn.extend_from_slice(&[1, 2, 3, 4]);
    let damaged = dir.path().join("tail.wal");
    fs::write(&damaged, torn)?;
    let result = recover_android_media_history(&main, &damaged, dir.path(), |_, _, _| {})?;
    assert_eq!(result["recovered"], 1);
    assert_eq!(result["partial"], true);
    assert!(result["warnings"][0].as_str().unwrap().contains("torn"));
    let mut bad = original.clone();
    *bad.last_mut().unwrap() ^= 8;
    fs::write(&damaged, bad)?;
    let result = recover_android_media_history(&main, &damaged, dir.path(), |_, _, _| {})?;
    assert_eq!(result["valid_commits"], 3);
    assert_eq!(result["recovered"], 0);
    assert_eq!(result["partial"], true);
    assert!(result["warnings"][0].as_str().unwrap().contains("checksum"));
    let mut bad_header = original;
    bad_header[24] ^= 1;
    fs::write(&damaged, bad_header)?;
    assert!(recover_android_media_history(&main, &damaged, dir.path(), |_, _, _| {}).is_err());
    Ok(())
}

#[test]
fn rejects_unrelated_database_with_compatible_physical_page_size() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let (_, wal) = pair(dir.path(), false)?;
    let unrelated = dir.path().join("contacts.sqlite");
    {
        let db = Connection::open(&unrelated).unwrap();
        db.execute_batch(
            "PRAGMA page_size=1024; CREATE TABLE contacts(_id INTEGER PRIMARY KEY, name TEXT);",
        )
        .unwrap();
    }
    let e = recover_android_media_history(&unrelated, &wal, dir.path(), |_, _, _| {}).unwrap_err();
    assert!(e.to_string().contains("MediaStore"));
    Ok(())
}

fn sig(bytes: &[u8], big: bool, s: &mut [u32; 2]) {
    for pair in bytes.as_chunks::<8>().0 {
        let read = |v: &[u8]| {
            let a = v.try_into().unwrap();
            if big {
                u32::from_be_bytes(a)
            } else {
                u32::from_le_bytes(a)
            }
        };
        s[0] = s[0].wrapping_add(read(&pair[..4])).wrapping_add(s[1]);
        s[1] = s[1].wrapping_add(read(&pair[4..])).wrapping_add(s[0]);
    }
}
fn recheck(bytes: &mut [u8], big: bool) {
    bytes[..4].copy_from_slice(&(if big { 0x377f0683u32 } else { 0x377f0682 }).to_be_bytes());
    let size = u32::from_be_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let mut sum = [0, 0];
    sig(&bytes[..24], big, &mut sum);
    bytes[24..28].copy_from_slice(&sum[0].to_be_bytes());
    bytes[28..32].copy_from_slice(&sum[1].to_be_bytes());
    for f in bytes[32..].chunks_exact_mut(24 + size) {
        sig(&f[..8], big, &mut sum);
        sig(&f[24..], big, &mut sum);
        f[16..20].copy_from_slice(&sum[0].to_be_bytes());
        f[20..24].copy_from_slice(&sum[1].to_be_bytes());
    }
}

#[test]
fn ignores_uncommitted_deletion_and_previous_generation_frames_and_reads_big_endian_wals()
-> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let (main, wal) = pair(dir.path(), false)?;
    let bytes = fs::read(&wal)?;
    let stride = 1024 + 24;
    let mut big = bytes.clone();
    recheck(&mut big, true);
    let variant = dir.path().join("variant.wal");
    fs::write(&variant, &big)?;
    let result = recover_android_media_history(&main, &variant, dir.path(), |_, _, _| {})?;
    assert_eq!(result["recovered"], 1);
    let at = big.len() - stride;
    big[at + 4..at + 8].fill(0);
    recheck(&mut big, true);
    fs::write(&variant, big)?;
    let result = recover_android_media_history(&main, &variant, dir.path(), |_, _, _| {})?;
    assert_eq!(result["valid_commits"], 3);
    assert_eq!(result["valid_frames"], 4);
    assert_eq!(result["recovered"], 0);
    assert!(
        result["warnings"][0]
            .as_str()
            .unwrap()
            .contains("uncommitted")
    );
    let mut stale = bytes;
    stale[at + 8] ^= 1;
    fs::write(&variant, stale)?;
    let result = recover_android_media_history(&main, &variant, dir.path(), |_, _, _| {})?;
    assert_eq!(result["valid_frames"], 3);
    assert_eq!(result["recovered"], 0);
    assert!(result["warnings"][0].as_str().unwrap().contains("salt"));
    Ok(())
}

#[test]
fn refuses_to_invent_prior_pages_from_a_later_checkpoint() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let live = dir.path().join("active.sqlite");
    let db = Connection::open(&live).unwrap();
    db.execute_batch(
        "CREATE TABLE files(_id INTEGER PRIMARY KEY,_display_name TEXT,media_type INTEGER);
        CREATE TABLE other(id INTEGER PRIMARY KEY,v TEXT); INSERT INTO other VALUES(1,'before');
        PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
        INSERT INTO files VALUES(999,'previous.jpg',1);
        BEGIN; UPDATE other SET v='after'; DELETE FROM files WHERE _id=999; COMMIT;
        PRAGMA wal_checkpoint(PASSIVE);",
    )
    .unwrap();
    let main = dir.path().join("captured.db");
    let wal = dir.path().join("captured.db-wal");
    fs::copy(live, &main)?;
    fs::copy(dir.path().join("active.sqlite-wal"), &wal)?;
    let result = recover_android_media_history(&main, &wal, dir.path(), |_, _, _| {})?;
    assert_eq!(result["valid_commits"], 2);
    assert_eq!(result["snapshots_examined"], 1);
    assert_eq!(result["recovered"], 0);
    assert_eq!(result["partial"], true);
    assert_eq!(result["excluded_snapshots"][0]["commit"], 1);
    Ok(())
}
