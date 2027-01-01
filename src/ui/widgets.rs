use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Margin, Painter, Pos2, Rect, Response, RichText,
    Sense, Shape, Stroke, Vec2,
};

use super::animation;
use super::theme::*;

const STEP_BADGE_DIAMETER: f32 = 24.0;

pub struct SectionHeader<'a> {
    pub step: u8,
    pub title: &'a str,
    pub subtitle: &'a str,
    pub count: Option<usize>,
}

pub fn section<R>(
    ui: &mut egui::Ui,
    header: SectionHeader,
    animate_height: bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(CARD_BG)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(margin(BOX_PADDING))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = HEADER_GAP;
            section_header(ui, &header);
            let id = ui.scope_id().with(("section", header.step));
            with_animated_height(ui, id, animate_height, add_contents)
        })
        .inner
}

fn section_header(ui: &mut egui::Ui, header: &SectionHeader) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = ICON_GAP;
        step_badge(ui, header.step);
        line_group(ui, |ui| {
            // Same height as the badge, so that the title is centered on it.
            ui.spacing_mut().interact_size.y = STEP_BADGE_DIAMETER;
            ui.horizontal(|ui| {
                ui.label(semibold_text(header.title).size(15.0).color(TEXT));
                if let Some(count) = header.count {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        pill(ui, &count.to_string());
                    });
                }
            });
            note(ui, header.subtitle);
        });
    });
}

/// The contents are laid out in a child `Ui` that is clipped to the height of this frame.
fn with_animated_height<R>(
    ui: &mut egui::Ui,
    id: egui::Id,
    animate: bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let width = ui.available_width();
    let top_left = ui.cursor().min;
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(Rect::from_min_size(
                top_left,
                Vec2::new(width, f32::INFINITY),
            ))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    if let Some(height) = animation::current_height(ui, id) {
        child.set_clip_rect(
            ui.clip_rect()
                .intersect(Rect::from_min_size(top_left, Vec2::new(width, height))),
        );
    }
    child.spacing_mut().item_spacing.y = ITEM_GAP;
    let inner = add_contents(&mut child);
    let contents_size = Vec2::new(width, child.min_rect().height());
    let height = animation::height_towards(ui, id, contents_size, animate);
    ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    inner
}

fn step_badge(ui: &mut egui::Ui, step: u8) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(STEP_BADGE_DIAMETER), Sense::hover());
    let radius = STEP_BADGE_DIAMETER / 2.0;
    let painter = ui.painter();
    painter.circle_filled(rect.center(), radius, ACCENT_BG);
    painter.circle_stroke(rect.center(), radius - 0.5, Stroke::new(1.0, ACCENT_BORDER));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        step.to_string(),
        FontId::new(12.0, semibold()),
        ACCENT,
    );
}

fn pill(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .fill(CONTROL_BG)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0).color(TEXT_WEAK));
        });
}

pub fn paragraph(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(TEXT)).wrap());
}

pub fn note(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(note_text(text)).wrap());
}

pub fn banner<R>(
    ui: &mut egui::Ui,
    tone: Tone,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(tone.bg())
        .stroke(Stroke::new(1.0, tone.border()))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(margin(BOX_PADDING))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = ICON_GAP;
                tone_icon(ui, tone);
                line_group(ui, |ui| {
                    ui.add(egui::Label::new(semibold_text(title).color(tone.fg())).wrap());
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = ITEM_GAP;
                        add_contents(ui)
                    })
                    .inner
                })
            })
            .inner
        })
        .inner
}

fn tone_icon(ui: &mut egui::Ui, tone: Tone) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
    let center = rect.center();
    let from_center = |x, y| center + Vec2::new(x, y);
    let stroke = Stroke::new(1.8, tone.bg());
    let painter = ui.painter();
    painter.circle_filled(center, 9.0, tone.fg());
    match tone {
        Tone::Success => {
            let check_mark = vec![
                from_center(-4.0, 0.2),
                from_center(-1.2, 3.0),
                from_center(4.0, -2.8),
            ];
            painter.line(check_mark, stroke);
        }
        Tone::Warn | Tone::Error => {
            painter.line_segment([from_center(0.0, -4.5), from_center(0.0, 1.0)], stroke);
            painter.circle_filled(from_center(0.0, 4.0), 1.1, tone.bg());
        }
        Tone::Info => {
            painter.line_segment([from_center(-4.0, 0.0), from_center(4.0, 0.0)], stroke);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
}

pub struct Confirmation<'a> {
    pub question: &'a str,
    pub explanation: &'a str,
    pub yes: &'a str,
    pub no: &'a str,
}

pub fn confirm_banner(ui: &mut egui::Ui, confirmation: Confirmation) -> Option<Answer> {
    banner(ui, Tone::Warn, confirmation.question, |ui| {
        note(ui, confirmation.explanation);
        ui.horizontal(|ui| {
            if ui.button(confirmation.yes).clicked() {
                Some(Answer::Yes)
            } else if ui.button(confirmation.no).clicked() {
                Some(Answer::No)
            } else {
                None
            }
        })
        .inner
    })
}

