use std::fs::{self, DirEntry, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::SkippedPath;
use super::ignore::IgnorePatterns;

#[derive(Debug)]
pub enum EntryKind {
    Folder,
    File,
}

#[derive(Debug)]
pub struct Entry {
    pub source_path: PathBuf,
    /// With `/` as the separator.
    pub zip_path: String,
    pub kind: EntryKind,
    /// `None` if the system does not give the modification time.
    pub modified: Option<SystemTime>,
}

#[derive(Debug, Default)]
pub struct Scan {
    pub entries: Vec<Entry>,
    pub skipped: Vec<SkippedPath>,
    pub total_files: u64,
    pub total_bytes: u64,
}

/// A source folder is never ignored, even if its name matches, and a source that is a link is
/// followed.
pub fn scan(sources: &[PathBuf], ignore: &IgnorePatterns) -> Scan {
    let mut scan = Scan::default();
    for (source, root_name) in sources.iter().zip(unique_root_names(sources)) {
        match fs::metadata(source) {
            Ok(metadata) => scan.add_tree(source, root_name, metadata, ignore),
            Err(e) => scan.add_skipped(source, e),
        }
    }
    scan
}

/// Sources with the same folder name get a number: `Fotos`, `Fotos (2)`.
fn unique_root_names(sources: &[PathBuf]) -> Vec<String> {
    let mut used: Vec<String> = Vec::new();
    for source in sources {
        let folder_name = source
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "root".to_string());
        let mut unique_name = folder_name.clone();
        let mut number = 2;
        while used.contains(&unique_name) {
            unique_name = format!("{folder_name} ({number})");
            number += 1;
        }
        used.push(unique_name);
    }
    used
}

struct PendingItem {
    source_path: PathBuf,
    zip_path: String,
    metadata: Metadata,
}

impl Scan {
    /// Adds each folder before its contents, in name order. Symbolic links and other special file
    /// types are ignored (links are not followed). Uses a stack, not recursion: a very deep tree
    /// cannot overflow the stack of the thread.
    fn add_tree(
        &mut self,
        root: &Path,
        root_name: String,
        metadata: Metadata,
        ignore: &IgnorePatterns,
    ) {
        let mut stack = vec![PendingItem {
            source_path: root.to_path_buf(),
            zip_path: root_name,
            metadata,
        }];
        while let Some(item) = stack.pop() {
            if item.metadata.is_file() {
                self.total_files += 1;
                self.total_bytes += item.metadata.len();
                self.add_entry(item, EntryKind::File);
            } else if item.metadata.is_dir() {
                let children = self.list_children(&item, ignore);
                self.add_entry(item, EntryKind::Folder);
                stack.extend(children.into_iter().rev());
            }
        }
    }

    fn add_entry(&mut self, item: PendingItem, kind: EntryKind) {
        self.entries.push(Entry {
            source_path: item.source_path,
            zip_path: item.zip_path,
            kind,
            modified: item.metadata.modified().ok(),
        });
    }

    fn add_skipped(&mut self, path: &Path, error: io::Error) {
        self.skipped.push(SkippedPath {
            path: path.to_path_buf(),
            reason: error.to_string(),
        });
    }

    fn list_children(&mut self, folder: &PendingItem, ignore: &IgnorePatterns) -> Vec<PendingItem> {
        let dir_entries = match fs::read_dir(&folder.source_path) {
            Ok(dir_entries) => dir_entries,
            Err(e) => {
                self.add_skipped(&folder.source_path, e);
                return Vec::new();
            }
        };
        let mut children = Vec::new();
        for dir_entry in dir_entries {
            match dir_entry.and_then(with_metadata) {
                Ok((child, _)) if ignore.matches(&child.file_name()) => {}
                Ok(child) => children.push(child),
                Err(e) => self.add_skipped(&folder.source_path, e),
            }
        }
        children.sort_by_key(|(child, _)| child.file_name());
        children
            .into_iter()
            .map(|(child, metadata)| PendingItem {
                source_path: child.path(),
                zip_path: format!(
                    "{}/{}",
                    folder.zip_path,
                    child.file_name().to_string_lossy()
                ),
                metadata,
            })
            .collect()
    }
}

