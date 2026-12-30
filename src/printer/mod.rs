//! Printers, without any GTK: what was found, what each one reports and which
//! one is selected.

use crate::i18n::fl;
use ptouch_render::bitmap::LabelBitmap;

mod problem;
mod settings;
mod state;
pub(crate) mod usb;

pub(crate) use problem::Problem;
pub(crate) use settings::{Abilities, Cut, Support};
pub(crate) use state::{Printer, Printers, Query, State};

/// Recognises a printer across reconnections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PrinterId(pub(crate) String);

/// How a printer is reached. Bluetooth and network printers add variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Link {
    /// The address changes at every reconnection.
    Usb { bus: u8, address: u8 },
}

impl std::fmt::Display for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Usb { bus, address } => f.write_str(&fl!(
                "usb-bus-bus-device-address",
                bus = bus.to_string(),
                address = address.to_string()
            )),
        }
    }
}

/// A printer seen by a scan.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub(crate) id: PrinterId,
    pub(crate) model: String,
    pub(crate) serial: Option<String>,
    pub(crate) link: Link,
    /// Why this printer cannot be used, when that is known without opening it.
    pub(crate) blocked: Option<Problem>,
}

/// The installed tape cassette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tape {
    pub(crate) width_mm: u8,
    pub(crate) kind: String,
    /// How much of the width this printer reaches, in its dots. Zero when it
    /// does not know the tape.
    pub(crate) printable_dots: u32,
    pub(crate) dpi: u16,
}

/// A label to print, already drawn at the resolution of the printer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Job {
    /// The tape the label was drawn for, checked before sending.
    pub(crate) tape_mm: u8,
    /// One column per dot of length, one row per dot of the print area.
    pub(crate) label: LabelBitmap,
    /// Drawn with twice the columns, at twice the resolution along the tape.
    pub(crate) high_resolution: bool,
    pub(crate) copies: u8,
    pub(crate) cut: Cut,
}

/// What a printer reports about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Details {
    pub(crate) tape: Option<Tape>,
    /// What can be asked of this printer with this tape.
    pub(crate) abilities: Abilities,
}

/// Where printers come from. Calls block, so they run outside the main loop.
pub(crate) trait Backend: Send + Sync {
    /// List the connected printers without opening them.
    fn scan(&self) -> Result<Vec<Found>, Problem>;

    /// Ask a printer for its status, without printing.
    fn query(&self, link: &Link) -> Result<Details, Problem>;

    /// Print every copy and wait for the printer to finish the last one.
    /// `sending` is called with the number of each copy before it is sent.
    fn print(&self, link: &Link, job: &Job, sending: &dyn Fn(u8)) -> Result<(), Problem>;

    /// Call `changed` whenever a printer is connected or disconnected.
    fn watch(&self, changed: Box<dyn Fn() + Send>);
}
