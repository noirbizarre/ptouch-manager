//! The file of the selected image.

use crate::i18n::fl;
use adw::glib;
use adw::gtk;
use adw::prelude::*;

use super::row;
use crate::document::Content;
use crate::editor::Editor;
use crate::ui::store::Store;

// Most widgets are only used by the tests outside this module.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) struct Group {
    pub(crate) group: adw::PreferencesGroup,
    pub(crate) source: adw::ActionRow,
}

pub(super) fn build(editor: &Store<Editor>) -> Group {
    let group = adw::PreferencesGroup::builder()
        .title(fl!("image"))
        .description(fl!("the-image-keeps-its-proportions"))
        .build();
    let source = row(&fl!("source"), "");
    let replace = gtk::Button::builder()
        .label(fl!("replace-image-file-mnemonic"))
        .use_underline(true)
        .action_name("win.replace-image")
        .valign(gtk::Align::Center)
        .build();
    source.add_suffix(&replace);
    group.add(&source);

    editor.subscribe(glib::clone!(
        #[weak]
        group,
        #[weak]
        source,
        move |editor| {
            let image = editor.selected().and_then(|object| match &object.content {
                Content::Image(image) => Some(image),
                _ => None,
            });
            group.set_visible(image.is_some());
            if let Some(image) = image {
                source.set_subtitle(&image.name);
            }
        }
    ));

    Group { group, source }
}
