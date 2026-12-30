//! Typing a text directly on the label: a text field laid over the object, or
//! over a cell of a table, with its font, its alignment and its rotation. The canvas owns and places it.

use crate::i18n::fl;
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicUsize, Ordering};

use adw::prelude::*;
use adw::{gdk, glib, gtk};
use gtk::{graphene, gsk, pango};

use super::store::Store;
use crate::document::{Align, Content, Length, ObjectId, Position, Rotation, Text};
use crate::editor::view::View;
use crate::editor::{Editor, TextField};

/// What is typed: a text object, or a cell of a table.
pub(super) type Target = (ObjectId, Option<Position>);

/// The text being typed and the box it is typed in.
pub(super) struct Typed {
    pub(super) text: Text,
    /// The middle of the box, on the label.
    pub(super) center: (Length, Length),
    pub(super) width: Length,
    pub(super) height: Length,
    pub(super) rotation: Rotation,
}

/// What the selection lets be typed.
pub(super) fn selected_target(editor: &Editor) -> Option<Target> {
    let object = editor.selected()?;
    match &object.content {
        Content::Text(_) => Some((object.id(), None)),
        Content::Table(_) => Some((object.id(), Some(editor.cell()?))),
        _ => None,
    }
}

pub(super) fn typed(editor: &Editor, (id, cell): Target) -> Option<Typed> {
    let object = editor.document()?.object(id)?;
    let frame = object.frame;
    let center = (frame.x + frame.width.half(), frame.y + frame.height.half());
    match (&object.content, cell) {
        (Content::Text(text), None) => Some(Typed {
            text: text.clone(),
            center,
            width: frame.width,
            height: frame.height,
            rotation: object.rotation,
        }),
        (Content::Table(table), Some((row, column))) => {
            let cell = table.cell_at(row, column)?;
            let (left, top, width, height) = table.cell_bounds(cell, frame.width, frame.height);
            // From the middle of the table, turned with it.
            let across = (left + width.half() - frame.width.half()).um() as f64;
            let down = (top + height.half() - frame.height.half()).um() as f64;
            let (sin, cos) = f64::from(object.rotation.degrees()).to_radians().sin_cos();
            let turned = |value: f64| Length::from_um(value.round() as i64);
            let (width, height) = table.text_room(cell, frame.width, frame.height);
            Some(Typed {
                text: table.styled(&cell.text),
                center: (
                    center.0 + turned(across * cos - down * sin),
                    center.1 + turned(across * sin + down * cos),
                ),
                width,
                height,
                rotation: object.rotation,
            })
        }
        _ => None,
    }
}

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
    /// The underline, applied to the whole text.
    underline: gtk::TextTag,
    /// The font of the field. A tag would not reach an empty field, whose
    /// cursor would keep the size of the interface.
    style: gtk::CssProvider,
    /// What `style` holds, to load only what changes.
    css: RefCell<String>,
    /// The class only this field has.
    class: String,
    /// The text being typed.
    target: Cell<Option<Target>>,
    /// The field is being filled from the label: that is not typing.
    filling: Cell<bool>,
}

impl InPlace {
    pub(super) fn new(editor: &Store<Editor>) -> std::rc::Rc<Self> {
        let field = gtk::TextView::builder()
            .accepts_tab(false)
            .wrap_mode(gtk::WrapMode::None)
            .right_margin(CURSOR)
            .visible(false)
            .build();
        // The history of the label undoes the typing: two would disagree.
        field.buffer().set_enable_undo(false);
        field.update_property(&[gtk::accessible::Property::Label(&fl!("text-on-the-label"))]);
        let underline = gtk::TextTag::new(None);
        field.buffer().tag_table().add(&underline);
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let class = format!("{CLASS}-{}", NEXT.fetch_add(1, Ordering::Relaxed));
        field.add_css_class(CLASS);
        field.add_css_class(&class);
        let in_place = std::rc::Rc::new(Self {
            field,
            underline,
            style: gtk::CssProvider::new(),
            css: RefCell::default(),
            class,
            target: Cell::default(),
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
                // New letters are not underlined by themselves.
                in_place.paint();
                if !in_place.filling.get()
                    && let Some((_, cell)) = in_place.target.get()
                {
                    let (start, end) = buffer.bounds();
                    let content = buffer.text(&start, &end, false).to_string();
                    editor.update(|editor| match cell {
                        Some(_) => editor.set_cell_text(content),
                        None => editor.set_text(TextField::Content(content)),
                    });
                }
            }
        ));
        in_place
    }

    /// What is being typed.
    pub(super) fn target(&self) -> Option<Target> {
        self.target.get()
    }

    /// Start typing in the selected text or cell, all of it selected so that
    /// typing replaces it. `false` when the selection has no text.
    pub(super) fn start(&self, editor: &Editor) -> bool {
        let Some(target) = selected_target(editor) else {
            return false;
        };
        let Some(typed) = typed(editor, target) else {
            return false;
        };
        style_once(&self.field);
        gtk::style_context_add_provider_for_display(
            &self.field.display(),
            &self.style,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        self.target.set(Some(target));
        self.fill(&typed.text);
        self.field.set_visible(true);
        self.field.grab_focus();
        let buffer = self.field.buffer();
        let (start, end) = buffer.bounds();
        buffer.select_range(&start, &end);
        true
    }

    pub(super) fn stop(&self) {
        if self.target.take().is_some() {
            gtk::style_context_remove_provider_for_display(&self.field.display(), &self.style);
        }
        self.field.set_visible(false);
    }

    /// Follow the label: an undo or the properties change the text, and another
    /// selection ends the typing.
    pub(super) fn follow(&self, editor: &Editor) {
        let Some(target) = self.target.get() else {
            return;
        };
        match typed(editor, target) {
            Some(typed) if selected_target(editor) == Some(target) => self.fill(&typed.text),
            _ => self.stop(),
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
        buffer.apply_tag(&self.underline, &start, &end);
    }

    /// Lay the field over its box, with letters as large as they print.
    pub(super) fn place(&self, view: View, typed: &Typed) {
        let text = &typed.text;
        let (width, height) = (view.pixels(typed.width), view.pixels(typed.height));
        let center = view.to_screen(typed.center.0, typed.center.1);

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
        // For the cursor of an empty text: a capital and a descender.
        let probe = if text.content.is_empty() {
            "Ag"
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
        let css = format!(
            "textview.{} {{ font-family: \"{}\"; font-size: {size:.2}px; font-weight: {}; \
             font-style: {}; }}",
            self.class,
            // A quote would end the name of the family.
            description
                .family()
                .unwrap_or_default()
                .replace(['"', '\\'], ""),
            if text.bold { "bold" } else { "normal" },
            if text.italic { "italic" } else { "normal" },
        );
        if *self.css.borrow() != css {
            self.style.load_from_string(&css);
            self.css.replace(css);
        }
        self.underline.set_underline(if text.underline {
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
            .rotate(f32::from(typed.rotation.degrees()))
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
