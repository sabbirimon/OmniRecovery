#!/usr/bin/env python3
"""Verify and export a physical byte range from a previously acquired raw dump."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import tempfile

CHUNK = 1024 * 1024


def identity(st):
    return st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns, st.st_ctime_ns


def export(source, parent, offset, length):
    before = source.lstat()
    if not stat.S_ISREG(before.st_mode) or source.is_symlink():
        raise ValueError("Select a regular raw disk image or memory dump")
    if offset < 0 or length <= 0 or offset + length > before.st_size:
        raise ValueError("The requested byte range lies outside the source")
    parent = parent.resolve(strict=True)
    private = Path(tempfile.mkdtemp(prefix=".OmniRecovery-range-", dir=parent))
    try:
        payload = private / "range.bin"
        full = hashlib.sha256()
        segment = hashlib.sha256()
        flags = os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NOFOLLOW", 0)
        with os.fdopen(os.open(source, flags), "rb") as src, payload.open("xb") as dst:
            if identity(os.fstat(src.fileno())) != identity(before):
                raise ValueError("Source changed before reading")
            position = 0
            while chunk := src.read(CHUNK):
                full.update(chunk)
                start = max(position, offset)
                end = min(position + len(chunk), offset + length)
                if start < end:
                    portion = memoryview(chunk)[start - position:end - position]
                    dst.write(portion)
                    segment.update(portion)
                position += len(chunk)
            dst.flush()
            os.fsync(dst.fileno())
            if (position != before.st_size or identity(os.fstat(src.fileno())) != identity(before)
                    or identity(source.lstat()) != identity(before)):
                raise ValueError("Source changed during reading")
        with payload.open("rb") as saved:
            readback = hashlib.sha256()
            while chunk := saved.read(CHUNK):
                readback.update(chunk)
        if payload.stat().st_size != length or readback.digest() != segment.digest():
            raise ValueError("Saved range failed verification")
        record = {"source": str(source.resolve()), "source_bytes": before.st_size,
                  "source_sha256": full.hexdigest(), "offset_bytes": offset, "length_bytes": length,
                  "range_sha256": segment.hexdigest(), "readback_verified": True}
        (private / "manifest.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
        # Each run owns a fresh directory; successes and partial runs have distinct names.
        final = private.with_name(private.name[1:])
        if final.exists():
            raise FileExistsError(final)
        private.rename(final)
        return final
    finally:
        if private.exists():
            shutil.rmtree(private)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="Raw disk, acquired phone storage or memory dump")
    parser.add_argument("output_directory", type=Path, help="Existing directory for verified output")
    parser.add_argument("--offset", required=True, type=lambda v: int(v, 0), help="Byte offset (decimal or 0x hex)")
    parser.add_argument("--length", required=True, type=lambda v: int(v, 0), help="Exact byte length")
    args = parser.parse_args()
    try:
        print(export(args.source, args.output_directory, args.offset, args.length))
    except (OSError, ValueError) as exc:
        parser.exit(1, f"Extraction failed: {exc}\n")
