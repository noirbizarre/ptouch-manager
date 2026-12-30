//! Saving and opening labels: the file choosers, the question asked before
//! changes are lost, and the failures. Files are read and written outside the
//! main loop, one write after the other.

use crate::i18n::fl;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use adw::{gio, glib, gtk};

use super::store::Store;
use crate::document::{Document, EXTENSION, FileError, file_name, load_label, save_label};
use crate::editor::Editor;

/// What to do once a question is answered or a file is written.
type Then = Box<dyn FnOnce()>;

/// One write to run.
struct Save {
    /// The label being saved, which may no longer be the one open.
    label: u64,
    document: Rc<Document>,
    path: PathBuf,
    then: Then,
}

pub(super) struct Files {
    window: glib::WeakRef<adw::ApplicationWindow>,
    editing: Store<Editor>,
    saves: async_channel::Sender<Save>,
    /// Writes not finished yet.
    saving: Cell<u32>,
    /// A question is on screen.
    asking: Cell<bool>,
    /// The window was asked to close while a file was being written.
    close_after: Cell<bool>,
    /// The changes the user chose to lose.
    discarded: RefCell<Option<Document>>,
}

/// Declare the actions on files, and keep the window from closing on changes.
pub(super) fn add(window: &adw::ApplicationWindow, editing: &Store<Editor>) -> Rc<Files> {
    let (saves, requests) = async_channel::unbounded::<Save>();
    let files = Rc::new(Files {
        window: window.downgrade(),
        editing: editing.clone(),
        saves,
        saving: Cell::default(),
        asking: Cell::default(),
        close_after: Cell::default(),
        discarded: RefCell::default(),
    });

    // One loop, so that an older label never replaces a newer one on disk.
    let weak = Rc::downgrade(&files);
    glib::spawn_future_local(async move {
        while let Ok(save) = requests.recv().await {
            let Some(files) = weak.upgrade() else { return };
            files.run(save).await;
        }
    });

    let add_action = |name: &str, run: fn(&Rc<Files>)| {
        let action = gio::SimpleAction::new(name, None);
        let files = Rc::downgrade(&files);
        action.connect_activate(move |_, _| {
            if let Some(files) = files.upgrade() {
                run(&files);
            }
        });
        window.add_action(&action);
        action
    };
    add_action("open", Files::open);
    let save = add_action("save", |files| files.save(Box::new(|| ())));
    let save_as = add_action("save-as", |files| files.save_as(Box::new(|| ())));
    editing.subscribe(move |editor| {
        let open = editor.document().is_some();
        save.set_enabled(open);
        save_as.set_enabled(open);
    });

    // How a file named on the command line reaches the window.
    let open_uri = gio::SimpleAction::new("open-uri", Some(glib::VariantTy::STRING));
    let weak = Rc::downgrade(&files);
    open_uri.connect_activate(move |_, uri| {
        let uri = uri.and_then(|uri| uri.str().map(str::to_owned));
        if let (Some(files), Some(uri)) = (weak.upgrade(), uri) {
            files.open_chosen(&gio::File::for_uri(&uri));
        }
    });
    window.add_action(&open_uri);

    // The window owns this handler, which keeps the files alive with it.
    let kept = Rc::clone(&files);
    window.connect_close_request(move |_| kept.close_request());
    files
}

impl Files {
    /// Run `then` if nothing would be lost, asking first when something would.
    pub(super) fn confirm_discard(self: &Rc<Self>, then: impl FnOnce() + 'static) {
        if !self.editing.snapshot().modified() {
            then();
            return;
        }
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if self.asking.replace(true) {
            return;
        }
        let dialog = adw::AlertDialog::new(
            Some(&fl!("save-changes")),
            Some(&fl!("the-changes-to-this-label-are-lost")),
        );
        dialog.add_responses(&[
            ("cancel", &fl!("cancel-mnemonic")),
            ("discard", &fl!("discard-mnemonic")),
            ("save", &fl!("save-mnemonic")),
        ]);
        dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        let files = Rc::clone(self);
        let then = Cell::new(Some(Box::new(then) as Then));
        dialog.connect_response(None, move |_, response| {
            files.asking.set(false);
            let Some(then) = then.take() else { return };
            match response {
                "discard" => {
                    let document = files.editing.snapshot().document().cloned();
                    files.discarded.replace(document);
                    // The question is still closing: a window asked to close
                    // now would close it instead of itself.
                    glib::idle_add_local_once(then);
                }
                "save" => files.save(then),
                _ => {}
            }
        });
        dialog.present(Some(&window));
    }

