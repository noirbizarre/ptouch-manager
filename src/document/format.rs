//! The serialized form of a label, as JSON.
//!
//! `format_version` is raised when an older application would misread a label:
//! a removed or reinterpreted field, or a new kind of object. An application
//! reads its own version and the older ones, and refuses newer ones rather than
//! dropping what it does not know.

use std::collections::HashSet;

use miette::Diagnostic;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::Document;

const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Error, Diagnostic)]
pub(crate) enum FormatError {
    #[error("{}", crate::i18n::fl!("document-newer-format", found = .found.to_string(), read = FORMAT_VERSION.to_string()))]
    #[diagnostic(
        code(ptouch_manager::document::newer_format),
        help(
            "{}",
            crate::i18n::fl!("document-newer-format-help")
        )
    )]
    Newer { found: u32 },

    #[error("{}", crate::i18n::fl!("document-malformed", cause = .0.to_string()))]
    #[diagnostic(
        code(ptouch_manager::document::malformed),
        help(
            "{}",
            crate::i18n::fl!("document-malformed-help")
        )
    )]
    Malformed(#[from] serde_json::Error),

    #[error("{}", crate::i18n::fl!("document-duplicate-id", cause = .0.to_string()))]
    #[diagnostic(
        code(ptouch_manager::document::duplicate_id),
        help("{}", crate::i18n::fl!("document-duplicate-id-help"))
    )]
    DuplicateId(u64),
}

/// Read first, because the rest of a newer format may not parse at all.
#[derive(Deserialize)]
struct Header {
    format_version: u32,
}

#[derive(Serialize, Deserialize)]
struct File<D> {
    format_version: u32,
    #[serde(flatten)]
    document: D,
}

impl Document {
    pub(crate) fn to_json(&self) -> Result<String, FormatError> {
        Ok(serde_json::to_string_pretty(&File {
            format_version: FORMAT_VERSION,
            document: self,
        })?)
    }

    /// Read a label. Its geometry is not judged here: see
    /// [`Document::validate`], so that a flawed label can be opened and fixed.
    pub(crate) fn from_json(json: &str) -> Result<Self, FormatError> {
        let Header { format_version } = serde_json::from_str(json)?;
        if format_version > FORMAT_VERSION {
            return Err(FormatError::Newer {
                found: format_version,
            });
        }
        let File { document, .. } = serde_json::from_str::<File<Self>>(json)?;
        let mut ids = HashSet::new();
        if let Some(object) = document.objects().iter().find(|o| !ids.insert(o.id())) {
            return Err(FormatError::DuplicateId(object.id().0));
        }
        Ok(document)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::document::tests::{mm, rect, text};
    use crate::document::{
        Axis, Code, Content, Correction, Fill, Frame, FrameKind, Image, Length, Line, Orientation,
        Pattern, Rotation, Shape, ShapeKind, Symbology, Table,
    };

    fn label() -> Document {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.orientation = Orientation::Vertical;
        document.margins.left = mm(1.5);
        let id = document.add(rect(1.0, 2.0, 8.0, 4.0), text("Port 1"));
        document.object_mut(id).expect("it exists").rotation = Rotation::from(90);
        document.add(
            rect(1.0, 8.0, 8.0, 8.0),
            Content::Image(Image {
                name: String::new(),
                data: Arc::new(vec![0, 1, 254, 255]),
            }),
        );
        document
    }

    #[test]
    fn lines_and_shapes_are_read_back_as_they_were_written() {
        let mut document = label();
        document.add(
            rect(1.0, 1.0, 20.0, 0.5),
            Content::Line(Line {
                pattern: Pattern::Dotted,
            }),
        );
        document.add(
            rect(1.0, 1.0, 8.0, 8.0),
            Content::Shape(Shape {
                kind: ShapeKind::Triangle,
                outline: mm(0.5),
                pattern: Pattern::Dashed,
                fill: Fill::White,
            }),
        );

        let json = document.to_json().expect("serializable");

        assert_eq!(Document::from_json(&json).expect("readable"), document);
        assert!(json.contains(r#""type": "line""#) && json.contains(r#""fill": "white""#));
    }

    #[test]
    fn frames_are_read_back_as_they_were_written() {
        let mut document = label();
        for style in FrameKind::ALL {
            document.add(
                rect(1.0, 1.0, 20.0, 8.0),
                Content::Frame(Frame {
                    style,
                    thickness: mm(0.5),
                    corner: mm(2.0),
                    white: true,
                    follow: true,
                }),
            );
        }

        let json = document.to_json().expect("serializable");

        assert_eq!(Document::from_json(&json).expect("readable"), document);
        assert!(json.contains(r#""style": "pearl_border""#));
    }

    #[test]
    fn codes_are_read_back_as_they_were_written() {
        let mut document = label();
        for symbology in Symbology::ALL {
            document.add(
                rect(1.0, 1.0, 20.0, 8.0),
                Content::Code(Code {
                    quiet_zone: false,
                    check_digit: true,
                    bearer_bars: true,
                    correction: Correction::High,
                    ..Code::new(symbology)
                }),
            );
        }

        let json = document.to_json().expect("serializable");

        assert_eq!(Document::from_json(&json).expect("readable"), document);
        assert!(json.contains(r#""symbology": "data_matrix""#));
    }

    #[test]
    fn a_table_is_read_back_as_it_was_written() {
        let mut table = Table::new(2, 3);
        table.set_cell_text((0, 0), "Port 1".into());
        table.merge((1, 0), Axis::Column);
        table.bold = true;
        let mut document = label();
        document.add(rect(1.0, 1.0, 30.0, 8.0), Content::Table(table));

        let json = document.to_json().expect("serializable");

        assert_eq!(Document::from_json(&json).expect("readable"), document);
    }

    #[test]
    fn a_label_is_read_back_as_it_was_written() {
        let json = label().to_json().expect("serializable");

        assert_eq!(Document::from_json(&json).expect("readable"), label());
    }

    #[test]
    fn lengths_are_written_as_micrometres_and_images_as_base64() {
        let json = label().to_json().expect("serializable");
        let value: serde_json::Value = serde_json::from_str(&json).expect("JSON");

        assert_eq!(value["format_version"], 1);
        assert_eq!(value["length"], Length::from_mm(50.0).um());
        assert_eq!(value["objects"][1]["content"]["type"], "image");
        assert_eq!(value["objects"][1]["content"]["data"], "AAH+/w==");
    }

    #[test]
    fn a_label_from_a_newer_application_is_refused() {
        let json = r#"{"format_version": 2, "something": "new"}"#;

        assert!(matches!(
            Document::from_json(json),
            Err(FormatError::Newer { found: 2 })
        ));
    }

    #[test]
    fn a_truncated_file_is_refused() {
        assert!(matches!(
            Document::from_json(r#"{"format_version": 1, "width": "#),
            Err(FormatError::Malformed(_))
        ));
    }

    #[test]
    fn a_file_with_a_repeated_id_is_refused() {
        let json = label()
            .to_json()
            .expect("serializable")
            .replace("\"id\": 2", "\"id\": 1");

        assert!(matches!(
            Document::from_json(&json),
            Err(FormatError::DuplicateId(1))
        ));
    }
}
