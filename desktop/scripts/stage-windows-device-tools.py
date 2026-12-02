"""Stage the upstream Windows scrcpy/ADB release, verified against its published digest."""
from pathlib import Path
import argparse
import hashlib
import io
import urllib.request
import zipfile

RELEASE = 'scrcpy-win64-v5.0.1'
URL = f'https://github.com/Genymobile/scrcpy/releases/download/v5.0.1/{RELEASE}.zip'
SHA256 = 'b12a2c4ee8be317422451fc7dcf8ee20a71b5ea7ef9ad73ddd825a25316227a5'

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('destination', type=Path)
    parser.add_argument('--archive', type=Path)
    args = parser.parse_args()
    if args.archive:
        data = args.archive.read_bytes()
    else:
        with urllib.request.urlopen(URL, timeout=90) as response:
            data = response.read(32 * 1024 * 1024)
    if hashlib.sha256(data).hexdigest() != SHA256:
        raise ValueError('Unexpected Windows device tools digest')
    args.destination.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        for entry in archive.infolist():
            if entry.is_dir():
                continue
            folder, filename = entry.filename.split('/', 1)
            if folder != RELEASE or Path(filename).name != filename:
                raise ValueError('Unexpected device tools archive layout')
            (args.destination / filename).write_bytes(archive.read(entry))
    (args.destination / 'upstream.txt').write_text(f'{URL}\nSHA-256 {SHA256}\n', encoding='utf-8')

if __name__ == '__main__':
    main()
