use crate::events::AppUserEvent;
use crate::macos_window::{
    class_addMethod, objc_allocateClassPair, objc_autoreleasePoolPop, objc_autoreleasePoolPush,
    objc_getClass, objc_msgSend, objc_registerClassPair, object_getClass, sel_registerName,
    set_macos_dock_icon,
};
use std::ffi::{c_char, c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};
use egui_winit::winit::event_loop::EventLoopProxy;

static MENUBAR_EVENT_PROXY: OnceLock<Mutex<Option<EventLoopProxy<AppUserEvent>>>> = OnceLock::new();
static STATUS_ITEM_PTR: AtomicIsize = AtomicIsize::new(0);
static STATUS_BUTTON_PTR: AtomicIsize = AtomicIsize::new(0);
static TARGET_OBJ_PTR: AtomicIsize = AtomicIsize::new(0);
static LAST_STATUS_CLICK_MS: AtomicIsize = AtomicIsize::new(0);
static SUPPRESS_REOPEN_UNTIL_MS: AtomicIsize = AtomicIsize::new(0);
static OUTSIDE_CLICK_MONITOR_ACTIVE: AtomicBool = AtomicBool::new(false);
static GLOBAL_MOUSE_MONITOR_PTR: AtomicIsize = AtomicIsize::new(0);

pub fn set_outside_click_monitor_active(active: bool) {
    OUTSIDE_CLICK_MONITOR_ACTIVE.store(active, Ordering::Relaxed);
}

extern "C" {
    static _NSConcreteGlobalBlock: c_void;
}

#[repr(C)]
struct GlobalBlockDescriptor {
    reserved: usize,
    size: usize,
    signature: *const c_char,
    layout: *const c_void,
}

unsafe impl Sync for GlobalBlockDescriptor {}

#[repr(C)]
struct GlobalObjcBlock {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: unsafe extern "C" fn(*mut GlobalObjcBlock, *mut c_void),
    descriptor: *const GlobalBlockDescriptor,
}

unsafe impl Sync for GlobalObjcBlock {}

unsafe extern "C" fn global_mouse_monitor_invoke(
    _block: *mut GlobalObjcBlock,
    event: *mut c_void,
) {
    if !OUTSIDE_CLICK_MONITOR_ACTIVE.load(Ordering::Relaxed) || event.is_null() {
        return;
    }
    type MsgUsize = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
    let msg_usize: MsgUsize = std::mem::transmute(objc_msgSend as *const c_void);
    let ev_type = msg_usize(event, sel_registerName(c"type".as_ptr()));
    let user_ev = match ev_type {
        // NSEventTypeLeftMouseDown (1), RightMouseDown (3), OtherMouseDown (25)
        1 | 3 | 25 => Some(AppUserEvent::GlobalMouseDownOutsideApp),
        _ => None,
    };
    if let Some(ev) = user_ev {
        if let Some(lock) = MENUBAR_EVENT_PROXY.get() {
            if let Ok(guard) = lock.lock() {
                if let Some(proxy) = guard.as_ref() {
                    let _ = proxy.send_event(ev);
                }
            }
        }
    }
}

static GLOBAL_MOUSE_DESCRIPTOR: GlobalBlockDescriptor = GlobalBlockDescriptor {
    reserved: 0,
    size: std::mem::size_of::<GlobalObjcBlock>(),
    signature: c"v16@?0@8".as_ptr(),
    layout: std::ptr::null(),
};

static GLOBAL_MOUSE_BLOCK: GlobalObjcBlock = GlobalObjcBlock {
    isa: unsafe { &_NSConcreteGlobalBlock as *const c_void },
    // BLOCK_IS_GLOBAL (1 << 28) | BLOCK_HAS_SIGNATURE (1 << 30)
    flags: (1 << 28) | (1 << 30),
    reserved: 0,
    invoke: global_mouse_monitor_invoke,
    descriptor: &GLOBAL_MOUSE_DESCRIPTOR as *const GlobalBlockDescriptor,
};

pub fn suppress_reopen_for_ms(duration_ms: isize) {
    let until = (core_input::now_ms() as isize).saturating_add(duration_ms);
    SUPPRESS_REOPEN_UNTIL_MS.store(until, Ordering::Relaxed);
}

unsafe extern "C" fn status_bar_item_clicked(
    _this: *mut c_void,
    _cmd: *mut c_void,
    _sender: *mut c_void,
) {
    let now = core_input::now_ms() as isize;
    let prev = LAST_STATUS_CLICK_MS.swap(now, Ordering::Relaxed);
    if now - prev < 150 {
        return; // debounce rapid double-clicks / switch bounce
    }
    suppress_reopen_for_ms(1000);
    if let Some(lock) = MENUBAR_EVENT_PROXY.get() {
        if let Ok(guard) = lock.lock() {
            if let Some(proxy) = guard.as_ref() {
                let _ = proxy.send_event(AppUserEvent::ToggleMenuBarPopover);
            }
        }
    }
}

