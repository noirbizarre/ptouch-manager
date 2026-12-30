//! Typing a text directly on the label: a text field laid over the object, with
//! its font, its alignment and its rotation. The canvas owns and places it.

use std::cell::Cell;

use adw::prelude::*;
use adw::{gdk, glib, gtk};
use gtk::{graphene, gsk, pango};

use super::store::Store;
use crate::document::{Align, Content, Object, ObjectId, Text};
use crate::editor::view::View;
use crate::editor::{Editor, TextField};

/// The class the style below applies to.
const CLASS: &str = "label-text";
/// The label prints black whatever the theme, and what is behind the text stays
/// visible while typing.
const STYLE: &str = "textview.label-text, textview.label-text text {
    background: transparent; color: black; caret-color: black;
}";
/// The size a font is measured at before being scaled to the box.
const PROBE: f64 = 100.0;
/// Room for the cursor after the last letter, which would otherwise be cut.
const CURSOR: i32 = 2;

pub(super) struct InPlace {
    pub(super) field: gtk::TextView,
    /// The font, applied to the whole text.
    font: gtk::TextTag,
    /// The text being typed.
    object: Cell<Option<ObjectId>>,
    /// The field is being filled from the label: that is not typing.
    filling: Cell<bool>,
}

impl InPlace {
    pub(super) fn new(editor: &Store<Editor>) -> std::rc::Rc<Self> {
        let field = gtk::TextView::builder()
            .accepts_tab(false)
            .wrap_mode(gtk::WrapMode::None)
            .css_classes([CLASS])
            .right_margin(CURSOR)
            .visible(false)
            .build();
        // The history of the label undoes the typing: two would disagree.
        field.buffer().set_enable_undo(false);
        field.update_property(&[gtk::accessible::Property::Label("Text on the label")]);
        let font = gtk::TextTag::new(None);
        field.buffer().tag_table().add(&font);
        let in_place = std::rc::Rc::new(Self {
            field,
            font,
            object: Cell::default(),
            filling: Cell::default(),
        });
        // Weak: the field holds its own handlers.
        let weak = std::rc::Rc::downgrade(&in_place);
        in_place.field.buffer().connect_changed(glib::clone!(
            #[strong]
            editor,
            #[strong]
            weak,
            move |buffer| {
                let Some(in_place) = weak.upgrade() else {
                    return;
                };
                // New letters do not take the font by themselves.
                in_place.paint();
                if !in_place.filling.get() && in_place.object.get().is_some() {
                    let (start, end) = buffer.bounds();
                    let content = buffer.text(&start, &end, false).to_string();
                    editor.update(|editor| editor.set_text(TextField::Content(content)));
                }
            }
        ));
        in_place
    }

    /// The object whose text is being typed.
    pub(super) fn object(&self) -> Option<ObjectId> {
        self.object.get()
    }

    /// Start typing in the selected text, all of it selected so that typing
    /// replaces it. `false` when the selection is not a text.
    pub(super) fn start(&self, editor: &Editor) -> bool {
        let Some((id, text)) = selected_text(editor) else {
            return false;
        };
        style_once(&self.field);
        self.object.set(Some(id));
        self.fill(text);
        self.field.set_visible(true);
        self.field.grab_focus();
        let buffer = self.field.buffer();
        let (start, end) = buffer.bounds();
        buffer.select_range(&start, &end);
        true
    }

    pub(super) fn stop(&self) {
        self.object.set(None);
        self.field.set_visible(false);
    }

    /// Follow the label: an undo or the properties change the text, and another
    /// selection ends the typing. `true` when it ended.
    pub(super) fn follow(&self, editor: &Editor) -> bool {
        let Some(id) = self.object.get() else {
            return false;
        };
        match selected_text(editor) {
            Some((selected, text)) if selected == id => {
                self.fill(text);
                false
            }
            _ => {
                self.stop();
                true
            }
        }
    }

    fn fill(&self, text: &Text) {
        self.field.set_justification(match text.align {
            Align::Left => gtk::Justification::Left,
            Align::Center => gtk::Justification::Center,
            Align::Right => gtk::Justification::Right,
        });
        let buffer = self.field.buffer();
        let (start, end) = buffer.bounds();
        // Only what differs: typing keeps its cursor.
        if buffer.text(&start, &end, false) != text.content.as_str() {
            self.filling.set(true);
            buffer.set_text(&text.content);
            self.filling.set(false);
        }
    }

