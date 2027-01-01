use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};

use super::widgets::{Answer, Confirmation, SectionHeader};
use super::{BackupsApp, animation, format, logo, theme, widgets};
use crate::config::{Backup, Config, is_same_name};
use crate::engine;

const FIELD_BUTTON_WIDTH: f32 = 80.0;

/// What the user typed or clicked in the sections and is not in the configuration.
#[derive(Clone, Default)]
pub struct Form {
    /// It can differ from the name of the backup while it is not valid.
    pub name_input: String,
    pub name_error: Option<String>,
    pub is_confirming_delete: bool,
    pub ignore_input: String,
    /// Different each time that the window shows a backup. The egui state of the sections (undo
    /// history, scroll position, heights) depends on it, so that "Undo" in the name field does
    /// not bring the name of the previous backup.
    pub view_id: u64,
}

impl Form {
    pub fn for_selected_backup(config: &Config, view_id: u64) -> Self {
        let name = &config.selected_backup().name;
        Self {
            name_input: name.clone(),
            // The name can be wrong if the user edited `config.toml`.
            name_error: name_error(name, &config.unselected_names()),
            view_id,
            ..Self::default()
        }
    }
}

fn name_error(name: &str, other_names: &[String]) -> Option<String> {
    if let Err(e) = engine::validate_name(name) {
        return Some(e.to_string());
    }
    other_names
        .iter()
        .any(|other_name| is_same_name(other_name, name))
        .then(|| "Another backup has this name. Use a different name.".to_owned())
}

/// Copy of the previous backup while its sections move out of the window. The changes to it are
/// not kept.
pub struct OutgoingBackup {
    pub backup: Backup,
    pub form: Form,
    pub can_delete: bool,
    pub started_at: f64,
    /// 1.0 if the new backup is on the right of the previous one, -1.0 if it is on the left.
    pub direction: f32,
}

struct OutgoingFrame {
    progress: f32,
    direction: f32,
    height: f32,
}

impl BackupsApp {
    pub(super) fn header(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::ICON_GAP;
            logo::paint(ui);
            theme::line_group(ui, |ui| {
                ui.label(RichText::new("Backups App").heading().color(theme::TEXT));
                ui.label(
                    RichText::new("Save your folders to a ZIP file.")
                        .size(13.0)
                        .color(theme::TEXT_WEAK),
                );
            });
        });
    }

    /// After a change of backup, the sections of the previous backup move out of the window to
    /// one side, and the new ones come in from the other side.
    pub(super) fn sections(&mut self, ui: &mut egui::Ui, busy: bool) {
        let width = ui.available_width();
        let top_left = ui.cursor().min;
        let offscreen_distance = width + 2.0 * theme::WINDOW_MARGIN;

        let outgoing = self.outgoing_sections(ui, offscreen_distance, busy);
        let offset_x = outgoing.as_ref().map_or(0.0, |outgoing| {
            outgoing.direction * (1.0 - outgoing.progress) * offscreen_distance
        });
        let other_names = self.config.unselected_names();
        let can_delete = self.config.has_several_backups();
        let view_id = self.form.view_id;
        let position = top_left + egui::vec2(offset_x, 0.0);
        let (incoming_height, changes) = show_floating(ui, view_id, position, width, |ui| {
            Sections {
                backup: self.config.selected_backup_mut(),
                form: &mut self.form,
                other_names: &other_names,
                can_delete,
                busy,
                can_open_dialogs: true,
                animate_height: outgoing.is_none(),
            }
            .show(ui)
        });
        let height = outgoing.map_or(incoming_height, |outgoing| {
            animation::interpolate(outgoing.height, incoming_height, outgoing.progress)
        });
        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());

        if changes.backup_edited {
            self.save_config();
        }
        if changes.delete_confirmed {
            self.switch_backup(animation::now(ui), Config::remove_selected);
        }
    }

    fn outgoing_sections(
        &mut self,
        ui: &mut egui::Ui,
        offscreen_distance: f32,
        busy: bool,
    ) -> Option<OutgoingFrame> {
        let outgoing = self.outgoing_backup.as_mut()?;
        let direction = outgoing.direction;
        let progress = animation::eased_progress(
            animation::now(ui),
            outgoing.started_at,
            animation::BACKUP_SWITCH_SECONDS,
            egui::emath::easing::cubic_in_out,
        );
        let view_id = outgoing.form.view_id;
        let offset_x = -direction * progress * offscreen_distance;
        let position = ui.cursor().min + egui::vec2(offset_x, 0.0);
        let width = ui.available_width();
        let (height, _) = show_floating(ui, view_id, position, width, |ui| {
            Sections {
                backup: &mut outgoing.backup,
                form: &mut outgoing.form,
                other_names: &[],
                can_delete: outgoing.can_delete,
                busy,
                can_open_dialogs: false,
                animate_height: false,
            }
            .show(ui)
        });
        if progress < 1.0 {
            ui.ctx().request_repaint();
        } else {
            self.outgoing_backup = None;
        }
        Some(OutgoingFrame {
            progress,
            direction,
            height,
        })
    }
}

