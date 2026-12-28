//! The GTK4 and libadwaita user interface.
//!
//! [`window`] assembles the editor from one module per area. Commands are
//! `GAction`s, so that a button, a menu item and a shortcut share one
//! implementation and one enabled state.

mod canvas;
mod inspector;
mod palette;
mod window;

use adw::glib;
use adw::prelude::*;

/// The application identifier, also used as the Wayland `app_id`.
///
/// The desktop entry in `data/` is named after it, which is how the compositor
/// matches a window to its launcher.
pub(crate) const APP_ID: &str = "io.github.noirbizarre.PtouchManager";

/// Keyboard shortcuts, by action name. `F10` is absent because GTK binds it to
/// the primary menu button by itself.
const ACCELERATORS: &[(&str, &str)] = &[
    ("win.new", "<Control>n"),
    ("win.print", "<Control>p"),
    ("win.toggle-inspector", "F9"),
    ("window.close", "<Control>w"),
    ("app.quit", "<Control>q"),
];

/// Present the main window, creating it on first activation.
pub(crate) fn activate(app: &adw::Application) {
    // A second launch activates the running instance: reuse its window.
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }

    let quit = adw::gio::SimpleAction::new("quit", None);
    quit.connect_activate(glib::clone!(
        #[weak]
        app,
        move |_, _| app.quit()
    ));
    app.add_action(&quit);
    for (action, accelerator) in ACCELERATORS {
        app.set_accels_for_action(action, &[accelerator]);
    }

    window::build(app).present();
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn the_application_id_is_valid() {
        assert!(adw::gio::Application::id_is_valid(APP_ID));
    }

    #[test]
    fn no_two_actions_share_a_shortcut() {
        let mut seen = HashSet::new();
        for (action, accelerator) in ACCELERATORS {
            assert!(seen.insert(accelerator), "{action} reuses {accelerator}");
        }
    }
}
