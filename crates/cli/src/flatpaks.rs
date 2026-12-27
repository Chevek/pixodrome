//! What the preliminary update did of the Flatpaks.

use std::io::{self, Write};

use pixodrome_application::update::flatpaks::are_installed;
use pixodrome_application::{Event, UpdatePhase};
use pixodrome_engine::Machine;

use crate::apply::printable;
use crate::style::{Style, Styles};

/// More would hide what comes after.
const NAMED: usize = 10;

/// To say before the user agrees, after the size of the packages.
pub fn announce(machine: &dyn Machine, output: &mut dyn Write) -> io::Result<()> {
    if !are_installed(machine) {
        return Ok(());
    }
    writeln!(
        output,
        "Your Flatpak applications are updated too, without waiting for the restart. The size of \
         their updates is not known in advance, and comes on top."
    )
}

#[derive(Default)]
pub struct Flatpaks {
    /// Some may have changed.
    touched: bool,
    failed: bool,
    names: Vec<String>,
}

impl Flatpaks {
    pub fn note(&mut self, event: &Event) {
        match event {
            Event::UpdatePhase {
                phase: UpdatePhase::UserFlatpaks | UpdatePhase::SystemFlatpaks,
            } => self.touched = true,
            Event::FlatpaksNotUpdated { names, .. } => {
                self.failed = true;
                self.names.extend_from_slice(names);
                self.names.sort();
                self.names.dedup();
            }
            _ => {}
        }
    }

    /// The end of a message that nothing was changed, or installed: this word.
    pub fn nothing_was(&self, changed: &str) -> String {
        if self.touched {
            format!(
                "No system package was {changed}, but Flatpak applications may already be updated."
            )
        } else {
            format!("Nothing was {changed}.")
        }
    }

    /// Names those that failed, only once: the output of DNF comes after the failure.
    pub fn write_failures(&mut self, output: &mut dyn Write, styles: Styles) -> io::Result<()> {
        if !std::mem::take(&mut self.failed) {
            return Ok(());
        }
        let shown = self.names.len().min(NAMED);
        let mut names = self.names[..shown].join(", ");
        match self.names.len() - shown {
            0 => {}
            1 => names.push_str(" and 1 other"),
            others => names.push_str(&format!(" and {others} others")),
        }
        let what = if names.is_empty() {
            "the applications".to_owned()
        } else {
            let names = printable(&names);
            format!("these, or look for their updates: {names}")
        };
        writeln!(
            output,
            "\n{}: Flatpak could not update {what}. Everything else goes on. To try again later: \
             flatpak update",
            styles.paint(Style::Warning, "Warning")
        )
    }
}
