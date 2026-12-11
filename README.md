# OmniRecovery

[Computer and phone forensic workspace guide](docs/forensic-workspace.md) · [0.3.17 platform and hardware tests](docs/workflow-verification-0.3.17.md)

![OmniRecovery mark](desktop/frontend/icon.png)

OmniRecovery is an offline-first media recovery and forensic inspection toolkit with a Tauri desktop app, a Rust CLI, and an Android recovery companion. It scans images and readable file exports, captures before/after states, verifies source hashes, and packages selected files for transfer.

[Development status](DEVELOPMENT_STATUS.md) · [Project audit](docs/PROJECT_AUDIT.md) · [Mobile build plan](docs/mobile-build-plan.md) · [Visual guide](docs/visual-guide.md) · [User manual](docs/user-manual.md) · [Capability matrix](docs/capabilities.md) · [MIT license](LICENSE)

[Device acquisition and recovery](docs/acquisition-and-recovery.md) · [Requests and progress](docs/feature-status.md) · [Dr.Fone inventory](docs/drfone-feature-inventory.md) · [3uTools inventory](docs/3utools-feature-inventory.md) · [Open-source integrations](docs/forensic-integrations.md)

**Project status.** Development release. The desktop app and CLI acquire authorized Android shared files, iOS logical backups, and PTP camera files through host transport helpers. Physical device and enterprise assurance qualification are ongoing.

Version 0.3.17 adds direct Android File transfer (MTP) and a shared-media browser for trusted iPhones and iPads. Device Doctor, owner-key WhatsApp backup decryption, WhatsApp SQLite and Telegram JSON import, and local-model guidance are also available. See [Mobile workflows](docs/mobile-workflows.md) for setup, supported inputs and limits.

## Chat and local models

From **Toolbox → AI chat**, type a request and select **Open chat**. You can also press **⌘K** on Mac or **Ctrl+K** on Windows and Linux. Open **Browse commands and settings** to search for a tool or see its available settings. Try `Check phone trash` with an Android selected, or `Set USB mirror quality to Balanced`. Review the proposed action and choose **Apply plan**. Links to operations such as exporting files take you to the corresponding controls and destination picker.

Choose **Toolbox → Manage models** to see installed Ollama models, their sizes and a suggested model for your computer’s RAM. With Ollama running, you can download a model, follow its progress or cancel, select the default assistant, and remove a model after confirmation. Chat also accepts `Set default model to qwen2.5:0.5b` for an installed model and `Turn AI off`. Built-in commands and recovery work with AI off. Downloads start when you request them. [Model sizes and assistant modes](docs/automation.md)

![Local AI models dashboard with installed sizes, the default assistant selector and the recommended download for a 16 GiB computer](docs/images/local-model-dashboard.png)

*Example with two installed models. Your computer supplies the inventory and memory recommendation.*

## Recover phone media after deletion or formatting

| What you have | Where to start |
| --- | --- |
| A raw image of a phone SD card or readable phone storage | In **Scan media**, choose the image and select **Start combined media scan**. Choose a different drive for the output. The report groups matching bytes by SHA-256 and keeps the evidence from each search method. |
| A phone backup made before deletion or reset | In **Capture & clone**, choose **Scan a phone backup for media**. Select an Android shared-files export, an OmniRecovery phone capture folder or a readable modern iPhone backup. The iPhone importer uses the backup index to find media stored under hashed filenames. |
| An Android MediaStore database and its write-ahead log from the same acquisition | In **Scan media**, choose **Recover Android media history…**. Compare committed versions to find earlier media names, paths and sizes. The results are catalogue records. |
| A legacy Android `.thumbdata3-*` file | In **Recover Android media history…**, choose **Extract thumbnail previews…**. Each saved image is the verified preview from a cache slot. The report includes its dimensions, exact byte offset and SHA-256. |
| A saved Android Recovery case folder | In **Capture & clone**, choose **Scan a phone backup for media** and select the case folder. OmniRecovery checks each available file against the collector’s SHA-256 and identifies retained trash payloads and cached previews separately. |
| An authorized phone you want to preserve now | In **Capture & clone**, choose the phone and select **Forensic phone clone**. The receipt records the accessible scope, hashes, file count, bytes, elapsed time and verification results. |

