//! What the widget tests share. They need a display server: see CONTRIBUTING.md.

use std::time::{Duration, Instant};

use adw::prelude::*;
use adw::{gio, glib};

/// A registered application, as windows require one that has started.
pub(super) fn application() -> adw::Application {
    thread_local! {
        // One per process: registering a second one fails when `cargo test`
        // runs every test in the same process. A thread local, because
        // `#[gtk::test]` runs them all on one thread and GTK objects cannot
        // leave it.
        static APPLICATION: adw::Application = register();
    }
    APPLICATION.with(Clone::clone)
}

fn register() -> adw::Application {
    let app = adw::Application::builder()
        // Without this, a test would hand its activation to an application
        // already running in the developer's session.
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gio::Cancellable>)
        .expect("the test application registers");
    app
}

/// Run the main loop until `condition` holds. GTK applies sizes and breakpoints
/// on later frames, so they cannot be read right after a change.
pub(super) fn wait_until(what: &str, condition: impl Fn() -> bool) {
    let context = glib::MainContext::default();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting until {what}");
        context.iteration(false);
    }
}
