use egui_winit::winit::window::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::{c_char, c_void};

pub const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

/// Extract the underlying `NSWindow *` from a `winit::window::Window` via its `AppKit` `NSView` handle.
pub unsafe fn get_ns_window(window: &Window) -> *mut c_void {
    if let Ok(handle) = window.window_handle() {
        if let RawWindowHandle::AppKit(appkit) = handle.as_raw() {
            let ns_view = appkit.ns_view.as_ptr() as *mut c_void;
            if !ns_view.is_null() {
                type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
                let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
                return msg0(ns_view, sel_registerName(c"window".as_ptr()));
            }
        }
    }
    std::ptr::null_mut()
}

/// NSWindowCollectionBehaviorCanJoinAllSpaces (1 << 0)
/// | NSWindowCollectionBehaviorStationary (1 << 4)
/// | NSWindowCollectionBehaviorIgnoresCycle (1 << 6)
/// | NSWindowCollectionBehaviorFullScreenAuxiliary (1 << 8)
/// | NSWindowCollectionBehaviorFullScreenDisallowsTiling (1 << 12)
/// | NSWindowCollectionBehaviorCanJoinAllApplications (1 << 18)
const OVERLAY_FULLSCREEN_COLLECTION_BEHAVIOR: isize =
    (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8) | (1 << 12) | (1 << 18);

/// Window level 2000 (above NSScreenSaverWindowLevel = 1000, Full Screen Spaces, Menu Bar, and Dock)
const OVERLAY_SCREENSHOT_WINDOW_LEVEL: isize = 2000;

/// NSPopUpMenuWindowLevel = 101 (renders floating popovers/drawers above Full Screen Spaces)
const OVERLAY_POPUP_WINDOW_LEVEL: isize = 101;

#[link(name = "objc")]
extern "C" {
    pub fn objc_getClass(name: *const c_char) -> *mut c_void;
    pub fn object_getClass(obj: *mut c_void) -> *mut c_void;
    pub fn objc_allocateClassPair(
        superclass: *mut c_void,
        name: *const c_char,
        extra_bytes: usize,
    ) -> *mut c_void;
    pub fn objc_registerClassPair(cls: *mut c_void);
    pub fn class_addMethod(
        cls: *mut c_void,
        name: *mut c_void,
        imp: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void),
        types: *const c_char,
    ) -> bool;
    pub fn class_replaceMethod(
        cls: *mut c_void,
        name: *mut c_void,
        imp: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> bool,
        types: *const c_char,
    ) -> *mut c_void;
    pub fn sel_registerName(name: *const c_char) -> *mut c_void;
    pub fn objc_msgSend();
    pub fn objc_autoreleasePoolPush() -> *mut c_void;
    pub fn objc_autoreleasePoolPop(pool: *mut c_void);
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CocoaPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CocoaSize {
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CocoaRect {
    pub origin: CocoaPoint,
    pub size: CocoaSize,
}

unsafe fn is_borderless_overlay_nswindow(this: *mut c_void) -> bool {
    if this.is_null() {
        return false;
    }
    type MsgStyleMask = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
    let msg_style: MsgStyleMask = std::mem::transmute(objc_msgSend as *const c_void);
    let mask = msg_style(this, sel_registerName(c"styleMask".as_ptr()));
    // NSWindowStyleMaskTitled = 1 << 0.
    // `main_window` is titled (mask & 1 != 0); all overlay windows are borderless (mask & 1 == 0).
    (mask & 1) == 0
}

unsafe fn is_nonactivating_popup_nswindow(this: *mut c_void) -> bool {
    if !is_borderless_overlay_nswindow(this) {
        return false;
    }
    type MsgLevel = unsafe extern "C" fn(*mut c_void, *mut c_void) -> isize;
    let msg_level: MsgLevel = std::mem::transmute(objc_msgSend as *const c_void);
    let level = msg_level(this, sel_registerName(c"level".as_ptr()));
    level != OVERLAY_SCREENSHOT_WINDOW_LEVEL
}

unsafe extern "C" fn tao_is_nonactivating_panel_imp(this: *mut c_void, _sel: *mut c_void) -> bool {
    is_borderless_overlay_nswindow(this)
}

unsafe extern "C" fn tao_prevents_activation_imp(this: *mut c_void, _sel: *mut c_void) -> bool {
    is_nonactivating_popup_nswindow(this)
}

unsafe extern "C" fn tao_can_become_main_window_imp(this: *mut c_void, _sel: *mut c_void) -> bool {
    !is_borderless_overlay_nswindow(this)
}

unsafe extern "C" fn tao_can_become_key_window_imp(_this: *mut c_void, _sel: *mut c_void) -> bool {
    true
}

/// Configure `TaoWindow` (`NSWindow`) so borderless overlay windows return `YES`
/// for `_isNonactivatingPanel`, `isFloatingPanel`, and `worksWhenModal`, and `NO` for `canBecomeMainWindow`,
/// without changing `TaoWindow`'s class hierarchy (`superclass` stays `NSWindow`).
///
/// In macOS AppKit (`-[NSWindow _allowedInOtherAppsFullScreenSpaceWithCollectionBehavior:]`),
/// windows belonging to a non-background-only app are forbidden from joining another app's
/// Full Screen Space (`_NSSetWindowAllowedOnSpecialSpaces` = 0) unless `[window _isNonactivatingPanel]`
/// returns `YES` and `FullScreenAuxiliary | CanJoinAllApplications` is set.
unsafe fn promote_to_nonactivating_overlay_panel(ns_win: *mut c_void) {
    if ns_win.is_null() {
        return;
    }
    let cur_cls = object_getClass(ns_win);
    if cur_cls.is_null() {
        return;
    }

    static SWIZZLED: std::sync::Once = std::sync::Once::new();
    SWIZZLED.call_once(|| {
        type ReplaceBoolNoArg = unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool,
            *const c_char,
        ) -> *mut c_void;
        let replace_bool: ReplaceBoolNoArg =
            std::mem::transmute(class_replaceMethod as *const c_void);

        let _ = replace_bool(
            cur_cls,
            sel_registerName(c"_isNonactivatingPanel".as_ptr()),
            tao_is_nonactivating_panel_imp,
            c"B@:".as_ptr(),
        );
        let _ = replace_bool(
            cur_cls,
            sel_registerName(c"_preventsActivation".as_ptr()),
            tao_prevents_activation_imp,
            c"B@:".as_ptr(),
        );
        let _ = replace_bool(
            cur_cls,
            sel_registerName(c"isFloatingPanel".as_ptr()),
            tao_is_nonactivating_panel_imp,
            c"B@:".as_ptr(),
        );
        let _ = replace_bool(
            cur_cls,
            sel_registerName(c"worksWhenModal".as_ptr()),
            tao_is_nonactivating_panel_imp,
            c"B@:".as_ptr(),
        );
        let _ = replace_bool(
            cur_cls,
            sel_registerName(c"canBecomeMainWindow".as_ptr()),
            tao_can_become_main_window_imp,
            c"B@:".as_ptr(),
        );
        let _ = replace_bool(
            cur_cls,
            sel_registerName(c"canBecomeKeyWindow".as_ptr()),
            tao_can_become_key_window_imp,
            c"B@:".as_ptr(),
        );
    });

    type Msg1Isize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize);
    type MsgGetIsize = unsafe extern "C" fn(*mut c_void, *mut c_void) -> isize;
    type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
    let msg1_isize: Msg1Isize = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_get_isize: MsgGetIsize = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
    let sel_coll = sel_registerName(c"setCollectionBehavior:".as_ptr());
    let sel_get_coll = sel_registerName(c"collectionBehavior".as_ptr());

    msg1_bool(
        ns_win,
        sel_registerName(c"setCanBecomeVisibleWithoutLogin:".as_ptr()),
        true,
    );
    if msg_get_isize(ns_win, sel_get_coll) != OVERLAY_FULLSCREEN_COLLECTION_BEHAVIOR {
        msg1_isize(ns_win, sel_coll, 0);
        msg1_isize(ns_win, sel_coll, OVERLAY_FULLSCREEN_COLLECTION_BEHAVIOR);
    }
}

unsafe extern "C" fn accepts_first_mouse_imp(
    _this: *mut c_void,
    _sel: *mut c_void,
    _event: *mut c_void,
) -> bool {
    true
}

/// Enable `acceptsFirstMouse:` on the window's `contentView` and all its `WKWebView` subviews
/// so clicking on a secondary monitor's overlay window selects or drags on the 1st click instead of requiring 2 clicks.
pub unsafe fn enable_overlay_accepts_first_mouse(window: &Window) {
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type MsgCount = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
        type MsgAtIdx = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_count: MsgCount = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_at_idx: MsgAtIdx = std::mem::transmute(objc_msgSend as *const c_void);

        let sel_accepts = sel_registerName(c"acceptsFirstMouse:".as_ptr());
        let content_view = msg0(ns_win, sel_registerName(c"contentView".as_ptr()));
        if !content_view.is_null() {
            let cv_cls = object_getClass(content_view);
            if !cv_cls.is_null() {
                let _ = class_replaceMethod(
                    cv_cls,
                    sel_accepts,
                    accepts_first_mouse_imp,
                    c"B@:@".as_ptr(),
                );
            }
            let subviews = msg0(content_view, sel_registerName(c"subviews".as_ptr()));
            if !subviews.is_null() {
                let count = msg_count(subviews, sel_registerName(c"count".as_ptr()));
                for i in 0..count {
                    let sub = msg_at_idx(
                        subviews,
                        sel_registerName(c"objectAtIndex:".as_ptr()),
                        i,
                    );
                    if !sub.is_null() {
                        let sub_cls = object_getClass(sub);
                        if !sub_cls.is_null() {
                            let _ = class_replaceMethod(
                                sub_cls,
                                sel_accepts,
                                accepts_first_mouse_imp,
                                c"B@:@".as_ptr(),
                            );
                        }
                    }
                }
            }
        }
    }
    objc_autoreleasePoolPop(pool);
}

/// Apply the embedded minimalist AppIcon directly to the macOS Dock & Cmd+Tab switcher
/// (only needed when running outside a `.app` bundle, as `.app` bundles use `Contents/Resources/AppIcon.icns` out-of-process).
pub unsafe fn set_macos_dock_icon() {
    static DOCK_ICON_ONCE: std::sync::Once = std::sync::Once::new();
    DOCK_ICON_ONCE.call_once(|| {
        if let Ok(exe) = std::env::current_exe() {
            if exe.to_string_lossy().contains(".app/Contents/MacOS/") {
                return;
            }
        }
        let pool = objc_autoreleasePoolPush();
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
        type Msg1Obj = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void;
        type MsgData =
            unsafe extern "C" fn(*mut c_void, *mut c_void, *const u8, usize) -> *mut c_void;

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_obj: Msg1Obj = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_data: MsgData = std::mem::transmute(objc_msgSend as *const c_void);

        let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
        let ns_data_cls = objc_getClass(c"NSData".as_ptr());
        let ns_img_cls = objc_getClass(c"NSImage".as_ptr());

        if !ns_app_cls.is_null() && !ns_data_cls.is_null() && !ns_img_cls.is_null() {
            let data = msg_data(
                ns_data_cls,
                sel_registerName(c"dataWithBytes:length:".as_ptr()),
                APP_ICON_PNG.as_ptr(),
                APP_ICON_PNG.len(),
            );
            if !data.is_null() {
                let img_alloc = msg0(ns_img_cls, sel_registerName(c"alloc".as_ptr()));
                let img = msg1_obj(
                    img_alloc,
                    sel_registerName(c"initWithData:".as_ptr()),
                    data,
                );
                if !img.is_null() {
                    let ns_app = msg0(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
                    if !ns_app.is_null() {
                        msg1_ptr(
                            ns_app,
                            sel_registerName(c"setApplicationIconImage:".as_ptr()),
                            img,
                        );
                    }
                    let _ = msg0(img, sel_registerName(c"release".as_ptr()));
                }
            }
        }
        objc_autoreleasePoolPop(pool);
    });
}

/// Show or hide the app icon in the macOS Dock (`NSApplicationActivationPolicyRegular` = 0 vs `Accessory` = 1)
pub unsafe fn set_macos_dock_icon_visible(visible: bool) {
    let pool = objc_autoreleasePoolPush();
    type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type Msg1Isize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize) -> bool;
    type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, i8);

    let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_isize: Msg1Isize = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);

    let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
    if !ns_app_cls.is_null() {
        let ns_app = msg0(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
        if !ns_app.is_null() {
            // 0 = NSApplicationActivationPolicyRegular (shows on Dock)
            // 1 = NSApplicationActivationPolicyAccessory (hides from Dock, keeps Menu Bar item)
            let policy: isize = if visible { 0 } else { 1 };
            let _ = msg1_isize(
                ns_app,
                sel_registerName(c"setActivationPolicy:".as_ptr()),
                policy,
            );
            if visible {
                set_macos_dock_icon();
                msg1_bool(
                    ns_app,
                    sel_registerName(c"activateIgnoringOtherApps:".as_ptr()),
                    1,
                );
            }
        }
    }
    objc_autoreleasePoolPop(pool);
}

