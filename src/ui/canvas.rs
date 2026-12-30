//! The label canvas: draws the open label and turns the pointer and the
//! keyboard into changes of the editor.

use crate::i18n::fl;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use adw::{gdk, gio, glib, gtk};
use gtk::subclass::prelude::*;
use gtk::{graphene, gsk};
use ptouch_render::bitmap::LabelBitmap;
use ptouch_render::text::TextRenderer;

use super::in_place::{self, InPlace};
use super::inspector;
use super::store::Store;
use crate::document::{
    Color, Content, Document, Length, Media, Object, ObjectId, Orientation, Position, ShapeKind,
};
use crate::editor::drag::{self, Handle};
use crate::editor::view::{PADDING, Point, View, Zoom};
use crate::editor::{Direction, Editor, Hover};

/// The resolution objects are drawn at: twice the print head, so that they stay
/// sharp when zoomed.
const SCREEN_DPI: f64 = 360.0;
/// The largest side of a drawn object, in dots.
const MAX_DOTS: f64 = 4000.0;
const HANDLE_SIZE: f32 = 9.0;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Canvas {
        pub(super) editor: OnceCell<Store<Editor>>,
        /// Loads the fonts of the system, which is slow: created on first use
        /// and kept.
        pub(super) renderer: RefCell<Option<TextRenderer>>,
        pub(super) drawn: RefCell<HashMap<ObjectId, Drawn>>,
        /// What a zoom has to keep in place, until the new size is allocated.
        pub(super) anchor: Cell<Option<Anchor>>,
        /// The context menu, a child of the canvas.
        pub(super) menu: OnceCell<gtk::PopoverMenu>,
        /// The text being typed on the label, a child of the canvas.
        pub(super) in_place: OnceCell<Rc<InPlace>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "PtmCanvas";
        type Type = super::Canvas;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Canvas {
        fn dispose(&self) {
            if let Some(menu) = self.menu.get() {
                menu.unparent();
            }
            if let Some(in_place) = self.in_place.get() {
                in_place.field.unparent();
            }
        }
    }

    impl WidgetImpl for Canvas {
        /// A zoomed label asks for its whole size, and the scrolled window
        /// around the canvas then lets the user pan.
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let editor = self.editor.get().map(Store::snapshot);
            let size = editor.as_ref().and_then(|editor| {
                let Zoom::Scale(scale) = editor.zoom else {
                    return None;
                };
                let (width, height) = editor.document()?.size();
                let side = match orientation {
                    gtk::Orientation::Horizontal => width,
                    _ => height,
                };
                Some((side.mm() * scale + 2.0 * PADDING).ceil() as i32)
            });
            let size = size.unwrap_or(0);
            (size, size, -1, -1)
        }

        fn size_allocate(&self, _width: i32, _height: i32, _baseline: i32) {
            if let Some(menu) = self.menu.get() {
                menu.present();
            }
            self.obj().place_text();
            if self.anchor.get().is_some() {
                // Scrolling allocates again, which cannot be done from here.
                let canvas = self.obj().clone();
                glib::idle_add_local_once(move || canvas.restore());
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.obj().draw(snapshot);
            if let Some(in_place) = self.in_place.get() {
                self.obj().snapshot_child(&in_place.field, snapshot);
            }
        }
    }
}

/// A point of the label and where it showed before a zoom.
#[derive(Clone, Copy)]
struct Anchor {
    /// From the top left of the visible part, which scrolling does not change.
    shown: Point,
    label: (Length, Length),
    reveal_selection: bool,
}

/// The picture of an object, and what it was made from.
struct Drawn {
    content: Content,
    /// The cell left blank, being typed.
    blank: Option<Position>,
    size: (Length, Length),
    /// `None` when the object cannot be drawn.
    texture: Option<gdk::Texture>,
}

