//! Application logo: a tape drive from the 70s-80s.

use std::f32::consts::FRAC_PI_2;

use eframe::egui::{
    self, Color32, CornerRadius, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2,
};

use super::theme::RADIUS;

/// Side of the square logo, in points.
pub const SIZE: f32 = 44.0;

const BACKGROUND_COLOR: Color32 = Color32::from_gray(0x24);
const BORDER_COLOR: Color32 = Color32::from_gray(0x3C);
const REEL_FLANGE_COLOR: Color32 = Color32::from_gray(0x2E);
const TAPE_COLOR: Color32 = Color32::from_gray(0x74);
const METAL_COLOR: Color32 = Color32::from_gray(0xC8);

const LINE_WIDTH: f32 = 1.5;
const REEL_RADIUS: f32 = 7.25;
const HUB_RADIUS: f32 = 2.4;
const HUB_HOLE_RADIUS: f32 = 1.0;
const ROLLER_RADIUS: f32 = 1.9;
const ROLLER_HOLE_RADIUS: f32 = 0.7;

struct Reel {
    center: Pos2,
    wound_tape_radius: f32,
}

pub fn paint(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(SIZE), Sense::hover());
    let painter = ui.painter();
    paint_background(painter, rect);

    let origin = rect.left_top();
    let almost_full_reel = Reel {
        center: origin + Vec2::new(12.5, 17.5),
        wound_tape_radius: 5.5,
    };
    let almost_empty_reel = Reel {
        center: origin + Vec2::new(31.5, 17.5),
        wound_tape_radius: 3.7,
    };
    let left_roller = origin + Vec2::new(17.0, 32.0);
    let right_roller = origin + Vec2::new(27.0, 32.0);

    let tape = tape_between_reels(
        &almost_full_reel,
        left_roller,
        right_roller,
        &almost_empty_reel,
    );
    let reels = [almost_full_reel, almost_empty_reel];
    // The tape goes in front of the flanges and behind the rims.
    for reel in &reels {
        painter.circle_filled(reel.center, REEL_RADIUS, REEL_FLANGE_COLOR);
    }
    painter.add(Shape::line(tape, Stroke::new(LINE_WIDTH, TAPE_COLOR)));
    for reel in &reels {
        paint_wound_reel(painter, reel);
    }
    for roller in [left_roller, right_roller] {
        painter.circle_filled(roller, ROLLER_RADIUS, METAL_COLOR);
        painter.circle_filled(roller, ROLLER_HOLE_RADIUS, BACKGROUND_COLOR);
    }
}

fn paint_background(painter: &Painter, rect: Rect) {
    let corner_radius = CornerRadius::same(RADIUS + 2);
    painter.rect_filled(rect, corner_radius, BACKGROUND_COLOR);
    painter.rect_stroke(
        rect,
        corner_radius,
        Stroke::new(1.0, BORDER_COLOR),
        StrokeKind::Inside,
    );
}

fn paint_wound_reel(painter: &Painter, reel: &Reel) {
    let rim = Stroke::new(LINE_WIDTH, METAL_COLOR);
    painter.circle_filled(reel.center, reel.wound_tape_radius, TAPE_COLOR);
    painter.circle_stroke(reel.center, REEL_RADIUS, rim);
    painter.circle_filled(reel.center, HUB_RADIUS, METAL_COLOR);
    painter.circle_filled(reel.center, HUB_HOLE_RADIUS, BACKGROUND_COLOR);
}

/// The tape leaves the outer side of each wound tape, wraps around the rollers and goes across
/// between them. The line is on the inner side of the wound tape and on the outer side of the
/// rollers.
fn tape_between_reels(
    left_reel: &Reel,
    left_roller: Pos2,
    right_roller: Pos2,
    right_reel: &Reel,
) -> Vec<Pos2> {
    // So that no gap shows between the tape and the rollers.
    const ROLLER_OVERLAP: f32 = 0.3;
    const WRAP_RADIUS: f32 = ROLLER_RADIUS + LINE_WIDTH / 2.0 - ROLLER_OVERLAP;

    let leave_reel = |reel: &Reel, roller: Pos2, side: Vec2| {
        let radius = reel.wound_tape_radius - LINE_WIDTH / 2.0;
        tangent(reel.center, radius, roller, WRAP_RADIUS, side)
    };
    let (tape_start, left_wrap_start) = leave_reel(left_reel, left_roller, -Vec2::X);
    let (tape_end, right_wrap_end) = leave_reel(right_reel, right_roller, Vec2::X);
    let left_wrap_angle = (left_wrap_start - left_roller).angle();
    let right_wrap_angle = (right_wrap_end - right_roller).angle();

    let mut tape = vec![tape_start];
    tape.extend(arc(left_roller, WRAP_RADIUS, left_wrap_angle, FRAC_PI_2));
    tape.extend(arc(right_roller, WRAP_RADIUS, FRAC_PI_2, right_wrap_angle));
    tape.push(tape_end);
    tape
}

/// Line that touches two circles on the same side, the side that `side` points to. Returns the
/// point where the line touches each circle.
fn tangent(
    first_center: Pos2,
    first_radius: f32,
    second_center: Pos2,
    second_radius: f32,
    side: Vec2,
) -> (Pos2, Pos2) {
    let between_centers = second_center - first_center;
    let along = between_centers.normalized();
    let mut across = along.rot90();
    if across.dot(side) < 0.0 {
        across = -across;
    }
    let cos = (first_radius - second_radius) / between_centers.length();
    let normal = cos * along + (1.0 - cos * cos).sqrt() * across;
    (
        first_center + first_radius * normal,
        second_center + second_radius * normal,
    )
}

fn arc(
    center: Pos2,
    radius: f32,
    from_radians: f32,
    to_radians: f32,
) -> impl Iterator<Item = Pos2> {
    const STEPS: usize = 8;
    (0..=STEPS).map(move |step| {
        let angle = from_radians + (to_radians - from_radians) * step as f32 / STEPS as f32;
        center + radius * Vec2::angled(angle)
    })
}