/// Disable macOS Window Restoration ("Reopen windows when logging back in") for this app
/// so macOS loginwindow does not launch a second copy alongside our LaunchAgent on reboot.
pub unsafe fn disable_macos_window_restoration() {
    let pool = objc_autoreleasePoolPush();
    type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type Msg1Str = unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void;
    type MsgSetBool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool, *mut c_void);

    let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_str: Msg1Str = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_set_bool: MsgSetBool = std::mem::transmute(objc_msgSend as *const c_void);

    let defaults_cls = objc_getClass(c"NSUserDefaults".as_ptr());
    let ns_str_cls = objc_getClass(c"NSString".as_ptr());
    if !defaults_cls.is_null() && !ns_str_cls.is_null() {
        let std_defaults = msg0(
            defaults_cls,
            sel_registerName(c"standardUserDefaults".as_ptr()),
        );
        let key = msg1_str(
            ns_str_cls,
            sel_registerName(c"stringWithUTF8String:".as_ptr()),
            c"NSQuitAlwaysKeepsWindows".as_ptr(),
        );
        if !std_defaults.is_null() && !key.is_null() {
            msg_set_bool(
                std_defaults,
                sel_registerName(c"setBool:forKey:".as_ptr()),
                false,
                key,
            );
        }
    }
    objc_autoreleasePoolPop(pool);
}

pub unsafe fn set_nswindow_non_restorable(window: &Window) {
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
        let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
        msg1_bool(
            ns_win,
            sel_registerName(c"setRestorable:".as_ptr()),
            false,
        );
    }
}

/// Make a borderless popover/overlay NSWindow truly transparent around its rounded corners
/// by clearing the NSWindow background color and masking the contentView's CALayer to `corner_radius`.
pub unsafe fn set_nswindow_rounded_transparent(window: &Window, corner_radius: f64) {
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
        type Msg1Isize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize);
        type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
        type Msg1F64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64);

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_isize: Msg1Isize = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_f64: Msg1F64 = std::mem::transmute(objc_msgSend as *const c_void);

        promote_to_nonactivating_overlay_panel(ns_win);
        msg1_bool(
            ns_win,
            sel_registerName(c"setRestorable:".as_ptr()),
            false,
        );
        msg1_bool(ns_win, sel_registerName(c"setOpaque:".as_ptr()), false);
        // NSWindowAnimationBehaviorNone = 2 (eliminate macOS window fade/pop transitions)
        msg1_isize(
            ns_win,
            sel_registerName(c"setAnimationBehavior:".as_ptr()),
            2,
        );
        if corner_radius <= 0.0 {
            msg1_bool(ns_win, sel_registerName(c"setHasShadow:".as_ptr()), false);
        }

        let ns_color_cls = objc_getClass(c"NSColor".as_ptr());
        if !ns_color_cls.is_null() {
            let clear_color = msg0(ns_color_cls, sel_registerName(c"clearColor".as_ptr()));
            if !clear_color.is_null() {
                msg1_ptr(
                    ns_win,
                    sel_registerName(c"setBackgroundColor:".as_ptr()),
                    clear_color,
                );
            }
        }

        let content_view = msg0(ns_win, sel_registerName(c"contentView".as_ptr()));
        if !content_view.is_null() {
            msg1_bool(
                content_view,
                sel_registerName(c"setWantsLayer:".as_ptr()),
                true,
            );
            let layer = msg0(content_view, sel_registerName(c"layer".as_ptr()));
            if !layer.is_null() {
                type Msg0F64 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> f64;
                let msg0_f64: Msg0F64 = std::mem::transmute(objc_msgSend as *const c_void);
                let scale = msg0_f64(ns_win, sel_registerName(c"backingScaleFactor".as_ptr()));
                if scale > 0.5 {
                    msg1_f64(
                        layer,
                        sel_registerName(c"setContentsScale:".as_ptr()),
                        scale,
                    );
                }
                msg1_f64(
                    layer,
                    sel_registerName(c"setCornerRadius:".as_ptr()),
                    corner_radius,
                );
                msg1_bool(
                    layer,
                    sel_registerName(c"setMasksToBounds:".as_ptr()),
                    true,
                );
            }
        }
    }
    objc_autoreleasePoolPop(pool);
}

/// Safely hide an overlay window, zero its opacity, lower its level,
/// and make it ignore all mouse events so a hidden overlay window can NEVER intercept clicks, flash stale frames,
/// or freeze the screen on any Space, while preserving its display frame so `WKWebView` never has to asynchronously
/// resize its viewport when revealing the next screenshot.
pub unsafe fn park_overlay_window_offscreen(window: &Window) {
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
        type Msg1Isize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize);
        type Msg1F64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64);
        type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);

        let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_isize: Msg1Isize = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_f64: Msg1F64 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);

        msg1_isize(
            ns_win,
            sel_registerName(c"setAnimationBehavior:".as_ptr()),
            2,
        );
        promote_to_nonactivating_overlay_panel(ns_win);
        msg1_bool(
            ns_win,
            sel_registerName(c"setRestorable:".as_ptr()),
            false,
        );
        msg1_bool(
            ns_win,
            sel_registerName(c"setIgnoresMouseEvents:".as_ptr()),
            true,
        );
        msg1_f64(ns_win, sel_registerName(c"setAlphaValue:".as_ptr()), 0.0);
        // NSNormalWindowLevel = 0
        msg1_isize(ns_win, sel_registerName(c"setLevel:".as_ptr()), 0);
        msg1_ptr(
            ns_win,
            sel_registerName(c"orderOut:".as_ptr()),
            std::ptr::null_mut(),
        );
    }
    objc_autoreleasePoolPop(pool);
    window.set_visible(false);
}

/// Safely hide a floating popup/drawer window (`mini_window`, `clip_window`, `alttab_window`)
/// and make it ignore all mouse events so it can never block clicks while hidden.
pub unsafe fn hide_floating_overlay_window(window: &Window) {
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
        type Msg1F64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64);
        type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);

        let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_f64: Msg1F64 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);

        msg1_bool(
            ns_win,
            sel_registerName(c"setIgnoresMouseEvents:".as_ptr()),
            true,
        );
        msg1_f64(ns_win, sel_registerName(c"setAlphaValue:".as_ptr()), 0.0);
        msg1_ptr(
            ns_win,
            sel_registerName(c"orderOut:".as_ptr()),
            std::ptr::null_mut(),
        );
    }
    objc_autoreleasePoolPop(pool);
    window.set_visible(false);
}

#[link(name = "QuartzCore", kind = "framework")]
extern "C" {
    static kCAGravityTopLeft: *mut c_void;
}

/// Ensure `contentView.layer` is a properly reference-counted `CAMetalLayer` (`retainCount == 1`, owned by `contentView`)
/// BEFORE `wgpu::Instance::create_surface` runs, bypassing `wgpu-hal 22.0.0`'s `[CAMetalLayer new]` `+1` retain-count leak,
/// while enabling Apple Silicon lossless `IOSurface` compression and syncing Retina `contentsScale`.
pub unsafe fn optimize_nswindow_metal_layer(window: &Window) {
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type Msg0Void = unsafe extern "C" fn(*mut c_void, *mut c_void);
        type Msg0F64 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> f64;
        type Msg0Bool = unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool;
        type Msg1F64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64);
        type MsgRect = unsafe extern "C" fn(*mut c_void, *mut c_void) -> CocoaRect;
        type Msg1Rect = unsafe extern "C" fn(*mut c_void, *mut c_void, CocoaRect);
        type Msg1Isize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize);
        type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
        type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
        type Msg1BoolRet = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> bool;

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg0_void: Msg0Void = std::mem::transmute(objc_msgSend as *const c_void);
        let msg0_f64: Msg0F64 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg0_bool: Msg0Bool = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_f64: Msg1F64 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_rect: MsgRect = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_rect: Msg1Rect = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_isize: Msg1Isize = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_bool_ret: Msg1BoolRet = std::mem::transmute(objc_msgSend as *const c_void);

        let content_view = msg0(ns_win, sel_registerName(c"contentView".as_ptr()));
        if !content_view.is_null() {
            msg1_isize(
                content_view,
                sel_registerName(c"setLayerContentsRedrawPolicy:".as_ptr()),
                0,
            );
            let mut layer = msg0(content_view, sel_registerName(c"layer".as_ptr()));
            let metal_cls = objc_getClass(c"CAMetalLayer".as_ptr());
            if !metal_cls.is_null() {
                let is_metal = !layer.is_null()
                    && msg1_bool_ret(
                        layer,
                        sel_registerName(c"isKindOfClass:".as_ptr()),
                        metal_cls,
                    );
                if !is_metal {
                    let prev_radius = if !layer.is_null() {
                        msg0_f64(layer, sel_registerName(c"cornerRadius".as_ptr()))
                    } else {
                        0.0
                    };
                    let prev_masks = if !layer.is_null() {
                        msg0_bool(layer, sel_registerName(c"masksToBounds".as_ptr()))
                    } else {
                        false
                    };
                    let alloc_layer = msg0(metal_cls, sel_registerName(c"alloc".as_ptr()));
                    let new_layer = msg0(alloc_layer, sel_registerName(c"init".as_ptr()));
                    if !new_layer.is_null() {
                        if !kCAGravityTopLeft.is_null() {
                            msg1_ptr(
                                new_layer,
                                sel_registerName(c"setContentsGravity:".as_ptr()),
                                kCAGravityTopLeft,
                            );
                        }
                        if prev_radius > 0.0 {
                            msg1_f64(
                                new_layer,
                                sel_registerName(c"setCornerRadius:".as_ptr()),
                                prev_radius,
                            );
                        }
                        if prev_masks {
                            msg1_bool(
                                new_layer,
                                sel_registerName(c"setMasksToBounds:".as_ptr()),
                                true,
                            );
                        }
                        msg1_ptr(
                            content_view,
                            sel_registerName(c"setLayer:".as_ptr()),
                            new_layer,
                        );
                        msg1_bool(
                            content_view,
                            sel_registerName(c"setWantsLayer:".as_ptr()),
                            true,
                        );
                        // Release our +1 alloc/init ownership so `contentView` is the sole owner (`retainCount == 1`).
                        msg0_void(new_layer, sel_registerName(c"release".as_ptr()));
                        layer = new_layer;
                    }
                }

                if !layer.is_null() {
                    let bounds = msg_rect(content_view, sel_registerName(c"bounds".as_ptr()));
                    msg1_rect(layer, sel_registerName(c"setFrame:".as_ptr()), bounds);
                    let scale = msg0_f64(ns_win, sel_registerName(c"backingScaleFactor".as_ptr()));
                    if scale > 0.5 {
                        msg1_f64(layer, sel_registerName(c"setContentsScale:".as_ptr()), scale);
                    }
                    let sel_comp = sel_registerName(c"setWantsIOSurfaceCompression:".as_ptr());
                    if msg1_bool_ret(
                        layer,
                        sel_registerName(c"respondsToSelector:".as_ptr()),
                        sel_comp,
                    ) {
                        msg1_bool(layer, sel_comp, true);
                    }
                }
            }
        }
    }
    objc_autoreleasePoolPop(pool);
}

/// Detach and deallocate the window's `CAMetalLayer` (replacing it with a lightweight empty `CALayer`
/// preserving corner mask state) once `wgpu::Surface` has been dropped while hidden, so QuartzCore
/// immediately destroys the `CAImageQueue` and returns 100% of swapchain `IOSurface` MBs to macOS.
pub unsafe fn release_nswindow_metal_layer(window: &Window) {
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type Msg0Void = unsafe extern "C" fn(*mut c_void, *mut c_void);
        type Msg0F64 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> f64;
        type Msg0Bool = unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool;
        type Msg1F64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64);
        type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
        type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
        type Msg1BoolRet = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> bool;

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg0_void: Msg0Void = std::mem::transmute(objc_msgSend as *const c_void);
        let msg0_f64: Msg0F64 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg0_bool: Msg0Bool = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_f64: Msg1F64 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_bool_ret: Msg1BoolRet = std::mem::transmute(objc_msgSend as *const c_void);

        let content_view = msg0(ns_win, sel_registerName(c"contentView".as_ptr()));
        if !content_view.is_null() {
            let layer = msg0(content_view, sel_registerName(c"layer".as_ptr()));
            let metal_cls = objc_getClass(c"CAMetalLayer".as_ptr());
            let ca_layer_cls = objc_getClass(c"CALayer".as_ptr());
            if !layer.is_null()
                && !metal_cls.is_null()
                && !ca_layer_cls.is_null()
                && msg1_bool_ret(
                    layer,
                    sel_registerName(c"isKindOfClass:".as_ptr()),
                    metal_cls,
                )
            {
                let prev_radius = msg0_f64(layer, sel_registerName(c"cornerRadius".as_ptr()));
                let prev_masks = msg0_bool(layer, sel_registerName(c"masksToBounds".as_ptr()));
                let empty_alloc = msg0(ca_layer_cls, sel_registerName(c"alloc".as_ptr()));
                let empty_layer = msg0(empty_alloc, sel_registerName(c"init".as_ptr()));
                if !empty_layer.is_null() {
                    if prev_radius > 0.0 {
                        msg1_f64(
                            empty_layer,
                            sel_registerName(c"setCornerRadius:".as_ptr()),
                            prev_radius,
                        );
                    }
                    if prev_masks {
                        msg1_bool(
                            empty_layer,
                            sel_registerName(c"setMasksToBounds:".as_ptr()),
                            true,
                        );
                    }
                    msg1_ptr(
                        content_view,
                        sel_registerName(c"setLayer:".as_ptr()),
                        empty_layer,
                    );
                    msg0_void(empty_layer, sel_registerName(c"release".as_ptr()));
                }
            }
        }
        let ca_tx_cls = objc_getClass(c"CATransaction".as_ptr());
        if !ca_tx_cls.is_null() {
            msg0_void(ca_tx_cls, sel_registerName(c"flush".as_ptr()));
        }
    }
    objc_autoreleasePoolPop(pool);
}

