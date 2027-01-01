//! Backup engine. Does not depend on egui or Windows.

mod archive;
mod ignore;
mod scan;
mod validate;
mod zip_file;

use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use anyhow::Result;

pub use ignore::IgnorePatterns;
pub use validate::{NAME_MAX_CHARS, validate_folders, validate_name};

use validate::CanonicalFolders;

#[derive(Debug)]
pub struct BackupJob {
    pub name: String,
    pub sources: Vec<PathBuf>,
    pub destination: PathBuf,
    pub ignore: IgnorePatterns,
}

#[derive(Debug, Clone)]
pub struct SkippedPath {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub zip_path: PathBuf,
    pub started_at: jiff::Timestamp,
    pub zip_bytes: u64,
    pub copied_files: u64,
    pub skipped: Vec<SkippedPath>,
    /// Copied files and folders. The ZIP is valid, but Windows Explorer cannot open it.
    pub too_long_for_explorer: Vec<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct Progress {
    pub current_file: PathBuf,
    pub copied_files: u64,
    pub copied_bytes: u64,
    pub total_files: u64,
    pub total_bytes: u64,
}

impl Progress {
    /// From 0.0 to 1.0.
    pub fn copied_fraction(&self) -> f32 {
        if self.total_bytes == 0 {
            return 0.0;
        }
        (self.copied_bytes as f32 / self.total_bytes as f32).clamp(0.0, 1.0)
    }
}

/// The backup can still fit, because the ZIP is compressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LowSpace {
    pub uncompressed_bytes: u64,
    pub free_bytes: u64,
}

#[derive(Debug)]
pub struct Cancelled;

impl fmt::Display for Cancelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Backup cancelled")
    }
}

impl std::error::Error for Cancelled {}

#[derive(Debug)]
pub enum Outcome {
    Done(Report),
    Cancelled,
    Failed(String),
}

/// Blocks until the backup finishes: call it from a thread.
///
/// If the backup may not fit at the destination, calls `confirm_low_space` before it creates any
/// file. The backup continues only if it returns `true`.
pub fn run(
    job: &BackupJob,
    cancel: &AtomicBool,
    on_progress: impl FnMut(Progress),
    confirm_low_space: impl FnOnce(LowSpace) -> bool,
) -> Outcome {
    match try_run(job, cancel, on_progress, confirm_low_space, free_bytes) {
        Ok(report) => Outcome::Done(report),
        Err(e) if e.is::<Cancelled>() => Outcome::Cancelled,
        Err(e) => Outcome::Failed(failure_message(&e)),
    }
}

fn try_run(
    job: &BackupJob,
    cancel: &AtomicBool,
    on_progress: impl FnMut(Progress),
    confirm_low_space: impl FnOnce(LowSpace) -> bool,
    free_bytes: impl FnOnce(&Path) -> Option<u64>,
) -> Result<Report> {
    validate_name(&job.name)?;
    let CanonicalFolders {
        sources,
        destination,
    } = validate_folders(&job.sources, &job.destination)?;
    let scan = scan::scan(&sources, &job.ignore);

    if let Some(free_bytes) = free_bytes(&destination)
        && scan.total_bytes > free_bytes
        && !confirm_low_space(LowSpace {
            uncompressed_bytes: scan.total_bytes,
            free_bytes,
        })
    {
        return Err(Cancelled.into());
    }

    let started_at = jiff::ZonedDateTime::now();
    let file_name = zip_file::zip_file_name(&job.name, &started_at);
    let (paths, file) = zip_file::create_partial_zip(&destination, &file_name)?;

    let result = archive::write_zip(file, &scan, cancel, on_progress).and_then(|summary| {
        paths.rename_partial_to_complete()?;
        Ok(summary)
    });
    if result.is_err() {
        paths.remove_partial();
    }
    let summary = result?;

    let zip_bytes = std::fs::metadata(&paths.complete).map_or(0, |metadata| metadata.len());
    let mut skipped = scan.skipped;
    skipped.extend(summary.skipped);
    Ok(Report {
        zip_path: paths.complete,
        started_at: started_at.timestamp(),
        zip_bytes,
        copied_files: summary.copied_files,
        skipped,
        too_long_for_explorer: summary.too_long_for_explorer,
    })
}