unsafe extern "C" fn about_menu_clicked(
    _this: *mut c_void,
    _cmd: *mut c_void,
    _sender: *mut c_void,
) {
    show_native_macos_about_panel();
    if let Some(lock) = MENUBAR_EVENT_PROXY.get() {
        if let Ok(guard) = lock.lock() {
            if let Some(proxy) = guard.as_ref() {
                let _ = proxy.send_event(AppUserEvent::ShowAboutDialog);
            }
        }
    }
}

unsafe extern "C" fn settings_menu_clicked(
    _this: *mut c_void,
    _cmd: *mut c_void,
    _sender: *mut c_void,
) {
    if let Some(lock) = MENUBAR_EVENT_PROXY.get() {
        if let Ok(guard) = lock.lock() {
            if let Some(proxy) = guard.as_ref() {
                let _ = proxy.send_event(AppUserEvent::OpenDashboardTab("settings".to_string()));
            }
        }
    }
}

unsafe extern "C" fn github_menu_clicked(
    _this: *mut c_void,
    _cmd: *mut c_void,
    _sender: *mut c_void,
) {
    let _ = std::process::Command::new("open")
        .arg("https://github.com/boykhacthang/mac-omni-tool")
        .spawn();
}

unsafe extern "C" fn quit_menu_clicked(
    _this: *mut c_void,
    _cmd: *mut c_void,
    _sender: *mut c_void,
) {
    if let Some(lock) = MENUBAR_EVENT_PROXY.get() {
        if let Ok(guard) = lock.lock() {
            if let Some(proxy) = guard.as_ref() {
                let _ = proxy.send_event(AppUserEvent::QuitApp);
            }
        }
    }
}

/// Handle `applicationShouldHandleReopen:hasVisibleWindows:` on `NSApplicationDelegate` so
/// clicking `/Applications/MacOmniTool.app` in Finder / Spotlight / Dock while hidden in
/// background (`NSApplicationActivationPolicyAccessory`) immediately reopens the Main Dashboard.
unsafe extern "C" fn app_should_handle_reopen(
    _this: *mut c_void,
    _cmd: *mut c_void,
    _sender: *mut c_void,
    _has_visible_windows: bool,
) -> bool {
    let now = core_input::now_ms() as isize;
    if now.saturating_sub(LAST_STATUS_CLICK_MS.load(Ordering::Relaxed)) < 1000
        || now < SUPPRESS_REOPEN_UNTIL_MS.load(Ordering::Relaxed)
    {
        return false;
    }
    if let Some(lock) = MENUBAR_EVENT_PROXY.get() {
        if let Ok(guard) = lock.lock() {
            if let Some(proxy) = guard.as_ref() {
                let _ = proxy.send_event(AppUserEvent::ShowLauncher);
            }
        }
    }
    true
}

unsafe extern "C" fn app_did_hide(
    _this: *mut c_void,
    _cmd: *mut c_void,
    _notif: *mut c_void,
) {
    suppress_reopen_for_ms(500);
    if let Some(lock) = MENUBAR_EVENT_PROXY.get() {
        if let Ok(guard) = lock.lock() {
            if let Some(proxy) = guard.as_ref() {
                let _ = proxy.send_event(AppUserEvent::MacAppDidHide);
            }
        }
    }
}

/// Handle `applicationShouldTerminate:` on `NSApplicationDelegate`.
/// When `keep_running_in_background` is enabled ("Chạy ngầm khi đóng cửa sổ"), pressing `Cmd+Q`
/// or choosing "Quit" from the Dock icon hides the main window & Dock icon into background mode
/// (`NSTerminateCancel = 0`) so global hotkeys (`Ctrl+Shift+0` / `Cmd+Shift+0`) continue working!
/// Clicking "Thoát hẳn" in the Menu Bar popover calls `event_loop.exit()` directly to exit.
unsafe extern "C" fn app_should_terminate(
    _this: *mut c_void,
    _cmd: *mut c_void,
    _sender: *mut c_void,
) -> usize {
    if core_input::get_input_config().keep_running_in_background {
        if let Some(lock) = MENUBAR_EVENT_PROXY.get() {
            if let Ok(guard) = lock.lock() {
                if let Some(proxy) = guard.as_ref() {
                    let _ = proxy.send_event(AppUserEvent::HideLauncher);
                    return 0; // NSTerminateCancel
                }
            }
        }
    }
    1 // NSTerminateNow
}

unsafe fn make_nsstring(s: &str) -> *mut c_void {
    type Msg1Str = unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void;
    let msg1_str: Msg1Str = std::mem::transmute(objc_msgSend as *const c_void);
    let ns_str_cls = objc_getClass(c"NSString".as_ptr());
    let sel_utf8 = sel_registerName(c"stringWithUTF8String:".as_ptr());
    if let Ok(c_str) = CString::new(s) {
        msg1_str(ns_str_cls, sel_utf8, c_str.as_ptr())
    } else {
        std::ptr::null_mut()
    }
}