/// Show a floating popup/drawer window (`mini_window`, `clip_window`, `alttab_window`)
/// and restore its opacity and mouse event handling.
pub unsafe fn show_floating_overlay_window(window: &Window, corner_radius: f64) {
    set_nswindow_rounded_transparent(window, corner_radius);
    enable_overlay_accepts_first_mouse(window);
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
        type Msg1Isize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize);
        type Msg1F64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64);
        type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_isize: Msg1Isize = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_f64: Msg1F64 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);

        promote_to_nonactivating_overlay_panel(ns_win);
        msg1_bool(
            ns_win,
            sel_registerName(c"setHidesOnDeactivate:".as_ptr()),
            false,
        );
        msg1_isize(
            ns_win,
            sel_registerName(c"setCollectionBehavior:".as_ptr()),
            OVERLAY_FULLSCREEN_COLLECTION_BEHAVIOR,
        );
        msg1_isize(
            ns_win,
            sel_registerName(c"setLevel:".as_ptr()),
            OVERLAY_POPUP_WINDOW_LEVEL,
        );
        msg1_bool(
            ns_win,
            sel_registerName(c"setIgnoresMouseEvents:".as_ptr()),
            false,
        );
        msg1_bool(
            ns_win,
            sel_registerName(c"setAcceptsMouseMovedEvents:".as_ptr()),
            true,
        );
        msg1_f64(ns_win, sel_registerName(c"setAlphaValue:".as_ptr()), 1.0);
        let _ = msg0(ns_win, sel_registerName(c"orderFrontRegardless".as_ptr()));
        msg1_ptr(
            ns_win,
            sel_registerName(c"makeKeyAndOrderFront:".as_ptr()),
            std::ptr::null_mut(),
        );
    }
    objc_autoreleasePoolPop(pool);
}

/// Re-assert key focus on an already-visible overlay window during its opening grace period.
pub unsafe fn reassert_overlay_key_focus(window: &Window) {
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type MsgBool = unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool;
        type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_bool: MsgBool = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);

        if msg_bool(ns_win, sel_registerName(c"isVisible".as_ptr())) {
            let _ = msg0(ns_win, sel_registerName(c"orderFrontRegardless".as_ptr()));
            msg1_ptr(
                ns_win,
                sel_registerName(c"makeKeyAndOrderFront:".as_ptr()),
                std::ptr::null_mut(),
            );
        }
    }
    objc_autoreleasePoolPop(pool);
}

/// Explicitly order out `main_window` and unhide `NSApplication` without activation
/// so floating overlays can appear normally even after `Cmd+H` / "Hide".
pub unsafe fn hide_main_nswindow_and_unhide_app(window: &Window) {
    let pool = objc_autoreleasePoolPush();
    type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type MsgBool = unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool;
    type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);

    let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_bool: MsgBool = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);

    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        msg1_ptr(
            ns_win,
            sel_registerName(c"orderOut:".as_ptr()),
            std::ptr::null_mut(),
        );
    }

    let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
    if !ns_app_cls.is_null() {
        let ns_app = msg0(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
        if !ns_app.is_null() && msg_bool(ns_app, sel_registerName(c"isHidden".as_ptr())) {
            let _ = msg0(ns_app, sel_registerName(c"unhideWithoutActivation".as_ptr()));
        }
    }
    objc_autoreleasePoolPop(pool);
}

/// Restore `main_window`'s `ignoresMouseEvents`, opacity, and front key order when reopening it after hide.
pub unsafe fn restore_main_nswindow_visible(window: &Window) {
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
        type Msg1F64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64);
        type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);

        let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_f64: Msg1F64 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);

        msg1_bool(
            ns_win,
            sel_registerName(c"setIgnoresMouseEvents:".as_ptr()),
            false,
        );
        msg1_f64(ns_win, sel_registerName(c"setAlphaValue:".as_ptr()), 1.0);
        msg1_ptr(
            ns_win,
            sel_registerName(c"makeKeyAndOrderFront:".as_ptr()),
            std::ptr::null_mut(),
        );
    }
    objc_autoreleasePoolPop(pool);
}

/// Order a visible `NSWindow` behind other windows without hiding it.
pub unsafe fn order_nswindow_back(window: &Window) {
    if !window.is_visible().unwrap_or(false) {
        return;
    }
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
        let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);
        msg1_ptr(
            ns_win,
            sel_registerName(c"orderBack:".as_ptr()),
            std::ptr::null_mut(),
        );
    }
    objc_autoreleasePoolPop(pool);
}

/// Check if any of the given `Window`s is currently the active key window (`[ns_win isKeyWindow]`).
#[allow(dead_code)]
pub unsafe fn is_any_nswindow_focused(windows: &[Window]) -> bool {
    let pool = objc_autoreleasePoolPush();
    type MsgBool = unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool;
    let msg_bool: MsgBool = std::mem::transmute(objc_msgSend as *const c_void);
    let sel_is_key = sel_registerName(c"isKeyWindow".as_ptr());
    let mut any_key = false;
    for w in windows {
        let ns_win = get_ns_window(w);
        if !ns_win.is_null() && msg_bool(ns_win, sel_is_key) {
            any_key = true;
            break;
        }
    }
    objc_autoreleasePoolPop(pool);
    any_key
}

/// Position a borderless fullscreen overlay `NSWindow` directly onto the target display's exact
/// Cocoa frame (`setFrame:display:animate:`) so Retina backing scale factor (`2.0`) is preserved
/// without any cross-monitor logical-size scaling mismatch.
pub unsafe fn place_overlay_on_display(
    window: &Window,
    disp_x: i32,
    disp_y: i32,
    disp_w: usize,
    disp_h: usize,
) {
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type MsgRect = unsafe extern "C" fn(*mut c_void, *mut c_void) -> CocoaRect;
        type MsgSetFrame =
            unsafe extern "C" fn(*mut c_void, *mut c_void, CocoaRect, bool, bool);
        type MsgCount = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
        type MsgAtIndex =
            unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_rect: MsgRect = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_set_frame: MsgSetFrame = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_count: MsgCount = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_at_idx: MsgAtIndex = std::mem::transmute(objc_msgSend as *const c_void);

        let mut primary_h = disp_h as f64;
        let ns_screen_cls = objc_getClass(c"NSScreen".as_ptr());
        if !ns_screen_cls.is_null() {
            let screens = msg0(ns_screen_cls, sel_registerName(c"screens".as_ptr()));
            if !screens.is_null() {
                let count = msg_count(screens, sel_registerName(c"count".as_ptr()));
                if count > 0 {
                    // Index 0 in [NSScreen screens] is the primary display containing origin (0,0)
                    let primary = msg_at_idx(
                        screens,
                        sel_registerName(c"objectAtIndex:".as_ptr()),
                        0,
                    );
                    if !primary.is_null() {
                        let pf = msg_rect(primary, sel_registerName(c"frame".as_ptr()));
                        if pf.size.height > 0.0 {
                            primary_h = pf.size.height;
                        }
                    }
                }
            }
        }

        // Convert CoreGraphics top-left coordinates to Cocoa bottom-left coordinates
        let cocoa_x = disp_x as f64;
        let cocoa_y = primary_h - (disp_y as f64 + disp_h as f64);
        let rect = CocoaRect {
            origin: CocoaPoint {
                x: cocoa_x,
                y: cocoa_y,
            },
            size: CocoaSize {
                width: disp_w as f64,
                height: disp_h as f64,
            },
        };

        let cur = msg_rect(ns_win, sel_registerName(c"frame".as_ptr()));
        let needs_resize = (cur.origin.x - rect.origin.x).abs() > 0.5
            || (cur.origin.y - rect.origin.y).abs() > 0.5
            || (cur.size.width - rect.size.width).abs() > 0.5
            || (cur.size.height - rect.size.height).abs() > 0.5;
        if needs_resize {
            msg_set_frame(
                ns_win,
                sel_registerName(c"setFrame:display:animate:".as_ptr()),
                rect,
                false,
                false,
            );
        }
    }
    objc_autoreleasePoolPop(pool);
}

/// Position and resize a floating overlay `NSWindow` directly via Cocoa `[NSWindow setFrame:display:animate:]`
/// (converting CoreGraphics top-left coordinates to Cocoa bottom-left coordinates),
/// bypassing Winit's cross-monitor stale `scale_factor` conversion bug.
pub unsafe fn place_floating_window_rect(
    window: &Window,
    cg_x: f64,
    cg_y: f64,
    width: f64,
    height: f64,
) {
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type Msg0F64 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> f64;
        type Msg1F64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64);
        type MsgRect = unsafe extern "C" fn(*mut c_void, *mut c_void) -> CocoaRect;
        type Msg1Rect = unsafe extern "C" fn(*mut c_void, *mut c_void, CocoaRect);
        type MsgSetFrame =
            unsafe extern "C" fn(*mut c_void, *mut c_void, CocoaRect, bool, bool);
        type MsgCount = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
        type MsgAtIndex =
            unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg0_f64: Msg0F64 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_f64: Msg1F64 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_rect: MsgRect = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_rect: Msg1Rect = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_set_frame: MsgSetFrame = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_count: MsgCount = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_at_idx: MsgAtIndex = std::mem::transmute(objc_msgSend as *const c_void);

        let mut primary_h = 1080.0_f64;
        let ns_screen_cls = objc_getClass(c"NSScreen".as_ptr());
        if !ns_screen_cls.is_null() {
            let screens = msg0(ns_screen_cls, sel_registerName(c"screens".as_ptr()));
            if !screens.is_null() && msg_count(screens, sel_registerName(c"count".as_ptr())) > 0 {
                let primary = msg_at_idx(
                    screens,
                    sel_registerName(c"objectAtIndex:".as_ptr()),
                    0,
                );
                if !primary.is_null() {
                    let pf = msg_rect(primary, sel_registerName(c"frame".as_ptr()));
                    if pf.size.height > 0.0 {
                        primary_h = pf.size.height;
                    }
                }
            }
        }

        let cocoa_x = cg_x;
        let cocoa_y = primary_h - (cg_y + height);
        let rect = CocoaRect {
            origin: CocoaPoint {
                x: cocoa_x,
                y: cocoa_y,
            },
            size: CocoaSize { width, height },
        };

        let cur = msg_rect(ns_win, sel_registerName(c"frame".as_ptr()));
        let needs_update = (cur.origin.x - rect.origin.x).abs() > 0.5
            || (cur.origin.y - rect.origin.y).abs() > 0.5
            || (cur.size.width - rect.size.width).abs() > 0.5
            || (cur.size.height - rect.size.height).abs() > 0.5;
        if needs_update {
            msg_set_frame(
                ns_win,
                sel_registerName(c"setFrame:display:animate:".as_ptr()),
                rect,
                true,
                false,
            );
        }

        let content_view = msg0(ns_win, sel_registerName(c"contentView".as_ptr()));
        if !content_view.is_null() {
            let layer = msg0(content_view, sel_registerName(c"layer".as_ptr()));
            if !layer.is_null() {
                let bounds = msg_rect(content_view, sel_registerName(c"bounds".as_ptr()));
                msg1_rect(layer, sel_registerName(c"setFrame:".as_ptr()), bounds);
                let scale = msg0_f64(ns_win, sel_registerName(c"backingScaleFactor".as_ptr()));
                if scale > 0.5 {
                    msg1_f64(layer, sel_registerName(c"setContentsScale:".as_ptr()), scale);
                }
            }
        }
    }
    objc_autoreleasePoolPop(pool);
}

