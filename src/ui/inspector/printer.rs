//! The printers and the state of the selected one.

use crate::i18n::fl;
use std::cell::RefCell;

use adw::prelude::*;
use adw::{glib, gtk};

use super::row;
use crate::printer::{Printer, Printers, State};
use crate::ui::printers::Controller;

/// One radio row per printer.
pub(super) fn printer_list(controller: &Controller) -> adw::PreferencesGroup {
    let refresh = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text(fl!("refresh-f5"))
        .action_name("win.refresh-printers")
        .css_classes(["flat"])
        .valign(gtk::Align::Center)
        .build();
    refresh.update_property(&[gtk::accessible::Property::Label(&fl!("refresh"))]);
    let group = adw::PreferencesGroup::builder()
        .title(fl!("printer"))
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
                &fl!("no-printer-detected"),
                &fl!("connect-a-brother-p-touch-over-usb"),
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
                    .unwrap_or(&fl!("no-serial-number")),
            );
            row.add_prefix(&radio);
            row.set_activatable_widget(Some(&radio));
            row.upcast()
        })
        .collect()
}

/// The state of the selected printer.
pub(super) fn details(controller: &Controller) -> adw::PreferencesGroup {
    let status = row(&fl!("status"), "");
    let tape = row(&fl!("tape"), "");
    let connection = row(&fl!("connection"), "");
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
                state => state.summary(),
            });
            tape.set_subtitle(&match &printer.state {
                State::Ready(details) | State::Printing(_, details, _) => match &details.tape {
                    Some(tape) => fl!(
                        "width-mm-kind",
                        width = tape.width_mm.to_string(),
                        kind = tape.kind.to_string()
                    ),
                    None => fl!("no-tape-reported"),
                },
                _ => fl!("unknown"),
            });
            connection.set_subtitle(&match printer.state {
                // The last address means nothing once the printer is gone.
                State::Disconnected => fl!("not-connected"),
                _ => printer.link.to_string(),
            });
        }
    ));
    group
}
