//! The main window: header bar, empty state, editor areas and how they adapt
//! to the window width.

use std::sync::Arc;

use adw::prelude::*;
use adw::{gio, glib, gtk};

use super::canvas::Canvas;
use super::inspector::Inspector;
use super::printers::Controller;
use super::store::Store;
use super::{inspector, palette};
use crate::document::{Document, Length, Media};
use crate::editor::Editor as Editing;
use crate::printer::{Backend, Printers, State};

const APP_NAME: &str = "P-Touch Manager";

/// The tape and length of a new label when no printer reports a tape.
const DEFAULT_TAPE_MM: u8 = 12;
const DEFAULT_LENGTH: Length = Length::from_um(50_000);

/// The window and the widgets whose state changes while it is open. Returning
/// them spares the tests a search through the widget tree.
// Only `window` is used outside the tests.
#[cfg_attr(not(test), expect(dead_code))]
pub(super) struct Editor {
    pub(super) window: adw::ApplicationWindow,
    pages: gtk::Stack,
    split: adw::OverlaySplitView,
    areas: gtk::Box,
    palette: gtk::Box,
    title: adw::WindowTitle,
    inspector_button: gtk::ToggleButton,
    banner: adw::Banner,
    printers: Controller,
    editing: Store<Editing>,
    canvas: Canvas,
    inspector: Inspector,
}

pub(super) fn build(app: &adw::Application, backend: Arc<dyn Backend>) -> Editor {
    let printers = Controller::start(backend);
    let title = adw::WindowTitle::new(APP_NAME, "");
    let inspector_button = gtk::ToggleButton::builder()
        .icon_name("sidebar-show-right-symbolic")
        .tooltip_text("Properties (F9)")
        // There are no properties to show until a label is open.
        .visible(false)
        .build();
    inspector_button.update_property(&[gtk::accessible::Property::Label("Properties")]);
    let header = header(&title, &inspector_button);

    let palette = palette::build();
    let areas = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    areas.append(&palette);
    let editing = Store::<Editing>::default();
    let canvas = Canvas::new(&editing);
    areas.append(&canvas_area(&canvas));

    let inspector = inspector::build(&printers, &editing);
    let split = adw::OverlaySplitView::builder()
        .content(&areas)
        .sidebar(&inspector.page)
        .sidebar_position(gtk::PackType::End)
        .build();
    // Both directions: a swipe or Escape also closes the sidebar, and the
    // button must not stay pressed when that happens.
    split
        .bind_property("show-sidebar", &inspector_button, "active")
        .bidirectional()
        .sync_create()
        .build();

    let pages = gtk::Stack::new();
    pages.add_named(&empty_state(), Some("empty"));
    pages.add_named(&split, Some("editor"));

    let content = adw::ToolbarView::new();
    content.add_top_bar(&header);
    // The inspector is hidden until a label is open, and in narrow windows:
    // problems are also announced here.
    let banner = adw::Banner::builder().use_markup(false).build();
    content.add_top_bar(&banner);
    content.set_content(Some(&pages));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(APP_NAME)
        .default_width(1000)
        .default_height(640)
        // libadwaita requires a minimum size on a window with breakpoints.
        .width_request(360)
        .height_request(294)
        .content(&content)
        .build();

    // Only the last matching breakpoint applies, so the narrow one repeats what
    // the medium one sets.
    let medium = breakpoint(720.0);
    medium.add_setter(&split, "collapsed", Some(&true.to_value()));
    window.add_breakpoint(medium);

    let narrow = breakpoint(500.0);
    narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
    // The palette moves above the canvas to give it the full width.
    narrow.add_setter(
        &areas,
        "orientation",
        Some(&gtk::Orientation::Vertical.to_value()),
    );
    narrow.add_setter(
        &palette,
        "orientation",
        Some(&gtk::Orientation::Horizontal.to_value()),
    );
    window.add_breakpoint(narrow);

    add_actions(&window, &pages, &split, &title, &inspector_button);
    add_new_label_action(&window, &printers, &editing);
    add_editor_actions(&window, &editing, &canvas);
    add_printer_actions(&window, &printers);
    show_printer(&printers, &title, &banner);
    Editor {
        window,
        pages,
        split,
        areas,
        palette,
        title,
        inspector_button,
        banner,
        printers,
        editing,
        canvas,
        inspector,
    }
}

