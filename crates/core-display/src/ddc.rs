//! Apple Silicon DDC/CI external monitor brightness via `IOAVService` (IOKit private I2C).
//! All private symbols are loaded dynamically via `dlopen`/`dlsym` and I2C writes are coalesced
//! on a single background worker thread so sliders remain 60fps.

use std::collections::{HashMap, HashSet};
use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};

const DDC_CHIP_ADDR: u32 = 0x37; // 7-bit I2C address for 0x6E
const DDC_DATA_ADDR: u32 = 0x51;
const VCP_LUMINANCE: u8 = 0x10;

type IoAvServiceCreateWithServiceFn = unsafe extern "C" fn(*const c_void, u32) -> *mut c_void;
type IoAvServiceWriteI2CFn =
    unsafe extern "C" fn(*mut c_void, u32, u32, *const u8, u32) -> i32;
type IoAvServiceReadI2CFn =
    unsafe extern "C" fn(*mut c_void, u32, u32, *mut u8, u32) -> i32;

struct AvSymbols {
    create_with_service: Option<IoAvServiceCreateWithServiceFn>,
    write_i2c: Option<IoAvServiceWriteI2CFn>,
    read_i2c: Option<IoAvServiceReadI2CFn>,
}

static AV_SYMBOLS: OnceLock<AvSymbols> = OnceLock::new();

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingServices(
        main_port: u32,
        matching: *mut c_void,
        existing: *mut u32,
    ) -> i32;
    fn IOIteratorNext(iterator: u32) -> u32;
    fn IOObjectRelease(object: u32) -> i32;
    fn IORegistryEntryCreateCFProperties(
        entry: u32,
        properties: *mut *mut c_void,
        allocator: *const c_void,
        options: u32,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFDictionaryGetValue(the_dict: *const c_void, key: *const c_void) -> *const c_void;
    fn CFStringCreateWithCString(
        alloc: *const c_void,
        c_str: *const c_char,
        encoding: u32,
    ) -> *const c_void;
    fn CFStringGetCString(
        the_string: *const c_void,
        buffer: *mut c_char,
        buffer_size: isize,
        encoding: u32,
    ) -> bool;
    fn CFDataGetLength(the_data: *const c_void) -> isize;
    fn CFDataGetBytes(the_data: *const c_void, range_loc: isize, range_len: isize, buffer: *mut u8);
    fn CFNumberGetValue(number: *const c_void, the_type: isize, value_ptr: *mut c_void) -> bool;
    fn CFGetTypeID(cf: *const c_void) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFDataGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFRelease(cf: *const c_void);
}

fn av_symbols() -> &'static AvSymbols {
    AV_SYMBOLS.get_or_init(|| unsafe {
        let mut create_with_service = None;
        let mut write_i2c = None;
        let mut read_i2c = None;

        if let Ok(path) = CString::new("/System/Library/Frameworks/IOKit.framework/IOKit") {
            let handle = libc::dlopen(path.as_ptr(), libc::RTLD_LAZY);
            if !handle.is_null() {
                if let Ok(sym) = CString::new("IOAVServiceCreateWithService") {
                    let p = libc::dlsym(handle, sym.as_ptr());
                    if !p.is_null() {
                        create_with_service = Some(std::mem::transmute::<
                            *mut c_void,
                            IoAvServiceCreateWithServiceFn,
                        >(p));
                    }
                }
                if let Ok(sym) = CString::new("IOAVServiceWriteI2C") {
                    let p = libc::dlsym(handle, sym.as_ptr());
                    if !p.is_null() {
                        write_i2c = Some(std::mem::transmute::<*mut c_void, IoAvServiceWriteI2CFn>(
                            p,
                        ));
                    }
                }
                if let Ok(sym) = CString::new("IOAVServiceReadI2C") {
                    let p = libc::dlsym(handle, sym.as_ptr());
                    if !p.is_null() {
                        read_i2c = Some(std::mem::transmute::<*mut c_void, IoAvServiceReadI2CFn>(p));
                    }
                }
            }
        }

        AvSymbols {
            create_with_service,
            write_i2c,
            read_i2c,
        }
    })
}

