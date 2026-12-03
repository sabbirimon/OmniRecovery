#!/bin/bash
# Build a raw-image PhotoRec helper against macOS system libraries for both CPU families.
set -euo pipefail
resources=${1:?Pass the app Resources directory}
archive=${2:-}
destination="$resources/photorec"
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
mkdir -p "$destination/source"
source_archive="$destination/source/testdisk-7.2.tar.bz2"
url=https://www.cgsecurity.org/testdisk-7.2.tar.bz2
if [[ -n "$archive" ]]; then cp "$archive" "$source_archive"; else curl -fsSL --retry 2 "$url" -o "$source_archive"; fi
echo "f8343be20cb4001c5d91a2e3bcd918398f00ae6d8310894a5a9f2feb813c283f  $source_archive" | shasum -a 256 -c -
tar xjf "$source_archive" -C "$scratch"
src="$scratch/testdisk-7.2"
sdk=$(xcrun --sdk macosx --show-sdk-path)
build_arch() (
    arch=$1
    mkdir "$scratch/$arch"
    cd "$scratch/$arch"
    export CC=clang CXX=clang++ MACOSX_DEPLOYMENT_TARGET=11.0
    export CFLAGS="-arch $arch -O2 -isysroot $sdk -mmacosx-version-min=11.0" CXXFLAGS="-arch $arch -O2 -isysroot $sdk -mmacosx-version-min=11.0"
    export LDFLAGS="-arch $arch -isysroot $sdk -mmacosx-version-min=11.0" PKG_CONFIG_LIBDIR="$sdk/usr/lib/pkgconfig"
    "$src/configure" --build="$(sh "$src/config/config.guess")" --host="$arch-apple-darwin" \
        --disable-dependency-tracking --without-jpeg --without-ewf --without-ntfs --without-ntfs3g --without-reiserfs --without-ext2fs --enable-missing-uuid-ok || exit 1
    make -C src -j3 photorec
)
for arch in x86_64 arm64; do
    build_arch "$arch" > "$scratch/$arch.log" 2>&1 || { tail -35 "$scratch/$arch.log" >&2; exit 1; }
done
lipo -create "$scratch/x86_64/src/photorec" "$scratch/arm64/src/photorec" -output "$destination/photorec"
lipo "$destination/photorec" -verify_arch arm64 x86_64
for arch in arm64 x86_64; do
    if otool -arch "$arch" -L "$destination/photorec" | awk '/^\t/{print $1}' | grep -Ev '^(/usr/lib/|/System/Library/)'; then exit 1; fi
done
cp "$src/COPYING" "$destination/"
cp "$0" "$destination/source/"
codesign -f --sign - --timestamp=none "$destination/photorec"
