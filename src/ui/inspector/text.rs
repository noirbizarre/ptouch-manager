//! The content and the style of the selected text.

use crate::i18n::fl;
use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use adw::{gio, glib, gtk};

use super::{Guard, combo, show_choice, show_number, spin};
use crate::document::{Align, Content, FontSize};
use crate::editor::{Editor, TextField};
use crate::ui::store::Store;

/// The first choice of the font list: the font of the system.
pub(super) fn default_font() -> String {
    fl!("font-default")
}
/// The size a text takes when it stops fitting its box.
pub(super) const FIXED_SIZE: f64 = 12.0;
pub(super) const ALIGNMENTS: [Align; 3] = [Align::Left, Align::Center, Align::Right];

// Most widgets are only used by the tests outside this module.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) struct Group {
    pub(crate) group: adw::PreferencesGroup,
    pub(crate) content: gtk::TextView,
    pub(crate) font: adw::ComboRow,
    pub(crate) fit: adw::SwitchRow,
    pub(crate) size: adw::SpinRow,
    pub(crate) bold: gtk::ToggleButton,
    pub(crate) italic: gtk::ToggleButton,
    pub(crate) underline: gtk::ToggleButton,
    pub(crate) align: adw::ComboRow,
}

pub(super) fn build(editor: &Store<Editor>) -> Group {
    let group = adw::PreferencesGroup::builder().title(fl!("text")).build();

    let content = gtk::TextView::builder()
        .accepts_tab(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .css_classes(["inline"])
        .top_margin(12)
        .bottom_margin(12)
        .left_margin(12)
        .right_margin(12)
        .build();
    // The history of the label undoes the typing: two would disagree.
    content.buffer().set_enable_undo(false);
    content.update_property(&[gtk::accessible::Property::Label(&fl!("content"))]);
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&content)
        .min_content_height(72)
        .max_content_height(144)
        .propagate_natural_height(true)
        .build();
    // A row, so that the field comes first: a group puts what is not a row
    // after its list.
    let row = adw::PreferencesRow::builder()
        .title(fl!("content"))
        .activatable(false)
        .focusable(false)
        .child(&scrolled)
        .overflow(gtk::Overflow::Hidden)
        .build();
    group.add(&row);

    let font = combo(&fl!("font"), &[&default_font()]);
    font.set_enable_search(true);
    font.set_expression(Some(gtk::PropertyExpression::new(
        gtk::StringObject::static_type(),
        None::<gtk::Expression>,
        "string",
    )));
    let fit = adw::SwitchRow::builder().title(fl!("fit-to-box")).build();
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
    group.add(&font);
    group.add(&fit);
    group.add(&size);
    group.add(&style);
    group.add(&align);

    let guard = Guard::default();
    let set = {
        let editor = editor.clone();
        let guard = guard.clone();
        move |field: TextField| {
            if !guard.showing() {
                editor.update(|editor| editor.set_text(field));
            }
        }
    };
    content.buffer().connect_changed(glib::clone!(
        #[strong]
        set,
        move |buffer| {
            let (start, end) = buffer.bounds();
            set(TextField::Content(
                buffer.text(&start, &end, false).to_string(),
            ));
        }
    ));
    font.connect_selected_notify(glib::clone!(
        #[strong]
        set,
        move |row| {
            let Some(name) = row.selected_item().and_downcast::<gtk::StringObject>() else {
                return;
            };
            let name = name.string();
            set(TextField::Font(if name == default_font().as_str() {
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
            set(TextField::Size(size));
        }
    ));
    size.connect_value_notify(glib::clone!(
        #[strong]
        set,
        move |row| set(TextField::Size(Some(FontSize::from_points(row.value()))))
    ));
    bold.connect_toggled(glib::clone!(
        #[strong]
        set,
        move |button| set(TextField::Bold(button.is_active()))
    ));
    italic.connect_toggled(glib::clone!(
        #[strong]
        set,
        move |button| set(TextField::Italic(button.is_active()))
    ));
    underline.connect_toggled(glib::clone!(
        #[strong]
        set,
        move |button| set(TextField::Underline(button.is_active()))
    ));
    align.connect_selected_notify(glib::clone!(
        #[strong]
        set,
        move |row| {
            if let Some(align) = ALIGNMENTS.get(row.selected() as usize) {
                set(TextField::Align(*align));
            }
        }
    ));

    // The font of the selected text, kept until the list of fonts has arrived.
    let chosen = Rc::new(RefCell::new(String::new()));
    let fonts = font.clone();
    list_fonts(&fonts, &chosen, &guard);

    editor.subscribe(glib::clone!(
        #[weak]
        group,
        #[weak]
        content,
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
        move |editor| {
            let text = editor.selected().and_then(|object| match &object.content {
                Content::Text(text) => Some(text),
                _ => None,
            });
            group.set_visible(text.is_some());
            let Some(text) = text else { return };
            chosen.replace(text.font.clone());
            guard.show(|| {
                let buffer = content.buffer();
                let (start, end) = buffer.bounds();
                if buffer.text(&start, &end, false) != text.content.as_str() {
                    buffer.set_text(&text.content);
                }
                show_font(&font, &text.font);
                if fit.is_active() != text.size.is_none() {
                    fit.set_active(text.size.is_none());
                }
                size.set_sensitive(text.size.is_some());
                show_number(&size, text.size.map_or(FIXED_SIZE, FontSize::points));
                bold.set_active(text.bold);
                italic.set_active(text.italic);
                underline.set_active(text.underline);
                let index = ALIGNMENTS.iter().position(|align| *align == text.align);
                show_choice(&align, index.unwrap_or(0) as u32);
            });
        }
    ));

    Group {
        group,
        content,
        font,
        fit,
        size,
        bold,
        italic,
        underline,
        align,
    }
}

/// Listing the fonts of the system takes a moment: not on the main loop.
pub(super) fn list_fonts(font: &adw::ComboRow, chosen: &Rc<RefCell<String>>, guard: &Guard) {
    let (font, chosen, guard) = (font.downgrade(), Rc::clone(chosen), guard.clone());
    glib::spawn_future_local(async move {
        let Ok(names) = gio::spawn_blocking(ptouch_render::font::list_fonts).await else {
            return;
        };
        let Some(font) = font.upgrade() else { return };
        let Some(model) = font.model().and_downcast::<gtk::StringList>() else {
            return;
        };
        guard.show(|| {
            let names: Vec<_> = names.iter().map(String::as_str).collect();
            model.splice(model.n_items(), 0, &names);
            show_font(&font, &chosen.borrow());
        });
    });
}

/// Select `name`, or the default when it is not installed here.
pub(super) fn show_font(row: &adw::ComboRow, name: &str) {
    let Some(model) = row.model().and_downcast::<gtk::StringList>() else {
        return;
    };
    let position =
        (0..model.n_items()).find(|&index| model.string(index).is_some_and(|font| font == name));
    show_choice(row, position.unwrap_or(0));
}
