//! The firmware updates that wait. The user installs them with the tool of the desktop, or
//! with that of fwupd.

use std::io::{self, Write};

use pixodrome_application::FirmwareUpdate;

use crate::apply::{Situation, printable};
use crate::style::Style;
use crate::text::app_store;

/// Without GNOME nor KDE Plasma.
pub const UPDATE_FIRMWARE: &str = "fwupdmgr update";

pub fn announce(
    situation: &Situation,
    updates: &[FirmwareUpdate],
    output: &mut dyn Write,
) -> io::Result<()> {
    let how = match situation.desktop {
        Some(desktop) => format!("open {}", app_store(desktop)),
        None => format!("run {UPDATE_FIRMWARE}"),
    };
    let devices: Vec<_> = updates.iter().map(described).collect();
    writeln!(
        output,
        "\n{}: firmware updates are waiting for these devices: {}. Pixodrome does not install \
         them: to do it yourself, {how}.",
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
