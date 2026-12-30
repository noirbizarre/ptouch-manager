//! What is wrong with a label and what to do about it. All problems are listed
//! at once, so that fixing one does not reveal the next.

use miette::Diagnostic;
use thiserror::Error;

use super::{
    Code, Content, Document, Fill, Length, MAX_LENGTH, Media, Object, ObjectId, Orientation, Rect,
    Table,
};

/// The smallest room in which a text can still be read.
const CELL_ROOM: Length = Length::from_um(1_000);

fn validate_table(table: &Table, object: &Object, issues: &mut Vec<Issue>) {
    let id = object.id();
    if !table.is_sound() {
        issues.push(Issue::TableGrid { id });
        return;
    }
    // The height of the capitals of a text of a fixed size.
    let capitals = table
        .size
        .map_or(Length::ZERO, |size| Length::from_mm(size.points() * 0.25));
    for cell in table.cells() {
        let (across, down) = table.text_room(cell, object.frame.width, object.frame.height);
        if !cell.text.trim().is_empty() && (across < CELL_ROOM || down < CELL_ROOM.max(capitals)) {
            issues.push(Issue::CellRoom {
                id,
                row: cell.row + 1,
                column: cell.column + 1,
            });
        }
    }
}

/// The resolution of most printers, for a label of an unknown tape.
const PRINT_DPI: u16 = 180;
/// The fewest dots a module needs to be scanned reliably.
const MODULE_DOTS: u32 = 2;

fn validate_code(code: &Code, object: &Object, dpi: u16, issues: &mut Vec<Issue>) {
    let id = object.id();
    if object.rotation.degrees() % 90 != 0 {
        issues.push(Issue::CodeSlanted { id });
    }
    let needed = |scale| {
        let (width, height) = code.box_for(scale)?;
        let length = |dots| Length::from_dots(dots, dpi).rounded_up();
        Some(match height {
            Some(height) => format!("{} by {}", length(width), length(height)),
            None => format!("{} wide", length(width)),
        })
    };
    let dots = |length: Length| length.dots(dpi).clamp(0, i64::from(u32::MAX)) as u32;
    let frame = object.frame;
    match code.module_dots(dots(frame.width), dots(frame.height)) {
        Some(scale) if scale >= MODULE_DOTS => {}
        Some(_) => {
            if let Some(needed) = needed(MODULE_DOTS) {
                issues.push(Issue::CodeSmall { id, needed });
            }
        }
        None => match code.modules() {
            Some((across, down)) => {
                let length = |dots| Length::from_dots(dots, dpi).rounded_up();
                let needed = match down {
                    Some(down) => format!("{} by {}", length(across), length(down)),
                    None => format!("{} wide", length(across)),
                };
                issues.push(Issue::CodeFit { id, needed });
            }
            None => issues.push(Issue::CodeContent {
                id,
                help: code.symbology.accepted(),
            }),
        },
    }
}

/// The sizes `ptouch-render` accepts for a frame, in micrometres.
const FRAME_THICKNESS: std::ops::RangeInclusive<i64> = 50..=20_000;
const FRAME_CORNERS: std::ops::RangeInclusive<i64> = 500..=50_000;

/// The font sizes `ptouch-render` accepts, in points.
const FONT_SIZES: std::ops::RangeInclusive<f64> = 0.1..=512.0;

