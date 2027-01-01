//! Visual style of the application: colors, spacing, fonts and the egui style.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, RichText,
    Stroke, TextStyle, Vec2,
};

pub const WINDOW_BG: Color32 = Color32::from_gray(0x0F);
pub const CARD_BG: Color32 = Color32::from_gray(0x18);
pub const INSET_BG: Color32 = Color32::from_gray(0x12);
pub const BORDER: Color32 = Color32::from_gray(0x2B);
pub const BORDER_STRONG: Color32 = Color32::from_gray(0x3D);
pub const TEXT: Color32 = Color32::from_gray(0xEB);
pub const TEXT_WEAK: Color32 = Color32::from_gray(0x90);
pub const ACCENT: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);
pub const PRIMARY_BUTTON_BG: Color32 = Color32::from_rgb(0x16, 0xA3, 0x4A);
pub const PRIMARY_BUTTON_HOVERED_BG: Color32 = Color32::from_rgb(0x22, 0xC5, 0x5E);
pub const PRIMARY_BUTTON_PRESSED_BG: Color32 = Color32::from_rgb(0x15, 0x80, 0x3D);
pub const ACCENT_BG: Color32 = Color32::from_rgb(0x12, 0x2E, 0x1F);
pub const ACCENT_BORDER: Color32 = Color32::from_rgb(0x1E, 0x4D, 0x33);
pub const CONTROL_BG: Color32 = Color32::from_gray(0x23);

// Spacing scale, in points. All margins and gaps of the UI use these values.
pub const LINE_GAP: f32 = 2.0;
pub const ITEM_GAP: f32 = 8.0;
pub const ICON_GAP: f32 = 12.0;
pub const HEADER_GAP: f32 = ICON_GAP;
pub const BOX_PADDING: f32 = 16.0;
pub const BOX_GAP: f32 = BOX_PADDING;
pub const WINDOW_MARGIN: f32 = 24.0;

pub const CONTROL_HEIGHT: f32 = 32.0;
pub const LARGE_BUTTON_HEIGHT: f32 = 40.0;

pub const RADIUS: u8 = 4;
pub const RADIUS_SMALL: u8 = 3;

pub fn margin(value: f32) -> Margin {
    Margin::same(value as i8)
}

pub fn line_group<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = LINE_GAP;
        add_contents(ui)
    })
    .inner
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn semibold_text(text: impl Into<String>) -> RichText {
    RichText::new(text).family(semibold())
}

pub fn note_text(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.5).color(TEXT_WEAK)
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "inter".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "inter-semibold".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Inter-SemiBold.ttf"
        ))),
    );
    // The default fonts remain as a fallback for characters that Inter does not include.
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    let mut semibold_fonts = vec!["inter-semibold".to_owned()];
    semibold_fonts.extend(proportional.iter().cloned());
    proportional.insert(0, "inter".into());
    fonts.families.insert(semibold(), semibold_fonts);
    fonts
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        use FontFamily::Proportional;
        style.text_styles = [
            (TextStyle::Heading, FontId::new(20.0, semibold())),
            (TextStyle::Body, FontId::new(14.0, Proportional)),
            (TextStyle::Button, FontId::new(13.5, Proportional)),
            (TextStyle::Small, FontId::new(12.0, Proportional)),
            (
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Monospace),
            ),
        ]
        .into();

        let spacing = &mut style.spacing;
        spacing.item_spacing = Vec2::splat(ITEM_GAP);
        spacing.button_padding = Vec2::new(ICON_GAP, 5.0);
        spacing.interact_size.y = CONTROL_HEIGHT;

        style.visuals = egui::Visuals::dark();
        let visuals = &mut style.visuals;
        visuals.panel_fill = WINDOW_BG;
        visuals.window_fill = CARD_BG;
        visuals.extreme_bg_color = INSET_BG;
        visuals.text_edit_bg_color = Some(INSET_BG);
        visuals.faint_bg_color = WINDOW_BG;
        visuals.weak_text_color = Some(TEXT_WEAK);
        visuals.hyperlink_color = ACCENT;
        visuals.selection.bg_fill = Color32::from_rgb(0x16, 0x4A, 0x2C);
        visuals.selection.stroke = Stroke::new(1.5, ACCENT);
        visuals.text_cursor.stroke = Stroke::new(2.0, ACCENT);
        visuals.warn_fg_color = Tone::Warn.fg();
        visuals.error_fg_color = Tone::Error.fg();

        let radius = CornerRadius::same(RADIUS_SMALL);
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        widgets.noninteractive.corner_radius = radius;

        widgets.inactive.weak_bg_fill = CONTROL_BG;
        widgets.inactive.bg_fill = CONTROL_BG;
        widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
        widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        widgets.inactive.corner_radius = radius;

        widgets.hovered.weak_bg_fill = Color32::from_gray(0x2D);
        widgets.hovered.bg_fill = Color32::from_gray(0x2D);
        widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
        widgets.hovered.fg_stroke = Stroke::new(1.5, TEXT);
        widgets.hovered.corner_radius = radius;
        widgets.hovered.expansion = 0.0;

        widgets.active.weak_bg_fill = Color32::from_gray(0x36);
        widgets.active.bg_fill = Color32::from_gray(0x36);
        widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
        widgets.active.fg_stroke = Stroke::new(1.5, TEXT);
        widgets.active.corner_radius = radius;
        widgets.active.expansion = 0.0;

        widgets.open.corner_radius = radius;
    });
}

#[derive(Clone, Copy)]
pub enum Tone {
    Info,
    Success,
    Warn,
    Error,
}

impl Tone {
    pub fn fg(self) -> Color32 {
        match self {
            Tone::Info => Color32::from_gray(0xB4),
            Tone::Success => ACCENT,
            Tone::Warn => Color32::from_rgb(0xFB, 0xBF, 0x24),
            Tone::Error => Color32::from_rgb(0xF8, 0x71, 0x71),
        }
    }

    pub fn bg(self) -> Color32 {
        match self {
            Tone::Info | Tone::Success => Color32::from_gray(0x1A),
            Tone::Warn => Color32::from_rgb(0x26, 0x1F, 0x0F),
            Tone::Error => Color32::from_rgb(0x29, 0x13, 0x13),
        }
    }

    pub fn border(self) -> Color32 {
        match self {
            Tone::Info | Tone::Success => Color32::from_gray(0x33),
            Tone::Warn => Color32::from_rgb(0x52, 0x40, 0x12),
            Tone::Error => Color32::from_rgb(0x55, 0x21, 0x21),
        }
    }
}
