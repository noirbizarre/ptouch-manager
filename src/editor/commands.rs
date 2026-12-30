//! The commands on objects. Each can be undone.

use super::{Editor, drag, follow, kept_on};
use crate::document::{
    Align, Axis, Code, Content, Correction, Document, Fill, FontSize, Frame, FrameKind, Image,
    Length, Line, Loaded, MAX_TRACKS, Object, ObjectId, Pattern, Rect, Rotation, Shape, ShapeKind,
    Symbology, Table, Text,
};
use crate::i18n::fl;

/// The box of a new text, when the label has the room.
const NEW_TEXT_WIDTH: Length = Length::from_um(20_000);
/// How far a new object is put from one already in its place.
const CASCADE: Length = Length::from_um(1_000);

/// A setting of a text, with its new value.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TextField {
    Content(String),
    Font(String),
    /// `None` fits the text to its box.
    Size(Option<crate::document::FontSize>),
    Bold(bool),
    Italic(bool),
    Underline(bool),
    Align(crate::document::Align),
}

impl TextField {
    fn apply(self, text: &mut Text) {
        match self {
            Self::Content(value) => text.content = value,
            Self::Font(value) => text.font = value,
            Self::Size(value) => text.size = value,
            Self::Bold(value) => text.bold = value,
            Self::Italic(value) => text.italic = value,
            Self::Underline(value) => text.underline = value,
            Self::Align(value) => text.align = value,
        }
    }

    /// Only what is typed or stepped is grouped: each switch is its own step.
    fn group(&self) -> Option<&'static str> {
        match self {
            Self::Content(_) => Some("content"),
            Self::Size(Some(_)) => Some("font size"),
            _ => None,
        }
    }
}

/// The length of a new line and the side of a new shape, when there is room.
const NEW_LINE_LENGTH: Length = Length::from_um(20_000);
const NEW_SHAPE_SIDE: Length = Length::from_um(8_000);
/// The size of a new code, when there is room: enough for two dots a module of
/// its sample.
const NEW_CODE_HEIGHT: Length = Length::from_um(10_000);
const NEW_BARCODE_WIDTH: Length = Length::from_um(30_000);
const NEW_TABLE_WIDTH: Length = Length::from_um(45_000);
const NEW_TABLE_HEIGHT: Length = Length::from_um(10_000);
/// The corners of a new frame.
const NEW_CORNER: Length = Length::from_um(2_000);
/// Thick enough to print as more than a row or two of dots at 180 dpi.
const NEW_STROKE: Length = Length::from_um(500);
/// The thinnest line: below, it would round to nothing.
const MIN_STROKE: Length = Length::from_um(100);

/// A setting of a line or a shape, with its new value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StrokeField {
    /// The thickness of a line, or of the outline of a shape.
    Thickness(Length),
    Pattern(Pattern),
    Fill(Fill),
}

impl StrokeField {
    fn apply(self, object: &mut Object) {
        match (&mut object.content, self) {
            (Content::Line(_), Self::Thickness(value)) => {
                let value = value.max(MIN_STROKE);
                // Around the same axis.
                object.frame.y = object.frame.y + (object.frame.height - value).half();
                object.frame.height = value;
            }
            (Content::Line(line), Self::Pattern(value)) => line.pattern = value,
            (Content::Shape(shape), Self::Thickness(value)) => {
                // Without outline nor fill there would be nothing to see.
                if value > Length::ZERO || shape.fill != Fill::None {
                    shape.outline = value.max(Length::ZERO);
                }
            }
            (Content::Shape(shape), Self::Pattern(value)) => shape.pattern = value,
            (Content::Shape(shape), Self::Fill(value)) => {
                shape.fill = value;
                if value == Fill::None && shape.outline == Length::ZERO {
                    shape.outline = NEW_STROKE;
                }
            }
            _ => {}
        }
    }
}

/// A setting of a whole table, with its new value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TableField {
    Font(String),
    /// `None` fits the texts to their cells.
    Size(Option<FontSize>),
    Bold(bool),
    Italic(bool),
    Underline(bool),
    Align(Align),
    Outer(Length),
    Inner(Length),
}

impl TableField {
    fn apply(self, table: &mut Table) {
        match self {
            Self::Font(value) => table.font = value,
            Self::Size(value) => table.size = value,
            Self::Bold(value) => table.bold = value,
            Self::Italic(value) => table.italic = value,
            Self::Underline(value) => table.underline = value,
            Self::Align(value) => table.align = value,
            Self::Outer(value) => table.outer = value.max(Length::ZERO),
            Self::Inner(value) => table.inner = value.max(Length::ZERO),
        }
    }

