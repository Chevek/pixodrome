//! What is said to a user who is connected from another computer: the MOK screen and the settings
//! of the firmware need someone in front of this one. The flow decides when.

use std::io::{self, BufRead, Write};

use pixodrome_application::flow::{CodeBeforeUpdates, OnSite};
use pixodrome_engine::{EacCheck, Machine, Plan};

use crate::apply::{Situation, is_yes, read_answer};
use crate::style::{Style, Styles};

/// Undoes the request for the settings of the firmware, whoever made it.
pub const FORGET_FIRMWARE: &str = "sudo busctl call org.freedesktop.login1 /org/freedesktop/login1 \
     org.freedesktop.login1.Manager SetRebootToFirmwareSetup b false";

/// Before the question about what Secure Boot needs.
pub fn warn_of_mok_screen(situation: &Situation, output: &mut dyn Write) -> io::Result<()> {
    if OnSite::new(situation.machine, situation.plan).mok_screen {
        write_mok_screen(situation.styles, output)?;
    }
    Ok(())
}

/// Right before the application, or the question about it.
pub fn write_mok_screen(styles: Styles, output: &mut dyn Write) -> io::Result<()> {
    writeln!(
        output,
        "\n{}: this session is remote, and this plan may ask to confirm a key. If it does, the next \
         start of this computer stops on a blue screen, and waits there for someone in front of it: \
         until then, you cannot reach it. You can apply this plan from here, but only restart once \
         you can be in front of this computer.",
        styles.paint(Style::Warning, "Warning")
    )
}

/// After the plan, if it names steps in the settings of the firmware.
pub fn write_firmware_of_plan(
    output: &mut dyn Write,
    styles: Styles,
    machine: &dyn Machine,
    plan: &Plan,
) -> io::Result<()> {
    if OnSite::new(machine, plan).firmware {
        write_firmware(output, styles)?;
    }
    Ok(())
}

/// After the corrections of the EAC check, if some are in the settings of the firmware.
pub fn write_firmware_of_eac(
    output: &mut dyn Write,
    styles: Styles,
    machine: &dyn Machine,
    check: &EacCheck,
) -> io::Result<()> {
    if OnSite::for_eac(machine, check).firmware {
        write_firmware(output, styles)?;
    }
    Ok(())
}

/// After the steps to follow in the settings of the firmware.
pub fn write_firmware(output: &mut dyn Write, styles: Styles) -> io::Result<()> {
    writeln!(
        output,
        "\n{}: only someone in front of this computer can use the firmware settings. Pixodrome does \
         not restart it into them from here, as you could no longer reach it.",
        styles.paint(Style::Warning, "This session is remote")
    )
}

/// Why someone has to be there at the next start.
fn write_screen_waits(output: &mut dyn Write, styles: Styles) -> io::Result<()> {
    writeln!(
        output,
        "\n{}: at the next start, this computer may stop on the blue screen, and wait there for \
         someone in front of it. Until then, you cannot reach it.",
        styles.paint(Style::Warning, "This session is remote")
    )
}

/// Whether the user will be there for the blue screen. Asked even with `--yes`.
pub fn confirm_presence(
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    styles: Styles,
) -> io::Result<bool> {
    write_screen_waits(output, styles)?;
    let question = "Will you be in front of this computer when it restarts? [y/N]";
    write!(output, "\n{} ", styles.paint(Style::Question, question))?;
    output.flush()?;
    Ok(is_yes(&read_answer(input)?))
}

pub fn write_nobody_in_front(output: &mut dyn Write) -> io::Result<()> {
    writeln!(
        output,
        "\nNot restarted. Run this command again once you can be in front of this computer: what \
         waits for the blue screen is kept until the next start."
    )
}

/// To a user who has to restart without Pixodrome.
pub fn warn_of_own_restart(
    code: &CodeBeforeUpdates,
    output: &mut dyn Write,
    styles: Styles,
) -> io::Result<()> {
    if code.needs_presence {
        write_screen_waits(output, styles)?;
    }
    Ok(())
}

/// Before the question about the restart that installs the updates: the user said to be there
/// before they were prepared, which takes a while.
pub fn recall_presence(output: &mut dyn Write) -> io::Result<()> {
    writeln!(
        output,
        "Be in front of this computer then: the blue screen comes first."
    )
}
