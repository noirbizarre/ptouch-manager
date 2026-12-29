//! The error type, and the diagnostics it renders to.
//!
//! `thiserror` defines them, `miette` renders them. A diagnostic must carry the
//! two things the user does not already know: what specifically failed, and
//! what to do about it.

use miette::Diagnostic;
use thiserror::Error;

/// The crate's result type.
pub(crate) type Result<T> = std::result::Result<T, Error>;

/// Everything that can go wrong.
///
/// Diagnostic codes are `ptouch_manager::<module>::<kind>`. A code is a public
/// identifier users grep for, so renaming one is a breaking change.
#[derive(Debug, Error, Diagnostic)]
#[non_exhaustive]
pub(crate) enum Error {
    /// The application could not register with the session, which opening a
    /// file from the command line needs.
    #[error("cannot start P-Touch Manager: {0}")]
    #[diagnostic(
        code(ptouch_manager::error::start),
        help("Check that a D-Bus session is running, or start without a file.")
    )]
    Start(#[source] adw::glib::Error),
}
