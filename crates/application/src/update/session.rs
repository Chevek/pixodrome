//! The preliminary update, for the interface: like [`crate::session`], it shows nothing
//! and asks nothing itself.

use std::cell::RefCell;

use super::flatpaks::{Told, UserFlatpaks};
use super::{ARGUMENT, UpdateReport};
use crate::Event;
use crate::session::{Ending, Helper, LogCopy, Receiver, without_report};
use crate::transaction::Removed;

/// What the interface does during the update.
pub trait Interface {
    /// Shows this event. The report is the last one.
    fn tell(&mut self, event: &Event);

    /// Whether the user wants to restart now for the updates that are ready, and to lose
    /// `leaving`: the packages removed, or replaced by one of another name. Without a yes,
    /// the updates are cancelled. The interface may take its time. Called again after
    /// [`Event::UpdateChanged`].
    fn agrees(&mut self, leaving: &[Removed]) -> bool;
}

/// How the update ended, for the interface.
#[derive(Debug)]
pub enum UpdateEnding {
    /// If it is armed, the interface then restarts the computer.
    Finished(UpdateReport),
    /// Never [`Ending::Finished`].
    WithoutReport(Ending),
}

/// Prepares the updates of the system with the helper, and arms them if the user agrees.
/// Those of the Flatpaks of the user come before, without root. The copy only stays if the
/// helper accepted. For [`crate::flow::UpdatePreparation::run`] only.
pub(crate) fn update(
    helper: &dyn Helper,
    copy: Option<LogCopy>,
    flatpaks: &UserFlatpaks,
    interface: &mut dyn Interface,
) -> UpdateEnding {
    let interface = RefCell::new(interface);
    let tell = &mut |event: &Event| interface.borrow_mut().tell(event);
    let mut receiver = Receiver {
        copy,
        on_event: tell,
    };
    flatpaks.update(&mut |told| match told {
        Told::Event(event) => receiver.receive(event),
        Told::Commands(script) => receiver.keep_commands(script),
    });
    let (mut silent, mut report, mut refusal) = (true, None, None);
    let mut leaving = Vec::new();
    let result = helper.run(&[ARGUMENT.to_owned()], &mut |line| {
        silent = false;
        let Ok(event) = serde_json::from_str(line) else {
            return;
        };
        receiver.receive(&event);
        match event {
            Event::Transaction { transaction, .. } => leaving = transaction.removals_to_confirm(),
            Event::UpdateReady => {
                let stop = helper.stop();
                stop.set_asking(true);
                let agrees = interface.borrow_mut().agrees(&leaving);
                stop.set_asking(false);
                // If the helper is gone, there will be no report.
                if !(agrees && stop.agree()) {
                    stop.request();
                }
            }
            Event::UpdateReport(event) => report = Some(event),
            Event::Refused { reasons, .. } => refusal = Some(Ending::Refused(reasons)),
            _ => {}
        }
    });
    let ending = match (report, refusal) {
        (Some(report), _) => UpdateEnding::Finished(report),
        (None, Some(refusal)) => UpdateEnding::WithoutReport(refusal),
        (None, None) => UpdateEnding::WithoutReport(without_report(result, silent)),
    };
    let started = matches!(
        ending,
        UpdateEnding::Finished(_) | UpdateEnding::WithoutReport(Ending::Interrupted)
    );
    receiver.close(started);
    ending
}
