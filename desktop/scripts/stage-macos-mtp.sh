#!/bin/bash
# Build libusb and libmtp from pinned LGPL sources for both macOS architectures.
set -euo pipefail
resources=${1:?Usage: stage-macos-mtp.sh APP_RESOURCES}
srcdir=${OMNIRECOVERY_MACOS_SOURCE_DIR:-}
build=$(mktemp -d)
scripts=$(cd "$(dirname "$0")" && pwd)
trap 'rm -rf "$build"' EXIT
out="$resources/mtp"
mkdir -p "$out/source"
source_archive() {
    local archive="$1" url="$2" sha="$3"
    if [[ -n "$srcdir" ]]; then cp "$srcdir/$archive" "$out/source/$archive"
    else curl -fsSL --retry 2 "$url" -o "$out/source/$archive"; fi
    echo "$sha  $out/source/$archive" | shasum -a 256 -c -
}
source_archive libusb-1.0.30.tar.bz2 https://github.com/libusb/libusb/releases/download/v1.0.30/libusb-1.0.30.tar.bz2 fea36f34f9156400209595e300840767ab1a385ede1dc7ee893015aea9c6dbaf
source_archive libmtp-1.1.23.tar.gz https://downloads.sourceforge.net/project/libmtp/libmtp/1.1.23/libmtp-1.1.23.tar.gz 74a2b6e8cb4a0304e95b995496ea3ac644c29371649b892b856e22f12a0bdeed
for arch in x86_64 arm64; do
    root="$build/$arch"
    mkdir -p "$root"
    tar xf "$out/source/libusb-1.0.30.tar.bz2" -C "$root"
    tar xf "$out/source/libmtp-1.1.23.tar.gz" -C "$root"
    (cd "$root/libmtp-1.1.23" && patch -p1 < "$scripts/libmtp-preserve-usb.patch")
    triple="$arch-apple-darwin"
    [[ "$arch" == arm64 ]] && triple=aarch64-apple-darwin
    (
        export CC="clang -arch $arch" CFLAGS="-O2 -mmacosx-version-min=11.0" LDFLAGS="-arch $arch -mmacosx-version-min=11.0 -Wl,-headerpad_max_install_names"
        export lt_cv_sys_max_cmd_len=32768
        export PKG_CONFIG_LIBDIR="$root/prefix/lib/pkgconfig"
        unset PKG_CONFIG_PATH
        cd "$root/libusb-1.0.30"
        ./configure --host="$triple" --prefix="$root/prefix" --disable-static --enable-shared
        make -j4
        make install
        cd "$root/libmtp-1.1.23"
        ./configure --host="$triple" --prefix="$root/prefix" --disable-mtpz --disable-static --enable-shared --without-udev
        make -C src -j4
        make -C src install
    )
    for lib in libusb-1.0.0.dylib libmtp.9.dylib; do
        cp -L "$root/prefix/lib/$lib" "$root/$lib"
        install_name_tool -id "@loader_path/$lib" "$root/$lib"
    done
    install_name_tool -change "$root/prefix/lib/libusb-1.0.0.dylib" '@loader_path/libusb-1.0.0.dylib' "$root/libmtp.9.dylib"
done
for lib in libusb-1.0.0.dylib libmtp.9.dylib; do
    lipo -create "$build/x86_64/$lib" "$build/arm64/$lib" -output "$out/$lib"
    lipo "$out/$lib" -verify_arch x86_64 arm64
    if otool -L "$out/$lib" | tail -n +2 | grep -E '^[[:space:]]+/(private/|var/|usr/local/|opt/)'; then
        echo "Non-relocatable dependency in $lib" >&2
        exit 1
    fi
    codesign --force --sign - --timestamp=none "$out/$lib"
done
cp "$build/x86_64/libusb-1.0.30/COPYING" "$out/libusb-COPYING"
cp "$build/x86_64/libmtp-1.1.23/COPYING" "$out/libmtp-COPYING"
cp "$0" "$out/source/"
cp "$scripts/libmtp-preserve-usb.patch" "$out/source/"
