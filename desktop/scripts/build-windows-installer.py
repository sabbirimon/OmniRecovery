"""Build a per-user NSIS installer from an OmniRecovery offline ZIP."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import shutil
import subprocess
import tempfile
import zipfile


def build(source, output, revision):
    if not re.fullmatch(r"[0-9][0-9A-Za-z.-]+", revision):
        raise ValueError("Invalid package version")
    key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\OmniRecovery-" + revision
    with tempfile.TemporaryDirectory() as temporary:
        stage = Path(temporary)
        files = []
        with zipfile.ZipFile(source) as archive:
            manifest = json.loads(archive.read("OmniRecovery/package-manifest.json"))
            if manifest.get("edition") != "windows-x64-offline":
                raise ValueError("Expected an offline edition with its WebView2 launcher")
            for info in archive.infolist():
                parts = PurePosixPath(info.filename).parts
                if len(parts) < 2 or parts[0] != "OmniRecovery" or any(
                    not re.fullmatch(r"[\w .()+,@-]+", part) or part in (".", "..") or part.endswith((".", " "))
                    for part in parts
                ):
                    raise ValueError("Invalid installation path: " + info.filename)
                rel = Path(*parts[1:])
                if info.is_dir():
                    continue
                dest = stage / "payload" / rel
                dest.parent.mkdir(parents=True, exist_ok=True)
                with archive.open(info) as src, dest.open("xb") as dst:
                    shutil.copyfileobj(src, dst)
                if rel.name != "package-manifest.json":
                    with dest.open("rb") as stream:
                        digest = hashlib.file_digest(stream, "sha256").hexdigest()
                    if manifest["files"][rel.as_posix()]["sha256"] != digest:
                        raise ValueError("Invalid digest for " + str(rel))
                files.append(rel)
        if {p.as_posix() for p in files} != set(manifest["files"]) | {"package-manifest.json"}:
            raise ValueError("Incomplete payload")
        def win(p):
            return p.as_posix().replace("/", chr(92))
        script = [
            'Unicode true', 'RequestExecutionLevel user', 'Name "OmniRecovery ' + revision + '"',
            'OutFile "setup.exe"', 'SetCompressor zlib', 'ShowInstDetails show', 'ShowUninstDetails show',
            'InstallDir "$LOCALAPPDATA\\Programs\\OmniRecovery-' + revision + '"',
            'Page instfiles', 'UninstPage uninstConfirm', 'UninstPage instfiles', 'Section',
            'SetShellVarContext current','SetOverwrite on',
        ]
        parents = sorted({p.parent for p in files})
        for parent in parents:
            tail = '' if parent == Path('.') else chr(92) + win(parent)
            script.append('SetOutPath "$INSTDIR' + tail + '"')
            for p in sorted(item for item in files if item.parent == parent):
                script.append('File "payload/' + p.as_posix() + '"')
        shortcut = '$SMPROGRAMS\\OmniRecovery ' + revision + '.lnk'
        script += [
            'SetOutPath "$INSTDIR"', 'WriteUninstaller "$INSTDIR\\Uninstall.exe"',
            f'CreateShortcut "{shortcut}" "$INSTDIR\\Start OmniRecovery.cmd" "" "$INSTDIR\\OmniRecovery.exe"',
            f'WriteRegStr HKCU "{key}" "DisplayName" "OmniRecovery {revision}"',
            f'WriteRegStr HKCU "{key}" "DisplayVersion" "{revision}"',
            f'WriteRegStr HKCU "{key}" "UninstallString" \'"$INSTDIR\\Uninstall.exe"\'',
            'SectionEnd','Section "Uninstall"', 'SetShellVarContext current', f'Delete "{shortcut}"',
            f'DeleteRegKey HKCU "{key}"',
        ]
        script += ['Delete "$INSTDIR\\' + win(p) + '"' for p in files]
        folders = {d for p in files for d in p.parents if d != Path('.')}
        script += ['RMDir "$INSTDIR\\' + win(d) + '"' for d in sorted(folders, key=lambda p: -len(p.parts))]
        script += ['Delete "$INSTDIR\\Uninstall.exe"', 'RMDir "$INSTDIR"', 'SectionEnd']
        (stage / "setup.nsi").write_text("\n".join(script), encoding="utf-8-sig")
        subprocess.run(["makensis", "-V2", "setup.nsi"], cwd=stage, check=True)
        shutil.copy2(stage / "setup.exe", output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("revision")
    options = parser.parse_args()
    build(options.source, options.output, options.revision)
