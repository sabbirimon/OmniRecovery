//! Bounded, two-extent PNG reassembly from sector-aligned raw images.
//! An intact chunk boundary anchors a displaced suffix. A damaged IDAT's stored
//! CRC locates the join without decoding every possible sector combination.
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use crc32fast::Hasher;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::media::{MAX_CANDIDATE_BYTES, MediaType};
use crate::source::{invalid, open_image, same_file_state};

const SECTOR: usize = 512;
const MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
const END: &[u8] = b"\0\0\0\0IEND\xaeB\x60\x82";

#[derive(Clone, Copy, Serialize)]
pub struct FragmentBounds {
    pub sector_bytes: usize,
    pub max_image_scan_bytes: u64,
    pub max_png_bytes: usize,
    pub max_jump_bytes: usize,
    pub max_headers: usize,
    pub max_work_bytes: u64,
    pub max_pairs: usize,
    pub max_decode_pixels: u64,
}

impl Default for FragmentBounds {
    fn default() -> Self {
        Self {
            sector_bytes: SECTOR,
            max_image_scan_bytes: 8 << 30,
            max_png_bytes: MAX_CANDIDATE_BYTES,
            max_jump_bytes: 2 << 20,
            max_headers: 4096,
            max_work_bytes: 1 << 30,
            max_pairs: 200_000,
            max_decode_pixels: 128_000_000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct FragmentExtent {
    pub offset: u64,
    pub length: u64,
}

#[derive(Debug, Serialize)]
pub struct FragmentedPng {
    pub bytes: u64,
    pub sha256: String,
    pub extents: [FragmentExtent; 2],
}

#[derive(Serialize)]
pub struct FragmentedPngReport {
    pub items: Vec<FragmentedPng>,
    pub partial: bool,
    pub ambiguous: usize,
    pub bytes_examined: u64,
    pub sectors_examined: u64,
    pub candidate_pairs: usize,
    pub decode_pixels: u64,
    pub work_bytes: u64,
    pub bounds: FragmentBounds,
}

#[derive(Debug)]
struct Limit;

impl FragmentedPngReport {
    fn charge(&mut self, bytes: usize) -> Result<(), Limit> {
        if self.work_bytes + bytes as u64 > self.bounds.max_work_bytes {
            return Err(Limit);
        }
        self.work_bytes += bytes as u64;
        Ok(())
    }
    fn charge_pixels(&mut self, ihdr_dimensions: &[u8]) -> Result<(), Limit> {
        let width = u32::from_be_bytes(ihdr_dimensions[..4].try_into().expect("PNG width"));
        let height = u32::from_be_bytes(ihdr_dimensions[4..].try_into().expect("PNG height"));
        let pixels = u64::from(width) * u64::from(height);
        if pixels > self.bounds.max_decode_pixels - self.decode_pixels {
            return Err(Limit);
        }
        self.decode_pixels += pixels;
        Ok(())
    }

    fn pair(&mut self) -> Result<(), Limit> {
        if self.candidate_pairs >= self.bounds.max_pairs {
            return Err(Limit);
        }
        self.candidate_pairs += 1;
        Ok(())
    }
}

struct Chunk<'a> {
    kind: &'a [u8],
    crc_at: usize,
    end: usize,
}

fn chunk(data: &[u8], at: usize) -> Option<Chunk<'_>> {
    let header = data.get(at..at.checked_add(8)?)?;
    let length = u32::from_be_bytes(header[..4].try_into().ok()?) as usize;
    let kind = &header[4..];
    if length > MAX_CANDIDATE_BYTES
        || !kind.iter().all(u8::is_ascii_alphabetic)
        || !kind[2].is_ascii_uppercase()
    {
        return None;
    }
    let crc_at = at + 8 + length;
    Some(Chunk {
        kind,
        crc_at,
        end: crc_at + 4,
    })
}

fn valid_crc(
    data: &[u8],
    at: usize,
    c: &Chunk<'_>,
    report: &mut FragmentedPngReport,
) -> Result<bool, Limit> {
    let Some(crc) = data.get(c.crc_at..c.end) else {
        return Ok(false);
    };
    report.charge(c.crc_at - at - 4)?;
    Ok(crc32fast::hash(&data[at + 4..c.crc_at]).to_be_bytes() == crc)
}

// Returns the first invalid chunk, or the exclusive end of an intact PNG tail.
fn walk(
    data: &[u8],
    mut at: usize,
    limit: usize,
    report: &mut FragmentedPngReport,
) -> Result<Result<usize, usize>, Limit> {
    loop {
        let Some(c) = chunk(data, at) else {
            return Ok(Err(at));
        };
        if c.end > limit || !valid_crc(data, at, &c, report)? {
            return Ok(Err(at));
        }
        if c.kind == b"IEND" {
            return Ok(if c.end - at == 12 { Ok(c.end) } else { Err(at) });
        }
        at = c.end;
    }
}

enum Matches {
    None,
    One(FragmentedPng),
    Ambiguous,
}

struct Search<'a> {
    data: &'a [u8],
    base: u64,
    head: usize,
    report: &'a mut FragmentedPngReport,
    found: Matches,
}