/// Show the native macOS About panel (`orderFrontStandardAboutPanelWithOptions:`) with rich credits
pub unsafe fn show_native_macos_about_panel() {
    let pool = objc_autoreleasePoolPush();
    type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
    type Msg1Obj = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void;
    type MsgSetObj = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void);

    let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_obj: Msg1Obj = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_set_obj: MsgSetObj = std::mem::transmute(objc_msgSend as *const c_void);

    let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
    let dict_cls = objc_getClass(c"NSMutableDictionary".as_ptr());
    let attr_cls = objc_getClass(c"NSAttributedString".as_ptr());

    if !ns_app_cls.is_null() && !dict_cls.is_null() {
        let ns_app = msg0(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
        let dict = msg0(dict_cls, sel_registerName(c"dictionary".as_ptr()));
        if !ns_app.is_null() && !dict.is_null() {
            let sel_set = sel_registerName(c"setObject:forKey:".as_ptr());

            let k_name = make_nsstring("ApplicationName");
            let v_name = make_nsstring("Mac Omni Tool");
            msg_set_obj(dict, sel_set, v_name, k_name);

            let k_ver = make_nsstring("ApplicationVersion");
            let v_ver = make_nsstring(concat!(
                env!("CARGO_PKG_VERSION"),
                " — Free Community Edition"
            ));
            msg_set_obj(dict, sel_set, v_ver, k_ver);

            let k_build = make_nsstring("Version");
            let v_build = make_nsstring("MIT Open-Source");
            msg_set_obj(dict, sel_set, v_build, k_build);

            let k_copy = make_nsstring("Copyright");
            let v_copy = make_nsstring(
                "Copyright © 2026 boykhacthang\nhttps://github.com/boykhacthang/mac-omni-tool",
            );
            msg_set_obj(dict, sel_set, v_copy, k_copy);

            if !attr_cls.is_null() {
                let credits_str = make_nsstring(
                    "All-in-One Native macOS System Utility built in Rust.\n\
                     • Displays, Gamma Dimming, Warmth & Audio Switcher\n\
                     • Apple Silicon CPU/GPU/RAM Telemetry & Process Manager\n\
                     • 1,000-Item SQLite Clipboard Manager & Left Drawer\n\
                     • 13-Layout Window Tiling & Live Preview Alt-Tab\n\
                     • External Mouse Per-App Rules & 120Hz Smooth Scroll\n\
                     • 3-Mode Multi-Monitor Screenshot & Annotation\n\
                     • System Junk Cleaner, Duplicate Finder & Uninstaller\n\n\
                     Author: boykhacthang (github.com/boykhacthang/mac-omni-tool)\n\
                     Support: https://ko-fi.com/I1R72A1475",
                );
                let attr_alloc = msg0(attr_cls, sel_registerName(c"alloc".as_ptr()));
                let attr_obj = msg1_obj(
                    attr_alloc,
                    sel_registerName(c"initWithString:".as_ptr()),
                    credits_str,
                );
                if !attr_obj.is_null() {
                    let k_credits = make_nsstring("Credits");
                    msg_set_obj(dict, sel_set, attr_obj, k_credits);
                }
            }

            msg1_ptr(
                ns_app,
                sel_registerName(c"orderFrontStandardAboutPanelWithOptions:".as_ptr()),
                dict,
            );
        }
    }
    objc_autoreleasePoolPop(pool);
}

