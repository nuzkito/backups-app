use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Galley, Pos2, Rect, Response, Shape, Stroke, Vec2,
};

use super::animation::{self, TabSlide};
use super::theme::*;
use super::{BackupsApp, widgets};
use crate::config::Config;

const TAB_HEIGHT: f32 = 38.0;
const TAB_SIDE_PADDING: f32 = 14.0;
const TAB_FONT_SIZE: f32 = 14.0;
const SELECTED_LINE_THICKNESS: f32 = 2.0;
const NEW_TAB_TEXT: &str = "New backup";
const NEW_TAB_PLUS_SIZE: f32 = 9.0;
const NEW_TAB_PLUS_GAP: f32 = 7.0;
const EDGE_FADE_WIDTH: f32 = 40.0;

pub struct TabBar {
    /// Relative to the top-left corner of the tabs. `None` before the first frame.
    highlight: Option<Rect>,
    slide: Option<TabSlide>,
    scroll_to_selected: bool,
}

impl TabBar {
    pub fn new() -> Self {
        Self {
            highlight: None,
            slide: None,
            scroll_to_selected: true,
        }
    }

    pub fn selection_changed(&mut self, now: f64) {
        self.scroll_to_selected = true;
        self.slide = self.highlight.map(|from| TabSlide {
            from,
            started_at: now,
        });
    }

    fn move_highlight_towards(&mut self, ui: &egui::Ui, selected_tab: Rect) -> Rect {
        let mut highlight = selected_tab;
        if let Some(slide) = &self.slide {
            let now = animation::now(ui);
            highlight = slide.highlight_at(now, selected_tab);
            if slide.is_finished_at(now) {
                self.slide = None;
            } else {
                ui.ctx().request_repaint();
            }
        }
        self.highlight = Some(highlight);
        highlight
    }
}

impl BackupsApp {
    pub(super) fn backup_tabs(&mut self, ui: &mut egui::Ui, busy: bool) {
        let mut clicked_backup = None;
        let mut new_backup_clicked = false;
        // The baseline goes under the selected line, but its position is known after the tabs.
        let baseline_slot = ui.painter().add(Shape::Noop);
        let row = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = LINE_GAP;
            // "New backup" stays visible on the right, and only the backup tabs scroll.
            let scroll_width = ui.available_width() - new_backup_tab_width(ui) - LINE_GAP;
            let scroll_area = egui::ScrollArea::horizontal()
                .id_salt("backup-tabs")
                .max_width(scroll_width)
                .show(ui, |ui| {
                    ui.horizontal(|ui| clicked_backup = self.scrolling_tabs(ui, busy));
                });
            new_backup_clicked = new_backup_tab(ui, !busy).clicked();
            fade_edges_with_hidden_tabs(ui, &scroll_area);
        });
        self.tab_bar.scroll_to_selected = false;
        ui.painter().set(
            baseline_slot,
            Shape::hline(
                ui.max_rect().x_range(),
                row.response.rect.bottom() - 0.5,
                Stroke::new(1.0, BORDER),
            ),
        );

        let now = animation::now(ui);
        if let Some(index) = clicked_backup {
            self.select_backup(index, now);
        }
        if new_backup_clicked {
            self.switch_backup(now, Config::add_and_select);
        }
    }

    fn scrolling_tabs(&mut self, ui: &mut egui::Ui, busy: bool) -> Option<usize> {
        ui.spacing_mut().item_spacing.x = LINE_GAP;
        let origin = ui.max_rect().min.to_vec2();
        let mut clicked_backup = None;
        let mut selected_tab = None;
        for (index, backup) in self.config.backups.iter().enumerate() {
            let is_selected = index == self.config.selected;
            let response = backup_tab(ui, index, &backup.name, is_selected, !busy);
            if is_selected {
                if self.tab_bar.scroll_to_selected {
                    let space_for_fade = Vec2::new(EDGE_FADE_WIDTH, 0.0);
                    ui.scroll_to_rect(response.rect.expand2(space_for_fade), None);
                }
                selected_tab = Some(response.rect.translate(-origin));
            } else if response.clicked() {
                clicked_backup = Some(index);
            }
        }
        if let Some(selected_tab) = selected_tab {
            let highlight = self.tab_bar.move_highlight_towards(ui, selected_tab);
            ui.painter().add(selected_line(highlight.translate(origin)));
        }
        clicked_backup
    }
}

/// `index` makes the tab different from another one with the same name, which is possible if the
/// user edited `config.toml`.
fn backup_tab(
    ui: &mut egui::Ui,
    index: usize,
    name: &str,
    is_selected: bool,
    enabled: bool,
) -> Response {
    let id = ui.scope_id().with(("tab", index, name));
    let selected_fraction =
        ui.ctx()
            .animate_bool_with_time(id, is_selected, animation::TAB_SLIDE_SECONDS as f32);
    let family = if is_selected {
        semibold()
    } else {
        egui::FontFamily::Proportional
    };
    // The semibold width is used even if the tab is not selected, so that the tabs do not move
    // when the selection changes.
    let semibold_width = tab_text(ui, name, semibold()).size().x;
    let galley = tab_text(ui, name, family);
    let (response, hover_fraction) = tab_frame(ui, id, semibold_width, enabled, !is_selected);
    let color = idle_tab_color(enabled)
        .lerp_to_gamma(TEXT, hover_fraction)
        .lerp_to_gamma(ACCENT, selected_fraction);
    let text_pos = response.rect.center() - galley.size() / 2.0;
    ui.painter().galley(text_pos, galley, color);
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, enabled, is_selected, name));
    response
}

