//! Argument types only.
//!
//! No behaviour lives here: parsing is one concern and doing the work is
//! another, and keeping them apart is what lets `build.rs` and the tests reuse
//! the argument definitions without running the program.

use clap::Parser;

/// GTK4/LibAdwaita UI for Brother P-Touch printers
#[derive(Debug, Parser)]
#[command(name = "ptouch-manager", version, about, long_about = None)]
pub struct Cli {
    /// A label file to open.
    pub file: Option<std::path::PathBuf>,

    /// Increase verbosity. Repeat for more.
    #[arg(short, long, global = true, action = clap::ArgAction::Count)]
    pub verbose: u8,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    // Catches the derive mistakes that would otherwise only surface as a panic
    // the first time a user runs the binary.
    #[test]
    fn the_command_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
