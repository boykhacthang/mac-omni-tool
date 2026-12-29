//! Window Tiling geometry calculator, self-window direct Cocoa snap callback, and external `AXUIElement` window snapping.

use crate::ffi::*;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

static LAST_WINDOW_MOVE_AT_MS: AtomicI64 = AtomicI64::new(0);

fn current_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Return `true` when an edge-snap / window-move drag occurred within the last `ms` milliseconds.
pub fn was_recent_window_drag_within_ms(ms: i64) -> bool {
    let last = LAST_WINDOW_MOVE_AT_MS.load(Ordering::Relaxed);
    last > 0 && current_unix_ms().saturating_sub(last) <= ms
}
use std::sync::{Mutex, OnceLock};

static OWN_WINDOW_SNAP_CB: OnceLock<Mutex<Option<Box<dyn Fn(&str) + Send + Sync>>>> =
    OnceLock::new();
static LAST_WINDOW_FRAMES: OnceLock<Mutex<HashMap<i32, (f64, f64, f64, f64)>>> = OnceLock::new();
static LAST_SNAP_STATES: OnceLock<Mutex<HashMap<i32, (usize, String, (f64, f64, f64, f64))>>> =
    OnceLock::new();
static DRAG_START_WIN: OnceLock<Mutex<Option<(u64, u32, i32, f64, f64, f64, f64)>>> = OnceLock::new();
static CONSUMED_DRAG_SEQ: AtomicU64 = AtomicU64::new(0);

fn last_window_frames() -> &'static Mutex<HashMap<i32, (f64, f64, f64, f64)>> {
    LAST_WINDOW_FRAMES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn last_snap_states() -> &'static Mutex<HashMap<i32, (usize, String, (f64, f64, f64, f64))>> {
    LAST_SNAP_STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn drag_start_win_lock() -> &'static Mutex<Option<(u64, u32, i32, f64, f64, f64, f64)>> {
    DRAG_START_WIN.get_or_init(|| Mutex::new(None))
}

fn debug_edge_snap_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("OMNI_DEBUG_EDGE_SNAP").is_some())
}

/// Register a callback invoked when the user triggers a window tiling layout (`Ctrl+Option+C`, etc.)
/// while `MacOmniTool` itself is the focused application (avoiding synchronous `AXUIElement` self-IPC deadlock).
pub fn register_own_window_snap_callback<F>(cb: F)
where
    F: Fn(&str) + Send + Sync + 'static,
{
    let lock = OWN_WINDOW_SNAP_CB.get_or_init(|| Mutex::new(None));
    *lock.lock().unwrap() = Some(Box::new(cb));
}

pub fn get_all_display_bounds() -> Vec<CGRect> {
    let mut ids = [0u32; 16];
    let mut count = 0u32;
    let mut rects = Vec::new();
    unsafe {
        if CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut count) == 0 {
            for &id in &ids[..count as usize] {
                rects.push(CGDisplayBounds(id));
            }
        }
    }
    if rects.is_empty() {
        rects.push(CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize {
                width: 1440.0,
                height: 900.0,
            },
        });
    }
    rects
}

/// Return the height of the primary display (`origin == (0,0)`) for converting between Top-Left CG coordinates and Bottom-Left Cocoa coordinates.
pub fn primary_display_height() -> f64 {
    let displays = get_all_display_bounds();
    displays
        .iter()
        .find(|d| d.origin.x == 0.0 && d.origin.y == 0.0)
        .or_else(|| displays.first())
        .map(|d| d.size.height)
        .unwrap_or(900.0)
}

/// Pure function that computes `(nx, ny, nw, nh)` in top-left `CoreGraphics` coordinates for `layout` on `displays`.
pub fn compute_snap_rect_for_displays(
    displays: &[CGRect],
    layout: &str,
    cur_x: f64,
    cur_y: f64,
) -> (f64, f64, f64, f64) {
    let fallback = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: 1440.0,
            height: 900.0,
        },
    };
    if displays.is_empty() {
        return compute_snap_rect_for_displays(&[fallback], layout, cur_x, cur_y);
    }

    let mut disp_idx = displays
        .iter()
        .position(|d| {
            cur_x >= d.origin.x
                && cur_x < d.origin.x + d.size.width
                && cur_y >= d.origin.y
                && cur_y < d.origin.y + d.size.height
        })
        .unwrap_or(0);

    if layout == "next_display" && displays.len() > 1 {
        disp_idx = (disp_idx + 1) % displays.len();
    }

    let screen = displays[disp_idx];
    let menu_bar_h = 25.0;
    let sx = screen.origin.x;
    let sy = screen.origin.y + menu_bar_h;
    let sw = screen.size.width;
    let sh = (screen.size.height - menu_bar_h).max(200.0);

    match layout {
        "left_half" => (sx, sy, (sw / 2.0).round(), sh),
        "right_half" => (
            sx + (sw / 2.0).round(),
            sy,
            (sw - (sw / 2.0).round()),
            sh,
        ),
        "top_half" => (sx, sy, sw, (sh / 2.0).round()),
        "bottom_half" => (
            sx,
            sy + (sh / 2.0).round(),
            sw,
            (sh - (sh / 2.0).round()),
        ),
        "top_left" => (sx, sy, (sw / 2.0).round(), (sh / 2.0).round()),
        "top_right" => (
            sx + (sw / 2.0).round(),
            sy,
            (sw - (sw / 2.0).round()),
            (sh / 2.0).round(),
        ),
        "bottom_left" => (
            sx,
            sy + (sh / 2.0).round(),
            (sw / 2.0).round(),
            (sh - (sh / 2.0).round()),
        ),
        "bottom_right" => (
            sx + (sw / 2.0).round(),
            sy + (sh / 2.0).round(),
            (sw - (sw / 2.0).round()),
            (sh - (sh / 2.0).round()),
        ),
        "two_thirds_left" => (sx, sy, (sw * 2.0 / 3.0).round(), sh),
        "one_third_right" => (
            sx + (sw * 2.0 / 3.0).round(),
            sy,
            (sw - (sw * 2.0 / 3.0).round()),
            sh,
        ),
        "center" => {
            let cw = (sw * 0.75).round();
            let ch = sh;
            (
                sx + ((sw - cw) / 2.0).round(),
                sy,
                cw,
                ch,
            )
        }
        "maximize" | "next_display" | _ => (sx, sy, sw, sh),
    }
}