/// Wire custom "About Mac Omni Tool", "Settings...", and "GitHub Repository" items into the top-left
/// macOS Application Menu (next to the Apple  logo) so clicking the app name shows full About info.
pub unsafe fn setup_macos_application_menu() {
    let target_obj = TARGET_OBJ_PTR.load(Ordering::SeqCst) as *mut c_void;
    if target_obj.is_null() {
        return;
    }

    let pool = objc_autoreleasePoolPush();
    type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
    type Msg1Isize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize);
    type Msg1IsizeRet = unsafe extern "C" fn(*mut c_void, *mut c_void, isize) -> *mut c_void;
    type MsgInsertItem =
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, isize);
    type MsgInitMenuItem = unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        *mut c_void,
        *mut c_void,
        *mut c_void,
    ) -> *mut c_void;

    let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_isize: Msg1Isize = std::mem::transmute(objc_msgSend as *const c_void);
    let msg1_isize_ret: Msg1IsizeRet = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_insert: MsgInsertItem = std::mem::transmute(objc_msgSend as *const c_void);
    let msg_init_item: MsgInitMenuItem = std::mem::transmute(objc_msgSend as *const c_void);

    let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
    let ns_menu_cls = objc_getClass(c"NSMenu".as_ptr());
    let ns_item_cls = objc_getClass(c"NSMenuItem".as_ptr());

    if !ns_app_cls.is_null() && !ns_menu_cls.is_null() && !ns_item_cls.is_null() {
        let ns_app = msg0(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
        if !ns_app.is_null() {
            // Attach `applicationShouldHandleReopen:hasVisibleWindows:` and `applicationShouldTerminate:` onto WinitApplicationDelegate
            let delegate = msg0(ns_app, sel_registerName(c"delegate".as_ptr()));
            if !delegate.is_null() {
                let delegate_cls = object_getClass(delegate);
                if !delegate_cls.is_null() {
                    let sel_reopen = sel_registerName(
                        c"applicationShouldHandleReopen:hasVisibleWindows:".as_ptr(),
                    );
                    let reopen_imp: unsafe extern "C" fn(
                        *mut c_void,
                        *mut c_void,
                        *mut c_void,
                    ) = std::mem::transmute(app_should_handle_reopen as *const c_void);
                    let _ = class_addMethod(
                        delegate_cls,
                        sel_reopen,
                        reopen_imp,
                        c"B@:@B".as_ptr(),
                    );

                    let sel_term = sel_registerName(c"applicationShouldTerminate:".as_ptr());
                    let term_imp: unsafe extern "C" fn(
                        *mut c_void,
                        *mut c_void,
                        *mut c_void,
                    ) = std::mem::transmute(app_should_terminate as *const c_void);
                    let _ = class_addMethod(
                        delegate_cls,
                        sel_term,
                        term_imp,
                        c"L@:@".as_ptr(),
                    );

                    let sel_did_hide = sel_registerName(c"applicationDidHide:".as_ptr());
                    let _ = class_addMethod(
                        delegate_cls,
                        sel_did_hide,
                        app_did_hide,
                        c"v@:@".as_ptr(),
                    );
                }
            }

            let mut main_menu = msg0(ns_app, sel_registerName(c"mainMenu".as_ptr()));
            if main_menu.is_null() {
                let m_alloc = msg0(ns_menu_cls, sel_registerName(c"alloc".as_ptr()));
                main_menu = msg0(m_alloc, sel_registerName(c"init".as_ptr()));
                let app_item_alloc = msg0(ns_item_cls, sel_registerName(c"alloc".as_ptr()));
                let app_item = msg0(app_item_alloc, sel_registerName(c"init".as_ptr()));
                let sub_alloc = msg0(ns_menu_cls, sel_registerName(c"alloc".as_ptr()));
                let sub_menu = msg0(sub_alloc, sel_registerName(c"init".as_ptr()));
                msg1_ptr(
                    app_item,
                    sel_registerName(c"setSubmenu:".as_ptr()),
                    sub_menu,
                );
                msg1_ptr(main_menu, sel_registerName(c"addItem:".as_ptr()), app_item);
                msg1_ptr(
                    ns_app,
                    sel_registerName(c"setMainMenu:".as_ptr()),
                    main_menu,
                );
            }

            let first_item = msg1_isize_ret(
                main_menu,
                sel_registerName(c"itemAtIndex:".as_ptr()),
                0,
            );
            if !first_item.is_null() {
                let app_submenu = msg0(first_item, sel_registerName(c"submenu".as_ptr()));
                if !app_submenu.is_null() {
                    let existing = msg1_isize_ret(
                        app_submenu,
                        sel_registerName(c"itemWithTag:".as_ptr()),
                        9901,
                    );
                    if existing.is_null() {
                        // Remove default stock "About" item at index 0 if present so ours replaces it cleanly
                        let count: isize = {
                            type MsgCount = unsafe extern "C" fn(*mut c_void, *mut c_void) -> isize;
                            let msg_cnt: MsgCount =
                                std::mem::transmute(objc_msgSend as *const c_void);
                            msg_cnt(app_submenu, sel_registerName(c"numberOfItems".as_ptr()))
                        };
                        if count > 0 {
                            msg1_isize(
                                app_submenu,
                                sel_registerName(c"removeItemAtIndex:".as_ptr()),
                                0,
                            );
                        }

                        let empty_key = make_nsstring("");
                        let comma_key = make_nsstring(",");

                        // 0. About Mac Omni Tool
                        let about_title = make_nsstring("About Mac Omni Tool");
                        let about_alloc = msg0(ns_item_cls, sel_registerName(c"alloc".as_ptr()));
                        let about_item = msg_init_item(
                            about_alloc,
                            sel_registerName(
                                c"initWithTitle:action:keyEquivalent:".as_ptr(),
                            ),
                            about_title,
                            sel_registerName(c"aboutMenuClicked:".as_ptr()),
                            empty_key,
                        );
                        msg1_ptr(
                            about_item,
                            sel_registerName(c"setTarget:".as_ptr()),
                            target_obj,
                        );
                        msg1_isize(about_item, sel_registerName(c"setTag:".as_ptr()), 9901);
                        msg_insert(
                            app_submenu,
                            sel_registerName(c"insertItem:atIndex:".as_ptr()),
                            about_item,
                            0,
                        );

                        // 1. Check for Updates…
                        let upd_title = make_nsstring("Check for Updates…");
                        let upd_alloc = msg0(ns_item_cls, sel_registerName(c"alloc".as_ptr()));
                        let upd_item = msg_init_item(
                            upd_alloc,
                            sel_registerName(
                                c"initWithTitle:action:keyEquivalent:".as_ptr(),
                            ),
                            upd_title,
                            sel_registerName(c"aboutMenuClicked:".as_ptr()),
                            empty_key,
                        );
                        msg1_ptr(
                            upd_item,
                            sel_registerName(c"setTarget:".as_ptr()),
                            target_obj,
                        );
                        msg_insert(
                            app_submenu,
                            sel_registerName(c"insertItem:atIndex:".as_ptr()),
                            upd_item,
                            1,
                        );

                        // 2. GitHub Repository
                        let gh_title =
                            make_nsstring("GitHub: boykhacthang/mac-omni-tool");
                        let gh_alloc = msg0(ns_item_cls, sel_registerName(c"alloc".as_ptr()));
                        let gh_item = msg_init_item(
                            gh_alloc,
                            sel_registerName(
                                c"initWithTitle:action:keyEquivalent:".as_ptr(),
                            ),
                            gh_title,
                            sel_registerName(c"githubMenuClicked:".as_ptr()),
                            empty_key,
                        );
                        msg1_ptr(
                            gh_item,
                            sel_registerName(c"setTarget:".as_ptr()),
                            target_obj,
                        );
                        msg_insert(
                            app_submenu,
                            sel_registerName(c"insertItem:atIndex:".as_ptr()),
                            gh_item,
                            2,
                        );

                        // 3. Settings... (Cmd+,)
                        let set_title = make_nsstring("Settings…");
                        let set_alloc = msg0(ns_item_cls, sel_registerName(c"alloc".as_ptr()));
                        let set_item = msg_init_item(
                            set_alloc,
                            sel_registerName(
                                c"initWithTitle:action:keyEquivalent:".as_ptr(),
                            ),
                            set_title,
                            sel_registerName(c"settingsMenuClicked:".as_ptr()),
                            comma_key,
                        );
                        msg1_ptr(
                            set_item,
                            sel_registerName(c"setTarget:".as_ptr()),
                            target_obj,
                        );
                        msg_insert(
                            app_submenu,
                            sel_registerName(c"insertItem:atIndex:".as_ptr()),
                            set_item,
                            3,
                        );

                        // 4. Separator
                        let sep = msg0(ns_item_cls, sel_registerName(c"separatorItem".as_ptr()));
                        msg_insert(
                            app_submenu,
                            sel_registerName(c"insertItem:atIndex:".as_ptr()),
                            sep,
                            4,
                        );

                        // Ensure Quit item exists if menu was empty
                        if count == 0 {
                            let q_key = make_nsstring("q");
                            let q_title = make_nsstring("Quit Mac Omni Tool");
                            let q_alloc = msg0(ns_item_cls, sel_registerName(c"alloc".as_ptr()));
                            let q_item = msg_init_item(
                                q_alloc,
                                sel_registerName(
                                    c"initWithTitle:action:keyEquivalent:".as_ptr(),
                                ),
                                q_title,
                                sel_registerName(c"quitMenuClicked:".as_ptr()),
                                q_key,
                            );
                            msg1_ptr(
                                q_item,
                                sel_registerName(c"setTarget:".as_ptr()),
                                target_obj,
                            );
                            msg1_ptr(app_submenu, sel_registerName(c"addItem:".as_ptr()), q_item);
                        }
                    }
                }
            }
        }
    }
    objc_autoreleasePoolPop(pool);
}

