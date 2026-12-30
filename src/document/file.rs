//! Label files on disk. Their content is described in `format.rs`.

use crate::i18n::fl;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use miette::Diagnostic;
use thiserror::Error;

use super::{Document, FormatError};

/// The extension of a label file, without the dot.
pub(crate) const EXTENSION: &str = "ptlabel";

/// Far above any real label, and low enough that a wrong file, such as a disk
/// image, is not read into memory.
const MAX_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, Error, Diagnostic)]
pub(crate) enum FileError {
    #[error("{}", crate::i18n::fl!("document-file-read", name = .name.to_string(), source = .source.to_string()))]
    #[diagnostic(
        code(ptouch_manager::document::file_read),
        help(
            "{}",
            crate::i18n::fl!("document-file-read-help")
        )
    )]
    Read {
        name: String,
        #[source]
        source: std::io::Error,
    },

    #[error("{}", crate::i18n::fl!("document-file-write", name = .name.to_string(), source = .source.to_string()))]
    #[diagnostic(
        code(ptouch_manager::document::file_write),
        help(
            "{}",
            crate::i18n::fl!("document-file-write-help")
        )
    )]
    Write {
        name: String,
        #[source]
        source: std::io::Error,
    },

    #[error("{}", crate::i18n::fl!("document-file-format", name = .name.to_string(), source = .source.to_string()))]
    #[diagnostic(code(ptouch_manager::document::file_format))]
    Format {
        name: String,
        #[source]
        source: FormatError,
    },
}

impl FileError {
    /// What failed, followed by what to do.
    pub(crate) fn advice(&self) -> String {
        let help = match self {
            // The advice of the format error says more than one of ours could.
            Self::Format { source, .. } => source.help(),
            other => other.help(),
        };
        match help {
            Some(help) => format!("{self}. {help}"),
            None => self.to_string(),
        }
    }
}

/// The name of a file as shown to the user.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Read a label. This blocks: run it outside the main loop.
pub(crate) fn load(path: &Path) -> Result<Document, FileError> {
    let name = file_name(path);
    let read = |source| FileError::Read {
        name: name.clone(),
        source,
    };
    let mut json = String::new();
    File::open(path)
        .map_err(read)?
        // One byte more, to tell a file at the limit from a longer one.
        .take(MAX_BYTES + 1)
        .read_to_string(&mut json)
        .map_err(read)?;
    if json.len() as u64 > MAX_BYTES {
        return Err(read(std::io::Error::other(fl!(
            "the-file-is-larger-than-256-mb"
        ))));
    }
    Document::from_json(&json).map_err(|source| FileError::Format { name, source })
}

/// Write a label, keeping the previous file whole if anything fails. This
/// blocks: run it outside the main loop.
pub(crate) fn save(document: &Document, path: &Path) -> Result<(), FileError> {
    let name = file_name(path);
    let json = document.to_json().map_err(|source| FileError::Format {
        name: name.clone(),
        source,
    })?;
    replace(path, json.as_bytes()).map_err(|source| FileError::Write { name, source })
}

/// Write beside the file, then take its place in one step: a full disk or a
/// power cut leaves either the old file or the new one.
fn replace(path: &Path, content: &[u8]) -> std::io::Result<()> {
    // Renaming over a symbolic link would replace the link, not its target.
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let temporary = temporary(&target);
    let written = write(&temporary, content, &target);
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

/// A name in the same folder, so that renaming stays on one file system.
fn temporary(target: &Path) -> PathBuf {
    static NUMBER: AtomicU64 = AtomicU64::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    target.with_file_name(format!(".ptouch-{}-{number}.tmp", std::process::id()))
}

fn write(temporary: &Path, content: &[u8], target: &Path) -> std::io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        // Never follow or overwrite what another program put there.
        .create_new(true)
        .open(temporary)?;
    // Keep the rights the user gave to the file being replaced.
    if let Ok(previous) = std::fs::metadata(target) {
        file.set_permissions(previous.permissions())?;
    }
    file.write_all(content)?;
    // On disk before the old file goes away.
    file.sync_all()?;
    std::fs::rename(temporary, target)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Arc;

    use super::*;
    use crate::document::{Content, Image, Length, Rect};

    fn label() -> Document {
        let mm = Length::from_mm;
        let mut label = Document::new(mm(12.0), mm(50.0));
        label.add(
            Rect::new(mm(1.0), mm(1.0), mm(10.0), mm(10.0)),
            Content::Image(Image {
                name: "logo.png".into(),
                data: Arc::new(vec![1, 2, 3]),
            }),
        );
        label
    }

    fn files(directory: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(directory)
            .expect("listed")
            .map(|entry| file_name(&entry.expect("an entry").path()))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_saved_label_is_read_back_with_its_images_after_being_moved() {
        let directory = tempfile::tempdir().expect("a directory");
        let saved = directory.path().join("a.ptlabel");
        save(&label(), &saved).expect("saved");
        let moved = directory.path().join("b.ptlabel");
        std::fs::rename(saved, &moved).expect("moved");

        assert_eq!(load(&moved).expect("read"), label());
        assert_eq!(files(directory.path()), ["b.ptlabel"]);
    }

    #[test]
    fn replacing_a_file_keeps_its_rights_and_a_link_to_it() {
        let directory = tempfile::tempdir().expect("a directory");
        let real = directory.path().join("real.ptlabel");
        std::fs::write(&real, "old").expect("written");
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).expect("set");
        let link = directory.path().join("link.ptlabel");
        std::os::unix::fs::symlink(&real, &link).expect("linked");

        save(&label(), &link).expect("saved");

        assert!(link.symlink_metadata().expect("there").is_symlink());
        assert_eq!(load(&real).expect("read"), label());
        let mode = real.metadata().expect("there").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_failed_save_leaves_the_previous_file_and_nothing_else() {
        let directory = tempfile::tempdir().expect("a directory");
        // A directory cannot be replaced by a file.
        let target = directory.path().join("taken.ptlabel");
        std::fs::create_dir(&target).expect("created");

        let error = save(&label(), &target).expect_err("refused");

        assert!(matches!(error, FileError::Write { .. }));
        assert!(error.advice().contains("save the label elsewhere"));
        assert_eq!(files(directory.path()), ["taken.ptlabel"]);
    }

    #[test]
    fn a_newer_file_is_refused_with_the_advice_to_update() {
        let directory = tempfile::tempdir().expect("a directory");
        let path = directory.path().join("new.ptlabel");
        std::fs::write(&path, r#"{"format_version": 99}"#).expect("written");

        let error = load(&path).expect_err("refused");

        assert!(error.to_string().starts_with("new.ptlabel: "));
        assert!(error.advice().contains("Update P-Touch Manager"));
    }

    #[test]
    fn the_desktop_opens_label_files_with_the_application() {
        let mime = include_str!("../../data/io.github.noirbizarre.PtouchManager.xml");
        let desktop = include_str!("../../data/io.github.noirbizarre.PtouchManager.desktop");

        assert!(mime.contains(&format!(r#"<glob pattern="*.{EXTENSION}"/>"#)));
        assert!(mime.contains(r#"type="application/x-ptouch-manager-label""#));
        assert!(desktop.contains("MimeType=application/x-ptouch-manager-label;"));
        assert!(desktop.contains("Exec=ptouch-manager %f"));
    }

    #[test]
    fn a_missing_file_is_reported_by_name() {
        let error = load(Path::new("/nonexistent/gone.ptlabel")).expect_err("refused");

        assert!(error.to_string().starts_with("cannot read gone.ptlabel"));
    }
}