/// A new label takes the width of the tape in the selected printer.
fn new_label(printers: &Printers) -> Document {
    let installed = match printers.selected().map(|printer| &printer.state) {
        Some(State::Ready(details)) => details.tape.as_ref(),
        _ => None,
    };
    let media = installed
        .and_then(|tape| Media::tze(tape.width_mm))
        .or_else(|| Media::tze(DEFAULT_TAPE_MM));
    match media {
        Some(media) => Document::for_media(&media, DEFAULT_LENGTH),
        // Only reachable if the default tape left the table of ptouch-core,
        // which a test notices.
        None => Document::new(Length::from_mm(f64::from(DEFAULT_TAPE_MM)), DEFAULT_LENGTH),
    }
}

/// The canvas, scrollable when zoomed, with the zoom buttons over it.
fn canvas_area(canvas: &Canvas) -> gtk::Overlay {
    let scrolled = gtk::ScrolledWindow::builder()
        .child(canvas)
        .hexpand(true)
        .vexpand(true)
        .build();
    let zoom = gtk::Box::builder()
        .css_classes(["toolbar", "osd"])
        .halign(gtk::Align::End)
        .valign(gtk::Align::End)
        .margin_end(12)
        .margin_bottom(12)
        .build();
    for (icon, name, shortcut, action) in [
        ("zoom-out-symbolic", "Zoom Out", "Ctrl+-", "win.zoom-out"),
        (
            "zoom-fit-best-symbolic",
            "Fit Label",
            "Ctrl+0",
            "win.zoom-fit",
        ),
        ("zoom-in-symbolic", "Zoom In", "Ctrl++", "win.zoom-in"),
    ] {
        let button = gtk::Button::builder()
            .icon_name(icon)
            .tooltip_text(format!("{name} ({shortcut})"))
            .action_name(action)
            .build();
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        zoom.append(&button);
    }
    let overlay = gtk::Overlay::builder().child(&scrolled).build();
    overlay.add_overlay(&zoom);
    overlay
}

/// The commands that need an open label.
fn add_editor_actions(window: &adw::ApplicationWindow, editing: &Store<Editing>, canvas: &Canvas) {
    let add_text = gio::SimpleAction::new("add-text", None);
    add_text.connect_activate(glib::clone!(
        #[strong]
        editing,
        #[weak]
        canvas,
        move |_, _| {
            editing.update(Editing::add_text);
            // So that the arrows move the new text at once.
            canvas.grab_focus();
        }
    ));
    let mut actions = vec![add_text];
    for (name, steps) in [
        ("zoom-in", Some(1.0)),
        ("zoom-out", Some(-1.0)),
        ("zoom-fit", None),
    ] {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(glib::clone!(
            #[weak]
            canvas,
            move |_, _| match steps {
                Some(steps) => canvas.zoom(steps, None),
                None => canvas.zoom_to_fit(),
            }
        ));
        actions.push(action);
    }
    for action in &actions {
        window.add_action(action);
    }
    editing.subscribe(move |editing| {
        for action in &actions {
            action.set_enabled(editing.document().is_some());
        }
    });
}

fn add_new_label_action(
    window: &adw::ApplicationWindow,
    printers: &Controller,
    editing: &Store<Editing>,
) {
    // A second handler on the action that opens the editor.
    let Some(new) = window
        .lookup_action("new")
        .and_downcast::<gio::SimpleAction>()
    else {
        return;
    };
    new.connect_activate(glib::clone!(
        #[strong]
        printers,
        #[strong]
        editing,
        move |_, _| {
            let document = new_label(&printers.store.snapshot());
            editing.update(|editing| editing.open(document));
        }
    ));
}