pub unsafe fn set_status_button_title(button: *mut c_void, text: &str) {
    if button.is_null() {
        return;
    }
    let pool = objc_autoreleasePoolPush();
    type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
    let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);

    let sel_set_title = sel_registerName(c"setTitle:".as_ptr());
    let ns_title = make_nsstring(text);
    if !ns_title.is_null() {
        msg1_ptr(button, sel_set_title, ns_title);
    }
    objc_autoreleasePoolPop(pool);
}

static LAST_STATUS_TITLE: OnceLock<Mutex<String>> = OnceLock::new();

pub fn update_status_bar_title(title: &str) {
    let cache = LAST_STATUS_TITLE.get_or_init(|| Mutex::new(String::new()));
    if let Ok(mut guard) = cache.lock() {
        if guard.as_str() == title {
            return;
        }
        *guard = title.to_string();
    }
    let ptr = STATUS_BUTTON_PTR.load(Ordering::SeqCst) as *mut c_void;
    unsafe {
        set_status_button_title(ptr, title);
    }
}

pub unsafe fn set_status_item_visible(status_item: *mut c_void, visible: bool) {
    if status_item.is_null() {
        return;
    }
    let pool = objc_autoreleasePoolPush();
    type Msg1Bool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
    let msg1_bool: Msg1Bool = std::mem::transmute(objc_msgSend as *const c_void);
    let sel_set_visible = sel_registerName(c"setVisible:".as_ptr());
    msg1_bool(status_item, sel_set_visible, visible);
    objc_autoreleasePoolPop(pool);
}

