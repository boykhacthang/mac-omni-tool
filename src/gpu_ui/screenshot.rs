use crate::events::{AppUserEvent, MAX_SCREENSHOT_SLOTS};
use crate::gpu_ui::{danger_button, palette, primary_button, secondary_button};
use crate::i18n::t;
use crate::macos_window::{draw_text_rgba8, encode_rgba8_to_png};
use egui::{
    Color32, ColorImage, CursorIcon, FontId, Key, Margin, Pos2, Rect, Rounding, Sense, Stroke,
    TextureHandle, TextureOptions, Vec2,
};
use egui_winit::winit::event_loop::EventLoopProxy;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
struct RenderedTranslateOverlay {
    orig_idx: usize,
    rect: Rect,
    font_sz: f32,
    lines: Vec<String>,
}

#[derive(Clone)]
enum TranslateJobState {
    Loading {
        done: usize,
        total: usize,
        partial: Option<core_display::LiveTranslationResult>,
    },
    Ready(core_display::LiveTranslationResult),
    Failed(core_display::TranslationFailure),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AnnotationTool {
    Select,
    Rect,
    Arrow,
    Line,
    Pen,
    Text,
    Mosaic,
    Eyedropper,
}

#[derive(Clone)]
pub enum AnnotationItem {
    Rect {
        rect: Rect,
        color: Color32,
        width: f32,
    },
    Line {
        start: Pos2,
        end: Pos2,
        color: Color32,
        width: f32,
    },
    Arrow {
        start: Pos2,
        end: Pos2,
        color: Color32,
        width: f32,
    },
    Pen {
        points: Vec<Pos2>,
        color: Color32,
        width: f32,
    },
    Mosaic {
        rect: Rect,
    },
    Text {
        pos: Pos2,
        text: String,
        color: Color32,
        size: f32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResizeHandle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

#[derive(Clone, Copy)]
enum DragAction {
    CreateNew {
        anchor: Pos2,
        previous: Option<Rect>,
    },
    MoveSelection(Vec2),
    Resize { handle: ResizeHandle, initial: Rect },
    MoveText {
        idx: usize,
        offset: Vec2,
        start_pos: Pos2,
        moved: bool,
    },
}

pub struct ScreenshotSlotUi {
    pub slot_idx: usize,
    pub display_name: String,
    pub logical_w: f32,
    pub logical_h: f32,
    pub pixel_w: usize,
    pub pixel_h: usize,
    pub raw_rgba: Vec<u8>,
    pub raw_png_bytes: Vec<u8>,
    pub bg_texture: Option<TextureHandle>,
    pub selection: Option<Rect>,
    pub fullscreen_picker_mode: bool,
    pub eyedropper_only_mode: bool,
    pub tool: AnnotationTool,
    pub stroke_color: Color32,
    pub stroke_width: f32,
    pub annotations: Vec<AnnotationItem>,
    pub active_annotation: Option<AnnotationItem>,
    active_annotation_anchor: Option<Pos2>,
    drag_action: Option<DragAction>,
    pub text_input_pos: Option<Pos2>,
    pub text_input_buf: String,
    pub text_input_just_opened: bool,
    pub editing_text_idx: Option<usize>,
    pub selected_text_idx: Option<usize>,
    pub toolbar_size: Vec2,
    pub last_toolbar_rect: Option<Rect>,
    translate_job: Arc<Mutex<Option<TranslateJobState>>>,
    translate_active: bool,
    translate_overlay_mode: bool,
    translate_font_scale: f32,
    translate_merge_sentences: bool,
    translate_target_lang: String,
    translate_seq: Arc<AtomicU64>,
    translate_auto_reveal_seq: Arc<AtomicU64>,
    cached_ocr_blocks: Arc<Mutex<Option<Vec<core_display::OcrTextBlock>>>>,
    translate_result_cache: Arc<
        Mutex<std::collections::HashMap<(String, bool), core_display::LiveTranslationResult>>,
    >,
    translate_hidden_blocks: std::collections::HashSet<usize>,
    last_translate_block_rects: Vec<(usize, Rect)>,
    last_translate_area_rect: Option<Rect>,
    repaint_proxy: Option<EventLoopProxy<AppUserEvent>>,
}

impl ScreenshotSlotUi {
    pub fn new(slot_idx: usize) -> Self {
        Self {
            slot_idx,
            display_name: format!("Display #{}", slot_idx + 1),
            logical_w: 1440.0,
            logical_h: 900.0,
            pixel_w: 0,
            pixel_h: 0,
            raw_rgba: Vec::new(),
            raw_png_bytes: Vec::new(),
            bg_texture: None,
            selection: None,
            fullscreen_picker_mode: false,
            eyedropper_only_mode: false,
            tool: AnnotationTool::Rect,
            stroke_color: Color32::from_rgb(239, 68, 68),
            stroke_width: 4.0,
            annotations: Vec::new(),
            active_annotation: None,
            active_annotation_anchor: None,
            drag_action: None,
            text_input_pos: None,
            text_input_buf: String::new(),
            text_input_just_opened: false,
            editing_text_idx: None,
            selected_text_idx: None,
            toolbar_size: egui::vec2(820.0, 42.0),
            last_toolbar_rect: None,
            translate_job: Arc::new(Mutex::new(None)),
            translate_active: false,
            translate_overlay_mode: true,
            translate_font_scale: 1.0_f32,
            translate_merge_sentences: false,
            translate_target_lang: "vi".to_string(),
            translate_seq: Arc::new(AtomicU64::new(0)),
            translate_auto_reveal_seq: Arc::new(AtomicU64::new(0)),
            cached_ocr_blocks: Arc::new(Mutex::new(None)),
            translate_result_cache: Arc::new(Mutex::new(std::collections::HashMap::new())),
            translate_hidden_blocks: std::collections::HashSet::new(),
            last_translate_block_rects: Vec::new(),
            last_translate_area_rect: None,
            repaint_proxy: None,
        }
    }

    pub fn load_session_slot(
        &mut self,
        display_name: String,
        logical_w: usize,
        logical_h: usize,
        pixel_w: usize,
        pixel_h: usize,
        raw_rgba: Vec<u8>,
        preselect_fullscreen: bool,
        fullscreen_picker_mode: bool,
        start_in_eyedropper: bool,
    ) {
        self.clear_memory();
        self.display_name = display_name;
        self.logical_w = logical_w.max(1) as f32;
        self.logical_h = logical_h.max(1) as f32;
        self.fullscreen_picker_mode = fullscreen_picker_mode;
        self.eyedropper_only_mode = start_in_eyedropper;
        self.pixel_w = pixel_w;
        self.pixel_h = pixel_h;
        self.raw_rgba = raw_rgba;
        let cfg = core_input::get_input_config();
        self.translate_target_lang = if cfg.live_translate_target_lang.trim().is_empty() {
            "vi".to_string()
        } else {
            cfg.live_translate_target_lang
        };

        if start_in_eyedropper {
            self.tool = AnnotationTool::Eyedropper;
        } else if preselect_fullscreen {
            self.selection = Some(Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(self.logical_w, self.logical_h),
            ));
            self.tool = AnnotationTool::Rect;
        }
    }

    pub fn clear_translate_state(&mut self) {
        self.translate_seq.fetch_add(1, Ordering::SeqCst);
        self.translate_auto_reveal_seq.store(0, Ordering::SeqCst);
        self.translate_active = false;
        self.last_translate_area_rect = None;
        self.last_translate_block_rects.clear();
        self.translate_hidden_blocks.clear();
        *self.translate_job.lock().unwrap() = None;
        *self.cached_ocr_blocks.lock().unwrap() = None;
        self.translate_result_cache.lock().unwrap().clear();
    }

    /// Hide the active live-translation overlay for the current capture selection while keeping
    /// OCR blocks, completed translations, and per-line toggles warm in the session cache.
    pub fn hide_translate_overlay(&mut self) {
        self.translate_auto_reveal_seq.store(0, Ordering::SeqCst);
        let is_loading = matches!(
            *self.translate_job.lock().unwrap(),
            Some(TranslateJobState::Loading { .. })
        );
        if is_loading {
            self.translate_seq.fetch_add(1, Ordering::SeqCst);
            *self.translate_job.lock().unwrap() = None;
        }
        self.translate_active = false;
        self.last_translate_area_rect = None;
        self.last_translate_block_rects.clear();
    }

    fn hit_test_translate_block(&self, pos: Pos2) -> Option<usize> {
        if !self.translate_active || !self.translate_overlay_mode {
            return None;
        }
        for &(blk_idx, rect) in self.last_translate_block_rects.iter().rev() {
            if rect.contains(pos) {
                return Some(blk_idx);
            }
        }
        None
    }

    fn is_on_selection_resize_handle(&self, pos: Pos2) -> bool {
        let Some(sel) = self.selection else {
            return false;
        };
        Self::resize_handle_rects(sel)
            .into_iter()
            .any(|(_, h_rect)| h_rect.expand(4.0).contains(pos))
    }

    pub fn clear_selection(&mut self) {
        self.selection = None;
        self.eyedropper_only_mode = false;
        self.last_toolbar_rect = None;
        self.clear_translate_state();
        self.annotations.clear();
        self.active_annotation = None;
        self.active_annotation_anchor = None;
        self.drag_action = None;
        self.text_input_pos = None;
        self.text_input_buf.clear();
        self.text_input_just_opened = false;
        self.editing_text_idx = None;
        self.selected_text_idx = None;
        self.tool = AnnotationTool::Rect;
    }

    fn text_annotation_rect(&self, ctx: &egui::Context, pos: Pos2, text: &str, size: f32) -> Rect {
        ctx.fonts(|f| {
            let font = FontId::proportional(size);
            let mut max_w = 0.0_f32;
            let mut line_count = 0usize;
            for line in text.split('\n') {
                line_count += 1;
                let g = f.layout_no_wrap(line.to_string(), font.clone(), Color32::WHITE);
                max_w = max_w.max(g.size().x);
            }
            let row_h = f.row_height(&font);
            let total_h = (line_count.max(1) as f32) * row_h;
            Rect::from_min_size(pos, egui::vec2(max_w.max(24.0), total_h.max(size * 1.25)))
                .expand(6.0)
        })
    }

    fn hit_test_text_annotation(&self, ctx: &egui::Context, pointer: Pos2) -> Option<usize> {
        for (idx, item) in self.annotations.iter().enumerate().rev() {
            if let AnnotationItem::Text {
                pos, text, size, ..
            } = item
            {
                if self
                    .text_annotation_rect(ctx, *pos, text, *size)
                    .contains(pointer)
                {
                    return Some(idx);
                }
            }
        }
        None
    }

    /// Open an already-inserted text annotation in the floating editor popover.
    pub fn open_text_for_editing(&mut self, idx: usize) -> bool {
        let Some(AnnotationItem::Text {
            pos,
            text,
            color,
            size,
        }) = self.annotations.get(idx).cloned()
        else {
            return false;
        };
        self.editing_text_idx = Some(idx);
        self.selected_text_idx = None;
        self.text_input_pos = Some(pos);
        self.text_input_buf = text;
        self.text_input_just_opened = true;
        self.stroke_color = color;
        self.stroke_width = (size / 5.0).clamp(2.5, 6.5);
        true
    }

    /// Commit any open text annotation popover (insert new or update edited in place) and close it.
    pub fn commit_active_text_input(&mut self) -> bool {
        let Some(tpos) = self.text_input_pos.take() else {
            return false;
        };
        let edit_idx = self.editing_text_idx.take();
        self.text_input_just_opened = false;
        let txt = self.text_input_buf.trim().to_string();
        self.text_input_buf.clear();
        let new_size = (self.stroke_width * 5.0).clamp(14.0, 36.0);
        if let Some(idx) = edit_idx {
            if idx < self.annotations.len() {
                if txt.is_empty() {
                    self.annotations.remove(idx);
                } else {
                    self.annotations[idx] = AnnotationItem::Text {
                        pos: tpos,
                        text: txt,
                        color: self.stroke_color,
                        size: new_size,
                    };
                }
            }
        } else if !txt.is_empty() {
            self.annotations.push(AnnotationItem::Text {
                pos: tpos,
                text: txt,
                color: self.stroke_color,
                size: new_size,
            });
        }
        true
    }

    /// Cancel and discard any open text annotation popover without modifying `self.annotations`.
    pub fn cancel_active_text_input(&mut self) -> bool {
        if self.text_input_pos.take().is_some() {
            self.editing_text_idx = None;
            self.text_input_just_opened = false;
            self.text_input_buf.clear();
            true
        } else {
            false
        }
    }

    /// Delete the text annotation currently open for editing and close the popover.
    pub fn delete_editing_text(&mut self) -> bool {
        let edit_idx = self.editing_text_idx.take();
        self.text_input_pos = None;
        self.text_input_just_opened = false;
        self.text_input_buf.clear();
        if let Some(idx) = edit_idx {
            if idx < self.annotations.len() {
                self.annotations.remove(idx);
                return true;
            }
        }
        false
    }

    /// Switch the active annotation tool, committing any open text input so the canvas is never locked.
    pub fn select_tool(&mut self, tool: AnnotationTool) {
        self.commit_active_text_input();
        if tool != AnnotationTool::Select {
            self.selected_text_idx = None;
        }
        self.tool = tool;
    }

    /// Release all GPU textures and CPU RGBA/PNG buffers immediately when hidden.
    pub fn clear_memory(&mut self) {
        self.bg_texture = None;
        self.raw_rgba = Vec::new();
        self.raw_png_bytes = Vec::new();
        self.clear_selection();
    }

    pub fn render(&mut self, ctx: &egui::Context, proxy: &EventLoopProxy<AppUserEvent>) {
        self.repaint_proxy = Some(proxy.clone());
        let cur_seq = self.translate_seq.load(Ordering::SeqCst);
        if cur_seq > 0 && self.translate_auto_reveal_seq.load(Ordering::SeqCst) == cur_seq {
            self.translate_auto_reveal_seq.store(0, Ordering::SeqCst);
            self.translate_active = true;
        }
        // Keyboard shortcuts: Escape cancels active text input first, else closes overlay;
        // Enter / Cmd+C copies, Cmd+S / Cmd+Shift+S saves, Cmd+Z undoes (when not editing text).
        let mut trigger_copy = false;
        let mut trigger_save = false;
        let mut trigger_save_as = false;
        let mut trigger_ocr = false;
        let mut trigger_translate = false;
        let mut cancel_text_only = false;
        let mut close_overlay = false;
        let text_open = self.text_input_pos.is_some();
        let live_tr_enabled = core_input::get_input_config().live_translate_enabled;
        ctx.input(|i| {
            if i.modifiers.command && (i.key_pressed(Key::W) || i.key_pressed(Key::Q)) {
                close_overlay = true;
            } else if i.key_pressed(Key::Escape) {
                if text_open {
                    cancel_text_only = true;
                } else {
                    close_overlay = true;
                }
            } else if !text_open {
                if i.key_pressed(Key::I) {
                    self.tool = AnnotationTool::Eyedropper;
                } else if (i.key_pressed(Key::Enter) || (i.modifiers.command && i.key_pressed(Key::C)))
                    && self.selection.is_some()
                {
                    trigger_copy = true;
                } else if i.modifiers.command && i.key_pressed(Key::E) && self.selection.is_some() {
                    trigger_ocr = true;
                } else if live_tr_enabled
                    && i.modifiers.command
                    && i.key_pressed(Key::T)
                    && self.selection.is_some()
                {
                    trigger_translate = true;
                } else if i.modifiers.command
                    && i.modifiers.shift
                    && i.key_pressed(Key::S)
                    && self.selection.is_some()
                {
                    trigger_save_as = true;
                } else if i.modifiers.command && i.key_pressed(Key::S) && self.selection.is_some() {
                    trigger_save = true;
                } else if i.modifiers.command && i.key_pressed(Key::Z) {
                    self.selected_text_idx = None;
                    self.annotations.pop();
                } else if i.key_pressed(Key::Backspace) || i.key_pressed(Key::Delete) {
                    if let Some(idx) = self.selected_text_idx.take() {
                        if idx < self.annotations.len() {
                            self.annotations.remove(idx);
                        }
                    }
                }
            }
        });

        if cancel_text_only {
            self.cancel_active_text_input();
        }
        if close_overlay {
            let _ = proxy.send_event(AppUserEvent::HideScreenshotOverlay);
            return;
        }
        if trigger_ocr {
            self.run_ocr_and_finish(proxy);
            return;
        }
        if trigger_translate {
            if self.translate_active {
                self.hide_translate_overlay();
                ctx.request_repaint();
            } else {
                let tgt = self.translate_target_lang.clone();
                self.start_live_translate(ctx, &tgt);
            }
        }
        if trigger_copy {
            self.export_and_finish(true, false, proxy);
            return;
        }
        if trigger_save_as {
            self.export_and_finish(false, true, proxy);
            return;
        }
        if trigger_save {
            self.export_and_finish(false, false, proxy);
            return;
        }

        // Ensure background texture is uploaded to Metal
        if self.bg_texture.is_none() && self.pixel_w > 0 && self.pixel_h > 0 && !self.raw_rgba.is_empty() {
            let img = ColorImage::from_rgba_unmultiplied([self.pixel_w, self.pixel_h], &self.raw_rgba);
            self.bg_texture = Some(ctx.load_texture(
                format!("screenshot_bg_{}", self.slot_idx),
                img,
                TextureOptions::LINEAR,
            ));
        }

        let screen_rect = ctx.screen_rect();
        if screen_rect.width() > 10.0 && screen_rect.height() > 10.0 {
            self.logical_w = screen_rect.width();
            self.logical_h = screen_rect.height();
        }

        let is_dragging_canvas = self.drag_action.is_some() || self.active_annotation.is_some();
        if is_dragging_canvas {
            self.last_toolbar_rect = None;
        }

        // 1. Floating Text Input Popover (Foreground Area — rendered before canvas pointer pass)
        let mut text_area_rect: Option<Rect> = None;
        let mut text_ui_interacted = false;
        if let Some(tpos) = self.text_input_pos {
            let mut commit_text = false;
            let mut cancel_text = false;
            let mut delete_text = false;
            let is_editing_existing = self.editing_text_idx.is_some();
            let max_w = if is_editing_existing { 334.0 } else { 296.0 };
            let pop_x = tpos.x.clamp(
                screen_rect.left() + 8.0,
                (screen_rect.right() - max_w).max(screen_rect.left() + 8.0),
            );
            let pop_y = tpos.y.clamp(
                screen_rect.top() + 8.0,
                (screen_rect.bottom() - 52.0).max(screen_rect.top() + 8.0),
            );
            let area_resp = egui::Area::new(egui::Id::new(("screenshot_text_input", self.slot_idx)))
                .fixed_pos(egui::pos2(pop_x, pop_y))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(15, 23, 42, 245))
                        .stroke(Stroke::new(1.5_f32, self.stroke_color))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let resp = ui
                                    .scope(|ui| {
                                        let v = ui.visuals_mut();
                                        v.extreme_bg_color = Color32::from_rgb(30, 41, 59);
                                        v.widgets.inactive.bg_stroke =
                                            Stroke::new(1.0_f32, Color32::from_rgb(71, 85, 105));
                                        v.selection.stroke =
                                            Stroke::new(1.5_f32, self.stroke_color);
                                        ui.add_sized(
                                            [200.0, 26.0],
                                            egui::TextEdit::singleline(&mut self.text_input_buf)
                                                .text_color(self.stroke_color)
                                                .hint_text(
                                                    egui::RichText::new(t("screenshot.type_annotation"))
                                                    .color(Color32::from_rgb(148, 163, 184)),
                                                ),
                                        )
                                    })
                                    .inner;
                                if self.text_input_just_opened {
                                    resp.request_focus();
                                    self.text_input_just_opened = false;
                                }
                                if resp.changed() || resp.has_focus() || resp.hovered() {
                                    text_ui_interacted = true;
                                }
                                if ui.input(|i| i.key_pressed(Key::Enter)) {
                                    commit_text = true;
                                }
                                let ok_btn = primary_button(ui, "OK");
                                if ok_btn.hovered() || ok_btn.clicked() {
                                    text_ui_interacted = true;
                                }
                                if ok_btn.clicked() {
                                    commit_text = true;
                                }
                                let x_btn = secondary_button(ui, "✕");
                                if x_btn.hovered() || x_btn.clicked() {
                                    text_ui_interacted = true;
                                }
                                if x_btn.clicked() {
                                    cancel_text = true;
                                }
                                if is_editing_existing {
                                    let del_btn = danger_button(ui, "🗑")
                                        .on_hover_text(t("screenshot.delete_text"));
                                    if del_btn.hovered() || del_btn.clicked() {
                                        text_ui_interacted = true;
                                    }
                                    if del_btn.clicked() {
                                        delete_text = true;
                                    }
                                }
                            });
                        });
                });
            text_area_rect = Some(area_resp.response.rect);
            if area_resp.response.hovered() || area_resp.response.contains_pointer() {
                text_ui_interacted = true;
            }
            if delete_text {
                self.delete_editing_text();
                ctx.request_repaint();
            } else if commit_text {
                self.commit_active_text_input();
                ctx.request_repaint();
            } else if cancel_text {
                self.cancel_active_text_input();
                ctx.request_repaint();
            }
        }

        // 2. Floating Annotation & Export Toolbar (Foreground Area — rendered before canvas pointer pass)
        let mut toolbar_area_rect: Option<Rect> = None;
        let mut toolbar_interacted = false;
        let mut do_copy = false;
        let mut do_ocr = false;
        let mut do_translate = false;
        let mut do_save = false;
        let mut do_save_as = false;
        let mut do_cancel = false;
        if !is_dragging_canvas {
            if let Some(tb_rect) = self.compute_toolbar_rect(screen_rect) {
                let was_hidden = self.last_toolbar_rect.is_none();
                let area_resp = egui::Area::new(egui::Id::new(("screenshot_toolbar", self.slot_idx)))
                    .fixed_pos(tb_rect.min)
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        let p = palette();
                        egui::Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(15, 23, 42, 245))
                            .stroke(Stroke::new(1.0_f32, p.border))
                            .rounding(Rounding::same(10.0))
                            .inner_margin(Margin::symmetric(10.0, 6.0))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                ui.spacing_mut().button_padding = egui::vec2(8.0, 5.0);
                                ui.horizontal(|ui| {
                                    let tools = [
                                        (
                                            AnnotationTool::Rect,
                                            "▭",
                                            t("screenshot.rectangle_drag_inside_region"),
                                        ),
                                        (
                                            AnnotationTool::Arrow,
                                            "↗",
                                            t("screenshot.arrow"),
                                        ),
                                        (
                                            AnnotationTool::Line,
                                            "╱",
                                            t("screenshot.line"),
                                        ),
                                        (
                                            AnnotationTool::Pen,
                                            "✎",
                                            t("screenshot.freehand_pen"),
                                        ),
                                        (
                                            AnnotationTool::Text,
                                            "T",
                                            t("screenshot.insert_edit_text_click_existing"),
                                        ),
                                        (
                                            AnnotationTool::Mosaic,
                                            "▦",
                                            t("screenshot.mosaic_blur_sensitive_info"),
                                        ),
                                        (
                                            AnnotationTool::Select,
                                            "✥",
                                            t("screenshot.select_move_text_region_double"),
                                        ),
                                        (
                                            AnnotationTool::Eyedropper,
                                            "🎨",
                                            t("screenshot.color_picker_eyedropper_i"),
                                        ),
                                    ];
                                    for (t, icon, tip) in tools {
                                        let active = self.tool == t;
                                        let btn = if active {
                                            primary_button(ui, icon)
                                        } else {
                                            secondary_button(ui, icon)
                                        }
                                        .on_hover_text(tip);
                                        if btn.hovered() || btn.clicked() {
                                            toolbar_interacted = true;
                                        }
                                        if btn.clicked() {
                                            self.select_tool(t);
                                        }
                                    }

                                    ui.separator();

                                    // Color swatches
                                    let colors = [
                                        (
                                            Color32::from_rgb(239, 68, 68),
                                            t("screenshot.red"),
                                        ),
                                        (
                                            Color32::from_rgb(245, 158, 11),
                                            t("screenshot.amber"),
                                        ),
                                        (
                                            Color32::from_rgb(34, 197, 94),
                                            t("screenshot.green"),
                                        ),
                                        (
                                            Color32::from_rgb(59, 130, 246),
                                            t("screenshot.blue"),
                                        ),
                                        (
                                            Color32::from_rgb(168, 85, 247),
                                            t("screenshot.purple"),
                                        ),
                                        (Color32::WHITE, t("screenshot.white")),
                                    ];
                                    for (col, tip) in colors {
                                        let (rect, resp) = ui.allocate_exact_size(
                                            egui::vec2(18.0, 18.0),
                                            Sense::click(),
                                        );
                                        ui.painter().circle_filled(rect.center(), 7.5, col);
                                        if self.stroke_color == col {
                                            ui.painter().circle_stroke(
                                                rect.center(),
                                                8.5,
                                                Stroke::new(2.0_f32, Color32::WHITE),
                                            );
                                        }
                                        let resp = resp.on_hover_text(tip);
                                        if resp.hovered() || resp.clicked() {
                                            toolbar_interacted = true;
                                        }
                                        if resp.clicked() {
                                            self.stroke_color = col;
                                            if let Some(idx) = self.selected_text_idx {
                                                if let Some(AnnotationItem::Text { color, .. }) =
                                                    self.annotations.get_mut(idx)
                                                {
                                                    *color = col;
                                                }
                                            }
                                        }
                                    }

                                    ui.separator();

                                    // Stroke thickness / Text size dots
                                    let sizes = [
                                        (
                                            2.5_f32,
                                            3.0_f32,
                                            t("screenshot.thin_stroke_small_text"),
                                        ),
                                        (
                                            4.0_f32,
                                            4.5_f32,
                                            t("screenshot.medium_stroke_medium_text"),
                                        ),
                                        (
                                            6.5_f32,
                                            6.2_f32,
                                            t("screenshot.thick_stroke_large_text"),
                                        ),
                                    ];
                                    for (w_val, dot_r, tip) in sizes {
                                        let (rect, resp) = ui.allocate_exact_size(
                                            egui::vec2(18.0, 18.0),
                                            Sense::click(),
                                        );
                                        let active = (self.stroke_width - w_val).abs() < 0.7;
                                        ui.painter().circle_filled(
                                            rect.center(),
                                            dot_r,
                                            if active {
                                                Color32::WHITE
                                            } else {
                                                Color32::from_rgb(148, 163, 184)
                                            },
                                        );
                                        if active {
                                            ui.painter().circle_stroke(
                                                rect.center(),
                                                8.2,
                                                Stroke::new(1.5_f32, Color32::from_rgb(59, 130, 246)),
                                            );
                                        }
                                        let resp = resp.on_hover_text(tip);
                                        if resp.hovered() || resp.clicked() {
                                            toolbar_interacted = true;
                                        }
                                        if resp.clicked() {
                                            self.stroke_width = w_val;
                                            if let Some(idx) = self.selected_text_idx {
                                                if let Some(AnnotationItem::Text { size, .. }) =
                                                    self.annotations.get_mut(idx)
                                                {
                                                    *size = (w_val * 5.0).clamp(14.0, 36.0);
                                                }
                                            }
                                        }
                                    }

                                    ui.separator();

                                    // Undo & Fullscreen
                                    let undo_btn = secondary_button(ui, "↶").on_hover_text(t("screenshot.undo_last_annotation_cmd_plus"));
                                    if undo_btn.hovered() || undo_btn.clicked() {
                                        toolbar_interacted = true;
                                    }
                                    if undo_btn.clicked() && !self.cancel_active_text_input() {
                                        self.selected_text_idx = None;
                                        self.annotations.pop();
                                    }

                                    let full_btn =
                                        secondary_button(ui, t("screenshot.full"))
                                            .on_hover_text(t("screenshot.select_entire_display"));
                                    if full_btn.hovered() || full_btn.clicked() {
                                        toolbar_interacted = true;
                                    }
                                    if full_btn.clicked() {
                                        self.commit_active_text_input();
                                        self.selection = Some(Rect::from_min_size(
                                            Pos2::ZERO,
                                            egui::vec2(self.logical_w, self.logical_h),
                                        ));
                                    }

                                    ui.separator();

                                    // Save PNG, Copy, Cancel
                                    let alt_held = ctx.input(|i| i.modifiers.alt);
                                    let cfg = core_input::get_input_config();
                                    let save_tip = if cfg.screenshot_ask_where_to_save {
                                        t("screenshot.save_png_cmd_plus_s")
                                        .to_string()
                                    } else {
                                        format!(
                                            "{} {} (Cmd+S) • {}",
                                            t("screenshot.save"),
                                            cfg.screenshot_save_directory,
                                            t("screenshot.hold_option_cmd_plus_shift"),
                                        )
                                    };
                                    let ocr_btn = secondary_button(ui, "🔤 OCR").on_hover_text(t("screenshot.extract_text_selection_via_macos"));
                                    if ocr_btn.hovered() || ocr_btn.clicked() {
                                        toolbar_interacted = true;
                                    }
                                    if ocr_btn.clicked() {
                                        do_ocr = true;
                                    }

                                    if live_tr_enabled {
                                        let is_loading = self.translate_active
                                            && matches!(
                                                *self.translate_job.lock().unwrap(),
                                                Some(TranslateJobState::Loading { .. })
                                            );
                                        let tr_lbl = if is_loading {
                                            t("screenshot.translating")
                                        } else if self.translate_active {
                                            t("screenshot.hide")
                                        } else {
                                            t("screenshot.translate")
                                        };
                                        let tr_btn = if self.translate_active {
                                            primary_button(ui, tr_lbl)
                                        } else {
                                            secondary_button(ui, tr_lbl)
                                        }
                                        .on_hover_text(t("screenshot.detect_translate_text_directly_screen"));
                                        if tr_btn.hovered() || tr_btn.clicked() {
                                            toolbar_interacted = true;
                                        }
                                        if tr_btn.clicked() {
                                            do_translate = true;
                                        }
                                    }

                                    let save_btn = secondary_button(ui, t("screenshot.save_2"))
                                        .on_hover_text(save_tip);
                                    if save_btn.hovered() || save_btn.clicked() {
                                        toolbar_interacted = true;
                                    }
                                    if save_btn.clicked() {
                                        if alt_held {
                                            do_save_as = true;
                                        } else {
                                            do_save = true;
                                        }
                                    }
                                    let copy_btn = primary_button(ui, t("screenshot.copy"))
                                        .on_hover_text(t("screenshot.copy_clipboard_close_overlay_enter"));
                                    if copy_btn.hovered() || copy_btn.clicked() {
                                        toolbar_interacted = true;
                                    }
                                    if copy_btn.clicked() {
                                        do_copy = true;
                                    }
                                    let esc_btn = danger_button(ui, "✕ Esc").on_hover_text(t("screenshot.close_esc_cmd_plus_w"));
                                    if esc_btn.hovered() || esc_btn.clicked() {
                                        toolbar_interacted = true;
                                    }
                                    if esc_btn.clicked() {
                                        do_cancel = true;
                                    }
                                });
                            });
                    });

                let actual_rect = area_resp.response.rect;
                toolbar_area_rect = Some(actual_rect);
                if area_resp.response.hovered() || area_resp.response.contains_pointer() {
                    toolbar_interacted = true;
                }
                if actual_rect.width() > 100.0 && actual_rect.height() > 20.0 {
                    let size_changed = (self.toolbar_size - actual_rect.size()).length_sq() > 1.0;
                    self.toolbar_size = actual_rect.size();
                    self.last_toolbar_rect = Some(actual_rect);
                    if was_hidden || size_changed {
                        ctx.request_repaint();
                    }
                } else if was_hidden {
                    ctx.request_repaint();
                }
            }
        }

        if do_ocr {
            self.run_ocr_and_finish(proxy);
            return;
        }
        if do_translate {
            if self.translate_active {
                self.hide_translate_overlay();
                ctx.request_repaint();
            } else {
                let tgt = self.translate_target_lang.clone();
                self.start_live_translate(ctx, &tgt);
            }
        }
        if do_copy {
            self.export_and_finish(true, false, proxy);
            return;
        }
        if do_save_as {
            self.export_and_finish(false, true, proxy);
            return;
        }
        if do_save {
            self.export_and_finish(false, false, proxy);
            return;
        }
        if do_cancel {
            let _ = proxy.send_event(AppUserEvent::HideScreenshotOverlay);
            return;
        }

        // 2b. Live Translation Floating Control Bar / Panel (Foreground Area)
        let mut translate_area_rect: Option<Rect> = None;
        let mut translate_ui_interacted = false;
        if self.translate_active && !is_dragging_canvas {
            if let Some(sel) = self.selection {
                let (ar, interacted) =
                    self.render_live_translate_foreground_area(ctx, screen_rect, sel, proxy);
                translate_area_rect = ar;
                translate_ui_interacted = interacted;
            }
        }
        self.last_translate_area_rect = translate_area_rect;

        // 3. Fullscreen Canvas Panel (drawn behind Foreground Areas)
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::BLACK))
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                if panel_rect.width() > 10.0 && panel_rect.height() > 10.0 {
                    self.logical_w = panel_rect.width();
                    self.logical_h = panel_rect.height();
                }

                // Draw full-screen captured desktop image
                if let Some(tex) = &self.bg_texture {
                    ui.painter().image(
                        tex.id(),
                        panel_rect,
                        Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                // Canvas pointer interaction:
                // While dragging a region or drawing an annotation, `in_ui_overlay` is strictly false
                // so mouse-move and mouse-release events are NEVER swallowed.
                let pointer_pos =
                    ctx.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()));
                let in_ui_overlay = !is_dragging_canvas
                    && (toolbar_interacted
                        || text_ui_interacted
                        || translate_ui_interacted
                        || pointer_pos
                            .is_some_and(|pt| {
                                toolbar_area_rect.is_some_and(|tr| tr.expand(4.0).contains(pt))
                                    || text_area_rect
                                        .is_some_and(|tr| tr.expand(4.0).contains(pt))
                                    || translate_area_rect
                                        .is_some_and(|tr| tr.expand(4.0).contains(pt))
                                    || self
                                        .last_toolbar_rect
                                        .is_some_and(|lr| lr.expand(4.0).contains(pt))
                                    || self
                                        .last_translate_area_rect
                                        .is_some_and(|lr| lr.expand(4.0).contains(pt))
                            }));

                if self.text_input_pos.is_some() {
                    if !in_ui_overlay && ctx.input(|i| i.pointer.primary_pressed()) {
                        self.commit_active_text_input();
                        if self.tool == AnnotationTool::Text {
                            if let (Some(sel), Some(pos)) = (self.selection, pointer_pos) {
                                if let Some(hit_idx) = self.hit_test_text_annotation(ctx, pos) {
                                    self.open_text_for_editing(hit_idx);
                                } else if sel.contains(pos) {
                                    self.editing_text_idx = None;
                                    self.text_input_pos = Some(pos);
                                    self.text_input_buf.clear();
                                    self.text_input_just_opened = true;
                                }
                            }
                        }
                        ctx.request_repaint();
                    }
                } else if !in_ui_overlay {
                    let hovered_tr_blk = if !is_dragging_canvas
                        && self.tool != AnnotationTool::Eyedropper
                    {
                        pointer_pos
                            .filter(|p| !self.is_on_selection_resize_handle(*p))
                            .and_then(|p| self.hit_test_translate_block(p))
                    } else {
                        None
                    };
                    if let Some(blk_idx) = hovered_tr_blk {
                        if ctx.input(|i| i.pointer.primary_pressed()) {
                            if !self.translate_hidden_blocks.remove(&blk_idx) {
                                self.translate_hidden_blocks.insert(blk_idx);
                            }
                            ctx.request_repaint();
                        }
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    } else {
                        self.handle_canvas_pointer(ctx, panel_rect, proxy);
                        self.update_canvas_cursor(ctx, pointer_pos);
                    }
                }

                // Draw dark dimming mask outside selection (skip in dedicated Eyedropper mode)
                let dim_color = Color32::from_rgba_unmultiplied(2, 6, 23, 145);
                if let Some(sel) = self.selection {
                    let s = sel.intersect(panel_rect);
                    // Top strip
                    if s.min.y > panel_rect.min.y {
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                panel_rect.min,
                                egui::pos2(panel_rect.max.x, s.min.y),
                            ),
                            Rounding::ZERO,
                            dim_color,
                        );
                    }
                    // Bottom strip
                    if s.max.y < panel_rect.max.y {
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                egui::pos2(panel_rect.min.x, s.max.y),
                                panel_rect.max,
                            ),
                            Rounding::ZERO,
                            dim_color,
                        );
                    }
                    // Left strip
                    if s.min.x > panel_rect.min.x {
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                egui::pos2(panel_rect.min.x, s.min.y),
                                egui::pos2(s.min.x, s.max.y),
                            ),
                            Rounding::ZERO,
                            dim_color,
                        );
                    }
                    // Right strip
                    if s.max.x < panel_rect.max.x {
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                egui::pos2(s.max.x, s.min.y),
                                egui::pos2(panel_rect.max.x, s.max.y),
                            ),
                            Rounding::ZERO,
                            dim_color,
                        );
                    }
                } else if !self.eyedropper_only_mode {
                    ui.painter()
                        .rect_filled(panel_rect, Rounding::ZERO, dim_color);
                    // Only show a compact top badge in fullscreen display-picker mode
                    if self.fullscreen_picker_mode {
                        let hint = format!(
                            "🖥 {} — {}",
                            self.display_name,
                            t("screenshot.click_select_fullscreen_esc_cancel")
                        );
                        let top_center = egui::pos2(panel_rect.center().x, panel_rect.top() + 28.0);
                        let pill_rect =
                            Rect::from_center_size(top_center, egui::vec2(420.0, 32.0));
                        ui.painter().rect_filled(
                            pill_rect,
                            Rounding::same(8.0),
                            Color32::from_rgba_unmultiplied(15, 23, 42, 215),
                        );
                        ui.painter().text(
                            top_center,
                            egui::Align2::CENTER_CENTER,
                            hint,
                            FontId::proportional(12.5),
                            Color32::WHITE,
                        );
                    }
                }

                // Draw committed annotations + active in-progress annotation (clipped to selection)
                let ann_painter = if let Some(sel) = self.selection {
                    ui.painter().with_clip_rect(sel)
                } else {
                    ui.painter().clone()
                };
                let hovered_text_idx = if !is_dragging_canvas
                    && !in_ui_overlay
                    && self.text_input_pos.is_none()
                    && matches!(self.tool, AnnotationTool::Text | AnnotationTool::Select)
                {
                    pointer_pos.and_then(|pt| self.hit_test_text_annotation(ctx, pt))
                } else {
                    None
                };
                for (idx, item) in self.annotations.iter().enumerate() {
                    if self.editing_text_idx == Some(idx) {
                        continue;
                    }
                    self.paint_annotation(&ann_painter, item);
                    if let AnnotationItem::Text {
                        pos, text, size, ..
                    } = item
                    {
                        let is_sel = self.selected_text_idx == Some(idx);
                        let is_hov = hovered_text_idx == Some(idx);
                        if is_sel || is_hov {
                            let r = self.text_annotation_rect(ctx, *pos, text, *size);
                            let stroke = if is_sel {
                                Stroke::new(1.5_f32, Color32::from_rgb(59, 130, 246))
                            } else {
                                Stroke::new(
                                    1.0_f32,
                                    Color32::from_rgba_unmultiplied(148, 163, 184, 200),
                                )
                            };
                            ann_painter.rect_stroke(r, Rounding::same(4.0), stroke);
                        }
                    }
                }
                if let Some(active) = &self.active_annotation {
                    self.paint_annotation(&ann_painter, active);
                }

                // Draw selection border, 8 resize handles, and W×H dimension pill
                if let Some(sel) = self.selection {
                    ui.painter().rect_stroke(
                        sel,
                        Rounding::ZERO,
                        Stroke::new(2.0_f32, Color32::from_rgb(59, 130, 246)),
                    );

                    // 8 resize handles
                    for (_, h_rect) in Self::resize_handle_rects(sel) {
                        ui.painter().rect_filled(
                            h_rect,
                            Rounding::same(2.0),
                            Color32::WHITE,
                        );
                        ui.painter().rect_stroke(
                            h_rect,
                            Rounding::same(2.0),
                            Stroke::new(1.5_f32, Color32::from_rgb(37, 99, 235)),
                        );
                    }

                    // Dimension pill above top-left of selection
                    let dim_text = format!(
                        "{} × {} px  •  {}",
                        sel.width().round() as i32,
                        sel.height().round() as i32,
                        self.display_name
                    );
                    let pill_y = if sel.min.y > 32.0 {
                        sel.min.y - 26.0
                    } else {
                        sel.min.y + 6.0
                    };
                    let pill_pos = egui::pos2(sel.min.x.max(8.0), pill_y);
                    let pill_rect = Rect::from_min_size(pill_pos, egui::vec2(220.0, 22.0));
                    ui.painter().rect_filled(
                        pill_rect,
                        Rounding::same(6.0),
                        Color32::from_rgba_unmultiplied(15, 23, 42, 225),
                    );
                    ui.painter().text(
                        pill_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        dim_text,
                        FontId::proportional(11.5),
                        Color32::WHITE,
                    );

                    // Live Translation inline overlay blocks (supports progressive per-line streaming + click-to-toggle)
                    if self.translate_active && self.translate_overlay_mode {
                        let job_snap = self.translate_job.lock().unwrap().clone();
                        match job_snap {
                            Some(TranslateJobState::Ready(res))
                            | Some(TranslateJobState::Loading {
                                partial: Some(res), ..
                            }) => {
                                self.last_translate_block_rects = self.paint_live_translate_blocks(
                                    ctx,
                                    ui.painter(),
                                    panel_rect,
                                    sel,
                                    &res,
                                    pointer_pos,
                                );
                            }
                            _ => {
                                self.last_translate_block_rects.clear();
                            }
                        }
                    } else {
                        self.last_translate_block_rects.clear();
                    }
                }

                if self.tool == AnnotationTool::Eyedropper && !in_ui_overlay {
                    self.render_eyedropper_loupe(ui.painter(), panel_rect, pointer_pos);
                }
            });
    }

    fn update_canvas_cursor(&self, ctx: &egui::Context, pointer_pos: Option<Pos2>) {
        let Some(pos) = pointer_pos else {
            return;
        };
        if let Some(sel) = self.selection {
            for (handle, h_rect) in Self::resize_handle_rects(sel) {
                if h_rect.expand(4.0).contains(pos) {
                    let icon = match handle {
                        ResizeHandle::TopLeft | ResizeHandle::BottomRight => {
                            CursorIcon::ResizeNwSe
                        }
                        ResizeHandle::TopRight | ResizeHandle::BottomLeft => {
                            CursorIcon::ResizeNeSw
                        }
                        ResizeHandle::Top | ResizeHandle::Bottom => CursorIcon::ResizeVertical,
                        ResizeHandle::Left | ResizeHandle::Right => CursorIcon::ResizeHorizontal,
                    };
                    ctx.set_cursor_icon(icon);
                    return;
                }
            }
            if sel.contains(pos) {
                let icon = match self.tool {
                    AnnotationTool::Select => {
                        if matches!(
                            self.drag_action,
                            Some(DragAction::MoveSelection(_) | DragAction::MoveText { .. })
                        ) {
                            CursorIcon::Grabbing
                        } else {
                            CursorIcon::Grab
                        }
                    }
                    AnnotationTool::Text => CursorIcon::Text,
                    _ => CursorIcon::Crosshair,
                };
                ctx.set_cursor_icon(icon);
                return;
            }
        }
        ctx.set_cursor_icon(CursorIcon::Crosshair);
    }

    fn compute_toolbar_rect(&self, screen_rect: Rect) -> Option<Rect> {
        if self.drag_action.is_some() || self.active_annotation.is_some() {
            return None;
        }
        let sel = self.selection?;
        if sel.width() < 8.0 || sel.height() < 8.0 {
            return None;
        }
        let tb_w = self.toolbar_size.x.max(720.0);
        let tb_h = self.toolbar_size.y.max(40.0);
        let x = (sel.right().min(screen_rect.right() - 12.0) - tb_w).max(screen_rect.left() + 12.0);
        let y = if sel.bottom() + tb_h + 18.0 <= screen_rect.bottom() {
            sel.bottom() + 12.0
        } else if sel.top() - tb_h - 18.0 >= screen_rect.top() {
            sel.top() - tb_h - 12.0
        } else {
            (sel.bottom() - tb_h - 12.0).max(screen_rect.top() + 12.0)
        };
        Some(Rect::from_min_size(egui::pos2(x, y), egui::vec2(tb_w, tb_h)))
    }

    fn resize_handle_rects(sel: Rect) -> [(ResizeHandle, Rect); 8] {
        let sz = egui::vec2(9.0, 9.0);
        let c = sel.center();
        [
            (
                ResizeHandle::TopLeft,
                Rect::from_center_size(sel.left_top(), sz),
            ),
            (
                ResizeHandle::Top,
                Rect::from_center_size(egui::pos2(c.x, sel.top()), sz),
            ),
            (
                ResizeHandle::TopRight,
                Rect::from_center_size(sel.right_top(), sz),
            ),
            (
                ResizeHandle::Right,
                Rect::from_center_size(egui::pos2(sel.right(), c.y), sz),
            ),
            (
                ResizeHandle::BottomRight,
                Rect::from_center_size(sel.right_bottom(), sz),
            ),
            (
                ResizeHandle::Bottom,
                Rect::from_center_size(egui::pos2(c.x, sel.bottom()), sz),
            ),
            (
                ResizeHandle::BottomLeft,
                Rect::from_center_size(sel.left_bottom(), sz),
            ),
            (
                ResizeHandle::Left,
                Rect::from_center_size(egui::pos2(sel.left(), c.y), sz),
            ),
        ]
    }

    fn finalize_canvas_drag(&mut self, ctx: &egui::Context) {
        let mut changed = false;
        self.active_annotation_anchor = None;
        if let Some(finished) = self.active_annotation.take() {
            let valid = match &finished {
                AnnotationItem::Rect { rect, .. } | AnnotationItem::Mosaic { rect } => {
                    let r = Rect::from_two_pos(rect.min, rect.max);
                    r.width() >= 2.0 && r.height() >= 2.0
                }
                AnnotationItem::Line { start, end, .. }
                | AnnotationItem::Arrow { start, end, .. } => start.distance(*end) >= 2.0,
                AnnotationItem::Pen { points, .. } => !points.is_empty(),
                AnnotationItem::Text { text, .. } => !text.trim().is_empty(),
            };
            if valid {
                self.annotations.push(finished);
            }
            changed = true;
        }
        if let Some(drag) = self.drag_action.take() {
            changed = true;
            match drag {
                DragAction::CreateNew { previous, .. } => {
                    if let Some(sel) = self.selection {
                        if sel.width() < 8.0 || sel.height() < 8.0 {
                            // Click without drag restores previous selection if one existed,
                            // otherwise selects fullscreen in picker mode or clears.
                            if let Some(prev) = previous {
                                self.selection = Some(prev);
                            } else if self.fullscreen_picker_mode {
                                self.selection = Some(Rect::from_min_size(
                                    Pos2::ZERO,
                                    egui::vec2(self.logical_w, self.logical_h),
                                ));
                                self.tool = AnnotationTool::Rect;
                            } else {
                                self.selection = None;
                                self.clear_translate_state();
                            }
                        } else {
                            if self.annotations.is_empty() {
                                // Region selection completed -> default active tool to Rect
                                self.tool = AnnotationTool::Rect;
                            }
                            self.clear_translate_state();
                            let cfg = core_input::get_input_config();
                            if cfg.live_translate_enabled
                                && cfg.live_translate_auto_on_capture
                                && sel.width() >= 16.0
                                && sel.height() >= 16.0
                            {
                                let tgt = if cfg.live_translate_target_lang.trim().is_empty() {
                                    "vi".to_string()
                                } else {
                                    cfg.live_translate_target_lang
                                };
                                self.start_live_translate_auto(ctx, &tgt);
                            }
                        }
                    }
                }
                DragAction::Resize { .. } | DragAction::MoveSelection(_) => {
                    self.clear_translate_state();
                }
                DragAction::MoveText { .. } => {}
            }
        }
        if changed {
            ctx.request_repaint();
        }
    }

    fn handle_canvas_pointer(
        &mut self,
        ctx: &egui::Context,
        screen_rect: Rect,
        proxy: &EventLoopProxy<AppUserEvent>,
    ) {
        let (pressed, right_pressed, down, released, pos) = ctx.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.secondary_pressed(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()),
            )
        });
        let Some(pos) = pos else {
            if !pressed && !down && (self.drag_action.is_some() || self.active_annotation.is_some())
            {
                self.finalize_canvas_drag(ctx);
            }
            return;
        };

        if self.tool == AnnotationTool::Eyedropper && (pressed || right_pressed) {
            if let Some(sampled) = self.sample_color_at_pos(pos) {
                let text_to_copy = if right_pressed {
                    sampled.rgb.clone()
                } else {
                    sampled.hex.clone()
                };
                self.clear_selection();
                let _ = proxy.send_event(AppUserEvent::HideScreenshotOverlay);
                let proxy_bg = proxy.clone();
                std::thread::spawn(move || {
                    let _ = core_clipboard::copy_text_to_clipboard(&text_to_copy);
                    let _ = proxy_bg.send_event(AppUserEvent::NotifyUser {
                        title: t("screenshot.color_copied").to_string(),
                        body: format!("{} • {} • {}", sampled.hex, sampled.rgb, sampled.hsl),
                    });
                });
            }
            return;
        }

        if pressed {
            let _ = proxy.send_event(AppUserEvent::SetActiveScreenshotSlot(self.slot_idx));

            if self.fullscreen_picker_mode && self.selection.is_none() {
                self.selection = Some(Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(self.logical_w, self.logical_h),
                ));
                self.tool = AnnotationTool::Rect;
                ctx.request_repaint();
                return;
            }

            if let Some(sel) = self.selection {
                // 1. Always allow grabbing the 8 border handles to resize the capture region
                for (handle, h_rect) in Self::resize_handle_rects(sel) {
                    if h_rect.expand(4.0).contains(pos) {
                        self.drag_action = Some(DragAction::Resize {
                            handle,
                            initial: sel,
                        });
                        ctx.request_repaint();
                        return;
                    }
                }

                // 2. Inside selection: draw annotation (default = Rect), edit existing text, or move text/selection
                if sel.contains(pos) {
                    if self.tool != AnnotationTool::Select {
                        self.selected_text_idx = None;
                        match self.tool {
                            AnnotationTool::Rect => {
                                self.active_annotation_anchor = Some(pos);
                                self.active_annotation = Some(AnnotationItem::Rect {
                                    rect: Rect::from_two_pos(pos, pos),
                                    color: self.stroke_color,
                                    width: self.stroke_width,
                                });
                            }
                            AnnotationTool::Line => {
                                self.active_annotation_anchor = Some(pos);
                                self.active_annotation = Some(AnnotationItem::Line {
                                    start: pos,
                                    end: pos,
                                    color: self.stroke_color,
                                    width: self.stroke_width,
                                });
                            }
                            AnnotationTool::Arrow => {
                                self.active_annotation_anchor = Some(pos);
                                self.active_annotation = Some(AnnotationItem::Arrow {
                                    start: pos,
                                    end: pos,
                                    color: self.stroke_color,
                                    width: self.stroke_width,
                                });
                            }
                            AnnotationTool::Pen => {
                                self.active_annotation_anchor = Some(pos);
                                self.active_annotation = Some(AnnotationItem::Pen {
                                    points: vec![pos],
                                    color: self.stroke_color,
                                    width: self.stroke_width,
                                });
                            }
                            AnnotationTool::Mosaic => {
                                self.active_annotation_anchor = Some(pos);
                                self.active_annotation = Some(AnnotationItem::Mosaic {
                                    rect: Rect::from_two_pos(pos, pos),
                                });
                            }
                            AnnotationTool::Text => {
                                if let Some(hit_idx) = self.hit_test_text_annotation(ctx, pos) {
                                    self.open_text_for_editing(hit_idx);
                                } else {
                                    self.editing_text_idx = None;
                                    self.text_input_pos = Some(pos);
                                    self.text_input_buf.clear();
                                    self.text_input_just_opened = true;
                                }
                            }
                            AnnotationTool::Select | AnnotationTool::Eyedropper => {}
                        }
                        ctx.request_repaint();
                        return;
                    } else if let Some(hit_idx) = self.hit_test_text_annotation(ctx, pos) {
                        if ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary))
                        {
                            self.open_text_for_editing(hit_idx);
                        } else if let Some(AnnotationItem::Text {
                            pos: text_pos,
                            color,
                            size,
                            ..
                        }) = self.annotations.get(hit_idx).cloned()
                        {
                            self.selected_text_idx = Some(hit_idx);
                            self.stroke_color = color;
                            self.stroke_width = (size / 5.0).clamp(2.5, 6.5);
                            self.drag_action = Some(DragAction::MoveText {
                                idx: hit_idx,
                                offset: pos - text_pos,
                                start_pos: pos,
                                moved: false,
                            });
                        }
                        ctx.request_repaint();
                        return;
                    } else {
                        self.selected_text_idx = None;
                        self.drag_action = Some(DragAction::MoveSelection(pos - sel.min));
                        ctx.request_repaint();
                        return;
                    }
                }

                // 3. Click outside existing selection: protect existing annotations from accidental wipe
                if !self.annotations.is_empty() {
                    return;
                }
            }

            // 4. Start selecting a new region (when no selection yet, or no annotations drawn yet)
            let previous = self.selection;
            self.last_toolbar_rect = None;
            self.drag_action = Some(DragAction::CreateNew {
                anchor: pos,
                previous,
            });
            self.selection = Some(Rect::from_two_pos(pos, pos));
            ctx.request_repaint();
        } else if down {
            if let Some(active) = &mut self.active_annotation {
                match active {
                    AnnotationItem::Rect { rect, .. } | AnnotationItem::Mosaic { rect } => {
                        let anchor = self.active_annotation_anchor.unwrap_or(rect.min);
                        *rect = Rect::from_two_pos(anchor, pos);
                    }
                    AnnotationItem::Line { end, .. } | AnnotationItem::Arrow { end, .. } => {
                        *end = pos;
                    }
                    AnnotationItem::Pen { points, .. } => {
                        if points.last().is_none_or(|last| last.distance(pos) > 2.0) {
                            points.push(pos);
                        }
                    }
                    AnnotationItem::Text { .. } => {}
                }
                return;
            }

            if let Some(drag) = self.drag_action {
                match drag {
                    DragAction::CreateNew { anchor, .. } => {
                        let r = Rect::from_two_pos(anchor, pos).intersect(screen_rect);
                        self.selection = Some(r);
                    }
                    DragAction::MoveSelection(offset) => {
                        if let Some(sel) = self.selection {
                            let sz = sel.size();
                            let nx = (pos.x - offset.x)
                                .clamp(screen_rect.left(), (screen_rect.right() - sz.x).max(0.0));
                            let ny = (pos.y - offset.y)
                                .clamp(screen_rect.top(), (screen_rect.bottom() - sz.y).max(0.0));
                            self.selection = Some(Rect::from_min_size(egui::pos2(nx, ny), sz));
                        }
                    }
                    DragAction::Resize { handle, initial } => {
                        let mut min = initial.min;
                        let mut max = initial.max;
                        match handle {
                            ResizeHandle::TopLeft => {
                                min.x = pos.x;
                                min.y = pos.y;
                            }
                            ResizeHandle::Top => {
                                min.y = pos.y;
                            }
                            ResizeHandle::TopRight => {
                                max.x = pos.x;
                                min.y = pos.y;
                            }
                            ResizeHandle::Right => {
                                max.x = pos.x;
                            }
                            ResizeHandle::BottomRight => {
                                max.x = pos.x;
                                max.y = pos.y;
                            }
                            ResizeHandle::Bottom => {
                                max.y = pos.y;
                            }
                            ResizeHandle::BottomLeft => {
                                min.x = pos.x;
                                max.y = pos.y;
                            }
                            ResizeHandle::Left => {
                                min.x = pos.x;
                            }
                        }
                        self.selection = Some(Rect::from_two_pos(min, max).intersect(screen_rect));
                    }
                    DragAction::MoveText {
                        idx,
                        offset,
                        start_pos,
                        moved,
                    } => {
                        let moved_now = moved || pos.distance(start_pos) > 3.0;
                        if moved_now {
                            self.drag_action = Some(DragAction::MoveText {
                                idx,
                                offset,
                                start_pos,
                                moved: true,
                            });
                            let target = pos - offset;
                            let clamped = if let Some(sel) = self.selection {
                                egui::pos2(
                                    target
                                        .x
                                        .clamp(sel.left() + 2.0, (sel.right() - 12.0).max(sel.left() + 2.0)),
                                    target
                                        .y
                                        .clamp(sel.top() + 2.0, (sel.bottom() - 12.0).max(sel.top() + 2.0)),
                                )
                            } else {
                                target
                            };
                            if let Some(AnnotationItem::Text { pos: text_pos, .. }) =
                                self.annotations.get_mut(idx)
                            {
                                *text_pos = clamped;
                            }
                        }
                    }
                }
            }
        } else if released || self.drag_action.is_some() || self.active_annotation.is_some() {
            self.finalize_canvas_drag(ctx);
        }
    }

    fn paint_annotation(&self, painter: &egui::Painter, item: &AnnotationItem) {
        match item {
            AnnotationItem::Rect { rect, color, width } => {
                let r = Rect::from_two_pos(rect.min, rect.max);
                painter.rect_stroke(
                    r,
                    Rounding::same(2.0),
                    Stroke::new(*width, *color),
                );
            }
            AnnotationItem::Line {
                start,
                end,
                color,
                width,
            } => {
                painter.line_segment([*start, *end], Stroke::new(*width, *color));
            }
            AnnotationItem::Arrow {
                start,
                end,
                color,
                width,
            } => {
                painter.line_segment([*start, *end], Stroke::new(*width, *color));
                let dir = *end - *start;
                let len = dir.length();
                if len > 4.0 {
                    let u = dir / len;
                    let head_len = (width * 4.2).max(12.0);
                    let perp = egui::vec2(-u.y, u.x);
                    let p1 = *end - u * head_len + perp * (head_len * 0.45);
                    let p2 = *end - u * head_len - perp * (head_len * 0.45);
                    painter.line_segment([*end, p1], Stroke::new(*width, *color));
                    painter.line_segment([*end, p2], Stroke::new(*width, *color));
                }
            }
            AnnotationItem::Pen {
                points,
                color,
                width,
            } => {
                if points.len() == 1 {
                    painter.circle_filled(points[0], (*width * 0.5).max(1.0), *color);
                } else if points.len() >= 2 {
                    for w in points.windows(2) {
                        painter.line_segment([w[0], w[1]], Stroke::new(*width, *color));
                    }
                }
            }
            AnnotationItem::Mosaic { rect } => {
                let r = Rect::from_two_pos(rect.min, rect.max);
                let step = 12.0f32;
                let has_raw = !self.raw_rgba.is_empty()
                    && self.pixel_w > 0
                    && self.pixel_h > 0
                    && self.logical_w > 0.0
                    && self.logical_h > 0.0;
                let sx = (self.pixel_w as f32 / self.logical_w.max(1.0)).max(0.01);
                let sy = (self.pixel_h as f32 / self.logical_h.max(1.0)).max(0.01);

                let mut y = r.min.y;
                let mut row = 0usize;
                while y < r.max.y {
                    let y_next = (y + step).min(r.max.y);
                    let mut x = r.min.x;
                    let mut col = 0usize;
                    while x < r.max.x {
                        let x_next = (x + step).min(r.max.x);
                        let cell = Rect::from_min_max(egui::pos2(x, y), egui::pos2(x_next, y_next));
                        let shade = if has_raw {
                            let px0 = ((x * sx).floor() as isize)
                                .clamp(0, self.pixel_w as isize - 1)
                                as usize;
                            let py0 = ((y * sy).floor() as isize)
                                .clamp(0, self.pixel_h as isize - 1)
                                as usize;
                            let px1 = ((x_next * sx).ceil() as isize)
                                .clamp((px0 + 1) as isize, self.pixel_w as isize)
                                as usize;
                            let py1 = ((y_next * sy).ceil() as isize)
                                .clamp((py0 + 1) as isize, self.pixel_h as isize)
                                as usize;
                            let mut sr = 0u64;
                            let mut sg = 0u64;
                            let mut sb = 0u64;
                            let mut cnt = 0u64;
                            let mut py = py0;
                            while py < py1 {
                                let mut px = px0;
                                while px < px1 {
                                    let idx = (py * self.pixel_w + px) * 4;
                                    sr += self.raw_rgba[idx] as u64;
                                    sg += self.raw_rgba[idx + 1] as u64;
                                    sb += self.raw_rgba[idx + 2] as u64;
                                    cnt += 1;
                                    px += 2;
                                }
                                py += 2;
                            }
                            if cnt > 0 {
                                Color32::from_rgb(
                                    (sr / cnt) as u8,
                                    (sg / cnt) as u8,
                                    (sb / cnt) as u8,
                                )
                            } else {
                                Color32::from_rgb(51, 65, 85)
                            }
                        } else if (row + col) % 2 == 0 {
                            Color32::from_rgba_unmultiplied(30, 41, 59, 215)
                        } else {
                            Color32::from_rgba_unmultiplied(71, 85, 105, 215)
                        };
                        painter.rect_filled(cell, Rounding::ZERO, shade);
                        x += step;
                        col += 1;
                    }
                    y += step;
                    row += 1;
                }
            }
            AnnotationItem::Text {
                pos,
                text,
                color,
                size,
            } => {
                painter.text(
                    *pos,
                    egui::Align2::LEFT_TOP,
                    text,
                    FontId::proportional(*size),
                    *color,
                );
            }
        }
    }

    fn sample_color_at_pos(&self, pos: Pos2) -> Option<core_display::SampledColor> {
        if self.pixel_w == 0 || self.pixel_h == 0 || self.raw_rgba.is_empty() {
            return None;
        }
        let sx = (self.pixel_w as f32 / self.logical_w.max(1.0)).max(0.01);
        let sy = (self.pixel_h as f32 / self.logical_h.max(1.0)).max(0.01);
        let px = ((pos.x * sx).floor() as isize).clamp(0, self.pixel_w as isize - 1) as usize;
        let py = ((pos.y * sy).floor() as isize).clamp(0, self.pixel_h as isize - 1) as usize;
        core_display::sample_rgba_pixel(&self.raw_rgba, self.pixel_w, self.pixel_h, px, py)
    }

    fn render_eyedropper_loupe(
        &self,
        painter: &egui::Painter,
        screen_rect: Rect,
        pointer_pos: Option<Pos2>,
    ) {
        let Some(pos) = pointer_pos else {
            return;
        };
        let Some(sampled) = self.sample_color_at_pos(pos) else {
            return;
        };
        let sx = (self.pixel_w as f32 / self.logical_w.max(1.0)).max(0.01);
        let sy = (self.pixel_h as f32 / self.logical_h.max(1.0)).max(0.01);
        let cpx = ((pos.x * sx).floor() as isize).clamp(0, self.pixel_w as isize - 1);
        let cpy = ((pos.y * sy).floor() as isize).clamp(0, self.pixel_h as isize - 1);

        let grid_n = 7isize;
        let half = grid_n / 2;
        let cell = 11.0_f32;
        let grid_px = (grid_n as f32) * cell;
        let box_w = 186.0_f32;
        let box_h = grid_px + 66.0;
        let ox = if pos.x + 22.0 + box_w <= screen_rect.right() {
            pos.x + 22.0
        } else {
            (pos.x - 22.0 - box_w).max(screen_rect.left() + 8.0)
        };
        let oy = if pos.y + 22.0 + box_h <= screen_rect.bottom() {
            pos.y + 22.0
        } else {
            (pos.y - 22.0 - box_h).max(screen_rect.top() + 8.0)
        };
        let card = Rect::from_min_size(egui::pos2(ox, oy), egui::vec2(box_w, box_h));
        painter.rect_filled(
            card,
            Rounding::same(10.0),
            Color32::from_rgba_unmultiplied(15, 23, 42, 240),
        );
        painter.rect_stroke(
            card,
            Rounding::same(10.0),
            Stroke::new(1.2_f32, Color32::from_rgb(71, 85, 105)),
        );

        let grid_min = egui::pos2(card.center().x - grid_px * 0.5, card.top() + 10.0);
        for dy in -half..=half {
            for dx in -half..=half {
                let px = (cpx + dx).clamp(0, self.pixel_w as isize - 1) as usize;
                let py = (cpy + dy).clamp(0, self.pixel_h as isize - 1) as usize;
                let idx = (py * self.pixel_w + px) * 4;
                let col = if idx + 2 < self.raw_rgba.len() {
                    Color32::from_rgb(
                        self.raw_rgba[idx],
                        self.raw_rgba[idx + 1],
                        self.raw_rgba[idx + 2],
                    )
                } else {
                    Color32::BLACK
                };
                let r = Rect::from_min_size(
                    egui::pos2(
                        grid_min.x + ((dx + half) as f32) * cell,
                        grid_min.y + ((dy + half) as f32) * cell,
                    ),
                    egui::vec2(cell, cell),
                );
                painter.rect_filled(r, Rounding::ZERO, col);
                if dx == 0 && dy == 0 {
                    painter.rect_stroke(r, Rounding::ZERO, Stroke::new(1.8_f32, Color32::WHITE));
                }
            }
        }

        let info_y = grid_min.y + grid_px + 8.0;
        let swatch = Rect::from_min_size(egui::pos2(card.left() + 12.0, info_y), egui::vec2(26.0, 26.0));
        painter.rect_filled(
            swatch,
            Rounding::same(6.0),
            Color32::from_rgb(sampled.r, sampled.g, sampled.b),
        );
        painter.rect_stroke(swatch, Rounding::same(6.0), Stroke::new(1.0_f32, Color32::WHITE));

        painter.text(
            egui::pos2(swatch.right() + 8.0, info_y + 1.0),
            egui::Align2::LEFT_TOP,
            &sampled.hex,
            FontId::proportional(13.0),
            Color32::WHITE,
        );
        painter.text(
            egui::pos2(swatch.right() + 8.0, info_y + 16.0),
            egui::Align2::LEFT_TOP,
            &sampled.rgb,
            FontId::proportional(10.5),
            Color32::from_rgb(148, 163, 184),
        );
        painter.text(
            egui::pos2(card.center().x, card.bottom() - 9.0),
            egui::Align2::CENTER_BOTTOM,
            t("screenshot.click_hex_right_click_rgb"),
            FontId::proportional(9.5),
            Color32::from_rgb(148, 163, 184),
        );
    }

    fn crop_raw_png(&self, sel: Rect) -> Option<Vec<u8>> {
        if self.pixel_w == 0 || self.pixel_h == 0 || self.raw_rgba.is_empty() {
            return None;
        }
        let sx = (self.pixel_w as f32 / self.logical_w.max(1.0)).max(0.01);
        let sy = (self.pixel_h as f32 / self.logical_h.max(1.0)).max(0.01);
        let x0 = ((sel.min.x * sx).round() as isize).clamp(0, self.pixel_w as isize - 1) as usize;
        let y0 = ((sel.min.y * sy).round() as isize).clamp(0, self.pixel_h as isize - 1) as usize;
        let x1 = ((sel.max.x * sx).round() as isize).clamp((x0 + 1) as isize, self.pixel_w as isize)
            as usize;
        let y1 = ((sel.max.y * sy).round() as isize).clamp((y0 + 1) as isize, self.pixel_h as isize)
            as usize;
        let cw = x1 - x0;
        let ch = y1 - y0;
        let mut cropped = vec![0u8; cw * ch * 4];
        for row in 0..ch {
            let src_off = ((y0 + row) * self.pixel_w + x0) * 4;
            let dst_off = row * cw * 4;
            cropped[dst_off..dst_off + cw * 4]
                .copy_from_slice(&self.raw_rgba[src_off..src_off + cw * 4]);
        }
        encode_rgba8_to_png(cw, ch, &cropped)
    }

    fn run_ocr_and_finish(&mut self, proxy: &EventLoopProxy<AppUserEvent>) {
        self.commit_active_text_input();
        let Some(sel) = self.selection else {
            let _ = proxy.send_event(AppUserEvent::HideScreenshotOverlay);
            return;
        };
        let png_bytes = self.crop_raw_png(sel);
        self.clear_selection();
        let _ = proxy.send_event(AppUserEvent::HideScreenshotOverlay);

        let proxy_bg = proxy.clone();
        std::thread::spawn(move || {
            let Some(bytes) = png_bytes else {
                let _ = proxy_bg.send_event(AppUserEvent::NotifyUser {
                    title: t("screenshot.ocr_failed").to_string(),
                    body: t("screenshot.failed_crop_region").to_string(),
                });
                return;
            };
            match core_display::recognize_text_from_png(&bytes) {
                Ok(text) => {
                    let _ = core_clipboard::copy_text_to_clipboard(&text);
                    let preview: String = text.replace('\n', " ").chars().take(70).collect();
                    let _ = proxy_bg.send_event(AppUserEvent::NotifyUser {
                        title: t("screenshot.ocr_copied_clipboard").to_string(),
                        body: preview,
                    });
                }
                Err(err) => {
                    let _ = proxy_bg.send_event(AppUserEvent::NotifyUser {
                        title: t("screenshot.ocr_result").to_string(),
                        body: err,
                    });
                }
            }
        });
    }

    fn start_live_translate(&mut self, ctx: &egui::Context, target_lang: &str) {
        self.start_live_translate_with_mode(ctx, target_lang, false);
    }

    fn start_live_translate_auto(&mut self, ctx: &egui::Context, target_lang: &str) {
        self.start_live_translate_with_mode(ctx, target_lang, true);
    }

    fn start_live_translate_with_mode(
        &mut self,
        ctx: &egui::Context,
        target_lang: &str,
        auto_triggered: bool,
    ) {
        self.commit_active_text_input();
        let Some(sel) = self.selection else {
            return;
        };
        let target = if target_lang.trim().is_empty() {
            "vi".to_string()
        } else {
            target_lang.to_string()
        };
        let cache_key = (target.clone(), self.translate_merge_sentences);
        if let Some(cached_res) = self
            .translate_result_cache
            .lock()
            .unwrap()
            .get(&cache_key)
            .cloned()
        {
            if auto_triggered
                && (core_display::normalize_lang_code(&cached_res.source_lang)
                    == core_display::normalize_lang_code(&target)
                    || cached_res.engine == "direct")
            {
                return;
            }
            self.translate_seq.fetch_add(1, Ordering::SeqCst);
            self.translate_auto_reveal_seq.store(0, Ordering::SeqCst);
            self.translate_active = true;
            self.translate_target_lang = target;
            *self.translate_job.lock().unwrap() = Some(TranslateJobState::Ready(cached_res));
            ctx.request_repaint();
            return;
        }
        let my_seq = self.translate_seq.fetch_add(1, Ordering::SeqCst) + 1;
        self.translate_auto_reveal_seq.store(0, Ordering::SeqCst);
        let cached_opt = self.cached_ocr_blocks.lock().unwrap().clone();
        let png_bytes_opt = if cached_opt.is_none() {
            let b = self.crop_raw_png(sel);
            if b.is_none() {
                return;
            }
            b
        } else {
            None
        };

        self.translate_target_lang = target.clone();
        if !auto_triggered {
            self.translate_active = true;
            *self.translate_job.lock().unwrap() = Some(TranslateJobState::Loading {
                done: 0,
                total: 0,
                partial: None,
            });
        }

        let slot = self.translate_job.clone();
        let ocr_cache = self.cached_ocr_blocks.clone();
        let result_cache = self.translate_result_cache.clone();
        let seq_arc = self.translate_seq.clone();
        let auto_reveal_seq = self.translate_auto_reveal_seq.clone();
        let merge_sentences = self.translate_merge_sentences;
        let ctx_bg = ctx.clone();
        let proxy_bg = self.repaint_proxy.clone();
        let wake_ui = move || {
            ctx_bg.request_repaint();
            if let Some(ref p) = proxy_bg {
                let _ = p.send_event(AppUserEvent::RequestScreenshotRedraw);
            }
        };

        std::thread::spawn(move || {
            let blocks = if let Some(b) = cached_opt {
                b
            } else if let Some(png_bytes) = png_bytes_opt {
                match core_display::recognize_text_blocks_from_png(&png_bytes) {
                    Ok(b) => {
                        if seq_arc.load(Ordering::SeqCst) == my_seq {
                            *ocr_cache.lock().unwrap() = Some(b.clone());
                        }
                        b
                    }
                    Err(err) => {
                        if !auto_triggered && seq_arc.load(Ordering::SeqCst) == my_seq {
                            *slot.lock().unwrap() = Some(TranslateJobState::Failed(
                                core_display::TranslationFailure::OcrFailed(err),
                            ));
                            wake_ui();
                        }
                        return;
                    }
                }
            } else {
                return;
            };

            if seq_arc.load(Ordering::SeqCst) != my_seq {
                return;
            }

            if auto_triggered {
                if !core_display::should_auto_translate_blocks(&blocks, &target) {
                    return;
                }
                if seq_arc.load(Ordering::SeqCst) != my_seq {
                    return;
                }
                *slot.lock().unwrap() = Some(TranslateJobState::Loading {
                    done: 0,
                    total: blocks.len(),
                    partial: None,
                });
                auto_reveal_seq.store(my_seq, Ordering::SeqCst);
                wake_ui();
            }

            let res = core_display::translate_blocks_chunked(
                blocks,
                &target,
                merge_sentences,
                4,
                || seq_arc.load(Ordering::SeqCst) != my_seq,
                |partial, done, total| {
                    if seq_arc.load(Ordering::SeqCst) == my_seq {
                        *slot.lock().unwrap() = Some(TranslateJobState::Loading {
                            done,
                            total,
                            partial: Some(partial),
                        });
                        wake_ui();
                    }
                },
            );

            if seq_arc.load(Ordering::SeqCst) != my_seq {
                return;
            }

            match res {
                Ok(final_res) => {
                    result_cache
                        .lock()
                        .unwrap()
                        .insert((target.clone(), merge_sentences), final_res.clone());
                    *slot.lock().unwrap() = Some(TranslateJobState::Ready(final_res));
                    wake_ui();
                }
                Err(core_display::TranslationFailure::RuntimeError(ref e)) if e == "cancelled" => {}
                Err(err) => {
                    *slot.lock().unwrap() = Some(TranslateJobState::Failed(err));
                    wake_ui();
                }
            }
        });
    }

    fn resolve_non_overlapping_rects(rects: &mut [Rect], screen_bottom: f32) {
        let mut order: Vec<usize> = (0..rects.len()).collect();
        order.sort_by(|&a, &b| {
            rects[a]
                .min
                .y
                .partial_cmp(&rects[b].min.y)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    rects[a]
                        .min
                        .x
                        .partial_cmp(&rects[b].min.x)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });

        let mut placed: Vec<Rect> = Vec::with_capacity(order.len());
        let gap = 2.0_f32;
        for idx in order {
            let mut r = rects[idx];
            loop {
                let mut bumped = false;
                for prev in &placed {
                    let h_overlap = r.min.x < prev.max.x - 1.0 && r.max.x > prev.min.x + 1.0;
                    let v_overlap = r.min.y < prev.max.y + gap && r.max.y > prev.min.y;
                    if h_overlap && v_overlap {
                        let shift = (prev.max.y + gap) - r.min.y;
                        if shift > 0.0 {
                            r = r.translate(egui::vec2(0.0, shift));
                            bumped = true;
                        }
                    }
                }
                if !bumped {
                    break;
                }
            }
            if r.max.y > screen_bottom - 4.0 && r.min.y > screen_bottom - 4.0 {
                // Clamp extreme offscreen overflow cleanly at screen bottom while keeping stack order
                let h = r.height();
                r = Rect::from_min_size(
                    egui::pos2(r.min.x, (screen_bottom - h - 4.0).max(4.0)),
                    egui::vec2(r.width(), h),
                );
            }
            rects[idx] = r;
            placed.push(r);
        }
    }

    fn compact_lang_tag(code: &str) -> String {
        match code {
            "zh-Hans" => "ZH-S".to_string(),
            "zh-Hant" => "ZH-T".to_string(),
            other => other.to_ascii_uppercase(),
        }
    }

    fn compute_live_translate_overlays(
        &self,
        ctx: &egui::Context,
        screen_rect: Rect,
        sel: Rect,
        res: &core_display::LiveTranslationResult,
    ) -> Vec<(RenderedTranslateOverlay, std::sync::Arc<egui::Galley>)> {
        crate::gpu_ui::ensure_cjk_font_if_needed(ctx, &res.full_translated);
        let pad_x = 4.0_f32;
        let pad_y = 2.0_f32;
        let min_font = (8.0_f32 * self.translate_font_scale).clamp(7.0, 11.0);
        let raw_items: Vec<(usize, &core_display::TranslatedBlock, f32, f32, f32, f32)> = res
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                let tr = b.translated.trim();
                !tr.is_empty() && !(res.source_lang != res.target_lang && tr == b.original.trim())
            })
            .map(|(i, b)| {
                let bx = sel.min.x + b.x * sel.width();
                let by = sel.min.y + b.y * sel.height();
                let bw = (b.w * sel.width()).max(36.0).min(sel.width() - 4.0);
                let bh = (b.h * sel.height()).max(12.0);
                (i, b, bx, by, bw, bh)
            })
            .collect();

        let mut item_meta: Vec<(usize, f32)> = Vec::with_capacity(raw_items.len());
        let mut rects: Vec<Rect> = Vec::with_capacity(raw_items.len());
        let mut galleys = Vec::with_capacity(raw_items.len());

        for &(orig_idx, blk, bx, by, bw, bh) in &raw_items {
            // Find horizontal limit before hitting a right-hand sibling block in the same vertical band
            let mut right_limit = sel.max.x - 4.0;
            for &(_, _, obx, oby, _, obh) in &raw_items {
                let same_band = !(oby + obh < by || oby > by + bh);
                if same_band && obx > bx + 8.0 {
                    right_limit = right_limit.min(obx - 4.0);
                }
            }
            let max_w = (right_limit - bx).max(bw).min(sel.width() - 4.0);

            let mut font_sz = (13.5_f32.min((bh * 0.78).max(9.0)) * self.translate_font_scale)
                .clamp(min_font, 18.0);
            let mut wrap_w = (bw - pad_x * 2.0).max(28.0);
            let mut best_galley = ctx.fonts(|f| {
                f.layout(
                    blk.translated.clone(),
                    FontId::proportional(font_sz),
                    Color32::WHITE,
                    wrap_w,
                )
            });

            // 1. Shrink font gradually until the translated block fits inside `bh`
            while best_galley.size().y + pad_y * 2.0 > bh + 2.0 && font_sz > min_font + 0.1 {
                font_sz = (font_sz - 0.75).max(min_font);
                best_galley = ctx.fonts(|f| {
                    f.layout(
                        blk.translated.clone(),
                        FontId::proportional(font_sz),
                        Color32::WHITE,
                        wrap_w,
                    )
                });
            }

            // 2. If still taller than `bh` at min font, widen wrap width into available whitespace up to `max_w`
            if best_galley.size().y + pad_y * 2.0 > bh + 2.0 && max_w > bw + 6.0 {
                wrap_w = (max_w - pad_x * 2.0).max(wrap_w);
                best_galley = ctx.fonts(|f| {
                    f.layout(
                        blk.translated.clone(),
                        FontId::proportional(font_sz),
                        Color32::WHITE,
                        wrap_w,
                    )
                });
            }

            let box_w = (best_galley.size().x + pad_x * 2.0)
                .max(bw.min(max_w))
                .min(max_w);
            let box_h = (best_galley.size().y + pad_y * 2.0).max(bh);
            let px = bx
                .min((sel.max.x - box_w - 2.0).max(sel.min.x + 2.0))
                .max(sel.min.x + 2.0);
            rects.push(Rect::from_min_size(
                egui::pos2(px, by),
                egui::vec2(box_w, box_h),
            ));
            item_meta.push((orig_idx, font_sz));
            galleys.push(best_galley);
        }

        Self::resolve_non_overlapping_rects(&mut rects, screen_rect.bottom());

        item_meta
            .into_iter()
            .zip(rects.into_iter())
            .zip(galleys.into_iter())
            .map(|(((orig_idx, font_sz), rect), galley)| {
                let mut lines: Vec<String> = galley
                    .rows
                    .iter()
                    .map(|r| r.glyphs.iter().map(|g| g.chr).collect::<String>())
                    .filter(|s| !s.is_empty())
                    .collect();
                if lines.is_empty() {
                    if let Some((_, blk, _, _, _, _)) =
                        raw_items.iter().find(|x| x.0 == orig_idx)
                    {
                        lines.push(blk.translated.clone());
                    }
                }
                (
                    RenderedTranslateOverlay {
                        orig_idx,
                        rect,
                        font_sz,
                        lines,
                    },
                    galley,
                )
            })
            .collect()
    }

    fn paint_live_translate_blocks(
        &self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        screen_rect: Rect,
        sel: Rect,
        res: &core_display::LiveTranslationResult,
        pointer_pos: Option<Pos2>,
    ) -> Vec<(usize, Rect)> {
        let pad_x = 4.0_f32;
        let pad_y = 2.0_f32;
        let overlays = self.compute_live_translate_overlays(ctx, screen_rect, sel, res);
        let clip_rect = sel.union(Rect::from_min_max(
            sel.min,
            egui::pos2(
                sel.max.x,
                overlays
                    .iter()
                    .map(|(ov, _)| ov.rect.max.y + 4.0)
                    .fold(sel.max.y, f32::max)
                    .min(screen_rect.bottom()),
            ),
        ));
        let clip_painter = painter.with_clip_rect(clip_rect);
        let mut hit_rects: Vec<(usize, Rect)> = Vec::with_capacity(overlays.len());
        for (ov, galley) in overlays {
            let orig_idx = ov.orig_idx;
            let rect = ov.rect;
            let is_hidden = self.translate_hidden_blocks.contains(&orig_idx);
            let is_hovered = pointer_pos.is_some_and(|p| rect.contains(p));
            if is_hidden {
                if is_hovered {
                    clip_painter.rect_filled(
                        rect,
                        Rounding::same(4.0),
                        Color32::from_rgba_unmultiplied(59, 130, 246, 28),
                    );
                }
                clip_painter.rect_stroke(
                    rect,
                    Rounding::same(4.0),
                    Stroke::new(
                        if is_hovered { 1.3_f32 } else { 1.0_f32 },
                        if is_hovered {
                            Color32::from_rgba_unmultiplied(96, 165, 250, 225)
                        } else {
                            Color32::from_rgba_unmultiplied(59, 130, 246, 115)
                        },
                    ),
                );
            } else {
                clip_painter.rect_filled(
                    rect,
                    Rounding::same(4.0),
                    Color32::from_rgba_unmultiplied(15, 23, 42, 236),
                );
                clip_painter.rect_stroke(
                    rect,
                    Rounding::same(4.0),
                    Stroke::new(
                        if is_hovered { 1.3_f32 } else { 0.8_f32 },
                        if is_hovered {
                            Color32::from_rgba_unmultiplied(96, 165, 250, 245)
                        } else {
                            Color32::from_rgba_unmultiplied(59, 130, 246, 175)
                        },
                    ),
                );
                clip_painter.galley(
                    egui::pos2(rect.min.x + pad_x, rect.min.y + pad_y),
                    galley,
                    Color32::WHITE,
                );
            }
            hit_rects.push((orig_idx, rect));
        }
        hit_rects
    }

    fn render_live_translate_foreground_area(
        &mut self,
        ctx: &egui::Context,
        screen_rect: Rect,
        sel: Rect,
        proxy: &EventLoopProxy<AppUserEvent>,
    ) -> (Option<Rect>, bool) {
        let job_snap = self.translate_job.lock().unwrap().clone();
        let Some(state) = job_snap else {
            return (None, false);
        };

        // Place card cleanly above selection top-right (2 compact rows when Ready)
        let card_w = (if matches!(state, TranslateJobState::Loading { .. }) && self.translate_overlay_mode {
            290.0_f32
        } else {
            548.0_f32
        })
        .min((screen_rect.width() - 24.0).max(260.0));

        let px = (sel.right().min(screen_rect.right() - 12.0) - card_w).max(screen_rect.left() + 12.0);
        let py = if sel.top() >= 98.0 {
            (sel.top() - 92.0).max(screen_rect.top() + 8.0)
        } else if !self.translate_overlay_mode {
            (sel.top() + 34.0).min((screen_rect.bottom() - 240.0).max(screen_rect.top() + 8.0))
        } else {
            (sel.top() + 32.0).min((screen_rect.bottom() - 110.0).max(screen_rect.top() + 8.0))
        };

        let mut interacted = false;
        let mut switch_target: Option<String> = None;
        let mut copy_text: Option<String> = None;
        let mut copy_translated_image: Option<core_display::LiveTranslationResult> = None;
        let mut open_lang_settings = false;
        let mut open_addon_settings = false;
        let mut disable_feature = false;
        let mut close_translate = false;
        let mut toggle_mode = false;
        let mut toggle_merge_sentences = false;
        let mut show_all_lines = false;
        let mut font_delta = 0.0_f32;

        let area_resp = egui::Area::new(egui::Id::new(("screenshot_translate_bar", self.slot_idx)))
            .fixed_pos(egui::pos2(px, py))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let p = palette();
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(15, 23, 42, 245))
                    .stroke(Stroke::new(1.2_f32, Color32::from_rgb(59, 130, 246)))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(Margin::symmetric(10.0, 7.0))
                    .show(ui, |ui| {
                        ui.set_max_width(card_w - 20.0);
                        match &state {
                            TranslateJobState::Loading { done, total, partial } => {
                                ui.horizontal(|ui| {
                                    let status = if *total > 0 {
                                        crate::i18n::tf(
                                            "screenshot.translating_progress",
                                            &[
                                                ("done", &done.to_string()),
                                                ("total", &total.to_string()),
                                            ],
                                        )
                                    } else {
                                        t("screenshot.recognizing_text")
                                        .to_string()
                                    };
                                    ui.label(
                                        egui::RichText::new(status)
                                            .size(12.0)
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                    let x_btn = danger_button(ui, "✕");
                                    if x_btn.hovered() || x_btn.clicked() {
                                        interacted = true;
                                    }
                                    if x_btn.clicked() {
                                        close_translate = true;
                                    }
                                });
                                if !self.translate_overlay_mode {
                                    if let Some(res) = partial {
                                        if !res.full_translated.trim().is_empty() {
                                            crate::gpu_ui::ensure_cjk_font_if_needed(ctx, &res.full_translated);
                                            ui.add_space(6.0);
                                            egui::ScrollArea::vertical()
                                                .max_height(210.0)
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        egui::RichText::new(&res.full_translated)
                                                            .size(13.0)
                                                            .color(Color32::WHITE),
                                                    );
                                                });
                                        }
                                    }
                                }
                            }
                            TranslateJobState::Ready(res) => {
                                crate::gpu_ui::ensure_cjk_font_if_needed(ctx, &res.full_translated);
                                crate::gpu_ui::ensure_cjk_font_if_needed(ctx, &res.full_original);

                                // Row 1: Detected pair pill + segmented target language selector + Close button
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    egui::Frame::none()
                                        .fill(Color32::from_rgba_unmultiplied(59, 130, 246, 36))
                                        .rounding(Rounding::same(6.0))
                                        .inner_margin(Margin::symmetric(7.0, 3.0))
                                        .show(ui, |ui| {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "🌐 {} → {}",
                                                    Self::compact_lang_tag(&res.source_lang),
                                                    Self::compact_lang_tag(&res.target_lang)
                                                ))
                                                .size(11.5)
                                                .strong()
                                                .color(Color32::from_rgb(147, 197, 253)),
                                            );
                                        });

                                    egui::Frame::none()
                                        .fill(Color32::from_rgba_unmultiplied(30, 41, 59, 215))
                                        .stroke(Stroke::new(
                                            0.8_f32,
                                            Color32::from_rgba_unmultiplied(148, 163, 184, 48),
                                        ))
                                        .rounding(Rounding::same(7.0))
                                        .inner_margin(Margin::symmetric(3.0, 2.0))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                for (code, lbl, tip) in [
                                                    ("vi", "VI", "Tiếng Việt"),
                                                    ("en", "EN", "English"),
                                                    ("ja", "JA", "Tiếng Nhật (ja)"),
                                                    ("zh-Hans", "ZH-S", "Trung Giản thể (zh-Hans)"),
                                                    ("zh-Hant", "ZH-T", "Trung Phồn thể (zh-Hant)"),
                                                ] {
                                                    let active_lang = self.translate_target_lang == code;
                                                    let btn = if active_lang {
                                                        primary_button(ui, lbl)
                                                    } else {
                                                        secondary_button(ui, lbl)
                                                    }
                                                    .on_hover_text(tip);
                                                    if btn.hovered() || btn.clicked() {
                                                        interacted = true;
                                                    }
                                                    if btn.clicked() && !active_lang {
                                                        switch_target = Some(code.to_string());
                                                    }
                                                }
                                            });
                                        });

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let x_btn = danger_button(ui, "✕").on_hover_text(t("screenshot.hide_live_translation_keeps_session"));
                                            if x_btn.hovered() || x_btn.clicked() {
                                                interacted = true;
                                            }
                                            if x_btn.clicked() {
                                                close_translate = true;
                                            }
                                        },
                                    );
                                });

                                // Subtle horizontal hairline divider
                                ui.add_space(5.0);
                                let div_rect = ui.allocate_space(egui::vec2(ui.available_width(), 1.0)).1;
                                ui.painter().line_segment(
                                    [div_rect.left_center(), div_rect.right_center()],
                                    Stroke::new(
                                        1.0_f32,
                                        Color32::from_rgba_unmultiplied(148, 163, 184, 38),
                                    ),
                                );
                                ui.add_space(5.0);

                                // Row 2: View controls (left) & Copy Text / Copy Translated Image actions (right)
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                                    let merge_lbl = t("screenshot.merge");
                                    let merge_btn = if self.translate_merge_sentences {
                                        primary_button(ui, merge_lbl)
                                    } else {
                                        secondary_button(ui, merge_lbl)
                                    }
                                    .on_hover_text(t("screenshot.merge_wrapped_lines_full_sentences"));
                                    if merge_btn.hovered() || merge_btn.clicked() {
                                        interacted = true;
                                    }
                                    if merge_btn.clicked() {
                                        toggle_merge_sentences = true;
                                    }
                                    if self.translate_overlay_mode {
                                        let minus_btn = secondary_button(ui, "A-").on_hover_text(t("screenshot.decrease_place_font_size"));
                                        if minus_btn.hovered() || minus_btn.clicked() {
                                            interacted = true;
                                        }
                                        if minus_btn.clicked() {
                                            font_delta = -0.1_f32;
                                        }
                                        let plus_btn = secondary_button(ui, "A+").on_hover_text(t("screenshot.increase_place_font_size"));
                                        if plus_btn.hovered() || plus_btn.clicked() {
                                            interacted = true;
                                        }
                                        if plus_btn.clicked() {
                                            font_delta = 0.1_f32;
                                        }
                                        if !self.translate_hidden_blocks.is_empty() {
                                            let show_btn =
                                                secondary_button(ui, t("screenshot.show_all"))
                                                    .on_hover_text(t("screenshot.restore_all_toggled_off_translated"));
                                            if show_btn.hovered() || show_btn.clicked() {
                                                interacted = true;
                                            }
                                            if show_btn.clicked() {
                                                show_all_lines = true;
                                            }
                                        }
                                    }
                                    let mode_lbl = if self.translate_overlay_mode {
                                        t("screenshot.panel")
                                    } else {
                                        t("screenshot.place")
                                    };
                                    let mode_btn = secondary_button(ui, mode_lbl).on_hover_text(t("screenshot.switch_between_place_overlay_readable"));
                                    if mode_btn.hovered() || mode_btn.clicked() {
                                        interacted = true;
                                    }
                                    if mode_btn.clicked() {
                                        toggle_mode = true;
                                    }

                                    ui.separator();

                                    let cp_btn = secondary_button(ui, t("screenshot.copy_text"))
                                        .on_hover_text(t("screenshot.copy_translated_text_clipboard"));
                                    if cp_btn.hovered() || cp_btn.clicked() {
                                        interacted = true;
                                    }
                                    if cp_btn.clicked() {
                                        copy_text = Some(res.full_translated.clone());
                                    }
                                    let cp_img_btn = primary_button(
                                        ui,
                                        t("screenshot.copy_image"),
                                    )
                                    .on_hover_text(t("screenshot.render_current_translated_overlay_boxes"));
                                    if cp_img_btn.hovered() || cp_img_btn.clicked() {
                                        interacted = true;
                                    }
                                    if cp_img_btn.clicked() {
                                        copy_translated_image = Some(res.clone());
                                    }
                                });
                                if !self.translate_overlay_mode {
                                    ui.add_space(6.0);
                                    egui::ScrollArea::vertical()
                                        .max_height(210.0)
                                        .show(ui, |ui| {
                                            ui.label(
                                                egui::RichText::new(&res.full_translated)
                                                    .size(13.0)
                                                    .color(Color32::WHITE),
                                            );
                                            if !res.full_original.is_empty()
                                                && res.full_original != res.full_translated
                                            {
                                                ui.add_space(5.0);
                                                ui.label(
                                                    egui::RichText::new(&res.full_original)
                                                        .size(11.0)
                                                        .color(Color32::from_rgb(148, 163, 184)),
                                                );
                                            }
                                        });
                                }
                            }
                            TranslateJobState::Failed(err) => {
                                let msg = match err {
                                    core_display::TranslationFailure::NeedsAppleLanguagePack {
                                        source_lang,
                                        target_lang,
                                    } => format!(
                                        "{} ({} → {})",
                                        t("screenshot.apple_offline_language_pack_not"),
                                        source_lang.to_ascii_uppercase(),
                                        target_lang.to_ascii_uppercase()
                                    ),
                                    core_display::TranslationFailure::UnsupportedMacOs {
                                        macos_major,
                                        detail,
                                    } => format!(
                                        "{} (macOS {}): {}",
                                        t("screenshot.requires_macos_26_plus_optional"),
                                        macos_major,
                                        detail
                                    ),
                                    core_display::TranslationFailure::OcrFailed(e)
                                    | core_display::TranslationFailure::RuntimeError(e) => e.clone(),
                                };
                                ui.label(
                                    egui::RichText::new(msg)
                                        .size(11.5)
                                        .color(p.warning),
                                );
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    if matches!(
                                        err,
                                        core_display::TranslationFailure::NeedsAppleLanguagePack { .. }
                                    ) {
                                        let b = primary_button(
                                            ui,
                                            t("screenshot.language_settings"),
                                        );
                                        if b.hovered() || b.clicked() {
                                            interacted = true;
                                        }
                                        if b.clicked() {
                                            open_lang_settings = true;
                                        }
                                    } else if matches!(
                                        err,
                                        core_display::TranslationFailure::UnsupportedMacOs { .. }
                                    ) {
                                        let b = primary_button(
                                            ui,
                                            t("screenshot.open_add_settings"),
                                        );
                                        if b.hovered() || b.clicked() {
                                            interacted = true;
                                        }
                                        if b.clicked() {
                                            open_addon_settings = true;
                                        }
                                    }
                                    let skip_b = secondary_button(
                                        ui,
                                        t("common.skip_feature"),
                                    );
                                    if skip_b.hovered() || skip_b.clicked() {
                                        interacted = true;
                                    }
                                    if skip_b.clicked() {
                                        disable_feature = true;
                                    }
                                    let x_b = danger_button(ui, "✕");
                                    if x_b.hovered() || x_b.clicked() {
                                        interacted = true;
                                    }
                                    if x_b.clicked() {
                                        close_translate = true;
                                    }
                                });
                            }
                        }
                    });
            });

        let actual_rect = area_resp.response.rect;
        if area_resp.response.hovered() || area_resp.response.contains_pointer() {
            interacted = true;
        }

        if toggle_mode {
            self.translate_overlay_mode = !self.translate_overlay_mode;
            ctx.request_repaint();
        }
        if toggle_merge_sentences {
            self.translate_merge_sentences = !self.translate_merge_sentences;
            self.translate_hidden_blocks.clear();
            let tgt = self.translate_target_lang.clone();
            self.start_live_translate(ctx, &tgt);
        }
        if show_all_lines {
            self.translate_hidden_blocks.clear();
            ctx.request_repaint();
        }
        if font_delta.abs() > 0.01 {
            self.translate_font_scale = (self.translate_font_scale + font_delta).clamp(0.65, 1.35);
            ctx.request_repaint();
        }
        if let Some(new_tgt) = switch_target {
            let mut cfg = core_input::get_input_config();
            cfg.live_translate_target_lang = new_tgt.clone();
            let _ = core_input::update_input_config(cfg);
            self.start_live_translate(ctx, &new_tgt);
        }
        if let Some(txt) = copy_text {
            let preview: String = txt.replace('\n', " ").chars().take(70).collect();
            let proxy_bg = proxy.clone();
            std::thread::spawn(move || {
                let _ = core_clipboard::copy_text_to_clipboard(&txt);
                let _ = proxy_bg.send_event(AppUserEvent::NotifyUser {
                    title: t("screenshot.translation_copied").to_string(),
                    body: preview,
                });
            });
        }
        if let Some(tr_res) = copy_translated_image {
            let png_opt = self.rasterize_translated_png(ctx, screen_rect, sel, &tr_res);
            self.clear_selection();
            let _ = proxy.send_event(AppUserEvent::HideScreenshotOverlay);
            if let Some(bytes) = png_opt {
                let proxy_bg = proxy.clone();
                let body_msg = format!(
                    "{} → {}",
                    Self::compact_lang_tag(&tr_res.source_lang),
                    Self::compact_lang_tag(&tr_res.target_lang)
                );
                std::thread::spawn(move || {
                    let _ = core_clipboard::copy_png_bytes_to_clipboard(&bytes);
                    let _ = proxy_bg.send_event(AppUserEvent::NotifyUser {
                        title: t("screenshot.translated_image_copied").to_string(),
                        body: body_msg,
                    });
                });
            }
            return (Some(actual_rect), true);
        }
        if open_lang_settings {
            core_display::open_macos_translation_language_settings();
            let _ = proxy.send_event(AppUserEvent::HideScreenshotOverlay);
        }
        if open_addon_settings {
            let _ = proxy.send_event(AppUserEvent::HideScreenshotOverlay);
            let _ = proxy.send_event(AppUserEvent::OpenDashboardTab("settings".to_string()));
        }
        if disable_feature {
            let mut cfg = core_input::get_input_config();
            cfg.live_translate_enabled = false;
            let _ = core_input::update_input_config(cfg);
            self.clear_translate_state();
            ctx.request_repaint();
        }
        if close_translate {
            self.hide_translate_overlay();
            ctx.request_repaint();
        }

        (Some(actual_rect), interacted)
    }

    fn export_and_finish(
        &mut self,
        copy_to_clipboard: bool,
        ask_where_dialog: bool,
        proxy: &EventLoopProxy<AppUserEvent>,
    ) {
        self.commit_active_text_input();
        let Some(sel) = self.selection else {
            let _ = proxy.send_event(AppUserEvent::HideScreenshotOverlay);
            return;
        };

        // Fast path: full-screen unedited screenshot can reuse raw_png_bytes directly!
        let is_full = (sel.min.x.abs() < 1.5)
            && (sel.min.y.abs() < 1.5)
            && ((sel.width() - self.logical_w).abs() < 2.0)
            && ((sel.height() - self.logical_h).abs() < 2.0);

        let png_bytes = if is_full && self.annotations.is_empty() && !self.raw_png_bytes.is_empty()
        {
            Some(self.raw_png_bytes.clone())
        } else {
            self.rasterize_cropped_png(sel)
        };

        // CRITICAL: Dismiss the overlay IMMEDIATELY so the display is completely unlocked and responsive!
        self.clear_selection();
        let _ = proxy.send_event(AppUserEvent::HideScreenshotOverlay);

        if let Some(bytes) = png_bytes {
            std::thread::spawn(move || {
                if copy_to_clipboard {
                    let _ = core_clipboard::copy_png_bytes_to_clipboard(&bytes);
                } else {
                    let cfg = core_input::get_input_config();
                    let ask = ask_where_dialog || cfg.screenshot_ask_where_to_save;
                    let _ = core_clipboard::save_png_bytes_to_file(
                        &bytes,
                        Some(&cfg.screenshot_save_directory),
                        ask,
                    );
                }
            });
        }
    }

    /// Crop `self.raw_rgba` to `sel` at Retina pixel resolution, rasterize all annotations onto it,
    /// and encode to PNG via CoreGraphics `encode_rgba8_to_png`.
    fn rasterize_cropped_png(&self, sel: Rect) -> Option<Vec<u8>> {
        let (cropped, cw, ch, _, _) = self.rasterize_cropped_rgba(sel)?;
        encode_rgba8_to_png(cw, ch, &cropped)
    }

    /// Crop `self.raw_rgba` to `sel` at Retina pixel resolution and rasterize visible live-translation
    /// overlay boxes (`!self.translate_hidden_blocks.contains(&orig_idx)`) onto it as a shareable PNG.
    fn rasterize_translated_png(
        &self,
        ctx: &egui::Context,
        screen_rect: Rect,
        sel: Rect,
        res: &core_display::LiveTranslationResult,
    ) -> Option<Vec<u8>> {
        let overlays = self.compute_live_translate_overlays(ctx, screen_rect, sel, res);
        let mut export_sel = sel;
        for (ov, _) in &overlays {
            if !self.translate_hidden_blocks.contains(&ov.orig_idx) {
                export_sel.max.y = export_sel
                    .max
                    .y
                    .max((ov.rect.max.y + 4.0).min(screen_rect.bottom()));
            }
        }
        let (mut cropped, cw, ch, sx, sy) = self.rasterize_cropped_rgba(export_sel)?;
        let radius = (4.0 * sx).max(3.0);
        let pad_x = 4.0 * sx;
        let pad_y = 2.0 * sy;
        for (ov, _) in overlays {
            if self.translate_hidden_blocks.contains(&ov.orig_idx) {
                continue;
            }
            let rx = (ov.rect.min.x - export_sel.min.x) * sx;
            let ry = (ov.rect.min.y - export_sel.min.y) * sy;
            let rw = ov.rect.width() * sx;
            let rh = ov.rect.height() * sy;
            fill_rounded_rect_rgba8(
                &mut cropped,
                cw,
                ch,
                rx,
                ry,
                rw,
                rh,
                radius,
                [15, 23, 42, 238],
            );
            stroke_rounded_rect_rgba8(
                &mut cropped,
                cw,
                ch,
                rx,
                ry,
                rw,
                rh,
                radius,
                [59, 130, 246, 185],
            );
            let text_joined = ov.lines.join("\n");
            let font_px = (ov.font_sz * sy).max(10.0);
            let _ = draw_text_rgba8(
                &mut cropped,
                cw,
                ch,
                rx + pad_x,
                ry + pad_y,
                &text_joined,
                font_px,
                255,
                255,
                255,
                255,
            );
        }
        encode_rgba8_to_png(cw, ch, &cropped)
    }

    fn rasterize_cropped_rgba(&self, sel: Rect) -> Option<(Vec<u8>, usize, usize, f32, f32)> {
        if self.pixel_w == 0 || self.pixel_h == 0 || self.raw_rgba.is_empty() {
            return None;
        }
        let sx = (self.pixel_w as f32 / self.logical_w.max(1.0)).max(0.01);
        let sy = (self.pixel_h as f32 / self.logical_h.max(1.0)).max(0.01);

        let x0 = ((sel.min.x * sx).round() as isize).clamp(0, self.pixel_w as isize - 1) as usize;
        let y0 = ((sel.min.y * sy).round() as isize).clamp(0, self.pixel_h as isize - 1) as usize;
        let x1 = ((sel.max.x * sx).round() as isize).clamp((x0 + 1) as isize, self.pixel_w as isize)
            as usize;
        let y1 = ((sel.max.y * sy).round() as isize).clamp((y0 + 1) as isize, self.pixel_h as isize)
            as usize;

        let cw = x1 - x0;
        let ch = y1 - y0;
        let mut cropped = vec![0u8; cw * ch * 4];

        for row in 0..ch {
            let src_off = ((y0 + row) * self.pixel_w + x0) * 4;
            let dst_off = row * cw * 4;
            cropped[dst_off..dst_off + cw * 4]
                .copy_from_slice(&self.raw_rgba[src_off..src_off + cw * 4]);
        }

        // Rasterize annotations into `cropped`
        for item in &self.annotations {
            match item {
                AnnotationItem::Mosaic { rect } => {
                    let r = Rect::from_two_pos(rect.min, rect.max);
                    let mx0 = (((r.min.x - sel.min.x) * sx).round() as isize).clamp(0, cw as isize)
                        as usize;
                    let my0 = (((r.min.y - sel.min.y) * sy).round() as isize).clamp(0, ch as isize)
                        as usize;
                    let mx1 = (((r.max.x - sel.min.x) * sx).round() as isize).clamp(0, cw as isize)
                        as usize;
                    let my1 = (((r.max.y - sel.min.y) * sy).round() as isize).clamp(0, ch as isize)
                        as usize;
                    let block = ((12.0 * sx).round() as usize).max(6);
                    let mut by = my0;
                    while by < my1 {
                        let by_end = (by + block).min(my1);
                        let mut bx = mx0;
                        while bx < mx1 {
                            let bx_end = (bx + block).min(mx1);
                            let mut sr = 0u64;
                            let mut sg = 0u64;
                            let mut sb = 0u64;
                            let mut cnt = 0u64;
                            for py in by..by_end {
                                for px in bx..bx_end {
                                    let idx = (py * cw + px) * 4;
                                    sr += cropped[idx] as u64;
                                    sg += cropped[idx + 1] as u64;
                                    sb += cropped[idx + 2] as u64;
                                    cnt += 1;
                                }
                            }
                            if cnt > 0 {
                                let ar = (sr / cnt) as u8;
                                let ag = (sg / cnt) as u8;
                                let ab = (sb / cnt) as u8;
                                for py in by..by_end {
                                    for px in bx..bx_end {
                                        let idx = (py * cw + px) * 4;
                                        cropped[idx] = ar;
                                        cropped[idx + 1] = ag;
                                        cropped[idx + 2] = ab;
                                        cropped[idx + 3] = 255;
                                    }
                                }
                            }
                            bx += block;
                        }
                        by += block;
                    }
                }
                AnnotationItem::Rect { rect, color, width } => {
                    let r = Rect::from_two_pos(rect.min, rect.max);
                    let p_tl = egui::pos2((r.left() - sel.left()) * sx, (r.top() - sel.top()) * sy);
                    let p_tr =
                        egui::pos2((r.right() - sel.left()) * sx, (r.top() - sel.top()) * sy);
                    let p_br =
                        egui::pos2((r.right() - sel.left()) * sx, (r.bottom() - sel.top()) * sy);
                    let p_bl =
                        egui::pos2((r.left() - sel.left()) * sx, (r.bottom() - sel.top()) * sy);
                    let w_px = (*width * sx).max(2.0);
                    draw_thick_line(&mut cropped, cw, ch, p_tl, p_tr, *color, w_px);
                    draw_thick_line(&mut cropped, cw, ch, p_tr, p_br, *color, w_px);
                    draw_thick_line(&mut cropped, cw, ch, p_br, p_bl, *color, w_px);
                    draw_thick_line(&mut cropped, cw, ch, p_bl, p_tl, *color, w_px);
                }
                AnnotationItem::Line {
                    start,
                    end,
                    color,
                    width,
                } => {
                    let a = egui::pos2((start.x - sel.left()) * sx, (start.y - sel.top()) * sy);
                    let b = egui::pos2((end.x - sel.left()) * sx, (end.y - sel.top()) * sy);
                    draw_thick_line(&mut cropped, cw, ch, a, b, *color, (*width * sx).max(2.0));
                }
                AnnotationItem::Arrow {
                    start,
                    end,
                    color,
                    width,
                } => {
                    let a = egui::pos2((start.x - sel.left()) * sx, (start.y - sel.top()) * sy);
                    let b = egui::pos2((end.x - sel.left()) * sx, (end.y - sel.top()) * sy);
                    let w_px = (*width * sx).max(2.0);
                    draw_thick_line(&mut cropped, cw, ch, a, b, *color, w_px);
                    let dir = b - a;
                    let len = dir.length();
                    if len > 4.0 {
                        let u = dir / len;
                        let head_len = (*width * 4.2).max(12.0) * sx;
                        let perp = egui::vec2(-u.y, u.x);
                        let p1 = b - u * head_len + perp * (head_len * 0.45);
                        let p2 = b - u * head_len - perp * (head_len * 0.45);
                        draw_thick_line(&mut cropped, cw, ch, b, p1, *color, w_px);
                        draw_thick_line(&mut cropped, cw, ch, b, p2, *color, w_px);
                    }
                }
                AnnotationItem::Pen {
                    points,
                    color,
                    width,
                } => {
                    let w_px = (*width * sx).max(2.0);
                    if points.len() == 1 {
                        let p = egui::pos2(
                            (points[0].x - sel.left()) * sx,
                            (points[0].y - sel.top()) * sy,
                        );
                        draw_thick_line(&mut cropped, cw, ch, p, p, *color, w_px);
                    } else {
                        for pair in points.windows(2) {
                            let a = egui::pos2(
                                (pair[0].x - sel.left()) * sx,
                                (pair[0].y - sel.top()) * sy,
                            );
                            let b = egui::pos2(
                                (pair[1].x - sel.left()) * sx,
                                (pair[1].y - sel.top()) * sy,
                            );
                            draw_thick_line(&mut cropped, cw, ch, a, b, *color, w_px);
                        }
                    }
                }
                AnnotationItem::Text {
                    pos,
                    text,
                    color,
                    size,
                } => {
                    let tx = (pos.x - sel.left()) * sx;
                    let ty = (pos.y - sel.top()) * sy;
                    let font_px = (*size * sy).max(10.0);
                    let [cr, cg, cb, ca] = color.to_array();
                    let _ = draw_text_rgba8(
                        &mut cropped,
                        cw,
                        ch,
                        tx,
                        ty,
                        text,
                        font_px,
                        cr,
                        cg,
                        cb,
                        ca,
                    );
                }
            }
        }

        Some((cropped, cw, ch, sx, sy))
    }
}

