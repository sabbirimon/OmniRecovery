#!/usr/bin/env python3
"""Build the USB AFC media companion using the pinned Go module checksums."""
import argparse
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

SOURCE = Path(__file__).resolve().parents[2] / 'mobile/afc'
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('platform', choices=['darwin-universal', 'windows-amd64', 'linux-amd64'])
parser.add_argument('destination', type=Path)
args = parser.parse_args()
dest = args.destination.resolve()
dest.mkdir(parents=True, exist_ok=True)
platform, architecture = args.platform.split('-')
name = 'omnirecovery-afc.exe' if platform == 'windows' else 'omnirecovery-afc'
with tempfile.TemporaryDirectory(dir=dest) as scratch:
    staging = Path(scratch)
    arches = ['amd64', 'arm64'] if architecture == 'universal' else [architecture]
    for arch in arches:
        env = dict(os.environ, GOOS=platform, GOARCH=arch, CGO_ENABLED='0', GOWORK='off')
        subprocess.run(['go', 'build', '-mod=readonly', '-buildvcs=false', '-trimpath',
                        '-ldflags=-s -w', '-o', str(staging / arch), '.'], cwd=SOURCE, env=env, check=True)
    if architecture == 'universal':
        binary = staging / name
        subprocess.run(['lipo', '-create', str(staging / 'amd64'), str(staging / 'arm64'), '-output', str(binary)], check=True)
        subprocess.run(['codesign','--force','--sign','-','--timestamp=none',str(binary)],check=True)
    else:
        binary = staging / architecture
    binary.replace(dest / name)
shutil.copyfile(SOURCE / 'NOTICES.txt', dest / 'AFC-NOTICES.txt')
