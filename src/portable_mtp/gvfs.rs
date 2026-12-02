//! Linux desktops expose mounted MTP devices through the per-user GVfs FUSE mount.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Component, PathBuf},
};

fn gvfs_root() -> PathBuf {
    // GVfs uses the real uid, even when the app inherits a custom XDG_RUNTIME_DIR.
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })))
        .join("gvfs")
}
fn roots() -> io::Result<Vec<(PortableDevice, PathBuf)>> {
    let mut roots = Vec::new();
    let items = match fs::read_dir(gvfs_root()) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(roots),
        Err(e) => return Err(e),
    };
    for item in items {
        let item = item?;
        let native = item.file_name();
        let Some(host) = native.to_str().and_then(|n| n.strip_prefix("mtp:host=")) else {
            continue;
        };
        if !item.file_type()?.is_dir() {
            continue;
        }
        let id = format!("gvfs-{}", hex::encode(Sha256::digest(host.as_bytes())));
        roots.push((
            PortableDevice {
                id,
                name: host.replace('_', " "),
            },
            item.path(),
        ));
    }
    Ok(roots)
}
pub fn devices() -> io::Result<Vec<PortableDevice>> {
    Ok(roots()?.into_iter().map(|(d, _)| d).collect())
}
fn resolve(device: &str, id: &str) -> io::Result<(PathBuf, PathBuf)> {
    let (_, root) = roots()?
        .into_iter()
        .find(|(d, _)| d.id == device)
        .ok_or_else(|| invalid("selected file-transfer phone disconnected"))?;
    let root = root.canonicalize()?;
    if id.is_empty() {
        return Ok((root.clone(), root));
    }
    let relative = id
        .strip_prefix(device)
        .and_then(|s| s.strip_prefix('/'))
        .ok_or_else(|| invalid("file belongs to another phone"))?;
    let mut path = root.clone();
    for part in Path::new(relative).components() {
        let Component::Normal(name) = part else {
            return Err(invalid("invalid MTP path"));
        };
        path.push(name);
        if fs::symlink_metadata(&path)?.is_symlink() {
            return Err(invalid("links are outside the file-transfer scope"));
        }
    }
    Ok((root, path))
}
pub fn list(device: &str, id: &str) -> io::Result<Vec<PortableEntry>> {
    let (root, path) = resolve(device, id)?;
    let mut rows = Vec::new();
    for item in fs::read_dir(path)? {
        let item = item?;
        let kind = item.file_type()?;
        if !(kind.is_dir() || kind.is_file()) {
            continue;
        }
        let p = item.path();
        let rel = p
            .strip_prefix(&root)
            .map_err(|_| invalid("invalid MTP path"))?
            .to_str()
            .ok_or_else(|| invalid("invalid file name encoding"))?;
        rows.push(PortableEntry {
            id: format!("{device}/{rel}"),
            name: item.file_name().to_string_lossy().into_owned(),
            is_dir: kind.is_dir(),
            size: if kind.is_file() {
                Some(item.metadata()?.len())
            } else {
                None
            },
        });
    }
    Ok(rows)
}
pub fn read(device: &str, id: &str, out: &mut File) -> io::Result<u64> {
    let (_, path) = resolve(device, id)?;
    let mut source = crate::source::open_image(&path)?;
    let size = source.metadata()?.len();
    io::copy(&mut source, out)?;
    Ok(size)
}