pub fn set_status_bar_visible(visible: bool) {
    if !visible {
        if let Some(cache) = LAST_STATUS_TITLE.get() {
            if let Ok(mut guard) = cache.lock() {
                guard.clear();
            }
        }
    }
    let ptr = STATUS_ITEM_PTR.load(Ordering::SeqCst) as *mut c_void;
    unsafe {
        set_status_item_visible(ptr, visible);
    }
}

pub fn format_compact_net_rate(bytes_per_sec: u64) -> String {
    if bytes_per_sec < 1024 {
        "0 KB/s".to_string()
    } else if bytes_per_sec < 1024 * 1024 {
        format!("{:.0} KB/s", (bytes_per_sec as f64 / 1024.0).round())
    } else if bytes_per_sec < 1024 * 1024 * 1024 {
        format!("{:.1} MB/s", bytes_per_sec as f64 / (1024.0 * 1024.0))
    } else {
        format!(
            "{:.1} GB/s",
            bytes_per_sec as f64 / (1024.0 * 1024.0 * 1024.0)
        )
    }
}

pub fn menubar_mode_needs_live_stats(cfg: &core_input::InputAutomationConfig) -> bool {
    if !cfg.menubar_enabled || cfg.menubar_display_mode == "hidden" {
        return false;
    }
    match cfg.menubar_display_mode.as_str() {
        "icon_only" | "icon_name" => false,
        "custom" => {
            cfg.menubar_show_temp
                || cfg.menubar_show_cpu
                || cfg.menubar_show_ram
                || cfg.menubar_show_net
        }
        _ => true,
    }
}

pub fn format_menubar_title(
    cfg: &core_input::InputAutomationConfig,
    stats: &core_monitor::MenuBarQuickStats,
) -> String {
    let raw_icon = cfg.menubar_icon.trim();
    let icon = if raw_icon.eq_ignore_ascii_case("none") || raw_icon.is_empty() {
        ""
    } else {
        raw_icon
    };

    let with_prefix = |body: &str| -> String {
        if body.is_empty() {
            if icon.is_empty() {
                "❖".to_string()
            } else {
                icon.to_string()
            }
        } else if icon.is_empty() {
            body.to_string()
        } else {
            format!("{} {}", icon, body)
        }
    };

    let temp_str = format!("{:.0}°C", stats.cpu_temp_c.round().max(30.0));
    let cpu_pct_str = format!("{:.1}%", stats.cpu_usage_percent.max(0.0));
    let ram_pct_str = format!("{:.0}%", stats.memory_usage_percent.round().max(0.0));
    let used_gb = stats.used_memory_bytes as f64 / 1_073_741_824.0;
    let total_gb = (stats.total_memory_bytes as f64 / 1_073_741_824.0)
        .round()
        .max(1.0) as u64;

    match cfg.menubar_display_mode.as_str() {
        "icon_only" => with_prefix(""),
        "icon_name" => {
            if icon.is_empty() {
                "Omni".to_string()
            } else {
                format!("{} Omni", icon)
            }
        }
        "temp_only" => with_prefix(&temp_str),
        "cpu_only" => with_prefix(&cpu_pct_str),
        "ram_only" => with_prefix(&format!("RAM {}", ram_pct_str)),
        "ram_gb" => with_prefix(&format!("{:.1}/{} GB", used_gb, total_gb)),
        "cpu_ram" => with_prefix(&format!("CPU {} • RAM {}", cpu_pct_str, ram_pct_str)),
        "temp_cpu_ram" => with_prefix(&format!(
            "{} • CPU {:.0}% • RAM {}",
            temp_str,
            stats.cpu_usage_percent.round().max(0.0),
            ram_pct_str
        )),
        "net_speed" => with_prefix(&format!(
            "↓ {} ↑ {}",
            format_compact_net_rate(stats.net_rx_bytes_per_sec),
            format_compact_net_rate(stats.net_tx_bytes_per_sec)
        )),
        "temp_net" => with_prefix(&format!(
            "{} • ↓ {}",
            temp_str,
            format_compact_net_rate(stats.net_rx_bytes_per_sec)
        )),
        "custom" => {
            let mut parts = Vec::new();
            if cfg.menubar_show_temp {
                parts.push(temp_str);
            }
            if cfg.menubar_show_cpu {
                if cfg.menubar_show_ram {
                    parts.push(format!(
                        "CPU {:.0}%",
                        stats.cpu_usage_percent.round().max(0.0)
                    ));
                } else {
                    parts.push(cpu_pct_str);
                }
            }
            if cfg.menubar_show_ram {
                parts.push(format!("RAM {}", ram_pct_str));
            }
            if cfg.menubar_show_net {
                parts.push(format!(
                    "↓ {} ↑ {}",
                    format_compact_net_rate(stats.net_rx_bytes_per_sec),
                    format_compact_net_rate(stats.net_tx_bytes_per_sec)
                ));
            }
            with_prefix(&parts.join(" • "))
        }
        _ => with_prefix(&format!("{} • {}", temp_str, cpu_pct_str)),
    }
}