/// Compute the top Y offset below the macOS Menu Bar for a given CoreGraphics display rect
/// using `NSScreen.visibleFrame` (handling both Notch Retina displays and external monitors).
pub unsafe fn get_display_menubar_offset_y(
    disp_x: i32,
    disp_y: i32,
    disp_w: usize,
    disp_h: usize,
) -> f64 {
    let pool = objc_autoreleasePoolPush();
    let mut offset_y = 32.0_f64;

    type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type MsgRect = unsafe extern "C" fn(*mut c_void, *mut c_void) -> CocoaRect;
    type MsgCount = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
    type MsgAtIndex = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;

    let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_rect: MsgRect = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_count: MsgCount = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_at_idx: MsgAtIndex = std::mem::transmute(objc_msgSend as *const c_void);

    let ns_screen_cls = objc_getClass(c"NSScreen".as_ptr());
    if !ns_screen_cls.is_null() {
        let screens = msg0(ns_screen_cls, sel_registerName(c"screens".as_ptr()));
        if !screens.is_null() {
            let count = msg_count(screens, sel_registerName(c"count".as_ptr()));
            if count > 0 {
                let primary = msg_at_idx(
                    screens,
                    sel_registerName(c"objectAtIndex:".as_ptr()),
                    0,
                );
                if !primary.is_null() {
                    let pf = msg_rect(primary, sel_registerName(c"frame".as_ptr()));
                    let primary_h = pf.size.height;
                    let target_x = disp_x as f64;
                    let target_y = primary_h - (disp_y as f64 + disp_h as f64);
                    let mut matched_screen = std::ptr::null_mut();

                    for i in 0..count {
                        let s = msg_at_idx(
                            screens,
                            sel_registerName(c"objectAtIndex:".as_ptr()),
                            i,
                        );
                        if !s.is_null() {
                            let f = msg_rect(s, sel_registerName(c"frame".as_ptr()));
                            if (f.origin.x - target_x).abs() < 2.0
                                && (f.origin.y - target_y).abs() < 2.0
                                && (f.size.width - disp_w as f64).abs() < 2.0
                            {
                                matched_screen = s;
                                break;
                            }
                        }
                    }

                    if matched_screen.is_null() {
                        matched_screen =
                            msg0(ns_screen_cls, sel_registerName(c"mainScreen".as_ptr()));
                    }
                    if matched_screen.is_null() {
                        matched_screen = primary;
                    }
                    if !matched_screen.is_null() {
                        let f = msg_rect(matched_screen, sel_registerName(c"frame".as_ptr()));
                        let vf =
                            msg_rect(matched_screen, sel_registerName(c"visibleFrame".as_ptr()));
                        let top_inset = (f.origin.y + f.size.height)
                            - (vf.origin.y + vf.size.height);
                        offset_y = (top_inset + 4.0).clamp(28.0, 48.0);
                    }
                }
            }
        }
    }

    objc_autoreleasePoolPop(pool);
    offset_y
}

/// Prepare a screenshot overlay window on the target display while keeping it visually transparent (`alpha = 0.004`)
/// and mouse-passthrough (`ignoresMouseEvents = true`) so its `WKWebView` can decode and composite the new
/// screenshot onto its GPU `CAMetalLayer` before the window becomes visible (`alpha = 1.0`).
pub unsafe fn prepare_screenshot_window_hidden(
    window: &Window,
    disp_x: i32,
    disp_y: i32,
    disp_w: usize,
    disp_h: usize,
) {
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
        type Msg1Isize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize);
        type Msg1F64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64);

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_isize: Msg1Isize = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_f64: Msg1F64 = std::mem::transmute(objc_msgSend as *const c_void);

        promote_to_nonactivating_overlay_panel(ns_win);
        msg1_bool(
            ns_win,
            sel_registerName(c"setRestorable:".as_ptr()),
            false,
        );
        msg1_bool(
            ns_win,
            sel_registerName(c"setHasShadow:".as_ptr()),
            false,
        );
        msg1_bool(
            ns_win,
            sel_registerName(c"setHidesOnDeactivate:".as_ptr()),
            false,
        );
        // NSWindowAnimationBehaviorNone = 2
        msg1_isize(
            ns_win,
            sel_registerName(c"setAnimationBehavior:".as_ptr()),
            2,
        );
        msg1_bool(
            ns_win,
            sel_registerName(c"setIgnoresMouseEvents:".as_ptr()),
            false,
        );
        msg1_bool(
            ns_win,
            sel_registerName(c"setAcceptsMouseMovedEvents:".as_ptr()),
            true,
        );
        // MoveToActiveSpace | Transient | FullScreenAuxiliary (266)
        msg1_isize(
            ns_win,
            sel_registerName(c"setCollectionBehavior:".as_ptr()),
            OVERLAY_FULLSCREEN_COLLECTION_BEHAVIOR,
        );
        // 0.004 < 1/255 is completely invisible on screen, while keeping WindowServer occlusion
        // state visible at target level so WKWebView renders requestAnimationFrame + CAMetalLayer immediately.
        msg1_f64(ns_win, sel_registerName(c"setAlphaValue:".as_ptr()), 0.004);
        msg1_isize(
            ns_win,
            sel_registerName(c"setLevel:".as_ptr()),
            OVERLAY_SCREENSHOT_WINDOW_LEVEL,
        );

        place_overlay_on_display(window, disp_x, disp_y, disp_w, disp_h);
        enable_overlay_accepts_first_mouse(window);
        let _ = msg0(ns_win, sel_registerName(c"orderFrontRegardless".as_ptr()));
    }
    objc_autoreleasePoolPop(pool);
}

/// Atomically reveal an already-positioned and GPU-composited screenshot overlay window (`alpha = 1.0`).
pub unsafe fn reveal_screenshot_window(window: &Window, make_key: bool) {
    enable_overlay_accepts_first_mouse(window);
    let pool = objc_autoreleasePoolPush();
    type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
    type Msg1Isize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize);
    type Msg1F64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64);
    type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);

    let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_isize: Msg1Isize = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_f64: Msg1F64 = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);

    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        promote_to_nonactivating_overlay_panel(ns_win);
        msg1_bool(
            ns_win,
            sel_registerName(c"setHidesOnDeactivate:".as_ptr()),
            false,
        );
        msg1_isize(
            ns_win,
            sel_registerName(c"setAnimationBehavior:".as_ptr()),
            2,
        );
        msg1_isize(
            ns_win,
            sel_registerName(c"setCollectionBehavior:".as_ptr()),
            OVERLAY_FULLSCREEN_COLLECTION_BEHAVIOR,
        );
        msg1_isize(
            ns_win,
            sel_registerName(c"setLevel:".as_ptr()),
            OVERLAY_SCREENSHOT_WINDOW_LEVEL,
        );
        msg1_bool(
            ns_win,
            sel_registerName(c"setIgnoresMouseEvents:".as_ptr()),
            false,
        );
        msg1_bool(
            ns_win,
            sel_registerName(c"setAcceptsMouseMovedEvents:".as_ptr()),
            true,
        );
        msg1_f64(ns_win, sel_registerName(c"setAlphaValue:".as_ptr()), 1.0);
        let _ = msg0(ns_win, sel_registerName(c"orderFrontRegardless".as_ptr()));

        if make_key {
            let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
            if !ns_app_cls.is_null() {
                let ns_app = msg0(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
                if !ns_app.is_null() {
                    msg1_bool(
                        ns_app,
                        sel_registerName(c"activateIgnoringOtherApps:".as_ptr()),
                        true,
                    );
                }
            }
            msg1_ptr(
                ns_win,
                sel_registerName(c"makeKeyAndOrderFront:".as_ptr()),
                std::ptr::null_mut(),
            );
            let content_view = msg0(ns_win, sel_registerName(c"contentView".as_ptr()));
            if !content_view.is_null() {
                type Msg1PtrRetBool =
                    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> bool;
                let msg1_ret_bool: Msg1PtrRetBool =
                    std::mem::transmute(objc_msgSend as *const c_void);
                let _ = msg1_ret_bool(
                    ns_win,
                    sel_registerName(c"makeFirstResponder:".as_ptr()),
                    content_view,
                );
            }
        }
    }
    objc_autoreleasePoolPop(pool);
}

/// When closing the screenshot overlay, if another application was frontmost before the screenshot began,
/// keep `main_window` ordered behind and restore active focus to that previous application so `main_window`
/// never unexpectedly pops in front of the user's workspace.
pub unsafe fn restore_previous_frontmost_app(
    main_window: &Window,
    prev_pid: i32,
) {
    let my_pid = std::process::id() as i32;
    if prev_pid <= 0 || prev_pid == my_pid {
        return;
    }
    let pool = objc_autoreleasePoolPush();
    type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
    type MsgPid = unsafe extern "C" fn(*mut c_void, *mut c_void, i32) -> *mut c_void;
    type MsgAct = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> bool;

    let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_pid: MsgPid = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_act: MsgAct = std::mem::transmute(objc_msgSend as *const c_void);

    if main_window.is_visible().unwrap_or(false) {
        let main_ns = get_ns_window(main_window);
        if !main_ns.is_null() {
            msg1_ptr(
                main_ns,
                sel_registerName(c"orderBack:".as_ptr()),
                std::ptr::null_mut(),
            );
        }
    }

    let cls = objc_getClass(c"NSRunningApplication".as_ptr());
    if !cls.is_null() {
        let app = msg_pid(
            cls,
            sel_registerName(c"runningApplicationWithProcessIdentifier:".as_ptr()),
            prev_pid,
        );
        if !app.is_null() {
            // NSApplicationActivateIgnoringOtherApps = 1 << 1 (2)
            let _ = msg_act(app, sel_registerName(c"activateWithOptions:".as_ptr()), 2);
        }
    }
    objc_autoreleasePoolPop(pool);
}

/// Activate the macOS application and optionally raise an overlay NSWindow above the Menu Bar & Dock
pub unsafe fn focus_and_elevate_macos_window(
    window: &Window,
    above_menubar: bool,
    make_key: bool,
) {
    let pool = objc_autoreleasePoolPush();
    type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
    type Msg1Isize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize);
    type Msg1F64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64);
    type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);

    let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_isize: Msg1Isize = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_f64: Msg1F64 = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);

    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        promote_to_nonactivating_overlay_panel(ns_win);
        msg1_bool(
            ns_win,
            sel_registerName(c"setRestorable:".as_ptr()),
            false,
        );
        msg1_bool(
            ns_win,
            sel_registerName(c"setHidesOnDeactivate:".as_ptr()),
            false,
        );
        msg1_isize(
            ns_win,
            sel_registerName(c"setCollectionBehavior:".as_ptr()),
            OVERLAY_FULLSCREEN_COLLECTION_BEHAVIOR,
        );
        msg1_bool(
            ns_win,
            sel_registerName(c"setIgnoresMouseEvents:".as_ptr()),
            false,
        );
        msg1_f64(ns_win, sel_registerName(c"setAlphaValue:".as_ptr()), 1.0);
        let level = if above_menubar {
            OVERLAY_SCREENSHOT_WINDOW_LEVEL
        } else {
            OVERLAY_POPUP_WINDOW_LEVEL
        };
        msg1_isize(ns_win, sel_registerName(c"setLevel:".as_ptr()), level);
        msg1_bool(
            ns_win,
            sel_registerName(c"setAcceptsMouseMovedEvents:".as_ptr()),
            true,
        );
        let _ = msg0(ns_win, sel_registerName(c"orderFrontRegardless".as_ptr()));
        if make_key {
            if above_menubar {
                let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
                if !ns_app_cls.is_null() {
                    let ns_app = msg0(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
                    if !ns_app.is_null() {
                        msg1_bool(
                            ns_app,
                            sel_registerName(c"activateIgnoringOtherApps:".as_ptr()),
                            true,
                        );
                    }
                }
            }
            msg1_ptr(
                ns_win,
                sel_registerName(c"makeKeyAndOrderFront:".as_ptr()),
                std::ptr::null_mut(),
            );
            if above_menubar {
                let content_view = msg0(ns_win, sel_registerName(c"contentView".as_ptr()));
                if !content_view.is_null() {
                    type Msg1PtrRetBool =
                        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> bool;
                    let msg1_ret_bool: Msg1PtrRetBool =
                        std::mem::transmute(objc_msgSend as *const c_void);
                    let _ = msg1_ret_bool(
                        ns_win,
                        sel_registerName(c"makeFirstResponder:".as_ptr()),
                        content_view,
                    );
                }
            }
        }
    }

    objc_autoreleasePoolPop(pool);
}

