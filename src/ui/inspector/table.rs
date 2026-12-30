//! The selected table: the style of its texts and its lines, then the chosen
//! cell, with its row and column. The texts are typed on the label.

use crate::i18n::fl;
use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use adw::{glib, gtk};

use super::text::{ALIGNMENTS, FIXED_SIZE, default_font, list_fonts, show_font};
use super::{Guard, combo, show_choice, show_length, show_number, spin};
use crate::document::{Axis, Content, FontSize, Length};
use crate::editor::{Editor, TableField};
use crate::ui::store::Store;

// Most widgets are only used by the tests outside this module.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) struct Group {
    pub(crate) group: adw::PreferencesGroup,
    pub(crate) font: adw::ComboRow,
    pub(crate) fit: adw::SwitchRow,
    pub(crate) size: adw::SpinRow,
    pub(crate) bold: gtk::ToggleButton,
    pub(crate) italic: gtk::ToggleButton,
    pub(crate) underline: gtk::ToggleButton,
    pub(crate) align: adw::ComboRow,
    pub(crate) outer: adw::SpinRow,
    pub(crate) inner: adw::SpinRow,
    pub(crate) cell: adw::PreferencesGroup,
    pub(crate) column_width: adw::SpinRow,
    pub(crate) row_height: adw::SpinRow,
}

