"""Stage the pinned upstream Windows forensic distributions with their notices."""

import argparse
import hashlib
import io
from pathlib import Path, PurePosixPath
import shutil
import urllib.request
import zipfile

PACKAGES = (
    (
        "sleuthkit",
        "sleuthkit-4.15.0-win32",
        "https://github.com/sleuthkit/sleuthkit/releases/download/sleuthkit-4.15.0/sleuthkit-4.15.0-win32.zip",
        "c2ebab8105b893d97bd8ce35b88e01985e2a106efc97f03adf95840a631b20ce",
    ),
    (
        "testdisk",
        "testdisk-7.2",
        "https://www.cgsecurity.org/testdisk-7.2.win64.zip",
        "e97e203ce77b6b1a3a37d01beccf069dc6c4632b579ffbb82ae739cdda229f38",
    ),
)


def stage(destination, cached, folder, prefix, url, digest):
    if cached:
        data = cached.read_bytes()
    else:
        with urllib.request.urlopen(url, timeout=120) as response:
            data = response.read(64 * 1024 * 1024)
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Unexpected {folder} archive digest")
    root = destination / folder
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        for member in archive.infolist():
            path = PurePosixPath(member.filename)
            if path.parts[0] != prefix or ".." in path.parts or "\\" in member.filename:
                raise ValueError(f"Unexpected {folder} path")
            if member.is_dir():
                continue
            target = root.joinpath(*path.parts[1:])
            target.parent.mkdir(parents=True, exist_ok=True)
            with archive.open(member) as source, target.open("wb") as sink:
                shutil.copyfileobj(source, sink)
    (root / "upstream.txt").write_text(f"{url}\nSHA-256 {digest}\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--tsk-archive", type=Path)
    parser.add_argument("--testdisk-archive", type=Path)
    args = parser.parse_args()
    for package, cached in zip(PACKAGES, [args.tsk_archive, args.testdisk_archive]):
        stage(args.destination, cached, *package)
