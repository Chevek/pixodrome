//! The request to stop, on both sides: [`Stop`] makes it in the interface, and
//! [`StopRequest`] receives it in the helper. The step in progress always ends;
//! the next ones do not start.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Lets an interface stop its application, from any thread. Clones share the
/// same application.
///
/// The input of the helper asks for it by its end alone. The end of this process,
/// whatever its cause, therefore stops the application in the same way.
#[derive(Clone, Default)]
pub struct Stop(Arc<Mutex<Helper>>);

#[derive(Default)]
enum Helper {
    #[default]
    NotRunning,
    /// With its input.
    Running(#[expect(dead_code, reason = "only kept open")] Box<dyn Send>),
    AskedToStop,
}

impl Stop {
    /// Asks the helper to stop, and returns at once: an [`Event::StopRequested`]
    /// follows, and later the report. Asking again changes nothing. Returns false
    /// if no helper is running.
    ///
    /// [`Event::StopRequested`]: crate::Event::StopRequested
    pub fn request(&self) -> bool {
        let mut helper = lock(&self.0);
        if let Helper::Running(_) = *helper {
            *helper = Helper::AskedToStop;
        }
        !matches!(*helper, Helper::NotRunning)
    }

    /// Keeps the input of the helper open until the request.
    pub fn keep_open(&self, input: impl Send + 'static) {
        *lock(&self.0) = Helper::Running(Box::new(input));
    }

    /// The helper has ended, or can no longer be followed.
    pub fn forget(&self) {
        *lock(&self.0) = Helper::NotRunning;
    }
}

/// What the helper knows of the request.
#[derive(Default)]
pub struct StopRequest(Mutex<bool>);

impl StopRequest {
    /// Announces the request, then applies it. No step starts in between.
    pub fn receive(&self, announce: impl FnOnce()) {
        let mut received = lock(&self.0);
        announce();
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
