//! Barcodes and two-dimensional codes: what each type accepts, how many modules
//! it takes and its dots, as `ptouch-render` draws them.

use std::cell::RefCell;

use ptouch_render::barcode::{BarcodeSpec, BarcodeSymbology, QrEccLevel};
use ptouch_render::bitmap::LabelBitmap;
use ptouch_render::frame::FrameFill;
use ptouch_render::text::TextRenderer;

use super::{Code, Correction, Symbology};

/// The blank modules the engine keeps on each side of a linear code.
const LINEAR_QUIET: u32 = 8;
/// No code this wide fits a label.
const WIDEST: u32 = 65_536;

thread_local! {
    /// The engine asks for a text renderer even to draw bars alone, and making
    /// one is slow.
    static PROBE: RefCell<Option<TextRenderer>> = const { RefCell::new(None) };
}

impl Symbology {
    /// In the order they are offered.
    pub(crate) const ALL: [Self; 10] = [
        Self::QrCode,
        Self::DataMatrix,
        Self::Code128,
        Self::Code39,
        Self::Code93,
        Self::Ean13,
        Self::Ean8,
        Self::UpcA,
        Self::Itf,
        Self::Codabar,
    ];

    /// Made of squares, rather than of bars.
    pub(crate) fn two_dimensional(self) -> bool {
        matches!(self, Self::QrCode | Self::DataMatrix)
    }

    /// A content that the type accepts, short enough to be read on a label.
    pub(crate) fn sample(self) -> &'static str {
        match self {
            Self::QrCode | Self::DataMatrix => "P-Touch",
            Self::Code128 => "123456",
            Self::Code39 | Self::Code93 => "PTOUCH",
            Self::Ean13 => "4977766700016",
            Self::Ean8 => "12345670",
            Self::UpcA => "012345678905",
            Self::Itf => "12345678",
            Self::Codabar => "A123456A",
        }
    }

    /// What the content may be, for the user whose content was refused.
    pub(crate) fn accepted(self) -> &'static str {
        match self {
            Self::QrCode => "Shorten the content, or lower the error correction.",
            Self::DataMatrix => "Shorten the content.",
            Self::Code128 => "Code 128 takes unaccented letters, digits and punctuation.",
            Self::Code39 => "Code 39 takes letters, digits, spaces and - . $ / + %.",
            Self::Code93 => "Code 93 takes letters, digits, spaces and - . $ / + %.",
            Self::Ean13 => "EAN-13 takes 12 digits, or 13 with the right check digit.",
            Self::Ean8 => "EAN-8 takes 7 digits, or 8 with the right check digit.",
            Self::UpcA => "UPC-A takes 11 digits, or 12 with the right check digit.",
            Self::Itf => "ITF takes digits only.",
            Self::Codabar => "Codabar takes digits and - $ : / . + between A, B, C or D.",
        }
    }

    /// The blank modules the engine keeps around a code when asked, and when
    /// there is room.
    fn quiet(self) -> u32 {
        match self {
            Self::QrCode => 4,
            Self::DataMatrix => 1,
            _ => LINEAR_QUIET,
        }
    }

    fn engine(self) -> BarcodeSymbology {
        match self {
            Self::QrCode => BarcodeSymbology::QrCode,
            Self::DataMatrix => BarcodeSymbology::DataMatrix,
            Self::Code128 => BarcodeSymbology::Code128,
            Self::Code39 => BarcodeSymbology::Code39,
            Self::Code93 => BarcodeSymbology::Code93,
            Self::Ean13 => BarcodeSymbology::Ean13,
            Self::Ean8 => BarcodeSymbology::Ean8,
            Self::UpcA => BarcodeSymbology::UpcA,
            Self::Itf => BarcodeSymbology::Itf,
            Self::Codabar => BarcodeSymbology::Codabar,
        }
    }
}

impl Code {
    pub(crate) fn new(symbology: Symbology) -> Self {
        Self {
            symbology,
            data: symbology.sample().into(),
            quiet_zone: true,
            caption: true,
            check_digit: false,
            bearer_bars: false,
            correction: Correction::default(),
        }
    }

    fn spec(&self) -> BarcodeSpec {
        BarcodeSpec {
            symbology: self.symbology.engine(),
            data: self.data.clone(),
            human_readable: self.caption && !self.symbology.two_dimensional(),
            quiet_zone: self.quiet_zone,
            check_digit: self.check_digit,
            bearer_bar: self.bearer_bars,
            ecc_level: match self.correction {
                Correction::Low => QrEccLevel::Low,
                Correction::Medium => QrEccLevel::Medium,
                Correction::Quartile => QrEccLevel::Quartile,
                Correction::High => QrEccLevel::High,
            },
            fill: FrameFill::Paper,
        }
    }

    /// The dots of the code in a box of `width` by `height`. The blank around it
    /// is part of it.
    pub(super) fn dots(
        &self,
        width: u32,
        height: u32,
        renderer: &mut TextRenderer,
    ) -> Result<LabelBitmap, ptouch_render::RenderError> {
        Ok(self.spec().raster(width, height, 180, "", renderer)?.ink)
    }

