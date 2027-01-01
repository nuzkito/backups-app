//! Tests of the interaction with the window, without opening it.

use std::path::PathBuf;

use eframe::egui::{Key, Modifiers, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};

use super::*;
use crate::config::Backup;

fn harness(names: &[&str]) -> Harness<'static, BackupsApp> {
    let config = Config {
        selected: 0,
        backups: names.iter().map(|n| Backup::named(n)).collect(),
    };
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::from(WINDOW_SIZE))
        .with_step_dt(0.1)
        .build_eframe(|cc| {
            apply_theme(&cc.egui_ctx);
            BackupsApp::with_config(config, false)
        });
    harness.run_steps(3);
    harness
}

/// Runs enough frames for the animations to finish.
fn settle(harness: &mut Harness<'_, BackupsApp>) {
    harness.run_steps(10);
}

fn click_tab(harness: &mut Harness<'_, BackupsApp>, name: &str) {
    harness.get_by_role_and_label(Role::Tab, name).click();
    settle(harness);
}

fn click_button(harness: &mut Harness<'_, BackupsApp>, label: &str) {
    harness.get_by_role_and_label(Role::Button, label).click();
    settle(harness);
}

fn start(harness: &mut Harness<'_, BackupsApp>) {
    let ctx = harness.ctx.clone();
    harness.state_mut().start(&ctx);
    harness.run_steps(1);
}

/// The name field. Its text is also in a child node, so the role is necessary.
fn name_field<'a>(harness: &'a Harness<'_, BackupsApp>, name: &'a str) -> egui_kittest::Node<'a> {
    harness
        .get_by(move |node| node.role() == Role::TextInput && node.value().as_deref() == Some(name))
}

fn focus_name(harness: &mut Harness<'_, BackupsApp>, name: &str) {
    name_field(harness, name).click();
    settle(harness);
}

fn names(harness: &Harness<'_, BackupsApp>) -> Vec<String> {
    let backups = &harness.state().config.backups;
    backups.iter().map(|b| b.name.clone()).collect()
}

#[test]
fn undo_does_not_bring_the_name_of_another_backup() {
    let mut h = harness(&["documents", "work"]);
    focus_name(&mut h, "documents");
    name_field(&h, "documents").type_text("x");
    settle(&mut h);
    assert!(names(&h)[0].contains('x'), "{:?}", names(&h));
    click_tab(&mut h, "work");
    focus_name(&mut h, "work");
    for _ in 0..3 {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        settle(&mut h);
    }
    assert_eq!(h.state().fields.name_input, "work");
    assert_eq!(names(&h)[1], "work");
}

#[test]
fn name_keeps_the_focus_when_the_slide_ends() {
    let mut h = harness(&["documents", "work"]);
    h.get_by_role_and_label(Role::Tab, "work").click();
    h.run_steps(4);
    assert!(h.state().switch.is_some());
    name_field(&h, "work").focus();
    settle(&mut h);
    assert!(h.state().switch.is_none());
    assert!(name_field(&h, "work").is_focused());
}

#[test]
fn backups_do_not_change_while_one_runs() {
    let low_space = engine::LowSpace {
        needed_bytes: 2,
        free_bytes: 1,
    };
    for task in [Task::idle(None), Task::waiting(low_space)] {
        let mut h = harness(&["documents", "work"]);
        h.state_mut().task = Some(task);
        settle(&mut h);
        click_tab(&mut h, "work");
        click_button(&mut h, "New backup");
        click_button(&mut h, "Delete");
        assert_eq!(h.state().config.selected, 0);
        assert_eq!(names(&h), ["documents", "work"]);
        assert!(!h.state().fields.confirm_delete);
    }
}

#[test]
fn result_goes_to_the_backup_that_ran() {
    let source = crate::test_dir("ui-run-source");
    let dest = crate::test_dir("ui-run-dest");
    std::fs::write(source.join("a.txt"), "a").unwrap();
    let mut h = harness(&["documents", "work"]);
    click_tab(&mut h, "work");
    let backup = h.state_mut().config.current_mut();
    backup.sources = vec![source];
    backup.destination = Some(dest);
    start(&mut h);
    for _ in 0..200 {
        if h.state().task.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        h.run_steps(1);
    }
    let backups = &h.state().config.backups;
    assert!(backups[0].last_backup.is_none());
    let last = backups[1].last_backup.as_ref().unwrap();
    assert!(last.name.starts_with("work-"), "{}", last.name);
    // The message is about the backup that ran, so it does not stay with a different one.
    click_tab(&mut h, "documents");
    assert!(h.state().result.is_none());
}

#[test]
fn delete_asks_first() {
    let mut h = harness(&["documents", "work", "photos"]);
    click_tab(&mut h, "work");
    click_button(&mut h, "Delete");
    click_button(&mut h, "Keep them");
    assert_eq!(names(&h).len(), 3);
    click_button(&mut h, "Delete");
    click_button(&mut h, "Delete settings");
    assert_eq!(names(&h), ["documents", "photos"]);
    assert_eq!(h.state().config.selected, 0);
    assert_eq!(h.state().fields.name_input, "documents");
}

#[test]
fn start_closes_the_delete_question() {
    let source = crate::test_dir("ui-confirm-source");
    let dest = crate::test_dir("ui-confirm-dest");
    let mut h = harness(&["documents", "work"]);
    let backup = h.state_mut().config.current_mut();
    backup.sources = vec![source];
    backup.destination = Some(dest);
    click_button(&mut h, "Delete");
    assert!(h.state().fields.confirm_delete);
    start(&mut h);
    assert!(!h.state().fields.confirm_delete);
}

#[test]
fn names_that_are_not_valid_in_the_file_do_not_run() {
    // The user can edit config.toml, so the names can be repeated or not valid.
    for names in [["docs", "DOCS"], ["a/b", "work"]] {
        let source = crate::test_dir("ui-names-source");
        let dest = crate::test_dir("ui-names-dest");
        let mut h = harness(&names);
        let backup = h.state_mut().config.current_mut();
        backup.sources = vec![PathBuf::from(&source)];
        backup.destination = Some(dest.clone());
        assert!(h.state().fields.name_error.is_some(), "{names:?}");
        start(&mut h);
        assert!(h.state().error.is_some());
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 0);
    }
}
