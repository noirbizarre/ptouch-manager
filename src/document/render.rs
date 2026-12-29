//! Translation to `ptouch-render`, which draws the dots sent to the printer.
//!
//! `ptouch-render` works in the frame of the tape, measured from the print area.
//! Every object gets the whole print area as its slot and is placed in it by an
//! offset from the centre: an object that overflows is then cut off, where a
//! slot of its own size would make the engine reject the label.

use miette::Diagnostic;
use ptouch_render::bitmap::LabelBitmap;
use ptouch_render::document::{DOCUMENT_VERSION, LabelDocument, LabelElement, LabelObject};
use ptouch_render::document::{ObjectContent, render_document};
use ptouch_render::frame::{self, FrameFill, FrameStyle};
use ptouch_render::image_loader::{self, ImageLoadOptions};
use ptouch_render::layout::{ContentBox, PositionMode, TextBox, VerticalAlign};
use ptouch_render::shape::{self, ShapeFill, ShapeStyle};
use ptouch_render::stroke::{PatternKind, StrokePattern};
use ptouch_render::styled_text::{StyleSpan, TextStyle};
use ptouch_render::surface::RasterLayer;
use ptouch_render::text::{DEFAULT_LINE_SPACING, TextAlign, TextEffect, TextRenderer};
use thiserror::Error;

use super::{
    Align, Content, Document, Fill, Frame, FrameKind, Issue, Length, Media, Object, Orientation,
    Pattern, Rect, Shape, ShapeKind, Text,
};

#[derive(Debug, Error, Diagnostic)]
pub(crate) enum RenderError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Invalid(#[from] Issue),

    #[error("the label could not be drawn: {0}")]
    #[diagnostic(
        code(ptouch_manager::document::render),
        help("Check the images and fonts of the label, and enlarge very small objects.")
    )]
    Engine(#[from] ptouch_render::RenderError),
}

impl Document {
    /// The dots to print on `media`: one column per dot of length, one row per
    /// dot of the print area.
    pub(crate) fn render(
        &self,
        media: &Media,
        renderer: &mut TextRenderer,
    ) -> Result<LabelBitmap, RenderError> {
        if let Some(issue) = self
            .validate(None)
            .into_iter()
            .find(Issue::prevents_rendering)
        {
            return Err(issue.into());
        }
        let rendered = render_document(
            &self.to_ptouch(media),
            media.printable_dots,
            media.dpi,
            renderer,
        )?;
        // The engine extends the label to hold what overflows its end. The label
        // has a fixed length, so the excess is cut off.
        let length = self.length.dots(media.dpi).max(1) as u32;
        let mut label = LabelBitmap::new(length, media.printable_dots);
        if let Some(drawn) = rendered.bitmap {
            for y in 0..media.printable_dots {
                for x in 0..length {
                    label.set_pixel(x, y, drawn.get_pixel(x, y));
                }
            }
        }
        Ok(label)
    }

    /// The dots to print at twice the resolution along the tape: twice the
    /// columns of [`Document::render`], and the same rows.
    pub(crate) fn render_high_resolution(
        &self,
        media: &Media,
        renderer: &mut TextRenderer,
    ) -> Result<LabelBitmap, RenderError> {
        // The engine has square dots: draw them all twice as fine, then join
        // the rows in pairs, as the print head is not finer.
        let fine = Media {
            dpi: media.dpi * 2,
            printable_dots: media.printable_dots * 2,
            ..*media
        };
        Ok(self
            .render(&fine, renderer)?
            .downsample_vertical_2x(media.printable_dots))
    }

    /// One object alone and upright, filling a box of `width` by `height`: what
    /// the canvas draws, with the engine that prints.
    pub(crate) fn render_content(
        content: &Content,
        width: Length,
        height: Length,
        dpi: u16,
        renderer: &mut TextRenderer,
    ) -> Result<LabelBitmap, RenderError> {
        // A label of exactly that size, whose print area is all of it.
        let mut label = Self::new(height, width);
        label.add(
            Rect::new(Length::ZERO, Length::ZERO, width, height),
            content.clone(),
        );
        let media = Media {
            width: height,
            printable_dots: height.dots(dpi).max(1) as u32,
            dpi,
        };
        label.render(&media, renderer)
    }

