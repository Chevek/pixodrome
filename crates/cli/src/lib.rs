//! The Pixodrome command: it displays the plan of the engine and its application,
//! in English. Every rule belongs to the engine and to the root helper.

mod apply;
mod background_build;
mod bash;
mod change;
mod code_before_updates;
mod commands;
mod default_kernel;
mod downloaded_file;
mod driver_module;
mod eac;
mod end_of_life;
mod firmware;
mod firmware_updates;
mod flatpaks;
mod follow;
mod former_fedora_kernel;
mod held_back;
mod json;
mod kept_kernel;
mod license;
mod other_desktops;
mod preliminaries;
mod remote;
mod requirement;
mod restart;
mod resume;
mod scheduled;
mod secure_boot;
mod style;
mod text;
mod unfinished_before_updates;
mod unfinished_driver;
mod uninstall;
mod update;
mod update_conditions;
mod wrap;

pub use restart::interrupted as interrupted_restart;

use std::io::{self, BufRead, Write};

use commands::{Display, SCRIPTS};
use pixodrome_application::SessionExecutor;
use pixodrome_application::flow::{self, Planned, SavedChoices};
use pixodrome_application::session::{Helper, Restarter};
use pixodrome_engine::{
    Analysis, Answer, Catalogue, CatalogueError, ChoiceError, Choices, INSTALLED_CATALOGUE,
    Machine, Refusal, analyse, check_eac, load_catalogue,
};
use style::{Style, Styles};
use text::Purpose;
use wrap::Wrapped;

const USAGE: &str = "\
Usage: pixodrome-cli plan [--add ID]... [--refuse ID]... [--commands] [--json] [--catalogue FILE]
       pixodrome-cli apply [--add ID]... [--refuse ID]... [--yes]
       pixodrome-cli apply --resume | --forget
       pixodrome-cli uninstall ID [--yes] [--json]
       pixodrome-cli eac [--json]
       pixodrome-cli script NAME [--directory DIR]

plan shows what Pixodrome would do on this computer, and why. Changes nothing.
apply shows it with the exact commands, asks for confirmation, then for the
password of an administrator, and does it. Then proposes to restart if needed.
If system updates are waiting, they must come first: it proposes to prepare them
and to restart, which installs them. Without your agreement to restart, they are
cancelled.
What only changes your own files and settings needs neither password nor update.
If you have downloaded a more recent version of software that only you can
update, it proposes to install it, without --add.
Before that, on a computer with Secure Boot, it asks whether to keep it as it
is: only you can change it, and Pixodrome shows how instead of applying.
With the firmware in Setup Mode, it does not ask: it prepares this computer,
then says when to restore the factory keys and to turn Secure Boot on.
Before a restart, if something remains, it saves your choices for 30 days.

  --add ID          add this modification, with all it needs
  --refuse ID       leave out this modification, and those that need it, or
                    leave this leftover in place

Only for plan:
  --commands        also show the exact commands, and what they do
  --json            write the whole plan in JSON, commands included
  --catalogue FILE  read this catalogue instead of the installed one

Only for apply:
  --yes             do not ask for confirmation, and keep Secure Boot as it is;
                    the password is still asked, if one is needed.
                    If system updates must come first, or if this is not known,
                    nothing is done and the exit code is 10.
                    Software whose file only you can download is left out,
                    with what only comes for it: --yes accepts no license
  --resume          take the choices saved before a restart, show what has
                    changed since, then ask as usual. Goes alone
  --forget          only forget these choices. Goes alone

uninstall shows what leaves and what stays, asks for confirmation, then for the
password of an administrator, and uninstalls this software, even if Pixodrome did
not install it. ID is the one that plan shows. Your own files and settings stay.
Software that is only in your own files needs no password.
Refused while the software is open. If the password is needed, also refused while
an update waits for the restart.

  --yes             do not ask for confirmation; the password is still asked, if
                    one is needed
  --json            write what leaves and what stays in JSON, or the result with
                    --yes. Without --yes, nothing is uninstalled

eac tells whether the startup in progress has the known conditions of Easy
Anti-Cheat v2, which games like Fortnite need, and how to correct the others.
Needs no password and changes nothing. It never promises that a game starts.
The exit code is 0 if they are all met, 9 if one is not or is undetermined.

  --json            write the same in JSON

