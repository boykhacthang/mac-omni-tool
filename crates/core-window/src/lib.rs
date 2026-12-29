//! `core-window`: Window Tiling (`1/2`, `1/4`, `2/3`, `Center`, `Maximize`, `Next Display`),
//! Alt-Tab Live Preview window enumeration, and macOS TCC permission helpers.

pub mod ffi;
pub mod models;
pub mod permissions;
pub mod shortcuts;
pub mod switcher;
pub mod tiling;

pub use ffi::{CGPoint, CGRect, CGSize};
pub use models::{OpenWindowItem, PermissionStatus, WindowShortcutBinding};
pub use permissions::{
    get_permissions_status, is_accessibility_trusted, is_full_disk_access_granted,
    is_screen_recording_granted, prompt_accessibility_if_needed,
    register_current_app_with_launch_services, request_or_open_permission,
    reset_and_request_permissions,
};
pub use shortcuts::{
    default_window_shortcuts, get_window_shortcuts, replace_window_shortcuts,
    reset_window_shortcuts, update_window_shortcut,
};
pub use switcher::{focus_window, list_open_windows};
pub use tiling::{
    compute_snap_for_window_on_visible_displays, compute_snap_rect,
    compute_snap_rect_for_displays, compute_snap_rect_for_visible_displays,
    detect_edge_snap_layout, detect_edge_snap_layout_with_visible,
    find_adjacent_horizontal_display, frontmost_application_pid, get_all_display_bounds,
    get_all_display_full_and_visible_bounds, get_all_display_visible_bounds,
    is_valid_edge_snap_drag, preview_edge_snap_for_drag, primary_display_height,
    record_edge_snap_drag_start, record_edge_snap_drag_start_seq,
    register_own_window_snap_callback, snap_focused_window, snap_focused_window_at,
    try_edge_snap_frontmost_window_at, try_edge_snap_frontmost_window_with_drag,
    was_recent_window_drag_within_ms, WindowSnapResult,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_snap_rect_layouts() {
        let displays = vec![
            CGRect {
                origin: CGPoint { x: 0.0, y: 0.0 },
                size: CGSize {
                    width: 1440.0,
                    height: 925.0, // usable sh = 900.0 after 25px menu bar
                },
            },
            CGRect {
                origin: CGPoint { x: 1440.0, y: 0.0 },
                size: CGSize {
                    width: 1920.0,
                    height: 1105.0, // usable sh = 1080.0
                },
            },
        ];

        // Left half on display 0
        let (x, y, w, h) = compute_snap_rect_for_displays(&displays, "left_half", 200.0, 200.0);
        assert_eq!((x, y, w, h), (0.0, 25.0, 720.0, 900.0));

        // Right half on display 0
        let (x, y, w, h) = compute_snap_rect_for_displays(&displays, "right_half", 200.0, 200.0);
        assert_eq!((x, y, w, h), (720.0, 25.0, 720.0, 900.0));

        // Center (75% width, full usable height) on display 0 (Ctrl+Option+C)
        let (cx, cy, cw, ch) = compute_snap_rect_for_displays(&displays, "center", 200.0, 200.0);
        assert_eq!(cw, 1080.0);
        assert_eq!(ch, 900.0);
        assert_eq!(cx, 180.0);
        assert_eq!(cy, 25.0);

        // Next display from display 0 -> moves to display 1
        let (nx, ny, nw, nh) =
            compute_snap_rect_for_displays(&displays, "next_display", 200.0, 200.0);
        assert_eq!((nx, ny, nw, nh), (1440.0, 25.0, 1920.0, 1080.0));
    }

    #[test]
    fn test_window_shortcuts_conflict_detection() {
        let defaults = default_window_shortcuts();
        assert_eq!(defaults.len(), 14);
        let center_binding = defaults
            .iter()
            .find(|b| b.action == "center")
            .expect("center action must exist");
        assert_eq!(center_binding.shortcut, "Ctrl+Option+C");

        // Trying to assign Ctrl+Option+Left (already used by left_half) to right_half should fail
        let _ = reset_window_shortcuts();
        let err = update_window_shortcut("right_half", "Ctrl+Option+Left", true);
        assert!(err.is_err());
    }

    #[test]
    fn test_visible_frame_and_edge_snap_detection() {
        // Simulates a MacBook with 37px Notch Menu Bar + 60px bottom Dock + 50px left Dock
        let visible = vec![CGRect {
            origin: CGPoint { x: 50.0, y: 37.0 },
            size: CGSize {
                width: 1390.0,
                height: 803.0,
            },
        }];
        let (lx, ly, lw, lh) =
            compute_snap_rect_for_visible_displays(&visible, "left_half", 200.0, 200.0);
        assert_eq!((lx, ly, lw, lh), (50.0, 37.0, 695.0, 803.0));

        let (mx, my, mw, mh) =
            compute_snap_rect_for_visible_displays(&visible, "maximize", 200.0, 200.0);
        assert_eq!((mx, my, mw, mh), (50.0, 37.0, 1390.0, 803.0));

        // Edge snap detection across full display bounds
        let full = vec![CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize {
                width: 1440.0,
                height: 900.0,
            },
        }];
        assert_eq!(detect_edge_snap_layout(&full, 5.0, 5.0), Some("top_left"));
        assert_eq!(detect_edge_snap_layout(&full, 1435.0, 5.0), Some("top_right"));
        assert_eq!(detect_edge_snap_layout(&full, 5.0, 895.0), Some("bottom_left"));
        assert_eq!(detect_edge_snap_layout(&full, 1435.0, 895.0), Some("bottom_right"));
        assert_eq!(detect_edge_snap_layout(&full, 4.0, 450.0), Some("left_half"));
        assert_eq!(detect_edge_snap_layout(&full, 1436.0, 450.0), Some("right_half"));
        assert_eq!(detect_edge_snap_layout(&full, 720.0, 4.0), Some("maximize"));
        assert_eq!(detect_edge_snap_layout(&full, 720.0, 450.0), None);

        // Notch screen Menu Bar bump (visible_top = 37.0)
        assert_eq!(
            detect_edge_snap_layout_with_visible(&full, &visible, 720.0, 38.0),
            Some("maximize")
        );
        assert_eq!(
            detect_edge_snap_layout_with_visible(&full, &visible, 25.0, 38.0),
            Some("top_left")
        );
        assert_eq!(
            detect_edge_snap_layout_with_visible(&full, &visible, 1415.0, 38.0),
            Some("top_right")
        );

        // Dual-monitor layout: external 1080p on left (-1920..0, -98..982), Notch MacBook on right (0..1512, 0..982)
        let dual_full = vec![
            CGRect {
                origin: CGPoint { x: 0.0, y: 0.0 },
                size: CGSize {
                    width: 1512.0,
                    height: 982.0,
                },
            },
            CGRect {
                origin: CGPoint {
                    x: -1920.0,
                    y: -98.0,
                },
                size: CGSize {
                    width: 1920.0,
                    height: 1080.0,
                },
            },
        ];
        let dual_vis = vec![
            CGRect {
                origin: CGPoint { x: 0.0, y: 33.0 },
                size: CGSize {
                    width: 1512.0,
                    height: 889.0,
                },
            },
            CGRect {
                origin: CGPoint {
                    x: -1920.0,
                    y: -98.0,
                },
                size: CGSize {
                    width: 1920.0,
                    height: 1080.0,
                },
            },
        ];
        assert_eq!(
            detect_edge_snap_layout_with_visible(&dual_full, &dual_vis, -1915.0, 400.0),
            Some("left_half")
        );
        // Shared border x=0: -5 belongs strictly to left monitor's right edge!
        assert_eq!(
            detect_edge_snap_layout_with_visible(&dual_full, &dual_vis, -5.0, 400.0),
            Some("right_half")
        );
        assert_eq!(
            detect_edge_snap_layout_with_visible(&dual_full, &dual_vis, 5.0, 400.0),
            Some("left_half")
        );
        assert_eq!(
            detect_edge_snap_layout_with_visible(&dual_full, &dual_vis, 1508.0, 400.0),
            Some("right_half")
        );
        assert_eq!(
            detect_edge_snap_layout_with_visible(&dual_full, &dual_vis, 750.0, 35.0),
            Some("maximize")
        );
        assert_eq!(
            detect_edge_snap_layout_with_visible(&dual_full, &dual_vis, -900.0, -95.0),
            Some("maximize")
        );
        // Top-left & top-right edge bands -> top_half (1/2 top), bottom center -> bottom_half (1/2 bottom)
        assert_eq!(
            detect_edge_snap_layout_with_visible(&dual_full, &dual_vis, -1600.0, -95.0),
            Some("top_half")
        );
        assert_eq!(
            detect_edge_snap_layout_with_visible(&dual_full, &dual_vis, 200.0, 36.0),
            Some("top_half")
        );
        assert_eq!(
            detect_edge_snap_layout_with_visible(&dual_full, &dual_vis, 1250.0, 36.0),
            Some("top_half")
        );
        assert_eq!(
            detect_edge_snap_layout_with_visible(&dual_full, &dual_vis, -960.0, 975.0),
            Some("bottom_half")
        );
        assert_eq!(
            detect_edge_snap_layout_with_visible(&dual_full, &dual_vis, 756.0, 916.0),
            Some("bottom_half")
        );
    }

    #[test]
    fn test_is_valid_edge_snap_drag_cases() {
        // 1. Normal titlebar drag to left edge -> valid
        assert!(is_valid_edge_snap_drag(
            (400.0, 212.0),
            (5.0, 400.0),
            100,
            (-200.0, 388.0, 700.0, 480.0),
            Some((100, 100.0, 200.0, 700.0, 480.0)),
            true
        ));

        // 2. Clamped-top straight-up drag into Menu Bar -> valid even when wy == sy
        assert!(is_valid_edge_snap_drag(
            (500.0, 45.0),
            (500.0, 10.0),
            100,
            (200.0, 33.0, 800.0, 600.0),
            Some((100, 200.0, 33.0, 800.0, 600.0)),
            true
        ));

        // 3. Horizontal Chrome tab drag inside titlebar without moving window -> rejected!
        assert!(!is_valid_edge_snap_drag(
            (1300.0, 45.0),
            (1505.0, 45.0),
            100,
            (200.0, 33.0, 1312.0, 800.0),
            Some((100, 200.0, 33.0, 1312.0, 800.0)),
            true
        ));

        // 4. Right-edge window resize (top-left anchored) -> rejected!
        assert!(!is_valid_edge_snap_drag(
            (900.0, 300.0),
            (1508.0, 300.0),
            100,
            (200.0, 100.0, 1308.0, 600.0),
            Some((100, 200.0, 100.0, 700.0, 600.0)),
            true
        ));

        // 5. Left-edge window resize (right edge anchored) -> rejected!
        assert!(!is_valid_edge_snap_drag(
            (200.0, 300.0),
            (5.0, 300.0),
            100,
            (5.0, 100.0, 895.0, 600.0),
            Some((100, 200.0, 100.0, 700.0, 600.0)),
            true
        ));

        // 6. Content text selection inside window body -> rejected!
        assert!(!is_valid_edge_snap_drag(
            (400.0, 400.0),
            (5.0, 400.0),
            100,
            (0.0, 100.0, 1000.0, 700.0),
            Some((100, 0.0, 100.0, 1000.0, 700.0)),
            true
        ));

        // 7. Upward text drag from Chrome address bar / top content without moving window -> rejected!
        assert!(!is_valid_edge_snap_drag(
            (500.0, 101.0),
            (500.0, 51.0),
            100,
            (200.0, 33.0, 1000.0, 700.0),
            Some((100, 200.0, 33.0, 1000.0, 700.0)),
            true
        ));

        // 7. Previously unfocused background window clicked in header & dragged to corner -> valid
        assert!(is_valid_edge_snap_drag(
            (500.0, 212.0),
            (1505.0, 880.0),
            200,
            (950.0, 820.0, 700.0, 480.0),
            Some((100, 100.0, 100.0, 700.0, 600.0)),
            true
        ));
    }

    #[test]
    fn test_cross_display_left_right_half_stepping() {
        let mk_disp = |x: f64, y: f64, w: f64, h: f64| CGRect {
            origin: CGPoint { x, y },
            size: CGSize {
                width: w,
                height: h,
            },
        };

        // 1. Two monitors left-to-right (D0: 0..1440, D1: 1440..3360)
        let dual_lr = vec![mk_disp(0.0, 25.0, 1440.0, 875.0), mk_disp(1440.0, 0.0, 1920.0, 1080.0)];

        // Floating window on D0 -> right_half on D0
        let s1 = compute_snap_for_window_on_visible_displays(
            &dual_lr,
            "right_half",
            (100.0, 100.0, 800.0, 600.0),
            true,
            None,
        );
        assert_eq!((s1.display_idx, s1.effective_layout, s1.x, s1.w), (0, "right_half", 720.0, 720.0));

        // Already at D0 right_half -> jumps to D1 left_half
        let s2 = compute_snap_for_window_on_visible_displays(
            &dual_lr,
            "right_half",
            (s1.x, s1.y, s1.w, s1.h),
            true,
            None,
        );
        assert_eq!((s2.display_idx, s2.effective_layout, s2.x, s2.w), (1, "left_half", 1440.0, 960.0));

        // At D1 left_half -> right_half moves to D1 right_half
        let s3 = compute_snap_for_window_on_visible_displays(
            &dual_lr,
            "right_half",
            (s2.x, s2.y, s2.w, s2.h),
            true,
            None,
        );
        assert_eq!((s3.display_idx, s3.effective_layout, s3.x, s3.w), (1, "right_half", 2400.0, 960.0));

        // Rightmost half of rightmost display -> clamped
        let s4 = compute_snap_for_window_on_visible_displays(
            &dual_lr,
            "right_half",
            (s3.x, s3.y, s3.w, s3.h),
            true,
            None,
        );
        assert_eq!((s4.display_idx, s4.effective_layout, s4.x, s4.w), (1, "right_half", 2400.0, 960.0));

        // Going back left: D1 right_half -> D1 left_half -> D0 right_half -> D0 left_half -> clamped
        let b1 = compute_snap_for_window_on_visible_displays(
            &dual_lr,
            "left_half",
            (s4.x, s4.y, s4.w, s4.h),
            true,
            None,
        );
        assert_eq!((b1.display_idx, b1.effective_layout, b1.x, b1.w), (1, "left_half", 1440.0, 960.0));

        let b2 = compute_snap_for_window_on_visible_displays(
            &dual_lr,
            "left_half",
            (b1.x, b1.y, b1.w, b1.h),
            true,
            None,
        );
        assert_eq!((b2.display_idx, b2.effective_layout, b2.x, b2.w), (0, "right_half", 720.0, 720.0));

        let b3 = compute_snap_for_window_on_visible_displays(
            &dual_lr,
            "left_half",
            (b2.x, b2.y, b2.w, b2.h),
            true,
            None,
        );
        assert_eq!((b3.display_idx, b3.effective_layout, b3.x, b3.w), (0, "left_half", 0.0, 720.0));

        let b4 = compute_snap_for_window_on_visible_displays(
            &dual_lr,
            "left_half",
            (b3.x, b3.y, b3.w, b3.h),
            true,
            None,
        );
        assert_eq!((b4.display_idx, b4.effective_layout, b4.x, b4.w), (0, "left_half", 0.0, 720.0));

        // 2. Unsorted NSScreen order: primary D0 on right (0..1512), external D1 on left (-1920..0)
        let dual_unsorted = vec![
            mk_disp(0.0, 33.0, 1512.0, 889.0),
            mk_disp(-1920.0, -98.0, 1920.0, 1080.0),
        ];
        let u_right = compute_snap_for_window_on_visible_displays(
            &dual_unsorted,
            "right_half",
            (-960.0, -98.0, 960.0, 1080.0),
            true,
            None,
        );
        assert_eq!((u_right.display_idx, u_right.effective_layout, u_right.x), (0, "left_half", 0.0));

        let u_left = compute_snap_for_window_on_visible_displays(
            &dual_unsorted,
            "left_half",
            (0.0, 33.0, 756.0, 889.0),
            true,
            None,
        );
        assert_eq!((u_left.display_idx, u_left.effective_layout, u_left.x), (1, "right_half", -960.0));

        // 3. Three monitors in a row (-1920..0, 0..1512, 1512..3432)
        let triple = vec![
            mk_disp(1512.0, 0.0, 1920.0, 1080.0),
            mk_disp(0.0, 0.0, 1512.0, 982.0),
            mk_disp(-1920.0, 0.0, 1920.0, 1080.0),
        ];
        assert_eq!(find_adjacent_horizontal_display(&triple, 2, true), Some(1));
        assert_eq!(find_adjacent_horizontal_display(&triple, 1, true), Some(0));
        assert_eq!(find_adjacent_horizontal_display(&triple, 0, true), None);
        assert_eq!(find_adjacent_horizontal_display(&triple, 0, false), Some(1));
        assert_eq!(find_adjacent_horizontal_display(&triple, 1, false), Some(2));
        assert_eq!(find_adjacent_horizontal_display(&triple, 2, false), None);

        // 4. Vertically stacked monitors do NOT jump horizontally
        let stacked = vec![
            mk_disp(0.0, 0.0, 1440.0, 900.0),
            mk_disp(0.0, -1080.0, 1920.0, 1080.0),
        ];
        assert_eq!(find_adjacent_horizontal_display(&stacked, 0, true), None);
        assert_eq!(find_adjacent_horizontal_display(&stacked, 0, false), None);
        let st_r = compute_snap_for_window_on_visible_displays(
            &stacked,
            "right_half",
            (720.0, 0.0, 720.0, 900.0),
            true,
            None,
        );
        assert_eq!((st_r.display_idx, st_r.effective_layout), (0, "right_half"));

        // 5. Terminal cell-rounding tolerance (14px width, 20px height offset) still jumps
        let term = compute_snap_for_window_on_visible_displays(
            &dual_lr,
            "right_half",
            (720.0, 25.0, 706.0, 855.0),
            true,
            None,
        );
        assert_eq!((term.display_idx, term.effective_layout, term.x), (1, "left_half", 1440.0));

        // 6. Min-width clamped app (900px wide on 1512px screen) jumps via last_snap if unmoved,
        //    but does NOT jump after user moves it elsewhere
        let clamped_rect = (612.0, 33.0, 900.0, 889.0);
        let cl_jump = compute_snap_for_window_on_visible_displays(
            &dual_unsorted,
            "right_half",
            clamped_rect,
            true,
            Some((0, "right_half", clamped_rect)),
        );
        // D0 is rightmost in dual_unsorted; test with dual_lr-like right neighbor
        let dual_minw = vec![
            mk_disp(0.0, 33.0, 1512.0, 889.0),
            mk_disp(1512.0, 0.0, 1920.0, 1080.0),
        ];
        assert_eq!((cl_jump.display_idx, cl_jump.effective_layout), (0, "right_half"));
        let cl_jump2 = compute_snap_for_window_on_visible_displays(
            &dual_minw,
            "right_half",
            clamped_rect,
            true,
            Some((0, "right_half", clamped_rect)),
        );
        assert_eq!((cl_jump2.display_idx, cl_jump2.effective_layout, cl_jump2.x), (1, "left_half", 1512.0));
        let cl_moved = compute_snap_for_window_on_visible_displays(
            &dual_minw,
            "right_half",
            (100.0, 120.0, 900.0, 889.0),
            true,
            Some((0, "right_half", clamped_rect)),
        );
        assert_eq!((cl_moved.display_idx, cl_moved.effective_layout, cl_moved.x), (0, "right_half", 756.0));

        // 7. allow_cross_display = false (mouse edge-snap drop) stays on current display
        let no_cross = compute_snap_for_window_on_visible_displays(
            &dual_lr,
            "right_half",
            (720.0, 25.0, 720.0, 875.0),
            false,
            None,
        );
        assert_eq!((no_cross.display_idx, no_cross.effective_layout, no_cross.x), (0, "right_half", 720.0));

        // 8. Non-half layouts (maximize, two_thirds_left, top_right) snap to half on current display first
        for non_half in [
            (0.0, 25.0, 1440.0, 875.0),
            (0.0, 25.0, 960.0, 875.0),
            (720.0, 25.0, 720.0, 438.0),
        ] {
            let nh = compute_snap_for_window_on_visible_displays(
                &dual_lr,
                "right_half",
                non_half,
                true,
                None,
            );
            assert_eq!((nh.display_idx, nh.effective_layout, nh.x), (0, "right_half", 720.0));
        }
    }
}
