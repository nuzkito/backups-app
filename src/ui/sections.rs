//! Header, tab bar and configuration sections of the main panel: name, sources, exclusions
//! and destination.

use std::path::Path;

use eframe::egui::{self, RichText};

use super::{BackupsApp, animation, format, logo, theme, widgets};
use crate::config::{Backup, Config, same_name};
use crate::engine;

impl BackupsApp {
    pub(super) fn header(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::GAP;
            logo::paint(ui);
            theme::lines(ui, |ui| {
                ui.label(RichText::new("Backups App").heading().color(theme::TEXT));
                ui.label(
                    RichText::new("Save your folders to a ZIP file.")
                        .size(13.0)
                        .color(theme::TEXT_WEAK),
                );
            });
        });
    }

    /// Tab bar: one tab for each backup and a tab that adds a backup. A green line under the
    /// selected tab slides to the new tab. When the tabs do not fit, the bar scrolls
    /// horizontally.
    pub(super) fn backups_tabs(&mut self, ui: &mut egui::Ui, busy: bool) {
        let mut select = None;
        let mut add = false;
        // The baseline goes under the indicator, but its position is known after the tabs.
        let baseline_slot = ui.painter().add(egui::Shape::Noop);
        let row = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = theme::TIGHT;
            // "New backup" stays visible on the right, and only the backup tabs scroll.
            let tabs_width = ui.available_width() - widgets::new_tab_width(ui) - theme::TIGHT;
            let bar = egui::ScrollArea::horizontal()
                .id_salt("backup-tabs")
                .max_width(tabs_width)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = theme::TIGHT;
                        let origin = ui.max_rect().min.to_vec2();
                        let mut selected_rect = None;
                        for (i, b) in self.config.backups.iter().enumerate() {
                            let selected = i == self.config.selected;
                            let response = widgets::tab(ui, i, &b.name, selected, !busy);
                            if selected {
                                if self.show_selected_tab {
                                    // With space for the fade, so that it does not cover the tab.
                                    let margin = egui::vec2(widgets::FADE_WIDTH, 0.0);
                                    ui.scroll_to_rect(response.rect.expand2(margin), None);
                                }
                                selected_rect = Some(response.rect.translate(-origin));
                            } else if response.clicked() {
                                select = Some(i);
                            }
                        }
                        if let Some(target) = selected_rect {
                            let rect = self.slide_tab_highlight(ui, target);
                            ui.painter()
                                .add(widgets::tab_indicator(rect.translate(origin)));
                        }
                    });
                });
            if widgets::new_tab(ui, !busy).clicked() {
                add = true;
            }
            // `inner_rect` can have more height than the tabs use.
            let rect = egui::Rect::from_min_size(
                bar.inner_rect.min,
                egui::vec2(bar.inner_rect.width(), bar.content_size.y),
            );
            // Show that more tabs are hidden on a side.
            let offset = bar.state.clamped_offset().x;
            if offset > 0.5 {
                widgets::fade_edge(ui, rect, egui::Align::Min);
            }
            if offset + rect.width() < bar.content_size.x - 0.5 {
                widgets::fade_edge(ui, rect, egui::Align::Max);
            }
        });
        self.show_selected_tab = false;
        let row = row.response.rect;
        ui.painter().set(
            baseline_slot,
            egui::Shape::hline(
                ui.max_rect().x_range(),
                row.bottom() - 0.5,
                egui::Stroke::new(1.0, theme::BORDER),
            ),
        );
        let now = ui.input(|i| i.time);
        if let Some(i) = select {
            self.select(i, now);
        }
        if add {
            self.switch_backup(now, Config::add);
        }
    }

    /// Position of the tab highlight in this frame: between the previous tab and `target`
    /// while it moves, and `target` after.
    fn slide_tab_highlight(&mut self, ui: &egui::Ui, target: egui::Rect) -> egui::Rect {
        let rect = match &self.tab_slide {
            Some(slide) => {
                let (rect, done) = slide.at(target, ui.input(|i| i.time));
                if done {
                    self.tab_slide = None;
                } else {
                    ui.ctx().request_repaint();
                }
                rect
            }
            None => target,
        };
        self.tab_highlight = Some(rect);
        rect
    }

    /// Sections of the selected backup. After a change of backup, the sections of the previous
    /// backup move out of the window to one side, and the new ones come in from the other side.
    pub(super) fn sections(&mut self, ui: &mut egui::Ui, busy: bool) {
        let width = ui.available_width();
        let top = ui.cursor().min;
        let now = ui.input(|i| i.time);
        // Far enough that the sections start and end outside the window.
        let distance = width + 2.0 * theme::GUTTER;

        let mut progress = None;
        let mut outgoing_height = 0.0;
        if let Some(switch) = &mut self.switch {
            let t = animation::progress(
                now,
                switch.started,
                0.0,
                animation::SWITCH,
                egui::emath::easing::cubic_in_out,
            );
            let x = -switch.direction * t * distance;
            let view = switch.fields.view;
            outgoing_height = layer(ui, view, top + egui::vec2(x, 0.0), width, |ui| {
                Sections {
                    backup: &mut switch.backup,
                    fields: &mut switch.fields,
                    other_names: &[],
                    can_delete: switch.can_delete,
                    busy,
                    frozen: true,
                    animate_height: false,
                }
                .show(ui);
            })
            .0;
            progress = Some((t, switch.direction));
            if t < 1.0 {
                ui.ctx().request_repaint();
            } else {
                self.switch = None;
            }
        }

        let other_names = self.config.other_names();
        let can_delete = self.config.backups.len() > 1;
        let x = progress.map_or(0.0, |(t, direction)| direction * (1.0 - t) * distance);
        let view = self.fields.view;
        let (height, actions) = layer(ui, view, top + egui::vec2(x, 0.0), width, |ui| {
            Sections {
                backup: self.config.current_mut(),
                fields: &mut self.fields,
                other_names: &other_names,
                can_delete,
                busy,
                frozen: false,
                animate_height: progress.is_none(),
            }
            .show(ui)
        });
        let height = match progress {
            Some((t, _)) => outgoing_height + (height - outgoing_height) * t,
            None => height,
        };
        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());

        if actions.changed {
            self.save();
        }
        if actions.delete {
            self.switch_backup(now, Config::remove_current);
        }
    }
}

