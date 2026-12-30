//! The main window: header bar, empty state, editor areas and how they adapt
//! to the window width.

use crate::i18n::fl;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use adw::{gio, glib, gtk};
use miette::Diagnostic;

use super::canvas::Canvas;
use super::files::{self, Files};
use super::inspector::Inspector;
use super::printers::Controller;
use super::store::Store;
use super::{EDIT_SHORTCUTS, inspector, palette, print};
use crate::document::{
    Content, Document, Length, Media, ShapeKind, Symbology, file_name, load_image,
};
use crate::editor::{Editor as Editing, TableCommand};
use crate::printer::{Backend, Printers, Problem, State};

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
    palette: gtk::Box,
    title: adw::WindowTitle,
    inspector_button: gtk::ToggleButton,
    banner: adw::Banner,
    printers: Controller,
    editing: Store<Editing>,
    canvas: Canvas,
    inspector: Inspector,
    toasts: adw::ToastOverlay,
    preview: Rc<print::Preview>,
    printing: gtk::Spinner,
    files: Rc<Files>,
}

pub(super) fn build(app: &adw::Application, backend: Arc<dyn Backend>) -> Editor {
    let printers = Controller::start(backend);
    let title = adw::WindowTitle::new(APP_NAME, "");
    let inspector_button = gtk::ToggleButton::builder()
        .icon_name("sidebar-show-right-symbolic")
        .tooltip_text(fl!("properties-f9"))
        // There are no properties to show until a label is open.
        .visible(false)
        .build();
    inspector_button.update_property(&[gtk::accessible::Property::Label(&fl!("properties"))]);
    let printing = gtk::Spinner::builder().visible(false).build();
    printing.update_property(&[gtk::accessible::Property::Label(&fl!("printing-indicator"))]);
    let header = header(&title, &inspector_button, &printing);

    let palette = palette::build();
    // The palette is under the label, not over it: it never hides what is drawn.
    let areas = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let editing = Store::<Editing>::default();
    let canvas = Canvas::new(&editing);
    areas.append(&canvas_area(&canvas));
    areas.append(&palette);

    let inspector = inspector::build(&printers, &editing);
    let split = adw::OverlaySplitView::builder()
        .content(&areas)
        .sidebar(&inspector.root)
        .sidebar_position(gtk::PackType::End)
        // A share of a medium window is so narrow that the titles of the
        // properties are written one letter per line.
        .min_sidebar_width(280.0)
        .build();
    // Both directions: a swipe or Escape also closes the sidebar, and the
    // button must not stay pressed when that happens.
    split
        .bind_property("show-sidebar", &inspector_button, "active")
        .bidirectional()
        .sync_create()
        .build();

    let toasts = adw::ToastOverlay::new();
    let pages = gtk::Stack::new();
    pages.add_named(&empty_state(), Some("empty"));
    pages.add_named(&split, Some("editor"));

    let content = adw::ToolbarView::new();
    content.add_top_bar(&header);
    // The inspector is hidden until a label is open, and in narrow windows:
    // problems are also announced here.
    let banner = adw::Banner::builder().use_markup(false).build();
    content.add_top_bar(&banner);
    toasts.set_child(Some(&pages));
    content.set_content(Some(&toasts));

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

    let medium = breakpoint(720.0);
    medium.add_setter(&split, "collapsed", Some(&true.to_value()));
    window.add_breakpoint(medium);

    add_actions(&window, &split);
    // Before printing watches the window close: changes are asked about first.
    let files = files::add(&window, &editing);
    add_new_label_action(&window, &printers, &editing, &files);
    show_label(&window, &editing, &pages, &title, &inspector_button);
    add_editor_actions(&window, &editing, &canvas);
    add_selection_actions(&window, &editing, &split, &inspector, &canvas);
    add_table_actions(&window, &editing);
    add_image_actions(&window, &editing, &canvas, &toasts);
    add_edit_shortcuts(&window);
    add_printer_actions(&window, &printers);
    show_printer(&printers, &title, &banner);
    let preview = add_print_action(&window, &printers, &editing, &toasts, &printing);
    Editor {
        window,
        pages,
        split,
        palette,
        title,
        inspector_button,
        banner,
        printers,
        editing,
        canvas,
        inspector,
        toasts,
        preview,
        printing,
        files,
    }
}

/// Printing: the preview, the job and its result. One job at a time.
fn add_print_action(
    window: &adw::ApplicationWindow,
    printers: &Controller,
    editing: &Store<Editing>,
    toasts: &adw::ToastOverlay,
    spinner: &gtk::Spinner,
) -> Rc<print::Preview> {
    let action = gio::SimpleAction::new("print", None);
    let printing = Rc::new(Cell::new(false));
    let close_after = Rc::new(Cell::new(false));

    let preview = print::build(
        printers,
        glib::clone!(
            #[strong]
            printers,
            #[strong]
            printing,
            #[strong]
            close_after,
            #[strong]
            action,
            #[weak]
            window,
            #[weak]
            toasts,
            #[weak]
            spinner,
            move |job| {
                let copies = job.copies;
                let done = glib::clone!(
                    #[strong]
                    printing,
                    #[strong]
                    close_after,
                    #[strong]
                    action,
                    #[weak]
                    window,
                    #[weak]
                    toasts,
                    #[weak]
                    spinner,
                    move |result: Result<(), Problem>, confirmed: u8| {
                        printing.set(false);
                        action.set_enabled(true);
                        spinner.set_spinning(false);
                        spinner.set_visible(false);
                        match result {
                            Ok(()) if close_after.get() => window.close(),
                            Ok(()) if copies == 1 => {
                                toasts.add_toast(adw::Toast::new(&fl!("label-printed")));
                            }
                            Ok(()) => {
                                let title = fl!("copies-label-printed", copies = copies);
                                toasts.add_toast(adw::Toast::new(&title));
                            }
                            Err(problem) => {
                                // The failure is read before the window closes.
                                close_after.set(false);
                                report(&window, &problem, confirmed, copies);
                            }
                        }
                    }
                );
                if printers.print(job, done) {
                    printing.set(true);
                    action.set_enabled(false);
                    spinner.set_visible(true);
                    spinner.set_spinning(true);
                }
            }
        ),
    );

    // A window closed during a job would end the process in the middle of it.
    window.connect_close_request(glib::clone!(
        #[strong]
        printing,
        #[weak]
        toasts,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_| {
            if !printing.get() {
                return glib::Propagation::Proceed;
            }
            close_after.set(true);
            toasts.add_toast(adw::Toast::new(&fl!("the-window-closes-when-the-label-is")));
            glib::Propagation::Stop
        }
    ));

    action.connect_activate(glib::clone!(
        #[strong]
        editing,
        #[strong]
        preview,
        #[weak]
        window,
        move |_, _| {
            if let Some(document) = editing.snapshot().document() {
                preview.open(document.clone(), &window);
            }
        }
    ));
    window.add_action(&action);
    editing.subscribe(move |editing| {
        action.set_enabled(editing.document().is_some() && !printing.get());
    });
    preview
}

/// A failure stays on screen until it is read.
fn report(window: &adw::ApplicationWindow, problem: &Problem, confirmed: u8, copies: u8) {
    let heading = match problem {
        Problem::Unconfirmed => &fl!("check-the-printer"),
        _ => &fl!("printing-failed-title"),
    };
    // So that the user knows how many are left to print.
    let mut body = problem.advice();
    if confirmed > 0 {
        let printed = fl!(
            "confirmed-of-copies-copy-was-printed",
            confirmed = confirmed.to_string(),
            copies = copies
        );
        body = format!("{printed} {body}");
    }
    let dialog = adw::AlertDialog::new(Some(heading), Some(&body));
    dialog.add_response("close", &fl!("close-mnemonic"));
    dialog.present(Some(window));
}

