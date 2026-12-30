//! Translation to `ptouch-render`, which draws the dots sent to the printer.
//!
//! `ptouch-render` works in the frame of the tape, measured from the print area.
//! Every object gets the whole print area as its slot and is placed in it by an
//! offset from the centre: an object that overflows is then cut off, where a
//! slot of its own size would make the engine reject the label.

use std::cell::RefCell;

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
use ptouch_render::table::{TableCell, TableData};
use ptouch_render::text::{DEFAULT_LINE_SPACING, TextAlign, TextEffect, TextRenderer};
use thiserror::Error;

use super::table::CELL_PADDING;
use super::{
    Align, Axis, Code, Content, Document, Fill, FontSize, Frame, FrameKind, Issue, Length, Media,
    Object, Orientation, Pattern, Rect, Shape, ShapeKind, Table, Text,
};

#[derive(Debug, Error, Diagnostic)]
pub(crate) enum RenderError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Invalid(#[from] Issue),

    #[error("{}", crate::i18n::fl!("document-render", cause = .0.to_string()))]
    #[diagnostic(
        code(ptouch_manager::document::render),
        help(
            "{}",
            crate::i18n::fl!("document-render-help")
        )
    )]
    Engine(#[from] ptouch_render::RenderError),
}

thread_local! {
    /// Loading the fonts takes too long to be done at every measure.
    static MEASURING: RefCell<Option<TextRenderer>> = const { RefCell::new(None) };
}

/// Run `measure` with the renderer kept for measuring.
pub(super) fn with_renderer<T>(measure: impl FnOnce(&mut TextRenderer) -> T) -> T {
    MEASURING.with_borrow_mut(|renderer| measure(renderer.get_or_insert_with(TextRenderer::new)))
}

impl Document {
    /// The dots to print on `media`: one column per dot of length, one row per
    /// dot of the print area.
    pub(crate) fn render(
        &self,
        media: &Media,
        renderer: &mut TextRenderer,
    ) -> Result<LabelBitmap, RenderError> {
        self.render_at(media, 1, renderer)
    }