    fn group(&self) -> Option<&'static str> {
        match self {
            Self::Size(Some(_)) => Some("table font size"),
            Self::Outer(_) => Some("border"),
            Self::Inner(_) => Some("inner lines"),
            _ => None,
        }
    }
}

/// A change of the rows, columns and cells, around the chosen cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableCommand {
    InsertRowAbove,
    InsertRowBelow,
    RemoveRow,
    InsertColumnLeft,
    InsertColumnRight,
    RemoveColumn,
    MergeRight,
    MergeDown,
    Split,
    EqualizeRows,
    EqualizeColumns,
}

/// A setting of a code, with its new value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CodeField {
    Symbology(Symbology),
    Data(String),
    QuietZone(bool),
    Caption(bool),
    CheckDigit(bool),
    BearerBars(bool),
    Correction(Correction),
}

impl CodeField {
    fn apply(self, object: &mut Object) {
        let Content::Code(code) = &mut object.content else {
            return;
        };
        match self {
            Self::Symbology(value) => {
                let was = code.symbology.two_dimensional();
                code.symbology = value;
                if was != value.two_dimensional() {
                    object.frame = reshaped(object.frame, value);
                }
            }
            Self::Data(value) => code.data = value,
            Self::QuietZone(value) => code.quiet_zone = value,
            Self::Caption(value) => code.caption = value,
            Self::CheckDigit(value) => code.check_digit = value,
            Self::BearerBars(value) => code.bearer_bars = value,
            Self::Correction(value) => code.correction = value,
        }
    }
}

/// The box of a code that changed between squares and bars: a square, or wide
/// enough for bars, around the same centre and as high as before.
fn reshaped(frame: Rect, symbology: Symbology) -> Rect {
    let width = if symbology.two_dimensional() {
        frame.height
    } else {
        NEW_BARCODE_WIDTH
    };
    Rect {
        x: frame.x + (frame.width - width).half(),
        width,
        ..frame
    }
}

/// A setting of a frame, with its new value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameField {
    Style(FrameKind),
    Thickness(Length),
    Corner(Length),
    White(bool),
    Follow(bool),
}

impl FrameField {
    fn apply(self, frame: &mut Frame) {
        match self {
            Self::Style(value) => frame.style = value,
            Self::Thickness(value) => frame.thickness = value,
            Self::Corner(value) => frame.corner = value,
            Self::White(value) => frame.white = value,
            Self::Follow(value) => frame.follow = value,
        }
    }
}

/// A box of `width` by `height` in the middle of `room`.
fn centred(room: Rect, width: Length, height: Length) -> Rect {
    Rect::new(
        room.x + (room.width - width).half(),
        room.y + (room.height - height).half(),
        width,
        height,
    )
}

/// The largest box of these proportions, no larger than `width` by `height`.
pub(super) fn fitted(proportions: f64, width: Length, height: Length) -> (Length, Length) {
    let (width, height) = (width.max(CASCADE), height.max(CASCADE));
    let wide = height.um() as f64 * proportions;
    if wide <= width.um() as f64 {
        (Length::from_um(wide.round() as i64), height)
    } else {
        let tall = width.um() as f64 / proportions;
        (width, Length::from_um(tall.round() as i64))
    }
}

/// Put an object in front and return its id, moved aside if it would hide one.
/// It moves down only while that keeps it inside the margins.
fn place(document: &mut Document, frame: Rect, content: Content) -> ObjectId {
    let mut frame = document.fit_new(frame, &content);
    let bottom = document.room().bottom();
    while document
        .objects()
        .iter()
        .any(|object| object.frame == frame)
    {
        frame.x = frame.x + CASCADE;
        if frame.bottom() + CASCADE <= bottom {
            frame.y = frame.y + CASCADE;
        }
    }
    document.add(frame, content)
}

impl Editor {
    /// Add a text box in the middle of the label and select it.
    pub(crate) fn add_text(&mut self) {
        let mut added = None;
        self.change(None, |document| {
            let room = document.room();
            let width = NEW_TEXT_WIDTH.min(room.width).max(CASCADE);
            // On a vertical label the room is tall: a line of text is not.
            let height = room.height.min(width).max(CASCADE);
            let text = Content::Text(Text {
                content: fl!("text"),
                ..Text::default()
            });
            added = Some(place(document, centred(room, width, height), text));
        });
        self.select(added.or(self.selected));
    }

    /// Add a line in the middle of the label and select it.
    pub(crate) fn add_line(&mut self) {
        self.add(Content::Line(Line::default()), |room| {
            (NEW_LINE_LENGTH.min(room.width).max(CASCADE), NEW_STROKE)
        });
    }