impl Search<'_> {
    fn verify(&mut self, split: usize, resume: usize, end: usize) -> Result<(), Limit> {
        if split > self.data.len()
            || split <= self.head
            || resume >= end
            || (resume < split && end > self.head)
            || resume == split
        {
            return Ok(());
        }
        let length = split - self.head + end - resume;
        if length > self.report.bounds.max_png_bytes || matches!(self.found, Matches::Ambiguous) {
            return Ok(());
        }
        self.report.charge(length)?;
        self.report
            .charge_pixels(&self.data[self.head + 16..self.head + 24])?;
        let mut bytes = Vec::with_capacity(length);
        bytes.extend_from_slice(&self.data[self.head..split]);
        bytes.extend_from_slice(&self.data[resume..end]);
        // The shared validator checks every chunk CRC, IHDR, IDAT and IEND,
        // resource limits and an actual full pixel decode.
        let Ok(decoded) = MediaType::Png.validate(&bytes[..]) else {
            return Ok(());
        };
        if decoded.bytes.len() != length {
            return Ok(());
        }
        let item = FragmentedPng {
            bytes: length as u64,
            sha256: hex::encode(Sha256::digest(&bytes)),
            extents: [
                FragmentExtent {
                    offset: self.base + self.head as u64,
                    length: (split - self.head) as u64,
                },
                FragmentExtent {
                    offset: self.base + resume as u64,
                    length: (end - resume) as u64,
                },
            ],
        };
        self.found = match &self.found {
            Matches::None => Matches::One(item),
            Matches::One(old) if old.extents == item.extents => return Ok(()),
            // Even identical bytes at different physical joins have uncertain provenance.
            _ => Matches::Ambiguous,
        };
        Ok(())
    }

    // Search IDAT payload splits. Prefix and suffix checkpoints make each
    // candidate CRC an incremental combination instead of an entire IDAT reread.
    fn inside_idat(
        &mut self,
        c: &Chunk<'_>,
        prefix: &[(usize, Hasher)],
        shift: isize,
        end: usize,
    ) -> Result<(), Limit> {
        let Some(crc_at) = c.crc_at.checked_add_signed(shift) else {
            return Ok(());
        };
        let Some(stored) = self.data.get(crc_at..crc_at + 4) else {
            return Ok(());
        };
        let expected = u32::from_be_bytes(stored.try_into().expect("four-byte PNG CRC"));
        let mut right = Hasher::new();
        let mut previous = crc_at;
        for (split, left) in prefix.iter().rev() {
            let Some(resume) = split.checked_add_signed(shift) else {
                break;
            };
            if resume >= end || (resume < *split && end > self.head) {
                continue;
            }
            self.report.pair()?;
            self.report.charge(previous - resume)?;
            let mut segment = Hasher::new();
            segment.update(&self.data[resume..previous]);
            segment.combine(&right);
            right = segment;
            previous = resume;
            let mut joined = left.clone();
            joined.combine(&right);
            if joined.finalize() == expected {
                self.verify(*split, resume, end)?;
                if matches!(self.found, Matches::Ambiguous) {
                    break;
                }
            }
        }
        // A sector can also bisect the stored four-byte CRC itself.
        let split = c.crc_at.div_ceil(SECTOR) * SECTOR;
        if split > c.crc_at && split < c.end {
            if let Some(resume) = split.checked_add_signed(shift) {
                self.report.pair()?;
                self.verify(split, resume, end)?;
            }
        }
        Ok(())
    }

    fn run(&mut self) -> Result<(), Limit> {
        let head = self.head;
        let limit = (head + self.report.bounds.max_png_bytes).min(self.data.len());
        let Some(ihdr) = chunk(self.data, head + 8) else {
            return Ok(());
        };
        if ihdr.kind != b"IHDR"
            || ihdr.end != head + 33
            || !valid_crc(self.data, head + 8, &ihdr, self.report)?
        {
            return Ok(());
        }
        let failed = match walk(self.data, ihdr.end, limit, self.report)? {
            Ok(_) => return Ok(()), // Includes files that already have a contiguous intact chain.
            Err(at) => at,
        };
        let damaged = chunk(self.data, failed)
            .filter(|c| c.kind == b"IDAT" && c.end <= head + self.report.bounds.max_png_bytes);
        let mut cuts = Vec::new();
        if let Some(c) = &damaged {
            let mut left = Hasher::new();
            let mut previous = failed + 4;
            for split in ((failed + 8).div_ceil(SECTOR) * SECTOR..=c.crc_at.min(self.data.len()))
                .step_by(SECTOR)
            {
                self.report.charge(split - previous)?;
                left.update(&self.data[previous..split]);
                previous = split;
                cuts.push((split, left.clone()));
            }
        }
        let gap = self.report.bounds.max_jump_bytes as isize;
        for shift in (-gap..=gap).step_by(SECTOR) {
            if shift == 0 {
                continue;
            }
            if failed.is_multiple_of(SECTOR) {
                if let Some(resume) = failed.checked_add_signed(shift) {
                    if let Ok(end) = walk(
                        self.data,
                        resume,
                        self.data
                            .len()
                            .min(resume + self.report.bounds.max_png_bytes),
                        self.report,
                    )? {
                        self.report.pair()?;
                        self.verify(failed, resume, end)?;
                    }
                }
            }
            if let Some(c) = &damaged {
                if let Some(next) = c.end.checked_add_signed(shift) {
                    if let Ok(end) = walk(
                        self.data,
                        next,
                        self.data.len().min(next + self.report.bounds.max_png_bytes),
                        self.report,
                    )? {
                        self.inside_idat(c, &cuts, shift, end)?;
                    }
                }
            }
            if matches!(self.found, Matches::Ambiguous) {
                break;
            }
        }
        Ok(())
    }
}

