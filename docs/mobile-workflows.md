# Mobile workflows in the 0.3.12 preview

[Project audit](PROJECT_AUDIT.md) · [Implementation plan](mobile-build-plan.md) · [Integration inventory](forensic-integrations.md)

## Connect and inspect a phone

1. Open **My devices**. Connect an unlocked phone using a data cable.
2. For Android file browsing, unlock the phone, select **File transfer**, then open **My devices → USB file browser**. Choose the device, open a storage volume and folder, then use **Save copy**. Screen mirroring and ADB recovery jobs require USB debugging and the phone’s approval. Windows may also require the manufacturer's ADB driver. See [Windows setup](windows-setup.md).
3. Open **Device Doctor → Run diagnostics**. Review the selected ADB executable, its version, other installations, USB presence and individual authorization states. Select **Save redacted report** when troubleshooting. The saved summary excludes helper paths, raw helper errors, phone names and identifiers. Detailed values remain visible locally.
4. Return to **My devices**, select an authorized phone and open **Browse files**. The dedicated manager displays accessible shared files by category. Use **Device details** for the supported specs and storage information. No whole-phone clone is required for shared-file browsing.
5. Connect another phone to create a separate workspace. Keep the correct serial/device selected for every capture and destination. Multi-device cancellation, reconnect and long-running hardware qualification remain open.

```mermaid
flowchart LR
    Cable[USB connected] --> Presence[OS USB presence]
    Presence --> MTP[File transfer / MTP]
    Presence --> ADB[USB debugging / ADB]
    ADB --> Approval[Phone approval prompt]
    Approval --> Files[Shared-file browser]
    Approval --> Capture[Selective capture]
    Approval --> Mirror[Screen mirror]
```

Device Doctor reports observation and guidance. It does not install drivers, terminate another application's ADB server, or prove that an inaccessible app database can be recovered. The CLI equivalent is `omnirecovery device-doctor`, which exports a redacted summary. Add `--include-identifiers` only when you need detailed local paths and phone IDs.

## Scan for deleted data

Shared-storage browsing shows current readable files. It cannot scan encrypted phone storage's unallocated blocks through MTP or ordinary ADB. Choose a route based on the available source:

| Available source | Workflow | Meaning of results |
| --- | --- | --- |
| Current Android shared files | My devices → Browse files | Existing accessible files; deletion status is unknown |
| A raw SD-card or disk image | Scan media, TSK deleted entries, or PhotoRec in Forensics | Metadata-backed deleted entries or signature candidates, depending on engine |
| An accessible app database/export | Chats & records or a reviewed forensic parser | Supported active records; specialized deleted-record analysis remains separate |
| A WhatsApp encrypted backup and its key | Chats & records → Decrypt WhatsApp backup | Verified decrypted database; analyze supported records afterward |
| iTunes/Finder backup | iOS acquisition or iLEAPP for a compatible unencrypted backup | Data present in the backup; encrypted-backup password workflow remains planned |

Recover to a separate destination. Preserve the original image, backup, database and any relevant SQLite sidecars. The active-record reader refuses WAL/journal sidecars rather than silently ignoring newer records. It does not yet recover deleted SQLite rows.

## Decrypt a supplied WhatsApp backup

The optional backend is [wa-crypt-tools](https://github.com/ElDavoo/wa-crypt-tools), under GPL-3.0. Install a trusted reviewed version in its own Python environment and make its `wadecrypt` executable discoverable by OmniRecovery. The reviewed revision and validation are recorded in the [integration inventory](forensic-integrations.md). Installing OmniRecovery alone does not install this Python package or its dependencies.

1. Open **Chats & records** and select the **WhatsApp encrypted backup** panel.
2. Choose a `.crypt12`, `.crypt14` or `.crypt15` file and its owner-supplied key file. Direct typed-key input and screenshot OCR are planned.
3. Select **Decrypt and verify backup** and choose an existing output parent. Keep enough room for a staged encrypted backup and a decrypted database.
4. A private temporary key copy is passed to the installed helper. Output is published only after the helper succeeds, SQLite `quick_check` passes, the staged input remains unchanged, and output hashes are recorded.
5. Choose **WhatsApp SQLite database** and **Read records** to read a supported schema. Search the imported preview or **Export records as JSON**. Inspect the `has_more` flag: desktop import is bounded to 1,000 records. This preview is not a full chat export.

```sh
omnirecovery decrypt-whatsapp /cases/msgstore.db.crypt15 /cases/results --key-file /private/owner.key
omnirecovery verify-acquisition /cases/results/OmniRecovery-acquisition-EXAMPLE
```

The report excludes key contents and the original key path. The decryptor's standard environment is cleared before launch, except selected operating-system variables and PATH. Its stdout is bounded and not published; stderr is discarded. These process controls are not an OS sandbox. Use only a trusted helper and protect the output folder. Windows ACLs, crash dumps, secure deletion on SSDs and external helper dependencies need additional qualification.

The current output limit is 512 MiB, with a five-minute helper timeout and a 4 KiB key-file limit. Failure leaves no published acquisition. Supported fixture results do not establish compatibility with all WhatsApp versions. Password-, key- and passkey-protected backups require format-specific support. A missing encryption key cannot be reconstructed from the encrypted backup by this workflow.

## Import Telegram or WhatsApp records

For Telegram, export a chat or account using Telegram Desktop's JSON format, then choose **Telegram Desktop JSON export** in **Chats & records**. Rich-text fragments become bounded plain text. Chat identity, original timestamps and relative attachment references are preserved. Attachment references are not opened. HTML exports and media resolution remain planned. JSON input is limited to 32 MiB.

For WhatsApp SQLite, the preview supports a legacy Android `messages` text schema and a current Android `message` text schema. Current-schema chat IDs are numeric references; conversation names, group membership, reactions and media joins remain open. Results from active SQLite queries must not be described as deleted-message recovery.

## Use the Android companion independently

Install the matching preview APK from a trusted build. The APK is debug signed. The **Recovery workspace** now includes **Inspect accessible files** alongside portable file backup and restore.

1. Tap **Choose files to inspect** in the inspection section. Android's document picker lets you choose files the provider permits, including SD/OTG files exposed by that provider.
2. Inspect the category hints, observed bytes, full-file SHA-256 values and exact-duplicate count. A header match identifies a candidate type; it is not a decoder validation or deleted-file recovery.
3. Tap **Export inspection report**, choose a destination, and allow read-back verification. The report contains filenames and hashes. No selected content is sent to an AI or remote server.

At most 128 selected documents and approximately 512 MiB are inspected in one run, with a 256 MiB per-file hashing limit. Oversized files are marked `size_limit` and have no full-file hash. Duplicate counts use only completed hashes. Directory indexing, MediaStore scans, block-image carving, thumbnails, chat decryption, mobile AI and secure desktop pairing remain planned. An iOS companion has not yet been built.

## Ask the local recovery guide

Open **Automation → Local AI guidance**, enter an already installed local-only Ollama model name and choose connection guidance or a current image scan. The desktop sends only status codes/counts or aggregate scan metrics to `127.0.0.1:11434`. The answer is advisory text. It cannot execute commands, access chat contents, retrieve keys or start a recovery job. Offline model provisioning and egress restrictions belong to the host setup. A controlled multi-step agent and mobile inference remain roadmap items.
