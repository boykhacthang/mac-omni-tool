use crate::events::AppUserEvent;
use crate::gpu_ui::{
    badge_pill, card_frame, danger_button, draw_window_layout_icon, equal_card_columns,
    equal_sub_card_columns, format_bytes, label_with_tip, nav_sidebar_button, palette,
    pill_tab_button, pill_tabs_frame, primary_button, progress_bar_styled, render_floating_toast,
    sanitize_ui_text, secondary_button, setting_row_split, shortcut_recorder_button,
    shorten_middle, sub_card_frame, thin_divider, tip_badge, toggle_switch, truncated_name_label,
    NavIconKind,
};
use crate::i18n::{
    available_locales, current_locale_meta, is_light_theme, is_vi, set_lang, set_theme, t, tf,
    translate_audio_kind, translate_power_source, translate_window_action,
    translate_window_category,
};
use crate::macos_window::{
    decode_data_url_or_path_to_rgba8, decode_image_bytes_to_rgba8_max_size, APP_ICON_PNG,
};
use crate::updater::{UpdateCheckResult, CURRENT_VERSION};
use egui::{
    Color32, ColorImage, ComboBox, FontId, Key, Margin, RichText, Rounding, ScrollArea, Sense,
    Stroke, TextureHandle, TextureOptions,
};
use egui_winit::winit::event_loop::EventLoopProxy;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DashboardTab {
    Displays,
    Hardware,
    Clipboard,
    Tiling,
    Mouse,
    Cleaner,
    Settings,
}

impl DashboardTab {
    pub fn from_name(name: &str) -> Self {
        match name {
            "displays" | "display" => Self::Displays,
            "hardware" | "monitor" => Self::Hardware,
            "clipboard" => Self::Clipboard,
            "tiling" | "window" | "windows" => Self::Tiling,
            "mouse" | "input" => Self::Mouse,
            "cleaner" => Self::Cleaner,
            "settings" => Self::Settings,
            _ => Self::Displays,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DisplaySubTab {
    Displays,
    Audio,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HardwareSubTab {
    Overview,
    Processes,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MouseSubTab {
    Buttons,
    SmoothScroll,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CleanerSubTab {
    Junk,
    Duplicates,
    Apps,
    LargeFiles,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsSubTab {
    Shortcuts,
    System,
}

#[derive(Clone)]
pub enum ShortcutRecordTarget {
    WindowTiling(String),
    ConfigField(String),
}

#[derive(Clone, Debug)]
pub enum CleanerConfirmAction {
    EmptyTrash {
        item_count: usize,
        total_mb: f64,
    },
    CleanJunk {
        paths: Vec<String>,
        total_mb: f64,
        also_empty_trash: bool,
    },
    DeleteDuplicates {
        paths: Vec<String>,
        total_mb: f64,
        also_empty_trash: bool,
    },
    DeleteLargeFiles {
        paths: Vec<String>,
        total_mb: f64,
        also_empty_trash: bool,
    },
    UninstallApp {
        app: core_cleaner::InstalledAppInfo,
        also_empty_trash: bool,
    },
    CleanOrphans {
        count: usize,
    },
}

#[allow(dead_code)]
pub struct DashboardState {
    pub active_tab: DashboardTab,
    pub app_icon_tex: Option<TextureHandle>,
    pub toast: Option<(String, Instant)>,
    pub show_about_modal: bool,

    // Tab 1: Displays & Audio
    pub display_subtab: DisplaySubTab,
    pub display_state: core_display::DisplaySystemState,
    pub audio_state: core_display::AudioSystemState,
    pub last_display_refresh: Instant,
    pub last_audio_refresh: Instant,

    // Tab 2: Hardware & Processes
    pub hw_subtab: HardwareSubTab,
    pub hw_data: Option<core_monitor::HardwareDashboardData>,
    pub hw_sort_by: String,
    pub hw_limit: usize,
    pub hw_process_filter: String,
    pub hw_show_all_sensors: bool,
    pub hw_auto_refresh: bool,
    pub hw_interval_sec: u64,
    pub last_hw_refresh: Instant,

    // Tab 3: Clipboard
    pub clip_query: String,
    pub clip_filter: String,
    pub clip_page: usize,
    pub clip_page_size: usize,
    pub clip_result: core_clipboard::ClipboardPageResult,
    pub clip_stats: core_clipboard::ClipboardStats,
    pub clip_settings: core_clipboard::ClipboardSettings,
    pub clip_show_privacy: bool,
    pub clip_new_exclude_bundle: String,
    pub clip_textures: HashMap<i64, TextureHandle>,
    pub last_clip_refresh: Instant,

    // Tab 4: Window Tiling
    pub tiling_category: String,
    pub window_shortcuts: Vec<core_window::WindowShortcutBinding>,

    // Tab 5: Mouse & Shortcuts
    pub mouse_subtab: MouseSubTab,
    pub mouse_selected_profile: String, // "global" or bundle_id
    pub mouse_selected_btn: String,     // "forward", "back", "middle", "chord"
    pub show_app_picker_modal: bool,
    pub installed_gui_apps: Vec<core_input::RunningAppItem>,
    pub app_picker_filter: String,
    pub input_cfg: core_input::InputAutomationConfig,
    pub permissions: core_window::PermissionStatus,
    pub running_apps: Vec<core_input::RunningAppItem>,
    pub spaces_status: core_input::SpacesStatus,
    pub last_spaces_refresh: Instant,
    pub recording_shortcut: Option<ShortcutRecordTarget>,
    pub selected_running_app_idx: usize,
    pub selection_exclude_input: String,

    // Tab 6: System Cleaner
    pub cleaner_tab: CleanerSubTab,
    pub cleaner_status: core_cleaner::CleanerScanStatus,
    pub selected_junk_paths: HashSet<String>,
    pub selected_large_paths: HashSet<String>,
    pub selected_dup_paths: HashSet<String>,
    pub cleaner_also_empty_trash: bool,
    pub cleaner_show_trash_details: bool,
    pub cleaner_show_dup_excludes: bool,
    pub cleaner_expanded_app_bundle: Option<String>,
    pub app_icon_textures: HashMap<String, Option<TextureHandle>>,
    pub app_search_filter: String,
    pub orphans: Vec<core_cleaner::OrphanedBackgroundItem>,
    pub orphans_scanned: bool,
    pub large_scope: String,
    pub large_min_mb: u64,
    pub dup_scope: String,
    pub dup_min_kb: u64,
    pub dup_excludes: Vec<String>,
    pub new_exclude_pattern: String,
    pub last_cleaner_poll: Instant,
    pub cleaner_confirm_action: Option<CleanerConfirmAction>,

    // Tab 7: Settings & Updater
    pub settings_subtab: SettingsSubTab,
    pub autostart: core_cleaner::AutostartConfig,
    pub update_result: Arc<Mutex<Option<UpdateCheckResult>>>,
    pub update_checking: Arc<Mutex<bool>>,
    pub update_installing: Arc<Mutex<bool>>,
    pub update_install_error: Arc<Mutex<Option<String>>>,
    pub confirm_install_update: bool,
    pub dismissed_update_banner: bool,
    pub notified_update_toast: bool,
    pub config_io_status: Arc<Mutex<Option<Result<String, String>>>>,
    pub perm_reset_status: Arc<Mutex<Option<Result<String, String>>>>,
    pub perm_reset_busy: Arc<Mutex<bool>>,
    pub translation_capability_cache: Arc<Mutex<Option<core_display::TranslationCapabilityStatus>>>,
    pub translation_capability_busy: Arc<Mutex<bool>>,
}

impl DashboardState {
    pub fn new() -> Self {
        let input_cfg = core_input::get_input_config();
        let permissions = core_window::get_permissions_status();
        let autostart = core_cleaner::get_autostart_status();
        let dup_excludes = core_cleaner::get_duplicate_exclude_list();
        let now_past = Instant::now() - Duration::from_secs(60);

        let mut this = Self {
            active_tab: DashboardTab::Displays,
            app_icon_tex: None,
            toast: None,
            show_about_modal: false,
            display_subtab: DisplaySubTab::Displays,
            display_state: core_display::get_display_system_state(),
            audio_state: core_display::get_audio_system_state(),
            last_display_refresh: Instant::now(),
            last_audio_refresh: Instant::now(),
            hw_subtab: HardwareSubTab::Overview,
            hw_data: None,
            hw_sort_by: "ram".to_string(),
            hw_limit: 20,
            hw_process_filter: String::new(),
            hw_show_all_sensors: false,
            hw_auto_refresh: true,
            hw_interval_sec: 3,
            last_hw_refresh: now_past,
            clip_query: String::new(),
            clip_filter: "all".to_string(),
            clip_page: 1,
            clip_page_size: 25,
            clip_result: core_clipboard::ClipboardPageResult {
                items: Vec::new(),
                page: 1,
                page_size: 25,
                total_matching: 0,
                total_pages: 1,
            },
            clip_stats: core_clipboard::get_clipboard_stats(),
            clip_settings: core_clipboard::get_clipboard_settings(),
            clip_show_privacy: false,
            clip_new_exclude_bundle: String::new(),
            clip_textures: HashMap::new(),
            last_clip_refresh: now_past,
            tiling_category: "all".to_string(),
            window_shortcuts: core_window::get_window_shortcuts(),
            mouse_subtab: MouseSubTab::Buttons,
            mouse_selected_profile: "global".to_string(),
            mouse_selected_btn: "forward".to_string(),
            show_app_picker_modal: false,
            installed_gui_apps: Vec::new(),
            app_picker_filter: String::new(),
            input_cfg,
            permissions,
            running_apps: Vec::new(),
            spaces_status: core_input::get_spaces_status(),
            last_spaces_refresh: now_past,
            recording_shortcut: None,
            selected_running_app_idx: 0,
            selection_exclude_input: String::new(),
            cleaner_tab: CleanerSubTab::Junk,
            cleaner_status: core_cleaner::CleanerScanStatus::default(),
            selected_junk_paths: HashSet::new(),
            selected_large_paths: HashSet::new(),
            selected_dup_paths: HashSet::new(),
            cleaner_also_empty_trash: true,
            cleaner_show_trash_details: false,
            cleaner_show_dup_excludes: false,
            cleaner_expanded_app_bundle: None,
            app_icon_textures: HashMap::new(),
            app_search_filter: String::new(),
            orphans: Vec::new(),
            orphans_scanned: false,
            large_scope: "all".to_string(),
            large_min_mb: 50,
            dup_scope: "all".to_string(),
            dup_min_kb: 100,
            dup_excludes,
            new_exclude_pattern: String::new(),
            last_cleaner_poll: now_past,
            cleaner_confirm_action: None,
            settings_subtab: SettingsSubTab::Shortcuts,
            autostart,
            update_result: Arc::new(Mutex::new(None)),
            update_checking: Arc::new(Mutex::new(false)),
            update_installing: Arc::new(Mutex::new(false)),
            update_install_error: Arc::new(Mutex::new(None)),
            confirm_install_update: false,
            dismissed_update_banner: false,
            notified_update_toast: false,
            config_io_status: Arc::new(Mutex::new(None)),
            perm_reset_status: Arc::new(Mutex::new(None)),
            perm_reset_busy: Arc::new(Mutex::new(false)),
            translation_capability_cache: Arc::new(Mutex::new(None)),
            translation_capability_busy: Arc::new(Mutex::new(false)),
        };

        if this.input_cfg.auto_check_updates {
            this.trigger_update_check_async(false);
        }

        this
    }

    pub fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((sanitize_ui_text(&msg.into()), Instant::now()));
    }

    pub fn invalidate_translation_capability_cache(&self) {
        core_display::clear_translation_cache();
        *self.translation_capability_cache.lock().unwrap() = None;
    }

    pub fn get_or_refresh_translation_capability(
        &self,
        ctx: &egui::Context,
    ) -> Option<core_display::TranslationCapabilityStatus> {
        let target = if self.input_cfg.live_translate_target_lang.trim().is_empty() {
            "vi".to_string()
        } else {
            self.input_cfg.live_translate_target_lang.clone()
        };
        if let Some(cached) = self.translation_capability_cache.lock().unwrap().as_ref() {
            if cached.target_lang == target {
                return Some(cached.clone());
            }
        }
        let mut busy = self.translation_capability_busy.lock().unwrap();
        if !*busy {
            *busy = true;
            let cache_arc = self.translation_capability_cache.clone();
            let busy_arc = self.translation_capability_busy.clone();
            let ctx_bg = ctx.clone();
            std::thread::spawn(move || {
                let fresh = core_display::get_translation_capability(&target);
                *cache_arc.lock().unwrap() = Some(fresh);
                *busy_arc.lock().unwrap() = false;
                ctx_bg.request_repaint();
            });
        }
        None
    }

    pub fn trigger_reset_permissions_async(&mut self, ctx: &egui::Context) {
        if *self.perm_reset_busy.lock().unwrap() {
            return;
        }
        *self.perm_reset_busy.lock().unwrap() = true;
        self.show_toast(t("dashboard.resetting_accessibility_screen_recording"));
        let status_slot = self.perm_reset_status.clone();
        let busy_flag = self.perm_reset_busy.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = core_window::reset_and_request_permissions();
            core_input::notify_permissions_changed();
            *status_slot.lock().unwrap() = Some(res);
            *busy_flag.lock().unwrap() = false;
            ctx.request_repaint();
        });
    }

    /// Persist a skipped update version so notifications/banner stay quiet until a newer version releases.
    pub fn skip_update_version(&mut self, version: &str) {
        self.input_cfg.skipped_update_version = version.to_string();
        self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
        self.dismissed_update_banner = true;
        self.confirm_install_update = false;
        let msg = tf("update.toast_skipped", &[("version", version)]);
        self.show_toast(msg);
    }

    pub fn switch_tab(&mut self, tab: DashboardTab) {
        if self.active_tab != tab {
            if self.active_tab == DashboardTab::Hardware {
                self.hw_data = None;
                core_monitor::release_dashboard_memory();
            }
            if self.active_tab == DashboardTab::Clipboard {
                self.clip_textures.clear();
            }
            if self.active_tab == DashboardTab::Cleaner {
                self.app_icon_textures.clear();
            }
            if self.active_tab == DashboardTab::Mouse {
                self.running_apps.clear();
                self.installed_gui_apps.clear();
            }
            self.active_tab = tab;
            self.recording_shortcut = None;
            self.refresh_active_tab_now();
        }
    }

    pub fn on_focused(&mut self) {
        self.permissions = core_window::get_permissions_status();
        self.input_cfg = core_input::get_input_config();
        self.refresh_active_tab_now();
    }

    /// Release cached textures and large dashboard vectors when hidden to the background.
    pub fn on_hidden(&mut self) {
        self.app_icon_tex = None;
        self.clip_textures.clear();
        self.app_icon_textures.clear();
        self.clip_result.items.clear();
        self.hw_data = None;
        self.cleaner_status = core_cleaner::CleanerScanStatus::default();
        self.orphans_scanned = false;
        self.running_apps.clear();
        self.installed_gui_apps.clear();
        self.show_app_picker_modal = false;
        self.recording_shortcut = None;
    }

    pub fn refresh_active_tab_now(&mut self) {
        match self.active_tab {
            DashboardTab::Displays => {
                self.display_state = core_display::get_display_system_state();
                self.audio_state = core_display::get_audio_system_state();
                self.last_display_refresh = Instant::now();
            }
            DashboardTab::Hardware => {
                self.hw_data = Some(core_monitor::get_hardware_dashboard(
                    &self.hw_sort_by,
                    self.hw_limit,
                ));
                self.last_hw_refresh = Instant::now();
            }
            DashboardTab::Clipboard => {
                self.clip_result = core_clipboard::query_clipboard_page(
                    &self.clip_query,
                    &self.clip_filter,
                    self.clip_page,
                    self.clip_page_size,
                );
                self.clip_stats = core_clipboard::get_clipboard_stats();
                self.clip_settings = core_clipboard::get_clipboard_settings();
                self.last_clip_refresh = Instant::now();
            }
            DashboardTab::Tiling => {
                self.window_shortcuts = core_window::get_window_shortcuts();
                self.input_cfg = core_input::get_input_config();
                self.permissions = core_window::get_permissions_status();
            }
            DashboardTab::Mouse => {
                self.input_cfg = core_input::get_input_config();
                self.permissions = core_window::get_permissions_status();
                self.running_apps = core_input::list_running_gui_apps();
                self.spaces_status = core_input::get_spaces_status();
                self.last_spaces_refresh = Instant::now();
            }
            DashboardTab::Cleaner => {
                self.cleaner_status = core_cleaner::get_cleaner_scan_status();
                self.dup_excludes = core_cleaner::get_duplicate_exclude_list();
                self.last_cleaner_poll = Instant::now();
            }
            DashboardTab::Settings => {
                self.input_cfg = core_input::get_input_config();
                self.permissions = core_window::get_permissions_status();
                self.autostart = core_cleaner::get_autostart_status();
            }
        }
    }

    pub fn trigger_update_check_async(&mut self, manual: bool) {
        {
            let mut checking = self.update_checking.lock().unwrap();
            if *checking {
                return;
            }
            *checking = true;
        }
        if manual {
            self.confirm_install_update = false;
            *self.update_install_error.lock().unwrap() = None;
        }
        let res_arc = self.update_result.clone();
        let chk_arc = self.update_checking.clone();
        std::thread::spawn(move || {
            let res = crate::updater::check_for_updates();
            *res_arc.lock().unwrap() = Some(res);
            *chk_arc.lock().unwrap() = false;
        });
    }

    pub fn render(&mut self, ctx: &egui::Context, proxy: &EventLoopProxy<AppUserEvent>) {
        // Load embedded App Icon texture once (downscaled to 96x96 = 36 KB)
        if self.app_icon_tex.is_none() {
            if let Some((w, h, rgba)) = decode_image_bytes_to_rgba8_max_size(APP_ICON_PNG, 96) {
                let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                self.app_icon_tex = Some(ctx.load_texture(
                    "omni_app_icon",
                    img,
                    TextureOptions::LINEAR,
                ));
            }
        }

        // Capture interactive shortcut recording if active
        if self.recording_shortcut.is_some() {
            self.handle_shortcut_recording(ctx, proxy);
        }

        // Poll async Config Export / Import dialog completion
        let cfg_io_done = self.config_io_status.lock().unwrap().take();
        if let Some(res) = cfg_io_done {
            match res {
                Ok(msg) => {
                    self.input_cfg = core_input::get_input_config();
                    self.window_shortcuts = core_window::get_window_shortcuts();
                    self.dup_excludes = core_cleaner::get_duplicate_exclude_list();
                    self.clip_settings = core_clipboard::get_clipboard_settings();
                    let _ = proxy.send_event(AppUserEvent::SyncMenuBarConfig);
                    self.show_toast(msg);
                }
                Err(err) => {
                    self.show_toast(err);
                }
            }
        }

        // Poll async TCC permission reset completion
        let perm_reset_done = self.perm_reset_status.lock().unwrap().take();
        if let Some(res) = perm_reset_done {
            self.permissions = core_window::get_permissions_status();
            core_input::notify_permissions_changed();
            match res {
                Ok(msg) => self.show_toast(format!("✓ {}", msg)),
                Err(err) => self.show_toast(format!("⚠ {}", err)),
            }
        }

        let p = palette();

        // ====================================================================
        // Left Navigation Sidebar (Exact match with `.sidebar` in `base.css`)
        // ====================================================================
        egui::SidePanel::left("omni_sidebar")
            .resizable(false)
            .exact_width(210.0)
            .frame(
                egui::Frame::none()
                    .fill(p.bg_sidebar)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .inner_margin(Margin::symmetric(12.0, 14.0)),
            )
            .show(ctx, |ui| {
                // Brand Header (`.brand` + `.brand-badge`)
                ui.horizontal(|ui| {
                    let (badge_rect, _) =
                        ui.allocate_exact_size(egui::vec2(28.0, 28.0), Sense::hover());
                    if let Some(tex) = &self.app_icon_tex {
                        ui.painter().image(
                            tex.id(),
                            badge_rect,
                            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        ui.painter().rect_filled(
                            badge_rect,
                            Rounding::same(7.0),
                            p.accent,
                        );
                        ui.painter().text(
                            badge_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "M",
                            FontId::proportional(14.0),
                            Color32::WHITE,
                        );
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new("Mac Omni")
                                .size(15.0)
                                .strong()
                                .color(p.text_primary),
                        );
                        ui.label(
                            RichText::new(format!("v{} • Metal GPU", CURRENT_VERSION))
                                .size(11.5)
                                .color(p.text_muted),
                        );
                    });
                });

                ui.add_space(10.0);
                thin_divider(ui);
                ui.add_space(4.0);

                let nav_items = [
                    (
                        DashboardTab::Displays,
                        NavIconKind::Displays,
                        t("dashboard.displays_audio"),
                    ),
                    (
                        DashboardTab::Hardware,
                        NavIconKind::Hardware,
                        t("dashboard.hardware_processes"),
                    ),
                    (
                        DashboardTab::Clipboard,
                        NavIconKind::Clipboard,
                        t("dashboard.clipboard_1_000"),
                    ),
                    (
                        DashboardTab::Tiling,
                        NavIconKind::Tiling,
                        t("dashboard.window_tiling"),
                    ),
                    (
                        DashboardTab::Mouse,
                        NavIconKind::Mouse,
                        t("dashboard.external_mouse"),
                    ),
                    (
                        DashboardTab::Cleaner,
                        NavIconKind::Cleaner,
                        t("dashboard.system_cleaner"),
                    ),
                    (
                        DashboardTab::Settings,
                        NavIconKind::Settings,
                        t("dashboard.settings_permissions"),
                    ),
                ];

                for (tab, icon_kind, label) in nav_items {
                    let active = self.active_tab == tab;
                    if nav_sidebar_button(ui, active, icon_kind, label).clicked() {
                        self.switch_tab(tab);
                    }
                    ui.add_space(2.0);
                }

                // Bottom-aligned Sidebar Footer in standard TopDown layout (never clipped vertically or horizontally)
                let footer_reserved_h = 92.0;
                let spacer_h = (ui.available_height() - footer_reserved_h).max(8.0);
                ui.add_space(spacer_h);

                thin_divider(ui);
                ui.add_space(4.0);

                // Footer Row 1: Language Selector + Theme Toggle Button
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let theme_btn_w = 34.0;
                    let combo_w = (ui.available_width() - theme_btn_w - 6.0).max(108.0);

                    let cur_meta = current_locale_meta();
                    ComboBox::from_id_salt("sidebar_lang_select")
                        .width(combo_w)
                        .selected_text(
                            RichText::new(format!("🌐 {}", cur_meta.name))
                                .size(11.5)
                                .strong()
                                .color(p.text_primary),
                        )
                        .show_ui(ui, |ui| {
                            for loc in available_locales() {
                                let selected = loc.code == cur_meta.code;
                                let label = format!("🌐 {} ({})", loc.name, loc.short);
                                if ui.selectable_label(selected, label).clicked() && !selected {
                                    set_lang(loc.code);
                                    let _ = proxy.send_event(AppUserEvent::SetAppLang(
                                        loc.code.to_string(),
                                    ));
                                }
                            }
                        });

                    let theme_icon = if is_light_theme() { "☀" } else { "🌙" };
                    let theme_btn = egui::Button::new(
                        RichText::new(theme_icon)
                            .size(13.5)
                            .color(p.text_primary),
                    )
                    .fill(p.bg_card_hover)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .rounding(Rounding::same(6.0));
                    if ui
                        .add_sized([theme_btn_w, 28.0], theme_btn)
                        .on_hover_text(t("dashboard.switch_dark_light_app_theme"))
                        .clicked()
                    {
                        let next = if is_light_theme() { "dark" } else { "light" };
                        set_theme(next);
                        let _ = proxy.send_event(AppUserEvent::SetAppTheme(next.to_string()));
                    }
                });

                ui.add_space(4.0);

                // Footer Row 2: About (or Update badge) + Hide App
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let half_w = ((ui.available_width() - 6.0) * 0.5).max(76.0);

                    let upd_ver = if self.input_cfg.auto_check_updates {
                        self.update_result
                            .lock()
                            .unwrap()
                            .as_ref()
                            .and_then(|r| {
                                if r.ok
                                    && r.has_update
                                    && r.latest_version != self.input_cfg.skipped_update_version
                                {
                                    Some(r.latest_version.clone())
                                } else {
                                    None
                                }
                            })
                    } else {
                        None
                    };

                    if let Some(ver) = upd_ver {
                        let btn = egui::Button::new(
                            RichText::new(format!("🔔 v{}", ver))
                                .size(11.5)
                                .strong()
                                .color(p.warning),
                        )
                        .fill(p.warning_soft)
                        .stroke(Stroke::new(1.0_f32, p.warning))
                        .rounding(Rounding::same(6.0));
                        if ui.add_sized([half_w, 28.0], btn).clicked() {
                            self.show_about_modal = true;
                        }
                    } else {
                        let btn = egui::Button::new(
                            RichText::new(t("dashboard.about"))
                                .size(11.5)
                                .strong()
                                .color(p.text_primary),
                        )
                        .fill(p.bg_card_hover)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .rounding(Rounding::same(6.0));
                        if ui.add_sized([half_w, 28.0], btn).clicked() {
                            self.show_about_modal = true;
                        }
                    }

                    let right_w = ui.available_width().max(76.0);
                    let hide_btn = egui::Button::new(
                        RichText::new(t("dashboard.hide_app"))
                            .size(11.5)
                            .strong()
                            .color(p.text_primary),
                    )
                    .fill(p.bg_card_hover)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .rounding(Rounding::same(6.0));
                    if ui.add_sized([right_w, 28.0], hide_btn).clicked() {
                        let _ = proxy.send_event(AppUserEvent::HideLauncher);
                    }
                });
            });

