#!/bin/bash
# Build fls and icat from the upstream release; raw-image support uses system libraries.
set -euo pipefail
resources=${1:?Usage: stage-macos-tsk.sh APP_RESOURCES [SOURCE.tar.gz]}
archive=${2:-}
out="$resources/sleuthkit"
version=4.15.0
release="sleuthkit-$version"
url="https://github.com/sleuthkit/sleuthkit/releases/download/$release/$release.tar.gz"
digest=3a8c1e7d18a9b81f3e5e8aa78313974aceaafc6e051d636bc92cd7168286eca9
mkdir -p "$out/bin" "$out/source"
if [[ -n "${OMNIRECOVERY_MACOS_TSK_PREBUILT:-}" ]]; then
    cp -R "$OMNIRECOVERY_MACOS_TSK_PREBUILT/." "$out/"
else
    if [[ -n "$archive" ]]; then
        cp "$archive" "$out/source/$release.tar.gz"
    else
        curl -fsSL --retry 2 "$url" -o "$out/source/$release.tar.gz"
    fi
fi
(cd "$out/source" && echo "$digest  $release.tar.gz" | shasum -a 256 -c -)
if [[ -z "${OMNIRECOVERY_MACOS_TSK_PREBUILT:-}" ]]; then
    scratch=$(mktemp -d)
    trap 'rm -rf "$scratch"' EXIT
    sources="$scratch/$release"
    tar xzf "$out/source/$release.tar.gz" -C "$scratch"
    cp -R "$sources/licenses" "$out/"
    cp "$sources/README.md" "$out/"
    sdk=$(xcrun --sdk macosx --show-sdk-path)
    host=$("$sources/config/config.guess")
    build_slice() (
        arch=$1
        mkdir -p "$scratch/$arch"
        cd "$scratch/$arch"
        export MACOSX_DEPLOYMENT_TARGET=11.0
        export CC=clang CXX=clang++
        export CFLAGS="-arch $arch -isysroot $sdk -mmacosx-version-min=11.0 -O2"
        export CXXFLAGS="$CFLAGS" LDFLAGS="-arch $arch -isysroot $sdk -mmacosx-version-min=11.0"
        export PKG_CONFIG_LIBDIR="$sdk/usr/lib/pkgconfig"
        "$sources/configure" --build="$host" --host="$arch-apple-darwin" \
            --disable-java --disable-cppunit --disable-shared --enable-static \
            --without-afflib --without-libewf --without-libvhdi --without-libvmdk \
            --without-libvslvm --without-libbfio
        make -C tsk -j4
        make -C tools/fstools -j2 fls icat
    )
    build_slice x86_64 > "$scratch/intel.log" 2>&1 & intel=$!
    build_slice arm64 > "$scratch/arm.log" 2>&1 & arm=$!
    ok=1
    wait "$intel" || { tail -30 "$scratch/intel.log" >&2; ok=0; }
    wait "$arm" || { tail -30 "$scratch/arm.log" >&2; ok=0; }
    [[ "$ok" = 1 ]] || exit 1
    for tool in fls icat; do
        lipo -create "$scratch/x86_64/tools/fstools/$tool" "$scratch/arm64/tools/fstools/$tool" -output "$out/bin/$tool"
        codesign --force --sign - --timestamp=none "$out/bin/$tool"
    done
    cp "$0" "$out/source/"
    printf '%s  %s\n' "$digest" "$url" > "$out/upstream.txt"
fi
for tool in fls icat; do
    binary="$out/bin/$tool"
    lipo "$binary" -verify_arch x86_64 arm64
    codesign --verify --strict "$binary"
    # Check each slice individually; no Homebrew or build-machine dylibs may be required.
    for arch in x86_64 arm64; do
        if otool -arch "$arch" -L "$binary" | awk '/^\t/{print $1}' | grep -Ev '^(/usr/lib/|/System/Library/)' ; then
            echo "$tool ($arch) has a non-system dependency" >&2
            exit 1
        fi
    done
done