glib::wrapper! {
    pub struct Canvas(ObjectSubclass<imp::Canvas>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Canvas {
    pub(super) fn new(editor: &Store<Editor>) -> Self {
        let canvas: Self = glib::Object::builder()
            .property("focusable", true)
            .property("hexpand", true)
            .property("vexpand", true)
            .build();
        // Set only here, so it cannot already be set.
        let _ = canvas.imp().editor.set(editor.clone());
        canvas.update_property(&[gtk::accessible::Property::Label(&fl!("label-canvas"))]);
        editor.subscribe(glib::clone!(
            #[weak]
            canvas,
            move |editor| {
                if let Some(in_place) = canvas.imp().in_place.get() {
                    in_place.follow(editor);
                }
                canvas.describe(editor);
                canvas.queue_resize();
                canvas.queue_draw();
            }
        ));
        canvas.add_pointer_controllers();
        canvas.add_key_controller();
        canvas.add_menu();
        canvas.add_in_place();
        canvas
    }

    fn editor(&self) -> &Store<Editor> {
        self.imp().editor.get().expect("set by Canvas::new")
    }

    /// Where the label is, or `None` without one.
    pub(super) fn view(&self) -> Option<View> {
        let editor = self.editor().snapshot();
        let size = editor.document()?.size();
        Some(View::new(
            editor.zoom,
            size,
            f64::from(self.width()),
            f64::from(self.height()),
        ))
    }

    pub(super) fn press(&self, point: Point) {
        self.grab_focus();
        if let Some(view) = self.view() {
            self.editor().update(|editor| editor.press(view, point));
        }
    }

    pub(super) fn drag_by(&self, dx: f64, dy: f64, keep: bool) {
        if let Some(view) = self.view() {
            self.editor()
                .update(|editor| editor.drag(view, dx, dy, keep));
        }
    }

    pub(super) fn release(&self) {
        self.editor().update(Editor::release);
    }

    /// Shape the pointer after what a press at `point` would do.
    pub(super) fn show_cursor(&self, point: Point) {
        let hover = self.view().map_or(Hover::Nothing, |view| {
            self.editor().snapshot().hover(view, point)
        });
        self.set_cursor_from_name(cursor_name(hover));
    }

    /// Zoom by steps, keeping the label point under `anchor` where it is.
    /// Without one, from the keyboard or a button, the middle of what is shown
    /// stays in place and the selection stays visible.
    pub(super) fn zoom(&self, steps: f64, anchor: Option<Point>) {
        let Some(view) = self.view() else { return };
        let zoom = Zoom::stepped(view.scale, steps);
        let reveal_selection = anchor.is_none();
        // Several steps may come before the view is put back: the first one saw
        // the canvas as it was on screen.
        if self.imp().anchor.get().is_none()
            && let Some((horizontal, vertical)) = self.adjustments()
        {
            let scrolled = Point {
                x: horizontal.value(),
                y: vertical.value(),
            };
            let point = anchor.unwrap_or(Point {
                x: scrolled.x + horizontal.page_size() / 2.0,
                y: scrolled.y + vertical.page_size() / 2.0,
            });
            self.imp().anchor.set(Some(Anchor {
                shown: Point {
                    x: point.x - scrolled.x,
                    y: point.y - scrolled.y,
                },
                label: view.to_label(point),
                reveal_selection,
            }));
        }
        self.editor().update(|editor| editor.zoom = zoom);
    }

    /// Scroll so that what a zoom had to keep in place is where it was.
    fn restore(&self) {
        // Another zoom step may still be waiting for its size.
        let allocated = |orientation, size| self.measure(orientation, -1).0 <= size;
        if !allocated(gtk::Orientation::Horizontal, self.width())
            || !allocated(gtk::Orientation::Vertical, self.height())
        {
            return;
        }
        let Some(anchor) = self.imp().anchor.take() else {
            return;
        };
        if let (Some(view), Some((horizontal, vertical))) = (self.view(), self.adjustments()) {
            let now = view.to_screen(anchor.label.0, anchor.label.1);
            horizontal.set_value(now.x - anchor.shown.x);
            vertical.set_value(now.y - anchor.shown.y);
        }
        if anchor.reveal_selection {
            self.reveal_selection();
        }
    }

    pub(super) fn zoom_to_fit(&self) {
        // The whole label will show: there is nothing to scroll back to.
        self.imp().anchor.set(None);
        self.editor().update(|editor| editor.zoom = Zoom::Fit);
    }

    /// Those of the scrolled window around the canvas.
    fn adjustments(&self) -> Option<(gtk::Adjustment, gtk::Adjustment)> {
        let scrolled = self
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()?;
        Some((scrolled.hadjustment(), scrolled.vadjustment()))
    }

    /// Scroll so that the selected object is visible.
    fn reveal_selection(&self) {
        let editor = self.editor().snapshot();
        let (Some(view), Some(object), Some((horizontal, vertical))) =
            (self.view(), editor.selected(), self.adjustments())
        else {
            return;
        };
        let bounds = object.bounds();
        let from = view.to_screen(bounds.x, bounds.y);
        let to = view.to_screen(bounds.right(), bounds.bottom());
        scroll_to(&horizontal, from.x, to.x);
        scroll_to(&vertical, from.y, to.y);
    }

    fn add_pointer_controllers(&self) {
        let drag = gtk::GestureDrag::new();
        drag.connect_drag_begin(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            move |gesture, x, y| {
                if canvas.in_text(Point { x, y }) {
                    gesture.set_state(gtk::EventSequenceState::Denied);
                    return;
                }
                // Otherwise a touch also scrolls the canvas.
                gesture.set_state(gtk::EventSequenceState::Claimed);
                canvas.press(Point { x, y });
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            move |gesture, dx, dy| {
                let shift = gesture
                    .current_event_state()
                    .contains(gdk::ModifierType::SHIFT_MASK);
                canvas.drag_by(dx, dy, shift);
            }
        ));
        drag.connect_drag_end(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            move |gesture, dx, dy| {
                canvas.release();
                // The object may have left the pointer, or come under it.
                if let Some((x, y)) = gesture.start_point() {
                    canvas.show_cursor(Point {
                        x: x + dx,
                        y: y + dy,
                    });
                }
            }
        ));
        // A second press of a double click edits the text under it.
        let click = gtk::GestureClick::new();
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            move |_, presses, x, y| {
                if presses == 2 && !canvas.in_text(Point { x, y }) {
                    if let Some(view) = canvas.view() {
                        // The release that chooses the cell comes later.
                        canvas
                            .editor()
                            .update(|editor| editor.select_cell_at(view, Point { x, y }));
                    }
                    // After the press itself, which gives the canvas the focus.
                    glib::idle_add_local_once(glib::clone!(
                        #[weak]
                        canvas,
                        move || canvas.edit_text()
                    ));
                }
            }
        ));
        self.add_controller(click.clone());
        self.add_controller(drag.clone());
        click.group_with(&drag);

        let secondary = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        secondary.connect_pressed(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            move |_, _, x, y| {
                if !canvas.in_text(Point { x, y }) {
                    canvas.open_menu(Point { x, y });
                }
            }
        ));
        self.add_controller(secondary);

        let pointer = std::rc::Rc::new(std::cell::Cell::new(Point::default()));
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            #[strong]
            pointer,
            move |motion, x, y| {
                pointer.set(Point { x, y });
                // What was grabbed keeps its cursor until it is released,
                // even when the pointer outruns it.
                if !motion
                    .current_event_state()
                    .contains(gdk::ModifierType::BUTTON1_MASK)
                {
                    canvas.show_cursor(Point { x, y });
                }
            }
        ));
        self.add_controller(motion);

        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        wheel.connect_scroll(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |wheel, _, dy| {
                if !wheel
                    .current_event_state()
                    .contains(gdk::ModifierType::CONTROL_MASK)
                {
                    return glib::Propagation::Proceed;
                }
                canvas.zoom(-dy, Some(pointer.get()));
                glib::Propagation::Stop
            }
        ));
        self.add_controller(wheel);
    }

    fn add_menu(&self) {
        let objects = gio::Menu::new();
        objects.append(Some(&fl!("duplicate-mnemonic")), Some("win.duplicate"));
        objects.append(Some(&fl!("delete-mnemonic")), Some("win.delete"));
        let order = gio::Menu::new();
        order.append(
            Some(&fl!("bring-to-front-mnemonic")),
            Some("win.bring-to-front"),
        );
        order.append(
            Some(&fl!("send-to-back-mnemonic")),
            Some("win.send-to-back"),
        );
        let model = gio::Menu::new();
        model.append_section(None, &objects);
        model.append_section(None, &order);
        let menu = gtk::PopoverMenu::from_model(Some(&model));
        menu.set_has_arrow(false);
        menu.set_halign(gtk::Align::Start);
        menu.set_parent(self);
        // Set only here, so it cannot already be set.
        let _ = self.imp().menu.set(menu);
    }

    /// Select what is under `point` and offer what can be done with it.
    pub(super) fn open_menu(&self, point: Point) {
        self.press(point);
        self.release();
        self.show_menu(point);
    }

    fn show_menu(&self, at: Point) {
        let selected = self.editor().snapshot().selected().is_some();
        if let Some(menu) = self.imp().menu.get()
            && selected
            && self.is_mapped()
        {
            let at = gdk::Rectangle::new(at.x as i32, at.y as i32, 1, 1);
            menu.set_pointing_to(Some(&at));
            menu.popup();
        }
    }

    fn add_in_place(&self) {
        let in_place = InPlace::new(self.editor());
        in_place.field.set_parent(self);

        let keys = gtk::EventControllerKey::new();
        // Before the field, which has no use for them.
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| {
                let tab = matches!(key, gdk::Key::Tab | gdk::Key::ISO_Left_Tab);
                if tab {
                    let back = key == gdk::Key::ISO_Left_Tab
                        || modifiers.contains(gdk::ModifierType::SHIFT_MASK);
                    canvas.type_next_cell(!back);
                    return glib::Propagation::Stop;
                }
                // Enter alone starts a new line.
                let done = key == gdk::Key::Escape
                    || (matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
                        && modifiers.contains(gdk::ModifierType::CONTROL_MASK));
                if done {
                    canvas.stop_typing();
                    canvas.grab_focus();
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
        ));
        in_place.field.add_controller(keys);

        let focus = gtk::EventControllerFocus::new();
        focus.connect_leave(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            move |_| {
                // Once the focus has arrived where it goes.
                glib::idle_add_local_once(glib::clone!(
                    #[weak]
                    canvas,
                    move || canvas.stop_typing_elsewhere()
                ));
            }
        ));
        in_place.field.add_controller(focus);
        // Set only here, so it cannot already be set.
        let _ = self.imp().in_place.set(in_place);
    }

    /// What is being typed on the label.
    fn typing(&self) -> Option<in_place::Target> {
        self.imp().in_place.get().and_then(|typed| typed.target())
    }

    /// Type in the cell that follows, and end the typing past the last one.
    fn type_next_cell(&self, forward: bool) {
        let editor = self.editor().snapshot();
        let next =
            self.typing()
                .and_then(|(id, cell)| match &editor.document()?.object(id)?.content {
                    Content::Table(table) => table.next(cell?, forward),
                    _ => None,
                });
        self.stop_typing();
        match next {
            Some(cell) => {
                self.editor()
                    .update(|editor| editor.select_cell(Some(cell)));
                self.type_text();
            }
            None => {
                self.grab_focus();
            }
        }
    }

    /// Type the selected text on the label, or the chosen cell of a table, the
    /// first one without a choice. `false` when there is no text to type.
    pub(super) fn type_text(&self) -> bool {
        let table = matches!(
            self.editor().snapshot().selected().map(|o| &o.content),
            Some(Content::Table(_))
        );
        if table && self.editor().snapshot().cell().is_none() {
            self.editor()
                .update(|editor| editor.select_cell(Some((0, 0))));
        }
        let editor = self.editor().snapshot();
        let started = self
            .imp()
            .in_place
            .get()
            .is_some_and(|in_place| in_place.start(&editor));
        if started {
            self.queue_resize();
            self.queue_draw();
        }
        started
    }

    /// The field laid over a text while it is typed.
    #[cfg(test)]
    pub(super) fn text_field(&self) -> gtk::TextView {
        self.imp().in_place.get().expect("added").field.clone()
    }

    fn stop_typing(&self) {
        if let Some(in_place) = self.imp().in_place.get() {
            in_place.stop();
            self.queue_resize();
            self.queue_draw();
        }
    }

    /// Stop typing when the focus went to something else: switching to another
    /// window leaves it where it was.
    fn stop_typing_elsewhere(&self) {
        let Some(in_place) = self.imp().in_place.get() else {
            return;
        };
        let focus = self.root().and_then(|root| root.focus());
        if !focus.is_some_and(|focus| in_place.holds(&focus)) {
            self.stop_typing();
        }
    }

    /// Whether `point` is on the text being typed.
    fn in_text(&self, point: Point) -> bool {
        let picked = self.pick(point.x, point.y, gtk::PickFlags::DEFAULT);
        self.imp()
            .in_place
            .get()
            .zip(picked)
            .is_some_and(|(in_place, picked)| in_place.holds(&picked))
    }

    fn place_text(&self) {
        let editor = self.editor().snapshot();
        let Some(in_place) = self.imp().in_place.get() else {
            return;
        };
        let Some(target) = in_place.target() else {
            return;
        };
        let (Some(view), Some(mut typed)) = (self.view(), in_place::typed(&editor, target)) else {
            return;
        };
        // The cells of a table share a size, which the field cannot find alone.
        if typed.text.size.is_none()
            && let Some(object) = editor.selected()
            && let Content::Table(table) = &object.content
        {
            let mut renderer = self.imp().renderer.borrow_mut();
            typed.text.size = Document::table_font_size(
                table,
                object.frame.width,
                object.frame.height,
                renderer.get_or_insert_with(TextRenderer::new),
            )
            .ok()
            .flatten();
        }
        in_place.place(view, &typed);
    }

    /// Edit the content of the selection.
    fn edit_text(&self) {
        // Refused when there is no window, or no text selected.
        let _ = self.activate_action("win.edit-text", None);
    }

    fn add_key_controller(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| canvas.key(key, modifiers)
        ));
        self.add_controller(keys);
    }

    /// The keyboard equivalent of selecting, moving and resizing.
    pub(super) fn key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> glib::Propagation {
        // Keys the text being typed did not use are not commands on objects.
        let typing = self.typing().is_some();
        // Those are the shortcuts of the window.
        if typing || modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
            return glib::Propagation::Proceed;
        }
        let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let resize = modifiers.contains(gdk::ModifierType::ALT_MASK);
        let step = Length::from_um(if shift { 100 } else { 1_000 });
        let none = Length::ZERO;
        let back = Length::ZERO - step;
        let used = match key {
            gdk::Key::Tab | gdk::Key::ISO_Left_Tab => {
                let forward = key == gdk::Key::Tab && !shift;
                self.editor().update(|editor| editor.select_next(forward))
            }
            gdk::Key::Return | gdk::Key::KP_Enter => {
                let text = matches!(
                    self.editor().snapshot().selected().map(|o| &o.content),
                    Some(Content::Text(_) | Content::Code(_) | Content::Table(_))
                );
                if text {
                    self.edit_text();
                }
                text
            }
            gdk::Key::Menu => self.menu_at_selection(),
            gdk::Key::F10 if shift => self.menu_at_selection(),
            gdk::Key::Escape if self.editor().snapshot().cell().is_some() => {
                self.editor().update(|editor| editor.select_cell(None));
                true
            }
            gdk::Key::Escape => {
                let selected = self.editor().snapshot().selected().is_some();
                if selected {
                    self.editor().update(|editor| editor.select(None));
                }
                selected
            }
            gdk::Key::Left | gdk::Key::Right | gdk::Key::Up | gdk::Key::Down => {
                let (dx, dy) = match key {
                    gdk::Key::Left => (back, none),
                    gdk::Key::Right => (step, none),
                    gdk::Key::Up => (none, back),
                    _ => (none, step),
                };
                let selected = self.editor().snapshot().selected().is_some();
                if selected {
                    self.editor().update(|editor| {
                        if resize {
                            editor.grow(dx, dy);
                        } else {
                            editor.nudge(dx, dy);
                        }
                    });
                }
                selected
            }
            _ => false,
        };
        if used {
            self.reveal_selection();
            glib::Propagation::Stop
        } else {
            // Tab past the last object, and arrows without a selection, move the
            // focus or scroll as they do elsewhere.
            glib::Propagation::Proceed
        }
    }

    /// The context menu from the keyboard, at the middle of the selection.
    fn menu_at_selection(&self) -> bool {
        let editor = self.editor().snapshot();
        let (Some(view), Some(object)) = (self.view(), editor.selected()) else {
            return false;
        };
        let frame = object.frame;
        self.show_menu(view.to_screen(frame.x + frame.width.half(), frame.y + frame.height.half()));
        true
    }

    /// What a screen reader announces.
    fn describe(&self, editor: &Editor) {
        let description = match (editor.document(), editor.selected()) {
            (None, _) => fl!("no-label"),
            (Some(document), None) => fl!(
                "label-of-width-by-length-nothing-selected",
                width = document.width.to_string(),
                length = document.length.to_string()
            ),
            (Some(_), Some(object)) => fl!(
                "object-selected-width-by-height",
                object = kind(object).to_string(),
                width = object.frame.width.rounded().to_string(),
                height = object.frame.height.rounded().to_string()
            ),
        };
        self.update_property(&[gtk::accessible::Property::Description(&description)]);
    }

    /// Draw what is not already drawn, and forget the removed objects.
    fn prepare(&self, document: &Document, editor: &Editor) {
        let mut drawn = self.imp().drawn.borrow_mut();
        drawn.retain(|id, _| document.object(*id).is_some());
        let target = self.typing();
        for object in document.objects() {
            let size = (object.frame.width, object.frame.height);
            let blank = target
                .filter(|(id, _)| *id == object.id())
                .and_then(|(_, cell)| cell);
            if drawn.get(&object.id()).is_some_and(|old| {
                // While a text is resized, its picture is stretched rather than
                // fitted again at every motion of the pointer.
                old.content == object.content
                    && old.blank == blank
                    && (old.size == size || editor.resizing(object.id()))
            }) {
                continue;
            }
            let mut renderer = self.imp().renderer.borrow_mut();
            let renderer = renderer.get_or_insert_with(TextRenderer::new);
            let without = blank.and_then(|cell| without_text(object, cell, renderer));
            let texture = picture(
                without.as_ref().unwrap_or(object),
                document.background,
                Media::for_width(document.width).map_or(PRINT_DPI, |media| media.dpi),
                renderer,
            );
            drawn.insert(
                object.id(),
                Drawn {
                    content: object.content.clone(),
                    blank,
                    size,
                    texture,
                },
            );
        }
    }

    fn draw(&self, snapshot: &gtk::Snapshot) {
        let editor = self.editor().snapshot();
        let (Some(document), Some(view)) = (editor.document(), self.view()) else {
            return;
        };
        self.prepare(document, &editor);
        let (width, height) = document.size();
        let tape = screen_rect(view, Length::ZERO, Length::ZERO, width, height);

        let color = document.background;
        snapshot.append_color(&rgb(color.red, color.green, color.blue, 1.0), &tape);
        draw_print_area(snapshot, view, document);
        outline(snapshot, &tape, 1.0, &rgb(119, 118, 123, 1.0));
        draw_margins(snapshot, view, document);
        let typing = self.typing();
        for object in document.objects() {
            // The field shows it instead.
            // A table still shows its lines and other cells.
            if typing != Some((object.id(), None)) {
                self.draw_object(snapshot, view, object);
            }
        }
        // No handles while typing: they would be in the way of the pointer.
        if let Some(object) = editor.selected() {
            if typing.is_none() {
                draw_selection(snapshot, view, object);
            }
            if let Some(cell) = editor.cell() {
                draw_cell(snapshot, view, object, cell);
            }
        }
        if self.state_flags().contains(gtk::StateFlags::FOCUS_VISIBLE) {
            let ring = graphene::Rect::new(
                tape.x() - 6.0,
                tape.y() - 6.0,
                tape.width() + 12.0,
                tape.height() + 12.0,
            );
            outline(snapshot, &ring, 2.0, &accent());
        }
        self.draw_dimensions(snapshot, &tape, width, height);
    }

    fn draw_object(&self, snapshot: &gtk::Snapshot, view: View, object: &Object) {
        let width = view.pixels(object.frame.width) as f32;
        let height = view.pixels(object.frame.height) as f32;
        let center = view.to_screen(
            object.frame.x + object.frame.width.half(),
            object.frame.y + object.frame.height.half(),
        );
        let bounds = graphene::Rect::new(-width / 2.0, -height / 2.0, width, height);
        snapshot.save();
        snapshot.translate(&graphene::Point::new(center.x as f32, center.y as f32));
        snapshot.rotate(f32::from(object.rotation.degrees()));
        let drawn = self.imp().drawn.borrow();
        match drawn
            .get(&object.id())
            .and_then(|drawn| drawn.texture.as_ref())
        {
            Some(texture) => {
                snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Trilinear, &bounds);
            }
            None => {
                dashed(snapshot, &bounds, &rgb(192, 28, 40, 1.0));
                let warning = self.create_pango_layout(Some(&fl!("cannot-be-drawn")));
                snapshot.save();
                snapshot.translate(&graphene::Point::new(bounds.x() + 2.0, bounds.y()));
                snapshot.append_layout(&warning, &rgb(192, 28, 40, 1.0));
                snapshot.restore();
            }
        }
        snapshot.restore();
    }

    /// The size of the label, above it and on its left.
    fn draw_dimensions(
        &self,
        snapshot: &gtk::Snapshot,
        tape: &graphene::Rect,
        width: Length,
        height: Length,
    ) {
        let color = self.color();
        let across = self.create_pango_layout(Some(&width.to_string()));
        let (text_width, text_height) = across.pixel_size();
        snapshot.save();
        snapshot.translate(&graphene::Point::new(
            tape.x() + (tape.width() - text_width as f32) / 2.0,
            tape.y() - text_height as f32 - 10.0,
        ));
        snapshot.append_layout(&across, &color);
        snapshot.restore();

        let down = self.create_pango_layout(Some(&height.to_string()));
        let (text_width, text_height) = down.pixel_size();
        snapshot.save();
        snapshot.translate(&graphene::Point::new(
            tape.x() - text_height as f32 - 10.0,
            tape.y() + (tape.height() + text_width as f32) / 2.0,
        ));
        snapshot.rotate(-90.0);
        snapshot.append_layout(&down, &color);
        snapshot.restore();
    }
}

