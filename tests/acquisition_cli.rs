#![cfg(unix)]

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn helper(directory: &Path, name: &str, script: &str) -> io::Result<()> {
    let script_path = directory.join(name);
    fs::write(&script_path, format!("#!/bin/sh\nset -eu\n{script}"))?;
    fs::set_permissions(script_path, fs::Permissions::from_mode(0o700))
}

fn cli(directory: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_omnirecovery"));
    command.env("PATH", directory);
    command
}

#[test]
fn device_doctor_reports_unauthorized_phone_and_selected_helper() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    helper(
        temp.path(),
        "adb",
        r#"
        if [ "$1" = version ]; then
            printf 'Android Debug Bridge version 1.0.41\n'
        else
            test "$1 $2 $3 $4 $5 $6" = "-H 127.0.0.1 -P 5037 devices -l"
            printf 'List of devices attached\nWAITING unauthorized usb:1-1\nREADY device usb:1-2 model:Fixture\n'
        fi
    "#,
    )?;
    let output = cli(temp.path())
        .args(["device-doctor", "--include-identifiers"])
        .output()?;
    assert!(output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(report["devices"].as_array().unwrap().len(), 2);
    assert!(
        report["helpers"][0]["selected"]
            .as_str()
            .unwrap()
            .ends_with("/adb")
    );
    let checks = report["checks"].as_array().unwrap();
    assert!(
        checks
            .iter()
            .any(|check| check["state"] == "action_required"
                && check["explanation"].as_str().unwrap().contains("WAITING"))
    );
    assert!(checks.iter().any(|check| check["state"] == "ready"
        && check["explanation"].as_str().unwrap().contains("READY")));
    let summary = cli(temp.path()).arg("device-doctor").output()?;
    assert!(summary.status.success());
    let text = String::from_utf8_lossy(&summary.stdout);
    assert!(!text.contains("WAITING"));
    assert!(!text.contains("READY"));
    assert!(!text.contains(temp.path().to_str().unwrap()));
    let report: Value = serde_json::from_slice(&summary.stdout)?;
    assert_eq!(report["redacted"], true);
    assert_eq!(report["device_count"], 2);
    Ok(())
}

#[test]
fn decrypt_adapter_publishes_verified_database_and_discards_failed_output() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let source = temp.path().join("msgstore.crypt15");
    let key = temp.path().join("provided.key");
    let database = temp.path().join("fixture.sqlite");
    let out = temp.path().join("results");
    fs::create_dir(&out)?;
    fs::write(&source, b"encrypted fixture placeholder")?;
    fs::write(&key, b"test key material")?;
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch("CREATE TABLE messages(_id INTEGER);")
        .unwrap();
    helper(
        temp.path(),
        "wadecrypt",
        r#"
        test "$1" = --no-mem
        test -f "$2"
        test -z "${OMNIRECOVERY_AI_TOKEN:-}"
        fixture_dir=$(/usr/bin/dirname "$0")
        /bin/cp "$fixture_dir/fixture.sqlite" "$4"
        if [ -f "$fixture_dir/fail" ]; then exit 1; fi
    "#,
    )?;
    let result = cli(temp.path())
        .arg("decrypt-whatsapp")
        .arg(&source)
        .arg(&out)
        .arg("--key-file")
        .arg(&key)
        .env("OMNIRECOVERY_AI_TOKEN", "test-secret")
        .output()?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: Value = serde_json::from_slice(&result.stdout)?;
    let output = Path::new(report["output"].as_str().unwrap()).join("data");
    assert_eq!(
        fs::read(output.join("msgstore.sqlite"))?,
        fs::read(&database)?
    );
    let metadata = fs::read_to_string(output.join("omnirecovery-analysis.json"))?;
    assert!(!metadata.contains("test key material"));
    assert!(!metadata.contains("provided.key"));
    let before = fs::read_dir(&out)?.count();
    fs::write(temp.path().join("fail"), b"")?;
    let rejected = cli(temp.path())
        .arg("decrypt-whatsapp")
        .arg(&source)
        .arg(&out)
        .arg("--key-file")
        .arg(&key)
        .output()?;
    assert!(!rejected.status.success());
    assert_eq!(fs::read_dir(&out)?.count(), before);
    assert_eq!(fs::read(&source)?, b"encrypted fixture placeholder");
    Ok(())
}