    /// Whether the content can be encoded, and then the modules across and down,
    /// without the blank around them. A linear code has no height of its own.
    pub(crate) fn modules(&self) -> Option<(u32, Option<u32>)> {
        let mut spec = self.spec();
        if spec.validate().is_err() {
            return None;
        }
        // Only the size is wanted: the cheapest drawing that succeeds tells it.
        spec.quiet_zone = false;
        spec.human_readable = false;
        spec.bearer_bar = false;
        spec.fill = FrameFill::None;
        PROBE.with_borrow_mut(|renderer| {
            let renderer = renderer.get_or_insert_with(TextRenderer::new);
            let mut fits = |width, height| spec.raster(width, height, 180, "", renderer).is_ok();
            if self.symbology.two_dimensional() {
                // Larger than the largest symbol of either type.
                let large = 256;
                let across = smallest(large, |width| fits(width, large))?;
                let down = smallest(large, |height| fits(large, height))?;
                Some((across, Some(down)))
            } else {
                Some((smallest(WIDEST, |width| fits(width, 1))?, None))
            }
        })
    }

    /// The blank modules wanted on each side.
    fn quiet(&self) -> u32 {
        if self.quiet_zone {
            self.symbology.quiet()
        } else {
            0
        }
    }

    /// The dots of one module in a box, with all the blank wanted around the code.
    /// `None` when the box cannot hold the code at all.
    pub(crate) fn module_dots(&self, width: u32, height: u32) -> Option<u32> {
        let (across, down) = self.modules()?;
        if width < across || down.is_some_and(|down| height < down) {
            return None;
        }
        let quiet = 2 * self.quiet();
        let scale = width / (across + quiet);
        Some(down.map_or(scale, |down| scale.min(height / (down + quiet))))
    }

    /// The smallest box, in dots, where each module takes `scale` dots. A linear
    /// code is as high as the user likes.
    pub(crate) fn box_for(&self, scale: u32) -> Option<(u32, Option<u32>)> {
        let (across, down) = self.modules()?;
        let quiet = 2 * self.quiet();
        let times = |modules: u32| (modules + quiet) * scale;
        Some((times(across), down.map(times)))
    }
}

/// The smallest value up to `limit` for which `fits` holds, which it then does
/// for every larger one.
fn smallest(limit: u32, mut fits: impl FnMut(u32) -> bool) -> Option<u32> {
    if !fits(limit) {
        return None;
    }
    let (mut low, mut high) = (1, limit);
    while low < high {
        let middle = low + (high - low) / 2;
        if fits(middle) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    Some(low)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[test]
    fn every_type_accepts_its_sample() {
        for symbology in Symbology::ALL {
            assert!(Code::new(symbology).modules().is_some(), "{symbology:?}");
        }
    }

    #[rstest]
    #[case::letters_in_digits(Symbology::Ean13, "PTOUCH")]
    #[case::a_wrong_check_digit(Symbology::Ean13, "4977766700019")]
    #[case::too_few_digits(Symbology::Ean8, "12")]
    #[case::accents(Symbology::Code128, "été")]
    #[case::nothing(Symbology::QrCode, "")]
    fn a_content_that_does_not_suit_its_type_has_no_size(
        #[case] symbology: Symbology,
        #[case] data: &str,
    ) {
        let code = Code {
            data: data.into(),
            ..Code::new(symbology)
        };

        assert_eq!(code.modules(), None);
    }

    #[test]
    fn the_modules_of_a_code_are_counted() {
        // The smallest QR code is 21 modules a side.
        assert_eq!(Code::new(Symbology::QrCode).modules(), Some((21, Some(21))));
        // Three guards, and seven modules for each of twelve digits.
        assert_eq!(Code::new(Symbology::Ean13).modules(), Some((95, None)));
    }

    #[rstest]
    #[case::qr(Symbology::QrCode)]
    #[case::bars(Symbology::Code128)]
    fn without_its_blank_zone_a_code_is_larger(#[case] symbology: Symbology) {
        let kept = Code::new(symbology);
        let removed = Code {
            quiet_zone: false,
            ..kept.clone()
        };
        let mut renderer = TextRenderer::new();
        // The columns between the first and the last black dot.
        let mut span = |code: &Code| {
            let dots = code.dots(210, 70, &mut renderer).expect("drawn");
            let black: Vec<_> = (0..210)
                .filter(|x| (0..70).any(|y| dots.get_pixel(*x, y)))
                .collect();
            black[black.len() - 1] - black[0]
        };

        assert!(span(&removed) > span(&kept));
        assert!(removed.module_dots(210, 70) > kept.module_dots(210, 70));
    }

    #[rstest]
    #[case::with_room(58, 58, Some(2))]
    #[case::short_of_the_blank(30, 30, Some(1))]
    #[case::only_the_code(21, 21, Some(0))]
    #[case::too_small(20, 58, None)]
    fn the_dots_of_a_module_depend_on_the_box(
        #[case] width: u32,
        #[case] height: u32,
        #[case] expected: Option<u32>,
    ) {
        let code = Code::new(Symbology::QrCode);

        assert_eq!(code.module_dots(width, height), expected);
    }
}
