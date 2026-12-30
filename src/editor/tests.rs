use super::*;
use crate::document::{
    Axis, Code, Correction, Fill, Frame, FrameKind, Image, Loaded, Media, Orientation, Rotation,
    ShapeKind, Symbology, Table, Text,
};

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
    editor.drag(view(), 50.0, 0.0, false);
    editor.drag(view(), 30.0, 0.0, false);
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
    editor.drag(view(), 40.0, 0.0, false);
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
    editor.drag(view(), 0.5, 0.5, false);

    assert_eq!(frame(&editor), start);
}

#[test]
fn pressing_beside_every_object_deselects() {
    let mut editor = editor();
    editor.add_text();

    editor.press(view(), Point { x: 1.0, y: 1.0 });
    editor.drag(view(), 30.0, 30.0, false);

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
    assert_eq!(editor.selected().map(Object::id), Some(id));
    editor.set_rotation(90);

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

/// An image twice as wide as it is tall.
fn image() -> Loaded {
    Loaded {
        image: Image {
            name: "logo.svg".into(),
            // Never decoded here, but an image without data is a problem.
            data: std::sync::Arc::new(vec![0]),
        },
        proportions: 2.0,
    }
}

fn count(editor: &Editor) -> usize {
    editor.document().expect("open").objects().len()
}

fn ratio(editor: &Editor) -> f64 {
    let frame = frame(editor);
    frame.width.um() as f64 / frame.height.um() as f64
}

#[test]
fn an_image_fills_the_margins_at_its_proportions() {
    let mut editor = editor();

    editor.add_image(image());

    assert!((ratio(&editor) - 2.0).abs() < 0.01);
    assert_eq!(editor.document().expect("open").validate(None), []);
}

#[test]
fn an_image_keeps_its_proportions_whatever_resizes_it() {
    let mut editor = editor();
    editor.add_image(image());

    editor.set_width(mm(10.0));
    assert_eq!(
        (frame(&editor).width, frame(&editor).height),
        (mm(10.0), mm(5.0))
    );
    editor.set_height(mm(4.0));
    assert_eq!(frame(&editor).width, mm(8.0));
    editor.grow(mm(1.0), Length::ZERO);
    assert_eq!(
        (frame(&editor).width, frame(&editor).height),
        (mm(9.0), mm(4.5))
    );

    let start = frame(&editor);
    editor.press(
        view(),
        view().to_screen(start.right(), start.y + start.height.half()),
    );
    editor.drag(view(), 30.0, 0.0, false);
    editor.release();
    assert!((ratio(&editor) - 2.0).abs() < 0.01);
}

#[test]
fn another_file_replaces_an_image_in_place() {
    let mut editor = editor();
    editor.add_image(image());
    let start = frame(&editor);

    editor.replace_image(Loaded {
        proportions: 1.0,
        ..image()
    });

    assert_eq!(frame(&editor).width, frame(&editor).height);
    assert_eq!(frame(&editor).height, start.height);
}

#[test]
fn a_copy_is_placed_beside_the_original_and_selected() {
    let mut editor = editor();
    editor.add_text();
    editor.set_rotation(90);
    let original = editor.selected().expect("selected").clone();

    editor.duplicate();

    let copy = editor.selected().expect("selected");
    assert_ne!(copy.id(), original.id());
    assert_ne!(copy.frame, original.frame);
    assert_eq!(
        (&copy.content, copy.rotation),
        (&original.content, original.rotation)
    );
}

#[test]
fn a_deleted_object_comes_back_with_undo() {
    let mut editor = editor();
    editor.add_text();

    editor.delete();
    assert_eq!(count(&editor), 0);
    assert!(editor.selected().is_none());

    editor.undo();
    assert_eq!(count(&editor), 1);
    assert!(editor.can_redo());
    editor.redo();
    assert_eq!(count(&editor), 0);
}

#[test]
fn a_new_change_forgets_what_was_undone() {
    let mut editor = editor();
    editor.add_text();
    editor.undo();

    editor.add_text();

    assert!(!editor.can_redo());
}

#[test]
fn typing_is_undone_at_once_and_each_switch_alone() {
    let mut editor = editor();
    editor.add_text();
    for content in ["P", "Po", "Port"] {
        editor.set_text(TextField::Content(content.into()));
    }
    editor.set_text(TextField::Bold(true));

    let text = |editor: &Editor| match &editor.selected().expect("selected").content {
        Content::Text(text) => text.clone(),
        _ => panic!("a text"),
    };
    editor.undo();
    assert_eq!(
        (text(&editor).content.as_str(), text(&editor).bold),
        ("Port", false)
    );
    editor.undo();
    assert_eq!(
        text(&editor),
        Text {
            content: "Text".into(),
            ..Text::default()
        }
    );
}

#[test]
fn leaving_an_object_ends_the_group() {
    let mut editor = editor();
    editor.add_text();
    let id = editor.selected().map(Object::id);
    editor.nudge(mm(1.0), Length::ZERO);
    let once = frame(&editor);
    editor.select(None);
    editor.select(id);
    editor.nudge(mm(1.0), Length::ZERO);

    editor.undo();

    assert_eq!(frame(&editor), once);
}

#[test]
fn a_whole_gesture_is_one_step() {
    let mut editor = editor();
    editor.add_text();
    let start = frame(&editor);

    editor.press(view(), middle(&editor));
    editor.drag(view(), 20.0, 0.0, false);
    editor.drag(view(), 40.0, 0.0, false);
    editor.release();
    editor.undo();

    assert_eq!(frame(&editor), start);
}

#[test]
fn what_changes_nothing_is_not_recorded() {
    let mut editor = editor();
    editor.add_text();
    editor.undo();
    editor.redo();

    editor.press(view(), Point { x: 1.0, y: 1.0 });
    editor.release();
    editor.set_length(mm(50.0));
    editor.undo();

    assert_eq!(count(&editor), 0, "the only step left is the added text");
}

#[test]
fn the_history_is_bounded() {
    let mut editor = editor();
    for _ in 0..(HISTORY + 20) {
        editor.add_text();
    }

    for _ in 0..(HISTORY + 20) {
        editor.undo();
    }

    assert_eq!(count(&editor), 20);
}

#[test]
fn the_objects_are_reordered() {
    let mut editor = editor();
    editor.add_text();
    editor.add_text();
    let second = editor.selected().map(Object::id);
    let front = |editor: &Editor| {
        editor
            .document()
            .expect("open")
            .objects()
            .last()
            .map(Object::id)
    };

    editor.send_to_back();
    assert_ne!(front(&editor), second);
    editor.bring_to_front();
    assert_eq!(front(&editor), second);
}

#[test]
fn another_tape_keeps_the_objects_centred_on_it() {
    let mut editor = editor();
    editor.add_text();
    let center = |editor: &Editor| {
        let width = editor.document().expect("open").width;
        frame(editor).y + frame(editor).height.half() - width.half()
    };
    let before = center(&editor);
    let wide = Media::tze(24).expect("a known tape");

    editor.set_tape(wide);

    let document = editor.document().expect("open");
    assert_eq!(document.width, wide.width);
    assert_eq!(document.margins.top, wide.edge());
    assert_eq!(center(&editor), before);
}

#[test]
fn turning_the_label_keeps_the_objects_on_it() {
    let mut editor = editor();
    editor.add_text();
    editor.add_image(image());
    let margins = editor.document().expect("open").margins;

    editor.set_orientation(Orientation::Vertical);

    let document = editor.document().expect("open");
    assert_eq!(
        document.validate(Some(&Media::tze(12).expect("a tape"))),
        []
    );
    assert_eq!(document.margins.left, margins.top);
    assert!((ratio(&editor) - 2.0).abs() < 0.01);

    editor.set_orientation(Orientation::Horizontal);
    assert_eq!(editor.document().expect("open").margins, margins);
}

#[test]
fn the_label_settings_can_be_undone() {
    let mut editor = editor();
    let start = editor.document().cloned();

    editor.set_length(mm(80.0));
    editor.set_margin(Side::Left, mm(5.0));
    editor.undo();
    editor.undo();

    assert_eq!(editor.document().cloned(), start);
}

#[test]
fn a_command_given_during_a_gesture_comes_after_it() {
    let mut editor = editor();
    editor.add_text();
    let start = frame(&editor);
    editor.press(view(), middle(&editor));
    editor.drag(view(), 40.0, 0.0, false);
    let moved = frame(&editor);

    editor.delete();
    editor.release();

    let first = |editor: &Editor| editor.document().expect("open").objects()[0].frame;
    editor.undo();
    assert_eq!(first(&editor), moved);
    editor.undo();
    assert_eq!(first(&editor), start);
}

#[test]
fn a_copy_as_tall_as_the_margins_stays_inside_them() {
    let mut editor = editor();
    editor.add_text();
    let start = frame(&editor);

    editor.duplicate();

    assert_eq!(
        (frame(&editor).x, frame(&editor).y),
        (start.x + mm(1.0), start.y)
    );
    assert_eq!(editor.document().expect("open").validate(None), []);
}

#[test]
fn a_label_is_modified_until_it_is_back_to_what_was_saved() {
    let mut editor = editor();
    assert!(!editor.modified(), "nothing to lose in an untouched label");

    editor.add_text();
    assert!(editor.modified());
    editor.undo();
    assert!(!editor.modified());
    editor.redo();

    let written = std::rc::Rc::new(editor.document().expect("open").clone());
    editor.saved(editor.label(), written, "a.ptlabel".into());
    assert!(!editor.modified());
    editor.undo();
    assert!(editor.modified());
}

#[test]
fn a_change_made_while_saving_is_still_to_be_saved() {
    let mut editor = editor();
    editor.add_text();
    let written = std::rc::Rc::new(editor.document().expect("open").clone());

    editor.add_text();
    editor.saved(editor.label(), written, "a.ptlabel".into());

    assert!(editor.modified());
    assert_eq!(editor.file(), Some(std::path::Path::new("a.ptlabel")));
}

#[test]
fn a_label_from_a_file_has_nothing_to_save() {
    let mut editor = editor();
    let document = editor.document().expect("open").clone();

    editor.open_file(document, "a.ptlabel".into());

    assert!(!editor.modified());
    assert!(!editor.can_undo());
}

#[test]
fn a_write_of_a_label_since_replaced_is_forgotten() {
    let mut editor = editor();
    editor.add_text();
    let (label, written) = (editor.label(), editor.document().expect("open").clone());

    editor.open(written.clone());
    editor.saved(label, std::rc::Rc::new(written), "old.ptlabel".into());

    assert_eq!(editor.file(), None);
}

#[rstest::rstest]
#[case::line(None)]
#[case::rectangle(Some(ShapeKind::Rectangle))]
#[case::ellipse(Some(ShapeKind::Ellipse))]
#[case::triangle(Some(ShapeKind::Triangle))]
fn a_new_line_or_shape_is_selected_and_fits_the_label(#[case] kind: Option<ShapeKind>) {
    let mut editor = editor();

    match kind {
        Some(kind) => editor.add_shape(kind),
        None => editor.add_line(),
    }

    assert!(editor.selected().is_some());
    assert_eq!(editor.document().expect("open").validate(None), []);
}

#[test]
fn a_thicker_line_stays_on_its_axis() {
    let mut editor = editor();
    editor.add_line();
    let axis = |frame: Rect| frame.y + frame.height.half();
    let start = frame(&editor);

    editor.set_stroke(StrokeField::Thickness(mm(2.0)));

    assert_eq!(frame(&editor).height, mm(2.0));
    assert_eq!(axis(frame(&editor)), axis(start));
}

#[test]
fn a_shape_cannot_be_made_invisible() {
    let mut editor = editor();
    editor.add_shape(ShapeKind::Rectangle);
    let shape = |editor: &Editor| match editor.selected().expect("selected").content {
        Content::Shape(shape) => (shape.outline, shape.fill),
        _ => unreachable!("a shape was added"),
    };

    editor.set_stroke(StrokeField::Thickness(Length::ZERO));
    assert_eq!(shape(&editor), (mm(0.5), Fill::None));

    editor.set_stroke(StrokeField::Fill(Fill::Black));
    editor.set_stroke(StrokeField::Thickness(Length::ZERO));
    assert_eq!(shape(&editor), (Length::ZERO, Fill::Black));

    editor.set_stroke(StrokeField::Fill(Fill::None));
    assert_eq!(shape(&editor), (mm(0.5), Fill::None));
}

#[test]
fn shift_keeps_the_proportions_while_resizing() {
    let mut editor = editor();
    editor.add_shape(ShapeKind::Ellipse);
    let start = frame(&editor);
    let corner = view().to_screen(start.right(), start.bottom());

    editor.press(view(), corner);
    editor.drag(view(), 40.0, 0.0, true);
    editor.release();

    assert_eq!(frame(&editor).width, start.width + mm(4.0));
    assert_eq!(frame(&editor).height, frame(&editor).width);
}

#[test]
fn an_end_of_a_line_is_dragged_around_the_other() {
    let mut editor = editor();
    editor.add_line();
    let start = frame(&editor);
    let end = view().to_screen(start.right(), start.y + start.height.half());

    editor.press(view(), end);
    editor.drag(view(), -200.0, 100.0, false);
    editor.release();

    assert_eq!(
        editor.selected().expect("selected").rotation,
        Rotation::from(90)
    );
    assert_eq!(frame(&editor).width, mm(10.0));
    editor.undo();
    assert_eq!(frame(&editor), start);
}

#[test]
fn the_height_of_a_line_is_not_changed_by_the_keyboard() {
    let mut editor = editor();
    editor.add_line();
    let start = frame(&editor);

    editor.grow(Length::ZERO, mm(1.0));

    assert_eq!(frame(&editor), start);
}

#[test]
fn the_pointer_tells_what_a_press_would_do() {
    let mut editor = editor();
    editor.add_text();
    let start = frame(&editor);
    let corner = view().to_screen(start.right(), start.bottom());
    let inside = middle(&editor);
    let outside = Point::default();

    assert_eq!(editor.hover(view(), inside), Hover::Object);
    assert_eq!(
        editor.hover(view(), corner),
        Hover::Side(Direction::Falling)
    );
    assert_eq!(editor.hover(view(), outside), Hover::Nothing);
    // Handles only resize the selected object.
    editor.select(None);
    assert_eq!(editor.hover(view(), corner), Hover::Object);
}

#[test]
fn the_ends_of_a_line_go_anywhere() {
    let mut editor = editor();
    editor.add_line();
    let line = frame(&editor);
    let end = view().to_screen(line.right(), line.y + line.height.half());

    assert_eq!(editor.hover(view(), end), Hover::End);
}

fn border(editor: &Editor) -> Frame {
    match editor.selected().expect("selected").content {
        Content::Frame(frame) => frame,
        _ => panic!("a frame"),
    }
}

fn area(editor: &Editor) -> Rect {
    editor.document().expect("open").content_area()
}

#[test]
fn a_new_frame_surrounds_the_label_behind_what_it_holds() {
    let mut editor = editor();
    editor.add_text();

    editor.add_frame();

    assert_eq!(frame(&editor), area(&editor));
    assert!(border(&editor).follow);
    let document = editor.document().expect("open");
    assert_eq!(
        document.objects()[0].id(),
        editor.selected().expect("it").id()
    );
    assert_eq!(document.validate(None), []);
}

#[test]
fn a_following_frame_changes_with_the_label() {
    let mut editor = editor();
    editor.add_frame();

    editor.set_length(mm(80.0));
    assert_eq!(frame(&editor), area(&editor));
    editor.set_margin(Side::Left, mm(5.0));
    assert_eq!(frame(&editor), area(&editor));
    editor.set_orientation(Orientation::Vertical);
    assert_eq!(frame(&editor), area(&editor));

    editor.undo();
    editor.undo();
    editor.undo();
    assert_eq!(frame(&editor), area(&editor));
    assert_eq!(frame(&editor).width, mm(46.0));
}

#[rstest::rstest]
#[case::moved(|editor: &mut Editor| editor.nudge(mm(1.0), Length::ZERO))]
#[case::resized(|editor: &mut Editor| editor.set_width(mm(20.0)))]
#[case::turned(|editor: &mut Editor| editor.set_rotation(10))]
fn a_frame_placed_by_hand_stops_following(#[case] place: fn(&mut Editor)) {
    let mut editor = editor();
    editor.add_frame();

    place(&mut editor);
    let placed = frame(&editor);
    editor.set_length(mm(80.0));

    assert!(!border(&editor).follow);
    assert_eq!(frame(&editor), placed);

    editor.set_frame(FrameField::Follow(true));
    assert_eq!(frame(&editor), area(&editor));
}

#[test]
fn dragging_a_frame_stops_it_following_and_undo_brings_it_back() {
    let mut editor = editor();
    editor.add_frame();
    let start = frame(&editor);
    let corner = view().to_screen(start.right(), start.bottom());

    editor.press(view(), corner);
    editor.drag(view(), -50.0, 0.0, false);
    editor.release();

    assert!(!border(&editor).follow);
    editor.undo();
    assert!(border(&editor).follow);
    assert_eq!(frame(&editor), start);
}

#[test]
fn a_copy_of_a_frame_does_not_follow_the_label() {
    let mut editor = editor();
    editor.add_frame();
    let original = frame(&editor);

    editor.duplicate();

    assert!(!border(&editor).follow);
    assert_ne!(frame(&editor), original);
}

#[test]
fn the_settings_of_a_frame_change_it() {
    let mut editor = editor();
    editor.add_frame();

    editor.set_frame(FrameField::Style(FrameKind::Badge));
    editor.set_frame(FrameField::Thickness(mm(1.0)));
    editor.set_frame(FrameField::Corner(mm(3.0)));
    editor.set_frame(FrameField::White(true));

    let changed = border(&editor);
    assert_eq!(
        (
            changed.style,
            changed.thickness,
            changed.corner,
            changed.white
        ),
        (FrameKind::Badge, mm(1.0), mm(3.0), true)
    );
    assert!(changed.follow);
}

fn code(editor: &Editor) -> Code {
    match &editor.selected().expect("selected").content {
        Content::Code(code) => code.clone(),
        _ => panic!("a code"),
    }
}

#[rstest::rstest]
#[case::squares(Symbology::QrCode)]
#[case::bars(Symbology::Code128)]
fn a_new_code_can_be_scanned(#[case] symbology: Symbology) {
    let mut editor = editor();

    editor.add_code(symbology);

    assert_eq!(code(&editor).symbology, symbology);
    assert_eq!(editor.document().expect("open").validate(None), []);
}

#[test]
fn a_square_code_stays_square() {
    let mut editor = editor();
    editor.add_code(Symbology::QrCode);

    editor.set_width(mm(8.0));
    assert_eq!(frame(&editor).height, mm(8.0));
    editor.grow(Length::ZERO, mm(1.0));
    assert_eq!(frame(&editor).width, mm(9.0));
}

#[test]
fn changing_the_type_keeps_the_content_and_reshapes_the_box() {
    let mut editor = editor();
    editor.add_code(Symbology::QrCode);
    editor.set_code(CodeField::Data("42".into()));
    let square = frame(&editor);

    editor.set_code(CodeField::Symbology(Symbology::Code128));

    assert_eq!(code(&editor).data, "42");
    assert_eq!(frame(&editor).width, mm(30.0));
    assert_eq!(frame(&editor).height, square.height);
    editor.set_code(CodeField::Symbology(Symbology::DataMatrix));
    assert_eq!(frame(&editor), square);
}

#[test]
fn typing_the_content_is_one_step() {
    let mut editor = editor();
    editor.add_code(Symbology::QrCode);

    editor.set_code(CodeField::Data("a".into()));
    editor.set_code(CodeField::Data("ab".into()));
    editor.set_code(CodeField::Correction(Correction::High));
    editor.undo();
    editor.undo();

    assert_eq!(code(&editor).data, "P-Touch");
}

fn table(editor: &Editor) -> Table {
    match &editor.selected().expect("selected").content {
        Content::Table(table) => table.clone(),
        _ => panic!("a table"),
    }
}

/// A new table, and the screen.
fn with_table() -> (Editor, View) {
    let mut editor = editor();
    editor.add_table();
    let view = view_of(&editor);
    (editor, view)
}

fn view_of(editor: &Editor) -> View {
    let size = editor.document().expect("open").size();
    View::new(editor.zoom, size, 1000.0, 400.0)
}

/// A point of the selected table, as shares of its width and height.
fn at_share(editor: &Editor, across: f64, down: f64) -> Point {
    let frame = frame(editor);
    let share = |length: Length, part: f64| mm(length.mm() * part);
    view_of(editor).to_screen(
        frame.x + share(frame.width, across),
        frame.y + share(frame.height, down),
    )
}

#[test]
fn a_new_table_is_ready_to_be_filled() {
    let (editor, _) = with_table();

    let table = table(&editor);
    assert_eq!((table.count(Axis::Row), table.count(Axis::Column)), (2, 3));
    assert_eq!(editor.cell(), None);
    assert_eq!(editor.document().expect("open").validate(None), []);
}

#[test]
fn a_click_on_a_selected_table_chooses_a_cell() {
    let (mut editor, view) = with_table();
    let point = at_share(&editor, 0.5, 0.75);
    let before = frame(&editor);

    editor.press(view, point);
    editor.release();

    assert_eq!(editor.cell(), Some((1, 1)));
    assert_eq!(frame(&editor), before);
}

#[test]
fn a_drag_moves_the_table_and_chooses_nothing() {
    let (mut editor, view) = with_table();
    let before = frame(&editor);

    editor.press(view, at_share(&editor, 0.5, 0.75));
    editor.drag(view, 40.0, 0.0, false);
    editor.release();

    assert_eq!(editor.cell(), None);
    assert!(frame(&editor).x > before.x);
}

#[test]
fn a_line_between_columns_is_dragged() {
    let (mut editor, view) = with_table();
    let point = at_share(&editor, 1.0 / 3.0, 0.25);
    assert_eq!(
        editor.hover(view, point),
        Hover::Side(Direction::Horizontal)
    );
    let width = frame(&editor).width;

    editor.press(view, point);
    editor.drag(view, view.pixels(mm(3.0)), 0.0, false);
    editor.release();

    let sizes = table(&editor).sizes(Axis::Column, width);
    assert!(sizes[0] > sizes[1], "{sizes:?}");
    assert_eq!(frame(&editor).width, width);
    editor.undo();
    let sizes = table(&editor).sizes(Axis::Column, width);
    assert!(sizes[0].um().abs_diff(sizes[1].um()) <= 1, "{sizes:?}");
}

#[test]
fn rows_and_columns_change_around_the_chosen_cell() {
    let (mut editor, _) = with_table();
    editor.select_cell(Some((0, 1)));
    editor.set_cell_text("B".into());
    let height = frame(&editor).height;

    editor.change_table(TableCommand::InsertColumnLeft);
    assert_eq!(editor.cell(), Some((0, 2)));
    assert_eq!(table(&editor).cell_at(0, 2).expect("a cell").text, "B");

    editor.change_table(TableCommand::RemoveRow);
    assert_eq!(table(&editor).count(Axis::Row), 1);
    assert!(frame(&editor).height < height);
    assert!(!editor.can_change_table(TableCommand::RemoveRow));
}

#[test]
fn a_table_does_not_grow_past_the_margins() {
    let (mut editor, _) = with_table();
    editor.select_cell(Some((0, 0)));
    let room = editor.document().expect("open").content_area();

    editor.change_table(TableCommand::InsertColumnRight);
    editor.change_table(TableCommand::InsertColumnRight);

    assert!(frame(&editor).right() <= room.right());
    assert_eq!(table(&editor).count(Axis::Column), 5);
}

#[test]
fn a_column_width_changes_the_width_of_the_table() {
    let (mut editor, _) = with_table();
    editor.select_cell(Some((0, 0)));
    let width = frame(&editor).width;

    editor.set_track(Axis::Column, mm(5.0));

    assert_eq!(frame(&editor).width, width - mm(10.0));
}

#[test]
fn typing_in_two_cells_makes_two_steps() {
    let (mut editor, _) = with_table();
    for (cell, text) in [((0, 0), "A"), ((0, 1), "B")] {
        editor.select_cell(Some(cell));
        editor.set_cell_text(text.into());
    }

    editor.undo();

    let table = table(&editor);
    assert_eq!(table.cell_at(0, 0).expect("a cell").text, "A");
    assert_eq!(table.cell_at(0, 1).expect("a cell").text, "");
}

/// A new label that follows its content.
fn following_editor() -> Editor {
    let mut editor = editor();
    editor.set_auto_length(true);
    editor
}

fn length(editor: &Editor) -> Length {
    editor.document().expect("open").length
}

#[test]
fn a_following_label_takes_the_length_of_its_content() {
    let mut editor = following_editor();

    editor.add_text();

    // The text and the margins of 2 mm at both ends.
    assert_eq!(length(&editor), frame(&editor).width + mm(4.0));
    assert_eq!(frame(&editor).x, mm(2.0));
}

#[test]
fn undo_brings_back_the_length_with_what_changed_it() {
    let mut editor = following_editor();

    editor.add_text();
    editor.undo();

    assert_eq!(length(&editor), mm(50.0));
}

#[test]
fn a_new_object_is_not_limited_by_a_short_label() {
    let mut editor = following_editor();
    editor.add_shape(ShapeKind::Rectangle);
    assert_eq!(length(&editor), mm(12.0));

    editor.add_code(Symbology::Code128);

    assert_eq!(frame(&editor).width, mm(30.0));
    assert_eq!(length(&editor), mm(34.0));
}

#[test]
fn the_length_changes_when_a_drag_ends_not_during_it() {
    let mut editor = following_editor();
    editor.add_line();
    editor.add_line();
    let before = length(&editor);
    let from = middle(&editor);

    editor.press(view(), from);
    editor.drag(view(), 100.0, 0.0, false);
    assert_eq!(length(&editor), before);
    editor.release();

    assert!(length(&editor) > before);
    editor.undo();
    assert_eq!(length(&editor), before);
}

#[test]
fn a_label_that_no_longer_follows_keeps_its_length() {
    let mut editor = following_editor();
    editor.add_text();

    let before = length(&editor);

    editor.set_auto_length(false);
    editor.delete();

    assert_eq!(length(&editor), before);
}

#[test]
fn opening_a_label_settles_its_length_without_a_change_to_save() {
    let mut document = Document::new(mm(12.0), mm(50.0));
    document.auto_length = true;
    document.add(
        Rect::new(mm(5.0), mm(2.0), mm(10.0), mm(4.0)),
        Content::Text(Text::default()),
    );
    let mut editor = Editor::default();

    editor.open(document);

    assert_eq!(length(&editor), mm(10.0));
    assert!(!editor.modified());
}

#[test]
fn a_second_text_on_a_following_label_does_not_hide_the_first() {
    let mut editor = following_editor();
    editor.add_text();
    let first = frame(&editor);

    editor.add_text();

    assert_ne!(frame(&editor), first);
}

#[test]
fn typing_makes_a_following_label_longer() {
    let mut editor = following_editor();
    editor.add_text();
    let before = length(&editor);

    editor.set_text(TextField::Content("Port 1 to the switch".into()));

    assert!(length(&editor) > before);
}
