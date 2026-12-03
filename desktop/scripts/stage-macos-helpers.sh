#!/bin/bash
# Stage signed universal helpers and their source / license notices for the .app.
set -euo pipefail
resources=${1:?Usage: stage-macos-helpers.sh APP_RESOURCES}
sources=${OMNIRECOVERY_MACOS_SOURCE_DIR:-}
scripts=$(cd "$(dirname "$0")" && pwd)
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
device="$resources/device-tools"
mkdir -p "$device"
python3 "$scripts/stage-afc.py" darwin-universal "$device"
for arch in x86_64 aarch64; do
    release="scrcpy-macos-$arch-v5.0.1"
    url="https://github.com/Genymobile/scrcpy/releases/download/v5.0.1/$release.tar.gz"
    case "$arch" in
        x86_64) digest=31a5467a9e907f162b093267cbbab1276b15c6e709c2ea8159566a8d165beb50 ;;
        aarch64) digest=33611e51977a8289e2e124b220f727895181ef2eb9060e0987a4dc2db9cf0d6b ;;
    esac
    archive="$scratch/$release.tar.gz"
    if [[ -n "$sources" ]]; then
        archive="$sources/$release.tar.gz"
    else
        curl -fsSL --retry 2 "$url" -o "$archive"
    fi
    echo "$digest  $archive" | shasum -a 256 -c -
    tar xzf "$archive" -C "$scratch"
    printf '%s  %s\n' "$digest" "$url" >> "$device/upstream.txt"
done
intel="$scratch/scrcpy-macos-x86_64-v5.0.1"
arm="$scratch/scrcpy-macos-aarch64-v5.0.1"
cmp "$intel/scrcpy-server" "$arm/scrcpy-server"
cmp "$intel/adb" "$arm/adb"
lipo -create "$intel/scrcpy" "$arm/scrcpy" -output "$device/scrcpy"
cp "$intel/adb" "$intel/scrcpy-server" "$intel/disconnected.png" "$intel/scrcpy.png" "$intel/scrcpy.1" "$intel/LICENSE" "$device/"
notice="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Library/Android/sdk}}/platform-tools/NOTICE.txt"
expected=356cc66516060e4da6bdc53e6f0bbb8e8101673f326b73c68d535eddd04dd7b1
if [[ -f "$notice" ]] && echo "$expected  $notice" | shasum -a 256 -c -; then
    cp "$notice" "$device/ADB-NOTICE.txt"
else
    curl -fsSL --retry 2 https://dl.google.com/android/repository/platform-tools_r37.0.1-darwin.zip -o "$scratch/platform-tools.zip"
    unzip -p "$scratch/platform-tools.zip" platform-tools/NOTICE.txt > "$device/ADB-NOTICE.txt"
fi
echo "$expected  $device/ADB-NOTICE.txt" | shasum -a 256 -c -
for binary in "$device/adb" "$device/scrcpy"; do
    lipo "$binary" -verify_arch x86_64 arm64
    codesign --force --sign - --timestamp=none "$binary"
done
"$scripts/package-macos-carvers.sh" "$scratch/carvers.zip" "$sources"
unzip -q "$scratch/carvers.zip" -d "$resources"

"$scripts/stage-macos-tsk.sh" "$resources" "${OMNIRECOVERY_MACOS_TSK_SOURCE:-}"

"$scripts/stage-macos-photorec.sh" "$resources" "${OMNIRECOVERY_MACOS_PHOTOREC_SOURCE:-}"
