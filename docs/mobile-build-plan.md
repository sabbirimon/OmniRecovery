# Mobile recovery implementation plan

Updated on 2026-12-01 after reviewing the two available shared conversations, the later 25-page engineering blueprint, original specification, earlier feature requests, repository, and 0.3.11 release. Android and iOS mobile workflows have priority. Existing Dr.Fone and 3uTools inventories remain part of the requirement set. Proposed capabilities become supported after their acceptance tests pass.

## Status meanings

**Available** means an implemented entry point with stated limits. **Partial** means part of the workflow exists. **Planned** means implementation is open. **Qualification** means tests need the intended hardware or deployment. The source audit documents missing shared-message content.

[Project audit](PROJECT_AUDIT.md) · [Dr.Fone inventory](drfone-feature-inventory.md) · [3uTools inventory](3utools-feature-inventory.md) · [Capability matrix](capabilities.md)

## Mobile workflow requirements

| ID | Requested workflow | Status and next implementation |
| --- | --- | --- |
| M01 | Windows, macOS and Linux phone detection in File transfer mode | Partial. USB product presence and authorized ADB exist. File-transfer-only MTP browsing needs a separate adapter |
| M02 | Per-device model, specs, connection state and storage chart | Available for authorized Android. More reliable category byte counts and iOS details remain open |
| M03 | Multiple phones, independent windows and concurrent operations | Available. Qualify disconnect/reconnect, collisions and one-device job scheduling |
| M04 | Connection Doctor, driver guidance, missing DLL and competing ADB diagnosis | Partial. 0.3.12 adds selected-helper/version/state reports. Redacted diagnostic JSON is implemented. ZIP packaging, driver/service enumeration, signed helper delivery and long-lived tracking remain open |
| M05 | USB and wireless debugging, permission prompts and troubleshooting | Partial. ADB TLS pairing and setup instructions exist. Companion pairing and iOS Wi-Fi trust need implementation |
| M06 | Photos, music, video, documents, downloads and file manager | Available on authorized Android shared folders. Add MediaStore metadata, thumbnails, preview and pagination beyond bounded results |
| M07 | Messages, calls, contacts, apps, calendar, notes and mail | Partial. Imported SQLite records and export catalogues exist. Companion permission-based collection and additional database adapters remain open |
| M08 | Accounts, browser history and sessions, device identifiers and IMEI | Partial. Readable export categories exist. App-specific parsers and permitted device identifiers remain open. Session content requires explicit supported access |
| M09 | Direct selective scan from the selected phone | Partial. Current shared-file browsing exists. Guided backup/cache/trash discovery and acquisition-level selection remain open |
| M10 | Deleted-only recovery and active/deleted/carved classification | Partial. FAT32/TSK and image provenance exist. Phone shared files are current files. Add source-specific recovery routes and explicit allocation status |
| M11 | Before/after capture, capture history, backup compare and clone | Available within documented logical/image scope. Add resumable manifests and qualified whole-device imaging |
| M12 | PC-to-phone, phone-to-phone and earlier-backup restore | Available for selected file archives with optional transfer encryption. Full application state and OS migration remain open |
| M13 | Android logical acquisition, packages and logs | Partial. Shared folders and device information exist. Add fixed package/log/diagnostic profiles, per-source metrics and limits |
| M14 | Authorized root/custom-recovery partition imaging | Planned. Pin source identity, privilege and unreadable ranges. Validate using disposable phone data |
| M15 | iOS pairing, AFC media, logical backup and diagnostics | Partial. Backup/recovery-mode helpers exist. Add trust diagnostics, AFC explorer, backup service capability checks and real-device tests |
| M16 | Password-protected iPhone backups and Manifest.db mapping | Planned. Credential input, copied-backup decryption and domain/file mapping precede artifact extraction |
| M17 | Dedicated Android and iOS service pages | Available. Broader maintenance operations need implemented backends and hardware tests |
| M18 | Screen, camera and microphone over USB/Wi-Fi | Partial. scrcpy adapter exists. Qualify permissions, supported Android versions, connection loss and teardown on each host |
| M19 | Independent Android app for SD/OTG/accessible storage | Partial. Archive backup/restore and 0.3.12 selected-file inspection exist. Add directory/MediaStore indexing, Rust image scanner bridge and recovery output handling |
| M20 | iOS companion with report/media/backup import | Planned. Swift app, sandboxed imports, report reader and secure desktop pairing |
| M21 | Camera/PTP and IoT targets | Partial. gPhoto2 collection exists. Camera lab validation and protocol-specific IoT adapters remain open |

## Chat and backup requirements

