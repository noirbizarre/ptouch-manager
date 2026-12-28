//! The properties inspector: the settings of the label and the selected printer.

use std::cell::RefCell;

use adw::prelude::*;
use adw::{glib, gtk};

use super::canvas;
use super::printers::Controller;
use super::store::Store;
use crate::editor::Editor;
use crate::printer::{Printer, Printers, State};

/// The page and the rows that follow the editor, for the tests to read.
// Only `page` is used outside the tests.
#[cfg_attr(not(test), expect(dead_code))]
pub(super) struct Inspector {
    pub(super) page: adw::PreferencesPage,
    pub(super) label_size: adw::ActionRow,
    pub(super) selection: adw::PreferencesGroup,
    pub(super) kind: adw::ActionRow,
    pub(super) position: adw::ActionRow,
    pub(super) size: adw::ActionRow,
}

pub(super) fn build(controller: &Controller, editor: &Store<Editor>) -> Inspector {
    let label = adw::PreferencesGroup::builder().title("Label").build();
    let label_size = row("Size", "");
    label.add(&label_size);

    let selection = adw::PreferencesGroup::builder().title("Selection").build();
    let kind = row("Type", "");
    let position = row("Position", "");
    let size = row("Size", "");
    for row in [&kind, &position, &size] {
        selection.add(row);
    }

    editor.subscribe(glib::clone!(
        #[weak]
        label_size,
        #[weak]
        selection,
        #[weak]
        kind,
        #[weak]
        position,
        #[weak]
        size,
        move |editor| {
            if let Some(document) = editor.document() {
                label_size.set_subtitle(&format!("{} × {}", document.width, document.length));
            }
            let object = editor.selected();
            selection.set_visible(object.is_some());
            let Some(object) = object else { return };
            let frame = object.frame;
            kind.set_subtitle(canvas::kind(object));
            position.set_subtitle(&format!(
                "Left {}, top {}",
                frame.x.rounded(),
                frame.y.rounded()
            ));
            size.set_subtitle(&format!(
                "{} × {}",
                frame.width.rounded(),
                frame.height.rounded()
            ));
        }
    ));

    let page = adw::PreferencesPage::new();
    page.add(&label);
    page.add(&selection);
    page.add(&printer_list(controller));
    page.add(&details(controller));
    Inspector {
        page,
        label_size,
        selection,
        kind,
        position,
        size,
    }
}

/// One radio row per printer.
fn printer_list(controller: &Controller) -> adw::PreferencesGroup {
    let refresh = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text("Refresh (F5)")
        .action_name("win.refresh-printers")
        .css_classes(["flat"])
        .valign(gtk::Align::Center)
        .build();
    refresh.update_property(&[gtk::accessible::Property::Label("Refresh")]);
    let group = adw::PreferencesGroup::builder()
        .title("Printer")
        .header_suffix(&refresh)
        .build();

    // Rows are rebuilt only when what they show changes: rebuilding them on
    // every update would take the keyboard focus away.
    let shown: RefCell<Option<(Vec<Entry>, Vec<gtk::Widget>)>> = RefCell::new(None);
    controller.store.subscribe(glib::clone!(
        #[weak]
        group,
        #[strong]
        controller,
        move |printers| {
            let entries = entries(printers);
            let mut shown = shown.borrow_mut();
            if shown.as_ref().is_some_and(|(old, _)| old == &entries) {
                return;
            }
            for widget in shown.take().into_iter().flat_map(|(_, widgets)| widgets) {
                group.remove(&widget);
            }
            let widgets = rows(&controller, &entries);
            for widget in &widgets {
                group.add(widget);
            }
            *shown = Some((entries, widgets));
        }
    ));
    group
}

#[derive(PartialEq)]
struct Entry {
    printer: Printer,
    selected: bool,
}

fn entries(printers: &Printers) -> Vec<Entry> {
    let selected = printers.selected().map(|printer| &printer.id);
    printers
        .list()
        .iter()
        .map(|printer| Entry {
            selected: selected == Some(&printer.id),
            // Status changes are shown below, and do not change the row.
            printer: Printer {
                state: State::Available,
                ..printer.clone()
            },
        })
        .collect()
}

fn rows(controller: &Controller, entries: &[Entry]) -> Vec<gtk::Widget> {
    if entries.is_empty() {
        return vec![
            row(
                "No printer detected",
                "Connect a Brother P-touch over USB and turn it on.",
            )
            .upcast(),
        ];
    }
    // Grouping is what makes check buttons radio buttons. This one is never
    // shown, so that a lone printer gets a radio button too, not a check box
    // the user could untick.
    let anchor = gtk::CheckButton::new();
    entries
        .iter()
        .map(|entry| {
            let radio = gtk::CheckButton::builder()
                .active(entry.selected)
                .valign(gtk::Align::Center)
                .build();
            radio.set_group(Some(&anchor));
            let id = entry.printer.id.clone();
            radio.connect_toggled(glib::clone!(
                #[strong]
                controller,
                // A group does not keep its members alive.
                #[strong]
                anchor,
                move |radio| {
                    let _ = &anchor;
                    if radio.is_active() {
                        let id = id.clone();
                        let controller = controller.clone();
                        // Selecting rebuilds this row, which must not happen
                        // while its own signal runs.
                        glib::idle_add_local_once(move || controller.select(&id));
                    }
                }
            ));
            let row = row(
                &entry.printer.model,
                entry
                    .printer
                    .serial
                    .as_deref()
                    .unwrap_or("No serial number"),
            );
            row.add_prefix(&radio);
            row.set_activatable_widget(Some(&radio));
            row.upcast()
        })
        .collect()
}

/// The state of the selected printer.
fn details(controller: &Controller) -> adw::PreferencesGroup {
    let status = row("Status", "");
    let tape = row("Tape", "");
    let connection = row("Connection", "");
    let group = adw::PreferencesGroup::new();
    for row in [&status, &tape, &connection] {
        group.add(row);
    }
    controller.store.subscribe(glib::clone!(
        #[weak]
        group,
        move |printers| {
            let printer = printers.selected();
            group.set_visible(printer.is_some());
            let Some(printer) = printer else { return };
            status.set_subtitle(&match &printer.state {
                State::Failed(problem) => problem.advice(),
                state => state.summary().to_owned(),
            });
            tape.set_subtitle(&match &printer.state {
                State::Ready(details) => match &details.tape {
                    Some(tape) => format!("{} mm, {}", tape.width_mm, tape.kind),
                    None => "No tape reported".to_owned(),
                },
                _ => "Unknown".to_owned(),
            });
            connection.set_subtitle(&match printer.state {
                // The last address means nothing once the printer is gone.
                State::Disconnected => "Not connected".to_owned(),
                _ => printer.link.to_string(),
            });
        }
    ));
    group
}

fn row(title: &str, subtitle: &str) -> adw::ActionRow {
    adw::ActionRow::builder()
        // Printer and error texts must not be parsed as markup.
        .use_markup(false)
        .title(title)
        .subtitle(subtitle)
        .subtitle_selectable(true)
        .build()
}
