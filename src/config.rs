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
#[serde(from = "ConfigFileOfAnyVersion")]
pub struct Config {
    pub selected: usize,
    /// Never empty. The window does not accept a name that another backup has (case is ignored),
    /// but a file edited by hand can have repeated names.
    pub backups: Vec<Backup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Backup {
    /// Start of the ZIP file names (see `engine::validate_name`).
    pub name: String,
    pub sources: Vec<PathBuf>,
    pub destination: Option<PathBuf>,
    /// See `engine::IgnorePatterns`.
    pub ignored: Vec<String>,
    pub last_backup: Option<LastBackup>,
}

/// Version 0.1.0 used this name for all the ZIP files.
pub const DEFAULT_BACKUP_NAME: &str = "backup";

impl Default for Backup {
    fn default() -> Self {
        Self::named(DEFAULT_BACKUP_NAME)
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

/// Version 0.1.0 had only one backup, with its fields at the top level.
#[derive(Default, Deserialize)]
#[serde(default)]
struct ConfigFileOfAnyVersion {
    selected: usize,
    backups: Vec<Backup>,
    sources: Vec<PathBuf>,
    destination: Option<PathBuf>,
    ignored: Vec<String>,
    last_backup: Option<LastBackup>,
}

impl From<ConfigFileOfAnyVersion> for Config {
    fn from(file: ConfigFileOfAnyVersion) -> Self {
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

/// Case is ignored, because Windows ignores it in file names.
pub fn is_same_name(a: &str, b: &str) -> bool {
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

/// "line 3: invalid string". The `Display` of the error has several lines, with a copy of the
/// text, which does not fit in a notice.
fn one_line_parse_error(text: &str, error: &toml::de::Error) -> String {
    let message = error.message().trim_end_matches('\n');
    match error.span() {
        Some(span) => {
            let text_before_error = &text[..span.start.min(text.len())];
            let line = text_before_error.matches('\n').count() + 1;
            format!("line {line}: {message}")
        }
        None => message.to_owned(),
    }
}

impl Config {
    pub fn selected_backup(&self) -> &Backup {
        &self.backups[self.selected]
    }

    pub fn selected_backup_mut(&mut self) -> &mut Backup {
        &mut self.backups[self.selected]
    }

    fn is_name_taken(&self, name: &str) -> bool {
        self.backups
            .iter()
            .any(|backup| is_same_name(&backup.name, name))
    }

    pub fn unselected_names(&self) -> Vec<String> {
        self.backups
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != self.selected)
            .map(|(_, backup)| backup.name.clone())
            .collect()
    }

    pub fn add_and_select(&mut self) {
        let name = (2..)
            .map(|number| format!("{DEFAULT_BACKUP_NAME}-{number}"))
            .find(|name| !self.is_name_taken(name))
            .expect("a free name");
        self.backups.push(Backup::named(&name));
        self.selected = self.backups.len() - 1;
    }

    pub fn has_several_backups(&self) -> bool {
        self.backups.len() > 1
    }

    /// Selects the previous backup. Does nothing if there is only one backup.
    pub fn remove_selected(&mut self) {
        if self.has_several_backups() {
            self.backups.remove(self.selected);
            self.selected = self.selected.saturating_sub(1);
        }
    }

    /// A missing file gives an empty configuration. A file that cannot be read or parsed is an
    /// error, so that the caller does not replace it with an empty one.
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
                one_line_parse_error(&text, &e)
            )
        })
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&config_path()?)
    }