/// Directly snap a `tao::window::Window` using Cocoa `[NSWindow setFrame:display:animate:]`
/// so snapping works reliably even when our own app window is frontmost (or before Accessibility is granted).
pub unsafe fn snap_nswindow_directly(window: &Window, layout: &str) {
    static LAST_OWN_WINDOW_FRAME: std::sync::OnceLock<std::sync::Mutex<Option<CocoaRect>>> =
        std::sync::OnceLock::new();
    static LAST_OWN_WINDOW_SNAP: std::sync::OnceLock<
        std::sync::Mutex<Option<(usize, String, (f64, f64, f64, f64))>>,
    > = std::sync::OnceLock::new();
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type MsgRect = unsafe extern "C" fn(*mut c_void, *mut c_void) -> CocoaRect;
        type MsgSetFrame =
            unsafe extern "C" fn(*mut c_void, *mut c_void, CocoaRect, bool, bool);
        type MsgCount = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
        type MsgAtIndex =
            unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_rect: MsgRect = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_set_frame: MsgSetFrame = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_count: MsgCount = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_at_idx: MsgAtIndex = std::mem::transmute(objc_msgSend as *const c_void);

        let frame_store = LAST_OWN_WINDOW_FRAME.get_or_init(|| std::sync::Mutex::new(None));
        let snap_store = LAST_OWN_WINDOW_SNAP.get_or_init(|| std::sync::Mutex::new(None));
        if layout == "restore" {
            *snap_store.lock().unwrap() = None;
            if let Some(prev) = frame_store.lock().unwrap().take() {
                msg_set_frame(
                    ns_win,
                    sel_registerName(c"setFrame:display:animate:".as_ptr()),
                    prev,
                    true,
                    true,
                );
            }
            objc_autoreleasePoolPop(pool);
            return;
        }
        let cur_frame = msg_rect(ns_win, sel_registerName(c"frame".as_ptr()));
        if cur_frame.size.width > 100.0 && cur_frame.size.height > 100.0 {
            *frame_store.lock().unwrap() = Some(cur_frame);
        }

        if (layout == "left_half" || layout == "right_half")
            && !core_window::was_recent_window_drag_within_ms(250)
        {
            let primary_h = core_window::primary_display_height();
            let cur_cg = (
                cur_frame.origin.x,
                primary_h - (cur_frame.origin.y + cur_frame.size.height),
                cur_frame.size.width,
                cur_frame.size.height,
            );
            let visible = core_window::get_all_display_visible_bounds();
            let prev_snap = snap_store.lock().unwrap().clone();
            let res = core_window::compute_snap_for_window_on_visible_displays(
                &visible,
                layout,
                cur_cg,
                true,
                prev_snap.as_ref().map(|(i, l, r)| (*i, l.as_str(), *r)),
            );
            let target = CocoaRect {
                origin: CocoaPoint {
                    x: res.x,
                    y: primary_h - (res.y + res.h),
                },
                size: CocoaSize {
                    width: res.w,
                    height: res.h,
                },
            };
            msg_set_frame(
                ns_win,
                sel_registerName(c"setFrame:display:animate:".as_ptr()),
                target,
                true,
                true,
            );
            let after = msg_rect(ns_win, sel_registerName(c"frame".as_ptr()));
            let after_cg = (
                after.origin.x,
                primary_h - (after.origin.y + after.size.height),
                after.size.width,
                after.size.height,
            );
            *snap_store.lock().unwrap() = Some((
                res.display_idx,
                res.effective_layout.to_string(),
                after_cg,
            ));
            objc_autoreleasePoolPop(pool);
            return;
        }

        *snap_store.lock().unwrap() = None;

        let mut screen = msg0(ns_win, sel_registerName(c"screen".as_ptr()));
        let ns_screen_cls = objc_getClass(c"NSScreen".as_ptr());
        if layout != "next_display" && layout != "restore" && !ns_screen_cls.is_null() {
            let ns_ev_cls = objc_getClass(c"NSEvent".as_ptr());
            let screens = msg0(ns_screen_cls, sel_registerName(c"screens".as_ptr()));
            if !ns_ev_cls.is_null() && !screens.is_null() {
                type MsgPt = unsafe extern "C" fn(*mut c_void, *mut c_void) -> CocoaPoint;
                let msg_pt: MsgPt = std::mem::transmute(objc_msgSend as *const c_void);
                let mouse_pt = msg_pt(ns_ev_cls, sel_registerName(c"mouseLocation".as_ptr()));
                let count = msg_count(screens, sel_registerName(c"count".as_ptr()));
                let sel_frame = sel_registerName(c"frame".as_ptr());
                for idx in 0..count {
                    let s = msg_at_idx(screens, sel_registerName(c"objectAtIndex:".as_ptr()), idx);
                    if !s.is_null() {
                        let fr = msg_rect(s, sel_frame);
                        if mouse_pt.x >= fr.origin.x
                            && mouse_pt.x < fr.origin.x + fr.size.width
                            && mouse_pt.y >= fr.origin.y
                            && mouse_pt.y < fr.origin.y + fr.size.height
                        {
                            screen = s;
                            break;
                        }
                    }
                }
            }
        }
        if screen.is_null() && !ns_screen_cls.is_null() {
            screen = msg0(ns_screen_cls, sel_registerName(c"mainScreen".as_ptr()));
        }
        if !screen.is_null() {
            if layout == "next_display" && !ns_screen_cls.is_null() {
                let screens = msg0(ns_screen_cls, sel_registerName(c"screens".as_ptr()));
                if !screens.is_null() {
                    let count = msg_count(screens, sel_registerName(c"count".as_ptr()));
                    if count > 1 {
                        let mut cur_idx = 0usize;
                        for idx in 0..count {
                            let s = msg_at_idx(
                                screens,
                                sel_registerName(c"objectAtIndex:".as_ptr()),
                                idx,
                            );
                            if s == screen {
                                cur_idx = idx;
                                break;
                            }
                        }
                        let next_screen = msg_at_idx(
                            screens,
                            sel_registerName(c"objectAtIndex:".as_ptr()),
                            (cur_idx + 1) % count,
                        );
                        if !next_screen.is_null() {
                            screen = next_screen;
                        }
                    }
                }
            }

            let vf = msg_rect(screen, sel_registerName(c"visibleFrame".as_ptr()));
            let sx = vf.origin.x;
            let sy = vf.origin.y;
            let sw = vf.size.width;
            let sh = vf.size.height;

            // Note: Cocoa NSWindow coordinates have origin (0,0) at the BOTTOM-LEFT of the primary screen!
            let target = match layout {
                "left_half" => CocoaRect {
                    origin: CocoaPoint { x: sx, y: sy },
                    size: CocoaSize {
                        width: sw / 2.0,
                        height: sh,
                    },
                },
                "right_half" => CocoaRect {
                    origin: CocoaPoint {
                        x: sx + sw / 2.0,
                        y: sy,
                    },
                    size: CocoaSize {
                        width: sw / 2.0,
                        height: sh,
                    },
                },
                "top_half" => CocoaRect {
                    origin: CocoaPoint {
                        x: sx,
                        y: sy + sh / 2.0,
                    },
                    size: CocoaSize {
                        width: sw,
                        height: sh / 2.0,
                    },
                },
                "bottom_half" => CocoaRect {
                    origin: CocoaPoint { x: sx, y: sy },
                    size: CocoaSize {
                        width: sw,
                        height: sh / 2.0,
                    },
                },
                "top_left" => CocoaRect {
                    origin: CocoaPoint {
                        x: sx,
                        y: sy + sh / 2.0,
                    },
                    size: CocoaSize {
                        width: sw / 2.0,
                        height: sh / 2.0,
                    },
                },
                "top_right" => CocoaRect {
                    origin: CocoaPoint {
                        x: sx + sw / 2.0,
                        y: sy + sh / 2.0,
                    },
                    size: CocoaSize {
                        width: sw / 2.0,
                        height: sh / 2.0,
                    },
                },
                "bottom_left" => CocoaRect {
                    origin: CocoaPoint { x: sx, y: sy },
                    size: CocoaSize {
                        width: sw / 2.0,
                        height: sh / 2.0,
                    },
                },
                "bottom_right" => CocoaRect {
                    origin: CocoaPoint {
                        x: sx + sw / 2.0,
                        y: sy,
                    },
                    size: CocoaSize {
                        width: sw / 2.0,
                        height: sh / 2.0,
                    },
                },
                "first_third" => CocoaRect {
                    origin: CocoaPoint { x: sx, y: sy },
                    size: CocoaSize {
                        width: sw / 3.0,
                        height: sh,
                    },
                },
                "center_third" => CocoaRect {
                    origin: CocoaPoint {
                        x: sx + sw / 3.0,
                        y: sy,
                    },
                    size: CocoaSize {
                        width: sw / 3.0,
                        height: sh,
                    },
                },
                "last_third" | "one_third_right" => CocoaRect {
                    origin: CocoaPoint {
                        x: sx + (sw * 2.0 / 3.0),
                        y: sy,
                    },
                    size: CocoaSize {
                        width: sw / 3.0,
                        height: sh,
                    },
                },
                "first_two_thirds" | "two_thirds_left" => CocoaRect {
                    origin: CocoaPoint { x: sx, y: sy },
                    size: CocoaSize {
                        width: sw * 2.0 / 3.0,
                        height: sh,
                    },
                },
                "last_two_thirds" => CocoaRect {
                    origin: CocoaPoint {
                        x: sx + sw / 3.0,
                        y: sy,
                    },
                    size: CocoaSize {
                        width: sw * 2.0 / 3.0,
                        height: sh,
                    },
                },
                "center" => {
                    let w = (sw * 0.75).round();
                    CocoaRect {
                        origin: CocoaPoint {
                            x: sx + ((sw - w) / 2.0).round(),
                            y: sy,
                        },
                        size: CocoaSize {
                            width: w,
                            height: sh,
                        },
                    }
                }
                "maximize" => CocoaRect {
                    origin: CocoaPoint { x: sx, y: sy },
                    size: CocoaSize {
                        width: sw,
                        height: sh,
                    },
                },
                _ => {
                    let w = (sw * 0.75).round();
                    CocoaRect {
                        origin: CocoaPoint {
                            x: sx + ((sw - w) / 2.0).round(),
                            y: sy,
                        },
                        size: CocoaSize {
                            width: w,
                            height: sh,
                        },
                    }
                }
            };

            msg_set_frame(
                ns_win,
                sel_registerName(c"setFrame:display:animate:".as_ptr()),
                target,
                true,
                true,
            );
        }
    }
    objc_autoreleasePoolPop(pool);
}

static EDGE_PREVIEW_WIN: std::sync::atomic::AtomicPtr<c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());
static EDGE_PREVIEW_HUD_VIEW: std::sync::atomic::AtomicPtr<c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());
static EDGE_PREVIEW_SCR_LAYER: std::sync::atomic::AtomicPtr<c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());
static EDGE_PREVIEW_ZONE_LAYER: std::sync::atomic::AtomicPtr<c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());
static EDGE_PREVIEW_LABEL: std::sync::atomic::AtomicPtr<c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

fn edge_snap_layout_preview_label(layout: &str) -> &'static str {
    match layout {
        "left_half" => crate::i18n::t("edge_snap.left_half"),
        "right_half" => crate::i18n::t("edge_snap.right_half"),
        "top_half" => crate::i18n::t("edge_snap.top_half"),
        "bottom_half" => crate::i18n::t("edge_snap.bottom_half"),
        "top_left" => crate::i18n::t("edge_snap.top_left"),
        "top_right" => crate::i18n::t("edge_snap.top_right"),
        "bottom_left" => crate::i18n::t("edge_snap.bottom_left"),
        "bottom_right" => crate::i18n::t("edge_snap.bottom_right"),
        "maximize" => crate::i18n::t("edge_snap.maximize"),
        _ => crate::i18n::t("edge_snap.snap_window"),
    }
}

