#![cfg(unix)]

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use serde_json::Value;
use sha2::{Digest, Sha256};

const PNG: &[u8] = include_bytes!("../desktop/assets/demo.png");

fn adler(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    b << 16 | a
}

#[test]
fn direct_gallery_preserves_preview_and_scopes_sources() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let phone = root.path().join("phone");
    let output = root.path().join("output");
    fs::create_dir(&output)?;
    let directory = phone.join("Android/data/com.coloros.gallery3d/cache");
    fs::create_dir_all(&directory)?;
    let region_path = "Android/data/com.coloros.gallery3d/cache/imgcache.0";
    let adb = root.path().join("adb");
    fs::write(
        &adb,
        r#"#!/usr/bin/env python3
import os,sys,subprocess,shutil
from pathlib import Path
a=sys.argv[1:]
assert a[:4] == ['-H','127.0.0.1','-P','48530']
a=a[4:]
if a==['devices','-l']:
    print('List of devices attached\nQA-PHONE device usb:3-1 model:QA')
    sys.exit(0)
assert a[:2] == ['-s','QA-PHONE']
root=Path(os.environ['OMNI_GALLERY_FIXTURE'])
if a[2]=='pull':
    file=root/a[3].removeprefix('/sdcard/')
    shutil.copyfile(file,a[4])
    if os.environ.get('GALLERY_CHANGE') and file.suffix=='.0':
        file.write_bytes(b'changed')
else:
    assert a[2]=='exec-out' and len(a)==4
    script=a[3].replace('/sdcard',str(root))
    if 'find ' in script:
        assert os.environ.get('OMNI_CACHE_LIST_QA')
        folder=root/'Pictures'/'QA'/'cache'
        for p in sorted(folder.iterdir()):
            sys.stdout.buffer.write(b'F./'+str(p.relative_to(root)).encode()+b'\x00')
        sys.stdout.buffer.write(b'\x00OK\x00')
        sys.exit(0)
    assert 'content ' not in script
    if not shutil.which('sha256sum'):
        script=script.replace('sha256sum', 'shasum -a 256')
    sys.exit(subprocess.run(['/bin/sh','-c',script]).returncode)
"#,
    )?;
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o700))?;
    let paths = std::env::join_paths(
        std::iter::once(root.path().to_owned())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let run = |relative: &str, changed: bool| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_omnirecovery"));
        c.env("PATH", &paths)
            .env("OMNI_GALLERY_FIXTURE", &phone)
            .env("OMNIRECOVERY_ADB_PORT", "48530");
        if changed {
            c.env("GALLERY_CHANGE", "1");
        }
        c.args(["recover-live-gallery-cache", "QA-PHONE", relative])
            .arg(&output)
            .output()
    };
    let mut region = 0xbd248510u32.to_le_bytes().to_vec();
    region.extend(72u64.to_le_bytes());
    region.extend(adler(PNG).to_le_bytes());
    region.extend(4u32.to_le_bytes());
    region.extend((PNG.len() as u32).to_le_bytes());
    region.extend(PNG);
    let mut index: Vec<_> = [0xb3273030u32, 1, 1024 * 1024, 0, 1, region.len() as u32, 3]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    index.extend(adler(&index).to_le_bytes());
    index.extend(72u64.to_le_bytes());
    index.extend(4u32.to_le_bytes());
    index.resize(56, 0);
    let inspect = |indexed: bool| -> io::Result<()> {
        let p = run(region_path, false)?;
        assert!(p.status.success(), "{}", String::from_utf8_lossy(&p.stderr));
        let v: Value = serde_json::from_slice(&p.stdout)?;
        assert_eq!(v["mode"], if indexed { "indexed" } else { "sequential" });
        assert_eq!(v["recovered"], 1);
        assert_eq!(v["partial"], false);
        assert_eq!(v["source_sha256"], hex::encode(Sha256::digest(&region)));
        assert_eq!(v["index_sha256"].is_string(), indexed);
        let meta: Value = serde_json::from_slice(&fs::read(v["manifest"].as_str().unwrap())?)?;
        assert_eq!(meta["phone_source"]["region_path"], region_path);
        let data = Path::new(v["manifest"].as_str().unwrap()).parent().unwrap();
        assert_eq!(
            fs::read(data.join(meta["records"][0]["file"].as_str().unwrap()))?,
            PNG
        );
        Ok(())
    };
    assert!(!run(region_path, false)?.status.success());
    fs::write(directory.join("imgcache.0"), &region)?;
    inspect(false)?;
    fs::write(directory.join("imgcache.idx"), &index)?;
    inspect(true)?;
    fs::write(directory.join("imgcache.idx"), b"bad index")?;
    assert!(!run(region_path, false)?.status.success());
    fs::remove_file(directory.join("imgcache.idx"))?;
    assert!(!run(region_path, true)?.status.success());
    for invalid in [
        "Android/data/com.example/files/imgcache.0",
        "Pictures/../DCIM/imgcache.1",
        "/data/data/app/cache/imgcache.0",
        "Pictures/imgcache.idx",
    ] {
        assert!(!run(invalid, false)?.status.success());
    }
    assert_eq!(fs::read_dir(&output)?.count(), 2);
    let cache = phone.join("Pictures/QA/cache");
    fs::create_dir_all(&cache)?;
    fs::write(cache.join("imgcache.0"), b"damaged region")?;
    let mut slot = vec![1];
    slot.extend(1u64.to_be_bytes());
    slot.extend((PNG.len() as u32).to_be_bytes());
    slot.extend(PNG);
    fs::write(cache.join(".thumbdata3-123"), slot)?;
    let wav = include_bytes!("../desktop/assets/demo.wav");
    for name in ["retained", "duplicate"] {
        fs::write(cache.join(name), wav)?;
    }
    fs::write(cache.join("broken"), b"bad")?;
    for (mode, expected) in [("inventory", 0), ("first", 1), ("all", 2)] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_omnirecovery"));
        cmd.env("PATH", &paths)
            .env("OMNI_CACHE_LIST_QA", "1")
            .env("OMNI_GALLERY_FIXTURE", &phone)
            .env("OMNIRECOVERY_ADB_PORT", "48530")
            .args([
                "recover-android-caches",
                "QA-PHONE",
                "--folder",
                "Pictures/QA/cache",
            ]);
        if mode != "inventory" {
            cmd.arg("--destination").arg(&output);
        }
        if mode == "first" {
            cmd.arg("--first-success");
        }
        let result = cmd.output()?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let report: Value = serde_json::from_slice(&result.stdout)?;
        assert_eq!(report["saved"], expected, "{report}");
        if mode == "inventory" {
            assert!(report["output"].is_null());
            continue;
        }
        assert_eq!(report["partial"], true);
        assert_eq!(
            report["methods"][2]["attempted"],
            if mode == "first" { 0 } else { 3 }
        );
        if mode == "all" {
            let file = format!("{:x}.wav", Sha256::digest(wav));
            assert_eq!(
                fs::read(Path::new(report["output"].as_str().unwrap()).join(file))?,
                wav
            );
        }
    }
    Ok(())
}
