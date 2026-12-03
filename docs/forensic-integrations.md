# Open-source forensic integrations

OmniRecovery can take authorized exports or raw images, run a selected upstream analysis tool, and save the reports with hashes. The core repository stays under its MIT license. The cross-built Windows portable package includes Sleuth Kit, TestDisk, PhotoRec, Foremost and Scalpel. The macOS disk image includes Foremost and Scalpel. See the platform notes below for optional helper installations. See the [illustrated workspace guide](forensic-workspace.md).

## Workflow and validation

1. Capture or import the source through OmniRecovery. Preserve the original, confirm its integrity, and record any missing or inaccessible data.
2. Choose the analysis tool according to the source and evidence question. Install a reviewed release or pinned checkout. For ALEAPP and iLEAPP, use a dedicated Python environment and retain the entrypoint digest with the dependency inventory.
3. The adapter creates a private staging copy and checks it against the source. Reports and their provenance are saved in a separate acquisition folder with a SHA-256 manifest.
4. Review findings alongside their source. Preserve the tool’s original report and record which files, filesystem structures, timestamps or parser assumptions support each conclusion.
5. Verify the report folder before export. Use the custody commands to sign the manifest and retain a separate checkpoint when required.

## Go, native recovery tools and Goose

Android discovery, archive parsing, verified exports and media validation run in the Rust core. Authorized USB and paired Wi-Fi share the Android platform's ADB transport. OmniRecovery also uses C/C++ tools such as PhotoRec and The Sleuth Kit for image and filesystem analysis. The Go helper in `mobile/afc` implements shared-file operations for trusted Apple devices. A separate Go networking service would be worth evaluating if measurements identify transfer scheduling or network concurrency as the bottleneck. Language choice does not change the data an Android source exposes. [Android debugging](https://developer.android.com/tools/adb) · [The Sleuth Kit](https://www.sleuthkit.org/sleuthkit/)

