//! The sentences about what an earlier application left unfinished, when updates would restart the
//! computer before it is done. The flow decides what comes next.

use std::io::{self, Write};

use pixodrome_application::flow::{ScheduledUpdate, UnfinishedBeforeUpdates};

use crate::apply::Situation;
use crate::scheduled::{how_to_cancel, told};
use crate::style::Style;

/// What is unfinished, and what the user can do about it. `scheduled` would come first, or the
/// updates to install.
pub fn write(
    situation: &Situation,
    unfinished: &UnfinishedBeforeUpdates,
    scheduled: Option<ScheduledUpdate>,
    confirmed: bool,
    output: &mut dyn Write,
) -> io::Result<()> {
    use UnfinishedBeforeUpdates::{ApplyFirst, CancelScheduled, NotAppliedAgain};
    let (ApplyFirst { ids } | CancelScheduled { ids, .. } | NotAppliedAgain { ids }) = unfinished;
    let styles = situation.styles;
    let waiting = scheduled.map_or("system updates are waiting", told);
    writeln!(
        output,
        "\n{}: {waiting}, but an earlier application did not finish this, and the next start may \
         depend on it: {}.",
        styles.paint(Style::Warning, "Warning"),
        ids.join(", ")
    )?;
    let without_yes = if confirmed { " without --yes" } else { "" };
    let not_yet = styles.paint(Style::Warning, "Better not restart yet");
    match unfinished {
        ApplyFirst { .. } if confirmed => writeln!(
            output,
            "{not_yet}, nor install the updates with another tool. Nothing was changed. Run this \
             command without --yes: this time, your changes come first."
        ),
        ApplyFirst { .. } => writeln!(
            output,
            "\n{}, without the updates. Run this command again after the restart to install \
             the updates.",
            styles.paint(Style::Action, "This time, your changes come first")
        ),
        CancelScheduled { scheduled, .. } => writeln!(
            output,
            "{not_yet}. Nothing was changed. To finish it first, cancel the scheduled update, then \
             run this command again{without_yes}. {}",
            how_to_cancel(Some(*scheduled))
        ),
        NotAppliedAgain { .. } => writeln!(
            output,
            "{not_yet}. Nothing was changed: this plan does not apply it again. Run this command \
             again{without_yes}, with the options that you used then, and without refusing it. If \
             it fails each time, only restart if you can choose the kernel of Fedora in the \
             startup menu."
        ),
    }
}
