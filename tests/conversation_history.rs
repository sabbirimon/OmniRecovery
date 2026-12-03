use omnirecovery::{ArtifactKind, inspect_conversation_history};
use rusqlite::Connection;

#[test]
fn imports_long_sms_threads_and_marks_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sms.db");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "CREATE TABLE sms(_id INTEGER, date INTEGER, address TEXT, type INTEGER, body TEXT, thread_id INTEGER);
         WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<20001)
         INSERT INTO sms SELECT i,1700000000000+i,'Test contact',1,'Message '||i,7 FROM n;"
    ).unwrap();
    drop(conn);
    let report = inspect_conversation_history(&path, ArtifactKind::AndroidSms).unwrap();
    assert!(report.has_more);
    assert_eq!(report.records.len(), 20_000);
    assert_eq!(report.records[19_999]["text"], "Message 20000");
    assert_eq!(report.records[19_999]["conversation_id"], 7);
}