/// Lays out `add_contents` from `pos`, with `width`, in a child `Ui` that does not take space in
/// `ui`. `view` identifies the contents (see `Fields::view`). Returns the height of the contents.
fn layer<R>(
    ui: &mut egui::Ui,
    view: u64,
    pos: egui::Pos2,
    width: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> (f32, R) {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("sections", view))
            .max_rect(egui::Rect::from_min_size(
                pos,
                egui::vec2(width, f32::INFINITY),
            ))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.spacing_mut().item_spacing.y = theme::PAD;
    let inner = add_contents(&mut child);
    (child.min_rect().height(), inner)
}

/// Values of the fields of the sections that are not in the configuration.
#[derive(Clone, Default)]
pub struct Fields {
    /// Text of the name field. It can differ from the name of the backup while it is not valid.
    pub name_input: String,
    /// Why `name_input` is not a valid name.
    pub name_error: Option<String>,
    /// The user clicked "Delete" and must confirm.
    pub confirm_delete: bool,
    pub ignore_input: String,
    /// Different each time that the window shows a backup. The egui state of the sections (undo
    /// history, scroll position, heights) depends on it, so that "Undo" in the name field does
    /// not bring the name of the previous backup.
    pub view: u64,
}

impl Fields {
    /// Fields for the selected backup. Its name can be wrong if the user edited `config.toml`.
    pub fn new(config: &Config, view: u64) -> Self {
        let name = &config.current().name;
        Self {
            name_input: name.clone(),
            name_error: name_error(name, &config.other_names()),
            view,
            ..Self::default()
        }
    }
}

