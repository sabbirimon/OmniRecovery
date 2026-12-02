# OmniRecovery 0.3.17 workflow verification

## USB file access

Open **My devices → USB file browser**, choose the connection and check the device name above the listing. With multiple devices the browser waits for a selection. Use **Up one folder** to navigate and **Save copy** to export a file. The receipt includes the local path, byte count and SHA-256. A failed download or an existing destination leaves the existing local file intact.

| Connection | Operations | Host requirements |
| --- | --- | --- |
| Android File transfer (MTP) | Discover phones, select a storage volume, open folders, export individual files | On Windows use a device visible in File Explorer. macOS includes libmtp and libusb. Linux can read a mounted GVfs MTP device or use libmtp directly. Unlock the phone, select File transfer and approve file access if prompted. |
| Trusted iPhone or iPad (AFC) | Browse the shared media directory, export a file, create a new folder, import a local file into a writable folder | Trust the computer on the device. macOS uses the system Apple USB service. Windows needs Apple mobile device services. Linux needs usbmuxd. The AFC helper ships in the desktop packages. |
| Android USB or wireless debugging (ADB) | Browse shared and hidden files, scan public trash records, capture device details, run group jobs, open the live display | Authorize the computer on the phone. MTP and ADB have separate device lists. |
| Phone backup or disk image | Analyze a previously captured source, compare captures, inspect records or run available recovery engines | Select the actual backup or image. The shared-file protocols expose files the device currently shares. Deleted-block recovery requires a source containing those blocks. |

The iOS import workflow checks the transferred bytes. If the phone restricts hard links, the file can be returned under a new import folder. The operation reports its actual device path. Apple controls which shared folders are writable. The app does not browse app-private sandboxes through the media service.

## Desktop workflow checks

| What was exercised | Test evidence |
| --- | --- |
| Navigation, settings and mirrored windows | Browser tests opened all 17 sidebar destinations, edited and reloaded all seven preferences, synchronized two windows, checked refresh behavior and verified the saved USB and Wi-Fi quality independently. |
| Device selection, Phone companion, backup, group jobs and live preview | Phone and forensic workspace suites exercised the actual frontend with a synthetic native bridge. The fixtures include multiple, disconnected and unavailable devices. |
| USB file browser | A two-Android and one-iPhone fixture covered explicit device selection, folder navigation, local export arguments, iOS import and folder creation, arriving results from a previous phone, transport failure, empty folders and disconnection. |
| Repair, forensic analysis, capture comparison and toolbox navigation | Browser tests exercised selection, action routing, result display and unavailable helpers. Rust tests exercise the native implementations on their covered inputs. |
| Diagnostics, security review, plan generation, activity logs and investigation | Browser tests checked both security modes, export and cancellation, goals and disconnected drives, and source changes across three planner modes. No real external model or destructive device operation was needed. |
| Third-party code | The [repository inventory](upstream-review-2026-12-01.json) records revisions and licenses reviewed. The [engine integration audit](forensic-integrations.md) identifies which engines run and which report formats the app reads. The 0.3.17 USB transports add [libmtp](https://github.com/libmtp/libmtp) and [gidevice](https://github.com/electricbubble/gidevice). |

## Windows workstation check

The offline kit contains the Microsoft WebView2 installer, desktop app, CLI, mobile helpers and `Test-OmniRecovery.ps1`. With a physical Samsung plugged into Windows, the check can exercise native launch, WPD detection, folder listing and a known file copy. It records whether the host already had WebView2. A PC with WebView2 already present can qualify launch and USB behavior, but a first-time runtime installation requires a machine without it. See the [Windows procedure](windows-setup.md).

### Native results

| Test | Result |
| --- | --- |
| Windows 11 build 26300, physical Galaxy A20s | Windows identified one WPD device. A missing folder size in PowerShell 5.1 originally prevented opening its storage. The corrected adapter listed one volume, 751 root entries and 29 items in Downloads. Two independent reads of an 8,050-byte file matched by SHA-256. ADB reported unauthorized. |
| Intel macOS, physical Sharp AQUOS R7 | The final universal app’s CLI listed the phone through the bundled MTP libraries. Two independent downloads of a 145,989-byte file matched the reported sizes, receipt hashes and independently calculated SHA-256 digests. |
| iOS file access | A paired USBMux/lockdown/AFC fixture exercised browsing, a 230,000-byte export, new folders, verified uploads, transport faults and refusal to overwrite existing data. Physical iPhone/iPad testing remains open. |
| Rust and Android | 72 core Rust tests and 8 desktop tests passed. One desktop test requires two preselected physical phones and was skipped. Android companion Gradle unit tests passed. |
| macOS distribution | Both architectures passed the embedded HTML/JavaScript binding check. The offline archive contains the universal DMG and four pinned ALEAPP/iLEAPP parser images for Intel and Apple Silicon. All five image hashes and ZIP CRCs verified. |
| Windows runtime | WebView2 158.0.4370.45 was installed before the test. Windows Sandbox was unavailable. Installing the bundled runtime for the first time on a clean Windows host remains unverified. |
| Windows offline release | All 431 payload hashes verified. The 500,689,972-byte archive matched its SHA-256 on the Windows PC. The offline launcher opened the Recovery toolbox from a fresh user installation, and My devices opened the USB file browser. Windows stopped enumerating the A20s before the final packaged-app hardware rerun. |
| macOS desktop | Device Doctor displayed its native results, the group selector opened, and the physical Sharp file manager displayed folders, hidden files and a trash candidate. The live view refreshed and paused, the enlargement control was visible, and the device terminal returned uptime from the selected phone. |
| Ubuntu 22.04 x64 | The final Debian package installed, the GTK/WebKit Recovery toolbox rendered, and the CLI found the seeded JPEG and PNG. GVfs fixture export passed. The packaged AFC binary completed a read/write fixture in an isolated Linux root. The guest had no physical phone attached. |

### December 2 physical AQUOS R7 check

On Intel macOS, the USB-authorized Sharp A202SH returned a newly created MediaStore trash item. OmniRecovery exported the PNG and matched its original bytes and SHA-256. A separately unlinked control file was absent from the trash scan. The test removed its fixtures. All nine companion disk-image and integrity checks passed on the same host. See the [acceptance report](recovery-acceptance-r7.json).

Run `python3 desktop/tests/recovery-acceptance.py PATH_TO_CLI --r7-adb PATH_TO_ADB --engines` with one authorized A202SH attached. The test selects that model explicitly. The Windows A20s deleted-file test and clean Windows runtime installation still require native verification.