#[test]
fn collects_and_verifies_three_usb_transports_and_rejects_unauthorized_devices() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let bin = temp.path().join("helpers");
    let out = temp.path().join("captures");
    fs::create_dir(&bin)?;
    fs::create_dir(&out)?;
    helper(
        &bin,
        "adb",
        r#"
        test "$1 $2 $3 $4" = "-H 127.0.0.1 -P 5037"
        shift 4
        if [ "$1" = devices ]; then
            printf 'List of devices attached\nPHONE device usb:3-1 model:Example\nOTHER unauthorized usb:3-2\n'
        else
            test "$1 $2 $3 $4 $5" = "-s PHONE pull -a /sdcard/DCIM"
            printf 'camera bytes' > "$6/phone.jpg"
        fi
    "#,
    )?;
    helper(
        &bin,
        "idevice_id",
        "test \"$1\" = -l; printf 'test-phone\n'",
    )?;
    helper(
        &bin,
        "idevicebackup2",
        r#"
        test "$1 $2 $3 $4" = "-u test-phone backup --full"
        /bin/mkdir "$5/test-phone"
        for marker in Info.plist Status.plist Manifest.plist; do
            printf 'fixture' > "$5/test-phone/$marker"
        done
    "#,
    )?;
    helper(
        &bin,
        "gphoto2",
        r#"
        if [ "$1" = --auto-detect ]; then
            printf 'Example camera          usb:001,002\n'
        else
            test "$*" = "--port usb:001,002 --quiet --keep --get-all-files"
            printf 'fixture' > "camera.jpg"
        fi
    "#,
    )?;
    let rejected = cli(&bin)
        .args(["acquire", "android", "OTHER"])
        .arg(&out)
        .output()?;
    assert!(!rejected.status.success());
    assert_eq!(fs::read_dir(&out)?.count(), 0);
    for (transport, id, scope) in [
        ("android", "PHONE", "camera"),
        ("ios", "test-phone", "shared"),
        ("camera", "usb:001,002", "shared"),
    ] {
        let response = cli(&bin)
            .args(["acquire", transport, id])
            .arg(&out)
            .args(["--android-scope", scope])
            .output()?;
        assert!(
            response.status.success(),
            "{}",
            String::from_utf8_lossy(&response.stderr)
        );
        let report: Value = serde_json::from_slice(&response.stdout)?;
        let capture = report["output"].as_str().unwrap();
        assert!(
            cli(&bin)
                .args(["verify-acquisition", capture])
                .output()?
                .status
                .success()
        );
    }
    Ok(())
}

