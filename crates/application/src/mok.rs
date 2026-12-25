//! The code that the user types on the MOK screen of the next start, to confirm
//! what the commands asked for there. Pixodrome draws it: a free choice often
//! fails, as that screen reads a US keyboard and shows nothing.

use std::io;
use std::time::Duration;

use pixodrome_engine::Machine;
use rustix::rand::{GetRandomFlags, getrandom};
use serde::{Deserialize, Serialize};

use crate::Secret;

/// At the same place on the default keyboards of all our languages, see
/// `documentations/secure-boot-eac.md`.
const LETTERS: &[u8; 19] = b"bcdefghjklnoprstuvx";
const LENGTH: usize = 6;

/// Lists what waits to be trusted, as root. It writes nothing if there is nothing.
pub const MOK_ENROLMENTS: &str = "mokutil --list-new";
/// The same for what waits to be forgotten.
pub const MOK_DELETIONS: &str = "mokutil --list-delete";

const LIMIT: Duration = Duration::from_secs(15);

/// What the MOK screen will ask to confirm, in the order to follow there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MokRequest {
    Enroll,
    Delete,
}

/// What waits for the MOK screen once the application has ended.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct MokScreen {
    /// Empty if nothing was recorded: that screen will not come.
    pub requests: Vec<MokRequest>,
    /// Whether they all have the code of this application. If not, everything
    /// that needed it failed, perhaps before cancelling an older request, which
    /// keeps its own code.
    pub code_is_certain: bool,
}

/// The code of one application, drawn only if something needs it.
#[derive(Default)]
pub(crate) struct MokCode {
    code: Option<Secret>,
    was_used: bool,
}

impl MokCode {
    pub(crate) fn get(&self) -> Option<&Secret> {
        self.code.as_ref()
    }

    /// Draws it the first time, and gives it then to this function.
    pub(crate) fn require(&mut self, on_new: impl FnOnce(&Secret)) -> io::Result<()> {
        if self.code.is_none() {
            on_new(self.code.insert(draw()?));
        }
        Ok(())
    }

    /// Commands that were given the code succeeded.
    pub(crate) fn was_used(&mut self) {
        self.was_used = true;
    }

    /// `None` if there is no code.
    pub(crate) fn screen(&self, machine: &dyn Machine) -> Option<MokScreen> {
        self.code.as_ref()?;
        // Without an answer, it may be there: the user must know what to do then.
        let waits = |script| {
            let output = machine.run(script, LIMIT);
            !output.is_ok_and(|o| o.code == Some(0) && o.stdout.trim().is_empty())
        };
        let known = [
            (MokRequest::Enroll, MOK_ENROLMENTS),
            (MokRequest::Delete, MOK_DELETIONS),
        ];
        let waiting = known.into_iter().filter(|(_, script)| waits(script));
        Some(MokScreen {
            requests: waiting.map(|(request, _)| request).collect(),
            code_is_certain: self.was_used,
        })
    }
}

/// From the random generator of the kernel.
fn draw() -> io::Result<Secret> {
    // Above it, the first letters would come more often.
    let limit = u8::MAX - u8::MAX % LETTERS.len() as u8;
    let mut code = String::new();
    while code.len() < LENGTH {
        let mut byte = [0];
        getrandom(&mut byte, GetRandomFlags::empty())?;
        if byte[0] < limit {
            code.push(LETTERS[usize::from(byte[0]) % LETTERS.len()].into());
        }
    }
    Ok(code.as_str().into())
}
