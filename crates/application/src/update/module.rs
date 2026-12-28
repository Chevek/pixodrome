//! The module of the NVIDIA driver of Terra, built before the updates are prepared: `akmods`
//! would only do it at the next start, in front of a black screen. DNF then installs it with
//! the kernel and the driver that it is for. Everything is in `system/pixodrome-module-build`.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use super::answers::Answers;
use super::held::held_back;
use super::helper::{Update, commands, failure};
use super::scheduled::blocks_an_update;
use super::{PREPARE, PREPARE_AS_READ, STEP, UpdateOutcome, UpdatePhase};
use crate::apply::run_script;
use crate::control::{LIMIT, Problem};
use crate::helper::lock;
use crate::transaction::Removals;
use crate::{Event, FailureReason, Outcome};

macro_rules! module_build {
    ($action:literal) => {
        concat!("/usr/libexec/pixodrome/pixodrome-module-build ", $action)
    };
}

/// Succeeds if this computer has the driver of Terra, and a card for it.
pub const NEEDED: &str = module_build!("needed");
/// Finds what the updates bring, and gets what the build needs.
pub const GET: &str = module_build!("prepare");
/// The same once more: with what is built, and without what a build that failed holds back.
pub const GET_AGAIN: &str = module_build!("prepare again");
/// Then prints the modules, one per line: [`TO_BUILD`] or [`READY`], then the kernel.
pub const KERNELS: &str = module_build!("kernels");
pub const TO_BUILD: &str = "build ";
/// Built earlier, for a preparation that has to be done again.
pub const READY: &str = "ready ";
/// Ends the build in progress.
pub const STOP: &str = module_build!("stop");
/// DNF has its own copy of the modules.
pub const COPIED: &str = module_build!("copied");
/// Removes the modules, and the headers of a kernel that does not come.
pub const CLEAN_MODULE: &str = module_build!("clean");

/// In place of [`PREPARE`]: the same update, with the modules. The lists of the repositories
/// are not read again, or another kernel could come, without its module. The history of DNF
/// keeps this command, where [`super::last`] looks for `--offline`.
pub const PREPARE_WITH_MODULE: &str = r#"
if [[ "$(readlink /system-update)" == /usr/lib/sysimage/libdnf5/offline ]]; then rm /system-update; fi
arguments="$(/usr/libexec/pixodrome/pixodrome-module-build arguments)"
mapfile -t arguments <<< "$arguments"
dnf do --offline -y --setopt='*.skip_if_unavailable=1' \
    --setopt=fedora.skip_if_unavailable=0 --setopt=updates.skip_if_unavailable=0 \
    "${arguments[@]}" --action=upgrade '*'
"#;

/// What the script may remove: the headers that it installed for a kernel that did not come.
/// Those of an old kernel are not removed here.
fn headers() -> Vec<String> {
    let flavours = ["", "-lts", "-lto", "-lts-lto", "-server", "-rt"];
    let cachyos = flavours.map(|flavour| format!("kernel-cachyos{flavour}-devel"));
    [["kernel-devel".to_owned()].as_slice(), &cachyos].concat()
}

/// The commands that build the module of this kernel, if this is one: it comes from a file.
pub fn build(kernel: &str) -> Option<String> {
    let is_valid = |c: char| c.is_ascii_alphanumeric() || "._+~^-".contains(c);
    let is_kernel =
        kernel.starts_with(|c: char| c.is_ascii_digit()) && kernel.chars().all(is_valid);
    is_kernel.then(|| format!("{}{kernel}", module_build!("build ")))
}

/// How often to see whether the build must stop.
const PAUSE: Duration = Duration::from_millis(200);