script shows the whole text of a script of Pixodrome that the commands call.

  --directory DIR   read the script here instead of where it is installed
";

/// The exit codes of the command. 1 is left to unexpected failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Success = 0,
    WrongUsage = 2,
    UnsupportedMachine = 3,
    IncompatibleChoices = 4,
    InvalidCatalogue = 5,
    UnreadableScript = 6,
    /// `apply` did nothing: the user declined, chose to change Secure Boot or to
    /// install the system updates first, the password was not given, or the helper
    /// refused the list. `uninstall` did nothing either, for the same kinds of reasons.
    NothingApplied = 7,
    /// `apply` started, but at least one modification is not confirmed, or a driver
    /// is not built. The software that `uninstall` had to uninstall may still be there.
    Incomplete = 8,
    /// `eac` found that a condition is missing or undetermined.
    EacNotReady = 9,
    /// `apply --yes` did nothing: system updates must be installed first, or whether some
    /// wait is not known.
    UpdatesFirst = 10,
}

/// Where the command runs.
pub struct Session<'a> {
    /// Absent if the output goes elsewhere, to a file for example.
    pub terminal: Option<Terminal>,
    /// Whether the error output goes to a terminal too.
    pub errors_in_terminal: bool,
    /// The answers of the user.
    pub input: &'a mut dyn BufRead,
    /// Forgets what was typed but not read yet, if they come from a terminal: it does not answer a
    /// question that nobody had seen.
    pub forget_typed: &'a dyn Fn(),
    /// Starts the root helper.
    pub helper: &'a dyn Helper,
    /// Runs the commands that need no root, once the helper has ended.
    pub executor: &'a dyn SessionExecutor,
    /// Asks for the restart, once the user has agreed.
    pub restarter: &'a dyn Restarter,
}

/// The terminal that shows the output.
#[derive(Debug, Clone, Copy)]
pub struct Terminal {
    /// How many characters fit on a line.
    pub columns: usize,
    /// How many lines fit on the screen.
    pub rows: usize,
}

enum Request {
    Plan(Options),
    Apply {
        choices: ApplyChoices,
        confirmed: bool,
    },
    /// Forgets the saved choices.
    Forget,
    /// Not in the help: only the file of the package for the new terminals uses it.
    Reminder,
    Uninstall(uninstall::Options),
    Eac {
        json: bool,
    },
    Script {
        name: String,
        directory: String,
    },
}

enum ApplyChoices {
    Given(Choices),
    /// Those saved before a restart.
    Saved,
}

struct Options {
    commands: bool,
    json: bool,
    catalogue: String,
    choices: Choices,
}

