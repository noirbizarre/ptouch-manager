//! Reading an image file into a label.

use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

use miette::Diagnostic;
use ptouch_render::image_loader;
use thiserror::Error;

use super::Image;

/// The largest file `ptouch-render` decodes.
const MAX_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Error, Diagnostic)]
pub(crate) enum LoadError {
    #[error("{}", crate::i18n::fl!("document-file-read", name = .name.to_string(), source = .source.to_string()))]
    #[diagnostic(
        code(ptouch_manager::document::image_read),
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

    #[error("{}", crate::i18n::fl!("document-image-too-large", name = .name.to_string()))]
    #[diagnostic(
        code(ptouch_manager::document::image_too_large),
        help(
            "{}",
            crate::i18n::fl!("document-image-too-large-help")
        )
    )]
    TooLarge { name: String },

    #[error("{}", crate::i18n::fl!("document-image-format", name = .name.to_string()))]
    #[diagnostic(
        code(ptouch_manager::document::image_format),
        help(
            "{}",
            crate::i18n::fl!("document-image-format-help")
        )
    )]
    Format {
        name: String,
        #[source]
        source: ptouch_render::RenderError,
    },
}

/// An image ready to be placed, and its width divided by its height.
#[derive(Debug)]
pub(crate) struct Loaded {
    pub(crate) image: Image,
    pub(crate) proportions: f64,
}

/// Read and decode a file. This blocks: run it outside the main loop.
pub(crate) fn load(path: &Path) -> Result<Loaded, LoadError> {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let read = |source| LoadError::Read {
        name: name.clone(),
        source,
    };
    // Checked first, so that a huge file is not read into memory.
    if std::fs::metadata(path).map_err(read)?.len() > MAX_BYTES {
        return Err(LoadError::TooLarge { name });
    }
    let data = std::fs::read(path).map_err(read)?;
    let decoded = image_loader::load_layer_from_reader(Cursor::new(&data), &Default::default())
        .map_err(|source| LoadError::Format {
            name: name.clone(),
            source,
        })?;
    // Decoded images are never empty.
    let proportions = f64::from(decoded.ink.width()) / f64::from(decoded.ink.height().max(1));
    Ok(Loaded {
        image: Image {
            name,
            data: Arc::new(data),
        },
        proportions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, content: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let directory = tempfile::tempdir().expect("a directory");
        let path = directory.path().join(name);
        std::fs::write(&path, content).expect("written");
        (directory, path)
    }

    #[test]
    fn an_image_file_is_read_with_its_proportions() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
            <rect width="40" height="20"/></svg>"#;
        let (_directory, path) = file("logo.svg", svg);

        let loaded = load(&path).expect("loaded");

        assert_eq!(loaded.image.name, "logo.svg");
        assert_eq!(loaded.image.data.as_slice(), svg);
        assert_eq!(loaded.proportions, 2.0);
    }

    #[test]
    fn a_file_that_is_not_an_image_is_refused_by_name() {
        let (_directory, path) = file("notes.txt", b"not an image");

        let error = load(&path).expect_err("refused");

        assert!(matches!(error, LoadError::Format { .. }));
        assert_eq!(error.to_string(), "notes.txt is not a readable image");
    }

    #[test]
    fn a_missing_file_is_reported() {
        let error = load(Path::new("/nonexistent/logo.png")).expect_err("refused");

        assert!(matches!(error, LoadError::Read { .. }));
    }

    #[test]
    fn an_oversized_file_is_not_read() {
        let (_directory, path) = file("huge.png", b"");
        // Sparse: no disk space is used.
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_len(MAX_BYTES + 1))
            .expect("resized");

        assert!(matches!(load(&path), Err(LoadError::TooLarge { .. })));
    }
}
