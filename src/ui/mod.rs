mod animation;
mod format;
#[cfg(test)]
mod icon;
mod logo;
#[cfg(test)]
mod screenshots;
mod sections;
mod status;
mod tabs;
mod task;
#[cfg(test)]
mod tests;
mod theme;
mod widgets;

use std::time::Duration;

use eframe::egui;

use crate::config::{Config, LastBackup};
use crate::engine::{self, BackupJob, IgnorePatterns, Outcome, Report};
use sections::{Form, OutgoingBackup};
use tabs::TabBar;
use task::Task;

pub use theme::apply as apply_theme;

/// Initial size, in points.
pub const WINDOW_SIZE: [f32; 2] = [600.0, 820.0];

pub struct BackupsApp {
    config: Config,
    task: Option<Task>,
    outcome: Option<Outcome>,
    error: Option<String>,
    /// While it is set, the configuration is not saved, so that the user's file is not replaced.
    config_load_error: Option<String>,
    saves_config: bool,
    form: Form,
    tab_bar: TabBar,
    outgoing_backup: Option<OutgoingBackup>,
}

impl BackupsApp {
    pub fn new() -> Self {
        match Config::load() {
            Ok(config) => Self::with_config(config),
            Err(e) => Self {
                config_load_error: Some(format!("{e:#}")),
                ..Self::with_config(Config::default())
            },
        }
    }

    fn with_config(config: Config) -> Self {
        Self {
            form: Form::for_selected_backup(&config, 0),
            tab_bar: TabBar::new(),
            outgoing_backup: None,
            config,
            task: None,
            outcome: None,
            error: None,
            config_load_error: None,
            saves_config: true,
        }
    }

    #[cfg(test)]
    fn without_saving(config: Config) -> Self {
        Self {
            saves_config: false,
            ..Self::with_config(config)
        }
    }

    fn save_config(&mut self) {
        if !self.saves_config || self.config_load_error.is_some() {
            return;
        }
        if let Err(e) = self.config.save() {
            self.error = Some(format!("{e:#}"));
        }
    }

    fn select_backup(&mut self, index: usize, now: f64) {
        self.switch_backup(now, |config| config.selected = index);
    }

    fn switch_backup(&mut self, now: f64, change_selection: impl FnOnce(&mut Config)) {
        let previous_index = self.config.selected;
        let previous_backup = self.config.selected_backup().clone();
        let could_delete = self.config.has_several_backups();
        change_selection(&mut self.config);

        let next_view_id = self.form.view_id + 1;
        let next_form = Form::for_selected_backup(&self.config, next_view_id);
        self.outgoing_backup = Some(OutgoingBackup {
            backup: previous_backup,
            form: std::mem::replace(&mut self.form, next_form),
            can_delete: could_delete,
            started_at: now,
            direction: if self.config.selected < previous_index {
                -1.0
            } else {
                1.0
            },
        });
        self.tab_bar.selection_changed(now);
        self.clear_messages();
        self.save_config();
    }

    fn clear_messages(&mut self) {
        self.error = None;
        self.outcome = None;
    }

    fn start_backup(&mut self, ctx: &egui::Context) {
        match self.validated_job() {
            Ok(job) => {
                self.clear_messages();
                self.form.is_confirming_delete = false;
                self.task = Some(Task::spawn(ctx, job));
            }
            Err(message) => self.error = Some(message),
        }
    }

    /// The engine also validates the job, but here the user sees the error immediately.
    fn validated_job(&self) -> Result<BackupJob, String> {
        if let Some(name_error) = &self.form.name_error {
            return Err(name_error.clone());
        }
        let backup = self.config.selected_backup();
        let destination = backup
            .destination
            .clone()
            .ok_or("Choose a destination folder.")?;
        engine::validate_folders(&backup.sources, &destination).map_err(|e| format!("{e:#}"))?;
        Ok(BackupJob {
            name: backup.name.clone(),
            sources: backup.sources.clone(),
            destination,
            ignore: IgnorePatterns::new(&backup.ignored),
        })
    }

    fn poll_task(&mut self) {
        let Some(outcome) = self.task.as_mut().and_then(Task::poll) else {
            return;
        };
        self.task = None;
        if let Outcome::Done(report) = &outcome {
            // The backups cannot change while a task runs, so the selected one started it.
            self.config.selected_backup_mut().last_backup = Some(last_backup_from(report));
            self.save_config();
        }
        self.outcome = Some(outcome);
    }

    fn bottom_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("actions")
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::CARD_BG)
                    .stroke(egui::Stroke::new(1.0, theme::BORDER))
                    .inner_margin(egui::Margin::symmetric(
                        theme::WINDOW_MARGIN as i8,
                        theme::BOX_PADDING as i8,
                    )),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = theme::BOX_GAP;
                self.messages(ui);
                self.action_bar(ui);
            });
    }

    fn main_panel(&mut self, ui: &mut egui::Ui) {
        let busy = self.task.is_some();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::WINDOW_BG))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(theme::margin(theme::WINDOW_MARGIN))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = theme::BOX_GAP;
                                self.header(ui);
                                self.backup_tabs(ui, busy);
                                self.sections(ui, busy);
                            });
                    });
            });
    }
}

fn last_backup_from(report: &Report) -> LastBackup {
    LastBackup {
        name: report
            .zip_path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        date: report.started_at,
        size: report.zip_bytes,
    }
}

impl eframe::App for BackupsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_task();
        if self.task.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        // The bottom panel goes first because it can start a backup: from then on, the main panel
        // must not change the backups.
        self.bottom_panel(ui);
        self.main_panel(ui);
    }
}