/// Free space for the current user. `None` if the system does not give it (for example, on some
/// network drives).
fn free_bytes(folder: &Path) -> Option<u64> {
    fs4::available_space(folder).ok()
}

fn failure_message(error: &anyhow::Error) -> String {
    let is_disk_full = error.chain().any(|cause| {
        cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == ErrorKind::StorageFull)
    });
    if is_disk_full {
        "The destination disk is full.".to_string()
    } else {
        format!("{error:#}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::fs::File;
    use std::io::Read;

    use crate::test_dir;

    fn job(name: &str, sources: &[PathBuf], destination: &Path) -> BackupJob {
        BackupJob {
            name: name.to_owned(),
            sources: sources.to_vec(),
            destination: destination.to_owned(),
            ignore: IgnorePatterns::default(),
        }
    }

    fn run_accepting_low_space(
        job: &BackupJob,
        cancel: &AtomicBool,
        on_progress: impl FnMut(Progress),
    ) -> Outcome {
        run(job, cancel, on_progress, |_| true)
    }

    struct LowSpaceRun {
        result: Result<Report>,
        question: Option<LowSpace>,
        files_at_destination: usize,
    }

    fn back_up_10_bytes(test_name: &str, free_bytes: Option<u64>, accept: bool) -> LowSpaceRun {
        let source = test_dir(&format!("{test_name}-src"));
        let dest = test_dir(&format!("{test_name}-dest"));
        fs::write(source.join("a.txt"), "0123456789").unwrap();
        let count_files = || fs::read_dir(&dest).unwrap().count();
        let mut question = None;
        let result = try_run(
            &job("backup", &[source], &dest),
            &AtomicBool::new(false),
            |_| {},
            |low_space| {
                assert_eq!(count_files(), 0);
                question = Some(low_space);
                accept
            },
            |_| free_bytes,
        );
        LowSpaceRun {
            result,
            question,
            files_at_destination: count_files(),
        }
    }

    #[test]
    fn low_space_asks_and_continues() {
        let run = back_up_10_bytes("space-yes", Some(9), true);
        assert_eq!(run.result.unwrap().copied_files, 1);
        assert_eq!(
            run.question,
            Some(LowSpace {
                uncompressed_bytes: 10,
                free_bytes: 9
            })
        );
        assert_eq!(run.files_at_destination, 1);
    }

    #[test]
    fn low_space_asks_and_cancels() {
        let run = back_up_10_bytes("space-no", Some(9), false);
        assert!(run.result.unwrap_err().is::<Cancelled>());
        assert!(run.question.is_some());
        assert_eq!(run.files_at_destination, 0);
    }

    #[test]
    fn enough_or_unknown_space_does_not_ask() {
        for (name, free) in [("space-enough", Some(10)), ("space-unknown", None)] {
            let run = back_up_10_bytes(name, free, false);
            assert!(run.result.is_ok());
            assert_eq!(run.question, None);
            assert_eq!(run.files_at_destination, 1);
        }
    }

    #[test]
    fn free_bytes_of_a_folder() {
        let dest = test_dir("space-read");
        assert!(free_bytes(&dest).is_some());
        assert_eq!(free_bytes(&dest.join("missing")), None);
    }

    #[test]
    fn progress_fraction() {
        let p = |done, total| Progress {
            current_file: PathBuf::new(),
            copied_files: 0,
            copied_bytes: done,
            total_files: 0,
            total_bytes: total,
        };
        assert_eq!(p(0, 0).copied_fraction(), 0.0);
        assert_eq!(p(50, 200).copied_fraction(), 0.25);
        assert_eq!(p(300, 200).copied_fraction(), 1.0);
    }

    #[test]
    fn full_backup_roundtrip() {
        let first_docs = test_dir("e-s1/Docs");
        let second_docs = test_dir("e-s2/Docs");
        let dest = test_dir("e-dest");
        fs::create_dir_all(first_docs.join("sub")).unwrap();
        fs::write(first_docs.join("sub/a.txt"), "hola mundo").unwrap();
        fs::write(first_docs.join("foto.jpg"), [1u8, 2, 3]).unwrap();
        fs::write(second_docs.join("b.txt"), "adios").unwrap();

        let cancel = AtomicBool::new(false);
        let mut events = 0;
        let out = run_accepting_low_space(
            &job("docs", &[first_docs, second_docs], &dest),
            &cancel,
            |_| events += 1,
        );
        let Outcome::Done(report) = out else {
            panic!("{out:?}")
        };
        let name = report.zip_path.file_name().unwrap().to_string_lossy();
        let started = report
            .started_at
            .to_zoned_datetime(jiff::tz::TimeZone::system());
        assert_eq!(name, zip_file::zip_file_name("docs", &started));
        assert!(name.starts_with("docs-"), "{name}");
        assert_eq!(report.copied_files, 3);
        assert!(report.skipped.is_empty());
        assert!(report.too_long_for_explorer.is_empty());
        assert!(events >= 3);

        let leftovers: Vec<_> = fs::read_dir(&dest)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(leftovers.len(), 1, "{leftovers:?}");
        assert!(leftovers[0].ends_with(".zip"));

        let mut archive = zip::ZipArchive::new(File::open(&report.zip_path).unwrap()).unwrap();
        let mut text = String::new();
        archive
            .by_name("Docs/sub/a.txt")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "hola mundo");
        assert_eq!(
            archive.by_name("Docs/foto.jpg").unwrap().compression(),
            zip::CompressionMethod::Stored
        );
        assert_eq!(
            archive.by_name("Docs/sub/a.txt").unwrap().compression(),
            zip::CompressionMethod::Deflated
        );
        let year = archive
            .by_name("Docs/sub/a.txt")
            .unwrap()
            .last_modified()
            .unwrap()
            .year();
        assert!(year >= 2026, "{year}");
        text.clear();
        archive
            .by_name("Docs (2)/b.txt")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "adios");
    }

    #[test]
    fn long_names_are_copied_and_reported() {
        let source = test_dir("l-src");
        let dest = test_dir("l-dest");
        let long = format!("{}.txt", "x".repeat(250));
        fs::write(source.join(&long), "largo").unwrap();
        fs::write(source.join("corto.txt"), "corto").unwrap();
        let cancel = AtomicBool::new(false);
        let Outcome::Done(report) = run_accepting_low_space(
            &job("backup", std::slice::from_ref(&source), &dest),
            &cancel,
            |_| {},
        ) else {
            panic!()
        };
        assert_eq!(report.copied_files, 2);
        assert_eq!(report.too_long_for_explorer, [source.join(&long)]);
        let mut archive = zip::ZipArchive::new(File::open(&report.zip_path).unwrap()).unwrap();
        let root = source.file_name().unwrap().to_string_lossy();
        assert!(archive.by_name(&format!("{root}/{long}")).is_ok());
    }

    #[test]
    fn cancel_keeps_temporary_files_of_others() {
        let source = test_dir("f-src");
        let dest = test_dir("f-dest");
        fs::write(source.join("a.txt"), "x").unwrap();
        let foreign = dest.join("ajeno.zip.tmp");
        fs::write(&foreign, "otro").unwrap();
        let cancel = AtomicBool::new(true);
        assert!(matches!(
            run_accepting_low_space(&job("backup", &[source], &dest), &cancel, |_| {}),
            Outcome::Cancelled
        ));
        assert_eq!(fs::read_to_string(&foreign).unwrap(), "otro");
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 1);
    }

    #[test]
    fn cancel_removes_tmp() {
        let source = test_dir("c-src");
        let dest = test_dir("c-dest");
        fs::write(source.join("a.txt"), "x").unwrap();
        let cancel = AtomicBool::new(true);
        assert!(matches!(
            run_accepting_low_space(&job("backup", &[source], &dest), &cancel, |_| {}),
            Outcome::Cancelled
        ));
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
    }

    #[test]
    fn invalid_name_fails() {
        let source = test_dir("n-src");
        let dest = test_dir("n-dest");
        fs::write(source.join("a.txt"), "x").unwrap();
        let cancel = AtomicBool::new(false);
        assert!(matches!(
            run_accepting_low_space(&job(r"..\x", &[source], &dest), &cancel, |_| {}),
            Outcome::Failed(_)
        ));
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
    }

    #[test]
    fn invalid_config_fails() {
        let dest = test_dir("i-dest");
        let cancel = AtomicBool::new(false);
        assert!(matches!(
            run_accepting_low_space(&job("backup", &[], &dest), &cancel, |_| {}),
            Outcome::Failed(_)
        ));
    }
}
