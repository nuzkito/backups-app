//! UI screenshots, rendered without opening any window.
//!
//! Each scene sets up a `BackupsApp` state, renders it with egui_kittest and saves a PNG to
//! `screenshots/<scene>.png`. Run with `make screenshots`.
//!
//! To add a new screen, add an entry to `scenes()`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use eframe::egui;
use egui_kittest::Harness;

use super::*;
use crate::config::Backup;
use crate::engine::{LowSpace, Progress, Report, SkippedPath};

/// Screenshot scale. 1.0 is the fastest; 2.0 gives sharper images.
const PIXELS_PER_POINT: f32 = 1.0;

/// Frames that egui needs to compute the sizes.
const LAYOUT_FRAMES: usize = 3;

/// With `SECONDS_PER_FRAME`, the last of these frames is in the middle of the animations.
const FRAMES_AFTER_CHANGE: usize = 5;
const SECONDS_PER_FRAME: f32 = 0.05;

type Change = fn(&mut BackupsApp, now: f64);

struct Scene {
    name: &'static str,
    app: BackupsApp,
    animated_change: Option<Change>,
}

impl Scene {
    fn new(name: &'static str, app: BackupsApp) -> Self {
        Self {
            name,
            app,
            animated_change: None,
        }
    }
}

fn app(config: Config) -> BackupsApp {
    BackupsApp::without_saving(config)
}

fn configured() -> Config {
    Config {
        selected: 0,
        backups: vec![
            Backup {
                name: "documents".into(),
                sources: vec![
                    PathBuf::from(r"C:\Users\Ana\Documents"),
                    PathBuf::from(r"C:\Users\Ana\Pictures"),
                    PathBuf::from(r"D:\Projects"),
                ],
                destination: Some(PathBuf::from(r"E:\Backups")),
                ignored: vec!["node_modules".into(), "vendor".into(), "*.tmp".into()],
                last_backup: Some(LastBackup {
                    name: "documents-2026-11-21-18-30-00.zip".into(),
                    date: local_time(2026, 11, 21, 18, 30),
                    size: 3_456_789_012,
                }),
            },
            Backup {
                name: "work".into(),
                sources: vec![PathBuf::from(r"D:\Work")],
                destination: Some(PathBuf::from(r"F:\Work backups")),
                ..Backup::default()
            },
        ],
    }
}

fn configured_with_new_backup() -> Config {
    let mut config = configured();
    config.add_and_select();
    config
}

/// In the time zone of the system, so that the screenshot shows the same text on every computer.
fn local_time(year: i16, month: i8, day: i8, hour: i8, minute: i8) -> jiff::Timestamp {
    jiff::civil::date(year, month, day)
        .at(hour, minute, 0, 0)
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .unwrap()
        .timestamp()
}

fn report() -> Report {
    Report {
        zip_path: PathBuf::from(r"E:\Backups\documents-2026-11-22-10-15-00.zip"),
        started_at: local_time(2026, 11, 22, 10, 15),
        zip_bytes: 3_512_000_000,
        copied_files: 12_843,
        skipped: vec![],
        too_long_for_explorer: vec![],
    }
}

