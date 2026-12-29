//! The preview shown before a label is printed. It shows the dots that are sent,
//! drawn outside the main loop, and says why they cannot be.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use adw::{gdk, gio, glib, gtk};
use miette::Diagnostic;
use ptouch_render::bitmap::LabelBitmap;
use ptouch_render::text::TextRenderer;

use super::EDIT_SHORTCUTS;
use super::printers::Controller;
use crate::document::{Document, Issue, Media};
use crate::printer::{Job, Printers, State};

/// The largest side of the preview texture, which every GPU accepts.
const MAX_SIDE: u32 = 8192;
/// How many times each dot is repeated, so that scaling keeps the dots square.
const MAX_SCALE: u32 = 4;
/// The band of the tape that is not printed is shown in this grey.
const EDGE_GREY: u8 = 224;

/// The tape a label is drawn for, and what came out, once it is there.
type Drawing = (Media, Option<Result<LabelBitmap, String>>);

/// The widgets of the preview and what it is showing.
pub(super) struct Preview {
    pub(super) dialog: adw::Dialog,
    pub(super) picture: gtk::Picture,
    pub(super) spinner: gtk::Spinner,
    pub(super) details: gtk::Label,
    pub(super) obstacle: gtk::Label,
    pub(super) warnings: gtk::Label,
    pub(super) print: gtk::Button,
    printers: Controller,
    document: RefCell<Option<Document>>,
    /// The tape the label was last drawn for, and what came out.
    drawn: RefCell<Option<Drawing>>,
    /// Numbers the drawings, so that a late one is ignored.
    drawing: Cell<u64>,
}

/// Build the preview once: it is filled in every time it opens.
pub(super) fn build(printers: &Controller, confirm: impl Fn(Job) + 'static) -> Rc<Preview> {
    let picture = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Contain)
        .height_request(96)
        .halign(gtk::Align::Center)
        .build();
    picture.update_property(&[gtk::accessible::Property::Label("Preview of the label")]);
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&picture)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .build();
    let spinner = gtk::Spinner::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    let overlay = gtk::Overlay::builder()
        .child(&scrolled)
        .css_classes(["card"])
        .build();
    overlay.add_overlay(&spinner);

    let text = |classes: &[&str]| {
        gtk::Label::builder()
            .wrap(true)
            .xalign(0.0)
            .css_classes(classes.to_vec())
            .build()
    };
    let details = text(&["dim-label"]);
    let obstacle = text(&["error"]);
    let warnings = text(&["warning"]);

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(18)
        .margin_start(18)
        .margin_end(18)
        .build();
    content.append(&overlay);
    content.append(&details);
    content.append(&obstacle);
    content.append(&warnings);

    let cancel = gtk::Button::builder()
        .label("_Cancel")
        .use_underline(true)
        .build();
    let print = gtk::Button::builder()
        .label("_Print")
        .use_underline(true)
        .css_classes(["suggested-action"])
        .sensitive(false)
        .build();
    let header = adw::HeaderBar::builder()
        .show_start_title_buttons(false)
        .show_end_title_buttons(false)
        .build();
    header.pack_start(&cancel);
    header.pack_end(&print);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&content));

    let dialog = adw::Dialog::builder()
        .title("Print")
        .content_width(560)
        .child(&view)
        .default_widget(&print)
        // A widget that can take the focus: while none in the dialog does, the
        // keys still go to the label behind it.
        .focus_widget(&cancel)
        .build();
    swallow_edit_shortcuts(&dialog);
    cancel.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        move |_| {
            dialog.close();
        }
    ));

    let preview = Rc::new(Preview {
        dialog,
        picture,
        spinner,
        details,
        obstacle,
        warnings,
        print,
        printers: printers.clone(),
        document: RefCell::default(),
        drawn: RefCell::default(),
        drawing: Cell::default(),
    });

    let weak = Rc::downgrade(&preview);
    printers.store.subscribe(move |_| {
        if let Some(preview) = weak.upgrade() {
            preview.update();
        }
    });
    let weak = Rc::downgrade(&preview);
    preview.print.connect_clicked(move |_| {
        let Some(preview) = weak.upgrade() else {
            return;
        };
        if let Some(job) = preview.job() {
            preview.dialog.close();
            confirm(job);
        }
    });
    preview
}

/// The window acts on these keys when the focused widget leaves them, and the
/// label behind the preview must not change under it.
fn swallow_edit_shortcuts(dialog: &adw::Dialog) {
    let shortcuts = gtk::ShortcutController::new();
    for (trigger, _) in EDIT_SHORTCUTS {
        shortcuts.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(trigger),
            Some(gtk::CallbackAction::new(|_, _| glib::Propagation::Stop)),
        ));
    }
    dialog.add_controller(shortcuts);
}