/// A new label takes the width of the tape in the selected printer.
fn new_label(printers: &Printers) -> Document {
    let installed = printers
        .selected()
        .and_then(|printer| printer.state.details())
        .and_then(|details| details.tape.as_ref());
    let media = installed
        .and_then(|tape| Media::tze(tape.width_mm))
        .or_else(|| Media::tze(DEFAULT_TAPE_MM));
    let mut document = match media {
        Some(media) => Document::for_media(&media, DEFAULT_LENGTH),
        // Only reachable if the default tape left the table of ptouch-core,
        // which a test notices.
        None => Document::new(Length::from_mm(f64::from(DEFAULT_TAPE_MM)), DEFAULT_LENGTH),
    };
    // How long the content is, is rarely known beforehand.
    document.auto_length = true;
    document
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
        (
            "zoom-out-symbolic",
            fl!("zoom-out"),
            "Ctrl+-",
            "win.zoom-out",
        ),
        (
            "zoom-fit-best-symbolic",
            fl!("fit-label"),
            "Ctrl+0",
            "win.zoom-fit",
        ),
        ("zoom-in-symbolic", fl!("zoom-in"), "Ctrl++", "win.zoom-in"),
    ] {
        let button = gtk::Button::builder()
            .icon_name(icon)
            .tooltip_text(format!("{name} ({shortcut})"))
            .action_name(action)
            .build();
        button.update_property(&[gtk::accessible::Property::Label(&name)]);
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
    type Add = fn(&mut Editing);
    let shapes: [(&str, Add); 8] = [
        ("add-line", Editing::add_line),
        ("add-frame", Editing::add_frame),
        ("add-table", Editing::add_table),
        ("add-barcode", |editing| {
            editing.add_code(Symbology::Code128)
        }),
        ("add-qr-code", |editing| editing.add_code(Symbology::QrCode)),
        ("add-rectangle", |editing| {
            editing.add_shape(ShapeKind::Rectangle)
        }),
        ("add-ellipse", |editing| {
            editing.add_shape(ShapeKind::Ellipse)
        }),
        ("add-triangle", |editing| {
            editing.add_shape(ShapeKind::Triangle)
        }),
    ];
    for (name, add) in shapes {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(glib::clone!(
            #[strong]
            editing,
            #[weak]
            canvas,
            move |_, _| {
                editing.update(add);
                canvas.grab_focus();
            }
        ));
        actions.push(action);
    }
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

/// The commands on the selected object and on the history.
fn add_selection_actions(
    window: &adw::ApplicationWindow,
    editing: &Store<Editing>,
    split: &adw::OverlaySplitView,
    inspector: &Inspector,
    canvas: &Canvas,
) {
    type Command = fn(&mut Editing);
    /// Whether a command can be used.
    type Allowed = fn(&Editing) -> bool;
    let selected: Allowed = |editing| editing.selected().is_some();
    let commands: [(&str, Command, Allowed); 6] = [
        ("delete", Editing::delete, selected),
        ("duplicate", Editing::duplicate, selected),
        ("bring-to-front", Editing::bring_to_front, selected),
        ("send-to-back", Editing::send_to_back, selected),
        ("undo", Editing::undo, Editing::can_undo),
        ("redo", Editing::redo, Editing::can_redo),
    ];
    let mut actions = Vec::new();
    for (name, command, allowed) in commands {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(glib::clone!(
            #[strong]
            editing,
            move |_, _| editing.update(command)
        ));
        actions.push((action, allowed));
    }

    let edit_text = gio::SimpleAction::new("edit-text", None);
    let data = inspector.code.data.clone();
    let state = editing.clone();
    edit_text.connect_activate(glib::clone!(
        #[weak]
        split,
        #[weak]
        data,
        #[weak]
        canvas,
        move |_, _| {
            let code = matches!(
                state.snapshot().selected().map(|object| &object.content),
                Some(Content::Code(_))
            );
            // A text or a cell is typed on the label, a code in the properties.
            if code {
                split.set_show_sidebar(true);
                data.grab_focus();
            } else {
                canvas.type_text();
            }
        }
    ));
    actions.push((edit_text, |editing| {
        matches!(
            editing.selected().map(|object| &object.content),
            Some(Content::Text(_) | Content::Code(_) | Content::Table(_))
        )
    }));

    for (action, _) in &actions {
        window.add_action(action);
    }
    editing.subscribe(move |editing| {
        for (action, allowed) in &actions {
            action.set_enabled(allowed(editing));
        }
    });
}

/// The commands on the rows, columns and cells of the selected table.
fn add_table_actions(window: &adw::ApplicationWindow, editing: &Store<Editing>) {
    let commands = [
        ("table-insert-row-above", TableCommand::InsertRowAbove),
        ("table-insert-row-below", TableCommand::InsertRowBelow),
        ("table-remove-row", TableCommand::RemoveRow),
        ("table-insert-column-left", TableCommand::InsertColumnLeft),
        ("table-insert-column-right", TableCommand::InsertColumnRight),
        ("table-remove-column", TableCommand::RemoveColumn),
        ("table-merge-right", TableCommand::MergeRight),
        ("table-merge-down", TableCommand::MergeDown),
        ("table-split", TableCommand::Split),
        ("table-equalize-rows", TableCommand::EqualizeRows),
        ("table-equalize-columns", TableCommand::EqualizeColumns),
    ];
    let actions = commands.map(|(name, command)| {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(glib::clone!(
            #[strong]
            editing,
            move |_, _| editing.update(|editing| editing.change_table(command))
        ));
        window.add_action(&action);
        (action, command)
    });
    editing.subscribe(move |editing| {
        for (action, command) in &actions {
            action.set_enabled(editing.can_change_table(*command));
        }
    });
}

/// Adding an image and replacing one: both choose a file first.
fn add_image_actions(
    window: &adw::ApplicationWindow,
    editing: &Store<Editing>,
    canvas: &Canvas,
    toasts: &adw::ToastOverlay,
) {
    for (name, title, replace) in [
        ("add-image", fl!("add-image"), false),
        ("replace-image", fl!("replace-image"), true),
    ] {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(glib::clone!(
            #[weak]
            window,
            #[weak]
            canvas,
            #[weak]
            toasts,
            #[strong]
            editing,
            move |_, _| {
                let images = gtk::FileFilter::new();
                images.set_name(Some(&fl!("images")));
                images.add_pixbuf_formats();
                images.add_mime_type("image/svg+xml");
                let filters = gio::ListStore::new::<gtk::FileFilter>();
                filters.append(&images);
                let dialog = gtk::FileDialog::builder()
                    .title(title.as_str())
                    .modal(true)
                    .filters(&filters)
                    .build();
                dialog.open(
                    Some(&window),
                    None::<&gio::Cancellable>,
                    glib::clone!(
                        #[weak]
                        canvas,
                        #[weak]
                        toasts,
                        #[strong]
                        editing,
                        move |chosen| {
                            // An error here is the user closing the dialog.
                            let Some(path) = chosen.ok().and_then(|file| file.path()) else {
                                return;
                            };
                            open_image(path, replace, &editing, &toasts);
                            canvas.grab_focus();
                        }
                    ),
                );
            }
        ));
        window.add_action(&action);
        editing.subscribe(move |editing| {
            let image = matches!(
                editing.selected().map(|object| &object.content),
                Some(Content::Image(_))
            );
            action.set_enabled(if replace {
                image
            } else {
                editing.document().is_some()
            });
        });
    }
}

/// Read an image outside the main loop, then add it or put it in place of the
/// selected one.
fn open_image(path: PathBuf, replace: bool, editing: &Store<Editing>, toasts: &adw::ToastOverlay) {
    let editing = editing.clone();
    let toasts = toasts.downgrade();
    glib::spawn_future_local(async move {
        let Ok(loaded) = gio::spawn_blocking(move || load_image(&path)).await else {
            // The thread panicked, which the panic hook has reported.
            return;
        };
        match loaded {
            Ok(loaded) => editing.update(|editing| {
                if replace {
                    editing.replace_image(loaded);
                } else {
                    editing.add_image(loaded);
                }
            }),
            Err(error) => {
                let advice = error.help().map(|help| help.to_string());
                let toast = adw::Toast::builder()
                    // A file name must not be parsed as markup.
                    .use_markup(false)
                    .title(format!("{error}. {}", advice.unwrap_or_default()))
                    .build();
                if let Some(toasts) = toasts.upgrade() {
                    toasts.add_toast(toast);
                }
            }
        }
    });
}

fn add_edit_shortcuts(window: &adw::ApplicationWindow) {
    let shortcuts = gtk::ShortcutController::new();
    for (trigger, action) in EDIT_SHORTCUTS {
        shortcuts.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(trigger),
            Some(gtk::NamedAction::new(action)),
        ));
    }
    window.add_controller(shortcuts);
}

fn add_new_label_action(
    window: &adw::ApplicationWindow,
    printers: &Controller,
    editing: &Store<Editing>,
    files: &Rc<Files>,
) {
    let new = gio::SimpleAction::new("new", None);
    new.connect_activate(glib::clone!(
        #[strong]
        printers,
        #[strong]
        editing,
        #[weak]
        files,
        move |_, _| {
            let (printers, editing) = (printers.clone(), editing.clone());
            files.confirm_discard(move || {
                let document = new_label(&printers.store.snapshot());
                editing.update(|editing| editing.open(document));
            });
        }
    ));
    window.add_action(&new);
}

