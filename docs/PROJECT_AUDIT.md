# OmniRecovery project audit

Reviewed on 2026-12-01. The starting commit is `211fce7302ed16bd4f0558e652ac22fb77feffb1`, corresponding to the 0.3.11 preview. This audit compares repository implementation, earlier user requests, the original attached specification, and the available shared conversation. It records product implementation separately from hardware qualification and proposed assurance controls.

## Source review

Two shared conversations were reviewed. Both expose the recovery expansion plan, repository suggestions, Android and iOS applications, chat backup handling, AI tools, connection diagnostics, and milestones. Four follow-up assistant answers render elapsed times without their answer bodies. The first implementation master prompt ends after “Use.” The second exposes the role, five target platforms, AI requirement, and “Build working, tested functionality,” then stops. Those shared-page answer bodies remain unavailable. The subsequently supplied 25-page engineering blueprint provides a fuller implementation brief on pages 20-22; it is reviewed as requirements material, not as a verified audit of this repository. The PDF itself states that its author did not have the repository URL. Its private source has not been copied into this repository.

The second share adds explicit format-specific treatment of WhatsApp passwords, 64-character keys and newer passkey-protected backups. crypt15 compatibility is not evidence of passkey-backup compatibility. It also requests local confirmation of OCR-derived keys, per-format Signal support, and a PDF of the roadmap.

The source is an evolving requirements input. Features and security claims in third-party prose require verification against implementation and test evidence. The open-source integration inventory records reviewed revisions and corrects the shared plan's usbmuxd license claim using upstream's GPL-2.0 text.

[Repository integration inventory](forensic-integrations.md)

## Module inventory and review scope

| Module group | Main implementation |
| --- | --- |
| Source, image and metadata | `source.rs`, `media.rs`, `media/audiovisual.rs`, `partitions.rs`, `fat32.rs` |
| Acquisition and phones | `acquisition.rs`, `android_wifi.rs`, `device_service.rs`, `device_doctor.rs`, `phone_browse.rs`, `phone_transfer.rs` |
| Recovery and analysis | `repair.rs`, `repair/office.rs`, `reconstruct.rs`, `artifacts.rs`, `telegram.rs`, `chat_backup.rs`, `external_analysis.rs` |
| Export and integrity | `backup.rs`, `catalogue.rs`, `snapshot.rs`, `custody.rs` |
| Providers and advice | `cloud.rs`, `http.rs`, `ai.rs` |
| Entrypoints | `lib.rs`, `main.rs`; Tauri `main.rs`, `workflows.rs`, `tool_window.rs` |
| Desktop platform boundaries | `devices.rs`, `destination.rs`, `records.rs`, `security.rs`; HTML/CSS/JS frontend |
| Android | `MainActivity.kt`, `TransferArchive.kt`, new `FileInspection.kt` and JUnit checks |

The tree, manifests, CI, documentation and relevant changed execution paths were reviewed. Existing tests were run before changes. This is an implementation/gap audit, not an exhaustive line-by-line security review of every legacy parser. The 29-repository upstream snapshot records metadata/license retrieval; it does not assert that every upstream function has been reviewed or integrated.

## Actual architecture

```mermaid
flowchart TD
    Desktop[Tauri desktop and native file dialogs] --> Core[Rust library]
    CLI[CLI and bounded stdio scan interface] --> Core
    Core --> Image[Raw and Android sparse images]
    Core --> ADB[Installed ADB and scrcpy]
    Core --> IOS[Installed libimobiledevice helpers]
    Core --> Camera[Installed gPhoto2]
    Core --> Parsers[Installed LEAPP, TSK, TestDisk, PhotoRec, wa-crypt-tools]
    Core --> Reports[Verified acquisitions and JSON reports]
    Android[Android Kotlin companion] --> Archive[Portable file backup format]
    Archive --> Core
    Core --> Advisory[Optional aggregate-only model advice]
```

The architecture document describes a future case service, tenant vault, worker supervisor, and authenticated job gateway. The current Rust CLI and Tauri command handlers call the library directly. The Kotlin companion independently implements the archive format. Third-party parsers run as child processes with selected inputs and limits. Operating-system sandbox enforcement remains unqualified.

## Implementation and gaps

