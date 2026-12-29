//! What is under the pointer, and how dragging it changes an object.

use super::view::{Point, View};
use crate::document::{Length, Object, ObjectId, Rect, Rotation};

/// How far from the centre of a handle the pointer still takes it, in pixels.
const HANDLE_REACH: f64 = 8.0;
/// How far outside an object the pointer still takes it, so that a thin one can
/// be clicked.
const OBJECT_REACH: f64 = 3.0;
/// Positions and sizes set with the pointer fall on tenths of a millimetre.
const SNAP: i64 = 100;
/// Resizing does not go below this.
const MIN_SIZE: Length = Length::from_um(1_000);

/// One of the eight handles: which side of each axis of the object it is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Handle {
    /// -1 is the left side, 1 the right side and 0 neither.
    pub(crate) x: i8,
    /// -1 is the top, 1 the bottom and 0 neither.
    pub(crate) y: i8,
}

impl Handle {
    pub(crate) const ALL: [Self; 8] = [
        Self { x: -1, y: -1 },
        Self { x: 0, y: -1 },
        Self { x: 1, y: -1 },
        Self { x: -1, y: 0 },
        Self { x: 1, y: 0 },
        Self { x: -1, y: 1 },
        Self { x: 0, y: 1 },
        Self { x: 1, y: 1 },
    ];
}

/// The unit vectors along the width and the height of a turned object.
fn axes(rotation: Rotation) -> ((f64, f64), (f64, f64)) {
    let (sin, cos) = f64::from(rotation.degrees()).to_radians().sin_cos();
    ((cos, sin), (-sin, cos))
}

fn center(view: View, frame: Rect) -> Point {
    view.to_screen(frame.x + frame.width.half(), frame.y + frame.height.half())
}

/// Where a handle of an object is on screen.
pub(crate) fn handle_position(view: View, object: &Object, handle: Handle) -> Point {
    let center = center(view, object.frame);
    let (u, v) = axes(object.rotation);
    let across = view.pixels(object.frame.width) / 2.0 * f64::from(handle.x);
    let down = view.pixels(object.frame.height) / 2.0 * f64::from(handle.y);
    Point {
        x: center.x + u.0 * across + v.0 * down,
        y: center.y + u.1 * across + v.1 * down,
    }
}