    /// Add an outlined shape in the middle of the label and select it.
    pub(crate) fn add_shape(&mut self, kind: ShapeKind) {
        let shape = Shape {
            kind,
            outline: NEW_STROKE,
            pattern: Pattern::Solid,
            fill: Fill::None,
        };
        self.add(Content::Shape(shape), |room| {
            // As wide as high: a square and a circle come first.
            let side = NEW_SHAPE_SIDE.min(room.width).min(room.height).max(CASCADE);
            (side, side)
        });
    }

    /// Add a frame around the label, behind what it holds, and select it.
    pub(crate) fn add_frame(&mut self) {
        let frame = Frame {
            style: FrameKind::Simple,
            thickness: NEW_STROKE,
            corner: NEW_CORNER,
            white: false,
            follow: true,
        };
        let mut added = None;
        self.change(None, |document| {
            let id = document.add(document.content_area(), Content::Frame(frame));
            document.send_to_back(id);
            added = Some(id);
        });
        self.select(added.or(self.selected));
    }

    pub(crate) fn set_frame(&mut self, field: FrameField) {
        let group = match field {
            FrameField::Thickness(_) => Some((self.selected, "frame thickness")),
            FrameField::Corner(_) => Some((self.selected, "corner")),
            FrameField::Style(_) | FrameField::White(_) | FrameField::Follow(_) => None,
        };
        self.change_selected(group, |object| {
            if let Content::Frame(frame) = &mut object.content {
                field.apply(frame);
            }
        });
    }

    /// Add a code in the middle of the label and select it.
    pub(crate) fn add_code(&mut self, symbology: Symbology) {
        self.add(Content::Code(Code::new(symbology)), |room| {
            let height = NEW_CODE_HEIGHT.min(room.height).max(CASCADE);
            if symbology.two_dimensional() {
                let side = height.min(room.width);
                (side, side)
            } else {
                (NEW_BARCODE_WIDTH.min(room.width).max(CASCADE), height)
            }
        });
    }

    pub(crate) fn set_code(&mut self, field: CodeField) {
        let group = match field {
            CodeField::Data(_) => Some((self.selected, "code content")),
            _ => None,
        };
        self.change_selected(group, |object| field.apply(object));
    }

    fn add(&mut self, content: Content, size: impl FnOnce(Rect) -> (Length, Length)) {
        let mut added = None;
        self.change(None, |document| {
            let room = document.room();
            let (width, height) = size(room);
            added = Some(place(document, centred(room, width, height), content));
        });
        self.select(added.or(self.selected));
    }

    pub(crate) fn set_stroke(&mut self, field: StrokeField) {
        let group = match field {
            StrokeField::Thickness(_) => Some((self.selected, "thickness")),
            StrokeField::Pattern(_) | StrokeField::Fill(_) => None,
        };
        self.change_selected(group, |object| field.apply(object));
    }

    /// Add an image as large as the margins allow and select it.
    pub(crate) fn add_image(&mut self, loaded: Loaded) {
        let mut added = None;
        self.change(None, |document| {
            let room = document.room();
            let (width, height) = fitted(loaded.proportions, room.width, room.height);
            let frame = centred(room, width, height);
            added = Some(place(document, frame, Content::Image(loaded.image)));
        });
        self.select(added.or(self.selected));
    }

    /// Give the selected image another file, keeping its place.
    pub(crate) fn replace_image(&mut self, loaded: Loaded) {
        let Some(id) = self.selected_image() else {
            return;
        };
        self.change(None, |document| {
            let room = document.room();
            let Some(object) = document.object_mut(id) else {
                return;
            };
            let old = object.frame;
            // The same height, unless the new proportions then overflow.
            let (width, height) = fitted(loaded.proportions, room.width, old.height);
            object.frame = Rect::new(
                old.x + (old.width - width).half(),
                old.y + (old.height - height).half(),
                width,
                height,
            );
            object.content = Content::Image(loaded.image);
        });
    }

    fn selected_image(&self) -> Option<ObjectId> {
        let object = self.selected()?;
        matches!(object.content, Content::Image(Image { .. })).then(|| object.id())
    }

    pub(crate) fn delete(&mut self) {
        let Some(id) = self.selected else { return };
        self.change(None, |document| {
            document.remove(id);
        });
        self.select(None);
    }

