//! The request to stop, on both sides: [`Stop`] makes it in the interface, and
//! [`StopRequest`] receives it where the steps run: in the helper, or in the session of the user.
//! The step in progress always ends; the next ones do not start.

use std::io::Write;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::update::AGREEMENT;

/// Lets an interface stop its application, from any thread. Clones share the
/// same application.
///
/// The input of the helper asks for it by its end alone. The end of this process,
/// whatever its cause, therefore stops the application in the same way.
#[derive(Clone, Default)]
pub struct Stop(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    running: Running,
    /// Whether [`Stop::request`] came since the helper started, even too late for it.
    was_requested: bool,
}

/// What a request would stop.
#[derive(Default)]
enum Running {
    #[default]
    Nothing,
    Helper {
        input: Box<dyn Write + Send>,
        /// The user is asked something, see [`crate::update`].
        is_asking: bool,
    },
    /// The steps that run in the session of the user.
    InSession {
        received: Arc<StopRequest>,
        announce: Box<dyn Fn() + Send>,
    },
    AskedToStop,
}

impl Stop {
    /// Asks the application to stop, and returns at once: an [`Event::StopRequested`]
    /// follows, and later the report. Asking again changes nothing. Returns false
    /// if nothing is running.
    ///
    /// [`Event::StopRequested`]: crate::Event::StopRequested
    pub fn request(&self) -> bool {
        let mut state = lock(&self.0);
        if let Running::InSession { received, announce } = &state.running {
            received.receive(announce);
        }
        state.close();
        let is_running = !matches!(state.running, Running::Nothing);
        state.was_requested |= is_running;
        is_running
    }

    /// Closes the input of the helper, which asks it to stop, without any request of the user.
    pub(crate) fn close(&self) {
        lock(&self.0).close();
    }

    /// Keeps the input of the helper open until the request.
    pub fn keep_open(&self, input: impl Write + Send + 'static) {
        *lock(&self.0) = State {
            running: Running::Helper {
                input: Box::new(input),
                is_asking: false,
            },
            was_requested: false,
        };
    }

    /// From now on, a request is received there, once it is announced.
    pub(crate) fn follow_session(
        &self,
        received: Arc<StopRequest>,
        announce: impl Fn() + Send + 'static,
    ) {
        lock(&self.0).running = Running::InSession {
            received,
            announce: Box::new(announce),
        };
    }

    /// Whether the user asked for it since the helper started.
    pub(crate) fn was_requested(&self) -> bool {
        lock(&self.0).was_requested
    }

    /// Whether the helper only waits for the user. Ending this process then cancels.
    pub fn is_asking(&self) -> bool {
        matches!(
            lock(&self.0).running,
            Running::Helper {
                is_asking: true,
                ..
            }
        )
    }

    pub fn set_asking(&self, asking: bool) {
        if let Running::Helper { is_asking, .. } = &mut lock(&self.0).running {
            *is_asking = asking;
        }
    }

    /// Tells the helper that the user agrees. Returns false if it cannot know it.
    pub fn agree(&self) -> bool {
        match &mut lock(&self.0).running {
            Running::Helper { input, .. } => {
                let written = writeln!(input, "{AGREEMENT}").and_then(|()| input.flush());
                written.is_ok()
            }
            _ => false,
        }
    }

    /// What was running has ended, or can no longer be followed.
    pub fn forget(&self) {
        lock(&self.0).running = Running::Nothing;
    }
}

impl State {
    fn close(&mut self) {
        if !matches!(self.running, Running::Nothing) {
            self.running = Running::AskedToStop;
        }
    }
}

/// What knows of the request, where the steps run.
#[derive(Default)]
pub struct StopRequest(Mutex<bool>);

impl StopRequest {
    /// Announces the request, only the first time, then applies it. No step starts in between.
    pub fn receive(&self, announce: impl FnOnce()) {
        let mut received = lock(&self.0);
        if !*received {
            announce();
        }
        *received = true;
    }

    pub fn is_received(&self) -> bool {
        *lock(&self.0)
    }

    /// Announces the start of a step, unless the request came before. Returns
    /// whether the step starts.
    pub fn start_unless_received(&self, announce: impl FnOnce()) -> bool {
        let received = lock(&self.0);
        if !*received {
            announce();
        }
        !*received
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