/// Why a backup cannot have this name. Case is ignored in the comparison with the other names,
/// because Windows ignores it in file names.
fn name_error(name: &str, other_names: &[String]) -> Option<String> {
    match engine::check_name(name) {
        Err(e) => Some(e.to_string()),
        Ok(()) if other_names.iter().any(|n| same_name(n, name)) => {
            Some("Another backup has this name. Use a different name.".to_owned())
        }
        Ok(()) => None,
    }
}

/// Sections of the previous backup while they move out of the window. It is a copy: the
/// changes to it are not kept.
pub struct Switch {
    pub backup: Backup,
    pub fields: Fields,
    pub can_delete: bool,
    pub started: f64,
    /// 1.0 if the new backup is on the right of the previous one, -1.0 if it is on the left.
    pub direction: f32,
}

/// What the user did in the sections that the app must apply.
#[derive(Default)]
struct Actions {
    /// The backup changed and the configuration must be saved.
    changed: bool,
    /// The user confirmed the deletion of the backup.
    delete: bool,
}

/// Configuration sections of one backup.
struct Sections<'a> {
    backup: &'a mut Backup,
    fields: &'a mut Fields,
    /// Names of the other backups. The name of this backup must be different.
    other_names: &'a [String],
    /// `false` if it is the only backup.
    can_delete: bool,
    busy: bool,
    /// A copy that moves out of the window: no file dialogs open from it.
    frozen: bool,
    /// When the contents of a section change height, the section changes height gradually.
    animate_height: bool,
}

