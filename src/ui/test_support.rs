//! What the widget tests share. They need a display server: see CONTRIBUTING.md.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use adw::prelude::*;
use adw::{gio, glib};

use crate::printer::{Backend, Details, Found, Job, Link, PrinterId, Problem};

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

/// Simulated printers: the tests never touch the USB bus.
#[derive(Default)]
pub(super) struct FakePrinters(Mutex<Fake>, Mutex<()>);

#[derive(Default)]
struct Fake {
    connected: Vec<Found>,
    reply: Option<Result<Details, Problem>>,
    changed: Option<Box<dyn Fn() + Send>>,
    connections: u8,
    printed: Vec<Job>,
    outcome: Option<Problem>,
}

impl FakePrinters {
    pub(super) fn default() -> Arc<Self> {
        Arc::new(<Self as Default>::default())
    }

    pub(super) fn connect(&self, mut printer: Found) {
        let mut fake = self.0.lock().unwrap();
        // Like USB, every connection gets a new address.
        fake.connections += 1;
        printer.link = Link::Usb {
            bus: 1,
            address: fake.connections,
        };
        fake.connected.push(printer);
        fake.notify();
    }

    pub(super) fn disconnect_all(&self) {
        let mut fake = self.0.lock().unwrap();
        fake.connected.clear();
        fake.notify();
    }

    /// Set what every following query answers.
    pub(super) fn reply(&self, reply: Result<Details, Problem>) {
        self.0.lock().unwrap().reply = Some(reply);
    }

    /// Make every following job fail.
    pub(super) fn fail_jobs(&self, problem: Problem) {
        self.0.lock().unwrap().outcome = Some(problem);
    }

    /// Keep every job under way until the guard is dropped.
    pub(super) fn hold_jobs(&self) -> std::sync::MutexGuard<'_, ()> {
        self.1.lock().unwrap()
    }

    pub(super) fn printed(&self) -> Vec<Job> {
        self.0.lock().unwrap().printed.clone()
    }
}

impl Fake {
    fn notify(&self) {
        if let Some(changed) = &self.changed {
            changed();
        }
    }
}

impl Backend for FakePrinters {
    fn scan(&self) -> Result<Vec<Found>, Problem> {
        Ok(self.0.lock().unwrap().connected.clone())
    }

    fn query(&self, _: &Link) -> Result<Details, Problem> {
        let fake = self.0.lock().unwrap();
        fake.reply.clone().unwrap_or_else(|| Ok(Details::default()))
    }

    fn print(&self, _: &Link, job: &Job, sending: &dyn Fn(u8)) -> Result<(), Problem> {
        (1..=job.copies).for_each(sending);
        drop(self.1.lock());
        let mut fake = self.0.lock().unwrap();
        fake.printed.push(job.clone());
        fake.outcome.clone().map_or(Ok(()), Err)
    }

    fn watch(&self, changed: Box<dyn Fn() + Send>) {
        self.0.lock().unwrap().changed = Some(changed);
    }
}

pub(super) fn found(id: &str) -> Found {
    Found {
        id: PrinterId(id.into()),
        model: "PT-E560BT".into(),
        serial: Some(id.into()),
        link: Link::Usb { bus: 1, address: 0 },
        blocked: None,
    }
}