        // ====================================================================
        // Main Content Area (`.main-content` in `base.css`)
        // ====================================================================
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(p.bg_primary)
                    .inner_margin(Margin::symmetric(18.0, 14.0)),
            )
            .show(ctx, |ui| {
                // Missing Accessibility Permission Alert Banner on Tiling / Mouse tabs
                if (self.active_tab == DashboardTab::Tiling || self.active_tab == DashboardTab::Mouse)
                    && !self.permissions.accessibility_granted
                {
                    egui::Frame::none()
                        .fill(p.warning_soft)
                        .stroke(Stroke::new(1.0_f32, p.warning))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(Margin::symmetric(12.0, 8.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(t("dashboard.accessibility_permission_required_window"))
                                    .size(12.0)
                                    .strong()
                                    .color(p.warning),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if primary_button(
                                            ui,
                                            t("dashboard.grant_accessibility"),
                                        )
                                        .clicked()
                                        {
                                            core_window::request_or_open_permission("accessibility");
                                            core_input::notify_permissions_changed();
                                            self.permissions = core_window::get_permissions_status();
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(6.0);
                }

                // User-Controlled Update Notification Banner (Never auto-updates without confirmation)
                let pending_banner_info = if self.input_cfg.auto_check_updates {
                    self.update_result
                        .lock()
                        .unwrap()
                        .as_ref()
                        .and_then(|r| {
                            if r.ok
                                && r.has_update
                                && self.input_cfg.skipped_update_version != r.latest_version
                            {
                                Some((r.latest_version.clone(), r.current_version.clone()))
                            } else {
                                None
                            }
                        })
                } else {
                    None
                };
                if let Some((latest_ver, current_ver)) = pending_banner_info {
                    if !self.notified_update_toast {
                        self.notified_update_toast = true;
                        let msg = tf("update.toast_available", &[("version", &latest_ver)]);
                        self.show_toast(msg);
                    }
                    if !self.dismissed_update_banner {
                        let mut click_view = false;
                        let mut click_skip = false;
                        let mut click_later = false;
                        egui::Frame::none()
                            .fill(p.accent_soft)
                            .stroke(Stroke::new(1.0_f32, p.accent_border))
                            .rounding(Rounding::same(10.0))
                            .inner_margin(Margin::symmetric(14.0, 10.0))
                            .show(ui, |ui| {
                                setting_row_split(
                                    ui,
                                    |ui| {
                                        if secondary_button(ui, t("dashboard.later")).clicked()
                                        {
                                            click_later = true;
                                        }
                                        let skip_lbl =
                                            tf("update.skip_version", &[("version", &latest_ver)]);
                                        if secondary_button(ui, &skip_lbl).clicked() {
                                            click_skip = true;
                                        }
                                        if primary_button(
                                            ui,
                                            t("dashboard.view_details_update"),
                                        )
                                        .clicked()
                                        {
                                            click_view = true;
                                        }
                                    },
                                    |ui| {
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 2.0;
                                            let title = tf(
                                                "update.banner_title",
                                                &[
                                                    ("latest", &latest_ver),
                                                    ("current", &current_ver),
                                                ],
                                            );
                                            ui.label(
                                                RichText::new(title)
                                                    .size(13.0)
                                                    .strong()
                                                    .color(p.accent_text),
                                            );
                                            ui.label(
                                                RichText::new(t("dashboard.app_never_updates_automatically_review"))
                                                .size(11.5)
                                                .color(p.text_secondary),
                                            );
                                        });
                                    },
                                );
                            });
                        if click_view {
                            self.show_about_modal = true;
                        } else if click_skip {
                            self.skip_update_version(&latest_ver);
                        } else if click_later {
                            self.dismissed_update_banner = true;
                        }
                        ui.add_space(10.0);
                    }
                }

                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.active_tab {
                        DashboardTab::Displays => self.render_tab_displays(ui, ctx, proxy),
                        DashboardTab::Hardware => self.render_tab_hardware(ui, ctx),
                        DashboardTab::Clipboard => self.render_tab_clipboard(ui, ctx, proxy),
                        DashboardTab::Tiling => self.render_tab_tiling(ui, proxy),
                        DashboardTab::Mouse => self.render_tab_mouse(ui, proxy),
                        DashboardTab::Cleaner => self.render_tab_cleaner(ui, ctx),
                        DashboardTab::Settings => self.render_tab_settings(ui, proxy),
                    });
            });

        if self.show_about_modal {
            self.render_about_modal(ctx, proxy);
        }
        if self.show_app_picker_modal {
            self.render_app_picker_modal(ctx);
        }

        // Floating Toast Notification Overlay (bottom-right, never pushes UI layout down)
        render_floating_toast(ctx, &mut self.toast);
    }

    // ========================================================================
    // Screen 1: Displays & Audio (Matching `ui/js/screens/display-audio.js`)
    // ========================================================================
    fn render_tab_displays(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        proxy: &EventLoopProxy<AppUserEvent>,
    ) {
        if self.last_display_refresh.elapsed() >= Duration::from_secs(5) {
            self.display_state = core_display::get_display_system_state();
            self.audio_state = core_display::get_audio_system_state();
            self.last_display_refresh = Instant::now();
            self.last_audio_refresh = Instant::now();
        } else if self.last_audio_refresh.elapsed() >= Duration::from_millis(1500) {
            self.audio_state = core_display::get_audio_system_state();
            self.last_audio_refresh = Instant::now();
        }
        ctx.request_repaint_after(Duration::from_millis(1500));

        let p = palette();

        // 1. Page Header
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t("dashboard.displays_audio"))
                    .size(16.5)
                    .strong()
                    .color(p.text_primary),
            );
            tip_badge(
                ui,
                t("dashboard.manage_multi_monitor_brightness_night"),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary_button(ui, t("dashboard.refresh")).clicked() {
                    core_display::invalidate_ddc_cache();
                    self.display_state = core_display::get_display_system_state();
                    self.audio_state = core_display::get_audio_system_state();
                }
                if secondary_button(ui, t("dashboard.reset_color_filters")).clicked() {
                    core_display::reset_all_display_filters();
                    self.display_state = core_display::get_display_system_state();
                    self.show_toast(t("dashboard.reset_all_display_color_filters"));
                }
            });
        });

        ui.add_space(6.0);

        // 2. Sub-tab Bar: Displays | Audio + Quick Actions
        ui.horizontal(|ui| {
            pill_tabs_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    let disp_lbl = format!(
                        "☀ {} ({})",
                        t("dashboard.displays"),
                        self.display_state.displays.len()
                    );
                    if pill_tab_button(
                        ui,
                        self.display_subtab == DisplaySubTab::Displays,
                        &disp_lbl,
                    )
                    .clicked()
                    {
                        self.display_subtab = DisplaySubTab::Displays;
                    }
                    if pill_tab_button(
                        ui,
                        self.display_subtab == DisplaySubTab::Audio,
                        t("dashboard.audio_devices"),
                    )
                    .clicked()
                    {
                        self.display_subtab = DisplaySubTab::Audio;
                        self.audio_state = core_display::get_audio_system_state();
                        self.last_audio_refresh = Instant::now();
                    }
                });
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.display_subtab == DisplaySubTab::Displays {
                    if secondary_button(ui, t("common.full_plus_copy"))
                        .on_hover_text(&self.input_cfg.screenshot_fullscreen_copy_shortcut)
                        .clicked()
                    {
                        let _ = proxy.send_event(AppUserEvent::TriggerFullscreenScreenshot {
                            display_id: 0,
                            instant_copy: true,
                        });
                    }
                    if secondary_button(ui, t("common.full_plus_edit"))
                        .on_hover_text(&self.input_cfg.screenshot_fullscreen_edit_shortcut)
                        .clicked()
                    {
                        let _ = proxy.send_event(AppUserEvent::TriggerFullscreenScreenshot {
                            display_id: 0,
                            instant_copy: false,
                        });
                    }
                    if primary_button(ui, t("common.capture_region"))
                        .on_hover_text(&self.input_cfg.screenshot_shortcut)
                        .clicked()
                    {
                        let _ = proxy.send_event(AppUserEvent::TriggerScreenshotOverlay);
                    }
                } else {
                    let out_name = if self.audio_state.current_output_name.is_empty() {
                        t("dashboard.system_default")
                    } else {
                        &self.audio_state.current_output_name
                    };
                    badge_pill(
                        ui,
                        &format!("🔊 {}", out_name),
                        p.accent_text,
                        p.accent_soft,
                    );
                }
            });
        });

        thin_divider(ui);
        ui.add_space(4.0);

        if self.display_subtab == DisplaySubTab::Displays {
            // Top 3 Quick Appearance Cards (macOS Mode | App Theme | Language)
            ui.columns(3, |cols| {
                // Card 1: macOS System Appearance
                card_frame().show(&mut cols[0], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t("dashboard.macos_appearance"))
                                .size(12.0)
                                .strong(),
                        );
                        tip_badge(
                            ui,
                            t("dashboard.switch_system_wide_macos_appearance"),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let is_dark = self.display_state.dark_mode;
                            if (if is_dark {
                                primary_button(ui, t("dashboard.dark"))
                            } else {
                                secondary_button(ui, t("dashboard.dark"))
                            })
                            .clicked()
                                && !is_dark
                            {
                                self.display_state.dark_mode = core_display::set_dark_mode(true);
                            }
                            if (if !is_dark {
                                primary_button(ui, t("dashboard.light"))
                            } else {
                                secondary_button(ui, t("dashboard.light"))
                            })
                            .clicked()
                                && is_dark
                            {
                                self.display_state.dark_mode = core_display::set_dark_mode(false);
                            }
                        });
                    });
                });

                // Card 2: App Theme
                card_frame().show(&mut cols[1], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t("dashboard.app_theme"))
                                .size(12.0)
                                .strong(),
                        );
                        tip_badge(
                            ui,
                            t("dashboard.customize_mac_omni_tool_s"),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let light = is_light_theme();
                            if (if !light {
                                primary_button(ui, t("dashboard.dark"))
                            } else {
                                secondary_button(ui, t("dashboard.dark"))
                            })
                            .clicked()
                                && light
                            {
                                set_theme("dark");
                                let _ =
                                    proxy.send_event(AppUserEvent::SetAppTheme("dark".to_string()));
                            }
                            if (if light {
                                primary_button(ui, t("dashboard.light"))
                            } else {
                                secondary_button(ui, t("dashboard.light"))
                            })
                            .clicked()
                                && !light
                            {
                                set_theme("light");
                                let _ = proxy
                                    .send_event(AppUserEvent::SetAppTheme("light".to_string()));
                            }
                        });
                    });
                });

                // Card 3: Language
                card_frame().show(&mut cols[2], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t("dashboard.language"))
                                .size(12.0)
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let cur_meta = current_locale_meta();
                            ComboBox::from_id_salt("display_tab_lang_select")
                                .width(118.0)
                                .truncate()
                                .selected_text(format!("🌐 {}", cur_meta.name))
                                .show_ui(ui, |ui| {
                                    ui.set_min_width(155.0);
                                    for loc in available_locales() {
                                        let selected = loc.code == cur_meta.code;
                                        let lbl = format!("🌐 {} ({})", loc.name, loc.short);
                                        if ui.selectable_label(selected, lbl).clicked()
                                            && !selected
                                        {
                                            set_lang(loc.code);
                                            let _ = proxy.send_event(AppUserEvent::SetAppLang(
                                                loc.code.to_string(),
                                            ));
                                        }
                                    }
                                });
                        });
                    });
                });
            });

            ui.add_space(8.0);

            // Connected Displays Cards
            for disp in &mut self.display_state.displays {
                card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let icon = if disp.is_builtin { "💻" } else { "🖥" };
                        ui.label(
                            RichText::new(format!("{} {}", icon, disp.name))
                                .size(14.0)
                                .strong()
                                .color(p.text_primary),
                        );
                        badge_pill(
                            ui,
                            &format!("{}×{}", disp.width, disp.height),
                            p.text_secondary,
                            p.bg_input,
                        );
                        if disp.is_main {
                            badge_pill(
                                ui,
                                t("dashboard.main"),
                                p.accent_text,
                                p.accent_soft,
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mode_label = match disp.brightness_mode.as_str() {
                                "native" => "Native (Apple)",
                                "ddc" => "DDC/CI",
                                _ if disp.supports_hardware_brightness => "Native (Apple)",
                                _ => "Gamma Dimming",
                            };
                            badge_pill(
                                ui,
                                mode_label,
                                p.success,
                                p.success_soft,
                            );
                        });
                    });

                    ui.add_space(6.0);

                    // 3-Column Sliders: Brightness | Extra Dimming | Night Shift Warmth
                    ui.columns(3, |cols| {
                        // Col 1: Brightness
                        cols[0].horizontal(|ui| {
                            ui.label(
                                RichText::new(t("dashboard.brightness"))
                                    .size(11.5)
                                    .color(p.text_secondary),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{:.0}%",
                                            (disp.brightness * 100.0).round()
                                        ))
                                        .font(FontId::monospace(12.0))
                                        .strong()
                                        .color(p.accent_text),
                                    );
                                },
                            );
                        });
                        let mut br_pct = (disp.brightness * 100.0).round();
                        if cols[0]
                            .add_sized(
                                [cols[0].available_width(), 18.0],
                                egui::Slider::new(&mut br_pct, 5.0..=100.0).show_value(false),
                            )
                            .changed()
                        {
                            disp.brightness = (br_pct / 100.0) as f32;
                            let _ = core_display::set_display_brightness(disp.id, disp.brightness);
                        }

                        // Col 2: Software Extra Dimming
                        cols[1].horizontal(|ui| {
                            ui.label(
                                RichText::new(t("dashboard.extra_dimming"))
                                    .size(12.0)
                                    .color(p.text_secondary),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{:.0}%",
                                            (disp.software_dimming * 100.0).round()
                                        ))
                                        .font(FontId::monospace(12.0))
                                        .strong()
                                        .color(p.accent_text),
                                    );
                                },
                            );
                        });
                        let mut dim_pct = (disp.software_dimming * 100.0).round();
                        if cols[1]
                            .add_sized(
                                [cols[1].available_width(), 18.0],
                                egui::Slider::new(&mut dim_pct, 20.0..=100.0).show_value(false),
                            )
                            .changed()
                        {
                            disp.software_dimming = (dim_pct / 100.0) as f32;
                            let _ = core_display::set_display_color_filter(
                                disp.id,
                                disp.software_dimming,
                                disp.warmth,
                            );
                        }

                        // Col 3: Night Shift Warmth
                        cols[2].horizontal(|ui| {
                            ui.label(
                                RichText::new(t("dashboard.warmth_night_shift"))
                                    .size(12.0)
                                    .color(p.text_secondary),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{:.0}%",
                                            (disp.warmth * 100.0).round()
                                        ))
                                        .font(FontId::monospace(12.0))
                                        .strong()
                                        .color(p.warning),
                                    );
                                },
                            );
                        });
                        let mut warm_pct = (disp.warmth * 100.0).round();
                        if cols[2]
                            .add_sized(
                                [cols[2].available_width(), 18.0],
                                egui::Slider::new(&mut warm_pct, 0.0..=100.0).show_value(false),
                            )
                            .changed()
                        {
                            disp.warmth = (warm_pct / 100.0) as f32;
                            let _ = core_display::set_display_color_filter(
                                disp.id,
                                disp.software_dimming,
                                disp.warmth,
                            );
                        }
                    });

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        for preset in [25u32, 50, 75, 100] {
                            if secondary_button(ui, &format!("{}%", preset)).clicked() {
                                disp.brightness = preset as f32 / 100.0;
                                let _ =
                                    core_display::set_display_brightness(disp.id, disp.brightness);
                            }
                        }
                        if secondary_button(ui, t("dashboard.default")).clicked() {
                            disp.software_dimming = 1.0;
                            disp.warmth = 0.0;
                            let _ = core_display::set_display_color_filter(disp.id, 1.0, 0.0);
                        }
                    });
                });
                ui.add_space(8.0);
            }
        } else {
            // Audio Sub-Tab
            card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t("dashboard.master_output_volume"))
                            .size(14.0)
                            .strong(),
                    );
                    tip_badge(
                        ui,
                        t("dashboard.control_master_output_volume_mute"),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let vol_lbl = if self.audio_state.muted {
                            t("dashboard.muted").to_string()
                        } else {
                            format!("{:.0}%", (self.audio_state.volume * 100.0).round())
                        };
                        badge_pill(ui, &vol_lbl, p.accent_text, p.accent_soft);
                    });
                });

                ui.add_space(6.0);
                let mut vol_pct = (self.audio_state.volume * 100.0).round();
                if ui
                    .add_sized(
                        [ui.available_width(), 20.0],
                        egui::Slider::new(&mut vol_pct, 0.0..=100.0).suffix("%"),
                    )
                    .changed()
                {
                    let v = (vol_pct / 100.0) as f32;
                    self.audio_state = core_display::set_audio_volume(Some(v), Some(false));
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let mute_btn_lbl = if self.audio_state.muted {
                        t("dashboard.unmute")
                    } else {
                        t("dashboard.mute")
                    };
                    if (if self.audio_state.muted {
                        danger_button(ui, mute_btn_lbl)
                    } else {
                        secondary_button(ui, mute_btn_lbl)
                    })
                    .clicked()
                    {
                        let next_m = !self.audio_state.muted;
                        self.audio_state = core_display::set_audio_volume(None, Some(next_m));
                    }
                    for v in [25u32, 50, 75, 100] {
                        if secondary_button(ui, &format!("{}%", v)).clicked() {
                            self.audio_state = core_display::set_audio_volume(
                                Some(v as f32 / 100.0),
                                Some(false),
                            );
                        }
                    }
                });
            });

            ui.add_space(8.0);

            // Output & Input Devices Card
            card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t("dashboard.output_input_audio_devices"))
                        .size(14.0)
                        .strong(),
                    );
                    tip_badge(
                        ui,
                        t("dashboard.click_any_speaker_headphone_card"),
                    );
                });
                ui.add_space(6.0);

                let out_devs = self.audio_state.output_devices.clone();
                for pair in out_devs.chunks(2) {
                    ui.columns(2, |cols| {
                        for (idx, dev) in pair.iter().enumerate() {
                            let active = dev.id == self.audio_state.current_output_id
                                || dev.is_default_output;
                            let stroke_col = if active { p.accent } else { p.border };
                            let fill_col = if active { p.accent_soft } else { p.bg_input };
                            let resp = egui::Frame::none()
                                .fill(fill_col)
                                .stroke(Stroke::new(
                                    if active { 1.5_f32 } else { 1.0_f32 },
                                    stroke_col,
                                ))
                                .rounding(Rounding::same(8.0))
                                .inner_margin(Margin::symmetric(10.0, 8.0))
                                .show(&mut cols[idx], |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(sanitize_ui_text(&dev.icon)).size(16.0),
                                        );
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(
                                                RichText::new(&dev.name)
                                                    .size(12.5)
                                                    .strong()
                                                    .color(if active {
                                                        p.accent_text
                                                    } else {
                                                        p.text_primary
                                                    }),
                                            );
                                            ui.label(
                                                RichText::new(translate_audio_kind(
                                                    &dev.kind_label,
                                                ))
                                                .size(11.0)
                                                .color(p.text_muted),
                                            );
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if active {
                                                    ui.label(
                                                        RichText::new("●")
                                                            .size(14.0)
                                                            .color(p.success),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                })
                                .response
                                .interact(Sense::click());
                            if resp.clicked() && !active {
                                if let Ok(st) = core_display::set_audio_device(dev.id, true) {
                                    self.audio_state = st;
                                }
                            }
                        }
                    });
                    ui.add_space(4.0);
                }

                if !self.audio_state.input_devices.is_empty() {
                    thin_divider(ui);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t("dashboard.input_microphone"))
                                .size(12.5)
                                .strong(),
                        );
                        let cur_in_name = self
                            .audio_state
                            .input_devices
                            .iter()
                            .find(|d| d.is_default_input)
                            .map(|d| {
                                format!("{} ({})", d.name, translate_audio_kind(&d.kind_label))
                            })
                            .unwrap_or_else(|| t("dashboard.default_microphone").to_string());
                        let in_devs = self.audio_state.input_devices.clone();
                        let mic_combo_w = (ui.available_width() * 0.45).clamp(150.0, 260.0);
                        ComboBox::from_id_salt("audio_input_mic_combo")
                            .width(mic_combo_w)
                            .truncate()
                            .selected_text(cur_in_name)
                            .show_ui(ui, |ui| {
                                ui.set_min_width(280.0);
                                for dev in in_devs {
                                    let lbl = format!(
                                        "{} ({})",
                                        dev.name,
                                        translate_audio_kind(&dev.kind_label)
                                    );
                                    if ui.selectable_label(dev.is_default_input, lbl).clicked()
                                        && !dev.is_default_input
                                    {
                                        if let Ok(st) =
                                            core_display::set_audio_device(dev.id, false)
                                        {
                                            self.audio_state = st;
                                        }
                                    }
                                }
                            });
                    });
                }
            });
        }
    }

    // ========================================================================
    // Screen 2: Hardware & Processes (Matching `ui/js/screens/hardware-monitor.js`)
    // ========================================================================
    fn render_tab_hardware(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let interval = Duration::from_secs(self.hw_interval_sec.max(2));
        if self.hw_data.is_none()
            || (self.hw_auto_refresh && self.last_hw_refresh.elapsed() >= interval)
        {
            self.hw_data = Some(core_monitor::get_hardware_dashboard(
                &self.hw_sort_by,
                self.hw_limit,
            ));
            self.last_hw_refresh = Instant::now();
        }
        if self.hw_auto_refresh {
            ctx.request_repaint_after(interval);
        }

        let p = palette();

        // 1. Page Header
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 28.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    RichText::new(t("dashboard.hardware_processes"))
                        .size(16.5)
                        .strong()
                        .color(p.text_primary),
                );
                tip_badge(
                    ui,
                    t("dashboard.monitor_real_time_cpu_gpu"),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, t("dashboard.refresh")).clicked() {
                        self.hw_data = Some(core_monitor::get_hardware_dashboard(
                            &self.hw_sort_by,
                            self.hw_limit,
                        ));
                        self.last_hw_refresh = Instant::now();
                    }

                    let auto_lbl = if self.hw_auto_refresh {
                        t("dashboard.auto")
                    } else {
                        t("dashboard.paused_2")
                    };
                    if (if self.hw_auto_refresh {
                        primary_button(ui, auto_lbl)
                    } else {
                        secondary_button(ui, auto_lbl)
                    })
                    .clicked()
                    {
                        self.hw_auto_refresh = !self.hw_auto_refresh;
                    }

                    ui.allocate_ui_with_layout(
                        egui::vec2(64.0, 27.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().interact_size.y = 27.0;
                            ui.spacing_mut().button_padding = egui::vec2(8.0, 5.5);
                            ComboBox::from_id_salt("hw_interval_combo")
                                .width(64.0)
                                .selected_text(
                                    RichText::new(format!("{}s", self.hw_interval_sec))
                                        .size(12.5)
                                        .strong(),
                                )
                                .show_ui(ui, |ui| {
                                    for sec in [2u64, 3, 5, 10] {
                                        ui.selectable_value(
                                            &mut self.hw_interval_sec,
                                            sec,
                                            format!("{}s", sec),
                                        );
                                    }
                                });
                        },
                    );
                });
            },
        );

        ui.add_space(6.0);

        let Some(hw) = self.hw_data.clone() else {
            return;
        };

        // 2. Sub-tab Bar: Overview | Processes
        ui.horizontal(|ui| {
            pill_tabs_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    if pill_tab_button(
                        ui,
                        self.hw_subtab == HardwareSubTab::Overview,
                        t("dashboard.hardware_overview"),
                    )
                    .clicked()
                    {
                        self.hw_subtab = HardwareSubTab::Overview;
                    }
                    let proc_lbl = format!(
                        "⚙ {} ({})",
                        t("dashboard.processes"),
                        hw.top_processes.len()
                    );
                    if pill_tab_button(
                        ui,
                        self.hw_subtab == HardwareSubTab::Processes,
                        &proc_lbl,
                    )
                    .clicked()
                    {
                        self.hw_subtab = HardwareSubTab::Processes;
                    }
                });
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.hw_subtab == HardwareSubTab::Overview {
                    badge_pill(
                        ui,
                        &format!(
                            "↓ {}/s · ↑ {}/s",
                            format_bytes(hw.net_rx_bytes_per_sec),
                            format_bytes(hw.net_tx_bytes_per_sec)
                        ),
                        p.text_secondary,
                        p.bg_card,
                    );
                    badge_pill(
                        ui,
                        &format!(
                            "RAM: {} / {}",
                            format_bytes(hw.used_memory_bytes),
                            format_bytes(hw.total_memory_bytes)
                        ),
                        p.accent_text,
                        p.accent_soft,
                    );
                    badge_pill(
                        ui,
                        &format!("GPU: {:.1}%", hw.gpu.usage_percent),
                        p.success,
                        p.success_soft,
                    );
                    badge_pill(
                        ui,
                        &format!(
                            "CPU: {:.1}% · {:.0}°C",
                            hw.cpu_usage_percent, hw.temperatures.cpu_temp_c
                        ),
                        p.warning,
                        p.warning_soft,
                    );
                } else {
                    ui.allocate_ui_with_layout(
                        egui::vec2(72.0, 27.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().interact_size.y = 27.0;
                            ui.spacing_mut().button_padding = egui::vec2(8.0, 5.5);
                            ComboBox::from_id_salt("hw_limit_combo")
                                .width(72.0)
                                .selected_text(
                                    RichText::new(format!("Top {}", self.hw_limit))
                                        .size(12.5)
                                        .strong(),
                                )
                                .show_ui(ui, |ui| {
                                    for lim in [15usize, 20, 30, 50] {
                                        if ui
                                            .selectable_value(
                                                &mut self.hw_limit,
                                                lim,
                                                format!("Top {}", lim),
                                            )
                                            .changed()
                                        {
                                            self.hw_data =
                                                Some(core_monitor::get_hardware_dashboard(
                                                    &self.hw_sort_by,
                                                    self.hw_limit,
                                                ));
                                        }
                                    }
                                });
                        },
                    );

                    pill_tabs_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (k, lbl) in [
                                ("ram", "RAM"),
                                ("cpu", "CPU"),
                                ("disk", t("dashboard.disk")),
                                ("name", t("dashboard.name")),
                            ] {
                                if pill_tab_button(ui, self.hw_sort_by == k, lbl).clicked()
                                    && self.hw_sort_by != k
                                {
                                    self.hw_sort_by = k.to_string();
                                    self.hw_data = Some(core_monitor::get_hardware_dashboard(
                                        &self.hw_sort_by,
                                        self.hw_limit,
                                    ));
                                }
                            }
                        });
                    });
                }
            });
        });

        thin_divider(ui);
        ui.add_space(4.0);

        if self.hw_subtab == HardwareSubTab::Overview {
            let mut render_row1_card = |idx: usize, ui: &mut egui::Ui| match idx {
                0 => {
                    // Card 1: CPU
                    let temp_col = if hw.temperatures.cpu_temp_c >= 80.0 {
                        p.danger
                    } else if hw.temperatures.cpu_temp_c >= 65.0 {
                        p.warning
                    } else {
                        p.success
                    };
                    setting_row_split(
                        ui,
                        |ui| {
                            badge_pill(
                                ui,
                                &format!("🌡 {:.1}°C", hw.temperatures.cpu_temp_c),
                                temp_col,
                                p.bg_input,
                            );
                        },
                        |ui| {
                            ui.label(RichText::new("⚡ CPU").size(13.5).strong());
                        },
                    );
                    setting_row_split(
                        ui,
                        |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} • {} {}",
                                    shorten_middle(&hw.cpu_brand, 16),
                                    hw.cpu_cores,
                                    t("dashboard.cores")
                                ))
                                .size(11.5)
                                .color(p.text_muted),
                            );
                        },
                        |ui| {
                            ui.label(
                                RichText::new(format!("{:.1}%", hw.cpu_usage_percent))
                                    .size(21.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                        },
                    );
                    let cpu_fill = if hw.cpu_usage_percent >= 80.0 {
                        p.danger
                    } else if hw.cpu_usage_percent >= 60.0 {
                        p.warning
                    } else {
                        p.accent
                    };
                    progress_bar_styled(ui, hw.cpu_usage_percent / 100.0, cpu_fill, 6.0);
                    ui.add_space(6.0);
                    sub_card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(56.0);
                        let cores = if hw.per_core_usage.is_empty() {
                            vec![0.0_f32; hw.cpu_cores.clamp(1, 16)]
                        } else {
                            hw.per_core_usage.clone()
                        };
                        let peak = cores.iter().copied().fold(0.0_f32, f32::max);
                        setting_row_split(
                            ui,
                            |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {:.0}%",
                                        t("dashboard.peak"),
                                        peak
                                    ))
                                    .size(11.0)
                                    .strong()
                                    .color(p.text_primary),
                                );
                            },
                            |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} ({})",
                                        t("dashboard.per_core_load"),
                                        cores.len()
                                    ))
                                    .size(11.0)
                                    .color(p.text_muted),
                                );
                            },
                        );
                        ui.add_space(2.0);
                        let area_w = ui.available_width().max(40.0);
                        let (rect, resp) =
                            ui.allocate_exact_size(egui::vec2(area_w, 24.0), Sense::hover());
                        if ui.is_rect_visible(rect) {
                            let n = cores.len().max(1);
                            let gap = 2.5_f32;
                            let bar_w =
                                ((rect.width() - gap * (n.saturating_sub(1) as f32)) / (n as f32))
                                    .max(2.0);
                            let ptr = ui.input(|i| i.pointer.hover_pos());
                            let mut hovered_core: Option<(usize, f32)> = None;
                            for (c_idx, &pct) in cores.iter().enumerate() {
                                let x0 = rect.left() + (c_idx as f32) * (bar_w + gap);
                                let track = egui::Rect::from_min_size(
                                    egui::pos2(x0, rect.top()),
                                    egui::vec2(bar_w, rect.height()),
                                );
                                ui.painter().rect_filled(
                                    track,
                                    Rounding::same(2.5),
                                    p.bg_card_hover,
                                );
                                let h = rect.height() * (pct / 100.0).clamp(0.08, 1.0);
                                let fill_rect = egui::Rect::from_min_max(
                                    egui::pos2(x0, rect.bottom() - h),
                                    egui::pos2(x0 + bar_w, rect.bottom()),
                                );
                                let bar_col = if pct >= 80.0 {
                                    p.danger
                                } else if pct >= 50.0 {
                                    p.warning
                                } else {
                                    p.accent
                                };
                                ui.painter()
                                    .rect_filled(fill_rect, Rounding::same(2.5), bar_col);
                                if let Some(pos) = ptr {
                                    if track.contains(pos) {
                                        hovered_core = Some((c_idx, pct));
                                    }
                                }
                            }
                            if let Some((c_idx, pct)) = hovered_core {
                                resp.on_hover_text(format!("Core {}: {:.1}%", c_idx + 1, pct));
                            }
                        }
                    });
                }
                1 => {
                    // Card 2: GPU
                    let gpu_temp = if hw.gpu.temp_c > 0.0 {
                        hw.gpu.temp_c
                    } else {
                        hw.temperatures.gpu_temp_c
                    };
                    let gpu_temp_col = if gpu_temp >= 80.0 {
                        p.danger
                    } else if gpu_temp >= 65.0 {
                        p.warning
                    } else {
                        p.success
                    };
                    setting_row_split(
                        ui,
                        |ui| {
                            badge_pill(
                                ui,
                                &format!("🌡 {:.1}°C", gpu_temp),
                                gpu_temp_col,
                                p.bg_input,
                            );
                        },
                        |ui| {
                            label_with_tip(
                                ui,
                                RichText::new("🎮 GPU").size(13.5).strong(),
                                t("dashboard.apple_silicon_gpu_utilization_unified"),
                            );
                        },
                    );
                    setting_row_split(
                        ui,
                        |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} {} • Metal",
                                    hw.gpu.cores.max(1),
                                    t("dashboard.cores")
                                ))
                                .size(11.5)
                                .color(p.text_muted),
                            );
                        },
                        |ui| {
                            ui.label(
                                RichText::new(format!("{:.1}%", hw.gpu.usage_percent))
                                    .size(21.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                        },
                    );
                    let gpu_fill = if hw.gpu.usage_percent >= 85.0 {
                        p.danger
                    } else if hw.gpu.usage_percent >= 60.0 {
                        p.warning
                    } else {
                        p.success
                    };
                    progress_bar_styled(ui, hw.gpu.usage_percent / 100.0, gpu_fill, 6.0);
                    ui.add_space(6.0);
                    sub_card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(56.0);
                        setting_row_split(
                            ui,
                            |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "VRAM {}",
                                        format_bytes(hw.gpu.in_use_memory_bytes)
                                    ))
                                    .size(11.0)
                                    .strong()
                                    .color(p.accent_text),
                                );
                            },
                            |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Render {:.0}% • Tiler {:.0}%",
                                        hw.gpu.renderer_percent, hw.gpu.tiler_percent
                                    ))
                                    .size(11.0)
                                    .color(p.text_muted),
                                );
                            },
                        );
                        let vram_max = hw
                            .gpu
                            .max_recommended_memory_bytes
                            .max(hw.total_memory_bytes)
                            .max(1);
                        let vram_frac = (hw.gpu.in_use_memory_bytes as f32) / (vram_max as f32);
                        ui.add_space(2.0);
                        progress_bar_styled(ui, vram_frac, p.accent, 5.0);
                        ui.add_space(2.0);
                        setting_row_split(
                            ui,
                            |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {}",
                                        t("dashboard.max"),
                                        format_bytes(vram_max)
                                    ))
                                    .size(10.5)
                                    .color(p.text_muted),
                                );
                            },
                            |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {}",
                                        t("dashboard.alloc"),
                                        format_bytes(hw.gpu.alloc_memory_bytes)
                                    ))
                                    .size(10.5)
                                    .color(p.text_muted),
                                );
                            },
                        );
                    });
                }
                _ => {
                    // Card 3: RAM
                    let high_mem = hw.memory_usage_percent > 85.0;
                    setting_row_split(
                        ui,
                        |ui| {
                            badge_pill(
                                ui,
                                if high_mem {
                                    t("dashboard.high_pressure")
                                } else {
                                    t("dashboard.healthy")
                                },
                                if high_mem { p.warning } else { p.success },
                                if high_mem {
                                    p.warning_soft
                                } else {
                                    p.success_soft
                                },
                            );
                        },
                        |ui| {
                            ui.label(RichText::new("🧠 RAM").size(13.5).strong());
                        },
                    );
                    setting_row_split(
                        ui,
                        |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} / {}",
                                    format_bytes(hw.used_memory_bytes),
                                    format_bytes(hw.total_memory_bytes)
                                ))
                                .size(11.5)
                                .color(p.text_muted),
                            );
                        },
                        |ui| {
                            ui.label(
                                RichText::new(format!("{:.1}%", hw.memory_usage_percent))
                                    .size(21.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                        },
                    );
                    let mem_fill = if hw.memory_usage_percent >= 88.0 {
                        p.danger
                    } else if hw.memory_usage_percent >= 75.0 {
                        p.warning
                    } else {
                        p.accent
                    };
                    progress_bar_styled(ui, hw.memory_usage_percent / 100.0, mem_fill, 6.0);
                    ui.add_space(6.0);
                    sub_card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(56.0);
                        ui.add_space(6.0);
                        ui.columns(3, |rcols| {
                            rcols[0].vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(t("dashboard.used"))
                                        .size(10.5)
                                        .color(p.text_muted),
                                );
                                ui.label(
                                    RichText::new(format_bytes(hw.used_memory_bytes))
                                        .size(12.0)
                                        .strong()
                                        .color(p.accent_text),
                                );
                            });
                            rcols[1].vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(t("dashboard.available"))
                                        .size(10.5)
                                        .color(p.text_muted),
                                );
                                ui.label(
                                    RichText::new(format_bytes(hw.available_memory_bytes))
                                        .size(12.0)
                                        .strong()
                                        .color(p.success),
                                );
                            });
                            rcols[2].vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("Swap").size(10.5).color(p.text_muted),
                                );
                                ui.label(
                                    RichText::new(format_bytes(hw.used_swap_bytes))
                                        .size(12.0)
                                        .strong()
                                        .color(p.text_primary),
                                );
                            });
                        });
                    });
                }
            };

            if ui.available_width() >= 780.0 {
                equal_card_columns(ui, "hw_overview_row1", 12.0, 3, &mut render_row1_card);
            } else {
                for idx in 0..3 {
                    card_frame().show(ui, |ui| render_row1_card(idx, ui));
                    if idx < 2 {
                        ui.add_space(10.0);
                    }
                }
            }

            ui.add_space(10.0);

            // Row 2: 3 Symmetrical Secondary Cards (Thermal & Power | SSD Storage | Network I/O)
            let mut toggle_sensors = false;
            let mut render_row2_card = |idx: usize, ui: &mut egui::Ui| match idx {
                0 => {
                    // Card 4: Thermal & Power
                    setting_row_split(
                        ui,
                        |ui| {
                            let toggle_lbl = if self.hw_show_all_sensors {
                                t("dashboard.sensors")
                            } else {
                                t("dashboard.sensors_2")
                            };
                            if secondary_button(ui, toggle_lbl).clicked() {
                                toggle_sensors = true;
                            }
                        },
                        |ui| {
                            ui.label(
                                RichText::new(t("dashboard.thermal_power"))
                                    .size(13.5)
                                    .strong(),
                            );
                        },
                    );
                    ui.add_space(6.0);
                    equal_sub_card_columns(ui, "hw_thermal_3box", 6.0, 3, |s_idx, ui| {
                        ui.vertical_centered(|ui| match s_idx {
                            0 => {
                                let c_col = if hw.temperatures.cpu_temp_c >= 80.0 {
                                    p.danger
                                } else if hw.temperatures.cpu_temp_c >= 65.0 {
                                    p.warning
                                } else {
                                    p.success
                                };
                                ui.label(
                                    RichText::new("CPU SoC")
                                        .size(10.5)
                                        .color(p.text_muted),
                                );
                                ui.label(
                                    RichText::new(format!("{:.1}°C", hw.temperatures.cpu_temp_c))
                                        .size(13.5)
                                        .strong()
                                        .color(c_col),
                                );
                            }
                            1 => {
                                let g_temp = if hw.gpu.temp_c > 0.0 {
                                    hw.gpu.temp_c
                                } else {
                                    hw.temperatures.gpu_temp_c
                                };
                                let g_col = if g_temp >= 80.0 {
                                    p.danger
                                } else if g_temp >= 65.0 {
                                    p.warning
                                } else {
                                    p.success
                                };
                                ui.label(
                                    RichText::new("GPU").size(10.5).color(p.text_muted),
                                );
                                ui.label(
                                    RichText::new(format!("{:.1}°C", g_temp))
                                        .size(13.5)
                                        .strong()
                                        .color(g_col),
                                );
                            }
                            _ => {
                                if hw.battery.has_battery {
                                    ui.label(
                                        RichText::new(t("dashboard.battery"))
                                            .size(10.5)
                                            .color(p.text_muted),
                                    );
                                    let bat_txt = format!(
                                        "{}%{}",
                                        hw.battery.percentage,
                                        if hw.battery.is_charging { " ⚡" } else { "" }
                                    );
                                    ui.label(
                                        RichText::new(bat_txt)
                                            .size(13.5)
                                            .strong()
                                            .color(p.success),
                                    )
                                    .on_hover_text(translate_power_source(
                                        &hw.battery.power_source,
                                    ));
                                } else {
                                    ui.label(
                                        RichText::new(t("dashboard.max_temp"))
                                            .size(10.5)
                                            .color(p.text_muted),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{:.1}°C",
                                            hw.temperatures.max_temp_c
                                        ))
                                        .size(13.5)
                                        .strong()
                                        .color(p.warning),
                                    );
                                }
                            }
                        });
                    });
                }
                1 => {
                    // Card 5: SSD Storage
                    setting_row_split(
                        ui,
                        |ui| {
                            badge_pill(
                                ui,
                                &format!("{:.1}%", hw.disk_usage_percent),
                                p.accent_text,
                                p.accent_soft,
                            );
                        },
                        |ui| {
                            ui.label(
                                RichText::new(t("dashboard.ssd_storage"))
                                    .size(13.5)
                                    .strong(),
                            );
                        },
                    );
                    ui.add_space(4.0);
                    let disk_fill = if hw.disk_usage_percent >= 90.0 {
                        p.danger
                    } else if hw.disk_usage_percent >= 75.0 {
                        p.warning
                    } else {
                        p.accent
                    };
                    progress_bar_styled(ui, hw.disk_usage_percent / 100.0, disk_fill, 6.0);
                    ui.add_space(6.0);
                    sub_card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.columns(3, |dcols| {
                            dcols[0].vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(t("dashboard.used_2"))
                                        .size(10.5)
                                        .color(p.text_muted),
                                );
                                ui.label(
                                    RichText::new(format_bytes(hw.disk_used_bytes))
                                        .size(12.0)
                                        .strong()
                                        .color(p.text_primary),
                                );
                            });
                            dcols[1].vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(t("dashboard.free"))
                                        .size(10.5)
                                        .color(p.text_muted),
                                );
                                ui.label(
                                    RichText::new(format_bytes(hw.disk_available_bytes))
                                        .size(12.0)
                                        .strong()
                                        .color(p.success),
                                );
                            });
                            dcols[2].vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(t("common.total"))
                                        .size(10.5)
                                        .color(p.text_muted),
                                );
                                ui.label(
                                    RichText::new(format_bytes(hw.disk_total_bytes))
                                        .size(12.0)
                                        .strong()
                                        .color(p.text_secondary),
                                );
                            });
                        });
                    });
                }
                _ => {
                    // Card 6: Network I/O
                    setting_row_split(
                        ui,
                        |ui| {
                            badge_pill(
                                ui,
                                &format!("⏱ {}", format_uptime_compact(hw.uptime_seconds)),
                                p.text_secondary,
                                p.bg_input,
                            );
                        },
                        |ui| {
                            ui.label(
                                RichText::new(t("dashboard.network_i_o"))
                                    .size(13.5)
                                    .strong(),
                            );
                        },
                    );
                    ui.add_space(6.0);
                    equal_sub_card_columns(ui, "hw_net_2box", 8.0, 2, |n_idx, ui| {
                        ui.vertical_centered(|ui| match n_idx {
                            0 => {
                                ui.label(
                                    RichText::new(t("dashboard.download"))
                                        .size(10.5)
                                        .color(p.text_muted),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{}/s",
                                        format_bytes(hw.net_rx_bytes_per_sec)
                                    ))
                                    .size(13.0)
                                    .strong()
                                    .color(p.success),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {}",
                                        t("common.total"),
                                        format_bytes(hw.net_total_rx_bytes)
                                    ))
                                    .size(10.5)
                                    .color(p.text_muted),
                                );
                            }
                            _ => {
                                ui.label(
                                    RichText::new(t("dashboard.upload"))
                                        .size(10.5)
                                        .color(p.text_muted),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{}/s",
                                        format_bytes(hw.net_tx_bytes_per_sec)
                                    ))
                                    .size(13.0)
                                    .strong()
                                    .color(p.accent_text),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {}",
                                        t("common.total"),
                                        format_bytes(hw.net_total_tx_bytes)
                                    ))
                                    .size(10.5)
                                    .color(p.text_muted),
                                );
                            }
                        });
                    });
                }
            };

            if ui.available_width() >= 780.0 {
                equal_card_columns(ui, "hw_overview_row2", 12.0, 3, &mut render_row2_card);
            } else {
                for idx in 0..3 {
                    card_frame().show(ui, |ui| render_row2_card(idx, ui));
                    if idx < 2 {
                        ui.add_space(10.0);
                    }
                }
            }
            if toggle_sensors {
                self.hw_show_all_sensors = !self.hw_show_all_sensors;
            }

            if self.hw_show_all_sensors && !hw.temperatures.sensors.is_empty() {
                ui.add_space(8.0);
                card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "☀ {} ({})",
                                t("dashboard.hardware_temperature_sensors"),
                                hw.temperatures.sensors.len()
                            ))
                            .size(13.0)
                            .strong()
                            .color(p.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if secondary_button(ui, t("dashboard.hide_sensors")).clicked()
                            {
                                self.hw_show_all_sensors = false;
                            }
                        });
                    });
                    thin_divider(ui);
                    ui.columns(3, |scols| {
                        for (idx, s) in hw.temperatures.sensors.iter().enumerate() {
                            let col = &mut scols[idx % 3];
                            let temp_col = if s.celsius >= 80.0 {
                                p.danger
                            } else if s.celsius >= 65.0 {
                                p.warning
                            } else {
                                p.success
                            };
                            sub_card_frame().show(col, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(sanitize_ui_text(&s.name))
                                            .size(11.5)
                                            .strong()
                                            .color(p.text_primary),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            badge_pill(
                                                ui,
                                                &format!("{:.1}°C", s.celsius),
                                                temp_col,
                                                p.bg_card,
                                            );
                                        },
                                    );
                                });
                            });
                            col.add_space(4.0);
                        }
                    });
                });
            }

            ui.add_space(8.0);

            // Row 3: Top 5 Processes Quick Card
            card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t("dashboard.top_5_resource_intensive_processes"))
                        .size(13.5)
                        .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(
                            ui,
                            t("dashboard.view_all_processes"),
                        )
                        .clicked()
                        {
                            self.hw_subtab = HardwareSubTab::Processes;
                        }
                    });
                });
                thin_divider(ui);

                let mut kill_target: Option<(u32, String)> = None;
                for proc in hw.top_processes.iter().take(5) {
                    setting_row_split(
                        ui,
                        |ui| {
                            if danger_button(ui, t("dashboard.force_quit")).clicked() {
                                kill_target = Some((proc.pid, proc.name.clone()));
                            }
                            badge_pill(
                                ui,
                                &format!("{:.1} MB", proc.memory_mb),
                                p.accent_text,
                                p.accent_soft,
                            );
                            badge_pill(
                                ui,
                                &format!("CPU {:.1}%", proc.cpu_percent),
                                p.warning,
                                p.warning_soft,
                            );
                        },
                        |ui| {
                            badge_pill(
                                ui,
                                &format!("PID {}", proc.pid),
                                p.text_muted,
                                p.bg_input,
                            );
                            truncated_name_label(ui, &proc.name, 28, 12.5, p.text_primary);
                        },
                    );
                    thin_divider(ui);
                }
                if let Some((pid, name)) = kill_target {
                    match core_monitor::kill_process(pid, true) {
                        Ok(msg) => {
                            self.show_toast(format!("✓ {} ({})", msg, name));
                            self.hw_data = Some(core_monitor::get_hardware_dashboard(
                                &self.hw_sort_by,
                                self.hw_limit,
                            ));
                        }
                        Err(err) => self.show_toast(format!("✕ {}", err)),
                    }
                }
            });
        } else {
            // Processes Sub-Tab
            card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [320.0, 26.0],
                        egui::TextEdit::singleline(&mut self.hw_process_filter).hint_text(t("dashboard.filter_processes_name_pid")),
                    );
                });
                thin_divider(ui);

                let filter_lc = self.hw_process_filter.trim().to_lowercase();
                let mut kill_target: Option<(u32, String)> = None;

                for proc in &hw.top_processes {
                    if !filter_lc.is_empty()
                        && !proc.name.to_lowercase().contains(&filter_lc)
                        && !proc.pid.to_string().contains(&filter_lc)
                    {
                        continue;
                    }
                    setting_row_split(
                        ui,
                        |ui| {
                            if danger_button(ui, t("dashboard.force_quit")).clicked() {
                                kill_target = Some((proc.pid, proc.name.clone()));
                            }
                            ui.label(
                                RichText::new(format!(
                                    "R: {} / W: {}",
                                    format_bytes(proc.disk_read_bytes),
                                    format_bytes(proc.disk_written_bytes)
                                ))
                                .font(FontId::monospace(10.5))
                                .color(p.text_muted),
                            );
                            badge_pill(
                                ui,
                                &format!("{:.1} MB ({:.1}%)", proc.memory_mb, proc.memory_percent),
                                p.accent_text,
                                p.accent_soft,
                            );
                            badge_pill(
                                ui,
                                &format!("CPU {:.1}%", proc.cpu_percent),
                                p.warning,
                                p.warning_soft,
                            );
                        },
                        |ui| {
                            badge_pill(
                                ui,
                                &format!("PID {}", proc.pid),
                                p.text_muted,
                                p.bg_input,
                            );
                            truncated_name_label(ui, &proc.name, 28, 12.5, p.text_primary);
                        },
                    );
                    thin_divider(ui);
                }

                if let Some((pid, name)) = kill_target {
                    match core_monitor::kill_process(pid, true) {
                        Ok(msg) => {
                            self.show_toast(format!("✓ {} ({})", msg, name));
                            self.hw_data = Some(core_monitor::get_hardware_dashboard(
                                &self.hw_sort_by,
                                self.hw_limit,
                            ));
                        }
                        Err(err) => self.show_toast(format!("✕ {}", err)),
                    }
                }
            });
        }
    }

    // ========================================================================
    // Screen 3: Clipboard (Matching `ui/js/screens/clipboard-tab.js`)
    // ========================================================================
    fn render_tab_clipboard(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        proxy: &EventLoopProxy<AppUserEvent>,
    ) {
        if self.last_clip_refresh.elapsed() >= Duration::from_secs(2) {
            self.clip_result = core_clipboard::query_clipboard_page(
                &self.clip_query,
                &self.clip_filter,
                self.clip_page,
                self.clip_page_size,
            );
            self.clip_stats = core_clipboard::get_clipboard_stats();
            self.last_clip_refresh = Instant::now();
        }
        ctx.request_repaint_after(Duration::from_secs(2));

        let p = palette();

        // 1. Page Header
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t("dashboard.clipboard_history_sqlite"))
                    .size(16.5)
                    .strong()
                    .color(p.text_primary),
            );
            tip_badge(
                ui,
                t("dashboard.automatically_saves_up_1_000"),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if danger_button(ui, t("dashboard.clear_unpinned"))
                    .clicked()
                {
                    let _ = core_clipboard::clear_unpinned_clipboard_items();
                    self.clip_textures.clear();
                    self.refresh_active_tab_now();
                }
                let priv_lbl = t("dashboard.privacy_retention");
                if (if self.clip_show_privacy {
                    primary_button(ui, priv_lbl)
                } else {
                    secondary_button(ui, priv_lbl)
                })
                .clicked()
                {
                    self.clip_show_privacy = !self.clip_show_privacy;
                    if self.clip_show_privacy {
                        self.clip_settings = core_clipboard::get_clipboard_settings();
                        self.running_apps = core_input::list_running_gui_apps();
                    }
                }
                if primary_button(
                    ui,
                    &format!(
                        "⚡ {} ({})",
                        t("dashboard.open_left_drawer"),
                        self.input_cfg.clipboard_popup_shortcut
                    ),
                )
                .clicked()
                {
                    let _ = proxy.send_event(AppUserEvent::ToggleClipboardDrawer);
                }

                let mut enabled = self.input_cfg.clipboard_enabled;
                if toggle_switch(ui, &mut enabled).changed() {
                    self.input_cfg.clipboard_enabled = enabled;
                    core_clipboard::set_clipboard_enabled(enabled);
                    self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
                }
                ui.label(
                    RichText::new(if enabled {
                        t("dashboard.recording")
                    } else {
                        t("dashboard.paused")
                    })
                    .size(11.5)
                    .color(p.text_secondary),
                );
            });
        });

        ui.add_space(6.0);

        // 2. Sub-tab Bar: Filter Pills + Stat Pills
        ui.horizontal(|ui| {
            pill_tabs_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    let all_lbl = format!(
                        "{} ({})",
                        t("common.all"),
                        self.clip_stats.total_items
                    );
                    let img_lbl = format!(
                        "🖼 {} ({})",
                        t("common.images"),
                        self.clip_stats.image_items
                    );
                    let pin_lbl = format!(
                        "📌 {} ({})",
                        t("dashboard.pinned"),
                        self.clip_stats.pinned_items
                    );
                    for (fk, lbl) in [
                        ("all", all_lbl.as_str()),
                        ("text", t("common.text")),
                        ("image", img_lbl.as_str()),
                        ("pinned", pin_lbl.as_str()),
                    ] {
                        if pill_tab_button(ui, self.clip_filter == fk, lbl).clicked()
                            && self.clip_filter != fk
                        {
                            self.clip_filter = fk.to_string();
                            self.clip_page = 1;
                            self.refresh_active_tab_now();
                        }
                    }
                });
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                badge_pill(
                    ui,
                    &format!("💾 {}", format_bytes(self.clip_stats.disk_usage_bytes)),
                    p.text_secondary,
                    p.bg_card,
                );
                badge_pill(
                    ui,
                    &format!(
                        "{}: {}/{}",
                        t("dashboard.stored"),
                        self.clip_stats.total_items,
                        self.clip_stats.max_capacity
                    ),
                    p.accent_text,
                    p.accent_soft,
                );
            });
        });

        thin_divider(ui);
        ui.add_space(4.0);

        // 3. Search & Pagination Toolbar Card
        card_frame().show(ui, |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let resp = ui.add_sized(
                        [320.0, 27.0],
                        egui::TextEdit::singleline(&mut self.clip_query)
                            .vertical_align(egui::Align::Center)
                            .hint_text(t("dashboard.search_text_path_source_app")),
                    );
                    if resp.changed() {
                        self.clip_page = 1;
                        self.refresh_active_tab_now();
                    }

                    ui.allocate_ui_with_layout(
                        egui::vec2(98.0, 27.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().interact_size.y = 27.0;
                            ui.spacing_mut().button_padding = egui::vec2(8.0, 5.5);
                            ComboBox::from_id_salt("clip_page_size_combo")
                                .width(98.0)
                                .selected_text(format!(
                                    "{} / {}",
                                    self.clip_page_size,
                                    t("dashboard.page")
                                ))
                                .show_ui(ui, |ui| {
                                    for sz in [15usize, 25, 50] {
                                        if ui
                                            .selectable_value(
                                                &mut self.clip_page_size,
                                                sz,
                                                format!("{} / {}", sz, t("dashboard.page")),
                                            )
                                            .changed()
                                        {
                                            self.clip_page = 1;
                                            self.refresh_active_tab_now();
                                        }
                                    }
                                });
                        },
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                self.clip_page < self.clip_result.total_pages,
                                egui::Button::new(t("dashboard.next"))
                                    .min_size(egui::vec2(0.0, 27.0)),
                            )
                            .clicked()
                        {
                            self.clip_page += 1;
                            self.refresh_active_tab_now();
                        }
                        ui.label(
                            RichText::new(format!(
                                "{} {} / {} ({} {})",
                                t("common.page"),
                                self.clip_result.page,
                                self.clip_result.total_pages,
                                self.clip_result.total_matching,
                                t("common.items")
                            ))
                            .size(11.5)
                            .color(p.text_secondary),
                        );
                        if ui
                            .add_enabled(
                                self.clip_page > 1,
                                egui::Button::new(t("common.prev"))
                                    .min_size(egui::vec2(0.0, 27.0)),
                            )
                            .clicked()
                        {
                            self.clip_page = self.clip_page.saturating_sub(1).max(1);
                            self.refresh_active_tab_now();
                        }
                    });
                },
            );
        });

        ui.add_space(6.0);

        if self.clip_show_privacy {
            sub_card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 28.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.label(
                            RichText::new(t("dashboard.clipboard_privacy_auto_retention"))
                            .size(13.0)
                            .strong()
                            .color(p.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let retention_label = |days: u32| -> &'static str {
                                match days {
                                    7 => t("dashboard.k_7_days"),
                                    30 => t("dashboard.k_30_days"),
                                    90 => t("dashboard.k_90_days"),
                                    _ => t("dashboard.never_keep_1_000"),
                                }
                            };
                            ui.allocate_ui_with_layout(
                                egui::vec2(210.0, 27.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().interact_size.y = 27.0;
                                    ui.spacing_mut().button_padding = egui::vec2(8.0, 5.5);
                                    ComboBox::from_id_salt("clip_retention_combo")
                                        .width(210.0)
                                        .selected_text(retention_label(
                                            self.clip_settings.retention_days,
                                        ))
                                        .show_ui(ui, |ui| {
                                            for days in [0u32, 7, 30, 90] {
                                                let selected =
                                                    self.clip_settings.retention_days == days;
                                                if ui
                                                    .selectable_label(
                                                        selected,
                                                        retention_label(days),
                                                    )
                                                    .clicked()
                                                    && !selected
                                                {
                                                    self.clip_settings.retention_days = days;
                                                    self.clip_settings =
                                                        core_clipboard::update_clipboard_settings(
                                                            self.clip_settings.clone(),
                                                        );
                                                    self.refresh_active_tab_now();
                                                    self.show_toast(t("dashboard.updated_clipboard_retention_policy"));
                                                }
                                            }
                                        });
                                },
                            );
                            ui.label(
                                RichText::new(t("dashboard.auto_delete_unpinned"))
                                    .size(11.5)
                                    .color(p.text_secondary),
                            );
                        });
                    },
                );

                thin_divider(ui);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t("dashboard.excluded_apps_never_recorded"))
                        .size(12.0)
                        .strong()
                        .color(p.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, t("dashboard.reset_defaults"))
                            .clicked()
                        {
                            self.clip_settings = core_clipboard::reset_clipboard_excluded_apps();
                            self.show_toast(t("dashboard.restored_default_excluded_password"));
                        }
                    });
                });

                ui.horizontal_wrapped(|ui| {
                    let mut remove_bundle: Option<String> = None;
                    for b in &self.clip_settings.excluded_apps {
                        let btn_lbl = format!("{}  ×", b);
                        if secondary_button(ui, &btn_lbl)
                            .on_hover_text(t("common.click_remove"))
                            .clicked()
                        {
                            remove_bundle = Some(b.clone());
                        }
                    }
                    if let Some(rem) = remove_bundle {
                        self.clip_settings
                            .excluded_apps
                            .retain(|x| !x.eq_ignore_ascii_case(&rem));
                        self.clip_settings =
                            core_clipboard::update_clipboard_settings(self.clip_settings.clone());
                    }
                });

                ui.add_space(4.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 28.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        let resp = ui.add_sized(
                            [240.0, 27.0],
                            egui::TextEdit::singleline(&mut self.clip_new_exclude_bundle)
                                .vertical_align(egui::Align::Center)
                                .hint_text("com.example.App"),
                        );
                        let enter_add = resp.lost_focus()
                            && ui.input(|i| i.key_pressed(Key::Enter))
                            && !self.clip_new_exclude_bundle.trim().is_empty();
                        if (secondary_button(ui, t("common.plus_add_bundle_id"))
                            .clicked()
                            || enter_add)
                            && !self.clip_new_exclude_bundle.trim().is_empty()
                        {
                            let new_b = self.clip_new_exclude_bundle.trim().to_string();
                            if !self
                                .clip_settings
                                .excluded_apps
                                .iter()
                                .any(|x| x.eq_ignore_ascii_case(&new_b))
                            {
                                self.clip_settings.excluded_apps.push(new_b);
                                self.clip_settings = core_clipboard::update_clipboard_settings(
                                    self.clip_settings.clone(),
                                );
                            }
                            self.clip_new_exclude_bundle.clear();
                        }

                        let mut add_running_bundle: Option<String> = None;
                        ui.allocate_ui_with_layout(
                            egui::vec2(210.0, 27.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().interact_size.y = 27.0;
                                ui.spacing_mut().button_padding = egui::vec2(8.0, 5.5);
                                ComboBox::from_id_salt("clip_add_running_app_combo")
                                    .width(210.0)
                                    .selected_text(t("common.plus_add_running_app"))
                                    .show_ui(ui, |ui| {
                                        if self.running_apps.is_empty() {
                                            self.running_apps = core_input::list_running_gui_apps();
                                        }
                                        for app in &self.running_apps {
                                            let label =
                                                format!("{} ({})", app.app_name, app.bundle_id);
                                            if ui.selectable_label(false, label).clicked() {
                                                add_running_bundle = Some(app.bundle_id.clone());
                                            }
                                        }
                                    });
                            },
                        );
                        if let Some(bid) = add_running_bundle {
                            if !self
                                .clip_settings
                                .excluded_apps
                                .iter()
                                .any(|x| x.eq_ignore_ascii_case(&bid))
                            {
                                self.clip_settings.excluded_apps.push(bid);
                                self.clip_settings = core_clipboard::update_clipboard_settings(
                                    self.clip_settings.clone(),
                                );
                            }
                        }
                    },
                );
            });
            ui.add_space(6.0);
        }

        let mut act_copy: Option<i64> = None;
        let mut act_pin: Option<i64> = None;
        let mut act_del: Option<i64> = None;

        for item in &self.clip_result.items {
            card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    badge_pill(
                        ui,
                        if item.kind == "image" {
                            t("dashboard.image")
                        } else {
                            t("common.text")
                        },
                        p.accent_text,
                        p.accent_soft,
                    );
                    if !item.source_app.is_empty() {
                        badge_pill(ui, &item.source_app, p.text_secondary, p.bg_input);
                    }
                    ui.label(
                        RichText::new(format_bytes(item.byte_size.max(0) as u64))
                            .size(11.0)
                            .color(p.text_muted),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if danger_button(ui, "🗑").clicked() {
                            act_del = Some(item.id);
                        }
                        let pin_lbl = if item.is_pinned {
                            t("common.pinned")
                        } else {
                            t("dashboard.pin")
                        };
                        if secondary_button(ui, pin_lbl).clicked() {
                            act_pin = Some(item.id);
                        }
                        if primary_button(ui, t("dashboard.copy")).clicked() {
                            act_copy = Some(item.id);
                        }
                    });
                });

                if item.kind == "image" {
                    if self.clip_textures.len() > 30 {
                        self.clip_textures.clear();
                    }
                    let tex = self.clip_textures.entry(item.id).or_insert_with(|| {
                        let src = if !item.image_path.is_empty() {
                            &item.image_path
                        } else {
                            &item.image_data_url
                        };
                        if let Some((w, h, rgba)) = decode_data_url_or_path_to_rgba8(src) {
                            let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                            ctx.load_texture(
                                format!("dash_clip_{}", item.id),
                                img,
                                TextureOptions::LINEAR,
                            )
                        } else {
                            let empty = ColorImage::new([1, 1], Color32::TRANSPARENT);
                            ctx.load_texture(
                                format!("dash_clip_empty_{}", item.id),
                                empty,
                                TextureOptions::NEAREST,
                            )
                        }
                    });
                    let sz = tex.size_vec2();
                    if sz.x > 1.0 && sz.y > 1.0 {
                        let scale = (360.0 / sz.x).min(130.0 / sz.y).min(1.0);
                        ui.add(
                            egui::Image::new((tex.id(), egui::vec2(sz.x * scale, sz.y * scale)))
                                .rounding(Rounding::same(6.0)),
                        );
                    }
                } else {
                    let preview_raw: String = item.preview_text.chars().take(360).collect();
                    let preview = sanitize_ui_text(&preview_raw);
                    crate::gpu_ui::ensure_cjk_font_if_needed(ctx, &preview);
                    ui.label(RichText::new(preview).size(12.5).color(p.text_primary));
                }
            });
            ui.add_space(5.0);
        }

        if let Some(id) = act_copy {
            let _ = core_clipboard::activate_clipboard_item(id, false);
            self.show_toast(t("dashboard.copied_item_macos_clipboard"));
            self.refresh_active_tab_now();
        }
        if let Some(id) = act_pin {
            let _ = core_clipboard::toggle_pin_clipboard_item(id);
            self.refresh_active_tab_now();
        }
        if let Some(id) = act_del {
            let _ = core_clipboard::delete_clipboard_item(id);
            self.clip_textures.remove(&id);
            self.refresh_active_tab_now();
        }
    }

    // ========================================================================
    // Screen 4: Window Tiling (Matching `ui/js/screens/window-tiling.js`)
    // ========================================================================
    fn render_tab_tiling(&mut self, ui: &mut egui::Ui, proxy: &EventLoopProxy<AppUserEvent>) {
        let p = palette();

        // 1. Page Header
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t("dashboard.window_tiling_snapping"))
                .size(16.5)
                .strong()
                .color(p.text_primary),
            );
            tip_badge(
                ui,
                t("dashboard.snap_windows_halves_quarters_thirds"),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary_button(ui, t("common.restore_defaults"))
                    .clicked()
                {
                    self.window_shortcuts = core_window::reset_window_shortcuts();
                    core_input::sync_window_tiling_carbon_hotkeys();
                    self.show_toast(t("dashboard.restored_all_13_default_window"));
                }

                let mut edge_en = self.input_cfg.edge_snap_enabled;
                if toggle_switch(ui, &mut edge_en).changed() {
                    self.input_cfg.edge_snap_enabled = edge_en;
                    self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
                }
                ui.label(
                    RichText::new(t("dashboard.edge_snap"))
                        .size(11.5)
                        .color(p.text_secondary),
                )
                .on_hover_text(t("dashboard.drag_any_window_left_right"));
                ui.add_space(6.0);

                let mut snap_en = self.input_cfg.window_snapping_enabled;
                if toggle_switch(ui, &mut snap_en).changed() {
                    self.input_cfg.window_snapping_enabled = snap_en;
                    self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
                }
                ui.label(
                    RichText::new(if snap_en {
                        t("dashboard.enabled")
                    } else {
                        t("dashboard.disabled")
                    })
                    .size(11.5)
                    .color(p.text_secondary),
                );
            });
        });

        ui.add_space(6.0);

        if !self.permissions.accessibility_granted {
            sub_card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    badge_pill(
                        ui,
                        t("dashboard.missing_accessibility"),
                        p.warning,
                        p.warning_soft,
                    );
                    ui.label(
                        RichText::new(t("dashboard.grant_accessibility_permission_so_edge"))
                        .size(12.0)
                        .color(p.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, t("dashboard.refresh_2")).clicked() {
                            self.permissions = core_window::get_permissions_status();
                            core_input::notify_permissions_changed();
                        }
                        if secondary_button(ui, t("common.reset_tcc")).clicked() {
                            self.trigger_reset_permissions_async(ui.ctx());
                        }
                        if primary_button(ui, t("dashboard.grant_accessibility_2"))
                            .clicked()
                        {
                            core_window::request_or_open_permission("accessibility");
                        }
                    });
                });
            });
            ui.add_space(6.0);
        }

        // Collect unique categories
        let mut categories: Vec<String> = Vec::new();
        for b in &self.window_shortcuts {
            if !categories.contains(&b.category) {
                categories.push(b.category.clone());
            }
        }

        // 2. Sub-tab Bar: Category Filter Pills
        ui.horizontal(|ui| {
            pill_tabs_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    let all_lbl =
                        format!("{} ({})", t("common.all"), self.window_shortcuts.len());
                    if pill_tab_button(ui, self.tiling_category == "all", &all_lbl).clicked() {
                        self.tiling_category = "all".to_string();
                    }
                    for cat in &categories {
                        if pill_tab_button(
                            ui,
                            &self.tiling_category == cat,
                            translate_window_category(cat),
                        )
                        .clicked()
                        {
                            self.tiling_category = cat.clone();
                        }
                    }
                });
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(t("dashboard.drag_windows_screen_edges_press"))
                    .size(11.0)
                    .color(p.text_muted),
                );
            });
        });

        thin_divider(ui);
        ui.add_space(4.0);

        // 3. Window Shortcuts Table Card
        card_frame().show(ui, |ui| {
            let shortcuts_snapshot = self.window_shortcuts.clone();
            for b in shortcuts_snapshot {
                if self.tiling_category != "all" && b.category != self.tiling_category {
                    continue;
                }
                ui.horizontal(|ui| {
                    draw_window_layout_icon(ui, &b.action);
                    ui.label(
                        RichText::new(translate_window_action(&b.action, &b.label))
                            .size(13.0)
                            .strong()
                            .color(p.text_primary),
                    );
                    badge_pill(
                        ui,
                        translate_window_category(&b.category),
                        p.text_secondary,
                        p.bg_input,
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, "▶")
                            .on_hover_text(t("dashboard.test_window"))
                            .clicked()
                        {
                            let _ =
                                proxy.send_event(AppUserEvent::SnapOwnMainWindow(b.action.clone()));
                        }

                        let mut en = b.enabled;
                        if toggle_switch(ui, &mut en).changed() {
                            if let Ok(list) =
                                core_window::update_window_shortcut(&b.action, &b.shortcut, en)
                            {
                                self.window_shortcuts = list;
                                core_input::sync_window_tiling_carbon_hotkeys();
                            }
                        }

                        let is_recording = matches!(
                            &self.recording_shortcut,
                            Some(ShortcutRecordTarget::WindowTiling(act)) if act == &b.action
                        );
                        if shortcut_recorder_button(ui, &b.shortcut, is_recording).clicked() {
                            self.recording_shortcut =
                                Some(ShortcutRecordTarget::WindowTiling(b.action.clone()));
                        }
                    });
                });
                thin_divider(ui);
            }
        });
    }

    pub(super) fn add_or_select_mouse_profile(&mut self, bundle_id: &str, app_name: &str) {
        if !self
            .input_cfg
            .app_mouse_profiles
            .iter()
            .any(|p| p.bundle_id == bundle_id)
        {
            let b = bundle_id.to_lowercase();
            let icon = if b.contains("chrome") || b.contains("safari") || b.contains("arc") {
                "🌐"
            } else if b.contains("code") || b.contains("cursor") || b.contains("zed") {
                "💻"
            } else {
                "❖"
            };
            let is_browser =
                b.contains("chrome") || b.contains("safari") || b.contains("firefox") || b.contains("arc");
            self.input_cfg
                .app_mouse_profiles
                .push(core_input::AppMouseProfile {
                    bundle_id: bundle_id.to_string(),
                    app_name: app_name.to_string(),
                    icon: icon.to_string(),
                    enabled: true,
                    forward_action: if is_browser {
                        "default".to_string()
                    } else {
                        "space_right".to_string()
                    },
                    back_action: if is_browser {
                        "default".to_string()
                    } else {
                        "space_left".to_string()
                    },
                    middle_action: "default".to_string(),
                    smooth_scroll_mode: "inherit".to_string(),
                });
            self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
        }
        self.mouse_selected_profile = bundle_id.to_string();
    }

    // ========================================================================
    // Application Picker Modal (for Per-App Mouse Rules)
    // ========================================================================
    fn render_app_picker_modal(&mut self, ctx: &egui::Context) {
        let p = palette();
        let mut open = self.show_app_picker_modal;
        let mut picked: Option<(String, String)> = None;
        let mut pick_from_finder = false;

        egui::Window::new(t("dashboard.select_application_custom_mouse_profile"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .fixed_size(egui::vec2(460.0, 380.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [280.0, 26.0],
                    egui::TextEdit::singleline(&mut self.app_picker_filter).hint_text(t("dashboard.search_applications")),
                );
                if secondary_button(ui, t("dashboard.browse_finder")).clicked()
                {
                    pick_from_finder = true;
                }
            });
            thin_divider(ui);

            let q = self.app_picker_filter.trim().to_lowercase();
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for app in &self.installed_gui_apps {
                    if !q.is_empty()
                        && !app.app_name.to_lowercase().contains(&q)
                        && !app.bundle_id.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    let already = self
                        .input_cfg
                        .app_mouse_profiles
                        .iter()
                        .any(|prof| prof.bundle_id == app.bundle_id);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(
                                RichText::new(&app.app_name)
                                    .size(12.5)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.label(
                                RichText::new(&app.bundle_id)
                                    .font(FontId::monospace(10.5))
                                    .color(p.text_muted),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if already {
                                badge_pill(
                                    ui,
                                    t("dashboard.added"),
                                    p.success,
                                    p.success_soft,
                                );
                            } else if primary_button(ui, t("dashboard.plus_select")).clicked() {
                                picked = Some((app.bundle_id.clone(), app.app_name.clone()));
                            }
                        });
                    });
                    thin_divider(ui);
                }
            });
        });

        if pick_from_finder {
            if let Some(app) = core_input::pick_application_bundle_dialog() {
                picked = Some((app.bundle_id, app.app_name));
            }
        }
        if let Some((bid, name)) = picked {
            self.add_or_select_mouse_profile(&bid, &name);
            open = false;
        }
        self.show_app_picker_modal = open;
    }

    // ========================================================================
    // About & Self-Updater Modal (User-Controlled — Parity with v2.2.1)
    // ========================================================================
    fn render_about_modal(&mut self, ctx: &egui::Context, proxy: &EventLoopProxy<AppUserEvent>) {
        let p = palette();
        let mut open = self.show_about_modal;

        let checking_now = *self.update_checking.lock().unwrap();
        let has_cached_upd = self.update_result.lock().unwrap().is_some();
        if self.input_cfg.auto_check_updates && !checking_now && !has_cached_upd {
            self.trigger_update_check_async(false);
        }

        let mut toggled_auto_chk: Option<bool> = None;
        let mut do_manual_check = false;
        let mut do_skip_ver: Option<String> = None;
        let mut do_unskip = false;
        let mut do_disable_checks: Option<String> = None;
        let mut do_cancel_confirm = false;
        let mut do_start_confirm = false;
        let mut do_install: Option<(String, String)> = None;

        egui::Window::new(t("dashboard.about_mac_omni_tool"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .default_width(540.0)
            .min_width(520.0)
            .show(ctx, |ui| {
                ui.set_min_width(500.0);
                ui.horizontal(|ui| {
                    if let Some(tex) = &self.app_icon_tex {
                        ui.add(
                            egui::Image::new((tex.id(), egui::vec2(46.0, 46.0)))
                                .rounding(Rounding::same(10.0)),
                        );
                    }
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Mac Omni Tool — Pure Rust Metal GPU Edition")
                                .size(15.5)
                                .strong()
                                .color(p.text_primary),
                        );
                        ui.label(
                            RichText::new(format!(
                                "Version v{} • Single-Process egui + wgpu (Metal) • MIT License",
                                CURRENT_VERSION
                            ))
                            .size(12.0)
                            .color(p.text_secondary),
                        );
                    });
                });

                thin_divider(ui);

                let checking = *self.update_checking.lock().unwrap();
                let installing = *self.update_installing.lock().unwrap();
                let upd_opt = self.update_result.lock().unwrap().clone();
                let install_err_opt = self.update_install_error.lock().unwrap().clone();

                sub_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());

                    // Header row: master auto-notification toggle + clear guarantee
                    setting_row_split(
                        ui,
                        |ui| {
                            let mut auto_chk = self.input_cfg.auto_check_updates;
                            if toggle_switch(ui, &mut auto_chk).changed() {
                                toggled_auto_chk = Some(auto_chk);
                            }
                        },
                        |ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(
                                    RichText::new(t("dashboard.software_update_notifications_user"))
                                    .size(12.5)
                                    .strong()
                                    .color(p.accent_text),
                                );
                                ui.label(
                                    RichText::new(t("dashboard.only_notifies_when_new_release"))
                                    .size(11.0)
                                    .color(p.text_muted),
                                );
                            });
                        },
                    );

                    thin_divider(ui);

                    if checking {
                        ui.label(
                            RichText::new(t("dashboard.checking_github_releases_new_version"))
                            .size(12.5),
                        );
                        ctx.request_repaint_after(Duration::from_millis(200));
                    } else if installing {
                        ui.label(
                            RichText::new(t("dashboard.downloading_verifying_sha_256_installing"))
                            .size(12.5)
                            .strong()
                            .color(p.accent_text),
                        );
                        ctx.request_repaint_after(Duration::from_millis(200));
                    } else if !self.input_cfg.auto_check_updates && upd_opt.is_none() {
                        setting_row_split(
                            ui,
                            |ui| {
                                if secondary_button(
                                    ui,
                                    t("dashboard.turn_notifications"),
                                )
                                .clicked()
                                {
                                    toggled_auto_chk = Some(true);
                                }
                                if primary_button(
                                    ui,
                                    t("dashboard.check_updates"),
                                )
                                .clicked()
                                {
                                    do_manual_check = true;
                                }
                            },
                            |ui| {
                                let mode_lbl = tf(
                                    "update.checks_disabled_badge",
                                    &[("version", CURRENT_VERSION)],
                                );
                                badge_pill(ui, &mode_lbl, p.text_secondary, p.bg_card);
                            },
                        );
                    } else if let Some(res) = upd_opt {
                        if !res.ok {
                            setting_row_split(
                                ui,
                                |ui| {
                                    if secondary_button(ui, t("dashboard.retry")).clicked()
                                    {
                                        do_manual_check = true;
                                    }
                                },
                                |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "⚠ {}",
                                            res.error
                                                .unwrap_or_else(|| "Update check failed".to_string())
                                        ))
                                        .size(12.0)
                                        .color(p.warning),
                                    );
                                },
                            );
                        } else if res.has_update {
                            let is_skipped =
                                self.input_cfg.skipped_update_version == res.latest_version;
                            setting_row_split(
                                ui,
                                |ui| {
                                    if secondary_button(ui, t("dashboard.check"))
                                        .clicked()
                                    {
                                        do_manual_check = true;
                                    }
                                },
                                |ui| {
                                    if is_skipped {
                                        let lbl = tf(
                                            "update.keeping_skipped",
                                            &[
                                                ("current", &res.current_version),
                                                ("latest", &res.latest_version),
                                            ],
                                        );
                                        badge_pill(ui, &lbl, p.text_secondary, p.bg_card);
                                    } else {
                                        let lbl = tf(
                                            "update.new_available_badge",
                                            &[
                                                ("latest", &res.latest_version),
                                                ("current", &res.current_version),
                                            ],
                                        );
                                        badge_pill(ui, &lbl, p.success, p.success_soft);
                                    }
                                },
                            );

                            let notes = if is_vi() && !res.notes_vi.is_empty() {
                                &res.notes_vi
                            } else {
                                &res.notes_en
                            };
                            if !notes.is_empty() {
                                ui.add_space(4.0);
                                egui::Frame::none()
                                    .fill(p.bg_card)
                                    .stroke(Stroke::new(1.0_f32, p.border))
                                    .rounding(Rounding::same(7.0))
                                    .inner_margin(Margin::symmetric(10.0, 8.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ScrollArea::vertical().max_height(90.0).show(ui, |ui| {
                                            ui.label(
                                                RichText::new(notes)
                                                    .size(11.5)
                                                    .color(p.text_secondary),
                                            );
                                        });
                                    });
                            }

                            if let Some(err) = &install_err_opt {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!("⚠ {}", err))
                                        .size(11.5)
                                        .color(p.danger),
                                );
                            }

                            ui.add_space(6.0);
                            if self.confirm_install_update {
                                egui::Frame::none()
                                    .fill(p.warning_soft)
                                    .stroke(Stroke::new(1.0_f32, p.warning))
                                    .rounding(Rounding::same(8.0))
                                    .inner_margin(Margin::same(10.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        let prompt = tf(
                                            "update.confirm_prompt",
                                            &[("version", &res.latest_version)],
                                        );
                                        ui.label(
                                            RichText::new(prompt)
                                                .size(12.0)
                                                .strong()
                                                .color(p.text_primary),
                                        );
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            if primary_button(
                                                ui,
                                                t("dashboard.confirm_update_restart"),
                                            )
                                            .clicked()
                                            {
                                                do_install = Some((
                                                    res.zip_url.clone(),
                                                    res.sha256_zip.clone(),
                                                ));
                                            }
                                            if secondary_button(ui, t("dashboard.cancel"))
                                                .clicked()
                                            {
                                                do_cancel_confirm = true;
                                            }
                                        });
                                    });
                            } else {
                                ui.horizontal_wrapped(|ui| {
                                    let upd_btn_lbl = tf(
                                        "update.button_update_to",
                                        &[("version", &res.latest_version)],
                                    );
                                    if primary_button(ui, &upd_btn_lbl).clicked() {
                                        do_start_confirm = true;
                                    }
                                    if !res.dmg_url.is_empty()
                                        && secondary_button(
                                            ui,
                                            t("dashboard.download_dmg"),
                                        )
                                        .clicked()
                                    {
                                        let _ = std::process::Command::new("open")
                                            .arg(&res.dmg_url)
                                            .spawn();
                                    }
                                    if !is_skipped {
                                        let skip_lbl = tf(
                                            "update.skip_version",
                                            &[("version", &res.latest_version)],
                                        );
                                        if secondary_button(ui, &skip_lbl).clicked() {
                                            do_skip_ver = Some(res.latest_version.clone());
                                        }
                                    } else {
                                        let unskip_lbl = tf(
                                            "update.button_unskip",
                                            &[("version", &res.latest_version)],
                                        );
                                        if secondary_button(ui, &unskip_lbl).clicked() {
                                            do_unskip = true;
                                        }
                                    }
                                    if self.input_cfg.auto_check_updates
                                        && secondary_button(
                                            ui,
                                            t("dashboard.turn_off_checks"),
                                        )
                                        .clicked()
                                    {
                                        do_disable_checks = Some(res.latest_version.clone());
                                    }
                                });
                            }
                        } else {
                            setting_row_split(
                                ui,
                                |ui| {
                                    if self.input_cfg.auto_check_updates
                                        && secondary_button(
                                            ui,
                                            t("dashboard.turn_off_checks"),
                                        )
                                        .clicked()
                                    {
                                        do_disable_checks = Some(String::new());
                                    }
                                    if secondary_button(
                                        ui,
                                        t("dashboard.check_again"),
                                    )
                                    .clicked()
                                    {
                                        do_manual_check = true;
                                    }
                                },
                                |ui| {
                                    let lbl = tf(
                                        "update.up_to_date_badge",
                                        &[("version", &res.current_version)],
                                    );
                                    badge_pill(ui, &lbl, p.success, p.success_soft);
                                },
                            );
                        }
                    } else if primary_button(
                        ui,
                        t("dashboard.check_updates_now"),
                    )
                    .clicked()
                    {
                        do_manual_check = true;
                    }
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if secondary_button(ui, "🌐 GitHub: boykhacthang/mac-omni-tool").clicked() {
                        let _ = std::process::Command::new("open")
                            .arg("https://github.com/boykhacthang/mac-omni-tool")
                            .spawn();
                    }
                    if secondary_button(ui, "☕ Support on Ko-fi").clicked() {
                        let _ = std::process::Command::new("open")
                            .arg("https://ko-fi.com/I1R72A1475")
                            .spawn();
                    }
                });
            });

        if let Some(enabled) = toggled_auto_chk {
            self.input_cfg.auto_check_updates = enabled;
            if enabled {
                self.input_cfg.skipped_update_version.clear();
                self.dismissed_update_banner = false;
                self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
                self.show_toast(t("dashboard.turned_new_version_notifications"));
                self.trigger_update_check_async(true);
            } else {
                self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
                self.dismissed_update_banner = true;
                self.confirm_install_update = false;
                *self.update_result.lock().unwrap() = None;
                self.show_toast(t("dashboard.turned_off_automatic_update_notifications"));
            }
        } else if let Some(skip_ver) = do_disable_checks {
            self.input_cfg.auto_check_updates = false;
            if !skip_ver.is_empty() {
                self.input_cfg.skipped_update_version = skip_ver;
            }
            self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
            self.dismissed_update_banner = true;
            self.confirm_install_update = false;
            *self.update_result.lock().unwrap() = None;
            self.show_toast(t("dashboard.turned_off_automatic_update_notifications"));
        } else if let Some(ver) = do_skip_ver {
            self.skip_update_version(&ver);
        } else if do_unskip {
            self.input_cfg.skipped_update_version.clear();
            self.dismissed_update_banner = false;
            self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
            self.show_toast(t("dashboard.cleared_skip_preference_update"));
        } else if do_manual_check {
            self.trigger_update_check_async(true);
        } else if do_start_confirm {
            *self.update_install_error.lock().unwrap() = None;
            self.confirm_install_update = true;
        } else if do_cancel_confirm {
            self.confirm_install_update = false;
        } else if let Some((zip_url, sha)) = do_install {
            *self.update_install_error.lock().unwrap() = None;
            let inst_arc = self.update_installing.clone();
            let err_arc = self.update_install_error.clone();
            *inst_arc.lock().unwrap() = true;
            let p_clone = proxy.clone();
            std::thread::spawn(move || {
                match crate::updater::download_and_install_update(&zip_url, &sha) {
                    Ok(_) => {
                        std::thread::sleep(Duration::from_millis(250));
                        let _ = p_clone.send_event(AppUserEvent::QuitApp);
                    }
                    Err(e) => {
                        *err_arc.lock().unwrap() = Some(e);
                    }
                }
                *inst_arc.lock().unwrap() = false;
            });
        }

        if !open {
            self.confirm_install_update = false;
        }
        self.show_about_modal = open;
    }

    // ========================================================================
    // Interactive Keyboard Shortcut Recorder
    // ========================================================================
    fn handle_shortcut_recording(
        &mut self,
        ctx: &egui::Context,
        proxy: &EventLoopProxy<AppUserEvent>,
    ) {
        let mut cancel = false;
        let mut recorded_combo: Option<String> = None;

        ctx.input(|i| {
            if i.key_pressed(Key::Escape) {
                cancel = true;
                return;
            }
            for ev in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = ev
                {
                    let key_name = match key {
                        Key::A => Some("A"),
                        Key::B => Some("B"),
                        Key::C => Some("C"),
                        Key::D => Some("D"),
                        Key::E => Some("E"),
                        Key::F => Some("F"),
                        Key::G => Some("G"),
                        Key::H => Some("H"),
                        Key::I => Some("I"),
                        Key::J => Some("J"),
                        Key::K => Some("K"),
                        Key::L => Some("L"),
                        Key::M => Some("M"),
                        Key::N => Some("N"),
                        Key::O => Some("O"),
                        Key::P => Some("P"),
                        Key::Q => Some("Q"),
                        Key::R => Some("R"),
                        Key::S => Some("S"),
                        Key::T => Some("T"),
                        Key::U => Some("U"),
                        Key::V => Some("V"),
                        Key::W => Some("W"),
                        Key::X => Some("X"),
                        Key::Y => Some("Y"),
                        Key::Z => Some("Z"),
                        Key::Num0 => Some("0"),
                        Key::Num1 => Some("1"),
                        Key::Num2 => Some("2"),
                        Key::Num3 => Some("3"),
                        Key::Num4 => Some("4"),
                        Key::Num5 => Some("5"),
                        Key::Num6 => Some("6"),
                        Key::Num7 => Some("7"),
                        Key::Num8 => Some("8"),
                        Key::Num9 => Some("9"),
                        Key::ArrowLeft => Some("Left"),
                        Key::ArrowRight => Some("Right"),
                        Key::ArrowUp => Some("Up"),
                        Key::ArrowDown => Some("Down"),
                        Key::Enter => Some("Return"),
                        Key::Space => Some("Space"),
                        Key::Tab => Some("Tab"),
                        Key::F1 => Some("F1"),
                        Key::F2 => Some("F2"),
                        Key::F3 => Some("F3"),
                        Key::F4 => Some("F4"),
                        Key::F5 => Some("F5"),
                        Key::F6 => Some("F6"),
                        Key::F7 => Some("F7"),
                        Key::F8 => Some("F8"),
                        Key::F9 => Some("F9"),
                        Key::F10 => Some("F10"),
                        Key::F11 => Some("F11"),
                        Key::F12 => Some("F12"),
                        _ => None,
                    };

                    if let Some(k) = key_name {
                        let mut parts = Vec::new();
                        if modifiers.ctrl {
                            parts.push("Ctrl");
                        }
                        if modifiers.alt {
                            parts.push("Option");
                        }
                        if modifiers.shift {
                            parts.push("Shift");
                        }
                        if modifiers.command || modifiers.mac_cmd {
                            parts.push("Cmd");
                        }
                        if !parts.is_empty() || k.starts_with('F') {
                            parts.push(k);
                            recorded_combo =
                                Some(core_input::canonicalize_shortcut(&parts.join("+")));
                            break;
                        }
                    }
                }
            }
        });

        if cancel {
            self.recording_shortcut = None;
            return;
        }

        if let Some(combo) = recorded_combo {
            if let Some(target) = self.recording_shortcut.take() {
                match target {
                    ShortcutRecordTarget::WindowTiling(action) => {
                        let cur_en = self
                            .window_shortcuts
                            .iter()
                            .find(|b| b.action == action)
                            .map(|b| b.enabled)
                            .unwrap_or(true);
                        if let Ok(list) =
                            core_window::update_window_shortcut(&action, &combo, cur_en)
                        {
                            self.window_shortcuts = list;
                            core_input::sync_window_tiling_carbon_hotkeys();
                            self.show_toast(format!("✓ {}: {}", action, combo));
                        }
                    }
                    ShortcutRecordTarget::ConfigField(field) => {
                        match field.as_str() {
                            "screenshot_shortcut" => self.input_cfg.screenshot_shortcut = combo,
                            "screenshot_fullscreen_edit_shortcut" => {
                                self.input_cfg.screenshot_fullscreen_edit_shortcut = combo
                            }
                            "screenshot_fullscreen_copy_shortcut" => {
                                self.input_cfg.screenshot_fullscreen_copy_shortcut = combo
                            }
                            "clipboard_popup_shortcut" => {
                                self.input_cfg.clipboard_popup_shortcut = combo
                            }
                            "paste_plain_text_shortcut" => {
                                self.input_cfg.paste_plain_text_shortcut = combo
                            }
                            "alt_tab_shortcut" => self.input_cfg.alt_tab_shortcut = combo,
                            "dashboard_shortcut" => self.input_cfg.dashboard_shortcut = combo,
                            _ => {}
                        }
                        self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
                        let _ = proxy.send_event(AppUserEvent::SyncMenuBarConfig);
                    }
                }
            }
        }
    }
}

fn format_uptime_compact(secs: u64) -> String {
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        format!("{}d {}h", days, hours)
    } else if hours > 0 {
        format!("{}h {}m", hours, mins)
    } else {
        format!("{}m", mins.max(1))
    }
}