fn add_printer_actions(window: &adw::ApplicationWindow, printers: &Controller) {
    let refresh = gio::SimpleAction::new("refresh-printers", None);
    refresh.connect_activate(glib::clone!(
        #[strong]
        printers,
        move |_, _| printers.refresh()
    ));
    window.add_action(&refresh);
}

/// Keep the title and the banner in step with the selected printer.
fn show_printer(printers: &Controller, title: &adw::WindowTitle, banner: &adw::Banner) {
    printers.store.subscribe(glib::clone!(
        #[weak]
        title,
        #[weak]
        banner,
        move |printers| {
            title.set_subtitle(&subtitle(printers));
            let problem = printers.scan_problem.as_ref().or(
                match printers.selected().map(|printer| &printer.state) {
                    Some(State::Failed(problem)) => Some(problem),
                    _ => None,
                },
            );
            banner.set_title(&problem.map(|problem| problem.advice()).unwrap_or_default());
            banner.set_revealed(problem.is_some());
        }
    ));
}

fn subtitle(printers: &Printers) -> String {
    match printers.selected() {
        Some(printer) => format!("{} · {}", printer.model, printer.state.summary()),
        None if printers.list().is_empty() => "No printer".to_owned(),
        None => "No printer selected".to_owned(),
    }
}

fn breakpoint(max_width: f64) -> adw::Breakpoint {
    adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        max_width,
        // Scales with the text size, unlike pixels.
        adw::LengthUnit::Sp,
    ))
}

fn header(title: &adw::WindowTitle, inspector_button: &gtk::ToggleButton) -> adw::HeaderBar {
    let new = gtk::Button::builder()
        .icon_name("document-new-symbolic")
        .tooltip_text("New Label (Ctrl+N)")
        .action_name("win.new")
        .build();
    new.update_property(&[gtk::accessible::Property::Label("New Label")]);

    let menu = gio::Menu::new();
    menu.append(Some("_New Label"), Some("win.new"));
    menu.append(Some("_Properties"), Some("win.toggle-inspector"));
    menu.append(Some("Zoom _In"), Some("win.zoom-in"));
    menu.append(Some("Zoom _Out"), Some("win.zoom-out"));
    menu.append(Some("_Fit Label"), Some("win.zoom-fit"));
    menu.append(Some("_Refresh Printers"), Some("win.refresh-printers"));
    menu.append(Some("_About P-Touch Manager"), Some("win.about"));
    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .tooltip_text("Main Menu (F10)")
        .menu_model(&menu)
        .primary(true)
        .build();
    menu_button.update_property(&[gtk::accessible::Property::Label("Main Menu")]);

    let print = gtk::Button::builder()
        .label("_Print")
        .use_underline(true)
        .action_name("win.print")
        .css_classes(["suggested-action"])
        .build();

    let header = adw::HeaderBar::builder().title_widget(title).build();
    header.pack_start(&new);
    // Packed from the right edge inwards.
    header.pack_end(&menu_button);
    header.pack_end(inspector_button);
    header.pack_end(&print);
    header
}

fn empty_state() -> adw::StatusPage {
    let new = gtk::Button::builder()
        .label("_New Label")
        .use_underline(true)
        .action_name("win.new")
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .build();

    adw::StatusPage::builder()
        .icon_name("document-new-symbolic")
        .title("No Label Open")
        .description("Create a label to start editing.")
        .child(&new)
        .build()
}

