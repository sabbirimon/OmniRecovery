#!/usr/bin/env python3
"""Package already built x64 GNU/LLVM Windows binaries with their required DLLs."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parents[1]
SDK_VERSION = '1.0.3800.47'
SDK_URL = f'https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/{SDK_VERSION}/microsoft.web.webview2.{SDK_VERSION}.nupkg'
SDK_SHA256 = '56c9f26bdd07916a2d1949fb58a5c7e434dfa1173577dca879206050c4e718db'
SYSTEM_DLLS = set('bcryptprimitives.dll kernel32.dll user32.dll gdi32.dll dwmapi.dll ole32.dll comctl32.dll shlwapi.dll shell32.dll combase.dll imm32.dll advapi32.dll ntdll.dll oleaut32.dll ws2_32.dll'.split())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--toolchain', type=Path, required=True, help='Verified LLVM-MinGW toolchain root')
    parser.add_argument('--output', type=Path, help='Destination for the verified portable ZIP')
    parser.add_argument('--scrcpy-archive', type=Path, help='Verified cached upstream ZIP')
    parser.add_argument('--tsk-archive', type=Path)
    parser.add_argument('--testdisk-archive', type=Path)
    parser.add_argument('--carver-source-dir', type=Path, help='Directory containing the three pinned carver source archives')
    args = parser.parse_args()
    toolchain = args.toolchain.resolve()
    version = re.search(r'^version = "([^"]+)"', (ROOT/'Cargo.toml').read_text(), re.M).group(1)
    desktop = ROOT/'desktop/target/x86_64-pc-windows-gnullvm/release'
    core = ROOT/'target/x86_64-pc-windows-gnullvm/release'
    binaries = {
        'OmniRecovery.exe': desktop/'omnirecovery-desktop.exe',
        'OmniRecovery-cli.exe': core/'omnirecovery.exe',
        'WebView2Loader.dll': desktop/'WebView2Loader.dll',
        'libunwind.dll': toolchain/'x86_64-w64-mingw32/bin/libunwind.dll',
    }
    imports = {}
    for name, path in binaries.items():
        result = subprocess.run([str(toolchain/'bin/llvm-readobj'), '--file-headers', '--coff-imports', str(path)], check=True, capture_output=True, text=True).stdout
        if 'COFF-x86-64' not in result:
            raise ValueError(f'{name} is not a Windows x64 binary')
        libraries = re.findall(r'^  Name: (.+)$', result, re.M)
        unknown = [lib for lib in libraries if lib.lower() not in SYSTEM_DLLS and lib.lower() not in {n.lower() for n in binaries} and not lib.lower().startswith(('api-ms-win-', 'ext-ms-win-'))]
        if unknown:
            raise ValueError(f'{name} has unbundled imports: {unknown}')
        imports[name] = libraries
    with urllib.request.urlopen(SDK_URL, timeout=60) as response:
        sdk_bytes = response.read(40*1024*1024+1)
    if len(sdk_bytes)>40*1024*1024 or hashlib.sha256(sdk_bytes).hexdigest()!=SDK_SHA256:
        raise ValueError('WebView2 SDK package does not match the reviewed digest')
    with zipfile.ZipFile(io.BytesIO(sdk_bytes)) as sdk:
        loader = next(n for n in sdk.namelist() if n.endswith('/x64/WebView2Loader.dll'))
        if sdk.read(loader)!=binaries['WebView2Loader.dll'].read_bytes():
            raise ValueError('WebView2 SDK and crate loader differ; review the dependency update')
        vendor_license = sdk.read('LICENSE.txt')
    files = {name:path.read_bytes() for name,path in binaries.items()}
    files.update({
        'LICENSE': (ROOT/'LICENSE').read_bytes(),
        'THIRD_PARTY_NOTICES.md': (ROOT/'THIRD_PARTY_NOTICES.md').read_bytes(),
        'Test recovery on CODE.cmd': (ROOT/'desktop/tests/Test recovery on CODE.cmd').read_bytes(),
        'recovery-acceptance.py': (ROOT/'desktop/tests/recovery-acceptance.py').read_bytes(),
        'Test-OmniRecovery.ps1': (ROOT/'desktop/scripts/Test-OmniRecovery.ps1').read_bytes(),
        'Windows-setup.md': (ROOT/'docs/windows-setup.md').read_bytes(),
        'rust-dependencies.json': (ROOT/'docs/rust-dependencies-2026-12-01.json').read_bytes(),
        'licenses/Microsoft-WebView2-LICENSE.txt': vendor_license,
        'licenses/LLVM-LICENSE.txt': (toolchain/'LICENSE.TXT').read_bytes(),
    })
    with tempfile.TemporaryDirectory() as tmp:
        output_dir = Path(tmp) / 'scrcpy'
        command = [sys.executable, str(ROOT/'desktop/scripts/stage-windows-device-tools.py'), str(output_dir)]
        if args.scrcpy_archive:
            command.extend(['--archive', str(args.scrcpy_archive)])
        subprocess.run(command, check=True)
        root = Path(tmp)
        subprocess.run([sys.executable, str(ROOT / "desktop/scripts/stage-afc.py"), "windows-amd64", str(root / "device-tools")], check=True)
        forensic = [sys.executable, str(ROOT/'desktop/scripts/stage-windows-forensic-tools.py'), str(root)]
        for flag, archive in [('--tsk-archive',args.tsk_archive),('--testdisk-archive',args.testdisk_archive)]:
            if archive:
                forensic.extend([flag, str(archive)])
        subprocess.run(forensic, check=True)
        carvers = [sys.executable, str(ROOT/'desktop/scripts/stage-windows-carvers.py'),
                   str(root/'carvers'), '--toolchain', str(toolchain)]
        if args.carver_source_dir:
            carvers.extend(['--source-dir', str(args.carver_source_dir)])
        subprocess.run(carvers, check=True)
        for component in root.rglob('*'):
            if component.is_file():
                files[component.relative_to(root).as_posix()] = component.read_bytes()
    companion = ROOT/'android/app/build/outputs/apk/debug/app-debug.apk'
    if companion.is_file():
        files['Android companion/OmniRecovery-android-debug.apk'] = companion.read_bytes()
    forensic_guide = ROOT/f'output/pdf/OmniRecovery-{version}-forensic-workspace.pdf'
    if forensic_guide.is_file():
        files['Forensic-workspace-guide.pdf'] = forensic_guide.read_bytes()
    guide = ROOT/'output/pdf/OmniRecovery-mobile-roadmap-and-guide.pdf'
    if guide.exists():
        files['User-guide.pdf'] = guide.read_bytes()
    for path in (ROOT/'docs').rglob('*'):
        if path.is_file() and path.suffix in {'.md', '.json', '.png'}:
            files[path.relative_to(ROOT).as_posix()] = path.read_bytes()
    for name in ['ARCHITECTURE.md', 'DEVELOPMENT_STATUS.md', 'DEVICE_COMPATIBILITY.md', 'SECURITY_AND_PRIVACY.md', 'TEST_PLAN.md']:
        files[name] = (ROOT/name).read_bytes()
    for path in (toolchain/'x86_64-w64-mingw32/share/mingw32').glob('COPYING*'):
        files['licenses/'+path.name] = path.read_bytes()
    files['START-HERE.txt'] = (
        f'OmniRecovery {version} - local Windows x64 preview\n\n'
        'Extract the complete folder, then run OmniRecovery.exe. Keep both DLLs beside it.\n'
        'Microsoft Edge WebView2 Runtime is a separate prerequisite.\n'
        'This ZIP includes scrcpy and ADB. Install the manufacturer USB driver if Windows requires it.\n'
        'To browse shared files, unlock your phone and select File transfer, then open My devices > USB file browser.\n'
        'Authorize USB debugging for the Android trash scan and screen mirror. Open Device Doctor to check the connection.\n'
        'Includes Sleuth Kit, TestDisk, PhotoRec, Foremost and Scalpel. Apple device helpers, LEAPP and Volatility require separate installation.\n'
        'This package was cross-built on macOS. Clean Windows runtime/device validation is still pending.\n'
        'Read docs/forensic-workspace.md or User-guide.pdf for supported workflows and limits.\n'
        'The native MSVC CI package recipe is maintained separately in the source.\n'
    ).encode()
    files['package-manifest.json'] = json.dumps({
        'schema_version':1, 'version':version, 'target':'x86_64-pc-windows-gnullvm',
        'qualification':'cross-built; not executed on a Windows host',
        'webview2_sdk':{'version':SDK_VERSION,'source':SDK_URL,'package_sha256':SDK_SHA256},
        'imports':imports,
        'files':{name:{'bytes':len(data),'sha256':hashlib.sha256(data).hexdigest()} for name,data in sorted(files.items())},
    },indent=2).encode()
    output = args.output or ROOT/f'dist/OmniRecovery-{version}-windows-portable-cross-x64.zip'
    output.parent.mkdir(exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=output.parent, suffix='.zip', delete=False) as stage:
        staged = Path(stage.name)
    try:
        with zipfile.ZipFile(staged,'w',zipfile.ZIP_DEFLATED) as archive:
            for name,data in sorted(files.items()):
                archive.writestr('OmniRecovery/'+name,data)
        with zipfile.ZipFile(staged) as archive:
            if archive.testzip() is not None:
                raise ValueError('ZIP verification failed')
            for name,data in files.items():
                if archive.read('OmniRecovery/'+name)!=data:
                    raise ValueError('Packaged bytes differ')
        staged.replace(output)
    finally:
        staged.unlink(missing_ok=True)
    print(output)


if __name__ == '__main__':
    main()