fn scenes() -> Vec<Scene> {
    vec![
        Scene::new("01-empty", app(Config::default())),
        Scene::new("02-configured", app(configured())),
        Scene::new("03-preparing", BackupsApp {
                task: Some(Task::without_thread(None)),
                ..app(configured())
            }),
        Scene::new("03-low-space", BackupsApp {
                task: Some(Task::without_thread_asking(LowSpace {
                    uncompressed_bytes: 3_512_000_000,
                    free_bytes: 2_147_000_000,
                })),
                ..app(configured())
            }),
        Scene::new("04-copying", BackupsApp {
                task: Some(Task::without_thread(Some(Progress {
                    current_file: r"C:\Users\Ana\Pictures\Vacation\IMG_2041.jpg".into(),
                    copied_files: 5_120,
                    total_files: 12_843,
                    copied_bytes: 1_450_000_000,
                    total_bytes: 3_512_000_000,
                }))),
                ..app(configured())
            }),
        Scene::new("05-done", BackupsApp {
                outcome: Some(Outcome::Done(report())),
                ..app(configured())
            }),
        Scene::new("06-done-with-skipped", BackupsApp {
                outcome: Some(Outcome::Done(Report {
                    skipped: (1..=6)
                        .map(|number| SkippedPath {
                            path: PathBuf::from(format!(r"D:\Projects\locked-{number}.db")),
                            reason: "The file is in use by another process".into(),
                        })
                        .collect(),
                    ..report()
                })),
                ..app(configured())
            }),
        Scene::new("06-done-with-long-names", BackupsApp {
                outcome: Some(Outcome::Done(Report {
                    too_long_for_explorer: vec![PathBuf::from(
                        r"C:\Users\Ana\Documents\Obsidian\Projects\Blog\Drafts\Screenshot 2025-03-19 at 14-37-54 a screenshot with a very long name that exceeds the limit of Windows Explorer.png",
                    )],
                    ..report()
                })),
                ..app(configured())
            }),
        Scene::new("07-cancelled", BackupsApp {
                outcome: Some(Outcome::Cancelled),
                ..app(configured())
            }),
        Scene::new("08-failed", BackupsApp {
                outcome: Some(Outcome::Failed(
                    "There is no space left on the destination disk.".into(),
                )),
                ..app(configured())
            }),
        Scene::new("09-validation-error", BackupsApp {
                error: Some("Choose a destination folder.".into()),
                ..app({
                    let mut config = configured();
                    config.selected_backup_mut().destination = None;
                    config
                })
            }),
        Scene::new("10-invalid-config", BackupsApp {
                config_load_error: Some(
                    r"C:\Apps\Backups\config.toml is not valid: line 3: invalid type: integer `3`, expected a sequence"
                        .into(),
                ),
                ..app(Config::default())
            }),
        Scene::new("11-new-backup", app(configured_with_new_backup())),
        Scene::new("12-invalid-name", BackupsApp {
                form: Form {
                    name_input: "docs/2026".into(),
                    name_error: engine::validate_name("docs/2026")
                        .err()
                        .map(|e| e.to_string()),
                    ..Form::default()
                },
                ..app(configured())
            }),
        Scene::new("13-confirm-delete", BackupsApp {
                form: Form {
                    is_confirming_delete: true,
                    ..Form::for_selected_backup(&configured(), 0)
                },
                ..app(configured())
            }),
        Scene {
            name: "14-switching-backup",
            app: app(configured()),
            animated_change: Some(|app, now| app.select_backup(1, now)),
        },
        Scene::new("15-many-backups", app({
                let mut config = configured();
                for _ in 0..6 {
                    config.add_and_select();
                }
                config.selected = 5;
                config
            })),
    ]
}

/// Filter by name with `SCREENSHOTS=copying,failed`.
#[test]
#[ignore = "generates screenshots: make screenshots"]
fn screenshots() {
    let start = Instant::now();
    let out_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("screenshots");
    std::fs::create_dir_all(&out_dir).unwrap();

    let name_filters: Vec<String> = std::env::var("SCREENSHOTS")
        .map(|filters| {
            filters
                .split(',')
                .map(|filter| filter.trim().to_owned())
                .collect()
        })
        .unwrap_or_default();

    for scene in scenes() {
        if !name_filters.is_empty()
            && !name_filters
                .iter()
                .any(|filter| scene.name.contains(filter.as_str()))
        {
            continue;
        }
        let mut harness = Harness::builder()
            .with_size(egui::Vec2::from(WINDOW_SIZE))
            .with_pixels_per_point(PIXELS_PER_POINT)
            .with_step_dt(SECONDS_PER_FRAME)
            .wgpu()
            .build_eframe(|creation_context| {
                apply_theme(&creation_context.egui_ctx);
                scene.app
            });
        // A fixed number of frames, because the spinner requests repaints continuously and the
        // window never settles.
        harness.run_steps(LAYOUT_FRAMES);
        if let Some(change) = scene.animated_change {
            let now = harness.ctx.input(|input| input.time);
            change(harness.state_mut(), now);
            harness.run_steps(FRAMES_AFTER_CHANGE);
        }
        let image = harness.render().expect("cannot render the scene");
        let path = out_dir.join(format!("{}.png", scene.name));
        image.save(&path).unwrap();
        println!("{}", path.display());
    }
    println!("Screenshots generated in {:.2?}", start.elapsed());
}
