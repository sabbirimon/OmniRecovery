#!/usr/bin/env python3
"""Combine the Windows portable application, pinned offline runtime and mobile parser kit."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import shutil
import tempfile
import zipfile

RUNTIME = "runtime/MicrosoftEdgeWebView2RuntimeInstallerX64.exe"
RUNTIME_VERSION = "158.0.4370.33"
RUNTIME_SOURCE = "https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/63f7af19-5d22-43ab-af18-239a7b23b84c/MicrosoftEdgeWebView2RuntimeInstallerX64.exe"
RUNTIME_MANIFEST = "https://github.com/microsoft/winget-pkgs/blob/master/manifests/m/Microsoft/EdgeWebView2Runtime/158.0.4370.33/Microsoft.EdgeWebView2Runtime.installer.yaml"
PINNED = {
    RUNTIME: "47bc51387aff95c1275ce38cfbbb5fbab99b43b33214049877bbcdbcc7a970d5",
    "mobile-parsers/aleapp/aleapp.exe": "1680efc591ee99d522dfb7a2ff14f1f548a5967db708b5397532deb23a86ad27",
    "mobile-parsers/ileapp/ileapp.exe": "86ebf7b5635abf3ea0a9e7e2593abfa87fc2f8e5c09ed57a234ec40333a51344",
}
PREFIX = "OmniRecovery/"


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def quick_start(version):
    return f"""OmniRecovery {version} | Windows x64 offline edition

1. Extract the entire ZIP using Extract All. Keep its folder structure.
2. Double-click Start OmniRecovery.cmd. The launcher checks the installed
   WebView2 Runtime. On PCs that need it, the bundled Microsoft installer
   opens before the desktop app. No runtime download is required. You can
   also run OmniRecovery.exe directly when WebView2 is already installed.
3. Choose Phone manager and connect your unlocked phone via a USB data cable.
   For Android file browsing, unlock the phone, select File transfer and use
   My devices > USB file browser. USB debugging is used for ADB features.
4. For a saved mobile export, open Toolbox > Analyze phone export.
   Select the Android ALEAPP or iOS iLEAPP analysis profile, then Open full
   parser. Each upstream application includes its own Python runtime. Select
   your previously exported evidence and a separate report destination.
5. For disk images, open Forensic analysis > Partitions & carving. TestDisk,
   PhotoRec and Sleuth Kit are included. Installed helper availability controls
   additional engines. Check Windows-setup.md for connection prerequisites.
6. To test recovery on the Galaxy A20s, run Test recovery on CODE.cmd on the
   Windows PC with Python 3 and the py launcher installed. The test checks
   deleted-file recovery in a temporary image, then creates and trashes its
   own sample on one USB-authorized SM-A207F. It saves JSON reports on the PC.

The offline kit can be extracted and used without a network download for the
included components. Apple mobile device services and optional engines can
require separate installation. The Windows binaries were cross-built on macOS.
See package-manifest.json for component hashes and upstream source information.
""".replace("\n", "\r\n").encode("utf-8")


def launcher():
    return r"""@echo off
