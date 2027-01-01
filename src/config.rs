//! Application configuration, stored as TOML next to the executable (portable application).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Example of the file:
///
/// ```toml
/// selected = 0
///
/// [[backups]]
/// name = "documents"
/// sources = ['C:\Users\Ana\Documents']
/// destination = 'E:\Backups'
/// ignored = [
///     "node_modules",
///     "*.tmp",
/// ]
///
/// [backups.last_backup]
/// name = "documents-2026-11-21-18-30-00.zip"
/// date = "2026-11-21T17:30:00Z"
/// size = 3456789012
///
/// [[backups]]
/// name = "photos"
/// sources = ['C:\Users\Ana\Pictures']
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(from = "ConfigFile")]
pub struct Config {
    /// Index in `backups` of the backup that the window shows.
    pub selected: usize,
    /// Never empty. The window does not accept a name that another backup has (case is ignored),
    /// but a file edited by hand can have repeated names.
    pub backups: Vec<Backup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Backup {
    /// Start of the ZIP file names (see `engine::check_name`).
    pub name: String,
    pub sources: Vec<PathBuf>,
    pub destination: Option<PathBuf>,
    /// Exclusion patterns (see `engine::Ignore`).
    pub ignored: Vec<String>,
    pub last_backup: Option<LastBackup>,
}

/// Name of the first backup. Version 0.1.0 used it for all the ZIP files.
pub const DEFAULT_NAME: &str = "backup";

impl Default for Backup {
    fn default() -> Self {
        Self::named(DEFAULT_NAME)
    }
}

impl Backup {
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            sources: Vec::new(),
            destination: None,
            ignored: Vec::new(),
            last_backup: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastBackup {
    /// File name of the ZIP, without the folder.
    pub name: String,
    /// Start of the backup, the same time as in the file name.
    pub date: jiff::Timestamp,
    /// Size of the ZIP, in bytes.
    pub size: u64,
}

/// Contents of the file as it is read. It also accepts the format of version 0.1.0, which had
/// one backup with its fields at the top level.
#[derive(Default, Deserialize)]
#[serde(default)]
struct ConfigFile {
    selected: usize,
    backups: Vec<Backup>,
    sources: Vec<PathBuf>,
    destination: Option<PathBuf>,
    ignored: Vec<String>,
    last_backup: Option<LastBackup>,
}

impl From<ConfigFile> for Config {
    fn from(file: ConfigFile) -> Self {
        let mut backups = file.backups;
        if backups.is_empty() {
            backups.push(Backup {
                sources: file.sources,
                destination: file.destination,
                ignored: file.ignored,
                last_backup: file.last_backup,
                ..Backup::default()
            });
        }
        Self {
            selected: file.selected.min(backups.len() - 1),
            backups,
        }
    }
}

/// Compares two backup names. Case is ignored, because Windows ignores it in file names.
pub fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            selected: 0,
            backups: vec![Backup::default()],
        }
    }
}

fn config_path() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("Cannot find the executable")?;
    let dir = exe
        .parent()
        .context("Cannot find the folder of the executable")?;
    Ok(dir.join("config.toml"))
}

/// One-line description of a parse error: "line 3: invalid string". The `Display` of the
/// error has several lines, with a copy of the text, which does not fit in a notice.
fn parse_error(text: &str, err: &toml::de::Error) -> String {
    let message = err.message().trim_end_matches('\n');
    match err.span() {
        Some(span) => {
            let line = text[..span.start.min(text.len())].matches('\n').count() + 1;
            format!("line {line}: {message}")
        }
        None => message.to_owned(),
    }
}

impl Config {
    pub fn current(&self) -> &Backup {
        &self.backups[self.selected]
    }

    pub fn current_mut(&mut self) -> &mut Backup {
        &mut self.backups[self.selected]
    }

    /// `true` if a backup other than the one at index `except` has this name.
    pub fn name_taken(&self, name: &str, except: Option<usize>) -> bool {
        self.backups
            .iter()
            .enumerate()
            .any(|(i, b)| Some(i) != except && same_name(&b.name, name))
    }

    /// Names of the backups that are not selected.
    pub fn other_names(&self) -> Vec<String> {
        (self.backups.iter().enumerate())
            .filter(|(i, _)| *i != self.selected)
            .map(|(_, b)| b.name.clone())
            .collect()
    }

    /// Adds an empty backup with a free name ("backup-2", "backup-3"...) and selects it.
    pub fn add(&mut self) {
        let name = (2..)
            .map(|n| format!("{DEFAULT_NAME}-{n}"))
            .find(|n| !self.name_taken(n, None))
            .expect("a free name");
        self.backups.push(Backup::named(&name));
        self.selected = self.backups.len() - 1;
    }

    /// Removes the selected backup and selects the previous one. Does nothing if it is the
    /// only backup.
    pub fn remove_current(&mut self) {
        if self.backups.len() > 1 {
            self.backups.remove(self.selected);
            self.selected = self.selected.saturating_sub(1);
        }
    }

    /// Loads the configuration. A missing file gives an empty configuration. A file that cannot
    /// be read or parsed is an error, so that the caller does not replace it with an empty one.
    pub fn load() -> Result<Self> {
        Self::load_from(&config_path()?)
    }

