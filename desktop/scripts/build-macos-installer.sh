#!/bin/bash
set -euo pipefail
app=${1:?Supply the staged OmniRecovery.app}
output=${2:?Supply an output .pkg path}
version=${3:?Supply the numeric installer version}
codesign --verify --strict --all-architectures "$app"
lipo "$app/Contents/MacOS/OmniRecovery" -verify_arch x86_64 arm64
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/root"
ditto "$app" "$stage/root/OmniRecovery.app"
pkgbuild --analyze --root "$stage/root" "$stage/components.plist"
/usr/libexec/PlistBuddy -c 'Set :0:BundleIsRelocatable false' "$stage/components.plist"
pkgbuild --root "$stage/root" --component-plist "$stage/components.plist" --install-location /Applications \
  --identifier local.omnirecovery.desktop.installer --version "$version" "$stage/install.pkg"
pkgutil --expand-full "$stage/install.pkg" "$stage/check"
cmp "$app/Contents/MacOS/OmniRecovery" "$stage/check/Payload/OmniRecovery.app/Contents/MacOS/OmniRecovery"
cp "$stage/install.pkg" "$output"
