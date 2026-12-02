# OmniRecovery on Windows

1. Extract the OmniRecovery Windows portable ZIP to a writable folder. Open `OmniRecovery.exe` from the extracted folder.
2. Keep the included `scrcpy` folder next to `OmniRecovery.exe`. It contains ADB and its USB libraries. An explicitly supplied `platform-tools` folder takes precedence.
3. Connect the unlocked Android phone with a USB data cable. For normal file browsing, select **File transfer** on the phone, open **My devices → USB file browser**, select the Samsung or other device and open its storage. For ADB diagnostics, capture or mirroring, turn on **USB debugging** in **Developer options**, approve this computer's fingerprint on the phone, then choose **My devices → Refresh devices**.

```text
OmniRecovery.exe
OmniRecovery-cli.exe
scrcpy/
  scrcpy.exe
  adb.exe
  AdbWinApi.dll
  AdbWinUsbApi.dll
```

If the phone appears in Windows but OmniRecovery asks for a USB driver, check **Device Manager** for the phone’s **ADB Interface**. Install the manufacturer’s driver if Windows requires one. File Explorer access can work over MTP while ADB access is unavailable. For Samsung, use the [Samsung USB driver](https://developer.samsung.com/galaxy/others/android-usb-driver-for-windows). For other brands, see [Android’s OEM USB driver directory](https://developer.android.com/studio/run/oem-usb).

To check what ADB sees, open PowerShell in the extracted OmniRecovery folder and run `& .\scrcpy\adb.exe devices -l`. **unauthorized** means the phone is waiting for approval. **offline** means ADB has detected the transport and the phone is unresponsive. An empty list means ADB has no connected device.

Open **Screen mirror → Detect devices** after ADB recognizes the phone.

The portable ZIP also includes Sleuth Kit in `sleuthkit/bin` and TestDisk and PhotoRec in `testdisk`. Leave those folders beside the executable. Open **Forensic analysis → Installed helpers** to check discovery.


## Local LLVM cross-built preview

The local cross-build is a separate portable ZIP, marked `windows-portable-cross-x64`. Extract the complete folder. Keep `WebView2Loader.dll` and `libunwind.dll` beside `OmniRecovery.exe` and `OmniRecovery-cli.exe`. Copying only an executable from this variant can prevent startup. The ZIP includes the matching runtime notices and a manifest of packaged hashes and imported libraries.

Microsoft Edge WebView2 Runtime remains a separate Windows prerequisite; the loader DLL is not the browser runtime. Use the [official WebView2 download page](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) when the runtime is absent. The native MSVC CI recipe has its own linkage/package behavior.

Version 0.3.17 was cross-built on macOS and tested with an actual Galaxy A20s on Windows 11. The Windows workstation already had WebView2. See the [workflow verification](workflow-verification-0.3.17.md) for the tested operations and outstanding host coverage. The Windows kit includes the AFC media helper. Trusted iPhone browsing still requires Apple mobile device services on the PC. The Windows mobile parser pack includes complete standalone ALEAPP and iLEAPP applications. Extract its `mobile-parsers` folder beside `OmniRecovery.exe` and select **Forensic analysis → Mobile artifacts → Open ALEAPP** or **Open iLEAPP**. Choose the source and output folder inside the parser window.

Developers can reproduce the ZIP after the Windows GNU/LLVM target is built:

```sh
python3 desktop/package-windows-cross.py --toolchain /path/to/verified/llvm-mingw
```

The packager checks x64 architecture, imported DLL coverage, the pinned WebView2 SDK package hash, the matching loader bytes, ZIP integrity and file read-back. It does not certify the toolchain or replace Windows runtime/device testing.

## Checking a Windows workstation

Extract the offline kit and open **Start OmniRecovery.cmd**. In PowerShell, run the packaged check with the unlocked Samsung in File transfer mode. Close any open OmniRecovery window before the launch check.

```powershell
.\Test-OmniRecovery.ps1 -RequireSamsung
```

The check records the runtime state, CLI version, desktop launch, Windows portable-device count, Samsung discovery and storage availability. The JSON report uses counts and omits device identifiers and filenames. On a clean host you can run the script first with `-InstallMissingRuntime` to exercise the signed bundled runtime installer and record whether installation was necessary. To verify a known file, also supply `-TestFile "Internal storage/Download/sample.txt" -ExpectedSHA256 <digest>` using the exact names displayed on that phone. The test writes its temporary copy on the PC.

Connect the Samsung to the Windows host for a driver test. A remote desktop connection by itself supplies no evidence that Windows can see the phone.


### Testing deleted-file recovery on the Galaxy A20s

With Python 3 and the Windows `py` launcher installed, open **Test recovery on CODE.cmd** from the extracted kit. Disk-image tests run first and can finish with the phone disconnected. For the phone test, connect and unlock one SM-A207F and approve USB debugging. The test creates its own PNG, moves it to Android MediaStore trash, exports it with OmniRecovery, and compares the recovered bytes with the original. A second disposable PNG checks how a direct file deletion appears in the same scan. The runner prints the locations of both JSON reports.

To run just the disk-image, repair and comparison checks in PowerShell, use the packaged CLI and helper engines.

```powershell
py -3 .\recovery-acceptance.py .\OmniRecovery-cli.exe --engines --report "$env:TEMP\OmniRecovery-image-check.json"
```
