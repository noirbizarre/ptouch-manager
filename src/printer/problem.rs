//! What can prevent the use of a printer, and what the user can do about it.

use crate::i18n::fl;
use miette::Diagnostic;
use thiserror::Error;

/// Shown in the window rather than printed, hence `Clone` and owned strings.
#[derive(Debug, Clone, PartialEq, Eq, Error, Diagnostic)]
pub(crate) enum Problem {
    #[error("{}", crate::i18n::fl!("printer-access-denied"))]
    #[diagnostic(
        code(ptouch_manager::printer::access_denied),
        help(
            "{}",
            crate::i18n::fl!("printer-access-denied-help")
        )
    )]
    AccessDenied,

    #[error(
        "{}",
        crate::i18n::fl!("printer-busy")
    )]
    #[diagnostic(
        code(ptouch_manager::printer::busy),
        help(
            "{}",
            crate::i18n::fl!("printer-busy-help")
        )
    )]
    Busy,

    #[error("{}", crate::i18n::fl!("printer-editor-lite"))]
    #[diagnostic(
        code(ptouch_manager::printer::editor_lite),
        help("{}", crate::i18n::fl!("printer-editor-lite-help"))
    )]
    EditorLite,

    #[error("{}", crate::i18n::fl!("printer-unsupported", usb_id = .usb_id.to_string()))]
    #[diagnostic(
        code(ptouch_manager::printer::unsupported),
        help(
            "{}",
            crate::i18n::fl!("printer-unsupported-help")
        )
    )]
    Unsupported { usb_id: String },

    #[error("{}", crate::i18n::fl!("printer-no-reply"))]
    #[diagnostic(
        code(ptouch_manager::printer::no_reply),
        help(
            "{}",
            crate::i18n::fl!("printer-no-reply-help")
        )
    )]
    NoReply,

    #[error("{}", crate::i18n::fl!("printer-reported", message = .message.to_string()))]
    #[diagnostic(
        code(ptouch_manager::printer::reported),
        help(
            "{}",
            crate::i18n::fl!("printer-reported-help")
        )
    )]
    Reported { message: String },

    /// The device vanished during an operation.
    #[error("{}", crate::i18n::fl!("printer-disconnected"))]
    #[diagnostic(
        code(ptouch_manager::printer::disconnected),
        help("{}", crate::i18n::fl!("printer-disconnected-help"))
    )]
    Disconnected,

    #[error("{}", crate::i18n::fl!("printer-no-tape"))]
    #[diagnostic(
        code(ptouch_manager::printer::no_tape),
        help(
            "{}",
            crate::i18n::fl!("printer-no-tape-help")
        )
    )]
    NoTape,

    #[error("{}", crate::i18n::fl!("printer-wrong-tape", installed_mm = .installed_mm.to_string(), label_mm = .label_mm.to_string()))]
    #[diagnostic(
        code(ptouch_manager::printer::wrong_tape),
        help(
            "{}",
            crate::i18n::fl!("printer-wrong-tape-help")
        )
    )]
    WrongTape { installed_mm: u8, label_mm: u8 },

    #[error(
        "{}",
        crate::i18n::fl!("printer-tape-settings")
    )]
    #[diagnostic(
        code(ptouch_manager::printer::tape_settings),
        help(
            "{}",
            crate::i18n::fl!("printer-tape-settings-help")
        )
    )]
    TapeSettings,

    /// Sending had started: something may have come out.
    #[error("{}", crate::i18n::fl!("printer-interrupted", message = .message.to_string()))]
    #[diagnostic(
        code(ptouch_manager::printer::interrupted),
        help(
            "{}",
            crate::i18n::fl!("printer-interrupted-help")
        )
    )]
    Interrupted { message: String },

    #[error(
        "{}",
        crate::i18n::fl!("printer-unconfirmed")
    )]
    #[diagnostic(
        code(ptouch_manager::printer::unconfirmed),
        help(
            "{}",
            crate::i18n::fl!("printer-unconfirmed-help")
        )
    )]
    Unconfirmed,

    #[error("{}", crate::i18n::fl!("printer-usb", message = .message.to_string()))]
    #[diagnostic(
        code(ptouch_manager::printer::usb),
        help("{}", crate::i18n::fl!("printer-usb-help"))
    )]
    Usb { message: String },
}

impl Problem {
    /// A name short enough for the window title.
    pub(crate) fn summary(&self) -> String {
        match self {
            Self::AccessDenied => fl!("access-denied"),
            Self::Busy => fl!("in-use"),
            Self::EditorLite => fl!("editor-lite-mode"),
            Self::Unsupported { .. } => fl!("not-supported"),
            Self::NoReply => fl!("no-reply"),
            Self::Reported { .. } => fl!("printer-error"),
            Self::Disconnected => fl!("disconnected"),
            Self::NoTape => fl!("no-tape"),
            Self::WrongTape { .. } | Self::TapeSettings => fl!("other-tape"),
            Self::Interrupted { .. } => fl!("printing-failed"),
            Self::Unconfirmed => fl!("unconfirmed"),
            Self::Usb { .. } => fl!("usb-error"),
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
