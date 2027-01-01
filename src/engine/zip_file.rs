use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

pub struct ZipPaths {
    pub partial: PathBuf,
    pub complete: PathBuf,
}

/// `<backup_name>-YYYY-MM-DD-HH-MM-SS.zip`. `backup_name` must pass `validate_name`.
pub fn zip_file_name(backup_name: &str, started_at: &jiff::ZonedDateTime) -> String {
    format!(
        "{backup_name}-{}.zip",
        started_at.strftime("%Y-%m-%d-%H-%M-%S")
    )
}

/// The file is created with `create_new`, so an existing file (or a symbolic link with the same
/// name) is never opened, truncated or replaced.
pub fn create_partial_zip(folder: &Path, file_name: &str) -> Result<(ZipPaths, File)> {
    for attempt in 1..=100 {
        let file_name = with_attempt_number(file_name, attempt);
        let paths = ZipPaths {
            partial: folder.join(format!("{file_name}.tmp")),
            complete: folder.join(&file_name),
        };
        if exists_even_as_broken_link(&paths.complete) {
            continue;
        }
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&paths.partial)
        {
            Ok(file) => return Ok((paths, file)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(e)
                    .with_context(|| format!("Cannot create {}", paths.partial.display()));
            }
        }
    }
    bail!(
        "Cannot find a free name for the backup in {}",
        folder.display()
    )
}

impl ZipPaths {
    pub fn rename_partial_to_complete(&self) -> Result<()> {
        // `rename` replaces the destination, so check again that nobody created it meanwhile.
        if exists_even_as_broken_link(&self.complete) {
            bail!("{} already exists", self.complete.display());
        }
        std::fs::rename(&self.partial, &self.complete)
            .with_context(|| format!("Cannot create {}", self.complete.display()))
    }

    pub fn remove_partial(&self) {
        let _ = std::fs::remove_file(&self.partial);
    }
}

/// `backup-X.zip`, `backup-X-2.zip`, `backup-X-3.zip`.
fn with_attempt_number(file_name: &str, attempt: u32) -> String {
    if attempt == 1 {
        return file_name.to_string();
    }
    match file_name.strip_suffix(".zip") {
        Some(stem) => format!("{stem}-{attempt}.zip"),
        None => format!("{file_name}-{attempt}"),
    }
}

fn exists_even_as_broken_link(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    use crate::test_dir;

    #[test]
    fn file_name_format() {
        let time = jiff::civil::date(2026, 1, 2)
            .at(3, 4, 5, 0)
            .to_zoned_datetime(jiff::tz::TimeZone::UTC)
            .unwrap();
        assert_eq!(
            zip_file_name("backup", &time),
            "backup-2026-01-02-03-04-05.zip"
        );
        assert_eq!(
            zip_file_name("Work docs", &time),
            "Work docs-2026-01-02-03-04-05.zip"
        );
    }

    #[test]
    fn numbered_names() {
        assert_eq!(with_attempt_number("backup-X.zip", 1), "backup-X.zip");
        assert_eq!(with_attempt_number("backup-X.zip", 2), "backup-X-2.zip");
        assert_eq!(with_attempt_number("x", 3), "x-3");
    }

    #[test]
    fn partial_zip_keeps_existing_files() {
        let dest = test_dir("t-existing");
        // The final name of attempt 1 and the temporary name of attempt 2 already exist.
        fs::write(dest.join("b.zip"), "zip anterior").unwrap();
        fs::write(dest.join("b-2.zip.tmp"), "otro").unwrap();
        let (paths, _file) = create_partial_zip(&dest, "b.zip").unwrap();
        assert_eq!(paths.complete, dest.join("b-3.zip"));
        assert_eq!(paths.partial, dest.join("b-3.zip.tmp"));
        assert_eq!(
            fs::read_to_string(dest.join("b.zip")).unwrap(),
            "zip anterior"
        );
        assert_eq!(
            fs::read_to_string(dest.join("b-2.zip.tmp")).unwrap(),
            "otro"
        );
    }

    #[cfg(unix)]
    #[test]
    fn partial_zip_does_not_follow_symlinks() {
        let dest = test_dir("t-link");
        let victim = test_dir("t-link-victim").join("importante.txt");
        fs::write(&victim, "datos").unwrap();
        std::os::unix::fs::symlink(&victim, dest.join("b.zip.tmp")).unwrap();
        let (paths, _file) = create_partial_zip(&dest, "b.zip").unwrap();
        assert_eq!(paths.complete, dest.join("b-2.zip"));
        assert_eq!(fs::read_to_string(&victim).unwrap(), "datos");
    }
}
