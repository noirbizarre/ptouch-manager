//! Runs the blocking printer calls off the main loop and stores their results.

use std::sync::Arc;

use adw::{gio, glib};

use super::store::Store;
use crate::printer::{Backend, Job, PrinterId, Printers, Problem, Query};

/// What calls for a new scan.
enum Scan {
    /// A printer was connected or disconnected.
    Changed,
    /// The user asked: query the selected printer again as well.
    Refresh,
}

#[derive(Clone)]
pub(super) struct Controller {
    pub(super) store: Store<Printers>,
    backend: Arc<dyn Backend>,
    scans: async_channel::Sender<Scan>,
}

impl Controller {
    /// Look for printers now, and again whenever one comes or goes.
    pub(super) fn start(backend: Arc<dyn Backend>) -> Self {
        let (scans, requests) = async_channel::unbounded();
        let controller = Self {
            store: Store::default(),
            backend,
            scans,
        };

        let changes = controller.scans.clone();
        controller.backend.watch(Box::new(move || {
            // Fails only once the application is closing.
            let _ = changes.try_send(Scan::Changed);
        }));

        // One loop runs the scans one after the other, so that an older result
        // never overwrites a newer one.
        let worker = controller.clone();
        glib::spawn_future_local(async move {
            while let Ok(request) = requests.recv().await {
                worker.scan(request).await;
            }
        });
        controller.refresh();
        controller
    }

    pub(super) fn refresh(&self) {
        let _ = self.scans.try_send(Scan::Refresh);
    }

    pub(super) fn select(&self, id: &PrinterId) {
        let query = self.store.update(|printers| printers.select(id));
        self.run(query);
    }

    /// Print on the selected printer, then give the result to `done`. `false`
    /// when that printer is not ready: nothing is sent and `done` not called.
    pub(super) fn print(&self, job: Job, done: impl FnOnce(Result<(), Problem>) + 'static) -> bool {
        let Some(query) = self.store.update(Printers::print) else {
            return false;
        };
        let backend = Arc::clone(&self.backend);
        let controller = self.clone();
        glib::spawn_future_local(async move {
            let link = query.link.clone();
            let result = gio::spawn_blocking(move || backend.print(&link, &job))
                .await
                .unwrap_or_else(|_| Err(crashed()));
            controller
                .store
                .update(|printers| printers.printed(&query, &result));
            // A refused tape is read again.
            if matches!(result, Err(Problem::NoTape | Problem::WrongTape { .. })) {
                controller.refresh();
            }
            done(result);
        });
        true
    }

    async fn scan(&self, request: Scan) {
        let backend = Arc::clone(&self.backend);
        let found = gio::spawn_blocking(move || backend.scan())
            .await
            .unwrap_or_else(|_| Err(crashed()));
        let query = self.store.update(|printers| {
            let query = printers.scanned(found);
            match request {
                Scan::Changed => query,
                Scan::Refresh => query.or_else(|| printers.refresh()),
            }
        });
        self.run(query);
    }

    fn run(&self, query: Option<Query>) {
        let Some(query) = query else { return };
        let backend = Arc::clone(&self.backend);
        let store = self.store.clone();
        glib::spawn_future_local(async move {
            let link = query.link.clone();
            let reply = gio::spawn_blocking(move || backend.query(&link))
                .await
                .unwrap_or_else(|_| Err(crashed()));
            store.update(|printers| printers.reply(&query, reply));
        });
    }
}

/// The worker thread panicked; the panic hook has already reported it.
fn crashed() -> Problem {
    Problem::Usb {
        message: "the printer task crashed".into(),
    }
}