| ID | Requested workflow | Status and acceptance work |
| --- | --- | --- |
| C01 | WhatsApp/Business local backup discovery and format identification | Partial. crypt extension selection and imported-file inspection exist. Discovery must label extension matches as candidates and confirm format in the decryptor |
| C02 | crypt12/14/15 with owner-supplied key file or 64-character key | Partial. 0.3.12 uses installed wa-crypt-tools with a supplied key file. Direct masked key entry, strong credential custody and broader backups need work |
| C03 | Recovery-key screenshot OCR with local confirmation | Planned. Keep OCR local, require owner confirmation and validate against the backup. Preserve key secrecy and distinguish extraction errors |
| C04 | Wrong key, missing key, corrupted backup and passkey formats | Partial. Helper failures discard unpublished output. Distinct wrong-key/authentication/corruption error classification remains open because the current helper adapter returns a combined failure. Qualify each actual backup format. Missing credentials require an available owner recovery route |
| C05 | WhatsApp chat/contact/group reconstruction and attachment matching | Partial. Supported SQLite text schemas and text exports exist. Joins, groups, reactions, message types and safe media resolution remain open |
| C06 | Signal local, Secure Backup and Desktop imports | Planned. Review each format and recovery-key method independently, then test known-answer backups |
| C07 | Telegram JSON and HTML imports | Partial. 0.3.12 imports JSON chat/account exports with rich text and relative attachment references. HTML, media resolution and deduplication remain open |
| C08 | Messenger, LINE, Kik, Viber, WeChat and other app records | Planned per-app parsers from authorized exports. Track versions and test data separately |
| C09 | SQLite pages, freelist, WAL, journal and superseded records | Partial. Active-record queries and FQLite report import exist. Copied database/sidecar recovery requires byte-location provenance and ground truth |
| C10 | Unified chat viewer, search, timeline and relationship graph | Partial. 0.3.12 adds imported-record search. Conversation navigation, normalized timestamps, graph and cross-source correlation remain open |
| C11 | HTML, PDF, JSON, CSV and CASE/UCO exports | Partial. JSON records and FQLite CASE import exist. Add safe static HTML, CSV formula protection and reproducible PDF rendering |
| C12 | Google Drive, Google Photos, WhatsApp cloud and iCloud | Partial. Selected Drive/Photos API helpers exist. OAuth qualification, provider-specific phone backups, iCloud and restore integrations remain open |

## Recovery, operation and interface requirements

| ID | Requested workflow | Status and next work |
| --- | --- | --- |
| R01 | Memory cards, HDD/SSD/NVMe, USB, UFS/eMMC and other storage | Partial. Raw images, SD labels and Linux read-only block capture exist. Media-specific source adapters and failing-device recovery remain open |
| R02 | FAT/exFAT/NTFS/ext/F2FS/APFS/HFS+/XFS/Btrfs/ZFS/NAND | Partial. FAT32 and installed TSK cover a documented subset. Add explicit parser support matrices and per-filesystem fixtures |
| R03 | RAW/EWF/AFF4/DMG/ISO/VMDK/VHD/VDI/QCOW2 and RAID | Partial. Raw/Android sparse exist. Independent container adapters and RAID assembly remain open |
| R04 | Partition discovery, lost/deleted partitions and overlays | Partial. MBR/GPT hints and TestDisk inventory exist. Validate damaged-table discovery and explicit derivative repair |
| R05 | Broad image/audio/video/document recovery and fragment reassembly | Partial. Core bounded formats, PhotoRec candidates and trusted-hash reconstruction exist. Measure coverage for each additional format |
| R06 | Corrupt media, reference-video, database and document repair | Partial. Selected structural repairs exist. New algorithms need reference fixtures and disclosure of substituted bytes |
| R07 | Failing-media imaging, error map, retry and resume | Planned. Integrate a reviewed ddrescue workflow or implement a bounded range state machine with crash recovery |
| R08 | Local, NAS, remote and cloud export destinations | Partial. Selected local/mounted paths and provider helpers exist. Destination identity, network durability, retry and approval checks need qualification |
| R09 | Scan logs, metrics, save/delete/restore/export | Available within local activity scope. Add resumable job history, source coverage and signed case events across every entry point |
| R10 | Malware checks, attack-log analysis and sample submission | Partial. Local sample/log checks and manual service route exist. Add reviewed offline scanner integration and explicit provider consent |
| R11 | Firmware flash, OS repair, recovery/DFU, reset and wipe | Partial. Selected recovery-mode transitions and approval plans exist. Execution needs device-specific implementation and sacrificial hardware tests |
| R12 | Screen lock, FRP, MDM, Activation Lock and password utilities | Track as owner credential or vendor recovery workflows. Generic bypass implementation remains outside the original credential-supplied design |
| R13 | Media conversion, HEIC, ringtones, dedup, compression, tags | Partial. New Android exact-duplicate inspection exists. Conversion/editing tools and near-duplicate validation remain open |
| R14 | Clean colorful UI, category icons, scrolling navigation, separate windows | Partial. Desktop shell and dedicated windows exist. Broader accessibility, localization and responsive QA remain open |
| R15 | Advanced settings wired to actual operations | Partial. Existing capture/mirror preferences exist. Add validated engine-specific profiles and reject unsupported combinations |
| R16 | Live/recorded network traffic and object reconstruction | Planned. Require explicit capture scope, stream reassembly and protocol-specific evidence. Encrypted payload reconstruction requires supplied session secrets |

