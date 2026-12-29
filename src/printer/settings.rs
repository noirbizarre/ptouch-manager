//! How a job can be finished, according to the printer and its tape.

/// What the cutter does between the copies of a job. The last copy is always
/// cut off, except with [`Cut::None`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cut {
    /// Through the label but not its backing: the copies stay together.
    Half,
    /// Each copy comes out alone.
    Full,
    /// One strip, with nothing between the copies.
    Strip,
    /// No cut at all, for tapes to cut with scissors.
    None,
}

/// Whether a printer can do something.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Support {
    /// This model cannot: there is nothing to offer.
    #[default]
    Unsupported,
    /// This model can, but not with the tape in it.
    Unavailable,
    Available,
}

/// What differs between printers and tapes. Full cuts and strips do not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Abilities {
    pub(crate) half_cut: Support,
    pub(crate) no_cut: bool,
    pub(crate) high_resolution: Support,
}

impl Abilities {
    /// The cuts that can be chosen, the preferred one first.
    pub(crate) fn cuts(self) -> Vec<Cut> {
        [
            (Cut::Half, self.half_cut == Support::Available),
            (Cut::Full, true),
            (Cut::Strip, true),
            (Cut::None, self.no_cut),
        ]
        .into_iter()
        .filter_map(|(cut, offered)| offered.then_some(cut))
        .collect()
    }

    /// The preferred cut among those that can be chosen.
    pub(crate) fn cut(self, preferred: Option<Cut>) -> Cut {
        let cuts = self.cuts();
        preferred
            .filter(|cut| cuts.contains(cut))
            // Never empty: a full cut is always possible.
            .unwrap_or(cuts[0])
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn with(half_cut: Support) -> Abilities {
        Abilities {
            half_cut,
            ..Abilities::default()
        }
    }

    #[rstest]
    #[case::half_cuts_save_tape(Support::Available, None, Cut::Half)]
    #[case::a_choice_is_kept(Support::Available, Some(Cut::Strip), Cut::Strip)]
    #[case::the_tape_refuses_half_cuts(Support::Unavailable, Some(Cut::Half), Cut::Full)]
    #[case::the_model_has_none(Support::Unsupported, None, Cut::Full)]
    fn the_cut_is_one_the_printer_can_do(
        #[case] half_cut: Support,
        #[case] preferred: Option<Cut>,
        #[case] expected: Cut,
    ) {
        assert_eq!(with(half_cut).cut(preferred), expected);
    }

    #[test]
    fn not_cutting_is_offered_only_where_it_can_be_asked() {
        assert!(!Abilities::default().cuts().contains(&Cut::None));
        let able = Abilities {
            no_cut: true,
            ..Abilities::default()
        };
        assert!(able.cuts().contains(&Cut::None));
    }
}
