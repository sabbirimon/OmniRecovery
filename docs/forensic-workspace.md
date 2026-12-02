# Computer and phone forensics in OmniRecovery 0.3.14

Open **Evidence workspace** at the top of the sidebar. Choose a connected phone to work on that phone, or scroll to **Computer forensics** and **Mobile forensics** to examine saved evidence. **Forensic analysis → Installed helpers** shows which external commands the app can find. A helper can also require a driver, trusted pairing, parser environment or matching symbols.

![Evidence workspace showing acquisition sources, two example phones, and forensic tools](images/evidence-workspace.png)

## Choose a source

| What you have | Where to start | What you can see |
| --- | --- | --- |
| Connected Android phone | Connected phones → select the handset → Browse files | Readable shared files, categorized by type. Choose a file to save a verified copy. |
| Android phone with items in trash | Select the handset → Find trashed files | Matching Android trash filenames in the supported shared folders. Browse and save available items directly. |
| Trusted iPhone or iPad | iPhone or iPad → detect the device → choose a destination and capture | A logical backup. Use **Examine captured files** when acquisition finishes. |
| Finder or iTunes backup | Mobile forensics → iPhone backup index | File IDs, domains and relative paths from an unencrypted Manifest.db. |
| Android or iOS filesystem export | Mobile forensics → Mobile artifacts | ALEAPP or iLEAPP reports from the supplied export. |
| USB drive or mounted disk | Computer storage | Volumes reported by the host. Use **Scan media** to inventory currently readable files. |
| Raw disk, partition or SD-card image | Computer forensics → Deleted files | Deleted directory entries, candidate recovery and filesystem timestamps. |
| Computer memory image | Computer forensics → Memory processes | A process list from Volatility 3 and offline symbols for the captured operating system. |

## Work directly on a phone

1. Unlock the phone and connect a data-capable cable. On Android, select **File transfer** and open **USB file browser** to browse the storage the phone shares and save individual files. Windows uses Windows Portable Devices, macOS uses the bundled libmtp runtime, and Linux uses an active GVfs MTP mount or the installed libmtp library. For the Android debugging tools, enable USB debugging and approve this computer. For iOS, accept the trust prompt and install the compatible Apple-device helpers for your host.
2. Refresh **Connected phones** and select the model. **Browse files** opens a window bound to that phone. Pick a category, filter the list and select **Save copy**. The export checks the selected file against its phone-side SHA-256.
3. For deleted Android media, choose **Find trashed files**. Zero matches means the readable folders contained no recognized Android trash filenames. A separate **Mobile forensics → Android trash records** tool reads the trash flag in an exported MediaStore database. Cleared trash, inaccessible app data and unallocated flash are outside these two searches. On iOS, use a relevant backup or export for analysis.
4. With two phones, open a file window from each phone's own dashboard. Check the device name in each window before starting. Each phone window has its own target and selection. Screen preview is opt-in. For the two pictured models the dashboard can also show the manufacturer's product photo. Other models use the available catalog identity and an icon.
5. **Phone clone** transfers selected data. An empty passphrase creates an unencrypted transfer archive. Choose both endpoints and review the destination before starting. Transfer and live browsing are independent workflows.

## Examine a computer image

1. Open **Computer forensics → Deleted files** and choose a regular raw image. For a FAT32 volume beginning at the start of the file, leave the volume byte offset at zero. For a partition inside a disk image, enter its actual starting byte offset.
2. Select **List FAT32 candidates**. Choose a directory entry and **Save candidate** to a separate destination. This built-in reader checks the free clusters for an assumed contiguous extent. A successful export verifies the bytes copied. Confirm the file contents before relying on a recovered candidate.
3. To use Sleuth Kit, enter the filesystem's **start sector** and **sector size**. Select **List deleted entries**, then choose an entry and recover it. **Export filesystem timeline** saves a bodyfile containing the timestamps the filesystem provides.
4. Open **Partitions & carving** to list partitions with TestDisk or find file signatures with PhotoRec. Carved files can originate from allocated or deleted data. Keep their classification as candidates unless independent evidence establishes deletion.
5. For text, open **Keyword search**, choose the file, enter an exact string and select UTF-8 or UTF-16LE. The report contains the source SHA-256, total matches and up to 1,000 byte offsets. Open **Chromium history** or **Firefox history** for a supported exported browser database. Preserve the original database and associated journals when collecting evidence.
6. To inspect RAM, open **Memory processes**, choose a saved RAM image, select the captured system's OS and a separate output directory. The helper runs offline and needs matching symbols in its local search path. Inspect the preview and the complete `data/processes.json` in the resulting acquisition directory.

![Keyword examination report with source hash, the count and byte offsets for a synthetic evidence file](images/keyword-examination.png)

