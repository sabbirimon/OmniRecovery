#!/bin/bash
# One-command build for OmniRecovery.
#
# Builds every artifact this product ships, in the order that keeps the
# work valid:
#
#   1. the Rust CLI            (target/release/omnirecovery)
#   2. the Rust test suite    (cargo test --locked)
#   3. the Tauri desktop app  (universal .app + .dmg for macOS)
#   4. the Android phone app  (Gradle assembleDebug)
#
# Every step is strict (`set -euo pipefail`), so a failure in one stage
# stops the run rather than leaving a half-built artifact behind.
#
# Usage:
#   ./build-all.sh              # everything
#   ./build-all.sh cli          # CLI + tests only
#   ./build-all.sh desktop      # CLI + Tauri desktop app
#   ./build-all.sh android      # Android phone app only
#   ./build-all.sh clean        # remove build outputs first, then build
#
# Environment:
#   OMNIRECOVERY_CARGO   cargo binary to use (default: cargo on PATH)
#   OMNIRECOVERY_SKIP_TESTS=1   skip the cargo test stage
#   ANDROID_HOME          Android SDK, needed by the Gradle stage

set -euo pipefail

project=$(cd -- "$(dirname -- "$0")" && pwd)
cargo_bin=${OMNIRECOVERY_CARGO:-cargo}
stage=${1:-all}

if ! command -v "$cargo_bin" >/dev/null 2>&1; then
  # The Rust toolchain is installed by rustup into ~/.cargo/bin, which is
  # not always on a non-interactive PATH.
  if [ -x "$HOME/.cargo/bin/$cargo_bin" ]; then
    cargo_bin="$HOME/.cargo/bin/$cargo_bin"
  else
    echo "error: '$cargo_bin' not found. Install Rust 1.99.1 (see rust-toolchain.toml)." >&2
    exit 1
  fi
fi

log() { printf '\n=== %s ===\n' "$1"; }

clean() {
  log "Cleaning build outputs"
  rm -rf "$project/target" "$project/desktop/target" "$project/android/app/build" \
         "$project/android/build" "$project/android/.gradle"
  echo "cleaned."
}

build_cli() {
  log "Building the Rust CLI"
  "$cargo_bin" build --manifest-path "$project/Cargo.toml" --locked --release
  echo "CLI: $project/target/release/omnirecovery"
}

run_tests() {
  if [ "${OMNIRECOVERY_SKIP_TESTS:-0}" = "1" ]; then
    log "Skipping the Rust test suite (OMNIRECOVERY_SKIP_TESTS=1)"
    return
  fi
  log "Running the Rust test suite"
  "$cargo_bin" test --manifest-path "$project/Cargo.toml" --locked
}

build_desktop() {
  log "Building the Tauri desktop app"
  if ! command -v node >/dev/null 2>&1; then
    echo "error: node is required to verify the embedded UI." >&2
    exit 1
  fi
  # package-macos.sh builds both Apple slices, verifies the embedded UI
  # and produces the .app and the .dmg.
  OMNIRECOVERY_CARGO="$cargo_bin" bash "$project/desktop/package-macos.sh"
}

build_android() {
  log "Building the Android phone app"
  if [ -z "${ANDROID_HOME:-}" ] && [ -d "$HOME/Library/Android/sdk" ]; then
    export ANDROID_HOME="$HOME/Library/Android/sdk"
  fi
  ( cd "$project/android" && ./gradlew assembleDebug )
  echo "APK: $project/android/app/build/outputs/apk/debug/"
}

case "$stage" in
  all)
    build_cli
    run_tests
    build_desktop
    build_android
    ;;
  cli)
    build_cli
    run_tests
    ;;
  desktop)
    build_cli
    build_desktop
    ;;
  android)
    build_android
    ;;
  clean)
    clean
    build_cli
    run_tests
    build_desktop
    build_android
    ;;
  *)
    echo "usage: $0 [all|cli|desktop|android|clean]" >&2
    exit 2
    ;;
esac

log "Done"