/// The contents do not take space in `ui`. Returns their height.
fn show_floating<R>(
    ui: &mut egui::Ui,
    view_id: u64,
    position: egui::Pos2,
    width: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> (f32, R) {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("sections", view_id))
            .max_rect(egui::Rect::from_min_size(
                position,
                egui::vec2(width, f32::INFINITY),
            ))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.spacing_mut().item_spacing.y = theme::BOX_GAP;
    let inner = add_contents(&mut child);
    (child.min_rect().height(), inner)
}

#[derive(Default)]
struct Changes {
    backup_edited: bool,
    delete_confirmed: bool,
}

struct Sections<'a> {
    backup: &'a mut Backup,
    form: &'a mut Form,
    other_names: &'a [String],
    can_delete: bool,
    busy: bool,
    can_open_dialogs: bool,
    animate_height: bool,
}

impl Sections<'_> {
    fn show(mut self, ui: &mut egui::Ui) -> Changes {
        let mut changes = Changes::default();
        self.name_section(ui, &mut changes);
        self.sources_section(ui, &mut changes);
        self.ignored_section(ui, &mut changes);
        self.destination_section(ui, &mut changes);
        changes
    }

    fn name_section(&mut self, ui: &mut egui::Ui, changes: &mut Changes) {
        let header = SectionHeader {
            step: 1,
            title: "Name",
            subtitle: "Each ZIP file of this backup starts with this name.",
            count: None,
        };
        widgets::section(ui, header, self.animate_height, |ui| {
            self.name_row(ui, changes);
            self.name_error_or_file_name(ui);
            if self.form.is_confirming_delete && self.is_delete_enabled() {
                self.delete_confirmation(ui, changes);
            }
        });
    }

    fn is_delete_enabled(&self) -> bool {
        !self.busy && self.can_delete
    }

    fn name_row(&mut self, ui: &mut egui::Ui, changes: &mut Changes) {
        let size = egui::vec2(ui.available_width(), theme::CONTROL_HEIGHT);
        // Right to left: the button takes the space it needs, and the name field takes the rest.
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            self.delete_button(ui);
            let name_field = ui.add_enabled(
                !self.busy,
                text_field(&mut self.form.name_input, ui.available_width())
                    // The automatic id changes when the previous backup is out of the window,
                    // and the field would lose the focus.
                    .id_salt("name")
                    // The user can go over the limit, and then sees the error.
                    .char_limit(engine::NAME_MAX_CHARS + 2)
                    .hint_text("For example, documents"),
            );
            if name_field.changed() {
                self.apply_name_input(changes);
            }
        });
    }

    fn delete_button(&mut self, ui: &mut egui::Ui) {
        let mut button = ui.add_enabled(
            self.is_delete_enabled() && !self.form.is_confirming_delete,
            egui::Button::new("Delete").min_size(egui::vec2(FIELD_BUTTON_WIDTH, 0.0)),
        );
        if !self.can_delete {
            button = button.on_disabled_hover_text("You cannot delete the only backup.");
        }
        if button.clicked() {
            self.form.is_confirming_delete = true;
        }
    }

    /// Spaces at the start and the end are ignored, so that the user can type a name with spaces.
    fn apply_name_input(&mut self, changes: &mut Changes) {
        let name = self.form.name_input.trim();
        self.form.name_error = name_error(name, self.other_names);
        if self.form.name_error.is_none() && self.backup.name != name {
            self.backup.name = name.to_owned();
            changes.backup_edited = true;
        }
    }

    fn name_error_or_file_name(&self, ui: &mut egui::Ui) {
        let label = match &self.form.name_error {
            Some(error) => {
                egui::Label::new(theme::note_text(error).color(theme::Tone::Error.fg())).wrap()
            }
            None => egui::Label::new(theme::note_text(format!(
                "File name: {}-YYYY-MM-DD-HH-MM-SS.zip",
                self.backup.name
            )))
            .truncate(),
        };
        ui.add(label);
    }

    fn delete_confirmation(&mut self, ui: &mut egui::Ui, changes: &mut Changes) {
        let confirmation = Confirmation {
            question: &format!("Delete the settings of \"{}\"?", self.backup.name),
            explanation: "Backups App forgets the name, folders, exclusions and \
                          destination of this backup. It does not delete any ZIP file: \
                          the backups that it made stay in the destination folder.",
            yes: "Delete settings",
            no: "Keep them",
        };
        match widgets::confirm_banner(ui, confirmation) {
            Some(Answer::Yes) => changes.delete_confirmed = true,
            Some(Answer::No) => self.form.is_confirming_delete = false,
            None => {}
        }
    }

    fn sources_section(&mut self, ui: &mut egui::Ui, changes: &mut Changes) {
        let header = SectionHeader {
            step: 2,
            title: "Sources",
            subtitle: "Folders included in each backup.",
            count: non_zero(self.backup.sources.len()),
        };
        widgets::section(ui, header, self.animate_height, |ui| {
            if let Some(index) = self.source_list(ui) {
                self.backup.sources.remove(index);
                changes.backup_edited = true;
            }
            if widgets::add_button(ui, "Add folder", !self.busy).clicked()
                && let Some(folder) = self.pick_folder()
                && !self.backup.sources.contains(&folder)
            {
                self.backup.sources.push(folder);
                changes.backup_edited = true;
            }
        });
    }

    /// Returns the index of the source that the user removes.
    fn source_list(&self, ui: &mut egui::Ui) -> Option<usize> {
        if self.backup.sources.is_empty() {
            return None;
        }
        let mut removed_index = None;
        egui::ScrollArea::vertical()
            .max_height(200.0)
            .id_salt("sources")
            .show(ui, |ui| {
                for (index, source) in self.backup.sources.iter().enumerate() {
                    let remove_button = folder_row(ui, Some(source), |ui| {
                        widgets::remove_button(ui, !self.busy, 26.0)
                    });
                    if remove_button.clicked() {
                        removed_index = Some(index);
                    }
                }
            });
        removed_index
    }

    fn pick_folder(&self) -> Option<PathBuf> {
        if !self.can_open_dialogs {
            return None;
        }
        rfd::FileDialog::new().pick_folder()
    }

    fn ignored_section(&mut self, ui: &mut egui::Ui, changes: &mut Changes) {
        let header = SectionHeader {
            step: 3,
            title: "Exclusions",
            subtitle: "Names of files and folders that are not copied. Supports * and ?.",
            count: non_zero(self.backup.ignored.len()),
        };
        let (removed_index, add_requested) =
            widgets::section(ui, header, self.animate_height, |ui| {
                (self.ignored_chips(ui), self.ignore_input_row(ui))
            });

        if let Some(index) = removed_index {
            self.backup.ignored.remove(index);
            changes.backup_edited = true;
        }
        if add_requested {
            self.add_typed_patterns();
            changes.backup_edited = true;
        }
    }

    /// Returns the index of the pattern that the user removes.
    fn ignored_chips(&self, ui: &mut egui::Ui) -> Option<usize> {
        if self.backup.ignored.is_empty() {
            return None;
        }
        let mut removed_index = None;
        ui.horizontal_wrapped(|ui| {
            for (index, pattern) in self.backup.ignored.iter().enumerate() {
                if widgets::removable_chip(ui, pattern, !self.busy).clicked() {
                    removed_index = Some(index);
                }
            }
        });
        removed_index
    }

    /// Returns `true` if the user adds the typed patterns.
    fn ignore_input_row(&mut self, ui: &mut egui::Ui) -> bool {
        ui.horizontal(|ui| {
            let field_width =
                ui.available_width() - FIELD_BUTTON_WIDTH - ui.spacing().item_spacing.x;
            let pattern_field = ui.add_enabled(
                !self.busy,
                text_field(&mut self.form.ignore_input, field_width)
                    .id_salt("pattern")
                    .font(egui::TextStyle::Monospace)
                    .hint_text("Add a pattern, for example *.log"),
            );
            let enter_pressed =
                pattern_field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if enter_pressed {
                pattern_field.request_focus();
            }
            let can_add = !self.busy && !self.form.ignore_input.trim().is_empty();
            let add_button = ui.add_enabled(
                can_add,
                egui::Button::new("Add").min_size(egui::vec2(FIELD_BUTTON_WIDTH, 0.0)),
            );
            enter_pressed || add_button.clicked()
        })
        .inner
    }

    fn add_typed_patterns(&mut self) {
        let patterns = &mut self.backup.ignored;
        for typed in split_patterns(&self.form.ignore_input) {
            if !patterns
                .iter()
                .any(|pattern| pattern.eq_ignore_ascii_case(typed))
            {
                patterns.push(typed.to_owned());
            }
        }
        self.form.ignore_input.clear();
    }

    fn destination_section(&mut self, ui: &mut egui::Ui, changes: &mut Changes) {
        let header = SectionHeader {
            step: 4,
            title: "Destination",
            subtitle: "Folder where the ZIP file of each backup is saved.",
            count: None,
        };
        widgets::section(ui, header, self.animate_height, |ui| {
            let destination = self.backup.destination.as_deref();
            let button_text = match destination {
                Some(_) => "Change",
                None => "Choose",
            };
            let button = folder_row(ui, destination, |ui| {
                ui.add_enabled(!self.busy, egui::Button::new(button_text))
            });
            if button.clicked()
                && let Some(folder) = self.pick_folder()
            {
                self.backup.destination = Some(folder);
                changes.backup_edited = true;
            }
        });
    }
}