/// Mark the chosen cell of a table.
fn draw_cell(snapshot: &gtk::Snapshot, view: View, object: &Object, (row, column): Position) {
    let Content::Table(table) = &object.content else {
        return;
    };
    let Some(cell) = table.cell_at(row, column) else {
        return;
    };
    let frame = object.frame;
    let (left, top, width, height) = table.cell_bounds(cell, frame.width, frame.height);
    let center = view.to_screen(frame.x + frame.width.half(), frame.y + frame.height.half());
    let pixels = |length| view.pixels(length) as f32;
    let bounds = graphene::Rect::new(
        pixels(left) - pixels(frame.width) / 2.0,
        pixels(top) - pixels(frame.height) / 2.0,
        pixels(width),
        pixels(height),
    );
    snapshot.save();
    snapshot.translate(&graphene::Point::new(center.x as f32, center.y as f32));
    snapshot.rotate(f32::from(object.rotation.degrees()));
    outline(snapshot, &bounds, 3.0, &accent());
    snapshot.restore();
}

/// The CSS name of the cursor, `None` being the usual arrow.
fn cursor_name(hover: Hover) -> Option<&'static str> {
    match hover {
        Hover::Nothing => None,
        Hover::Object => Some("move"),
        Hover::Side(Direction::Horizontal) => Some("ew-resize"),
        Hover::Side(Direction::Vertical) => Some("ns-resize"),
        Hover::Side(Direction::Falling) => Some("nwse-resize"),
        Hover::Side(Direction::Rising) => Some("nesw-resize"),
        Hover::End => Some("crosshair"),
    }
}