impl Update<'_, '_> {
    /// Builds what the updates need, tells what waits because it does not build, and gives the
    /// commands that prepare them: with the modules and without what waits,
    /// [`PREPARE_AS_READ`] if there is neither, or [`PREPARE`] if this computer needs no
    /// module. DNF may install the headers of a kernel: this comes before the preparation,
    /// which that would invalidate.
    pub(super) fn build_modules(
        &mut self,
        answers: &Answers,
    ) -> Result<&'static str, UpdateOutcome> {
        let needed = self.machine.run(NEEDED, LIMIT);
        if !needed.is_ok_and(|output| output.code == Some(0)) {
            return Ok(PREPARE);
        }
        // DNF is about to install the headers of a kernel.
        self.be_the_only_one()?;
        let mut script = if self.has_module_files {
            GET_AGAIN
        } else {
            GET
        };
        self.has_module_files = true;
        // The script holds back something else after each failure, so this ends.
        let has_modules = loop {
            let modules = self.get_modules(script, answers)?;
            if self.build_all(&modules, answers)? {
                break !modules.is_empty();
            }
            script = GET_AGAIN;
        };
        let held = held_back(self.machine);
        let is_plain = !has_modules && held.is_none();
        if let Some(held) = held {
            self.send(&Event::HeldBack(held));
        }
        Ok(if is_plain {
            PREPARE_AS_READ
        } else {
            PREPARE_WITH_MODULE
        })
    }

    /// Runs [`GET`] or [`GET_AGAIN`], and gives the modules that the updates need.
    fn get_modules(
        &mut self,
        script: &str,
        answers: &Answers,
    ) -> Result<Vec<Module>, UpdateOutcome> {
        self.start(UpdatePhase::PreparingModule, script);
        let channel = self.channel;
        let headers = headers();
        let commands = commands(script, self.user, Removals::Declared(&headers));
        let outcome = run_script(
            STEP,
            |on_output| self.control.execute(&commands, on_output),
            || Ok(Outcome::Applied),
            &mut |event| lock(channel).send(event),
        );
        self.unless_stopped(answers, outcome)?;
        self.modules().ok_or(UpdateOutcome::Failed {
            reason: FailureReason::StillToDo,
            messages: Vec::new(),
        })
    }

    /// Returns whether all of them are built. Ends at the first one that does not build: it
    /// may hold back the driver that the others would be built from.
    fn build_all(&self, modules: &[Module], answers: &Answers) -> Result<bool, UpdateOutcome> {
        let to_build: Vec<_> = modules.iter().filter(|module| !module.is_ready).collect();
        if !to_build.is_empty() {
            let phase = UpdatePhase::BuildingModule;
            self.send(&Event::UpdatePhase { phase });
        }
        for (index, module) in to_build.iter().enumerate() {
            let kernel = module.kernel.clone();
            self.send(&Event::ModuleBuild {
                kernel: kernel.clone(),
                position: index + 1,
                total: to_build.len(),
            });
            match self.build_module(module, answers) {
                Outcome::Failed {
                    reason: FailureReason::CommandFailed { .. },
                    messages,
                } if !answers.is_stopped() => {
                    self.send(&Event::ModuleNotBuilt { kernel, messages });
                    return Ok(false);
                }
                outcome => self.unless_stopped(answers, outcome)?,
            }
        }
        Ok(true)
    }

    fn unless_stopped(&self, answers: &Answers, outcome: Outcome) -> Result<(), UpdateOutcome> {
        if answers.is_stopped() {
            return Err(UpdateOutcome::Cancelled);
        }
        failure(outcome).map_or(Ok(()), Err)
    }

    fn modules(&self) -> Option<Vec<Module>> {
        let output = self.machine.run(KERNELS, LIMIT).ok()?;
        (output.code == Some(0)).then_some(())?;
        let modules = output.stdout.lines().map(|line| {
            let to_build = line.strip_prefix(TO_BUILD);
            let kernel = to_build.or_else(|| line.strip_prefix(READY))?;
            Some(Module {
                kernel: kernel.to_owned(),
                build: build(kernel)?,
                is_ready: to_build.is_none(),
            })
        });
        modules.collect()
    }

    /// Ends early if the interface asks to stop: a build may last several minutes.
    fn build_module(&self, module: &Module, answers: &Answers) -> Outcome {
        lock(self.channel).log_commands(&module.build);
        let executor = self.executor;
        thread::scope(|scope| {
            let (over, is_over) = mpsc::channel::<()>();
            scope.spawn(move || {
                while is_over.recv_timeout(PAUSE) == Err(RecvTimeoutError::Timeout) {
                    // Again until it is over: the build may have been about to start.
                    if answers.is_stopped() {
                        executor.stop_module_build();
                    }
                }
            });
            let outcome = run_script(
                STEP,
                |on_output| self.execute(&module.build, on_output),
                || Ok(Outcome::Applied),
                &mut |event| self.send(event),
            );
            drop(over);
            outcome
        })
    }

    /// Once DNF keeps the modules for the next start. What stays only takes space, and the
    /// next update removes it.
    pub(super) fn forget_modules(&self) {
        if self.has_module_files {
            let _ = self.run_silently(COPIED);
        }
    }

    /// Returns whether nothing is left.
    pub(super) fn clean_modules(&self) -> bool {
        if !self.has_module_files {
            return true;
        }
        // Removing the headers would cancel the update of another tool that came meanwhile.
        if blocks_an_update(self.machine).is_some() {
            let _ = self.run_silently(COPIED);
            return false;
        }
        self.run_silently(CLEAN_MODULE)
    }

    /// Its output is only for the log and for who follows it.
    fn run_silently(&self, script: &str) -> bool {
        lock(self.channel).log_commands(script);
        let headers = headers();
        let commands = commands(script, self.user, Removals::Declared(&headers));
        let outcome = run_script(
            STEP,
            |on_output| {
                let result = self.executor.execute(&commands, on_output);
                result.map_err(|_| Problem::NotRun)
            },
            || Ok(Outcome::Applied),
            &mut |event| self.send(event),
        );
        outcome == Outcome::Applied
    }
}

/// The module of a kernel that the next start will have.
struct Module {
    kernel: String,
    build: String,
    is_ready: bool,
}
