//! Asks a conversion to stop, from any thread: that of a window or of a signal.

use std::io;
use std::process::{Child, ExitStatus};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rustix::process::{Pid, Signal, kill_process_group};

/// Its copies all speak of the same work.
#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<Mutex<State>>);

#[derive(Debug, Default)]
struct State {
    requested: bool,
    /// The `ffmpeg` in progress, which leads its own group of processes.
    running: Option<Pid>,
}

impl Stop {
    /// Ends the `ffmpeg` in progress at once, as its file is deleted anyway. What is finished
    /// stays, and nothing else starts.
    pub fn request(&self) {
        let mut state = self.state();
        state.requested = true;
        state.kill();
    }

    pub fn is_requested(&self) -> bool {
        self.state().requested
    }

    pub(crate) fn started(&self, ffmpeg: &Child) {
        let mut state = self.state();
        state.running = Some(Pid::from_child(ffmpeg));
        // Requested just before.
        if state.requested {
            state.kill();
        }
    }

    pub(crate) fn kill(&self) {
        self.state().kill();
    }

    /// How it ended, if it has. Its number can then be given to another program, which must
    /// not be killed: hence the lock.
    pub(crate) fn ended(&self, ffmpeg: &mut Child) -> io::Result<Option<ExitStatus>> {
        let mut state = self.state();
        let status = ffmpeg.try_wait()?;
        if status.is_some() {
            state.running = None;
        }
        Ok(status)
    }

    /// Nobody waits for it any more.
    pub(crate) fn forget(&self) {
        self.state().running = None;
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    /// With all that it started itself, which could keep its output open.
    fn kill(&self) {
        if let Some(group) = self.running {
            let _ = kill_process_group(group, Signal::KILL);
        }
    }
}