    fn load_from(path: &Path) -> Result<Self> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e).with_context(|| format!("Cannot read {}", path.display())),
        };
        toml::from_str(&text).map_err(|e| {
            anyhow::anyhow!(
                "{} is not valid: {}",
                path.display(),
                parse_error(&text, &e)
            )
        })
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&config_path()?)
    }

    /// Writes a temporary file and renames it over `path`: if the write stops halfway (for
    /// example, a full disk), the previous configuration stays complete.
    fn save_to(&self, path: &Path) -> Result<()> {
        let tmp = path.with_extension("toml.tmp");
        let write_error = || format!("Cannot write {}", path.display());
        std::fs::write(&tmp, toml::to_string_pretty(self)?).with_context(write_error)?;
        std::fs::rename(&tmp, path).with_context(write_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut c = Config::default();
        *c.current_mut() = Backup {
            name: "docs".into(),
            sources: vec![PathBuf::from("/a"), PathBuf::from("/b")],
            destination: Some(PathBuf::from("/d")),
            ignored: vec!["node_modules".into(), "*.tmp".into()],
            last_backup: Some(LastBackup {
                name: "x.zip".into(),
                date: jiff::Timestamp::from_second(1_800_000_000).unwrap(),
                size: 5,
            }),
        };
        c.add();
        c.current_mut().sources = vec![PathBuf::from("/p")];
        let s = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert_eq!(back.selected, 1);
        assert_eq!(back.backups.len(), 2);
        let (a, b) = (&back.backups[0], &back.backups[1]);
        assert_eq!(a.name, "docs");
        assert_eq!(a.sources, c.backups[0].sources);
        assert_eq!(a.destination, c.backups[0].destination);
        assert_eq!(a.ignored, c.backups[0].ignored);
        let last = a.last_backup.as_ref().unwrap();
        assert_eq!(last.date, c.backups[0].last_backup.as_ref().unwrap().date);
        assert_eq!(last.size, 5);
        assert_eq!(b.name, "backup-2");
        assert_eq!(b.sources, [PathBuf::from("/p")]);
        assert!(b.destination.is_none());
    }

    #[test]
    fn empty_file_is_default() {
        let c: Config = toml::from_str("").unwrap();
        assert_eq!(c.backups.len(), 1);
        assert_eq!(c.current().name, DEFAULT_NAME);
        assert!(c.current().sources.is_empty());
    }

    #[test]
    fn old_format_becomes_one_backup() {
        let text = r#"
            sources = ['C:\Users\Ana\Documents']
            destination = 'E:\Backups'
            ignored = ["*.tmp"]

            [last_backup]
            name = "backup-2026-11-21-18-30-00.zip"
            date = "2026-11-21T17:30:00Z"
            size = 7
        "#;
        let c: Config = toml::from_str(text).unwrap();
        assert_eq!(c.backups.len(), 1);
        let b = c.current();
        assert_eq!(b.name, DEFAULT_NAME);
        assert_eq!(b.sources, [PathBuf::from(r"C:\Users\Ana\Documents")]);
        assert_eq!(b.destination, Some(PathBuf::from(r"E:\Backups")));
        assert_eq!(b.ignored, ["*.tmp"]);
        assert_eq!(b.last_backup.as_ref().unwrap().size, 7);
    }

    #[test]
    fn old_file_is_saved_in_the_new_format() {
        let d = crate::test_dir("config-migrate");
        let path = d.join("config.toml");
        std::fs::write(
            &path,
            "sources = ['C:\\Docs']\ndestination = 'E:\\Backups'\nignored = [\"*.tmp\"]\n",
        )
        .unwrap();
        let mut c = Config::load_from(&path).unwrap();
        c.add();
        c.save_to(&path).unwrap();
        let back = Config::load_from(&path).unwrap();
        assert_eq!(back.selected, 1);
        assert_eq!(back.backups.len(), 2);
        assert_eq!(back.backups[0].name, DEFAULT_NAME);
        assert_eq!(back.backups[0].sources, [PathBuf::from(r"C:\Docs")]);
        assert_eq!(
            back.backups[0].destination,
            Some(PathBuf::from(r"E:\Backups"))
        );
        assert_eq!(back.backups[0].ignored, ["*.tmp"]);
        assert!(back.backups[1].sources.is_empty());
    }

    #[test]
    fn selected_out_of_range() {
        let c: Config = toml::from_str("selected = 5\n[[backups]]\nname = \"a\"\n").unwrap();
        assert_eq!(c.selected, 0);
    }

    #[test]
    fn add_and_remove() {
        let mut c = Config::default();
        c.add();
        c.add();
        let names: Vec<_> = c.backups.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["backup", "backup-2", "backup-3"]);
        assert_eq!(c.selected, 2);
        assert!(c.name_taken("BACKUP-2", Some(0)));
        assert!(!c.name_taken("backup-2", Some(1)));
        assert!(c.name_taken("backup", None));
        c.selected = 1;
        c.remove_current();
        assert_eq!(c.selected, 0);
        assert_eq!(c.backups[1].name, "backup-3");
        c.remove_current();
        c.remove_current();
        assert_eq!(c.backups.len(), 1);
    }

    #[test]
    fn missing_file_is_default() {
        let d = crate::test_dir("config-missing");
        assert!(Config::load_from(&d.join("config.toml")).is_ok());
    }

    #[test]
    fn invalid_file_is_an_error() {
        let d = crate::test_dir("config-invalid");
        let path = d.join("config.toml");
        std::fs::write(&path, "ignored = []\nsources = 3\n").unwrap();
        let err = Config::load_from(&path).unwrap_err().to_string();
        assert!(err.contains("is not valid: line 2: "), "{err}");
        assert!(!err.contains('\n'), "{err}");
    }

    #[test]
    fn save_replaces_the_file() {
        let d = crate::test_dir("config-save");
        let path = d.join("config.toml");
        std::fs::write(&path, "old").unwrap();
        let mut c = Config::default();
        c.current_mut().ignored = vec!["*.tmp".into()];
        c.save_to(&path).unwrap();
        assert_eq!(
            Config::load_from(&path).unwrap().current().ignored,
            ["*.tmp"]
        );
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
    }
}
