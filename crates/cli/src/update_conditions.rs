//! `pixodrome-cli apply`, before the updates of the system: the size of the download, the
//! space for it, and a metered connection.

use std::io::{self, Write};

use pixodrome_application::update::conditions::{
    UpdateNeeds, is_metered, is_on_battery, update_needs,
};
use pixodrome_engine::Machine;

use crate::style::{Style, Styles};

/// Shows what the updates take. Returns whether they can be proposed: nothing should be
/// downloaded without the space for it.
pub fn show_needs(
    machine: &dyn Machine,
    styles: Styles,
    output: &mut dyn Write,
) -> io::Result<bool> {
    writeln!(output, "\nCalculating the size of the updates...")?;
    output.flush()?;
    let Some(UpdateNeeds {
        download,
        shortages,
    }) = update_needs(machine)
    else {
        let warning = styles.paint(Style::Warning, "Warning");
        writeln!(
            output,
            "{warning}: Pixodrome could not calculate the size of the download, nor whether there \
             is enough space for it."
        )?;
        return Ok(true);
    };
    // DNF may find nothing that it can install.
    if download > 0 {
        writeln!(output, "To download: {}.", size(download))?;
    }
    if shortages.is_empty() {
        return Ok(true);
    }
    writeln!(output)?;
    for place in &shortages {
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
    )?;
    Ok(false)
}

/// Warns if the connection is metered. Returns whether the user must then agree.
pub fn warn_if_metered(
    machine: &dyn Machine,
    styles: Styles,
    output: &mut dyn Write,
) -> io::Result<bool> {
    if !is_metered(machine) {
        return Ok(false);
    }
    writeln!(
        output,
        "\n{}: this connection seems to be metered. The download may use up its allowance, or \
         cost money.",
        styles.paint(Style::Warning, "Warning")
    )?;
    Ok(true)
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
