use std::path::Path;

use eframe::egui::{self, RichText};

use super::theme::{self, Tone};
use super::widgets::{self, Answer};
use super::{BackupsApp, format};
use crate::config::LastBackup;
use crate::engine::{LowSpace, Outcome, Progress, Report};

const PRIMARY_BUTTON_WIDTH: f32 = 160.0;
const CANCEL_BUTTON_WIDTH: f32 = 110.0;

impl BackupsApp {
    pub(super) fn messages(&mut self, ui: &mut egui::Ui) {
        if let Some(error) = &self.config_load_error {
            widgets::banner(ui, Tone::Warn, "Your settings are not saved", |ui| {
                widgets::paragraph(ui, error);
                widgets::note(
                    ui,
                    "Backups App does not change this file. Fix or delete it, \
                     then open Backups App again.",
                );
            });
        }
        if let Some(error) = &self.error {
            widgets::banner(ui, Tone::Error, error, |_| {});
        }
        if let Some(question) = self.task.as_ref().and_then(|task| task.question.as_ref()) {
            low_space_banner(ui, question.low_space);
        }
        if let Some(outcome) = &self.outcome {
            outcome_banner(ui, outcome);
        }
    }

    pub(super) fn action_bar(&mut self, ui: &mut egui::Ui) {
        match &mut self.task {
            Some(task) if task.question.is_some() => {
                if let Some(answer) = low_space_buttons(ui) {
                    task.answer(answer);
                }
            }
            Some(task) => {
                if running_bar(ui, task.progress.as_ref()).clicked() {
                    task.cancel();
                }
            }
            None => {
                let last_backup = self.config.selected_backup().last_backup.as_ref();
                if idle_bar(ui, last_backup).clicked() {
                    self.start_backup(ui.ctx());
                }
            }
        }
    }
}

fn low_space_banner(ui: &mut egui::Ui, low_space: LowSpace) {
    widgets::banner(ui, Tone::Warn, "The backup may not fit", |ui| {
        widgets::paragraph(
            ui,
            &format!(
                "Your files use {}, but the destination has only {} free.",
                format::size(low_space.uncompressed_bytes),
                format::size(low_space.free_bytes)
            ),
        );
        widgets::note(
            ui,
            "The ZIP is compressed, so it can be smaller than your files. If the disk \
             becomes full, the backup stops and the incomplete file is removed.",
        );
    });
}

fn low_space_buttons(ui: &mut egui::Ui) -> Option<Answer> {
    let (_, answer) = egui::Sides::new().show(
        ui,
        |_| {},
        |ui| {
            if widgets::primary_button(ui, "Back up anyway", PRIMARY_BUTTON_WIDTH).clicked() {
                return Some(Answer::Yes);
            }
            widgets::secondary_button(ui, "Cancel", CANCEL_BUTTON_WIDTH)
                .clicked()
                .then_some(Answer::No)
        },
    );
    answer
}

fn outcome_banner(ui: &mut egui::Ui, outcome: &Outcome) {
    match outcome {
        Outcome::Done(report) => done_banner(ui, report),
        Outcome::Cancelled => {
            widgets::banner(ui, Tone::Info, "Backup cancelled", |ui| {
                ui.label(RichText::new("No file was created.").color(theme::TEXT_WEAK));
            });
        }
        Outcome::Failed(reason) => {
            widgets::banner(ui, Tone::Error, "The backup failed", |ui| {
                widgets::paragraph(ui, reason);
            });
        }
    }
}

fn done_banner(ui: &mut egui::Ui, report: &Report) {
    widgets::banner(ui, Tone::Success, "Backup complete", |ui| {
        theme::line_group(ui, |ui| {
            let zip_path = report.zip_path.display().to_string();
            ui.add(egui::Label::new(RichText::new(zip_path).color(theme::TEXT)).truncate());
            ui.label(theme::note_text(format!(
                "{} files · {}",
                format::count(report.copied_files),
                format::size(report.zip_bytes)
            )));
        });
        if !report.skipped.is_empty() {
            skipped_warning(ui, report);
        }
        if !report.too_long_for_explorer.is_empty() {
            too_long_for_explorer_warning(ui, report);
        }
        if ui.button("Open destination folder").clicked()
            && let Some(destination) = report.zip_path.parent()
        {
            open_folder(destination);
        }
    });
}

fn skipped_warning(ui: &mut egui::Ui, report: &Report) {
    theme::line_group(ui, |ui| {
        warning_title(
            ui,
            format::plural(report.skipped.len(), "file skipped", "files skipped"),
        );
        scrollable_lines(
            ui,
            "skipped",
            report
                .skipped
                .iter()
                .map(|skipped| format!("{} — {}", skipped.path.display(), skipped.reason)),
        );
    });
}

fn too_long_for_explorer_warning(ui: &mut egui::Ui, report: &Report) {
    theme::line_group(ui, |ui| {
        warning_title(
            ui,
            format::plural(
                report.too_long_for_explorer.len(),
                "path too long for Windows Explorer",
                "paths too long for Windows Explorer",
            ),
        );
        widgets::note(
            ui,
            "They were copied, but Explorer cannot open the ZIP. \
             Open it with 7-Zip or shorten these names.",
        );
        scrollable_lines(
            ui,
            "long_names",
            report
                .too_long_for_explorer
                .iter()
                .map(|path| path.display().to_string()),
        );
    });
}

