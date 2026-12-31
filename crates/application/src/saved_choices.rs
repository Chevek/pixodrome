//! The choices saved for after a restart, in the state directory of the user. The flow
//! saves them, and every interface can resume them once the computer is back.
//!
//! The user can change this file, so it proves nothing: a new analysis says what is
//! done, and the root helper judges the list as usual. It has neither a command nor
//! the code of the MOK screen.

use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::time::{Duration, UNIX_EPOCH};

use pixodrome_engine::{Choices, Machine};
use rustix::fs::{AtFlags, FileType, Mode, OFlags, fstat, openat, renameat, unlinkat};
use serde::{Deserialize, Serialize};

use crate::log_file::{open_directory, utc};
use crate::next_steps::{NextSteps, waits};
use crate::session::state_directory;
use crate::start::{boot_id, now};
use crate::{Outcome, Report};

/// Beside the copies of the logs. packaging/pixodrome.sh names it too.
const NAME: &str = "resume.json";
const FORMAT: u32 = 1;
const DAY: u64 = 86_400;
/// The choices are forgotten after that.
const KEPT_DAYS: u64 = 30;
/// Far more than the whole catalogue needs.
const LONGEST: u64 = 64 * 1024;

/// What the choices wait for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Awaited {
    Restart,
    /// A restart, with something to do in the settings of the firmware.
    Firmware,
    /// The restart that installs the updates prepared before an application.
    OfflineUpdate,
}

/// What was saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedChoices {
    pub awaited: Awaited,
    /// The modifications and leftovers that remained to do, or to confirm. A new
    /// analysis tells which are done now.
    pub remaining: Vec<String>,
    pub choices: Choices,
    /// The day, in UTC: `2026-12-27`.
    pub date: String,
    /// `None` if this cannot be known.
    pub has_restarted: Option<bool>,
}

/// As it is written. Anything else makes the file ignored.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Content {
    format: u32,
    /// In seconds, since 1970.
    saved_at: u64,
    boot_id: String,
    awaited: Awaited,
    remaining: Vec<String>,
    added: Vec<String>,
    refused: Vec<String>,
}

impl SavedChoices {
    /// Keeps these choices, instead of the earlier ones, before asking for the restart.
    /// `remaining` is what the plan still has to
    /// do: [`remaining`] after an application, [`pixodrome_engine::Plan::ids_to_run`]
    /// before.
    pub(crate) fn save(
        machine: &dyn Machine,
        awaited: Awaited,
        remaining: &[String],
        choices: &Choices,
    ) -> io::Result<()> {
        let content = Content {
            format: FORMAT,
            saved_at: now(),
            boot_id: boot_id(machine)?,
            awaited,
            remaining: remaining.to_vec(),
            added: choices.added.clone(),
            refused: choices.refused.clone(),
        };
        let directory = open_directory(&state_directory(machine)?)?;
        // Whole or not at all: a full disk must not leave half of it.
        let temporary = format!("{NAME}.new");
        let _ = unlinkat(&directory, &temporary, AtFlags::empty());
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
        let mut file = File::from(openat(
            &directory,
            &temporary,
            flags,
            Mode::RUSR | Mode::WUSR,
        )?);
        let written = file
            .write_all(&serde_json::to_vec(&content)?)
            .and_then(|()| file.sync_all())
            .and_then(|()| Ok(renameat(&directory, &temporary, &directory, NAME)?));
        if written.is_err() {
            let _ = unlinkat(&directory, &temporary, AtFlags::empty());
        }
        written
    }

    /// `None` if there are none, if they are too old, or if the file is not exactly
    /// what [`Self::save`] writes.
    pub fn read(machine: &dyn Machine) -> Option<Self> {
        let content = Content::read(machine)?;
        let has_restarted = boot_id(machine).ok().map(|id| id != content.boot_id);
        let [date, ..] = utc(UNIX_EPOCH + Duration::from_secs(content.saved_at));
        Some(Self {
            awaited: content.awaited,
            remaining: content.remaining,
            choices: Choices {
                added: content.added,
                refused: content.refused,
            },
            date,
            has_restarted,
        })
    }

    /// Whether there were any, even unusable.
    pub fn forget(machine: &dyn Machine) -> io::Result<bool> {
        match std::fs::remove_file(state_directory(machine)?.join(NAME)) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }
}

impl Content {
    fn read(machine: &dyn Machine) -> Option<Self> {
        let path = state_directory(machine).ok()?.join(NAME);
        // Never waits, even for a pipe put there.
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let file = rustix::fs::open(path, flags, Mode::empty()).ok()?;
        if FileType::from_raw_mode(fstat(&file).ok()?.st_mode) != FileType::RegularFile {
            return None;
        }
        let mut text = String::new();
        let file = File::from(file);
        file.take(LONGEST).read_to_string(&mut text).ok()?;
        let content: Self = serde_json::from_str(&text).ok()?;
        let lists = [&content.remaining, &content.added, &content.refused];
        // A clock can go back a little, when the network corrects it.
        if content.format != FORMAT
            || content.saved_at > now() + DAY
            || !lists.into_iter().flatten().all(|id| is_id(id))
        {
            return None;
        }
        if now().saturating_sub(content.saved_at) >= KEPT_DAYS * DAY {
            let _ = SavedChoices::forget(machine);
            return None;
        }
        Some(content)
    }
}

/// What the terminal can show as it is: these come from a file that anything can
/// have changed.
fn is_id(id: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    (1..=100).contains(&id.len()) && id.chars().all(allowed)
}

/// What is still to do or to confirm after this application, by identifier. `None` if
/// nothing is: there is no reason to offer to resume. Empty if only the settings of the
/// firmware remain, now or at the pass that follows the restart.
pub(crate) fn remaining(steps: &NextSteps, report: &Report) -> Option<Vec<String>> {
    let is_left = |outcome: &Outcome| {
        matches!(
            outcome,
            Outcome::AwaitingRestart | Outcome::PartsMissing { .. }
        ) || waits(outcome).is_none()
    };
    let left = report.steps.iter().filter(|step| is_left(&step.outcome));
    let mut ids: Vec<_> = left.map(|step| step.id.clone()).collect();
    for id in &steps.unfinished {
        if !ids.iter().any(|known| known == id) {
            ids.push(id.to_string());
        }
    }
    let waiting = steps.next_pass.iter().flat_map(|next| &next.waiting);
    ids.extend(waiting.cloned());
    let to_confirm = steps.earlier_mok_screen.is_some()
        || steps.firmware.is_some()
        || steps.is_ready_after_restart()
        || steps.eac_entry_later.is_some();
    (!ids.is_empty() || to_confirm).then_some(ids)
}