pub fn format_menubar_title_with_keep_awake(
    cfg: &core_input::InputAutomationConfig,
    stats: &core_monitor::MenuBarQuickStats,
    keep_awake_active: bool,
) -> String {
    let mut title = format_menubar_title(cfg, stats);
    if keep_awake_active {
        if title.is_empty() {
            title = "☕".to_string();
        } else {
            title.push_str(" ☕");
        }
    }
    title
}

pub fn sync_menubar_from_config(cfg: &core_input::InputAutomationConfig) -> (bool, String) {
    let visible = cfg.menubar_enabled && cfg.menubar_display_mode != "hidden";
    set_status_bar_visible(visible);
    if !visible {
        return (false, String::new());
    }
    let stats = if menubar_mode_needs_live_stats(cfg) {
        core_monitor::get_menubar_stats()
    } else {
        core_monitor::MenuBarQuickStats {
            cpu_usage_percent: 0.0,
            memory_usage_percent: 0.0,
            used_memory_bytes: 0,
            total_memory_bytes: 16 * 1024 * 1024 * 1024,
            cpu_temp_c: 45.0,
            gpu_temp_c: 42.0,
            net_rx_bytes_per_sec: 0,
            net_tx_bytes_per_sec: 0,
        }
    };
    let ka = core_display::get_keep_awake_status().active;
    let title = format_menubar_title_with_keep_awake(cfg, &stats, ka);
    update_status_bar_title(&title);
    (true, title)
}