/// Show the range from `from` to `to`. One larger than the view is left where
/// it is as long as part of it shows: moving to its edge would lose its middle.
fn scroll_to(adjustment: &gtk::Adjustment, from: f64, to: f64) {
    let (start, page) = (adjustment.value(), adjustment.page_size());
    if to - from <= page || to < start || from > start + page {
        adjustment.clamp_page(from, to);
    }
}

pub(super) fn kind(object: &Object) -> String {
    match object.content {
        Content::Text(_) => fl!("text"),
        Content::Image(_) => fl!("image"),
        Content::Line(_) => fl!("line"),
        Content::Frame(_) => fl!("frame"),
        Content::Code(ref code) => inspector::code::name(code.symbology),
        Content::Table(_) => fl!("table"),
        Content::Shape(shape) => match shape.kind {
            ShapeKind::Rectangle => fl!("rectangle"),
            ShapeKind::Ellipse => fl!("ellipse"),
            ShapeKind::Triangle => fl!("triangle"),
        },
    }
}

/// The table without the text of a cell, the others keeping their size.
fn without_text(object: &Object, cell: Position, renderer: &mut TextRenderer) -> Option<Object> {
    let Content::Table(table) = &object.content else {
        return None;
    };
    let mut table = table.clone();
    if table.size.is_none() {
        let (width, height) = (object.frame.width, object.frame.height);
        table.size = Document::table_font_size(&table, width, height, renderer)
            .ok()
            .flatten();
    }
    table.set_cell_text(cell, String::new());
    let mut object = object.clone();
    object.content = Content::Table(table);
    Some(object)
}