fn scan_with_bounds(source: &Path, bounds: FragmentBounds) -> io::Result<FragmentedPngReport> {
    scan_with_progress(source, bounds, |_, _, _| {})
}

fn scan_with_progress(
    source: &Path,
    bounds: FragmentBounds,
    mut progress: impl FnMut(&'static str, u64, u64),
) -> io::Result<FragmentedPngReport> {
    let mut last = std::time::Instant::now();
    let mut source = open_image(source)?;
    let before = source.metadata()?;
    let extent = before.len().min(bounds.max_image_scan_bytes);
    let mut report = FragmentedPngReport {
        items: vec![],
        partial: extent < before.len(),
        ambiguous: 0,
        bytes_examined: 0,
        sectors_examined: 0,
        candidate_pairs: 0,
        decode_pixels: 0,
        work_bytes: 0,
        bounds,
    };
    let mut heads = vec![];
    let mut page = vec![0; 1024 * 1024];
    progress("bytes", 0, extent);
    'index: while report.bytes_examined < extent {
        let n = (extent - report.bytes_examined).min(page.len() as u64) as usize;
        source.read_exact(&mut page[..n])?;
        for at in (0..n).step_by(SECTOR) {
            if page[..n].get(at..at + 8) == Some(MAGIC) {
                if heads.len() == bounds.max_headers {
                    report.partial = true;
                    report.bytes_examined += (at + SECTOR).min(n) as u64;
                    break 'index;
                }
                heads.push(report.bytes_examined + at as u64);
            }
        }
        report.bytes_examined += n as u64;
        if last.elapsed() >= std::time::Duration::from_millis(200) {
            progress("bytes", report.bytes_examined, extent);
            last = std::time::Instant::now();
        }
    }
    progress("bytes", report.bytes_examined, extent);
    report.sectors_examined = report.bytes_examined.div_ceil(SECTOR as u64);
    // Keep adjacent headers in one bounded window whenever the entire search
    // neighborhood is still available. Repeated candidates cannot grow RAM.
    let mut window = Vec::new();
    let mut base = 0;
    let mut has_end = false;
    let total = heads.len() as u64;
    let mut checked = 0;
    progress("headers", 0, total);
    for head in heads {
        if last.elapsed() >= std::time::Duration::from_millis(200) {
            progress("headers", checked, total);
            last = std::time::Instant::now();
        }
        let left = head.saturating_sub(bounds.max_jump_bytes as u64);
        let right = extent.min(head + bounds.max_png_bytes as u64 + bounds.max_jump_bytes as u64);
        if window.is_empty() || left < base || right > base + window.len() as u64 {
            base = left;
            let end = extent.min(right + 2 * 1024 * 1024);
            let length = (end - base) as usize;
            if report.charge(length).is_err() {
                report.partial = true;
                break;
            }
            source.seek(SeekFrom::Start(base))?;
            window.resize(length, 0);
            source.read_exact(&mut window)?;
            has_end = memchr::memmem::find(&window, END).is_some();
        }
        let data = &window[..(right - base) as usize];
        if !has_end {
            checked += 1;
            continue;
        }
        let mut search = Search {
            data,
            base,
            head: (head - base) as usize,
            report: &mut report,
            found: Matches::None,
        };
        if search.run().is_err() {
            report.partial = true;
            break;
        }
        match search.found {
            Matches::None => {}
            Matches::One(item) => report.items.push(item),
            Matches::Ambiguous => report.ambiguous += 1,
        }
        checked += 1;
    }
    progress("headers", checked, total);
    if !same_file_state(&before, &source.metadata()?) {
        return Err(invalid("image changed during fragmented PNG scan"));
    }
    Ok(report)
}

