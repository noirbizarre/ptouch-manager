//! What is wrong with the label, and what to do about it.

use crate::i18n::fl;
use std::cell::RefCell;
use std::rc::Rc;

use adw::glib;
use adw::prelude::*;
use miette::Diagnostic;

use super::row;
use crate::document::{Issue, Media};
use crate::editor::Editor;
use crate::ui::store::Store;

// Most widgets are only used by the tests outside this module.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) struct Group {
    pub(crate) group: adw::PreferencesGroup,
    pub(crate) rows: Rc<RefCell<Vec<adw::ActionRow>>>,
}

pub(super) fn build(editor: &Store<Editor>) -> Group {
    let group = adw::PreferencesGroup::builder()
        .title(fl!("problems"))
        .build();
    let rows: Rc<RefCell<Vec<adw::ActionRow>>> = Rc::default();
    let shown: RefCell<Vec<Issue>> = RefCell::default();
    let store = editor.clone();
    let listed = Rc::clone(&rows);
    editor.subscribe(glib::clone!(
        #[weak]
        group,
        move |editor| {
            let issues = editor.document().map_or_else(Vec::new, |document| {
                document.validate(Media::for_width(document.width).as_ref())
            });
            group.set_visible(!issues.is_empty());
            // Rebuilt only on a change: rebuilding takes the focus away.
            if *shown.borrow() == issues {
                return;
            }
            for row in listed.borrow_mut().drain(..) {
                group.remove(&row);
            }
            for issue in &issues {
                let row = problem(issue, &store);
                group.add(&row);
                listed.borrow_mut().push(row);
            }
            shown.replace(issues);
        }
    ));
    Group { group, rows }
}

/// Activating the row of a problem selects the object it is about.
fn problem(issue: &Issue, editor: &Store<Editor>) -> adw::ActionRow {
    let message = issue.to_string();
    let mut letters = message.chars();
    let title: String = letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default();
    let help = issue
        .help()
        .map(|help| help.to_string())
        .unwrap_or_default();
    let row = row(&title, &help);
    row.set_subtitle_selectable(false);
    if let Some(id) = issue.object() {
        row.set_activatable(true);
        row.connect_activated(glib::clone!(
            #[strong]
            editor,
            move |_| {
                let editor = editor.clone();
                // Selecting rebuilds these rows, not while one is activating.
                glib::idle_add_local_once(move || {
                    editor.update(|editor| editor.select(Some(id)));
                });
            }
        ));
    }
    row
}
