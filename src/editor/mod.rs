//! The state of the editor, without any GTK: the open label, what is selected,
//! the zoom and the gesture in progress.

pub(crate) mod drag;
pub(crate) mod view;

use drag::Handle;
use view::{Point, View, Zoom};

use crate::document::{Content, Document, Length, Object, ObjectId, Rect, Text};

/// The box of a new text, when the label has the room.
const NEW_TEXT_WIDTH: Length = Length::from_um(20_000);
/// How far a new object is put from one already in its place.
const CASCADE: Length = Length::from_um(1_000);

#[derive(Debug, Clone, Copy)]
struct Drag {
    object: ObjectId,
    /// The frame when the pointer was pressed: every motion starts from it, so
    /// that rounding does not accumulate.
    start: Rect,
    handle: Option<Handle>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Editor {
    document: Option<Document>,
    selected: Option<ObjectId>,
    pub(crate) zoom: Zoom,
    drag: Option<Drag>,
}

impl Editor {
    pub(crate) fn open(&mut self, document: Document) {
        *self = Self {
            document: Some(document),
            ..Self::default()
        };
    }

    pub(crate) fn document(&self) -> Option<&Document> {
        self.document.as_ref()
    }

    pub(crate) fn selected(&self) -> Option<&Object> {
        self.document.as_ref()?.object(self.selected?)
    }

    pub(crate) fn select(&mut self, id: Option<ObjectId>) {
        self.selected = id;
    }

    /// Select the next object from back to front, or the previous one. `false`
    /// past the last one, so that the keyboard focus can leave the canvas.
    pub(crate) fn select_next(&mut self, forward: bool) -> bool {
        let Some(document) = &self.document else {
            return false;
        };
        let objects = document.objects();
        let current = self
            .selected
            .and_then(|id| objects.iter().position(|object| object.id() == id));
        let next = match (current, forward) {
            (None, true) => Some(0),
            (None, false) => objects.len().checked_sub(1),
            (Some(index), true) => Some(index + 1),
            (Some(index), false) => index.checked_sub(1),
        };
        self.selected = next.and_then(|index| objects.get(index)).map(Object::id);
        self.selected.is_some()
    }

    /// Add a text box in the middle of the label and select it.
    pub(crate) fn add_text(&mut self) {
        let Some(document) = &mut self.document else {
            return;
        };
        let (width, height) = document.size();
        let margins = document.margins;
        let room_width = width - margins.left - margins.right;
        let room_height = height - margins.top - margins.bottom;
        let box_width = NEW_TEXT_WIDTH.min(room_width).max(CASCADE);
        // On a vertical label the room is tall: a line of text is not.
        let box_height = room_height.min(box_width).max(CASCADE);
        let mut frame = Rect::new(
            margins.left + (room_width - box_width).half(),
            margins.top + (room_height - box_height).half(),
            box_width,
            box_height,
        );
        // So that a second text does not hide the first.
        while document
            .objects()
            .iter()
            .any(|object| object.frame == frame)
        {
            frame.x = frame.x + CASCADE;
            frame.y = frame.y + CASCADE;
        }
        self.selected = Some(document.add(
            frame,
            Content::Text(Text {
                content: "Text".into(),
                ..Text::default()
            }),
        ));
    }

    /// Take what is under the pointer: a handle of the selected object, else an
    /// object, else nothing.
    pub(crate) fn press(&mut self, view: View, point: Point) {
        self.drag = None;
        let Some(document) = &self.document else {
            return;
        };
        let handle = self
            .selected()
            .and_then(|object| Some((object.id(), drag::handle_at(view, object, point)?)));
        let target = match handle {
            Some((id, handle)) => Some((id, Some(handle))),
            None => drag::object_at(view, document.objects(), point).map(|id| (id, None)),
        };
        self.selected = target.map(|(id, _)| id);
        self.drag = target.and_then(|(object, handle)| {
            Some(Drag {
                object,
                start: document.object(object)?.frame,
                handle,
            })
        });
    }

    /// Move or resize, by the distance travelled since the press.
    pub(crate) fn drag(&mut self, view: View, dx: f64, dy: f64) {
        let (Some(current), Some(document)) = (self.drag, &mut self.document) else {
            return;
        };
        // A click that trembles must not move anything.
        if dx.abs() < 1.0 && dy.abs() < 1.0 {
            return;
        }
        let size = document.size();
        let Some(object) = document.object_mut(current.object) else {
            return;
        };
        let (dx, dy) = (view.length(dx), view.length(dy));
        object.frame = match current.handle {
            Some(handle) => drag::resized(current.start, object.rotation, handle, dx, dy),
            None => kept_on(size, drag::moved(current.start, dx, dy)),
        };
    }

    pub(crate) fn release(&mut self) {
        self.drag = None;
    }

    /// Whether the pointer is resizing this object right now.
    pub(crate) fn resizing(&self, id: ObjectId) -> bool {
        self.drag
            .is_some_and(|drag| drag.object == id && drag.handle.is_some())
    }

    /// Move the selected object, from the keyboard.
    pub(crate) fn nudge(&mut self, dx: Length, dy: Length) {
        let size = self.document.as_ref().map(Document::size);
        if let (Some(size), Some(object)) = (size, self.selected_mut()) {
            let frame = object.frame;
            object.frame = kept_on(
                size,
                Rect {
                    x: frame.x + dx,
                    y: frame.y + dy,
                    ..frame
                },
            );
        }
    }

    /// Resize the selected object from its right and bottom sides.
    pub(crate) fn grow(&mut self, width: Length, height: Length) {
        if let Some(object) = self.selected_mut() {
            object.frame = drag::grown(object.frame, object.rotation, width, height);
        }
    }