/// Query paired `(frame, visibleFrame)` rectangles for all `NSScreen.screens` in top-left CoreGraphics coordinates.
/// Guarantees 1-to-1 correspondence between each monitor's full bounds and its usable `visibleFrame`.
pub fn get_all_display_full_and_visible_bounds() -> Vec<(CGRect, CGRect)> {
    let mut pairs = Vec::new();
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let ns_screen_cls = objc_getClass(c"NSScreen".as_ptr());
        if !ns_screen_cls.is_null() {
            type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
            type MsgCount = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
            type MsgAtIdx = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;
            type MsgRect = unsafe extern "C" fn(*mut c_void, *mut c_void) -> CGRect;

            let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
            let msg_count: MsgCount = std::mem::transmute(objc_msgSend as *const c_void);
            let msg_at_idx: MsgAtIdx = std::mem::transmute(objc_msgSend as *const c_void);
            let msg_rect: MsgRect = std::mem::transmute(objc_msgSend as *const c_void);

            let screens = msg0(ns_screen_cls, sel_registerName(c"screens".as_ptr()));
            if !screens.is_null() {
                let count = msg_count(screens, sel_registerName(c"count".as_ptr()));
                if count > 0 {
                    let sel_frame = sel_registerName(c"frame".as_ptr());
                    let sel_vf = sel_registerName(c"visibleFrame".as_ptr());
                    let primary = msg_at_idx(screens, sel_registerName(c"objectAtIndex:".as_ptr()), 0);
                    let primary_h = if !primary.is_null() {
                        msg_rect(primary, sel_frame).size.height
                    } else {
                        900.0
                    };
                    for idx in 0..count {
                        let scr =
                            msg_at_idx(screens, sel_registerName(c"objectAtIndex:".as_ptr()), idx);
                        if !scr.is_null() {
                            let fr = msg_rect(scr, sel_frame);
                            let vf = msg_rect(scr, sel_vf);
                            if fr.size.width > 0.0 && fr.size.height > 0.0 {
                                let full_cg = CGRect {
                                    origin: CGPoint {
                                        x: fr.origin.x,
                                        y: primary_h - (fr.origin.y + fr.size.height),
                                    },
                                    size: fr.size,
                                };
                                let vis_cg = if vf.size.width > 0.0 && vf.size.height > 0.0 {
                                    CGRect {
                                        origin: CGPoint {
                                            x: vf.origin.x,
                                            y: primary_h - (vf.origin.y + vf.size.height),
                                        },
                                        size: vf.size,
                                    }
                                } else {
                                    full_cg
                                };
                                pairs.push((full_cg, vis_cg));
                            }
                        }
                    }
                }
            }
        }
        objc_autoreleasePoolPop(pool);
    }

    if pairs.is_empty() {
        return get_all_display_bounds()
            .into_iter()
            .map(|d| {
                let v = CGRect {
                    origin: CGPoint {
                        x: d.origin.x,
                        y: d.origin.y + 25.0,
                    },
                    size: CGSize {
                        width: d.size.width,
                        height: (d.size.height - 25.0).max(200.0),
                    },
                };
                (d, v)
            })
            .collect();
    }
    pairs
}

/// Query `NSScreen.screens` `visibleFrame` rectangles converted into top-left CoreGraphics coordinates.
/// Automatically accounts for Dock (bottom/left/right) and MacBook Notch / Menu Bar height.
pub fn get_all_display_visible_bounds() -> Vec<CGRect> {
    get_all_display_full_and_visible_bounds()
        .into_iter()
        .map(|(_, v)| v)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowSnapResult {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub display_idx: usize,
    pub effective_layout: &'static str,
}

fn normalize_layout_name(layout: &str) -> &'static str {
    match layout {
        "left_half" => "left_half",
        "right_half" => "right_half",
        "top_half" => "top_half",
        "bottom_half" => "bottom_half",
        "top_left" => "top_left",
        "top_right" => "top_right",
        "bottom_left" => "bottom_left",
        "bottom_right" => "bottom_right",
        "two_thirds_left" | "first_two_thirds" => "two_thirds_left",
        "one_third_right" | "last_third" => "one_third_right",
        "first_third" => "first_third",
        "center_third" => "center_third",
        "last_two_thirds" => "last_two_thirds",
        "center" => "center",
        "next_display" => "next_display",
        _ => "maximize",
    }
}

fn compute_layout_rect_on_visible_screen(screen: CGRect, layout: &str) -> (f64, f64, f64, f64) {
    let sx = screen.origin.x;
    let sy = screen.origin.y;
    let sw = screen.size.width;
    let sh = screen.size.height.max(200.0);

    match normalize_layout_name(layout) {
        "left_half" => (sx, sy, (sw / 2.0).round(), sh),
        "right_half" => (
            sx + (sw / 2.0).round(),
            sy,
            sw - (sw / 2.0).round(),
            sh,
        ),
        "top_half" => (sx, sy, sw, (sh / 2.0).round()),
        "bottom_half" => (
            sx,
            sy + (sh / 2.0).round(),
            sw,
            sh - (sh / 2.0).round(),
        ),
        "top_left" => (sx, sy, (sw / 2.0).round(), (sh / 2.0).round()),
        "top_right" => (
            sx + (sw / 2.0).round(),
            sy,
            sw - (sw / 2.0).round(),
            (sh / 2.0).round(),
        ),
        "bottom_left" => (
            sx,
            sy + (sh / 2.0).round(),
            (sw / 2.0).round(),
            sh - (sh / 2.0).round(),
        ),
        "bottom_right" => (
            sx + (sw / 2.0).round(),
            sy + (sh / 2.0).round(),
            sw - (sw / 2.0).round(),
            sh - (sh / 2.0).round(),
        ),
        "two_thirds_left" => (sx, sy, (sw * 2.0 / 3.0).round(), sh),
        "one_third_right" => (
            sx + (sw * 2.0 / 3.0).round(),
            sy,
            sw - (sw * 2.0 / 3.0).round(),
            sh,
        ),
        "first_third" => (sx, sy, (sw / 3.0).round(), sh),
        "center_third" => (sx + (sw / 3.0).round(), sy, (sw / 3.0).round(), sh),
        "last_two_thirds" => (
            sx + (sw / 3.0).round(),
            sy,
            sw - (sw / 3.0).round(),
            sh,
        ),
        "center" => {
            let cw = (sw * 0.75).round();
            let ch = sh;
            (sx + ((sw - cw) / 2.0).round(), sy, cw, ch)
        }
        "maximize" | "next_display" | _ => (sx, sy, sw, sh),
    }
}

fn find_visible_display_index(visible_displays: &[CGRect], x: f64, y: f64) -> usize {
    visible_displays
        .iter()
        .position(|d| {
            x >= d.origin.x
                && x < d.origin.x + d.size.width
                && y >= d.origin.y
                && y < d.origin.y + d.size.height
        })
        .unwrap_or_else(|| {
            // Closest display horizontally/vertically when cursor is in Menu Bar / Dock margin
            visible_displays
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    let da = (x - (a.origin.x + a.size.width * 0.5))
                        .hypot(y - (a.origin.y + a.size.height * 0.5));
                    let db = (x - (b.origin.x + b.size.width * 0.5))
                        .hypot(y - (b.origin.y + b.size.height * 0.5));
                    da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, _)| i)
                .unwrap_or(0)
        })
}

/// Find the nearest horizontally adjacent display relative to `cur_idx` in CG coordinates.
/// Prefers vertically overlapping neighbors and never matches vertically stacked displays.
pub fn find_adjacent_horizontal_display(
    displays: &[CGRect],
    cur_idx: usize,
    dir_right: bool,
) -> Option<usize> {
    let cur = *displays.get(cur_idx)?;
    let cur_left = cur.origin.x;
    let cur_right = cur.origin.x + cur.size.width;
    let cur_top = cur.origin.y;
    let cur_bottom = cur.origin.y + cur.size.height;
    let cur_cy = cur.origin.y + cur.size.height * 0.5;

    let mut best: Option<(usize, (u8, f64, f64))> = None;
    for (i, d) in displays.iter().enumerate() {
        if i == cur_idx {
            continue;
        }
        let d_left = d.origin.x;
        let d_right = d.origin.x + d.size.width;
        let h_dist = if dir_right {
            if d_left < cur_right - 16.0 {
                continue;
            }
            (d_left - cur_right).max(0.0)
        } else {
            if d_right > cur_left + 16.0 {
                continue;
            }
            (cur_left - d_right).max(0.0)
        };
        let d_top = d.origin.y;
        let d_bottom = d.origin.y + d.size.height;
        let v_overlap = (cur_bottom.min(d_bottom) - cur_top.max(d_top)).max(0.0);
        let v_dist = ((d_top + d.size.height * 0.5) - cur_cy).abs();
        let score = (if v_overlap > 0.0 { 0u8 } else { 1u8 }, h_dist, v_dist);
        let is_better = match best {
            None => true,
            Some((_, bs)) => {
                score.0 < bs.0
                    || (score.0 == bs.0
                        && (score.1 < bs.1
                            || (score.1 == bs.1 && score.2 < bs.2)))
            }
        };
        if is_better {
            best = Some((i, score));
        }
    }
    best.map(|(i, _)| i)
}

