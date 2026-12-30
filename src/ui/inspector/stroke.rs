//! The thickness, pattern and fill of the selected line or shape.

use crate::i18n::fl;
use adw::glib;
use adw::prelude::*;

use super::{Guard, combo, show_choice, show_length, spin};
use crate::document::{Content, Fill, Length, Pattern};
use crate::editor::{Editor, StrokeField};
use crate::ui::store::Store;

/// In the order of the choices shown.
const PATTERNS: [Pattern; 3] = [Pattern::Solid, Pattern::Dashed, Pattern::Dotted];
const FILLS: [Fill; 3] = [Fill::None, Fill::Black, Fill::White];

// Most widgets are only used by the tests outside this module.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) struct Group {
    pub(crate) group: adw::PreferencesGroup,
    pub(crate) thickness: adw::SpinRow,
    pub(crate) pattern: adw::ComboRow,
    pub(crate) fill: adw::ComboRow,
}

pub(super) fn build(editor: &Store<Editor>) -> Group {
    let group = adw::PreferencesGroup::new();
    // Zero removes the outline of a filled shape. A line stays visible: the
    // editor holds it above zero.
    let thickness = spin(&fl!("thickness-mm"), 0.0, 20.0, 0.1, 1);
    let pattern = combo(
        &fl!("pattern"),
        &[
            &fl!("line-pattern-solid"),
            &fl!("line-pattern-dashed"),
            &fl!("line-pattern-dotted"),
        ],
    );
    let fill = combo(
        &fl!("fill"),
        &[&fl!("fill-none"), &fl!("fill-black"), &fl!("fill-white")],
    );
    group.add(&thickness);
    group.add(&pattern);
    group.add(&fill);

    let guard = Guard::default();
    let set = {
        let (editor, guard) = (editor.clone(), guard.clone());
        move |field: StrokeField| {
            if !guard.showing() {
                editor.update(|editor| editor.set_stroke(field));
            }
        }
    };
    thickness.connect_value_notify(glib::clone!(
        #[strong]
        set,
        move |row| set(StrokeField::Thickness(Length::from_mm(row.value())))
    ));
    pattern.connect_selected_notify(glib::clone!(
        #[strong]
        set,
        move |row| {
            if let Some(pattern) = PATTERNS.get(row.selected() as usize) {
                set(StrokeField::Pattern(*pattern));
            }
        }
    ));
    fill.connect_selected_notify(move |row| {
        if let Some(fill) = FILLS.get(row.selected() as usize) {
            set(StrokeField::Fill(*fill));
        }
    });

    editor.subscribe(glib::clone!(
        #[weak]
        group,
        #[weak]
        thickness,
        #[weak]
        pattern,
        #[weak]
        fill,
        move |editor| {
            let selected = editor.selected();
            let settings = selected.and_then(|object| match object.content {
                Content::Line(line) => Some((fl!("line"), object.frame.height, line.pattern, None)),
                Content::Shape(shape) => {
                    Some((fl!("shape"), shape.outline, shape.pattern, Some(shape.fill)))
                }
                _ => None,
            });
            group.set_visible(settings.is_some());
            let Some((title, size, dashes, filling)) = settings else {
                return;
            };
            group.set_title(&title);
            guard.show(|| {
                show_length(&thickness, size);
                let index = PATTERNS.iter().position(|choice| *choice == dashes);
                show_choice(&pattern, index.unwrap_or(0) as u32);
                fill.set_visible(filling.is_some());
                let index = FILLS.iter().position(|choice| Some(*choice) == filling);
                show_choice(&fill, index.unwrap_or(0) as u32);
                // A refused value must not stay on screen.
                if (thickness.value() - size.rounded().mm()).abs() > 1e-9 {
                    thickness.set_value(size.rounded().mm());
                }
            });
        }
    ));

    Group {
        group,
        thickness,
        pattern,
        fill,
    }
}
