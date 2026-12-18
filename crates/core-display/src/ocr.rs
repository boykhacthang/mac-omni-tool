//! Native macOS offline OCR powered by `Vision.framework` (`VNRecognizeTextRequest`).
//! Dynamically loaded via `dlopen` with full Vietnamese, English, Japanese, Chinese & Korean support.

use crate::ffi::CGRect;
use serde::{Deserialize, Serialize};
use std::ffi::{c_char, c_void, CStr, CString};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// One recognized line of text with normalized top-left bounding box `[0..1]`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OcrTextBlock {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[link(name = "Foundation", kind = "framework")]
extern "C" {}

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

static VISION_LOADED: OnceLock<bool> = OnceLock::new();

fn ensure_vision_loaded() -> bool {
    *VISION_LOADED.get_or_init(|| unsafe {
        let Ok(path) = CString::new("/System/Library/Frameworks/Vision.framework/Vision") else {
            return false;
        };
        let h = libc::dlopen(path.as_ptr(), libc::RTLD_LAZY);
        !h.is_null()
    })
}

/// Extract recognized text lines from PNG image bytes using Apple `Vision.framework`.
pub fn recognize_text_from_png(png_bytes: &[u8]) -> Result<String, String> {
    let blocks = recognize_text_blocks_from_png(png_bytes)?;
    let joined = blocks
        .into_iter()
        .map(|b| b.text)
        .collect::<Vec<_>>()
        .join("\n");
    if joined.is_empty() {
        Err("Không tìm thấy văn bản nào trong vùng ảnh đã chọn.".to_string())
    } else {
        Ok(joined)
    }
}

const OCR_WORKER_IDLE_TIMEOUT_MS: u64 = 75_000;
const MAX_OCR_PNG_BYTES: usize = 64 * 1024 * 1024;

