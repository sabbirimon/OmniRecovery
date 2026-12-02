# Third-party software and integration notices

OmniRecovery's original source is under the [MIT license](LICENSE). Third-party tools retain their own licenses. This repository does not relicense upstream GPL, LGPL or custom-license projects as MIT.

## Rust and desktop dependencies

The [Rust dependency inventory](docs/rust-dependencies-2026-12-01.json) records 492 registry package/version combinations with Cargo license metadata and upstream links. It covers target-platform dependencies, not only code linked into a particular executable.

`Cargo.lock` and `desktop/Cargo.lock` record the exact crates used by the CLI/library and Tauri desktop. Their Cargo package metadata identifies licenses and upstream repositories. A generated, audited complete distribution SBOM and full transitive notice bundle remain release-hardening work. These lockfiles alone are not a complete license notice inventory.

## Android dependencies

`android/app/build.gradle.kts` records Android build and test dependencies. Android's APIs and the Gradle/Android build toolchain retain their respective upstream licenses. Debug APKs are previews signed with a development key.

## Optional external engines

The [forensic integration inventory](docs/forensic-integrations.md) records every requested upstream project, known license, implementation status and intended validation. In particular:

| Project | License | Current relationship |
| --- | --- | --- |
| scrcpy | Apache-2.0 | Bundled Windows portable preview helper. Other platforms use installed tools |
| ALEAPP and iLEAPP | MIT plus bundled third-party terms | Optional Windows x64 portable parser pack, with pinned upstream archive and executable SHA-256 checks. Python checkout adapters are also supported. |
| wa-crypt-tools | GPL-3.0 | Separately installed `wadecrypt` adapter; reviewed revision and public fixture validation recorded |
| The Sleuth Kit | Component-specific | Portable Windows includes the upstream tools. Other platforms use installed helpers |
| TestDisk and PhotoRec | GPL-2.0 | Windows portable includes the upstream binaries. Other platforms use installed tools |
| FQLite | Apache-2.0 | CASE report import; FQLite is not bundled |
| libimobiledevice | LGPL-2.1 | Separately installed iOS helpers |
| usbmuxd | GPL-2.0 | Independently installed iOS transport infrastructure |
| MVT / androidqf | Custom MVT license | Reads exported package inventories. The upstream live collector is separate |

External helper invocation does not eliminate licensing obligations. A distributor must review the actual combined package, provide required notices/source offers and check each dependency's terms before bundling. No external-engine binaries or copied source from these new integration candidates are added by the 0.3.12 work.


## Windows cross-built runtime files

The local GNU/LLVM Windows preview includes `libunwind.dll` from the reviewed LLVM-MinGW 20260908 toolchain with its Apache-2.0/LLVM exception notice and MinGW runtime notice files. It also includes `WebView2Loader.dll` matching Microsoft.Web.WebView2 SDK 1.0.3800.47, with the SDK's redistribution notice. The packager verifies the pinned SDK archive and matching loader bytes. The separately installed Microsoft Edge WebView2 Runtime is not included. See `package-manifest.json` and `licenses/` inside that portable ZIP.

## Device identification and product photography

Offline retail names derive from Google's [supported devices catalog](https://storage.googleapis.com/play_public/supported_devices.html). The generated index omits ambiguous model keys. Selected model photographs are product references credited to [Samsung Galaxy A20s](https://www.samsung.com/lb/business/smartphones/galaxy-a/galaxy-a20s-a207-sm-a207fzkdmid/) and [Sharp AQUOS R7](https://jp.sharp/products/aquos-r7/s/). The live screen is supplied by the selected device. Product photography remains the vendor's work. Public redistribution rights for the photos have not been established.

The Windows portable package also contains the upstream Windows x64 scrcpy 5.0.1 distribution, including its ADB client, USB DLLs, FFmpeg and SDL components. Its original notice and archive digest are retained under scrcpy/. See the [upstream release and source](https://github.com/Genymobile/scrcpy/releases/tag/v5.0.1).


The Windows portable build includes the original upstream [Sleuth Kit 4.15.0 distribution and source](https://github.com/sleuthkit/sleuthkit/releases/tag/sleuthkit-4.15.0) and [TestDisk/PhotoRec 7.2 distribution and corresponding source](https://www.cgsecurity.org/wiki/TestDisk_Download). Their distribution files, notices and download digests are retained in the sleuthkit and testdisk folders.

The local memory analysis integration invokes a separately installed Volatility 3. The [Volatility Software License](https://github.com/volatilityfoundation/volatility3/blob/develop/LICENSE.txt) includes source-publication terms for distributed dedicated wrappers. The local builds have not been published.

The desktop phone folder viewer embeds jsTree 3.3.17 and jQuery 3.7.1 under the MIT license. Unmodified distributions, theme assets and both license files are in desktop/frontend/vendor/jstree. Upstream projects are https://github.com/vakata/jstree and https://github.com/jquery/jquery.


The macOS 0.3.16 bundle contains universal scrcpy 5.0.1 with its Apache-2.0 notice, ADB 37.0.1 with the matching Android Platform-Tools notices, and the server, manual and resources from the two upstream scrcpy archives. The helper directory records their download URLs and pinned digests. [Official scrcpy 5.0.1 distributions](https://github.com/Genymobile/scrcpy/releases/tag/v5.0.1)

The macOS application, optional macOS carver add-on, and cross-built Windows x64 portable package ship Foremost 1.5.7 and Scalpel 1.60 as independently invoked executables. The carvers directory includes complete source archives, the Debian patch used for Scalpel's variadic logging, the original notices and the build script. The Windows build includes a UCRT signal-name compatibility function and MinGW runtime and winpthreads notices. Scalpel and the Debian changes carry GPL-2.0-or-later terms. Foremost's source records U.S. Government authorship and upstream attributions. bulk_extractor is an external installation. [Foremost](https://foremost.sourceforge.net/), [Debian Scalpel sources](https://deb.debian.org/debian/pool/main/s/scalpel/)

The Windows mobile parser pack preserves every regular file from the upstream ALEAPP and iLEAPP v2026.5.0 Windows x64 portable ZIPs, including their bundled dependency notices. Each tool folder also includes the upstream MIT license and archive source and SHA-256 in `release.json`. [ALEAPP release and source](https://github.com/abrignoni/ALEAPP/releases/tag/v2026.5.0) · [iLEAPP release and source](https://github.com/abrignoni/iLEAPP/releases/tag/v2026.5.0)

Direct USB File Transfer in the macOS 0.3.17 package uses separately linked libmtp 1.1.23 and libusb 1.0.30. OmniRecovery patches libmtp to preserve the phone’s selected USB configuration, close failed sessions and avoid resetting other interfaces on a composite device. The app’s `Contents/Resources/mtp` directory includes both corresponding source archives, upstream licenses, this patch and the universal build script. [libmtp](https://libmtp.sourceforge.net/) and [libusb](https://libusb.info/).

### Apple File Conduit USB helper

`omnirecovery-afc` uses electricbubble/gidevice v0.6.2 to connect to the ordinary Apple media service through the host USB multiplexer. The executable incorporates Go's runtime and the pinned struc, go.uuid and plist dependencies. Its release directory includes the complete licenses in `AFC-NOTICES.txt`. The files `mobile/afc/go.mod` and `mobile/afc/go.sum` track the versions and source checksums. [gidevice upstream](https://github.com/electricbubble/gidevice)
