//! Physical lengths and rotations.
//!
//! A [`Length`] is a whole number of micrometres. Integers make two objects
//! placed edge to edge compare as equal, which floating point millimetres do
//! not guarantee after a few additions.
//!
//! | From | To micrometres |
//! |---|---|
//! | 1 millimetre | 1000 |
//! | 1 typographic point (1/72 inch) | 25400 / 72 |
//! | 1 printer dot at `dpi` dots per inch | 25400 / `dpi` |
//!
//! Conversions round to the nearest unit.
//!
//! Font sizes are the exception: a [`FontSize`] is a whole number of tenths of a
//! point, because 12 points are not a whole number of micrometres.

use crate::i18n::fl;
use std::ops::{Add, Sub};

use serde::{Deserialize, Serialize};

const MICROMETRES_PER_INCH: f64 = 25_400.0;

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub(crate) struct Length(i64);

impl Length {
    pub(crate) const ZERO: Self = Self(0);

    pub(crate) const fn from_um(micrometres: i64) -> Self {
        Self(micrometres)
    }

    pub(crate) const fn um(self) -> i64 {
        self.0
    }

    /// Not a number becomes zero and infinities saturate, both of which the
    /// validation then rejects.
    pub(crate) fn from_mm(millimetres: f64) -> Self {
        Self((millimetres * 1000.0).round() as i64)
    }

    pub(crate) fn mm(self) -> f64 {
        self.0 as f64 / 1000.0
    }

    pub(crate) fn from_dots(dots: u32, dpi: u16) -> Self {
        Self((f64::from(dots) * MICROMETRES_PER_INCH / f64::from(dpi)).round() as i64)
    }

    pub(crate) fn dots(self, dpi: u16) -> i64 {
        (self.0 as f64 * f64::from(dpi) / MICROMETRES_PER_INCH).round() as i64
    }

    /// To the tenth of a millimetre above, for a size that is at least needed.
    pub(crate) fn rounded_up(self) -> Self {
        Self::from_mm((self.mm() * 10.0).ceil() / 10.0)
    }

    /// To the nearest tenth of a millimetre, for showing to the user.
    pub(crate) fn rounded(self) -> Self {
        Self::from_mm((self.mm() * 10.0).round() / 10.0)
    }

    pub(crate) fn half(self) -> Self {
        Self(self.0 / 2)
    }
}

// Saturating, because a loaded file may hold any integer and a wrapped value
// would pass for a valid position.
impl Add for Length {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

impl Sub for Length {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }
}

/// Millimetres without trailing zeros, for messages and the interface.
impl std::fmt::Display for Length {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // French writes "3,5 mm".
        let number = self
            .mm()
            .to_string()
            .replace('.', &fl!("decimal-separator"));
        write!(f, "{number} mm")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct FontSize(u32);

impl FontSize {
    pub(crate) fn from_points(points: f64) -> Self {
        // A negative or non-numeric size becomes zero, which validation rejects.
        Self((points * 10.0).round() as u32)
    }

    pub(crate) fn points(self) -> f64 {
        f64::from(self.0) / 10.0
    }
}

/// Clockwise degrees, always in `0..360`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "i32", into = "i32")]
pub(crate) struct Rotation(u16);

impl Rotation {
    pub(crate) fn degrees(self) -> u16 {
        self.0
    }
}

impl From<i32> for Rotation {
    fn from(degrees: i32) -> Self {
        // In `0..360`, so it fits.
        Self(degrees.rem_euclid(360) as u16)
    }
}

impl From<Rotation> for i32 {
    fn from(rotation: Rotation) -> Self {
        i32::from(rotation.0)
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[test]
    fn a_millimetre_is_a_thousand_micrometres() {
        assert_eq!(Length::from_mm(12.5).um(), 12_500);
        assert_eq!(Length::from_um(12_500).mm(), 12.5);
    }

    #[rstest]
    #[case(12.0)]
    #[case(10.5)]
    #[case(0.1)]
    fn a_font_size_is_read_back_exactly(#[case] points: f64) {
        assert_eq!(FontSize::from_points(points).points(), points);
    }

    #[rstest]
    #[case::one_inch(180, 25_400)]
    #[case::the_print_area_of_12_mm_tape(76, 10_724)]
    fn printer_dots_convert_at_180_dpi(#[case] dots: u32, #[case] um: i64) {
        assert_eq!(Length::from_dots(dots, 180).um(), um);
        assert_eq!(Length::from_um(um).dots(180), i64::from(dots));
    }

    #[rstest]
    #[case(10_724, "10.7 mm")]
    #[case(638, "0.6 mm")]
    #[case(-2_071, "-2.1 mm")]
    fn a_length_is_shown_to_the_tenth(#[case] um: i64, #[case] shown: &str) {
        assert_eq!(Length::from_um(um).rounded().to_string(), shown);
    }

    #[test]
    fn an_extreme_length_does_not_wrap_around() {
        let huge = Length::from_um(i64::MAX);

        assert_eq!(huge + huge, huge);
        assert_eq!(Length::from_um(i64::MIN) - huge, Length::from_um(i64::MIN));
    }

    #[rstest]
    #[case(90, 90)]
    #[case(360, 0)]
    #[case(-90, 270)]
    #[case(725, 5)]
    fn a_rotation_stays_within_one_turn(#[case] given: i32, #[case] degrees: u16) {
        assert_eq!(Rotation::from(given).degrees(), degrees);
    }
}
