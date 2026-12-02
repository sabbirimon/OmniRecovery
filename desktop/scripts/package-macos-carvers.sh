#!/bin/bash
# Build both macOS slices from the source that travels with the add-on.
set -euo pipefail
dest=${1:?Usage: package-macos-carvers.sh OUTPUT.zip [SOURCE_ARCHIVE_DIRECTORY]}
[[ "$dest" = /* ]] || dest="$PWD/$dest"
archive_dir=${2:-}
build=$(mktemp -d)
trap 'rm -rf "$build"' EXIT
pack="$build/OmniRecovery-carvers"
mkdir -p "$pack/bin" "$pack/source"
fetch() {
    local name="$1" url="$2" sha="$3"
    if [[ -n "$archive_dir" ]]; then
        cp "$archive_dir/$name" "$pack/source/$name"
    else
        curl -fsSL --retry 2 "$url" -o "$pack/source/$name"
    fi
    (cd "$pack/source" && echo "$sha  $name" | shasum -a 256 -c -)
    tar -xf "$pack/source/$name" -C "$build"
}
fetch foremost.tar.gz https://deb.debian.org/debian/pool/main/f/foremost/foremost_1.5.7.orig.tar.gz 502054ef212e3d90b292e99c7f7ac91f89f024720cd5a7e7680c3d1901ef5f34
fetch scalpel.tar.gz https://deb.debian.org/debian/pool/main/s/scalpel/scalpel_1.60.orig.tar.gz 3a17881a60a36c49bdf6dd42ce221e4462935bc2a2c523f836fd7dd64af6760c
fetch packaging.tar.xz https://deb.debian.org/debian/pool/main/s/scalpel/scalpel_1.60-10.debian.tar.xz 011115cd0695a62ce5fbe36f175db6f4ef99539084a6b7f1a9d07b7a529a274c
flags="-arch x86_64 -arch arm64 -mmacosx-version-min=11.0 -fcommon -std=gnu99"
make -C "$build/foremost-1.5.7" darwin RAW_CC="clang $flags"
(cd "$build/scalpel-1.60" && patch -p1 -i "$build/debian/patches/060_va_copy.patch")
make -C "$build/scalpel-1.60" bsd CC_OPTS="-O2 $flags"
cp "$build/foremost-1.5.7/foremost" "$build/scalpel-1.60/scalpel" "$pack/bin"
cp "$build/debian/copyright" "$pack/SCALPEL-NOTICES.txt"
cp "$build/scalpel-1.60/gpl.txt" "$pack/COPYING.txt"
cp "$build/foremost-1.5.7/README" "$pack/FOREMOST-README.txt"
cp "$0" "$pack/source/package-macos-carvers.sh"
cat > "$pack/README.txt" <<'END'
Extract the OmniRecovery-carvers folder into ~/Library/Application Support/OmniRecovery/.
In OmniRecovery, open Forensic analysis and check Installed helpers.
The universal Foremost 1.5.7 and Scalpel 1.60 binaries require macOS 11 or later.
For bulk_extractor, install the Homebrew formula bulk_extractor. OmniRecovery also checks PATH.
Scalpel incorporates Debian's 060_va_copy maintenance patch. The source archives,
patches and build script are included. Run source/package-macos-carvers.sh with an
output ZIP path and the source directory to rebuild using Apple's command-line tools.
END
for tool in "$pack/bin/"*; do
    lipo "$tool" -verify_arch x86_64 arm64
    codesign --force --sign - --timestamp=none "$tool"
done
(cd "$build" && /usr/bin/zip -q -r "$build/package.zip" OmniRecovery-carvers)
mv "$build/package.zip" "$dest"
