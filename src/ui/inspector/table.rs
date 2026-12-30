//! The selected table: the style of its texts and its lines, then the chosen
//! cell, with its row and column. The texts are typed on the label.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use adw::{glib, gtk};

use super::text::{ALIGNMENTS, DEFAULT_FONT, FIXED_SIZE, list_fonts, show_font};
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
    let group = adw::PreferencesGroup::builder().title("Table").build();
    let font = combo("Font", &[DEFAULT_FONT]);
    font.set_enable_search(true);
    font.set_expression(Some(gtk::PropertyExpression::new(
        gtk::StringObject::static_type(),
        None::<gtk::Expression>,
        "string",
    )));
    let fit = adw::SwitchRow::builder().title("Fit to Cells").build();
    let size = spin("Size (points)", 1.0, 512.0, 1.0, 1);
    let style = adw::ActionRow::builder().title("Style").build();
    let [bold, italic, underline] = [
        ("format-text-bold-symbolic", "Bold"),
        ("format-text-italic-symbolic", "Italic"),
        ("format-text-underline-symbolic", "Underline"),
    ]
    .map(|(icon, name)| {
        let button = gtk::ToggleButton::builder()
            .icon_name(icon)
            .tooltip_text(name)
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        style.add_suffix(&button);
        button
    });
    let align = combo("Alignment", &["Left", "Center", "Right"]);
    let outer = spin("Border (mm)", 0.0, 5.0, 0.1, 2);
    let inner = spin("Inner Lines (mm)", 0.0, 5.0, 0.1, 2);
    group.add(&font);
    group.add(&fit);
    group.add(&size);
    group.add(&style);
    group.add(&align);
    group.add(&outer);
    group.add(&inner);

    let cell = adw::PreferencesGroup::builder().title("Cell").build();
    let column_width = spin("Column Width (mm)", 1.0, 1000.0, 0.5, 1);
    let row_height = spin("Row Height (mm)", 1.0, 100.0, 0.5, 1);
    cell.add(&column_width);
    cell.add(&row_height);
    let rows: Vec<_> = [
        (
            "Insert Row",
            &[
                ("Above", "table-insert-row-above"),
                ("Below", "table-insert-row-below"),
            ][..],
        ),
        (
            "Insert Column",
            &[
                ("Left", "table-insert-column-left"),
                ("Right", "table-insert-column-right"),
            ][..],
        ),
        (
            "Delete",
            &[
                ("Row", "table-remove-row"),
                ("Column", "table-remove-column"),
            ][..],
        ),
        (
            "Merge",
            &[
                ("Right", "table-merge-right"),
                ("Down", "table-merge-down"),
                ("Split", "table-split"),
            ][..],
        ),
        (
            "Make Equal",
            &[
                ("Rows", "table-equalize-rows"),
                ("Columns", "table-equalize-columns"),
            ][..],
        ),
    ]
    .into_iter()
    .map(|(title, buttons)| {
        let row = adw::ActionRow::builder().title(title).build();
        for (label, action) in buttons {
            let button = gtk::Button::builder()
                .label(*label)
                .action_name(format!("win.{action}"))
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .build();
            // "Above" alone does not say what it does.
            let name = format!("{title} {label}");
            button.update_property(&[gtk::accessible::Property::Label(&name)]);
            row.add_suffix(&button);
        }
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
            set(TableField::Font(if name == DEFAULT_FONT {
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
                Some((row, column)) => format!("Row {}, column {}", row + 1, column + 1),
                None => "Click a cell to change it.".into(),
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
