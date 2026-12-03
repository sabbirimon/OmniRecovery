//! The trusted signing key and repository are compiled into the desktop app.
use super::*;
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    process::{Command, Stdio},
};

const INSTALLED: &str = include_str!("../release-tag.txt");
const PUBLIC_KEY: &[u8; 32] = include_bytes!("../assets/update-public-key.bin");
const RELEASES: &str = "https://api.github.com/repos/sabbirimon/OmniRecovery/releases?per_page=30";
const REPO: &str = "https://github.com/sabbirimon/OmniRecovery/releases/download";
static UPDATE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}
#[derive(Deserialize)]
struct Manifest {
    tag: String,
    packages: HashMap<String, Package>,
}
#[derive(Clone, Deserialize)]
struct Package {
    name: String,
    bytes: u64,
    sha256: String,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
}

fn version(tag: &str) -> Option<[u32; 4]> {
    let raw = tag.strip_prefix('v')?;
    let (release, revision) = raw.split_once("-r").unwrap_or((raw, "0"));
    let mut v = release.split('.');
    let parts = [v.next()?, v.next()?, v.next()?, revision];
    if v.next().is_some()
        || parts
            .iter()
            .any(|n| n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    Some([
        parts[0].parse().ok()?,
        parts[1].parse().ok()?,
        parts[2].parse().ok()?,
        parts[3].parse().ok()?,
    ])
}

fn platform() -> Result<(&'static str, &'static str), String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64" | "x86_64") => Ok(("macos", "-macos-universal.pkg")),
        ("windows", "x86_64") => Ok(("windows", "-windows-setup-x64.exe")),
        ("linux", "x86_64") => Ok(("linux", "-linux-amd64.deb")),
        _ => Err("There is no desktop update package for this architecture.".into()),
    }
}

fn checked_manifest(bytes: &[u8], tag: &str, key: &[u8; 32]) -> Result<Package, String> {
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(error)?;
    let payload = STANDARD.decode(envelope.payload).map_err(error)?;
    let signature = Signature::from_slice(&STANDARD.decode(envelope.signature).map_err(error)?)
        .map_err(error)?;
    VerifyingKey::from_bytes(key)
        .map_err(error)?
        .verify_strict(&payload, &signature)
        .map_err(|_| "Update signature verification failed.")?;
    let manifest: Manifest = serde_json::from_slice(&payload).map_err(error)?;
    if manifest.tag != tag || version(tag).is_none() {
        return Err("Update manifest tag mismatch.".into());
    }
    let (os, suffix) = platform()?;
    let package = manifest
        .packages
        .get(os)
        .ok_or("No installer for this platform.")?;
    if !package.name.starts_with("OmniRecovery-")
        || !package.name.ends_with(suffix)
        || !package
            .name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
        || !(1..=1024 * 1024 * 1024).contains(&package.bytes)
        || package.sha256.len() != 64
        || !package.sha256.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err("Invalid signed installer description.".into());
    }
    Ok(package.clone())
}