    fn paint(&self) {
        let buffer = self.field.buffer();
        let (start, end) = buffer.bounds();
        buffer.apply_tag(&self.font, &start, &end);
    }

    /// Lay the field over `object`, with letters as large as they print.
    pub(super) fn place(&self, view: View, object: &Object) {
        let Content::Text(text) = &object.content else {
            return;
        };
        let (width, height) = (
            view.pixels(object.frame.width),
            view.pixels(object.frame.height),
        );
        let center = view.to_screen(
            object.frame.x + object.frame.width.half(),
            object.frame.y + object.frame.height.half(),
        );

        let mut description = pango::FontDescription::new();
        description.set_family(if text.font.is_empty() {
            "Sans"
        } else {
            &text.font
        });
        description.set_weight(if text.bold {
            pango::Weight::Bold
        } else {
            pango::Weight::Normal
        });
        description.set_style(if text.italic {
            pango::Style::Italic
        } else {
            pango::Style::Normal
        });
        // An empty text is as high as a capital, for the cursor.
        let probe = if text.content.is_empty() {
            "X"
        } else {
            &text.content
        };
        let layout = self.field.create_pango_layout(Some(probe));
        layout.set_alignment(match text.align {
            Align::Left => pango::Alignment::Left,
            Align::Center => pango::Alignment::Center,
            Align::Right => pango::Alignment::Right,
        });
        description.set_absolute_size(PROBE * f64::from(pango::SCALE));
        layout.set_font_description(Some(&description));
        let size = match text.size {
            // A point is 1/72 inch.
            Some(size) => size.points() * 25.4 / 72.0 * view.scale,
            // As the engine does: the largest where the ink fits the box.
            None => {
                let (ink, _) = layout.pixel_extents();
                PROBE
                    * (width / f64::from(ink.width().max(1)))
                        .min(height / f64::from(ink.height().max(1)))
            }
        }
        .max(1.0);
        description.set_absolute_size(size * f64::from(pango::SCALE));
        layout.set_font_description(Some(&description));
        self.font.set_font_desc(Some(&description));
        self.font.set_underline(if text.underline {
            pango::Underline::Single
        } else {
            pango::Underline::None
        });
        self.paint();

        // From the layout, not from the field: that one measures its lines later,
        // and would be placed by the size it had before.
        let (text_width, text_height) = layout.pixel_size();
        let field_width = (width.ceil() as i32).max(text_width + CURSOR);
        let field_height = text_height;
        // Asked before a size is given, as GTK expects.
        self.field.measure(gtk::Orientation::Horizontal, -1);
        self.field.measure(gtk::Orientation::Vertical, field_width);
        // The engine centres the ink in the box, not the line with its blank
        // above and below.
        let (ink, _) = layout.pixel_extents();
        let top = -(f64::from(ink.y()) + f64::from(ink.height()) / 2.0);
        // A text wider than its box grows away from the side it is aligned on.
        let left = match text.align {
            Align::Left => -width / 2.0,
            Align::Center => -f64::from(field_width) / 2.0,
            Align::Right => width / 2.0 - f64::from(field_width),
        };
        let transform = gsk::Transform::new()
            .translate(&graphene::Point::new(center.x as f32, center.y as f32))
            .rotate(f32::from(object.rotation.degrees()))
            .translate(&graphene::Point::new(left as f32, top as f32));
        self.field
            .allocate(field_width, field_height.max(1), -1, Some(transform));
    }

    /// Whether `widget` is the field or inside it.
    pub(super) fn holds(&self, widget: &gtk::Widget) -> bool {
        let field: &gtk::Widget = self.field.upcast_ref();
        widget == field || widget.is_ancestor(field)
    }
}

fn selected_text(editor: &Editor) -> Option<(ObjectId, &Text)> {
    let object = editor.selected()?;
    match &object.content {
        Content::Text(text) => Some((object.id(), text)),
        _ => None,
    }
}

/// Add the style of the field to its display, once for all of them.
fn style_once(field: &gtk::TextView) {
    thread_local! {
        static DONE: Cell<bool> = const { Cell::new(false) };
    }
    if DONE.replace(true) {
        return;
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(STYLE);
    let display: gdk::Display = field.display();
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}