    /// [`Document::render`], where `media` is `fine` times as fine as the printer.
    fn render_at(
        &self,
        media: &Media,
        fine: u16,
        renderer: &mut TextRenderer,
    ) -> Result<LabelBitmap, RenderError> {
        if let Some(issue) = self
            .validate(None)
            .into_iter()
            .find(Issue::prevents_rendering)
        {
            return Err(issue.into());
        }
        let mut document = self.to_ptouch(media);
        self.draw_codes(&mut document, media, fine, renderer)?;
        self.draw_tables(&mut document, renderer)?;
        let rendered = render_document(&document, media.printable_dots, media.dpi, renderer)?;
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
            .render_at(&fine, 2, renderer)?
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

    /// The room the ink of a text takes along one side of its box, the other
    /// side being `fixed`: the width of a box of that height when `wide`, else
    /// its height. `None` without ink.
    pub(super) fn text_extent(text: &Text, fixed: Length, wide: bool) -> Option<Length> {
        const DPI: u16 = 180;
        /// Left around the ink, so that rounding does not shrink the letters.
        const SLACK: u32 = 2;
        let lines = text.content.lines().count().max(1);
        let longest = text
            .content
            .lines()
            .map(|line| line.chars().count())
            .max()?;
        // Along the lines, or across them.
        let count = if wide { longest } else { lines };
        let each = match text.size {
            Some(size) => size.points() * 25.4 / 72.0,
            // Letters fitted to the box are no larger than it is.
            None => fixed.mm(),
        };
        // Generous: an ink cut by the box would be measured too short.
        let free = Length::from_mm(((count + 2) as f64 * each * 2.0).min(900.0));
        let (width, height) = if wide { (free, fixed) } else { (fixed, free) };
        let content = Content::Text(text.clone());
        let bitmap =
            with_renderer(|renderer| Self::render_content(&content, width, height, DPI, renderer))
                .ok()?;
        let (ink_width, ink_height) = ink_size(&bitmap)?;
        let ink = if wide { ink_width } else { ink_height };
        Some(Length::from_dots(ink + SLACK, DPI).rounded_up())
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
            // A code is read against a blank background.
            Content::Code(_) => {
                let mut area = LabelBitmap::new(width, height);
                (0..height).for_each(|y| (0..width).for_each(|x| area.set_pixel(x, y, true)));
                return Some(area);
            }
            Content::Text(_) | Content::Image(_) | Content::Line(_) | Content::Table(_) => {
                return None;
            }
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

    /// Put the dots of each code in its place. The engine would draw them at
    /// the resolution asked: twice as fine, a module could take an odd number
    /// of rows, which joining the rows in pairs deforms. So each is drawn for
    /// the printer and enlarged.
    fn draw_codes(
        &self,
        document: &mut LabelDocument,
        media: &Media,
        fine: u16,
        renderer: &mut TextRenderer,
    ) -> Result<(), RenderError> {
        let dpi = media.dpi / fine;
        for (object, element) in self.objects().iter().zip(&mut document.elements) {
            let (Content::Code(code), LabelElement::Object(element)) = (&object.content, element)
            else {
                continue;
            };
            let Some(box_) = &mut element.content_box else {
                continue;
            };
            let (width, height) = (
                object.frame.width.dots(dpi).max(1) as u32,
                object.frame.height.dots(dpi).max(1) as u32,
            );
            // Across the tape, the box starts on a row of the printer, so that
            // enlarged rows are joined as they were.
            let turned = matches!(element.rotation as u16, 90 | 270);
            let across = if turned { width } else { height };
            let ppm = f64::from(dpi) / 25.4;
            let printable = f64::from(media.printable_dots / u32::from(fine));
            let top = (printable / 2.0 + box_.offset_y_mm * ppm - f64::from(across) / 2.0).round();
            box_.offset_y_mm = (top + f64::from(across) / 2.0 - printable / 2.0) / ppm;
            box_.width_mm = f64::from(width) / ppm;
            box_.height_mm = f64::from(height) / ppm;
            element.content = picture(code, width, height, u32::from(fine), renderer)?;
        }
        Ok(())
    }

    /// Give each table the sizes of its box, and one size of letters for all
    /// its cells: the engine would fit each on its own, "1" far larger than
    /// "Port 10".
    fn draw_tables(
        &self,
        document: &mut LabelDocument,
        renderer: &mut TextRenderer,
    ) -> Result<(), RenderError> {
        for (object, element) in self.objects().iter().zip(&mut document.elements) {
            let (Content::Table(table), LabelElement::Object(element)) = (&object.content, element)
            else {
                continue;
            };
            let (width, height) = (object.frame.width, object.frame.height);
            let size = match table.size {
                Some(size) => Some(size),
                None => Self::table_font_size(table, width, height, renderer)?,
            };
            element.content = ObjectContent::Table {
                table: Box::new(table_data(table, width, height, size)),
            };
        }
        Ok(())
    }

    /// The largest size with which every text of a table of `width` by `height`
    /// fits its cell. `None` without any text to fit.
    pub(crate) fn table_font_size(
        table: &Table,
        width: Length,
        height: Length,
        renderer: &mut TextRenderer,
    ) -> Result<Option<FontSize>, RenderError> {
        /// The size the texts are measured at, and the dots they are drawn with.
        const PROBE: f64 = 12.0;
        const PROBE_DPI: u16 = 360;
        /// The engine centres the line, not the ink: some of the room stays.
        const SHARE: f64 = 0.9;
        let probe_mm = PROBE * 25.4 / 72.0;
        let mut fitted: Option<f64> = None;
        for cell in table.cells() {
            if cell.text.trim().is_empty() {
                continue;
            }
            let (across, down) = table.text_room(cell, width, height);
            let longest = cell.text.lines().map(|line| line.chars().count()).max();
            let lines = cell.text.lines().count().max(1);
            // Wide and high enough for any letter at the probe size.
            let side = |count: usize, each: f64| {
                Length::from_mm(((count + 1) as f64 * probe_mm * each).min(900.0))
            };
            let text = Text {
                size: Some(FontSize::from_points(PROBE)),
                align: Align::Left,
                ..table.styled(&cell.text)
            };
            let bitmap = Self::render_content(
                &Content::Text(text),
                side(longest.unwrap_or(0), 1.3),
                side(lines, 1.8),
                PROBE_DPI,
                renderer,
            )?;
            let Some((ink_width, ink_height)) = ink_size(&bitmap) else {
                continue;
            };
            let mm = |dots: u32| f64::from(dots) * 25.4 / f64::from(PROBE_DPI);
            // A cell with no room is reported, and must not shrink the others.
            if across <= Length::ZERO || down <= Length::ZERO {
                continue;
            }
            let size =
                PROBE * SHARE * (across.mm() / mm(ink_width)).min(down.mm() / mm(ink_height));
            fitted = Some(fitted.map_or(size, |other| other.min(size)));
        }
        Ok(fitted.map(|size| FontSize::from_points(size.clamp(1.0, 512.0))))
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
            align: text_align(text.align),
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
        // Replaced by `draw_codes` and `draw_tables`, which need the size of
        // the box.
        Content::Code(_) | Content::Table(_) => ObjectContent::Padding,
    }
}

/// The dots of a code as an image, each dot made `fine` dots wide and high.
fn picture(
    code: &Code,
    width: u32,
    height: u32,
    fine: u32,
    renderer: &mut TextRenderer,
) -> Result<ObjectContent, RenderError> {
    let dots = code.dots(width, height, renderer)?;
    let (mut ink, mut paper) = (
        LabelBitmap::new(width * fine, height * fine),
        LabelBitmap::new(width * fine, height * fine),
    );
    for y in 0..height * fine {
        for x in 0..width * fine {
            ink.set_pixel(x, y, dots.get_pixel(x / fine, y / fine));
            paper.set_pixel(x, y, true);
        }
    }
    Ok(ObjectContent::Image {
        path: None,
        image_data: Vec::new(),
        bitmap: Some(ink),
        preserve_alpha: true,
        coverage: Some(Box::new(paper)),
        tone: Default::default(),
    })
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
/// The width and height of what is black, `None` when nothing is.
fn ink_size(bitmap: &LabelBitmap) -> Option<(u32, u32)> {
    let black = (0..bitmap.height())
        .flat_map(|y| (0..bitmap.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| bitmap.get_pixel(x, y));
    let bounds = black.fold(None, |bounds: Option<[u32; 4]>, (x, y)| {
        let [left, top, right, bottom] = bounds.unwrap_or([x, y, x, y]);
        Some([left.min(x), top.min(y), right.max(x), bottom.max(y)])
    })?;
    let [left, top, right, bottom] = bounds;
    Some((right - left + 1, bottom - top + 1))
}

/// A table as the engine reads it, in a box of `width` by `height`.
fn table_data(table: &Table, width: Length, height: Length, size: Option<FontSize>) -> TableData {
    let tracks = |axis, total| {
        table
            .sizes(axis, total)
            .into_iter()
            // The engine refuses thinner ones, and only uses their ratios.
            .map(|size| size.mm().max(0.5))
            .collect()
    };
    TableData {
        columns_mm: tracks(Axis::Column, width),
        rows_mm: tracks(Axis::Row, height),
        outer_border_mm: table.outer.mm(),
        outer_pattern: Default::default(),
        inner_grid_mm: table.inner.mm(),
        inner_pattern: Default::default(),
        cell_padding_mm: CELL_PADDING.mm(),
        fill: FrameFill::None,
        cells: table
            .cells()
            .iter()
            .map(|cell| {
                let text = table.styled(&cell.text);
                TableCell {
                    row: cell.row,
                    col: cell.column,
                    row_span: cell.rows,
                    col_span: cell.columns,
                    font_size: size.map(|size| size.points() as f32),
                    align: text_align(table.align),
                    styles: styles(&text),
                    ..TableCell::new(cell.row, cell.column, cell.text.clone())
                }
            })
            .collect(),
    }
}

fn text_align(align: Align) -> TextAlign {
    match align {
        Align::Left => TextAlign::Left,
        Align::Center => TextAlign::Center,
        Align::Right => TextAlign::Right,
    }
}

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
    use crate::document::{Code, Image, Line, Rotation, Symbology};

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

    /// What a scanner reads on the dots of a label.
    fn scanned(bitmap: &LabelBitmap, format: rxing::BarcodeFormat) -> String {
        // Each dot enlarged, with blank tape around the label, as a camera sees it.
        const SCALE: u32 = 3;
        const BLANK: u32 = 40;
        let (width, height) = (
            bitmap.width() * SCALE + 2 * BLANK,
            bitmap.height() * SCALE + 2 * BLANK,
        );
        let mut luma = vec![255; (width * height) as usize];
        for y in 0..bitmap.height() * SCALE {
            for x in 0..bitmap.width() * SCALE {
                if bitmap.get_pixel(x / SCALE, y / SCALE) {
                    luma[((y + BLANK) * width + x + BLANK) as usize] = 0;
                }
            }
        }
        let mut hints = rxing::DecodeHints {
            TryHarder: Some(true),
            ..Default::default()
        };
        let found = rxing::helpers::detect_in_luma_with_hints(
            luma,
            width,
            height,
            Some(format),
            &mut hints,
        );
        found.expect("the code is read").getText().to_owned()
    }

    #[rstest]
    #[case::qr(Symbology::QrCode, rxing::BarcodeFormat::QR_CODE, "P-Touch")]
    #[case::data_matrix(Symbology::DataMatrix, rxing::BarcodeFormat::DATA_MATRIX, "P-Touch")]
    #[case::code_128(Symbology::Code128, rxing::BarcodeFormat::CODE_128, "123456")]
    #[case::code_39(Symbology::Code39, rxing::BarcodeFormat::CODE_39, "PTOUCH")]
    #[case::code_93(Symbology::Code93, rxing::BarcodeFormat::CODE_93, "PTOUCH")]
    #[case::ean_13(Symbology::Ean13, rxing::BarcodeFormat::EAN_13, "4977766700016")]
    #[case::ean_8(Symbology::Ean8, rxing::BarcodeFormat::EAN_8, "12345670")]
    #[case::upc_a(Symbology::UpcA, rxing::BarcodeFormat::UPC_A, "012345678905")]
    #[case::itf(Symbology::Itf, rxing::BarcodeFormat::ITF, "12345678")]
    #[case::codabar(Symbology::Codabar, rxing::BarcodeFormat::CODABAR, "123456")]
    fn a_printed_code_is_read_back(
        #[case] symbology: Symbology,
        #[case] format: rxing::BarcodeFormat,
        #[case] expected: &str,
    ) {
        let mut document = Document::new(mm(12.0), mm(50.0));
        let width = if symbology.two_dimensional() { 70 } else { 300 };
        document.add(frame(20, 0, width, 70), Content::Code(Code::new(symbology)));
        assert_eq!(document.validate(None), []);

        let bitmap = render(&document);

        assert_eq!(scanned(&bitmap, format), expected);
    }

    #[rstest]
    #[case::qr(Symbology::QrCode, 3, 0)]
    #[case::data_matrix(Symbology::DataMatrix, 6, 0)]
    #[case::bars_with_text(Symbology::Code128, 1, 0)]
    #[case::turned(Symbology::Code128, 0, 90)]
    #[case::upside_down(Symbology::Ean8, 3, 180)]
    fn high_resolution_keeps_the_modules_of_a_code(
        #[case] symbology: Symbology,
        #[case] top: u32,
        #[case] degrees: i32,
    ) {
        let mut document = Document::new(mm(12.0), mm(50.0));
        // A box that is not a whole number of modules, nor on a whole dot.
        let width = match (degrees, symbology.two_dimensional()) {
            (90, _) => 201,
            (_, true) => 65,
            (_, false) => 205,
        };
        // Turned a quarter, its width is across the tape, and overflows it.
        let box_ = Rect::new(mm(5.03), media().edge() + dots(top), dots(width), dots(65));
        let id = document.add(box_, Content::Code(Code::new(symbology)));
        document.object_mut(id).expect("added").rotation = Rotation::from(degrees);
        let standard = render(&document);

        let fine = document
            .render_high_resolution(&media(), &mut TextRenderer::new())
            .expect("renders");

        let [left, top, right, bottom] = ink(&standard).expect("ink");
        let [fine_left, fine_top, fine_right, fine_bottom] = ink(&fine).expect("ink");
        assert_eq!((fine_top, fine_bottom), (top, bottom));
        assert!(fine_left.abs_diff(left * 2) <= 1 && fine_right.abs_diff(right * 2) <= 2);
        for y in top..bottom {
            for x in left..right {
                let column = fine_left + (x - left) * 2;
                let both = (fine.get_pixel(column, y), fine.get_pixel(column + 1, y));
                let one = standard.get_pixel(x, y);
                assert_eq!(both, (one, one), "at {x} {y}");
            }
        }
    }

    fn table(texts: &[&str]) -> Table {
        let mut table = Table::new(1, texts.len());
        for (column, text) in texts.iter().enumerate() {
            table.set_cell_text((0, column), (*text).to_owned());
        }
        table
    }

    fn fitted(table: &Table) -> f64 {
        let size = Document::table_font_size(table, mm(40.0), mm(9.0), &mut TextRenderer::new());
        size.expect("measured").expect("a text").points()
    }

    #[test]
    fn every_cell_takes_the_size_of_the_tightest() {
        let narrow = fitted(&table(&["1", "1"]));
        let long = fitted(&table(&["1", "Port 10 and more"]));

        assert!(long < narrow, "{long} {narrow}");
    }

    #[test]
    fn a_table_without_text_has_no_size_to_fit() {
        let size = Document::table_font_size(
            &Table::new(2, 2),
            mm(40.0),
            mm(9.0),
            &mut TextRenderer::new(),
        );

        assert_eq!(size.expect("measured"), None);
    }

    /// The black dots of the columns in `from..to`, lines apart.
    fn black_in(bitmap: &LabelBitmap, from: u32, to: u32) -> usize {
        (from..to)
            // Inside the border of a box 70 dots high.
            .flat_map(|x| (5..64).map(move |y| (x, y)))
            .filter(|&(x, y)| bitmap.get_pixel(x, y))
            .count()
    }

    #[test]
    fn a_table_prints_its_lines_and_texts() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(frame(0, 0, 200, 70), Content::Table(table(&["AB", ""])));

        let bitmap = render(&document);

        // The border, the line between the two cells and the text of the first.
        assert!(bitmap.get_pixel(0, 35) && bitmap.get_pixel(199, 35));
        assert!((98..=101).any(|x| bitmap.get_pixel(x, 35)));
        assert!(black_in(&bitmap, 4, 95) > 0);
        assert_eq!(black_in(&bitmap, 105, 195), 0);
    }

    #[test]
    fn a_table_is_drawn_at_high_resolution() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(frame(0, 0, 200, 70), Content::Table(table(&["AB", "C"])));

        let fine = document
            .render_high_resolution(&media(), &mut TextRenderer::new())
            .expect("renders");

        assert!(fine.get_pixel(0, 35) && black_in(&fine, 10, 190) > 0);
    }

    #[test]
    fn a_code_hides_what_is_behind_it() {
        let mut document = Document::new(mm(12.0), mm(50.0));
        document.add(frame(0, 0, 70, 70), black_square());
        document.add(
            frame(0, 0, 70, 70),
            Content::Code(Code::new(Symbology::QrCode)),
        );

        let bitmap = render(&document);

        // The blank zone at the corner of the box.
        assert!(!bitmap.get_pixel(1, 1));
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
