//! `pixodrome-cli apply`, before the updates of the system: the size of the download, the
//! space for it, and a metered connection.

use std::io::{self, Write};

use pixodrome_application::update::conditions::{UpdateNeeds, is_on_battery};
use pixodrome_engine::Machine;

use crate::style::{Style, Styles};

/// Before the calculation, which may take a while.
pub fn write_calculating(output: &mut dyn Write) -> io::Result<()> {
    writeln!(output, "\nCalculating the size of the updates...")?;
    output.flush()
}

/// `None`: nobody knows, nor whether there is enough space.
pub fn write_download(
    styles: Styles,
    download: Option<u64>,
    output: &mut dyn Write,
) -> io::Result<()> {
    match download {
        // DNF may find nothing that it can install.
        Some(0) => Ok(()),
        Some(download) => writeln!(output, "To download: {}.", size(download)),
        None => writeln!(
            output,
            "{}: Pixodrome could not calculate the size of the download, nor whether there is \
             enough space for it.",
            styles.paint(Style::Warning, "Warning")
        ),
    }
}

pub fn write_not_enough_space(
    styles: Styles,
    needs: &UpdateNeeds,
    output: &mut dyn Write,
) -> io::Result<()> {
    write_download(styles, Some(needs.download), output)?;
    writeln!(output)?;
    for place in &needs.shortages {
        writeln!(
            output,
            "{} on {}: {} needed, {} free, {} missing.",
            styles.paint(Style::Failed, "Not enough space"),
            place.mount,
            size(place.needed),
            size(place.free),
            size(place.needed.saturating_sub(place.free))
        )?;
    }
    writeln!(
        output,
        "Nothing was downloaded. Free some space there, then run this command again."
    )
}

/// Before the second agreement.
pub fn warn_of_metered(styles: Styles, output: &mut dyn Write) -> io::Result<()> {
    writeln!(
        output,
        "\n{}: this connection seems to be metered. The download may use up its allowance, or \
         cost money.",
        styles.paint(Style::Warning, "Warning")
    )
}

/// As DNF writes it, with one decimal.
#[expect(clippy::cast_precision_loss, reason = "only one decimal is shown")]
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64 / 1024.0;
    let mut units = UNITS.iter();
    let mut unit = units.next().unwrap_or(&"");
    // What would be rounded to 1024.0 already is the next unit.
    for next in units {
        if value < 1023.95 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    format!("{value:.1} {unit}")
}

/// Before a restart that installs updates. Never in the way.
pub fn warn_if_on_battery(
    machine: &dyn Machine,
    styles: Styles,
    output: &mut dyn Write,
) -> io::Result<()> {
    if !is_on_battery(machine) {
        return Ok(());
    }
    writeln!(
        output,
        "{}: this computer runs on its battery. Plug it in before restarting.",
        styles.paint(Style::Warning, "Warning")
    )
}
