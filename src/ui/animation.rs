//! Durations and progress of the animations that show a change of backup.
//!
//! The times are `egui::InputState::time`, in seconds.

use eframe::egui::{self, Id, Rect, emath::easing};

/// Movement of the highlight from the previous tab to the selected tab.
pub const TAB: f64 = 0.4;
/// Movement of the sections of the previous backup out of the window, and of the new ones in.
pub const SWITCH: f64 = 0.5;
/// Change of the height of a section.
const RESIZE: f64 = 0.35;
/// Fade of the background of a tab when the pointer moves on it or off it.
pub const HOVER: f32 = 0.15;

/// Eased progress from 0.0 to 1.0 of an animation that starts `delay` seconds after
/// `started`. 1.0 means that the animation is complete.
pub fn progress(now: f64, started: f64, delay: f64, duration: f64, ease: fn(f32) -> f32) -> f32 {
    let t = ((now - started - delay) / duration).clamp(0.0, 1.0) as f32;
    ease(t)
}

fn now(ui: &egui::Ui) -> f64 {
    ui.input(|i| i.time)
}

/// Movement of the tab highlight to the selected tab.
pub struct Slide {
    /// Highlight when the selection changed, relative to the top-left corner of the tabs.
    pub from: Rect,
    pub started: f64,
}

impl Slide {
    /// Highlight at `now`, and `true` when it is at `to`. The front edge moves first and the
    /// back edge follows it, so the highlight stretches and then contracts.
    pub fn at(&self, to: Rect, now: f64) -> (Rect, bool) {
        let part = TAB * 0.75;
        let front = progress(now, self.started, 0.0, part, easing::cubic_in_out);
        let back = progress(now, self.started, TAB - part, part, easing::cubic_in_out);
        let (left, right) = if to.center().x >= self.from.center().x {
            (back, front)
        } else {
            (front, back)
        };
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let middle = (front + back) / 2.0;
        let rect = Rect::from_min_max(
            egui::pos2(
                lerp(self.from.left(), to.left(), left),
                lerp(self.from.top(), to.top(), middle),
            ),
            egui::pos2(
                lerp(self.from.right(), to.right(), right),
                lerp(self.from.bottom(), to.bottom(), middle),
            ),
        );
        (rect, back >= 1.0)
    }
}

/// Change of the height of a box from `from` to `to`, in points.
#[derive(Clone, Copy)]
struct Resize {
    from: f32,
    to: f32,
    started: f64,
    /// Width of the box. When the window changes width, the height changes immediately, so
    /// that the box does not move after the edge of the window.
    width: f32,
}

impl Resize {
    fn at(&self, now: f64) -> f32 {
        let t = progress(now, self.started, 0.0, RESIZE, easing::cubic_out);
        self.from + (self.to - self.from) * t
    }
}

/// Height of the box `id` in this frame, before its contents are laid out. `None` the first
/// time.
pub fn shown_height(ui: &egui::Ui, id: Id) -> Option<f32> {
    let resize = ui.data(|d| d.get_temp::<Resize>(id))?;
    Some(resize.at(now(ui)))
}

/// Records `natural`, the height of the contents in this frame, and returns the height to
/// allocate. When `natural` changes and `animate` is `true`, the height moves to it gradually.
pub fn resize(ui: &egui::Ui, id: Id, natural: f32, width: f32, animate: bool) -> f32 {
    let now = now(ui);
    let previous = ui.data(|d| d.get_temp::<Resize>(id));
    let resize = match previous {
        Some(r) if !animate || r.width != width => None,
        Some(r) if r.to == natural => Some(r),
        Some(r) => Some(Resize {
            from: r.at(now),
            to: natural,
            started: now,
            width,
        }),
        None => None,
    }
    .unwrap_or(Resize {
        from: natural,
        to: natural,
        started: now,
        width,
    });
    ui.data_mut(|d| d.insert_temp(id, resize));
    let height = resize.at(now);
    if height != natural {
        ui.ctx().request_repaint();
    }
    height
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_limits() {
        let p = |now, delay| progress(now, 10.0, delay, 0.5, easing::cubic_out);
        assert_eq!(p(10.0, 0.0), 0.0);
        assert_eq!(p(9.0, 0.0), 0.0);
        assert_eq!(p(10.5, 0.0), 1.0);
        assert_eq!(p(10.2, 0.2), 0.0);
        let half = p(10.25, 0.0);
        assert!(half > 0.5 && half < 1.0, "{half}");
    }

    #[test]
    fn slide_stretches() {
        let from = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(100.0, 30.0));
        let to = Rect::from_min_max(egui::pos2(200.0, 0.0), egui::pos2(260.0, 30.0));
        let slide = Slide { from, started: 0.0 };
        assert_eq!(slide.at(to, 0.0), (from, false));
        let (middle, done) = slide.at(to, TAB / 2.0);
        assert!(!done);
        // Moving right, the right edge has moved a larger part of its distance.
        let right = (middle.right() - 100.0) / 160.0;
        let left = middle.left() / 200.0;
        assert!(right > left, "{middle:?}");
        assert_eq!(slide.at(to, TAB), (to, true));
    }
}
