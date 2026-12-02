//! Narrow bindings to the public libmtp 1.x ABI (libmtp.h). The library is optional.
use super::*;
use libc::{c_char, c_int, c_void};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    ffi::{CStr, CString},
    os::fd::AsRawFd,
    ptr,
    sync::{Mutex, Once},
};

#[repr(C)]
struct DeviceEntry {
    vendor: *const c_char,
    vid: u16,
    product: *const c_char,
    pid: u16,
    flags: u32,
}
#[repr(C)]
struct RawDevice {
    info: DeviceEntry,
    bus: u32,
    number: u8,
}
#[repr(C)]
struct OpenDevice {
    bits: u8,
    params: *mut c_void,
    usb: *mut c_void,
    storage: *mut Storage,
}
#[repr(C)]
struct Storage {
    id: u32,
    kind: u16,
    fs: u16,
    access: u16,
    capacity: u64,
    free: u64,
    objects: u64,
    description: *const c_char,
    volume: *const c_char,
    next: *mut Storage,
    prev: *mut Storage,
}
#[repr(C)]
struct Object {
    id: u32,
    parent: u32,
    storage: u32,
    name: *const c_char,
    size: u64,
    mtime: libc::time_t,
    kind: c_int,
    next: *mut Object,
}
type Device = *mut OpenDevice;
type Callback = Option<unsafe extern "C" fn(u64, u64, *const c_void) -> c_int>;
type Detect = unsafe extern "C" fn(*mut *mut RawDevice, *mut c_int) -> c_int;
type Usb = *mut c_void;
type UsbList = *mut Usb;
// Resolve libusb from the same libmtp handle, so the bus/address namespace matches.
struct Topology {
    init: unsafe extern "C" fn(*mut Usb) -> c_int,
    exit: unsafe extern "C" fn(Usb),
    devices: unsafe extern "C" fn(Usb, *mut UsbList) -> isize,
    free: unsafe extern "C" fn(UsbList, c_int),
    bus: unsafe extern "C" fn(Usb) -> u8,
    address: unsafe extern "C" fn(Usb) -> u8,
    ports: unsafe extern "C" fn(Usb, *mut u8, c_int) -> c_int,
}
impl Topology {
    fn load(handle: Usb) -> Option<Self> {
        macro_rules! usb {
            ($name:literal,$typ:ty) => {{
                let sym =
                    unsafe { libc::dlsym(handle, concat!("libusb_", $name, "\0").as_ptr().cast()) };
                if sym.is_null() {
                    return None;
                }
                unsafe { std::mem::transmute::<Usb, $typ>(sym) }
            }};
        }
        Some(Self {
            init: usb!("init", unsafe extern "C" fn(*mut Usb) -> c_int),
            exit: usb!("exit", unsafe extern "C" fn(Usb)),
            devices: usb!(
                "get_device_list",
                unsafe extern "C" fn(Usb, *mut UsbList) -> isize
            ),
            free: usb!("free_device_list", unsafe extern "C" fn(UsbList, c_int)),
            bus: usb!("get_bus_number", unsafe extern "C" fn(Usb) -> u8),
            address: usb!("get_device_address", unsafe extern "C" fn(Usb) -> u8),
            ports: usb!(
                "get_port_numbers",
                unsafe extern "C" fn(Usb, *mut u8, c_int) -> c_int
            ),
        })
    }
    fn addresses(&self) -> HashMap<(u32, u8), String> {
        let mut result = HashMap::new();
        let mut ctx = ptr::null_mut();
        if unsafe { (self.init)(&mut ctx) } != 0 {
            return result;
        }
        let mut devices = ptr::null_mut();
        let count = unsafe { (self.devices)(ctx, &mut devices) };
        if !devices.is_null() && count >= 0 {
            for dev in unsafe { std::slice::from_raw_parts(devices, count as usize) } {
                let mut ports = [0; 8];
                let length =
                    unsafe { (self.ports)(*dev, ports.as_mut_ptr(), ports.len() as c_int) };
                if (1..=8).contains(&length) {
                    let bus = unsafe { (self.bus)(*dev) } as u32;
                    let address = unsafe { (self.address)(*dev) };
                    result.insert((bus, address), hex::encode(&ports[..length as usize]));
                }
            }
            unsafe {
                (self.free)(devices, 1);
            }
        }
        unsafe {
            (self.exit)(ctx);
        }
        result
    }
}
struct Api {
    topology: Option<Topology>,
    detect: Detect,
    open: unsafe extern "C" fn(*mut RawDevice) -> Device,
    close: unsafe extern "C" fn(Device),
    storage: unsafe extern "C" fn(Device, c_int) -> c_int,
    serial: unsafe extern "C" fn(Device) -> *mut c_char,
    listing: unsafe extern "C" fn(Device, u32, u32) -> *mut Object,
    metadata: unsafe extern "C" fn(Device, u32) -> *mut Object,
    destroy: unsafe extern "C" fn(*mut Object),
    clear: unsafe extern "C" fn(Device),
    errors: unsafe extern "C" fn(Device) -> *mut c_void,
    download: unsafe extern "C" fn(Device, u32, c_int, Callback, *const c_void) -> c_int,
}
static API: std::sync::OnceLock<Api> = std::sync::OnceLock::new();
static SESSION: Mutex<()> = Mutex::new(());
fn api() -> io::Result<&'static Api> {
    if let Some(api) = API.get() {
        return Ok(api);
    }
    #[cfg(target_os = "macos")]
    let mut paths = vec![
        "/opt/homebrew/lib/libmtp.9.dylib".into(),
        "/usr/local/lib/libmtp.9.dylib".into(),
        "/opt/local/lib/libmtp.9.dylib".into(),
    ];
    #[cfg(target_os = "macos")]
    if let Some(contents) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent()?.parent().map(Path::to_owned))
        && contents.file_name().is_some_and(|name| name == "Contents")
    {
        paths.insert(
            0,
            contents
                .join("Resources/mtp/libmtp.9.dylib")
                .to_string_lossy()
                .into_owned(),
        );
    }
    #[cfg(not(target_os = "macos"))]
    let paths = vec!["libmtp.so.9".to_owned()];
    for path in paths {
        let Ok(path) = CString::new(path) else {
            continue;
        };
        // Keep one successful dlopen for the life of the process: Api contains its function pointers.
        unsafe {
            let handle = libc::dlopen(path.as_ptr(), libc::RTLD_LOCAL | libc::RTLD_NOW);
            if handle.is_null() {
                continue;
            }
            macro_rules! load {
                ($n:literal,$t:ty) => {{
                    let symbol = libc::dlsym(handle, concat!("LIBMTP_", $n, "\0").as_ptr().cast());
                    if symbol.is_null() {
                        libc::dlclose(handle);
                        return Err(invalid("incompatible libmtp installation"));
                    }
                    std::mem::transmute::<*mut c_void, $t>(symbol)
                }};
            }
            let init = load!("Init", unsafe extern "C" fn());
            let api = Api {
                topology: Topology::load(handle),
                detect: load!("Detect_Raw_Devices", Detect),
                open: load!(
                    "Open_Raw_Device_Uncached",
                    unsafe extern "C" fn(*mut RawDevice) -> Device
                ),
                close: load!("Release_Device", unsafe extern "C" fn(Device)),
                storage: load!("Get_Storage", unsafe extern "C" fn(Device, c_int) -> c_int),
                serial: load!(
                    "Get_Serialnumber",
                    unsafe extern "C" fn(Device) -> *mut c_char
                ),
                listing: load!(
                    "Get_Files_And_Folders",
                    unsafe extern "C" fn(Device, u32, u32) -> *mut Object
                ),
                metadata: load!(
                    "Get_Filemetadata",
                    unsafe extern "C" fn(Device, u32) -> *mut Object
                ),
                destroy: load!("destroy_file_t", unsafe extern "C" fn(*mut Object)),
                clear: load!("Clear_Errorstack", unsafe extern "C" fn(Device)),
                errors: load!(
                    "Get_Errorstack",
                    unsafe extern "C" fn(Device) -> *mut c_void
                ),
                download: load!(
                    "Get_File_To_File_Descriptor",
                    unsafe extern "C" fn(Device, u32, c_int, Callback, *const c_void) -> c_int
                ),
            };
            static INIT: Once = Once::new();
            INIT.call_once(|| init());
            return Ok(API.get_or_init(|| api));
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "Install libmtp for USB File Transfer browsing.",
    ))
}
fn name(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }
}
struct Raw(*mut RawDevice);
impl Drop for Raw {
    fn drop(&mut self) {
        unsafe { libc::free(self.0.cast()) }
    }
}
struct Phone<'a>(&'a Api, Device);
impl Drop for Phone<'_> {
    fn drop(&mut self) {
        unsafe { (self.0.close)(self.1) }
    }
}
fn on_bus<T>(f: impl FnOnce(&Api, &mut [RawDevice]) -> io::Result<T>) -> io::Result<T> {
    let _guard = SESSION
        .lock()
        .map_err(|_| invalid("USB file-transfer service interrupted"))?;
    let api = api()?;
    let mut raw = Raw(ptr::null_mut());
    let mut count = 0;
    let status = unsafe { (api.detect)(&mut raw.0, &mut count) };
    if status == 5 || status == 0 && count == 0 {
        return f(api, &mut []);
    }
    if status != 0 || raw.0.is_null() || !(1..=65535).contains(&count) {
        return Err(invalid(
            "USB file-transfer enumeration failed. Check the cable and USB permissions.",
        ));
    }
    f(api, unsafe {
        std::slice::from_raw_parts_mut(raw.0, count as usize)
    })
}
fn device_id(r: &RawDevice, ports: &HashMap<(u32, u8), String>) -> String {
    if let Some(port) = ports.get(&(r.bus, r.number)) {
        return format!(
            "mtp-port-{:x}-{port}-{:04x}-{:04x}",
            r.bus, r.info.vid, r.info.pid
        );
    }
    format!(
        "mtp-{:08x}-{:02x}-{:04x}-{:04x}",
        r.bus, r.number, r.info.vid, r.info.pid
    )
}
pub fn devices() -> io::Result<Vec<PortableDevice>> {
    on_bus(|api, devices| {
        let ports = api
            .topology
            .as_ref()
            .map(Topology::addresses)
            .unwrap_or_default();
        Ok(devices
            .iter()
            .map(|r| {
                let name = format!("{} {}", name(r.info.vendor), name(r.info.product))
                    .trim()
                    .to_owned();
                PortableDevice {
                    id: device_id(r, &ports),
                    name: if name.is_empty() {
                        "USB file-transfer phone".into()
                    } else {
                        name
                    },
                }
            })
            .collect())
    })
}