/// Reassemble sector-aligned raw PNG extents in memory; the caller may copy and reverify the ranges.
pub fn reconstruct_fragmented_pngs(source: &Path) -> io::Result<FragmentedPngReport> {
    scan_with_bounds(source, FragmentBounds::default())
}

/// Report measured sector-index bytes, followed by examined PNG headers.
pub fn reconstruct_fragmented_pngs_with_progress(
    source: &Path,
    progress: impl FnMut(&'static str, u64, u64),
) -> io::Result<FragmentedPngReport> {
    scan_with_progress(source, FragmentBounds::default(), progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::ZlibEncoder};
    use std::io::Write;
    use tempfile::NamedTempFile;

    fn append_chunk(png: &mut Vec<u8>, kind: &[u8; 4], content: &[u8]) {
        png.extend_from_slice(&(content.len() as u32).to_be_bytes());
        let at = png.len();
        png.extend_from_slice(kind);
        png.extend_from_slice(content);
        let crc = crc32fast::hash(&png[at..]);
        png.extend_from_slice(&crc.to_be_bytes());
    }
    fn fixture(seed: u32, boundary: bool) -> Vec<u8> {
        let mut png = MAGIC.to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&64u32.to_be_bytes());
        ihdr.extend_from_slice(&32u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        append_chunk(&mut png, b"IHDR", &ihdr);
        if boundary {
            let mut text = vec![b'x'; SECTOR - png.len() - 12];
            text[..4].copy_from_slice(b"lab\0");
            append_chunk(&mut png, b"tEXt", &text);
        }
        let mut pixels = Vec::new();
        let mut rng = seed;
        for _ in 0..32 {
            pixels.push(0);
            for _ in 0..64 * 3 {
                rng ^= rng << 13;
                rng ^= rng >> 17;
                rng ^= rng << 5;
                pixels.push(rng as u8);
            }
        }
        let mut compressed = ZlibEncoder::new(Vec::new(), Compression::none());
        compressed.write_all(&pixels).unwrap();
        append_chunk(&mut png, b"IDAT", &compressed.finish().unwrap());
        png.extend_from_slice(END);
        png
    }
    fn image(buf: &[u8]) -> NamedTempFile {
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(buf).unwrap();
        file.flush().unwrap();
        file
    }
    fn layout(png: &[u8], head: usize, cut: usize, resume: usize) -> Vec<u8> {
        let mut bytes = vec![0x54; (resume + png.len() - cut).max(head + cut)];
        bytes[head..head + cut].copy_from_slice(&png[..cut]);
        bytes[resume..resume + png.len() - cut].copy_from_slice(&png[cut..]);
        bytes
    }
    #[test]
    fn interleaved_screenshot_recovers_exact_forward_and_backward_extents() {
        let png = fixture(41, false);
        for (head, cut, resume) in [(1024, 1536, 4096), (8192, 1024, 0)] {
            let bytes = layout(&png, head, cut, resume);
            let disk = image(&bytes);
            let r = reconstruct_fragmented_pngs(disk.path()).unwrap();
            assert!(!r.partial);
            assert_eq!(r.ambiguous, 0);
            assert_eq!(r.items.len(), 1);
            assert_eq!(
                r.items[0].extents,
                [
                    FragmentExtent {
                        offset: head as u64,
                        length: cut as u64
                    },
                    FragmentExtent {
                        offset: resume as u64,
                        length: (png.len() - cut) as u64
                    }
                ]
            );
            assert_eq!(r.items[0].sha256, hex::encode(Sha256::digest(&png)));
            assert_eq!(r.items[0].bytes, png.len() as u64);
            assert_eq!(std::fs::read(disk.path()).unwrap(), bytes);
        }
    }
    #[test]
    fn rejects_missing_altered_contiguous_and_nondecodable_screenshots() {
        let png = fixture(123, false);
        let mut corrupt = layout(&png, 0, 512, 1536);
        corrupt[1550] ^= 0x7f;
        let mut bad_zlib = png.clone();
        let chunk = chunk(&bad_zlib, 33).unwrap();
        let crc_at = chunk.crc_at;
        bad_zlib[41] = 0; // Invalid zlib header, with the IDAT checksum deliberately repaired.
        let crc = crc32fast::hash(&bad_zlib[37..crc_at]);
        bad_zlib[crc_at..crc_at + 4].copy_from_slice(&crc.to_be_bytes());
        for bytes in [
            png.clone(),
            png[..512].to_vec(),
            corrupt,
            layout(&bad_zlib, 0, 512, 1536),
        ] {
            let disk = image(&bytes);
            let r = reconstruct_fragmented_pngs(disk.path()).unwrap();
            assert!(r.items.is_empty());
        }
    }
    #[test]
    fn refuses_ambiguous_valid_suffixes_and_reports_global_limits() {
        let a = fixture(1, true);
        let b = fixture(2, true);
        let mut bytes = layout(&a, 0, SECTOR, 2 * SECTOR);
        let disk = image(&bytes);
        assert_eq!(
            reconstruct_fragmented_pngs(disk.path())
                .unwrap()
                .items
                .len(),
            1
        );
        bytes.resize(bytes.len().next_multiple_of(SECTOR) + SECTOR, 0x55);
        bytes.extend_from_slice(&b[SECTOR..]);
        let disk = image(&bytes);
        let r = reconstruct_fragmented_pngs(disk.path()).unwrap();
        assert!(r.items.is_empty());
        assert_eq!(r.ambiguous, 1);
        for bounds in [
            FragmentBounds {
                max_image_scan_bytes: 1024,
                ..Default::default()
            },
            FragmentBounds {
                max_work_bytes: 32,
                ..Default::default()
            },
            FragmentBounds {
                max_decode_pixels: 16,
                ..Default::default()
            },
            FragmentBounds {
                max_pairs: 1,
                ..Default::default()
            },
        ] {
            let r = scan_with_bounds(disk.path(), bounds).unwrap();
            assert!(r.partial);
            assert!(r.items.is_empty());
        }
    }
}
