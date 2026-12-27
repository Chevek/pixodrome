//! The NVIDIA driver of Terra on the simulated machine, and the build of its modules before
//! the updates.

use std::io;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use pixodrome_application::update::module::{
    CLEAN_MODULE, COPIED, GET, KERNELS, NEEDED, READY, TO_BUILD, build,
};
use pixodrome_application::{Commands, Output};

use super::{Execution, FakeComputer};

#[derive(Default)]
pub(super) struct ModuleBuild {
    /// The kernels that the updates need a module for, and whether it is built.
    kernels: Mutex<Vec<(String, bool)>>,
    /// What the build does for this kernel, instead of succeeding.
    others: Vec<(String, Execution)>,
    /// Another kernel comes if everything is prepared again.
    then: Mutex<Vec<String>>,
    /// What the files made for the build become.
    files: Mutex<Files>,
    cannot_clean: bool,
    interrupted: (Mutex<bool>, Condvar),
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Files {
    #[default]
    None,
    Made,
}

#[allow(dead_code)]
impl FakeComputer {
    /// The driver of Terra is installed, and the updates need its module for these kernels.
    pub fn with_modules_to_build(mut self, kernels: &[&str]) -> Self {
        self.machine.change_command(NEEDED, 0, "");
        let kernels = kernels.iter().map(|kernel| (kernel.to_string(), false));
        self.module_build.kernels = Mutex::new(kernels.collect());
        self
    }

    /// The build of the module for this kernel ends this way. With
    /// [`Execution::stopped_meanwhile`], it goes on until something interrupts it.
    pub fn when_the_module_is_built(mut self, kernel: &str, execution: Execution) -> Self {
        self.module_build.others.push((kernel.into(), execution));
        self
    }

    /// The updates bring this kernel too, if they are prepared a second time.
    pub fn then_needing_a_module_for(self, kernel: &str) -> Self {
        self.module_build.then.lock().unwrap().push(kernel.into());
        self
    }

    pub fn without_cleaning_the_modules(mut self) -> Self {
        self.module_build.cannot_clean = true;
        self
    }

    /// Whether something made for the build of a module is still there.
    pub fn has_files_of_a_module_build(&self) -> bool {
        *self.module_build.files.lock().unwrap() != Files::None
    }

    /// DNF must not prepare a kernel without its module.
    pub(super) fn assert_modules_are_ready(&self, with_modules: bool) {
        let kernels = self.module_build.kernels.lock().unwrap();
        assert!(kernels.iter().all(|(_, is_built)| *is_built), "{kernels:?}");
        assert_eq!(!kernels.is_empty(), with_modules);
    }

    pub(super) fn interrupt_module_build(&self) {
        let (interrupted, change) = &self.module_build.interrupted;
        *interrupted.lock().unwrap() = true;
        change.notify_all();
    }

    /// Runs the commands of `pixodrome-module-build`. `None` for the others.
    pub(super) fn execute_module_build(
        &self,
        commands: &Commands,
        on_output: &mut dyn FnMut(Output),
    ) -> Option<io::Result<Option<i32>>> {
        let state = &self.module_build;
        let mut kernels = state.kernels.lock().unwrap();
        let mut files = state.files.lock().unwrap();
        match commands.script {
            GET => {
                if *files == Files::Made {
                    let then = state.then.lock().unwrap().drain(..).collect::<Vec<_>>();
                    kernels.extend(then.into_iter().map(|kernel| (kernel, false)));
                }
                *files = Files::Made;
                let lines = kernels.iter().map(|(kernel, is_built)| {
                    let state = if *is_built { READY } else { TO_BUILD };
                    format!("{state}{kernel}\n")
                });
                self.machine.change_command(KERNELS, 0, "");
                self.machine
                    .change_output(KERNELS, &lines.collect::<String>());
                // The headers of the new kernels, which DNF installs at once.
                if kernels.iter().any(|(_, is_built)| !is_built) {
                    let headers = Execution::succeeds().transaction(&["I kernel-devel 7.1-1"]);
                    let changes =
                        self.ask_control(&headers.transactions[0], commands.removes, on_output);
                    self.write_history(1000, &changes.unwrap());
                }
                Some(Ok(Some(0)))
            }
            COPIED => {
                *files = Files::None;
                Some(Ok(Some(0)))
            }
            CLEAN_MODULE if state.cannot_clean => Some(Ok(Some(1))),
            CLEAN_MODULE => {
                *files = Files::None;
                Some(Ok(Some(0)))
            }
            script => {
                let is_this = |kernel: &str| build(kernel).as_deref() == Some(script);
                let (kernel, is_built) = kernels.iter_mut().find(|(kernel, _)| is_this(kernel))?;
                let other = state.others.iter().find(|(other, _)| other == kernel);
                let Some((_, execution)) = other else {
                    *is_built = true;
                    return Some(Ok(Some(0)));
                };
                if execution.stopped_meanwhile {
                    self.ask_to_stop();
                    let (interrupted, change) = &state.interrupted;
                    let limit = Duration::from_secs(10);
                    let interrupted = interrupted.lock().unwrap();
                    let wait = change.wait_timeout_while(interrupted, limit, |stop| !*stop);
                    assert!(!wait.unwrap().1.timed_out(), "the build goes on");
                    return Some(Ok(Some(1)));
                }
                let print = &mut |line: &str| on_output(Output::Line(line));
                Some(execution.run(&self.machine, print))
            }
        }
    }
}