/// Build a 6-byte DDC/CI Set VCP Feature payload (for `IOAVServiceWriteI2C(..., 0x37, 0x51, ...)`).
pub fn build_ddc_write_packet(vcp: u8, value: u16) -> [u8; 6] {
    let hi = (value >> 8) as u8;
    let lo = (value & 0xFF) as u8;
    let chk = 0x6E ^ (DDC_DATA_ADDR as u8) ^ 0x84 ^ 0x03 ^ vcp ^ hi ^ lo;
    [0x84, 0x03, vcp, hi, lo, chk]
}

/// Build a 4-byte DDC/CI Get VCP Feature payload (for `IOAVServiceWriteI2C(..., 0x37, 0x51, ...)`).
pub fn build_ddc_read_packet(vcp: u8) -> [u8; 4] {
    let chk = 0x6E ^ (DDC_DATA_ADDR as u8) ^ 0x82 ^ 0x01 ^ vcp;
    [0x82, 0x01, vcp, chk]
}

/// Parse an 11–12 byte DDC/CI VCP Feature Reply into `(current_value, max_value)`.
pub fn parse_ddc_vcp_reply(buf: &[u8]) -> Option<(u16, u16)> {
    if buf.len() < 11 {
        return None;
    }
    // Reply format: [0x6E, 0x88, 0x02 (GetVCP Reply), result(0=OK), vcp, type, max_hi, max_lo, cur_hi, cur_lo, chk]
    if buf[2] != 0x02 || buf[3] != 0x00 {
        return None;
    }
    let max_val = u16::from_be_bytes([buf[6], buf[7]]);
    let cur_val = u16::from_be_bytes([buf[8], buf[9]]);
    if max_val == 0 {
        return None;
    }
    Some((cur_val.min(max_val), max_val))
}

#[derive(Clone, Copy)]
struct DdcEntry {
    av_service: usize,
    max_val: u16,
    cached_brightness: f32,
}

#[derive(Default)]
struct DdcState {
    entries: HashMap<u32, DdcEntry>,
    unsupported: HashSet<u32>,
}

static DDC_STATE: OnceLock<Mutex<DdcState>> = OnceLock::new();
static DDC_WORKER_TX: OnceLock<Sender<(u32, f32)>> = OnceLock::new();
static DDC_PENDING_WRITES: OnceLock<Mutex<HashMap<u32, f32>>> = OnceLock::new();

fn ddc_state() -> &'static Mutex<DdcState> {
    DDC_STATE.get_or_init(|| Mutex::new(DdcState::default()))
}

fn ddc_pending_writes() -> &'static Mutex<HashMap<u32, f32>> {
    DDC_PENDING_WRITES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn ddc_worker_tx() -> &'static Sender<(u32, f32)> {
    DDC_WORKER_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(u32, f32)>();
        let _ = std::thread::Builder::new()
            .name("ddc-i2c-writer".to_string())
            .spawn(move || {
                while let Ok((first_id, first_br)) = rx.recv() {
                    {
                        let mut pending = ddc_pending_writes().lock().unwrap();
                        pending.insert(first_id, first_br);
                        while let Ok((id, br)) = rx.try_recv() {
                            pending.insert(id, br);
                        }
                    }

                    let batch: Vec<(u32, f32)> = {
                        let mut pending = ddc_pending_writes().lock().unwrap();
                        pending.drain().collect()
                    };

                    for (display_id, brightness) in batch {
                        let entry_opt = {
                            let guard = ddc_state().lock().unwrap();
                            guard.entries.get(&display_id).copied()
                        };
                        if let Some(entry) = entry_opt {
                            let raw_val =
                                ((brightness.clamp(0.0, 1.0)) * (entry.max_val as f32)).round()
                                    as u16;
                            let pkt = build_ddc_write_packet(VCP_LUMINANCE, raw_val);
                            let syms = av_symbols();
                            if let Some(write_fn) = syms.write_i2c {
                                unsafe {
                                    let _ = write_fn(
                                        entry.av_service as *mut c_void,
                                        DDC_CHIP_ADDR,
                                        DDC_DATA_ADDR,
                                        pkt.as_ptr(),
                                        pkt.len() as u32,
                                    );
                                }
                                std::thread::sleep(std::time::Duration::from_millis(12));
                            }
                        }
                    }
                }
            });
        tx
    })
}

struct DiscoveredAvService {
    av_service: *mut c_void,
    vendor_id: u32,
    product_id: u32,
    is_internal: bool,
}

