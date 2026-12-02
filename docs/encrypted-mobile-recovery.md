# Recovering deleted items from encrypted phones

## Start with a retained copy

1. Identify the handset, Android build, storage volume, user profile, USB authorization and last known time the item existed. Record whether the examiner observed the screen unlocked and whether the profile has been unlocked since boot. A working ADB connection alone establishes neither root access nor the availability of every profile.
2. Check Google Photos → Collections → Trash, the device Gallery recycle bin, and Google Drive Trash in the correct account. Record any expiry displayed for the item. Google’s current Android Photos guidance gives 30 days. Drive files remain in Trash for 30 days unless removed earlier. Capture a listing before changing an item’s state. [Google Photos](https://support.google.com/photos/answer/6306652?co=GENIE.Platform%3DAndroid&hl=en) · [Google Drive](https://support.google.com/drive/answer/1716222)
3. Check the date and scope of the device backup and the backup inside the messaging app. A backup made before deletion may contain the original. Record its identity and preserve it before initiating a new backup. Use a separate compatible device or working copy for a supported restore with supplied credentials. The contents of a device backup depend on app settings and backup eligibility. [Android backups](https://support.google.com/android/answer/2819582)
4. In OmniRecovery, select **Mobile devices → the phone → Recently deleted**. Check each mounted volume. Light scans four directory levels. Deep searches readable shared subfolders. The MediaStore query also asks Android for explicitly trashed rows on that volume. Save any accessible original to the workstation and verify its hash. A row without accessible bytes is metadata evidence. Expiry and file modification times must retain their own labels.
5. Check accessible thumbnail caches, hidden files and exported attachments. A thumbnail can show part of what existed. Establish linkage by source path, identifier, timestamp or content comparison. View-once or expired messages may leave no accessible artifact. For an exported database, preserve the database and its WAL/SHM files together before making a consistent analysis copy.
6. Use filesystem metadata and carving on a separately acquired readable disk image or portable SD-card image. Preserve a source digest, partition offset and recovery method. Adopted SD storage may be encrypted. A logical USB listing does not expose unallocated blocks. Flash discard, reuse and encryption can make an original unrecoverable. The phone’s current Android version alone cannot establish which blocks were discarded or which encryption mode was enabled at launch. [Android file-based encryption](https://source.android.com/docs/security/features/encryption/file-based)

## Report the outcome

For each source, record the selected device, volume or account, acquisition time, coverage and access errors. Distinguish verified original, partial media or thumbnail, metadata only, no matching item in the examined source, and unavailable source. Keep ciphertext and its digest when it is the only available artifact. Use a documented key or credential supplied for the particular backup on an analysis copy. A new bootloader unlock can wipe user data.

## Engineering priorities

| Order | Deliverable | Acceptance test |
|---|---|---|
| 1 | Selected-device live trash and verified export | Android trashes a synthetic photo, the provider supplies its row, the recovered bytes match, and an ordinary unlink on the same phone yields no trash hit |
| 2 | Case-level source checklist and coverage report for cloud, galleries, backups and exports | A missed or inaccessible source stays visibly unexamined. Cloud checks are manual in this release |
| 3 | Cross-source timeline and duplicate correlation | Show each source and timestamp type for a retained original, thumbnail and backup reference. Preserve conflicting times and provenance |
| 4 | Validate by OS, device and transport | Publish independent positive, empty, denied and disconnected runs. Track MTP-only and ADB separately |
| 5 | Case export and audit | Independently verify saved hashes, report missing input, and preserve acquisition and analysis as distinct events |

MOBILedit describes parallel acquisition, app analysis, deleted-data recovery and reporting. These are useful workflow benchmarks. Qualify each OmniRecovery adapter by its actual device, input and test result. [MOBILedit Forensic](https://www.mobiledit.com/mobiledit-forensic)

## A phone that was already reset or flashed

- **Firmware flashed and user data preserved.** If the phone still unlocks, reauthorize its connection and browse readable shared storage. Scan surviving trash, existing app exports and any portable card. Compare a new logical export with a pre-flash acquisition to identify changed or missing content.
- **Factory reset or a flash that erased user data.** Prior encrypted internal files depend on their original keys. A file scan can recover surviving readable bytes. When the reset destroyed the keys, recover from a pre-reset backup or a separate surviving copy. Check Google Photos, device backups, chats, computer transfers and any portable memory card. [Android reset guidance](https://support.google.com/android/answer/6088915) · [Android file-based encryption](https://source.android.com/docs/security/features/encryption/file-based)
- **Existing OmniRecovery backup.** Open **Acquire evidence → Backup history** to verify a captured folder. For a portable OmniRecovery archive, the Android companion can restore into a chosen directory using its passphrase if applicable. Restore to a fresh destination and verify the source hash where available. Existing acquisitions, cloud backups and exports have their own collection dates and coverage.
