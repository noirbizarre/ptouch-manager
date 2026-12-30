//! The settings of the label, shown when no object is selected.

use crate::i18n::fl;
use adw::glib;
use adw::prelude::*;

use super::{Guard, combo, show_choice, show_length, spin};
use crate::document::{Length, Media, Orientation};
use crate::editor::{Editor, Side};
use crate::ui::store::Store;

const ORIENTATIONS: [Orientation; 2] = [Orientation::Horizontal, Orientation::Vertical];

// Most widgets are only used by the tests outside this module.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) struct Group {
    pub(crate) size: adw::PreferencesGroup,
    pub(crate) margins: adw::PreferencesGroup,
    pub(crate) tape: adw::ComboRow,
    pub(crate) follow: adw::SwitchRow,
    pub(crate) length: adw::SpinRow,
    pub(crate) orientation: adw::ComboRow,
    /// In the order of [`Side::ALL`].
    pub(crate) sides: [adw::SpinRow; 4],
}

pub(super) fn build(editor: &Store<Editor>) -> Group {
    let tapes = Media::all();
    let widths: Vec<_> = tapes.iter().map(|media| media.width.to_string()).collect();
    let widths: Vec<_> = widths.iter().map(String::as_str).collect();

    let size = adw::PreferencesGroup::builder().title(fl!("label")).build();
    let tape = combo(&fl!("tape-width"), &widths);
    let follow = adw::SwitchRow::builder()
        .title(fl!("length-follows-content"))
        .build();
    let length = spin(&fl!("length-mm"), 1.0, 1000.0, 1.0, 1);
    let orientation = combo(
        &fl!("orientation"),
        &[&fl!("orientation-horizontal"), &fl!("orientation-vertical")],
    );
    size.add(&tape);
    size.add(&follow);
    size.add(&length);
    size.add(&orientation);

    let margins = adw::PreferencesGroup::builder()
        .title(fl!("margins-mm"))
        .build();
    let sides = Side::ALL.map(|side| spin(&side.name(), 0.0, 500.0, 0.5, 1));
    for side in &sides {
        margins.add(side);
    }

    let guard = Guard::default();
    tape.connect_selected_notify(glib::clone!(
        #[strong]
        editor,
        #[strong]
        guard,
        move |row| {
            let chosen = tapes.get(row.selected() as usize).copied();
            if let Some(media) = chosen.filter(|_| !guard.showing()) {
                editor.update(|editor| editor.set_tape(media));
            }
        }
    ));
    length.connect_value_notify(glib::clone!(
        #[strong]
        editor,
        #[strong]
        guard,
        move |row| {
            if !guard.showing() {
                let length = Length::from_mm(row.value());
                editor.update(|editor| editor.set_length(length));
            }
        }
    ));
    follow.connect_active_notify(glib::clone!(
        #[strong]
        editor,
        #[strong]
        guard,
        move |row| {
            if !guard.showing() {
                let follows = row.is_active();
                editor.update(|editor| editor.set_auto_length(follows));
            }
        }
    ));
    orientation.connect_selected_notify(glib::clone!(
        #[strong]
        editor,
        #[strong]
        guard,
        move |row| {
            let chosen = ORIENTATIONS.get(row.selected() as usize).copied();
            if let Some(orientation) = chosen.filter(|_| !guard.showing()) {
                editor.update(|editor| editor.set_orientation(orientation));
            }
        }
    ));
    for (side, row) in Side::ALL.into_iter().zip(&sides) {
        row.connect_value_notify(glib::clone!(
            #[strong]
            editor,
            #[strong]
            guard,
            move |row| {
                if !guard.showing() {
                    let value = Length::from_mm(row.value());
                    editor.update(|editor| editor.set_margin(side, value));
                }
            }
        ));
    }

    let widths: Vec<_> = Media::all().iter().map(|media| media.width).collect();
    let [top, right, bottom, left] = &sides;
    editor.subscribe(glib::clone!(
        #[weak]
        size,
        #[weak]
        margins,
        #[weak]
        tape,
        #[weak]
        follow,
        #[weak]
        length,
        #[weak]
        orientation,
        #[weak]
        top,
        #[weak]
        right,
        #[weak]
        bottom,
        #[weak]
        left,
        move |editor| {
            let shown = editor.selected().is_none();
            size.set_visible(shown);
            margins.set_visible(shown);
            let Some(document) = editor.document() else {
                return;
            };
            guard.show(|| {
                if let Some(index) = widths.iter().position(|width| *width == document.width) {
                    show_choice(&tape, index as u32);
                }
                follow.set_active(document.auto_length);
                // Shown, but it is the content that sets it.
                length.set_sensitive(!document.auto_length);
                show_length(&length, document.length);
                let turned = document.orientation == Orientation::Vertical;
                show_choice(&orientation, u32::from(turned));
                for (side, row) in Side::ALL.into_iter().zip([&top, &right, &bottom, &left]) {
                    show_length(row, side.of(&document.margins));
                }
            });
        }
    ));

    Group {
        size,
        margins,
        tape,
        follow,
        length,
        orientation,
        sides,
    }
}