pub(crate) fn handle_at(view: View, object: &Object, point: Point) -> Option<Handle> {
    let distance = |handle: &Handle| {
        let at = handle_position(view, object, *handle);
        (at.x - point.x).hypot(at.y - point.y)
    };
    // The nearest, because the handles of a small object overlap.
    Handle::ALL
        .into_iter()
        .filter(|handle| distance(handle) <= HANDLE_REACH)
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

/// The frontmost object under a screen position.
pub(crate) fn object_at(view: View, objects: &[Object], point: Point) -> Option<ObjectId> {
    objects
        .iter()
        .rev()
        .find(|object| {
            let center = center(view, object.frame);
            let (u, v) = axes(object.rotation);
            let (dx, dy) = (point.x - center.x, point.y - center.y);
            // The pointer, seen from the upright object.
            let across = dx * u.0 + dy * u.1;
            let down = dx * v.0 + dy * v.1;
            across.abs() <= view.pixels(object.frame.width) / 2.0 + OBJECT_REACH
                && down.abs() <= view.pixels(object.frame.height) / 2.0 + OBJECT_REACH
        })
        .map(Object::id)
}

fn snap(length: Length) -> Length {
    Length::from_um((length.um() + SNAP / 2).div_euclid(SNAP) * SNAP)
}

/// `start` moved by a distance.
pub(crate) fn moved(start: Rect, dx: Length, dy: Length) -> Rect {
    Rect {
        x: snap(start.x + dx),
        y: snap(start.y + dy),
        ..start
    }
}

/// `start` with `handle` dragged by a distance, the opposite side staying where
/// it is, even when the object is turned. `proportional` keeps the ratio of
/// width to height, as images need.
pub(crate) fn resized(
    start: Rect,
    rotation: Rotation,
    handle: Handle,
    dx: Length,
    dy: Length,
    proportional: bool,
) -> Rect {
    let (u, v) = axes(rotation);
    let (dx, dy) = (dx.um() as f64, dy.um() as f64);
    let size = |from: Length, side: i8, pointer: f64| {
        if side == 0 {
            return from;
        }
        let asked = from + Length::from_um((pointer * f64::from(side)).round() as i64);
        // An object already smaller than the minimum is not forced to grow.
        snap(asked).max(MIN_SIZE.min(from))
    };
    let mut width = size(start.width, handle.x, dx * u.0 + dy * u.1);
    let mut height = size(start.height, handle.y, dx * v.0 + dy * v.1);
    if proportional {
        let change = |to: Length, from: Length| to.um() as f64 / from.um().max(1) as f64;
        let (across, down) = (change(width, start.width), change(height, start.height));
        // A corner follows whichever direction the pointer went farthest in.
        let factor = match (handle.x, handle.y) {
            (_, 0) => across,
            (0, _) => down,
            _ if (across - 1.0).abs() > (down - 1.0).abs() => across,
            _ => down,
        };
        (width, height) = scaled(start, factor);
    }
    anchored(start, rotation, (handle.x, handle.y), width, height)
}

/// The size of `start` times `factor`, neither side below the minimum.
fn scaled(start: Rect, factor: f64) -> (Length, Length) {
    let smallest = |side: Length| MIN_SIZE.min(side).um() as f64 / side.um().max(1) as f64;
    let factor = factor
        .max(smallest(start.width))
        .max(smallest(start.height));
    let times = |side: Length| Length::from_um((side.um() as f64 * factor).round() as i64);
    (times(start.width), times(start.height))
}

/// `start` made larger or smaller by exact amounts, for the keyboard, its left
/// and top sides staying where they are.
pub(crate) fn grown(
    start: Rect,
    rotation: Rotation,
    width: Length,
    height: Length,
    proportional: bool,
) -> Rect {
    let size = |from: Length, by: Length| (from + by).max(MIN_SIZE.min(from));
    let (mut new_width, mut new_height) = (size(start.width, width), size(start.height, height));
    if proportional {
        let (to, from) = if width == Length::ZERO {
            (new_height, start.height)
        } else {
            (new_width, start.width)
        };
        (new_width, new_height) = scaled(start, to.um() as f64 / from.um().max(1) as f64);
    }
    anchored(start, rotation, (1, 1), new_width, new_height)
}

/// `start` at another size, growing toward `side`. Rotation is about the centre,
/// which therefore has to move by half of what the size gained, along the axes
/// of the object.
fn anchored(
    start: Rect,
    rotation: Rotation,
    side: (i8, i8),
    width: Length,
    height: Length,
) -> Rect {
    let (u, v) = axes(rotation);
    let across = (width - start.width).um() as f64 / 2.0 * f64::from(side.0);
    let down = (height - start.height).um() as f64 / 2.0 * f64::from(side.1);
    let center_x =
        (start.x.um() as f64 + start.width.um() as f64 / 2.0) + u.0 * across + v.0 * down;
    let center_y =
        (start.y.um() as f64 + start.height.um() as f64 / 2.0) + u.1 * across + v.1 * down;
    Rect {
        x: Length::from_um((center_x - width.um() as f64 / 2.0).round() as i64),
        y: Length::from_um((center_y - height.um() as f64 / 2.0).round() as i64),
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::document::{Content, Document, Text};

    fn mm(value: f64) -> Length {
        Length::from_mm(value)
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect::new(mm(x), mm(y), mm(width), mm(height))
    }

    /// A label with its top left at the origin, at 10 pixels per millimetre.
    fn view() -> View {
        View {
            scale: 10.0,
            origin: Point::default(),
        }
    }

    fn label(frames: &[(Rect, i32)]) -> Document {
        let mut document = Document::new(mm(12.0), mm(50.0));
        for (frame, degrees) in frames {
            let id = document.add(*frame, Content::Text(Text::default()));
            document.object_mut(id).expect("added").rotation = Rotation::from(*degrees);
        }
        document
    }

    fn at(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn the_frontmost_object_is_taken() {
        let document = label(&[
            (rect(0.0, 0.0, 10.0, 10.0), 0),
            (rect(5.0, 0.0, 10.0, 10.0), 0),
        ]);
        let ids: Vec<_> = document.objects().iter().map(Object::id).collect();

        let pick = |point| object_at(view(), document.objects(), point);

        assert_eq!(pick(at(70.0, 50.0)), Some(ids[1]));
        assert_eq!(pick(at(20.0, 50.0)), Some(ids[0]));
        assert_eq!(pick(at(300.0, 50.0)), None);
    }

    #[test]
    fn a_turned_object_is_taken_where_it_is_drawn() {
        // 10 × 2 mm turned upright, around (10, 6).
        let document = label(&[(rect(5.0, 5.0, 10.0, 2.0), 90)]);

        let pick = |point| object_at(view(), document.objects(), point);

        assert!(pick(at(100.0, 15.0)).is_some());
        assert!(pick(at(55.0, 60.0)).is_none());
    }

    #[rstest]
    #[case::upright(0, at(150.0, 70.0))]
    #[case::quarter_turn(90, at(90.0, 110.0))]
    fn handles_turn_with_their_object(#[case] degrees: i32, #[case] expected: Point) {
        let document = label(&[(rect(5.0, 5.0, 10.0, 2.0), degrees)]);
        let object = &document.objects()[0];
        let corner = Handle { x: 1, y: 1 };

        let position = handle_position(view(), object, corner);

        assert!((position.x - expected.x).abs() < 1e-9, "{position:?}");
        assert!((position.y - expected.y).abs() < 1e-9, "{position:?}");
        assert_eq!(handle_at(view(), object, position), Some(corner));
    }

    #[test]
    fn no_handle_is_taken_away_from_them() {
        let document = label(&[(rect(5.0, 5.0, 10.0, 2.0), 0)]);

        assert_eq!(
            handle_at(view(), &document.objects()[0], at(100.0, 60.0)),
            None
        );
    }

    #[test]
    fn moving_snaps_to_tenths_of_a_millimetre() {
        let frame = moved(rect(1.0, 1.0, 5.0, 2.0), mm(0.26), mm(-0.04));

        assert_eq!(frame, rect(1.3, 1.0, 5.0, 2.0));
    }

    #[rstest]
    #[case::bottom_right(Handle { x: 1, y: 1 }, rect(10.0, 10.0, 12.0, 7.0))]
    #[case::top_left(Handle { x: -1, y: -1 }, rect(12.0, 12.0, 8.0, 3.0))]
    #[case::right_side_only(Handle { x: 1, y: 0 }, rect(10.0, 10.0, 12.0, 5.0))]
    #[case::top_only(Handle { x: 0, y: -1 }, rect(10.0, 12.0, 10.0, 3.0))]
    fn a_handle_moves_its_sides_and_leaves_the_others(
        #[case] handle: Handle,
        #[case] expected: Rect,
    ) {
        let start = rect(10.0, 10.0, 10.0, 5.0);

        let frame = resized(start, Rotation::from(0), handle, mm(2.0), mm(2.0), false);

        assert_eq!(frame, expected);
    }

    #[test]
    fn a_turned_object_grows_along_its_own_axes() {
        let start = rect(10.0, 10.0, 10.0, 4.0);
        let right = Handle { x: 1, y: 0 };

        // Turned a quarter, its width points down.
        let frame = resized(start, Rotation::from(90), right, mm(0.0), mm(2.0), false);

        assert_eq!(frame.width, mm(12.0));
        // The opposite side, at the top once turned, has not moved.
        let top = |frame: Rect| frame.rotated(Rotation::from(90)).y;
        assert_eq!(top(frame), top(start));
    }

    #[rstest]
    #[case::the_corner_pulled_across(Handle { x: 1, y: 1 }, 10.0, 0.0, rect(10.0, 10.0, 20.0, 10.0))]
    #[case::the_corner_pulled_down(Handle { x: 1, y: 1 }, 0.0, 5.0, rect(10.0, 10.0, 20.0, 10.0))]
    #[case::a_side(Handle { x: 1, y: 0 }, -5.0, 3.0, rect(10.0, 11.25, 5.0, 2.5))]
    fn a_proportional_resize_keeps_the_ratio(
        #[case] handle: Handle,
        #[case] dx: f64,
        #[case] dy: f64,
        #[case] expected: Rect,
    ) {
        let start = rect(10.0, 10.0, 10.0, 5.0);

        let frame = resized(start, Rotation::from(0), handle, mm(dx), mm(dy), true);

        assert_eq!(frame, expected);
    }

    #[test]
    fn a_proportional_resize_stops_before_a_side_vanishes() {
        let start = rect(0.0, 0.0, 10.0, 5.0);
        let corner = Handle { x: 1, y: 1 };

        let frame = resized(start, Rotation::from(0), corner, mm(-50.0), mm(-50.0), true);

        assert_eq!(frame, rect(0.0, 0.0, 2.0, 1.0));
    }

    #[test]
    fn resizing_stops_at_a_minimum_size() {
        let start = rect(10.0, 10.0, 10.0, 5.0);
        let corner = Handle { x: 1, y: 1 };

        let frame = resized(
            start,
            Rotation::from(0),
            corner,
            mm(-50.0),
            mm(-50.0),
            false,
        );

        assert_eq!(frame, rect(10.0, 10.0, 1.0, 1.0));
    }
}
