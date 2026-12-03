// Exercise the macOS desktop USB retry with a private fake ADB executable and loopback server.
#![cfg(target_os = "macos")]

use std::fs;
use std::io;
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use omnirecovery::{Transport, android_shared_volumes, android_usb, detect_devices};

#[test]
fn private_usb_routes_only_the_physical_serial_and_releases_its_server() -> io::Result<()> {
    if std::env::var_os("OMNI_TEST_USB_STUB").is_some() {
        struct Cleanup;
        impl Drop for Cleanup {
            fn drop(&mut self) {
                android_usb::stop_private_usb();
            }
        }
        let _cleanup = Cleanup;
        assert!(detect_devices(Transport::Android)?.is_empty());
        let phone =
            android_usb::retry_physical_usb("QA-USB")?.expect("temporary server found phone");
        assert_eq!(phone.id, "QA-USB");
        assert_eq!(phone.state, "device");
        assert_eq!(detect_devices(Transport::Android)?.len(), 1);
        assert_eq!(
            android_shared_volumes(Transport::Android, "QA-USB")?,
            vec!["internal", "0000-ABCD"]
        );
        assert!(android_shared_volumes(Transport::Android, "OTHER").is_err());
        let routes = android_usb::private_usb_routes();
        assert_eq!(routes.len(), 1);
        assert_ne!(routes[0].1, 5037);
        android_usb::stop_private_usb();
        assert!(TcpStream::connect(("127.0.0.1", routes[0].1)).is_err());
        assert!(detect_devices(Transport::Android)?.is_empty());
        return Ok(());
    }
    let temp = tempfile::tempdir()?;
    let adb = temp.path().join("adb");
    fs::write(
        &adb,
        r#"#!/usr/bin/python3
import os, socket, sys
from pathlib import Path
args = sys.argv[1:]
record = Path(os.environ['OMNI_TEST_USB_STUB'])
if args[0] == '-L':
    assert args[1].startswith('tcp:127.0.0.1:') and args[2:] == ['--one-device','QA-USB','server','nodaemon']
    assert os.environ['ADB_LIBUSB'] == '1'
    with socket.socket() as listener:
        listener.bind(('127.0.0.1', int(args[1].split(':')[-1])))
        listener.listen()
        record.write_text(str(listener.getsockname()[1]))
        while True:
            conn, _ = listener.accept()
            with conn:
                assert conn.makefile('rb').read(18) == b'000ehost:devices-l'
                data = b'QA-USB device usb:1-2 model:Fixture\nOTHER device usb:1-3 model:Excluded\n'
                conn.sendall(b'OKAY'+format(len(data),'04x').encode()+data)
elif args == ['-H','127.0.0.1','-P','5037','devices','-l']:
    print('List of devices attached')
elif len(args) == 8 and args[:4] == ['-H','127.0.0.1','-P',record.read_text()] and args[4:7] == ['-s','QA-USB','exec-out']:
    print('0000-ABCD')
else:
    sys.exit(1)
"#,
    )?;
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o700))?;
    let test = Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "private_usb_routes_only_the_physical_serial_and_releases_its_server",
            "--nocapture",
        ])
        .env("PATH", temp.path())
        .env("OMNI_TEST_USB_STUB", temp.path().join("port"))
        .env_remove("OMNIRECOVERY_ADB_PORT")
        .env_remove("OMNIRECOVERY_PARENT_USB_ROUTES")
        .output()?;
    assert!(
        test.status.success(),
        "{}",
        String::from_utf8_lossy(&test.stderr)
    );
    Ok(())
}