    /// The dots a white fill covers in an upright object of `width` by
    /// `height`, `None` for an object that hides nothing: the canvas shows the
    /// tape there.
    pub(crate) fn hidden_area(
        content: &Content,
        width: Length,
        height: Length,
        dpi: u16,
    ) -> Option<LabelBitmap> {
        // The engine rounds the box in the same way.
        let (width, height) = (
            width.dots(dpi).max(1) as u32,
            height.dots(dpi).max(1) as u32,
        );
        let layer = match content {
            Content::Shape(shape) => shape_style(*shape).raster(width, height, dpi),
            Content::Frame(frame) => frame_style(*frame).raster(width, height, dpi),
            Content::Text(_) | Content::Image(_) | Content::Line(_) => return None,
        };
        layer.ok()?.coverage
    }

    /// A frame alone, for the list of styles.
    pub(crate) fn frame_sample(
        frame: Frame,
        width: Length,
        height: Length,
        dpi: u16,
    ) -> Option<LabelBitmap> {
        let (width, height) = (
            width.dots(dpi).max(1) as u32,
            height.dots(dpi).max(1) as u32,
        );
        let layer = frame_style(frame).raster(width, height, dpi).ok()?;
        Some(layer.ink)
    }

    pub(crate) fn to_ptouch(&self, media: &Media) -> LabelDocument {
        LabelDocument {
            version: DOCUMENT_VERSION,
            tape_width_mm: self.width.mm().round() as u8,
            dpi: media.dpi,
            font_name: String::new(),
            font_margin: 0,
            flip_h: false,
            flip_v: false,
            elements: self
                .objects()
                .iter()
                .map(|object| LabelElement::Object(self.element(object, media)))
                .collect(),
        }
    }

    fn element(&self, object: &Object, media: &Media) -> LabelObject {
        let frame = object.frame;
        let (center_x, center_y) = (frame.x + frame.width.half(), frame.y + frame.height.half());
        // A vertical label is turned a quarter turn clockwise onto the tape.
        let (along, across, turn) = match self.orientation {
            Orientation::Horizontal => (center_x, center_y, 0),
            Orientation::Vertical => (self.length - center_y, center_x, 90),
        };
        // Not `media.printable()`: the engine needs the exact dot count back.
        let printable_mm = f64::from(media.printable_dots) * 25.4 / f64::from(media.dpi);
        LabelObject {
            scene: None,
            sequence: None,
            frame: TextBox {
                width_mm: self.length.mm(),
                height_mm: printable_mm,
                position: PositionMode::Absolute,
                x_mm: 0.0,
                y_mm: 0.0,
                gap_mm: 0.0,
                vertical_align: VerticalAlign::Center,
            },
            layout: None,
            content_box: Some(ContentBox {
                width_mm: frame.width.mm(),
                height_mm: frame.height.mm(),
                // Both frames share their centre across the tape.
                offset_x_mm: along.mm() - self.length.mm() / 2.0,
                offset_y_mm: across.mm() - self.width.mm() / 2.0,
            }),
            border: None,
            rotation: f32::from((object.rotation.degrees() + turn) % 360),
            flip_h: false,
            flip_v: false,
            content: content(&object.content, frame.height, media.dpi),
        }
    }
}

fn content(content: &Content, height: Length, dpi: u16) -> ObjectContent {
    match content {
        Content::Text(text) => ObjectContent::Text {
            content: text.content.clone(),
            font_size: text.size.map(|size| size.points() as f32),
            align: match text.align {
                Align::Left => TextAlign::Left,
                Align::Center => TextAlign::Center,
                Align::Right => TextAlign::Right,
            },
            line_spacing: DEFAULT_LINE_SPACING,
            styles: styles(text),
            vertical: false,
            effect: TextEffect::None,
        },
        Content::Image(image) => {
            let (bitmap, coverage) = drawing(&image.data, height.dots(dpi).max(1) as u32)
                .map_or((None, None), |layer| {
                    (Some(layer.ink), layer.coverage.map(Box::new))
                });
            ObjectContent::Image {
                path: None,
                image_data: image.data.to_vec(),
                bitmap,
                // A transparent logo must not blank what is behind it.
                preserve_alpha: true,
                coverage,
                tone: Default::default(),
            }
        }
        Content::Line(line) => ObjectContent::Line {
            pattern: stroke(line.pattern),
        },
        Content::Shape(shape) => ObjectContent::Shape {
            style: shape_style(*shape),
        },
        Content::Frame(frame) => ObjectContent::Frame {
            style: frame_style(*frame),
        },
    }
}

