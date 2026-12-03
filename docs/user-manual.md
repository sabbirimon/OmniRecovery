# User manual

[Computer and phone forensic workspace guide](forensic-workspace.md)

## Install and start

| Platform | Package | Start |
| --- | --- | --- |
| macOS | Universal installer `.pkg` or portable app archive `.zip` | Run the installer, or extract the archive and open **OmniRecovery.app**. Choose **Toolbox → Scan media → Try demo** |
| Windows x64 | Portable ZIP or desktop `.exe` | Use the Windows setup guide to configure Android Platform-Tools, OEM USB drivers, and scrcpy. The CLI emits JSON. [Windows setup](windows-setup.md) |
| Linux x64 | Desktop and CLI `.deb`, or standalone CLI `.tar.gz` | Install the Debian package and open **OmniRecovery** from the desktop menu, or run the standalone `omnirecovery` CLI |
| Android | Debug companion `.apk` | Inspect selected accessible files, create encrypted file backups, or verify and restore transfer archives |

See the [visual guide](visual-guide.md) for navigation. Use trusted, immutable inputs for evidence examination. The desktop distribution is a development build. The macOS bundle has no Developer ID notarization and the Android APK is debug signed.

## Use chat and choose a local model

1. In **Toolbox → AI chat**, enter a request and choose **Open chat**. To see available operations and setting values, type `/commands` or open **Browse commands and settings**. Typing a draft on the Toolbox leaves it available for review.
2. With an authorized Android selected, try `Check phone trash`. Choose **Review command** and **Apply plan**. The result in chat comes from that phone. To find a named file, try `Find copies of holiday.jpg in Pictures on my phone`.
3. To enable local model answers, start Ollama on this computer and open **Toolbox → Manage models**. Choose an installed model under **Default assistant**, or download one from the dashboard. The recommendation includes an approximate download size. The progress bar tracks the current layer.
4. With a model selected, prefix an explicit command with `/run`, for example `/run Set USB mirror quality to Balanced`. To change the default from chat, type `Set default model to qwen2.5:0.5b` with that tag installed. Type `Turn AI off` to return to built-in commands. [Assistant modes and model sizes](automation.md)

## Scan, preview and recover

1. Open **Scan media** and choose **Disk image**, **Folder**, **Single file**, **Active mounted volume**, or a local phone export. For a mounted volume on macOS, select **Scan files** from **Devices & storage**.
2. Choose the desired file types and optional filename search. Folder and phone-export catalogues recognize photos, videos, audio, documents, logs, contacts, message and call exports, databases, account exports, browser exports, archives and other files by name or extension. Select a file to calculate its SHA-256 and preview a verified standalone JPEG or PNG when available.
3. For disk images, choose **All supported media**, **JPEG**, **PNG**, **MP4 video**, **MOV video**, or **WAV audio (PCM)**. Optionally set a byte range and start the scan. Review offsets, SHA-256, verification reasons and partition origin. The offline triage counts separate decode-verified photos, container-verified media, candidates cut short at a source boundary, rejected structures and validation limits. Listed MBR and CRC-verified GPT partitions are shown when available. A backup-only GPT entry is a partition candidate. A file's presence in the image cannot establish a prior deletion by itself.
4. On macOS, **Save recovered file** or **Recover a copy** verifies a destination on a different directly attached physical disk. A saved copy is verified by reading it back. **Save report** exports JSON findings. Destination media may be a local disk or external drive when the separate-disk check passes. For reports and archives, a mounted NAS or cloud-synced folder can also be selected in the system dialog. Its provider handles any synchronization.

Image carving uses contiguous observed bytes. MP4 and MOV support covers selected conventional non-fragmented files with a video track and one media-data box. MOV detection requires a QuickTime file-type atom. The reported range ends with the core movie or media-data box, so optional trailing boxes may be omitted. WAV support covers integer PCM in RIFF. The app checks container structure and sample bounds and displays verification details without playing the file. The limits are 16 MiB per photo candidate and 128 MiB per video or WAV candidate. Use the Sleuth Kit adapter to list deleted entries on supported file systems. Fragmented file reconstruction requires additional support.

## Capture, compare and clone

Open **Capture & clone → Before & after**, select a folder or an existing image, then choose **Capture before**. When the later state is available, select it and choose **Capture after**. **Compare saved captures** compares that saved pair, including after reopening the app. In **Compare captures** you can also choose two independently prepared images or export folders. A changed file hash indicates changed bytes. Differences in scope, missing regions or unavailable files can also produce before-only and after-only observations.

**Connected device** captures authorized Android files, iOS logical backups, or supported PTP camera files. **Backup history** verifies completed captures in the selected output folder.

