use std::path::PathBuf;

use eframe::egui::{Key, Modifiers, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};

use super::*;
use crate::config::Backup;

fn open_window(names: &[&str]) -> Harness<'static, BackupsApp> {
    let config = Config {
        selected: 0,
        backups: names.iter().map(|name| Backup::named(name)).collect(),
    };
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::from(WINDOW_SIZE))
        .with_step_dt(0.1)
        .build_eframe(|creation_context| {
            apply_theme(&creation_context.egui_ctx);
            BackupsApp::without_saving(config)
        });
    harness.run_steps(3);
    harness
}

fn finish_animations(harness: &mut Harness<'_, BackupsApp>) {
    harness.run_steps(10);
}

fn click_tab(harness: &mut Harness<'_, BackupsApp>, name: &str) {
    harness.get_by_role_and_label(Role::Tab, name).click();
    finish_animations(harness);
}

fn click_button(harness: &mut Harness<'_, BackupsApp>, label: &str) {
    harness.get_by_role_and_label(Role::Button, label).click();
    finish_animations(harness);
}

fn start_backup(harness: &mut Harness<'_, BackupsApp>) {
    let ctx = harness.ctx.clone();
    harness.state_mut().start_backup(&ctx);
    harness.run_steps(1);
}

/// The name field. Its text is also in a child node, so the role is necessary.
fn name_field<'a>(harness: &'a Harness<'_, BackupsApp>, name: &'a str) -> egui_kittest::Node<'a> {
    harness
        .get_by(move |node| node.role() == Role::TextInput && node.value().as_deref() == Some(name))
}

fn focus_name(harness: &mut Harness<'_, BackupsApp>, name: &str) {
    name_field(harness, name).click();
    finish_animations(harness);
}

fn names(harness: &Harness<'_, BackupsApp>) -> Vec<String> {
    let backups = &harness.state().config.backups;
    backups.iter().map(|backup| backup.name.clone()).collect()
}

#[test]
fn undo_does_not_bring_the_name_of_another_backup() {
    let mut window = open_window(&["documents", "work"]);
    focus_name(&mut window, "documents");
    name_field(&window, "documents").type_text("x");
    finish_animations(&mut window);
    assert!(names(&window)[0].contains('x'), "{:?}", names(&window));
    click_tab(&mut window, "work");
    focus_name(&mut window, "work");
    for _ in 0..3 {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        finish_animations(&mut window);
    }
    assert_eq!(window.state().form.name_input, "work");
    assert_eq!(names(&window)[1], "work");
}

#[test]
fn name_keeps_the_focus_when_the_animation_ends() {
    let mut window = open_window(&["documents", "work"]);
    window.get_by_role_and_label(Role::Tab, "work").click();
    window.run_steps(4);
    assert!(window.state().outgoing_backup.is_some());
    name_field(&window, "work").focus();
    finish_animations(&mut window);
    assert!(window.state().outgoing_backup.is_none());
    assert!(name_field(&window, "work").is_focused());
}

#[test]
fn backups_do_not_change_while_one_runs() {
    let low_space = engine::LowSpace {
        uncompressed_bytes: 2,
        free_bytes: 1,
    };
    for task in [
        Task::without_thread(None),
        Task::without_thread_asking(low_space),
    ] {
        let mut window = open_window(&["documents", "work"]);
        window.state_mut().task = Some(task);
        finish_animations(&mut window);
        click_tab(&mut window, "work");
        click_button(&mut window, "New backup");
        click_button(&mut window, "Delete");
        assert_eq!(window.state().config.selected, 0);
        assert_eq!(names(&window), ["documents", "work"]);
        assert!(!window.state().form.is_confirming_delete);
    }
}

#[test]
fn result_goes_to_the_backup_that_ran() {
    let source = crate::test_dir("ui-run-source");
    let dest = crate::test_dir("ui-run-dest");
    std::fs::write(source.join("a.txt"), "a").unwrap();
    let mut window = open_window(&["documents", "work"]);
    click_tab(&mut window, "work");
    let backup = window.state_mut().config.selected_backup_mut();
    backup.sources = vec![source];
    backup.destination = Some(dest);
    start_backup(&mut window);
    for _ in 0..200 {
        if window.state().task.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        window.run_steps(1);
    }
    let backups = &window.state().config.backups;
    assert!(backups[0].last_backup.is_none());
    let last = backups[1].last_backup.as_ref().unwrap();
    assert!(last.name.starts_with("work-"), "{}", last.name);
    // The message is about the backup that ran, so it does not stay with a different one.
    click_tab(&mut window, "documents");
    assert!(window.state().outcome.is_none());
}

#[test]
fn delete_asks_first() {
    let mut window = open_window(&["documents", "work", "photos"]);
    click_tab(&mut window, "work");
    click_button(&mut window, "Delete");
    click_button(&mut window, "Keep them");
    assert_eq!(names(&window).len(), 3);
    click_button(&mut window, "Delete");
    click_button(&mut window, "Delete settings");
    assert_eq!(names(&window), ["documents", "photos"]);
    assert_eq!(window.state().config.selected, 0);
    assert_eq!(window.state().form.name_input, "documents");
}

#[test]
fn start_closes_the_delete_question() {
    let source = crate::test_dir("ui-confirm-source");
    let dest = crate::test_dir("ui-confirm-dest");
    let mut window = open_window(&["documents", "work"]);
    let backup = window.state_mut().config.selected_backup_mut();
    backup.sources = vec![source];
    backup.destination = Some(dest);
    click_button(&mut window, "Delete");
    assert!(window.state().form.is_confirming_delete);
    start_backup(&mut window);
    assert!(!window.state().form.is_confirming_delete);
}

#[test]
fn names_that_are_not_valid_in_the_file_do_not_run() {
    // The user can edit config.toml, so the names can be repeated or not valid.
    for names in [["docs", "DOCS"], ["a/b", "work"]] {
        let source = crate::test_dir("ui-names-source");
        let dest = crate::test_dir("ui-names-dest");
        let mut window = open_window(&names);
        let backup = window.state_mut().config.selected_backup_mut();
        backup.sources = vec![PathBuf::from(&source)];
        backup.destination = Some(dest.clone());
        assert!(window.state().form.name_error.is_some(), "{names:?}");
        start_backup(&mut window);
        assert!(window.state().error.is_some());
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 0);
    }
}
