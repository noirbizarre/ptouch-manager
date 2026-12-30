//! What follows from the objects and the margins: the length of a label that
//! follows its content, then the frames that follow the label.

use super::{
    Content, Document, Frame, FrameKind, Length, MAX_LENGTH, Object, Orientation, Rect, Rotation,
};

/// The shortest label the printers accept, as given by the raster command
/// reference of the PT-E550W, P750W and P710BT.
pub(crate) const MIN_LENGTH: Length = Length::from_um(4_400);
/// The room along the tape given to a new object, when the label is shorter.
const ROOM: Length = Length::from_um(50_000);
/// The blank left between a frame and what it surrounds.
const FRAME_GAP: Length = Length::from_um(500);

impl Document {
    /// Bring back what follows: to call after every change.
    pub(crate) fn settle(&mut self) {
        if self.auto_length {
            self.fit_length();
        }
        self.fit_frames();
    }

    /// Make the label as long as its content and the margins at both ends, and
    /// move the content between them. A label without content keeps its length.
    fn fit_length(&mut self) {
        let vertical = self.orientation == Orientation::Vertical;
        let span = |object: &Object| {
            let bounds = object.bounds();
            if vertical {
                (bounds.y, bounds.bottom())
            } else {
                (bounds.x, bounds.right())
            }
        };
        let measured = self.objects.iter().filter(|object| !follows(object));
        let Some((start, end)) = measured
            .map(span)
            .reduce(|(start, end), other| (start.min(other.0), end.max(other.1)))
        else {
            return;
        };
        let gap = self.frame_gap();
        let (before, after) = if vertical {
            (self.margins.top, self.margins.bottom)
        } else {
            (self.margins.left, self.margins.right)
        };
        let needed = end - start + before + after + gap + gap;
        self.length = needed.max(MIN_LENGTH).min(MAX_LENGTH);
        // Centred on a label longer than needed.
        let spare = (self.length - needed).max(Length::ZERO);
        let shift = before + gap + spare.half() - start;
        for object in self.objects.iter_mut().filter(|object| !follows(object)) {
            if vertical {
                object.frame.y = object.frame.y + shift;
            } else {
                object.frame.x = object.frame.x + shift;
            }
        }
    }

    /// The room a following frame takes at each end, so that its lines do not
    /// cross the content.
    fn frame_gap(&self) -> Length {
        self.objects
            .iter()
            .filter_map(|object| match object.content {
                Content::Frame(frame) if frame.follow => Some(inset(frame) + FRAME_GAP),
                _ => None,
            })
            .max()
            .unwrap_or(Length::ZERO)
    }

    /// Where a new object is put. On a label that follows its content, its
    /// length does not limit the object, as it grows to hold it.
    pub(crate) fn room(&self) -> Rect {
        let mut room = self.content_area();
        if !self.auto_length {
            return room;
        }
        if self.orientation == Orientation::Vertical {
            let height = room
                .height
                .max(ROOM - self.margins.top - self.margins.bottom);
            room.y = room.y - (height - room.height).half();
            room.height = height;
        } else {
            let width = room
                .width
                .max(ROOM - self.margins.left - self.margins.right);
            room.x = room.x - (width - room.width).half();
            room.width = width;
        }
        room
    }

    /// Put the frames that follow the label back around it.
    fn fit_frames(&mut self) {
        let area = self.content_area();
        // Margins that leave no room are a problem of their own.
        if area.width <= Length::ZERO || area.height <= Length::ZERO {
            return;
        }
        for object in &mut self.objects {
            if follows(object) {
                object.frame = area;
                object.rotation = Rotation::default();
            }
        }
    }
}

fn follows(object: &Object) -> bool {
    matches!(object.content, Content::Frame(Frame { follow: true, .. }))
}