impl Preview {
    pub(super) fn open(self: &Rc<Self>, document: Document, window: &impl IsA<gtk::Widget>) {
        self.document.replace(Some(document));
        self.drawn.replace(None);
        self.dialog.present(Some(window));
        // The cassette may have been changed since it was last read.
        self.printers.refresh();
        self.update();
    }

    /// Show the state of the printer, drawing the label again if its tape calls
    /// for it.
    fn update(self: &Rc<Self>) {
        let Some(document) = self.document.borrow().clone() else {
            return;
        };
        let printers = self.printers.store.snapshot();
        let media = media(&document, &printers);
        if let Some(media) = media {
            let stale = self
                .drawn
                .borrow()
                .as_ref()
                .is_none_or(|(drawn, _)| *drawn != media);
            if stale {
                self.draw(document.clone(), media);
            }
        }

        let drawn = self.drawn.borrow();
        let label = drawn.as_ref().and_then(|(_, label)| label.as_ref());
        self.spinner
            .set_spinning(media.is_some() && label.is_none());
        self.spinner.set_visible(media.is_some() && label.is_none());
        let failure = label.and_then(|label| label.as_ref().err());
        let obstacle = failure.cloned().or_else(|| obstacle(&document, &printers));
        self.obstacle.set_visible(obstacle.is_some());
        let ready = obstacle.is_none() && matches!(label, Some(Ok(_)));
        let became_ready = ready && !self.print.is_sensitive();
        self.print.set_sensitive(ready);
        if became_ready {
            // So that Enter prints.
            self.print.grab_focus();
        }
        self.obstacle.set_label(&obstacle.unwrap_or_default());

        let warnings = warnings(&document, media.as_ref());
        self.warnings.set_visible(!warnings.is_empty());
        self.warnings.set_label(&warnings.join("\n"));

        self.details.set_label(&details(&document, &printers));
    }

    fn draw(self: &Rc<Self>, document: Document, media: Media) {
        let number = self.drawing.get() + 1;
        self.drawing.set(number);
        self.drawn.replace(Some((media, None)));
        self.picture.set_paintable(None::<&gdk::Paintable>);
        let preview = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            // Loading the fonts and drawing take a moment.
            let label = gio::spawn_blocking(move || {
                document
                    .render(&media, &mut TextRenderer::new())
                    .map_err(|error| {
                        let help = error.help().map(|help| help.to_string());
                        format!("{error}. {}", help.unwrap_or_default())
                    })
            })
            .await
            .unwrap_or_else(|_| Err("The label could not be drawn.".to_owned()));
            let Some(preview) = preview.upgrade() else {
                return;
            };
            if preview.drawing.get() != number {
                return;
            }
            if let Ok(label) = &label {
                preview.picture.set_paintable(Some(&texture(label, &media)));
            }
            preview.drawn.replace(Some((media, Some(label))));
            preview.update();
        });
    }

    /// What is sent when the user confirms: the dots on screen.
    fn job(&self) -> Option<Job> {
        let drawn = self.drawn.borrow();
        let (media, label) = drawn.as_ref()?;
        let label = label.as_ref()?.as_ref().ok()?;
        Some(Job {
            tape_mm: tape_mm(media),
            label: label.clone(),
        })
    }
}

/// The width a printer reports for this tape.
fn tape_mm(media: &Media) -> u8 {
    // Tapes are at most 36 mm wide; 3.5 mm rounds to the 4 that is reported.
    u8::try_from((media.width.um() + 500) / 1_000).unwrap_or(0)
}

/// The tape to draw for: as the printer sees it when it holds the tape of the
/// label, and else the tape of the label, so that there is still a preview.
fn media(document: &Document, printers: &Printers) -> Option<Media> {
    installed(printers)
        .filter(|media| media.width == document.width)
        .or_else(|| Media::for_width(document.width))
}

/// The tape in the selected printer.
fn installed(printers: &Printers) -> Option<Media> {
    let tape = printers.selected()?.state.details()?.tape.as_ref()?;
    Media::in_printer(tape.width_mm, tape.printable_dots, tape.dpi)
}