pub(super) fn build(editor: &Store<Editor>) -> Group {
    let group = adw::PreferencesGroup::builder().title(fl!("table")).build();
    let font = combo(&fl!("font"), &[&default_font()]);
    font.set_enable_search(true);
    font.set_expression(Some(gtk::PropertyExpression::new(
        gtk::StringObject::static_type(),
        None::<gtk::Expression>,
        "string",
    )));
    let fit = adw::SwitchRow::builder().title(fl!("fit-to-cells")).build();
    let size = spin(&fl!("size-points"), 1.0, 512.0, 1.0, 1);
    let style = adw::ActionRow::builder().title(fl!("style")).build();
    let [bold, italic, underline] = [
        ("format-text-bold-symbolic", fl!("bold")),
        ("format-text-italic-symbolic", fl!("italic")),
        ("format-text-underline-symbolic", fl!("underline")),
    ]
    .map(|(icon, name)| {
        let button = gtk::ToggleButton::builder()
            .icon_name(icon)
            .tooltip_text(&name)
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        button.update_property(&[gtk::accessible::Property::Label(&name)]);
        style.add_suffix(&button);
        button
    });
    let align = combo(
        &fl!("alignment"),
        &[
            &fl!("alignment-left"),
            &fl!("alignment-center"),
            &fl!("alignment-right"),
        ],
    );
    let outer = spin(&fl!("border-mm"), 0.0, 5.0, 0.1, 2);
    let inner = spin(&fl!("inner-lines-mm"), 0.0, 5.0, 0.1, 2);
    group.add(&font);
    group.add(&fit);
    group.add(&size);
    group.add(&style);
    group.add(&align);
    group.add(&outer);
    group.add(&inner);

    let cell = adw::PreferencesGroup::builder().title(fl!("cell")).build();
    let column_width = spin(&fl!("column-width-mm"), 1.0, 1000.0, 0.5, 1);
    let row_height = spin(&fl!("row-height-mm"), 1.0, 100.0, 0.5, 1);
    cell.add(&column_width);
    cell.add(&row_height);
    let rows: Vec<_> = [
        (
            fl!("insert-row"),
            vec![
                (
                    fl!("insert-row-above-button"),
                    fl!("insert-row-above"),
                    "table-insert-row-above",
                ),
                (
                    fl!("insert-row-below-button"),
                    fl!("insert-row-below"),
                    "table-insert-row-below",
                ),
            ],
        ),
        (
            fl!("insert-column"),
            vec![
                (
                    fl!("insert-column-left-button"),
                    fl!("insert-column-on-the-left"),
                    "table-insert-column-left",
                ),
                (
                    fl!("insert-column-right-button"),
                    fl!("insert-column-on-the-right"),
                    "table-insert-column-right",
                ),
            ],
        ),
        (
            fl!("table-delete"),
            vec![
                (
                    fl!("delete-row-button"),
                    fl!("delete-row"),
                    "table-remove-row",
                ),
                (
                    fl!("delete-column-button"),
                    fl!("delete-column"),
                    "table-remove-column",
                ),
            ],
        ),
        (
            fl!("merge"),
            vec![
                (
                    fl!("merge-right-button"),
                    fl!("merge-with-the-cells-on-the-right"),
                    "table-merge-right",
                ),
                (
                    fl!("merge-down-button"),
                    fl!("merge-with-the-cells-below"),
                    "table-merge-down",
                ),
                (
                    fl!("merge-split-button"),
                    fl!("split-the-cell"),
                    "table-split",
                ),
            ],
        ),
        (
            fl!("make-equal"),
            vec![
                (
                    fl!("equalize-rows-button"),
                    fl!("make-rows-equal"),
                    "table-equalize-rows",
                ),
                (
                    fl!("equalize-columns-button"),
                    fl!("make-columns-equal"),
                    "table-equalize-columns",
                ),
            ],
        ),
    ]
    .into_iter()
    .map(|(title, buttons)| {
        // The buttons go under the title: beside it, longer words than the
        // English ones leave it a single letter of width.
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_top(8)
            .margin_bottom(8)
            .margin_start(12)
            .margin_end(12)
            .build();
        content.append(&gtk::Label::builder().label(&title).xalign(0.0).build());
        let line = gtk::Box::builder()
            .spacing(6)
            .halign(gtk::Align::End)
            .build();
        for (label, name, action) in &buttons {
            let button = gtk::Button::builder()
                .label(label)
                .action_name(format!("win.{action}"))
                .css_classes(["flat"])
                .build();
            // "Above" alone does not say what it does.
            button.update_property(&[gtk::accessible::Property::Label(name)]);
            line.append(&button);
        }
        content.append(&line);
        let row = adw::PreferencesRow::builder()
            .title(title)
            .activatable(false)
            .child(&content)
            .build();
        cell.add(&row);
        row
    })
    .collect();
    // Only what works without a chosen cell stays without one.
    let needs_cell: Vec<gtk::Widget> = rows[..rows.len() - 1]
        .iter()
        .map(|row| row.clone().upcast())
        .chain([column_width.clone().upcast(), row_height.clone().upcast()])
        .collect();

    let guard = Guard::default();
    let set = {
        let (editor, guard) = (editor.clone(), guard.clone());
        move |field: TableField| {
            if !guard.showing() {
                editor.update(|editor| editor.set_table(field));
            }
        }
    };
    font.connect_selected_notify(glib::clone!(
        #[strong]
        set,
        move |row| {
            let Some(name) = row.selected_item().and_downcast::<gtk::StringObject>() else {
                return;
            };
            let name = name.string();
            set(TableField::Font(if name == default_font().as_str() {
                String::new()
            } else {
                name.into()
            }));
        }
    ));
    fit.connect_active_notify(glib::clone!(
        #[strong]
        set,
        move |row| {
            let size = (!row.is_active()).then(|| FontSize::from_points(FIXED_SIZE));
            set(TableField::Size(size));
        }
    ));
    size.connect_value_notify(glib::clone!(
        #[strong]
        set,
        move |row| set(TableField::Size(Some(FontSize::from_points(row.value()))))
    ));
    bold.connect_toggled(glib::clone!(
        #[strong]
        set,
        move |button| set(TableField::Bold(button.is_active()))
    ));
    italic.connect_toggled(glib::clone!(
        #[strong]
        set,
        move |button| set(TableField::Italic(button.is_active()))
    ));
    underline.connect_toggled(glib::clone!(
        #[strong]
        set,
        move |button| set(TableField::Underline(button.is_active()))
    ));
    align.connect_selected_notify(glib::clone!(
        #[strong]
        set,
        move |row| {
            if let Some(align) = ALIGNMENTS.get(row.selected() as usize) {
                set(TableField::Align(*align));
            }
        }
    ));
    outer.connect_value_notify(glib::clone!(
        #[strong]
        set,
        move |row| set(TableField::Outer(Length::from_mm(row.value())))
    ));
    inner.connect_value_notify(move |row| set(TableField::Inner(Length::from_mm(row.value()))));
    for (row, axis) in [(&column_width, Axis::Column), (&row_height, Axis::Row)] {
        let (editor, guard) = (editor.clone(), guard.clone());
        row.connect_value_notify(move |row| {
            if !guard.showing() {
                let size = Length::from_mm(row.value());
                editor.update(|editor| editor.set_track(axis, size));
            }
        });
    }

    let chosen = Rc::new(RefCell::new(String::new()));
    list_fonts(&font, &chosen, &guard);

    editor.subscribe(glib::clone!(
        #[weak]
        group,
        #[weak]
        font,
        #[weak]
        fit,
        #[weak]
        size,
        #[weak]
        bold,
        #[weak]
        italic,
        #[weak]
        underline,
        #[weak]
        align,
        #[weak]
        outer,
        #[weak]
        inner,
        #[weak]
        cell,
        #[weak]
        column_width,
        #[weak]
        row_height,
        move |editor| {
            let selected = editor.selected().and_then(|object| match &object.content {
                Content::Table(table) => Some((object.frame, table)),
                _ => None,
            });
            group.set_visible(selected.is_some());
            cell.set_visible(selected.is_some());
            let Some((frame, table)) = selected else {
                return;
            };
            let position = editor.cell();
            for widget in &needs_cell {
                widget.set_visible(position.is_some());
            }
            cell.set_description(Some(&match position {
                Some((row, column)) => fl!(
                    "row-row-column-column",
                    row = (row + 1).to_string(),
                    column = (column + 1).to_string()
                ),
                None => fl!("click-a-cell-to-change-it"),
            }));
            chosen.replace(table.font.clone());
            guard.show(|| {
                show_font(&font, &table.font);
                if fit.is_active() != table.size.is_none() {
                    fit.set_active(table.size.is_none());
                }
                size.set_sensitive(table.size.is_some());
                show_number(&size, table.size.map_or(FIXED_SIZE, FontSize::points));
                bold.set_active(table.bold);
                italic.set_active(table.italic);
                underline.set_active(table.underline);
                let index = ALIGNMENTS.iter().position(|align| *align == table.align);
                show_choice(&align, index.unwrap_or(0) as u32);
                show_number(&outer, table.outer.mm());
                show_number(&inner, table.inner.mm());
                if let Some((row, column)) = position {
                    show_length(
                        &column_width,
                        table.sizes(Axis::Column, frame.width)[column],
                    );
                    show_length(&row_height, table.sizes(Axis::Row, frame.height)[row]);
                }
            });
        }
    ));

    Group {
        group,
        font,
        fit,
        size,
        bold,
        italic,
        underline,
        align,
        outer,
        inner,
        cell,
        column_width,
        row_height,
    }
}