fn add_actions(
    window: &adw::ApplicationWindow,
    pages: &gtk::Stack,
    split: &adw::OverlaySplitView,
    title: &adw::WindowTitle,
    inspector_button: &gtk::ToggleButton,
) {
    let toggle_inspector = gio::SimpleAction::new("toggle-inspector", None);
    toggle_inspector.set_enabled(false);
    toggle_inspector.connect_activate(glib::clone!(
        #[weak]
        split,
        move |_, _| split.set_show_sidebar(!split.shows_sidebar())
    ));
    window.add_action(&toggle_inspector);

    let new = gio::SimpleAction::new("new", None);
    new.connect_activate(glib::clone!(
        #[weak]
        pages,
        #[weak]
        title,
        #[weak]
        inspector_button,
        #[weak]
        toggle_inspector,
        move |_, _| {
            pages.set_visible_child_name("editor");
            title.set_title("Untitled Label");
            inspector_button.set_visible(true);
            toggle_inspector.set_enabled(true);
        }
    ));
    window.add_action(&new);

    let about = gio::SimpleAction::new("about", None);
    about.connect_activate(glib::clone!(
        #[weak]
        window,
        move |_, _| {
            adw::AboutDialog::builder()
                .application_name(APP_NAME)
                .application_icon("printer")
                .developer_name("Axel Haustant")
                .version(env!("CARGO_PKG_VERSION"))
                .website(env!("CARGO_PKG_REPOSITORY"))
                .license_type(gtk::License::Gpl30)
                .build()
                .present(Some(&window));
        }
    ));
    window.add_action(&about);

    // Declared now so that their buttons and shortcuts exist; they stay disabled
    // until printing and editing are implemented.
    for name in ["print", "add-image"] {
        let action = gio::SimpleAction::new(name, None);
        action.set_enabled(false);
        window.add_action(&action);
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::printer::{Details, Problem, Tape};
    use crate::ui::test_support::{FakePrinters, application, found, wait_until};

    /// A presented window, destroyed when the test ends, even on a failure:
    /// `cargo test` runs every widget test on the same thread.
    struct Open(Editor);

    impl Open {
        fn new() -> Self {
            Self::sized(1000, 640)
        }

        fn sized(width: i32, height: i32) -> Self {
            Self::with(width, height, FakePrinters::default())
        }

        fn with(width: i32, height: i32, printers: Arc<FakePrinters>) -> Self {
            let editor = build(&application(), printers);
            editor.window.set_default_size(width, height);
            // A tiling window manager ignores the default size of a resizable
            // window, which would make the layout depend on who runs the test.
            editor.window.set_resizable(false);
            editor.window.present();
            wait_until("the window is shown", || editor.window.width() > 0);
            Self(editor)
        }

        fn shows(&self, subtitle: &str) {
            wait_until(subtitle, || self.0.title.subtitle() == subtitle);
        }

        fn activate(&self, action: &str) {
            gio::prelude::ActionGroupExt::activate_action(&self.0.window, action, None);
        }

        fn enabled(&self, action: &str) -> bool {
            self.0.window.is_action_enabled(action)
        }

        fn page(&self) -> Option<glib::GString> {
            self.0.pages.visible_child_name()
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            self.0.window.destroy();
        }
    }

    #[gtk::test]
    fn the_window_starts_with_no_label_open() {
        let open = Open::new();

        assert_eq!(open.page().as_deref(), Some("empty"));
        assert_eq!(open.0.title.title(), APP_NAME);
        open.shows("No printer");
        assert!(!open.0.banner.is_revealed());
        assert!(!open.0.inspector_button.is_visible());
        assert!(open.enabled("new"));
        assert!(!open.enabled("toggle-inspector"));
    }

    #[gtk::test]
    fn a_new_label_opens_the_editor() {
        let open = Open::new();

        open.activate("new");

        assert_eq!(open.page().as_deref(), Some("editor"));
        assert_eq!(open.0.title.title(), "Untitled Label");
        assert!(open.0.inspector_button.is_visible());
        assert!(open.enabled("toggle-inspector"));
    }

    #[rstest]
    #[case::the_installed_tape(Some(24), "24 mm × 50 mm")]
    #[case::the_narrowest_tape(Some(4), "3.5 mm × 50 mm")]
    #[case::no_tape(None, "12 mm × 50 mm")]
    #[case::an_unknown_tape(Some(15), "12 mm × 50 mm")]
    #[gtk::test]
    fn a_new_label_takes_the_width_of_the_tape(#[case] tape: Option<u8>, #[case] size: &str) {
        let printers = FakePrinters::default();
        printers.connect(found("a"));
        printers.reply(Ok(Details {
            tape: tape.map(|width_mm| Tape {
                width_mm,
                kind: "Laminated".into(),
            }),
        }));
        let open = Open::with(1000, 640, printers);
        open.shows("PT-E560BT · Ready");

        open.activate("new");

        assert_eq!(
            open.0.inspector.label_size.subtitle().as_deref(),
            Some(size)
        );
    }

    #[gtk::test]
    fn a_new_label_without_a_printer_is_for_12_mm_tape() {
        let open = Open::new();
        assert!(open.0.editing.snapshot().document().is_none());

        open.activate("new");

        assert_eq!(
            open.0.inspector.label_size.subtitle().as_deref(),
            Some("12 mm × 50 mm")
        );
    }

    #[gtk::test]
    fn unimplemented_commands_cannot_be_used() {
        let open = Open::new();
        open.activate("new");

        for action in ["print", "add-image"] {
            assert!(!open.enabled(action), "{action}");
        }
    }

    #[gtk::test]
    fn the_editing_commands_need_a_label() {
        let open = Open::new();
        let actions = ["add-text", "zoom-in", "zoom-out", "zoom-fit"];
        for action in actions {
            assert!(!open.enabled(action), "{action}");
        }

        open.activate("new");

        for action in actions {
            assert!(open.enabled(action), "{action}");
        }
    }

    #[gtk::test]
    fn the_inspector_describes_the_selected_text() {
        let open = Open::new();
        open.activate("new");
        let inspector = &open.0.inspector;
        assert!(!inspector.selection.is_visible());

        open.activate("add-text");

        assert!(inspector.selection.is_visible());
        assert_eq!(inspector.kind.subtitle().as_deref(), Some("Text"));
        let before = inspector.position.subtitle();
        assert!(
            inspector
                .size
                .subtitle()
                .is_some_and(|size| size.starts_with("20 mm"))
        );

        open.0
            .canvas
            .key(gtk::gdk::Key::Right, gtk::gdk::ModifierType::empty());
        assert_ne!(inspector.position.subtitle(), before);

        open.0
            .canvas
            .key(gtk::gdk::Key::Escape, gtk::gdk::ModifierType::empty());
        assert!(!inspector.selection.is_visible());
    }

    #[gtk::test]
    fn zooming_scrolls_a_label_larger_than_the_window() {
        let open = Open::new();
        open.activate("new");
        wait_until("the canvas is shown", || open.0.canvas.width() > 0);
        let fitted = open.0.canvas.width();

        for _ in 0..6 {
            open.activate("zoom-in");
        }
        wait_until("the canvas grows", || open.0.canvas.width() > fitted);

        open.activate("zoom-fit");
        wait_until("the label fits again", || open.0.canvas.width() == fitted);
    }

    #[gtk::test]
    fn zooming_keeps_the_selected_object_in_view() {
        let open = Open::new();
        open.activate("new");
        open.activate("add-text");
        wait_until("the canvas is shown", || open.0.canvas.width() > 0);
        let scrolled = open
            .0
            .canvas
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
            .expect("a scrolled canvas");

        // Each step is laid out before the next, as when a user zooms.
        for _ in 0..6 {
            let before = open.0.canvas.width();
            open.activate("zoom-in");
            wait_until("the step is laid out", || open.0.canvas.width() > before);
        }

        // The text is in the middle of the label: so must the view be.
        let horizontal = scrolled.hadjustment();
        wait_until("the view follows", || {
            let middle = horizontal.value() + horizontal.page_size() / 2.0;
            horizontal.upper() > horizontal.page_size() * 2.0
                && (middle - horizontal.upper() / 2.0).abs() < 4.0
        });
    }

    #[gtk::test]
    fn the_inspector_button_follows_the_inspector() {
        let open = Open::new();
        open.activate("new");
        assert!(open.0.split.shows_sidebar());
        assert!(open.0.inspector_button.is_active());

        open.activate("toggle-inspector");
        assert!(!open.0.split.shows_sidebar());
        assert!(!open.0.inspector_button.is_active());

        open.0.inspector_button.set_active(true);
        assert!(open.0.split.shows_sidebar());
    }

    #[rstest]
    #[case::wide_shows_everything_side_by_side(1000, false, gtk::Orientation::Horizontal)]
    #[case::medium_overlays_the_inspector(700, true, gtk::Orientation::Horizontal)]
    #[case::narrow_also_moves_the_palette_above(400, true, gtk::Orientation::Vertical)]
    #[gtk::test]
    fn the_layout_adapts_to_the_width(
        #[case] width: i32,
        #[case] collapsed: bool,
        #[case] areas: gtk::Orientation,
    ) {
        let open = Open::sized(width, 560);
        open.activate("new");

        wait_until("the breakpoint applies", || {
            open.0.split.is_collapsed() == collapsed && open.0.areas.orientation() == areas
        });
        // The palette runs across the direction in which it sits beside the canvas.
        assert_ne!(open.0.palette.orientation(), areas);
    }

    #[gtk::test]
    fn a_connected_printer_is_selected_and_reports_ready() {
        let printers = FakePrinters::default();
        printers.connect(found("a"));
        printers.reply(Ok(Details {
            tape: Some(Tape {
                width_mm: 12,
                kind: "Laminated".into(),
            }),
        }));

        let open = Open::with(1000, 640, printers);

        open.shows("PT-E560BT · Ready");
        assert!(!open.0.banner.is_revealed());
    }

    #[gtk::test]
    fn a_printer_problem_is_announced_with_what_to_do() {
        let printers = FakePrinters::default();
        printers.connect(found("a"));
        printers.reply(Err(Problem::AccessDenied));

        let open = Open::with(1000, 640, printers);

        open.shows("PT-E560BT · Access denied");
        assert!(open.0.banner.is_revealed());
        assert!(open.0.banner.title().contains("udev rule"));
    }

    #[gtk::test]
    fn unplugging_and_replugging_updates_the_window() {
        let printers = FakePrinters::default();
        printers.connect(found("a"));
        let open = Open::with(1000, 640, printers.clone());
        open.shows("PT-E560BT · Ready");

        printers.disconnect_all();
        open.shows("PT-E560BT · Disconnected");

        printers.connect(found("a"));
        open.shows("PT-E560BT · Ready");
    }

    #[gtk::test]
    fn refreshing_reads_the_status_again() {
        let printers = FakePrinters::default();
        printers.connect(found("a"));
        let open = Open::with(1000, 640, printers.clone());
        open.shows("PT-E560BT · Ready");

        printers.reply(Err(Problem::Busy));
        open.activate("refresh-printers");

        open.shows("PT-E560BT · In use");
    }

    #[gtk::test]
    fn the_user_chooses_between_two_printers() {
        let printers = FakePrinters::default();
        printers.connect(found("a"));
        printers.connect(found("b"));
        let open = Open::with(1000, 640, printers);
        open.shows("No printer selected");

        open.0.printers.select(&found("b").id);

        open.shows("PT-E560BT · Ready");
    }

    fn radio_buttons(widget: &gtk::Widget, found: &mut Vec<gtk::CheckButton>) {
        if let Some(radio) = widget.downcast_ref::<gtk::CheckButton>() {
            found.push(radio.clone());
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            radio_buttons(&widget, found);
            child = widget.next_sibling();
        }
    }

    #[gtk::test]
    fn the_only_printer_cannot_be_unticked() {
        let printers = FakePrinters::default();
        printers.connect(found("a"));
        let open = Open::with(1000, 640, printers);
        open.shows("PT-E560BT · Ready");
        let mut radios = Vec::new();
        radio_buttons(open.0.window.upcast_ref(), &mut radios);
        let [radio] = radios.as_slice() else {
            panic!("expected one radio button, found {}", radios.len());
        };

        radio.activate();

        assert!(radio.is_active());
    }

    #[gtk::test]
    fn about_opens_a_dialog() {
        let open = Open::new();
        // libadwaita gives a dialog its own window when the parent cannot be
        // resized, and `visible_dialog` would then stay empty.
        open.0.window.set_resizable(true);

        open.activate("about");

        assert!(open.0.window.visible_dialog().is_some());
    }
}