/// The resolution of most printers, for a label of an unknown tape.
const PRINT_DPI: u16 = 180;

/// The dots of an object, black on nothing, except what a white fill hides: that
/// shows the colour of the tape.
fn picture(
    object: &Object,
    tape: Color,
    print_dpi: u16,
    renderer: &mut TextRenderer,
) -> Option<gdk::Texture> {
    let (width, height) = (object.frame.width, object.frame.height);
    let longest = width.max(height).mm();
    let dpi = match object.content {
        // A code grows by whole dots: at another resolution than the printer's,
        // it would not have the size it prints at.
        Content::Code(_) => print_dpi,
        _ => SCREEN_DPI.min(MAX_DOTS * 25.4 / longest).max(1.0) as u16,
    };
    let bitmap = Document::render_content(&object.content, width, height, dpi, renderer).ok()?;
    let hidden = Document::hidden_area(&object.content, width, height, dpi);
    Some(texture(&bitmap, hidden.as_ref().map(|area| (area, tape))))
}

/// The dots of `bitmap`, black on nothing, over `hidden` in its colour.
pub(super) fn texture(bitmap: &LabelBitmap, hidden: Option<(&LabelBitmap, Color)>) -> gdk::Texture {
    let (width, height) = (bitmap.width(), bitmap.height());
    let mut pixels = vec![0; width as usize * height as usize * 4];
    for y in 0..height {
        for x in 0..width {
            let at = (y as usize * width as usize + x as usize) * 4;
            if bitmap.get_pixel(x, y) {
                pixels[at + 3] = 255;
            } else if let Some((area, color)) = hidden
                && area.get_pixel(x, y)
            {
                pixels[at..at + 4].copy_from_slice(&[color.red, color.green, color.blue, 255]);
            }
        }
    }
    gdk::MemoryTexture::new(
        width as i32,
        height as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(pixels),
        width as usize * 4,
    )
    .upcast()
}

