# Device and host qualification

Updated 2026-12-01. Build compatibility does not imply device compatibility. The [validation record](docs/validation-2026-12-01.md) contains the current checks.

| Platform or path | Available entry point | Qualification status |
| --- | --- | --- |
| macOS Intel / ARM64 | Universal desktop and CLI build recipe | Intel host compilation and fixture checks; ARM64 cross-build does not substitute for ARM hardware tests |
| Windows x64 | Native portable packaging recipe, locally cross-built x64 desktop/CLI and USB-presence/ADB adapters | Windows 11 build 26300 recognized a physical Galaxy A20s. Direct WPD listing and two matching file reads passed with ADB unauthorized. WebView2 was already installed. |
| Linux x64 | Native DEB and CLI recipe, USB presence and ADB | 0.3.17 Debian package installed and rendered the toolbox on Ubuntu 22.04. Linux CLI scan and fixture USB checks passed. Physical phone testing on Linux remains open. |
| Samsung SM-A207F | Authorized shared-file browsing and scrcpy | 0.3.17 Windows: one shared volume and 751 root entries. Two independent 8,050-byte downloads matched SHA-256. The older macOS ADB check also read device details. |
| A202SH | Authorized ADB transport | 0.3.17 Intel macOS: direct MTP listed the phone and two independent 145,989-byte exports matched SHA-256. |
| Other Android OEMs | Authorized ADB transport | Physical Pixel, Xiaomi/Redmi and additional OEM cases remain open |
| Android File transfer / MTP only | Direct USB folder listing and verified local copy | Windows uses the portable-device shell, macOS uses bundled libmtp, Linux uses mounted GVfs or libmtp. See the [0.3.17 workflow checks](docs/workflow-verification-0.3.17.md) |
| Android 8+ companion | SAF selected-document access and archive restore/backup | APK build and pure Kotlin unit tests; picker, lifecycle, SD/OTG and low-space physical tests remain open |
| iPhone/iPad | Bundled AFC file browser and installed libimobiledevice backup helpers | Paired protocol fixture exercised folder navigation, export, upload and folder creation. Physical iPhone and Apple Windows driver tests remain open |
| iOS companion | Planned imported-content application | No Swift application shipped |
| scrcpy screen/camera/audio | Installed helper with explicit source/profile | Camera requires supported Android 12+; audio supported Android 11+. Exact device/host qualification is still needed |

For each physical run, record app/engine revision, host and architecture, phone model, OS/SDK/build, helper version/hash, cable/transport, authorization, requested scope, accessible and denied sources, interruption behavior, observed outcomes and manifest verification. Store actual identifiers privately; redact shared diagnostics by default.