impl Sections<'_> {
    fn show(mut self, ui: &mut egui::Ui) -> Actions {
        let mut actions = Actions::default();
        self.name_section(ui, &mut actions);
        self.sources_section(ui, &mut actions);
        self.ignored_section(ui, &mut actions);
        self.destination_section(ui, &mut actions);
        actions
    }

    fn name_section(&mut self, ui: &mut egui::Ui, actions: &mut Actions) {
        let busy = self.busy;
        widgets::section(
            ui,
            1,
            self.animate_height,
            "Name",
            "Each ZIP file of this backup starts with this name.",
            None,
            |ui| {
                let deletable = !busy && self.can_delete;
                // Right to left: the button takes the space it needs, and the name field takes
                // the rest.
                let row = egui::vec2(ui.available_width(), theme::CONTROL_HEIGHT);
                let layout = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, layout, |ui| {
                    let mut delete = ui.add_enabled(
                        deletable && !self.fields.confirm_delete,
                        egui::Button::new("Delete").min_size(egui::Vec2::new(80.0, 0.0)),
                    );
                    if !self.can_delete {
                        delete =
                            delete.on_disabled_hover_text("You cannot delete the only backup.");
                    }
                    if delete.clicked() {
                        self.fields.confirm_delete = true;
                    }
                    let edit = ui.add_enabled(
                        !busy,
                        egui::TextEdit::singleline(&mut self.fields.name_input)
                            // The automatic id changes when the previous backup is out of the
                            // window, and the field would lose the focus.
                            .id_salt("name")
                            .char_limit(engine::NAME_MAX + 2)
                            .desired_width(ui.available_width())
                            .min_size(egui::Vec2::new(0.0, theme::CONTROL_HEIGHT))
                            .align(egui::Align2::LEFT_CENTER)
                            .margin(egui::Margin::symmetric(10, 0))
                            .hint_text("For example, documents"),
                    );
                    if edit.changed() {
                        self.rename(actions);
                    }
                });
                match &self.fields.name_error {
                    Some(e) => {
                        ui.add(
                            egui::Label::new(
                                RichText::new(e).size(12.5).color(theme::Tone::Error.fg()),
                            )
                            .wrap(),
                        );
                    }
                    None => {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "File name: {}-YYYY-MM-DD-HH-MM-SS.zip",
                                    self.backup.name
                                ))
                                .size(12.5)
                                .color(theme::TEXT_WEAK),
                            )
                            .truncate(),
                        );
                    }
                }
                if self.fields.confirm_delete && deletable {
                    let title = format!("Delete the settings of \"{}\"?", self.backup.name);
                    let text = "Backups App forgets the name, folders, exclusions and \
                                destination of this backup. It does not delete any ZIP file: \
                                the backups that it made stay in the destination folder.";
                    match confirm_banner(ui, &title, text, "Delete settings", "Keep them") {
                        Some(true) => actions.delete = true,
                        Some(false) => self.fields.confirm_delete = false,
                        None => {}
                    }
                }
            },
        );
    }

    /// Applies the text of the name field to the backup if it is a valid name. Spaces at the
    /// start and the end are ignored, so that the user can type a name with spaces.
    fn rename(&mut self, actions: &mut Actions) {
        let name = self.fields.name_input.trim();
        self.fields.name_error = name_error(name, self.other_names);
        if self.fields.name_error.is_none() && self.backup.name != name {
            self.backup.name = name.to_owned();
            actions.changed = true;
        }
    }

    fn sources_section(&mut self, ui: &mut egui::Ui, actions: &mut Actions) {
        let busy = self.busy;
        let count = self.backup.sources.len();
        widgets::section(
            ui,
            2,
            self.animate_height,
            "Sources",
            "Folders included in each backup.",
            (count > 0).then_some(count),
            |ui| {
                let mut remove = None;
                if count > 0 {
                    egui::ScrollArea::vertical()
                        .max_height(200.0)
                        .id_salt("sources")
                        .show(ui, |ui| {
                            for (i, s) in self.backup.sources.iter().enumerate() {
                                if folder_row(ui, Some(s), |ui| {
                                    widgets::remove_button(ui, !busy, 26.0)
                                })
                                .clicked()
                                {
                                    remove = Some(i);
                                }
                            }
                        });
                }
                if let Some(i) = remove {
                    self.backup.sources.remove(i);
                    actions.changed = true;
                }
                if widgets::add_button(ui, "Add folder", !busy).clicked()
                    && !self.frozen
                    && let Some(p) = rfd::FileDialog::new().pick_folder()
                    && !self.backup.sources.contains(&p)
                {
                    self.backup.sources.push(p);
                    actions.changed = true;
                }
            },
        );
    }

    fn destination_section(&mut self, ui: &mut egui::Ui, actions: &mut Actions) {
        let busy = self.busy;
        widgets::section(
            ui,
            4,
            self.animate_height,
            "Destination",
            "Folder where the ZIP file of each backup is saved.",
            None,
            |ui| {
                let destination = self.backup.destination.as_deref();
                let label = if destination.is_some() {
                    "Change"
                } else {
                    "Choose"
                };
                let clicked = folder_row(ui, destination, |ui| {
                    ui.add_enabled(!busy, egui::Button::new(label)).clicked()
                });
                if clicked
                    && !self.frozen
                    && let Some(p) = rfd::FileDialog::new().pick_folder()
                {
                    self.backup.destination = Some(p);
                    actions.changed = true;
                }
            },
        );
    }

    fn ignored_section(&mut self, ui: &mut egui::Ui, actions: &mut Actions) {
        let busy = self.busy;
        let count = self.backup.ignored.len();
        let mut remove = None;
        let mut add = false;
        widgets::section(
            ui,
            3,
            self.animate_height,
            "Exclusions",
            "Names of files and folders that are not copied. Supports * and ?.",
            (count > 0).then_some(count),
            |ui| {
                if count > 0 {
                    ui.horizontal_wrapped(|ui| {
                        for (i, p) in self.backup.ignored.iter().enumerate() {
                            if widgets::chip(ui, p, !busy) {
                                remove = Some(i);
                            }
                        }
                    });
                }

                ui.horizontal(|ui| {
                    let button_width = 80.0;
                    let edit = ui.add_enabled(
                        !busy,
                        egui::TextEdit::singleline(&mut self.fields.ignore_input)
                            .id_salt("pattern")
                            .desired_width(
                                ui.available_width() - button_width - ui.spacing().item_spacing.x,
                            )
                            .min_size(egui::Vec2::new(0.0, theme::CONTROL_HEIGHT))
                            .align(egui::Align2::LEFT_CENTER)
                            .font(egui::TextStyle::Monospace)
                            .margin(egui::Margin::symmetric(10, 0))
                            .hint_text("Add a pattern, for example *.log"),
                    );
                    if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        add = true;
                        edit.request_focus();
                    }
                    let can_add = !busy && !self.fields.ignore_input.trim().is_empty();
                    if ui
                        .add_enabled(
                            can_add,
                            egui::Button::new("Add").min_size(egui::Vec2::new(button_width, 0.0)),
                        )
                        .clicked()
                    {
                        add = true;
                    }
                });
            },
        );

        if remove.is_none() && !add {
            return;
        }
        let patterns = &mut self.backup.ignored;
        if let Some(i) = remove {
            patterns.remove(i);
        }
        if add {
            for p in split_patterns(&self.fields.ignore_input) {
                if !patterns.iter().any(|q| q.eq_ignore_ascii_case(p)) {
                    patterns.push(p.to_owned());
                }
            }
            self.fields.ignore_input.clear();
        }
        actions.changed = true;
    }
}

