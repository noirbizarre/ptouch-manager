//! Where the label is on screen. Drawing and pointer handling both go through
//! [`View`], so that what is clicked is what is seen. Zoom lives here and never
//! changes the geometry of the label.

use crate::document::Length;

/// The room kept around the label for its dimensions and the selection handles.
pub(crate) const PADDING: f64 = 48.0;

/// Screen pixels per millimetre.
const MIN_SCALE: f64 = 1.0;
const MAX_SCALE: f64 = 200.0;
const ZOOM_STEP: f64 = 1.25;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) enum Zoom {
    /// The whole label, as large as the canvas allows.
    #[default]
    Fit,
    /// Screen pixels per millimetre.
    Scale(f64),
}

impl Zoom {
    /// One step closer (`steps` above zero) or farther, from the scale in use.
    pub(crate) fn stepped(current: f64, steps: f64) -> Self {
        Self::Scale((current * ZOOM_STEP.powf(steps)).clamp(MIN_SCALE, MAX_SCALE))
    }
}

/// A position on screen, in pixels from the top left of the canvas.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Point {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct View {
    /// Screen pixels per millimetre.
    pub(crate) scale: f64,
    /// Where the top left of the label is.
    pub(crate) origin: Point,
}

impl View {
    /// Centre a label of `size` in a canvas of `width` by `height` pixels.
    pub(crate) fn new(zoom: Zoom, size: (Length, Length), width: f64, height: f64) -> Self {
        let (label_width, label_height) = (size.0.mm().max(0.001), size.1.mm().max(0.001));
        let scale = match zoom {
            Zoom::Scale(scale) => scale,
            Zoom::Fit => ((width - 2.0 * PADDING) / label_width)
                .min((height - 2.0 * PADDING) / label_height)
                .clamp(MIN_SCALE, MAX_SCALE),
        };
        Self {
            scale,
            origin: Point {
                // Whole pixels keep the edges sharp.
                x: ((width - label_width * scale) / 2.0).round(),
                y: ((height - label_height * scale) / 2.0).round(),
            },
        }
    }

    pub(crate) fn pixels(&self, length: Length) -> f64 {
        length.mm() * self.scale
    }

    pub(crate) fn length(&self, pixels: f64) -> Length {
        Length::from_mm(pixels / self.scale)
    }

    pub(crate) fn to_screen(self, x: Length, y: Length) -> Point {
        Point {
            x: self.origin.x + self.pixels(x),
            y: self.origin.y + self.pixels(y),
        }
    }

    /// The label position under a screen position.
    pub(crate) fn to_label(self, point: Point) -> (Length, Length) {
        (
            self.length(point.x - self.origin.x),
            self.length(point.y - self.origin.y),
        )
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn mm(value: f64) -> Length {
        Length::from_mm(value)
    }

    #[rstest]
    #[case::limited_by_the_width(596.0, 600.0, 10.0)]
    #[case::limited_by_the_height(2000.0, 216.0, 10.0)]
    fn fitting_shows_the_whole_label_centred(
        #[case] width: f64,
        #[case] height: f64,
        #[case] scale: f64,
    ) {
        let view = View::new(Zoom::Fit, (mm(50.0), mm(12.0)), width, height);

        assert_eq!(view.scale, scale);
        assert_eq!(view.origin.x, (width - 500.0) / 2.0);
        assert_eq!(view.origin.y, (height - 120.0) / 2.0);
    }

    #[test]
    fn a_canvas_without_room_still_has_a_usable_scale() {
        let view = View::new(Zoom::Fit, (mm(50.0), mm(12.0)), 0.0, 0.0);

        assert_eq!(view.scale, MIN_SCALE);
    }

    #[test]
    fn screen_and_label_positions_convert_both_ways() {
        let view = View::new(Zoom::Scale(8.0), (mm(50.0), mm(12.0)), 640.0, 480.0);

        let point = view.to_screen(mm(12.5), mm(3.0));

        assert_eq!(view.to_label(point), (mm(12.5), mm(3.0)));
    }

    #[test]
    fn zooming_steps_are_reversible_and_bounded() {
        let Zoom::Scale(closer) = Zoom::stepped(8.0, 1.0) else {
            panic!("a scale");
        };
        assert_eq!(closer, 10.0);
        assert_eq!(Zoom::stepped(closer, -1.0), Zoom::Scale(8.0));
        assert_eq!(Zoom::stepped(MAX_SCALE, 1.0), Zoom::Scale(MAX_SCALE));
        assert_eq!(Zoom::stepped(MIN_SCALE, -1.0), Zoom::Scale(MIN_SCALE));
    }
}