#[derive(Debug, Clone, PartialEq, Eq, Error, Diagnostic)]
pub(crate) enum Issue {
    #[error("the label {side} is {value}")]
    #[diagnostic(
        code(ptouch_manager::document::label_size),
        help("Use a value above 0 mm and at most 1000 mm.")
    )]
    LabelSize { side: &'static str, value: Length },

    #[error("the margins leave no room on the label")]
    #[diagnostic(
        code(ptouch_manager::document::margins),
        help("Reduce the margins, or make the label larger. A margin cannot be negative.")
    )]
    Margins,

    #[error("the label is designed for {label} tape, and the tape is {tape}")]
    #[diagnostic(
        code(ptouch_manager::document::tape_width),
        help("Install a {label} tape, or change the label width to {tape}.")
    )]
    TapeWidth { label: Length, tape: Length },

    #[error("object {} has no usable size or position", id.0)]
    #[diagnostic(
        code(ptouch_manager::document::object_geometry),
        help("Give it a width and a height above 0 mm, within 1000 mm of the label.")
    )]
    ObjectGeometry { id: ObjectId },

    #[error("object {} extends outside the label", id.0)]
    #[diagnostic(
        code(ptouch_manager::document::outside_label),
        help("Move it or make it smaller, or make the label longer.")
    )]
    OutsideLabel { id: ObjectId },

    #[error("object {} extends into the margins", id.0)]
    #[diagnostic(
        code(ptouch_manager::document::in_margins),
        help("Move it or make it smaller, or reduce the margins.")
    )]
    InMargins { id: ObjectId },

    #[error("object {} extends beyond what the printer can print on this tape", id.0)]
    #[diagnostic(
        code(ptouch_manager::document::unprintable),
        help("Keep it within the middle {printable} of the tape, or use a wider tape.")
    )]
    Unprintable { id: ObjectId, printable: Length },

    #[error("the font size of object {} is out of range", id.0)]
    #[diagnostic(
        code(ptouch_manager::document::font_size),
        help("Use a size from 0.1 to 512 points, or let the text fit its box.")
    )]
    FontSize { id: ObjectId },

    #[error("object {} has neither a usable outline nor a fill", id.0)]
    #[diagnostic(
        code(ptouch_manager::document::invisible_shape),
        help("Give it an outline from 0 to 1000 mm thick, or a fill.")
    )]
    InvisibleShape { id: ObjectId },

    #[error("the thickness or the corners of object {} are out of range", id.0)]
    #[diagnostic(
        code(ptouch_manager::document::frame_size),
        help("Use a thickness from 0.05 to 20 mm and corners from 0.5 to 50 mm.")
    )]
    FrameSize { id: ObjectId },

    #[error("the content of object {} does not suit its type of code", id.0)]
    #[diagnostic(code(ptouch_manager::document::code_content), help("{help}"))]
    CodeContent { id: ObjectId, help: &'static str },

    #[error("the code of object {} does not fit in its box", id.0)]
    #[diagnostic(
        code(ptouch_manager::document::code_fit),
        help("Make it at least {needed}, or shorten its content.")
    )]
    CodeFit { id: ObjectId, needed: String },

    #[error("the code of object {} may be too small to be scanned", id.0)]
    #[diagnostic(
        code(ptouch_manager::document::code_small),
        help("Make it at least {needed}, or shorten its content.")
    )]
    CodeSmall { id: ObjectId, needed: String },

    #[error("the code of object {} is slanted and may not be scanned", id.0)]
    #[diagnostic(
        code(ptouch_manager::document::code_slanted),
        help("Turn it by a quarter turn: 0, 90, 180 or 270°.")
    )]
    CodeSlanted { id: ObjectId },

    #[error("the cells of table {} do not make a grid", id.0)]
    #[diagnostic(
        code(ptouch_manager::document::table_grid),
        help("Delete the table and add it again.")
    )]
    TableGrid { id: ObjectId },

    #[error("the text of row {row}, column {column} of table {} has no room", id.0)]
    #[diagnostic(
        code(ptouch_manager::document::cell_room),
        help("Enlarge the row or the column, or reduce the size of the text.")
    )]
    CellRoom {
        id: ObjectId,
        row: usize,
        column: usize,
    },

    #[error("object {} has no image", id.0)]
    #[diagnostic(
        code(ptouch_manager::document::empty_image),
        help("Choose an image file again, or delete the object.")
    )]
    EmptyImage { id: ObjectId },
}

impl Issue {
    /// The object the problem is about, if it is about one.
    pub(crate) fn object(&self) -> Option<ObjectId> {
        match self {
            Self::ObjectGeometry { id }
            | Self::OutsideLabel { id }
            | Self::InMargins { id }
            | Self::Unprintable { id, .. }
            | Self::FontSize { id }
            | Self::InvisibleShape { id }
            | Self::FrameSize { id }
            | Self::CodeContent { id, .. }
            | Self::CodeFit { id, .. }
            | Self::CodeSmall { id, .. }
            | Self::CodeSlanted { id }
            | Self::TableGrid { id }
            | Self::CellRoom { id, .. }
            | Self::EmptyImage { id } => Some(*id),
            Self::LabelSize { .. } | Self::Margins | Self::TapeWidth { .. } => None,
        }
    }