    pub(crate) fn duplicate(&mut self) {
        let Some(original) = self.selected().cloned() else {
            return;
        };
        let mut added = None;
        self.change(None, |document| {
            let id = place(document, original.frame, original.content);
            if let Some(copy) = document.object_mut(id) {
                copy.rotation = original.rotation;
                // Following, it would cover the original.
                follow(copy, false);
            }
            added = Some(id);
        });
        self.select(added.or(self.selected));
    }

    pub(crate) fn bring_to_front(&mut self) {
        let Some(id) = self.selected else { return };
        self.change(None, |document| document.bring_to_front(id));
    }

    pub(crate) fn send_to_back(&mut self) {
        let Some(id) = self.selected else { return };
        self.change(None, |document| document.send_to_back(id));
    }

    pub(crate) fn set_text(&mut self, field: TextField) {
        let group = field.group().map(|name| (self.selected, name));
        self.change_selected(group, |object| {
            if let Content::Text(text) = &mut object.content {
                field.apply(text);
            }
        });
    }

    /// Add a table of two rows and three columns and select it.
    pub(crate) fn add_table(&mut self) {
        self.add(Content::Table(Table::new(2, 3)), |room| {
            (
                NEW_TABLE_WIDTH.min(room.width).max(CASCADE),
                NEW_TABLE_HEIGHT.min(room.height).max(CASCADE),
            )
        });
    }

    pub(crate) fn set_table(&mut self, field: TableField) {
        let group = field.group().map(|name| (self.selected, name));
        self.change_selected(group, |object| {
            if let Content::Table(table) = &mut object.content {
                field.apply(table);
            }
        });
    }

    pub(crate) fn set_cell_text(&mut self, text: String) {
        let Some(cell) = self.cell else { return };
        let group = Some((self.selected, "cell content"));
        self.change_selected(group, |object| {
            if let Content::Table(table) = &mut object.content {
                table.set_cell_text(cell, text);
            }
        });
    }

    /// Set the width of the column, or the height of the row, of the chosen
    /// cell. The table takes the difference.
    pub(crate) fn set_track(&mut self, axis: Axis, size: Length) {
        let Some((row, column)) = self.cell else {
            return;
        };
        let (name, index) = match axis {
            Axis::Row => ("row height", row),
            Axis::Column => ("column width", column),
        };
        self.change_selected(Some((self.selected, name)), |object| {
            let Content::Table(table) = &mut object.content else {
                return;
            };
            match axis {
                Axis::Row => {
                    object.frame.height =
                        table.resize_track(axis, index, size, object.frame.height);
                }
                Axis::Column => {
                    object.frame.width = table.resize_track(axis, index, size, object.frame.width);
                }
            }
        });
    }

    /// Whether `command` would change the selected table.
    pub(crate) fn can_change_table(&self, command: TableCommand) -> bool {
        let Some(Content::Table(table)) = self.selected().map(|object| &object.content) else {
            return false;
        };
        if command == TableCommand::EqualizeRows {
            return table.count(Axis::Row) > 1;
        }
        if command == TableCommand::EqualizeColumns {
            return table.count(Axis::Column) > 1;
        }
        let Some(cell) = self
            .cell
            .and_then(|(row, column)| table.cell_at(row, column))
        else {
            return false;
        };
        match command {
            TableCommand::InsertRowAbove | TableCommand::InsertRowBelow => {
                table.count(Axis::Row) < MAX_TRACKS
            }
            TableCommand::InsertColumnLeft | TableCommand::InsertColumnRight => {
                table.count(Axis::Column) < MAX_TRACKS
            }
            TableCommand::RemoveRow => table.count(Axis::Row) > 1,
            TableCommand::RemoveColumn => table.count(Axis::Column) > 1,
            TableCommand::MergeRight => table.can_merge(cell.position(), Axis::Column),
            TableCommand::MergeDown => table.can_merge(cell.position(), Axis::Row),
            TableCommand::Split => cell.rows > 1 || cell.columns > 1,
            TableCommand::EqualizeRows | TableCommand::EqualizeColumns => true,
        }
    }

