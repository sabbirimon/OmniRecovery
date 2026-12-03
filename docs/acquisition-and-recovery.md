# Device acquisition and recovery

## Collect a device

In the desktop app open **Capture & clone → Acquire from a connected device**. Select Android, iPhone or iPad, or Camera. Choose **Detect devices**, select the authorized target and choose a private destination. The capture is saved in a new directory with a data folder and an `acquisition.json` SHA-256 manifest. Use the captured data folder for the existing before/after comparison.

| Transport | Host requirement | Collection scope |
| --- | --- | --- |
| Android USB | Android SDK Platform-Tools and any OEM USB driver required by the host. Enable USB debugging and approve the host key on the unlocked device | Accessible shared files, with optional camera, downloads, documents, pictures, music or movies scope |
| iPhone or iPad | libimobiledevice tools and working USB pairing. Unlock the device and confirm trust when prompted | The MobileBackup2 service's logical backup scope. The device's backup encryption setting applies |
| PTP camera | gPhoto2 and OS permission to access the USB device | Downloadable camera files exposed by the camera transport |
| USB storage and compatible camera or IoT media | Linux direct block device with read-only protection already active, or an existing regular image file on any platform | Whole observed block stream or whole image bytes, followed by independent output readback |

[Android USB and ADB](https://developer.android.com/tools/adb) · [iOS backup helper](https://github.com/libimobiledevice/libimobiledevice/blob/master/docs/idevicebackup2.1) · [gPhoto2](https://www.gphoto.org/doc/manual/ref-gphoto2-cli.html)

```sh
omnirecovery devices android
omnirecovery acquire android DEVICE_ID /path/to/captures --android-scope camera
omnirecovery devices ios
omnirecovery acquire ios DEVICE_ID /path/to/captures
omnirecovery devices camera
omnirecovery acquire camera usb:001,002 /path/to/captures
omnirecovery clone-image storage.dd /path/to/captures
omnirecovery verify-acquisition /path/to/captures/OmniRecovery-acquisition-EXAMPLE
```

On Linux, `clone-disk /dev/DEVICE /path/to/captures` requires a whole, already read-only block device that the kernel grants the app exclusively. Select the acquisition destination on a separate drive. The app checks capacity and device sequence and refuses short reads. A Linux read-only flag and an independent hardware write blocker serve different purposes. USB acquisition copies active accessible data and verifies the saved bytes twice locally. Live source changes, deleted data, encrypted partitions, and app sandbox access are subject to device and transport limits. Verify acquisition again before an export or handoff.


When macOS detects a physical Android debugging interface that the shared ADB server missed, **My devices** automatically retries that phone through a dedicated local USB connection. Other phones and paired Wi-Fi sessions keep their existing connection. Labs with an already running dedicated ADB server can set `OMNIRECOVERY_ADB_PORT` to its numeric loopback port before launching the desktop app or CLI. Standard installations use port 5037. Wireless recovery requires a connected, authorized Wireless debugging target. [Android debugging connections](https://developer.android.com/tools/adb)

## Recover permanently deleted files from an image

Choose a regular raw disk or volume image of the storage that contained the file. A folder copied over MTP or ADB contains only the files the phone exposed. For a removable card, make a read-only image on another drive first. An encrypted internal-storage image needs a readable filesystem and the corresponding keys. Data that has been overwritten, trimmed, or made inaccessible by key destruction may be unrecoverable.

```sh
omnirecovery recover-deleted-batch /cases/card.dd /other-drive/results --filter media
omnirecovery recover-deleted-batch /cases/pc.dd /other-drive/results --filter all --sector-size 4096
```

The destination must have space for a temporary image copy and the exported files. The scan checks GPT and primary MBR partition starts, or tries byte zero for a volume image. For a logical partition inside an extended MBR partition, supply its filesystem start with `--volume-offset BYTES`. The Sleuth Kit enumerates deleted entries in reachable directories and attempts to extract each regular file. The built-in FAT32 fallback can also recover short-name candidates with a contiguous range of free clusters. A successful extraction can still contain bytes from a later file. [Sleuth Kit fls](https://www.sleuthkit.org/sleuthkit/man/fls.html) · [Sleuth Kit icat](https://www.sleuthkit.org/sleuthkit/man/icat.html)

The new result folder contains numbered candidate files, their SHA-256 hashes and an analysis manifest linking them to the observed name, offset, and filesystem address. The `media`, `photos`, `videos`, and `audio` filters use recorded extensions. Choose `all` to include other formats and extensionless records. Add `--include-hidden` to collect additional allocated hidden files. The manifest labels these separately from deleted records. Classic FAT hidden attributes and hidden parent directories are supported on recognized FAT volumes. Sleuth Kit can also find live files under dot-prefixed paths. NTFS and exFAT attribute-only hidden files require separate analysis. Skipped entries, unsupported volumes and work limits are reported. For a damaged filesystem with missing directory records, use the separate signature-carving workflow. File signatures alone cannot establish that a file was deleted.

**Combined phone media recovery.** Select a readable storage image and start the combined scan. It can recover existing, hidden and deleted filesystem records and search for surviving signatures in the same job. A two-fragment PNG pass searches supported aligned fragments and records the original extents of a validated reconstruction. Examine the stage results and search bounds in the manifest to see what was actually covered. A signature match alone has unknown allocation and deletion history.

For split PNGs, the scanner checks 512-byte-aligned headers in the first 8 GiB and tries a single displaced suffix within 2 MiB. Each reconstructed file can be up to 16 MiB. It checks PNG chunk CRCs and decodes the pixels before saving a unique match. The manifest includes the bounds, bytes examined and ambiguous candidates. These bounds apply to the split-PNG pass. For Android sparse images, the signature scanner uses stored RAW chunks and reports the lengths of omitted FILL and DONT_CARE regions. The result identifies offsets in the logical image.

```sh
omnirecovery scan-combined-media card.dd /path/to/recovery-drive --filter media
omnirecovery recover-phone-backup-media /path/to/prior-phone-backup /path/to/recovery-drive
```

**Prior phone backups.** The second command copies saved media from Android shared-file captures and modern iOS logical backups. For iPhone backups, select a folder with a readable standalone `Manifest.db`. The report links the application domain and logical path to the original hashed backup object. Missing objects are counted separately, and deduplicated copies retain their source observations. Choose a destination outside the backup. A partial result can reflect index or catalogue limits. Backup membership establishes that a file existed in the backup. The phone’s current storage and deletion time require separate evidence. [Apple backup coverage](https://support.apple.com/en-us/108771)

**Forensic phone clone.** Choose an authorized Android device or a trusted iPhone from Capture & clone. Android captures accessible shared storage and checks saved files against source-side hashes where available. iOS requests a full logical MobileBackup2 backup and verifies saved files locally. See the acquisition receipt for omissions, verification coverage, file counts, SHA-256 hashes, timing and throughput. A raw bitstream and a logical phone backup provide different access to previously deleted files.

### Android media history and cached previews

Use **Scan media → Recover Android media history…** with copies of the MediaProvider database (often `external.db`) and its corresponding `-wal` file from the same acquisition. The scanner checks frame salts, rolling checksums and commit boundaries, then compares earlier media IDs against the latest verified commit. The JSON and TSV record earlier names, paths, sizes and commit numbers where available. A surviving row establishes what the catalogue recorded. The media payload and the reason a row disappeared require separate evidence. SQLite can checkpoint or reuse its log. The report states the coverage and pairing limitations. [Android MediaProvider schema](https://android.googlesource.com/platform/packages/providers/MediaProvider/+/f2abe4aec018f0522b4b1303fb25351db0604eb5/src/com/android/providers/media/DatabaseHelper.java) · [SQLite WAL format](https://www.sqlite.org/fileformat2.html#the_write_ahead_log)

In **My devices → Recover Android media history → Gallery cache on this phone**, choose a readable `.0` or `.1` region, then **Read cache from phone…**. ColorOS presets include `Android/data/com.coloros.gallery3d/cache/imgcache.0`, its second region, and the screennail and tile caches. You can also choose a cache someone saved in Pictures, DCIM, Download, Movies, or Documents. The tool checks the selected region and its sibling index before and after transfer. An absent index enables sequential extraction. The output records verified thumbnail offsets, checksums, source paths, and SHA-256 hashes. File deletion status and original photo availability remain unknown.

```sh
omnirecovery recover-live-gallery-cache DEVICE_ID Android/data/com.coloros.gallery3d/cache/imgcache.0 /cases/results
```

For a legacy `.thumbdata3-*` cache, inspect the saved MiniThumbFile to recover stored preview bytes. A valid preview can survive the loss of the camera original. Its SHA-256 identifies the exported preview. For a case already collected with Android Recovery, select its case folder in **Capture & clone → Scan a phone backup for media**. OmniRecovery reads the collector’s trash acquisition and preview reports, verifies each exported payload against its reported hash, and retains the source report and cache location. [AOSP MiniThumbFile](https://android.googlesource.com/platform/frameworks/base/+/fe81d38/media/java/android/media/MiniThumbFile.java) · [Android Recovery collector](https://github.com/lutfizp/Android-recovery/tree/cd24bdc4c5c351cc46d64e03abaee7a3baf6ae69)

```sh
omnirecovery recover-android-media-history evidence/external.db evidence/external.db-wal /other-drive/results
omnirecovery recover-thumbdata-v3 evidence/.thumbdata3-1967290299 /other-drive/results
omnirecovery recover-phone-backup-media evidence/android-recovery-case /other-drive/results
```

**Media scans.** In **Scan media**, choose a PhotoRec profile for photos, video, audio or all media. The tool searches raw bytes using format families, then filters shared-container results to the chosen category. For example, WAV and AVI share a RIFF header. The report records saved candidate names, sizes and hashes. While the external engine searches, progress shows its current phase and elapsed time. Filesystem scans also report directory records, processed files and bytes where the engine supplies totals.

```sh
omnirecovery photorec-carve card.dd /path/to/recovery-drive --format photos
```

Photos include JPEG, HEIC, TIFF-family camera RAW and other image families. Video covers MOV/MP4, Matroska, AVI and transport streams. Audio covers FLAC, MP3, WAV, Ogg, AMR and others. The set of extensions recognizable from filesystem metadata is larger than the set of signatures that a particular PhotoRec build can identify. [PhotoRec format families](https://www.cgsecurity.org/wiki/File_Formats_Recovered_By_PhotoRec)


## Recover and restore

- `undelete-fat32 IMAGE --volume-offset BYTES` inspects a FAT32 volume in a raw image for deleted short entries with an unallocated contiguous span. `recover-fat32` takes the entry offset and source SHA-256 from that report. Supply the original SHA-256 if available to require an exact match. Remaining free bytes can come from a different file, especially after reuse or fragmentation.
- `reconstruct IMAGE PLAN OUTPUT` concatenates operator-supplied raw byte spans in listed order. The plan contains `source_sha256`, `expected_sha256` and a `spans` array with `offset` and `length`. It rejects overlapping or out-of-bounds spans and checks the original file digest before publication.
- `artifacts FILE KIND` reads supported Android and iOS SMS, calls and contact name schemas, SQLite table inventory, or exported WhatsApp text. It accepts standalone SQLite copies and preserves raw timestamp encodings. JSON output can contain private records. SQLite sidecar recovery and native app restore require separate adapters.
- `restore-files ARCHIVE DESTINATION` verifies a password-protected OmniRecovery archive and saves its files in a new capture directory. The Android companion can restore selected files through the platform document picker.

## Cloud and AI

- `cloud drive-trash` lists accessible Drive Trash entries. `cloud drive-download` copies authorized binary Drive files, checking the reported size and SHA-256 when available. Use a token scoped for Drive read access. Drive Android device backups and Google Workspace document export require separate integrations.
- `cloud photos-session` creates a Google Photos Picker session. Open its URL, select the items and use `cloud photos-list` and `cloud photos-download` with the same authorized session. Use a token with the Picker scope. This workflow accesses selected available media. Use the Photos account interface for Photos Trash.
- `ai-triage IMAGE --model MODEL:TAG` connects to an installed model on the local Ollama service. Run Ollama with cloud access disabled for offline use. The provider receives aggregate scan statistics and format hints. For an OpenAI-compatible service supply `--remote-url`, `--allow-remote` and an `OMNIRECOVERY_AI_TOKEN`. Advice is informational. The JSON-line `agent SOURCE` also accepts one `scan` request per invocation with a range up to 32 MiB and returns up to 200 findings. The fixed source is chosen when starting the agent.

[Google Drive API downloads](https://developers.google.com/workspace/drive/api/guides/manage-downloads) · [Google Photos Picker API](https://developers.google.com/photos/picker/reference/rest) · [Ollama FAQ](https://docs.ollama.com/faq)

## Signed custody and approvals

Create individual signing seeds with `custody-keygen`. Protect the seeds and configure a separate JSON object mapping actor labels to their public key hex strings. Use an empty dedicated ledger directory. `custody-append` signs the case, action, artifact length and SHA-256, and previous event digest. Retain the returned head in a separate trusted location. `custody-verify` checks signatures, sequence and the retained head.

`plan-action` creates a firmware or wipe plan that expires after 24 hours. Firmware plans require the image and an independently obtained vendor digest. Use `custody-append` to sign a request and a second identity's approval against the exact plan. `verify-approval` checks both signatures, the plan hash and the ledger checkpoint. Device-level execution and hardware-backed identity remain separate qualification work. [NIST media sanitization guidelines](https://csrc.nist.gov/pubs/sp/800/88/r2/final)

## Surviving media on Android without root

In **My devices → Find surviving media copies**, start with the shared storage where the missing photo or video was originally used. A search with a known original SHA-256 and byte length examines same-size candidates, even under a different name. A name-only search returns leads. With an empty search the tool checks shared messaging attachments, downloads, trash and thumbnails. Specify a readable relative cache path for opaque cache objects, for example `Android/data/com.example.gallery/cache`. Vendor restrictions may make this path unavailable. The search report exposes incomplete listings and limits. **Save…** copies a candidate to the computer and verifies its hash. If its previously known hash or size changed, saving stops.

For a copied cache folder, **Capture & clone → Scan a phone backup for media** inspects standalone `.cnt`, `.exo` and extensionless cache objects by their bytes. The decoder validates supported images, and the MP4/MOV validator checks container structure and sample bounds. A mislabeled JPEG poster receives an image extension. Incomplete fragments are counted separately. Results include the source path, content-derived extension, SHA-256 and saved byte count. A cache object can exist independently of the corresponding camera file.

Android's system Photo Picker can expose user-selected images and videos, including eligible cloud-backed items. The companion can include those selections in an encrypted backup. No cloud credentials are needed in the desktop app. Gallery or Google Photos Trash and earlier device or cloud exports can also contain surviving copies. [Android Photo Picker](https://developer.android.com/training/data-storage/shared/photo-picker) · [Android document providers](https://developer.android.com/training/data-storage/shared/documents-files) · [Google Photos restoration](https://support.google.com/photos/answer/9343482)

## My devices and Android wireless debugging

Open **My devices** to see detected phones before opening the storage dashboard. A Mac USB tile can appear before Android debugging or iOS trust is available. Select a tile to see the connection state and actions. An authorized Android target offers camera roll, pictures, video, music, documents, downloads, shared files and device-info capture. Message, call, contact, app archive, WhatsApp and calendar shortcuts open an existing export. An authorized iOS target offers a logical backup. Use **Backup history** in **Capture & clone** to list completed acquisition folders and recheck their manifests.

On Android 11 or later, open **Developer options → Wireless debugging → Pair device with pairing code**. In OmniRecovery, choose **My devices → Wireless** and enter the pairing address and temporary code. Then use the different address and port on the main Wireless debugging screen to connect. The host needs recent Platform-Tools, local IPv4 connectivity and mDNS discovery of the phone's TLS service. An offline deployment can use the USB tab and its associated commands.

```sh
omnirecovery pair-android 192.168.1.25:37099
omnirecovery connect-android 192.168.1.25:41673
omnirecovery devices android-wireless
omnirecovery acquire android-wireless DEVICE_ID /path/to/captures --android-scope device-info
```

[Android Wireless debugging](https://developer.android.com/tools/adb#connect-to-a-device-over-wi-fi)

In **Device service**, inspect Android fastboot or iOS Recovery and DFU. The iOS workflow can request entry into Recovery Mode and normal boot from Recovery Mode on a confirmed target. DFU detection is available for diagnostics. Android **Screen mirror** uses the installed scrcpy helper in display-only mode and starts a temporary service on the phone. Use it after forensic collection if the original device state matters.

[libirecovery command reference](https://github.com/libimobiledevice/libirecovery/blob/master/tools/irecovery.c) · [scrcpy control modes](https://github.com/Genymobile/scrcpy/blob/master/doc/control.md)

## Recover and repair directly from the CLI

The desktop phone list refreshes USB presence while **My devices → USB** is open. It retains the current target when the same device is still present.

Use the source SHA-256 from the scan report and the selected finding's media type, offset, length and SHA-256 to write its validated bytes on a headless system.

```sh
omnirecovery recover IMAGE OUTPUT --media jpeg --offset OFFSET --length BYTES \
  --source-sha256 IMAGE_SHA256 --expected-sha256 FINDING_SHA256
omnirecovery repair DAMAGED_FILE --expected-sha256 ORIGINAL_SHA256 --output REPAIRED_FILE
```

The commands preserve the existing source and refuse an existing output path. An unresolved repair produces no derivative.

## Separate tool windows

Click a Toolbox card to open a dedicated desktop window. Scan, repair, record review, acquisition and other tools keep their current sources and results in their own processes. Saved activity and before/after captures remain available across windows.

Open **Chats & records** for a local preview of exported WhatsApp messages or a supported SMS, call or contact database. Use **Phone clone** to package exported chat files and attachments for the Android companion's file restore. Native WhatsApp database merge and app-state restore remain separate work.

### Raw memory or storage ranges

With Python 3.8 or later, run `python3 extract-evidence-range.py phone.raw output-folder --offset 0x1000 --length 4096` against an already acquired raw phone storage, memory dump, or disk image. The output directory must exist. The utility streams the source read-only, verifies the exported bytes by readback, and saves the source hash, range hash, offset and length in a manifest. Offsets refer to the bytes in the input file. Use a raw acquisition for physical offsets.

The Android shared-storage scan can identify surviving copies. In the controlled Sharp R7 test, the generated JPEG, voice-memo WAV, and H.264 clip each matched once before a permanent unlink and zero times afterward. The ADB shell could not read the userdata block device. [Test results](recovery-acceptance-r10-r7.json)
