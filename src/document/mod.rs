//! The label being edited and printed, without any GTK.
//!
//! Coordinates are physical and start at the top left of the label **as it is
//! read**. How that reading frame lies on the tape is the [`Orientation`].

// The canvas (#6), the editing tools (#7) and printing (#8) are the callers of
// most of this model, and do not exist yet.
#![allow(dead_code, unused_imports)]

mod code;
mod file;
mod format;
mod load;
mod media;
mod object;
mod render;
mod table;
mod units;
mod validate;

pub(crate) use file::{EXTENSION, FileError, file_name, load as load_label, save as save_label};
pub(crate) use format::FormatError;
pub(crate) use load::{LoadError, Loaded, load as load_image};
pub(crate) use media::Media;
pub(crate) use object::{
    Align, Code, Content, Correction, Fill, Frame, FrameKind, Image, Line, Object, ObjectId,
    Pattern, Rect, Shape, ShapeKind, Symbology, Text,
};
pub(crate) use render::RenderError;
pub(crate) use table::{Axis, Cell, MAX_TRACKS, Position, Table};
pub(crate) use units::{FontSize, Length, Rotation};
pub(crate) use validate::Issue;

use serde::{Deserialize, Serialize};

/// The longest label and farthest position accepted: far beyond any real label,
/// and small enough to render.
pub(crate) const MAX_LENGTH: Length = Length::from_um(1_000_000);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Orientation {
    /// Lines of text run along the tape.
    #[default]
    Horizontal,
    /// Lines of text run across the tape: the label is turned a quarter turn
    /// clockwise, its top toward the end of the tape that comes out last.
    Vertical,
}

/// The empty bands kept around the content, in the reading frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Margins {
    pub(crate) top: Length,
    pub(crate) right: Length,
    pub(crate) bottom: Length,
    pub(crate) left: Length,
}

/// The colour of the tape, shown on screen and never printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Color {
    pub(crate) red: u8,
    pub(crate) green: u8,
    pub(crate) blue: u8,
}

impl Color {
    pub(crate) const WHITE: Self = Self {
        red: 255,
        green: 255,
        blue: 255,
    };
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Document {
    /// The tape width the label is designed for.
    pub(crate) width: Length,
    /// The size along the tape.
    pub(crate) length: Length,
    #[serde(default)]
    pub(crate) orientation: Orientation,
    #[serde(default)]
    pub(crate) margins: Margins,
    pub(crate) background: Color,
    /// Back to front.
    objects: Vec<Object>,
}

impl Document {
    pub(crate) fn new(width: Length, length: Length) -> Self {
        Self {
            width,
            length,
            orientation: Orientation::default(),
            margins: Margins::default(),
            background: Color::WHITE,
            objects: Vec::new(),
        }
    }

    /// A label for a tape, with margins that keep the content printable.
    pub(crate) fn for_media(media: &Media, length: Length) -> Self {
        let along = Length::from_um(2_000);
        Self {
            margins: Margins {
                top: media.edge(),
                right: along,
                bottom: media.edge(),
                left: along,
            },
            ..Self::new(media.width, length)
        }
    }

    /// The width and height of the label as it is read.
    pub(crate) fn size(&self) -> (Length, Length) {
        match self.orientation {
            Orientation::Horizontal => (self.length, self.width),
            Orientation::Vertical => (self.width, self.length),
        }
    }

    pub(crate) fn objects(&self) -> &[Object] {
        &self.objects
    }

    pub(crate) fn object(&self, id: ObjectId) -> Option<&Object> {
        self.objects.iter().find(|object| object.id == id)
    }

    /// Move, resize, rotate or restyle an object.
    pub(crate) fn object_mut(&mut self, id: ObjectId) -> Option<&mut Object> {
        self.objects.iter_mut().find(|object| object.id == id)
    }

    /// Add an object in front of the others.
    pub(crate) fn add(&mut self, frame: Rect, content: Content) -> ObjectId {
        // Above the highest one in use, so that two objects never share an id.
        let id = ObjectId(
            self.objects
                .iter()
                .map(|object| object.id.0)
                .max()
                .map_or(1, |highest| highest.saturating_add(1)),
        );
        self.objects.push(Object {
            id,
            frame,
            rotation: Rotation::default(),
            content,
        });
        id
    }

    pub(crate) fn remove(&mut self, id: ObjectId) -> Option<Object> {
        let index = self.index(id)?;
        Some(self.objects.remove(index))
    }

    /// One step toward the front.
    pub(crate) fn raise(&mut self, id: ObjectId) {
        if let Some(index) = self.index(id)
            && index + 1 < self.objects.len()
        {
            self.objects.swap(index, index + 1);
        }
    }