/// Show or update a translucent native Cocoa ghost snap preview frame + wireframe split diagram on Screen.
/// Uses 0 MB Metal/wgpu VRAM and never steals focus (`ignoresMouseEvents = YES`).
pub unsafe fn show_edge_snap_preview_window(x: f64, y: f64, w: f64, h: f64, layout: &str) {
    #[link(name = "QuartzCore", kind = "framework")]
    extern "C" {
        fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
        fn CGColorSpaceRelease(space: *mut c_void);
        fn CGColorCreate(space: *const c_void, components: *const f64) -> *mut c_void;
        fn CGColorRelease(color: *mut c_void);
    }

    let pool = objc_autoreleasePoolPush();
    let pad = 6.0;
    let pw = (w - pad * 2.0).max(80.0);
    let ph = (h - pad * 2.0).max(60.0);
    let primary_h = core_window::primary_display_height();
    let cocoa_rect = CocoaRect {
        origin: CocoaPoint {
            x: x + pad,
            y: primary_h - ((y + pad) + ph),
        },
        size: CocoaSize {
            width: pw,
            height: ph,
        },
    };

    type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
    type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
    type Msg1Isize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize);
    type Msg1Usize = unsafe extern "C" fn(*mut c_void, *mut c_void, usize);
    type Msg1F64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64);
    type MsgInitWin = unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        CocoaRect,
        usize,
        usize,
        bool,
    ) -> *mut c_void;
    type MsgInitRect = unsafe extern "C" fn(*mut c_void, *mut c_void, CocoaRect) -> *mut c_void;
    type MsgSetFrame = unsafe extern "C" fn(*mut c_void, *mut c_void, CocoaRect, bool, bool);
    type MsgSetRect = unsafe extern "C" fn(*mut c_void, *mut c_void, CocoaRect);
    type MsgFont = unsafe extern "C" fn(*mut c_void, *mut c_void, f64) -> *mut c_void;
    type MsgStr = unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void;

    let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_isize: Msg1Isize = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_usize: Msg1Usize = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_f64: Msg1F64 = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_init_win: MsgInitWin = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_init_rect: MsgInitRect = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_set_frame: MsgSetFrame = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_set_rect: MsgSetRect = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_font: MsgFont = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_str: MsgStr = std::mem::transmute(objc_msgSend as *const c_void);

    let ca_tx_cls = objc_getClass(c"CATransaction".as_ptr());
    if !ca_tx_cls.is_null() {
        msg0(ca_tx_cls, sel_registerName(c"begin".as_ptr()));
        msg1_bool(
            ca_tx_cls,
            sel_registerName(c"setDisableActions:".as_ptr()),
            true,
        );
    }

    let color_space = CGColorSpaceCreateDeviceRGB();
    let mut win = EDGE_PREVIEW_WIN.load(std::sync::atomic::Ordering::Relaxed);
    if win.is_null() {
        let ns_win_cls = objc_getClass(c"NSWindow".as_ptr());
        let ns_color_cls = objc_getClass(c"NSColor".as_ptr());
        let ns_view_cls = objc_getClass(c"NSView".as_ptr());
        let ca_layer_cls = objc_getClass(c"CALayer".as_ptr());
        let ns_tf_cls = objc_getClass(c"NSTextField".as_ptr());
        let ns_font_cls = objc_getClass(c"NSFont".as_ptr());

        if !ns_win_cls.is_null() && !ns_view_cls.is_null() && !ca_layer_cls.is_null() {
            let alloc_win = msg0(ns_win_cls, sel_registerName(c"alloc".as_ptr()));
            win = msg_init_win(
                alloc_win,
                sel_registerName(c"initWithContentRect:styleMask:backing:defer:".as_ptr()),
                cocoa_rect,
                0, // NSWindowStyleMaskBorderless
                2, // NSBackingStoreBuffered
                false,
            );
            if !win.is_null() {
                msg1_bool(
                    win,
                    sel_registerName(c"setReleasedWhenClosed:".as_ptr()),
                    false,
                );
                msg1_bool(win, sel_registerName(c"setOpaque:".as_ptr()), false);
                msg1_bool(win, sel_registerName(c"setHasShadow:".as_ptr()), false);
                msg1_bool(
                    win,
                    sel_registerName(c"setIgnoresMouseEvents:".as_ptr()),
                    true,
                );
                msg1_isize(win, sel_registerName(c"setLevel:".as_ptr()), 25);
                msg1_usize(
                    win,
                    sel_registerName(c"setCollectionBehavior:".as_ptr()),
                    (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8),
                );
                if !ns_color_cls.is_null() {
                    let clear_c = msg0(ns_color_cls, sel_registerName(c"clearColor".as_ptr()));
                    if !clear_c.is_null() {
                        msg1_ptr(
                            win,
                            sel_registerName(c"setBackgroundColor:".as_ptr()),
                            clear_c,
                        );
                    }
                }

                let cv = msg0(win, sel_registerName(c"contentView".as_ptr()));
                if !cv.is_null() {
                    msg1_bool(cv, sel_registerName(c"setWantsLayer:".as_ptr()), true);
                    let root_layer = msg0(cv, sel_registerName(c"layer".as_ptr()));
                    if !root_layer.is_null() && !color_space.is_null() {
                        msg1_f64(
                            root_layer,
                            sel_registerName(c"setCornerRadius:".as_ptr()),
                            14.0,
                        );
                        msg1_f64(
                            root_layer,
                            sel_registerName(c"setBorderWidth:".as_ptr()),
                            2.5,
                        );
                        let bg_comp: [f64; 4] = [0.231, 0.510, 0.965, 0.20];
                        let bd_comp: [f64; 4] = [0.376, 0.647, 0.980, 0.92];
                        let bg_cg = CGColorCreate(color_space, bg_comp.as_ptr());
                        let bd_cg = CGColorCreate(color_space, bd_comp.as_ptr());
                        if !bg_cg.is_null() {
                            msg1_ptr(
                                root_layer,
                                sel_registerName(c"setBackgroundColor:".as_ptr()),
                                bg_cg,
                            );
                            CGColorRelease(bg_cg);
                        }
                        if !bd_cg.is_null() {
                            msg1_ptr(
                                root_layer,
                                sel_registerName(c"setBorderColor:".as_ptr()),
                                bd_cg,
                            );
                            CGColorRelease(bd_cg);
                        }
                    }

                    // Centered dark HUD card with mini screen wireframe + zone highlight + caption
                    let hud_rect = CocoaRect {
                        origin: CocoaPoint { x: 0.0, y: 0.0 },
                        size: CocoaSize {
                            width: 244.0,
                            height: 106.0,
                        },
                    };
                    let hud_alloc = msg0(ns_view_cls, sel_registerName(c"alloc".as_ptr()));
                    let hud_view =
                        msg_init_rect(hud_alloc, sel_registerName(c"initWithFrame:".as_ptr()), hud_rect);
                    if !hud_view.is_null() {
                        msg1_bool(
                            hud_view,
                            sel_registerName(c"setWantsLayer:".as_ptr()),
                            true,
                        );
                        let hud_layer = msg0(hud_view, sel_registerName(c"layer".as_ptr()));
                        if !hud_layer.is_null() && !color_space.is_null() {
                            msg1_f64(
                                hud_layer,
                                sel_registerName(c"setCornerRadius:".as_ptr()),
                                14.0,
                            );
                            msg1_f64(
                                hud_layer,
                                sel_registerName(c"setBorderWidth:".as_ptr()),
                                1.2,
                            );
                            let h_bg: [f64; 4] = [0.059, 0.090, 0.165, 0.90];
                            let h_bd: [f64; 4] = [0.376, 0.647, 0.980, 0.72];
                            let h_bg_cg = CGColorCreate(color_space, h_bg.as_ptr());
                            let h_bd_cg = CGColorCreate(color_space, h_bd.as_ptr());
                            if !h_bg_cg.is_null() {
                                msg1_ptr(
                                    hud_layer,
                                    sel_registerName(c"setBackgroundColor:".as_ptr()),
                                    h_bg_cg,
                                );
                                CGColorRelease(h_bg_cg);
                            }
                            if !h_bd_cg.is_null() {
                                msg1_ptr(
                                    hud_layer,
                                    sel_registerName(c"setBorderColor:".as_ptr()),
                                    h_bd_cg,
                                );
                                CGColorRelease(h_bd_cg);
                            }

                            // Mini screen wireframe (representing full monitor)
                            let scr_layer =
                                msg0(ca_layer_cls, sel_registerName(c"layer".as_ptr()));
                            if !scr_layer.is_null() {
                                msg1_f64(
                                    scr_layer,
                                    sel_registerName(c"setCornerRadius:".as_ptr()),
                                    6.0,
                                );
                                msg1_f64(
                                    scr_layer,
                                    sel_registerName(c"setBorderWidth:".as_ptr()),
                                    1.2,
                                );
                                let s_bg: [f64; 4] = [0.118, 0.161, 0.231, 0.95];
                                let s_bd: [f64; 4] = [0.580, 0.639, 0.722, 0.55];
                                let s_bg_cg = CGColorCreate(color_space, s_bg.as_ptr());
                                let s_bd_cg = CGColorCreate(color_space, s_bd.as_ptr());
                                if !s_bg_cg.is_null() {
                                    msg1_ptr(
                                        scr_layer,
                                        sel_registerName(c"setBackgroundColor:".as_ptr()),
                                        s_bg_cg,
                                    );
                                    CGColorRelease(s_bg_cg);
                                }
                                if !s_bd_cg.is_null() {
                                    msg1_ptr(
                                        scr_layer,
                                        sel_registerName(c"setBorderColor:".as_ptr()),
                                        s_bd_cg,
                                    );
                                    CGColorRelease(s_bd_cg);
                                }

                                let zone_layer =
                                    msg0(ca_layer_cls, sel_registerName(c"layer".as_ptr()));
                                if !zone_layer.is_null() {
                                    msg1_f64(
                                        zone_layer,
                                        sel_registerName(c"setCornerRadius:".as_ptr()),
                                        4.0,
                                    );
                                    let z_bg: [f64; 4] = [0.231, 0.510, 0.965, 0.92];
                                    let z_bg_cg = CGColorCreate(color_space, z_bg.as_ptr());
                                    if !z_bg_cg.is_null() {
                                        msg1_ptr(
                                            zone_layer,
                                            sel_registerName(c"setBackgroundColor:".as_ptr()),
                                            z_bg_cg,
                                        );
                                        CGColorRelease(z_bg_cg);
                                    }
                                    msg1_ptr(
                                        scr_layer,
                                        sel_registerName(c"addSublayer:".as_ptr()),
                                        zone_layer,
                                    );
                                    EDGE_PREVIEW_ZONE_LAYER
                                        .store(zone_layer, std::sync::atomic::Ordering::Relaxed);
                                }

                                msg1_ptr(
                                    hud_layer,
                                    sel_registerName(c"addSublayer:".as_ptr()),
                                    scr_layer,
                                );
                                EDGE_PREVIEW_SCR_LAYER
                                    .store(scr_layer, std::sync::atomic::Ordering::Relaxed);
                            }
                        }

                        if !ns_tf_cls.is_null() {
                            let tf_alloc = msg0(ns_tf_cls, sel_registerName(c"alloc".as_ptr()));
                            let tf = msg_init_rect(
                                tf_alloc,
                                sel_registerName(c"initWithFrame:".as_ptr()),
                                CocoaRect {
                                    origin: CocoaPoint { x: 8.0, y: 11.0 },
                                    size: CocoaSize {
                                        width: 228.0,
                                        height: 22.0,
                                    },
                                },
                            );
                            if !tf.is_null() {
                                msg1_bool(tf, sel_registerName(c"setBezeled:".as_ptr()), false);
                                msg1_bool(
                                    tf,
                                    sel_registerName(c"setDrawsBackground:".as_ptr()),
                                    false,
                                );
                                msg1_bool(tf, sel_registerName(c"setEditable:".as_ptr()), false);
                                msg1_bool(tf, sel_registerName(c"setSelectable:".as_ptr()), false);
                                msg1_usize(tf, sel_registerName(c"setAlignment:".as_ptr()), 1); // NSTextAlignmentCenter
                                if !ns_color_cls.is_null() {
                                    let white =
                                        msg0(ns_color_cls, sel_registerName(c"whiteColor".as_ptr()));
                                    if !white.is_null() {
                                        msg1_ptr(
                                            tf,
                                            sel_registerName(c"setTextColor:".as_ptr()),
                                            white,
                                        );
                                    }
                                }
                                if !ns_font_cls.is_null() {
                                    let font = msg_font(
                                        ns_font_cls,
                                        sel_registerName(c"boldSystemFontOfSize:".as_ptr()),
                                        13.5,
                                    );
                                    if !font.is_null() {
                                        msg1_ptr(
                                            tf,
                                            sel_registerName(c"setFont:".as_ptr()),
                                            font,
                                        );
                                    }
                                }
                                msg1_ptr(hud_view, sel_registerName(c"addSubview:".as_ptr()), tf);
                                EDGE_PREVIEW_LABEL.store(tf, std::sync::atomic::Ordering::Relaxed);
                            }
                        }

                        msg1_ptr(cv, sel_registerName(c"addSubview:".as_ptr()), hud_view);
                        EDGE_PREVIEW_HUD_VIEW
                            .store(hud_view, std::sync::atomic::Ordering::Relaxed);
                    }
                }
                EDGE_PREVIEW_WIN.store(win, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }

    if !color_space.is_null() {
        CGColorSpaceRelease(color_space);
    }

    if !win.is_null() {
        msg_set_frame(
            win,
            sel_registerName(c"setFrame:display:animate:".as_ptr()),
            cocoa_rect,
            true,
            false,
        );

        let hud_view = EDGE_PREVIEW_HUD_VIEW.load(std::sync::atomic::Ordering::Relaxed);
        let scr_layer = EDGE_PREVIEW_SCR_LAYER.load(std::sync::atomic::Ordering::Relaxed);
        let zone_layer = EDGE_PREVIEW_ZONE_LAYER.load(std::sync::atomic::Ordering::Relaxed);
        let label = EDGE_PREVIEW_LABEL.load(std::sync::atomic::Ordering::Relaxed);

        if !hud_view.is_null() {
            let hud_w = 244.0_f64.min((pw - 16.0).max(160.0));
            let hud_h = 106.0_f64.min((ph - 16.0).max(84.0));
            let hud_x = ((pw - hud_w) * 0.5).max(8.0);
            let hud_y = ((ph - hud_h) * 0.5).max(8.0);
            msg_set_rect(
                hud_view,
                sel_registerName(c"setFrame:".as_ptr()),
                CocoaRect {
                    origin: CocoaPoint { x: hud_x, y: hud_y },
                    size: CocoaSize {
                        width: hud_w,
                        height: hud_h,
                    },
                },
            );

            let scr_w = 92.0;
            let scr_h = 54.0;
            if !scr_layer.is_null() {
                msg_set_rect(
                    scr_layer,
                    sel_registerName(c"setFrame:".as_ptr()),
                    CocoaRect {
                        origin: CocoaPoint {
                            x: (hud_w - scr_w) * 0.5,
                            y: (hud_h - scr_h - 12.0).max(28.0),
                        },
                        size: CocoaSize {
                            width: scr_w,
                            height: scr_h,
                        },
                    },
                );
            }
            if !zone_layer.is_null() {
                let zp = 3.0;
                let zw = scr_w - zp * 2.0;
                let zh = scr_h - zp * 2.0;
                let z_rect = match layout {
                    "left_half" => CocoaRect {
                        origin: CocoaPoint { x: zp, y: zp },
                        size: CocoaSize {
                            width: zw * 0.5 - 1.0,
                            height: zh,
                        },
                    },
                    "right_half" => CocoaRect {
                        origin: CocoaPoint {
                            x: zp + zw * 0.5 + 1.0,
                            y: zp,
                        },
                        size: CocoaSize {
                            width: zw * 0.5 - 1.0,
                            height: zh,
                        },
                    },
                    "top_half" => CocoaRect {
                        origin: CocoaPoint {
                            x: zp,
                            y: zp + zh * 0.5 + 1.0,
                        },
                        size: CocoaSize {
                            width: zw,
                            height: zh * 0.5 - 1.0,
                        },
                    },
                    "bottom_half" => CocoaRect {
                        origin: CocoaPoint { x: zp, y: zp },
                        size: CocoaSize {
                            width: zw,
                            height: zh * 0.5 - 1.0,
                        },
                    },
                    "top_left" => CocoaRect {
                        origin: CocoaPoint {
                            x: zp,
                            y: zp + zh * 0.5 + 1.0,
                        },
                        size: CocoaSize {
                            width: zw * 0.5 - 1.0,
                            height: zh * 0.5 - 1.0,
                        },
                    },
                    "top_right" => CocoaRect {
                        origin: CocoaPoint {
                            x: zp + zw * 0.5 + 1.0,
                            y: zp + zh * 0.5 + 1.0,
                        },
                        size: CocoaSize {
                            width: zw * 0.5 - 1.0,
                            height: zh * 0.5 - 1.0,
                        },
                    },
                    "bottom_left" => CocoaRect {
                        origin: CocoaPoint { x: zp, y: zp },
                        size: CocoaSize {
                            width: zw * 0.5 - 1.0,
                            height: zh * 0.5 - 1.0,
                        },
                    },
                    "bottom_right" => CocoaRect {
                        origin: CocoaPoint {
                            x: zp + zw * 0.5 + 1.0,
                            y: zp,
                        },
                        size: CocoaSize {
                            width: zw * 0.5 - 1.0,
                            height: zh * 0.5 - 1.0,
                        },
                    },
                    _ => CocoaRect {
                        origin: CocoaPoint { x: zp, y: zp },
                        size: CocoaSize {
                            width: zw,
                            height: zh,
                        },
                    },
                };
                msg_set_rect(zone_layer, sel_registerName(c"setFrame:".as_ptr()), z_rect);
            }
            if !label.is_null() {
                msg_set_rect(
                    label,
                    sel_registerName(c"setFrame:".as_ptr()),
                    CocoaRect {
                        origin: CocoaPoint { x: 8.0, y: 10.0 },
                        size: CocoaSize {
                            width: hud_w - 16.0,
                            height: 22.0,
                        },
                    },
                );
                let ns_str_cls = objc_getClass(c"NSString".as_ptr());
                if !ns_str_cls.is_null() {
                    if let Ok(c_txt) = std::ffi::CString::new(edge_snap_layout_preview_label(layout)) {
                        let ns_txt = msg_str(
                            ns_str_cls,
                            sel_registerName(c"stringWithUTF8String:".as_ptr()),
                            c_txt.as_ptr(),
                        );
                        if !ns_txt.is_null() {
                            msg1_ptr(
                                label,
                                sel_registerName(c"setStringValue:".as_ptr()),
                                ns_txt,
                            );
                        }
                    }
                }
            }
        }

        msg1_ptr(
            win,
            sel_registerName(c"orderFrontRegardless".as_ptr()),
            std::ptr::null_mut(),
        );
    }

    if !ca_tx_cls.is_null() {
        msg0(ca_tx_cls, sel_registerName(c"commit".as_ptr()));
    }
    objc_autoreleasePoolPop(pool);
}

/// Immediately hide the Edge Snap ghost preview window if visible.
pub unsafe fn hide_edge_snap_preview_window() {
    let win = EDGE_PREVIEW_WIN.load(std::sync::atomic::Ordering::Relaxed);
    if !win.is_null() {
        let pool = objc_autoreleasePoolPush();
        type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
        let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);
        msg1_ptr(win, sel_registerName(c"orderOut:".as_ptr()), std::ptr::null_mut());
        objc_autoreleasePoolPop(pool);
    }
}

/// Position the main launcher window at **Center 75% width, 100% full usable vertical height**
/// (`visibleFrame`, from right below the macOS Menu Bar down to right against the Dock).
pub unsafe fn place_main_window_center_75_full_height(window: &Window) {
    let pool = objc_autoreleasePoolPush();
    let ns_win = get_ns_window(window);
    if !ns_win.is_null() {
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type MsgRect = unsafe extern "C" fn(*mut c_void, *mut c_void) -> CocoaRect;
        type MsgSetFrame =
            unsafe extern "C" fn(*mut c_void, *mut c_void, CocoaRect, bool, bool);

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_rect: MsgRect = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_set_frame: MsgSetFrame = std::mem::transmute(objc_msgSend as *const c_void);

        let ns_screen_cls = objc_getClass(c"NSScreen".as_ptr());
        let mut screen = msg0(ns_win, sel_registerName(c"screen".as_ptr()));
        if screen.is_null() && !ns_screen_cls.is_null() {
            screen = msg0(ns_screen_cls, sel_registerName(c"mainScreen".as_ptr()));
        }
        if !screen.is_null() {
            let vf = msg_rect(screen, sel_registerName(c"visibleFrame".as_ptr()));
            let sx = vf.origin.x;
            let sy = vf.origin.y; // Exact top edge of the macOS Dock
            let sw = vf.size.width;
            let sh = vf.size.height; // Full vertical height between Menu Bar and Dock
            let w = (sw * 0.75).round();
            let target = CocoaRect {
                origin: CocoaPoint {
                    x: sx + ((sw - w) / 2.0).round(),
                    y: sy,
                },
                size: CocoaSize {
                    width: w,
                    height: sh,
                },
            };
            msg_set_frame(
                ns_win,
                sel_registerName(c"setFrame:display:animate:".as_ptr()),
                target,
                true,
                false,
            );
        }
    }
    objc_autoreleasePoolPop(pool);
}

extern "C" {
    fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
    fn CGColorSpaceRelease(space: *mut c_void);
    fn CGColorCreate(space: *const c_void, components: *const f64) -> *mut c_void;
    fn CGColorRelease(color: *mut c_void);
    fn CGImageGetWidth(image: *mut c_void) -> usize;
    fn CGImageGetHeight(image: *mut c_void) -> usize;
    fn CGImageRelease(image: *mut c_void);
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: *mut c_void,
        bitmap_info: u32,
    ) -> *mut c_void;
    fn CGBitmapContextCreateImage(context: *mut c_void) -> *mut c_void;
    fn CGContextDrawImage(c: *mut c_void, rect: CocoaRect, image: *mut c_void);
    fn CGContextRelease(c: *mut c_void);
    fn CGContextSetTextPosition(c: *mut c_void, x: f64, y: f64);
    fn CGContextSetShouldAntialias(c: *mut c_void, should_antialias: bool);
    fn CGContextSetAllowsFontSmoothing(c: *mut c_void, allows_font_smoothing: bool);
    fn CGContextSetShouldSmoothFonts(c: *mut c_void, should_smooth_fonts: bool);
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
    fn CFStringCreateWithBytes(
        alloc: *const c_void,
        bytes: *const u8,
        num_bytes: isize,
        encoding: u32,
        is_external_representation: u8,
    ) -> *mut c_void;
    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        num_values: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> *mut c_void;
    fn CFAttributedStringCreate(
        alloc: *const c_void,
        str_: *const c_void,
        attributes: *const c_void,
    ) -> *mut c_void;
    fn CFRelease(cf: *const c_void);
}