fn shape_style(shape: Shape) -> ShapeStyle {
    ShapeStyle {
        kind: match shape.kind {
            ShapeKind::Rectangle => shape::ShapeKind::Rectangle,
            ShapeKind::Ellipse => shape::ShapeKind::Ellipse,
            ShapeKind::Triangle => shape::ShapeKind::Triangle,
        },
        fill: match shape.fill {
            Fill::None => ShapeFill::None,
            Fill::Black => ShapeFill::Ink,
            Fill::White => ShapeFill::Paper,
        },
        stroke_width_mm: shape.outline.mm(),
        pattern: stroke(shape.pattern),
    }
}

fn frame_style(frame: Frame) -> FrameStyle {
    use frame::FrameKind as Engine;
    FrameStyle {
        kind: match frame.style {
            FrameKind::Simple => Engine::Simple,
            FrameKind::Double => Engine::Double,
            FrameKind::ThickThin => Engine::ThickThin,
            FrameKind::Rounded => Engine::Rounded,
            FrameKind::Chamfered => Engine::Chamfered,
            FrameKind::Notched => Engine::Notched,
            FrameKind::Brackets => Engine::Brackets,
            FrameKind::Stitched => Engine::Stitched,
            FrameKind::CornerStars => Engine::CornerStars,
            FrameKind::CornerDiamonds => Engine::CornerDiamonds,
            FrameKind::CornerScrolls => Engine::CornerScrolls,
            FrameKind::PearlBorder => Engine::PearlBorder,
            FrameKind::Scalloped => Engine::Scalloped,
            FrameKind::Badge => Engine::Badge,
        },
        fill: if frame.white {
            FrameFill::Paper
        } else {
            FrameFill::None
        },
        stroke_width_mm: frame.thickness.mm(),
        corner_size_mm: frame.corner.mm(),
    }
}

fn stroke(pattern: Pattern) -> StrokePattern {
    StrokePattern {
        kind: match pattern {
            Pattern::Solid => PatternKind::Solid,
            Pattern::Dashed => PatternKind::Dashed,
            Pattern::Dotted => PatternKind::Dotted,
        },
        // The lengths of the engine's own default.
        ..StrokePattern::default()
    }
}

/// A vector image drawn `height` dots tall. Left to itself, the engine draws it
/// at the size the file declares and enlarges the dots, so that a small logo
/// prints as blocks. `None` for other images, and for a file it cannot read,
/// which the engine then reports.
fn drawing(data: &[u8], height: u32) -> Option<RasterLayer> {
    let text = data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(data);
    let vector = text.trim_ascii_start().starts_with(b"<") || data.starts_with(&[0x1f, 0x8b]);
    if !vector {
        return None;
    }
    let options = ImageLoadOptions {
        target_height: Some(height),
        ..ImageLoadOptions::default()
    };
    image_loader::load_layer_from_reader(data, &options).ok()
}

