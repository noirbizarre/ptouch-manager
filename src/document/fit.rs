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
            self.fit_texts();
            self.fit_length();
        }
        self.fit_frames();
    }

    /// Whether the side of an object that lies along the tape is set by its
    /// text: `Some(true)` for its width, `Some(false)` for its height. `None`
    /// for what keeps the size it is given.
    pub(crate) fn text_side(&self, object: &Object) -> Option<bool> {
        if !self.auto_length || !matches!(object.content, Content::Text(_)) {
            return None;
        }
        let vertical = self.orientation == Orientation::Vertical;
        match object.rotation.degrees() % 180 {
            0 => Some(!vertical),
            90 => Some(vertical),
            // Slanted, neither side lies along the tape.
            _ => None,
        }
    }

    /// Make the box of each text as long as its ink, its letters keeping their
    /// size.
    fn fit_texts(&mut self) {
        let fitted: Vec<_> = self
            .objects
            .iter()
            .map(|object| self.fitted_text(object))
            .collect();
        for (object, frame) in self.objects.iter_mut().zip(fitted) {
            if let Some(frame) = frame {
                object.frame = frame;
            }
        }
    }

    fn fitted_text(&self, object: &Object) -> Option<Rect> {
        let wide = self.text_side(object)?;
        let Content::Text(text) = &object.content else {
            return None;
        };
        let mut frame = object.frame;
        let (fixed, old) = if wide {
            (frame.height, frame.width)
        } else {
            (frame.width, frame.height)
        };
        let new = Self::text_extent(text, fixed, wide)?;
        if wide {
            frame.width = new;
        } else {
            frame.height = new;
        }
        // Turned by a quarter, the box turns around its centre: the area it
        // covers is kept starting at the same place, and centred across.
        if object.rotation.degrees() % 180 == 90 {
            let half = (new - old).half();
            if self.orientation == Orientation::Vertical {
                (frame.x, frame.y) = (frame.x - half, frame.y + half);
            } else {
                (frame.x, frame.y) = (frame.x + half, frame.y - half);
            }
        }
        Some(frame)
    }

    /// The box a new object takes: that of a text is already as long as its
    /// ink, around the same centre.
    pub(crate) fn fit_new(&self, frame: Rect, content: &Content) -> Rect {
        if !self.auto_length {
            return frame;
        }
        let Content::Text(text) = content else {
            return frame;
        };
        let wide = self.orientation == Orientation::Horizontal;
        let fixed = if wide { frame.height } else { frame.width };
        let Some(new) = Self::text_extent(text, fixed, wide) else {
            return frame;
        };
        let mut fitted = frame;
        if wide {
            fitted.x = frame.x + (frame.width - new).half();
            fitted.width = new;
        } else {
            fitted.y = frame.y + (frame.height - new).half();
            fitted.height = new;
        }
        fitted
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
    use ptouch_render::text::TextRenderer;
    use rstest::rstest;

    use super::*;
    use crate::document::tests::{mm, rect, text};
    use crate::document::{FontSize, Line, Margins, Media, Text};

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

    fn text_label(orientation: Orientation, content: &str, size: Option<f64>) -> Document {
        let mut document = label(orientation);
        let content = Content::Text(Text {
            content: content.into(),
            size: size.map(FontSize::from_points),
            ..Text::default()
        });
        document.add(rect(2.0, 2.0, 8.0, 8.0), content);
        document.settle();
        document
    }

    fn only(document: &Document) -> Rect {
        document.objects()[0].frame
    }

    #[rstest]
    #[case::fitted_to_the_tape(None)]
    #[case::of_a_chosen_size(Some(12.0))]
    fn a_longer_text_makes_a_longer_label(#[case] size: Option<f64>) {
        let short = text_label(Orientation::Horizontal, "Port", size);
        let long = text_label(Orientation::Horizontal, "Port 1 to the switch", size);

        assert!(long.length > short.length);
        // The box keeps its height, so the letters keep their size.
        assert_eq!(only(&long).height, mm(8.0));
        assert_eq!(long.length, only(&long).width + mm(5.0));
    }

    #[rstest]
    #[case::fitted_to_the_tape(None)]
    #[case::of_a_chosen_size(Some(12.0))]
    fn measuring_again_changes_nothing(#[case] size: Option<f64>) {
        let mut document = text_label(Orientation::Horizontal, "Port 1", size);
        let settled = document.clone();

        document.settle();

        assert_eq!(document, settled);
    }

    #[test]
    fn more_lines_make_a_longer_vertical_label() {
        let one = text_label(Orientation::Vertical, "Port", Some(8.0));
        let two = text_label(Orientation::Vertical, "Port\nTwo", Some(8.0));

        assert!(two.length > one.length);
        assert_eq!(only(&two).width, mm(8.0));
    }

    #[test]
    fn a_text_turned_a_quarter_grows_along_the_tape_with_its_lines() {
        let mut document = label(Orientation::Horizontal);
        let content = Content::Text(Text {
            content: "Port\nTwo\nThree".into(),
            size: Some(FontSize::from_points(8.0)),
            ..Text::default()
        });
        let id = document.add(rect(2.0, 2.0, 8.0, 8.0), content);
        document.object_mut(id).unwrap().rotation = Rotation::from(90);

        document.settle();

        let bounds = document.objects()[0].bounds();
        assert_eq!(bounds.height, mm(8.0));
        assert_eq!(bounds.y, mm(2.0));
        assert_eq!(bounds.x, mm(2.0));
        // Three lines of 8 points.
        assert!(bounds.width > mm(6.0));
    }

    #[test]
    fn a_slanted_text_keeps_its_box() {
        let mut document = label(Orientation::Horizontal);
        let id = document.add(rect(2.0, 2.0, 8.0, 4.0), text("Port 1"));
        document.object_mut(id).unwrap().rotation = Rotation::from(45);

        document.settle();

        assert_eq!(only(&document).width, mm(8.0));
        assert_eq!(only(&document).height, mm(4.0));
    }

    #[test]
    fn an_empty_text_keeps_its_box() {
        let document = text_label(Orientation::Horizontal, "  ", None);

        assert_eq!(only(&document).width, mm(8.0));
    }

    #[rstest]
    #[case::horizontal(Orientation::Horizontal)]
    #[case::vertical(Orientation::Vertical)]
    fn the_printed_label_has_the_length_shown_and_all_the_ink(#[case] orientation: Orientation) {
        let media = Media::tze(12).expect("a known tape");
        let mut document = text_label(orientation, "Port 1 gjy", Some(8.0));
        document.margins = Margins {
            top: media.edge(),
            right: media.edge(),
            bottom: media.edge(),
            left: media.edge(),
        };
        document.settle();
        let mut renderer = TextRenderer::new();
        let ink = |document: &Document, renderer: &mut TextRenderer| {
            let dots = document.render(&media, renderer).expect("drawn");
            let black = (0..dots.height())
                .flat_map(|y| (0..dots.width()).map(move |x| (x, y)))
                .filter(|&(x, y)| dots.get_pixel(x, y))
                .count();
            (dots.width(), black)
        };

        let (width, black) = ink(&document, &mut renderer);
        let shown = document.length.dots(media.dpi) as u32;
        // The same objects on a label with room to spare.
        document.auto_length = false;
        document.length = document.length + mm(20.0);
        let (_, whole) = ink(&document, &mut renderer);
        let high = {
            document.length = document.length - mm(20.0);
            let dots = document.render_high_resolution(&media, &mut renderer);
            dots.expect("drawn").width()
        };

        assert_eq!(width, shown);
        assert!(black > 0);
        // Centred on a longer label, a dot may round the other way.
        assert!(black.abs_diff(whole) * 50 < whole, "{black} of {whole}");
        assert_eq!(high, document.length.dots(media.dpi * 2) as u32);
    }
}