## AI, API and assurance requirements

| ID | Requested workflow | Status and next work |
| --- | --- | --- |
| A01 | Local mobile, desktop-local and optional remote models | Partial. Aggregate scan and connection advice exists through desktop-local Ollama; CLI scan advice also supports an explicitly selected HTTPS provider. Mobile inference, provider discovery and authenticated pairing remain open |
| A02 | Recovery Guide, Device Doctor, Android/iOS, chat/file, forensic and report agents | Partial. Deterministic Device Doctor now exists. Build typed planner/executor/verifier around tested recipes and durable state |
| A03 | Third-party API, custom searches and autonomous operation | Partial. Bounded stdio scan API exists. Add scoped authenticated jobs, quotas, cancellation, replay and versioned schema |
| A04 | Keys and plaintext remain within approved scope | Partial. New chat adapter excludes key contents from reports and uses private temporary copies. OS credential stores, crash-dump controls and model input isolation need qualification |
| A05 | English/Bangla and voice guidance | Planned. Localization, translated error catalogue, speech consent and offline models |
| A06 | Plugin SDK/marketplace and WASM workers | Planned. Define a narrow provenance-preserving ABI and sandbox before loading community modules |
| A07 | Case store, content-addressed encrypted vault and independent verification | Partial. Verified captures, file archives and custody CLI exist. Transactional vault and crash recovery remain open |
| A08 | Named identities, RBAC, FIDO2/PIV/CAC and two-person integrity | Planned for the assurance profile. Bind every enforcement point and effect to authenticated identities |
| A09 | Retention, legal hold, classification, tenant isolation and mTLS | Planned. Server/VM deployment requires its own trust boundary and validation |
| A10 | FIPS provider, hardware keys, rotation and PQ-ready signatures | Planned. Select actual validated provider/environment and document the supported cryptographic suites |
| A11 | Air gap, signed offline updates, STIG/CIS and field kit | Planned deployment profiles. Offline local workflows exist. Enforced network denial and locked OS images need qualification |
| A12 | SBOM, reproducibility, provenance, fuzzing, pen test and certification evidence | Partial. Lockfiles, toolchain pinning and native CI exist. Publish measured evidence and commission independent work for certification |

## Acceptance milestones

1. **Baseline and connectivity.** Maintain this audit, run the existing suite, implement Doctor, and verify normal/unauthorized/offline/multiple/disconnected phones. Record helper path/version and host USB state independently. Qualify clean Windows 10/11, macOS Intel/ARM, Linux udev, Unicode paths and missing DLLs.
2. **Usable chat recovery.** Decrypt supplied WhatsApp fixtures with correct keys, reject wrong/corrupted input, publish only verified databases, and show bounded chat records. Expand attachment/group parsing and Telegram exports. Add Signal after its format-specific review.
3. **Acquisition jobs and cases.** Add versioned jobs, cancellation, checkpoints, retry maps and source identity. Connect desktop and companion through authenticated local pairing. Keep logs and integrity evidence with each capture.
4. **iOS acquisition and companions.** Verify pairing/trust, AFC, encrypted backup credentials, Manifest.db mapping and iLEAPP on real iPhone/iPad backups. Build the Swift companion for supported imports.
5. **AI workflow.** Provide named tool schemas with budgets and a deterministic executor. Begin with local advice and approved read-only recipes. Test prompt injection, missing tools, changed sources and model disconnects.
6. **Deeper recovery.** Add the filesystem/image adapters, SQLite sidecar recovery, fragment algorithms and media repairs with precision/recall and false-positive reports.
7. **Deployment and assurance.** Qualify installers, ARM/RPM and server/VM profiles, offline delivery, custody controls and signing. Advance assurance claims using the evidence and independent assessments required by the original specification.

Every milestone ends with tested entry points, actual package inventory, known limitations and updated requirements. Source-document additions should be reconciled here before dependent implementation begins.
