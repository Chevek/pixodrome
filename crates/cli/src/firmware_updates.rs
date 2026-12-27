//! The firmware updates that wait. The user installs them with the tool of the desktop.

use std::io::{self, Write};

use pixodrome_application::{FirmwareUpdate, firmware_updates};
use pixodrome_engine::Desktop;

use crate::apply::{Situation, printable};
use crate::style::Style;

/// Says nothing without an answer: it does not mean that none waits.
pub fn announce(situation: &Situation, output: &mut dyn Write) -> io::Result<()> {
    let updates = firmware_updates(situation.machine);
    if updates.is_empty() {
        return Ok(());
    }
    let tool = match situation.desktop {
        Desktop::Gnome => "Software",
        Desktop::Kde => "Discover",
    };
    let devices: Vec<_> = updates.iter().map(described).collect();
    writeln!(
        output,
        "\n{}: firmware updates are waiting for these devices: {}. Pixodrome does not install \
         them: to do it yourself, open {tool}.",
        situation.styles.paint(Style::Action, "Note"),
        printable(&devices.join(", "))
    )
}

fn described(update: &FirmwareUpdate) -> String {
    let device = &update.device;
    match (&update.installed, &update.available) {
        (Some(from), Some(to)) => format!("{device} ({from} -> {to})"),
        (None, Some(to)) => format!("{device} ({to})"),
        (_, None) => device.clone(),
    }
}