    fn selected_mut(&mut self) -> Option<&mut Object> {
        self.document.as_mut()?.object_mut(self.selected?)
    }
}

/// Keep the centre of a moved object on the label, so that it cannot be lost.
fn kept_on((width, height): (Length, Length), frame: Rect) -> Rect {
    let clamp = |start: Length, side: Length, limit: Length| {
        start
            .max(Length::ZERO - side.half())
            .min(limit - side.half())
    };
    Rect {
        x: clamp(frame.x, frame.width, width),
        y: clamp(frame.y, frame.height, height),
        ..frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Media, Orientation, Rotation};

    fn mm(value: f64) -> Length {
        Length::from_mm(value)
    }

    fn editor() -> Editor {
        let media = Media::tze(12).expect("a known tape");
        let mut editor = Editor::default();
        editor.open(Document::for_media(&media, mm(50.0)));
        editor
    }

    /// The label at 10 pixels per millimetre, from the origin.
    fn view() -> View {
        View {
            scale: 10.0,
            origin: Point::default(),
        }
    }

    fn frame(editor: &Editor) -> Rect {
        editor.selected().expect("a selection").frame
    }

    fn middle(editor: &Editor) -> Point {
        let frame = frame(editor);
        view().to_screen(frame.x + frame.width.half(), frame.y + frame.height.half())
    }

    #[test]
    fn a_new_text_is_selected_and_fits_the_label() {
        let mut editor = editor();

        editor.add_text();

        let document = editor.document().expect("open");
        assert_eq!(document.validate(None), []);
        assert_eq!(frame(&editor).width, mm(20.0));
    }

    #[test]
    fn a_new_text_on_a_vertical_label_is_not_taller_than_wide() {
        let mut editor = editor();
        let mut document = editor.document().expect("open").clone();
        document.orientation = Orientation::Vertical;
        editor.open(document);

        editor.add_text();

        assert!(frame(&editor).height <= frame(&editor).width);
    }

    #[test]
    fn a_second_text_does_not_hide_the_first() {
        let mut editor = editor();
        editor.add_text();
        let first = frame(&editor);

        editor.add_text();

        assert_ne!(frame(&editor), first);
    }

    #[test]
    fn dragging_an_object_moves_it() {
        let mut editor = editor();
        editor.add_text();
        let start = frame(&editor);
        let from = middle(&editor);
        editor.select(None);

        editor.press(view(), from);
        editor.drag(view(), 50.0, 0.0);
        editor.drag(view(), 30.0, 0.0);
        editor.release();

        assert_eq!(frame(&editor).x, start.x + mm(3.0));
        assert_eq!(frame(&editor).width, start.width);
    }

    #[test]
    fn dragging_a_handle_of_the_selected_object_resizes_it() {
        let mut editor = editor();
        editor.add_text();
        let start = frame(&editor);
        let right = view().to_screen(start.right(), start.y + start.height.half());

        editor.press(view(), right);
        assert!(editor.resizing(editor.selected().expect("kept").id()));
        editor.drag(view(), 40.0, 0.0);
        editor.release();

        assert_eq!(frame(&editor).width, start.width + mm(4.0));
        assert_eq!(frame(&editor).x, start.x);
    }

    #[test]
    fn a_click_that_trembles_moves_nothing() {
        let mut editor = editor();
        editor.add_text();
        editor.nudge(mm(0.033), mm(0.0));
        let start = frame(&editor);

        editor.press(view(), middle(&editor));
        editor.drag(view(), 0.5, 0.5);

        assert_eq!(frame(&editor), start);
    }

    #[test]
    fn pressing_beside_every_object_deselects() {
        let mut editor = editor();
        editor.add_text();

        editor.press(view(), Point { x: 1.0, y: 1.0 });
        editor.drag(view(), 30.0, 30.0);

        assert!(editor.selected().is_none());
    }

    #[test]
    fn an_object_cannot_be_pushed_off_the_label() {
        let mut editor = editor();
        editor.add_text();

        editor.nudge(mm(500.0), mm(-500.0));

        let frame = frame(&editor);
        assert_eq!(frame.x + frame.width.half(), mm(50.0));
        assert_eq!(frame.y + frame.height.half(), Length::ZERO);
    }

    #[test]
    fn the_keyboard_resizes_a_turned_object_along_its_own_axes() {
        let mut editor = editor();
        editor.add_text();
        let start = frame(&editor);
        let id = editor.selected().expect("selected").id();
        if let Some(document) = &mut editor.document {
            document.object_mut(id).expect("kept").rotation = Rotation::from(90);
        }

        editor.grow(mm(1.0), Length::ZERO);

        assert_eq!(frame(&editor).width, start.width + mm(1.0));
        assert_eq!(frame(&editor).height, start.height);
    }

    #[test]
    fn the_selection_goes_through_the_objects_then_leaves() {
        let mut editor = editor();
        editor.add_text();
        editor.add_text();
        editor.select(None);
        let ids: Vec<_> = editor
            .document()
            .expect("open")
            .objects()
            .iter()
            .map(Object::id)
            .collect();
        let selected = |editor: &Editor| editor.selected().map(Object::id);

        assert!(editor.select_next(true));
        assert_eq!(selected(&editor), Some(ids[0]));
        assert!(editor.select_next(true));
        assert_eq!(selected(&editor), Some(ids[1]));
        assert!(!editor.select_next(true));
        assert_eq!(selected(&editor), None);
        assert!(editor.select_next(false));
        assert_eq!(selected(&editor), Some(ids[1]));
    }
}
