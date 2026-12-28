//! What the interface answers to the root helper during the preliminary update: its
//! agreement, or a request to stop.

use std::io::{BufRead, BufReader, Read};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use super::AGREEMENT;

/// More than any line of the interface needs.
const LIMIT: u64 = 1024;

/// What the interface says on the input of the helper.
#[derive(Default)]
pub(super) struct Answers {
    state: Mutex<State>,
    change: Condvar,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum State {
    #[default]
    NotAsked,
    Asked,
    Agreed,
    /// The interface asked to stop after that, or left. It only matters if it is asked
    /// something else.
    AgreedThenLeft,
    /// For good.
    Stopped,
}

impl Answers {
    /// Reads them until the end of the input, which asks to stop as well. `announce` is
    /// called at the request, before it has any effect.
    pub(super) fn listen(&self, input: impl Read, announce: impl Fn()) {
        let mut lines = BufReader::new(input.take(LIMIT));
        loop {
            let mut line = Vec::new();
            let agrees = lines.read_until(b'\n', &mut line).is_ok()
                && line.strip_suffix(b"\n") == Some(AGREEMENT.as_bytes());
            let mut state = self.lock();
            match *state {
                State::Asked if agrees => *state = State::Agreed,
                State::Agreed => {
                    *state = State::AgreedThenLeft;
                    return;
                }
                State::AgreedThenLeft | State::Stopped => return,
                State::NotAsked | State::Asked => {
                    announce();
                    *state = State::Stopped;
                }
            }
            self.change.notify_all();
        }
    }

    /// The agreement no longer holds: it must be asked for again. `announce` is called if
    /// nobody is there any more to answer.
    pub(super) fn withdraw(&self, announce: impl FnOnce()) {
        let mut state = self.lock();
        match *state {
            State::Agreed => *state = State::NotAsked,
            State::AgreedThenLeft => {
                announce();
                *state = State::Stopped;
            }
            State::NotAsked | State::Asked | State::Stopped => {}
        }
    }

    pub(super) fn is_stopped(&self) -> bool {
        *self.lock() == State::Stopped
    }

    /// Asks, unless the interface asked to stop before, and waits for the answer.
    pub(super) fn ask(&self, ask: impl FnOnce()) -> bool {
        let mut state = self.lock();
        if *state == State::Stopped {
            return false;
        }
        *state = State::Asked;
        ask();
        let answer = self
            .change
            .wait_while(state, |state| *state == State::Asked);
        let answer = *answer.unwrap_or_else(PoisonError::into_inner);
        matches!(answer, State::Agreed | State::AgreedThenLeft)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