    /// Whether the label cannot be rendered at all, as opposed to rendering with
    /// something cut off or misplaced.
    pub(super) fn prevents_rendering(&self) -> bool {
        matches!(
            self,
            Self::LabelSize { .. }
                | Self::ObjectGeometry { .. }
                | Self::FontSize { .. }
                | Self::InvisibleShape { .. }
                | Self::FrameSize { .. }
                | Self::CodeContent { .. }
                | Self::CodeFit { .. }
                | Self::TableGrid { .. }
                | Self::EmptyImage { .. }
        )
    }
}

impl Document {
    /// Check the label, and against a tape when one is given.
    pub(crate) fn validate(&self, media: Option<&Media>) -> Vec<Issue> {
        let mut issues = Vec::new();
        for (side, value) in [("width", self.width), ("length", self.length)] {
            if value <= Length::ZERO || value > MAX_LENGTH {
                issues.push(Issue::LabelSize { side, value });
            }
        }
        if let Some(media) = media
            && media.width != self.width
        {
            issues.push(Issue::TapeWidth {
                label: self.width,
                tape: media.width,
            });
        }

        let (width, height) = self.size();
        let label = Rect::new(Length::ZERO, Length::ZERO, width, height);
        let margins = &self.margins;
        let content = self.content_area();
        let negative = [margins.top, margins.right, margins.bottom, margins.left]
            .iter()
            .any(|margin| *margin < Length::ZERO);
        if negative || content.width <= Length::ZERO || content.height <= Length::ZERO {
            issues.push(Issue::Margins);
        }

        for object in self.objects() {
            self.validate_object(object, &label, &content, media, &mut issues);
        }
        issues
    }

