//! Identify saved Android cache objects with misleading names. Only standalone objects
//! that pass the format checks are promoted to recovered media.
use super::*;
use crate::media::MediaType;
use std::io::{BufReader, Seek};

pub(super) fn candidate(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or_default();
    if ext.eq_ignore_ascii_case("cnt") || ext.eq_ignore_ascii_case("exo") {
        return true;
    }
    // Ignore unknown ordinary backup objects. Accept extensionless objects when
    // the chosen export is a cache directory or contains a recognized cache path.
    ext.is_empty()
        && path.components().any(|p| {
            let p = p.as_os_str().to_string_lossy().to_ascii_lowercase();
            matches!(
                p.as_str(),
                "cache" | "caches" | "pre_cache" | "picture" | ".thumbnails" | "app_cache"
            )
        })
}

pub(super) fn validate(file: &mut fs::File, length: u64) -> io::Result<Option<&'static str>> {
    if !(12..=128 * 1024 * 1024).contains(&length) {
        return Ok(None);
    }
    let mut header = [0; 12];
    file.rewind()?;
    file.read_exact(&mut header)?;
    file.rewind()?;
    if let Some(kind) = MediaType::detect(&header) {
        if length > kind.max_bytes() as u64 {
            return Ok(None);
        }
        return Ok(kind
            .validate(BufReader::new(file))
            .ok()
            .filter(|value| value.bytes.len() as u64 == length)
            .map(|_| kind.extension()));
    }
    if !header.starts_with(b"RIFF")
        || &header[8..] != b"WEBP"
        || u64::from(u32::from_le_bytes(header[4..8].try_into().unwrap())) + 8 != length
    {
        return Ok(None);
    }
    use image::{ImageDecoder, ImageFormat, ImageReader, Limits};
    let mut reader = ImageReader::with_format(BufReader::new(file), ImageFormat::WebP);
    let mut limits = Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let Ok(decoder) = reader.into_decoder() else {
        return Ok(None);
    };
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > 24_000_000 {
        return Ok(None);
    }
    Ok(image::DynamicImage::from_decoder(decoder)
        .ok()
        .map(|_| "webp"))
}
