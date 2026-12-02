use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use serde_json::json;
use zeroize::Zeroizing;

use crate::acquisition::{adapter_command, finish, now_ms, stage};
use crate::external_analysis::wait_recovery_helper;
use crate::source::{invalid, open_image, same_file_state};
use crate::{AcquisitionReport, acquire_image, inventory, verify_file};

/// Decrypt a supplied WhatsApp backup through an installed wa-crypt-tools helper.
/// Only a private key file path is passed to the helper. Key material is excluded from reports.
pub fn decrypt_whatsapp_backup(
    source: &Path,
    key_file: &Path,
    output_parent: &Path,
) -> io::Result<AcquisitionReport> {
    const MAX_OUTPUT: u64 = 512 * 1024 * 1024;
    let started = now_ms();
    let extension = source
        .extension()
        .and_then(|part| part.to_str())
        .unwrap_or_default();
    if !["crypt12", "crypt14", "crypt15"].contains(&extension) {
        return Err(invalid(
            "choose a .crypt12, .crypt14, or .crypt15 WhatsApp backup",
        ));
    }
    let mut command = adapter_command("wadecrypt")?;
    command.env_clear();
    for name in ["PATH", "SystemRoot", "WINDIR", "TEMP", "TMP", "TMPDIR"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command.env("PYTHONNOUSERSITE", "1").env("LC_ALL", "C");
    let helper_path = command.get_program().to_owned();
    let helper_sha256 = verify_file(Path::new(&helper_path))?.sha256;
    let mut key = open_image(key_file)?;
    let key_state = key.metadata()?;
    let mut secret = Zeroizing::new(Vec::new());
    (&mut key).take(4097).read_to_end(&mut secret)?;
    if secret.is_empty() || secret.len() > 4096 || !same_file_state(&key_state, &key.metadata()?) {
        return Err(invalid(
            "key file is empty, larger than 4 KiB, or changed while reading",
        ));
    }
    let private = tempfile::tempdir_in(output_parent)?;
    let key_copy = private.path().join("provided.key");
    let mut key_output = File::create_new(&key_copy)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        key_output.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    key_output.write_all(&secret)?;
    key_output.sync_all()?;
    drop(key_output);
    drop(secret);
    let staged = acquire_image(source, private.path())?;
    let input = staged.output.join("data/capture.dd");
    let input_sha256 = staged.files.files["capture.dd"].sha256.clone();
    let (result, data) = stage(output_parent)?;
    let output = data.join("msgstore.sqlite");
    let stdout = tempfile::tempfile()?;
    command
        .current_dir(private.path())
        .arg("--no-mem")
        .arg(&key_copy)
        .arg(&input)
        .arg(&output)
        .stdout(Stdio::from(stdout.try_clone()?));
    wait_recovery_helper(&mut command, Duration::from_secs(300), || {
        let length = match output.symlink_metadata() {
            Ok(metadata) if metadata.is_file() => metadata.len(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
            _ => return Ok(false),
        };
        Ok(length <= MAX_OUTPUT && stdout.metadata()?.len() <= 1024 * 1024)
    }).map_err(|_| invalid("WhatsApp decryption failed. Check the supplied key, backup format, helper installation, and 512 MiB output limit."))?;
    let verified = verify_file(&output)?;
    if !(100..=MAX_OUTPUT).contains(&verified.length) {
        return Err(invalid(
            "decryption did not return a supported SQLite database",
        ));
    }
    let database = Connection::open_with_flags(
        &output,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| invalid("the decrypted output is not a readable SQLite database"))?;
    database
        .execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")
        .map_err(|_| invalid("could not initialize decrypted database verification"))?;
    let check: String = database
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .map_err(|_| invalid("the decrypted SQLite database failed its integrity check"))?;
    if check != "ok" || verify_file(&input)?.sha256 != input_sha256 {
        return Err(invalid(
            "decrypted SQLite verification or input integrity failed",
        ));
    }
    let metadata = json!({
        "schema_version": 1, "adapter": "wa-crypt-tools wadecrypt", "helper_sha256": helper_sha256,
        "source_sha256": input_sha256, "format_hint": extension,
        "output_sha256": verified.sha256, "output_bytes": verified.length,
        "sqlite_quick_check": "ok",
        "interpretation": "Decrypted supplied backup. Message completeness and deletion status require artifact analysis."
    });
    let mut report_file = File::create_new(data.join("omnirecovery-analysis.json"))?;
    serde_json::to_writer_pretty(&mut report_file, &metadata)?;
    report_file.sync_all()?;
    let files = inventory(&data)?;
    finish(
        result,
        files,
        "whatsapp_backup_decryption",
        source.display().to_string(),
        "supplied encrypted backup",
        started,
        "helper_completed_sqlite_checked_and_output_hashed",
    )
}
