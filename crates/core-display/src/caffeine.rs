//! Native macOS Keep Awake (Caffeine) powered by `IOKit` `IOPMAssertionCreateWithName`.

use serde::{Deserialize, Serialize};
use std::ffi::{c_char, c_void, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const K_IOPM_ASSERTION_LEVEL_ON: u32 = 255;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPMAssertionCreateWithName(
        assertion_type: *const c_void,
        assertion_level: u32,
        assertion_name: *const c_void,
        assertion_id: *mut u32,
    ) -> i32;
    fn IOPMAssertionRelease(assertion_id: u32) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithCString(
        alloc: *const c_void,
        c_str: *const c_char,
        encoding: u32,
    ) -> *const c_void;
    fn CFRelease(cf: *const c_void);
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KeepAwakeStatus {
    pub active: bool,
    pub mode: String, // "off", "15m", "1h", "indefinite", "custom"
    pub remaining_secs: Option<u64>,
}

#[derive(Default)]
struct CaffeineState {
    assertion_id: Option<u32>,
    mode: String,
    expires_at: Option<Instant>,
}

static CAFFEINE_STATE: OnceLock<Mutex<CaffeineState>> = OnceLock::new();
static WATCHER_ACTIVE: AtomicBool = AtomicBool::new(false);

fn state_lock() -> &'static Mutex<CaffeineState> {
    CAFFEINE_STATE.get_or_init(|| {
        Mutex::new(CaffeineState {
            assertion_id: None,
            mode: "off".to_string(),
            expires_at: None,
        })
    })
}

fn release_guard(guard: &mut CaffeineState) {
    if let Some(id) = guard.assertion_id.take() {
        unsafe {
            let _ = IOPMAssertionRelease(id);
        }
    }
    guard.mode = "off".to_string();
    guard.expires_at = None;
}

fn ensure_expiry_watcher_running() {
    if WATCHER_ACTIVE.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("omni-caffeine-timer".to_string())
        .spawn(|| {
            loop {
                std::thread::sleep(Duration::from_secs(10));
                let mut guard = state_lock().lock().unwrap();
                if guard.assertion_id.is_none() {
                    WATCHER_ACTIVE.store(false, Ordering::SeqCst);
                    break;
                }
                if let Some(exp) = guard.expires_at {
                    if Instant::now() >= exp {
                        release_guard(&mut guard);
                        WATCHER_ACTIVE.store(false, Ordering::SeqCst);
                        break;
                    }
                } else {
                    // Indefinite mode needs no polling thread
                    WATCHER_ACTIVE.store(false, Ordering::SeqCst);
                    break;
                }
            }
        });
}

/// Enable or disable macOS display/system Keep Awake (`IOPMAssertionCreateWithName`).
/// - `Some(0)` -> turns Keep Awake OFF
/// - `Some(secs)` -> keeps awake for `secs` seconds
/// - `None` -> keeps awake indefinitely until stopped
pub fn set_keep_awake(duration_secs: Option<u64>) -> Result<KeepAwakeStatus, String> {
    let mut guard = state_lock().lock().unwrap();
    release_guard(&mut guard);

    if duration_secs == Some(0) {
        return Ok(KeepAwakeStatus {
            active: false,
            mode: "off".to_string(),
            remaining_secs: None,
        });
    }

    let c_type = CString::new("PreventUserIdleDisplaySleep").unwrap();
    let c_name = CString::new("Mac Omni Tool Keep Awake").unwrap();
    let mut assertion_id: u32 = 0;

    let ret = unsafe {
        let cf_type = CFStringCreateWithCString(std::ptr::null(), c_type.as_ptr(), 0x0800_0100);
        let cf_name = CFStringCreateWithCString(std::ptr::null(), c_name.as_ptr(), 0x0800_0100);
        let res = if !cf_type.is_null() && !cf_name.is_null() {
            IOPMAssertionCreateWithName(
                cf_type,
                K_IOPM_ASSERTION_LEVEL_ON,
                cf_name,
                &mut assertion_id,
            )
        } else {
            -1
        };
        if !cf_type.is_null() {
            CFRelease(cf_type);
        }
        if !cf_name.is_null() {
            CFRelease(cf_name);
        }
        res
    };

    if ret != 0 || assertion_id == 0 {
        return Err(format!("Không thể kích hoạt Keep Awake (IOKit err={})", ret));
    }

    let (mode, expires_at) = match duration_secs {
        None => ("indefinite".to_string(), None),
        Some(900) => ("15m".to_string(), Some(Instant::now() + Duration::from_secs(900))),
        Some(3600) => ("1h".to_string(), Some(Instant::now() + Duration::from_secs(3600))),
        Some(s) => ("custom".to_string(), Some(Instant::now() + Duration::from_secs(s))),
    };

    guard.assertion_id = Some(assertion_id);
    guard.mode = mode.clone();
    guard.expires_at = expires_at;
    let needs_timer = expires_at.is_some();
    drop(guard);

    if needs_timer {
        ensure_expiry_watcher_running();
    }

    Ok(KeepAwakeStatus {
        active: true,
        mode,
        remaining_secs: duration_secs,
    })
}

/// Return current Keep Awake status, auto-releasing expired assertions.
pub fn get_keep_awake_status() -> KeepAwakeStatus {
    let mut guard = state_lock().lock().unwrap();
    if let Some(exp) = guard.expires_at {
        let now = Instant::now();
        if now >= exp {
            release_guard(&mut guard);
        } else {
            return KeepAwakeStatus {
                active: guard.assertion_id.is_some(),
                mode: guard.mode.clone(),
                remaining_secs: Some(exp.saturating_duration_since(now).as_secs()),
            };
        }
    }
    KeepAwakeStatus {
        active: guard.assertion_id.is_some(),
        mode: guard.mode.clone(),
        remaining_secs: None,
    }
}

/// Immediately release any active Keep Awake power assertion (called on app quit).
pub fn stop_keep_awake() {
    let mut guard = state_lock().lock().unwrap();
    release_guard(&mut guard);
}
