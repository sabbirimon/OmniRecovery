use super::*;
use serde_json::json;
use sha2::{Digest, Sha256};

#[tauri::command]
pub(super) async fn preview_phone_file(
    state: State<'_, Shared>,
    index: usize,
) -> Result<Value, String> {
    let (transport, id, volume, path) = selected_phone_file(&state, index)?;
    work(move || from_phone(transport, &id, &volume, &path, None, None)).await
}

pub(super) fn from_phone(
    transport: omnirecovery::Transport,
    id: &str,
    volume: &str,
    path: &str,
    hash: Option<&str>,
    len: Option<u64>,
) -> Result<Value, String> {
    const LIMIT: usize = 16 * 1024 * 1024;
    if len.is_some_and(|n| n > LIMIT as u64) {
        return Err("Phone previews support files up to 16 MiB.".into());
    }
    let bytes = omnirecovery::read_phone_preview_bytes(transport, id, volume, path, LIMIT)
        .map_err(error)?;
    if len.is_some_and(|n| n != bytes.len() as u64)
        || hash.is_some_and(|h| !h.eq_ignore_ascii_case(&format!("{:x}", Sha256::digest(&bytes))))
    {
        return Err("The file has changed since the search. Refresh the results.".into());
    }
    let name = path.rsplit('/').next().unwrap_or("");
    let gallery = name.rsplit_once('.').is_some_and(|(base, n)| {
        matches!(base, "imgcache" | "screennailcache" | "tilecache") && matches!(n, "0" | "1")
    }) && volume == "internal";
    if gallery
        || name
            .strip_prefix(".thumbdata3-")
            .is_some_and(|n| n.parse::<i32>().is_ok())
    {
        let temp = tempfile::tempdir().map_err(error)?;
        let report = if gallery {
            let result = omnirecovery::recover_live_gallery_cache(
                transport,
                id,
                path,
                temp.path(),
                |_, _, _| {},
            )
            .map_err(error)?;
            if result["source_sha256"] != format!("{:x}", Sha256::digest(&bytes)) {
                return Err("Cache changed during preview.".into());
            }
            result
        } else {
            let input = temp.path().join(name);
            std::fs::write(&input, &bytes).map_err(error)?;
            omnirecovery::thumbdata::recover_thumbdata_v3(&input, temp.path(), |_, _, _| {})
                .map_err(error)?
        };
        let out = Path::new(report["output"].as_str().ok_or("Missing cache output")?);
        let inventory = omnirecovery::verify_acquisition(out).map_err(error)?;
        let mut images = Vec::new();
        for name in inventory
            .files
            .keys()
            .filter(|n| n.ends_with(".png") || n.ends_with(".jpg") || n.ends_with(".jpeg"))
            .take(4)
        {
            let raw = std::fs::read(out.join("data").join(name)).map_err(error)?;
            let image = omnirecovery::phone_image_thumbnail(raw).map_err(error)?;
            images.push(format!("data:image/png;base64,{}", STANDARD.encode(image)));
        }
        return Ok(
            json!({"kind":"gallery","images":images,"count":report["recovered"],"bytes":bytes.len()}),
        );
    }
    render(bytes)
}

fn render(bytes: Vec<u8>) -> Result<Value, String> {
    let len = bytes.len();
    if bytes.starts_with(b"SQLite format 3\0") {
        let metadata =
            omnirecovery::android_media_history::database_header_summary(&bytes).map_err(error)?;
        return Ok(json!({"kind":"text","text":metadata,"bytes":len}));
    }
    let mime = if (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
        || bytes.starts_with(b"BM")
        || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(&[255, 216, 255])
    {
        Some("image/png")
    } else if bytes.get(4..8) == Some(b"ftyp") {
        Some(match bytes.get(8..12) {
            Some(b"M4A " | b"M4B ") => "audio/mp4",
            Some(b"qt  ") => "video/quicktime",
            Some(b"isom" | b"mp42" | b"mp41" | b"avc1" | b"M4V ") => "video/mp4",
            _ => "",
        })
        .filter(|m| !m.is_empty())
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE") {
        Some("audio/wav")
    } else if bytes.starts_with(b"ID3")
        || bytes
            .get(..2)
            .is_some_and(|h| h[0] == 255 && matches!(h[1], 0xfb | 0xf3 | 0xf2))
    {
        Some("audio/mpeg")
    } else if bytes.starts_with(b"fLaC") {
        Some("audio/flac")
    } else {
        None
    };
    if let Some(mime) = mime {
        let data = if mime == "image/png" {
            omnirecovery::phone_image_thumbnail(bytes).map_err(error)?
        } else {
            bytes
        };
        return Ok(
            json!({"kind":mime.split('/').next(),"url":format!("data:{mime};base64,{}",STANDARD.encode(data)),"bytes":len}),
        );
    }
    if let Ok(value) = std::str::from_utf8(&bytes)
        && value
            .chars()
            .all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
    {
        return Ok(
            json!({"kind":"text","text":value.chars().take(65_536).collect::<String>(),"truncated":value.chars().nth(65_536).is_some(),"bytes":len}),
        );
    }
    Ok(
        json!({"kind":"hex","text":hex_rows(0,&bytes[..len.min(512)]),"truncated":len>512,"bytes":len}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn previews_media_by_content_and_renders_text_literally() {
        for (data, kind) in [
            (include_bytes!("../assets/demo.jpg").as_slice(), "image"),
            (include_bytes!("../assets/demo.png").as_slice(), "image"),
            (include_bytes!("../assets/demo.mp4").as_slice(), "video"),
            (include_bytes!("../assets/demo.wav").as_slice(), "audio"),
        ] {
            let view = render(data.to_vec()).unwrap();
            assert_eq!(view["kind"], kind);
            assert!(
                view["url"]
                    .as_str()
                    .unwrap()
                    .starts_with(&format!("data:{kind}/"))
            );
        }
        let text = render(b"<script>example</script>".to_vec()).unwrap();
        assert_eq!(text["kind"], "text");
        assert_eq!(text["text"], "<script>example</script>");
        assert_eq!(render(vec![0xa1; 600]).unwrap()["truncated"], true);
        assert!(render(b"SQLite format 3\x00short".to_vec()).is_err());
    }
}