#[test]
fn device_service_checks_recovery_identity_and_wireless_tls_inventory() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let bin = root.path();
    helper(bin, "idevice_id", "test \"$1\" = -l; printf 'test-phone\n'")?;
    helper(bin, "ideviceenterrecovery", "test \"$*\" = test-phone")?;
    helper(
        bin,
        "irecovery",
        r#"
        case "$*" in
            -q|"-i 0x0000000000001234 -q")
                printf 'ECID: 0x0000000000001234\nMODE: Recovery\nPRODUCT: iPhone10,6\n'
                ;;
            "-i 0x0000000000001234 -n")
                ;;
            "-i 0x0000000000002345 -q")
                printf 'ECID: 0x0000000000002345\nMODE: DFU\n'
                ;;
            *) exit 1 ;;
        esac
    "#,
    )?;
    helper(
        bin,
        "fastboot",
        "test \"$*\" = 'devices -l'; printf 'DEVICE fastboot usb:1-1\n'",
    )?;
    helper(
        bin,
        "adb",
        r#"
        shift 4
        case "$*" in
            "mdns services")
                printf 'Test._adb-tls-connect._tcp\t_adb-tls-connect._tcp.\t192.168.5.2:37099\n'
                ;;
            "devices -l")
                printf 'List of devices attached\n192.168.5.2:37099 device model:Paired\n192.168.5.3:5555 device model:Legacy\nPHONE device usb:1-1 model:USB\n'
                ;;
            "connect 192.168.5.2:37099")
                printf 'connected to 192.168.5.2:37099\n'
                ;;
            *) exit 1 ;;
        esac
    "#,
    )?;
    helper(
        bin,
        "scrcpy",
        "test \"$*\" = '--serial PHONE --window-title OmniRecovery Screen Mirror --no-control --max-size=1280 --video-bit-rate=6M --max-fps=45 --no-audio'",
    )?;

    let run = |args: &[&str]| cli(bin).args(args).output();
    let recovery: Value = serde_json::from_slice(&run(&["ios-recovery-status"])?.stdout)?;
    assert_eq!(recovery["mode"], "Recovery");
    assert!(
        run(&[
            "ios-enter-recovery",
            "test-phone",
            "--confirm-id",
            "test-phone"
        ])?
        .status
        .success()
    );
    assert!(
        run(&["ios-exit-recovery", "0x1234", "--confirm-id", "0x1234"])?
            .status
            .success()
    );
    assert!(
        !run(&["ios-exit-recovery", "0x2345", "--confirm-id", "0x2345"])?
            .status
            .success()
    );
    assert!(
        !run(&["ios-enter-recovery", "test-phone", "--confirm-id", "wrong"])?
            .status
            .success()
    );
    assert!(run(&["mirror-android", "PHONE"])?.status.success());
    let fastboot: Value = serde_json::from_slice(&run(&["fastboot-devices"])?.stdout)?;
    assert_eq!(fastboot[0]["id"], "DEVICE");
    let wifi: Value = serde_json::from_slice(&run(&["devices", "android-wireless"])?.stdout)?;
    assert_eq!(wifi.as_array().unwrap().len(), 1);
    assert_eq!(wifi[0]["model"], "Paired");
    assert!(
        run(&["connect-android", "192.168.5.2:37099"])?
            .status
            .success()
    );
    assert!(
        !run(&["connect-android", "192.168.5.3:5555"])?
            .status
            .success()
    );
    Ok(())
}

#[test]
fn external_parsers_receive_staged_sources_and_produce_verified_reports() -> io::Result<()> {
    use sha2::{Digest, Sha256};
    let root = tempfile::tempdir()?;
    let output = root.path().join("output");
    let export = root.path().join("export");
    let checkout = root.path().join("checkout");
    for directory in [&output, &export, &checkout] {
        fs::create_dir(directory)?;
    }
    fs::write(export.join("fixture.txt"), b"example export")?;
    let script = b"mock installed parser";
    fs::write(checkout.join("aleapp.py"), script)?;
    fs::write(checkout.join("ileapp.py"), script)?;
    helper(
        root.path(),
        "python",
        r#"
        test "$1" = -s
        test "$3" = -t
        test "$5" = -i
        test "$7" = -o
        test "$(/bin/cat "$6/fixture.txt")" = 'example export'
        printf 'kind\tvalue\nfixture\tvalidated\n' > "$8/report.tsv"
    "#,
    )?;
    let sha256 = format!("{:x}", Sha256::digest(script));
    for (engine, format) in [("aleapp", "fs"), ("ileapp", "itunes")] {
        let result = cli(root.path())
            .args(["analyze-leapp", engine])
            .arg(&export)
            .arg(&output)
            .args(["--format", format, "--checkout"])
            .arg(&checkout)
            .arg("--python")
            .arg(root.path().join("python"))
            .args(["--script-sha256", &sha256])
            .output()?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let report: Value = serde_json::from_slice(&result.stdout)?;
        assert_eq!(
            report["verification"],
            "verified_staging_and_hashed_reports"
        );
        assert!(report["files"]["files"]["report.tsv"].is_object());
    }
    helper(
        root.path(),
        "fls",
        r#"
        if [ "$1" = "-V" ]; then printf 'Sleuth Kit fixture\n'; exit; fi
        test "$1 $2 $3 $4 $5 $6 $7 $8 $9" = "-d -r -p -i raw -b 512 -o 0"
        shift 9
        test -f "$1"
        printf 'r/r * 42: deleted.txt\n'
    "#,
    )?;
    let image = root.path().join("fixture.dd");
    fs::write(&image, [0_u8; 512])?;
    let result = cli(root.path())
        .arg("tsk-deleted")
        .arg(&image)
        .arg(&output)
        .output()?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: Value = serde_json::from_slice(&result.stdout)?;
    assert_eq!(report["acquisition"], "sleuth_kit_deleted_listing");
    assert!(report["files"]["files"]["tsk-deleted.txt"].is_object());
    Ok(())
}

