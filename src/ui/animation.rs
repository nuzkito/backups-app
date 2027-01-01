//! The times are `egui::InputState::time`, in seconds.

use eframe::egui::{self, Id, Rect, Vec2, emath::easing};

pub const TAB_SLIDE_SECONDS: f64 = 0.4;
pub const BACKUP_SWITCH_SECONDS: f64 = 0.5;
const HEIGHT_CHANGE_SECONDS: f64 = 0.35;
pub const HOVER_FADE_SECONDS: f32 = 0.15;

pub fn now(ui: &egui::Ui) -> f64 {
    ui.input(|input| input.time)
}

/// From 0.0 to 1.0, which means that the animation is complete.
pub fn eased_progress(now: f64, starts_at: f64, duration: f64, ease: fn(f32) -> f32) -> f32 {
    let linear_progress = ((now - starts_at) / duration).clamp(0.0, 1.0) as f32;
    ease(linear_progress)
}

/// The front edge moves first and the back edge follows it, so the highlight stretches and then
/// contracts.
pub struct TabSlide {
    /// Relative to the top-left corner of the tabs.
    pub from: Rect,
    pub started_at: f64,
}

impl TabSlide {
    const EDGE_SECONDS: f64 = TAB_SLIDE_SECONDS * 0.75;
    const BACK_EDGE_DELAY: f64 = TAB_SLIDE_SECONDS - Self::EDGE_SECONDS;

    pub fn highlight_at(&self, now: f64, to: Rect) -> Rect {
        let from = self.from;
        let front = self.front_edge_progress(now);
        let back = self.back_edge_progress(now);
        let moves_right = to.center().x >= from.center().x;
        let (left, right) = if moves_right {
            (back, front)
        } else {
            (front, back)
        };
        let vertical = (front + back) / 2.0;
        Rect::from_min_max(
            egui::pos2(
                interpolate(from.left(), to.left(), left),
                interpolate(from.top(), to.top(), vertical),
            ),
            egui::pos2(
                interpolate(from.right(), to.right(), right),
                interpolate(from.bottom(), to.bottom(), vertical),
            ),
        )
    }

    pub fn is_finished_at(&self, now: f64) -> bool {
        self.back_edge_progress(now) >= 1.0
    }

    fn front_edge_progress(&self, now: f64) -> f32 {
        Self::edge_progress(now, self.started_at)
    }

    fn back_edge_progress(&self, now: f64) -> f32 {
        Self::edge_progress(now, self.started_at + Self::BACK_EDGE_DELAY)
    }

    fn edge_progress(now: f64, starts_at: f64) -> f32 {
        eased_progress(now, starts_at, Self::EDGE_SECONDS, easing::cubic_in_out)
    }
}

pub fn interpolate(from: f32, to: f32, progress: f32) -> f32 {
    from + (to - from) * progress
}

#[derive(Clone, Copy)]
struct HeightChange {
    from: f32,
    to: f32,
    started_at: f64,
    /// When the window changes width, the height changes immediately, so that the box does not
    /// move after the edge of the window.
    width: f32,
}

impl HeightChange {
    fn height_at(&self, now: f64) -> f32 {
        let progress = eased_progress(
            now,
            self.started_at,
            HEIGHT_CHANGE_SECONDS,
            easing::cubic_out,
        );
        interpolate(self.from, self.to, progress)
    }
}

/// `None` the first time that the box `id` is shown.
pub fn current_height(ui: &egui::Ui, id: Id) -> Option<f32> {
    let change = ui.data(|data| data.get_temp::<HeightChange>(id))?;
    Some(change.height_at(now(ui)))
}

/// Height of the box `id` in this frame, on its way to the height of its contents.
pub fn height_towards(ui: &egui::Ui, id: Id, contents: Vec2, animate: bool) -> f32 {
    let now = now(ui);
    let previous = ui
        .data(|data| data.get_temp::<HeightChange>(id))
        .filter(|previous| animate && previous.width == contents.x);
    let change = match previous {
        Some(previous) if previous.to == contents.y => previous,
        _ => HeightChange {
            from: previous.map_or(contents.y, |previous| previous.height_at(now)),
            to: contents.y,
            started_at: now,
            width: contents.x,
        },
    };
    ui.data_mut(|data| data.insert_temp(id, change));
    let height = change.height_at(now);
    if height != contents.y {
        ui.ctx().request_repaint();
    }
    height
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_limits() {
        let progress_at = |now| eased_progress(now, 10.0, 0.5, easing::cubic_out);
        assert_eq!(progress_at(10.0), 0.0);
        assert_eq!(progress_at(9.0), 0.0);
        assert_eq!(progress_at(10.5), 1.0);
        let half = progress_at(10.25);
        assert!(half > 0.5 && half < 1.0, "{half}");
    }

    #[test]
    fn slide_stretches() {
        let from = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(100.0, 30.0));
        let to = Rect::from_min_max(egui::pos2(200.0, 0.0), egui::pos2(260.0, 30.0));
        let slide = TabSlide {
            from,
            started_at: 0.0,
        };
        assert_eq!(slide.highlight_at(0.0, to), from);
        assert!(!slide.is_finished_at(0.0));

        let middle = slide.highlight_at(TAB_SLIDE_SECONDS / 2.0, to);
        assert!(!slide.is_finished_at(TAB_SLIDE_SECONDS / 2.0));
        let right_edge_progress = (middle.right() - 100.0) / 160.0;
        let left_edge_progress = middle.left() / 200.0;
        assert!(right_edge_progress > left_edge_progress, "{middle:?}");

        assert_eq!(slide.highlight_at(TAB_SLIDE_SECONDS, to), to);
        assert!(slide.is_finished_at(TAB_SLIDE_SECONDS));
    }
}
