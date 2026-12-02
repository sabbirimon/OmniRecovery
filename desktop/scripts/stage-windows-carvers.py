"""Build Foremost and Scalpel for the x64 portable package using LLVM-MinGW."""
import argparse
import hashlib
import io
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import urllib.request

ARCHIVES = {
    "foremost.tar.gz": (
        "https://deb.debian.org/debian/pool/main/f/foremost/foremost_1.5.7.orig.tar.gz",
        "502054ef212e3d90b292e99c7f7ac91f89f024720cd5a7e7680c3d1901ef5f34"),
    "scalpel.tar.gz": (
        "https://deb.debian.org/debian/pool/main/s/scalpel/scalpel_1.60.orig.tar.gz",
        "3a17881a60a36c49bdf6dd42ce221e4462935bc2a2c523f836fd7dd64af6760c"),
    "packaging.tar.xz": (
        "https://deb.debian.org/debian/pool/main/s/scalpel/scalpel_1.60-10.debian.tar.xz",
        "011115cd0695a62ce5fbe36f175db6f4ef99539084a6b7f1a9d07b7a529a274c"),
}

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--toolchain", type=Path, required=True)
    parser.add_argument("--source-dir", type=Path)
    args = parser.parse_args()
    dest = args.destination.resolve()
    src = dest / "source"
    src.mkdir(parents=True)
    toolchain = args.toolchain.resolve()
    with tempfile.TemporaryDirectory() as temp:
        build = Path(temp)
        for name, (url, sha) in ARCHIVES.items():
            if args.source_dir:
                data = (args.source_dir / name).read_bytes()
            else:
                with urllib.request.urlopen(url, timeout=60) as source:
                    data = source.read(2 * 1024 * 1024)
            if hashlib.sha256(data).hexdigest() != sha:
                raise ValueError(f"Unexpected source digest for {name}")
            (src / name).write_bytes(data)
            with tarfile.open(fileobj=io.BytesIO(data)) as tar:
                tar.extractall(build, filter="data")
        foremost = build / "foremost-1.5.7"
        scalpel = build / "scalpel-1.60"
        compiler = toolchain / "bin/x86_64-w64-mingw32-clang"
        flags = [str(compiler), "-std=gnu99", "-O2", "-fcommon", "-D__WIN32", "-static"]
        subprocess.run([*flags, '-DVERSION="1.5.7"', "-D__U16_TYPE=unsigned short", "-Dfprint=fprintf",
                        "main.c", "state.c", "helpers.c", "config.c", "cli.c", "engine.c",
                        "dir.c", "extract.c", "api.c", "-o", dest / "foremost.exe"],
                       cwd=foremost, check=True)
        subprocess.run(["patch", "-p1", "-i", build / "debian/patches/060_va_copy.patch"],
                       cwd=scalpel, check=True)
        # The UCRT does not implement strsignal, which Scalpel uses for diagnostic messages.
        (src / "signal-name.c").write_text(
            '#include <stdio.h>\nchar *strsignal(int sig) {\n'
            '    static char description[32];\n'
            '    snprintf(description, sizeof(description), "signal %d", sig);\n'
            '    return description;\n}\n', encoding="ascii")
        subprocess.run([*flags, "helpers.c", "files.c", "scalpel.c", "dig.c", "prioque.c",
                        "base_name.c", src / "signal-name.c", "-lwinpthread", "-o", dest / "scalpel.exe"],
                       cwd=scalpel, check=True)
        for helper in ("foremost", "scalpel"):
            details = subprocess.check_output([toolchain / "bin/llvm-readobj", "--file-headers",
                                               "--coff-imports", dest / f"{helper}.exe"], text=True)
            dlls = [line.split("Name: ", 1)[1].strip().lower() for line in details.splitlines()
                    if line.startswith("  Name: ")]
            if "COFF-x86-64" not in details or not dlls or any(
                    dll != "kernel32.dll" and not dll.startswith("api-ms-win-") for dll in dlls):
                raise ValueError(f"Unexpected {helper} architecture or runtime imports")
        shutil.copy2(foremost / "README", dest / "FOREMOST-README.txt")
        shutil.copy2(scalpel / "gpl.txt", dest / "COPYING.txt")
        shutil.copy2(build / "debian/copyright", dest / "SCALPEL-NOTICES.txt")
    shutil.copy2(__file__, src / Path(__file__).name)
    for notice in (toolchain / "x86_64-w64-mingw32/share/mingw32").glob("COPYING*"):
        shutil.copy2(notice, dest / notice.name)
    shutil.copy2(toolchain / "LICENSE.TXT", dest / "LLVM-LICENSE.txt")

if __name__ == "__main__":
    main()