#[test]
fn browses_and_exports_selected_android_files_then_verifies_archive_delivery() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let export = root.path().join("export");
    let target = root.path().join("receiving");
    fs::create_dir(&export)?;
    fs::create_dir(&target)?;
    let photo = export.join("example.jpg");
    fs::write(&photo, b"fixture photo bytes")?;
    let archive = root.path().join("backup.omnibackup");
    omnirecovery::backup_files(&export, &archive, "synthetic test passphrase")?;
    let photo_hash = omnirecovery::verify_file(&photo)?.sha256;
    let archive_hash = omnirecovery::verify_file(&archive)?.sha256;
    helper(
        root.path(),
        "adb",
        r#"
        test "$1 $2 $3 $4" = "-H 127.0.0.1 -P 5037"
        shift 4
        if [ "$1" = devices ]; then
            printf 'List of devices attached\nSOURCE device usb:3-1 model:Samsung\nTARGET device usb:3-2 model:Pixel\nLOCKED unauthorized usb:3-3\n'
            exit
        fi
        test "$1" = "-s"
        case "$2 $3" in
          "SOURCE exec-out")
            case "$4" in
              *'find . -xdev -type f'*)
                printf "/sdcard/DCIM/O'Brien.jpg\000/sdcard/DCIM/clip.mp4\000/sdcard/DCIM/../private.jpg\000/sdcard/CustomAlbum/copy.jpg\000\000OK\000"
                ;;
              *'sha256sum'*)
                case "$4" in *"O'\''Brien.jpg"*) ;; *) exit 1;; esac
                printf '%s  photo\n' "$PHOTO_HASH"
                ;;
              *) exit 1 ;;
            esac ;;
          "SOURCE pull")
            test "$4" = "/sdcard/DCIM/O'Brien.jpg"
            /bin/cp "$PHOTO" "$5" ;;
          "TARGET push")
            case "$5" in /sdcard/Download/OmniRecovery-*/phone-transfer.part) ;; *) exit 1;; esac
            /bin/cp "$4" "$TARGET_DIRECTORY/transfer/phone-transfer.part" ;;
          "TARGET shell")
            case "$4" in
              mkdir) /bin/mkdir "$TARGET_DIRECTORY/transfer" ;;
              sha256sum) printf '%s  transfer\n' "$DELIVERY_HASH" ;;
              mv) /bin/mv "$TARGET_DIRECTORY/transfer/phone-transfer.part" "$TARGET_DIRECTORY/transfer/phone-transfer.omnibackup" ;;
              rm) /bin/rm -f "$TARGET_DIRECTORY/transfer/phone-transfer.part" ;;
              rmdir) /bin/rmdir "$TARGET_DIRECTORY/transfer" ;;
              *) exit 1 ;;
            esac ;;
          *) exit 1 ;;
        esac
        "#,
    )?;
    let command = || {
        let mut command = cli(root.path());
        command
            .env("PHOTO", &photo)
            .env("PHOTO_HASH", &photo_hash)
            .env("TARGET_DIRECTORY", &target)
            .env("DELIVERY_HASH", &archive_hash);
        command
    };
    let response = command()
        .args(["browse-android", "SOURCE", "--category", "photos"])
        .output()?;
    assert!(response.status.success(), "{:?}", response);
    let report: Value = serde_json::from_slice(&response.stdout)?;
    assert_eq!(report["partial"], false);
    assert_eq!(report["entries"].as_array().unwrap().len(), 2);
    assert_eq!(report["entries"][0]["path"], "CustomAlbum/copy.jpg");
    assert_eq!(report["entries"][1]["path"], "DCIM/O'Brien.jpg");

    let saved = root.path().join("saved.jpg");
    let export = || {
        let mut command = command();
        command
            .args(["export-android-file", "SOURCE", "DCIM/O'Brien.jpg"])
            .arg(&saved);
        command.output()
    };
    let response = export()?;
    assert!(response.status.success(), "{:?}", response);
    assert_eq!(fs::read(&saved)?, fs::read(&photo)?);
    assert!(!export()?.status.success());

    let delivery = |hash: &str| {
        command()
            .arg("send-phone-archive")
            .arg(&archive)
            .args(["TARGET", "--confirm-id", "TARGET"])
            .env("DELIVERY_HASH", hash)
            .output()
    };
    assert!(!delivery(&photo_hash)?.status.success());
    assert!(!target.join("transfer").exists());
    let response = delivery(&archive_hash)?;
    assert!(response.status.success(), "{:?}", response);
    let report: Value = serde_json::from_slice(&response.stdout)?;
    assert_eq!(report["sha256"], archive_hash);
    assert_eq!(
        fs::read(target.join("transfer/phone-transfer.omnibackup"))?,
        fs::read(archive)?
    );
    Ok(())
}

