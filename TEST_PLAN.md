# Test plan and acceptance gates

Use the pinned Rust toolchain and lockfiles. Do not use private customer evidence in automated tests.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo fmt --manifest-path desktop/Cargo.toml --all -- --check
cargo test --locked --manifest-path desktop/Cargo.toml
node --check desktop/frontend/app.js
node --check desktop/frontend/workspace.js
gradle -p android testDebugUnitTest assembleDebug
```

The Android recipe uses JDK 21, Gradle 9.6.0 and Android Gradle Plugin 9.2.1. Native desktop builds require the host's Tauri/WebView prerequisites. CI recipes are in `.github/workflows/`.

| Workstream | Required acceptance cases |
| --- | --- |
| Windows connection | Clean standard-user installation; no Python; no ADB; missing DLL/OEM driver; Unicode/space/long paths; multiple ADB installations; unauthorized/offline/two phones; unplug/replug; bounded failure |
| Android acquisition | Explicit device selection; denied paths; source changes; disconnect; cancellation; partial output; manifest verification; selected phone cannot silently switch |
| Android app | Denied/partial SAF access; provider read errors; duplicate files; large documents; SD/OTG; process death; background work; low space; source and destination identity |
| iOS | Trust accepted/denied; drivers/service unavailable; normal/recovery/DFU distinction; backup interruption; missing manifest; correct/wrong password; supported backup generations |
| Chats | Actual correct-key crypt12/14/15 fixtures; wrong key; tampered/truncated backup; misleading extension; unsupported version; Unicode timestamps; missing media; WAL/journal; source hashes unchanged |
| Image recovery | Deleted metadata; overwritten ranges; fragmented files; duplicate/embedded signatures; malformed structures; bad sectors; output-full; verified source/output ranges |
| AI | Model unavailable; cloud disabled; malicious imported instructions; forged plan; unsupported operation; secrets excluded; deterministic recovery works without inference |
| Release | Native builds on Windows/macOS/Linux; package launch; Android APK checks; artifact digests; complete dependency notices/SBOM; signed release; clean install and upgrade |

Record pass/fail and actual environment for each case. [Observed 0.3.12 checks](docs/validation-2026-12-01.md) · [Device matrix](DEVICE_COMPATIBILITY.md). A phase remains partial when required hardware cases are unrun. Fuzz/property suites, sidecar recovery ground truth, mobile lifecycle instrumentation and complete supply-chain scanning remain open.