fn rects_approx_equal(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64), tol: f64) -> bool {
    (a.0 - b.0).abs() <= tol
        && (a.1 - b.1).abs() <= tol
        && (a.2 - b.2).abs() <= tol
        && (a.3 - b.3).abs() <= tol
}

fn is_rect_at_half(cur: (f64, f64, f64, f64), screen: CGRect, side: &str) -> bool {
    let (cx, cy, cw, ch) = cur;
    let sx = screen.origin.x;
    let sy = screen.origin.y;
    let sw = screen.size.width;
    let sh = screen.size.height.max(200.0);
    let half_w = (sw / 2.0).round();

    if (cy - sy).abs() > 24.0 || (ch - sh).abs() > 48.0 {
        return false;
    }

    match side {
        "left_half" => (cx - sx).abs() <= 24.0 && (cw - half_w).abs() <= 48.0,
        "right_half" => {
            let exp_x = sx + half_w;
            let exp_w = sw - half_w;
            let scr_right = sx + sw;
            ((cx + cw) - scr_right).abs() <= 24.0
                && (cx - exp_x).abs() <= 48.0
                && (cw - exp_w).abs() <= 48.0
        }
        _ => false,
    }
}

/// Compute target snap rect + target display index + effective layout for `cur_window`.
/// When `allow_cross_display` is `true`, pressing `right_half` while already at the right half
/// steps to `left_half` of the adjacent display on the right (and symmetrically for `left_half`).
pub fn compute_snap_for_window_on_visible_displays(
    visible_displays: &[CGRect],
    layout: &str,
    cur_window: (f64, f64, f64, f64),
    allow_cross_display: bool,
    last_snap: Option<(usize, &str, (f64, f64, f64, f64))>,
) -> WindowSnapResult {
    let fallback = CGRect {
        origin: CGPoint { x: 0.0, y: 25.0 },
        size: CGSize {
            width: 1440.0,
            height: 875.0,
        },
    };
    if visible_displays.is_empty() {
        return compute_snap_for_window_on_visible_displays(
            &[fallback],
            layout,
            cur_window,
            allow_cross_display,
            last_snap,
        );
    }

    let cur_idx = match last_snap {
        Some((ls_idx, _, ls_rect))
            if ls_idx < visible_displays.len() && rects_approx_equal(cur_window, ls_rect, 16.0) =>
        {
            ls_idx
        }
        _ => find_visible_display_index(
            visible_displays,
            cur_window.0 + cur_window.2 * 0.5,
            cur_window.1 + cur_window.3 * 0.5,
        ),
    };

    let mut target_idx = cur_idx;
    let mut eff = normalize_layout_name(layout);

    if eff == "next_display" && visible_displays.len() > 1 {
        target_idx = (cur_idx + 1) % visible_displays.len();
    } else if allow_cross_display && visible_displays.len() > 1 {
        if eff == "right_half" {
            let already = is_rect_at_half(cur_window, visible_displays[cur_idx], "right_half")
                || last_snap
                    .map(|(i, l, r)| {
                        i == cur_idx && l == "right_half" && rects_approx_equal(cur_window, r, 16.0)
                    })
                    .unwrap_or(false);
            if already {
                if let Some(adj) = find_adjacent_horizontal_display(visible_displays, cur_idx, true)
                {
                    target_idx = adj;
                    eff = "left_half";
                }
            }
        } else if eff == "left_half" {
            let already = is_rect_at_half(cur_window, visible_displays[cur_idx], "left_half")
                || last_snap
                    .map(|(i, l, r)| {
                        i == cur_idx && l == "left_half" && rects_approx_equal(cur_window, r, 16.0)
                    })
                    .unwrap_or(false);
            if already {
                if let Some(adj) =
                    find_adjacent_horizontal_display(visible_displays, cur_idx, false)
                {
                    target_idx = adj;
                    eff = "right_half";
                }
            }
        }
    }

    let (x, y, w, h) = compute_layout_rect_on_visible_screen(visible_displays[target_idx], eff);
    WindowSnapResult {
        x,
        y,
        w,
        h,
        display_idx: target_idx,
        effective_layout: eff,
    }
}

/// Pure function that computes `(nx, ny, nw, nh)` using already-usable `visibleFrame` rects
/// (no extra `menu_bar_h` subtraction).
pub fn compute_snap_rect_for_visible_displays(
    visible_displays: &[CGRect],
    layout: &str,
    cur_x: f64,
    cur_y: f64,
) -> (f64, f64, f64, f64) {
    let fallback = CGRect {
        origin: CGPoint { x: 0.0, y: 25.0 },
        size: CGSize {
            width: 1440.0,
            height: 875.0,
        },
    };
    if visible_displays.is_empty() {
        return compute_snap_rect_for_visible_displays(&[fallback], layout, cur_x, cur_y);
    }

    let mut disp_idx = find_visible_display_index(visible_displays, cur_x, cur_y);

    if layout == "next_display" && visible_displays.len() > 1 {
        disp_idx = (disp_idx + 1) % visible_displays.len();
    }

    compute_layout_rect_on_visible_screen(visible_displays[disp_idx], layout)
}

fn find_display_index_for_point(displays: &[CGRect], x: f64, y: f64) -> Option<usize> {
    if let Some(idx) = displays.iter().position(|d| {
        x >= d.origin.x
            && x < d.origin.x + d.size.width
            && y >= d.origin.y
            && y < d.origin.y + d.size.height
    }) {
        return Some(idx);
    }
    displays.iter().position(|d| {
        x >= d.origin.x - 2.0
            && x <= d.origin.x + d.size.width + 2.0
            && y >= d.origin.y - 2.0
            && y <= d.origin.y + d.size.height + 2.0
    })
}

