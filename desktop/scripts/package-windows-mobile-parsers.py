"""Package pinned, self-contained LEAPP parsers for the Windows x64 desktop."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import shutil
import tempfile
import urllib.request
import zipfile


VERSION = "2026.5.0"
PACKAGES = {
    "ALEAPP": "f91d4eda673c18fca65b4552619655dc2f4dabb18b97bf3e7c1b0ab5686e02e1",
    "iLEAPP": "27f576a0c326d32c68e87895c374e031bc245977be71c4c8cda74ee71f83f92c",
}


def add_release(output, name, expected, cache):
    executable = name.lower() + ".exe"
    url = f"https://github.com/abrignoni/{name}/releases/download/v{VERSION}/{name}-{VERSION}-windows-x64-portable.zip"
    folder = f"mobile-parsers/{name.lower()}/"
    with tempfile.TemporaryFile() as temp:
        if not cache:
            with urllib.request.urlopen(url, timeout=120) as response:
                shutil.copyfileobj(response, temp)
            temp.seek(0)
        with (cache.open("rb") if cache else temp) as file:
            if hashlib.file_digest(file, "sha256").hexdigest() != expected:
                raise ValueError(f"Unexpected {name} release digest")
            file.seek(0)
            with zipfile.ZipFile(file) as archive:
                seen = set()
                for member in archive.infolist():
                    raw = member.filename.replace(chr(92), "/")
                    path = PurePosixPath(raw)
                    if path.is_absolute() or ".." in path.parts or ":" in raw:
                        raise ValueError(f"Unexpected {name} release path")
                    if raw.endswith("/"):
                        continue
                    if raw.casefold() in seen:
                        raise ValueError(f"Duplicate {name} release member")
                    seen.add(raw.casefold())
                    with archive.open(member) as src, output.open(folder + str(path), "w") as dst:
                        shutil.copyfileobj(src, dst)
                if executable not in seen:
                    raise ValueError(f"Missing {executable}")
    license_text = Path(__file__).with_name("licenses") / "leapp-2026.5.0-MIT.txt"
    output.write(license_text, folder + "LICENSE.txt")
    output.writestr(folder + "release.json", json.dumps({"version": VERSION, "upstream": url, "archive_sha256": expected}, indent=2))


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("output", type=Path)
    for name in PACKAGES:
        cli.add_argument(f"--{name.lower()}-archive", type=Path)
    args = cli.parse_args()
    with tempfile.NamedTemporaryFile(dir=args.output.parent, delete=False) as tmp:
        path = Path(tmp.name)
    try:
        with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=1) as archive:
            for name, digest in PACKAGES.items():
                add_release(archive, name, digest, getattr(args, name.lower() + "_archive"))
        with zipfile.ZipFile(path) as archive:
            if archive.testzip():
                raise ValueError("The parser pack failed CRC verification")
        path.replace(args.output)
    finally:
        path.unlink(missing_ok=True)


if __name__ == "__main__":
    main()