fn with_device<T>(id: &str, f: impl FnOnce(&Api, Device, &str) -> io::Result<T>) -> io::Result<T> {
    on_bus(|api, devices| {
        let ports = api
            .topology
            .as_ref()
            .map(Topology::addresses)
            .unwrap_or_default();
        let raw = devices
            .iter_mut()
            .find(|r| device_id(r, &ports) == id)
            .ok_or_else(|| invalid("selected file-transfer phone disconnected"))?;
        // Upstream's Android quirks reset the whole USB device on close. Keep other
        // composite interfaces (including ADB) connected and leave host drivers attached.
        const FORCE_RESET_ON_CLOSE: u32 = 0x1000_0000;
        const UNLOAD_DRIVER: u32 = 0x0000_0002;
        raw.info.flags &= !(FORCE_RESET_ON_CLOSE | UNLOAD_DRIVER);
        let dev = unsafe { (api.open)(raw) };
        if dev.is_null() {
            return Err(invalid(
                "Unlock the phone, enable File Transfer and close any other app using this MTP device.",
            ));
        }
        let _owner = Phone(api, dev);
        let serial = unsafe { (api.serial)(dev) };
        let identity = hex::encode(Sha256::digest(format!("{id}/{}", name(serial)).as_bytes()));
        unsafe {
            libc::free(serial.cast());
            (api.clear)(dev);
        }
        f(api, dev, &identity)
    })
}
fn parse(id: &str, identity: &str) -> io::Result<(u32, u32)> {
    let fields = id
        .strip_prefix(identity)
        .and_then(|s| s.strip_prefix('/'))
        .and_then(|s| s.split_once('/'))
        .ok_or_else(|| invalid("invalid MTP object or changed phone"))?;
    let number = |v: &str| u32::from_str_radix(v, 16).map_err(|_| invalid("invalid MTP object"));
    Ok((number(fields.0)?, number(fields.1)?))
}
fn verify_object(
    api: &Api,
    dev: Device,
    storage: u32,
    object: u32,
    is_dir: bool,
) -> io::Result<u64> {
    let raw = unsafe { (api.metadata)(dev, object) };
    if raw.is_null() {
        return Err(invalid("file-transfer item is no longer available"));
    }
    let obj = unsafe { &*raw };
    let size = obj.size;
    let valid = obj.id == object && obj.storage == storage && (obj.kind == 0) == is_dir;
    unsafe { (api.destroy)(raw) }
    if valid {
        Ok(size)
    } else {
        Err(invalid("file-transfer object or storage changed"))
    }
}
pub fn list(id: &str, folder: &str) -> io::Result<Vec<PortableEntry>> {
    with_device(id, |api, dev, identity| {
        let mut rows = Vec::new();
        if unsafe { (*dev).storage.is_null() } && unsafe { (api.storage)(dev, 0) } < 0 {
            return Err(invalid(
                "storage unavailable. Unlock the phone and allow File Transfer.",
            ));
        }
        let mut p = unsafe { (*dev).storage };
        if p.is_null() {
            return Err(invalid(
                "The phone exposes no MTP storage. Unlock it and choose File Transfer.",
            ));
        }
        let mut storages = Vec::new();
        while !p.is_null() {
            let s = unsafe { &*p };
            storages.push(s.id);
            if folder.is_empty() {
                let label = name(s.description);
                rows.push(PortableEntry {
                    id: format!("{identity}/{:x}/ffffffff", s.id),
                    name: if label.is_empty() {
                        format!("Storage {:x}", s.id)
                    } else {
                        label
                    },
                    size: None,
                    is_dir: true,
                });
            }
            p = s.next;
        }
        if folder.is_empty() {
            return Ok(rows);
        }
        let (storage, object) = parse(folder, identity)?;
        if !storages.contains(&storage) {
            return Err(invalid("file-transfer storage disconnected"));
        }
        if object != u32::MAX {
            verify_object(api, dev, storage, object, true)?;
        }
        unsafe { (api.clear)(dev) };
        let mut raw = unsafe { (api.listing)(dev, storage, object) };
        if raw.is_null() && !unsafe { (api.errors)(dev) }.is_null() {
            return Err(invalid("phone could not list this MTP folder"));
        }
        while !raw.is_null() {
            let obj = unsafe { &mut *raw };
            let next = obj.next;
            obj.next = ptr::null_mut();
            if obj.storage == storage {
                rows.push(PortableEntry {
                    id: format!("{identity}/{storage:x}/{:x}", obj.id),
                    name: name(obj.name),
                    is_dir: obj.kind == 0,
                    size: (obj.kind != 0).then_some(obj.size),
                });
            }
            unsafe { (api.destroy)(raw) };
            raw = next;
        }
        Ok(rows)
    })
}
pub fn read(id: &str, file: &str, out: &mut File) -> io::Result<u64> {
    with_device(id, |api, dev, identity| {
        let (storage, object) = parse(file, identity)?;
        let size = verify_object(api, dev, storage, object, false)?;
        if unsafe { (api.download)(dev, object, out.as_raw_fd(), None, ptr::null()) } != 0 {
            return Err(invalid("MTP download interrupted"));
        }
        Ok(size)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_port_survives_address_changes_and_distinguishes_same_model_phones() {
        let mut raw = RawDevice {
            info: DeviceEntry {
                vendor: ptr::null(),
                vid: 1,
                product: ptr::null(),
                pid: 2,
                flags: 0,
            },
            bus: 3,
            number: 4,
        };
        let ports = HashMap::from([
            ((3, 4), "0201".to_owned()),
            ((3, 9), "0201".to_owned()),
            ((3, 8), "0203".to_owned()),
        ]);
        let original = device_id(&raw, &ports);
        raw.number = 9;
        assert_eq!(original, device_id(&raw, &ports));
        raw.number = 8;
        assert_ne!(original, device_id(&raw, &ports));
    }

    #[test]
    fn object_ids_bind_to_device_and_storage() {
        assert_eq!(
            parse("phone123/4/ffffffff", "phone123").unwrap(),
            (4, u32::MAX)
        );
        for invalid in [
            "phone1234/4/a",
            "other/4/a",
            "phone123/4/../a",
            "phone123/4/100000000",
        ] {
            assert!(parse(invalid, "phone123").is_err());
        }
    }
}