/// Pure function that detects whether a cursor drop at `(x, y)` lies on a screen edge/corner snap zone.
pub fn detect_edge_snap_layout(displays: &[CGRect], x: f64, y: f64) -> Option<&'static str> {
    let idx = find_display_index_for_point(displays, x, y)?;
    let disp = displays[idx];

    let left = disp.origin.x;
    let right = disp.origin.x + disp.size.width;
    let top = disp.origin.y;
    let bottom = disp.origin.y + disp.size.height;

    let corner_t = 64.0;
    let edge_t = 28.0;

    let at_left_corner = x <= left + corner_t;
    let at_right_corner = x >= right - corner_t;
    let at_top_corner = y <= top + corner_t;
    let at_bottom_corner = y >= bottom - corner_t;

    if at_left_corner && at_top_corner {
        return Some("top_left");
    }
    if at_right_corner && at_top_corner {
        return Some("top_right");
    }
    if at_left_corner && at_bottom_corner {
        return Some("bottom_left");
    }
    if at_right_corner && at_bottom_corner {
        return Some("bottom_right");
    }

    if x <= left + edge_t {
        return Some("left_half");
    }
    if x >= right - edge_t {
        return Some("right_half");
    }
    if y <= top + 16.0 {
        let center_left = left + disp.size.width * 0.28;
        let center_right = left + disp.size.width * 0.72;
        if x >= center_left && x <= center_right {
            return Some("maximize");
        }
        return Some("top_half");
    }
    if y >= bottom - 20.0 {
        return Some("bottom_half");
    }
    None
}

/// Edge/corner snap detection that also treats bumping into the bottom of the macOS Menu Bar
/// (`visibleFrame` top, e.g. Notch 37px) as top-edge / top-corner snapping, and Dock edge as bottom/side snap.
pub fn detect_edge_snap_layout_with_visible(
    full_displays: &[CGRect],
    visible_displays: &[CGRect],
    x: f64,
    y: f64,
) -> Option<&'static str> {
    if let Some(hit) = detect_edge_snap_layout(full_displays, x, y) {
        return Some(hit);
    }

    let disp_idx = find_display_index_for_point(full_displays, x, y)?;
    let full = full_displays[disp_idx];
    let vis = visible_displays.get(disp_idx).copied().unwrap_or(full);

    let corner_t = 64.0;
    let edge_t = 28.0;
    let left = full.origin.x;
    let right = full.origin.x + full.size.width;
    let vis_top = vis.origin.y;
    let vis_bottom = vis.origin.y + vis.size.height;

    // Bumping into Menu Bar / Notch top zone: center = Maximize, left/right bands = Top Half, corners = 1/4
    if y <= vis_top + 10.0 {
        if x <= left + corner_t {
            return Some("top_left");
        }
        if x >= right - corner_t {
            return Some("top_right");
        }
        let center_left = left + full.size.width * 0.28;
        let center_right = left + full.size.width * 0.72;
        if x >= center_left && x <= center_right {
            return Some("maximize");
        }
        return Some("top_half");
    }
    // Bumping into Dock bottom: corners = 1/4, center = Bottom Half
    if y >= vis_bottom - 14.0 {
        if x <= left + corner_t {
            return Some("bottom_left");
        }
        if x >= right - corner_t {
            return Some("bottom_right");
        }
        return Some("bottom_half");
    }
    if x <= vis.origin.x + edge_t {
        return Some("left_half");
    }
    if x >= vis.origin.x + vis.size.width - edge_t {
        return Some("right_half");
    }
    None
}

/// Compute target `(x, y, width, height)` in top-left CoreGraphics screen coordinates for a given `layout`
/// starting from current point `(cur_x, cur_y)` on the active system displays (`NSScreen.visibleFrame`).
pub fn compute_snap_rect(layout: &str, cur_x: f64, cur_y: f64) -> (f64, f64, f64, f64) {
    let visible = get_all_display_visible_bounds();
    compute_snap_rect_for_visible_displays(&visible, layout, cur_x, cur_y)
}

/// Return PID of the currently frontmost macOS application via `NSWorkspace.sharedWorkspace.frontmostApplication`.
pub fn frontmost_application_pid() -> i32 {
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let ws_cls = objc_getClass(c"NSWorkspace".as_ptr());
        if ws_cls.is_null() {
            objc_autoreleasePoolPop(pool);
            return 0;
        }
        type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type MsgPid = unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32;
        let msg0: Msg0 = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_pid: MsgPid = std::mem::transmute(objc_msgSend as *const c_void);

        let ws = msg0(ws_cls, sel_registerName(c"sharedWorkspace".as_ptr()));
        if ws.is_null() {
            objc_autoreleasePoolPop(pool);
            return 0;
        }
        let app = msg0(ws, sel_registerName(c"frontmostApplication".as_ptr()));
        if app.is_null() {
            objc_autoreleasePoolPop(pool);
            return 0;
        }
        let pid = msg_pid(app, sel_registerName(c"processIdentifier".as_ptr()));
        objc_autoreleasePoolPop(pool);
        pid
    }
}

/// Snap or tile the currently focused window to the specified layout.
pub fn snap_focused_window(layout: &str) -> Result<String, String> {
    snap_focused_window_at(layout, None)
}

/// Snap or tile the currently focused window, optionally targeting the display containing `target_point`.
pub fn snap_focused_window_at(
    layout: &str,
    target_point: Option<(f64, f64)>,
) -> Result<String, String> {
    snap_window_for_pid_at(layout, target_point, None, None)
}

unsafe fn find_matching_ax_window(
    focused_app: CFTypeRef,
    expected_bounds: (f64, f64, f64, f64),
) -> CFTypeRef {
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    }
    let attr_wins = make_cfstring("AXWindows");
    let attr_pos = make_cfstring("AXPosition");
    let attr_size = make_cfstring("AXSize");
    let mut wins_arr: CFTypeRef = std::ptr::null();
    let mut matched: CFTypeRef = std::ptr::null();
    let (ex, ey, ew, eh) = expected_bounds;

    if AXUIElementCopyAttributeValue(focused_app, attr_wins, &mut wins_arr) == 0
        && !wins_arr.is_null()
    {
        let count = CFArrayGetCount(wins_arr);
        for i in 0..count {
            let win = CFArrayGetValueAtIndex(wins_arr, i);
            if win.is_null() {
                continue;
            }
            let mut pos_val: CFTypeRef = std::ptr::null();
            let mut size_val: CFTypeRef = std::ptr::null();
            let mut pt = CGPoint::default();
            let mut sz = CGSize::default();
            let ok_p = AXUIElementCopyAttributeValue(win, attr_pos, &mut pos_val) == 0
                && !pos_val.is_null()
                && AXValueGetValue(
                    pos_val,
                    K_AX_VALUE_CGPOINT_TYPE,
                    &mut pt as *mut _ as *mut c_void,
                );
            let ok_s = AXUIElementCopyAttributeValue(win, attr_size, &mut size_val) == 0
                && !size_val.is_null()
                && AXValueGetValue(
                    size_val,
                    K_AX_VALUE_CGSIZE_TYPE,
                    &mut sz as *mut _ as *mut c_void,
                );
            if !pos_val.is_null() {
                CFRelease(pos_val);
            }
            if !size_val.is_null() {
                CFRelease(size_val);
            }
            if ok_p
                && ok_s
                && (pt.x - ex).abs() <= 8.0
                && (pt.y - ey).abs() <= 8.0
                && (sz.width - ew).abs() <= 8.0
                && (sz.height - eh).abs() <= 8.0
            {
                matched = CFRetain(win);
                break;
            }
        }
        CFRelease(wins_arr);
    }

    CFRelease(attr_pos);
    CFRelease(attr_size);
    CFRelease(attr_wins);
    matched
}