#[test]
fn live_phone_scans_can_run_concurrently_with_distinct_targets() -> io::Result<()> {
    let fixture = tempfile::tempdir()?;
    helper(
        fixture.path(),
        "adb",
        r#"
        shift 4
        if [ "$1" = devices ]; then
            printf 'List of devices attached\nFIRST device usb:1-1 model:First\nSECOND device usb:1-2 model:Second\n'
            exit
        fi
        test "$1" = "-s" && test "$3" = "exec-out"
        case "$2" in FIRST|SECOND) ;; *) exit 1;; esac
        printf ready > "$FIXTURE/$2"
        for n in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
            if [ -f "$FIXTURE/FIRST" ] && [ -f "$FIXTURE/SECOND" ]; then
                printf '/sdcard/DCIM/%s.jpg\000\000OK\000' "$2"
                exit
            fi
            /bin/sleep 0.1
        done
        exit 1
        "#,
    )?;
    let scan = |target| {
        cli(fixture.path())
            .env("FIXTURE", fixture.path())
            .args(["browse-android", target, "--category", "photos"])
            .output()
    };
    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(|| scan("FIRST"));
        let second = scan("SECOND");
        (first.join().unwrap(), second)
    });
    for (target, response) in [("FIRST", first?), ("SECOND", second?)] {
        assert!(response.status.success(), "{response:?}");
        let report: Value = serde_json::from_slice(&response.stdout)?;
        assert_eq!(report["entries"][0]["path"], format!("DCIM/{target}.jpg"));
    }
    Ok(())
}