    pub(crate) fn change_table(&mut self, command: TableCommand) {
        if !self.can_change_table(command) {
            return;
        }
        let Some(room) = self.document.as_ref().map(Document::room) else {
            return;
        };
        let cell = match (self.selected(), self.cell) {
            (Some(object), Some((row, column))) => match &object.content {
                Content::Table(table) => table.cell_at(row, column).cloned(),
                _ => None,
            },
            _ => None,
        };
        // The chosen cell stays chosen, wherever it moves.
        let mut chosen = self.cell;
        if let Some(cell) = &cell {
            match command {
                TableCommand::InsertRowAbove => chosen = Some((cell.row + 1, cell.column)),
                TableCommand::InsertColumnLeft => chosen = Some((cell.row, cell.column + 1)),
                _ => chosen = Some(cell.position()),
            }
        }
        self.change_selected(None, |object| {
            let frame = object.frame;
            let Content::Table(table) = &mut object.content else {
                return;
            };
            // How far the table may grow without leaving the margins.
            let limit = (room.right() - frame.x, room.bottom() - frame.y);
            let (row, column, rows, columns) = cell.as_ref().map_or((0, 0, 1, 1), |cell| {
                (cell.row, cell.column, cell.rows, cell.columns)
            });
            match command {
                TableCommand::InsertRowAbove => {
                    object.frame.height = table.insert(Axis::Row, row, frame.height, limit.1);
                }
                TableCommand::InsertRowBelow => {
                    object.frame.height =
                        table.insert(Axis::Row, row + rows, frame.height, limit.1);
                }
                TableCommand::RemoveRow => {
                    object.frame.height = table.remove(Axis::Row, row, frame.height);
                }
                TableCommand::InsertColumnLeft => {
                    object.frame.width = table.insert(Axis::Column, column, frame.width, limit.0);
                }
                TableCommand::InsertColumnRight => {
                    object.frame.width =
                        table.insert(Axis::Column, column + columns, frame.width, limit.0);
                }
                TableCommand::RemoveColumn => {
                    object.frame.width = table.remove(Axis::Column, column, frame.width);
                }
                TableCommand::MergeRight => table.merge((row, column), Axis::Column),
                TableCommand::MergeDown => table.merge((row, column), Axis::Row),
                TableCommand::Split => table.split((row, column)),
                TableCommand::EqualizeRows => table.equalize(Axis::Row),
                TableCommand::EqualizeColumns => table.equalize(Axis::Column),
            }
        });
        self.cell = chosen;
        self.keep_cell();
    }

    pub(crate) fn set_rotation(&mut self, degrees: i32) {
        self.change_selected(Some((self.selected, "rotation")), |object| {
            object.rotation = Rotation::from(degrees);
        });
    }

    pub(crate) fn set_x(&mut self, x: Length) {
        self.change_selected(Some((self.selected, "x")), |object| object.frame.x = x);
    }

    pub(crate) fn set_y(&mut self, y: Length) {
        self.change_selected(Some((self.selected, "y")), |object| object.frame.y = y);
    }

    /// An image keeps its proportions: its height follows.
    pub(crate) fn set_width(&mut self, width: Length) {
        self.change_selected(Some((self.selected, "width")), |object| {
            if object.content.proportional() {
                let ratio = width.um() as f64 / object.frame.width.um().max(1) as f64;
                let height = object.frame.height.um() as f64 * ratio;
                object.frame.height = Length::from_um(height.round() as i64);
            }
            object.frame.width = width;
        });
    }

    /// An image keeps its proportions: its width follows.
    pub(crate) fn set_height(&mut self, height: Length) {
        self.change_selected(Some((self.selected, "height")), |object| {
            if object.content.proportional() {
                let ratio = height.um() as f64 / object.frame.height.um().max(1) as f64;
                let width = object.frame.width.um() as f64 * ratio;
                object.frame.width = Length::from_um(width.round() as i64);
            }
            object.frame.height = height;
        });
    }

    /// Move the selected object, from the keyboard.
    pub(crate) fn nudge(&mut self, dx: Length, dy: Length) {
        let Some(size) = self.document.as_ref().map(Document::size) else {
            return;
        };
        self.change_selected(Some((self.selected, "nudge")), |object| {
            let frame = object.frame;
            object.frame = kept_on(
                size,
                Rect {
                    x: frame.x + dx,
                    y: frame.y + dy,
                    ..frame
                },
            );
        });
    }

    /// Resize the selected object from its right and bottom sides.
    pub(crate) fn grow(&mut self, width: Length, height: Length) {
        self.change_selected(Some((self.selected, "grow")), |object| {
            let proportional = object.content.proportional();
            // The height of a line is its thickness, set on its own.
            let height = match object.content {
                Content::Line(_) => Length::ZERO,
                _ => height,
            };
            object.frame = drag::grown(object.frame, object.rotation, width, height, proportional);
        });
    }

    fn change_selected(&mut self, group: Option<super::Group>, change: impl FnOnce(&mut Object)) {
        let Some(id) = self.selected else { return };
        self.change(group, |document| {
            if let Some(object) = document.object_mut(id) {
                let before = (object.frame, object.rotation);
                change(object);
                // Placed by hand, a frame stays where it was put.
                if (object.frame, object.rotation) != before {
                    follow(object, false);
                }
            }
        });
    }
}