    fn validate_object(
        &self,
        object: &Object,
        label: &Rect,
        content: &Rect,
        media: Option<&Media>,
        issues: &mut Vec<Issue>,
    ) {
        let id = object.id();
        match &object.content {
            Content::Text(text) => {
                if text
                    .size
                    .is_some_and(|size| !FONT_SIZES.contains(&size.points()))
                {
                    issues.push(Issue::FontSize { id });
                }
            }
            Content::Image(image) => {
                if image.data.is_empty() {
                    issues.push(Issue::EmptyImage { id });
                }
            }
            // A line is all frame, which is checked below.
            Content::Line(_) | Content::Shape(_) | Content::Frame(_) => {}
            Content::Table(table) => validate_table(table, object, issues),
            Content::Code(code) => {
                let dpi = media
                    .copied()
                    .or_else(|| Media::for_width(self.width))
                    .map_or(PRINT_DPI, |media| media.dpi);
                validate_code(code, object, dpi, issues);
            }
        }

        if let Content::Shape(shape) = &object.content
            && (shape.outline < Length::ZERO
                || shape.outline > MAX_LENGTH
                || (shape.outline == Length::ZERO && shape.fill == Fill::None))
        {
            issues.push(Issue::InvisibleShape { id });
        }

        if let Content::Frame(style) = &object.content
            && !(FRAME_THICKNESS.contains(&style.thickness.um())
                && FRAME_CORNERS.contains(&style.corner.um()))
        {
            issues.push(Issue::FrameSize { id });
        }

        let frame = object.frame;
        let in_range = |value: Length| value >= Length::ZERO - MAX_LENGTH && value <= MAX_LENGTH;
        if frame.width <= Length::ZERO
            || frame.height <= Length::ZERO
            || ![frame.x, frame.y, frame.width, frame.height]
                .into_iter()
                .all(in_range)
        {
            issues.push(Issue::ObjectGeometry { id });
            // Its position means nothing, so it is not checked further.
            return;
        }

        let bounds = object.bounds();
        if !label.contains(&bounds) {
            issues.push(Issue::OutsideLabel { id });
        } else if !content.contains(&bounds) {
            issues.push(Issue::InMargins { id });
        }

        if let Some(media) = media {
            // Across the tape, centred on it like the print area.
            let (start, end) = match self.orientation {
                Orientation::Horizontal => (bounds.y, bounds.bottom()),
                Orientation::Vertical => (bounds.x, bounds.right()),
            };
            let edge = (self.width - media.printable()).half();
            if start < edge || end > self.width - edge {
                issues.push(Issue::Unprintable {
                    id,
                    printable: media.printable(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use miette::Diagnostic;
    use rstest::rstest;

    use super::*;
    use crate::document::tests::{mm, rect, text};
    use crate::document::{FontSize, Image, Rotation, Text};

    fn media() -> Media {
        Media::tze(12).expect("a known tape")
    }

    fn label() -> Document {
        Document::for_media(&media(), mm(50.0))
    }

    #[test]
    fn a_fitting_label_has_no_issue() {
        let mut document = label();
        // Exactly the area inside the margins.
        let (top, height) = (media().edge(), media().printable());
        document.add(Rect::new(mm(2.0), top, mm(46.0), height), text("a"));

        assert_eq!(document.validate(Some(&media())), []);
    }

    #[rstest]
    #[case::zero(0.0)]
    #[case::negative(-1.0)]
    #[case::endless(1000.001)]
    #[case::not_a_number(f64::NAN)]
    fn an_impossible_length_is_reported(#[case] length: f64) {
        let mut document = Document::new(mm(12.0), mm(length));
        document.margins = Default::default();

        let issues = document.validate(None);

        assert!(
            issues
                .iter()
                .any(|issue| matches!(issue, Issue::LabelSize { side: "length", .. })),
            "{issues:?}"
        );
    }

    #[test]
    fn margins_wider_than_the_label_are_reported() {
        let mut document = label();
        document.margins.left = mm(48.0);

        assert_eq!(document.validate(None), [Issue::Margins]);
    }

    #[test]
    fn another_tape_than_the_designed_one_is_reported() {
        let other = Media::tze(24).expect("a known tape");

        assert_eq!(
            label().validate(Some(&other)),
            [Issue::TapeWidth {
                label: mm(12.0),
                tape: mm(24.0),
            }]
        );
    }

    #[rstest]
    #[case::past_the_end(rect(45.0, 2.0, 10.0, 4.0), Issue::OutsideLabel { id: ObjectId(1) })]
    #[case::in_the_left_margin(rect(1.0, 2.0, 10.0, 4.0), Issue::InMargins { id: ObjectId(1) })]
    #[case::without_a_width(rect(5.0, 2.0, 0.0, 4.0), Issue::ObjectGeometry { id: ObjectId(1) })]
    fn a_misplaced_object_is_reported(#[case] frame: Rect, #[case] expected: Issue) {
        let mut document = label();
        document.add(frame, text("a"));

        assert_eq!(document.validate(None), [expected]);
    }

    #[test]
    fn rotation_counts_when_checking_the_position() {
        let mut document = label();
        let id = document.add(rect(10.0, 4.0, 20.0, 4.0), text("a"));
        document.object_mut(id).expect("it exists").rotation = Rotation::from(90);

        assert_eq!(document.validate(None), [Issue::OutsideLabel { id }]);
    }

    #[rstest]
    #[case::horizontal(Orientation::Horizontal, rect(5.0, 0.0, 10.0, 4.0))]
    #[case::vertical(Orientation::Vertical, rect(0.0, 5.0, 4.0, 10.0))]
    fn an_object_at_the_edge_of_the_tape_cannot_be_printed(
        #[case] orientation: Orientation,
        #[case] frame: Rect,
    ) {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.orientation = orientation;
        let id = document.add(frame, text("a"));

        assert_eq!(
            document.validate(Some(&media())),
            [Issue::Unprintable {
                id,
                printable: media().printable(),
            }]
        );
    }

    #[test]
    fn unusable_content_is_reported() {
        let mut document = label();
        let oversized = document.add(
            rect(5.0, 2.0, 10.0, 4.0),
            Content::Text(Text {
                size: Some(FontSize::from_points(600.0)),
                ..Text::default()
            }),
        );
        let empty = document.add(
            rect(5.0, 2.0, 10.0, 4.0),
            Content::Image(Image {
                name: String::new(),
                data: Default::default(),
            }),
        );

        assert_eq!(
            document.validate(None),
            [
                Issue::FontSize { id: oversized },
                Issue::EmptyImage { id: empty }
            ]
        );
    }

    #[test]
    fn an_issue_says_what_to_do_about_it() {
        let issue = Issue::TapeWidth {
            label: mm(12.0),
            tape: mm(24.0),
        };

        assert_eq!(
            issue.to_string(),
            "the label is designed for 12 mm tape, and the tape is 24 mm"
        );
        assert!(
            issue
                .help()
                .is_some_and(|help| help.to_string().contains("24 mm"))
        );
    }

    #[rstest::rstest]
    #[case::nothing_to_see(0.0, Fill::None, true)]
    #[case::negative(-1.0, Fill::Black, true)]
    #[case::a_fill_alone(0.0, Fill::White, false)]
    #[case::an_outline_alone(0.5, Fill::None, false)]
    fn a_shape_needs_something_to_show(
        #[case] outline: f64,
        #[case] fill: Fill,
        #[case] refused: bool,
    ) {
        let mut document = Document::new(Length::from_mm(12.0), Length::from_mm(50.0));
        let mm = Length::from_mm;
        let id = document.add(
            Rect::new(mm(5.0), mm(2.0), mm(8.0), mm(8.0)),
            Content::Shape(crate::document::Shape {
                kind: crate::document::ShapeKind::Ellipse,
                outline: mm(outline),
                pattern: crate::document::Pattern::Solid,
                fill,
            }),
        );

        let issues = document.validate(None);

        assert_eq!(issues.contains(&Issue::InvisibleShape { id }), refused);
    }

    #[rstest::rstest]
    #[case::usual(0.5, 2.0, false)]
    #[case::too_thin(0.01, 2.0, true)]
    #[case::too_thick(21.0, 2.0, true)]
    #[case::corners_too_small(0.5, 0.1, true)]
    fn a_frame_keeps_to_what_can_be_drawn(
        #[case] thickness: f64,
        #[case] corner: f64,
        #[case] refused: bool,
    ) {
        let mm = Length::from_mm;
        let mut document = Document::new(mm(12.0), mm(50.0));
        let id = document.add(
            Rect::new(mm(5.0), mm(2.0), mm(20.0), mm(8.0)),
            Content::Frame(crate::document::Frame {
                style: crate::document::FrameKind::Simple,
                thickness: mm(thickness),
                corner: mm(corner),
                white: false,
                follow: false,
            }),
        );

        let issues = document.validate(None);

        assert_eq!(issues.contains(&Issue::FrameSize { id }), refused);
    }

    #[rstest::rstest]
    #[case::readable("P-Touch", 9.0, 0, None)]
    #[case::small("P-Touch", 5.0, 0, Some("may be too small"))]
    #[case::too_small("P-Touch", 2.0, 0, Some("does not fit"))]
    #[case::wrong_content("", 9.0, 0, Some("does not suit"))]
    #[case::slanted("P-Touch", 9.0, 45, Some("slanted"))]
    fn a_code_that_cannot_be_scanned_is_reported(
        #[case] data: &str,
        #[case] side: f64,
        #[case] degrees: i32,
        #[case] expected: Option<&str>,
    ) {
        let mm = Length::from_mm;
        let mut document = Document::new(mm(12.0), mm(50.0));
        let id = document.add(
            Rect::new(mm(10.0), mm(1.0), mm(side), mm(side)),
            Content::Code(Code {
                data: data.into(),
                ..Code::new(crate::document::Symbology::QrCode)
            }),
        );
        document.object_mut(id).expect("added").rotation = degrees.into();

        let issues: Vec<_> = document
            .validate(None)
            .into_iter()
            .filter(|issue| issue.to_string().contains("code"))
            .collect();

        match expected {
            Some(text) => assert!(issues[0].to_string().contains(text), "{issues:?}"),
            None => assert_eq!(issues, []),
        }
    }

    #[rstest::rstest]
    #[case::room(40.0, 9.0, 0)]
    #[case::too_narrow(4.0, 9.0, 2)]
    #[case::too_low(40.0, 1.0, 2)]
    fn a_cell_without_room_is_reported(
        #[case] width: f64,
        #[case] height: f64,
        #[case] expected: usize,
    ) {
        let mm = Length::from_mm;
        let mut table = Table::new(1, 2);
        table.set_cell_text((0, 0), "A".into());
        table.set_cell_text((0, 1), "B".into());
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(
            Rect::new(Length::ZERO, Length::ZERO, mm(width), mm(height)),
            Content::Table(table),
        );

        let issues = document.validate(None);
        let cells = issues
            .iter()
            .filter(|issue| matches!(issue, Issue::CellRoom { .. }))
            .count();

        assert_eq!(cells, expected);
    }
}