#[link(name = "CoreText", kind = "framework")]
extern "C" {
    static kCTFontAttributeName: *const c_void;
    static kCTForegroundColorAttributeName: *const c_void;
    fn CTFontCreateWithName(
        name: *const c_void,
        size: f64,
        matrix: *const c_void,
    ) -> *mut c_void;
    fn CTLineCreateWithAttributedString(attr_string: *const c_void) -> *mut c_void;
    fn CTLineGetTypographicBounds(
        line: *const c_void,
        ascent: *mut f64,
        descent: *mut f64,
        leading: *mut f64,
    ) -> f64;
    fn CTLineDraw(line: *const c_void, context: *mut c_void);
}

/// kCGImageAlphaPremultipliedLast (1) | kCGBitmapByteOrder32Big (4 << 12) => RGBA8 byte order in memory
const CG_RGBA8_BITMAP_INFO: u32 = 1 | (4 << 12);

/// Hardware-accelerated PNG / JPEG / TIFF / ICNS decoding into raw `RGBA8` `(width, height, Vec<u8>)`
/// using macOS `NSBitmapImageRep` + `CoreGraphics`.
#[allow(dead_code)]
pub fn decode_image_bytes_to_rgba8(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    decode_image_bytes_to_rgba8_max_size(bytes, 0)
}

/// Hardware-accelerated PNG / JPEG / TIFF / ICNS decoding into raw `RGBA8` `(width, height, Vec<u8>)`,
/// optionally downscaled in CoreGraphics so `width <= max_dim` and `height <= max_dim` when `max_dim > 0`.
pub fn decode_image_bytes_to_rgba8_max_size(
    bytes: &[u8],
    max_dim: usize,
) -> Option<(usize, usize, Vec<u8>)> {
    if bytes.is_empty() {
        return None;
    }
    unsafe {
        let pool = objc_autoreleasePoolPush();
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type Msg1Obj = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void;
        type MsgData =
            unsafe extern "C" fn(*mut c_void, *mut c_void, *const u8, usize) -> *mut c_void;

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_obj: Msg1Obj = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_data: MsgData = std::mem::transmute(objc_msgSend as *const c_void);

        let ns_data_cls = objc_getClass(c"NSData".as_ptr());
        let ns_rep_cls = objc_getClass(c"NSBitmapImageRep".as_ptr());
        if ns_data_cls.is_null() || ns_rep_cls.is_null() {
            objc_autoreleasePoolPop(pool);
            return None;
        }

        let data = msg_data(
            ns_data_cls,
            sel_registerName(c"dataWithBytes:length:".as_ptr()),
            bytes.as_ptr(),
            bytes.len(),
        );
        if data.is_null() {
            objc_autoreleasePoolPop(pool);
            return None;
        }

        let rep = msg1_obj(
            ns_rep_cls,
            sel_registerName(c"imageRepWithData:".as_ptr()),
            data,
        );
        if rep.is_null() {
            objc_autoreleasePoolPop(pool);
            return None;
        }

        let cg_img = msg0(rep, sel_registerName(c"CGImage".as_ptr()));
        if cg_img.is_null() {
            objc_autoreleasePoolPop(pool);
            return None;
        }

        let src_w = CGImageGetWidth(cg_img);
        let src_h = CGImageGetHeight(cg_img);
        if src_w == 0 || src_h == 0 || src_w > 16384 || src_h > 16384 {
            objc_autoreleasePoolPop(pool);
            return None;
        }

        let (width, height) = if max_dim > 0 && (src_w > max_dim || src_h > max_dim) {
            let scale = (max_dim as f64 / src_w as f64).min(max_dim as f64 / src_h as f64);
            (
                ((src_w as f64 * scale).round() as usize).max(1),
                ((src_h as f64 * scale).round() as usize).max(1),
            )
        } else {
            (src_w, src_h)
        };

        let mut rgba = vec![0u8; width * height * 4];
        let color_space = CGColorSpaceCreateDeviceRGB();
        let ctx = CGBitmapContextCreate(
            rgba.as_mut_ptr() as *mut c_void,
            width,
            height,
            8,
            width * 4,
            color_space,
            CG_RGBA8_BITMAP_INFO,
        );
        if ctx.is_null() {
            if !color_space.is_null() {
                CGColorSpaceRelease(color_space);
            }
            objc_autoreleasePoolPop(pool);
            return None;
        }

        CGContextDrawImage(
            ctx,
            CocoaRect {
                origin: CocoaPoint { x: 0.0, y: 0.0 },
                size: CocoaSize {
                    width: width as f64,
                    height: height as f64,
                },
            },
            cg_img,
        );

        CGContextRelease(ctx);
        if !color_space.is_null() {
            CGColorSpaceRelease(color_space);
        }
        objc_autoreleasePoolPop(pool);
        Some((width, height, rgba))
    }
}

/// Decode a `data:image/...;base64,...` URL or a local file path into `(width, height, Vec<u8>)` RGBA8.
pub fn decode_data_url_or_path_to_rgba8(input: &str) -> Option<(usize, usize, Vec<u8>)> {
    decode_data_url_or_path_to_rgba8_max_size(input, 640)
}

/// Decode a `data:image/...;base64,...` URL or a local file path into `(width, height, Vec<u8>)` RGBA8
/// with optional downscaling (`max_dim`).
pub fn decode_data_url_or_path_to_rgba8_max_size(
    input: &str,
    max_dim: usize,
) -> Option<(usize, usize, Vec<u8>)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("data:image/") {
        if let Ok(bytes) = core_clipboard::decode_base64_png(trimmed) {
            return decode_image_bytes_to_rgba8_max_size(&bytes, max_dim);
        }
        return None;
    }
    if let Ok(bytes) = std::fs::read(trimmed) {
        return decode_image_bytes_to_rgba8_max_size(&bytes, max_dim);
    }
    None
}