struct OcrWorkerHandle {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

static OCR_WORKER_POOL: OnceLock<Mutex<Option<OcrWorkerHandle>>> = OnceLock::new();

/// Non-blocking reaper for an idle-exited `--ocr-worker` child process so no `<defunct>` zombie
/// entry lingers after the 75s inactivity timeout.
pub fn reap_idle_ocr_worker() {
    let Some(lock) = OCR_WORKER_POOL.get() else {
        return;
    };
    if let Ok(mut guard) = lock.try_lock() {
        let exited = guard
            .as_mut()
            .and_then(|w| w.child.try_wait().ok())
            .flatten()
            .is_some();
        if exited {
            *guard = None;
        }
    }
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn spawn_ocr_worker(exe: &std::path::Path) -> Option<OcrWorkerHandle> {
    let mut child = Command::new(exe)
        .arg("--ocr-worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdin = child.stdin.take()?;
    let stdout = BufReader::new(child.stdout.take()?);
    Some(OcrWorkerHandle {
        child,
        stdin,
        stdout,
    })
}

fn request_ocr_via_worker(
    worker: &mut OcrWorkerHandle,
    png_bytes: &[u8],
) -> Option<Result<Vec<OcrTextBlock>, String>> {
    if let Ok(Some(_)) = worker.child.try_wait() {
        return None;
    }
    let len_le = (png_bytes.len() as u32).to_le_bytes();
    worker.stdin.write_all(&len_le).ok()?;
    worker.stdin.write_all(png_bytes).ok()?;
    worker.stdin.flush().ok()?;

    let mut line = String::new();
    let n = worker.stdout.read_line(&mut line).ok()?;
    if n == 0 {
        return None;
    }
    serde_json::from_str::<Result<Vec<OcrTextBlock>, String>>(line.trim()).ok()
}

/// Headless stdio worker loop invoked when `mac-omni-tool` is launched with `--ocr-worker`.
/// Keeps `Vision.framework` & Apple Neural Engine (`Espresso`) warm across rapid back-to-back OCR drags,
/// then self-terminates after 75s of inactivity (or immediately when parent closes stdin) so the main
/// Menu Bar daemon permanently reclaims ~30.5 MB of Neural Engine / `IOSurface` memory.
pub fn run_ocr_worker_stdio_loop() -> ! {
    static LAST_ACTIVE_MS: AtomicU64 = AtomicU64::new(0);
    LAST_ACTIVE_MS.store(now_epoch_ms(), Ordering::Relaxed);

    let _ = std::thread::Builder::new()
        .name("ocr-worker-idle-watchdog".to_string())
        .spawn(|| loop {
            std::thread::sleep(Duration::from_secs(5));
            let last = LAST_ACTIVE_MS.load(Ordering::Relaxed);
            let now = now_epoch_ms();
            if last > 0 && now.saturating_sub(last) >= OCR_WORKER_IDLE_TIMEOUT_MS {
                std::process::exit(0);
            }
        });

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    let mut len_buf = [0u8; 4];

    loop {
        if reader.read_exact(&mut len_buf).is_err() {
            std::process::exit(0);
        }
        LAST_ACTIVE_MS.store(now_epoch_ms(), Ordering::Relaxed);
        let len = u32::from_le_bytes(len_buf) as usize;
        let res: Result<Vec<OcrTextBlock>, String> = if len == 0 || len > MAX_OCR_PNG_BYTES {
            Err("Dữ liệu ảnh OCR không hợp lệ".to_string())
        } else {
            let mut png_buf = vec![0u8; len];
            if reader.read_exact(&mut png_buf).is_err() {
                std::process::exit(0);
            }
            recognize_text_blocks_from_png_in_process(&png_buf)
        };
        LAST_ACTIVE_MS.store(now_epoch_ms(), Ordering::Relaxed);

        let payload = serde_json::to_string(&res)
            .unwrap_or_else(|_| "{\"Err\":\"Lỗi mã hóa kết quả OCR\"}".to_string());
        if writer.write_all(payload.as_bytes()).is_err()
            || writer.write_all(b"\n").is_err()
            || writer.flush().is_err()
        {
            std::process::exit(0);
        }
    }
}

/// Extract recognized text blocks with normalized top-left bounding boxes `[0..1]` using Apple `Vision.framework`.
/// Dispatches to an idle-timeout `--ocr-worker` child process when running inside the main `mac-omni-tool` binary
/// so ~30.5 MB of `Espresso`/Neural Engine caches are returned to macOS after 75s idle; seamlessly runs in-process
/// during `cargo test` or if `OMNI_OCR_IN_PROCESS=1`.
pub fn recognize_text_blocks_from_png(png_bytes: &[u8]) -> Result<Vec<OcrTextBlock>, String> {
    if png_bytes.is_empty() {
        return Err("Dữ liệu ảnh trống".to_string());
    }
    if png_bytes.len() <= MAX_OCR_PNG_BYTES && std::env::var_os("OMNI_OCR_IN_PROCESS").is_none() {
        if let Ok(exe) = std::env::current_exe() {
            let is_main_bin = exe
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s == "mac-omni-tool")
                .unwrap_or(false);
            if is_main_bin {
                let lock = OCR_WORKER_POOL.get_or_init(|| Mutex::new(None));
                if let Ok(mut guard) = lock.lock() {
                    if guard.is_none() {
                        *guard = spawn_ocr_worker(&exe);
                    }
                    if let Some(ref mut w) = *guard {
                        if let Some(res) = request_ocr_via_worker(w, png_bytes) {
                            return res;
                        }
                    }
                    // Worker exited or pipe broke; respawn once before falling back in-process
                    if let Some(mut old) = guard.take() {
                        let _ = old.child.kill();
                        let _ = old.child.wait();
                    }
                    *guard = spawn_ocr_worker(&exe);
                    if let Some(ref mut w) = *guard {
                        if let Some(res) = request_ocr_via_worker(w, png_bytes) {
                            return res;
                        }
                    }
                }
            }
        }
    }
    recognize_text_blocks_from_png_in_process(png_bytes)
}

/// In-process `Vision.framework` (`VNRecognizeTextRequest`) OCR implementation.
pub fn recognize_text_blocks_from_png_in_process(
    png_bytes: &[u8],
) -> Result<Vec<OcrTextBlock>, String> {
    if png_bytes.is_empty() {
        return Err("Dữ liệu ảnh trống".to_string());
    }
    if !ensure_vision_loaded() {
        return Err("Vision.framework không khả dụng trên hệ thống này.".to_string());
    }

    unsafe {
        let pool = objc_autoreleasePoolPush();

        let ns_data_cls = objc_getClass(c"NSData".as_ptr());
        let ns_dict_cls = objc_getClass(c"NSDictionary".as_ptr());
        let ns_arr_cls = objc_getClass(c"NSArray".as_ptr());
        let ns_str_cls = objc_getClass(c"NSString".as_ptr());
        let handler_cls = objc_getClass(c"VNImageRequestHandler".as_ptr());
        let req_cls = objc_getClass(c"VNRecognizeTextRequest".as_ptr());

        if ns_data_cls.is_null()
            || ns_dict_cls.is_null()
            || ns_arr_cls.is_null()
            || ns_str_cls.is_null()
            || handler_cls.is_null()
            || req_cls.is_null()
        {
            objc_autoreleasePoolPop(pool);
            return Err("Không thể khởi tạo các lớp Vision OCR.".to_string());
        }

        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type Msg0Void = unsafe extern "C" fn(*mut c_void, *mut c_void);
        type Msg0Count = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
        type Msg0Cstr = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *const c_char;
        type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void;
        type Msg1Cstr = unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void;
        type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
        type Msg1Isize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize);
        type Msg1Usize = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;
        type MsgResponds = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> bool;
        type MsgDataBytes =
            unsafe extern "C" fn(*mut c_void, *mut c_void, *const u8, usize) -> *mut c_void;
        type MsgInitHandler = unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            *mut c_void,
            *mut c_void,
        ) -> *mut c_void;
        type MsgPerform = unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            *mut c_void,
            *mut *mut c_void,
        ) -> bool;
        type MsgSupportedLangs = unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            *mut *mut c_void,
        ) -> *mut c_void;
        type MsgArrCount = unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            *const *mut c_void,
            usize,
        ) -> *mut c_void;
        type MsgRect = unsafe extern "C" fn(*mut c_void, *mut c_void) -> CGRect;

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg0_void: Msg0Void = std::mem::transmute(objc_msgSend as *const c_void);
        let msg0_count: Msg0Count = std::mem::transmute(objc_msgSend as *const c_void);
        let msg0_cstr: Msg0Cstr = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_cstr: Msg1Cstr = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_isize: Msg1Isize = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_usize: Msg1Usize = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_responds: MsgResponds = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_data_bytes: MsgDataBytes = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_init_handler: MsgInitHandler = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_perform: MsgPerform = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_supported_langs: MsgSupportedLangs =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg_arr_cnt: MsgArrCount = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_rect: MsgRect = std::mem::transmute(objc_msgSend as *const c_void);

        let ns_data = msg_data_bytes(
            ns_data_cls,
            sel_registerName(c"dataWithBytes:length:".as_ptr()),
            png_bytes.as_ptr(),
            png_bytes.len(),
        );
        if ns_data.is_null() {
            objc_autoreleasePoolPop(pool);
            return Err("Không thể đọc dữ liệu ảnh PNG cho OCR.".to_string());
        }

        let empty_dict = msg0(
            msg0(ns_dict_cls, sel_registerName(c"alloc".as_ptr())),
            sel_registerName(c"init".as_ptr()),
        );
        let handler_alloc = msg0(handler_cls, sel_registerName(c"alloc".as_ptr()));
        let handler = msg_init_handler(
            handler_alloc,
            sel_registerName(c"initWithData:options:".as_ptr()),
            ns_data,
            empty_dict,
        );

        let req_alloc = msg0(req_cls, sel_registerName(c"alloc".as_ptr()));
        let req = msg0(req_alloc, sel_registerName(c"init".as_ptr()));

        let sel_release = sel_registerName(c"release".as_ptr());

        if handler.is_null() || req.is_null() {
            if !req.is_null() {
                msg0_void(req, sel_release);
            }
            if !handler.is_null() {
                msg0_void(handler, sel_release);
            }
            if !empty_dict.is_null() {
                msg0_void(empty_dict, sel_release);
            }
            objc_autoreleasePoolPop(pool);
            return Err("Không thể khởi tạo bộ nhận diện chữ Vision.".to_string());
        }

        // VNRequestTextRecognitionLevelAccurate = 0
        msg1_isize(req, sel_registerName(c"setRecognitionLevel:".as_ptr()), 0);
        msg1_bool(
            req,
            sel_registerName(c"setUsesLanguageCorrection:".as_ptr()),
            true,
        );

        let sel_auto_lang = sel_registerName(c"setAutomaticallyDetectsLanguage:".as_ptr());
        if msg_responds(req, sel_registerName(c"respondsToSelector:".as_ptr()), sel_auto_lang) {
            msg1_bool(req, sel_auto_lang, true);
        }

        let sel_str_utf8 = sel_registerName(c"stringWithUTF8String:".as_ptr());
        let sel_utf8 = sel_registerName(c"UTF8String".as_ptr());
        let sel_obj_at = sel_registerName(c"objectAtIndex:".as_ptr());
        let sel_count = sel_registerName(c"count".as_ptr());
        let sel_responds = sel_registerName(c"respondsToSelector:".as_ptr());

        // Query OS-supported recognition languages (macOS uses "vi-VT" for Vietnamese, not "vi-VN")
        let mut supported_tags: Vec<String> = Vec::new();
        let sel_supp = sel_registerName(c"supportedRecognitionLanguagesAndReturnError:".as_ptr());
        if msg_responds(req, sel_responds, sel_supp) {
            let mut lang_err: *mut c_void = std::ptr::null_mut();
            let supp_arr = msg_supported_langs(req, sel_supp, &mut lang_err);
            if !supp_arr.is_null() {
                let n = msg0_count(supp_arr, sel_count);
                for i in 0..n {
                    let s_obj = msg1_usize(supp_arr, sel_obj_at, i);
                    if !s_obj.is_null() {
                        let c_ptr = msg0_cstr(s_obj, sel_utf8);
                        if !c_ptr.is_null() {
                            supported_tags
                                .push(CStr::from_ptr(c_ptr).to_string_lossy().into_owned());
                        }
                    }
                }
            }
        }

        let mut chosen_ns_langs: Vec<*mut c_void> = Vec::new();
        for tag in &supported_tags {
            let low = tag.to_ascii_lowercase();
            if low == "vi-vt"
                || low == "vi-vn"
                || low.starts_with("vi-")
                || low == "en-us"
                || low == "ja-jp"
                || low.starts_with("ja-")
                || low == "zh-hans"
                || low == "zh-hant"
                || low.starts_with("ko-")
            {
                if let Ok(c_tag) = CString::new(tag.as_str()) {
                    let ns = msg1_cstr(ns_str_cls, sel_str_utf8, c_tag.as_ptr());
                    if !ns.is_null() {
                        chosen_ns_langs.push(ns);
                    }
                }
            }
        }
        if !chosen_ns_langs.is_empty() {
            let langs_arr = msg_arr_cnt(
                ns_arr_cls,
                sel_registerName(c"arrayWithObjects:count:".as_ptr()),
                chosen_ns_langs.as_ptr(),
                chosen_ns_langs.len(),
            );
            if !langs_arr.is_null() {
                let _ = msg1_ptr(
                    req,
                    sel_registerName(c"setRecognitionLanguages:".as_ptr()),
                    langs_arr,
                );
            }
        }

        let req_arr = msg1_ptr(
            ns_arr_cls,
            sel_registerName(c"arrayWithObject:".as_ptr()),
            req,
        );

        let mut active_req = req;
        let mut fallback_req: *mut c_void = std::ptr::null_mut();
        let mut err_obj: *mut c_void = std::ptr::null_mut();
        let mut ok = msg_perform(
            handler,
            sel_registerName(c"performRequests:error:".as_ptr()),
            req_arr,
            &mut err_obj,
        );

        // If custom recognitionLanguages failed for any reason, retry once with default OS languages
        if !ok && !chosen_ns_langs.is_empty() {
            let fb_alloc = msg0(req_cls, sel_registerName(c"alloc".as_ptr()));
            let fb = msg0(fb_alloc, sel_registerName(c"init".as_ptr()));
            if !fb.is_null() {
                msg1_isize(fb, sel_registerName(c"setRecognitionLevel:".as_ptr()), 0);
                msg1_bool(
                    fb,
                    sel_registerName(c"setUsesLanguageCorrection:".as_ptr()),
                    true,
                );
                if msg_responds(fb, sel_responds, sel_auto_lang) {
                    msg1_bool(fb, sel_auto_lang, true);
                }
                let fb_arr = msg1_ptr(
                    ns_arr_cls,
                    sel_registerName(c"arrayWithObject:".as_ptr()),
                    fb,
                );
                err_obj = std::ptr::null_mut();
                ok = msg_perform(
                    handler,
                    sel_registerName(c"performRequests:error:".as_ptr()),
                    fb_arr,
                    &mut err_obj,
                );
                fallback_req = fb;
                if ok {
                    active_req = fb;
                }
            }
        }

        let result = if !ok {
            let desc = if !err_obj.is_null() {
                let ns_desc = msg0(err_obj, sel_registerName(c"localizedDescription".as_ptr()));
                if !ns_desc.is_null() {
                    let c_ptr = msg0_cstr(ns_desc, sel_utf8);
                    if !c_ptr.is_null() {
                        CStr::from_ptr(c_ptr).to_string_lossy().into_owned()
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                }
            } else {
                String::new()
            };
            Err(if desc.is_empty() {
                "Nhận diện văn bản OCR thất bại.".to_string()
            } else {
                format!("Lỗi OCR: {}", desc)
            })
        } else {
            let results = msg0(active_req, sel_registerName(c"results".as_ptr()));
            let mut blocks = Vec::new();
            if !results.is_null() {
                let count = msg0_count(results, sel_count);
                let sel_top_cand = sel_registerName(c"topCandidates:".as_ptr());
                let sel_first_obj = sel_registerName(c"firstObject".as_ptr());
                let sel_string = sel_registerName(c"string".as_ptr());
                let sel_bbox = sel_registerName(c"boundingBox".as_ptr());

                for idx in 0..count {
                    let obs = msg1_usize(results, sel_obj_at, idx);
                    if obs.is_null() {
                        continue;
                    }
                    let cands = msg1_usize(obs, sel_top_cand, 1);
                    if cands.is_null() {
                        continue;
                    }
                    let best = msg0(cands, sel_first_obj);
                    if best.is_null() {
                        continue;
                    }
                    let ns_str = msg0(best, sel_string);
                    if ns_str.is_null() {
                        continue;
                    }
                    let c_ptr = msg0_cstr(ns_str, sel_utf8);
                    if !c_ptr.is_null() {
                        let line = CStr::from_ptr(c_ptr).to_string_lossy().trim().to_string();
                        if !line.is_empty() {
                            let bb = msg_rect(obs, sel_bbox);
                            let x = (bb.origin.x as f32).clamp(0.0, 1.0);
                            let w = (bb.size.width as f32).clamp(0.01, (1.0 - x).max(0.01));
                            let top_y = (1.0 - (bb.origin.y + bb.size.height)) as f32;
                            let y = top_y.clamp(0.0, 1.0);
                            let h = (bb.size.height as f32).clamp(0.01, (1.0 - y).max(0.01));
                            blocks.push(OcrTextBlock {
                                text: line,
                                x,
                                y,
                                w,
                                h,
                            });
                        }
                    }
                }
            }
            blocks.sort_by(|a, b| {
                let row_a = (a.y * 25.0).round() as i32;
                let row_b = (b.y * 25.0).round() as i32;
                row_a.cmp(&row_b).then_with(|| {
                    a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal)
                })
            });
            if blocks.is_empty() {
                Err("Không tìm thấy văn bản nào trong vùng ảnh đã chọn.".to_string())
            } else {
                Ok(blocks)
            }
        };

        if !fallback_req.is_null() {
            msg0_void(fallback_req, sel_release);
        }
        msg0_void(req, sel_release);
        msg0_void(handler, sel_release);
        if !empty_dict.is_null() {
            msg0_void(empty_dict, sel_release);
        }
        objc_autoreleasePoolPop(pool);
        result
    }
}
