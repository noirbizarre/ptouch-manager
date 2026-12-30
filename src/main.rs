//! The ptouch-manager binary.

#![allow(clippy::result_large_err)]

use std::path::PathBuf;
use std::process::ExitCode;

use adw::gio;
use adw::prelude::*;
use clap::Parser;
use miette::MietteHandlerOpts;

mod cli;
mod document;
mod editor;
mod error;
mod i18n;
mod printer;
mod ui;

use cli::Cli;
use error::{Error, Result};

fn main() -> ExitCode {
    // Before anything writes a message.
    i18n::init();
    let args = Cli::parse();
    let verbose = args.verbose > 0 || std::env::var_os("RUST_BACKTRACE").is_some();
    install_miette_hook(verbose);

    match run(args.file) {
        Ok(code) => code,
        Err(error) => {
            // Rendered here rather than returned as `miette::Result`, so the
            // exit code is chosen explicitly instead of inherited from
            // whatever the report wrapper decides.
            eprintln!("{:?}", miette::Report::new(error));
            ExitCode::FAILURE
        }
    }
}

/// Run the application until its last window closes.
fn run(file: Option<PathBuf>) -> Result<ExitCode> {
    let app = adw::Application::builder()
        .application_id(ui::APP_ID)
        // A second launch hands its file to the running application.
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    app.connect_activate(ui::activate);
    app.connect_open(|app, files, _| ui::open(app, files));
    if let Some(file) = file {
        app.register(None::<&gio::Cancellable>)
            .map_err(Error::Start)?;
        app.open(&[gio::File::for_path(file)], "");
    }

    // clap has already parsed the command line. Handing GTK the real arguments
    // would make it reject `--verbose` as an unknown option.
    Ok(app.run_with_args::<&str>(&[]).into())
}

/// Install miette's diagnostic handler.
///
/// `--verbose` (or `RUST_BACKTRACE`, so a bug report already carries it)
/// prints the full cause chain; otherwise only the primary diagnostic
/// shows, since a source error the user did not ask for is noise more
/// often than it is the answer. Colour is left to miette's own
/// auto-detection so `NO_COLOR`/`TERM=dumb` still produce plain output.
fn install_miette_hook(verbose: bool) {
    let _ = miette::set_hook(Box::new(move |_| {
        let opts = MietteHandlerOpts::new();
        let opts = if verbose {
            opts.with_cause_chain()
        } else {
            opts.without_cause_chain()
        };
        Box::new(opts.build())
    }));
}