setlocal
cd /d "%~dp0"
call :detect
if defined RuntimeFound goto launch
echo Installing the Microsoft Edge WebView2 Runtime for OmniRecovery.
start "" /wait "%~dp0runtime\MicrosoftEdgeWebView2RuntimeInstallerX64.exe" /install
call :detect
if defined RuntimeFound goto launch
echo WebView2 installation could not be confirmed. Open START-HERE.txt for help.
pause
exit /b 1
:launch
start "" "%~dp0OmniRecovery.exe"
exit /b
:detect
set "RuntimeFound="
set "AppId={F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
pushd "%SystemRoot%\System32"
for %%K in ("HKCU\SOFTWARE\Microsoft\EdgeUpdate\Clients\%AppId%" "HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\%AppId%") do (
  for /f "tokens=1,2,3" %%A in ('.\reg.exe query %%K /v pv /reg:64 2^>nul') do (
    if /i "%%A"=="pv" if /i "%%B"=="REG_SZ" if not "%%C"=="0.0.0.0" set "RuntimeFound=1"
  )
)
popd
exit /b
""".replace("\n", "\r\n").encode("ascii")


def member_name(name, prefix):
    path = PurePosixPath(name)
    if not name.startswith(prefix) or path.is_absolute() or ".." in path.parts or any(
        ch in name for ch in "\\:"
    ):
        raise ValueError(f"Unexpected ZIP path: {name}")
    return name.removeprefix(prefix)


def copy_member(archive, name, stream, files, *, stored=False):
    if name in files:
        raise ValueError(f"Duplicate bundle entry: {name}")
    entry = zipfile.ZipInfo(PREFIX + name)
    entry.compress_type = zipfile.ZIP_STORED if stored else zipfile.ZIP_DEFLATED
    digest = hashlib.sha256()
    size = 0
    with archive.open(entry, "w") as out:
        while chunk := stream.read(1024 * 1024):
            out.write(chunk)
            digest.update(chunk)
            size += len(chunk)
    files[name] = {"bytes": size, "sha256": digest.hexdigest()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("portable", "parser-kit", "runtime", "output"):
        parser.add_argument(f"--{key}", required=True, type=Path)
    args = parser.parse_args()
    if args.output.resolve() in {p.resolve() for p in (args.portable, args.parser_kit, args.runtime)}:
        parser.error("Choose an output distinct from all inputs")
    if sha256(args.runtime) != PINNED[RUNTIME]:
        parser.error("WebView2 installer does not match the Microsoft WinGet SHA-256 pin")
    needed = sum(p.stat().st_size for p in (args.portable, args.parser_kit, args.runtime))
    if shutil.disk_usage(args.output.parent).free < needed + 16 * 1024 * 1024:
        parser.error("Insufficient space for the combined ZIP")
    with tempfile.TemporaryDirectory(dir=args.output.parent) as scratch:
        assembled = Path(scratch) / "offline.zip"
        files = {}
        with zipfile.ZipFile(args.portable) as base, zipfile.ZipFile(args.parser_kit) as kit, zipfile.ZipFile(assembled, "w") as archive:
            manifest = json.loads(base.read(PREFIX + "package-manifest.json"))
            for info in base.infolist():
                name = member_name(info.filename, PREFIX)
                if info.is_dir() or name in {"package-manifest.json", "START-HERE.txt"}:
                    continue
                with base.open(info) as stream:
                    copy_member(archive, name, stream, files)
                if manifest["files"].get(name) != files[name]:
                    raise ValueError(f"Portable package digest mismatch: {name}")
            if set(manifest["files"]) - set(files) - {"START-HERE.txt"}:
                raise ValueError("Portable bundle is missing manifest entries")
            for info in kit.infolist():
                if info.is_dir():
                    continue
                member_name(info.filename, "mobile-parsers/")
                with kit.open(info) as stream:
                    copy_member(archive, info.filename, stream, files)
            with args.runtime.open("rb") as stream:
                copy_member(archive, RUNTIME, stream, files, stored=True)
            if any(files.get(name, {}).get("sha256") != expected for name, expected in PINNED.items()):
                raise ValueError("The final runtime or parser payload differs from the pinned release")
            for name, content in [("START-HERE.txt", quick_start(manifest["version"])),
                                  ("Start OmniRecovery.cmd", launcher())]:
                archive.writestr(PREFIX + name, content)
                files[name] = {"bytes": len(content), "sha256": hashlib.sha256(content).hexdigest()}
            manifest.update(files=files, edition="windows-x64-offline", offline_components={
                "portable_zip_sha256": sha256(args.portable), "parser_kit_sha256": sha256(args.parser_kit),
                "webview2_runtime": {"version": RUNTIME_VERSION, "source": RUNTIME_SOURCE, "manifest": RUNTIME_MANIFEST},
            })
            archive.writestr(PREFIX + "package-manifest.json", json.dumps(manifest, indent=2).encode())
        with zipfile.ZipFile(assembled) as result:
            if bad := result.testzip():
                raise ValueError(f"ZIP integrity failure: {bad}")
        assembled.replace(args.output)
    print(f"{args.output} | {args.output.stat().st_size:,} bytes | SHA-256 {sha256(args.output)}")


if __name__ == "__main__":
    main()