Folder snapshots store relative paths and hashes. Image snapshots store the source hash and validated media observations. **Clone image file** copies the bytes of an existing image to a verified separate drive on macOS. The app does not acquire a physical image by choosing that action.

## Android and iOS

Open **Device service** and select **Android** or **iPhone & iPad**.

- **Android service** detects USB and paired Wi-Fi debugging connections. Select a phone to read specifications or open **Capture & clone** with that phone selected. **Detect fastboot** checks for a device already in fastboot mode. **Open Screen mirror** opens a separate scrcpy window with the current transport selected.
- **iPhone & iPad service** separates normal-mode USB detection from Recovery and DFU detection. Unlock the device and approve its trust prompt for a logical backup. In normal mode, select the device and choose **Capture iOS backup** or **Enter Recovery Mode**. A device detected in Recovery can be selected for **Exit Recovery Mode**. DFU reports its status. Entering or exiting Recovery restarts the device.
- **Firmware preflight** verifies a selected firmware file against the vendor SHA-256 you supply. It saves a review plan bound to the case, exact device model and target identifier.

Android uses Android SDK Platform-Tools. Enable USB debugging on the phone and approve its fingerprint, or pair it under **My devices → Wireless**. iOS USB workflows use libimobiledevice and libirecovery. [Android debugging guide](https://developer.android.com/tools/adb) · [libimobiledevice](https://github.com/libimobiledevice/libimobiledevice) · [libirecovery](https://github.com/libimobiledevice/libirecovery)

In **Forensics → Review phone exports**, choose Android or iOS, select your export folder, and select categories such as SMS and messages, call history, contacts, mail, chat exports, WhatsApp, Messenger, or device info and IMEI files. These are filename and path hints. The catalogue lists and hashes selected files. It does not extract individual messages, read an IMEI directly from a phone, decrypt private app backups, or bypass phone permissions.

### Browse a connected Android phone

Open **My devices** and select the phone. Choose **Device details** for its Android build, display, battery, memory, and shared storage. Choose **Browse files** or a category in the sidebar to open the phone’s file manager in its own window. Open folders under **Files**, use the breadcrumb to move back, or switch to **Photos**, **Videos**, **Music**, **Documents**, or **Downloads**. Use **Find files** to filter by name or path and **Save copy** to export an individual result. For JPEG and PNG images up to 16 MiB and 32 megapixels, **Preview** opens a resized image from the selected phone. **Save copy** exports the original and checks it against a SHA-256 digest from the phone.

If the connection needs authorization, open **Connection setup** and complete the device prompt. The Android recovery file manager uses authorized USB or Wireless debugging. The separate USB file browser reads files exposed in File transfer mode. It lists standard shared folders and reports when the listing reaches its limit. For private records such as SMS, calls, contacts, and chat histories, use a readable export or supported backup.

On Windows, macOS, and Linux, **File transfer** (MTP) can stay enabled. Choose **My devices → USB file browser → Android** for MTP browsing without USB debugging. Choose **iPhone or iPad** to open a trusted phone’s shared media. Use a writable shared folder to create a folder or copy a local file onto the iPhone. Android capture, device details and screen mirroring use ADB. Install Android Platform-Tools and approve the debugging prompt on the unlocked phone. Linux may also need the distribution's Android USB udev rules. **My devices** shows recognized USB phones while they are waiting for debugging setup. [Android USB setup by platform](https://developer.android.com/studio/run/device)

To look for deleted items, check the phone's Gallery or file manager Trash and any earlier backups. **My devices** shows current shared files. For a readable image of a removable card, use `undelete-fat32` on FAT32 or `tsk-deleted` with an installed Sleuth Kit for supported filesystems. [Deleted-file recovery workflow](acquisition-and-recovery.md)

### Work on several phones

Connect and authorize each phone. In **My devices**, select one phone and choose **Open separate workspace**. Return to the main device list, select the next phone, and open its workspace. You can browse and capture in both windows at once. Each window checks its assigned phone before running a live operation, keeps its own results, and stores separate Before and After snapshots.

If an assigned phone disconnects, reconnect it and select **Refresh devices** in that window. For saved images, open a separate **Scan media** tool window for each image.

### Transfer selected phone files

1. From the selected phone, choose **Phone clone**. You can also open it from the sidebar and select the source manually.
2. Choose the target Android USB phone or **Save archive to this computer**. **Swap phones** reverses the direction when you have selected two different USB phones.
3. Select the shared folders to transfer. If the source is a local export, use **Review files** to select individual items.
4. For encryption, select **Encrypt this archive with a passphrase** and enter the same passphrase twice. Choose **Send archive to phone** or **Save archive**. For a connected target, OmniRecovery compares the transferred archive's SHA-256 with the desktop copy.
5. In the Android companion on the target, select the archive from **Downloads**, choose the output folder, and select **Verify and restore files**. Enter the same passphrase only if you encrypted the archive.

To transfer individual computer files, use **Quick transfer** or drop them onto the phone illustration on the selected Android USB device page. The selected phone becomes the target. Review the selection and confirm the transfer.

Unencrypted transfers require Android companion 0.3.10 or newer. [Transfer formats and setup](repair-and-transfer.md)

## Verification, security and logs

In **Forensics**, use **Deleted entries · The Sleuth Kit** with a raw image and installed `fls`. Choose a deleted file from the listing to recover a candidate with `icat`. The saved reports include the image hash, helper version, and filesystem geometry. Use TestDisk for partition inventory, PhotoRec for file signature carving, or import a FQLite CASE JSON-LD report. **Mobile artifact analysis** opens an Android export in ALEAPP or an iOS export or unencrypted backup in iLEAPP using a trusted local checkout and Python environment. [Forensic tools and setup](forensic-integrations.md)

- **Forensics** verifies a file in two read passes, scans an acquired image using optional byte offset, length and media arguments, and clones an acquired image to a separate physical drive on macOS. Add a case identifier for the unsigned JSON report and local activity summary. The image scan reports coverage, elapsed time, findings, rejections and source SHA-256. The clone reports bytes, elapsed time and readback SHA-256. Live-device acquisition requires a separate workflow.
- **Repair files** handles specific JPEG and PNG damage, selected PCM WAV header fields, a final `moov` or `mdat` box size in supported MP4 or MOV, and the ZIP directory size or offset of supported DOCX, XLSX and PPTX packages. It assesses files up to 16 MiB and requires a trusted original SHA-256 except for the supported PNG end-marker repair. Missing media samples, corrupt Office XML and PDFs are outside this repair scope.
- **Security scan** runs a selected sample through a locally installed ClamAV with its existing signature database. Alternatively, review a UTF-8 text log for supported security indicators. A no-detection result is limited to the engine and signatures used. Public scanning services may share sample files, so handle any submission separately from the app. [ClamAV scanning guide](https://docs.clamav.net/manual/Usage/Scanning.html), [VirusTotal private scanning](https://docs.virustotal.com/docs/private-scanning)
- **Scan logs** records timing, scope and outcome of scans, captures, security checks and verification. Select a record to export JSON. **Delete log** moves it to **Deleted logs**, where **Restore log** brings it back. These local activity records are separate from a future signed custody ledger.
- **Sanitize** prepares a media-specific plan for review. The destructive step requires an evidence-free target, qualified method, and dual authorization. SHA-256 may document readback verification after an applicable overwrite. [NIST SP 800-88 Rev. 2](https://csrc.nist.gov/pubs/sp/800/88/r2/final)

## Local automation

On macOS, call `/Applications/OmniRecovery.app/Contents/MacOS/omnirecovery-cli`. On Windows, use the companion CLI executable. Commands such as `catalog PATH --query DCIM`, `verify FILE`, and `scan IMAGE` emit JSON.

`agent PATH` accepts one JSON request per line with a scope set by the launch path. It serves read-only `search` and `verify` requests and accepts up to 1,024 requests of up to 4 KiB per session. It exposes no network listener.

```json
{"operation":"search","query":"DCIM","category":"photo"}
{"operation":"verify","path":"DCIM/IMG_0001.jpg"}
```

Review the [security design](architecture.md) before connecting an external agent to case data. Use only sources you have permission to inspect.

## New mobile and chat workflows

See the [0.3.12 mobile guide](mobile-workflows.md) for Device Doctor, WhatsApp crypt12/14/15 supplied-key decryption, Telegram JSON, record search, Android file inspection and local model guidance. The [build plan](mobile-build-plan.md) lists incomplete features and acceptance work.

## Android companion backups

Install the APK for the matching preview from GitHub Releases. In **Backup & restore**, choose **Create a phone file backup**, select the files through Android’s picker, and enter the same passphrase in both fields. Choose **Save encrypted backup** and select the destination. The companion verifies the staged archive and rechecks the saved file before reporting success.

To check an archive received from another device, choose it and select **Verify without restoring**. To restore, choose an output folder and select **Verify and restore files**. Android creates a new destination folder. On the desktop, `omnirecovery restore-files ARCHIVE DESTINATION` reads the same archive format.

The companion operates on files you select in Android’s picker. Whole-device images, protected application state and desktop forensic adapters require the supported desktop workflows.

[Illustrated storage and mirroring guide](visual-guide.md#browse-drives-and-phone-storage) · [Open-source parser and filesystem integrations](forensic-integrations.md)

## Workspace settings

Open **Settings** to choose separate Toolbox windows, compact navigation, USB refresh and its interval, the default Android capture scope, and separate USB and Wi-Fi mirror quality presets. **Restore defaults** resets these preferences for the workspace.