fn non_zero(count: usize) -> Option<usize> {
    (count > 0).then_some(count)
}

fn text_field(text: &mut String, width: f32) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text)
        .desired_width(width)
        .min_size(egui::vec2(0.0, theme::CONTROL_HEIGHT))
        .align(egui::Align2::LEFT_CENTER)
        .margin(egui::Margin::symmetric(10, 0))
}

fn split_patterns(text: &str) -> impl Iterator<Item = &str> {
    text.split([',', '\n'])
        .map(str::trim)
        .filter(|pattern| !pattern.is_empty())
}

fn folder_row<R>(
    ui: &mut egui::Ui,
    folder: Option<&Path>,
    add_right_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(theme::INSET_BG)
        .stroke(egui::Stroke::new(1.0, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(theme::RADIUS_SMALL))
        .inner_margin(theme::margin(theme::ITEM_GAP))
        .show(ui, |ui| {
            let (_, right) = egui::Sides::new().shrink_left().truncate().show(
                ui,
                |ui| {
                    ui.spacing_mut().item_spacing.x = theme::ICON_GAP;
                    widgets::folder_icon(ui, folder.is_some());
                    folder_name_and_parent(ui, folder);
                },
                add_right_contents,
            );
            right
        })
        .inner
}

fn folder_name_and_parent(ui: &mut egui::Ui, folder: Option<&Path>) {
    let (title, detail, title_color) = match folder {
        Some(folder) => {
            let (name, parent) = format::split_path(folder);
            (name, parent, theme::TEXT)
        }
        None => (
            "No destination folder".to_owned(),
            "Choose where to save the backups.".to_owned(),
            theme::TEXT_WEAK,
        ),
    };
    theme::line_group(ui, |ui| {
        ui.add(egui::Label::new(theme::semibold_text(title).color(title_color)).truncate());
        ui.add(
            egui::Label::new(RichText::new(detail).size(12.0).color(theme::TEXT_WEAK)).truncate(),
        );
    });
}