    fn close_request(self: &Rc<Self>) -> glib::Propagation {
        // The process ends with the window, and a write under way with it.
        if self.saving.get() > 0 {
            self.close_after.set(true);
            return glib::Propagation::Stop;
        }
        let editor = self.editing.snapshot();
        let discarded = editor.document() == self.discarded.borrow().as_ref();
        if !editor.modified() || discarded {
            return glib::Propagation::Proceed;
        }
        let window = self.window.clone();
        self.confirm_discard(move || {
            if let Some(window) = window.upgrade() {
                window.close();
            }
        });
        glib::Propagation::Stop
    }

    /// Choose a label and open it.
    fn open(self: &Rc<Self>) {
        let files = Rc::clone(self);
        self.confirm_discard(move || {
            let Some(window) = files.window.upgrade() else {
                return;
            };
            open_dialog().open(Some(&window), None::<&gio::Cancellable>, move |chosen| {
                files.opened(chosen);
            });
        });
    }

    /// What follows the file chooser of [`Self::open`].
    pub(super) fn opened(self: &Rc<Self>, chosen: Result<gio::File, glib::Error>) {
        // An error here is the user closing the dialog.
        let Ok(file) = chosen else { return };
        match file.path() {
            Some(path) => self.load(path),
            None => self.not_local(&fl!("cannot-open-label")),
        }
    }

    /// Open a file named from outside the window.
    fn open_chosen(self: &Rc<Self>, file: &gio::File) {
        let Some(path) = file.path() else {
            self.not_local(&fl!("cannot-open-label"));
            return;
        };
        let files = Rc::clone(self);
        self.confirm_discard(move || files.load(path));
    }

    /// Replace the open label by the one in `path`. The label stays when the
    /// file cannot be read.
    fn load(self: &Rc<Self>, path: PathBuf) {
        let files = Rc::clone(self);
        glib::spawn_future_local(async move {
            let read = path.clone();
            let Ok(loaded) = gio::spawn_blocking(move || load_label(&read)).await else {
                // The thread panicked, which the panic hook has reported.
                return;
            };
            match loaded {
                Ok(document) => files
                    .editing
                    .update(|editor| editor.open_file(document, path)),
                Err(error) => files.report(&fl!("cannot-open-label"), &error.advice()),
            }
        });
    }

    /// Write the label to its file, or choose one first.
    pub(super) fn save(self: &Rc<Self>, then: Then) {
        match self.editing.snapshot().file() {
            Some(path) => self.write(path.to_path_buf(), then),
            None => self.save_as(then),
        }
    }

    fn save_as(self: &Rc<Self>, then: Then) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let dialog = save_dialog(self.editing.snapshot().file());
        let files = Rc::clone(self);
        dialog.save(Some(&window), None::<&gio::Cancellable>, move |chosen| {
            files.named(chosen, then);
        });
    }

    /// What follows the file chooser of [`Self::save_as`].
    pub(super) fn named(self: &Rc<Self>, chosen: Result<gio::File, glib::Error>, then: Then) {
        // An error here is the user closing the dialog: nothing follows.
        let Ok(file) = chosen else { return };
        match file.path() {
            Some(path) => self.write_chosen(path, then),
            None => self.not_local(&fl!("saving-failed")),
        }
    }

    /// Write to a path the user chose, adding the extension it may lack.
    pub(super) fn write_chosen(self: &Rc<Self>, chosen: PathBuf, then: Then) {
        let path = with_extension(&chosen);
        // The chooser asked about replacing the name it was given, not this one.
        if path == chosen || !path.exists() {
            self.write(path, then);
            return;
        }
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let dialog = adw::AlertDialog::new(
            Some(&fl!("replace-file")),
            Some(&fl!(
                "name-already-exists",
                name = file_name(&path).to_string()
            )),
        );
        dialog.add_responses(&[
            ("cancel", &fl!("cancel-mnemonic")),
            ("replace", &fl!("replace-mnemonic")),
        ]);
        dialog.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
        dialog.set_close_response("cancel");
        let files = Rc::clone(self);
        let next = Cell::new(Some((path, then)));
        dialog.connect_response(Some("replace"), move |_, _| {
            if let Some((path, then)) = next.take() {
                files.write(path, then);
            }
        });
        dialog.present(Some(&window));
    }

    pub(super) fn write(self: &Rc<Self>, path: PathBuf, then: Then) {
        let editor = self.editing.snapshot();
        let Some(document) = editor.document() else {
            return;
        };
        self.saving.set(self.saving.get() + 1);
        // Fails only once the application is closing.
        let _ = self.saves.try_send(Save {
            label: editor.label(),
            document: Rc::new(document.clone()),
            path,
            then,
        });
    }

    async fn run(self: &Rc<Self>, save: Save) {
        let (document, path) = ((*save.document).clone(), save.path.clone());
        let result = gio::spawn_blocking(move || save_label(&document, &path))
            .await
            .unwrap_or_else(|_| Err(crashed(&save.path)));
        self.saving.set(self.saving.get() - 1);
        match result {
            Ok(()) => {
                self.editing
                    .update(|editor| editor.saved(save.label, save.document, save.path));
                (save.then)();
                if self.saving.get() == 0
                    && self.close_after.take()
                    && let Some(window) = self.window.upgrade()
                {
                    window.close();
                }
            }
            Err(error) => {
                // The window stays: the label is only here.
                self.close_after.set(false);
                self.report(&fl!("saving-failed"), &error.advice());
            }
        }
    }

    fn not_local(&self, heading: &str) {
        self.report(heading, &fl!("the-file-is-not-on-this-computer"));
    }

    /// A failure stays on screen until it is read.
    fn report(&self, heading: &str, body: &str) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let dialog = adw::AlertDialog::new(Some(heading), Some(body));
        dialog.add_response("close", &fl!("close-mnemonic"));
        dialog.present(Some(&window));
    }
}

