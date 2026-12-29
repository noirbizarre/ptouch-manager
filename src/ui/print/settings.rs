//! The settings of a job. They offer what the printer can do, and keep the
//! choices of the user until the application closes, except the copies.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;

use crate::printer::{Abilities, Cut, Support};

const MAX_COPIES: u8 = 99;

/// What the settings say, within what the printer can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Choices {
    pub(super) copies: u8,
    pub(super) cut: Cut,
    pub(super) mirrored: bool,
    pub(super) high_resolution: bool,
}

/// What the user chose, which this printer or tape may not allow.
#[derive(Default)]
struct Wanted {
    cut: Cell<Option<Cut>>,
    high_resolution: Cell<bool>,
    /// The cuts listed in the row, in its order.
    cuts: RefCell<Vec<Cut>>,
    /// Set while the rows are filled in, which is not a choice.
    showing: Cell<bool>,
}

pub(crate) struct Settings {
    pub(crate) group: adw::PreferencesGroup,
    pub(crate) copies: adw::SpinRow,
    pub(crate) cut: adw::ComboRow,
    pub(crate) mirror: adw::SwitchRow,
    pub(crate) quality: adw::SwitchRow,
    wanted: Rc<Wanted>,
}

pub(super) fn build() -> Settings {
    let group = adw::PreferencesGroup::new();
    let copies = adw::SpinRow::with_range(1.0, f64::from(MAX_COPIES), 1.0);
    copies.set_title("Copies");
    let cut = adw::ComboRow::builder()
        .title("Cut Between Copies")
        .model(&gtk::StringList::new(&[]))
        .build();
    let mirror = adw::SwitchRow::builder()
        .title("Mirror")
        .subtitle("For a clear tape read from the other side")
        .build();
    let quality = adw::SwitchRow::builder().title("High Resolution").build();
    group.add(&copies);
    group.add(&cut);
    group.add(&mirror);
    group.add(&quality);
    Settings {
        group,
        copies,
        cut,
        mirror,
        quality,
        wanted: Rc::default(),
    }
}

impl Settings {
    /// Call `changed` whenever the user changes a setting.
    pub(super) fn connect_changed(&self, changed: impl Fn() + 'static) {
        let changed = Rc::new(changed);
        let (wanted, notify) = (Rc::clone(&self.wanted), Rc::clone(&changed));
        self.cut.connect_selected_notify(move |row| {
            if wanted.showing.get() {
                return;
            }
            let chosen = wanted.cuts.borrow().get(row.selected() as usize).copied();
            wanted.cut.set(chosen);
            notify();
        });
        let (wanted, notify) = (Rc::clone(&self.wanted), Rc::clone(&changed));
        self.quality.connect_active_notify(move |row| {
            if !wanted.showing.get() {
                wanted.high_resolution.set(row.is_active());
                notify();
            }
        });
        self.mirror.connect_active_notify(move |_| changed());
    }

    pub(super) fn reset_copies(&self) {
        self.copies.set_value(1.0);
    }

    /// Offer what `abilities` allows, and tell what is chosen.
    pub(super) fn show(&self, abilities: Abilities) -> Choices {
        let wanted = &self.wanted;
        let cuts = abilities.cuts();
        let cut = abilities.cut(wanted.cut.get());
        wanted.showing.set(true);
        if *wanted.cuts.borrow() != cuts {
            let names: Vec<_> = cuts.iter().map(|cut| name(*cut)).collect();
            wanted.cuts.replace(cuts.clone());
            self.cut.set_model(Some(&gtk::StringList::new(&names)));
        }
        let position = cuts.iter().position(|offered| *offered == cut);
        self.cut.set_selected(position.unwrap_or(0) as u32);
        self.cut
            .set_subtitle(if abilities.half_cut == Support::Unavailable {
                "This tape cannot be half cut"
            } else {
                ""
            });

        let high_resolution =
            wanted.high_resolution.get() && abilities.high_resolution == Support::Available;
        self.quality
            .set_visible(abilities.high_resolution != Support::Unsupported);
        self.quality
            .set_sensitive(abilities.high_resolution == Support::Available);
        self.quality.set_active(high_resolution);
        self.quality
            .set_subtitle(if abilities.high_resolution == Support::Unavailable {
                "Needs a laminated tape"
            } else {
                "180 × 360 dpi"
            });
        wanted.showing.set(false);

        Choices {
            // Within the range of the row.
            copies: self.copies.value() as u8,
            cut,
            mirrored: self.mirror.is_active(),
            high_resolution,
        }
    }
}

fn name(cut: Cut) -> &'static str {
    match cut {
        Cut::Half => "Half cut",
        Cut::Full => "Full cut",
        Cut::Strip => "No cut, one strip",
        Cut::None => "Never cut",
    }
}
