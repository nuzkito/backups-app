use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

pub const NAME_MAX_CHARS: usize = 60;

const INVALID_NAME_CHARS: &str = "<>:\"/\\|?*";

/// The name is part of the path of the ZIP, so a separator such as `\` or `/` would write the
/// file in a different folder.
pub fn validate_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        bail!("Write a name for the backup.");
    }
    if name.trim() != name {
        bail!("The name cannot start or end with a space.");
    }
    if name.chars().count() > NAME_MAX_CHARS {
        bail!("The name is too long. Use {NAME_MAX_CHARS} characters or fewer.");
    }
    if name
        .chars()
        .any(|c| c.is_control() || INVALID_NAME_CHARS.contains(c))
    {
        bail!("The name cannot contain these characters: < > : \" / \\ | ? *");
    }
    Ok(())
}

#[derive(Debug)]
pub struct CanonicalFolders {
    pub sources: Vec<PathBuf>,
    pub destination: PathBuf,
}

pub fn validate_folders(sources: &[PathBuf], destination: &Path) -> Result<CanonicalFolders> {
    if sources.is_empty() {
        bail!("Add at least one source folder.");
    }
    let mut canonical_sources = Vec::new();
    for source in sources {
        let Some(canonical) = canonical_folder(source) else {
            bail!("The source folder does not exist: {}", source.display());
        };
        canonical_sources.push(canonical);
    }

    let Some(canonical_destination) = canonical_folder(destination) else {
        bail!(
            "The destination folder does not exist: {}",
            destination.display()
        );
    };
    if !can_write(&canonical_destination) {
        bail!(
            "Cannot write to the destination folder: {}",
            destination.display()
        );
    }

    reject_destination_inside_source(&canonical_destination, &canonical_sources)?;
    reject_overlapping_sources(&canonical_sources)?;
    Ok(CanonicalFolders {
        sources: canonical_sources,
        destination: canonical_destination,
    })
}

fn canonical_folder(path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok().filter(|path| path.is_dir())
}

/// The test file is created with `create_new`, so an existing file (or a symbolic link planted
/// with the same name) is never truncated or deleted: only the file created here is removed.
fn can_write(folder: &Path) -> bool {
    for attempt in 0..100 {
        let probe = folder.join(format!(
            ".backups-write-test-{}-{attempt}",
            std::process::id()
        ));
        match OpenOptions::new().write(true).create_new(true).open(&probe) {
            Ok(file) => {
                drop(file);
                let _ = std::fs::remove_file(&probe);
                return true;
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => return false,
        }
    }
    false
}

fn reject_destination_inside_source(destination: &Path, sources: &[PathBuf]) -> Result<()> {
    if let Some(source) = sources
        .iter()
        .find(|source| destination.starts_with(source))
    {
        bail!(
            "The destination is inside the source folder {}. The ZIP would include itself.",
            source.display()
        );
    }
    Ok(())
}

fn reject_overlapping_sources(sources: &[PathBuf]) -> Result<()> {
    for (inner_index, inner) in sources.iter().enumerate() {
        for (outer_index, outer) in sources.iter().enumerate() {
            if inner_index != outer_index && inner.starts_with(outer) {
                bail!(
                    "The folder {} is inside {}. The files would appear twice.",
                    inner.display(),
                    outer.display()
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    use crate::test_dir;

    #[test]
    fn name_rules() {
        assert!(validate_name("backup").is_ok());
        assert!(validate_name("Work docs (2026)").is_ok());
        assert!(validate_name("café.v2").is_ok());
        assert!(validate_name("").is_err());
        assert!(validate_name("   ").is_err());
        assert!(validate_name(" a").is_err());
        assert!(validate_name("a ").is_err());
        assert!(validate_name("..\\x").is_err());
        assert!(validate_name("a/b").is_err());
        assert!(validate_name("a:b").is_err());
        assert!(validate_name("a\tb").is_err());
        assert!(validate_name(&"x".repeat(NAME_MAX_CHARS)).is_ok());
        assert!(validate_name(&"x".repeat(NAME_MAX_CHARS + 1)).is_err());
    }

    #[test]
    fn no_sources() {
        let dest = test_dir("v-nosrc");
        assert!(validate_folders(&[], &dest).is_err());
    }

    #[test]
    fn missing_source_and_dest() {
        let dest = test_dir("v-missing");
        assert!(validate_folders(&[dest.join("nope")], &dest).is_err());
        let source = test_dir("v-missing-src");
        assert!(validate_folders(&[source], &dest.join("nope")).is_err());
    }

    #[test]
    fn dest_inside_source() {
        let source = test_dir("v-destin");
        let dest = source.join("out");
        fs::create_dir_all(&dest).unwrap();
        assert!(validate_folders(&[source], &dest).is_err());
    }

    #[test]
    fn nested_sources() {
        let source = test_dir("v-nested");
        let inner = source.join("inner");
        fs::create_dir_all(&inner).unwrap();
        let dest = test_dir("v-nested-dest");
        assert!(validate_folders(&[source.clone(), inner], &dest).is_err());
        assert!(validate_folders(&[source.clone(), source], &dest).is_err());
    }

    #[test]
    fn probe_keeps_existing_files() {
        let source = test_dir("v-probe-src");
        let dest = test_dir("v-probe-dest");
        // A file with the old fixed probe name and one with the name the probe tries first.
        let old_probe = dest.join(".backups-write-test");
        let first_probe = dest.join(format!(".backups-write-test-{}-0", std::process::id()));
        fs::write(&old_probe, "datos").unwrap();
        fs::write(&first_probe, "datos").unwrap();
        assert!(validate_folders(&[source], &dest).is_ok());
        assert_eq!(fs::read_to_string(&old_probe).unwrap(), "datos");
        assert_eq!(fs::read_to_string(&first_probe).unwrap(), "datos");
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn probe_does_not_follow_symlinks() {
        let source = test_dir("v-link-src");
        let dest = test_dir("v-link-dest");
        let victim = test_dir("v-link-victim").join("importante.txt");
        fs::write(&victim, "datos").unwrap();
        let link = dest.join(format!(".backups-write-test-{}-0", std::process::id()));
        std::os::unix::fs::symlink(&victim, &link).unwrap();
        assert!(validate_folders(&[source], &dest).is_ok());
        assert_eq!(fs::read_to_string(&victim).unwrap(), "datos");
        assert!(link.symlink_metadata().is_ok());
    }

    #[test]
    fn separate_folders_are_valid() {
        let a = test_dir("v-ok-a");
        let b = test_dir("v-ok-b");
        let dest = test_dir("v-ok-d");
        assert!(validate_folders(&[a, b], &dest).is_ok());
    }
}