Goose is an optional integration candidate for a future report-review workflow. Its tools and recipes could compare hashed inventories, summarize which sources produced previews, and propose an existing check for the examiner to review. The shipped assistant currently uses built-in commands and optional local Ollama. Goose has no installed adapter in this release. [Goose project](https://github.com/aaif-goose/goose)

For a previously acquired RAM image, OmniRecovery's Volatility integration can enumerate processes on supported systems given matching symbols. It does not acquire an Android phone's RAM. For a damaged file, run **Repair** with a trusted original SHA-256 when available. The repair engine checks candidate bytes against format constraints and, when provided, that hash. An AI explanation can describe the evidence or propose the next test. Recovery of missing bits requires surviving information such as a known checksum, redundant data, or a separate copy. [Volatility 3](https://volatility3.readthedocs.io/en/stable/)

## Available adapters

In the desktop app, open **Evidence workspace → Mobile forensics → Mobile artifacts**. Choose the source type, export folder, trusted parser checkout, and Python executable. Enter the trusted SHA-256 for `aleapp.py` or `ileapp.py`, then select **Analyze artifacts** and a destination folder. For Sleuth Kit, select a raw image under **Evidence source**, set its filesystem start sector and sector size, then choose **List deleted entries**. Choose a listed file and select **Recover selected entry** to extract a candidate with `icat`. The report records the filesystem address, the listed path, and the source hash. For the same selected raw image, open **Partitions & carving** and choose an engine under **Run one tool**. Use **FQLite report** to import a CASE JSON-LD export from FQLite.

| Tool | Source | Result |
| --- | --- | --- |
| ALEAPP | Saved Android filesystem export | Upstream artifact reports with the entrypoint digest and source manifest digest |
| iLEAPP | Saved iOS filesystem export or compatible unencrypted iTunes/Finder backup directory | Upstream artifact reports with the entrypoint digest and source manifest digest |
| The Sleuth Kit `fls` and `icat` | Regular raw disk or partition image | Deleted metadata and selected file candidates with source SHA-256 and sector geometry |
| Autopsy | Raw image or an existing Autopsy SQLite case index | Prepare a verified image for case ingest in Autopsy, or inspect an existing file index directly in OmniRecovery |
| bulk_extractor | Regular raw image | Feature files from the installed scanner set, with offsets and provenance recorded in the upstream reports |
| Foremost | Regular raw image and optional trusted configuration | Carved candidates and audit log using built-in types or the selected rules |
| Scalpel | Regular raw image and optional trusted configuration | Carved candidates and audit log using the supplied media rules or a selected rules file |
| TestDisk | Regular raw image | Partition inventory from the copied image |
| PhotoRec | Regular raw image | Hashed whole-image signature matches. File allocation and deletion status are unknown |
| wa-crypt-tools `wadecrypt` | Supplied crypt12/14/15 backup and key file | Integrity-checked SQLite output and hashed provenance; see [mobile workflows](mobile-workflows.md) |
| Volatility 3 (installed as `vol`) | Saved RAM image and matching offline symbols | OS-specific pslist JSON, source SHA-256 and a report manifest |
| FQLite | CASE JSON-LD report from the FQLite desktop export | Original report, report hash, and a preview of reported tables and offsets |

### macOS offline kit

The macOS offline ZIP includes the universal OmniRecovery disk image and both official v2026.5.0 parser disk images for each Mac architecture. Open the kit’s **Mobile parsers → Apple Silicon** or **Mobile parsers → Intel** folder, then open the ALEAPP or iLEAPP disk image. The standalone application runs its own source-selection, parsing and report workflow. The ZIP includes SHA-256 checksums for all five disk images and the upstream release URLs. [ALEAPP releases](https://github.com/abrignoni/ALEAPP/releases/tag/v2026.5.0) · [iLEAPP releases](https://github.com/abrignoni/iLEAPP/releases/tag/v2026.5.0)


On the Intel macOS test host, each parser ran directly from its read-only disk image extracted from the final offline kit. ALEAPP returned the seeded Android model in a 120-file report. iLEAPP returned the seeded iOS build in a 106-file report. Both processes exited successfully. The Apple Silicon images were verified by SHA-256. The packaged OmniRecovery CLI recovered the exact 4,926-byte JPEG from an indexed Gallery2 fixture, and the native Toolbox opened the **Scan phone export** screen.

### Windows offline mobile parser pack

The Windows x64 mobile parser pack contains the complete portable ALEAPP and iLEAPP v2026.5.0 releases, including their runtime and upstream notices. Extract the `mobile-parsers` folder beside `OmniRecovery.exe`. In **Forensic analysis → Mobile artifacts**, choose the analysis profile, then **Open ALEAPP** or **Open iLEAPP**. The app checks the executable SHA-256 before launch. Choose the source, modules and output directory in the parser’s window. Those reports are managed by that parser. For OmniRecovery-managed staging, hashes and reporting, the **Analyze artifacts** workflow below the launcher uses a trusted Python checkout. [Official ALEAPP release](https://github.com/abrignoni/ALEAPP/releases/tag/v2026.5.0) · [Official iLEAPP release](https://github.com/abrignoni/iLEAPP/releases/tag/v2026.5.0)

### Image analysis and Autopsy handoff

In **Forensic analysis → Partitions & carving**, select your evidence file and an engine. **Check installation** checks for the executable on this computer. For Foremost or Scalpel, choose **Custom configuration** to supply that tool’s rules file. Keep separate rules files for the two programs. Review the saved candidates against the original evidence. A carved signature alone does not establish who owned a file or when it was deleted. [Foremost](https://foremost.sourceforge.net/) · [Scalpel](https://github.com/sleuthkit/scalpel) · [bulk_extractor](https://github.com/simsong/bulk_extractor/releases)

To continue with Autopsy’s timeline, ingest modules, or reporting, choose **Prepare Autopsy image** and select a destination. OmniRecovery reads back the working copy and displays its path and SHA-256. In the separately installed Autopsy application, create or open the case, add the displayed `data/capture.dd` as a disk image, and select the ingest modules you need. **Inspect a saved Autopsy case index** opens OmniRecovery’s reader for a single-user SQLite case database. [Autopsy ingest documentation](https://www.sleuthkit.org/autopsy/docs/user-docs/4.23.0/command_line_ingest_page.html)

```sh
omnirecovery analyze-leapp aleapp /cases/android-export /cases/reports \
  --checkout /opt/aleapp --python /opt/aleapp-venv/bin/python \
  --script-sha256 ENTRYPOINT_SHA256

omnirecovery analyze-leapp ileapp /cases/iphone-backup /cases/reports \
  --format itunes --checkout /opt/ileapp --python /opt/ileapp-venv/bin/python \
  --script-sha256 ENTRYPOINT_SHA256

omnirecovery tsk-deleted /cases/card.dd /cases/reports \
  --sector-size 512 --sector-offset 0

omnirecovery tsk-recover /cases/card.dd /cases/reports \
  --sector-size 512 --sector-offset 0 --address FILESYSTEM_ADDRESS \
  --source-sha256 SHA256_FROM_THE_LISTING

omnirecovery testdisk-list /cases/card.dd /cases/reports
omnirecovery photorec-carve /cases/card.dd /cases/reports
omnirecovery import-fqlite /cases/sqlite-report.jsonld /cases/reports
omnirecovery verify-acquisition /cases/reports/OmniRecovery-acquisition-EXAMPLE
```

The destination parent must already exist and have room for the input copy and results. The LEAPP adapter expects trusted upstream code and its installed dependencies. The recorded digest covers the entrypoint. Dependency verification and operating-system isolation belong to the analysis environment. In air-gapped work, provision dependencies offline and enforce the network policy at the operating-system level. Use a local backup copy when handling iTunes encryption. The adapter has no passphrase forwarding.

[Android ALEAPP](https://github.com/abrignoni/ALEAPP) · [iOS iLEAPP](https://github.com/abrignoni/iLEAPP) · [Sleuth Kit fls](https://www.sleuthkit.org/sleuthkit/man/fls.html)

Sleuth Kit saves the selected candidate as `data/recovered.bin` and records its original listed path in `data/omnirecovery-analysis.json`. Deleted extents may hold reused data. TestDisk saves `data/testdisk-partitions.txt`. PhotoRec saves files under `data/carved.*` for review and may report false matches. FQLite import preserves the upstream report and its claimed SQLite source metadata. Running database recovery and verifying its source hashes remain separate steps.

[Sleuth Kit icat](https://www.sleuthkit.org/sleuthkit/man/icat.html) · [CGSecurity scripted usage](https://www.cgsecurity.org/wiki/Scripted_run) · [FQLite CASE exporter](https://github.com/pawlaszczyk/fqlite/blob/master/src/fqlite/export/CASEExport.java)

## Feature extraction and custom carving

The standard Scalpel profile covers JPEG, PNG and PDF. Each run records the source digest, helper executable digest and configured profile. OmniRecovery preserves custom signature settings with their SHA-256 and retains the original output reports.

```sh
omnirecovery analyze-image bulk-extractor card.dd ./reports
omnirecovery analyze-image foremost card.dd ./reports
omnirecovery analyze-image scalpel card.dd ./reports --config signatures.conf
```

The macOS package includes universal Foremost 1.5.7 and Scalpel 1.60. The same carvers ship in the separate macOS carver ZIP. The build includes upstream source, notices, a Debian maintenance patch for Scalpel and the build recipe. To supply bulk_extractor on macOS, install the Homebrew formula `bulk_extractor`. The cross-built Windows portable package includes x64 Foremost and Scalpel. Windows bulk_extractor and the Linux helpers use separate installations. [Carver build script](../desktop/scripts/package-macos-carvers.sh)

On Intel macOS, a 1 MiB fixture contained one PNG and the address `qauser@example.org`. Foremost and Scalpel recovered the byte-identical PNG, and bulk_extractor 2.2.0 reported the seeded address. Both macOS carvers also recovered a synthetic payload exactly using a custom header and footer. All five output manifests passed independent verification. The fixture results establish these cases only. The arm64 slices were verified in the package and hardware execution was tested on Intel.

## 0.3.10 validation

- ALEAPP reported the seeded model from a synthetic Android `vendor/build.prop`. OmniRecovery recorded 125 report files with hashes. [Tested ALEAPP revision](https://github.com/abrignoni/ALEAPP/commit/6f0fc4d22d0b661bebcc7b1415c087a87607dc6c)
- iLEAPP reported the seeded build from a synthetic iOS `SystemVersion.plist`. OmniRecovery recorded 107 report files with hashes. [Tested iLEAPP revision](https://github.com/abrignoni/iLEAPP/commit/ff134661f602c2009a87f709b85970e608dcac73)
- Linux CI used the installed Sleuth Kit to find a seeded deleted FAT entry. [Linux package validation](https://github.com/sabbirimon/OmniRecovery/actions/runs/43215121835)

The LEAPP checks used Python 3.13 on Intel macOS with network access disabled during analysis. Coverage applies to the seeded Android and iOS filesystem exports. A real Finder backup and broader artifact coverage remain validation work.

## Upstream repository audit

The original inventory was reviewed on 2026-11-12. Repositories introduced by the shared conversation were checked on 2026-12-01 using GitHub metadata, source, and license files. Their links below pin the reviewed revision. Adapter status refers to OmniRecovery. A repository review establishes an integration candidate. Each proposed adapter has its own execution and ground-truth tests.

| Upstream | License and status | Integration and first validation |
| --- | --- | --- |
| [scrcpy](https://github.com/Genymobile/scrcpy) | Apache-2.0. Integrated as an installed helper | Keep display-only USB and paired Wi-Fi preview in Device Service. Qualify launch and teardown, transport selection, and opt-in camera/audio on separate supported devices |
| [ALEAPP](https://github.com/abrignoni/ALEAPP) | MIT. Optional CLI adapter | Qualify a pinned checkout against a representative Android export. Map tool results to the source path, parser and timestamp basis, and expose verified reports in Forensics |
| [iLEAPP](https://github.com/abrignoni/iLEAPP) | MIT. Optional CLI adapter | Qualify a known filesystem export and an unencrypted Finder or iTunes backup. Verify handling of missing or unsupported domains and explicit time-zone conversion |
| [OpenDFIR-Mobile](https://github.com/AlfinAqilaMuzaki/OpenDFIR-Mobile/tree/62d80b391cae1b7a1a585eaffce4f62d131550d7) | MIT | Workflow reference. Compare its ADB scope and reports against existing acquisition before reusing modules. |
| [ALEX](https://github.com/prosch88/ALEX/tree/563efd3efeaba589cb29d95ba11528d692152930) | GPL-3.0 | Workflow reference. Existing OmniRecovery ADB adapter remains the active collector. |
| [crush-forensics](https://github.com/kalink0/crush-forensics/tree/08546d72257f13a8e67447f125bebe8cc647e144) | Apache-2.0 | Artifact-browser reference. Evaluate import formats and per-component notices. |
| [Android-Forensic-Analysis-Toolkit](https://github.com/MithranHarsha/Android-Forensic-Analysis-Toolkit/tree/6bd2335175bdbfacb50b318bd4fe0b3d9c33c9b8) | MIT text with an authorized-use note | SQLite/WAL and byte-provenance reference. Evaluate known-answer recovery results before introducing an adapter. |
| [wa-crypt-tools](https://github.com/ElDavoo/wa-crypt-tools/tree/b6f67453d19e443f53f57da0361f3ef5e8b6821d) | GPL-3.0 | Installed wadecrypt adapter added for supplied crypt12/14/15 backups and key files. Exact database output matched the public crypt12/14/15 fixtures; wrong-key and damaged-input rejection are recorded in [validation](validation-2026-12-01.md). |
| [whapa](https://github.com/B16f00t/whapa/tree/c17ca34e570411280fa2ccd3db0b08394da246b3) | No repository-level license obtained in the current API review | Evaluation only. Read Android/iOS parser scope; code reuse and bundling remain blocked on license clarification and schema fixtures. |
| [iphone_backup_decrypt](https://github.com/jsharkey13/iphone_backup_decrypt/tree/8e0341807ec1bea4a6848e834ce128cb5cf1c41e) | MIT project plus BSD-3-Clause-origin code noted in LICENSE.txt | Planned supplied-password iOS backup adapter. Verify supported generations, Manifest.db mapping, wrong-password handling and output provenance. |
| [libusb](https://github.com/libusb/libusb/tree/73a6eb8802d388c1150ec34a84a8c5af3fef738a) | LGPL-2.1 text; per-component terms apply | Optional lower-level USB reference. Existing ADB/libimobiledevice transports remain active; raw libusb does not grant private phone data access. |
| [mvt](https://github.com/mvt-project/mvt/tree/829becf8e7a34af64b3db33089d5b84b0917fdd5) | Custom MVT license | Optional import or separately installed analysis candidate. Review the custom license and consent constraints. |
| [libimobiledevice](https://github.com/libimobiledevice/libimobiledevice/tree/a7c6a134fec64be56bf689032d0487f728e22d84) | LGPL-2.1 | Existing installed iOS backup and recovery-mode helper integration. Pairing diagnostics and encrypted-backup input remain open. |
| [usbmuxd](https://github.com/libimobiledevice/usbmuxd/tree/78a75a31a6c016782a7aeb82cc14b331a7adbc83) | GPL-2.0 | Underlying iOS transport service. Its GPL-2.0 license differs from the GPL-3.0 claim in the shared plan. |
| [androidqf](https://github.com/mvt-project/androidqf) | MVT License 1.1. Package inventory import available | Read package names, installer, user, UID, flags and file counts from packages.json. Check collection-side device effects and its usage conditions before any separate live adapter |
| [AFLogical OSE](https://github.com/nowsecure/android-forensics) | Archived provider. CSV interchange reader available | Read named provider columns with quoted commas, newlines and escaped double quotes. Test schema and encoding differences from legacy Android exports |
| [OpenMF](https://github.com/scorelab/OpenMF) | Apache-2.0. Table TSV import available | Read named columns from its database table exports, preserving literal quotes. Ambiguous multiline TSV needs the original database. Exercise timestamp and schema conversion. The upstream live collector expects a rooted Android phone |
| [OmniForensix-Mobile](https://github.com/MrKhan025/OmniForensix-Mobile) | Apache-2.0. Case metadata import available | Read the evidence file inventory and reported digests from case_metadata.json. Review dependency licenses, format compatibility, and key handling before choosing an adapter |
| [RecoverKit](https://github.com/DataDave-Dev/recoverkit) | Apache-2.0. Manifest output import available | Read output paths, reported sizes and digests from schema 1 manifest.json. Test against a staged deletion timeline and non-deletion causes of record-ID gaps. Preserve original evidence and distinguish thumbnails from full files |
| [FQLite](https://github.com/pawlaszczyk/fqlite) | Apache-2.0. CASE report import available | Qualify a pinned version on copied SQLite databases and supplied sidecars. Validate page or row locations, deleted-record candidates, false positives, and recovered values against known ground truth |
| [The Sleuth Kit](https://github.com/sleuthkit/sleuthkit) | Mixed component licenses. `fls` and selected `icat` extraction available | Extend tests beyond the seeded FAT fixture. Test FAT, NTFS and ext images with intact, fragmented and overwritten examples |
| [Autopsy](https://github.com/sleuthkit/autopsy) | Apache-2.0 license text and component-specific notices. SQLite case index import available | Read stored file IDs, names, paths, sizes, metadata flags and modification times from tsk_files. Test timestamps, data-source identity and unsupported artifacts on representative exported cases |
| [Digler](https://github.com/ostafen/digler) | MIT. Early upstream release. Planned benchmark | Compare carving on verified images with known signatures, truncation, embedded objects and overlapping extents. Keep the upstream report and do not infer deletion from a signature match |
| [TestDisk](https://github.com/cgsecurity/testdisk) | GPL-2.0 repository. Partition listing available | Extend partition discovery tests against disposable copies and damaged partition tables. A partition write is a separate operation |
| [PhotoRec](https://github.com/cgsecurity/testdisk) | Same upstream repository as TestDisk. Whole-image carving available | Compare output hashes and coverage with seeded evidence and preserve tool-specific provenance |
| [RecoverPy](https://github.com/PabloLec/RecoverPy) | GPL-3.0 repository. Planned evaluation | Evaluate its interactive block search with an offline synthetic image. Preserve hit offsets and verify reconstructed bytes where a reference digest is available |
| [Volatility 3](https://github.com/volatilityfoundation/volatility3) | Volatility Software License. Local process-list adapter | Verified Linux pslist on the upstream sample image, with 133 rows. Windows and macOS memory fixtures remain to be qualified. Dedicated wrapper distribution is subject to upstream source-sharing terms |
| [Data Recovery Using Python](https://github.com/alok-kumar8765/Data_Recovery_Using_Python) | MIT. Planned benchmark | Review its imaging and carver implementation against the Rust engine. Test advertised formats and hash reporting with the same fixture corpus. The submitted link joined this repository with the topic index |
| [ForensicsTools](https://github.com/mesquidar/ForensicsTools) | CC0-1.0 curated index | Use as a discovery source. Evaluate each proposed tool’s own repository, license, release and tests before selecting it |
| [Awesome Forensics](https://github.com/cugu/awesome-forensics) | CC0-1.0 curated index | Use to locate comparison tools and test corpora. Check the dataset or tool owner’s distribution terms before incorporating any material |
| [GitHub file-recovery topic](https://github.com/topics/file-recovery) | Discovery index with independent projects | Use to identify specific candidates. Record the exact repository and review it before introducing a dependency |

The [2026-12-01 metadata and license snapshot](upstream-review-2026-12-01.json) records current revisions for 29 requested repositories. GitHub does not identify every license; the per-project text and component licenses still govern. This retrieval is not a complete source-code security audit.

GNU ddrescue is a separate [official GNU upstream](https://www.gnu.org/software/ddrescue/) candidate for resumable failing-media imaging. No code is bundled or adapter implemented; pin a verified release and qualify mapfile resume and read-error behavior before adding it.

## Implementation sequence

1. **Broaden Forensics validation.** Add imported report review and helper availability checks. Extend the pinned ALEAPP and iLEAPP fixtures to representative artifacts and an unencrypted Finder backup, and compare results to direct invocation. Keep the Sleuth Kit FAT fixture as a regression check.
2. **Standardize provenance.** Store the source digest, tool/version, argument profile, read scope, original report digest, and per-item evidence location. Display items as active files, deleted metadata, carved candidates, thumbnails, or fully verified exports as supported by their evidence. Treat gaps and unavailable regions as observations. Open HTML reports as external files or show parsed fields without executing upstream report content in the desktop app.
3. **Add mobile record and disk recovery coverage.** Qualify FQLite import against actual recovered records from copied SQLite databases and sidecars. Add mobile collectors’ exports and broaden selected `icat` extraction fixtures. Verify source integrity and output SHA-256. Test unavailable permissions, encrypted inputs, unsupported schemas, missing sidecars, and files whose extents have been reused.
4. **Compare independent methods.** Evaluate RecoverKit and OmniForensix-Mobile on named artifacts. Benchmark PhotoRec, Digler, and Data Recovery Using Python on the same images. Track recall, wrong matches, time, peak memory, and whether each result includes original path or offset. Keep TestDisk partition inspection, RecoverPy block search, and Volatility process enumeration tied to their own evidence types.
5. **Qualify the release.** Pin helper revisions and dependency versions, document upstream notices and distribution choices, and make the offline install path explicit. Test macOS, Windows, and Linux on supported fixture formats and dedicate authorized hardware to USB flows. Include corrupt files, timeouts, duplicate results, source changes, and read-only input checks. Treat test results as applying to the exact helper, platform, and fixture combination exercised.

The desktop source tree stays MIT. The current adapters use installed upstream tools with their own terms. The remaining entries are planned work or research references.

## Commercial suite references and Android Forensic Toolkit

**Android deletion evidence.** Cellebrite describes full filesystem extraction as covering active app files, logs, caches and metadata. Its Android collection guide reports that file-based encryption makes usable data in unallocated space difficult to obtain. EaseUS’s published desktop MobiSaver workflow requires root access for its Android scan. Neither guide demonstrates recovery of the original bytes after a verified overwrite or destruction of the necessary keys. [Cellebrite extraction capabilities](https://media.cellebrite.com/wp-content/uploads/2024/04/Cellebrite-Inseyets-Advanced-Extraction-Capabilities.pdf) · [Cellebrite Android collection guide](https://cellebrite.com/en/blog/android-data-collection-simplified/) · [EaseUS MobiSaver desktop guide](https://www.easeus.com/support/mobisaver-for-android/)

OmniRecovery’s media-history reader uses SQLite’s documented WAL format. Its Android Recovery case importer reads the open-source collector’s on-disk reports and verifies the referenced files. The existing FQLite CASE importer and ALEAPP adapter accept additional artifacts, including vendor-specific gallery databases through compatible parsers. SocketSweep, also reviewed for this release, enumerates accessible storage over ADB. Its directory listing does not provide the contents of unallocated blocks. [SQLite WAL](https://www.sqlite.org/fileformat2.html#the_write_ahead_log) · [Android Recovery case writer](https://github.com/lutfizp/Android-recovery/blob/cd24bdc4c5c351cc46d64e03abaee7a3baf6ae69/mobile_recovery/workflow.py) · [FQLite](https://github.com/pawlaszczyk/fqlite) · [ALEAPP Samsung Gallery parser](https://github.com/abrignoni/ALEAPP/blob/main/scripts/artifacts/galleryTrash.py) · [SocketSweep](https://github.com/VishnuSrivatsava/SocketSweep/tree/0132a7fa0d51e046811bd6d27123685b2a2844d6)

| Disposable input | Verification result |
| --- | --- |
| Linux ext4 image with a PNG deleted from `DCIM/Camera`, discard disabled | The directory method returned zero named photos. PhotoRec in the combined scan recovered the exact 1,641-byte original. Zeroing its payload in a second image produced zero photos. |
| AOSP v3 thumbnail cache and a case created from it by Android Recovery revision `cd24bdc` | Both readers identified the same 4,926-byte JPEG at byte offset 10,013. The case import verified SHA-256 `a89953424db4f0f66ca120b2a0620cdb2ba726c5ec03ec661220b15e4e97966a`. |
| Android-style SQLite MediaStore database with three committed transactions | Independent SQLite reads found IDs `23`, then `23,24`, then `24`. OmniRecovery reported the earlier name for ID `23` and kept the file payload count at zero. |

OmniRecovery exposes logical Android acquisition, trusted iOS backups, disk-image analysis, source hashes and examination reports. Its Autopsy importer reads a supplied case database. Support for locked-device extraction, physical acquisition of encrypted internal flash and commercial evidence containers has not been demonstrated. The commercial products remain workflow references.

The archived ResleyR Android Forensic Toolkit contains Java FAT12/FAT16/FAT32, MFT/NTFS and hex editor sources. The upstream repository has no declared repository-level license. OmniRecovery implements filesystem inspection through its own FAT32 reader and installed Sleuth Kit, and offers read-only source byte inspection in Scan media. [Reviewed source tree](https://github.com/ResleyR/Android_Forensic_Toolkit/tree/e48e27083f4454d21b70e1fb1c49a9e850a1650a)

## Logical extraction and network evidence

| Tool | Current path | Evidence scope |
|---|---|---|
| ADB | Selected Android → Browse files, Recently deleted, or Backup device | Authorized shared files, accessible system trash records and device details |
| MTP | OS-visible file transfer or a supplied mounted folder/export | Logical files the phone exposes. Native MTP-only browsing on all three desktops remains an integration gap |
| AFLogical OSE (NowSecure Android Forensics) | Artifact records → AFLogical OSE → choose provider CSV | Header-named provider fields and quoted multiline records. The upstream collector writes to the handset. The importer reads the exported copy on the workstation |
| AndroidQF | Artifact records → androidqf → packages.json | Inventory from a supplied collection. Other files in the collection need separate readers |
| MVT for Android | External analysis of a compatible AndroidQF collection | Indicator checks and investigation findings. An integrated MVT runner remains planned |
| PiRogue Tool Suite | Evidence workspace → Network evidence | Offline PCAPNG conversion, HAR review and evidence metadata import |

[NowSecure source inspected](https://github.com/nowsecure/android-forensics/tree/1ab7ce96e3e8d874afa408a11646a960a2818557) · [MVT Android methodology](https://docs.mvt.re/en/latest/android/methodology/) · [PiRogue review of 47 repositories](pirogue-tools.md)

The Douglas Habian AndroidForensics toolkit is a collection of ADB shell scripts and reference material. OmniRecovery implements a selected-device diagnostic terminal and collects allowlisted device properties in Rust. Boot verification and storage encryption fields come from Android system properties. The lutfizp Android Recovery tool distinguishes trash payloads from orphaned previews and validates Gallery2 cache records. Its case summaries can be imported through Artifact records → Android Recovery. OmniRecovery preserves captured-trash and recovered-preview counts separately. The native thumbnail search finds accessible cache candidates. For a saved Gallery2 cache region, the Rust extractor checks record offsets, Adler-32 checksums and JPEG/PNG structure, decodes each candidate and saves its exact encoded bytes with the cache offset. A matching sibling index adds record-key checks and lets examination continue past corrupt records. Without an index, the extractor walks sequential records. The manifest describes cached previews and their source hash. Physical deletion time and the existence of the original media require separate evidence. [AndroidForensics reviewed revision](https://github.com/DouglasFreshHabian/androidForensics/tree/457cb70cd2995256acaf5caf71bc8edb0e994437) · [Android Recovery reviewed revision](https://github.com/lutfizp/Android-recovery/tree/cd24bdc4c5c351cc46d64e03abaee7a3baf6ae69)

### Live iPhone and iPad media

Connect an unlocked iPhone or iPad by USB and approve Trust. On macOS, establish trust in Finder. On Windows, install Apple Devices and confirm the device appears there. On Linux, install and start `usbmuxd` and pair with `idevicepair pair` from libimobiledevice-utils. OmniRecovery includes its AFC client in the desktop packages. The standard Apple File Conduit service determines which shared media folders the phone exposes.

Select the device in the portable file browser to open folders and save a file to a new local destination. The export checks that the source size and modification time stayed consistent and records the SHA-256 of the saved file. To add content, use **New folder** or **Import file** in a writable shared folder. Import re-reads the file on the device and compares SHA-256 before reporting success. Some iOS versions restrict hard links. In that case OmniRecovery returns the verified copy inside a uniquely named **OmniRecovery Import** subfolder and displays its actual path. Existing files and folders are preserved.

### Android recovery tool review, 3 December 2026

| Projects reviewed | Fit for OmniRecovery |
| --- | --- |
| [android-file-recovery](https://github.com/eslamfaisal/android-file-recovery), [Android-recovery](https://github.com/lutfizp/Android-recovery), [recoverkit](https://github.com/DataDave-Dev/recoverkit) | Shared trash, caches, lost clusters saved as ordinary files in `LOST.DIR`, and source provenance apply to the authorized ADB workflow. OmniRecovery implements the ordered cache methods with its own Rust readers and records failed attempts. It also reads supplied RecoverKit reports. |
| [sqlite-forensic](https://github.com/SecurityRonin/sqlite-forensic), [SQLite Dissect](https://github.com/dod-cyber-crime-center/sqlite-dissect), [Android Forensic Analysis Toolkit](https://github.com/MithranHarsha/Android-Forensic-Analysis-Toolkit) | Candidates for offline analysis of a supplied database and its original sidecars. OmniRecovery currently reconstructs supported MediaStore WAL history and can display the database header. General freelist and rollback-journal row recovery still needs a tested adapter. A freelist page count gives no deleted-message count. |
| [ALEAPP](https://github.com/abrignoni/ALEAPP), [ADBExtractorAndAnalyzer](https://github.com/labcif/ADBExtractorAndAnalyzer), [Forensic Acquisition Toolkit](https://github.com/MoonShadeAD/Forensic-Acquisition-Toolkit), [Android Forensic Toolkit](https://github.com/ResleyR/Android_Forensic_Toolkit) | ALEAPP already runs against staged Android exports. The other projects overlap with existing acquisition, hashing and image-analysis tools. Record parser versions and retain byte-level source references when extending artifact coverage. |
| [Broken Phone Recovery](https://github.com/v1nc/Broken-Phone-Recovery), [Smart Screen Unlocker Recovery](https://github.com/utkarshs9660/Smart-Screen-Unlocker-Recovery) | User-operated input and mirroring fit Device Doctor and the existing authorized screen mirror. A device with a broken digitizer still needs a working authorization path. |
| [EDL](https://github.com/bkerler/edl), [loaders](https://github.com/bkerler/loaders), [mtkclient](https://github.com/bkerler/mtkclient), [Windows wrapper](https://github.com/codefl0w/mtkclient-windows-installer), [spreadtrum_flash](https://github.com/ilyakurdyukov/spreadtrum_flash), [action_spd_dump_it](https://github.com/TomKing062/action_spd_dump_it), [SFD Tool](https://github.com/C-Hidery/sfd_tool), [Heimdall](https://github.com/Benjamin-Dobell/Heimdall), [Heimdall fork](https://github.com/Rev4N1/Heimdall) | These projects concern device-specific servicing, firmware or boot modes. For the read-only fallback workflow, an independently acquired and documented image is the applicable input. Switching boot modes or flashing changes the conditions of acquisition. |
| [nand-dump-tools](https://github.com/SySS-Research/nand-dump-tools) | Offline ECC processing can apply when an examiner has a compatible raw NAND dump and knows its geometry. Retain the original dump and hash the corrected derivative before scanning. |

### Review a scan before saving copies

In Phone file manager select a connected Android phone, its volume, and a scan method. Present files, trash and caches can be checked together. Disk image recovery offers filesystem records, signature carving and a combined media scan. Choose a working folder with room for staging the image and findings. The results window shows the source, coverage and evidence for each finding. Filter by evidence or path, select the files to keep and choose **Recover selected**. The destination folder includes the verified copies and a selection manifest. Closing the review releases temporary scan data.

A deleted filesystem record can retain a filename after its content becomes unavailable. These rows remain visible for inspection. Signature matches have unknown deletion status. On a connected Android phone the scan covers storage readable through the selected connection.

### Inspect conversations

Open **Artifact records**, choose a chat profile and source, then **View conversations**. Search by participant or conversation, search messages, and page through the history. **Open saved chat report** reloads an OmniRecovery JSON records report. The viewer imports up to 20,000 records and marks partial imports. Dates and participants depend on the source. Plain transcripts preserve source lines.

In the conversation viewer, group messages by conversation, participant, phone number, or source account ID. Participant names without stable identifiers stay scoped to their original conversation. Phone grouping recognizes punctuation differences and preserves local numbers without assuming a country. You can filter for attachments or replies. The viewer keeps the original conversation, record ID where supplied, and imported row number.

### Desktop updates

In Settings → Software updates, choose manual checks, daily checks, or daily checks with automatic download. Open the verified installer when ready. Windows opens Setup, macOS opens Installer, and Linux delegates the Debian package to the desktop package handler. Portable users can also download the new portable archive from the release page.

For a new release, set `desktop/release-tag.txt` before building. Use `python3 desktop/scripts/sign-desktop-update.py --tag TAG --key PRIVATE_KEY_PATH --packages INSTALLER_DIRECTORY --output desktop-update.json` and upload the resulting file alongside all three installers to the matching GitHub release. The app checks release revisions numerically and verifies the publisher's Ed25519 signature, installer length and SHA-256. Back up the private signing key separately from the repository.
