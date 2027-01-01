mod animation;
mod format;
#[cfg(test)]
mod icon;
mod logo;
#[cfg(test)]
mod screenshots;
mod sections;
mod status;
mod task;
#[cfg(test)]
mod tests;
mod theme;
mod widgets;

use std::time::Duration;

use eframe::egui;

use crate::config::{Config, LastBackup};
use crate::engine::{self, Outcome, Report};
use task::Task;

pub use theme::apply as apply_theme;

/// Initial window size, in points.
pub const WINDOW_SIZE: [f32; 2] = [600.0, 820.0];

pub struct BackupsApp {
    config: Config,
    task: Option<Task>,
    result: Option<Outcome>,
    error: Option<String>,
    /// Why `config.toml` could not be loaded. While it is set, the configuration is not saved,
    /// so that the user's file is not replaced.
    config_error: Option<String>,
    /// If `false`, configuration changes are not written to disk (screenshots).
    persist: bool,
    fields: sections::Fields,
    /// Highlight of the selected tab in the last frame, relative to the top-left corner of the
    /// tabs. `None` before the first frame.
    tab_highlight: Option<egui::Rect>,
    tab_slide: Option<animation::Slide>,
    /// The window opened or the selection changed: scroll the tab bar to show the selected tab.
    show_selected_tab: bool,
    /// Change of backup while the sections move. `None` when the sections do not move.
    switch: Option<sections::Switch>,
}

impl BackupsApp {
    pub fn new() -> Self {
        match Config::load() {
            Ok(config) => Self::with_config(config, true),
            Err(e) => Self {
                config_error: Some(format!("{e:#}")),
                ..Self::with_config(Config::default(), false)
            },
        }
    }

    fn with_config(config: Config, persist: bool) -> Self {
        Self {
            fields: sections::Fields::new(&config, 0),
            tab_highlight: None,
            tab_slide: None,
            show_selected_tab: true,
            switch: None,
            config,
            task: None,
            result: None,
            error: None,
            config_error: None,
            persist,
        }
    }

    fn save(&mut self) {
        if !self.persist || self.config_error.is_some() {
            return;
        }
        if let Err(e) = self.config.save() {
            self.error = Some(format!("{e:#}"));
        }
    }

    /// Shows the backup `index`. The messages of the previous backup are removed. `now` is the
    /// time of the frame, for the animations.
    fn select(&mut self, index: usize, now: f64) {
        self.switch_backup(now, |config| config.selected = index);
    }

    /// Changes the selected backup with `change` and starts the animations: the tab highlight
    /// moves, and the sections of the previous backup move out of the window.
    fn switch_backup(&mut self, now: f64, change: impl FnOnce(&mut Config)) {
        let previous = self.config.selected;
        let had_several = self.config.backups.len() > 1;
        let outgoing = self.config.current().clone();
        let outgoing_fields = std::mem::take(&mut self.fields);
        let view = outgoing_fields.view + 1;
        change(&mut self.config);
        let direction = if self.config.selected < previous {
            -1.0
        } else {
            1.0
        };
        self.switch = Some(sections::Switch {
            backup: outgoing,
            fields: outgoing_fields,
            can_delete: had_several,
            started: now,
            direction,
        });
        self.fields = sections::Fields::new(&self.config, view);
        self.show_selected_tab = true;
        self.tab_slide = self
            .tab_highlight
            .map(|from| animation::Slide { from, started: now });
        self.error = None;
        self.result = None;
        self.save();
    }

    fn start(&mut self, ctx: &egui::Context) {
        let backup = self.config.current();
        if let Some(e) = &self.fields.name_error {
            self.error = Some(e.clone());
            return;
        }
        let Some(dest) = backup.destination.clone() else {
            self.error = Some("Choose a destination folder.".into());
            return;
        };
        // Validate before spawning the thread to report errors immediately.
        if let Err(e) = engine::validate(&backup.sources, &dest) {
            self.error = Some(format!("{e:#}"));
            return;
        }
        self.error = None;
        self.result = None;
        self.fields.confirm_delete = false;
        self.task = Some(Task::spawn(
            ctx,
            backup.name.clone(),
            backup.sources.clone(),
            dest,
            engine::Ignore::new(&backup.ignored),
        ));
    }

    fn poll(&mut self) {
        let Some(outcome) = self.task.as_mut().and_then(Task::poll) else {
            return;
        };
        self.task = None;
        if let Outcome::Done(report) = &outcome {
            // The backups cannot change while a task runs, so the current one started it.
            self.config.current_mut().last_backup = Some(last_backup(report));
            self.save();
        }
        self.result = Some(outcome);
    }
}

fn last_backup(report: &Report) -> LastBackup {
    LastBackup {
        name: report
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        date: report.started,
        size: report.size,
    }
}

impl eframe::App for BackupsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        if self.task.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }

        egui::Panel::bottom("actions")
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::CARD)
                    .stroke(egui::Stroke::new(1.0, theme::BORDER))
                    .inner_margin(egui::Margin::symmetric(
                        theme::GUTTER as i8,
                        theme::PAD as i8,
                    )),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = theme::PAD;
                self.messages(ui);
                self.action_bar(ui);
            });

        // After the action bar, which can start a backup: from then on, the backups cannot change.
        let busy = self.task.is_some();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(theme::margin(theme::GUTTER))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = theme::PAD;
                                self.header(ui);
                                self.backups_tabs(ui, busy);
                                self.sections(ui, busy);
                            });
                    });
            });
    }
}
