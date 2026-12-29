//! The settings of the whole label. Each change can be undone.

use super::Editor;
use super::commands::fitted;
use crate::document::{Content, Document, Length, Margins, Media, ObjectId, Orientation, Rect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    pub(crate) const ALL: [Self; 4] = [Self::Top, Self::Right, Self::Bottom, Self::Left];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Top => "Top",
            Self::Right => "Right",
            Self::Bottom => "Bottom",
            Self::Left => "Left",
        }
    }

    pub(crate) fn of(self, margins: &Margins) -> Length {
        match self {
            Self::Top => margins.top,
            Self::Right => margins.right,
            Self::Bottom => margins.bottom,
            Self::Left => margins.left,
        }
    }
}

fn ids(document: &Document) -> Vec<ObjectId> {
    document
        .objects()
        .iter()
        .map(|object| object.id())
        .collect()
}

impl Editor {
    /// Design the label for another tape: the margins across it follow its
    /// print area, and the objects stay centred on it.
    pub(crate) fn set_tape(&mut self, media: Media) {
        self.change(None, |document| {
            let shift = (media.width - document.width).half();
            if shift == Length::ZERO {
                return;
            }
            document.width = media.width;
            let vertical = document.orientation == Orientation::Vertical;
            let margins = &mut document.margins;
            if vertical {
                (margins.left, margins.right) = (media.edge(), media.edge());
            } else {
                (margins.top, margins.bottom) = (media.edge(), media.edge());
            }
            for id in ids(document) {
                if let Some(object) = document.object_mut(id) {
                    if vertical {
                        object.frame.x = object.frame.x + shift;
                    } else {
                        object.frame.y = object.frame.y + shift;
                    }
                }
            }
        });
    }

    pub(crate) fn set_length(&mut self, length: Length) {
        self.change(Some((None, "length")), |document| document.length = length);
    }

    pub(crate) fn set_margin(&mut self, side: Side, value: Length) {
        self.change(Some((None, side.name())), |document| {
            let margins = &mut document.margins;
            *match side {
                Side::Top => &mut margins.top,
                Side::Right => &mut margins.right,
                Side::Bottom => &mut margins.bottom,
                Side::Left => &mut margins.left,
            } = value;
        });
    }

    /// Turn the reading direction. The margins stay where they are on the tape,
    /// and the objects keep their relative place, shrunk if they do not fit.
    pub(crate) fn set_orientation(&mut self, orientation: Orientation) {
        self.change(None, |document| {
            if document.orientation == orientation {
                return;
            }
            let (old_width, old_height) = document.size();
            let old = document.margins;
            document.margins = match orientation {
                Orientation::Vertical => Margins {
                    left: old.top,
                    right: old.bottom,
                    bottom: old.left,
                    top: old.right,
                },
                Orientation::Horizontal => Margins {
                    top: old.left,
                    bottom: old.right,
                    left: old.bottom,
                    right: old.top,
                },
            };
            document.orientation = orientation;
            let (width, height) = document.size();
            let margins = document.margins;
            let room = Rect::new(
                margins.left,
                margins.top,
                width - margins.left - margins.right,
                height - margins.top - margins.bottom,
            );
            let moved = |center: Length, from: Length, to: Length| {
                let ratio = center.um() as f64 / from.um().max(1) as f64;
                Length::from_um((to.um() as f64 * ratio).round() as i64)
            };
            for id in ids(document) {
                let Some(object) = document.object_mut(id) else {
                    continue;
                };
                let frame = object.frame;
                let center_x = moved(frame.x + frame.width.half(), old_width, width);
                let center_y = moved(frame.y + frame.height.half(), old_height, height);
                let (new_width, new_height) = match object.content {
                    Content::Image(_) if frame.width > room.width || frame.height > room.height => {
                        let proportions = frame.width.um() as f64 / frame.height.um().max(1) as f64;
                        fitted(proportions, room.width, room.height)
                    }
                    Content::Image(_) => (frame.width, frame.height),
                    Content::Text(_) | Content::Line(_) | Content::Shape(_) | Content::Frame(_) => {
                        (frame.width.min(room.width), frame.height.min(room.height))
                    }
                };
                let inside = |center: Length, side: Length, start: Length, span: Length| {
                    (center - side.half()).min(start + span - side).max(start)
                };
                object.frame = Rect::new(
                    inside(center_x, new_width, room.x, room.width),
                    inside(center_y, new_height, room.y, room.height),
                    new_width,
                    new_height,
                );
            }
        });
    }
}
