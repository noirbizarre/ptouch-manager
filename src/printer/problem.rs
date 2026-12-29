//! What can prevent the use of a printer, and what the user can do about it.

use miette::Diagnostic;
use thiserror::Error;

/// Shown in the window rather than printed, hence `Clone` and owned strings.
#[derive(Debug, Clone, PartialEq, Eq, Error, Diagnostic)]
pub(crate) enum Problem {
    #[error("Access to the printer is denied")]
    #[diagnostic(
        code(ptouch_manager::printer::access_denied),
        help(
            "Install the udev rule 70-ptouch-manager.rules, shipped with the package, then reconnect the printer."
        )
    )]
    AccessDenied,

    #[error("The printer is used by another application")]
    #[diagnostic(
        code(ptouch_manager::printer::busy),
        help("Close the other application, then refresh.")
    )]
    Busy,

    #[error("The printer is in Editor Lite mode")]
    #[diagnostic(
        code(ptouch_manager::printer::editor_lite),
        help("Turn Editor Lite off on the printer.")
    )]
    EditorLite,

    #[error("This printer model is not supported (USB ID {usb_id})")]
    #[diagnostic(
        code(ptouch_manager::printer::unsupported),
        help("Report this USB ID to request support for the model.")
    )]
    Unsupported { usb_id: String },

    #[error("The printer does not reply")]
    #[diagnostic(
        code(ptouch_manager::printer::no_reply),
        help("Check that the printer is on and idle, then refresh.")
    )]
    NoReply,

    #[error("The printer reports: {message}")]
    #[diagnostic(
        code(ptouch_manager::printer::reported),
        help("Fix the problem on the printer, then refresh.")
    )]
    Reported { message: String },

    /// The device vanished during an operation.
    #[error("The printer is disconnected")]
    #[diagnostic(
        code(ptouch_manager::printer::disconnected),
        help("Reconnect the printer.")
    )]
    Disconnected,

    #[error("No tape cassette is installed")]
    #[diagnostic(
        code(ptouch_manager::printer::no_tape),
        help("Insert a tape cassette and close the cover.")
    )]
    NoTape,

    #[error("The printer holds a {installed_mm} mm tape, and the label is for {label_mm} mm tape")]
    #[diagnostic(
        code(ptouch_manager::printer::wrong_tape),
        help("Install the tape of the label, or change the tape width of the label.")
    )]
    WrongTape { installed_mm: u8, label_mm: u8 },

    #[error("The tape in the printer does not allow the chosen settings")]
    #[diagnostic(
        code(ptouch_manager::printer::tape_settings),
        help("Open the preview again and choose what this tape allows.")
    )]
    TapeSettings,

    /// Sending had started: something may have come out.
    #[error("Printing failed: {message}")]
    #[diagnostic(
        code(ptouch_manager::printer::interrupted),
        help("Check what came out of the printer before printing again.")
    )]
    Interrupted { message: String },

    #[error("The label was sent, but the printer did not confirm that it printed")]
    #[diagnostic(
        code(ptouch_manager::printer::unconfirmed),
        help("Check the printer before printing again: the label may already be out.")
    )]
    Unconfirmed,

    #[error("USB communication failed: {message}")]
    #[diagnostic(
        code(ptouch_manager::printer::usb),
        help("Reconnect the printer, then refresh.")
    )]
    Usb { message: String },
}

impl Problem {
    /// A name short enough for the window title.
    pub(crate) fn summary(&self) -> &'static str {
        match self {
            Self::AccessDenied => "Access denied",
            Self::Busy => "In use",
            Self::EditorLite => "Editor Lite mode",
            Self::Unsupported { .. } => "Not supported",
            Self::NoReply => "No reply",
            Self::Reported { .. } => "Printer error",
            Self::Disconnected => "Disconnected",
            Self::NoTape => "No tape",
            Self::WrongTape { .. } | Self::TapeSettings => "Other tape",
            Self::Interrupted { .. } => "Printing failed",
            Self::Unconfirmed => "Unconfirmed",
            Self::Usb { .. } => "USB error",
        }
    }

    /// What failed, followed by what to do.
    pub(crate) fn advice(&self) -> String {
        match self.help() {
            Some(help) => format!("{self}. {help}"),
            None => self.to_string(),
        }
    }
}