/// Snap a specific app PID's window (matching `expected_bounds` when known, e.g. for dragged background
/// or multi-window apps), falling back to the frontmost app's focused window.
pub fn snap_window_for_pid_at(
    layout: &str,
    target_point: Option<(f64, f64)>,
    target_pid_override: Option<i32>,
    expected_bounds: Option<(f64, f64, f64, f64)>,
) -> Result<String, String> {
    let front_pid = target_pid_override.unwrap_or_else(frontmost_application_pid);
    let my_pid = std::process::id() as i32;

    // 1. If MacOmniTool itself is the target app, snap our own main window directly via Cocoa!
    if front_pid == my_pid {
        if let Some(lock) = OWN_WINDOW_SNAP_CB.get() {
            if let Ok(guard) = lock.lock() {
                if let Some(cb) = guard.as_ref() {
                    cb(layout);
                    let (ref_x, ref_y) = target_point.unwrap_or((100.0, 100.0));
                    let (nx, ny, nw, nh) = compute_snap_rect(layout, ref_x, ref_y);
                    return Ok(format!(
                        "Đã căn chỉnh cửa sổ Mac Omni theo bố cục '{}' ({}x{} tại {},{})",
                        layout, nw as i32, nh as i32, nx as i32, ny as i32
                    ));
                }
            }
        }
    }

    unsafe {
        if !AXIsProcessTrusted() {
            return Err("Chưa cấp quyền Accessibility (Trợ năng). Vui lòng vào Cài đặt → Hệ thống & Quyền trên App để cấp quyền.".to_string());
        }

        // 2. Obtain AXUIElement for the target application directly by PID (reliable even while Ctrl+Option is held)
        let focused_app: CFTypeRef = if front_pid > 0 {
            AXUIElementCreateApplication(front_pid)
        } else {
            let sys_wide = AXUIElementCreateSystemWide();
            let attr_focused_app = make_cfstring("AXFocusedApplication");
            let mut app_ref: CFTypeRef = std::ptr::null();
            let _ = AXUIElementCopyAttributeValue(sys_wide, attr_focused_app, &mut app_ref);
            CFRelease(attr_focused_app);
            CFRelease(sys_wide);
            app_ref
        };

        if focused_app.is_null() {
            return Err("Không tìm thấy ứng dụng đang active để chia cửa sổ.".to_string());
        }

        // Match exact dragged window in AXWindows first when bounds are known (handles multi-window & unfocused apps),
        // then try AXFocusedWindow, AXMainWindow, or AXWindows[0].
        let mut focused_win: CFTypeRef = if let Some(exp) = expected_bounds {
            find_matching_ax_window(focused_app, exp)
        } else {
            std::ptr::null()
        };

        if focused_win.is_null() {
            let attr_focused_win = make_cfstring("AXFocusedWindow");
            let err_win =
                AXUIElementCopyAttributeValue(focused_app, attr_focused_win, &mut focused_win);
            CFRelease(attr_focused_win);
            if err_win != 0 {
                focused_win = std::ptr::null();
            }
        }

        if focused_win.is_null() {
            let attr_main_win = make_cfstring("AXMainWindow");
            let _ = AXUIElementCopyAttributeValue(focused_app, attr_main_win, &mut focused_win);
            CFRelease(attr_main_win);
        }

        if focused_win.is_null() {
            let attr_wins = make_cfstring("AXWindows");
            let mut wins_arr: CFTypeRef = std::ptr::null();
            if AXUIElementCopyAttributeValue(focused_app, attr_wins, &mut wins_arr) == 0
                && !wins_arr.is_null()
            {
                if CFArrayGetCount(wins_arr) > 0 {
                    let first = CFArrayGetValueAtIndex(wins_arr, 0);
                    if !first.is_null() {
                        #[link(name = "CoreFoundation", kind = "framework")]
                        extern "C" {
                            fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
                        }
                        focused_win = CFRetain(first);
                    }
                }
                CFRelease(wins_arr);
            }
            CFRelease(attr_wins);
        }

        if focused_win.is_null() {
            CFRelease(focused_app);
            return Err("Không tìm thấy cửa sổ đang mở để căn chỉnh.".to_string());
        }

        // Read current window position + center point to determine which display it sits on
        let attr_pos = make_cfstring("AXPosition");
        let attr_size = make_cfstring("AXSize");
        let mut cur_pos_val: CFTypeRef = std::ptr::null();
        let mut cur_size_val: CFTypeRef = std::ptr::null();
        let mut cur_pt = CGPoint { x: 100.0, y: 100.0 };
        let mut cur_sz = CGSize {
            width: 800.0,
            height: 600.0,
        };
        if AXUIElementCopyAttributeValue(focused_win, attr_pos, &mut cur_pos_val) == 0
            && !cur_pos_val.is_null()
        {
            AXValueGetValue(
                cur_pos_val,
                K_AX_VALUE_CGPOINT_TYPE,
                &mut cur_pt as *mut _ as *mut c_void,
            );
            CFRelease(cur_pos_val);
        }
        if AXUIElementCopyAttributeValue(focused_win, attr_size, &mut cur_size_val) == 0
            && !cur_size_val.is_null()
        {
            AXValueGetValue(
                cur_size_val,
                K_AX_VALUE_CGSIZE_TYPE,
                &mut cur_sz as *mut _ as *mut c_void,
            );
            CFRelease(cur_size_val);
        }

        let mut snap_meta: Option<(usize, &'static str)> = None;
        let (nx, ny, nw, nh) = if layout == "restore" {
            last_snap_states().lock().unwrap().remove(&front_pid);
            let prev = last_window_frames().lock().unwrap().remove(&front_pid);
            let Some(rect) = prev else {
                CFRelease(attr_pos);
                CFRelease(attr_size);
                CFRelease(focused_win);
                CFRelease(focused_app);
                return Err("Chưa có kích thước cũ để khôi phục cho cửa sổ này.".to_string());
            };
            rect
        } else {
            last_window_frames()
                .lock()
                .unwrap()
                .insert(front_pid, (cur_pt.x, cur_pt.y, cur_sz.width, cur_sz.height));
            let visible = get_all_display_visible_bounds();
            if let Some((tx, ty)) = target_point {
                let disp_idx = find_visible_display_index(&visible, tx, ty);
                let eff = normalize_layout_name(layout);
                let rect = compute_layout_rect_on_visible_screen(visible[disp_idx], eff);
                snap_meta = Some((disp_idx, eff));
                rect
            } else {
                let prev_snap = last_snap_states().lock().unwrap().get(&front_pid).cloned();
                let res = compute_snap_for_window_on_visible_displays(
                    &visible,
                    layout,
                    (cur_pt.x, cur_pt.y, cur_sz.width, cur_sz.height),
                    true,
                    prev_snap.as_ref().map(|(i, l, r)| (*i, l.as_str(), *r)),
                );
                snap_meta = Some((res.display_idx, res.effective_layout));
                (res.x, res.y, res.w, res.h)
            }
        };

        // Temporarily disable AXEnhancedUserInterface if set (prevents Electron/Chrome animated resize lag/blocks)
        let attr_enh = make_cfstring("AXEnhancedUserInterface");
        let mut enh_val: CFTypeRef = std::ptr::null();
        let restore_enh = AXUIElementCopyAttributeValue(focused_app, attr_enh, &mut enh_val) == 0
            && !enh_val.is_null()
            && std::ptr::eq(enh_val, kCFBooleanTrue);
        if !enh_val.is_null() {
            CFRelease(enh_val);
        }
        if restore_enh {
            let _ = AXUIElementSetAttributeValue(focused_app, attr_enh, kCFBooleanFalse);
        }

        let new_pt = CGPoint { x: nx, y: ny };
        let new_sz = CGSize {
            width: nw,
            height: nh,
        };

        let ax_pos = AXValueCreate(K_AX_VALUE_CGPOINT_TYPE, &new_pt as *const _ as *const c_void);
        let ax_sz = AXValueCreate(K_AX_VALUE_CGSIZE_TYPE, &new_sz as *const _ as *const c_void);

        let e_pos1 = if !ax_pos.is_null() {
            AXUIElementSetAttributeValue(focused_win, attr_pos, ax_pos)
        } else {
            -1
        };
        let e_sz1 = if !ax_sz.is_null() {
            AXUIElementSetAttributeValue(focused_win, attr_size, ax_sz)
        } else {
            -1
        };
        let e_pos2 = if !ax_pos.is_null() {
            AXUIElementSetAttributeValue(focused_win, attr_pos, ax_pos)
        } else {
            -1
        };
        let e_sz2 = if !ax_sz.is_null() {
            AXUIElementSetAttributeValue(focused_win, attr_size, ax_sz)
        } else {
            -1
        };

        let effective_label = snap_meta.map(|(_, e)| e).unwrap_or(layout);
        if let Some((target_disp_idx, eff_layout)) = snap_meta {
            let mut after_pos_val: CFTypeRef = std::ptr::null();
            let mut after_size_val: CFTypeRef = std::ptr::null();
            let mut after_pt = CGPoint { x: nx, y: ny };
            let mut after_sz = CGSize {
                width: nw,
                height: nh,
            };
            if AXUIElementCopyAttributeValue(focused_win, attr_pos, &mut after_pos_val) == 0
                && !after_pos_val.is_null()
            {
                let _ = AXValueGetValue(
                    after_pos_val,
                    K_AX_VALUE_CGPOINT_TYPE,
                    &mut after_pt as *mut _ as *mut c_void,
                );
                CFRelease(after_pos_val);
            }
            if AXUIElementCopyAttributeValue(focused_win, attr_size, &mut after_size_val) == 0
                && !after_size_val.is_null()
            {
                let _ = AXValueGetValue(
                    after_size_val,
                    K_AX_VALUE_CGSIZE_TYPE,
                    &mut after_sz as *mut _ as *mut c_void,
                );
                CFRelease(after_size_val);
            }
            last_snap_states().lock().unwrap().insert(
                front_pid,
                (
                    target_disp_idx,
                    eff_layout.to_string(),
                    (after_pt.x, after_pt.y, after_sz.width, after_sz.height),
                ),
            );
        }

        if debug_edge_snap_enabled() {
            eprintln!(
                "[EDGE_SNAP][AX] pid={} layout={} eff={} target=({:.1},{:.1},{:.1},{:.1}) err=(p1={}, s1={}, p2={}, s2={}) enh={}",
                front_pid, layout, effective_label, nx, ny, nw, nh, e_pos1, e_sz1, e_pos2, e_sz2, restore_enh
            );
        }

        if restore_enh {
            let _ = AXUIElementSetAttributeValue(focused_app, attr_enh, kCFBooleanTrue);
        }

        if !ax_pos.is_null() {
            CFRelease(ax_pos);
        }
        if !ax_sz.is_null() {
            CFRelease(ax_sz);
        }

        CFRelease(attr_enh);
        CFRelease(attr_pos);
        CFRelease(attr_size);
        CFRelease(focused_win);
        CFRelease(focused_app);

        Ok(format!(
            "Đã áp dụng bố cục '{}' ({}x{} tại {},{})",
            effective_label, nw as i32, nh as i32, nx as i32, ny as i32
        ))
    }
}

fn get_frontmost_window_bounds(front_pid: i32) -> Option<(f64, f64, f64, f64)> {
    if front_pid <= 0 {
        return None;
    }
    let my_pid = std::process::id() as i32;
    if front_pid == my_pid {
        let mut found = None;
        unsafe {
            let arr = CGWindowListCopyWindowInfo(1 | 16, 0);
            if !arr.is_null() {
                let count = CFArrayGetCount(arr);
                let key_pid = make_cfstring("kCGWindowOwnerPID");
                let key_layer = make_cfstring("kCGWindowLayer");
                let key_bounds = make_cfstring("kCGWindowBounds");
                for i in 0..count {
                    let dict = CFArrayGetValueAtIndex(arr, i);
                    if dict.is_null() {
                        continue;
                    }
                    let mut pid_val = 0i32;
                    let pid_ref = CFDictionaryGetValue(dict, key_pid);
                    if !pid_ref.is_null() {
                        CFNumberGetValue(
                            pid_ref,
                            K_CF_NUMBER_SINT32_TYPE,
                            &mut pid_val as *mut _ as *mut c_void,
                        );
                    }
                    if pid_val != my_pid {
                        continue;
                    }
                    let mut layer_val = -1i32;
                    let layer_ref = CFDictionaryGetValue(dict, key_layer);
                    if !layer_ref.is_null() {
                        CFNumberGetValue(
                            layer_ref,
                            K_CF_NUMBER_SINT32_TYPE,
                            &mut layer_val as *mut _ as *mut c_void,
                        );
                    }
                    if layer_val != 0 {
                        continue;
                    }
                    let b_ref = CFDictionaryGetValue(dict, key_bounds);
                    if !b_ref.is_null() {
                        let mut r = CGRect::default();
                        if CGRectMakeWithDictionaryRepresentation(b_ref, &mut r)
                            && r.size.width > 200.0
                            && r.size.height > 150.0
                        {
                            found = Some((r.origin.x, r.origin.y, r.size.width, r.size.height));
                            break;
                        }
                    }
                }
                CFRelease(key_pid);
                CFRelease(key_layer);
                CFRelease(key_bounds);
                CFRelease(arr);
            }
        }
        return found;
    }

    unsafe {
        if !AXIsProcessTrusted() {
            return None;
        }
        let app = AXUIElementCreateApplication(front_pid);
        if app.is_null() {
            return None;
        }
        let attr_fw = make_cfstring("AXFocusedWindow");
        let mut win: CFTypeRef = std::ptr::null();
        let err = AXUIElementCopyAttributeValue(app, attr_fw, &mut win);
        CFRelease(attr_fw);

        if err != 0 || win.is_null() {
            let attr_mw = make_cfstring("AXMainWindow");
            let _ = AXUIElementCopyAttributeValue(app, attr_mw, &mut win);
            CFRelease(attr_mw);
        }
        if win.is_null() {
            let attr_wins = make_cfstring("AXWindows");
            let mut wins_arr: CFTypeRef = std::ptr::null();
            if AXUIElementCopyAttributeValue(app, attr_wins, &mut wins_arr) == 0
                && !wins_arr.is_null()
            {
                if CFArrayGetCount(wins_arr) > 0 {
                    let first = CFArrayGetValueAtIndex(wins_arr, 0);
                    if !first.is_null() {
                        #[link(name = "CoreFoundation", kind = "framework")]
                        extern "C" {
                            fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
                        }
                        win = CFRetain(first);
                    }
                }
                CFRelease(wins_arr);
            }
            CFRelease(attr_wins);
        }
        CFRelease(app);
        if win.is_null() {
            return None;
        }

        let attr_pos = make_cfstring("AXPosition");
        let attr_size = make_cfstring("AXSize");
        let mut pos_val: CFTypeRef = std::ptr::null();
        let mut size_val: CFTypeRef = std::ptr::null();
        let mut pt = CGPoint::default();
        let mut sz = CGSize::default();
        let ok_p = AXUIElementCopyAttributeValue(win, attr_pos, &mut pos_val) == 0
            && !pos_val.is_null()
            && AXValueGetValue(
                pos_val,
                K_AX_VALUE_CGPOINT_TYPE,
                &mut pt as *mut _ as *mut c_void,
            );
        let ok_s = AXUIElementCopyAttributeValue(win, attr_size, &mut size_val) == 0
            && !size_val.is_null()
            && AXValueGetValue(
                size_val,
                K_AX_VALUE_CGSIZE_TYPE,
                &mut sz as *mut _ as *mut c_void,
            );
        if !pos_val.is_null() {
            CFRelease(pos_val);
        }
        if !size_val.is_null() {
            CFRelease(size_val);
        }
        CFRelease(attr_pos);
        CFRelease(attr_size);
        CFRelease(win);
        if ok_p && ok_s {
            Some((pt.x, pt.y, sz.width, sz.height))
        } else {
            None
        }
    }
}

fn list_onscreen_layer0_windows() -> Vec<(u32, i32, f64, f64, f64, f64)> {
    let mut out = Vec::new();
    unsafe {
        let arr = CGWindowListCopyWindowInfo(1 | 16, 0);
        if !arr.is_null() {
            let count = CFArrayGetCount(arr);
            let key_num = make_cfstring("kCGWindowNumber");
            let key_pid = make_cfstring("kCGWindowOwnerPID");
            let key_layer = make_cfstring("kCGWindowLayer");
            let key_bounds = make_cfstring("kCGWindowBounds");
            for i in 0..count {
                let dict = CFArrayGetValueAtIndex(arr, i);
                if dict.is_null() {
                    continue;
                }
                let mut layer_val = -1i32;
                let layer_ref = CFDictionaryGetValue(dict, key_layer);
                if !layer_ref.is_null() {
                    CFNumberGetValue(
                        layer_ref,
                        K_CF_NUMBER_SINT32_TYPE,
                        &mut layer_val as *mut _ as *mut c_void,
                    );
                }
                if layer_val != 0 {
                    continue;
                }
                let mut pid_val = 0i32;
                let pid_ref = CFDictionaryGetValue(dict, key_pid);
                if !pid_ref.is_null() {
                    CFNumberGetValue(
                        pid_ref,
                        K_CF_NUMBER_SINT32_TYPE,
                        &mut pid_val as *mut _ as *mut c_void,
                    );
                }
                if pid_val <= 0 {
                    continue;
                }
                let mut win_num = 0i64;
                let num_ref = CFDictionaryGetValue(dict, key_num);
                if !num_ref.is_null() {
                    CFNumberGetValue(
                        num_ref,
                        K_CF_NUMBER_SINT64_TYPE,
                        &mut win_num as *mut _ as *mut c_void,
                    );
                }
                if win_num <= 0 {
                    continue;
                }
                let b_ref = CFDictionaryGetValue(dict, key_bounds);
                if !b_ref.is_null() {
                    let mut r = CGRect::default();
                    if CGRectMakeWithDictionaryRepresentation(b_ref, &mut r)
                        && r.size.width > 80.0
                        && r.size.height > 60.0
                    {
                        out.push((
                            win_num as u32,
                            pid_val,
                            r.origin.x,
                            r.origin.y,
                            r.size.width,
                            r.size.height,
                        ));
                    }
                }
            }
            CFRelease(key_num);
            CFRelease(key_pid);
            CFRelease(key_layer);
            CFRelease(key_bounds);
            CFRelease(arr);
        }
    }
    out
}

fn topmost_window_at_point(x: f64, y: f64) -> Option<(u32, i32, f64, f64, f64, f64)> {
    list_onscreen_layer0_windows().into_iter().find(|&(_, _, wx, wy, ww, wh)| {
        x >= wx && x <= wx + ww && y >= wy && y <= wy + wh
    })
}

fn find_window_bounds_by_id(win_id: u32) -> Option<(i32, f64, f64, f64, f64)> {
    list_onscreen_layer0_windows()
        .into_iter()
        .find(|&(id, _, _, _, _, _)| id == win_id)
        .map(|(_, pid, wx, wy, ww, wh)| (pid, wx, wy, ww, wh))
}

/// Snapshot the window under cursor (or frontmost window) when a left-mouse drag begins,
/// so `try_edge_snap_frontmost_window_with_drag` can reliably tell window moves apart from content/resize drags.
pub fn record_edge_snap_drag_start() {
    record_edge_snap_drag_start_seq(0, 0.0, 0.0);
}

/// Monotonically-sequenced drag start recorder preventing stale threads from overwriting newer drags.
pub fn record_edge_snap_drag_start_seq(seq: u64, cursor_x: f64, cursor_y: f64) {
    if seq != 0 && seq <= CONSUMED_DRAG_SEQ.load(Ordering::SeqCst) {
        return;
    }
    let snapped = if seq != 0 {
        topmost_window_at_point(cursor_x, cursor_y)
    } else {
        None
    };
    let captured = if let Some((win_id, pid, x, y, w, h)) = snapped {
        Some((win_id, pid, x, y, w, h))
    } else {
        let front_pid = frontmost_application_pid();
        get_frontmost_window_bounds(front_pid).map(|(x, y, w, h)| (0u32, front_pid, x, y, w, h))
    };
    if debug_edge_snap_enabled() {
        eprintln!(
            "[EDGE_SNAP][WIN] record_drag_start seq={} cursor=({:.1},{:.1}) captured={:?}",
            seq, cursor_x, cursor_y, captured
        );
    }
    if seq != 0 && seq <= CONSUMED_DRAG_SEQ.load(Ordering::SeqCst) {
        return;
    }
    let mut guard = drag_start_win_lock().lock().unwrap();
    if let Some((prev_seq, _, _, _, _, _, _)) = *guard {
        if seq != 0 && prev_seq > seq {
            return;
        }
    }
    *guard = captured.map(|(win_id, pid, x, y, w, h)| (seq, win_id, pid, x, y, w, h));
}

/// Pure helper distinguishing genuine window-move drags (including upward drags clamped at the menu bar
/// and dragging previously unfocused windows) from text selections and window edge/corner resizes.
pub fn is_valid_edge_snap_drag(
    start_cursor: (f64, f64),
    end_cursor: (f64, f64),
    front_pid: i32,
    end_win: (f64, f64, f64, f64),
    start_snap: Option<(i32, f64, f64, f64, f64)>,
    require_drag_dist: bool,
) -> bool {
    let (start_x, start_y) = start_cursor;
    let (end_x, end_y) = end_cursor;
    let (wx, wy, ww, wh) = end_win;

    if require_drag_dist && (end_x - start_x).hypot(end_y - start_y) <= 12.0 {
        return false;
    }

    if let Some((spid, sx, sy, sw, sh)) = start_snap {
        if spid == front_pid {
            let moved = (wx - sx).abs() > 6.0 || (wy - sy).abs() > 6.0;
            let right_edge_moved = ((wx + ww) - (sx + sw)).abs() > 4.0;
            let bottom_edge_moved = ((wy + wh) - (sy + sh)).abs() > 4.0;
            if moved && (right_edge_moved || bottom_edge_moved) {
                return true;
            }
            let started_in_titlebar =
                start_x >= sx - 24.0 && start_x <= sx + sw + 24.0 && start_y >= sy - 16.0 && start_y <= sy + 44.0;
            let ended_in_titlebar =
                end_x >= wx - 48.0 && end_x <= wx + ww + 48.0 && end_y >= wy - 64.0 && end_y <= wy + 80.0;
            let same_size = (ww - sw).abs() <= 4.0 && (wh - sh).abs() <= 4.0;
            let upward_clamped_drag = started_in_titlebar
                && ended_in_titlebar
                && same_size
                && end_y < start_y - 8.0
                && end_y <= sy + 8.0
                && (wy - sy).abs() <= 6.0;
            return upward_clamped_drag;
        }
    }

    // Background window clicked & dragged straight to edge (or drag-start wasn't captured yet)
    end_x >= wx - 48.0 && end_x <= wx + ww + 48.0 && end_y >= wy - 64.0 && end_y <= wy + 120.0
}

/// Non-destructively compute the ghost snap preview `(x, y, w, h, layout)` while a window is being dragged.
/// Returns `None` if cursor isn't in an edge snap zone or the current drag is a text selection / window resize.
pub fn preview_edge_snap_for_drag(
    seq: u64,
    start_x: f64,
    start_y: f64,
    cursor_x: f64,
    cursor_y: f64,
) -> Option<(f64, f64, f64, f64, &'static str)> {
    if (cursor_x - start_x).hypot(cursor_y - start_y) <= 12.0 {
        return None;
    }

    let paired = get_all_display_full_and_visible_bounds();
    let full_displays: Vec<CGRect> = paired.iter().map(|(f, _)| *f).collect();
    let visible_displays: Vec<CGRect> = paired.iter().map(|(_, v)| *v).collect();
    let layout =
        detect_edge_snap_layout_with_visible(&full_displays, &visible_displays, cursor_x, cursor_y)?;

    let taken = {
        let guard = drag_start_win_lock().lock().unwrap();
        match *guard {
            Some((s, win_id, spid, sx, sy, sw, sh)) if seq == 0 || s == seq => {
                Some((win_id, spid, sx, sy, sw, sh))
            }
            _ => None,
        }
    };
    let Some(taken_val) = taken else {
        return None;
    };

    let tracked_win_id = taken_val.0;
    let end_by_id = if tracked_win_id != 0 {
        find_window_bounds_by_id(tracked_win_id)
    } else {
        None
    };

    let (target_pid, end_win) = if let Some((pid, wx, wy, ww, wh)) = end_by_id {
        (pid, (wx, wy, ww, wh))
    } else {
        let front_pid = frontmost_application_pid();
        let bounds = get_frontmost_window_bounds(front_pid)?;
        (front_pid, bounds)
    };

    let start_snap = Some((taken_val.1, taken_val.2, taken_val.3, taken_val.4, taken_val.5));
    if !is_valid_edge_snap_drag(
        (start_x, start_y),
        (cursor_x, cursor_y),
        target_pid,
        end_win,
        start_snap,
        true,
    ) {
        return None;
    }

    let (nx, ny, nw, nh) =
        compute_snap_rect_for_visible_displays(&visible_displays, layout, cursor_x, cursor_y);
    Some((nx, ny, nw, nh, layout))
}

/// Check if the frontmost window was dragged to a screen edge/corner and snap it.
pub fn try_edge_snap_frontmost_window_at(x: f64, y: f64) -> Result<Option<String>, String> {
    try_edge_snap_frontmost_window_internal(0, (x, y), (x, y), false)
}

/// Sequenced edge-snap check using drag start & release cursor positions.
pub fn try_edge_snap_frontmost_window_with_drag(
    seq: u64,
    start_x: f64,
    start_y: f64,
    x: f64,
    y: f64,
) -> Result<Option<String>, String> {
    try_edge_snap_frontmost_window_internal(seq, (start_x, start_y), (x, y), true)
}

fn try_edge_snap_frontmost_window_internal(
    seq: u64,
    start_cursor: (f64, f64),
    end_cursor: (f64, f64),
    require_drag_dist: bool,
) -> Result<Option<String>, String> {
    if seq != 0 {
        CONSUMED_DRAG_SEQ.fetch_max(seq, Ordering::SeqCst);
    }

    // Allow AppKit / WindowServer to finish processing LeftMouseUp & exit its modal window-drag loop
    std::thread::sleep(std::time::Duration::from_millis(45));

    let (x, y) = end_cursor;
    let paired = get_all_display_full_and_visible_bounds();
    let full_displays: Vec<CGRect> = paired.iter().map(|(f, _)| *f).collect();
    let visible_displays: Vec<CGRect> = paired.iter().map(|(_, v)| *v).collect();
    let layout_opt =
        detect_edge_snap_layout_with_visible(&full_displays, &visible_displays, x, y);
    if debug_edge_snap_enabled() {
        eprintln!(
            "[EDGE_SNAP][WIN] seq={} at ({:.1}, {:.1}) layout={:?} full={:?} vis={:?}",
            seq, x, y, layout_opt, full_displays, visible_displays
        );
    }
    let Some(layout) = layout_opt else {
        *drag_start_win_lock().lock().unwrap() = None;
        return Ok(None);
    };

    let taken = {
        let mut guard = drag_start_win_lock().lock().unwrap();
        let t = guard.take();
        match t {
            Some((s, win_id, spid, sx, sy, sw, sh)) if seq == 0 || s == seq => {
                Some((win_id, spid, sx, sy, sw, sh))
            }
            _ => None,
        }
    };

    let tracked_win_id = taken.as_ref().map(|t| t.0).unwrap_or(0);
    let end_by_id = if tracked_win_id != 0 {
        find_window_bounds_by_id(tracked_win_id)
    } else {
        None
    };

    let (target_pid, end_win, exact_window_matched) = if let Some((pid, wx, wy, ww, wh)) = end_by_id {
        (pid, (wx, wy, ww, wh), true)
    } else {
        let front_pid = frontmost_application_pid();
        let Some(bounds) = get_frontmost_window_bounds(front_pid) else {
            if debug_edge_snap_enabled() {
                eprintln!(
                    "[EDGE_SNAP][WIN] get_frontmost_window_bounds returned None for front_pid={}",
                    front_pid
                );
            }
            return Ok(None);
        };
        (front_pid, bounds, false)
    };

    let start_snap = taken.map(|(_, spid, sx, sy, sw, sh)| (spid, sx, sy, sw, sh));
    let is_window_move = is_valid_edge_snap_drag(
        start_cursor,
        end_cursor,
        target_pid,
        end_win,
        start_snap,
        require_drag_dist,
    );
    if debug_edge_snap_enabled() {
        eprintln!(
            "[EDGE_SNAP][WIN] seq={} win_id={} target_pid={} win={:?} start_snap={:?} is_window_move={}",
            seq, tracked_win_id, target_pid, end_win, start_snap, is_window_move
        );
    }

    if !is_window_move {
        return Ok(None);
    }

    LAST_WINDOW_MOVE_AT_MS.store(current_unix_ms(), Ordering::Relaxed);
    let expected_bounds = if exact_window_matched {
        Some(end_win)
    } else {
        None
    };
    snap_window_for_pid_at(layout, Some((x, y)), Some(target_pid), expected_bounds)?;
    Ok(Some(layout.to_string()))
}