fn download(url: &str, file: &std::fs::File, limit: u64, seconds: u64) -> Result<(), String> {
    #[cfg(windows)]
    let curl =
        PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows directory unavailable.")?)
            .join("System32/curl.exe");
    #[cfg(not(windows))]
    let curl = PathBuf::from("/usr/bin/curl");
    let mut command = Command::new(curl);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let status = command
        .args([
            "--disable",
            "--fail",
            "--silent",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--user-agent",
            "OmniRecovery-Updater",
            "--connect-timeout",
            "15",
            "--max-time",
            &seconds.to_string(),
            "--max-filesize",
            &limit.to_string(),
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::from(file.try_clone().map_err(error)?))
        .stderr(Stdio::null())
        .status()
        .map_err(error)?;
    if !status.success() || file.metadata().map_err(error)?.len() > limit {
        return Err("Update download failed. Check the network connection and try again.".into());
    }
    Ok(())
}
fn fetch(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    use std::io::Seek;
    let mut file = tempfile::tempfile().map_err(error)?;
    download(url, &file, limit, 35)?;
    file.rewind().map_err(error)?;
    let mut data = Vec::new();
    file.take(limit + 1).read_to_end(&mut data).map_err(error)?;
    Ok(data)
}
fn verify_package(path: &Path, package: &Package) -> Result<(), String> {
    let mut file = fs::File::open(path).map_err(error)?;
    if file.metadata().map_err(error)?.len() != package.bytes {
        return Err("Installer length mismatch.".into());
    }
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash).map_err(error)?;
    if !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(&package.sha256) {
        return Err("Installer SHA-256 mismatch.".into());
    }
    Ok(())
}
fn stage(cache: &Path, tag: &str, package: &Package) -> Result<PathBuf, String> {
    let folder = cache.join("updates").join(tag);
    fs::create_dir_all(&folder).map_err(error)?;
    let path = folder.join(&package.name);
    if path.exists() && verify_package(&path, package).is_ok() {
        return Ok(path);
    }
    let temp = tempfile::NamedTempFile::new_in(&folder).map_err(error)?;
    download(
        &format!("{REPO}/{tag}/{}", package.name),
        temp.as_file(),
        package.bytes,
        1800,
    )?;
    verify_package(temp.path(), package)?;
    temp.persist(&path).map_err(error)?;
    Ok(path)
}
fn open_installer(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    let mut cmd = Command::new(path);
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(path);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("/usr/bin/open");
        c.arg(path);
        c
    };
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(error)?;
    Ok(())
}
#[tauri::command]
pub(super) async fn desktop_update(
    app: AppHandle,
    action: String,
    expected_tag: Option<String>,
) -> Result<Value, String> {
    let cache = app.path().app_cache_dir().map_err(error)?;
    work(move || {
        let _lock = UPDATE_LOCK
            .try_lock()
            .map_err(|_| "Another update check or download is running.")?;
        if !matches!(action.as_str(), "check" | "download" | "install") {
            return Err("Unknown update action.".into());
        }
        let releases: Vec<Release> =
            serde_json::from_slice(&fetch(RELEASES, 8 * 1024 * 1024)?).map_err(error)?;
        let installed = INSTALLED.trim();
        let newest = releases
            .iter()
            .filter(|r| !r.draft && r.assets.iter().any(|a| a.name == "desktop-update.json"))
            .filter_map(|r| Some((version(&r.tag_name)?, r)))
            .max_by_key(|(v, _)| *v);
        let Some((ver, release)) = newest else {
            return Ok(serde_json::json!({"installed":installed,"state":"no_feed"}));
        };
        if ver <= version(installed).ok_or("Invalid installed release tag.")? {
            return Ok(serde_json::json!({"installed":installed,"state":"current"}));
        }
        let tag = &release.tag_name;
        let package = checked_manifest(
            &fetch(&format!("{REPO}/{tag}/desktop-update.json"), 64 * 1024)?,
            tag,
            PUBLIC_KEY,
        )?;
        if !release.assets.iter().any(|a| a.name == package.name) {
            return Err("Signed installer is missing from the release.".into());
        }
        let state = if action == "check" {
            "available"
        } else {
            if expected_tag.as_deref() != Some(tag.as_str()) {
                return Err("The available release changed. Check for updates again.".into());
            }
            let path = stage(&cache, tag, &package)?;
            if action == "install" {
                open_installer(&path)?;
                "opened"
            } else {
                "downloaded"
            }
        };
        Ok(serde_json::json!({"installed":installed,"tag":tag,"bytes":package.bytes,"state":state}))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn update_tags_are_compared_numerically() {
        assert!(version("v0.3.17-r12") > version("v0.3.17-r9"));
        assert!(version("v0.4.0") > version("v0.3.17-r12"));
        for bad in ["main", "v1.2", "v1.2.3/evil", "v1.2.3-r", "v1.2.3.4"] {
            assert_eq!(version(bad), None);
        }
    }

    #[test]
    fn validates_the_signed_release_and_installer_content() {
        let key = SigningKey::from_bytes(&[42u8; 32]);
        let (os, suffix) = platform().unwrap();
        let tag = "v9.0.0-r1";
        let content = b"installer fixture";
        let payload=serde_json::to_vec(&serde_json::json!({"tag":tag,"packages":{(os):{
            "name":format!("OmniRecovery-r1{suffix}"),"bytes":content.len(),"sha256":format!("{:x}",Sha256::digest(content))
        }}})).unwrap();
        let envelope=serde_json::to_vec(&serde_json::json!({"payload":STANDARD.encode(&payload),"signature":STANDARD.encode(key.sign(&payload).to_bytes())})).unwrap();
        let public = key.verifying_key().to_bytes();
        let package = checked_manifest(&envelope, tag, &public).unwrap();
        assert!(checked_manifest(&envelope, "v9.0.0-r2", &public).is_err());
        assert!(checked_manifest(&envelope, tag, PUBLIC_KEY).is_err());
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("fixture");
        fs::write(&file, content).unwrap();
        verify_package(&file, &package).unwrap();
        fs::write(&file, b"installer altered").unwrap();
        assert!(verify_package(&file, &package).is_err());
    }
}