#[test]
fn forensic_logical_phone_clones_track_source_coverage_and_verify_legacy_and_new_manifests()
-> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let bin = temp.path().join("helpers");
    let out = temp.path().join("captures");
    fs::create_dir(&bin)?;
    fs::create_dir(&out)?;
    helper(
        &bin,
        "adb",
        r#"
        test "$1 $2 $3 $4" = "-H 127.0.0.1 -P 5037"; shift 4
        case "$1" in
        devices) printf 'List of devices attached\nPHONE device usb:1-1 model:Example\n' ;;
        -s)
            test "$2" = PHONE
            case "$3" in
              pull) test "$4 $5" = "-a /sdcard/."; /bin/mkdir "$6/DCIM"; printf abc >"$6/DCIM/a b.txt" ;;
              shell) i=0; while [ "$i" -lt 14 ]; do printf 'fixture\n'; i=$((i+1)); done ;;
              exec-out)
                hash=ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
                if [ -e "$FIXTURE_PARTIAL" ]; then hash=ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f2001500; fi
                printf '%s\000./DCIM/a b.txt\000end-0\000' "$hash" ;;
              *) exit 1 ;;
            esac ;;
        *) exit 1 ;;
        esac
    "#,
    )?;
    helper(
        &bin,
        "omnirecovery-afc",
        r#"printf '[{"id":"test-ios","name":"Test iPad"}]\n'"#,
    )?;
    helper(&bin, "idevice_id", r#"printf 'test-ios\n'"#)?;
    helper(
        &bin,
        "idevicebackup2",
        r#"
        test "$1 $2 $3 $4" = "-u test-ios backup --full"; /bin/mkdir "$5/test-ios"
        for f in Info.plist Status.plist Manifest.plist Manifest.db; do printf fixture >"$5/test-ios/$f"; done
        if [ -e "$FIXTURE_PARTIAL" ]; then exit 2; fi
    "#,
    )?;
    let marker = temp.path().join("partial");
    let capture = |platform: &str, id: &str| -> io::Result<Value> {
        let result = cli(&bin)
            .env("FIXTURE_PARTIAL", &marker)
            .args(["acquire", platform, id, "--forensic"])
            .arg(&out)
            .output()?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(serde_json::from_slice(&result.stdout)?)
    };
    let android = capture("android", "PHONE")?;
    assert_eq!(android["clone_coverage"]["status"], "completed");
    assert_eq!(android["clone_coverage"]["source_hashes"]["matched"], 1);
    assert_eq!(android["file_count"], 2);
    assert!(android["bytes_per_second"].as_u64().unwrap() > 0);
    assert_eq!(
        capture("android", "PHONE")?["inventory_sha256"],
        android["inventory_sha256"]
    );
    let ios = capture("ios", "test-ios")?;
    assert_eq!(ios["clone_coverage"]["level"], "mobilebackup2_full_logical");
    assert_eq!(ios["verification"], "two_matching_local_reads");
    assert!(ios["clone_coverage"]["source_hashes"].is_null());
    assert_eq!(ios["bytes"], 28);
    fs::write(&marker, "")?;
    let changed = capture("android", "PHONE")?;
    assert_eq!(changed["clone_coverage"]["status"], "partial");
    assert_eq!(changed["clone_coverage"]["source_hashes"]["mismatched"], 1);
    assert_eq!(
        capture("ios", "test-ios")?["clone_coverage"]["status"],
        "partial"
    );
    let path = Path::new(ios["output"].as_str().unwrap());
    let manifest = path.join("acquisition.json");
    let mut stored: Value = serde_json::from_slice(&fs::read(&manifest)?)?;
    stored["inventory_sha256"] = Value::from("altered");
    fs::write(&manifest, serde_json::to_vec(&stored)?)?;
    assert!(omnirecovery::verify_acquisition(path).is_err());
    stored.as_object_mut().unwrap().remove("inventory_sha256");
    fs::write(&manifest, serde_json::to_vec(&stored)?)?;
    assert_eq!(omnirecovery::verify_acquisition(path)?.files.len(), 4);
    Ok(())
}

