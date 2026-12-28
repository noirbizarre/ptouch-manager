//! The GTK4 and libadwaita user interface.

use adw::prelude::*;

/// The application identifier, also used as the Wayland `app_id`.
///
/// The desktop entry in `data/` is named after it, which is how the compositor
/// matches a window to its launcher.
pub(crate) const APP_ID: &str = "io.github.noirbizarre.PtouchManager";

/// Present the main window, creating it on first activation.
pub(crate) fn activate(app: &adw::Application) {
    // A second launch activates the running instance: reuse its window.
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }

    let content = adw::ToolbarView::new();
    content.add_top_bar(&adw::HeaderBar::new());
    content.set_content(Some(
        &adw::StatusPage::builder()
            .icon_name("printer-symbolic")
            .title("P-Touch Manager")
            .description("GTK4/LibAdwaita UI for Brother P-Touch printers")
            .build(),
    ));

    adw::ApplicationWindow::builder()
        .application(app)
        .title("P-Touch Manager")
        .default_width(800)
        .default_height(600)
        .content(&content)
        .build()
        .present();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_application_id_is_valid() {
        assert!(adw::gio::Application::id_is_valid(APP_ID));
    }
}
