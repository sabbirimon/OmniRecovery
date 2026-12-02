#[cfg(target_os = "linux")]
#[test]
fn mounted_phone_browses_hidden_files_and_exports_only_beneath_the_selected_root() {
    use std::{fs, os::unix::fs::symlink, process::Command};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("gvfs/mtp:host=Fixture_Phone");
    let folder = root.join("Shared storage");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(".record"), b"Fixture phone").unwrap();
    let outside = tmp.path().join("outside");
    fs::write(&outside, b"Outside").unwrap();
    symlink(&outside, folder.join("link")).unwrap();
    let cli = |args: &[&str], success: bool| {
        let output = Command::new(env!("CARGO_BIN_EXE_omnirecovery"))
            .args(args)
            .env("XDG_RUNTIME_DIR", tmp.path())
            .output()
            .unwrap();
        assert_eq!(
            output.status.success(),
            success,
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        if success {
            serde_json::from_slice(&output.stdout).unwrap()
        } else {
            serde_json::Value::Null
        }
    };
    let devices = cli(&["portable-devices", "mtp"], true);
    let device = devices[0]["id"].as_str().unwrap();
    let storage = cli(&["portable-list", "mtp", device], true);
    let rows = cli(
        &[
            "portable-list",
            "mtp",
            device,
            storage[0]["id"].as_str().unwrap(),
        ],
        true,
    );
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["name"], ".record");
    let file = rows[0]["id"].as_str().unwrap();
    let dest = tmp.path().join("copy");
    let args = ["portable-save", "mtp", device, file, dest.to_str().unwrap()];
    cli(&args, true);
    assert_eq!(fs::read(&dest).unwrap(), b"Fixture phone");
    cli(&args, false);
    for wrong in [
        "other-device/file".to_string(),
        format!("{device}/../outside"),
        format!("{device}/Shared storage/link"),
    ] {
        cli(
            &[
                "portable-save",
                "mtp",
                device,
                &wrong,
                tmp.path().join("bad").to_str().unwrap(),
            ],
            false,
        );
    }
    assert!(!tmp.path().join("bad").exists());
}
