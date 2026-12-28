//! The main window: header bar, empty state, editor areas and how they adapt
//! to the window width.

use adw::prelude::*;
use adw::{gio, glib, gtk};

use super::{canvas, inspector, palette};

const APP_NAME: &str = "P-Touch Manager";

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
}

pub(super) fn build(app: &adw::Application) -> Editor {
    let title = adw::WindowTitle::new(APP_NAME, "No printer");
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
    areas.append(&canvas::build());

    let split = adw::OverlaySplitView::builder()
        .content(&areas)
        .sidebar(&inspector::build())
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
    Editor {
        window,
        pages,
        split,
        areas,
        palette,
        title,
        inspector_button,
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
    for name in ["print", "add-text", "add-image"] {
        let action = gio::SimpleAction::new(name, None);
        action.set_enabled(false);
        window.add_action(&action);
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::ui::test_support::{application, wait_until};

    /// A presented window, destroyed when the test ends, even on a failure:
    /// `cargo test` runs every widget test on the same thread.
    struct Open(Editor);

    impl Open {
        fn new() -> Self {
            Self::sized(1000, 640)
        }

        fn sized(width: i32, height: i32) -> Self {
            let editor = build(&application());
            editor.window.set_default_size(width, height);
            // A tiling window manager ignores the default size of a resizable
            // window, which would make the layout depend on who runs the test.
            editor.window.set_resizable(false);
            editor.window.present();
            wait_until("the window is shown", || editor.window.width() > 0);
            Self(editor)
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
        assert_eq!(open.0.title.subtitle(), "No printer");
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

    #[gtk::test]
    fn unimplemented_commands_cannot_be_used() {
        let open = Open::new();
        open.activate("new");

        for action in ["print", "add-text", "add-image"] {
            assert!(!open.enabled(action), "{action}");
        }
        let mut tool = open.0.palette.first_child();
        assert!(tool.is_some(), "the palette is empty");
        while let Some(button) = tool {
            assert!(!button.is_sensitive());
            tool = button.next_sibling();
        }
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
    fn about_opens_a_dialog() {
        let open = Open::new();
        // libadwaita gives a dialog its own window when the parent cannot be
        // resized, and `visible_dialog` would then stay empty.
        open.0.window.set_resizable(true);

        open.activate("about");

        assert!(open.0.window.visible_dialog().is_some());
    }
}