fn warning_title(ui: &mut egui::Ui, text: String) {
    ui.label(theme::semibold_text(text).color(Tone::Warn.fg()));
}

fn scrollable_lines(ui: &mut egui::Ui, id: &str, lines: impl Iterator<Item = String>) {
    // A whole number of lines, so that no line is cut at the bottom edge.
    const VISIBLE_LINES: f32 = 5.0;
    const FONT_SIZE: f32 = 12.0;

    let line_height =
        ui.fonts_mut(|fonts| fonts.row_height(&egui::FontId::proportional(FONT_SIZE)));
    let max_height = VISIBLE_LINES * line_height + (VISIBLE_LINES - 1.0) * theme::LINE_GAP;
    // Solid bar: the default floating bar is almost invisible until hovered, and the user
    // would not know that the list has more lines.
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    egui::ScrollArea::vertical()
        .max_height(max_height)
        .id_salt(id)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = theme::LINE_GAP;
            for line in lines {
                let text = RichText::new(line).size(FONT_SIZE).color(theme::TEXT);
                ui.add(egui::Label::new(text).truncate());
            }
        });
}

/// Returns the "Cancel" button.
fn running_bar(ui: &mut egui::Ui, progress: Option<&Progress>) -> egui::Response {
    if let Some(progress) = progress {
        copied_percentage(ui, progress.copied_fraction());
    }
    let (_, cancel_button) = egui::Sides::new().shrink_left().truncate().show(
        ui,
        |ui| match progress {
            Some(progress) => copied_totals(ui, progress),
            None => {
                ui.add(egui::Spinner::new().color(theme::ACCENT));
                ui.label(RichText::new("Preparing the backup…").color(theme::TEXT));
            }
        },
        |ui| widgets::secondary_button(ui, "Cancel", CANCEL_BUTTON_WIDTH),
    );
    cancel_button
}

fn copied_percentage(ui: &mut egui::Ui, fraction: f32) {
    // Row with the height of its text, not of a control.
    ui.spacing_mut().interact_size.y = 0.0;
    egui::Sides::new().show(
        ui,
        |ui| {
            ui.label(theme::semibold_text("Copying…").color(theme::TEXT));
        },
        |ui| {
            let percentage = format!("{:.0}%", fraction * 100.0);
            ui.label(theme::semibold_text(percentage).color(theme::ACCENT));
        },
    );
    widgets::progress_bar(ui, fraction);
    ui.spacing_mut().interact_size.y = theme::CONTROL_HEIGHT;
}

fn copied_totals(ui: &mut egui::Ui, progress: &Progress) {
    theme::line_group(ui, |ui| {
        let totals = format!(
            "{} of {} files · {} of {}",
            format::count(progress.copied_files),
            format::count(progress.total_files),
            format::size(progress.copied_bytes),
            format::size(progress.total_bytes)
        );
        ui.label(theme::note_text(totals).color(theme::TEXT));
        let current_file = RichText::new(progress.current_file.display().to_string())
            .size(12.0)
            .color(theme::TEXT_WEAK);
        ui.add(egui::Label::new(current_file).truncate());
    });
}

/// Returns the "Back up now" button.
fn idle_bar(ui: &mut egui::Ui, last_backup: Option<&LastBackup>) -> egui::Response {
    let (_, start_button) = egui::Sides::new().shrink_left().truncate().show(
        ui,
        |ui| last_backup_summary(ui, last_backup),
        |ui| widgets::primary_button(ui, "Back up now", PRIMARY_BUTTON_WIDTH),
    );
    start_button
}

fn last_backup_summary(ui: &mut egui::Ui, last_backup: Option<&LastBackup>) {
    theme::line_group(ui, |ui| {
        ui.label(
            RichText::new("LAST BACKUP")
                .size(11.0)
                .extra_letter_spacing(0.8)
                .color(theme::TEXT_WEAK),
        );
        match last_backup {
            Some(last_backup) => {
                let date_and_size = format!(
                    "{} · {}",
                    format::date(last_backup.date),
                    format::size(last_backup.size)
                );
                ui.label(RichText::new(date_and_size).color(theme::TEXT))
                    .on_hover_text(&last_backup.name);
            }
            None => {
                ui.label(RichText::new("No backups yet").color(theme::TEXT));
            }
        }
    });
}

fn open_folder(folder: &Path) {
    // Absolute path: with only "explorer", Windows looks first in the folder of the
    // executable, and an `explorer.exe` next to `backups.exe` (for example, in Downloads)
    // would run instead of the real one.
    #[cfg(windows)]
    let file_manager = {
        let windows_folder = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        std::path::PathBuf::from(windows_folder).join("explorer.exe")
    };
    #[cfg(not(windows))]
    let file_manager = "xdg-open";
    let _ = std::process::Command::new(file_manager).arg(folder).spawn();
}