/// Create a native macOS NSStatusItem in the top Menu Bar right next to the Battery % icon
pub fn init_native_macos_menubar_item(proxy: EventLoopProxy<AppUserEvent>) {
    unsafe {
        set_macos_dock_icon();
    }
    let lock = MENUBAR_EVENT_PROXY.get_or_init(|| Mutex::new(None));
    *lock.lock().unwrap() = Some(proxy);

    unsafe {
        let pool = objc_autoreleasePoolPush();

        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type Msg1F64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64) -> *mut c_void;
        type Msg1Ptr = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);

        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_f64: Msg1F64 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg1_ptr: Msg1Ptr = std::mem::transmute(objc_msgSend as *const c_void);

        let ns_object = objc_getClass(c"NSObject".as_ptr());
        let mut target_cls = objc_getClass(c"OmniMenuBarTarget".as_ptr());
        if target_cls.is_null() {
            target_cls = objc_allocateClassPair(ns_object, c"OmniMenuBarTarget".as_ptr(), 0);
            if !target_cls.is_null() {
                class_addMethod(
                    target_cls,
                    sel_registerName(c"statusItemClicked:".as_ptr()),
                    status_bar_item_clicked,
                    c"v@:@".as_ptr(),
                );
                class_addMethod(
                    target_cls,
                    sel_registerName(c"aboutMenuClicked:".as_ptr()),
                    about_menu_clicked,
                    c"v@:@".as_ptr(),
                );
                class_addMethod(
                    target_cls,
                    sel_registerName(c"settingsMenuClicked:".as_ptr()),
                    settings_menu_clicked,
                    c"v@:@".as_ptr(),
                );
                class_addMethod(
                    target_cls,
                    sel_registerName(c"githubMenuClicked:".as_ptr()),
                    github_menu_clicked,
                    c"v@:@".as_ptr(),
                );
                class_addMethod(
                    target_cls,
                    sel_registerName(c"quitMenuClicked:".as_ptr()),
                    quit_menu_clicked,
                    c"v@:@".as_ptr(),
                );
                objc_registerClassPair(target_cls);
            }
        }

        let target_obj = msg0(
            msg0(target_cls, sel_registerName(c"alloc".as_ptr())),
            sel_registerName(c"init".as_ptr()),
        );
        let _ = msg0(target_obj, sel_registerName(c"retain".as_ptr()));
        TARGET_OBJ_PTR.store(target_obj as isize, Ordering::SeqCst);

        let status_bar_cls = objc_getClass(c"NSStatusBar".as_ptr());
        let sys_bar = msg0(status_bar_cls, sel_registerName(c"systemStatusBar".as_ptr()));
        // NSVariableStatusItemLength = -1.0
        let status_item = msg1_f64(
            sys_bar,
            sel_registerName(c"statusItemWithLength:".as_ptr()),
            -1.0,
        );
        let _ = msg0(status_item, sel_registerName(c"retain".as_ptr()));
        STATUS_ITEM_PTR.store(status_item as isize, Ordering::SeqCst);

        let button = msg0(status_item, sel_registerName(c"button".as_ptr()));
        if !button.is_null() {
            STATUS_BUTTON_PTR.store(button as isize, Ordering::SeqCst);
            set_status_button_title(button, "❖ Omni");
            msg1_ptr(
                button,
                sel_registerName(c"setTarget:".as_ptr()),
                target_obj,
            );
            msg1_ptr(
                button,
                sel_registerName(c"setAction:".as_ptr()),
                sel_registerName(c"statusItemClicked:".as_ptr()),
            );
            // Configure NSStatusBarButton to fire strictly once on LeftMouseUp or RightMouseUp
            // (NSEventMaskLeftMouseUp = (1 << 2), NSEventMaskRightMouseUp = (1 << 4)), matching
            // AppKit's default and WindowServer's secondary-display Menu Bar trigger without double-firing.
            type Msg1Isize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize) -> isize;
            let msg1_isize: Msg1Isize = std::mem::transmute(objc_msgSend as *const c_void);
            let _ = msg1_isize(
                button,
                sel_registerName(c"sendActionOn:".as_ptr()),
                (1 << 2) | (1 << 4),
            );
        }

        if GLOBAL_MOUSE_MONITOR_PTR.load(Ordering::SeqCst) == 0 {
            let ns_event_cls = objc_getClass(c"NSEvent".as_ptr());
            if !ns_event_cls.is_null() {
                type MsgMonitor = unsafe extern "C" fn(
                    *mut c_void,
                    *mut c_void,
                    usize,
                    *const GlobalObjcBlock,
                ) -> *mut c_void;
                let msg_mon: MsgMonitor = std::mem::transmute(objc_msgSend as *const c_void);
                let mask: usize = (1 << 1) | (1 << 3) | (1 << 25);
                let mon = msg_mon(
                    ns_event_cls,
                    sel_registerName(c"addGlobalMonitorForEventsMatchingMask:handler:".as_ptr()),
                    mask,
                    &GLOBAL_MOUSE_BLOCK as *const GlobalObjcBlock,
                );
                if !mon.is_null() {
                    let _ = msg0(mon, sel_registerName(c"retain".as_ptr()));
                    GLOBAL_MOUSE_MONITOR_PTR.store(mon as isize, Ordering::SeqCst);
                }
            }
        }

        setup_macos_application_menu();
        objc_autoreleasePoolPop(pool);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_stats() -> core_monitor::MenuBarQuickStats {
        core_monitor::MenuBarQuickStats {
            cpu_usage_percent: 14.2,
            memory_usage_percent: 62.4,
            used_memory_bytes: 10 * 1024 * 1024 * 1024,
            total_memory_bytes: 16 * 1024 * 1024 * 1024,
            cpu_temp_c: 48.0,
            gpu_temp_c: 44.0,
            net_rx_bytes_per_sec: 1_572_864, // 1.5 MB/s
            net_tx_bytes_per_sec: 51_200,    // 50 KB/s
        }
    }

    #[test]
    fn test_format_menubar_title_all_modes() {
        let stats = sample_stats();
        let mut cfg = core_input::InputAutomationConfig::default();

        assert_eq!(format_menubar_title(&cfg, &stats), "❖ 48°C • 14.2%");

        cfg.menubar_display_mode = "icon_only".to_string();
        assert_eq!(format_menubar_title(&cfg, &stats), "❖");

        cfg.menubar_display_mode = "icon_name".to_string();
        assert_eq!(format_menubar_title(&cfg, &stats), "❖ Omni");

        cfg.menubar_display_mode = "cpu_only".to_string();
        assert_eq!(format_menubar_title(&cfg, &stats), "❖ 14.2%");

        cfg.menubar_display_mode = "temp_only".to_string();
        assert_eq!(format_menubar_title(&cfg, &stats), "❖ 48°C");

        cfg.menubar_display_mode = "ram_only".to_string();
        assert_eq!(format_menubar_title(&cfg, &stats), "❖ RAM 62%");

        cfg.menubar_display_mode = "ram_gb".to_string();
        assert_eq!(format_menubar_title(&cfg, &stats), "❖ 10.0/16 GB");

        cfg.menubar_display_mode = "cpu_ram".to_string();
        assert_eq!(
            format_menubar_title(&cfg, &stats),
            "❖ CPU 14.2% • RAM 62%"
        );

        cfg.menubar_display_mode = "temp_cpu_ram".to_string();
        assert_eq!(
            format_menubar_title(&cfg, &stats),
            "❖ 48°C • CPU 14% • RAM 62%"
        );

        cfg.menubar_display_mode = "net_speed".to_string();
        assert_eq!(
            format_menubar_title(&cfg, &stats),
            "❖ ↓ 1.5 MB/s ↑ 50 KB/s"
        );

        // Test with no icon ("none")
        cfg.menubar_icon = "none".to_string();
        cfg.menubar_display_mode = "temp_cpu".to_string();
        assert_eq!(format_menubar_title(&cfg, &stats), "48°C • 14.2%");

        // Test custom mode
        cfg.menubar_icon = "⚡".to_string();
        cfg.menubar_display_mode = "custom".to_string();
        cfg.menubar_show_temp = true;
        cfg.menubar_show_cpu = false;
        cfg.menubar_show_ram = true;
        cfg.menubar_show_net = false;
        assert_eq!(format_menubar_title(&cfg, &stats), "⚡ 48°C • RAM 62%");
    }
}