/// Show the editor once a label is open, and name it in the title, marked while
/// it has changes to save.
fn show_label(
    window: &adw::ApplicationWindow,
    editing: &Store<Editing>,
    pages: &gtk::Stack,
    title: &adw::WindowTitle,
    inspector_button: &gtk::ToggleButton,
) {
    let toggle_inspector = window
        .lookup_action("toggle-inspector")
        .and_downcast::<gio::SimpleAction>();
    editing.subscribe(glib::clone!(
        #[weak]
        pages,
        #[weak]
        title,
        #[weak]
        inspector_button,
        move |editor| {
            if editor.document().is_none() {
                return;
            }
            pages.set_visible_child_name("editor");
            inspector_button.set_visible(true);
            if let Some(action) = &toggle_inspector {
                action.set_enabled(true);
            }
            let name = editor
                .file()
                .map_or_else(|| fl!("untitled-label"), file_name);
            let mark = if editor.modified() { "• " } else { "" };
            title.set_title(&format!("{mark}{name}"));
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
        None if printers.list().is_empty() => fl!("no-printer"),
        None => fl!("no-printer-selected"),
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

fn header(
    title: &adw::WindowTitle,
    inspector_button: &gtk::ToggleButton,
    printing: &gtk::Spinner,
) -> adw::HeaderBar {
    let new = gtk::Button::builder()
        .icon_name("document-new-symbolic")
        .tooltip_text(fl!("new-label-ctrl-n"))
        .action_name("win.new")
        .build();
    new.update_property(&[gtk::accessible::Property::Label(&fl!("new-label"))]);

    let menu = gio::Menu::new();
    menu.append(Some(&fl!("new-label-mnemonic")), Some("win.new"));
    menu.append(Some(&fl!("open-mnemonic")), Some("win.open"));
    menu.append(Some(&fl!("save-mnemonic")), Some("win.save"));
    menu.append(Some(&fl!("save-as-mnemonic")), Some("win.save-as"));
    menu.append(Some(&fl!("undo-mnemonic")), Some("win.undo"));
    menu.append(Some(&fl!("redo-mnemonic")), Some("win.redo"));
    menu.append(
        Some(&fl!("properties-mnemonic")),
        Some("win.toggle-inspector"),
    );
    menu.append(Some(&fl!("zoom-in-mnemonic")), Some("win.zoom-in"));
    menu.append(Some(&fl!("zoom-out-mnemonic")), Some("win.zoom-out"));
    menu.append(Some(&fl!("fit-label-mnemonic")), Some("win.zoom-fit"));
    menu.append(
        Some(&fl!("refresh-printers-mnemonic")),
        Some("win.refresh-printers"),
    );
    menu.append(
        Some(&fl!("about-p-touch-manager-mnemonic")),
        Some("win.about"),
    );
    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .tooltip_text(fl!("main-menu-f10"))
        .menu_model(&menu)
        .primary(true)
        .build();
    menu_button.update_property(&[gtk::accessible::Property::Label(&fl!("main-menu"))]);

    let print = gtk::Button::builder()
        .label(fl!("print-mnemonic"))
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
    header.pack_end(printing);
    header
}

fn empty_state() -> adw::StatusPage {
    let new = gtk::Button::builder()
        .label(fl!("new-label-mnemonic"))
        .use_underline(true)
        .action_name("win.new")
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .build();

    let open = gtk::Button::builder()
        .label(fl!("open-label-mnemonic"))
        .use_underline(true)
        .action_name("win.open")
        .halign(gtk::Align::Center)
        .css_classes(["pill"])
        .build();
    let buttons = gtk::Box::new(gtk::Orientation::Vertical, 12);
    buttons.append(&new);
    buttons.append(&open);

    adw::StatusPage::builder()
        .icon_name("document-new-symbolic")
        .title(fl!("no-label-open"))
        .description(fl!("create-a-label-or-open-one-you"))
        .child(&buttons)
        .build()
}

fn add_actions(window: &adw::ApplicationWindow, split: &adw::OverlaySplitView) {
    let toggle_inspector = gio::SimpleAction::new("toggle-inspector", None);
    toggle_inspector.set_enabled(false);
    toggle_inspector.connect_activate(glib::clone!(
        #[weak]
        split,
        move |_, _| split.set_show_sidebar(!split.shows_sidebar())
    ));
    window.add_action(&toggle_inspector);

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
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use rstest::rstest;

    use super::*;
    use crate::document::{Align, FontSize, Orientation, Rect, Text};
    use crate::document::{Fill, Pattern};
    use crate::printer::{Abilities, Cut, Details, Problem, Support, Tape};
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

    fn mm(value: f64) -> Length {
        Length::from_mm(value)
    }

    fn size_of(open: &Open) -> String {
        let editing = open.0.editing.snapshot();
        let document = editing.document().expect("open");
        format!("{} × {}", document.width, document.length)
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
                printable_dots: 76,
                dpi: 180,
            }),
            ..Details::default()
        }));
        let open = Open::with(1000, 640, printers);
        open.shows("PT-E560BT · Ready");

        open.activate("new");

        assert_eq!(size_of(&open), size);
    }

    #[gtk::test]
    fn a_new_label_without_a_printer_is_for_12_mm_tape() {
        let open = Open::new();
        assert!(open.0.editing.snapshot().document().is_none());

        open.activate("new");

        assert_eq!(size_of(&open), "12 mm × 50 mm");
    }

    /// A ready printer holding tape of this width, and a label with a text.
    fn printable(tape_mm: u8) -> (Arc<FakePrinters>, Open) {
        let printers = FakePrinters::default();
        printers.connect(found("A"));
        printers.reply(Ok(Details {
            tape: Some(Tape {
                width_mm: tape_mm,
                kind: "Laminated".into(),
                printable_dots: Media::tze(tape_mm).expect("a tape").printable_dots,
                dpi: 180,
            }),
            ..Details::default()
        }));
        let open = Open::with(1000, 640, printers.clone());
        open.shows("PT-E560BT · Ready");
        open.activate("new");
        open.activate("add-text");
        (printers, open)
    }

    fn can_print(open: &Open) -> bool {
        open.0.preview.print.is_sensitive()
    }

    #[gtk::test]
    fn printing_needs_a_label() {
        let open = Open::new();
        assert!(!open.enabled("print"));

        open.activate("new");

        assert!(open.enabled("print"));
    }

    #[gtk::test]
    fn the_dots_of_the_preview_are_printed() {
        let (printers, open) = printable(12);
        open.activate("print");
        wait_until("the label is drawn", || can_print(&open));
        assert!(open.0.preview.picture.paintable().is_some());
        assert!(!open.0.preview.obstacle.is_visible());

        open.0.preview.print.emit_clicked();

        wait_until("the job is done", || printers.printed().len() == 1);
        wait_until("the printer is ready again", || open.enabled("print"));
        let editing = open.0.editing.snapshot();
        let media = Media::tze(12).expect("a tape");
        let expected = editing
            .document()
            .expect("open")
            .render(&media, &mut Default::default())
            .expect("renders");
        let job = &printers.printed()[0];
        assert_eq!((job.tape_mm, &job.label), (12, &expected));
    }

    /// A printer that can do everything, as a PT-E560BT with laminated tape.
    fn able(printers: &FakePrinters) -> Abilities {
        let abilities = Abilities {
            half_cut: Support::Available,
            no_cut: true,
            high_resolution: Support::Available,
        };
        printers.reply(Ok(Details {
            tape: Some(Tape {
                width_mm: 12,
                kind: "Laminated".into(),
                printable_dots: 76,
                dpi: 180,
            }),
            abilities,
        }));
        abilities
    }

    /// Open the preview of [`printable`] with a printer that can do everything.
    fn able_preview() -> (Arc<FakePrinters>, Open) {
        let (printers, open) = printable(12);
        able(&printers);
        open.activate("print");
        let settings = &open.0.preview.settings;
        wait_until("the printer is read again", || {
            settings.quality.is_visible() && can_print(&open)
        });
        (printers, open)
    }

    #[gtk::test]
    fn the_settings_are_sent_with_the_job() {
        let (printers, open) = able_preview();
        let settings = &open.0.preview.settings;

        settings.copies.set_value(3.0);
        settings.cut.set_selected(1);
        open.0.preview.print.emit_clicked();

        wait_until("the job is done", || printers.printed().len() == 1);
        let job = &printers.printed()[0];
        assert_eq!((job.copies, job.cut), (3, Cut::Full));
        assert!(!job.high_resolution);
    }

    #[gtk::test]
    fn copies_start_again_at_one_and_the_other_choices_are_kept() {
        let (printers, open) = able_preview();
        let settings = &open.0.preview.settings;
        settings.copies.set_value(3.0);
        settings.cut.set_selected(2);
        open.0.preview.dialog.force_close();

        open.activate("print");

        wait_until("the label is drawn", || can_print(&open));
        open.0.preview.print.emit_clicked();
        wait_until("the job is done", || printers.printed().len() == 1);
        let job = &printers.printed()[0];
        assert_eq!((job.copies, job.cut), (1, Cut::Strip));
    }

    #[gtk::test]
    fn high_resolution_and_mirroring_change_the_dots_shown_and_sent() {
        let (printers, open) = able_preview();
        let settings = &open.0.preview.settings;
        let media = Media::tze(12).expect("a tape");
        let editing = open.0.editing.snapshot();
        let expected = editing
            .document()
            .expect("open")
            .render_high_resolution(&media, &mut Default::default())
            .expect("renders")
            .flip_horizontal();

        settings.quality.set_active(true);
        settings.mirror.set_active(true);
        wait_until("the label is drawn again", || can_print(&open));
        open.0.preview.print.emit_clicked();

        wait_until("the job is done", || printers.printed().len() == 1);
        let job = &printers.printed()[0];
        assert!(job.high_resolution);
        assert_eq!(job.label, expected);
    }

    #[gtk::test]
    fn settings_a_printer_cannot_do_are_not_offered() {
        let (_printers, open) = printable(12);

        open.activate("print");

        wait_until("the label is drawn", || can_print(&open));
        let settings = &open.0.preview.settings;
        assert!(!settings.quality.is_visible());
        // Full cut and strip only.
        assert_eq!(settings.cut.model().map(|model| model.n_items()), Some(2));
    }

    #[gtk::test]
    fn a_setting_the_tape_refuses_says_why() {
        let (printers, open) = printable(12);
        printers.reply(Ok(Details {
            abilities: Abilities {
                half_cut: Support::Unavailable,
                no_cut: true,
                high_resolution: Support::Unavailable,
            },
            tape: Some(Tape {
                width_mm: 12,
                kind: "Non-laminated".into(),
                printable_dots: 76,
                dpi: 180,
            }),
        }));

        open.activate("print");

        let settings = &open.0.preview.settings;
        wait_until("the printer is read again", || {
            settings.quality.is_visible()
        });
        assert!(!settings.quality.is_sensitive());
        assert_eq!(
            settings.quality.subtitle().as_deref(),
            Some("Needs a laminated tape")
        );
        assert_eq!(
            settings.cut.subtitle().as_deref(),
            Some("This tape cannot be half cut")
        );
    }

    #[gtk::test]
    fn a_job_of_several_copies_shows_its_progress_and_what_was_printed() {
        let (printers, open) = able_preview();
        printers.fail_jobs(Problem::Unconfirmed);
        open.0.window.set_resizable(true);
        open.0.preview.settings.copies.set_value(3.0);
        let gate = printers.hold_jobs();

        open.0.preview.print.emit_clicked();
        open.shows("PT-E560BT · Printing 3 of 3…");
        drop(gate);

        let alert = || {
            open.0
                .window
                .visible_dialog()
                .and_downcast::<adw::AlertDialog>()
        };
        wait_until("the failure is reported", || alert().is_some());
        let body = alert().expect("an alert").body();
        assert!(body.starts_with("2 of 3 copies were printed."), "{body}");
    }

    #[gtk::test]
    fn without_a_printer_the_preview_says_why_it_cannot_print() {
        let open = Open::new();
        open.activate("new");

        open.activate("print");

        wait_until("the label is drawn", || {
            open.0.preview.picture.paintable().is_some()
        });
        assert!(!can_print(&open));
        assert!(open.0.preview.obstacle.label().starts_with("No printer"));
    }

    #[gtk::test]
    fn the_keyboard_is_in_the_preview_while_it_is_open() {
        let open = Open::new();
        open.0.window.set_resizable(true);
        open.activate("new");
        open.activate("add-text");

        open.activate("print");

        wait_until("the preview has the focus", || {
            gtk::prelude::GtkWindowExt::focus(&open.0.window)
                .is_some_and(|focus| focus.is_ancestor(&open.0.preview.dialog))
        });
    }

    #[gtk::test]
    fn another_tape_than_the_label_cannot_be_printed_on() {
        let (printers, open) = printable(24);
        open.0.editing.update(|editing| {
            editing.set_tape(Media::tze(12).expect("a tape"));
        });

        open.activate("print");

        wait_until("the reason is shown", || {
            open.0.preview.obstacle.label().contains("24 mm")
        });
        assert!(!can_print(&open));
        assert!(printers.printed().is_empty());
    }

    #[gtk::test]
    fn an_object_outside_the_label_is_announced_and_can_be_printed() {
        let (_printers, open) = printable(12);
        // A label that follows its content holds it wherever it is put.
        open.0.inspector.label.follow.set_active(false);
        open.0.inspector.geometry.x.set_value(45.0);

        open.activate("print");

        wait_until("the label is drawn", || can_print(&open));
        assert!(
            open.0
                .preview
                .warnings
                .label()
                .contains("outside the label")
        );
    }

    #[gtk::test]
    fn a_window_closed_while_printing_waits_for_the_job() {
        let (printers, open) = printable(12);
        open.0.window.set_resizable(true);
        open.activate("print");
        wait_until("the label is drawn", || can_print(&open));
        let gate = printers.hold_jobs();
        open.0.preview.print.emit_clicked();
        open.shows("PT-E560BT · Printing…");
        assert!(!open.enabled("print"));
        assert!(open.0.printing.is_visible());

        open.0.window.close();
        assert!(open.0.window.is_visible());
        // The label was not saved: that is asked first.
        answer(&open, "discard");
        assert!(open.0.window.is_visible());

        drop(gate);
        wait_until("the window closes", || !open.0.window.is_visible());
        assert_eq!(printers.printed().len(), 1);
    }

    #[gtk::test]
    fn a_failed_job_is_reported_with_what_to_do() {
        let (printers, open) = printable(12);
        printers.fail_jobs(Problem::Unconfirmed);
        // In a window that cannot be resized, as the tests make it, libadwaita
        // opens dialogs apart, where they cannot be looked up.
        open.0.window.set_resizable(true);
        open.activate("print");
        wait_until("the label is drawn", || can_print(&open));

        open.0.preview.print.emit_clicked();

        let alert = || {
            open.0
                .window
                .visible_dialog()
                .and_downcast::<adw::AlertDialog>()
        };
        wait_until("the failure is reported", || alert().is_some());
        let alert = alert().expect("an alert");
        assert_eq!(alert.heading().as_deref(), Some("Check the Printer"));
        assert!(alert.body().contains("may already be out"));
        open.shows("PT-E560BT · Unconfirmed");
        assert!(open.enabled("print"));
    }

    #[gtk::test]
    fn commands_are_enabled_when_they_apply() {
        let open = Open::new();
        let label = [
            "add-text",
            "add-image",
            "add-line",
            "add-rectangle",
            "add-ellipse",
            "add-triangle",
            "add-frame",
            "add-barcode",
            "add-qr-code",
            "add-table",
            "zoom-in",
            "zoom-out",
            "zoom-fit",
        ];
        let selection = [
            "delete",
            "duplicate",
            "bring-to-front",
            "send-to-back",
            "edit-text",
        ];
        let others = ["undo", "redo", "replace-image"];
        for action in label.iter().chain(&selection).chain(&others) {
            assert!(!open.enabled(action), "{action}");
        }

        open.activate("new");
        for action in label {
            assert!(open.enabled(action), "{action}");
        }
        assert!(!open.enabled("delete"));

        open.activate("add-text");
        for action in selection {
            assert!(open.enabled(action), "{action}");
        }
        assert!(open.enabled("undo"));
        assert!(!open.enabled("replace-image"));
        open.activate("undo");
        assert!(open.enabled("redo"));
        assert!(!open.enabled("delete"));
    }

    /// A label with one selected text.
    fn with_text() -> Open {
        let open = Open::new();
        open.activate("new");
        open.activate("add-text");
        open
    }

    fn text(open: &Open) -> Text {
        match open
            .0
            .editing
            .snapshot()
            .selected()
            .map(|o| o.content.clone())
        {
            Some(Content::Text(text)) => text,
            other => panic!("a selected text, not {other:?}"),
        }
    }

    #[gtk::test]
    fn the_inspector_shows_the_settings_of_the_selection() {
        let open = Open::new();
        open.activate("new");
        let inspector = &open.0.inspector;
        let shown = || {
            [
                &inspector.label.size,
                &inspector.text.group,
                &inspector.image.group,
                &inspector.geometry.group,
            ]
            .map(|group| group.is_visible())
        };
        assert_eq!(shown(), [true, false, false, false]);

        open.activate("add-text");

        assert_eq!(shown(), [false, true, false, true]);
    }

    fn content(open: &Open) -> Content {
        let editing = open.0.editing.snapshot();
        editing.selected().expect("a selection").content.clone()
    }

    #[rstest]
    #[case::line("add-line", "Line")]
    #[case::rectangle("add-rectangle", "Rectangle")]
    #[case::ellipse("add-ellipse", "Ellipse")]
    #[case::triangle("add-triangle", "Triangle")]
    #[case::frame("add-frame", "Frame")]
    #[case::barcode("add-barcode", "Code 128")]
    #[case::qr_code("add-qr-code", "QR Code")]
    #[case::table("add-table", "Table")]
    fn each_shape_can_be_added_from_its_command(
        #[case] action: &'static str,
        #[case] name: &'static str,
    ) {
        gtk::test_synced(move || {
            adw::init().expect("GTK starts");
            let open = Open::new();
            open.activate("new");

            open.activate(action);

            let editing = open.0.editing.snapshot();
            let added = editing.selected().expect("selected");
            assert_eq!(crate::ui::canvas::kind(added), name);
            assert!(open.enabled("duplicate"));
            // Only a text and a code have a content to type.
            let typed = action.contains("code") || action.contains("table");
            assert_eq!(open.enabled("edit-text"), typed);
        });
    }

    #[gtk::test]
    fn a_line_shows_its_length_and_thickness() {
        let open = Open::new();
        open.activate("new");
        open.activate("add-line");
        let inspector = &open.0.inspector;

        assert!(inspector.stroke.group.is_visible() && !inspector.text.group.is_visible());
        assert_eq!(inspector.stroke.group.title(), "Line");
        assert!(!inspector.stroke.fill.is_visible());
        assert_eq!(inspector.geometry.width.title(), "Length (mm)");
        assert!(!inspector.geometry.height.is_visible());

        inspector.stroke.thickness.set_value(2.0);
        inspector.stroke.pattern.set_selected(1);

        let height = open
            .0
            .editing
            .snapshot()
            .selected()
            .expect("selected")
            .frame
            .height;
        assert_eq!(height, Length::from_mm(2.0));
        assert_eq!(
            content(&open),
            Content::Line(crate::document::Line {
                pattern: Pattern::Dashed
            })
        );
        // Zero would leave nothing to see: the line stays at its thinnest.
        inspector.stroke.thickness.set_value(0.0);
        assert!((inspector.stroke.thickness.value() - 0.1).abs() < 1e-9);
    }

    #[gtk::test]
    fn the_frame_settings_change_the_frame() {
        let open = Open::new();
        open.activate("new");
        open.activate("add-frame");
        let fields = &open.0.inspector.frame;
        assert!(fields.group.is_visible() && !open.0.inspector.stroke.group.is_visible());
        assert!(fields.follow.is_active());
        assert!(!fields.corner.is_visible(), "a simple frame has no corners");

        fields.style.set_selected(3);
        assert!(fields.corner.is_visible());
        fields.thickness.set_value(1.0);
        fields.corner.set_value(3.0);
        fields.background.set_selected(1);
        fields.follow.set_active(false);

        let Content::Frame(frame) = content(&open) else {
            panic!("a frame");
        };
        assert_eq!(frame.style, crate::document::FrameKind::Rounded);
        assert_eq!(
            (frame.thickness, frame.corner),
            (Length::from_mm(1.0), Length::from_mm(3.0))
        );
        assert!(frame.white && !frame.follow);
    }

    #[gtk::test]
    fn moving_a_frame_is_shown_in_its_settings() {
        let open = Open::new();
        open.activate("new");
        open.activate("add-frame");

        open.0.inspector.geometry.x.set_value(5.0);

        assert!(!open.0.inspector.frame.follow.is_active());
    }

    #[gtk::test]
    fn the_code_settings_change_the_code() {
        let open = Open::new();
        open.activate("new");
        open.activate("add-qr-code");
        let fields = &open.0.inspector.code;
        assert!(fields.group.is_visible() && !open.0.inspector.text.group.is_visible());
        assert_eq!(fields.group.title(), "Two-Dimensional Code");
        assert!(fields.correction.is_visible() && !fields.caption.is_visible());
        fields.data.set_text("rack 4");
        assert!(fields.quiet_zone.is_active());
        fields.quiet_zone.set_active(false);
        fields.correction.set_selected(3);

        // Code 39, then ITF: each has a setting of its own.
        fields.symbology.set_selected(3);
        assert_eq!(fields.group.title(), "Barcode");
        assert!(fields.check_digit.is_visible() && !fields.correction.is_visible());
        fields.check_digit.set_active(true);
        fields.caption.set_active(false);
        fields.symbology.set_selected(8);
        assert!(fields.bearer_bars.is_visible());
        fields.bearer_bars.set_active(true);

        let Content::Code(code) = content(&open) else {
            panic!("a code");
        };
        assert_eq!(code.data, "rack 4");
        assert_eq!(code.symbology, Symbology::Itf);
        assert_eq!(code.correction, crate::document::Correction::High);
        assert!(code.check_digit && code.bearer_bars && !code.caption && !code.quiet_zone);
    }

    #[gtk::test]
    fn a_wrong_content_is_reported_and_blocks_printing() {
        let (_printers, open) = printable(12);
        open.activate("delete");
        open.activate("add-barcode");

        // EAN-13 takes digits, not letters.
        open.0.inspector.code.data.set_text("rack");
        open.0.inspector.code.symbology.set_selected(5);
        open.activate("print");

        assert!(open.0.inspector.problems.group.is_visible());
        wait_until("the reason is shown", || {
            open.0.preview.obstacle.is_visible()
        });
        assert!(!can_print(&open));
    }

    #[gtk::test]
    fn the_shape_settings_change_the_shape() {
        let open = Open::new();
        open.activate("new");
        open.activate("add-ellipse");
        let fields = &open.0.inspector.stroke;
        assert_eq!(fields.group.title(), "Shape");
        assert!(fields.fill.is_visible());
        assert!(open.0.inspector.geometry.height.is_visible());

        // Refused without a fill, and shown as it stays.
        fields.thickness.set_value(0.0);
        assert!((fields.thickness.value() - 0.5).abs() < 1e-9);

        fields.fill.set_selected(2);
        fields.thickness.set_value(0.0);
        fields.pattern.set_selected(2);

        let Content::Shape(shape) = content(&open) else {
            panic!("a shape");
        };
        assert_eq!(
            (shape.fill, shape.outline, shape.pattern),
            (Fill::White, Length::ZERO, Pattern::Dotted)
        );
    }

    #[gtk::test]
    fn the_text_fields_change_the_text() {
        let open = with_text();
        let fields = &open.0.inspector.text;

        fields.content.buffer().set_text("Port 1\nRack B");
        fields.bold.set_active(true);
        fields.italic.set_active(true);
        fields.underline.set_active(true);
        fields.align.set_selected(2);
        fields.fit.set_active(false);
        fields.size.set_value(9.5);

        let text = text(&open);
        assert_eq!(text.content, "Port 1\nRack B");
        assert!(text.bold && text.italic && text.underline);
        assert_eq!(text.align, Align::Right);
        assert_eq!(text.size, Some(FontSize::from_points(9.5)));
        assert!(fields.size.is_sensitive());
    }

    #[gtk::test]
    fn a_font_of_the_system_can_be_chosen() {
        let open = with_text();
        let font = &open.0.inspector.text.font;
        let fonts = || font.model().map_or(0, |model| model.n_items());
        wait_until("the fonts are listed", || fonts() > 1);
        // Listing them left the text on the default font.
        assert_eq!(text(&open).font, "");

        font.set_selected(1);
        assert_ne!(text(&open).font, "");
        font.set_selected(0);
        assert_eq!(text(&open).font, "");
    }

    #[gtk::test]
    fn the_fields_follow_the_text_without_changing_it() {
        let open = with_text();
        let fields = &open.0.inspector.text;
        fields.content.buffer().set_text("Typed");
        fields.bold.set_active(true);
        let history = open.0.editing.snapshot().can_redo();

        open.activate("undo");

        assert!(!history);
        assert!(!fields.bold.is_active());
        // Showing the old value did not count as a new change.
        assert!(open.0.editing.snapshot().can_redo());
    }

    fn typed(field: &gtk::TextView) -> String {
        let (start, end) = field.buffer().bounds();
        field.buffer().text(&start, &end, false).into()
    }

    /// Press a key in the field, as the capture phase sees it.
    fn press_in(field: &gtk::TextView, key: gtk::gdk::Key, modifiers: gtk::gdk::ModifierType) {
        let controllers = field.observe_controllers();
        for index in 0..controllers.n_items() {
            if let Some(keys) = controllers
                .item(index)
                .and_downcast::<gtk::EventControllerKey>()
                && keys.propagation_phase() == gtk::PropagationPhase::Capture
            {
                keys.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &modifiers]);
            }
        }
    }

    fn table_of(open: &Open) -> crate::document::Table {
        match content(open) {
            Content::Table(table) => table,
            _ => panic!("a table"),
        }
    }

    fn cell_text(open: &Open, row: usize, column: usize) -> String {
        table_of(open)
            .cell_at(row, column)
            .expect("a cell")
            .text
            .clone()
    }

    #[gtk::test]
    fn cells_are_typed_one_after_the_other() {
        let open = Open::new();
        open.activate("new");
        open.activate("add-table");
        open.activate("edit-text");
        let field = open.0.canvas.text_field();
        wait_until("the field has the keyboard", || field.is_focus());

        field.buffer().insert_at_cursor("1");
        press_in(&field, gtk::gdk::Key::Tab, gtk::gdk::ModifierType::empty());
        field.buffer().insert_at_cursor("2");

        assert_eq!(
            (cell_text(&open, 0, 0), cell_text(&open, 0, 1)),
            ("1".into(), "2".into())
        );
        press_in(
            &field,
            gtk::gdk::Key::ISO_Left_Tab,
            gtk::gdk::ModifierType::SHIFT_MASK,
        );
        assert_eq!(typed(&field), "1");
        press_in(
            &field,
            gtk::gdk::Key::Escape,
            gtk::gdk::ModifierType::empty(),
        );
        assert!(!field.is_visible());
    }

    #[gtk::test]
    fn a_cell_is_typed_in_its_middle() {
        let open = Open::new();
        open.activate("new");
        open.activate("add-table");
        open.activate("edit-text");
        let field = open.0.canvas.text_field();
        field.buffer().insert_at_cursor("1");
        // Where the letter ends, from the left of the field.
        let end = || {
            let place = field.iter_location(&field.buffer().end_iter());
            f64::from(
                field
                    .buffer_to_window_coords(gtk::TextWindowType::Widget, place.x(), place.y())
                    .0,
            )
        };

        wait_until("the letter is centred", || {
            field.width() > 0 && (end() / f64::from(field.width()) - 0.5).abs() < 0.2
        });
    }

    #[gtk::test]
    fn the_typing_ends_past_the_last_cell() {
        let open = Open::new();
        open.activate("new");
        open.activate("add-table");
        open.activate("edit-text");
        let field = open.0.canvas.text_field();

        // Six cells.
        for _ in 0..6 {
            press_in(&field, gtk::gdk::Key::Tab, gtk::gdk::ModifierType::empty());
        }

        assert!(!field.is_visible());
    }

    #[gtk::test]
    fn the_table_settings_change_the_table() {
        let open = Open::new();
        open.activate("new");
        open.activate("add-table");
        let fields = &open.0.inspector.table;
        assert!(fields.group.is_visible() && fields.cell.is_visible());
        assert!(!fields.column_width.is_visible());
        assert!(!open.enabled("table-insert-row-above"));
        assert!(open.enabled("table-equalize-rows"));

        open.0
            .editing
            .update(|editing| editing.select_cell(Some((0, 0))));
        assert!(fields.column_width.is_visible());
        fields.bold.set_active(true);
        fields.outer.set_value(0.0);
        fields.inner.set_value(1.0);
        fields.italic.set_active(true);
        fields.underline.set_active(true);
        fields.align.set_selected(2);
        fields.font.set_selected(0);
        fields.fit.set_active(false);
        fields.size.set_value(8.0);
        fields.column_width.set_value(5.0);
        fields.row_height.set_value(3.0);
        open.activate("table-merge-right");
        open.activate("table-split");
        open.activate("table-insert-row-below");
        open.activate("table-insert-column-right");

        let table = table_of(&open);
        assert!(table.bold && table.italic && table.underline);
        assert_eq!((table.outer, table.inner), (Length::ZERO, mm(1.0)));
        assert_eq!(table.align, Align::Right);
        assert_eq!(table.size.map(FontSize::points), Some(8.0));
        use crate::document::Axis;
        assert_eq!((table.count(Axis::Row), table.count(Axis::Column)), (3, 4));
        open.activate("table-remove-row");
        open.activate("table-remove-column");
        assert_eq!(table_of(&open).count(Axis::Column), 3);
    }

    #[gtk::test]
    fn a_text_is_typed_on_the_label() {
        let open = with_text();
        let field = open.0.canvas.text_field();
        assert!(!field.is_visible());

        open.activate("edit-text");
        wait_until("the field has the keyboard", || field.is_focus());
        // All of it is selected: typing replaces the sample.
        let (start, end) = field.buffer().selection_bounds().expect("selected");
        assert_eq!(field.buffer().text(&start, &end, false), "Text");
        field.buffer().delete_selection(true, true);
        field.buffer().insert_at_cursor("Port 1");

        assert_eq!(text(&open).content, "Port 1");
        assert_eq!(typed(&field), "Port 1");
    }

    #[rstest]
    #[case::escape(gtk::gdk::Key::Escape, gtk::gdk::ModifierType::empty(), false)]
    #[case::control_enter(gtk::gdk::Key::Return, gtk::gdk::ModifierType::CONTROL_MASK, false)]
    #[case::enter_alone(gtk::gdk::Key::Return, gtk::gdk::ModifierType::empty(), true)]
    fn keys_end_the_typing(
        #[case] key: gtk::gdk::Key,
        #[case] modifiers: gtk::gdk::ModifierType,
        #[case] typing: bool,
    ) {
        gtk::test_synced(move || {
            adw::init().expect("a display");
            let open = with_text();
            open.activate("edit-text");
            let field = open.0.canvas.text_field();

            press_in(&field, key, modifiers);

            assert_eq!(field.is_visible(), typing);
        });
    }

    #[gtk::test]
    fn the_typed_text_follows_the_label() {
        let open = with_text();
        open.activate("edit-text");
        let field = open.0.canvas.text_field();
        field.buffer().set_text("Port");

        open.activate("undo");
        assert_eq!(typed(&field), "Text");
        // Showing the old text did not count as typing.
        assert!(open.0.editing.snapshot().can_redo());

        open.0.inspector.text.bold.set_active(true);
        open.0.inspector.text.align.set_selected(0);
        assert!(field.is_visible());
        assert_eq!(field.justification(), gtk::Justification::Left);

        open.activate("delete");
        assert!(!field.is_visible());
    }

    #[gtk::test]
    fn the_typing_ends_when_the_keyboard_goes_elsewhere() {
        let open = with_text();
        open.activate("edit-text");
        let field = open.0.canvas.text_field();
        wait_until("the field has the keyboard", || field.is_focus());

        open.0.canvas.grab_focus();

        wait_until("the typing ends", || !field.is_visible());
    }

    #[rstest]
    #[case::upright(0)]
    #[case::turned(90)]
    fn the_field_lies_over_its_object(#[case] degrees: i32) {
        gtk::test_synced(move || {
            adw::init().expect("a display");
            let open = with_text();
            open.activate("edit-text");
            open.0.inspector.geometry.rotation.set_value(degrees.into());
            open.0.inspector.text.fit.set_active(false);
            open.0.inspector.text.fit.set_active(true);
            let field = open.0.canvas.text_field();
            wait_until("the field is placed", || field.width() > 0);
            let frame = open.0.editing.snapshot().selected().expect("a text").frame;
            let view = open.0.canvas.view().expect("a label");
            let center =
                view.to_screen(frame.x + frame.width.half(), frame.y + frame.height.half());

            let bounds = field.compute_bounds(&open.0.canvas).expect("shown");

            // Its middle is that of the object, give or take the blank above and
            // below the letters.
            let middle = (
                f64::from(bounds.x() + bounds.width() / 2.0),
                f64::from(bounds.y() + bounds.height() / 2.0),
            );
            let slack = view.pixels(frame.height) / 4.0;
            assert!(
                (middle.0 - center.x).abs() <= slack && (middle.1 - center.y).abs() <= slack,
                "{middle:?} {center:?}"
            );
            // Turned a quarter, its width runs down the label.
            assert_eq!(bounds.height() > bounds.width(), degrees == 90);
        });
    }

    #[gtk::test]
    fn the_cursor_stays_where_the_user_types() {
        let open = with_text();
        let buffer = open.0.inspector.text.content.buffer();
        buffer.set_text("Port");
        buffer.place_cursor(&buffer.iter_at_offset(1));

        buffer.insert_at_cursor("a");

        assert_eq!(text(&open).content, "Paort");
        assert_eq!(buffer.cursor_position(), 2);
    }

    #[gtk::test]
    fn the_geometry_fields_move_resize_and_rotate() {
        let open = with_text();
        // Along the tape, a label that follows its content holds it in place.
        open.0.inspector.label.follow.set_active(false);
        let fields = &open.0.inspector.geometry;
        let frame = || open.0.editing.snapshot().selected().cloned().expect("kept");

        fields.x.set_value(3.0);
        fields.y.set_value(2.0);
        fields.width.set_value(12.0);
        fields.height.set_value(6.0);
        fields.rotation.set_value(90.0);

        assert_eq!(
            frame().frame,
            Rect::new(mm(3.0), mm(2.0), mm(12.0), mm(6.0))
        );
        assert_eq!(frame().rotation.degrees(), 90);
    }

    #[gtk::test]
    fn showing_a_rounded_position_does_not_move_the_object() {
        let open = with_text();
        let before = open.0.editing.snapshot().selected().cloned();

        open.0.editing.update(|_| ());

        assert_eq!(open.0.editing.snapshot().selected().cloned(), before);
    }

    #[gtk::test]
    fn the_label_fields_change_the_label() {
        let open = Open::new();
        open.activate("new");
        let fields = &open.0.inspector.label;
        let document = || {
            let editing = open.0.editing.snapshot();
            editing.document().cloned().expect("open")
        };

        fields.length.set_value(80.0);
        fields.orientation.set_selected(1);
        fields.sides[0].set_value(3.0);
        let widest = fields.tape.model().map_or(0, |model| model.n_items()) - 1;
        fields.tape.set_selected(widest);

        assert_eq!(document().length, mm(80.0));
        assert_eq!(document().orientation, Orientation::Vertical);
        assert_eq!(document().margins.top, mm(3.0));
        assert_eq!(Some(document().width), Media::all().last().map(|m| m.width));
    }

    #[gtk::test]
    fn a_label_can_follow_its_content() {
        let open = with_text();
        let fields = &open.0.inspector.label;
        let document = || {
            let editing = open.0.editing.snapshot();
            editing.document().cloned().expect("open")
        };

        fields.follow.set_active(true);

        assert!(document().auto_length);
        assert!(!fields.length.is_sensitive());
        // The text and the margins of the label.
        let length = document().objects()[0].frame.width + mm(4.0);
        assert_eq!(document().length, length);
        assert!((fields.length.value() - length.mm()).abs() < 0.05);
        // The text sets its width, not its height.
        assert!(!open.0.inspector.geometry.width.is_sensitive());
        assert!(open.0.inspector.geometry.height.is_sensitive());
    }

    #[gtk::test]
    fn a_problem_is_listed_with_what_to_do_and_leads_to_its_object() {
        let open = with_text();
        let problems = &open.0.inspector.problems;
        assert!(!problems.group.is_visible());

        open.0.inspector.label.follow.set_active(false);
        open.0.inspector.geometry.x.set_value(45.0);
        open.0.editing.update(|editing| editing.select(None));

        assert!(problems.group.is_visible());
        let row = problems.rows.borrow()[0].clone();
        assert!(row.title().starts_with("Object 1 extends outside"));
        assert!(row.subtitle().is_some_and(|help| help.contains("longer")));
        row.emit_by_name::<()>("activated", &[]);
        wait_until("the object is selected", || {
            open.0.editing.snapshot().selected().is_some()
        });
    }

    fn file(name: &str, content: &[u8]) -> (tempfile::TempDir, PathBuf) {
        let directory = tempfile::tempdir().expect("a directory");
        let path = directory.path().join(name);
        std::fs::write(&path, content).expect("written");
        (directory, path)
    }

    #[gtk::test]
    fn an_image_file_is_added_then_replaced() {
        let open = Open::new();
        open.activate("new");
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">
            <rect width="8" height="8"/></svg>"#;
        let (_first, logo) = file("logo.svg", svg);
        let (_second, other) = file("other.svg", svg);
        let source = &open.0.inspector.image.source;

        open_image(logo, false, &open.0.editing, &open.0.toasts);
        wait_until("the image is added", || {
            source.subtitle().is_some_and(|name| name == "logo.svg")
        });
        assert!(open.0.inspector.image.group.is_visible());
        assert!(open.enabled("replace-image"));

        open_image(other, true, &open.0.editing, &open.0.toasts);
        wait_until("the image is replaced", || {
            source.subtitle().is_some_and(|name| name == "other.svg")
        });
    }

    #[gtk::test]
    fn an_unreadable_image_is_announced_and_adds_nothing() {
        let open = Open::new();
        open.activate("new");
        let (_directory, path) = file("notes.txt", b"text");
        // The toast is the only child the overlay gains.
        let children = || open.0.toasts.observe_children().n_items();
        let before = children();

        open_image(path, false, &open.0.editing, &open.0.toasts);

        wait_until("the toast is shown", || children() > before);
        let editing = open.0.editing.snapshot();
        assert!(editing.document().is_some_and(|d| d.objects().is_empty()));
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
    fn the_inspector_follows_the_keyboard_on_the_canvas() {
        let open = with_text();
        // Along the tape, a label that follows its content holds it in place.
        open.0.inspector.label.follow.set_active(false);
        let fields = &open.0.inspector.geometry;
        let before = fields.x.value();
        let press = |key| open.0.canvas.key(key, gtk::gdk::ModifierType::empty());

        press(gtk::gdk::Key::Right);
        assert!(fields.x.value() > before);

        press(gtk::gdk::Key::Escape);
        assert!(!fields.group.is_visible());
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
    #[case::wide_shows_everything_side_by_side(1000, false)]
    #[case::medium_overlays_the_inspector(700, true)]
    #[case::narrow_keeps_every_tool(360, true)]
    #[gtk::test]
    fn the_layout_adapts_to_the_width(#[case] width: i32, #[case] collapsed: bool) {
        let open = Open::sized(width, 560);
        open.activate("new");

        wait_until("the breakpoint applies", || {
            open.0.split.is_collapsed() == collapsed && open.0.palette.width() > 0
        });
        let area = open.0.palette.parent().expect("an area");
        let bounds = open
            .0
            .palette
            .compute_bounds(&area)
            .expect("the palette is shown");
        // Centred at the bottom, and whole.
        let under = area.height() as f32 - bounds.y() - bounds.height();
        assert!(
            (under - open.0.palette.margin_bottom() as f32).abs() <= 1.0,
            "{under}"
        );
        let left = bounds.x();
        let right = area.width() as f32 - bounds.x() - bounds.width();
        assert!(left >= 0.0 && (left - right).abs() <= 1.0, "{left} {right}");
    }

    #[gtk::test]
    fn a_connected_printer_is_selected_and_reports_ready() {
        let printers = FakePrinters::default();
        printers.connect(found("a"));
        printers.reply(Ok(Details {
            tape: Some(Tape {
                width_mm: 12,
                kind: "Laminated".into(),
                printable_dots: 76,
                dpi: 180,
            }),
            ..Details::default()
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

    /// The question or the failure on screen.
    fn alert(open: &Open) -> Option<adw::AlertDialog> {
        open.0
            .window
            .visible_dialog()
            .and_downcast::<adw::AlertDialog>()
    }

    /// Answer the question on screen, as its buttons do.
    fn answer(open: &Open, response: &str) {
        wait_until("a question is asked", || alert(open).is_some());
        let dialog = alert(open).expect("a question");
        dialog.emit_by_name_with_details::<()>(
            "response",
            gtk::glib::Quark::from_str(response),
            &[&response],
        );
        dialog.force_close();
        wait_until("the question is gone", || {
            alert(open).is_none_or(|next| next != dialog)
        });
        // What the answer starts runs after the question has closed.
        while gtk::glib::MainContext::default().iteration(false) {}
    }

    /// A label with a text that is not saved, in a window that can show dialogs.
    fn unsaved() -> Open {
        let open = with_text();
        open.0.window.set_resizable(true);
        open
    }

    fn objects(open: &Open) -> usize {
        let editing = open.0.editing.snapshot();
        editing.document().expect("open").objects().len()
    }

    fn modified(open: &Open) -> bool {
        open.0.editing.snapshot().modified()
    }

    /// Save to a new file and wait for it.
    fn save(open: &Open) -> (tempfile::TempDir, PathBuf) {
        let directory = tempfile::tempdir().expect("a directory");
        let path = directory.path().join("port.ptlabel");
        open.0.files.write(path.clone(), Box::new(|| ()));
        wait_until("the label is saved", || !modified(open));
        (directory, path)
    }

    fn open_uri(open: &Open, uri: &str) {
        WidgetExt::activate_action(&open.0.window, "win.open-uri", Some(&uri.to_variant()))
            .expect("the action exists");
    }

    /// What a file chooser gives back for a file that is not on this computer.
    fn remote() -> Result<gio::File, gtk::glib::Error> {
        Ok(gio::File::for_uri("https://example.com/port.ptlabel"))
    }

    fn cancelled() -> Result<gio::File, gtk::glib::Error> {
        Err(gtk::glib::Error::new(gtk::DialogError::Dismissed, "closed"))
    }

    #[gtk::test]
    fn the_file_chosen_to_open_is_loaded() {
        let open = unsaved();
        let (_directory, path) = save(&open);
        open.activate("new");

        open.0.files.opened(cancelled());
        assert_eq!(objects(&open), 0);
        open.0.files.opened(Ok(gio::File::for_path(path)));

        wait_until("the label is open", || objects(&open) == 1);
    }

    #[gtk::test]
    fn the_name_chosen_to_save_is_written() {
        let open = unsaved();
        let directory = tempfile::tempdir().expect("a directory");

        open.0.files.named(cancelled(), Box::new(|| ()));
        assert!(modified(&open));
        let chosen = gio::File::for_path(directory.path().join("port"));
        open.0.files.named(Ok(chosen), Box::new(|| ()));

        wait_until("the file is written", || !modified(&open));
        assert!(directory.path().join("port.ptlabel").exists());
    }

    #[rstest]
    #[case::to_open("open", "Cannot Open Label")]
    #[case::to_save("save", "Saving Failed")]
    #[case::from_outside("outside", "Cannot Open Label")]
    fn a_file_that_is_not_on_this_computer_is_refused(
        #[case] from: &'static str,
        #[case] heading: &'static str,
    ) {
        gtk::test_synced(move || {
            adw::init().expect("GTK starts");
            let open = unsaved();
            match from {
                "open" => open.0.files.opened(remote()),
                "save" => open.0.files.named(remote(), Box::new(|| ())),
                _ => {
                    // Refused at once: there is nothing to lose the changes to.
                    open_uri(&open, &remote().expect("a file").uri());
                }
            }

            wait_until("the refusal is shown", || alert(&open).is_some());
            let alert = alert(&open).expect("an alert");
            assert_eq!(alert.heading().as_deref(), Some(heading));
            assert!(alert.body().contains("not on this computer"));
        });
    }

    #[gtk::test]
    fn saving_needs_a_label() {
        let open = Open::new();
        assert!(!open.enabled("save") && !open.enabled("save-as"));
        assert!(open.enabled("open"));

        open.activate("new");

        assert!(open.enabled("save") && open.enabled("save-as"));
    }

    #[gtk::test]
    fn the_title_names_the_file_and_marks_the_changes() {
        let open = unsaved();
        assert_eq!(open.0.title.title(), "• Untitled Label");

        let _file = save(&open);
        assert_eq!(open.0.title.title(), "port.ptlabel");

        open.activate("add-text");
        assert_eq!(open.0.title.title(), "• port.ptlabel");
        open.activate("undo");
        assert_eq!(open.0.title.title(), "port.ptlabel");

        // Saving again writes to the same file, without asking for one.
        open.activate("add-text");
        open.activate("save");
        wait_until("the file is written", || !modified(&open));
    }

    #[gtk::test]
    fn a_saved_label_is_opened_again() {
        let open = unsaved();
        let (_directory, path) = save(&open);
        open.activate("new");
        assert_eq!(objects(&open), 0);

        open_uri(&open, &gio::File::for_path(&path).uri());

        wait_until("the label is open", || {
            open.0.title.title() == "port.ptlabel"
        });
        assert_eq!(objects(&open), 1);
    }

    #[gtk::test]
    fn a_new_label_asks_before_losing_changes() {
        let open = unsaved();

        open.activate("new");
        answer(&open, "cancel");
        assert_eq!(objects(&open), 1);

        open.activate("new");
        answer(&open, "discard");
        assert_eq!(objects(&open), 0);
    }

    #[gtk::test]
    fn an_untouched_label_is_left_without_a_question() {
        let open = Open::new();
        open.0.window.set_resizable(true);
        open.activate("new");

        open.0.window.close();

        assert!(!open.0.window.is_visible());
    }

    #[gtk::test]
    fn saving_from_the_question_goes_on_once_the_file_is_written() {
        let open = unsaved();
        let (_directory, path) = save(&open);
        open.activate("add-text");

        open.activate("new");
        answer(&open, "save");

        wait_until("the new label replaces it", || objects(&open) == 0);
        let written = crate::document::load_label(&path).expect("read");
        assert_eq!(written.objects().len(), 2);
    }

    #[rstest]
    #[case::kept("cancel", true)]
    #[case::lost("discard", false)]
    fn closing_with_changes_asks_first(#[case] response: &'static str, #[case] stays: bool) {
        // `#[gtk::test]` does not combine with cases: run it on the GTK thread.
        gtk::test_synced(move || {
            adw::init().expect("GTK starts");
            let open = unsaved();

            open.0.window.close();
            assert!(open.0.window.is_visible());
            answer(&open, response);

            assert_eq!(open.0.window.is_visible(), stays);
        });
    }

    #[gtk::test]
    fn a_window_closes_once_its_label_is_written() {
        let open = unsaved();
        let directory = tempfile::tempdir().expect("a directory");
        let path = directory.path().join("port.ptlabel");

        open.0.files.write(path.clone(), Box::new(|| ()));
        open.0.window.close();
        assert!(open.0.window.is_visible());

        wait_until("the window closes", || !open.0.window.is_visible());
        assert!(path.exists());
    }

    #[gtk::test]
    fn a_failed_save_is_reported_and_keeps_the_label() {
        let open = unsaved();
        let followed = Rc::new(Cell::new(false));
        let then = Rc::clone(&followed);

        open.0.files.write(
            PathBuf::from("/nonexistent/port.ptlabel"),
            Box::new(move || then.set(true)),
        );

        wait_until("the failure is reported", || alert(&open).is_some());
        let alert = alert(&open).expect("an alert");
        assert_eq!(alert.heading().as_deref(), Some("Saving Failed"));
        assert!(alert.body().contains("save the label elsewhere"));
        assert!(modified(&open) && !followed.get());
    }

    #[gtk::test]
    fn an_unreadable_file_is_reported_and_the_label_stays() {
        let open = unsaved();
        let _file = save(&open);
        let (_directory, broken) = file("broken.ptlabel", b"{");

        open_uri(&open, &gio::File::for_path(&broken).uri());

        wait_until("the failure is reported", || alert(&open).is_some());
        assert!(
            alert(&open)
                .expect("an alert")
                .body()
                .starts_with("broken.ptlabel")
        );
        assert_eq!(objects(&open), 1);
    }

    #[gtk::test]
    fn a_name_without_extension_does_not_replace_a_file_unasked() {
        let open = unsaved();
        let (directory, path) = file("port.ptlabel", b"kept");

        open.0
            .files
            .write_chosen(directory.path().join("port"), Box::new(|| ()));
        answer(&open, "cancel");
        assert_eq!(std::fs::read(&path).expect("there"), b"kept");

        open.0
            .files
            .write_chosen(directory.path().join("port"), Box::new(|| ()));
        answer(&open, "replace");
        wait_until("the file is replaced", || !modified(&open));
        assert!(crate::document::load_label(&path).is_ok());
    }
}