/// How far inside its box the lines of a frame reach, at its ends.
fn inset(frame: Frame) -> Length {
    let thickness = frame.thickness.um();
    Length::from_um(match frame.style {
        FrameKind::Simple => thickness,
        // Two lines and the blank between them.
        FrameKind::Double | FrameKind::ThickThin | FrameKind::Stitched => 4 * thickness,
        // Their corners reach farther than their lines.
        _ => thickness + thickness.max(frame.corner.um() / 2),
    })
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::document::Line;
    use crate::document::Margins;
    use crate::document::tests::{mm, rect, text};

    /// An object that keeps the size it is given.
    fn plain() -> Content {
        Content::Line(Line::default())
    }

    fn label(orientation: Orientation) -> Document {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.orientation = orientation;
        document.auto_length = true;
        document.margins = Margins {
            top: mm(1.0),
            right: mm(3.0),
            bottom: mm(2.0),
            left: mm(2.0),
        };
        document
    }

    fn frames(document: &Document) -> Vec<Rect> {
        document
            .objects()
            .iter()
            .map(|object| object.frame)
            .collect()
    }

    #[test]
    fn a_label_is_as_long_as_its_content_and_end_margins() {
        let mut document = label(Orientation::Horizontal);
        document.add(rect(20.0, 2.0, 10.0, 4.0), plain());
        document.add(rect(35.0, 2.0, 5.0, 4.0), plain());

        document.settle();

        assert_eq!(document.length, mm(25.0));
        assert_eq!(
            frames(&document),
            [rect(2.0, 2.0, 10.0, 4.0), rect(17.0, 2.0, 5.0, 4.0)]
        );
    }

    #[test]
    fn a_vertical_label_follows_its_content_down() {
        let mut document = label(Orientation::Vertical);
        document.add(rect(2.0, 20.0, 8.0, 10.0), plain());

        document.settle();

        assert_eq!(document.length, mm(13.0));
        assert_eq!(frames(&document), [rect(2.0, 1.0, 8.0, 10.0)]);
    }

    #[rstest]
    #[case::a_quarter(90, 9.0)]
    #[case::a_half(180, 25.0)]
    fn a_turned_object_counts_for_the_area_it_covers(#[case] degrees: i32, #[case] length: f64) {
        let mut document = label(Orientation::Horizontal);
        let id = document.add(rect(0.0, 0.0, 20.0, 4.0), plain());
        document.object_mut(id).unwrap().rotation = Rotation::from(degrees);

        document.settle();
        let settled = document.clone();
        document.settle();

        assert_eq!(document.length, mm(length));
        assert_eq!(document, settled);
    }

    #[rstest]
    #[case::too_short(1.0, MIN_LENGTH)]
    #[case::too_long(1_200.0, MAX_LENGTH)]
    fn the_length_stays_within_what_printers_accept(#[case] width: f64, #[case] length: Length) {
        let mut document = label(Orientation::Horizontal);
        document.margins = Margins::default();
        document.add(rect(0.0, 0.0, width, 4.0), plain());

        document.settle();

        assert_eq!(document.length, length);
    }

    #[test]
    fn a_following_frame_surrounds_the_content_without_crossing_it() {
        let mut document = label(Orientation::Horizontal);
        document.add(rect(0.0, 2.0, 10.0, 4.0), plain());
        document.add(
            rect(0.0, 0.0, 1.0, 1.0),
            Content::Frame(Frame {
                style: FrameKind::Simple,
                thickness: mm(0.5),
                corner: mm(2.0),
                white: false,
                follow: true,
            }),
        );

        document.settle();

        assert_eq!(document.length, mm(17.0));
        assert_eq!(
            frames(&document),
            [rect(3.0, 2.0, 10.0, 4.0), rect(2.0, 1.0, 12.0, 9.0)]
        );
    }

    #[test]
    fn a_label_without_content_keeps_its_length() {
        let mut document = label(Orientation::Horizontal);

        document.settle();

        assert_eq!(document.length, mm(50.0));
    }

    #[test]
    fn a_fixed_length_does_not_move() {
        let mut document = label(Orientation::Horizontal);
        document.auto_length = false;
        document.add(rect(20.0, 2.0, 10.0, 4.0), plain());
        let before = document.clone();

        document.settle();

        assert_eq!(document, before);
        assert_eq!(document.room(), document.content_area());
    }

    #[rstest]
    #[case::horizontal(Orientation::Horizontal)]
    #[case::vertical(Orientation::Vertical)]
    fn a_new_object_has_room_on_a_short_label(#[case] orientation: Orientation) {
        let mut document = label(orientation);
        document.length = mm(10.0);

        let (room, area) = (document.room(), document.content_area());

        let along = |area: Rect| match orientation {
            Orientation::Horizontal => (area.width, area.x + area.width.half()),
            Orientation::Vertical => (area.height, area.y + area.height.half()),
        };
        assert!(along(room).0 >= mm(45.0));
        assert_eq!(along(room).1, along(area).1);
    }
}