/// On Windows, `DirEntry::metadata` comes from the folder listing and does not need a separate
/// system call for each file.
fn with_metadata(dir_entry: DirEntry) -> io::Result<(DirEntry, Metadata)> {
    let metadata = dir_entry.metadata()?;
    Ok((dir_entry, metadata))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir;
    use std::fs;

    #[test]
    fn names_and_duplicates() {
        let base = test_dir("scan");
        let a = base.join("x/Fotos");
        let b = base.join("y/Fotos");
        fs::create_dir_all(a.join("sub")).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("sub/f.txt"), b"hola").unwrap();
        fs::write(b.join("g.txt"), b"ab").unwrap();

        let scanned = scan(&[a, b], &IgnorePatterns::default());
        let zip_paths: Vec<_> = scanned
            .entries
            .iter()
            .map(|e| e.zip_path.as_str())
            .collect();
        assert!(zip_paths.contains(&"Fotos"));
        assert!(zip_paths.contains(&"Fotos/sub/f.txt"));
        assert!(zip_paths.contains(&"Fotos (2)"));
        assert!(zip_paths.contains(&"Fotos (2)/g.txt"));
        assert_eq!(scanned.total_files, 2);
        assert_eq!(scanned.total_bytes, 6);
    }

    #[test]
    fn ignored_entries() {
        let base = test_dir("scan-ignore");
        let src = base.join("vendor");
        fs::create_dir_all(src.join("node_modules/pkg")).unwrap();
        fs::create_dir_all(src.join("app")).unwrap();
        fs::write(src.join("node_modules/pkg/index.js"), b"x").unwrap();
        fs::write(src.join("app/main.js"), b"xy").unwrap();
        fs::write(src.join("app/borrar.tmp"), b"xyz").unwrap();

        // The source is named `vendor`, but a source is never ignored.
        let scanned = scan(
            &[src],
            &IgnorePatterns::new(&["node_modules", "vendor", "*.tmp"]),
        );
        let zip_paths: Vec<_> = scanned
            .entries
            .iter()
            .map(|e| e.zip_path.as_str())
            .collect();
        assert_eq!(zip_paths, ["vendor", "vendor/app", "vendor/app/main.js"]);
        assert_eq!(scanned.total_files, 1);
        assert_eq!(scanned.total_bytes, 2);
        assert!(scanned.skipped.is_empty());
    }

    #[test]
    fn folder_before_contents_in_name_order() {
        let base = test_dir("scan-order");
        let src = base.join("src");
        fs::create_dir_all(src.join("b/d")).unwrap();
        fs::write(src.join("c.txt"), b"").unwrap();
        fs::write(src.join("a.txt"), b"").unwrap();
        fs::write(src.join("b/d/e.txt"), b"").unwrap();
        fs::write(src.join("b/z.txt"), b"").unwrap();

        let scanned = scan(&[src], &IgnorePatterns::default());
        let zip_paths: Vec<_> = scanned
            .entries
            .iter()
            .map(|e| e.zip_path.as_str())
            .collect();
        assert_eq!(
            zip_paths,
            [
                "src",
                "src/a.txt",
                "src/b",
                "src/b/d",
                "src/b/d/e.txt",
                "src/b/z.txt",
                "src/c.txt"
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed() {
        let base = test_dir("scan-links");
        let src = base.join("src");
        let outside = base.join("outside");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("f.txt"), b"x").unwrap();
        std::os::unix::fs::symlink(&outside, src.join("dir-link")).unwrap();
        std::os::unix::fs::symlink(outside.join("f.txt"), src.join("file-link")).unwrap();

        let scanned = scan(&[src], &IgnorePatterns::default());
        let zip_paths: Vec<_> = scanned
            .entries
            .iter()
            .map(|e| e.zip_path.as_str())
            .collect();
        assert_eq!(zip_paths, ["src"]);
        assert_eq!(scanned.total_files, 0);
    }
}
