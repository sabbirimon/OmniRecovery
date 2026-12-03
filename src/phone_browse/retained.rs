//! Try cache formats in order on files already listed by this phone's authorized transport.
use super::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

const METHODS: [&str; 3] = ["gallery2", "thumbdata_v3", "standalone_media"];
const LIMIT: usize = 32 * 1024 * 1024;

pub(super) fn method(path: &str) -> Option<&'static str> {
    let (dir, name) = path.rsplit_once('/')?;
    if !media_copies::allowed_scope(dir) {
        return None;
    }
    if name.rsplit_once('.').is_some_and(|(base, n)| {
        matches!(base, "imgcache" | "screennailcache" | "tilecache") && matches!(n, "0" | "1")
    }) && live_gallery::permitted(path)
    {
        return Some(METHODS[0]);
    }
    if name
        .strip_prefix(".thumbdata3-")
        .is_some_and(|n| n.parse::<i32>().is_ok_and(|v| v.to_string() == n))
    {
        return Some(METHODS[1]);
    }
    let lost = dir
        .split('/')
        .any(|part| part.eq_ignore_ascii_case("LOST.DIR"));
    (lost
        || media_copies::opaque_cache_object(path)
        || thumbnail_candidate(path)
        || (matches!(media_copies::source(path), "app_cache" | "thumbnail_cache")
            && media_copies::media(path)))
    .then_some(METHODS[2])
}

pub struct CacheRun {
    pub report: Value,
    pub captures: Vec<(PathBuf, usize)>,
    pub files: Vec<(PathBuf, String)>,
    pub saved: usize,
}

pub fn recover_cache_candidates(
    transport: Transport,
    id: &str,
    listing: &LivePhoneFiles,
    destination: Option<&Path>,
    first: bool,
) -> io::Result<CacheRun> {
    let mut run = CacheRun {
        report: Value::Null,
        captures: vec![],
        files: vec![],
        saved: 0,
    };
    let mut observations = Vec::new();
    let mut partial = listing.partial;
    let mut matches = 0;
    let mut exhausted = false;
    let mut attempts = Vec::new();
    for engine in METHODS {
        let paths: Vec<_> = listing
            .entries
            .iter()
            .filter(|e| method(&e.path) == Some(engine))
            .collect();
        matches += paths.len();
        let mut tried = 0;
        let before = run.saved;
        let limit = if engine == "standalone_media" { 128 } else { 8 };
        for entry in paths.iter().take(limit) {
            let Some(dest) = destination else {
                break;
            };
            if first && run.saved > 0 {
                break;
            }
            tried += 1;
            let path = &entry.path;
            let result =
                recover_source(&mut run, engine, transport, id, &listing.volume, path, dest);
            let outcome = result.unwrap_or_else(|err| {
                partial = true;
                json!({"saved":0,"error":err.to_string()})
            });
            partial |= outcome["partial"] == true;
            observations.push(json!({"method":engine,"source":path,"outcome":outcome}));
        }
        if destination.is_some() && tried == limit && tried < paths.len() {
            exhausted = true;
        }
        let status = if paths.is_empty() {
            "no_candidates"
        } else if destination.is_none() {
            "inventory_only"
        } else if first && tried < paths.len() && run.saved > 0 {
            "stopped_after_success"
        } else if tried < paths.len() {
            "limited"
        } else {
            "finished"
        };
        attempts.push(json!({"status":status,"method":engine,"candidates":paths.len(),"attempted":tried,"saved":run.saved-before}));
    }
    run.report = json!({"volume":listing.volume,"matches":matches,"saved":run.saved,"partial":partial||exhausted,"candidate_limit_reached":exhausted,"methods":attempts,"observations":observations,"stop_after_first_success":first,"interpretation":"Cached previews and retained media. Original identity and deletion status require independent evidence."});
    Ok(run)
}

fn recover_source(
    run: &mut CacheRun,
    engine: &str,
    transport: Transport,
    id: &str,
    volume: &str,
    path: &str,
    dest: &Path,
) -> io::Result<Value> {
    if engine == "gallery2" || engine == "thumbdata_v3" {
        let info = if engine == "gallery2" {
            if volume != "internal" {
                return Err(invalid(
                    "Live Gallery2 capture supports internal shared storage.",
                ));
            }
            recover_live_gallery_cache(transport, id, path, dest, |_, _, _| {})?
        } else {
            let scratch = tempfile::tempdir_in(dest)?;
            let local = scratch.path().join(path.rsplit('/').next().unwrap());
            let bytes = read_phone_preview_bytes(transport, id, volume, path, LIMIT)?;
            fs::write(&local, bytes)?;
            crate::thumbdata::recover_thumbdata_v3(&local, dest, |_, _, _| {})?
        };
        let count = info["recovered"].as_u64().unwrap_or(0) as usize;
        let output = PathBuf::from(
            info["output"]
                .as_str()
                .ok_or_else(|| invalid("Missing cache capture"))?,
        );
        crate::verify_acquisition(&output)?;
        run.saved += count;

        let detail = json!({"saved":count,"capture":output.file_name(),"source_sha256":info["source_sha256"],"partial":info["partial"]});
        run.captures.push((output, count));
        return Ok(detail);
    }
    let bytes = read_phone_preview_bytes(transport, id, volume, path, LIMIT)?;
    let mut tmp = tempfile::tempfile_in(dest)?;
    tmp.write_all(&bytes)?;
    let Some(ext) = crate::phone_media::cache_objects::validate(&mut tmp, bytes.len() as u64)?
    else {
        return Ok(json!({"saved":0,"status":"unrecognized_or_incomplete"}));
    };
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let name = format!("{hash}.{ext}");
    let output = dest.join(&name);
    if run.files.iter().any(|(p, _)| p == &output) {
        return Ok(json!({"saved":0,"duplicate":name,"sha256":hash}));
    }
    crate::write_verified_new(&output, &bytes, &hash)?;
    run.files.push((output, hash.clone()));
    run.saved += 1;
    Ok(json!({"saved":1,"file":name,"sha256":hash}))
}