/// The engine sets the font and style of a text through spans: one covers it all.
fn styles(text: &Text) -> Vec<StyleSpan> {
    let style = TextStyle {
        font_name: Some(text.font.clone()).filter(|font| !font.trim().is_empty()),
        font_size: None,
        bold: text.bold,
        italic: text.italic,
        underline: text.underline,
        strikethrough: false,
    };
    if style.is_default() || text.content.is_empty() {
        return Vec::new();
    }
    vec![StyleSpan {
        start: 0,
        // The engine counts characters, not bytes.
        end: text.content.chars().count(),
        style,
    }]
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ptouch_render::bitmap::LabelBitmap;
    use rstest::rstest;

    use super::*;
    use crate::document::tests::{mm, rect, text};
    use crate::document::{FontSize, Image, Line, Rotation};

    /// A black square as SVG: no fixture file, and no font to depend on.
    fn black_square() -> Content {
        Content::Image(Image {
            name: String::new(),
            data: Arc::new(
                br#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64">
                <rect width="64" height="64" fill="black"/></svg>"#
                    .to_vec(),
            ),
        })
    }

    #[test]
    fn high_resolution_doubles_the_columns_and_keeps_the_rows() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(frame(10, 10, 20, 20), black_square());
        let standard = render(&document);

        let fine = document
            .render_high_resolution(&media(), &mut TextRenderer::new())
            .expect("renders");

        assert_eq!(fine.height(), standard.height());
        assert_eq!(fine.width(), mm(50.0).dots(360) as u32);
        let [left, top, right, bottom] = ink(&standard).expect("ink");
        let [fine_left, fine_top, fine_right, fine_bottom] = ink(&fine).expect("ink");
        assert!(fine_left.abs_diff(left * 2) <= 2 && fine_right.abs_diff(right * 2) <= 2);
        assert!(fine_top.abs_diff(top) <= 1 && fine_bottom.abs_diff(bottom) <= 1);
    }

    fn shape(kind: ShapeKind, outline: u32, fill: Fill) -> Content {
        Content::Shape(Shape {
            kind,
            outline: dots(outline),
            pattern: Pattern::Solid,
            fill,
        })
    }

    #[rstest]
    #[case::rectangle(ShapeKind::Rectangle, true, true, 10)]
    #[case::ellipse(ShapeKind::Ellipse, false, false, 10)]
    #[case::triangle(ShapeKind::Triangle, false, true, 11)]
    fn a_filled_shape_covers_its_part_of_the_frame(
        #[case] kind: ShapeKind,
        #[case] top_left: bool,
        #[case] bottom_left: bool,
        #[case] top: u32,
    ) {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(frame(10, 10, 40, 40), shape(kind, 0, Fill::Black));

        let bitmap = render(&document);

        assert_eq!(bitmap.get_pixel(11, 11), top_left);
        assert_eq!(bitmap.get_pixel(11, 48), bottom_left);
        assert!(bitmap.get_pixel(30, 30));
        assert_eq!(ink(&bitmap), Some([10, top, 50, 50]));
    }

    #[test]
    fn an_outline_leaves_the_middle_empty() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(
            frame(10, 10, 40, 40),
            shape(ShapeKind::Rectangle, 3, Fill::None),
        );

        let bitmap = render(&document);

        assert!(bitmap.get_pixel(10, 30) && bitmap.get_pixel(12, 30));
        assert!(!bitmap.get_pixel(30, 30));
        assert_eq!(ink(&bitmap), Some([10, 10, 50, 50]));
    }

    #[test]
    fn a_white_shape_hides_what_is_behind_it() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(frame(10, 10, 40, 40), black_square());
        document.add(
            frame(20, 20, 20, 20),
            shape(ShapeKind::Rectangle, 0, Fill::White),
        );

        let bitmap = render(&document);

        assert!(bitmap.get_pixel(15, 15));
        assert!(!bitmap.get_pixel(30, 30));
    }

    #[rstest]
    #[case::solid(Pattern::Solid, false)]
    #[case::dashed(Pattern::Dashed, true)]
    #[case::dotted(Pattern::Dotted, true)]
    fn a_line_fills_its_frame_with_its_pattern(#[case] pattern: Pattern, #[case] broken: bool) {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(frame(10, 30, 100, 4), Content::Line(Line { pattern }));

        let bitmap = render(&document);

        let [left, top, right, bottom] = ink(&bitmap).expect("ink");
        assert_eq!((left, top, bottom), (10, 30, 34));
        // A pattern may end on a gap.
        assert!((101..=110).contains(&right), "{right}");
        assert_eq!((10..right).any(|x| !bitmap.get_pixel(x, 32)), broken);
    }

    fn border(style: FrameKind, white: bool) -> Frame {
        Frame {
            style,
            thickness: mm(0.5),
            corner: mm(2.0),
            white,
            follow: false,
        }
    }

    #[test]
    fn every_style_of_frame_is_drawn_within_its_box() {
        let mut drawn = Vec::new();
        for style in FrameKind::ALL {
            let mut document = Document::new(mm(12.0), mm(50.0));
            document.add(frame(10, 4, 200, 60), Content::Frame(border(style, false)));

            let bitmap = render(&document);

            let [left, top, right, bottom] = ink(&bitmap).expect("ink");
            assert!(
                left >= 10 && top >= 4 && right <= 210 && bottom <= 64,
                "{style:?}"
            );
            assert!(!bitmap.get_pixel(110, 34), "{style:?}");
            assert!(!drawn.contains(&bitmap), "{style:?} looks like another");
            drawn.push(bitmap);
        }
    }

    #[test]
    fn a_wider_frame_keeps_its_thickness() {
        let thickness = |width| {
            let mut document = Document::new(mm(12.0), mm(50.0));
            document.add(
                frame(10, 4, width, 60),
                Content::Frame(border(FrameKind::Simple, false)),
            );
            let bitmap = render(&document);
            (10..).take_while(|&x| bitmap.get_pixel(x, 34)).count()
        };

        assert_eq!(thickness(60), thickness(300));
        assert!(thickness(60) > 1);
    }

    #[test]
    fn a_white_frame_hides_what_is_behind_it() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(frame(10, 4, 60, 60), black_square());
        document.add(
            frame(10, 4, 60, 60),
            Content::Frame(border(FrameKind::Simple, true)),
        );

        let bitmap = render(&document);

        assert!(bitmap.get_pixel(10, 34));
        assert!(!bitmap.get_pixel(40, 34));
    }

    #[test]
    fn a_small_vector_image_is_drawn_at_the_size_of_its_box() {
        // A triangle below the diagonal, in a file 4 units wide.
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4">
            <path d="M0 0 L4 4 L0 4 Z" fill="black"/></svg>"#;
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(
            frame(0, 0, 64, 64),
            Content::Image(Image {
                name: String::new(),
                data: Arc::new(svg.to_vec()),
            }),
        );

        let bitmap = render(&document);

        // Both dots are in the first unit of the file: drawn at its own size,
        // they would be alike.
        assert!(bitmap.get_pixel(4, 12));
        assert!(!bitmap.get_pixel(12, 4));
    }

    fn media() -> Media {
        Media::tze(12).expect("a known tape")
    }

    fn dots(value: u32) -> Length {
        Length::from_dots(value, 180)
    }

    /// A frame given in printer dots, `y` counted from the top of the tape.
    fn frame(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect::new(dots(x), media().edge() + dots(y), dots(width), dots(height))
    }

    fn render(document: &Document) -> LabelBitmap {
        document
            .render(&media(), &mut TextRenderer::new())
            .expect("renders")
    }

    /// Left, top, right and bottom of the printed dots.
    fn ink(bitmap: &LabelBitmap) -> Option<[u32; 4]> {
        let mut bounds: Option<[u32; 4]> = None;
        for y in 0..bitmap.height() {
            for x in 0..bitmap.width() {
                if bitmap.get_pixel(x, y) {
                    let [left, top, right, bottom] = bounds.unwrap_or([x, y, x + 1, y + 1]);
                    bounds = Some([left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)]);
                }
            }
        }
        bounds
    }

    #[test]
    fn an_empty_label_renders_blank_at_its_length() {
        let bitmap = render(&Document::new(mm(12.0), mm(50.0)));

        assert_eq!((bitmap.width(), bitmap.height()), (354, 76));
        assert_eq!(ink(&bitmap), None);
    }

    #[test]
    fn an_image_is_printed_where_it_was_placed() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(frame(100, 10, 20, 20), black_square());

        assert_eq!(ink(&render(&document)), Some([100, 10, 120, 30]));
    }

    #[test]
    fn an_image_keeps_its_proportions_in_a_wider_box() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(frame(100, 10, 60, 20), black_square());

        assert_eq!(ink(&render(&document)), Some([120, 10, 140, 30]));
    }

    #[rstest]
    #[case::past_the_end(frame(344, 10, 20, 20), [344, 10, 354, 30])]
    #[case::above_the_print_area(Rect::new(dots(100), media().edge() - dots(10), dots(20), dots(20)), [100, 0, 120, 10])]
    fn what_overflows_is_cut_off(#[case] frame: Rect, #[case] expected: [u32; 4]) {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(frame, black_square());

        let bitmap = render(&document);

        assert_eq!(bitmap.width(), 354);
        assert_eq!(ink(&bitmap), Some(expected));
    }

    #[test]
    fn a_vertical_label_is_turned_clockwise_onto_the_tape() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.orientation = Orientation::Vertical;
        // Near the top left of the label: at the end of the tape, near its top.
        document.add(Rect::new(media().edge(), dots(10), dots(20), dots(30)), {
            black_square()
        });

        // The 20 × 30 box holds a square of 20, centred 25 dots below the top.
        let [left, top, right, bottom] = ink(&render(&document)).expect("printed");

        assert_eq!((right - left, bottom - top, top), (20, 20, 0));
        assert!(
            (left + right).abs_diff(2 * (354 - 25)) <= 2,
            "{left}..{right}"
        );
    }

    #[test]
    fn text_is_translated_with_its_font_and_style() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        let id = document.add(
            rect(5.0, 2.0, 20.0, 6.0),
            Content::Text(Text {
                content: "Ünit 1".into(),
                font: "DejaVu Sans".into(),
                size: Some(FontSize::from_points(12.0)),
                bold: true,
                align: Align::Right,
                ..Text::default()
            }),
        );
        document.object_mut(id).expect("it exists").rotation = Rotation::from(180);

        let translated = document.to_ptouch(&media());

        let [LabelElement::Object(object)] = translated.elements.as_slice() else {
            panic!("expected one object");
        };
        let ObjectContent::Text {
            font_size,
            align,
            styles,
            ..
        } = &object.content
        else {
            panic!("expected a text");
        };
        assert_eq!((*font_size, *align), (Some(12.0), TextAlign::Right));
        assert_eq!(object.rotation, 180.0);
        assert_eq!(styles[0].end, 6);
        assert_eq!(styles[0].style.font_name.as_deref(), Some("DejaVu Sans"));
        assert!(styles[0].style.bold);
        assert!(translated.to_toml_string().is_ok(), "the engine accepts it");
    }

    #[test]
    fn an_unstyled_text_has_no_span() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(rect(5.0, 2.0, 20.0, 6.0), text("plain"));

        let translated = document.to_ptouch(&media());

        let [LabelElement::Object(object)] = translated.elements.as_slice() else {
            panic!("expected one object");
        };
        assert!(matches!(
            &object.content,
            ObjectContent::Text { styles, font_size: None, .. } if styles.is_empty()
        ));
    }

    #[test]
    fn a_label_that_cannot_be_drawn_says_why() {
        let mut document = Document::new(mm(12.0), mm(0.0));
        document.margins = Default::default();

        let error = document.render(&media(), &mut TextRenderer::new());

        assert!(matches!(
            error,
            Err(RenderError::Invalid(Issue::LabelSize { .. }))
        ));
    }

    #[test]
    fn one_object_alone_fills_its_box() {
        let bitmap = Document::render_content(
            &black_square(),
            mm(5.0),
            mm(5.0),
            360,
            &mut TextRenderer::new(),
        )
        .expect("renders");

        assert_eq!((bitmap.width(), bitmap.height()), (71, 71));
        assert_eq!(ink(&bitmap), Some([0, 0, 71, 71]));
    }

    #[test]
    fn a_broken_image_is_reported_by_the_engine() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(
            frame(10, 10, 20, 20),
            Content::Image(Image {
                name: String::new(),
                data: Arc::new(b"not an image".to_vec()),
            }),
        );

        let error = document.render(&media(), &mut TextRenderer::new());

        assert!(matches!(error, Err(RenderError::Engine(_))), "{error:?}");
    }
}