fn rgb(red: u8, green: u8, blue: u8, alpha: f32) -> gdk::RGBA {
    gdk::RGBA::new(
        f32::from(red) / 255.0,
        f32::from(green) / 255.0,
        f32::from(blue) / 255.0,
        alpha,
    )
}

fn accent() -> gdk::RGBA {
    rgb(28, 113, 216, 1.0)
}

fn screen_rect(view: View, x: Length, y: Length, width: Length, height: Length) -> graphene::Rect {
    let origin = view.to_screen(x, y);
    graphene::Rect::new(
        origin.x as f32,
        origin.y as f32,
        view.pixels(width) as f32,
        view.pixels(height) as f32,
    )
}

fn outline(snapshot: &gtk::Snapshot, bounds: &graphene::Rect, width: f32, color: &gdk::RGBA) {
    snapshot.append_border(
        &gsk::RoundedRect::from_rect(*bounds, 0.0),
        &[width; 4],
        &[*color; 4],
    );
}

fn dashed(snapshot: &gtk::Snapshot, bounds: &graphene::Rect, color: &gdk::RGBA) {
    let path = gsk::PathBuilder::new();
    path.add_rect(bounds);
    let stroke = gsk::Stroke::new(1.0);
    stroke.set_dash(&[4.0, 3.0]);
    snapshot.append_stroke(&path.to_path(), &stroke, color);
}

