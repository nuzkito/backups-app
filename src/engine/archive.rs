use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use anyhow::{Context, Result};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use super::scan::{Entry, EntryKind, Scan};
use super::{Cancelled, Progress, SkippedPath};

const ALREADY_COMPRESSED_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "heic", "mp4", "mkv", "avi", "mov", "webm", "mp3", "aac",
    "ogg", "flac", "m4a", "zip", "7z", "rar", "gz", "bz2", "xz", "zst", "docx", "xlsx", "pptx",
    "odt", "ods", "odp", "pdf", "jar", "apk",
];

/// Windows Explorer cannot open a ZIP with an entry name of this length or more. Other programs
/// (7-Zip, WinRAR) can open it.
const EXPLORER_NAME_LIMIT_UTF8_BYTES: usize = 260;

const COPY_BUFFER_BYTES: usize = 256 * 1024;

#[derive(Debug, Default)]
pub struct ZipSummary {
    pub copied_files: u64,
    pub skipped: Vec<SkippedPath>,
    pub too_long_for_explorer: Vec<PathBuf>,
}

pub fn write_zip(
    file: File,
    scan: &Scan,
    cancel: &AtomicBool,
    on_progress: impl FnMut(Progress),
) -> Result<ZipSummary> {
    let mut archiver = Archiver {
        zip: ZipWriter::new(file),
        scan,
        cancel,
        on_progress,
        copy_buffer: vec![0; COPY_BUFFER_BYTES],
        copied_bytes: 0,
        summary: ZipSummary::default(),
    };
    for entry in &scan.entries {
        archiver.add(entry)?;
    }
    archiver.finish()
}

struct Archiver<'a, F> {
    zip: ZipWriter<File>,
    scan: &'a Scan,
    cancel: &'a AtomicBool,
    on_progress: F,
    copy_buffer: Vec<u8>,
    copied_bytes: u64,
    summary: ZipSummary,
}

impl<F: FnMut(Progress)> Archiver<'_, F> {
    fn add(&mut self, entry: &Entry) -> Result<()> {
        self.stop_if_cancelled()?;
        match entry.kind {
            EntryKind::Folder => self.add_folder(entry)?,
            EntryKind::File => {
                self.report_progress(entry);
                match File::open(&entry.source_path) {
                    Ok(source) => self.add_file(entry, source)?,
                    Err(e) => {
                        self.summary.skipped.push(SkippedPath {
                            path: entry.source_path.clone(),
                            reason: e.to_string(),
                        });
                        return Ok(());
                    }
                }
            }
        }
        if is_too_long_for_explorer(&entry.zip_path) {
            self.summary
                .too_long_for_explorer
                .push(entry.source_path.clone());
        }
        Ok(())
    }

    fn stop_if_cancelled(&self) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Cancelled.into());
        }
        Ok(())
    }

    fn report_progress(&mut self, entry: &Entry) {
        (self.on_progress)(Progress {
            current_file: entry.source_path.clone(),
            copied_files: self.summary.copied_files,
            copied_bytes: self.copied_bytes,
            total_files: self.scan.total_files,
            total_bytes: self.scan.total_bytes,
        });
    }

    fn add_folder(&mut self, entry: &Entry) -> Result<()> {
        self.zip
            .add_directory(
                entry.zip_path.as_str(),
                entry_options(entry.modified, CompressionMethod::Stored),
            )
            .with_context(|| cannot_write(entry))
    }

    fn add_file(&mut self, entry: &Entry, mut source: File) -> Result<()> {
        self.zip
            .start_file(
                entry.zip_path.as_str(),
                entry_options(entry.modified, compression_for(&entry.source_path)),
            )
            .with_context(|| cannot_write(entry))?;
        loop {
            self.stop_if_cancelled()?;
            let read_bytes = source
                .read(&mut self.copy_buffer)
                .with_context(|| format!("Cannot read {}", entry.source_path.display()))?;
            if read_bytes == 0 {
                break;
            }
            self.zip
                .write_all(&self.copy_buffer[..read_bytes])
                .with_context(|| cannot_write(entry))?;
            self.copied_bytes += read_bytes as u64;
        }
        self.summary.copied_files += 1;
        Ok(())
    }

    fn finish(self) -> Result<ZipSummary> {
        let file = self.zip.finish().context("Cannot finish the ZIP file")?;
        // Write the data to disk before the caller renames the file: a power failure must not
        // leave a damaged ZIP with the final name.
        file.sync_all()
            .context("Cannot save the ZIP file to the disk")?;
        Ok(self.summary)
    }
}

fn cannot_write(entry: &Entry) -> String {
    format!("Cannot write {}", entry.zip_path)
}

fn compression_for(path: &Path) -> CompressionMethod {
    let is_already_compressed = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|extension| ALREADY_COMPRESSED_EXTENSIONS.contains(&extension.as_str()));
    if is_already_compressed {
        CompressionMethod::Stored
    } else {
        CompressionMethod::Deflated
    }
}

fn entry_options(
    modified: Option<SystemTime>,
    compression: CompressionMethod,
) -> SimpleFileOptions {
    let options = SimpleFileOptions::default()
        .compression_method(compression)
        .large_file(true);
    match modified.and_then(zip_date_time) {
        Some(date_time) => options.last_modified_time(date_time),
        None => options,
    }
}

fn zip_date_time(time: SystemTime) -> Option<DateTime> {
    let local = jiff::ZonedDateTime::try_from(time).ok()?;
    DateTime::from_date_and_time(
        u16::try_from(local.year()).ok()?,
        local.month() as u8,
        local.day() as u8,
        local.hour() as u8,
        local.minute() as u8,
        local.second() as u8,
    )
    .ok()
}

fn is_too_long_for_explorer(zip_path: &str) -> bool {
    zip_path.len() >= EXPLORER_NAME_LIMIT_UTF8_BYTES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compressed_formats_are_stored() {
        assert_eq!(
            compression_for(Path::new("a/b.JPG")),
            CompressionMethod::Stored
        );
        assert_eq!(
            compression_for(Path::new("a/b.pdf")),
            CompressionMethod::Stored
        );
        assert_eq!(
            compression_for(Path::new("a/b.txt")),
            CompressionMethod::Deflated
        );
        assert_eq!(
            compression_for(Path::new("a/noext")),
            CompressionMethod::Deflated
        );
    }

    #[test]
    fn explorer_name_limit() {
        assert!(!is_too_long_for_explorer(&"x".repeat(259)));
        assert!(is_too_long_for_explorer(&"x".repeat(260)));
        let two_byte_char = "ó";
        assert!(is_too_long_for_explorer(&two_byte_char.repeat(130)));
    }
}