/// Runs the command. Without a terminal, as in a file, the output has no style
/// and its lines are not cut. Fails only if the output cannot be written.
pub fn run(
    arguments: &[String],
    machine: &dyn Machine,
    session: Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Exit> {
    let Some(Terminal { columns, .. }) = session.terminal else {
        return run_unwrapped(arguments, machine, session, output, errors);
    };
    let mut output = Wrapped::new(output, columns);
    if !session.errors_in_terminal {
        let exit = run_unwrapped(arguments, machine, session, &mut output, errors)?;
        return output.write_rest().map(|()| exit);
    }
    let mut errors = Wrapped::new(errors, columns);
    let exit = run_unwrapped(arguments, machine, session, &mut output, &mut errors)?;
    errors.write_rest()?;
    output.write_rest().map(|()| exit)
}

fn run_unwrapped(
    arguments: &[String],
    machine: &dyn Machine,
    session: Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Exit> {
    if arguments.iter().any(|a| a == "--help" || a == "-h") {
        write!(output, "{USAGE}")?;
        return Ok(Exit::Success);
    }
    let request = match parse(arguments) {
        Ok(request) => request,
        Err(message) => {
            write!(errors, "pixodrome-cli: {message}\n\n{USAGE}")?;
            return Ok(Exit::WrongUsage);
        }
    };
    let errors_in_terminal = session.errors_in_terminal;
    let (json_format, result) = match request {
        Request::Plan(options) => {
            let result =
                read_machine(&options.catalogue, machine).and_then(|(catalogue, analysis)| {
                    let Planned { plan, .. } =
                        flow::plan(machine, &catalogue, &analysis, options.choices)
                            .map_err(Failure::Choices)?;
                    if options.json {
                        return Ok(json::write_plan(output, &analysis, &plan));
                    }
                    let display = options.commands;
                    let display = display.then(|| Display::new(session.terminal, machine));
                    let purpose = Purpose::Read;
                    let styles = Styles::new(session.terminal.is_some(), machine);
                    let written = text::write_plan(
                        output,
                        styles,
                        &analysis,
                        &plan,
                        purpose,
                        display.as_ref(),
                    );
                    Ok(written.and_then(|()| {
                        remote::write_firmware_of_plan(output, styles, machine, &plan)
                    }))
                });
            let done = |written: io::Result<()>| written.map(|()| Exit::Success);
            (options.json.then_some(json::PLAN_FORMAT), result.map(done))
        }
        Request::Apply { choices, confirmed } => (
            None,
            show_and_apply(choices, confirmed, machine, session, output, errors)?.map(Ok),
        ),
        Request::Forget => {
            let styles = Styles::new(errors_in_terminal, machine);
            return resume::forget(machine, styles, output, errors);
        }
        Request::Reminder => {
            resume::write_reminder(machine, output)?;
            return Ok(Exit::Success);
        }
        Request::Uninstall(options) => {
            let done = uninstall::run(&options, machine, session, output, errors)?;
            let format = options.json.then_some(json::UNINSTALL_FORMAT);
            (format, done.map(Ok))
        }
        Request::Eac { json } => {
            let styles = Styles::new(session.terminal.is_some(), machine);
            let analysis = match analyse(machine) {
                Ok(analysis) => analysis,
                Err(refusal) if json => {
                    let failure = Failure::Machine(refusal);
                    json::write_failure(output, json::EAC_FORMAT, &failure)?;
                    return Ok(failure.exit());
                }
                Err(refusal) => {
                    let styles = Styles::new(errors_in_terminal, machine);
                    let why = text::refusal(&refusal);
                    let failure = format!("No EAC check for this computer: {why}.");
                    writeln!(errors, "{}", styles.paint_label(Style::Failed, &failure))?;
                    return Ok(Exit::UnsupportedMachine);
                }
            };
            let check = check_eac(machine, &analysis);
            if json {
                json::write_eac(output, &check)?;
            } else {
                eac::write_check(output, styles, machine, &analysis, &check)?;
            }
            return Ok(match check.overall() {
                Answer::Yes => Exit::Success,
                Answer::No | Answer::Undetermined => Exit::EacNotReady,
            });
        }
        Request::Script { name, directory } => {
            let path = format!("{directory}/{name}");
            return match machine.read_file(&path) {
                Ok(script) => {
                    let display = Display::new(session.terminal, machine);
                    commands::write_script(output, &display, 0, &script)?;
                    Ok(Exit::Success)
                }
                Err(error) => {
                    writeln!(errors, "Cannot read the script {path}: {error}")?;
                    Ok(Exit::UnreadableScript)
                }
            };
        }
    };
    match result {
        Ok(result) => result,
        Err(failure) => {
            if let Some(format) = json_format {
                json::write_failure(output, format, &failure)?;
            } else {
                let styles = Styles::new(errors_in_terminal, machine);
                let failure = text::failure(&failure);
                writeln!(errors, "{}", styles.paint_label(Style::Failed, &failure))?;
            }
            Ok(failure.exit())
        }
    }
}

/// Why there is no plan to show.
enum Failure {
    Machine(Refusal),
    UnreadableCatalogue { path: String, error: io::Error },
    Catalogue { path: String, error: CatalogueError },
    Choices(ChoiceError),
}

impl Failure {
    fn exit(&self) -> Exit {
        match self {
            Self::Machine(_) => Exit::UnsupportedMachine,
            Self::UnreadableCatalogue { .. } | Self::Catalogue { .. } => Exit::InvalidCatalogue,
            Self::Choices(error) => match error {
                ChoiceError::Unknown { .. } | ChoiceError::EssentialRefused { .. } => {
                    Exit::WrongUsage
                }
                ChoiceError::AddedAndRefused { .. }
                | ChoiceError::PrerequisiteRefused { .. }
                | ChoiceError::Incompatible { .. } => Exit::IncompatibleChoices,
            },
        }
    }
}

/// The choices to apply, once it is known that there are some.
enum Wanted {
    Given(Choices),
    Resumed(SavedChoices),
}

/// `apply`: the questions, the plan, then its application.
fn show_and_apply(
    choices: ApplyChoices,
    confirmed: bool,
    machine: &dyn Machine,
    session: Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Result<Exit, Failure>> {
    flow::remove_left(machine);
    let styles = Styles::new(session.terminal.is_some(), machine);
    let wanted = match choices {
        ApplyChoices::Given(choices) => {
            if let Some(unused) = SavedChoices::left_unused(machine) {
                resume::write_unused(&unused, styles, output)?;
            }
            Wanted::Given(choices)
        }
        ApplyChoices::Saved => {
            let Some(saved) = SavedChoices::read(machine) else {
                writeln!(
                    errors,
                    "There is nothing to resume: no choices are saved, they are more than 30 days \
                     old, or they cannot be read. Nothing was changed. To start again: \
                     pixodrome-cli apply"
                )?;
                return Ok(Ok(Exit::NothingApplied));
            };
            Wanted::Resumed(saved)
        }
    };
    // The helper only reads the installed catalogue.
    let (catalogue, analysis) = match read_machine(INSTALLED_CATALOGUE, machine) {
        Ok(read) => read,
        Err(failure) => return Ok(Err(failure)),
    };
    let is_resumed = matches!(wanted, Wanted::Resumed(_));
    let planned = match wanted {
        Wanted::Given(choices) => {
            let planned = flow::plan(machine, &catalogue, &analysis, choices);
            // Nobody is there to give a file.
            if confirmed {
                planned
            } else {
                planned.map(|planned| planned.offering_updates(&catalogue, &analysis))
            }
        }
        Wanted::Resumed(saved) => match saved.resume(machine, &catalogue, &analysis) {
            Ok(resumed) => {
                resume::write_changes(&saved, &resumed, styles, output)?;
                Ok(resumed.planned)
            }
            Err(error) => Err(error),
        },
    };
    let Planned {
        plan,
        choices,
        offered,
        ..
    } = match planned {
        Ok(planned) => planned,
        Err(error) => return Ok(Err(Failure::Choices(error))),
    };
    let display = Display::new(session.terminal, machine);
    let purpose = Purpose::Apply;
    text::write_plan(output, styles, &analysis, &plan, purpose, Some(&display))?;
    remote::write_firmware_of_plan(output, styles, machine, &plan)?;
    let situation = apply::Situation {
        plan: &plan,
        choices: &choices,
        offered: &offered,
        catalogue: &catalogue,
        analysis: &analysis,
        is_resumed,
        desktop: analysis.desktop,
        brand: analysis.brand(),
        machine,
        styles,
        error_styles: Styles::new(session.errors_in_terminal, machine),
        before_secure_boot: false,
        later: &[],
    };
    // Secure Boot can wait until the driver works.
    let asks = !confirmed && !flow::only_repairs_driver(&plan);
    if asks && let Some(turn) = change::ask(&situation, session.input, output)? {
        let inputs = change::Inputs {
            catalogue: &catalogue,
            analysis: &analysis,
            choices: &choices,
        };
        return change::prepare(&situation, &inputs, turn, &display, session, output, errors)
            .map(Ok);
    }
    apply::confirm_and_apply(&situation, confirmed, session, output, errors).map(Ok)
}

/// What every plan is computed from: the catalogue, and this machine with the state of
/// each modification.
fn read_machine(catalogue: &str, machine: &dyn Machine) -> Result<(Catalogue, Analysis), Failure> {
    let mut analysis = analyse(machine).map_err(Failure::Machine)?;
    let catalogue = read_catalogue(catalogue, machine)?;
    analysis.check_states(machine, &catalogue);
    Ok((catalogue, analysis))
}

fn read_catalogue(catalogue: &str, machine: &dyn Machine) -> Result<Catalogue, Failure> {
    let path = || catalogue.to_owned();
    let source = machine
        .read_file(catalogue)
        .map_err(|error| Failure::UnreadableCatalogue {
            path: path(),
            error,
        })?;
    load_catalogue(&source).map_err(|error| Failure::Catalogue {
        path: path(),
        error,
    })
}

fn parse(arguments: &[String]) -> Result<Request, String> {
    match arguments {
        [command, rest @ ..] if command == "plan" => parse_plan(rest).map(Request::Plan),
        [command, rest @ ..] if command == "apply" => parse_apply(rest),
        [command, rest @ ..] if command == "uninstall" => {
            uninstall::Options::parse(rest).map(Request::Uninstall)
        }
        [command, rest @ ..] if command == "eac" => parse_eac(rest),
        [command, rest @ ..] if command == "script" => parse_script(rest),
        [command] if command == "reminder" => Ok(Request::Reminder),
        [other, ..] => Err(format!("unknown command {other:?}")),
        [] => Err("a command is needed".into()),
    }
}

fn parse_eac(arguments: &[String]) -> Result<Request, String> {
    let other = arguments.iter().find(|argument| *argument != "--json");
    match other {
        Some(other) => Err(format!("unknown option {other:?} for eac")),
        None => Ok(Request::Eac {
            json: !arguments.is_empty(),
        }),
    }
}

fn parse_script(arguments: &[String]) -> Result<Request, String> {
    let (name, directory) = match arguments {
        [] => return Err("script needs the name of a script".into()),
        [name] => (name, SCRIPTS),
        [name, option, directory] if option == "--directory" => (name, directory.as_str()),
        [_, option] if option == "--directory" => {
            return Err("--directory needs a directory".into());
        }
        [_, other, ..] => return Err(format!("unexpected argument {other:?}")),
    };
    if name.contains('/') || name.starts_with('-') {
        return Err(format!("{name:?} is not the name of a script"));
    }
    Ok(Request::Script {
        name: name.clone(),
        directory: directory.into(),
    })
}

/// The choices are those of `plan`.
fn parse_apply(arguments: &[String]) -> Result<Request, String> {
    for (option, request) in [
        (
            "--resume",
            Request::Apply {
                choices: ApplyChoices::Saved,
                confirmed: false,
            },
        ),
        ("--forget", Request::Forget),
    ] {
        if arguments.iter().any(|argument| argument == option) {
            return match arguments {
                [_] => Ok(request),
                _ => Err(format!("{option} goes alone, without another option")),
            };
        }
    }
    let mut choices = Choices::default();
    let mut confirmed = false;
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        if argument == "--yes" {
            confirmed = true;
        } else if !parse_choice(argument, &mut arguments, &mut choices)? {
            return Err(format!("unknown option {argument:?} for apply"));
        }
    }
    Ok(Request::Apply {
        choices: ApplyChoices::Given(choices),
        confirmed,
    })
}

/// Whether this option is a choice, which is then recorded.
fn parse_choice<'a>(
    option: &str,
    arguments: &mut impl Iterator<Item = &'a String>,
    choices: &mut Choices,
) -> Result<bool, String> {
    let ids = match option {
        "--add" => &mut choices.added,
        "--refuse" => &mut choices.refused,
        _ => return Ok(false),
    };
    let id = arguments.next();
    ids.push(id.ok_or(format!("{option} needs an identifier"))?.clone());
    Ok(true)
}

fn parse_plan(arguments: &[String]) -> Result<Options, String> {
    let mut arguments = arguments.iter();
    let mut options = Options {
        commands: false,
        json: false,
        catalogue: INSTALLED_CATALOGUE.into(),
        choices: Choices::default(),
    };
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--commands" => options.commands = true,
            "--json" => options.json = true,
            "--catalogue" => {
                let path = arguments.next().ok_or("--catalogue needs a file")?;
                options.catalogue = path.clone();
            }
            option if parse_choice(option, &mut arguments, &mut options.choices)? => {}
            other => return Err(format!("unknown option {other:?}")),
        }
    }
    Ok(options)
}