/// Warning with a question, an explanation and two buttons. Returns `Some(true)` if the user
/// clicks `yes`, `Some(false)` if the user clicks `no`, and `None` if the user clicks nothing.
fn confirm_banner(ui: &mut egui::Ui, title: &str, text: &str, yes: &str, no: &str) -> Option<bool> {
    widgets::banner(ui, theme::Tone::Warn, title, |ui| {
        ui.add(egui::Label::new(RichText::new(text).size(12.5).color(theme::TEXT_WEAK)).wrap());
        ui.horizontal(|ui| {
            if ui.button(yes).clicked() {
                Some(true)
            } else if ui.button(no).clicked() {
                Some(false)
            } else {
                None
            }
        })
        .inner
    })
}

/// Splits the text of the input field into patterns: the user can type several, separated by
/// commas.
fn split_patterns(text: &str) -> impl Iterator<Item = &str> {
    text.split([',', '\n'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
}

/// Folder row: icon, name and path on two lines, and whatever `right` adds on the right.
fn folder_row<R>(
    ui: &mut egui::Ui,
    path: Option<&Path>,
    right: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(theme::INSET)
        .stroke(egui::Stroke::new(1.0, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(3))
        .inner_margin(theme::margin(theme::SPACE))
        .show(ui, |ui| {
            egui::Sides::new()
                .shrink_left()
                .truncate()
                .show(
                    ui,
                    |ui| {
                        ui.spacing_mut().item_spacing.x = theme::GAP;
                        widgets::folder_tile(ui, path.is_some());
                        theme::lines(ui, |ui| {
                            let (name, detail, name_color) = match path {
                                Some(path) => {
                                    let (name, parent) = format::split_path(path);
                                    (name, parent, theme::TEXT)
                                }
                                None => (
                                    "No destination folder".to_owned(),
                                    "Choose where to save the backups.".to_owned(),
                                    theme::TEXT_WEAK,
                                ),
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(name)
                                        .family(theme::semibold())
                                        .color(name_color),
                                )
                                .truncate(),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(detail).size(12.0).color(theme::TEXT_WEAK),
                                )
                                .truncate(),
                            );
                        });
                    },
                    right,
                )
                .1
        })
        .inner
}
