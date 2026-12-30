//! The GTK4 and libadwaita user interface.
//!
//! [`window`] assembles the editor from one module per area. Commands are
//! `GAction`s, so that a button, a menu item and a shortcut share one
//! implementation and one enabled state.

mod canvas;
mod files;
mod in_place;
mod inspector;
mod palette;
mod print;
mod printers;
mod store;
#[cfg(test)]
mod test_support;
mod window;

use std::sync::Arc;

use adw::prelude::*;
use adw::{glib, gtk};

use crate::printer::{Backend, usb::Usb};

/// The application identifier, also used as the Wayland `app_id`.
///
/// The desktop entry in `data/` is named after it, which is how the compositor
/// matches a window to its launcher.
pub(crate) const APP_ID: &str = "io.github.noirbizarre.PtouchManager";

/// Keyboard shortcuts, by action name. `F10` is absent because GTK binds it to
/// the primary menu button by itself.
const ACCELERATORS: &[(&str, &[&str])] = &[
    ("win.new", &["<Control>n"]),
    ("win.open", &["<Control>o"]),
    ("win.save", &["<Control>s"]),
    ("win.save-as", &["<Shift><Control>s"]),
    ("win.print", &["<Control>p"]),
    ("win.toggle-inspector", &["F9"]),
    ("win.refresh-printers", &["F5"]),
    // The plus sign needs Shift on many keyboards, so the equal key counts too.
    (
        "win.zoom-in",
        &["<Control>plus", "<Control>equal", "<Control>KP_Add"],
    ),
    ("win.zoom-out", &["<Control>minus", "<Control>KP_Subtract"]),
    ("win.zoom-fit", &["<Control>0", "<Control>KP_0"]),
    ("window.close", &["<Control>w"]),
    ("app.quit", &["<Control>q"]),
];

/// The shortcuts that act on the selection or the label. They are not
/// accelerators of the application, which would take them away from a text
/// field: the window sees them only after the focused widget left them.
const EDIT_SHORTCUTS: &[(&str, &str)] = &[
    // A menu shows the last shortcut of an action: the usual one.
    ("KP_Delete", "win.delete"),
    ("Delete", "win.delete"),
    ("<Control>d", "win.duplicate"),
    ("<Control>z", "win.undo"),
    ("<Control>y", "win.redo"),
    ("<Control><Shift>z", "win.redo"),
];

/// Present the main window, creating it on first activation.
pub(crate) fn activate(app: &adw::Application) {
    activate_with(app, Arc::new(Usb));
}

/// Present the main window and open the first of `files` in it: it edits one
/// label at a time.
pub(crate) fn open(app: &adw::Application, files: &[adw::gio::File]) {
    activate(app);
    open_in(app, files);
}

fn open_in(app: &adw::Application, files: &[adw::gio::File]) {
    let window = app.windows().into_iter().next();
    if let (Some(window), Some(file)) = (window, files.first()) {
        // A URI keeps any file name, which a string of a path might not.
        let _ = gtk::prelude::WidgetExt::activate_action(
            &window,
            "win.open-uri",
            Some(&file.uri().to_variant()),
        );
    }
}

/// [`activate`] with the source of printers chosen, so tests can avoid USB.
fn activate_with(app: &adw::Application, backend: Arc<dyn Backend>) {
    // A second launch activates the running instance: reuse its window.
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }

    let quit = adw::gio::SimpleAction::new("quit", None);
    quit.connect_activate(glib::clone!(
        #[weak]
        app,
        // Closing each window, unlike quitting, lets a job under way finish.
        move |_, _| app.windows().iter().for_each(|window| window.close())
    ));
    app.add_action(&quit);
    for (action, accelerators) in ACCELERATORS {
        app.set_accels_for_action(action, accelerators);
    }

    window::build(app, backend).window.present();
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn the_application_id_is_valid() {
        assert!(adw::gio::Application::id_is_valid(APP_ID));
    }

    #[gtk::test]
    fn a_second_launch_reuses_the_window() {
        let app = test_support::application();

        activate_with(&app, test_support::FakePrinters::default());
        activate_with(&app, test_support::FakePrinters::default());

        assert_eq!(app.windows().len(), 1);
        for (action, accelerators) in ACCELERATORS {
            assert_eq!(app.accels_for_action(action), *accelerators, "{action}");
        }
        app.windows()[0].destroy();
    }

    #[gtk::test]
    fn a_file_given_at_launch_reaches_the_window() {
        let app = test_support::application();
        activate_with(&app, test_support::FakePrinters::default());
        let window = app
            .windows()
            .into_iter()
            .next()
            .and_downcast::<adw::ApplicationWindow>()
            .expect("the main window");
        // Or libadwaita puts the dialog in a window of its own.
        window.set_resizable(true);

        // A file that is not there, so that the window answers with a dialog.
        open_in(&app, &[adw::gio::File::for_path("/nonexistent/a.ptlabel")]);

        test_support::wait_until("the failure is shown", || window.visible_dialog().is_some());
        window.destroy();
    }

    #[test]
    fn editing_shortcuts_leave_text_fields_their_keys() {
        for (trigger, action) in EDIT_SHORTCUTS {
            assert!(
                !ACCELERATORS
                    .iter()
                    .any(|(name, accelerators)| name == action || accelerators.contains(trigger)),
                "{trigger} must not be an accelerator"
            );
        }
    }

    #[gtk::test]
    fn every_editing_shortcut_parses() {
        for (trigger, _) in EDIT_SHORTCUTS {
            assert!(
                gtk::ShortcutTrigger::parse_string(trigger).is_some(),
                "{trigger}"
            );
        }
    }

    #[test]
    fn no_two_actions_share_a_shortcut() {
        let mut seen = HashSet::new();
        for (action, accelerators) in ACCELERATORS {
            for accelerator in *accelerators {
                assert!(seen.insert(accelerator), "{action} reuses {accelerator}");
            }
        }
    }
}
