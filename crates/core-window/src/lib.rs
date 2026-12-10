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
    compute_snap_rect, compute_snap_rect_for_displays, compute_snap_rect_for_visible_displays,
    detect_edge_snap_layout, detect_edge_snap_layout_with_visible, frontmost_application_pid,
    get_all_display_bounds, get_all_display_full_and_visible_bounds,
    get_all_display_visible_bounds, is_valid_edge_snap_drag, preview_edge_snap_for_drag,
    primary_display_height, record_edge_snap_drag_start, record_edge_snap_drag_start_seq,
    register_own_window_snap_callback, snap_focused_window, snap_focused_window_at,
    try_edge_snap_frontmost_window_at, try_edge_snap_frontmost_window_with_drag,
    was_recent_window_drag_within_ms,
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
}