#[test]
fn finds_verified_android_copies_and_cache_signatures_in_selected_scope() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let tools = root.join("tools");
    fs::create_dir(&tools)?;
    let shared = root.join("shared");
    let scope = "Pictures/Case O'Brien";
    let folder = shared.join(scope);
    fs::create_dir_all(folder.join("cache/picture"))?;
    fs::create_dir_all(shared.join("Android/data/example.gallery/cache"))?;
    let original = include_bytes!("../desktop/assets/demo.jpg");
    fs::write(folder.join("gone.jpg"), original)?;
    let reference = omnirecovery::verify_file(&folder.join("gone.jpg"))?;
    let cached = "cache/picture/832.cnt";
    fs::write(folder.join(cached), original)?;
    // The original path is gone; a renamed exact copy and an unrelated equal-sized file survive.
    fs::remove_file(folder.join("gone.jpg"))?;
    fs::write(folder.join("Gone (1).jpg"), vec![b'X'; original.len()])?;
    fs::write(
        folder.join("cache/picture/movie.exo"),
        b"broken video segment",
    )?;
    fs::write(
        folder.join("cache/picture/extensionless"),
        b"\0\0\0\x18ftypisom\0\0\0\0isommp42",
    )?;
    fs::write(
        shared.join("Android/data/example.gallery/cache/hidden.cnt"),
        original,
    )?;
    #[cfg(target_os = "macos")]
    helper(
        &tools,
        "stat",
        r#"test "$1 $2" = "-c %s"; exec /usr/bin/stat -f %z "$3""#,
    )?;
    helper(
        &tools,
        "adb",
        r#"
        shift 4
        if [ "$1" = devices ]; then printf 'List of devices attached\nTEST device usb:1-1 model:Test\nadb-test-PAIR._adb-tls-connect._tcp device model:Wireless\n'; exit; fi
        if [ "$1" = mdns ]; then printf 'adb-test-PAIR _adb-tls-connect._tcp. 192.168.1.14:40000\n'; exit; fi
        test "$1" = "-s"
        case "$2" in TEST|adb-test-PAIR._adb-tls-connect._tcp) ;; *) exit 1;; esac
        export PATH="$FIXTURE_TOOLS:/usr/bin:/bin:/usr/sbin:/sbin"
        case "$3" in
          exec-out) script=$(printf '%s' "$4" | sed "s|/sdcard|$FIXTURE_SHARED|g"); exec /bin/sh -c "$script";;
          pull) exec cp "$FIXTURE_SHARED/${4#/sdcard/}" "$5";;
          *) exit 1;;
        esac
    "#,
    )?;
    let run = |args: &[&str]| -> io::Result<std::process::Output> {
        cli(&tools)
            .env("FIXTURE_TOOLS", &tools)
            .env("FIXTURE_SHARED", &shared)
            .args(args)
            .output()
    };
    let list = |args: &[&str]| -> io::Result<Value> {
        let mut all = vec!["find-android-media-copies", "TEST"];
        all.extend_from_slice(args);
        let r = run(&all)?;
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        Ok(serde_json::from_slice(&r.stdout)?)
    };
    let bytes = reference.length.to_string();
    let report = list(&[
        "--folder",
        scope,
        "--name",
        "GONE.jpg",
        "--sha256",
        &reference.sha256,
        "--bytes",
        &bytes,
    ])?;
    assert_eq!(report["partial"], false, "{report}");
    assert_eq!(report["counts"]["exact_copies"], 1, "{report}");
    assert_eq!(report["counts"]["name_candidates"], 1);
    assert_eq!(report["items"][0]["path"], format!("{scope}/{cached}"));
    assert_eq!(report["items"][1]["match_basis"], "filename");
    let discoveries = list(&["--folder", scope])?;
    assert_eq!(discoveries["partial"], false, "{discoveries}");
    assert_eq!(
        discoveries["counts"]["location_candidates"], 2,
        "{discoveries}"
    );
    let items = discoveries["items"].as_array().unwrap();
    assert!(items.iter().any(|v| v["media_kind"] == "jpeg"
        && v["signature_match"] == "header_and_trailer"
        && v["match_basis"] == "location"));
    assert!(
        items
            .iter()
            .any(|v| v["media_kind"] == "iso_bmff" && v["signature_match"] == "header_only")
    );
    assert_eq!(
        list(&["--sha256", &reference.sha256, "--bytes", &bytes])?["counts"]["exact_copies"],
        1
    );
    assert!(
        !run(&[
            "find-android-media-copies",
            "TEST",
            "--folder",
            "Android/data"
        ])?
        .status
        .success()
    );
    assert_eq!(
        list(&["--folder", "Android/data/example.gallery/cache"])?["items"][0]["media_kind"],
        "jpeg"
    );
    let wireless = run(&[
        "find-android-media-copies",
        "adb-test-PAIR._adb-tls-connect._tcp",
        "--transport",
        "android-wireless",
        "--folder",
        scope,
        "--sha256",
        &reference.sha256,
        "--bytes",
        &bytes,
    ])?;
    assert!(
        wireless.status.success(),
        "{}",
        String::from_utf8_lossy(&wireless.stderr)
    );
    let wireless: Value = serde_json::from_slice(&wireless.stdout)?;
    assert_eq!(wireless["counts"]["exact_copies"], 1);
    let destination = root.join("saved.jpg");
    let location = format!("{scope}/{cached}");
    let save = |sha: &str| {
        run(&[
            "export-android-file",
            "TEST",
            &location,
            destination.to_str().unwrap(),
            "--expected-sha256",
            sha,
            "--expected-bytes",
            &bytes,
        ])
    };
    assert!(!save(&"0".repeat(64))?.status.success());
    assert!(!destination.exists());
    let result = save(&reference.sha256)?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(fs::read(&destination)?, original);
    Ok(())
}

