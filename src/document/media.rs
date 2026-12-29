//! The tape a label is printed on. It constrains a label without being part of
//! it: the same label can be checked against another tape or printer.

use super::Length;

/// The print head resolution of the PT-E560BT and most P-touch models.
const DEFAULT_DPI: u16 = 180;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Media {
    /// The width of the tape itself.
    pub(crate) width: Length,
    /// How much of the width the print head reaches, centred on the tape.
    pub(crate) printable_dots: u32,
    pub(crate) dpi: u16,
}

impl Media {
    /// A TZe tape, by the width a printer reports for it, or `None` when that
    /// width does not exist.
    pub(crate) fn tze(reported_mm: u8) -> Option<Self> {
        let tape = ptouch_core::tape::find_tape(reported_mm, DEFAULT_DPI)?;
        Some(Self {
            // Printers report 3.5 mm tape as 4.
            width: match reported_mm {
                4 => Length::from_um(3_500),
                mm => Length::from_mm(f64::from(mm)),
            },
            printable_dots: u32::from(tape.pixels),
            dpi: DEFAULT_DPI,
        })
    }

    /// A TZe tape in a printer that says how far it reaches on it.
    pub(crate) fn in_printer(reported_mm: u8, printable_dots: u32, dpi: u16) -> Option<Self> {
        let tape = Self::tze(reported_mm).filter(|_| printable_dots > 0)?;
        Some(Self {
            printable_dots,
            dpi,
            ..tape
        })
    }

    /// Every TZe tape, narrowest first.
    pub(crate) fn all() -> Vec<Self> {
        ptouch_core::tape::supported_tapes(DEFAULT_DPI)
            .iter()
            .filter_map(|tape| Self::tze(tape.width_mm))
            .collect()
    }

    /// The TZe tape a label of this width is designed for.
    pub(crate) fn for_width(width: Length) -> Option<Self> {
        // 3.5 mm rounds to the 4 that printers report.
        u8::try_from((width.um() + 500) / 1_000)
            .ok()
            .and_then(Self::tze)
            .filter(|media| media.width == width)
    }

    pub(crate) fn printable(&self) -> Length {
        Length::from_dots(self.printable_dots, self.dpi)
    }

    /// The unprinted band along each edge of the tape.
    pub(crate) fn edge(&self) -> Length {
        (self.width - self.printable()).half()
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case(4, 3_500, 24)]
    #[case(12, 12_000, 76)]
    #[case(24, 24_000, 128)]
    fn a_tape_has_a_width_and_a_narrower_print_area(
        #[case] reported: u8,
        #[case] width: i64,
        #[case] dots: u32,
    ) {
        let media = Media::tze(reported).expect("a known tape");

        assert_eq!(media.width.um(), width);
        assert_eq!(media.printable_dots, dots);
        assert!(media.edge() > Length::ZERO);
    }

    #[rstest]
    #[case(3_500, true)]
    #[case(12_000, true)]
    #[case(11_600, false)]
    #[case(-1, false)]
    fn a_tape_is_found_by_its_exact_width(#[case] um: i64, #[case] found: bool) {
        assert_eq!(Media::for_width(Length::from_um(um)).is_some(), found);
    }

    #[test]
    fn every_tape_is_found_again_by_its_width() {
        let all = Media::all();

        assert!(all.len() >= 6);
        for media in all {
            assert_eq!(Media::for_width(media.width), Some(media));
        }
    }

    #[test]
    fn an_unknown_width_is_not_a_tape() {
        assert_eq!(Media::tze(15), None);
    }
}