fn blend_pixel_rgba8(rgba: &mut [u8], w: usize, h: usize, px: isize, py: isize, src: [u8; 4]) {
    if px < 0 || py < 0 || (px as usize) >= w || (py as usize) >= h || src[3] == 0 {
        return;
    }
    let idx = (py as usize * w + px as usize) * 4;
    let a = src[3] as u32;
    let inv = 255 - a;
    rgba[idx] = ((src[0] as u32 * a + rgba[idx] as u32 * inv) / 255) as u8;
    rgba[idx + 1] = ((src[1] as u32 * a + rgba[idx + 1] as u32 * inv) / 255) as u8;
    rgba[idx + 2] = ((src[2] as u32 * a + rgba[idx + 2] as u32 * inv) / 255) as u8;
    rgba[idx + 3] = rgba[idx + 3].max(src[3]);
}

#[allow(clippy::too_many_arguments)]
fn fill_rounded_rect_rgba8(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    rx: f32,
    ry: f32,
    rw: f32,
    rh: f32,
    radius: f32,
    color: [u8; 4],
) {
    if rw <= 0.0 || rh <= 0.0 {
        return;
    }
    let r = radius.min(rw * 0.5).min(rh * 0.5).max(0.0);
    let x0 = (rx.floor() as isize).max(0);
    let y0 = (ry.floor() as isize).max(0);
    let x1 = ((rx + rw).ceil() as isize).min(w as isize);
    let y1 = ((ry + rh).ceil() as isize).min(h as isize);
    let inner_x0 = rx + r;
    let inner_x1 = rx + rw - r;
    let inner_y0 = ry + r;
    let inner_y1 = ry + rh - r;
    let r_sq = r * r;

    for py in y0..y1 {
        let cy = py as f32 + 0.5;
        for px in x0..x1 {
            let cx = px as f32 + 0.5;
            let dx = if cx < inner_x0 {
                inner_x0 - cx
            } else if cx > inner_x1 {
                cx - inner_x1
            } else {
                0.0
            };
            let dy = if cy < inner_y0 {
                inner_y0 - cy
            } else if cy > inner_y1 {
                cy - inner_y1
            } else {
                0.0
            };
            if dx * dx + dy * dy <= r_sq {
                blend_pixel_rgba8(rgba, w, h, px, py, color);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_rounded_rect_rgba8(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    rx: f32,
    ry: f32,
    rw: f32,
    rh: f32,
    radius: f32,
    color: [u8; 4],
) {
    if rw <= 2.0 || rh <= 2.0 {
        return;
    }
    let r = radius.min(rw * 0.5).min(rh * 0.5).max(0.0);
    let r_outer_sq = r * r;
    let r_inner = (r - 1.2).max(0.0);
    let r_inner_sq = r_inner * r_inner;
    let x0 = (rx.floor() as isize).max(0);
    let y0 = (ry.floor() as isize).max(0);
    let x1 = ((rx + rw).ceil() as isize).min(w as isize);
    let y1 = ((ry + rh).ceil() as isize).min(h as isize);
    let inner_x0 = rx + r;
    let inner_x1 = rx + rw - r;
    let inner_y0 = ry + r;
    let inner_y1 = ry + rh - r;

    for py in y0..y1 {
        let cy = py as f32 + 0.5;
        for px in x0..x1 {
            let cx = px as f32 + 0.5;
            let in_top_band = cy >= ry && cy < ry + 1.2 && cx >= inner_x0 && cx <= inner_x1;
            let in_bot_band =
                cy <= ry + rh && cy > ry + rh - 1.2 && cx >= inner_x0 && cx <= inner_x1;
            let in_left_band = cx >= rx && cx < rx + 1.2 && cy >= inner_y0 && cy <= inner_y1;
            let in_right_band =
                cx <= rx + rw && cx > rx + rw - 1.2 && cy >= inner_y0 && cy <= inner_y1;
            let in_corner_ring = if (cx < inner_x0 || cx > inner_x1) && (cy < inner_y0 || cy > inner_y1) {
                let dx = if cx < inner_x0 { inner_x0 - cx } else { cx - inner_x1 };
                let dy = if cy < inner_y0 { inner_y0 - cy } else { cy - inner_y1 };
                let d2 = dx * dx + dy * dy;
                d2 <= r_outer_sq && d2 >= r_inner_sq
            } else {
                false
            };
            if in_top_band || in_bot_band || in_left_band || in_right_band || in_corner_ring {
                blend_pixel_rgba8(rgba, w, h, px, py, color);
            }
        }
    }
}

fn draw_thick_line(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    a: Pos2,
    b: Pos2,
    color: Color32,
    thickness: f32,
) {
    let dist = a.distance(b).max(1.0);
    let steps = (dist * 1.5).ceil() as usize;
    let r = (thickness * 0.5).max(1.0);
    let r_sq = r * r;
    let ir = r.ceil() as isize;
    let [cr, cg, cb, _] = color.to_array();

    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let cx = a.x + (b.x - a.x) * t;
        let cy = a.y + (b.y - a.y) * t;
        let ix = cx.round() as isize;
        let iy = cy.round() as isize;
        for dy in -ir..=ir {
            let py = iy + dy;
            if py < 0 || py >= h as isize {
                continue;
            }
            for dx in -ir..=ir {
                let px = ix + dx;
                if px < 0 || px >= w as isize {
                    continue;
                }
                if (dx * dx + dy * dy) as f32 <= r_sq {
                    let idx = (py as usize * w + px as usize) * 4;
                    rgba[idx] = cr;
                    rgba[idx + 1] = cg;
                    rgba[idx + 2] = cb;
                    rgba[idx + 3] = 255;
                }
            }
        }
    }
}

pub struct ScreenshotOverlayManager {
    pub slots: Vec<ScreenshotSlotUi>,
}

impl ScreenshotOverlayManager {
    pub fn new() -> Self {
        let mut slots = Vec::with_capacity(MAX_SCREENSHOT_SLOTS);
        for idx in 0..MAX_SCREENSHOT_SLOTS {
            slots.push(ScreenshotSlotUi::new(idx));
        }
        Self { slots }
    }

    pub fn clear_all(&mut self) {
        for s in &mut self.slots {
            s.clear_memory();
        }
    }

    pub fn clear_other_selections(&mut self, active_slot: usize) {
        for (idx, s) in self.slots.iter_mut().enumerate() {
            if idx != active_slot {
                s.clear_selection();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rasterize_cropped_png_and_toolbar_rect_cover_copy_button() {
        let mut slot = ScreenshotSlotUi::new(0);
        let logical_w = 200usize;
        let logical_h = 150usize;
        let pixel_w = 400usize;
        let pixel_h = 300usize;
        let mut rgba = vec![0u8; pixel_w * pixel_h * 4];
        for px in rgba.chunks_exact_mut(4) {
            px[0] = 37;
            px[1] = 99;
            px[2] = 235;
            px[3] = 255;
        }
        slot.load_session_slot(
            "Built-in Retina Display".to_string(),
            logical_w,
            logical_h,
            pixel_w,
            pixel_h,
            rgba,
            false,
            false,
            false,
        );
        slot.selection = Some(Rect::from_min_max(
            egui::pos2(20.0, 20.0),
            egui::pos2(120.0, 100.0),
        ));

        let png = slot
            .rasterize_cropped_png(slot.selection.unwrap())
            .expect("rasterize_cropped_png should return valid PNG bytes");
        assert!(png.len() > 64);
        assert_eq!(&png[0..4], &[0x89, b'P', b'N', b'G']);

        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1440.0, 900.0));
        // While dragging a region, toolbar must NOT be computed or intercept pointer release
        slot.drag_action = Some(DragAction::CreateNew {
            anchor: egui::pos2(20.0, 20.0),
            previous: None,
        });
        assert!(slot.compute_toolbar_rect(screen).is_none());

        // Once mouse is released (`finalize_canvas_drag`), toolbar immediately appears
        let ctx = egui::Context::default();
        slot.finalize_canvas_drag(&ctx);
        assert!(slot.drag_action.is_none());
        let tb_rect = slot
            .compute_toolbar_rect(screen)
            .expect("compute_toolbar_rect should return Some after drag finishes");
        assert!(tb_rect.width() >= 720.0);
        assert!(tb_rect.right() <= screen.right());
        assert!(!tb_rect.expand(3.0).contains(egui::pos2(120.0, 100.0)));
    }

    #[test]
    fn test_all_annotation_tools_and_text_rasterize_into_png() {
        let mut slot = ScreenshotSlotUi::new(0);
        let logical_w = 200usize;
        let logical_h = 150usize;
        let pixel_w = 400usize;
        let pixel_h = 300usize;
        // Solid slate background (15, 23, 42) + bright patch inside Mosaic region
        let mut rgba = vec![0u8; pixel_w * pixel_h * 4];
        for py in 0..pixel_h {
            for px in 0..pixel_w {
                let idx = (py * pixel_w + px) * 4;
                if px >= 280 && px < 320 && py >= 200 && py < 240 && ((px + py) % 2 == 0) {
                    rgba[idx] = 250;
                    rgba[idx + 1] = 250;
                    rgba[idx + 2] = 250;
                } else {
                    rgba[idx] = 15;
                    rgba[idx + 1] = 23;
                    rgba[idx + 2] = 42;
                }
                rgba[idx + 3] = 255;
            }
        }
        slot.load_session_slot(
            "Built-in Retina Display".to_string(),
            logical_w,
            logical_h,
            pixel_w,
            pixel_h,
            rgba,
            false,
            false,
            false,
        );
        let sel = Rect::from_min_max(egui::pos2(20.0, 20.0), egui::pos2(180.0, 140.0));
        slot.selection = Some(sel);

        let red = Color32::from_rgb(239, 68, 68);
        let green = Color32::from_rgb(34, 197, 94);
        let amber = Color32::from_rgb(245, 158, 11);
        let blue = Color32::from_rgb(59, 130, 246);
        let white = Color32::WHITE;

        slot.annotations.push(AnnotationItem::Rect {
            rect: Rect::from_min_max(egui::pos2(30.0, 30.0), egui::pos2(70.0, 60.0)),
            color: red,
            width: 3.0,
        });
        slot.annotations.push(AnnotationItem::Line {
            start: egui::pos2(30.0, 75.0),
            end: egui::pos2(90.0, 75.0),
            color: green,
            width: 3.0,
        });
        slot.annotations.push(AnnotationItem::Arrow {
            start: egui::pos2(30.0, 90.0),
            end: egui::pos2(90.0, 90.0),
            color: amber,
            width: 3.0,
        });
        slot.annotations.push(AnnotationItem::Pen {
            points: vec![egui::pos2(105.0, 75.0)],
            color: blue,
            width: 4.0,
        });
        slot.annotations.push(AnnotationItem::Mosaic {
            rect: Rect::from_min_max(egui::pos2(130.0, 95.0), egui::pos2(165.0, 125.0)),
        });
        slot.annotations.push(AnnotationItem::Text {
            pos: egui::pos2(30.0, 102.0),
            text: "Xin chào Tiếng Việt".to_string(),
            color: white,
            size: 18.0,
        });

        let png = slot
            .rasterize_cropped_png(sel)
            .expect("rasterize_cropped_png should succeed with all annotations");
        let (dw, dh, decoded) =
            crate::macos_window::decode_image_bytes_to_rgba8(&png).expect("Should decode PNG");
        assert_eq!((dw, dh), (320, 240));

        let has_color_near = |lx: f32, ly: f32, lw: f32, lh: f32, pred: &dyn Fn(u8, u8, u8) -> bool| {
            let x0 = (((lx - sel.min.x) * 2.0).floor() as usize).min(dw - 1);
            let y0 = (((ly - sel.min.y) * 2.0).floor() as usize).min(dh - 1);
            let x1 = (((lx - sel.min.x + lw) * 2.0).ceil() as usize).min(dw);
            let y1 = (((ly - sel.min.y + lh) * 2.0).ceil() as usize).min(dh);
            let mut count = 0usize;
            for py in y0..y1 {
                for px in x0..x1 {
                    let idx = (py * dw + px) * 4;
                    if pred(decoded[idx], decoded[idx + 1], decoded[idx + 2]) {
                        count += 1;
                    }
                }
            }
            count
        };

        assert!(has_color_near(28.0, 28.0, 44.0, 6.0, &|r, _g, b| r > 200 && b < 100) > 10);
        assert!(has_color_near(28.0, 72.0, 64.0, 6.0, &|r, g, _b| g > 170 && r < 100) > 10);
        assert!(has_color_near(28.0, 86.0, 66.0, 10.0, &|r, g, b| r > 200 && g > 130 && b < 80) > 10);
        assert!(has_color_near(102.0, 72.0, 8.0, 8.0, &|r, _g, b| b > 200 && r < 100) > 4);
        assert!(has_color_near(138.0, 98.0, 24.0, 24.0, &|r, g, b| r > 80 && g > 80 && b > 80) > 20);
        assert!(
            has_color_near(28.0, 98.0, 140.0, 32.0, &|r, g, b| r > 180 && g > 180 && b > 180)
                > 30,
            "Text annotation should rasterize visible bright glyphs into exported PNG"
        );
    }

    #[test]
    fn test_text_input_commit_cancel_and_tool_switch_never_locks_canvas() {
        let mut slot = ScreenshotSlotUi::new(0);
        slot.selection = Some(Rect::from_min_max(
            egui::pos2(20.0, 20.0),
            egui::pos2(220.0, 220.0),
        ));
        slot.select_tool(AnnotationTool::Text);
        slot.text_input_pos = Some(egui::pos2(50.0, 60.0));
        slot.text_input_buf = "Ghi chú".to_string();
        slot.text_input_just_opened = true;

        // Switching to Arrow while text popover is open must commit the text and clear text_input_pos
        slot.select_tool(AnnotationTool::Arrow);
        assert!(slot.text_input_pos.is_none());
        assert!(!slot.text_input_just_opened);
        assert_eq!(slot.tool, AnnotationTool::Arrow);
        assert_eq!(slot.annotations.len(), 1);
        assert!(matches!(
            &slot.annotations[0],
            AnnotationItem::Text { text, .. } if text == "Ghi chú"
        ));

        // Cancel active text input discards buffer without pushing a second annotation
        slot.select_tool(AnnotationTool::Text);
        slot.text_input_pos = Some(egui::pos2(70.0, 80.0));
        slot.text_input_buf = "Bỏ qua".to_string();
        assert!(slot.cancel_active_text_input());
        assert!(slot.text_input_pos.is_none());
        assert!(slot.text_input_buf.is_empty());
        assert_eq!(slot.annotations.len(), 1);

        // Tiny CreateNew click restores previous selection without losing it
        let ctx = egui::Context::default();
        let prev = slot.selection;
        slot.drag_action = Some(DragAction::CreateNew {
            anchor: egui::pos2(10.0, 10.0),
            previous: prev,
        });
        slot.selection = Some(Rect::from_min_max(
            egui::pos2(10.0, 10.0),
            egui::pos2(12.0, 12.0),
        ));
        slot.finalize_canvas_drag(&ctx);
        assert_eq!(slot.selection, prev);
    }

    #[test]
    fn test_select_edit_move_and_delete_existing_text_annotation() {
        let mut slot = ScreenshotSlotUi::new(0);
        slot.selection = Some(Rect::from_min_max(
            egui::pos2(20.0, 20.0),
            egui::pos2(300.0, 220.0),
        ));
        slot.annotations.push(AnnotationItem::Text {
            pos: egui::pos2(60.0, 80.0),
            text: "Chữ ban đầu".to_string(),
            color: Color32::from_rgb(239, 68, 68),
            size: 20.0,
        });

        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |_| {});
        let hit = slot.hit_test_text_annotation(&ctx, egui::pos2(72.0, 88.0));
        assert_eq!(hit, Some(0));

        // 1. Open existing text, edit text + color + size, commit -> updates in place without duplicating
        assert!(slot.open_text_for_editing(0));
        assert_eq!(slot.editing_text_idx, Some(0));
        assert_eq!(slot.text_input_buf, "Chữ ban đầu");
        slot.text_input_buf = "Đã sửa chữ".to_string();
        slot.stroke_color = Color32::from_rgb(34, 197, 94);
        slot.stroke_width = 6.5;
        assert!(slot.commit_active_text_input());
        assert_eq!(slot.annotations.len(), 1);
        assert!(slot.editing_text_idx.is_none());
        assert!(matches!(
            &slot.annotations[0],
            AnnotationItem::Text { text, color, size, .. }
                if text == "Đã sửa chữ"
                && *color == Color32::from_rgb(34, 197, 94)
                && (*size - 32.5).abs() < 0.1
        ));

        // 2. Open and cancel preserves the existing text unchanged
        assert!(slot.open_text_for_editing(0));
        slot.text_input_buf = "Hủy bỏ".to_string();
        assert!(slot.cancel_active_text_input());
        assert_eq!(slot.annotations.len(), 1);
        assert!(matches!(
            &slot.annotations[0],
            AnnotationItem::Text { text, .. } if text == "Đã sửa chữ"
        ));

        // 3. Open and commit empty string deletes the edited text
        assert!(slot.open_text_for_editing(0));
        slot.text_input_buf.clear();
        assert!(slot.commit_active_text_input());
        assert!(slot.annotations.is_empty());

        // 4. Open and call delete_editing_text deletes the edited text
        slot.annotations.push(AnnotationItem::Text {
            pos: egui::pos2(80.0, 100.0),
            text: "Xóa bằng nút".to_string(),
            color: Color32::WHITE,
            size: 20.0,
        });
        assert!(slot.open_text_for_editing(0));
        assert!(slot.delete_editing_text());
        assert!(slot.annotations.is_empty());
        assert!(slot.text_input_pos.is_none());
        assert!(slot.editing_text_idx.is_none());
    }

    #[test]
    fn test_live_translate_rects_never_overlap_when_stacked() {
        let mut rects = vec![
            Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(260.0, 26.0)),
            Rect::from_min_size(egui::pos2(20.0, 38.0), egui::vec2(260.0, 26.0)),
            Rect::from_min_size(egui::pos2(20.0, 56.0), egui::vec2(260.0, 28.0)),
            Rect::from_min_size(egui::pos2(20.0, 74.0), egui::vec2(260.0, 24.0)),
        ];
        ScreenshotSlotUi::resolve_non_overlapping_rects(&mut rects, 900.0);
        for pair in rects.windows(2) {
            assert!(
                pair[1].min.y >= pair[0].max.y + 1.5,
                "Expected block {:?} to sit cleanly below {:?} without overlap",
                pair[1],
                pair[0]
            );
        }
    }

    #[test]
    fn test_live_translate_session_cache_and_block_toggle() {
        let mut slot = ScreenshotSlotUi::new(0);
        slot.selection = Some(Rect::from_min_size(
            egui::pos2(10.0, 10.0),
            egui::vec2(400.0, 200.0),
        ));
        let cached_res = core_display::LiveTranslationResult {
            source_lang: "en".to_string(),
            target_lang: "vi".to_string(),
            engine: "apple_translation".to_string(),
            blocks: vec![
                core_display::TranslatedBlock {
                    original: "Hello".to_string(),
                    translated: "Xin chào".to_string(),
                    x: 0.05,
                    y: 0.1,
                    w: 0.4,
                    h: 0.1,
                },
                core_display::TranslatedBlock {
                    original: "Settings".to_string(),
                    translated: "Cài đặt".to_string(),
                    x: 0.05,
                    y: 0.3,
                    w: 0.4,
                    h: 0.1,
                },
            ],
            full_original: "Hello\nSettings".to_string(),
            full_translated: "Xin chào\nCài đặt".to_string(),
        };
        *slot.cached_ocr_blocks.lock().unwrap() = Some(vec![core_display::OcrTextBlock {
            text: "Hello".to_string(),
            x: 0.05,
            y: 0.1,
            w: 0.4,
            h: 0.1,
        }]);
        slot.translate_result_cache
            .lock()
            .unwrap()
            .insert(("vi".to_string(), false), cached_res);
        slot.translate_active = true;
        slot.translate_hidden_blocks.insert(1);
        slot.last_translate_block_rects
            .push((1, Rect::from_min_size(egui::pos2(30.0, 70.0), egui::vec2(160.0, 20.0))));

        // Hit-testing finds hidden block while overlay is visible
        assert_eq!(
            slot.hit_test_translate_block(egui::pos2(50.0, 80.0)),
            Some(1)
        );

        // Hiding preserves cached translation, OCR blocks, and per-line hidden toggle
        slot.hide_translate_overlay();
        assert!(!slot.translate_active);
        assert!(slot.last_translate_block_rects.is_empty());
        assert_eq!(slot.translate_result_cache.lock().unwrap().len(), 1);
        assert!(slot.cached_ocr_blocks.lock().unwrap().is_some());
        assert!(slot.translate_hidden_blocks.contains(&1));

        // Re-opening translation in same capture session hits cache in 0ms without background thread
        let ctx = egui::Context::default();
        slot.start_live_translate(&ctx, "vi");
        assert!(slot.translate_active);
        assert!(matches!(
            *slot.translate_job.lock().unwrap(),
            Some(TranslateJobState::Ready(ref r)) if r.full_translated == "Xin chào\nCài đặt"
        ));
        assert!(slot.translate_hidden_blocks.contains(&1));

        // Changing/clearing selection wipes all caches and per-line toggles
        slot.clear_translate_state();
        assert!(!slot.translate_active);
        assert!(slot.translate_result_cache.lock().unwrap().is_empty());
        assert!(slot.cached_ocr_blocks.lock().unwrap().is_none());
        assert!(slot.translate_hidden_blocks.is_empty());
    }

    #[test]
    fn test_auto_translate_skips_same_language_and_keeps_manual_override() {
        let mut slot = ScreenshotSlotUi::new(0);
        slot.selection = Some(Rect::from_min_size(
            egui::pos2(20.0, 20.0),
            egui::vec2(240.0, 120.0),
        ));
        *slot.cached_ocr_blocks.lock().unwrap() = Some(vec![core_display::OcrTextBlock {
            text: "Tự động dịch ngay sau khi kéo chọn vùng".to_string(),
            x: 0.05,
            y: 0.1,
            w: 0.8,
            h: 0.15,
        }]);

        let ctx = egui::Context::default();
        slot.start_live_translate_auto(&ctx, "vi");
        std::thread::sleep(std::time::Duration::from_millis(80));

        // Same language (vi -> vi) in auto mode must NOT reveal overlay or populate job
        assert!(!slot.translate_active);
        assert_eq!(slot.translate_auto_reveal_seq.load(Ordering::SeqCst), 0);
        assert!(slot.translate_job.lock().unwrap().is_none());
        assert!(slot.cached_ocr_blocks.lock().unwrap().is_some());

        // Cached same-language result is also skipped in auto mode
        let direct_res = core_display::LiveTranslationResult {
            source_lang: "vi".to_string(),
            target_lang: "vi".to_string(),
            engine: "direct".to_string(),
            blocks: vec![],
            full_original: "Tự động dịch".to_string(),
            full_translated: "Tự động dịch".to_string(),
        };
        slot.translate_result_cache
            .lock()
            .unwrap()
            .insert(("vi".to_string(), false), direct_res);
        slot.start_live_translate_auto(&ctx, "vi");
        assert!(!slot.translate_active);
        assert!(slot.translate_job.lock().unwrap().is_none());

        // Manual translate still opens the translation bar so user can switch target language
        slot.start_live_translate(&ctx, "vi");
        assert!(slot.translate_active);
        assert!(matches!(
            *slot.translate_job.lock().unwrap(),
            Some(TranslateJobState::Ready(_))
        ));
    }

    #[test]
    fn test_rasterize_translated_png_draws_visible_and_skips_hidden_blocks() {
        let mut slot = ScreenshotSlotUi::new(0);
        slot.logical_w = 400.0;
        slot.logical_h = 200.0;
        slot.pixel_w = 400;
        slot.pixel_h = 200;
        slot.raw_rgba = vec![255u8; 400 * 200 * 4];
        let sel = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 200.0));
        let screen_rect = sel;
        slot.selection = Some(sel);
        slot.translate_hidden_blocks.insert(1);

        let res = core_display::LiveTranslationResult {
            source_lang: "en".to_string(),
            target_lang: "vi".to_string(),
            engine: "apple_translation".to_string(),
            blocks: vec![
                core_display::TranslatedBlock {
                    original: "Open settings".to_string(),
                    translated: "Mở cài đặt".to_string(),
                    x: 0.05,
                    y: 0.10,
                    w: 0.50,
                    h: 0.14,
                },
                core_display::TranslatedBlock {
                    original: "Hidden line".to_string(),
                    translated: "Dòng bị ẩn".to_string(),
                    x: 0.05,
                    y: 0.55,
                    w: 0.50,
                    h: 0.14,
                },
            ],
            full_original: "Open settings\nHidden line".to_string(),
            full_translated: "Mở cài đặt\nDòng bị ẩn".to_string(),
        };

        let ctx = egui::Context::default();
        ctx.set_fonts(crate::gpu_ui::load_macos_vietnamese_fonts());
        let _ = ctx.run(Default::default(), |_| {});

        let png = slot
            .rasterize_translated_png(&ctx, screen_rect, sel, &res)
            .expect("rasterize_translated_png should produce valid PNG");
        let (out_w, out_h, out_rgba) =
            core_display::decode_png_bytes_to_rgba8(&png).expect("decode translated PNG");
        assert_eq!((out_w, out_h), (400, 200));

        // Visible block 0 (x=22..180, y=22..44) should contain dark slate background AND white glyph pixels
        let mut saw_dark_box = false;
        let mut saw_light_text = false;
        for py in 22..44 {
            for px in 22..180 {
                let idx = (py * out_w + px) * 4;
                let (r, g, b) = (out_rgba[idx], out_rgba[idx + 1], out_rgba[idx + 2]);
                if r < 50 && g < 55 && b < 75 {
                    saw_dark_box = true;
                }
                if r > 180 && g > 180 && b > 180 && r < 255 {
                    saw_light_text = true;
                }
            }
        }
        assert!(saw_dark_box, "Expected dark slate overlay background in visible block 0");
        assert!(saw_light_text, "Expected white text glyph pixels rendered inside visible block 0");

        // Hidden block 1 (around x=40, y=124) should remain untouched white background
        let idx1 = (124 * out_w + 40) * 4;
        assert_eq!(
            &out_rgba[idx1..idx1 + 4],
            &[255, 255, 255, 255],
            "Expected hidden block 1 to remain unrendered over white background"
        );
    }
}
