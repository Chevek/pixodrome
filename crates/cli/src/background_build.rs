//! The sentences about a driver that is still being built in the background, or whose build failed,
//! before a restart that the updates lead to. The flow decides what comes next.

use std::io::{self, Write};

use pixodrome_application::DriverBuild;
use pixodrome_application::flow::{
    AfterFailedBuild, BuildBeforeRestart, BuildEnd, BuildInProgress, FailedBuild, UpdateRestart,
};

use crate::Session;
use crate::apply::{Situation, printable, write_driver_build};
use crate::style::{Style, Styles};
use crate::update::asks;

/// What comes after the build.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AfterBuild {
    /// The restart is proposed as usual.
    Restart,
    /// It is not, and the application goes on.
    WithoutRestart,
    /// The command ends there, and the user knows why. With `--yes`, this restart has to wait for
    /// the end of the build.
    Ends,
}

/// Says what prevents this restart, if something does, and proposes to wait for a build. With
/// `--yes`, only says it: nothing is asked nor waited for.
pub fn check(
    situation: &Situation,
    restart: UpdateRestart,
    confirmed: bool,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<AfterBuild> {
    match BuildBeforeRestart::new(situation.machine, situation.plan, restart) {
        None => Ok(AfterBuild::Restart),
        Some(mut build) => show(situation, restart, &mut build, confirmed, session, output),
    }
}

/// The same for this build, which knows how it ended if the user waits for it.
pub fn show(
    situation: &Situation,
    restart: UpdateRestart,
    build: &mut BuildBeforeRestart,
    confirmed: bool,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<AfterBuild> {
    let styles = situation.styles;
    let build = match build {
        BuildBeforeRestart::Failed(failed) => {
            return write_failed(situation, restart, failed, output);
        }
        BuildBeforeRestart::InProgress(build) => build,
    };
    write_driver_build(output, styles, &DriverBuild::Unfinished)?;
    if confirmed {
        return Ok(AfterBuild::Ends);
    }
    let question = "Wait for its end, for 30 minutes at most? [y/N]";
    if !asks(output, styles, question, session.input)? {
        write_later(restart, output)?;
        return Ok(AfterBuild::Ends);
    }
    match wait(situation, build, output)? {
        BuildEnd::Ready => {
            let ended = styles.paint(Style::Done, "The build has ended.");
            writeln!(output, "{ended}")?;
            Ok(AfterBuild::Restart)
        }
        BuildEnd::Failed(failed) => write_failed(situation, restart, &failed, output),
        BuildEnd::Unfinished => {
            writeln!(
                output,
                "{}: the build did not end in time, or Pixodrome could not find out how it ended.",
                styles.paint(Style::Warning, "Do not restart yet")
            )?;
            write_later(restart, output)?;
            Ok(AfterBuild::Ends)
        }
    }
}

/// Ctrl+C ends this command as usual: what it means is said before.
fn wait(
    situation: &Situation,
    build: &mut BuildInProgress,
    output: &mut dyn Write,
) -> io::Result<BuildEnd> {
    writeln!(
        output,
        "\nWaiting for the end of the build. To stop waiting, press Ctrl+C: this changes nothing, \
         and you can run this command again later."
    )?;
    output.flush()?;
    loop {
        if let Some(end) = build.wait(situation.machine) {
            return Ok(end);
        }
    }
}

fn write_later(restart: UpdateRestart, output: &mut dyn Write) -> io::Result<()> {
    let scheduled = match restart {
        UpdateRestart::Scheduled => " The update stays scheduled for the next restart.",
        UpdateRestart::ToInstall | UpdateRestart::ChangedPackages => "",
    };
    writeln!(
        output,
        "\nNothing was changed.{scheduled} Run this command again later, once the build has ended."
    )
}

fn write_failed(
    situation: &Situation,
    restart: UpdateRestart,
    failed: &FailedBuild,
    output: &mut dyn Write,
) -> io::Result<AfterBuild> {
    let (next, after) = match (failed.next, restart) {
        (AfterFailedBuild::Restart, UpdateRestart::Scheduled) => (
            "The scheduled update may build it again. Without a restart, it stays scheduled.",
            AfterBuild::Restart,
        ),
        (AfterFailedBuild::Restart, _) => (
            "The system updates may build it again.",
            AfterBuild::Restart,
        ),
        (AfterFailedBuild::WithoutRestart, _) => (
            "It is better not to restart for now.",
            AfterBuild::WithoutRestart,
        ),
        (AfterFailedBuild::RunAgain, _) => (
            "Do not restart for now. Nothing was changed. Run this command again: its new plan \
             repairs the driver if it can.",
            AfterBuild::Ends,
        ),
    };
    writeln!(
        output,
        "\n{}: the NVIDIA driver could not be built for this version of the Linux kernel, the core \
         of the system: {}. The display may not work with it. {next}",
        situation.styles.paint(Style::Warning, "Warning"),
        printable(&failed.kernels.join(", "))
    )?;
    Ok(after)
}

/// At the end of an application or before a change of Secure Boot: no restart is then proposed.
pub fn write_not_built(
    styles: Styles,
    kernels: &[String],
    output: &mut dyn Write,
) -> io::Result<()> {
    writeln!(
        output,
        "\n{}: the NVIDIA driver could not be built for this version of the Linux kernel, the core \
         of the system: {}. The display may not work with it. The next system updates may build it \
         again. Until then, only restart if you can choose another kernel in the startup menu.",
        styles.paint(Style::Warning, "Do not restart yet"),
        printable(&kernels.join(", "))
    )
}
