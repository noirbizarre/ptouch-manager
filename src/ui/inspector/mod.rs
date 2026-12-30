//! The properties inspector. It shows the settings of what is selected: the
//! label when nothing is, then those of the text, image, line, shape, frame, code or table.
//!
//! Every group follows the editor and changes it. So that showing a value is not
//! taken for an edit, a group ignores its widgets while it sets them, and sets
//! only what differs: typing keeps its cursor.

pub(crate) mod code;
mod frame;
mod geometry;
mod image;
mod label;
mod printer;
mod problems;
mod stroke;
mod table;
mod text;

use std::cell::Cell;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;

use super::printers::Controller;
use super::store::Store;
use crate::document::Length;
use crate::editor::Editor;

/// The sidebar and the groups that follow the editor, for the window and the
/// tests.
// Only `root` and `text` are used outside the tests.
#[cfg_attr(not(test), expect(dead_code))]
pub(super) struct Inspector {
    pub(super) root: adw::ToolbarView,
    pub(super) label: label::Group,
    pub(super) text: text::Group,
    pub(super) image: image::Group,
    pub(super) stroke: stroke::Group,
    pub(super) frame: frame::Group,
    pub(super) code: code::Group,
    pub(super) table: table::Group,
    pub(super) geometry: geometry::Group,
    pub(super) problems: problems::Group,
}

pub(super) fn build(controller: &Controller, editor: &Store<Editor>) -> Inspector {
    let label = label::build(editor);
    let text = text::build(editor);
    let image = image::build(editor);
    let stroke = stroke::build(editor);
    let frame = frame::build(editor);
    let code = code::build(editor);
    let table = table::build(editor);
    let geometry = geometry::build(editor);
    let problems = problems::build(editor);

    let page = adw::PreferencesPage::new();
    for group in [
        &label.size,
        &label.margins,
        &text.group,
        &image.group,
        &stroke.group,
        &frame.group,
        &code.group,
        &table.group,
        &table.cell,
        &geometry.group,
    ] {
        page.add(group);
    }
    page.add(&printer::printer_list(controller));
    page.add(&printer::details(controller));
    let root = adw::ToolbarView::new();
    root.set_content(Some(&page));
    root.add_bottom_bar(&pinned(&problems.group));
    Inspector {
        root,
        label,
        text,
        image,
        stroke,
        frame,
        code,
        table,
        geometry,
        problems,
    }
}

/// Problems stay in view: further down the page, they would go unnoticed.
fn pinned(group: &adw::PreferencesGroup) -> gtk::ScrolledWindow {
    group.set_margin_top(12);
    group.set_margin_bottom(12);
    group.set_margin_start(12);
    group.set_margin_end(12);
    let scrolled = gtk::ScrolledWindow::builder()
        .child(group)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .max_content_height(240)
        .propagate_natural_height(true)
        .build();
    group
        .bind_property("visible", &scrolled, "visible")
        .sync_create()
        .build();
    scrolled
}

/// Set while a group shows a state, so that it does not take its own changes of
/// the widgets for those of the user.
#[derive(Clone, Default)]
struct Guard(Rc<Cell<bool>>);

impl Guard {
    fn showing(&self) -> bool {
        self.0.get()
    }

    fn show(&self, set: impl FnOnce()) {
        let before = self.0.replace(true);
        set();
        self.0.set(before);
    }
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

/// A number with one decimal at most. Values outside the range are refused.
fn spin(title: &str, lowest: f64, highest: f64, step: f64, digits: u32) -> adw::SpinRow {
    let adjustment = gtk::Adjustment::new(lowest, lowest, highest, step, step * 10.0, 0.0);
    let row = adw::SpinRow::new(Some(&adjustment), 0.0, digits);
    row.set_title(title);
    row.set_numeric(true);
    row
}

/// Show a length, rounded as the row displays it, so that leaving the field
/// unchanged does not move anything by the rounding.
fn show_length(row: &adw::SpinRow, length: Length) {
    show_number(row, length.rounded().mm());
}

fn show_number(row: &adw::SpinRow, value: f64) {
    if (row.value() - value).abs() > 1e-9 {
        row.set_value(value);
    }
}

fn combo(title: &str, choices: &[&str]) -> adw::ComboRow {
    adw::ComboRow::builder()
        .title(title)
        .model(&gtk::StringList::new(choices))
        .build()
}

fn show_choice(row: &adw::ComboRow, choice: u32) {
    if row.selected() != choice {
        row.set_selected(choice);
    }
}

/// A flat button with only an icon, named for screen readers.
fn icon_button(icon: &str, name: &str, action: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(name)
        .action_name(action)
        .css_classes(["flat"])
        .valign(gtk::Align::Center)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}