unsafe fn dict_str_prop(dict: *const c_void, key_name: &str) -> Option<String> {
    let c_key = CString::new(key_name).ok()?;
    let cf_key = CFStringCreateWithCString(std::ptr::null(), c_key.as_ptr(), 0x0800_0100);
    if cf_key.is_null() {
        return None;
    }
    let val = CFDictionaryGetValue(dict, cf_key);
    CFRelease(cf_key);
    if val.is_null() || CFGetTypeID(val) != CFStringGetTypeID() {
        return None;
    }
    let mut buf = [0i8; 256];
    if CFStringGetCString(val, buf.as_mut_ptr(), buf.len() as isize, 0x0800_0100) {
        Some(CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
    } else {
        None
    }
}

unsafe fn dict_u32_prop(dict: *const c_void, key_name: &str) -> Option<u32> {
    let c_key = CString::new(key_name).ok()?;
    let cf_key = CFStringCreateWithCString(std::ptr::null(), c_key.as_ptr(), 0x0800_0100);
    if cf_key.is_null() {
        return None;
    }
    let val = CFDictionaryGetValue(dict, cf_key);
    CFRelease(cf_key);
    if val.is_null() || CFGetTypeID(val) != CFNumberGetTypeID() {
        return None;
    }
    let mut num = 0i64;
    if CFNumberGetValue(val, 4, &mut num as *mut _ as *mut c_void) {
        Some(num as u32)
    } else {
        None
    }
}

unsafe fn dict_edid_vendor_product(dict: *const c_void) -> (u32, u32) {
    let Ok(c_key) = CString::new("EDID") else {
        return (0, 0);
    };
    let cf_key = CFStringCreateWithCString(std::ptr::null(), c_key.as_ptr(), 0x0800_0100);
    if cf_key.is_null() {
        return (0, 0);
    }
    let val = CFDictionaryGetValue(dict, cf_key);
    CFRelease(cf_key);
    if val.is_null() || CFGetTypeID(val) != CFDataGetTypeID() {
        return (0, 0);
    }
    let len = CFDataGetLength(val);
    if len < 16 {
        return (0, 0);
    }
    let mut edid = [0u8; 16];
    CFDataGetBytes(val, 0, 16, edid.as_mut_ptr());
    let vendor = u16::from_be_bytes([edid[8], edid[9]]) as u32;
    let product = u16::from_le_bytes([edid[10], edid[11]]) as u32;
    (vendor, product)
}

fn discover_av_services() -> Vec<DiscoveredAvService> {
    let syms = av_symbols();
    let Some(create_fn) = syms.create_with_service else {
        return Vec::new();
    };
    if syms.write_i2c.is_none() || syms.read_i2c.is_none() {
        return Vec::new();
    }

    let mut out = Vec::new();
    unsafe {
        let matching = IOServiceMatching(c"DCPAVServiceProxy".as_ptr());
        if matching.is_null() {
            return out;
        }
        let mut iter: u32 = 0;
        if IOServiceGetMatchingServices(0, matching, &mut iter) != 0 || iter == 0 {
            return out;
        }

        loop {
            let service = IOIteratorNext(iter);
            if service == 0 {
                break;
            }
            let mut props: *mut c_void = std::ptr::null_mut();
            let mut is_internal = false;
            let mut vendor_id = 0u32;
            let mut product_id = 0u32;
            if IORegistryEntryCreateCFProperties(service, &mut props, std::ptr::null(), 0) == 0
                && !props.is_null()
            {
                if let Some(loc) = dict_str_prop(props, "Location") {
                    if loc.eq_ignore_ascii_case("Embedded") {
                        is_internal = true;
                    }
                }
                let (ev, ep) = dict_edid_vendor_product(props);
                vendor_id = ev;
                product_id = ep;
                if vendor_id == 0 {
                    vendor_id = dict_u32_prop(props, "DisplayVendorID").unwrap_or(0);
                }
                if product_id == 0 {
                    product_id = dict_u32_prop(props, "DisplayProductID").unwrap_or(0);
                }
                CFRelease(props);
            }

            if !is_internal {
                let av = create_fn(std::ptr::null(), service);
                if !av.is_null() {
                    out.push(DiscoveredAvService {
                        av_service: av,
                        vendor_id,
                        product_id,
                        is_internal,
                    });
                }
            }
            IOObjectRelease(service);
        }
        IOObjectRelease(iter);
    }
    out
}

fn probe_vcp_luminance(av_service: *mut c_void) -> Option<(f32, u16)> {
    let syms = av_symbols();
    let write_fn = syms.write_i2c?;
    let read_fn = syms.read_i2c?;
    let req = build_ddc_read_packet(VCP_LUMINANCE);
    let mut reply = [0u8; 12];

    for _attempt in 0..2 {
        unsafe {
            let w_ret = write_fn(
                av_service,
                DDC_CHIP_ADDR,
                DDC_DATA_ADDR,
                req.as_ptr(),
                req.len() as u32,
            );
            if w_ret != 0 {
                std::thread::sleep(std::time::Duration::from_millis(20));
                continue;
            }
            std::thread::sleep(std::time::Duration::from_millis(45));
            let r_ret = read_fn(
                av_service,
                DDC_CHIP_ADDR,
                DDC_DATA_ADDR,
                reply.as_mut_ptr(),
                reply.len() as u32,
            );
            if r_ret == 0 {
                if let Some((cur, max_val)) = parse_ddc_vcp_reply(&reply) {
                    return Some(((cur as f32 / max_val as f32).clamp(0.0, 1.0), max_val));
                }
            }
        }
    }
    None
}

/// Clear cached DDC/CI probes (call on explicit user Display Refresh or topology change).
pub fn invalidate_ddc_cache() {
    let mut guard = ddc_state().lock().unwrap();
    for entry in guard.entries.values() {
        if entry.av_service != 0 {
            unsafe { CFRelease(entry.av_service as *const c_void) };
        }
    }
    guard.entries.clear();
    guard.unsupported.clear();
}

/// Read brightness (0.0..=1.0) for an external monitor via Apple Silicon DDC/CI (`IOAVService`).
/// Probes once per `display_id` and caches the result so 2-second UI refreshes stay 0ms.
pub fn get_ddc_brightness(
    display_id: u32,
    vendor_id: u32,
    model_id: u32,
    external_order_idx: usize,
) -> Option<f32> {
    {
        let guard = ddc_state().lock().unwrap();
        if let Some(entry) = guard.entries.get(&display_id) {
            return Some(entry.cached_brightness);
        }
        if guard.unsupported.contains(&display_id) {
            return None;
        }
    }

    let services = discover_av_services();
    let ext_services: Vec<DiscoveredAvService> =
        services.into_iter().filter(|s| !s.is_internal).collect();
    if ext_services.is_empty() {
        ddc_state().lock().unwrap().unsupported.insert(display_id);
        return None;
    }

    // Match by vendor+product ID first, else fall back to ordered external index
    let chosen_idx = ext_services
        .iter()
        .position(|s| {
            vendor_id != 0
                && model_id != 0
                && s.vendor_id == vendor_id
                && s.product_id == model_id
        })
        .or_else(|| {
            if external_order_idx < ext_services.len() {
                Some(external_order_idx)
            } else {
                Some(0)
            }
        });

    let mut matched_entry: Option<DdcEntry> = None;
    for (idx, svc) in ext_services.into_iter().enumerate() {
        if Some(idx) == chosen_idx {
            if let Some((br, max_val)) = probe_vcp_luminance(svc.av_service) {
                matched_entry = Some(DdcEntry {
                    av_service: svc.av_service as usize,
                    max_val,
                    cached_brightness: br,
                });
                continue;
            }
        }
        unsafe { CFRelease(svc.av_service) };
    }

    let mut guard = ddc_state().lock().unwrap();
    if let Some(entry) = matched_entry {
        guard.entries.insert(display_id, entry);
        Some(entry.cached_brightness)
    } else {
        guard.unsupported.insert(display_id);
        None
    }
}

/// Queue an asynchronous, coalesced DDC/CI luminance write for `display_id`.
/// Returns `true` if `display_id` has an active DDC/CI connection.
pub fn set_ddc_brightness(display_id: u32, brightness: f32) -> bool {
    let clamped = brightness.clamp(0.0, 1.0);
    let has_entry = {
        let mut guard = ddc_state().lock().unwrap();
        if let Some(entry) = guard.entries.get_mut(&display_id) {
            entry.cached_brightness = clamped;
            true
        } else {
            false
        }
    };
    if !has_entry {
        return false;
    }
    let _ = ddc_worker_tx().send((display_id, clamped));
    true
}