## Use the Android companion

Install the matching **OmniRecovery Android APK** on the phone. The macOS disk image and Windows portable ZIP include a copy under **Android companion** in the local build. Open **Inspect accessible files**, optionally enter an exact UTF-8 keyword, and use Android's system picker to select your files. Export the inspection JSON. On the desktop select **Evidence workspace → Mobile forensics → Companion reports**, then open the exported JSON to review file hashes, duplicate indicators, keyword counts and offsets. Source hashes in the JSON are the measurements the phone reported. The desktop also calculates the hash of the JSON itself.

## Read reports from another forensic tool

Open **Mobile forensics → Collector reports** and set **Export type** to match the file. AFLogical OSE uses provider CSVs. OpenMF exports individual database tables as TSV. For androidqf choose packages.json. RecoverKit uses manifest.json and OmniForensix-Mobile uses case_metadata.json. Choose the file, select **Read records**, then filter or export the results. Reported digests describe the upstream collector’s measurements. Use **Computer forensics → Autopsy case files** for the file index from a saved SQLite Autopsy case.

## Keep results with their source

Core reports appear in the active tool and offer a save action. External adapters ask for an output parent and create an acquisition folder containing the tool output, provenance and a hash manifest. Keep that folder together. If a scan reports incomplete access or a missing helper, record that condition alongside the findings. See the [integration inventory](forensic-integrations.md) for the exact adapter, input and output associated with each upstream project.

## Group jobs and device diagnostics

Open **Mobile devices → Group jobs**, select the operation and tick the phones. Choose a destination once. The group index is `batch.json`. Each platform/vendor/model/UTC-date folder has a separate `result.json`, target identifier and capture or investigation output. Up to two phones run simultaneously. If one phone disconnects, inspect its error alongside the other devices’ results. Group backup supports authorized Android shared storage or a trusted iOS logical backup. Scan and recovery examine accessible Android files. Recovery copies readable trash candidates and verifies their SHA-256.

Select a phone and open **Manage device → Device terminal** for diagnostic commands over that device’s transport. On Android try `id`, `df -k /sdcard` or `getprop ro.crypto.type`. On iOS choose a supported device-info key. Terminal history is scoped to each phone for the session. Activity logs stores the operation record. [Encrypted phone recovery](encrypted-mobile-recovery.md) · [PiRogue tools](pirogue-tools.md)

## Android browser and device workflows in 0.3.15

Open **Mobile devices → your Android phone → Browse files**. Folder navigation refreshes the folder listing for the assigned device. **Refresh files** also refreshes the mounted volume list. The default browser uses authorized ADB over USB or paired Wi-Fi. **AI investigation** can include a shared-file inventory. Its Android checks reuse a single listing per mounted volume. Model requests contain check names. The selected device's file listing is handled locally.

Open **Device Doctor → Scan selected phone** for individual scan choices or **Group scan** for the multi-device picker. Android service also exposes browsing, trash, automatic recovery and the device terminal. To capture several Android folders, start at the selected device's **Backup device** action and set the Android files control to **Choose multiple folders**. The selected paths are recorded in the acquisition manifest. **Settings → Default Android capture scope** sets the starting selection.

In **Repair damaged files**, choose a file and select **Repair and save copy**. The app presents a save location when it has a verified repair. Existing destination files are protected. **Automatic recovery** opens the source selector for a phone or image. **Compare captures** uses file paths and SHA-256 for logical export folders. Its storage-image mode compares media signatures that pass validation.

SocketSweep's published traversal and result streaming informed the one-pass listing design. OmniRecovery uses its own ADB implementation with a fallback to the original folder reader. The reviewed upstream daemon is GPL-3.0 and targets Android 12 and newer. [Reviewed SocketSweep revision](https://github.com/VishnuSrivatsava/SocketSweep/tree/a3db7269bf408f0bafcc6df130db521c4ef5c1fb)

## Mobile and image analysis in 0.3.16

Open **Toolbox → Analyze phone export**, choose an already-acquired Android or iOS export folder, then select **Scan phone export**. Save the results outside the input folder. The report includes an inventory of readable files, skipped paths, parser failures and any row limits reached. Extracted Gallery2 thumbnails represent cached previews. A preview can survive independently of the original photo.

Developers can run the same job and verify its report from the command line.

```sh
omnirecovery analyze-mobile-export /cases/phone-export /cases/results
omnirecovery image-suite /cases/card.dd /cases/results --engines media,partitions,photorec,bulk-extractor,foremost,scalpel
omnirecovery verify-acquisition /cases/results/OmniRecovery-acquisition-EXAMPLE
```

Each job saves its index in `data/summary.json`. Review per-source status before interpreting a zero count. The combined image workflow also records individual helper failures, and keeps successful engine reports in the same job.