fn crashed(path: &Path) -> FileError {
    FileError::Write {
        name: file_name(path),
        source: std::io::Error::other(fl!("the-task-that-writes-the-file-stopped")),
    }
}

fn open_dialog() -> gtk::FileDialog {
    gtk::FileDialog::builder()
        .title(fl!("open-label"))
        .modal(true)
        .filters(&filters())
        .build()
}

/// Propose the file the label is in, so that a copy starts from it.
fn save_dialog(file: Option<&Path>) -> gtk::FileDialog {
    let dialog = gtk::FileDialog::builder()
        .title(fl!("save-label"))
        .modal(true)
        .filters(&filters())
        .build();
    match file {
        Some(path) => {
            dialog.set_initial_name(Some(&file_name(path)));
            if let Some(folder) = path.parent() {
                dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
            }
        }
        None => dialog.set_initial_name(Some(&format!("{}.{EXTENSION}", fl!("file-name-label")))),
    }
    dialog
}

/// Label files first, then everything, for a file that was renamed.
fn filters() -> gio::ListStore {
    let labels = gtk::FileFilter::new();
    labels.set_name(Some(&fl!("labels")));
    labels.add_suffix(EXTENSION);
    let all = gtk::FileFilter::new();
    all.set_name(Some(&fl!("all-files")));
    all.add_pattern("*");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&labels);
    filters.append(&all);
    filters
}

/// A name typed without an extension gets ours; another extension is kept.
fn with_extension(path: &Path) -> PathBuf {
    match path.extension() {
        Some(_) => path.to_path_buf(),
        None => path.with_extension(EXTENSION),
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[gtk::test]
    fn saving_under_another_name_starts_from_the_current_file() {
        let new = save_dialog(None);
        assert_eq!(new.initial_name().as_deref(), Some("label.ptlabel"));

        let dialog = save_dialog(Some(Path::new("/srv/labels/port.ptlabel")));
        assert_eq!(dialog.initial_name().as_deref(), Some("port.ptlabel"));
        let folder = dialog.initial_folder().and_then(|folder| folder.path());
        assert_eq!(folder, Some(PathBuf::from("/srv/labels")));
    }

    #[gtk::test]
    fn labels_are_offered_first_and_other_files_stay_reachable() {
        let filters = open_dialog().filters().expect("filters");
        let names: Vec<_> = (0..filters.n_items())
            .filter_map(|index| filters.item(index).and_downcast::<gtk::FileFilter>())
            .filter_map(|filter| filter.name())
            .collect();

        assert_eq!(names, ["Labels", "All Files"]);
    }

    #[test]
    fn a_write_that_stops_is_a_failure_to_save() {
        let error = crashed(Path::new("/srv/port.ptlabel"));

        assert!(error.to_string().starts_with("cannot save port.ptlabel"));
    }

    #[rstest]
    #[case::none_is_added("/a/port", "/a/port.ptlabel")]
    #[case::ours_is_kept("/a/port.ptlabel", "/a/port.ptlabel")]
    #[case::another_is_respected("/a/port.json", "/a/port.json")]
    fn a_chosen_name_gets_an_extension(#[case] chosen: &str, #[case] expected: &str) {
        assert_eq!(with_extension(Path::new(chosen)), PathBuf::from(expected));
    }
}
