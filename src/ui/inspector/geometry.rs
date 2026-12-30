//! Where the selected object is, its size and its rotation.

use crate::i18n::fl;
use adw::glib;
use adw::prelude::*;

use super::{Guard, icon_button, show_length, show_number, spin};
use crate::document::{Content, Length};
use crate::editor::Editor;
use crate::ui::store::Store;

// Most widgets are only used by the tests outside this module.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) struct Group {
    pub(crate) group: adw::PreferencesGroup,
    pub(crate) x: adw::SpinRow,
    pub(crate) y: adw::SpinRow,
    pub(crate) width: adw::SpinRow,
    pub(crate) height: adw::SpinRow,
    pub(crate) rotation: adw::SpinRow,
}

type SetLength = fn(&mut Editor, Length);

pub(super) fn build(editor: &Store<Editor>) -> Group {
    let actions = adw::gtk::Box::default();
    actions.append(&icon_button(
        "edit-copy-symbolic",
        &fl!("duplicate"),
        "win.duplicate",
    ));
    actions.append(&icon_button(
        "user-trash-symbolic",
        &fl!("delete"),
        "win.delete",
    ));
    let group = adw::PreferencesGroup::builder()
        .title(fl!("position-and-size"))
        .header_suffix(&actions)
        .build();
    let x = spin(&fl!("left-mm"), -1000.0, 1000.0, 0.5, 1);
    let y = spin(&fl!("top-mm"), -1000.0, 1000.0, 0.5, 1);
    let width = spin(&fl!("width-mm"), 1.0, 1000.0, 0.5, 1);
    let height = spin(&fl!("height-mm"), 1.0, 1000.0, 0.5, 1);
    let rotation = spin(&fl!("rotation"), 0.0, 359.0, 1.0, 0);
    rotation.set_wrap(true);
    for row in [&x, &y, &width, &height, &rotation] {
        group.add(row);
    }

    let guard = Guard::default();
    let lengths: [(&adw::SpinRow, SetLength); 4] = [
        (&x, Editor::set_x),
        (&y, Editor::set_y),
        (&width, Editor::set_width),
        (&height, Editor::set_height),
    ];
    for (row, apply) in lengths {
        row.connect_value_notify(glib::clone!(
            #[strong]
            editor,
            #[strong]
            guard,
            move |row| {
                if !guard.showing() {
                    let value = Length::from_mm(row.value());
                    editor.update(|editor| apply(editor, value));
                }
            }
        ));
    }
    rotation.connect_value_notify(glib::clone!(
        #[strong]
        editor,
        #[strong]
        guard,
        move |row| {
            if !guard.showing() {
                let degrees = row.value().round() as i32;
                editor.update(|editor| editor.set_rotation(degrees));
            }
        }
    ));

    editor.subscribe(glib::clone!(
        #[weak]
        group,
        #[weak]
        x,
        #[weak]
        y,
        #[weak]
        width,
        #[weak]
        height,
        #[weak]
        rotation,
        move |editor| {
            let object = editor.selected();
            group.set_visible(object.is_some());
            let Some(object) = object else { return };
            // The height of a line is its thickness, shown with its settings.
            let line = matches!(object.content, Content::Line(_));
            width.set_title(&if line {
                fl!("length-mm")
            } else {
                fl!("width-mm")
            });
            height.set_visible(!line);
            // The side of a text that its content sets is shown, not edited.
            let side = editor
                .document()
                .and_then(|document| document.text_side(object));
            width.set_sensitive(side != Some(true));
            height.set_sensitive(side != Some(false));
            guard.show(|| {
                show_length(&x, object.frame.x);
                show_length(&y, object.frame.y);
                show_length(&width, object.frame.width);
                show_length(&height, object.frame.height);
                show_number(&rotation, f64::from(object.rotation.degrees()));
            });
        }
    ));

    Group {
        group,
        x,
        y,
        width,
        height,
        rotation,
    }
}