| Area | Implemented baseline | Remaining work and validation |
| --- | --- | --- |
| Source I/O | Regular-file validation, no-follow checks, bounded raw/sparse reads, skipped-range reporting | Immutable source enforcement across all hosts, failing-media range maps, resumable acquisition |
| Acquisition | Android shared-folder pull and device-info export, iOS backup helper, PTP camera helper, Linux read-only block capture | Actual iPhone/camera lab tests, iOS credential input, physical MTP/AFC qualification, privileged phone partition access, IoT adapters |
| Device detection | USB product inventory on Windows/macOS/Linux, USB ADB transport checks, wireless debugging, independent phone windows | Long-lived device tracking, complete driver health diagnosis, reconnection/resume tests across OEMs |
| Recovery | JPEG/PNG and selected video/audio carving, FAT32 deleted entries, selected TSK extraction, TestDisk listing, PhotoRec adapter | Wider filesystem and format corpus, automatic fragment assembly, calibrated recovery estimates, RAID and virtual image adapters |
| Repair | Specific JPEG/PNG, MP4/MOV, PCM WAV and Office ZIP repairs, reference-hash fragment reconstruction | Reference video reconstruction, broader container repair and independent decoder qualification |
| Artifacts | SMS/call/contact SQLite queries, WhatsApp text, LEAPP adapters, FQLite report import | WAL/freelist/journal recovery, full app database compatibility, timeline and entity correlation |
| Backup/transfer | Optional-encryption file archives, verification, selective Android delivery, before/after comparison | Full OS/app restore, resumable jobs, native cross-platform messenger migration |
| AI/API | CLI model advice over aggregate scan metrics and bounded scan stdio | Desktop/mobile agent UI, typed multi-step planner/executor/verifier, authenticated desktop pairing, server API and tenant isolation |
| Custody | Ed25519 CLI events, verification and checkpoint support, separate unsigned desktop activity logs | Named authenticated identity, RBAC, hardware MFA, enforced two-person integrity, vault, retention and legal holds |
| Cloud/security | Selected Drive and Photos API helpers, local sample/log checks, manual VirusTotal route | Live OAuth qualification, cloud phone backups, a qualified malware engine and explicitly scoped sample submissions |
| Platform distribution | Mac universal DMG, Windows x64 portable executables, Linux x64 DEB/CLI and Android APK recipes | iOS app, Linux ARM/RPM/AppImage/Flatpak, signed/notarized releases, enterprise/VM/hardware qualification |
| Assurance | Design and threat-model documents, pinned Rust toolchain and lockfiles, three-host synthetic CI | Fuzz targets, SLSA provenance, SBOM publication, reproducible-release proof, external penetration test and certification |

## Changes in the 0.3.12 work

- Device Doctor exports a redacted summary by default, with a CLI option for detailed local identifiers. It exposes helper selection, alternative ADB installations, runnable ADB version, USB phone states, operating-system phone presence, and actionable setup guidance. It is available through the CLI and desktop.
- WhatsApp decryption invokes an installed `wadecrypt` helper with a private copy of an owner-supplied key file. Successful output must pass SQLite checking and hashing before publication. Temporary results from failed decryption are discarded.
- Chats & records reads supported legacy/current WhatsApp SQLite schemas and Telegram Desktop JSON exports. It supports bounded search and JSON export with the source hash and original timestamp representation.
- Desktop Automation exposes local-model advice for aggregate scan metrics or connection status codes. It has no execution tools and does not receive keys, message text, phone IDs, or helper paths.
- The Android companion adds inspection of selected accessible files, header/name format hints, SHA-256 hashes, exact duplicates, and verified JSON report saving. Its file inspection uses Android's document picker and existing permission boundary.

These changes begin the mobile roadmap. The complete product specification continues in the requirement matrix and acceptance milestones below.

[Mobile implementation plan](mobile-build-plan.md)

## Test evidence and open hardware checks

The unmodified 0.3.11 baseline passes the local Rust test suite. Earlier release evidence includes Samsung SM-A207F shared-file browsing and screen preview on Intel macOS, plus synthetic Windows transport and Linux USB-presence tests. These earlier results do not establish current device availability or every OEM's compatibility.

Record current checks, exact tool revisions and limits in [validation results](validation-2026-12-01.md). A release remains a preview while the relevant device, permission, interruption and security acceptance cases are open.

Version 0.3.17 adds direct MTP browsing and trusted iOS shared-media access. See [host and workflow verification](workflow-verification-0.3.17.md).
