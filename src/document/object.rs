//! What a label holds: positioned texts, images, lines and shapes.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{FontSize, Length, Rotation};

/// Identifies an object for as long as its label is open, whatever its order,
/// so that a selection survives reordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct ObjectId(pub(crate) u64);

/// The box of an object before rotation, from the top left of the label as it
/// is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Rect {
    pub(crate) x: Length,
    pub(crate) y: Length,
    pub(crate) width: Length,
    pub(crate) height: Length,
}

impl Rect {
    pub(crate) fn new(x: Length, y: Length, width: Length, height: Length) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub(crate) fn right(&self) -> Length {
        self.x + self.width
    }

    pub(crate) fn bottom(&self) -> Length {
        self.y + self.height
    }

    pub(crate) fn contains(&self, inner: &Self) -> bool {
        inner.x >= self.x
            && inner.y >= self.y
            && inner.right() <= self.right()
            && inner.bottom() <= self.bottom()
    }

    /// The smallest upright box around this one turned about its centre.
    pub(crate) fn rotated(&self, rotation: Rotation) -> Self {
        let (width, height) = match rotation.degrees() {
            // Exact, where trigonometry would be off by a rounding.
            0 | 180 => return *self,
            90 | 270 => (self.height, self.width),
            degrees => {
                let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
                let (width, height) = (self.width.um() as f64, self.height.um() as f64);
                (
                    Length::from_um((width * cos.abs() + height * sin.abs()).round() as i64),
                    Length::from_um((width * sin.abs() + height * cos.abs()).round() as i64),
                )
            }
        };
        Self {
            x: self.x + (self.width - width).half(),
            y: self.y + (self.height - height).half(),
            width,
            height,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Text {
    /// Newlines separate lines.
    pub(crate) content: String,
    /// A font family name. Empty means the system's sans serif.
    pub(crate) font: String,
    /// `None` uses the largest size that fits the box.
    pub(crate) size: Option<FontSize>,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) underline: bool,
    pub(crate) align: Align,
}

/// An image, fitted inside its box without changing its proportions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Image {
    /// The name of the file it came from, shown to the user.
    #[serde(default)]
    pub(crate) name: String,
    /// The source file (PNG, JPEG, SVG...), kept in the label so that it does
    /// not depend on a path on one computer.
    /// Shared, because the label is copied at every change.
    #[serde(with = "shared_base64")]
    pub(crate) data: Arc<Vec<u8>>,
}

mod shared_base64 {
    use std::sync::Arc;

    pub(super) use ptouch_render::base64_bytes::serialize;
    use serde::Deserializer;

    pub(super) fn deserialize<'de, D>(deserializer: D) -> Result<Arc<Vec<u8>>, D::Error>
    where
        D: Deserializer<'de>,
    {
        ptouch_render::base64_bytes::deserialize(deserializer).map(Arc::new)
    }
}

/// How a line or an outline is drawn. Dashes and gaps have fixed lengths.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Pattern {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

/// A straight line: as long as its frame is wide, and as thick as it is high.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Line {
    #[serde(default)]
    pub(crate) pattern: Pattern,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ShapeKind {
    #[default]
    Rectangle,
    Ellipse,
    /// Isosceles, its apex at the top and its base at the bottom of the frame.
    Triangle,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Fill {
    #[default]
    None,
    Black,
    /// Nothing is printed, and what is behind is hidden.
    White,
}

/// A shape filling its frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Shape {
    pub(crate) kind: ShapeKind,
    /// Drawn inside the frame. Zero draws no outline.
    pub(crate) outline: Length,
    #[serde(default)]
    pub(crate) pattern: Pattern,
    #[serde(default)]
    pub(crate) fill: Fill,
}

/// Barcodes, tables and frames become new variants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum Content {
    Text(Text),
    Image(Image),
    Line(Line),
    Shape(Shape),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Object {
    pub(super) id: ObjectId,
    pub(crate) frame: Rect,
    /// About the centre of the frame.
    #[serde(default)]
    pub(crate) rotation: Rotation,
    pub(crate) content: Content,
}

impl Object {
    pub(crate) fn id(&self) -> ObjectId {
        self.id
    }

    /// The area the object covers once rotated.
    pub(crate) fn bounds(&self) -> Rect {
        self.frame.rotated(self.rotation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect::new(
            Length::from_mm(x),
            Length::from_mm(y),
            Length::from_mm(width),
            Length::from_mm(height),
        )
    }

    #[test]
    fn a_quarter_turn_swaps_the_sides_around_the_centre() {
        let turned = rect(10.0, 4.0, 20.0, 4.0).rotated(Rotation::from(90));

        assert_eq!(turned, rect(18.0, -4.0, 4.0, 20.0));
    }

    #[test]
    fn a_half_turn_covers_the_same_area() {
        let frame = rect(1.0, 2.0, 3.0, 4.0);

        assert_eq!(frame.rotated(Rotation::from(180)), frame);
    }

    #[test]
    fn a_slanted_box_covers_more_than_its_sides() {
        let turned = rect(0.0, 0.0, 10.0, 10.0).rotated(Rotation::from(45));

        assert_eq!(turned.width.um(), 14_142);
        assert_eq!(turned.height.um(), 14_142);
        assert_eq!(turned.x.um(), -2_071);
    }

    #[test]
    fn a_box_contains_one_that_touches_its_edges() {
        let outer = rect(0.0, 0.0, 10.0, 5.0);

        assert!(outer.contains(&outer));
        assert!(!outer.contains(&rect(0.001, 0.0, 10.0, 5.0)));
    }
}
