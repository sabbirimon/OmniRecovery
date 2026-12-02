"""Combine OmniRecovery and the four pinned macOS LEAPP images for offline use."""
import argparse
import hashlib
import json
import re
import subprocess
import tempfile
import urllib.request
import zipfile
from pathlib import Path

PARSER_VERSION = "2026.5.0"
RELEASES = [
    ("ALEAPP", "arm64", 58324916, "de3505f30a10d49b4ce90f496e7b0de347a02152ed0e1eb3e613f3f0e4b2268b"),
    ("iLEAPP", "arm64", 67314133, "1eb313cbe7a211c4770bb710178a6124dc2f2d42c8a81edd2d1d52fac92854c4"),
    ("ALEAPP", "x64", 61613942, "4a687895b57ea2ba6adbabe252f5164d3859b1c2da4cfaa8973d5719a280c75a"),
    ("iLEAPP", "x64", 69528952, "4bdbe85e9efe212dce35f443e4106c4378b734caa655cbc03a6422e1379b3e86"),
]
QUICKSTART = """OmniRecovery offline kit for macOS

Open the OmniRecovery universal disk image to use the desktop app and its bundled CLI.
For a saved Android or iOS export, choose Toolbox → Analyze phone export.

For the full ALEAPP or iLEAPP wizard, choose your Mac's folder under Mobile parsers.
In Apple menu → About This Mac, “Chip” indicates Apple Silicon and “Processor”
with Intel indicates an Intel Mac. Use only the folder for this Mac.
Open the ALEAPP disk image for Android, or the iLEAPP disk image for an iOS backup.
Copy the application into Applications, then open it in Finder.
Choose your local export or backup, select the artifact categories, and choose
a separate report folder. The upstream parser manages the files it produces.
The two parser applications include their own Python runtimes.

SHA256SUMS.txt lists all five disk images. From this folder, verify them with
shasum -a 256 -c SHA256SUMS.txt
Parser release URLs and digests are in releases.json. The disk images are the
unmodified upstream distributions with their original notices.
"""


def append_image(archive, source, name, expected_size, expected_digest=None):
    sha = hashlib.sha256()
    size = 0
    with archive.open(name, "w") as target:
        while block := source.read(1024 * 1024):
            size += len(block)
            if size > expected_size:
                raise ValueError(f"Unexpected size for {name}")
            target.write(block)
            sha.update(block)
    if size != expected_size or (expected_digest and sha.hexdigest() != expected_digest):
        raise ValueError(f"Release verification failed for {name}")
    return sha.hexdigest()


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("dmg", type=Path)
    args.add_argument("output", type=Path)
    args.add_argument("--cache", type=Path, help="Directory with original parser images")
    options = args.parse_args()
    if not re.fullmatch(r"OmniRecovery-[0-9.]+-macos-universal\.dmg", options.dmg.name):
        raise ValueError("Select the packaged OmniRecovery universal disk image")
    subprocess.run(["/usr/bin/hdiutil", "verify", str(options.dmg)], check=True, stdout=subprocess.DEVNULL)
    images = {}
    sources = {}
    with tempfile.NamedTemporaryFile(dir=options.output.parent, delete=False) as tmp:
        path = Path(tmp.name)
    try:
        with zipfile.ZipFile(path, "w", zipfile.ZIP_STORED) as archive:
            with options.dmg.open("rb") as dmg:
                images[options.dmg.name] = append_image(archive, dmg, options.dmg.name, options.dmg.stat().st_size)
            for tool, cpu, length, expected in RELEASES:
                file = f"{tool}-{PARSER_VERSION}-macos-{cpu}.dmg"
                folder = "Apple Silicon" if cpu == "arm64" else "Intel"
                name = f"Mobile parsers/{folder}/{file}"
                url = f"https://github.com/abrignoni/{tool}/releases/download/v{PARSER_VERSION}/{file}"
                stream = (options.cache / file).open("rb") if options.cache else urllib.request.urlopen(url,timeout=150)
                with stream:
                    images[name] = append_image(archive, stream, name, length, expected)
                sources[name] = {"release": url, "bytes": length, "sha256": expected}
                print(f"Verified {file}", flush=True)
            archive.writestr("SHA256SUMS.txt", "".join(f"{digest}  {name}\n" for name,digest in images.items()))
            archive.writestr("releases.json", json.dumps(sources,indent=2)+"\n")
            archive.writestr("START-HERE.txt", QUICKSTART)
        with zipfile.ZipFile(path) as archive:
            for name, expected in images.items():
                with archive.open(name) as image:
                    if hashlib.file_digest(image, "sha256").hexdigest() != expected:
                        raise ValueError(f"Packaged image readback failed for {name}")
        path.replace(options.output)
    finally:
        path.unlink(missing_ok=True)


if __name__ == "__main__":
    main()
