//! An isolated macOS USB session for a phone with an ADB interface that the shared
//! server missed. All reads name the OS-observed serial and never restart port 5037.
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::process::{Child, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::acquisition::{adapter_command, parse_devices, usb_serial};
use crate::source::invalid;
use crate::{DetectedDevice, Transport};

struct Session {
    child: Child,
    port: u16,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static SESSIONS: Mutex<BTreeMap<String, Session>> = Mutex::new(BTreeMap::new());
static LAST_TRY: Mutex<BTreeMap<String, Instant>> = Mutex::new(BTreeMap::new());
const LOOPBACK: Ipv4Addr = Ipv4Addr::LOCALHOST;

// Inspect the local server without using an adb client that would auto-start a
// daemon on a stale port (for example after the parent toolbox exited).
fn inventory_at(port: u16, serial: &str) -> io::Result<Option<DetectedDevice>> {
    let timeout = Duration::from_millis(250);
    let mut socket =
        TcpStream::connect_timeout(&SocketAddrV4::new(LOOPBACK, port).into(), timeout)?;
    socket.set_read_timeout(Some(timeout))?;
    socket.set_write_timeout(Some(timeout))?;
    socket.write_all(b"000ehost:devices-l")?;
    let mut status = [0; 4];
    socket.read_exact(&mut status)?;
    if status != *b"OKAY" {
        return Err(invalid("ADB declined the USB inventory request"));
    }
    let mut length = [0; 4];
    socket.read_exact(&mut length)?;
    let length = std::str::from_utf8(&length)
        .ok()
        .and_then(|s| usize::from_str_radix(s, 16).ok())
        .ok_or_else(|| invalid("Invalid ADB inventory frame length"))?;
    let mut bytes = vec![0; length];
    socket.read_exact(&mut bytes)?;
    Ok(
        parse_devices(Transport::Android, &String::from_utf8_lossy(&bytes))
            .into_iter()
            .find(|device| device.id == serial),
    )
}

fn inherited() -> Vec<(String, u16)> {
    let Some(raw) = std::env::var("OMNIRECOVERY_PARENT_USB_ROUTES")
        .ok()
        .filter(|s| s.len() <= 4096)
    else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<(String, u16)>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .take(8)
        .filter(|(serial, port)| usb_serial(serial) && *port > 0 && *port != 5037)
        .collect()
}

pub fn private_usb_routes() -> Vec<(String, u16)> {
    if std::env::var_os("OMNIRECOVERY_ADB_PORT").is_some() {
        return Vec::new();
    }
    let mut routes = inherited();
    if let Ok(mut sessions) = SESSIONS.lock() {
        for (id, session) in sessions.iter_mut() {
            if matches!(session.child.try_wait(), Ok(None)) {
                routes.retain(|(serial, _)| serial != id);
                routes.push((id.clone(), session.port));
            }
        }
    }
    routes
}

pub(crate) fn private_usb_port(serial: &str) -> Option<u16> {
    private_usb_routes().into_iter().find_map(|(id, port)| {
        (serial == id && inventory_at(port, &id).ok().flatten().is_some()).then_some(port)
    })
}

pub(crate) fn devices() -> Vec<DetectedDevice> {
    if std::env::var_os("OMNIRECOVERY_ADB_PORT").is_some() {
        return Vec::new();
    }
    let mut results = Vec::new();
    if let Ok(mut sessions) = SESSIONS.lock() {
        sessions.retain(|id, session| {
            if !matches!(session.child.try_wait(), Ok(None)) {
                return false;
            }
            if let Some(device) = inventory_at(session.port, id).ok().flatten() {
                results.push(device);
            }
            true
        });
    }
    for (id, port) in inherited() {
        if !results.iter().any(|device| device.id == id)
            && let Ok(Some(device)) = inventory_at(port, &id)
        {
            results.push(device);
        }
    }
    results
}

pub fn stop_private_usb() {
    if let Ok(mut sessions) = SESSIONS.lock() {
        sessions.clear();
    }
}

/// Called only for a physically enumerated USB interface with the Android debugging
/// class/subclass/protocol. A process-level port override disables automatic recovery.
pub fn retry_physical_usb(serial: &str) -> io::Result<Option<DetectedDevice>> {
    if !usb_serial(serial)
        || serial.starts_with("emulator-")
        || std::env::var_os("OMNIRECOVERY_ADB_PORT").is_some()
    {
        return Ok(None);
    }
    if let Some(port) = private_usb_port(serial) {
        return inventory_at(port, serial);
    }
    // Inventory can run from several views at the same time. Limit repeated connection
    // attempts while an interface is claimed by another process or the phone is offline.
    let mut last = LAST_TRY
        .lock()
        .map_err(|_| io::Error::other("USB retry is unavailable"))?;
    last.retain(|_, time| time.elapsed() < Duration::from_secs(10));
    if last.contains_key(serial) {
        return Ok(None);
    }
    last.insert(serial.to_owned(), Instant::now());
    drop(last);
    let mut sessions = SESSIONS
        .lock()
        .map_err(|_| io::Error::other("USB session is unavailable"))?;
    if let Some(session) = sessions.get_mut(serial) {
        // An existing child keeps polling this serial across cable drops.
        return inventory_at(session.port, serial);
    }
    if sessions.len() >= 8 {
        // Reclaim sessions for disconnected phones before admitting another one.
        sessions.retain(|id, session| inventory_at(session.port, id).ok().flatten().is_some());
    }
    if sessions.len() >= 8 {
        return Ok(None);
    }
    drop(sessions);
    let port = TcpListener::bind((LOOPBACK, 0))?.local_addr()?.port();
    let listener = format!("tcp:127.0.0.1:{port}");
    let child = adapter_command("adb")?
        .env("ADB_LIBUSB", "1")
        .env("ADB_MDNS", "0")
        .env("ADB_MDNS_AUTO_CONNECT", "0")
        .env("ADB_LOCAL_TRANSPORT_MAX_PORT", "0")
        .args([
            "-L",
            &listener,
            "--one-device",
            serial,
            "server",
            "nodaemon",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let mut session = Session { child, port };
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(3) && session.child.try_wait()?.is_none() {
        if let Ok(Some(device)) = inventory_at(port, serial) {
            SESSIONS
                .lock()
                .map_err(|_| io::Error::other("USB session is unavailable"))?
                .insert(serial.to_owned(), session);
            return Ok(Some(device));
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passive_inventory_requires_the_selected_serial_and_a_usb_transport() -> io::Result<()> {
        let listener = TcpListener::bind((LOOPBACK, 0))?;
        let port = listener.local_addr()?.port();
        let server = std::thread::spawn(move || -> io::Result<()> {
            for _ in 0..3 {
                let (mut socket, _) = listener.accept()?;
                let mut request = [0; 18];
                socket.read_exact(&mut request)?;
                assert_eq!(&request, b"000ehost:devices-l");
                let payload = "PHONE device usb:1-2 model:R7\nOTHER device model:NetworkOnly\n";
                write!(socket, "OKAY{:04x}{payload}", payload.len())?;
            }
            Ok(())
        });
        assert_eq!(
            inventory_at(port, "PHONE")?.unwrap().model.as_deref(),
            Some("R7")
        );
        assert!(inventory_at(port, "OTHER")?.is_none());
        assert!(inventory_at(port, "MISSING")?.is_none());
        server.join().unwrap()
    }
}