    /// Writes a temporary file and renames it over `path`: if the write stops halfway (for
    /// example, a full disk), the previous configuration stays complete.
    fn save_to(&self, path: &Path) -> Result<()> {
        let tmp_path = path.with_extension("toml.tmp");
        let write_error = || format!("Cannot write {}", path.display());
        std::fs::write(&tmp_path, toml::to_string_pretty(self)?).with_context(write_error)?;
        std::fs::rename(&tmp_path, path).with_context(write_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut config = Config::default();
        *config.selected_backup_mut() = Backup {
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
        config.add_and_select();
        config.selected_backup_mut().sources = vec![PathBuf::from("/p")];
        let text = toml::to_string_pretty(&config).unwrap();
        let reloaded: Config = toml::from_str(&text).unwrap();
        assert_eq!(reloaded.selected, 1);
        assert_eq!(reloaded.backups.len(), 2);
        let (first, second) = (&reloaded.backups[0], &reloaded.backups[1]);
        assert_eq!(first.name, "docs");
        assert_eq!(first.sources, config.backups[0].sources);
        assert_eq!(first.destination, config.backups[0].destination);
        assert_eq!(first.ignored, config.backups[0].ignored);
        let last = first.last_backup.as_ref().unwrap();
        assert_eq!(
            last.date,
            config.backups[0].last_backup.as_ref().unwrap().date
        );
        assert_eq!(last.size, 5);
        assert_eq!(second.name, "backup-2");
        assert_eq!(second.sources, [PathBuf::from("/p")]);
        assert!(second.destination.is_none());
    }

    #[test]
    fn empty_file_is_default() {
        let config: Config = toml::from_str("").unwrap();
        assert_eq!(config.backups.len(), 1);
        assert_eq!(config.selected_backup().name, DEFAULT_BACKUP_NAME);
        assert!(config.selected_backup().sources.is_empty());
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
        let config: Config = toml::from_str(text).unwrap();
        assert_eq!(config.backups.len(), 1);
        let backup = config.selected_backup();
        assert_eq!(backup.name, DEFAULT_BACKUP_NAME);
        assert_eq!(backup.sources, [PathBuf::from(r"C:\Users\Ana\Documents")]);
        assert_eq!(backup.destination, Some(PathBuf::from(r"E:\Backups")));
        assert_eq!(backup.ignored, ["*.tmp"]);
        assert_eq!(backup.last_backup.as_ref().unwrap().size, 7);
    }

    #[test]
    fn old_file_is_saved_in_the_new_format() {
        let folder = crate::test_dir("config-migrate");
        let path = folder.join("config.toml");
        std::fs::write(
            &path,
            "sources = ['C:\\Docs']\ndestination = 'E:\\Backups'\nignored = [\"*.tmp\"]\n",
        )
        .unwrap();
        let mut config = Config::load_from(&path).unwrap();
        config.add_and_select();
        config.save_to(&path).unwrap();
        let reloaded = Config::load_from(&path).unwrap();
        assert_eq!(reloaded.selected, 1);
        assert_eq!(reloaded.backups.len(), 2);
        assert_eq!(reloaded.backups[0].name, DEFAULT_BACKUP_NAME);
        assert_eq!(reloaded.backups[0].sources, [PathBuf::from(r"C:\Docs")]);
        assert_eq!(
            reloaded.backups[0].destination,
            Some(PathBuf::from(r"E:\Backups"))
        );
        assert_eq!(reloaded.backups[0].ignored, ["*.tmp"]);
        assert!(reloaded.backups[1].sources.is_empty());
    }

    #[test]
    fn selected_out_of_range() {
        let config: Config = toml::from_str("selected = 5\n[[backups]]\nname = \"a\"\n").unwrap();
        assert_eq!(config.selected, 0);
    }

    #[test]
    fn add_and_remove() {
        let mut config = Config::default();
        config.add_and_select();
        config.add_and_select();
        let names: Vec<_> = config
            .backups
            .iter()
            .map(|backup| backup.name.as_str())
            .collect();
        assert_eq!(names, ["backup", "backup-2", "backup-3"]);
        assert_eq!(config.selected, 2);
        assert_eq!(config.unselected_names(), ["backup", "backup-2"]);
        assert!(config.is_name_taken("BACKUP-2"));
        assert!(!config.is_name_taken("backup-4"));
        config.selected = 1;
        config.remove_selected();
        assert_eq!(config.selected, 0);
        assert_eq!(config.backups[1].name, "backup-3");
        config.remove_selected();
        config.remove_selected();
        assert_eq!(config.backups.len(), 1);
    }

    #[test]
    fn missing_file_is_default() {
        let folder = crate::test_dir("config-missing");
        assert!(Config::load_from(&folder.join("config.toml")).is_ok());
    }

    #[test]
    fn invalid_file_is_an_error() {
        let folder = crate::test_dir("config-invalid");
        let path = folder.join("config.toml");
        std::fs::write(&path, "ignored = []\nsources = 3\n").unwrap();
        let err = Config::load_from(&path).unwrap_err().to_string();
        assert!(err.contains("is not valid: line 2: "), "{err}");
        assert!(!err.contains('\n'), "{err}");
    }

    #[test]
    fn save_replaces_the_file() {
        let folder = crate::test_dir("config-save");
        let path = folder.join("config.toml");
        std::fs::write(&path, "old").unwrap();
        let mut config = Config::default();
        config.selected_backup_mut().ignored = vec!["*.tmp".into()];
        config.save_to(&path).unwrap();
        assert_eq!(
            Config::load_from(&path).unwrap().selected_backup().ignored,
            ["*.tmp"]
        );
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    }
}