fn new_backup_tab(ui: &mut egui::Ui, enabled: bool) -> Response {
    let id = ui.scope_id().with("new-tab");
    let galley = tab_text(ui, NEW_TAB_TEXT, egui::FontFamily::Proportional);
    let content_width = NEW_TAB_PLUS_SIZE + NEW_TAB_PLUS_GAP + galley.size().x;
    let (response, hover_fraction) = tab_frame(ui, id, content_width, enabled, true);
    let color = idle_tab_color(enabled).lerp_to_gamma(ACCENT, hover_fraction);
    let center = response.rect.center();
    let left = center.x - content_width / 2.0;
    let plus_center = Pos2::new(left + NEW_TAB_PLUS_SIZE / 2.0, center.y);
    widgets::paint_plus(ui.painter(), plus_center, NEW_TAB_PLUS_SIZE, color);
    let text_pos = Pos2::new(
        left + NEW_TAB_PLUS_SIZE + NEW_TAB_PLUS_GAP,
        center.y - galley.size().y / 2.0,
    );
    ui.painter().galley(text_pos, galley, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, NEW_TAB_TEXT));
    response
}

fn new_backup_tab_width(ui: &egui::Ui) -> f32 {
    let text_width = tab_text(ui, NEW_TAB_TEXT, egui::FontFamily::Proportional)
        .size()
        .x;
    NEW_TAB_PLUS_SIZE + NEW_TAB_PLUS_GAP + text_width + 2.0 * TAB_SIDE_PADDING
}

fn tab_text(ui: &egui::Ui, text: &str, family: egui::FontFamily) -> Arc<Galley> {
    ui.painter().layout_no_wrap(
        text.to_owned(),
        FontId::new(TAB_FONT_SIZE, family),
        Color32::PLACEHOLDER,
    )
}

fn idle_tab_color(enabled: bool) -> Color32 {
    if enabled { TEXT_WEAK } else { BORDER_STRONG }
}

/// Returns the response and how visible the hover background is, from 0.0 to 1.0.
fn tab_frame(
    ui: &mut egui::Ui,
    id: egui::Id,
    content_width: f32,
    enabled: bool,
    selectable: bool,
) -> (Response, f32) {
    let clickable = enabled && selectable;
    let size = Vec2::new(content_width + 2.0 * TAB_SIDE_PADDING, TAB_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, widgets::click_sense(clickable));
    let hover_fraction = ui.ctx().animate_bool_with_time(
        id.with("hover"),
        clickable && response.hovered(),
        animation::HOVER_FADE_SECONDS,
    );
    if hover_fraction > 0.0 {
        let background = rect.with_max_y(rect.bottom() - SELECTED_LINE_THICKNESS);
        let rounded_top = CornerRadius {
            nw: RADIUS,
            ne: RADIUS,
            sw: 0,
            se: 0,
        };
        ui.painter().rect_filled(
            background,
            rounded_top,
            CONTROL_BG.gamma_multiply(hover_fraction),
        );
    }
    (
        widgets::with_hand_cursor(response, clickable),
        hover_fraction,
    )
}

fn selected_line(tab: Rect) -> Shape {
    let line = tab.with_min_y(tab.bottom() - SELECTED_LINE_THICKNESS);
    Shape::rect_filled(line, CornerRadius::same(1), ACCENT)
}

fn fade_edges_with_hidden_tabs<R>(
    ui: &egui::Ui,
    scroll_area: &egui::scroll_area::ScrollAreaOutput<R>,
) {
    const ROUNDING_TOLERANCE: f32 = 0.5;

    // `inner_rect` can have more height than the tabs use.
    let visible = Rect::from_min_size(
        scroll_area.inner_rect.min,
        Vec2::new(scroll_area.inner_rect.width(), scroll_area.content_size.y),
    );
    let hidden_left = scroll_area.state.clamped_offset().x;
    let hidden_right = scroll_area.content_size.x - (hidden_left + visible.width());
    if hidden_left > ROUNDING_TOLERANCE {
        paint_edge_fade(
            ui,
            visible,
            visible.left(),
            visible.left() + EDGE_FADE_WIDTH,
        );
    }
    if hidden_right > ROUNDING_TOLERANCE {
        paint_edge_fade(
            ui,
            visible,
            visible.right(),
            visible.right() - EDGE_FADE_WIDTH,
        );
    }
}

fn paint_edge_fade(ui: &egui::Ui, rect: Rect, opaque_x: f32, transparent_x: f32) {
    const BASELINE_THICKNESS: f32 = 1.0;

    let (top, bottom) = (rect.top(), rect.bottom() - BASELINE_THICKNESS);
    let mut gradient = egui::Mesh::default();
    gradient.colored_vertex(Pos2::new(opaque_x, top), WINDOW_BG);
    gradient.colored_vertex(Pos2::new(opaque_x, bottom), WINDOW_BG);
    gradient.colored_vertex(Pos2::new(transparent_x, top), Color32::TRANSPARENT);
    gradient.colored_vertex(Pos2::new(transparent_x, bottom), Color32::TRANSPARENT);
    gradient.add_triangle(0, 1, 2);
    gradient.add_triangle(1, 2, 3);
    ui.painter().add(Shape::mesh(gradient));
}