    /// One step toward the back.
    pub(crate) fn lower(&mut self, id: ObjectId) {
        if let Some(index) = self.index(id)
            && index > 0
        {
            self.objects.swap(index, index - 1);
        }
    }

    pub(crate) fn bring_to_front(&mut self, id: ObjectId) {
        if let Some(object) = self.remove(id) {
            self.objects.push(object);
        }
    }

    pub(crate) fn send_to_back(&mut self, id: ObjectId) {
        if let Some(object) = self.remove(id) {
            self.objects.insert(0, object);
        }
    }

    /// The area inside the margins.
    pub(crate) fn content_area(&self) -> Rect {
        let (width, height) = self.size();
        let margins = self.margins;
        Rect::new(
            margins.left,
            margins.top,
            width - margins.left - margins.right,
            height - margins.top - margins.bottom,
        )
    }

    /// Put the frames that follow the label back around it.
    pub(crate) fn fit_frames(&mut self) {
        let area = self.content_area();
        // Margins that leave no room are a problem of their own.
        if area.width <= Length::ZERO || area.height <= Length::ZERO {
            return;
        }
        for object in &mut self.objects {
            if matches!(object.content, Content::Frame(Frame { follow: true, .. })) {
                object.frame = area;
                object.rotation = Rotation::default();
            }
        }
    }

    fn index(&self, id: ObjectId) -> Option<usize> {
        self.objects.iter().position(|object| object.id == id)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(crate) fn mm(value: f64) -> Length {
        Length::from_mm(value)
    }

    pub(crate) fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect::new(mm(x), mm(y), mm(width), mm(height))
    }

    pub(crate) fn text(content: &str) -> Content {
        Content::Text(Text {
            content: content.into(),
            ..Text::default()
        })
    }

    fn contents(document: &Document) -> Vec<u64> {
        document.objects().iter().map(|o| o.id().0).collect()
    }

    fn three_objects() -> (Document, [ObjectId; 3]) {
        let mut document = Document::new(mm(12.0), mm(50.0));
        let ids = ["a", "b", "c"].map(|name| document.add(rect(0.0, 0.0, 5.0, 5.0), text(name)));
        (document, ids)
    }

    #[test]
    fn a_label_is_created_with_physical_dimensions() {
        let document = Document::new(mm(12.0), mm(50.0));

        assert_eq!(document.width.um(), 12_000);
        assert_eq!(document.length.um(), 50_000);
        assert!(document.objects().is_empty());
    }

    #[test]
    fn a_label_for_a_tape_keeps_its_margins_in_the_print_area() {
        let media = Media::tze(12).expect("a known tape");

        let document = Document::for_media(&media, mm(50.0));

        assert_eq!(document.width, media.width);
        assert_eq!(document.margins.top, media.edge());
        assert_eq!(document.margins.left, mm(2.0));
    }

    #[test]
    fn a_vertical_label_is_read_across_the_tape() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        assert_eq!(document.size(), (mm(50.0), mm(12.0)));

        document.orientation = Orientation::Vertical;

        assert_eq!(document.size(), (mm(12.0), mm(50.0)));
    }

    #[test]
    fn an_object_is_moved_and_resized_in_place() {
        let (mut document, [first, ..]) = three_objects();

        document.object_mut(first).expect("it exists").frame = rect(3.0, 2.0, 10.0, 4.0);

        assert_eq!(
            document.object(first).map(|o| o.frame),
            Some(rect(3.0, 2.0, 10.0, 4.0))
        );
    }

    #[test]
    fn objects_are_reordered_without_changing_their_identity() {
        let (mut document, [first, second, third]) = three_objects();

        document.raise(first);
        assert_eq!(contents(&document), [second.0, first.0, third.0]);
        document.lower(third);
        assert_eq!(contents(&document), [second.0, third.0, first.0]);
        document.bring_to_front(second);
        assert_eq!(contents(&document), [third.0, first.0, second.0]);
        document.send_to_back(second);
        assert_eq!(contents(&document), [second.0, third.0, first.0]);
    }

    #[test]
    fn the_ends_of_the_order_are_not_passed() {
        let (mut document, [first, second, third]) = three_objects();

        document.lower(first);
        document.raise(third);

        assert_eq!(contents(&document), [first.0, second.0, third.0]);
    }

    #[test]
    fn a_new_object_never_takes_the_id_of_a_remaining_one() {
        let (mut document, [first, second, third]) = three_objects();
        assert!(document.remove(second).is_some());

        let added = document.add(rect(0.0, 0.0, 1.0, 1.0), text("d"));

        assert!(added != first && added != third);
        assert_eq!(document.remove(second), None);
    }
}