/// Render UTF-8 text (including Vietnamese diacritics) directly into an `RGBA8` buffer
/// using macOS `CoreText` + `CoreGraphics` with top-left `(x, y)` coordinates.
#[allow(clippy::too_many_arguments)]
pub fn draw_text_rgba8(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    x: f32,
    y: f32,
    text: &str,
    font_size_px: f32,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
) -> bool {
    if width == 0
        || height == 0
        || text.is_empty()
        || rgba.len() < width.saturating_mul(height).saturating_mul(4)
    {
        return false;
    }

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    let size = (font_size_px.max(8.0)) as f64;

    unsafe {
        let pool = objc_autoreleasePoolPush();
        let color_space = CGColorSpaceCreateDeviceRGB();
        if color_space.is_null() {
            objc_autoreleasePoolPop(pool);
            return false;
        }

        let ctx = CGBitmapContextCreate(
            rgba.as_mut_ptr() as *mut c_void,
            width,
            height,
            8,
            width * 4,
            color_space,
            CG_RGBA8_BITMAP_INFO,
        );
        if ctx.is_null() {
            CGColorSpaceRelease(color_space);
            objc_autoreleasePoolPop(pool);
            return false;
        }

        CGContextSetShouldAntialias(ctx, true);
        CGContextSetAllowsFontSmoothing(ctx, true);
        CGContextSetShouldSmoothFonts(ctx, true);

        let font_name_bytes = b"Arial";
        let font_name = CFStringCreateWithBytes(
            std::ptr::null(),
            font_name_bytes.as_ptr(),
            font_name_bytes.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
            0,
        );
        if font_name.is_null() {
            CGContextRelease(ctx);
            CGColorSpaceRelease(color_space);
            objc_autoreleasePoolPop(pool);
            return false;
        }

        let font = CTFontCreateWithName(font_name, size, std::ptr::null());
        if font.is_null() {
            CFRelease(font_name);
            CGContextRelease(ctx);
            CGColorSpaceRelease(color_space);
            objc_autoreleasePoolPop(pool);
            return false;
        }

        let components = [
            r as f64 / 255.0,
            g as f64 / 255.0,
            b as f64 / 255.0,
            a as f64 / 255.0,
        ];
        let cg_color = CGColorCreate(color_space, components.as_ptr());
        if cg_color.is_null() {
            CFRelease(font);
            CFRelease(font_name);
            CGContextRelease(ctx);
            CGColorSpaceRelease(color_space);
            objc_autoreleasePoolPop(pool);
            return false;
        }

        let keys = [kCTFontAttributeName, kCTForegroundColorAttributeName];
        let values = [font as *const c_void, cg_color as *const c_void];
        let attrs = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            2,
            &kCFTypeDictionaryKeyCallBacks as *const u8 as *const c_void,
            &kCFTypeDictionaryValueCallBacks as *const u8 as *const c_void,
        );
        if attrs.is_null() {
            CGColorRelease(cg_color);
            CFRelease(font);
            CFRelease(font_name);
            CGContextRelease(ctx);
            CGColorSpaceRelease(color_space);
            objc_autoreleasePoolPop(pool);
            return false;
        }

        let mut drew_any = false;
        let mut cur_y_top = y as f64;
        for line_str in text.split('\n') {
            if line_str.is_empty() {
                cur_y_top += size * 1.2;
                continue;
            }
            let bytes = line_str.as_bytes();
            let cf_str = CFStringCreateWithBytes(
                std::ptr::null(),
                bytes.as_ptr(),
                bytes.len() as isize,
                K_CF_STRING_ENCODING_UTF8,
                0,
            );
            if !cf_str.is_null() {
                let attr_str = CFAttributedStringCreate(std::ptr::null(), cf_str, attrs);
                if !attr_str.is_null() {
                    let ct_line = CTLineCreateWithAttributedString(attr_str);
                    if !ct_line.is_null() {
                        let mut ascent = 0.0f64;
                        let mut descent = 0.0f64;
                        let mut leading = 0.0f64;
                        let _ = CTLineGetTypographicBounds(
                            ct_line,
                            &mut ascent,
                            &mut descent,
                            &mut leading,
                        );
                        let y_cg = (height as f64) - (cur_y_top + ascent);
                        CGContextSetTextPosition(ctx, x as f64, y_cg);
                        CTLineDraw(ct_line, ctx);
                        drew_any = true;
                        cur_y_top += ascent + descent + leading.max(size * 0.2);
                        CFRelease(ct_line);
                    }
                    CFRelease(attr_str);
                }
                CFRelease(cf_str);
            }
        }

        CFRelease(attrs);
        CGColorRelease(cg_color);
        CFRelease(font);
        CFRelease(font_name);
        CGContextRelease(ctx);
        CGColorSpaceRelease(color_space);
        objc_autoreleasePoolPop(pool);
        drew_any
    }
}

/// Hardware-accelerated encoding of raw `RGBA8` pixels `(width, height, &[u8])` into PNG bytes
/// using macOS `CoreGraphics` + `NSBitmapImageRep`.
pub fn encode_rgba8_to_png(width: usize, height: usize, rgba: &[u8]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || rgba.len() < width.saturating_mul(height).saturating_mul(4) {
        return None;
    }
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let color_space = CGColorSpaceCreateDeviceRGB();
        let ctx = CGBitmapContextCreate(
            rgba.as_ptr() as *mut c_void,
            width,
            height,
            8,
            width * 4,
            color_space,
            CG_RGBA8_BITMAP_INFO,
        );
        if ctx.is_null() {
            if !color_space.is_null() {
                CGColorSpaceRelease(color_space);
            }
            objc_autoreleasePoolPop(pool);
            return None;
        }

        let cg_img = CGBitmapContextCreateImage(ctx);
        CGContextRelease(ctx);
        if !color_space.is_null() {
            CGColorSpaceRelease(color_space);
        }
        if cg_img.is_null() {
            objc_autoreleasePoolPop(pool);
            return None;
        }

        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type Msg1Obj = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void;
        type MsgRepPng = unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            usize,
            *mut c_void,
        ) -> *mut c_void;
        type MsgLen = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
        type MsgBytes = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *const u8;

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_obj: Msg1Obj = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_rep_png: MsgRepPng = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_len: MsgLen = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_bytes: MsgBytes = std::mem::transmute(objc_msgSend as *const c_void);

        let ns_rep_cls = objc_getClass(c"NSBitmapImageRep".as_ptr());
        let ns_dict_cls = objc_getClass(c"NSDictionary".as_ptr());
        let mut out_vec = None;
        if !ns_rep_cls.is_null() {
            let empty_dict = if !ns_dict_cls.is_null() {
                msg0(ns_dict_cls, sel_registerName(c"dictionary".as_ptr()))
            } else {
                std::ptr::null_mut()
            };
            let rep_alloc = msg0(ns_rep_cls, sel_registerName(c"alloc".as_ptr()));
            let rep = msg1_obj(
                rep_alloc,
                sel_registerName(c"initWithCGImage:".as_ptr()),
                cg_img,
            );
            if !rep.is_null() {
                // NSBitmapImageFileTypePNG = 4
                let png_data = msg_rep_png(
                    rep,
                    sel_registerName(c"representationUsingType:properties:".as_ptr()),
                    4,
                    empty_dict,
                );
                if !png_data.is_null() {
                    let len = msg_len(png_data, sel_registerName(c"length".as_ptr()));
                    let ptr = msg_bytes(png_data, sel_registerName(c"bytes".as_ptr()));
                    if len > 0 && !ptr.is_null() {
                        let slice = std::slice::from_raw_parts(ptr, len);
                        out_vec = Some(slice.to_vec());
                    }
                }
                let _ = msg0(rep, sel_registerName(c"release".as_ptr()));
            }
        }

        CGImageRelease(cg_img);
        objc_autoreleasePoolPop(pool);
        out_vec
    }
}

/// Release cached dashboard/cleaner heap allocations and advise macOS `libmalloc`
/// to return free magazine pages to the kernel when windows are hidden to the background.
pub fn release_process_heap_memory() {
    core_monitor::release_dashboard_memory();
    core_cleaner::release_cleaner_memory();
    unsafe {
        let _ = malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_coregraphics_rgba8_png_roundtrip_and_app_icon() {
        let (icon_w, icon_h, icon_rgba) =
            decode_image_bytes_to_rgba8(APP_ICON_PNG).expect("Should decode embedded APP_ICON_PNG");
        assert!(icon_w > 0 && icon_h > 0);
        assert_eq!(icon_rgba.len(), icon_w * icon_h * 4);

        let w = 4usize;
        let h = 3usize;
        let mut raw = Vec::with_capacity(w * h * 4);
        for i in 0..(w * h) {
            raw.push(((i * 37) & 0xFF) as u8);
            raw.push(((i * 73) & 0xFF) as u8);
            raw.push(((i * 113) & 0xFF) as u8);
            raw.push(255);
        }
        let png = encode_rgba8_to_png(w, h, &raw).expect("Should encode RGBA8 to PNG");
        assert!(png.starts_with(b"\x89PNG"));
        let (dw, dh, decoded) =
            decode_image_bytes_to_rgba8(&png).expect("Should decode encoded PNG");
        assert_eq!((dw, dh), (w, h));
        assert_eq!(decoded, raw);
    }

    #[test]
    fn test_draw_text_rgba8_renders_vietnamese_text_at_expected_coords() {
        let w = 320usize;
        let h = 120usize;
        let mut rgba = vec![0u8; w * h * 4];
        for px in rgba.chunks_exact_mut(4) {
            px[0] = 15;
            px[1] = 23;
            px[2] = 42;
            px[3] = 255;
        }

        let ok = draw_text_rgba8(
            &mut rgba,
            w,
            h,
            16.0,
            12.0,
            "Tiếng Việt 123",
            28.0,
            239,
            68,
            68,
            255,
        );
        assert!(ok, "draw_text_rgba8 should return true");

        let mut top_red_pixels = 0usize;
        for row in 0..60 {
            for col in 0..w {
                let idx = (row * w + col) * 4;
                if rgba[idx] > 100 && rgba[idx] > rgba[idx + 2] + 40 {
                    top_red_pixels += 1;
                }
            }
        }
        assert!(
            top_red_pixels > 40,
            "Expected red-tinted text pixels in top half (y < 60), got {top_red_pixels}"
        );

        for row in 80..h {
            for col in 0..w {
                let idx = (row * w + col) * 4;
                assert_eq!(
                    (rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]),
                    (15, 23, 42, 255),
                    "Bottom half (y >= 80) should remain untouched at ({col}, {row})"
                );
            }
        }
    }

    #[test]
    fn test_vision_ocr_recognizes_rendered_text_png() {
        let w = 640usize;
        let h = 140usize;
        let mut rgba = vec![255u8; w * h * 4];
        assert!(draw_text_rgba8(
            &mut rgba,
            w,
            h,
            24.0,
            24.0,
            "Hello Mac Omni Tool 2026",
            36.0,
            15,
            23,
            42,
            255,
        ));
        let png = encode_rgba8_to_png(w, h, &rgba).expect("encode PNG for OCR");
        let text = core_display::recognize_text_from_png(&png)
            .expect("Vision OCR should recognize text from PNG");
        assert!(
            text.contains("Hello") && text.contains("Omni") && text.contains("2026"),
            "Unexpected OCR text: {:?}",
            text
        );
    }

    #[test]
    fn test_live_translate_en_and_ja_region_png() {
        // 1. Multi-language Vision OCR bounding boxes + language detection (works on any thread)
        let w = 720usize;
        let h = 140usize;
        let mut rgba = vec![255u8; w * h * 4];
        assert!(draw_text_rgba8(
            &mut rgba,
            w,
            h,
            24.0,
            28.0,
            "Snap windows to top or bottom half",
            32.0,
            15,
            23,
            42,
            255,
        ));
        let png = encode_rgba8_to_png(w, h, &rgba).expect("encode EN PNG");
        let en_blocks = core_display::recognize_text_blocks_from_png(&png)
            .expect("Vision OCR EN blocks should succeed");
        assert!(!en_blocks.is_empty());
        assert!(en_blocks[0].w > 0.0 && en_blocks[0].h > 0.0);
        assert_eq!(core_display::detect_text_language(&en_blocks[0].text), "en");

        let mut rgba_ja = vec![255u8; w * h * 4];
        assert!(draw_text_rgba8(
            &mut rgba_ja,
            w,
            h,
            24.0,
            28.0,
            "画面の領域を選択して翻訳します",
            32.0,
            15,
            23,
            42,
            255,
        ));
        let png_ja = encode_rgba8_to_png(w, h, &rgba_ja).expect("encode JA PNG");
        let ja_blocks = core_display::recognize_text_blocks_from_png(&png_ja)
            .expect("Vision OCR JA blocks should succeed");
        assert!(!ja_blocks.is_empty());
        assert_eq!(core_display::detect_text_language(&ja_blocks[0].text), "ja");

        // 2. Apple Translation.framework requires an active RunLoop on main thread (always true in GUI; true in cargo test with --test-threads=1)
        let on_main = unsafe { libc::pthread_main_np() != 0 };
        if on_main {
            let cap = core_display::get_translation_capability("vi");
            assert_eq!(cap.kind, core_display::TranslationCapabilityKind::ReadyOffline);

            let en_res = core_display::translate_region_png(&png, "vi")
                .expect("translate_region_png EN->VI should succeed");
            assert_eq!(en_res.source_lang, "en");
            assert_eq!(en_res.target_lang, "vi");
            assert!(!en_res.blocks.is_empty());
            assert!(!en_res.full_translated.trim().is_empty());

            let ja_res = core_display::translate_region_png(&png_ja, "en")
                .expect("translate_region_png JA->EN should succeed");
            assert_eq!(ja_res.source_lang, "ja");
            assert_eq!(ja_res.target_lang, "en");
            assert!(!ja_res.full_translated.trim().is_empty());
        }
    }
}