pub fn primary_button(ui: &mut egui::Ui, text: &str, width: f32) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, LARGE_BUTTON_HEIGHT), Sense::click());
    let fill = if response.is_pointer_button_down_on() {
        PRIMARY_BUTTON_PRESSED_BG
    } else if response.hovered() {
        PRIMARY_BUTTON_HOVERED_BG
    } else {
        PRIMARY_BUTTON_BG
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS), fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::new(14.5, semibold()),
        Color32::WHITE,
    );
    with_hand_cursor(response, true)
}

pub fn secondary_button(ui: &mut egui::Ui, text: &str, width: f32) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).size(14.0).color(TEXT))
            .corner_radius(CornerRadius::same(RADIUS))
            .min_size(Vec2::new(width, LARGE_BUTTON_HEIGHT)),
    )
}

pub fn add_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> Response {
    const PLUS_SIZE: f32 = 10.0;
    const PLUS_GAP: f32 = 8.0;

    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), LARGE_BUTTON_HEIGHT),
        click_sense(enabled),
    );
    let hovered = enabled && response.hovered();
    let color = if !enabled {
        BORDER_STRONG
    } else if hovered {
        ACCENT
    } else {
        TEXT_WEAK
    };
    let painter = ui.painter();
    if hovered {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_SMALL), ACCENT_BG);
    }
    let border = if hovered {
        ACCENT_BORDER
    } else {
        BORDER_STRONG
    };
    paint_dashed_border(painter, rect.shrink(0.5), border);

    let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(13.5), color);
    let center = rect.center();
    let left = center.x - (PLUS_SIZE + PLUS_GAP + galley.size().x) / 2.0;
    let plus_center = Pos2::new(left + PLUS_SIZE / 2.0, center.y);
    paint_plus(painter, plus_center, PLUS_SIZE, color);
    let text_pos = Pos2::new(
        left + PLUS_SIZE + PLUS_GAP,
        center.y - galley.size().y / 2.0,
    );
    painter.galley(text_pos, galley, color);

    with_hand_cursor(response, enabled)
}

fn paint_dashed_border(painter: &Painter, rect: Rect, color: Color32) {
    const DASH_LENGTH: f32 = 5.0;
    const DASH_GAP: f32 = 4.0;

    let outline = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    painter.extend(Shape::dashed_line(
        &outline,
        Stroke::new(1.0, color),
        DASH_LENGTH,
        DASH_GAP,
    ));
}

pub fn paint_plus(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    for arm in [Vec2::new(size / 2.0, 0.0), Vec2::new(0.0, size / 2.0)] {
        painter.line_segment([center - arm, center + arm], stroke);
    }
}

pub fn click_sense(enabled: bool) -> Sense {
    if enabled {
        Sense::click()
    } else {
        Sense::hover()
    }
}

pub fn with_hand_cursor(response: Response, enabled: bool) -> Response {
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

pub fn folder_icon(ui: &mut egui::Ui, active: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
    let (background, foreground) = if active {
        (ACCENT_BG, ACCENT)
    } else {
        (CONTROL_BG, BORDER_STRONG)
    };
    let folder = Rect::from_center_size(rect.center(), Vec2::new(16.0, 13.0));
    let folder_tab = Rect::from_min_size(folder.left_top(), Vec2::new(7.0, 4.0));
    let folder_body = Rect::from_min_max(
        folder.left_top() + Vec2::new(0.0, 2.0),
        folder.right_bottom(),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS), background);
    painter.rect_filled(folder_tab, CornerRadius::same(1), foreground);
    painter.rect_filled(folder_body, CornerRadius::same(2), foreground);
}

pub fn progress_bar(ui: &mut egui::Ui, fraction: f32) {
    let (track, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
    let radius = CornerRadius::same(RADIUS_SMALL);
    let painter = ui.painter();
    painter.rect_filled(track, radius, CONTROL_BG);
    if fraction > 0.0 {
        let mut filled = track;
        filled.set_width((track.width() * fraction).max(track.height()));
        painter.rect_filled(filled, radius, ACCENT);
    }
}

pub fn removable_chip(ui: &mut egui::Ui, text: &str, enabled: bool) -> Response {
    egui::Frame::new()
        .fill(CONTROL_BG)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(RADIUS_SMALL))
        .inner_margin(Margin {
            left: 9,
            right: 2,
            top: 1,
            bottom: 1,
        })
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.label(RichText::new(text).monospace().size(12.5).color(TEXT));
            remove_button(ui, enabled, 20.0)
        })
        .inner
}

pub fn remove_button(ui: &mut egui::Ui, enabled: bool, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), click_sense(enabled));
    let hovered = enabled && response.hovered();
    let painter = ui.painter();
    if hovered {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_SMALL), Tone::Error.bg());
    }
    let color = if !enabled {
        BORDER_STRONG
    } else if hovered {
        Tone::Error.fg()
    } else {
        TEXT_WEAK
    };
    paint_cross(painter, rect.center(), (size / 6.0).min(4.0), color);
    if enabled {
        with_hand_cursor(response, enabled).on_hover_text("Remove")
    } else {
        response
    }
}

fn paint_cross(painter: &Painter, center: Pos2, half_size: f32, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    for arm in [
        Vec2::new(half_size, half_size),
        Vec2::new(half_size, -half_size),
    ] {
        painter.line_segment([center - arm, center + arm], stroke);
    }
}