/// Shade the edges of the tape that the print head does not reach.
fn draw_print_area(snapshot: &gtk::Snapshot, view: View, document: &Document) {
    let Some(media) = Media::for_width(document.width) else {
        return;
    };
    let (width, height) = document.size();
    let edge = media.edge();
    let shade = rgb(119, 118, 123, 0.3);
    let bands = match document.orientation {
        // The tape runs across the screen.
        Orientation::Horizontal => [
            (Length::ZERO, Length::ZERO, width, edge),
            (Length::ZERO, height - edge, width, edge),
        ],
        Orientation::Vertical => [
            (Length::ZERO, Length::ZERO, edge, height),
            (width - edge, Length::ZERO, edge, height),
        ],
    };
    for (x, y, width, height) in bands {
        snapshot.append_color(&shade, &screen_rect(view, x, y, width, height));
    }
}

fn draw_margins(snapshot: &gtk::Snapshot, view: View, document: &Document) {
    let (width, height) = document.size();
    let margins = document.margins;
    let inside = screen_rect(
        view,
        margins.left,
        margins.top,
        width - margins.left - margins.right,
        height - margins.top - margins.bottom,
    );
    dashed(snapshot, &inside, &rgb(119, 118, 123, 0.8));
}

/// A frame and eight handles: recognisable by shape, not by colour alone.
fn draw_selection(snapshot: &gtk::Snapshot, view: View, object: &Object) {
    let white = rgb(255, 255, 255, 1.0);
    let corners = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
        .map(|(x, y)| drag::handle_position(view, object, Handle { x, y }));
    let path = gsk::PathBuilder::new();
    path.move_to(corners[0].x as f32, corners[0].y as f32);
    for corner in &corners[1..] {
        path.line_to(corner.x as f32, corner.y as f32);
    }
    path.close();
    let path = path.to_path();
    // A box around a line would cover it: its two ends are enough.
    if !matches!(object.content, Content::Line(_)) {
        // A white halo keeps the frame visible on black ink.
        snapshot.append_stroke(&path, &gsk::Stroke::new(4.0), &white);
        snapshot.append_stroke(&path, &gsk::Stroke::new(2.0), &accent());
    }

    for handle in drag::handles(object) {
        let at = drag::handle_position(view, object, *handle);
        let square = graphene::Rect::new(
            at.x as f32 - HANDLE_SIZE / 2.0,
            at.y as f32 - HANDLE_SIZE / 2.0,
            HANDLE_SIZE,
            HANDLE_SIZE,
        );
        snapshot.append_color(&white, &square);
        outline(snapshot, &square, 2.0, &accent());
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::document::{Fill, Shape};
    use crate::document::{Image, Rect};

    fn mm(value: f64) -> Length {
        Length::from_mm(value)
    }

    /// A canvas with a label, without a window.
    fn canvas(contents: Vec<Content>) -> (Canvas, Store<Editor>) {
        let store = Store::<Editor>::default();
        let mut document = Document::new(mm(12.0), mm(50.0));
        for content in contents {
            document.add(Rect::new(mm(5.0), mm(2.0), mm(10.0), mm(6.0)), content);
        }
        store.update(|editor| editor.open(document));
        let canvas = Canvas::new(&store);
        canvas.allocate(600, 300, -1, None);
        (canvas, store)
    }

    fn image(data: &[u8]) -> Content {
        Content::Image(Image {
            name: String::new(),
            data: Arc::new(data.to_vec()),
        })
    }

    const SQUARE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">
        <rect width="8" height="8" fill="black"/></svg>"#;

    fn drawn(canvas: &Canvas) -> (usize, usize) {
        let drawn = canvas.imp().drawn.borrow();
        let failed = drawn.values().filter(|drawn| drawn.texture.is_none());
        (drawn.len(), failed.count())
    }

    fn snapshot(canvas: &Canvas) -> bool {
        let snapshot = gtk::Snapshot::new();
        canvas.draw(&snapshot);
        snapshot.to_node().is_some()
    }

    #[gtk::test]
    fn the_cursor_changes_over_an_object_and_its_handles() {
        let (canvas, editor) = canvas(Vec::new());
        editor.update(Editor::add_text);
        let view = canvas.view().expect("a label");
        let frame = editor.snapshot().selected().expect("added").frame;
        let cursor = |point| {
            canvas.show_cursor(point);
            canvas.cursor().and_then(|cursor| cursor.name())
        };

        let middle = view.to_screen(frame.x + frame.width.half(), frame.y + frame.height.half());
        assert_eq!(cursor(middle).as_deref(), Some("move"));
        let corner = view.to_screen(frame.right(), frame.bottom());
        assert_eq!(cursor(corner).as_deref(), Some("nwse-resize"));
        assert_eq!(cursor(Point::default()), None);
    }

    #[rstest::rstest]
    #[case::white(Fill::White, [255, 255])]
    #[case::none(Fill::None, [255, 0])]
    fn a_white_fill_is_drawn_over_what_is_behind(#[case] fill: Fill, #[case] expected: [u8; 2]) {
        gtk::test_synced(move || {
            let mm = Length::from_mm;
            let mut document = Document::new(mm(12.0), mm(50.0));
            let id = document.add(
                crate::document::Rect::new(mm(0.0), mm(0.0), mm(8.0), mm(8.0)),
                Content::Shape(Shape {
                    kind: ShapeKind::Rectangle,
                    outline: mm(0.5),
                    pattern: crate::document::Pattern::Solid,
                    fill,
                }),
            );

            let object = document.object(id).expect("added");
            let texture =
                picture(object, document.background, 180, &mut TextRenderer::new()).expect("drawn");

            let (width, height) = (texture.width() as usize, texture.height() as usize);
            let mut pixels = vec![0; width * height * 4];
            texture.download(&mut pixels, width * 4);
            // Its alpha, on the outline and in the middle.
            let alpha = |x: usize, y: usize| pixels[(y * width + x) * 4 + 3];
            assert_eq!([alpha(0, 0), alpha(width / 2, height / 2)], expected);
        });
    }

    #[gtk::test]
    fn scrolling_shows_an_object_without_losing_the_middle_of_a_large_one() {
        let adjustment = gtk::Adjustment::new(100.0, 0.0, 1000.0, 1.0, 10.0, 200.0);
        let shown = |from, to| {
            adjustment.set_value(100.0);
            scroll_to(&adjustment, from, to);
            adjustment.value()
        };

        assert_eq!(shown(150.0, 250.0), 100.0);
        assert_eq!(shown(400.0, 450.0), 250.0);
        assert_eq!(shown(50.0, 500.0), 100.0);
        assert_eq!(shown(600.0, 900.0), 600.0);
    }

    #[gtk::test]
    fn an_empty_label_is_drawn() {
        let (canvas, _) = canvas(Vec::new());

        assert!(snapshot(&canvas));
        assert_eq!(drawn(&canvas), (0, 0));
    }

    #[gtk::test]
    fn texts_and_images_are_drawn_and_a_broken_one_is_marked() {
        let text = Content::Text(crate::document::Text {
            content: "Port 1".into(),
            ..Default::default()
        });
        let (canvas, store) = canvas(vec![text, image(SQUARE), image(b"broken")]);
        store.update(|editor| editor.select_next(true));

        assert!(snapshot(&canvas));

        // Text depends on the fonts of the machine: only that it was attempted
        // is checked, the broken image being the one certain failure.
        assert_eq!(drawn(&canvas).0, 3);
        assert!(drawn(&canvas).1 >= 1);
    }

    #[gtk::test]
    fn a_picture_is_stretched_while_resizing_and_redrawn_after() {
        let (canvas, store) = canvas(vec![image(SQUARE)]);
        snapshot(&canvas);
        let drawn_size = || {
            let drawn = canvas.imp().drawn.borrow();
            drawn.values().next().expect("one picture").size
        };
        let start = drawn_size();
        store.update(|editor| editor.select_next(true));
        let view = canvas.view().expect("a label");

        // The right handle.
        canvas.press(view.to_screen(mm(15.0), mm(5.0)));
        canvas.drag_by(view.pixels(mm(4.0)), 0.0, false);
        snapshot(&canvas);
        assert_eq!(drawn_size(), start);

        canvas.release();
        snapshot(&canvas);
        // An image keeps its proportions.
        assert_eq!(drawn_size(), (mm(14.0), mm(8.4)));
    }

    #[gtk::test]
    fn the_pointer_selects_and_moves_an_object_where_it_is_drawn() {
        let (canvas, store) = canvas(vec![image(SQUARE)]);
        let view = canvas.view().expect("a label");

        canvas.press(view.to_screen(mm(10.0), mm(5.0)));
        canvas.drag_by(view.pixels(mm(3.0)), 0.0, false);
        canvas.release();

        let editor = store.snapshot();
        assert_eq!(
            editor.selected().map(|object| object.frame.x),
            Some(mm(8.0))
        );
    }

    #[gtk::test]
    fn a_secondary_click_selects_what_is_under_it() {
        let (canvas, store) = canvas(vec![image(SQUARE)]);
        let view = canvas.view().expect("a label");

        canvas.open_menu(view.to_screen(mm(10.0), mm(5.0)));

        assert!(store.snapshot().selected().is_some());
        assert!(!store.snapshot().can_undo(), "nothing was moved");
    }

    #[gtk::test]
    fn zooming_keeps_the_geometry_of_the_label() {
        let (canvas, store) = canvas(vec![image(SQUARE)]);
        let fitted = canvas.view().expect("a label").scale;
        let document = store.snapshot().document().cloned();

        canvas.zoom(1.0, None);
        assert_eq!(canvas.view().expect("a label").scale, fitted * 1.25);
        let (width, ..) = canvas.measure(gtk::Orientation::Horizontal, -1);
        assert!(f64::from(width) > 50.0 * fitted);

        canvas.zoom_to_fit();
        assert_eq!(canvas.view().expect("a label").scale, fitted);
        assert_eq!(store.snapshot().document().cloned(), document);
    }

    #[gtk::test]
    fn the_keyboard_selects_moves_resizes_and_deselects() {
        let (canvas, store) = canvas(vec![image(SQUARE)]);
        let press = |key, modifiers| canvas.key(key, modifiers);
        let frame = || store.snapshot().selected().map(|object| object.frame);
        let none = gdk::ModifierType::empty();

        assert_eq!(press(gdk::Key::Right, none), glib::Propagation::Proceed);
        assert_eq!(press(gdk::Key::Tab, none), glib::Propagation::Stop);
        press(gdk::Key::Right, none);
        press(gdk::Key::Down, gdk::ModifierType::SHIFT_MASK);
        press(gdk::Key::Right, gdk::ModifierType::ALT_MASK);

        assert_eq!(
            frame(),
            Some(Rect::new(mm(6.0), mm(2.1), mm(11.0), mm(6.6)))
        );
        assert_eq!(press(gdk::Key::Escape, none), glib::Propagation::Stop);
        assert_eq!(frame(), None);
        assert_eq!(press(gdk::Key::Escape, none), glib::Propagation::Proceed);
    }

    #[gtk::test]
    fn tab_leaves_the_canvas_after_the_last_object() {
        let (canvas, _) = canvas(vec![image(SQUARE)]);
        let none = gdk::ModifierType::empty();

        assert_eq!(canvas.key(gdk::Key::Tab, none), glib::Propagation::Stop);
        assert_eq!(canvas.key(gdk::Key::Tab, none), glib::Propagation::Proceed);
    }
}
