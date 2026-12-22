use crate::events::AppUserEvent;
use crate::gpu_ui::dashboard::{DashboardState, DashboardTab, SettingsSubTab, ShortcutRecordTarget};
use crate::gpu_ui::{
    badge_pill, card_frame, equal_card_columns, equal_sub_card_columns, label_with_tip, palette,
    pill_tab_button, pill_tabs_frame, primary_button, sanitize_ui_text, secondary_button,
    setting_row_split, shortcut_recorder_button, sub_card_frame, thin_divider, toggle_switch,
    two_columns_with_divider,
};
use crate::i18n::{
    available_locales, current_locale_meta, is_light_theme, set_lang, set_theme, t,
    translate_chord_action, translate_menubar_mode, translate_mouse_action,
    translate_single_space_fallback, CHORD_ACTION_OPTIONS, MENUBAR_MODE_OPTIONS,
    MOUSE_ACTION_OPTIONS, SINGLE_SPACE_FALLBACK_OPTIONS,
};
use crate::updater::CURRENT_VERSION;
use egui::{ComboBox, FontId, Margin, RichText, Rounding, Stroke};
use egui_winit::winit::event_loop::EventLoopProxy;

impl DashboardState {
    pub(super) fn render_tab_settings(
        &mut self,
        ui: &mut egui::Ui,
        proxy: &EventLoopProxy<AppUserEvent>,
    ) {
        let p = palette();
        let avail_w = ui.available_width();

        // 1. Page Header
        setting_row_split(
            ui,
            |ui| {
                if secondary_button(ui, "⭐ GitHub (@boykhacthang)").clicked() {
                    let _ = std::process::Command::new("open")
                        .arg("https://github.com/boykhacthang/mac-omni-tool")
                        .spawn();
                }
                if secondary_button(ui, t("settings.about")).clicked() {
                    self.show_about_modal = true;
                }
            },
            |ui| {
                label_with_tip(
                    ui,
                    RichText::new(t("settings.settings_shortcuts_system_permissions"))
                    .size(16.5)
                    .strong()
                    .color(p.text_primary),
                    t("settings.configure_global_shortcuts_menu_bar"),
                );
            },
        );

        ui.add_space(6.0);

        // 2. Sub-tab Bar: Shortcuts & Features | System, Permissions & About
        let show_full_quick_btns = avail_w >= 820.0;
        let is_shortcuts_subtab = self.settings_subtab == SettingsSubTab::Shortcuts;
        let all_perms_ok = self.permissions.accessibility_granted
            && self.permissions.screen_recording_granted;
        setting_row_split(
            ui,
            |ui| {
                if is_shortcuts_subtab {
                    if secondary_button(
                        ui,
                        if show_full_quick_btns {
                            t("settings.open_clipboard")
                        } else {
                            "📋 Clipboard"
                        },
                    )
                    .clicked()
                    {
                        let _ = proxy.send_event(AppUserEvent::ToggleClipboardDrawer);
                    }
                    if show_full_quick_btns {
                        if secondary_button(ui, t("common.full_plus_copy")).clicked() {
                            let _ = proxy.send_event(AppUserEvent::TriggerFullscreenScreenshot {
                                display_id: 0,
                                instant_copy: true,
                            });
                        }
                        if secondary_button(ui, t("common.full_plus_edit"))
                            .clicked()
                        {
                            let _ = proxy.send_event(AppUserEvent::TriggerFullscreenScreenshot {
                                display_id: 0,
                                instant_copy: false,
                            });
                        }
                    }
                    if primary_button(ui, t("common.capture_region")).clicked() {
                        let _ = proxy.send_event(AppUserEvent::TriggerScreenshotOverlay);
                    }
                } else if all_perms_ok {
                    badge_pill(
                        ui,
                        t("settings.all_permissions_granted"),
                        p.success,
                        p.success_soft,
                    );
                } else {
                    badge_pill(
                        ui,
                        t("settings.missing_permissions"),
                        p.warning,
                        p.warning_soft,
                    );
                }
            },
            |ui| {
                pill_tabs_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if pill_tab_button(
                            ui,
                            self.settings_subtab == SettingsSubTab::Shortcuts,
                            t("settings.shortcuts_features"),
                        )
                        .clicked()
                        {
                            self.settings_subtab = SettingsSubTab::Shortcuts;
                        }
                        if pill_tab_button(
                            ui,
                            self.settings_subtab == SettingsSubTab::System,
                            t("settings.system_permissions_about"),
                        )
                        .clicked()
                        {
                            self.settings_subtab = SettingsSubTab::System;
                        }
                    });
                });
            },
        );

        thin_divider(ui);
        ui.add_space(4.0);

        if self.settings_subtab == SettingsSubTab::Shortcuts {
            // Card 1: Menu Bar & Background Mode (Responsive 2-Column Grid + Live Menu Bar Preview Badge)
            let mut mb_changed = false;
            card_frame().show(ui, |ui| {
                let icon_prefix = if self.input_cfg.menubar_icon == "none"
                    || self.input_cfg.menubar_icon.is_empty()
                {
                    String::new()
                } else {
                    format!("{} ", sanitize_ui_text(&self.input_cfg.menubar_icon))
                };
                let preview_text = if !self.input_cfg.menubar_enabled
                    || self.input_cfg.menubar_display_mode == "hidden"
                {
                    t("settings.hidden_running_silently")
                    .to_string()
                } else {
                    match self.input_cfg.menubar_display_mode.as_str() {
                        "temp_cpu" => format!("{}45°C • 12%", icon_prefix),
                        "temp_cpu_ram" => format!("{}45°C • 12% • 54%", icon_prefix),
                        "cpu_ram" => format!("{}CPU 12% • RAM 54%", icon_prefix),
                        "temp_only" => format!("{}45°C", icon_prefix),
                        "cpu_only" => format!("{}12%", icon_prefix),
                        "ram_only" => format!("{}54%", icon_prefix),
                        "ram_gb" => format!("{}8.6/16GB", icon_prefix),
                        "net_speed" => format!("{}↓1.2M ↑120K", icon_prefix),
                        "icon_only" => sanitize_ui_text(if self.input_cfg.menubar_icon == "none" {
                            "❖"
                        } else {
                            &self.input_cfg.menubar_icon
                        }),
                        "icon_name" => format!("{}Omni", icon_prefix),
                        "custom" => {
                            let mut parts = Vec::new();
                            if self.input_cfg.menubar_show_temp {
                                parts.push("45°C");
                            }
                            if self.input_cfg.menubar_show_cpu {
                                parts.push("12%");
                            }
                            if self.input_cfg.menubar_show_ram {
                                parts.push("54%");
                            }
                            if self.input_cfg.menubar_show_net {
                                parts.push("↓1.2M");
                            }
                            if parts.is_empty() {
                                format!("{}Omni", icon_prefix)
                            } else {
                                format!("{}{}", icon_prefix, parts.join(" • "))
                            }
                        }
                        _ => format!("{}45°C • 12%", icon_prefix),
                    }
                };

                setting_row_split(
                    ui,
                    |ui| {
                        egui::Frame::none()
                            .fill(p.bg_input)
                            .stroke(Stroke::new(1.0_f32, p.border))
                            .rounding(Rounding::same(6.0))
                            .inner_margin(Margin::symmetric(10.0, 3.0))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(&preview_text)
                                        .font(FontId::monospace(12.0))
                                        .strong()
                                        .color(p.text_primary),
                                );
                            });
                        ui.label(
                            RichText::new(t("settings.preview"))
                                .size(11.5)
                                .color(p.text_muted),
                        );
                    },
                    |ui| {
                        label_with_tip(
                            ui,
                            RichText::new(t("settings.menu_bar_status_bar_background"))
                            .size(14.0)
                            .strong(),
                            t("settings.customize_icon_live_hardware_telemetry"),
                        );
                    },
                );

                thin_divider(ui);

                if ui.available_width() >= 760.0 {
                    two_columns_with_divider(ui, 28.0, |idx, col| match idx {
                        0 => self.render_menubar_left_rows(col, &mut mb_changed),
                        _ => self.render_menubar_right_rows(col, &mut mb_changed),
                    });
                } else {
                    self.render_menubar_left_rows(ui, &mut mb_changed);
                    thin_divider(ui);
                    self.render_menubar_right_rows(ui, &mut mb_changed);
                }

                if self.input_cfg.menubar_display_mode == "custom" {
                    thin_divider(ui);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(t("settings.custom_metrics"))
                                .size(11.5)
                                .strong()
                                .color(p.accent_text),
                        );
                        if ui
                            .checkbox(
                                &mut self.input_cfg.menubar_show_temp,
                                t("settings.temp_c"),
                            )
                            .changed()
                        {
                            mb_changed = true;
                        }
                        if ui
                            .checkbox(&mut self.input_cfg.menubar_show_cpu, "⚡ % CPU")
                            .changed()
                        {
                            mb_changed = true;
                        }
                        if ui
                            .checkbox(&mut self.input_cfg.menubar_show_ram, "💾 % RAM")
                            .changed()
                        {
                            mb_changed = true;
                        }
                        if ui
                            .checkbox(
                                &mut self.input_cfg.menubar_show_net,
                                t("settings.net_speed"),
                            )
                            .changed()
                        {
                            mb_changed = true;
                        }
                    });
                }
            });

            if mb_changed {
                self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
                let _ = proxy.send_event(AppUserEvent::SyncMenuBarConfig);
            }

            ui.add_space(12.0);

            // Row 2: Responsive Equal-Height Layout for Features & Global Shortcuts | External Mouse, Scroll & F3
            // Uses 2 equal columns on wide windows (>= 940px available width) and stacks vertically on compact windows.
            let mut feat_changed = false;
            let mut jump_to_mouse = false;

            if ui.available_width() >= 940.0 {
                equal_card_columns(
                    ui,
                    "settings_shortcuts_mouse_row",
                    14.0,
                    2,
                    |idx, col_ui| match idx {
                        0 => self.render_settings_shortcuts_card_body(
                            col_ui,
                            proxy,
                            &mut feat_changed,
                        ),
                        _ => self.render_settings_mouse_card_body(
                            col_ui,
                            &mut feat_changed,
                            &mut jump_to_mouse,
                        ),
                    },
                );
            } else {
                card_frame().show(ui, |ui| {
                    self.render_settings_shortcuts_card_body(ui, proxy, &mut feat_changed);
                });
                ui.add_space(12.0);
                card_frame().show(ui, |ui| {
                    self.render_settings_mouse_card_body(ui, &mut feat_changed, &mut jump_to_mouse);
                });
            }

            if jump_to_mouse {
                self.switch_tab(DashboardTab::Mouse);
            }

            if feat_changed {
                self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
                let _ = proxy.send_event(AppUserEvent::SyncMenuBarConfig);
            }
        } else {
            // Sub-tab 2: System, Permissions & About (`SettingsSubTab::System`)
            if ui.available_width() >= 900.0 {
                equal_card_columns(ui, "settings_sys_perm_row", 14.0, 2, |idx, col_ui| match idx {
                    0 => self.render_settings_autostart_card_body(col_ui, proxy),
                    _ => self.render_settings_permissions_card_body(col_ui),
                });
            } else {
                card_frame().show(ui, |ui| {
                    self.render_settings_autostart_card_body(ui, proxy);
                });
                ui.add_space(12.0);
                card_frame().show(ui, |ui| {
                    self.render_settings_permissions_card_body(ui);
                });
            }

            ui.add_space(12.0);

            // Backup & Restore Configuration (.json) Card
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                setting_row_split(
                    ui,
                    |ui| {
                        let status_arc = self.config_io_status.clone();
                        let ctx_clone = ui.ctx().clone();
                        if secondary_button(ui, t("settings.import_config_json"))
                            .clicked()
                        {
                            let msg_ok_prefix = t("settings.imported_config");
                            std::thread::spawn(move || {
                                let res = match crate::config_io::import_config_with_dialog() {
                                    Ok(Some(path)) => Ok(format!("{}: {}", msg_ok_prefix, path)),
                                    Ok(None) => return,
                                    Err(e) => Err(e),
                                };
                                *status_arc.lock().unwrap() = Some(res);
                                ctx_clone.request_repaint();
                            });
                        }

                        let status_arc2 = self.config_io_status.clone();
                        let ctx_clone2 = ui.ctx().clone();
                        if primary_button(ui, t("settings.export_config_json"))
                            .clicked()
                        {
                            let msg_ok_prefix = t("settings.exported_config");
                            std::thread::spawn(move || {
                                let res = match crate::config_io::export_config_with_dialog() {
                                    Ok(Some(path)) => Ok(format!("{}: {}", msg_ok_prefix, path)),
                                    Ok(None) => return,
                                    Err(e) => Err(e),
                                };
                                *status_arc2.lock().unwrap() = Some(res);
                                ctx_clone2.request_repaint();
                            });
                        }
                    },
                    |ui| {
                        label_with_tip(
                            ui,
                            RichText::new(t("settings.backup_restore_configuration"))
                            .size(13.0)
                            .strong()
                            .color(p.text_primary),
                            t("settings.export_import_shortcuts_mouse_profiles"),
                        );
                    },
                );
            });

            ui.add_space(12.0);

            // Bottom Card: About Application, Author & Free Community Edition (Ko-fi)
            card_frame().show(ui, |ui| {
                if ui.available_width() >= 780.0 {
                    two_columns_with_divider(ui, 24.0, |idx, col| match idx {
                        0 => self.render_settings_about_left(col),
                        _ => self.render_settings_about_right(col),
                    });
                } else {
                    self.render_settings_about_left(ui);
                    ui.add_space(8.0);
                    self.render_settings_about_right(ui);
                }
            });
        }
    }

    fn render_menubar_left_rows(&mut self, ui: &mut egui::Ui, mb_changed: &mut bool) {
        // 1. Show on Menu Bar
        setting_row_split(
            ui,
            |ui| {
                if toggle_switch(ui, &mut self.input_cfg.menubar_enabled).changed() {
                    if self.input_cfg.menubar_enabled
                        && self.input_cfg.menubar_display_mode == "hidden"
                    {
                        self.input_cfg.menubar_display_mode = "temp_cpu".to_string();
                    } else if !self.input_cfg.menubar_enabled {
                        self.input_cfg.menubar_display_mode = "hidden".to_string();
                    }
                    *mb_changed = true;
                }
            },
            |ui| {
                label_with_tip(
                    ui,
                    RichText::new(t("settings.show_macos_menu_bar"))
                    .size(12.5)
                    .strong(),
                    t("settings.turn_off_hide_menu_bar"),
                );
            },
        );

        thin_divider(ui);

        // 2. Menu Bar Telemetry Mode
        let combo_w = (ui.available_width() * 0.42).clamp(130.0, 195.0);
        setting_row_split(
            ui,
            |ui| {
                ComboBox::from_id_salt("settings_mb_mode_combo")
                    .width(combo_w)
                    .truncate()
                    .selected_text(translate_menubar_mode(
                        &self.input_cfg.menubar_display_mode,
                    ))
                    .show_ui(ui, |ui| {
                        ui.set_min_width(250.0);
                        for &k in MENUBAR_MODE_OPTIONS {
                            if ui
                                .selectable_value(
                                    &mut self.input_cfg.menubar_display_mode,
                                    k.to_string(),
                                    translate_menubar_mode(k),
                                )
                                .changed()
                            {
                                self.input_cfg.menubar_enabled = k != "hidden";
                                *mb_changed = true;
                            }
                        }
                    });
            },
            |ui| {
                label_with_tip(
                    ui,
                    RichText::new(t("settings.menu_bar_telemetry_mode"))
                    .size(12.5)
                    .strong(),
                    t("settings.select_which_hardware_metrics_display"),
                );
            },
        );
    }

    fn render_menubar_right_rows(&mut self, ui: &mut egui::Ui, mb_changed: &mut bool) {
        // 1. Menu Bar Status Icon
        let combo_w = (ui.available_width() * 0.40).clamp(125.0, 175.0);
        setting_row_split(
            ui,
            |ui| {
                let icons = [
                    ("❖", t("settings.diamond_omni")),
                    ("⌘", "⌘ Command"),
                    ("⚡", t("settings.bolt")),
                    ("🖥", t("settings.display")),
                    ("🎛", t("settings.sliders")),
                    ("●", t("settings.dot")),
                    ("none", t("settings.no_icon_text_only")),
                ];
                ComboBox::from_id_salt("settings_mb_icon_combo")
                    .width(combo_w)
                    .truncate()
                    .selected_text(
                        icons
                            .iter()
                            .find(|(k, _)| {
                                sanitize_ui_text(k)
                                    == sanitize_ui_text(&self.input_cfg.menubar_icon)
                            })
                            .map(|(_, v)| *v)
                            .unwrap_or("❖ Diamond"),
                    )
                    .show_ui(ui, |ui| {
                        ui.set_min_width(200.0);
                        for (k, lbl) in icons {
                            if ui
                                .selectable_value(
                                    &mut self.input_cfg.menubar_icon,
                                    k.to_string(),
                                    lbl,
                                )
                                .changed()
                            {
                                *mb_changed = true;
                            }
                        }
                    });
            },
            |ui| {
                label_with_tip(
                    ui,
                    RichText::new(t("settings.menu_bar_status_icon"))
                        .size(12.5)
                        .strong(),
                    t("settings.prefix_symbol_displayed_before_telemetry"),
                );
            },
        );

        thin_divider(ui);

        // 2. Keep Running When Closing Window
        setting_row_split(
            ui,
            |ui| {
                if toggle_switch(ui, &mut self.input_cfg.keep_running_in_background).changed() {
                    *mb_changed = true;
                }
            },
            |ui| {
                label_with_tip(
                    ui,
                    RichText::new(t("settings.keep_running_when_closing_window"))
                    .size(12.5)
                    .strong(),
                    t("settings.closing_main_window_hides_app"),
                );
            },
        );
    }

    fn render_settings_shortcuts_card_body(
        &mut self,
        ui: &mut egui::Ui,
        proxy: &EventLoopProxy<AppUserEvent>,
        feat_changed: &mut bool,
    ) {
        setting_row_split(
            ui,
            |_ui| {},
            |ui| {
                label_with_tip(
                    ui,
                    RichText::new(t("settings.features_global_shortcuts"))
                    .size(14.0)
                    .strong(),
                    t("settings.click_any_shortcut_pill_press"),
                );
            },
        );
        thin_divider(ui);

            // 1. Toggle Main Dashboard
            setting_row_split(
                ui,
                |ui| {
                    let is_rec = matches!(
                        &self.recording_shortcut,
                        Some(ShortcutRecordTarget::ConfigField(f)) if f == "dashboard_shortcut"
                    );
                    if shortcut_recorder_button(ui, &self.input_cfg.dashboard_shortcut, is_rec)
                        .clicked()
                    {
                        self.recording_shortcut = Some(ShortcutRecordTarget::ConfigField(
                            "dashboard_shortcut".to_string(),
                        ));
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.toggle_main_window_dashboard"))
                        .size(12.5)
                        .strong(),
                        t("settings.global_shortcut_summon_hide_main"),
                    );
                },
            );
            thin_divider(ui);

            // 2. Screenshot Mode 1: Region Capture
            setting_row_split(
                ui,
                |ui| {
                    if toggle_switch(ui, &mut self.input_cfg.screenshot_enabled).changed() {
                        *feat_changed = true;
                    }
                    let is_rec = matches!(
                        &self.recording_shortcut,
                        Some(ShortcutRecordTarget::ConfigField(f)) if f == "screenshot_shortcut"
                    );
                    if shortcut_recorder_button(ui, &self.input_cfg.screenshot_shortcut, is_rec)
                        .clicked()
                    {
                        self.recording_shortcut = Some(ShortcutRecordTarget::ConfigField(
                            "screenshot_shortcut".to_string(),
                        ));
                    }
                    if secondary_button(ui, t("settings.test_2")).clicked() {
                        let _ = proxy.send_event(AppUserEvent::TriggerScreenshotOverlay);
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.region_screenshot_multi_monitor"))
                        .size(12.5)
                        .strong(),
                        t("settings.drag_custom_region_any_display"),
                    );
                },
            );
            thin_divider(ui);

            // 3. Screenshot Mode 2: Fullscreen + Edit
            setting_row_split(
                ui,
                |ui| {
                    let is_rec = matches!(
                        &self.recording_shortcut,
                        Some(ShortcutRecordTarget::ConfigField(f)) if f == "screenshot_fullscreen_edit_shortcut"
                    );
                    if shortcut_recorder_button(
                        ui,
                        &self.input_cfg.screenshot_fullscreen_edit_shortcut,
                        is_rec,
                    )
                    .clicked()
                    {
                        self.recording_shortcut = Some(ShortcutRecordTarget::ConfigField(
                            "screenshot_fullscreen_edit_shortcut".to_string(),
                        ));
                    }
                    if secondary_button(ui, t("settings.test_3")).clicked() {
                        let _ = proxy.send_event(AppUserEvent::TriggerFullscreenScreenshot {
                            display_id: 0,
                            instant_copy: false,
                        });
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.fullscreen_screenshot_plus_annotate"))
                        .size(12.5)
                        .strong(),
                        t("settings.captures_entire_active_display_opens"),
                    );
                },
            );
            thin_divider(ui);

            // 4. Screenshot Mode 3: Fullscreen + Instant Copy
            setting_row_split(
                ui,
                |ui| {
                    let is_rec = matches!(
                        &self.recording_shortcut,
                        Some(ShortcutRecordTarget::ConfigField(f)) if f == "screenshot_fullscreen_copy_shortcut"
                    );
                    if shortcut_recorder_button(
                        ui,
                        &self.input_cfg.screenshot_fullscreen_copy_shortcut,
                        is_rec,
                    )
                    .clicked()
                    {
                        self.recording_shortcut = Some(ShortcutRecordTarget::ConfigField(
                            "screenshot_fullscreen_copy_shortcut".to_string(),
                        ));
                    }
                    if secondary_button(ui, t("settings.test")).clicked() {
                        let _ = proxy.send_event(AppUserEvent::TriggerFullscreenScreenshot {
                            display_id: 0,
                            instant_copy: true,
                        });
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.fullscreen_screenshot_plus_instant_copy"))
                        .size(12.5)
                        .strong(),
                        t("settings.captures_active_display_copies_png"),
                    );
                },
            );
            thin_divider(ui);

            // Screenshot Save Folder Preset Row
            setting_row_split(
                ui,
                |ui| {
                    if secondary_button(ui, "Pictures").clicked() {
                        self.input_cfg.screenshot_save_directory =
                            "~/Pictures/Screenshots".to_string();
                        *feat_changed = true;
                    }
                    if secondary_button(ui, "Downloads").clicked() {
                        self.input_cfg.screenshot_save_directory = "~/Downloads".to_string();
                        *feat_changed = true;
                    }
                    if secondary_button(ui, "Desktop").clicked() {
                        self.input_cfg.screenshot_save_directory = "~/Desktop".to_string();
                        *feat_changed = true;
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.screenshot_save_folder"))
                        .size(12.5)
                        .strong(),
                        t("settings.directory_where_screenshot_png_files"),
                    );
                },
            );

            // Visible Path Bar displaying the current folder path (overflow-free via setting_row_split)
            ui.add_space(4.0);
            let p = palette();
            let mut browse_clicked = false;
            let mut open_clicked = false;
            let mut copy_clicked = false;
            setting_row_split(
                ui,
                |ui| {
                    if secondary_button(ui, "📋 Copy")
                        .on_hover_text(t("settings.copy_folder_path"))
                        .clicked()
                    {
                        copy_clicked = true;
                    }
                    if secondary_button(ui, t("settings.open"))
                        .on_hover_text(t("settings.open_folder_finder"))
                        .clicked()
                    {
                        open_clicked = true;
                    }
                    if secondary_button(ui, t("settings.browse")).clicked() {
                        browse_clicked = true;
                    }
                },
                |ui| {
                    ui.label(
                        RichText::new(t("settings.path"))
                            .size(11.5)
                            .color(p.text_secondary),
                    );
                    let text_w = ui.available_width().max(50.0);
                    let edit_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.input_cfg.screenshot_save_directory)
                            .desired_width(text_w)
                            .font(egui::TextStyle::Monospace),
                    );
                    if edit_resp.changed() {
                        *feat_changed = true;
                    }
                },
            );
            if browse_clicked {
                if let Some(folder) =
                    core_input::pick_folder_dialog(Some(&self.input_cfg.screenshot_save_directory))
                {
                    self.input_cfg.screenshot_save_directory = folder;
                    *feat_changed = true;
                }
            }
            if open_clicked || copy_clicked {
                let resolved = core_clipboard::resolve_save_dir(Some(
                    &self.input_cfg.screenshot_save_directory,
                ));
                if open_clicked {
                    let _ = std::process::Command::new("open").arg(&resolved).spawn();
                }
                if copy_clicked {
                    let _ = core_clipboard::copy_text_to_clipboard(&resolved.to_string_lossy());
                }
            }
            ui.add_space(2.0);
            thin_divider(ui);

            // Screenshot Ask Where To Save Setting Row
            setting_row_split(
                ui,
                |ui| {
                    if toggle_switch(ui, &mut self.input_cfg.screenshot_ask_where_to_save).changed()
                    {
                        *feat_changed = true;
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.ask_where_save_each_time"))
                        .size(12.5)
                        .strong(),
                        t("settings.when_enabled_native_save_dialog"),
                    );
                },
            );
            thin_divider(ui);

            // Live Region Translation Settings (Apple Translation.framework + older macOS fallback)
            let dl_prog = core_display::get_translation_addon_download_progress();
            let mut tr_target_changed = false;
            setting_row_split(
                ui,
                |ui| {
                    if toggle_switch(ui, &mut self.input_cfg.live_translate_enabled).changed() {
                        *feat_changed = true;
                    }
                    let cur_lbl = match self.input_cfg.live_translate_target_lang.as_str() {
                        "en" => "English (en)",
                        "ja" => "Tiếng Nhật (ja)",
                        "zh-Hans" => "Trung Giản thể (zh-Hans)",
                        "zh-Hant" => "Trung Phồn thể (zh-Hant)",
                        _ => "Tiếng Việt (vi)",
                    };
                    egui::ComboBox::from_id_salt("live_translate_target_combo")
                        .width(176.0)
                        .selected_text(cur_lbl)
                        .show_ui(ui, |ui| {
                            for (code, label) in [
                                ("vi", "Tiếng Việt (vi)"),
                                ("en", "English (en)"),
                                ("ja", "Tiếng Nhật (ja)"),
                                ("zh-Hans", "Trung Giản thể (zh-Hans)"),
                                ("zh-Hant", "Trung Phồn thể (zh-Hant)"),
                            ] {
                                if ui
                                    .selectable_value(
                                        &mut self.input_cfg.live_translate_target_lang,
                                        code.to_string(),
                                        label,
                                    )
                                    .changed()
                                {
                                    tr_target_changed = true;
                                }
                            }
                        });
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.live_region_translate_ocr_plus"))
                        .size(12.5)
                        .strong(),
                        t("settings.detects_en_ja_zh_ko"),
                    );
                },
            );
            if tr_target_changed {
                self.invalidate_translation_capability_cache();
                *feat_changed = true;
            }
            if self.input_cfg.live_translate_enabled {
                let tr_cap_opt = self.get_or_refresh_translation_capability(ui.ctx());
                ui.add_space(4.0);
                setting_row_split(
                    ui,
                    |ui| {
                        if toggle_switch(ui, &mut self.input_cfg.live_translate_auto_on_capture)
                            .changed()
                        {
                            *feat_changed = true;
                        }
                    },
                    |ui| {
                        ui.label(
                            RichText::new(t("settings.auto_translate_immediately_after_dragging"))
                            .size(12.0)
                            .color(p.text_secondary),
                        );
                    },
                );
                ui.add_space(4.0);
                sub_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        if let Some(tr_cap) = tr_cap_opt {
                            match tr_cap.kind {
                                core_display::TranslationCapabilityKind::ReadyOffline => {
                                    badge_pill(
                                        ui,
                                        t("settings.apple_translation_ready"),
                                        p.success,
                                        p.success_soft,
                                    );
                                    let compact_tag = |code: &str| -> &'static str {
                                        match code {
                                            "en" => "EN",
                                            "ja" => "JA",
                                            "zh-Hans" => "ZH-S",
                                            "zh-Hant" => "ZH-T",
                                            "ko" => "KO",
                                            "vi" => "VI",
                                            _ => "AUTO",
                                        }
                                    };
                                    let detail = if tr_cap.installed_sources.is_empty() {
                                        format!("macOS {} • Offline (0 MB RAM)", tr_cap.macos_major)
                                    } else {
                                        let tags = tr_cap
                                            .installed_sources
                                            .iter()
                                            .map(|s| compact_tag(s.as_str()))
                                            .collect::<Vec<_>>()
                                            .join(", ");
                                        format!(
                                            "macOS {} • Offline ({} → {})",
                                            tr_cap.macos_major,
                                            tags,
                                            compact_tag(tr_cap.target_lang.as_str())
                                        )
                                    };
                                    ui.label(
                                        RichText::new(detail)
                                            .size(11.5)
                                            .color(p.text_secondary),
                                    );
                                    let primary_src = if tr_cap.target_lang == "en" {
                                        "vi"
                                    } else {
                                        "en"
                                    };
                                    let has_primary = tr_cap
                                        .installed_sources
                                        .iter()
                                        .any(|s| s == primary_src);
                                    if !has_primary
                                        && secondary_button(
                                            ui,
                                            t("settings.open_language_settings"),
                                        )
                                        .clicked()
                                    {
                                        core_display::open_macos_translation_language_settings();
                                    }
                                }
                                core_display::TranslationCapabilityKind::NeedsAppleLanguagePack => {
                                    badge_pill(
                                        ui,
                                        t("settings.language_pack_not_downloaded"),
                                        p.warning,
                                        p.warning_soft,
                                    );
                                    if secondary_button(
                                        ui,
                                        t("settings.open_language_settings"),
                                    )
                                    .clicked()
                                    {
                                        core_display::open_macos_translation_language_settings();
                                    }
                                    if secondary_button(ui, t("settings.disable_feature"))
                                        .clicked()
                                    {
                                        self.input_cfg.live_translate_enabled = false;
                                        *feat_changed = true;
                                    }
                                }
                                core_display::TranslationCapabilityKind::UnsupportedOsAddonReady => {
                                    badge_pill(
                                        ui,
                                        t("settings.offline_add_ready"),
                                        p.success,
                                        p.success_soft,
                                    );
                                    if secondary_button(ui, t("settings.remove_add"))
                                        .clicked()
                                    {
                                        let _ = core_display::remove_translation_addon();
                                        self.invalidate_translation_capability_cache();
                                    }
                                }
                                core_display::TranslationCapabilityKind::UnsupportedOsNeedsAddon => {
                                    let mac_badge = format!("macOS {} < 26", tr_cap.macos_major);
                                    badge_pill(
                                        ui,
                                        &mac_badge,
                                        p.warning,
                                        p.warning_soft,
                                    );
                                    ui.label(
                                        RichText::new(t("settings.built_apple_translation_needs_macos"))
                                        .size(11.5)
                                        .color(p.text_secondary),
                                    );
                                    if dl_prog.downloading {
                                        ui.label(
                                            RichText::new(&dl_prog.status_message)
                                                .size(11.5)
                                                .color(p.accent),
                                        );
                                        if secondary_button(ui, t("settings.cancel")).clicked() {
                                            core_display::cancel_translation_addon_download();
                                        }
                                        ui.ctx()
                                            .request_repaint_after(std::time::Duration::from_millis(250));
                                    } else {
                                        if !tr_cap.addon_model_installed {
                                            if primary_button(
                                                ui,
                                                t("settings.download_add_1_1_gb"),
                                            )
                                            .clicked()
                                            {
                                                core_display::start_translation_addon_download();
                                                ui.ctx().request_repaint();
                                            }
                                        } else if !tr_cap.addon_cli_available {
                                            ui.label(
                                                RichText::new(t("settings.model_downloaded_install_runtime_via"))
                                                .size(11.5)
                                                .color(p.warning),
                                            );
                                        }
                                        if secondary_button(ui, t("common.skip_feature"))
                                            .clicked()
                                        {
                                            self.input_cfg.live_translate_enabled = false;
                                            *feat_changed = true;
                                        }
                                    }
                                }
                            }
                            if secondary_button(ui, "🔄").clicked() {
                                self.invalidate_translation_capability_cache();
                            }
                        } else {
                            ui.label(
                                RichText::new(t("settings.checking_apple_translation_status"))
                                .size(11.5)
                                .color(p.text_secondary),
                            );
                        }
                    });
                });
            }
            thin_divider(ui);

            // 5. Quick Selection Action Bar
            setting_row_split(
                ui,
                |ui| {
                    if toggle_switch(ui, &mut self.input_cfg.selection_popup_enabled).changed() {
                        *feat_changed = true;
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.quick_selection_action_bar"))
                        .size(12.5)
                        .strong(),
                        t("settings.shows_compact_non_activating_toolbar"),
                    );
                },
            );
            if self.input_cfg.selection_popup_enabled {
                ui.add_space(4.0);
                sub_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    setting_row_split(
                        ui,
                        |ui| {
                            if toggle_switch(ui, &mut self.input_cfg.selection_popup_prefer_chrome)
                                .changed()
                            {
                                *feat_changed = true;
                            }
                        },
                        |ui| {
                            ui.label(
                                RichText::new(t("settings.prefer_google_chrome_search_maps"))
                                .size(12.0)
                                .color(p.text_secondary),
                            );
                        },
                    );

                    thin_divider(ui);

                    ui.label(
                        RichText::new(t("settings.excluded_apps_do_not_show"))
                        .size(11.5)
                        .strong()
                        .color(p.text_secondary),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        let mut remove_idx: Option<usize> = None;
                        for (idx, b) in self.input_cfg.selection_popup_excluded_apps.iter().enumerate() {
                            if secondary_button(ui, &format!("{}  ×", b))
                                .on_hover_text(t("common.click_remove"))
                                .clicked()
                            {
                                remove_idx = Some(idx);
                            }
                        }
                        if let Some(i) = remove_idx {
                            self.input_cfg.selection_popup_excluded_apps.remove(i);
                            *feat_changed = true;
                        }
                    });
                    ui.add_space(4.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 28.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let resp = ui.add_sized(
                                [220.0, 27.0],
                                egui::TextEdit::singleline(&mut self.selection_exclude_input)
                                    .vertical_align(egui::Align::Center)
                                    .hint_text("com.example.App"),
                            );
                            let enter_add = resp.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                && !self.selection_exclude_input.trim().is_empty();
                            if (secondary_button(ui, t("common.plus_add_bundle_id"))
                                .clicked()
                                || enter_add)
                                && !self.selection_exclude_input.trim().is_empty()
                            {
                                let new_b = self.selection_exclude_input.trim().to_string();
                                if !self
                                    .input_cfg
                                    .selection_popup_excluded_apps
                                    .iter()
                                    .any(|x| x.eq_ignore_ascii_case(&new_b))
                                {
                                    self.input_cfg.selection_popup_excluded_apps.push(new_b);
                                    *feat_changed = true;
                                }
                                self.selection_exclude_input.clear();
                            }
                            let mut add_running: Option<String> = None;
                            egui::ComboBox::from_id_salt("sel_popup_add_running_combo")
                                .width(200.0)
                                .selected_text(t("common.plus_add_running_app"))
                                .show_ui(ui, |ui| {
                                    if self.running_apps.is_empty() {
                                        self.running_apps = core_input::list_running_gui_apps();
                                    }
                                    for app in &self.running_apps {
                                        let lbl = format!("{} ({})", app.app_name, app.bundle_id);
                                        if ui.selectable_label(false, lbl).clicked() {
                                            add_running = Some(app.bundle_id.clone());
                                        }
                                    }
                                });
                            if let Some(b) = add_running {
                                if !self
                                    .input_cfg
                                    .selection_popup_excluded_apps
                                    .iter()
                                    .any(|x| x.eq_ignore_ascii_case(&b))
                                {
                                    self.input_cfg.selection_popup_excluded_apps.push(b);
                                    *feat_changed = true;
                                }
                            }
                        },
                    );
                });
            }
            thin_divider(ui);

            // 5b. Paste as Plain Text (strip formatting)
            setting_row_split(
                ui,
                |ui| {
                    if toggle_switch(ui, &mut self.input_cfg.paste_plain_text_enabled).changed() {
                        *feat_changed = true;
                    }
                    let is_rec = matches!(
                        &self.recording_shortcut,
                        Some(ShortcutRecordTarget::ConfigField(f)) if f == "paste_plain_text_shortcut"
                    );
                    if shortcut_recorder_button(
                        ui,
                        &self.input_cfg.paste_plain_text_shortcut,
                        is_rec,
                    )
                    .clicked()
                    {
                        self.recording_shortcut = Some(ShortcutRecordTarget::ConfigField(
                            "paste_plain_text_shortcut".to_string(),
                        ));
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.paste_as_plain_text_strip"))
                        .size(12.5)
                        .strong(),
                        t("settings.strips_fonts_colors_background_highlights"),
                    );
                },
            );
            thin_divider(ui);

            // 6. Clipboard Drawer
            setting_row_split(
                ui,
                |ui| {
                    if toggle_switch(ui, &mut self.input_cfg.clipboard_enabled).changed() {
                        core_clipboard::set_clipboard_enabled(self.input_cfg.clipboard_enabled);
                        *feat_changed = true;
                    }
                    let is_rec = matches!(
                        &self.recording_shortcut,
                        Some(ShortcutRecordTarget::ConfigField(f)) if f == "clipboard_popup_shortcut"
                    );
                    if shortcut_recorder_button(
                        ui,
                        &self.input_cfg.clipboard_popup_shortcut,
                        is_rec,
                    )
                    .clicked()
                    {
                        self.recording_shortcut = Some(ShortcutRecordTarget::ConfigField(
                            "clipboard_popup_shortcut".to_string(),
                        ));
                    }
                    if secondary_button(ui, t("settings.open_2")).clicked() {
                        let _ = proxy.send_event(AppUserEvent::ToggleClipboardDrawer);
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.clipboard_history_drawer_1_000"))
                        .size(12.5)
                        .strong(),
                        t("settings.slide_out_left_drawer_instant"),
                    );
                },
            );
    }

    fn render_settings_mouse_card_body(
        &mut self,
        ui: &mut egui::Ui,
        feat_changed: &mut bool,
        jump_to_mouse: &mut bool,
    ) {
        setting_row_split(
            ui,
            |ui| {
                if secondary_button(
                    ui,
                    t("settings.detailed_mouse_settings"),
                )
                .clicked()
                {
                    *jump_to_mouse = true;
                }
            },
            |ui| {
                label_with_tip(
                    ui,
                    RichText::new(t("settings.external_mouse_scroll_f3_key"))
                    .size(14.0)
                    .strong(),
                    "",
                );
            },
        );
        thin_divider(ui);

        let row_w = ui.available_width();
        let combo_w = (row_w * 0.40).clamp(135.0, 205.0);
        let chord_combo_w = (row_w * 0.34).clamp(120.0, 180.0);

            // 1. External Mouse Master
            setting_row_split(
                ui,
                |ui| {
                    if toggle_switch(ui, &mut self.input_cfg.external_mouse_enabled).changed() {
                        *feat_changed = true;
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.external_mouse_optimization_master"))
                        .size(12.5)
                        .strong(),
                        t("settings.master_toggle_all_external_mouse"),
                    );
                },
            );
            thin_divider(ui);

            // 2. Independent Reverse Scroll
            setting_row_split(
                ui,
                |ui| {
                    if toggle_switch(ui, &mut self.input_cfg.invert_external_mouse_scroll).changed()
                    {
                        *feat_changed = true;
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.reverse_scroll_external_mouse_only"))
                        .size(12.5)
                        .strong(),
                        t("settings.inverts_wheel_scroll_direction_external"),
                    );
                },
            );
            thin_divider(ui);

            // 3. 120Hz Smooth Scroll
            setting_row_split(
                ui,
                |ui| {
                    if toggle_switch(ui, &mut self.input_cfg.smooth_scroll_enabled).changed() {
                        *feat_changed = true;
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.k_120hz_smooth_scrolling_mouse_wheel"))
                        .size(12.5)
                        .strong(),
                        t("settings.eliminates_notched_wheel_stutter_macos"),
                    );
                },
            );
            thin_divider(ui);

            // 4. L+R Chord Click
            setting_row_split(
                ui,
                |ui| {
                    if toggle_switch(ui, &mut self.input_cfg.mouse_chord_enabled).changed() {
                        *feat_changed = true;
                    }
                    ComboBox::from_id_salt("settings_mouse_chord_act")
                        .width(chord_combo_w)
                        .truncate()
                        .selected_text(translate_chord_action(&self.input_cfg.mouse_chord_action))
                        .show_ui(ui, |ui| {
                            ui.set_min_width(240.0);
                            for &opt in CHORD_ACTION_OPTIONS {
                                if ui
                                    .selectable_value(
                                        &mut self.input_cfg.mouse_chord_action,
                                        opt.to_string(),
                                        translate_chord_action(opt),
                                    )
                                    .changed()
                                {
                                    *feat_changed = true;
                                }
                            }
                        });
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.left_plus_right_chord_click"))
                        .size(12.5)
                        .strong(),
                        t("settings.trigger_mission_control_another_action"),
                    );
                },
            );
            thin_divider(ui);

            // 5. Default Forward Button
            setting_row_split(
                ui,
                |ui| {
                    ComboBox::from_id_salt("settings_mouse_fwd")
                        .width(combo_w)
                        .truncate()
                        .selected_text(translate_mouse_action(
                            &self.input_cfg.mouse_forward_action,
                        ))
                        .show_ui(ui, |ui| {
                            ui.set_min_width(265.0);
                            for &opt in MOUSE_ACTION_OPTIONS {
                                if ui
                                    .selectable_value(
                                        &mut self.input_cfg.mouse_forward_action,
                                        opt.to_string(),
                                        translate_mouse_action(opt),
                                    )
                                    .changed()
                                {
                                    *feat_changed = true;
                                }
                            }
                        });
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.default_forward_button_mouse_5"))
                        .size(12.5)
                        .strong(),
                        "",
                    );
                },
            );
            thin_divider(ui);

            // 6. Default Back Button
            setting_row_split(
                ui,
                |ui| {
                    ComboBox::from_id_salt("settings_mouse_back")
                        .width(combo_w)
                        .truncate()
                        .selected_text(translate_mouse_action(&self.input_cfg.mouse_back_action))
                        .show_ui(ui, |ui| {
                            ui.set_min_width(265.0);
                            for &opt in MOUSE_ACTION_OPTIONS {
                                if ui
                                    .selectable_value(
                                        &mut self.input_cfg.mouse_back_action,
                                        opt.to_string(),
                                        translate_mouse_action(opt),
                                    )
                                    .changed()
                                {
                                    *feat_changed = true;
                                }
                            }
                        });
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.default_back_button_mouse_4"))
                        .size(12.5)
                        .strong(),
                        "",
                    );
                },
            );
            thin_divider(ui);

            // 7. Single Space Fallback
            setting_row_split(
                ui,
                |ui| {
                    ComboBox::from_id_salt("settings_single_space_fb")
                        .width(combo_w)
                        .truncate()
                        .selected_text(translate_single_space_fallback(
                            &self.input_cfg.single_space_fallback,
                        ))
                        .show_ui(ui, |ui| {
                            ui.set_min_width(265.0);
                            for &opt in SINGLE_SPACE_FALLBACK_OPTIONS {
                                if ui
                                    .selectable_value(
                                        &mut self.input_cfg.single_space_fallback,
                                        opt.to_string(),
                                        translate_single_space_fallback(opt),
                                    )
                                    .changed()
                                {
                                    *feat_changed = true;
                                }
                            }
                        });
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.when_only_1_desktop_space"))
                        .size(12.5)
                        .strong(),
                        t("settings.fallback_behavior_when_pressing_switch"),
                    );
                },
            );
            thin_divider(ui);

            // 8. F3 Key -> Mission Control
            setting_row_split(
                ui,
                |ui| {
                    let mut f3_on = !self.input_cfg.mission_control_shortcut.trim().is_empty();
                    if toggle_switch(ui, &mut f3_on).changed() {
                        self.input_cfg.mission_control_shortcut = if f3_on {
                            "F3".to_string()
                        } else {
                            String::new()
                        };
                        *feat_changed = true;
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.f3_key_opens_mission_control"))
                        .size(12.5)
                        .strong(),
                        t("settings.ideal_windows_pc_mechanical_keyboards"),
                    );
                },
            );
    }

    fn render_settings_autostart_card_body(
        &mut self,
        ui: &mut egui::Ui,
        proxy: &EventLoopProxy<AppUserEvent>,
    ) {
        setting_row_split(
            ui,
            |_ui| {},
            |ui| {
                label_with_tip(
                    ui,
                    RichText::new(t("settings.launch_login_appearance"))
                    .size(14.0)
                    .strong(),
                    t("settings.uses_standard_macos_launchagent_plist"),
                );
            },
        );
        thin_divider(ui);

            let mut auto_en = self.autostart.enabled;
            let mut auto_min = self.autostart.start_minimized;
            let mut auto_changed = false;

            // 1. Launch at Login
            setting_row_split(
                ui,
                |ui| {
                    if toggle_switch(ui, &mut auto_en).changed() {
                        auto_changed = true;
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.start_automatically_macos_login"))
                        .size(12.5)
                        .strong(),
                        "~/Library/LaunchAgents/com.macomnitool.app.plist",
                    );
                },
            );
            thin_divider(ui);

            // 2. Start Minimized
            setting_row_split(
                ui,
                |ui| {
                    if toggle_switch(ui, &mut auto_min).changed() {
                        auto_changed = true;
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.start_hidden_background_minimized"))
                        .size(12.5)
                        .strong(),
                        t("settings.only_shows_menu_bar_without"),
                    );
                },
            );
            if auto_changed {
                if let Ok(st) = core_cleaner::set_autostart_config(auto_en, auto_min) {
                    self.autostart = st;
                }
            }
            thin_divider(ui);

            let combo_w = (ui.available_width() * 0.38).clamp(130.0, 175.0);

            // 3. Language
            setting_row_split(
                ui,
                |ui| {
                    let cur_meta = current_locale_meta();
                    ComboBox::from_id_salt("settings_lang_combo")
                        .width(combo_w)
                        .truncate()
                        .selected_text(format!("🌐 {}", cur_meta.name))
                        .show_ui(ui, |ui| {
                            ui.set_min_width(175.0);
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
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.display_language"))
                            .size(12.5)
                            .strong(),
                        t("settings.instant_bilingual_switch_across_dashboard"),
                    );
                },
            );
            thin_divider(ui);

            // 4. App Theme
            setting_row_split(
                ui,
                |ui| {
                    ComboBox::from_id_salt("settings_theme_combo")
                        .width(combo_w)
                        .truncate()
                        .selected_text(if is_light_theme() {
                            t("settings.light_theme")
                        } else {
                            t("settings.dark_theme")
                        })
                        .show_ui(ui, |ui| {
                            ui.set_min_width(185.0);
                            if ui
                                .selectable_label(
                                    !is_light_theme(),
                                    t("settings.dark_theme"),
                                )
                                .clicked()
                                && is_light_theme()
                            {
                                set_theme("dark");
                                let _ = proxy.send_event(AppUserEvent::SetAppTheme(
                                    "dark".to_string(),
                                ));
                            }
                            if ui
                                .selectable_label(
                                    is_light_theme(),
                                    t("settings.light_theme"),
                                )
                                .clicked()
                                && !is_light_theme()
                            {
                                set_theme("light");
                                let _ = proxy.send_event(AppUserEvent::SetAppTheme(
                                    "light".to_string(),
                                ));
                            }
                        });
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.application_theme"))
                            .size(12.5)
                            .strong(),
                        t("settings.switch_between_high_contrast_dark"),
                    );
                },
            );
            thin_divider(ui);

            // 5. Notify when a new version is available (never auto-updates)
            let mut check_now_clicked = false;
            let mut auto_upd_toggled: Option<bool> = None;
            setting_row_split(
                ui,
                |ui| {
                    if secondary_button(ui, t("settings.check_now")).clicked() {
                        check_now_clicked = true;
                    }
                    let mut auto_chk = self.input_cfg.auto_check_updates;
                    if toggle_switch(ui, &mut auto_chk).changed() {
                        auto_upd_toggled = Some(auto_chk);
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.notify_when_new_version_available"))
                        .size(12.5)
                        .strong(),
                        t("settings.only_checks_notifies_you_when"),
                    );
                },
            );
            if check_now_clicked {
                self.trigger_update_check_async(true);
                self.show_about_modal = true;
            }
            if let Some(enabled) = auto_upd_toggled {
                self.input_cfg.auto_check_updates = enabled;
                if enabled {
                    self.input_cfg.skipped_update_version.clear();
                    self.dismissed_update_banner = false;
                    self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
                    self.trigger_update_check_async(true);
                } else {
                    self.dismissed_update_banner = true;
                    *self.update_result.lock().unwrap() = None;
                    self.input_cfg = core_input::update_input_config(self.input_cfg.clone());
                }
            }
    }

    fn render_settings_permissions_card_body(&mut self, ui: &mut egui::Ui) {
        let p = palette();
        setting_row_split(
                ui,
                |ui| {
                    if secondary_button(ui, t("common.reset_tcc"))
                        .on_hover_text(t("settings.reset_stale_macos_tcc_entries"))
                        .clicked()
                    {
                        self.trigger_reset_permissions_async(ui.ctx());
                    }
                    if secondary_button(ui, t("settings.re_check")).clicked() {
                        core_input::notify_permissions_changed();
                        self.permissions = core_window::get_permissions_status();
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.macos_system_permissions"))
                        .size(14.0)
                        .strong(),
                        "",
                    );
                },
            );
            thin_divider(ui);

            // 1. Accessibility
            setting_row_split(
                ui,
                |ui| {
                    if !self.permissions.accessibility_granted
                        && primary_button(ui, t("settings.grant")).clicked()
                    {
                        core_window::request_or_open_permission("accessibility");
                    }
                    badge_pill(
                        ui,
                        if self.permissions.accessibility_granted {
                            t("settings.granted")
                        } else {
                            t("settings.not_granted")
                        },
                        if self.permissions.accessibility_granted {
                            p.success
                        } else {
                            p.warning
                        },
                        if self.permissions.accessibility_granted {
                            p.success_soft
                        } else {
                            p.warning_soft
                        },
                    );
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.accessibility"))
                            .size(12.5)
                            .strong(),
                        t("settings.required_window_tiling_alt_tab"),
                    );
                },
            );
            thin_divider(ui);

            // 2. Screen Recording
            setting_row_split(
                ui,
                |ui| {
                    if !self.permissions.screen_recording_granted
                        && primary_button(ui, t("settings.grant")).clicked()
                    {
                        core_window::request_or_open_permission("screen_recording");
                    }
                    badge_pill(
                        ui,
                        if self.permissions.screen_recording_granted {
                            t("settings.granted")
                        } else {
                            t("settings.not_granted")
                        },
                        if self.permissions.screen_recording_granted {
                            p.success
                        } else {
                            p.warning
                        },
                        if self.permissions.screen_recording_granted {
                            p.success_soft
                        } else {
                            p.warning_soft
                        },
                    );
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.screen_recording"))
                            .size(12.5)
                            .strong(),
                        t("settings.required_multi_monitor_screenshots_alt"),
                    );
                },
            );
            thin_divider(ui);

            // 3. Full Disk Access (Optional)
            setting_row_split(
                ui,
                |ui| {
                    if secondary_button(ui, t("settings.open_settings")).clicked() {
                        core_window::request_or_open_permission("full_disk");
                    }
                    if self.permissions.full_disk_access_granted {
                        badge_pill(
                            ui,
                            t("settings.granted"),
                            p.success,
                            p.success_soft,
                        );
                    }
                },
                |ui| {
                    label_with_tip(
                        ui,
                        RichText::new(t("settings.full_disk_access_optional"))
                        .size(12.5)
                        .strong(),
                        t("settings.optional_enables_deep_system_cache"),
                    );
                },
            );

            ui.add_space(6.0);
            sub_card_frame().show(ui, |ui| {
                ui.label(
                    RichText::new(t("settings.tip_if_permissions_stop_working"))
                    .size(11.0)
                    .color(p.text_secondary),
                );
            });
    }

    fn render_settings_about_left(&self, ui: &mut egui::Ui) {
        let p = palette();
        ui.horizontal(|ui| {
            if let Some(tex) = &self.app_icon_tex {
                ui.add(
                    egui::Image::new((tex.id(), egui::vec2(42.0, 42.0)))
                        .rounding(Rounding::same(10.0)),
                );
            }
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Mac Omni Tool")
                            .size(15.5)
                            .strong()
                            .color(p.text_primary),
                    );
                    badge_pill(
                        ui,
                        &format!("v{}", CURRENT_VERSION),
                        p.accent_text,
                        p.accent_soft,
                    );
                    badge_pill(
                        ui,
                        t("settings.mit_license_100_pct_free"),
                        p.success,
                        p.success_soft,
                    );
                    if !self.input_cfg.auto_check_updates {
                        badge_pill(
                            ui,
                            t("settings.update_checks_off"),
                            p.text_secondary,
                            p.bg_input,
                        );
                    } else if !self.input_cfg.skipped_update_version.is_empty() {
                        badge_pill(
                            ui,
                            &format!(
                                "📌 {} v{}",
                                t("settings.skipped"),
                                self.input_cfg.skipped_update_version
                            ),
                            p.text_secondary,
                            p.bg_input,
                        );
                    }
                });
                ui.label(
                    RichText::new(t("settings.k_7_1_native_rust_plus"))
                    .size(11.5)
                    .color(p.text_secondary),
                );
            });
        });

        ui.add_space(6.0);
        equal_sub_card_columns(ui, "about_meta_subcards", 10.0, 2, |idx, ui| match idx {
            0 => {
                ui.label(
                    RichText::new(t("settings.author_developer"))
                        .size(10.5)
                        .color(p.text_muted),
                );
                ui.label(
                    RichText::new("Khắc Thắng (@boykhacthang)")
                        .size(12.0)
                        .strong(),
                );
            }
            _ => {
                ui.label(
                    RichText::new(t("settings.architecture"))
                        .size(10.5)
                        .color(p.text_muted),
                );
                ui.label(
                    RichText::new("Pure Rust + Metal GPU (egui)")
                        .size(12.0)
                        .strong()
                        .color(p.accent_text),
                );
            }
        });
    }

    fn render_settings_about_right(&mut self, ui: &mut egui::Ui) {
        let p = palette();
        egui::Frame::none()
            .fill(p.accent_soft)
            .stroke(Stroke::new(1.0_f32, p.accent_border))
            .rounding(Rounding::same(9.0))
            .inner_margin(Margin::same(12.0))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(t("settings.free_community_edition"))
                    .size(13.0)
                    .strong()
                    .color(p.text_primary),
                );
                ui.label(
                    RichText::new(t("settings.every_feature_100_pct_unlocked"))
                    .size(11.5)
                    .color(p.text_secondary),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(
                        ui,
                        t("settings.support_ko_fi"),
                    )
                    .clicked()
                    {
                        let _ = std::process::Command::new("open")
                            .arg("https://ko-fi.com/I1R72A1475")
                            .spawn();
                    }
                    if secondary_button(ui, t("settings.star_github"))
                        .clicked()
                    {
                        let _ = std::process::Command::new("open")
                            .arg("https://github.com/boykhacthang/mac-omni-tool")
                            .spawn();
                    }
                    if secondary_button(
                        ui,
                        t("settings.about_updates"),
                    )
                    .clicked()
                    {
                        self.show_about_modal = true;
                    }
                });
            });
    }
}