#[test]
fn local_port_and_paired_wireless_transport_reach_the_file_browser() -> io::Result<()> {
    let bin = tempfile::tempdir()?;
    helper(
        bin.path(),
        "adb",
        r#"
        test "$1 $2 $3 $4" = "-H 127.0.0.1 -P 45230"; shift 4
        case "$1 $2" in
            "mdns services")
                if [ -n "${NO_MDNS:-}" ]; then exit 1; fi
                printf 'Phone._adb-tls-connect._tcp. _adb-tls-connect._tcp. 192.168.1.14:36590\n';;
            "devices -l")
                printf 'List of devices attached\nPhone._adb-tls-connect._tcp device model:Advertised transport_id:1\nadb-R7-abcdef._adb-tls-connect._tcp device model:Paired transport_id:2\n192.168.1.55:5555 device model:Legacy\nadb-Wrong-xxxx._adb-tls-connect._tcp unauthorized transport_id:4\nadb-USB-ffff._adb-tls-connect._tcp device usb:1-2 model:physical\n';;
            "-s adb-R7-abcdef._adb-tls-connect._tcp")
                test "$3" = "exec-out"
                printf './Pictures/fixture.jpg\000\000OK\000';;
            *) exit 1;;
        esac
    "#,
    )?;
    let run = |args: &[&str], no_mdns: bool| {
        let mut command = cli(bin.path());
        command
            .env("OMNIRECOVERY_ADB_PORT", "45230")
            .env("ADB_SERVER_SOCKET", "tcp:example.invalid:5555");
        if no_mdns {
            command.env("NO_MDNS", "1");
        }
        command.args(args).output()
    };
    let listed: Value =
        serde_json::from_slice(&run(&["devices", "android-wireless"], false)?.stdout)?;
    assert_eq!(listed.as_array().unwrap().len(), 2);
    let remaining: Value =
        serde_json::from_slice(&run(&["devices", "android-wireless"], true)?.stdout)?;
    assert_eq!(remaining.as_array().unwrap().len(), 1);
    assert_eq!(remaining[0]["model"], "Paired");
    let result = run(
        &[
            "browse-android",
            "adb-R7-abcdef._adb-tls-connect._tcp",
            "--transport",
            "android-wireless",
            "--category",
            "photos",
        ],
        true,
    )?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let found: Value = serde_json::from_slice(&result.stdout)?;
    assert_eq!(found["entries"][0]["path"], "Pictures/fixture.jpg");
    for bad in ["", "0", "65536", "10.0.0.1:5037"] {
        let denied = cli(bin.path())
            .env("OMNIRECOVERY_ADB_PORT", bad)
            .args(["devices", "android"])
            .output()?;
        assert!(!denied.status.success());
        assert!(String::from_utf8_lossy(&denied.stderr).contains("OMNIRECOVERY_ADB_PORT"));
    }
    Ok(())
}
