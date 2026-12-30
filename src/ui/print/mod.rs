//! The preview shown before a label is printed. It shows the dots that are sent,
//! drawn outside the main loop, and says why they cannot be.

mod settings;

use crate::i18n::fl;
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
use crate::printer::{Abilities, Job, Printers, State};
use settings::{Choices, Settings};

/// The largest side of the preview texture, which every GPU accepts.
const MAX_SIDE: u32 = 8192;
/// How many times each dot is repeated, so that scaling keeps the dots square.
const MAX_SCALE: u32 = 4;
/// The band of the tape that is not printed is shown in this grey.
const EDGE_GREY: u8 = 224;

/// What a label is drawn for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Look {
    media: Media,
    high_resolution: bool,
    mirrored: bool,
}

/// How a label is drawn, and what came out, once it is there.
type Drawing = (Look, Option<Result<LabelBitmap, String>>);

/// The widgets of the preview and what it is showing.
pub(super) struct Preview {
    pub(super) dialog: adw::Dialog,
    pub(super) picture: gtk::Picture,
    pub(super) spinner: gtk::Spinner,
    pub(super) details: gtk::Label,
    pub(super) obstacle: gtk::Label,
    pub(super) warnings: gtk::Label,
    pub(super) print: gtk::Button,
    pub(super) settings: Settings,
    printers: Controller,
    document: RefCell<Option<Document>>,
    /// How the label was last drawn, and what came out.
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
    picture.update_property(&[gtk::accessible::Property::Label(&fl!(
        "preview-of-the-label"
    ))]);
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
    let settings = settings::build();
    content.append(&settings.group);
    // The settings do not all fit in a low window.
    let body = gtk::ScrolledWindow::builder()
        .child(&content)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .build();

    let cancel = gtk::Button::builder()
        .label(fl!("cancel-mnemonic"))
        .use_underline(true)
        .build();
    let print = gtk::Button::builder()
        .label(fl!("print-mnemonic"))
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
    view.set_content(Some(&body));

    let dialog = adw::Dialog::builder()
        .title(fl!("print"))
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
        settings,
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
    preview.settings.connect_changed(move || {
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
        self.settings.reset_copies();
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
        let choices = self.settings.show(abilities(&printers));
        let media = media(&document, &printers);
        if let Some(media) = media {
            let look = Look {
                media,
                high_resolution: choices.high_resolution,
                mirrored: choices.mirrored,
            };
            let stale = self
                .drawn
                .borrow()
                .as_ref()
                .is_none_or(|(drawn, _)| *drawn != look);
            if stale {
                self.draw(document.clone(), look);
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

    fn draw(self: &Rc<Self>, document: Document, look: Look) {
        let number = self.drawing.get() + 1;
        self.drawing.set(number);
        self.drawn.replace(Some((look, None)));
        self.picture.set_paintable(None::<&gdk::Paintable>);
        let preview = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            // Loading the fonts and drawing take a moment.
            let label = gio::spawn_blocking(move || render(&document, look))
                .await
                .unwrap_or_else(|_| Err(fl!("the-label-could-not-be-drawn")));
            let Some(preview) = preview.upgrade() else {
                return;
            };
            if preview.drawing.get() != number {
                return;
            }
            if let Ok(label) = &label {
                preview.picture.set_paintable(Some(&texture(label, look)));
            }
            preview.drawn.replace(Some((look, Some(label))));
            preview.update();
        });
    }

    /// What is sent when the user confirms: the dots on screen, as set.
    fn job(&self) -> Option<Job> {
        let Choices { copies, cut, .. } = self
            .settings
            .show(abilities(&self.printers.store.snapshot()));
        let drawn = self.drawn.borrow();
        let (look, label) = drawn.as_ref()?;
        let label = label.as_ref()?.as_ref().ok()?;
        Some(Job {
            tape_mm: tape_mm(&look.media),
            label: label.clone(),
            high_resolution: look.high_resolution,
            copies,
            cut,
        })
    }
}

/// The dots to send, or why there are none.
fn render(document: &Document, look: Look) -> Result<LabelBitmap, String> {
    let mut renderer = TextRenderer::new();
    let label = if look.high_resolution {
        document.render_high_resolution(&look.media, &mut renderer)
    } else {
        document.render(&look.media, &mut renderer)
    };
    let label = label.map_err(|error| {
        let help = error.help().map(|help| help.to_string());
        format!("{error}. {}", help.unwrap_or_default())
    })?;
    Ok(if look.mirrored {
        // Along the tape, to be read from the other side of a clear one.
        label.flip_horizontal()
    } else {
        label
    })
}

/// What the selected printer can do with its tape.
fn abilities(printers: &Printers) -> Abilities {
    printers
        .selected()
        .and_then(|printer| printer.state.details())
        .map(|details| details.abilities)
        .unwrap_or_default()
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
        return Some(fl!("no-printer-is-selected-connect-one-over"));
    };
    match &printer.state {
        State::Available => Some(fl!("refresh-the-printers-f5")),
        State::Querying(_) => Some(fl!("reading-the-status-of-the-printer")),
        State::Printing(..) => Some(fl!("the-printer-is-printing")),
        State::Failed(problem) => Some(problem.advice()),
        State::Disconnected => Some(fl!("the-printer-is-disconnected-reconnect-it")),
        State::Ready(details) => {
            let Some(tape) = &details.tape else {
                return Some(fl!("no-tape-cassette-is-installed-insert-one"));
            };
            let Some(media) = installed(printers) else {
                return Some(fl!(
                    "this-printer-cannot-print-on-width-mm",
                    width = tape.width_mm.to_string()
                ));
            };
            document
                .validate(Some(&media))
                .iter()
                .find(|issue| matches!(issue, Issue::TapeWidth { .. }))
                .map(advice)
                .or_else(|| match Media::for_width(document.width) {
                    Some(_) => None,
                    None => Some(fl!("the-label-is-not-as-wide-as")),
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
            .map(|tape| {
                fl!(
                    "printer-tape-detail",
                    width = tape.width_mm.to_string(),
                    kind = tape.kind.to_string()
                )
            });
        format!("{}{}", printer.model, tape.unwrap_or_default())
    });
    fl!(
        "printer-label-width-length",
        printer = printer.unwrap_or_else(|| fl!("no-printer")).to_string(),
        width = document.width.to_string(),
        length = document.length.to_string()
    )
}

/// The tape as it comes out: the dots of the label across its whole width, the
/// unprinted band along both edges in grey. Each dot is `scale` pixels wide and
/// tall.
fn pixels(label: &LabelBitmap, media: &Media, scale: (u32, u32)) -> (u32, u32, Vec<u8>) {
    let across = media.width.dots(media.dpi).max(0) as u32;
    let across = across.max(label.height());
    let edge = (across - label.height()) / 2;
    let (width, height) = (label.width() * scale.0, across * scale.1);
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let (x, y) = (x / scale.0, y / scale.1);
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

fn texture(label: &LabelBitmap, look: Look) -> gdk::Texture {
    // A dot of high resolution is half as long as it is wide.
    let tall = if look.high_resolution { 2 } else { 1 };
    let scale = (MAX_SIDE / label.width().max(1)).clamp(1, MAX_SCALE / tall);
    let (width, height, pixels) = pixels(label, &look.media, (scale, scale * tall));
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

        let (width, height, pixels) = pixels(&label, &media, (2, 2));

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