/// Why the label cannot be printed now, and what to do about it.
fn obstacle(document: &Document, printers: &Printers) -> Option<String> {
    let Some(printer) = printers.selected() else {
        return Some(
            "No printer is selected. Connect one over USB, or choose it in the properties."
                .to_owned(),
        );
    };
    match &printer.state {
        State::Available => Some("Refresh the printers (F5).".to_owned()),
        State::Querying(_) => Some("Reading the status of the printer…".to_owned()),
        State::Printing(..) => Some("The printer is printing.".to_owned()),
        State::Failed(problem) => Some(problem.advice()),
        State::Disconnected => Some("The printer is disconnected. Reconnect it.".to_owned()),
        State::Ready(details) => {
            let Some(tape) = &details.tape else {
                return Some("No tape cassette is installed. Insert one.".to_owned());
            };
            let Some(media) = installed(printers) else {
                return Some(format!(
                    "This printer cannot print on {} mm tape. Install a TZe tape.",
                    tape.width_mm
                ));
            };
            document
                .validate(Some(&media))
                .iter()
                .find(|issue| matches!(issue, Issue::TapeWidth { .. }))
                .map(advice)
                .or_else(|| match Media::for_width(document.width) {
                    Some(_) => None,
                    None => Some("The label is not as wide as any tape.".to_owned()),
                })
        }
    }
}

/// What will not come out as drawn, without preventing the print.
fn warnings(document: &Document, media: Option<&Media>) -> Vec<String> {
    document
        .validate(media)
        .iter()
        // Said as the reason why printing is not possible.
        .filter(|issue| !matches!(issue, Issue::TapeWidth { .. }))
        .map(advice)
        .collect()
}

fn advice(issue: &Issue) -> String {
    let message = issue.to_string();
    let mut letters = message.chars();
    let message: String = letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default();
    let help = issue.help().map(|help| help.to_string());
    format!("{message}. {}", help.unwrap_or_default())
}

fn details(document: &Document, printers: &Printers) -> String {
    let printer = printers.selected().map(|printer| {
        let tape = printer
            .state
            .details()
            .and_then(|details| details.tape.as_ref())
            .map(|tape| format!(" · {} mm {}", tape.width_mm, tape.kind.to_lowercase()));
        format!("{}{}", printer.model, tape.unwrap_or_default())
    });
    format!(
        "{} · label {} × {}",
        printer.unwrap_or_else(|| "No printer".to_owned()),
        document.width,
        document.length
    )
}

/// The tape as it comes out: the dots of the label across its whole width, the
/// unprinted band along both edges in grey.
fn pixels(label: &LabelBitmap, media: &Media, scale: u32) -> (u32, u32, Vec<u8>) {
    let across = media.width.dots(media.dpi).max(0) as u32;
    let across = across.max(label.height());
    let edge = (across - label.height()) / 2;
    let (width, height) = (label.width() * scale, across * scale);
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let (x, y) = (x / scale, y / scale);
            let value = match y.checked_sub(edge).filter(|row| *row < label.height()) {
                Some(row) if label.get_pixel(x, row) => 0,
                Some(_) => 255,
                None => EDGE_GREY,
            };
            pixels.extend([value, value, value, 255]);
        }
    }
    (width, height, pixels)
}

fn texture(label: &LabelBitmap, media: &Media) -> gdk::Texture {
    let scale = (MAX_SIDE / label.width().max(1)).clamp(1, MAX_SCALE);
    let (width, height, pixels) = pixels(label, media, scale);
    gdk::MemoryTexture::new(
        width as i32,
        height as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(pixels),
        width as usize * 4,
    )
    .upcast()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Length;

    #[test]
    fn the_preview_shows_each_dot_on_the_whole_width_of_the_tape() {
        let media = Media::tze(12).expect("a tape");
        let mut label = LabelBitmap::new(3, media.printable_dots);
        label.set_pixel(1, 0, true);

        let (width, height, pixels) = pixels(&label, &media, 2);

        let across = media.width.dots(media.dpi) as u32;
        assert_eq!((width, height), (6, across * 2));
        let at = |x: u32, y: u32| pixels[((y * width + x) * 4) as usize];
        let edge = (across - media.printable_dots) / 2;
        assert_eq!(at(0, 0), EDGE_GREY);
        assert_eq!(at(2, edge * 2), 0);
        assert_eq!(at(3, edge * 2 + 1), 0);
        assert_eq!(at(0, edge * 2), 255);
    }

    #[test]
    fn a_tape_is_named_as_printers_report_it() {
        for media in Media::all() {
            assert_eq!(Media::tze(tape_mm(&media)), Some(media));
        }
        assert_eq!(tape_mm(&Media::tze(4).expect("a tape")), 4);
    }

    #[test]
    fn a_label_wider_than_any_tape_has_no_media() {
        let document = Document::new(Length::from_mm(15.0), Length::from_mm(50.0));

        assert_eq!(media(&document, &Printers::default()), None);
    }
}
