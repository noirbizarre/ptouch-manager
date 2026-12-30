//! The state of the editor, without any GTK: the open label, what is selected,
//! the zoom and the gesture in progress.

mod commands;
pub(crate) mod drag;
mod label;
pub(crate) mod view;

use std::path::{Path, PathBuf};
use std::rc::Rc;

pub(crate) use commands::{
    CodeField, FrameField, StrokeField, TableCommand, TableField, TextField,
};
pub(crate) use label::Side;

use drag::Handle;
pub(crate) use drag::{Direction, Hover};
use view::{Point, View, Zoom};

use crate::document::{
    Axis, Cell, Content, Document, Length, Object, ObjectId, Position, Rect, Rotation, Table,
};

/// How many steps can be undone.
const HISTORY: usize = 100;

/// Changes of the same kind made one after the other, such as typing, are
/// undone together.
type Group = (Option<ObjectId>, &'static str);

#[derive(Debug, Clone)]
struct Drag {
    object: ObjectId,
    /// The frame when the pointer was pressed: every motion starts from it, so
    /// that rounding does not accumulate.
    start: Rect,
    rotation: Rotation,
    /// Whether the object is a frame that follows the label.
    follow: bool,
    handle: Option<Handle>,
    /// The line of a table being moved, and the table as it was.
    line: Option<(Axis, usize, Table)>,
    /// The cell to choose if the pointer is released where it was pressed.
    pick: Option<Position>,
    /// What undoing the gesture goes back to.
    before: Rc<Document>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Editor {
    document: Option<Document>,
    selected: Option<ObjectId>,
    /// The chosen cell of the selected table, by where it starts.
    cell: Option<Position>,
    pub(crate) zoom: Zoom,
    drag: Option<Drag>,
    /// Shared, because the state is copied at every change.
    past: Vec<Rc<Document>>,
    future: Vec<Rc<Document>>,
    group: Option<Group>,
    /// Where the label was read from or written to.
    file: Option<PathBuf>,
    /// The label as it is on disk, or as it was created.
    saved: Option<Rc<Document>>,
    /// Numbers the labels opened, to tell whether a write is about this one.
    label: u64,
}

impl Editor {
    /// Start on a label that is in no file.
    pub(crate) fn open(&mut self, mut document: Document) {
        // Opening is no change to save.
        document.settle();
        *self = Self {
            label: self.label + 1,
            saved: Some(Rc::new(document.clone())),
            document: Some(document),
            ..Self::default()
        };
    }

    /// Start on a label read from a file.
    pub(crate) fn open_file(&mut self, document: Document, path: PathBuf) {
        self.open(document);
        self.file = Some(path);
    }

    /// `document` of this label is now in `path`. It may be older than what is
    /// being edited, which then still has changes to save.
    pub(crate) fn saved(&mut self, label: u64, document: Rc<Document>, path: PathBuf) {
        if label == self.label {
            self.saved = Some(document);
            self.file = Some(path);
        }
    }

    pub(crate) fn label(&self) -> u64 {
        self.label
    }

    pub(crate) fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// Whether something would be lost by leaving the label. A new label that
    /// was not touched holds nothing to lose.
    pub(crate) fn modified(&self) -> bool {
        self.document.as_ref() != self.saved.as_deref()
    }

    pub(crate) fn document(&self) -> Option<&Document> {
        self.document.as_ref()
    }

    pub(crate) fn selected(&self) -> Option<&Object> {
        self.document.as_ref()?.object(self.selected?)
    }

    pub(crate) fn select(&mut self, id: Option<ObjectId>) {
        if self.selected != id {
            self.group = None;
            self.cell = None;
        }
        self.selected = id;
    }

    /// Apply a change that can be undone. One that changes nothing is not
    /// recorded.
    fn change(&mut self, group: Option<Group>, change: impl FnOnce(&mut Document)) {
        // A command given during a gesture comes after it in the history.
        self.release();
        let Some(document) = &mut self.document else {
            return;
        };
        let before = document.clone();
        change(document);
        document.settle();
        if *document == before {
            return;
        }
        if group.is_none() || group != self.group {
            remember(&mut self.past, before);
        }
        self.group = group;
        self.future.clear();
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub(crate) fn undo(&mut self) {
        self.travel(true);
    }

    pub(crate) fn redo(&mut self) {
        self.travel(false);
    }

    fn travel(&mut self, back: bool) {
        self.release();
        let Some(document) = &mut self.document else {
            return;
        };
        let (from, to) = if back {
            (&mut self.past, &mut self.future)
        } else {
            (&mut self.future, &mut self.past)
        };
        let Some(other) = from.pop() else { return };
        let current = std::mem::replace(document, Rc::unwrap_or_clone(other));
        to.push(Rc::new(current));
        self.group = None;
        if self
            .selected
            .is_some_and(|id| document.object(id).is_none())
        {
            self.selected = None;
        }
        self.keep_cell();
    }

    /// The chosen cell of the selected table.
    pub(crate) fn cell(&self) -> Option<Position> {
        self.cell
    }

    /// Choose a cell of the selected table, by any position it covers.
    pub(crate) fn select_cell(&mut self, position: Option<Position>) {
        let cell = self.cell;
        self.cell = position;
        self.keep_cell();
        // Typing in another cell is another step.
        if self.cell != cell {
            self.group = None;
        }
    }

    /// Choose the cell under `point`, when the selected table is there.
    pub(crate) fn select_cell_at(&mut self, view: View, point: Point) {
        let cell = self
            .selected()
            .and_then(|object| drag::cell_at(view, object, point));
        if cell.is_some() {
            self.select_cell(cell);
        }
    }

    /// After a change, the chosen position may be in another cell, or gone.
    fn keep_cell(&mut self) {
        let cell = self.cell.and_then(|(row, column)| {
            let Content::Table(table) = &self.selected()?.content else {
                return None;
            };
            let row = row.min(table.count(Axis::Row) - 1);
            let column = column.min(table.count(Axis::Column) - 1);
            table.cell_at(row, column).map(Cell::position)
        });
        self.cell = cell;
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
        let next = next.and_then(|index| objects.get(index)).map(Object::id);
        self.select(next);
        self.selected.is_some()
    }

    /// What a press at `point` would take: a handle of the selected object,
    /// else an object.
    fn target(&self, view: View, point: Point) -> Option<(ObjectId, Option<Handle>)> {
        let document = self.document.as_ref()?;
        let handle = self
            .selected()
            .and_then(|object| Some((object.id(), drag::handle_at(view, object, point)?)));
        match handle {
            Some((id, handle)) => Some((id, Some(handle))),
            None => drag::object_at(view, document.objects(), point).map(|id| (id, None)),
        }
    }

    /// What the pointer is over, for its shape to tell what a press would do.
    pub(crate) fn hover(&self, view: View, point: Point) -> Hover {
        let Some((id, handle)) = self.target(view, point) else {
            return Hover::Nothing;
        };
        let object = self
            .document
            .as_ref()
            .and_then(|document| document.object(id));
        if handle.is_none()
            && self.selected == Some(id)
            && let Some(object) = object
            && let Some((axis, _)) = drag::line_at(view, object, point)
        {
            // A line between columns is pulled across the width.
            let across = match axis {
                Axis::Column => Handle { x: 1, y: 0 },
                Axis::Row => Handle { x: 0, y: 1 },
            };
            return Hover::Side(across.direction(object.rotation));
        }
        match (object, handle) {
            (Some(object), Some(_)) if matches!(object.content, Content::Line(_)) => Hover::End,
            (Some(object), Some(handle)) => Hover::Side(handle.direction(object.rotation)),
            _ => Hover::Object,
        }
    }

    /// Take what is under the pointer: a handle of the selected object, else an
    /// object, else nothing.
    pub(crate) fn press(&mut self, view: View, point: Point) {
        self.drag = None;
        let Some(document) = &self.document else {
            return;
        };
        let target = self.target(view, point);
        // Cells and lines are taken once their table is selected.
        let selected = self.selected;
        let drag = target.and_then(|(id, handle)| {
            let object = document.object(id)?;
            let inside = (handle.is_none() && selected == Some(id)).then_some(object);
            let line = inside.and_then(|object| {
                let (axis, index) = drag::line_at(view, object, point)?;
                match &object.content {
                    Content::Table(table) => Some((axis, index, table.clone())),
                    _ => None,
                }
            });
            Some(Drag {
                object: id,
                start: object.frame,
                rotation: object.rotation,
                follow: following(object),
                handle,
                pick: inside
                    .filter(|_| line.is_none())
                    .and_then(|object| drag::cell_at(view, object, point)),
                line,
                before: Rc::new(document.clone()),
            })
        });
        self.select(target.map(|(id, _)| id));
        self.group = None;
        self.drag = drag;
    }

    /// Move or resize, by the distance travelled since the press. `keep` holds
    /// the proportions, which an image always does.
    pub(crate) fn drag(&mut self, view: View, dx: f64, dy: f64, keep: bool) {
        let (Some(current), Some(document)) = (&mut self.drag, &mut self.document) else {
            return;
        };
        // A click that trembles must not move anything.
        if dx.abs() < 1.0 && dy.abs() < 1.0 {
            return;
        }
        current.pick = None;
        let size = document.size();
        let Some(object) = document.object_mut(current.object) else {
            return;
        };
        let (dx, dy) = (view.length(dx), view.length(dy));
        if let Some((axis, index, start)) = &current.line {
            if let Content::Table(table) = &mut object.content {
                let (across, down) = drag::local(current.rotation, dx, dy);
                let (delta, total) = match axis {
                    Axis::Column => (across, current.start.width),
                    Axis::Row => (down, current.start.height),
                };
                *table = start.clone();
                table.move_line(*axis, *index, delta, total);
            }
            return;
        }
        let proportional = keep || object.content.proportional();
        match current.handle {
            // Its ends go where the pointer takes them.
            Some(handle) if matches!(object.content, Content::Line(_)) => {
                (object.frame, object.rotation) =
                    drag::line_end(current.start, current.rotation, handle.x, dx, dy);
            }
            Some(handle) => {
                object.frame = drag::resized(
                    current.start,
                    current.rotation,
                    handle,
                    dx,
                    dy,
                    proportional,
                );
            }
            None => object.frame = kept_on(size, drag::moved(current.start, dx, dy)),
        }
        // Placed by hand, a frame stays where it was put.
        let placed = object.frame != current.start || object.rotation != current.rotation;
        follow(object, current.follow && !placed);
    }

    /// End the gesture, which then counts as one step to undo.
    pub(crate) fn release(&mut self) {
        let Some(drag) = self.drag.take() else { return };
        if drag.pick.is_some() {
            self.select_cell(drag.pick);
        }
        // Only now: the label would move under the pointer during the gesture.
        if let Some(document) = &mut self.document
            && *document != *drag.before
        {
            document.settle();
        }
        if self
            .document
            .as_ref()
            .is_some_and(|document| *document != *drag.before)
        {
            remember(&mut self.past, Rc::unwrap_or_clone(drag.before));
            self.future.clear();
        }
    }

    /// Whether the pointer is resizing this object right now.
    pub(crate) fn resizing(&self, id: ObjectId) -> bool {
        self.drag
            .as_ref()
            .is_some_and(|drag| drag.object == id && drag.handle.is_some())
    }
}

fn following(object: &Object) -> bool {
    matches!(object.content, Content::Frame(frame) if frame.follow)
}

fn follow(object: &mut Object, follow: bool) {
    if let Content::Frame(frame) = &mut object.content {
        frame.follow = follow;
    }
}

fn remember(past: &mut Vec<Rc<Document>>, document: Document) {
    past.push(Rc::new(document));
    if past.len() > HISTORY {
        past.remove(0);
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
pub(super) mod tests;