A file can appear in the current filesystem, in a deleted directory entry, or only as recognizable bytes on the image. The combined report preserves those distinctions. A quick format can leave media behind even after it replaces the directory. On encrypted phone storage, erasing the encryption keys or overwriting or discarding the blocks can make old files unrecoverable. An earlier backup is a separate source of surviving copies. [Android file-based encryption](https://source.android.com/docs/security/features/encryption/file-based) · [Apple Data Protection](https://support.apple.com/guide/security-pdf/data-protection-sece8608431d/1/web/1)

**Split screenshots.** If part of a PNG was written elsewhere on the card, the scanner can test a second extent using the checksums stored inside the PNG. It saves a reconstruction only when the checksums pass, the pixels decode and the search yields a unique match. The **Reassembled PNG** result lists both source ranges in order. The manifest records the search limits and any ambiguous matches.

**What a wipe means for recovery.** In a disposable FAT image, a quick format left enough bytes to recover an MP4 and a WAV matching their original SHA-256 hashes. A zero-filled image of the same size returned zero media files. On a factory-reset Android phone that has lost its storage keys, check a backup made before the reset or a separate portable SD card. USB file transfer and ordinary ADB provide access to files the phone still exposes. [Android storage](https://developer.android.com/training/data-storage) · [NIST media sanitization guidance](https://csrc.nist.gov/pubs/sp/800/88/r2/final)

On a disposable unencrypted ext4 image, Linux deleted a PNG under `DCIM/Camera`. The directory scan lost the original name. The combined scan found the file by its signature and recovered all 1,641 original bytes. Overwriting those bytes in a second test image reduced the result to zero photos. These tests used storage images with known contents. [Recovery methods and inputs](docs/acquisition-and-recovery.md)

## Find another copy on a connected Android

In **My devices**, select an authorized Android phone and choose **Find surviving media copies**. Use USB debugging or an already paired Wireless debugging connection. Submit an empty search to look in shared messaging, download, trash and preview locations. Enter a remembered filename to narrow the results. If an earlier inventory gives the original SHA-256 and byte count, supply both to identify an identical copy under a different name. A file can survive in another app after its Gallery entry disappears. Each result shows its path, evidence and export action.

For a particular shared cache, enter its relative folder. Some Android builds allow ordinary ADB reads of a named external app cache. Access varies by phone. A header can identify candidates in extensionless, `.cnt` or `.exo` objects. To validate copied cache objects, choose **Capture & clone → Scan a phone backup for media** and select the exported folder. The backup report records the detected media type and saved file hash. A cache image associated with a video may be its poster frame.

On a phone with a readable Gallery2 cache, choose **My devices → Recover Android media history → Gallery cache on this phone**. Select the cache region and a local output folder. OmniRecovery reads that region and its matching index when available. It checks record checksums, saves decodable previews and records their source offsets. A JPEG associated with a video is reported as a preview. This workflow was also tested over USB with a disposable indexed cache on a physical AQUOS R7. [R7 verification](docs/recovery-acceptance-r7-device-r7.json)

Open the **Command workspace** (⌘K or Ctrl+K) with your phone selected. Try **Check phone trash** or **Find copies of holiday.jpg in Pictures on my phone**. Review the phone and folder, then run the check to see actual results in the conversation. The built-in commands work without a model. A locally installed Ollama model can explain the result counts. USB and Wi-Fi both use the authorization granted in Android. [Android debugging guide](https://developer.android.com/tools/adb#connect-to-a-device-over-wi-fi)

## Recover permanently deleted photos, videos and other files

1. In **My devices**, select the phone and choose **Recover permanently deleted files**. You can also open the same tool from **Scan media** or **Devices & storage**. **Browse phone trash** searches items still retained by the phone.
2. Choose an acquired raw image of the phone, SD card, partition or computer drive, or paste its absolute path. A mounted folder, MTP file browser or iPhone backup exposes only the files it contains. To recover from a backup made before deletion, open that backup in its corresponding workflow.
3. Choose **Deleted filesystem entries** and the file types you need. The default includes photos, video and audio. Enable **Include accessible hidden files from the image** to also copy allocated files with supported hidden attributes or dot-prefixed paths. Start with automatic partition detection. If you know the partition layout, enter its starting sector and the image’s sector size. Select a destination on another drive with room for the staging copy and recovery output.
4. Watch the scan panel for the current phase, elapsed time and available byte or file counts. Inspect the per-file results, per-volume status and saved manifest. A deleted directory entry preserves evidence of a deletion. The bytes in a freed extent may have since changed. If metadata is missing, try **Whole-image signature carving** on the same source. These candidates have unknown deletion status. [Sleuth Kit recovery](https://www.sleuthkit.org/sleuthkit/man/icat.html) · [PhotoRec](https://www.cgsecurity.org/testdisk_doc/photorec.html)

![Recovery dialog showing one deleted MP4 and one WAV with the FAT hidden attribute](docs/images/deleted-media-recovery.png)

*From a synthetic FAT training image. The deleted video appears as `_LIP.MP4` because its original first filename character was lost. The WAV file still had an allocated directory entry and the hidden attribute.*

No phone companion is required to analyze an acquired image, browse authorized shared media or inspect a supported backup. The Android companion can inspect user-selected readable files and produce an importable report. Permanently deleted internal files can be unrecoverable after encryption-key loss, discard or overwrite. [Android storage encryption](https://source.android.com/docs/security/features/encryption/file-based) · [Mobile workflows](docs/mobile-workflows.md)

Use **Repair files** on a copy when media exists but won’t open. Use **Automation** for a manual, reviewed or automatic investigation. Local model downloads are optional. [AI modes and providers](docs/automation.md)

## Open the desktop app

Get the macOS universal DMG, Windows x64 portable ZIP and separate executables, Linux x64 DEB and standalone CLI from [GitHub Releases](https://github.com/sabbirimon/OmniRecovery/releases). The Android companion APK is available with current Android preview releases. On macOS, open the DMG and drag **OmniRecovery** into **Applications**. The icon is a white ring with teal data tiles on a navy square. The macOS bundle is ad hoc signed and unnotarized. The Android APK is debug signed.

Open **Toolbox → Scan media → Try demo** to scan a synthetic image and review its JPEG, PNG, MP4 and WAV findings. Use **My devices** for USB and Android Wireless debugging and **Devices & storage** for macOS disk inventory. Use **Capture & clone** to collect connected devices and save a before/after pair, and **Phone clone** to transfer selected files to Android. On macOS, saving recovered media requires a verified separate physical drive. See the [desktop guide](docs/desktop.md).

## Try the development CLI

The macOS app includes `/Applications/OmniRecovery.app/Contents/MacOS/omnirecovery-cli`. The Windows CLI executable runs from PowerShell. For normal Android file transfer, open **My devices → USB file browser**. The Windows edition includes ADB and scrcpy for authorized device operations and mirroring. You can also use the standalone CLI. [Windows setup guide](docs/windows-setup.md)

From source, with Rustup available, build using `cargo build --release --locked`. The CLI accepts readable images and exports and can collect through a selected local USB helper. Use synthetic fixtures during development.

To build everything the product ships — the CLI, the Rust test suite, the macOS `.app` and
`.dmg`, and the Android phone APK — use the single build script:

```sh
./build-all.sh              # everything
./build-all.sh cli          # CLI and tests only
./build-all.sh desktop      # CLI and the Tauri desktop app
./build-all.sh android      # the Android phone app only
./build-all.sh clean        # remove build outputs first, then build
```

The script needs Rust 1.99.1 with the `aarch64-apple-darwin` and `x86_64-apple-darwin` targets
installed (`rustup target add aarch64-apple-darwin x86_64-apple-darwin`), Node.js for the
embedded-UI check, and the Android SDK for the Gradle stage.

```sh
./target/release/omnirecovery scan userdata.img
./target/release/omnirecovery scan sd-card.dd --storage memory-card
./target/release/omnirecovery scan disk.dd --storage hdd --offset 1048576 --length 67108864
./target/release/omnirecovery compare before.img after.img
./target/release/omnirecovery inventory android-export/
./target/release/omnirecovery compare-exports before-export/ after-export/
./target/release/omnirecovery repair damaged.png
./target/release/omnirecovery backup-files previous-phone-export/ transfer.omnibackup
./target/release/omnirecovery catalog previous-phone-export/ --query DCIM
./target/release/omnirecovery verify userdata.img
```

The image scan verifies the input SHA-256 before and after analysis. It decodes contiguous JPEG, PNG and uncompressed 24/32-bit Windows V3 BMP images and checks the container structure of supported MP4 and MOV video and PCM WAV audio. Use `--media mov` or `--media wav` to filter. The JSON includes source offsets, lengths, digests, offline triage counts, confidence reasons and skipped ranges. The Rust library verifies and recovers the exact reported byte range from a single full-source verification read.

Run `omnirecovery scan --help` to list storage profiles and range options. `--storage` records the operator-supplied media type in JSON. Byte-range options limit carving, with offsets relative to the original logical image and SHA-256 covering the complete input file.

Open the [offline report viewer](ui/review.html) in a browser to filter scan findings and review repair assessments. See [Repair and phone transfer](docs/repair-and-transfer.md) for supported corruption patterns, archive creation, and restore instructions.

See the [Android recovery workflow](docs/android-recovery.md) for supported inputs, limits and pre/post interpretation. Run `cargo test --locked` to generate and verify the synthetic fixtures.

## Planned operating model

- An examiner can run deterministic recovery recipes locally against evidence already admitted to a case. An autonomous runner or a local model can use the same bounded job interface under a named operator's delegation.
- Device acquisition, evidence export, case deletion and destination sanitization require two distinct authorized people in the high-assurance design. An agent cannot supply either approval.
- The original medium stays outside the recovery workspace. The vault preserves acquired bytes, unreadable ranges, source context and signed custody history. A recovery result identifies its source byte ranges and records whether it is complete, partial or unverified.
- The standalone air-gap profile has an operating-system-enforced network deny policy. A separately deployed lab profile uses an isolated network, mutual TLS and tenant-scoped case storage. Both profiles omit telemetry.

## Design documents

| Document | Review scope |
| --- | --- |
| [Desktop app](docs/desktop.md) | Native app, guided recovery, supported inputs and host builds |
| [Visual guide](docs/visual-guide.md) | Toolbox map and before/after capture flow |
| [User manual](docs/user-manual.md) | Installation, recovery, Android transfer, logs and agent commands |
| [Android recovery workflow](docs/android-recovery.md) | Current commands and expected results after deletion, format or flash |
| [Repair and phone transfer](docs/repair-and-transfer.md) | Deterministic repair, encrypted archive format and Android restore procedure |
| [Cross-platform product design](docs/product-design.md) | Competitor reference workflows, shared theme and implementation priorities |
| [System architecture](docs/architecture.md) | Process boundaries, acquisition, custody, cryptography, identity and deployment |
| [Architecture decisions](docs/decisions.md) | Proposed technology and sequencing choices, with exit criteria |
| [Agent and automation interface](docs/automation.md) | Delegation, typed jobs, offline models and integration contract |
| [STRIDE threat model](docs/threat-model.md) | Trust boundaries, abuse cases, verification and residual risks |
| [Capability matrix](docs/capabilities.md) | Host and target platforms, media, acquisition levels and recovery limits |
| [Assurance and compliance mapping](docs/assurance.md) | Standards, control ownership, supply chain and assessment |
| [Validation plan](docs/validation.md) | Ground truth, release gates, failure injection, fuzzing and benchmarking |
| [Roadmap and build plan](docs/roadmap.md) | Monorepo layout, phased deliverables and review decisions |

## Support OmniRecovery

Contributions support device compatibility testing, release maintenance, and recovery documentation. [Offer hardware or compute credits](https://github.com/sabbirimon/OmniRecovery/issues/new?title=Sponsorship%20offer)


### Donate BNB

Send **BNB on BNB Smart Chain (BEP-20)** to `0x62d9Ef786555B59c218498B4ea94419951419A71`.

![QR code for the BNB Smart Chain receive address](desktop/frontend/donation-qr.gif)

## Authorized use

Work only with data and devices you have permission to examine. Before acquisition, record the legal basis or consent, acquisition scope and handling restrictions under a case number. Store the supporting materials in the restricted case record. Device credentials belong in the trusted operator interface. A laboratory should qualify its exact hardware, software and procedures on known-answer cases before relying on results in an examination.
