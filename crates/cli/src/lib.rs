//! The Pixodrome command: it only displays the plan of the engine, in English.
//! Every rule belongs to the engine.

mod bash;
mod commands;
mod json;
mod text;

use std::io::{self, Write};

use commands::{Display, SCRIPTS};
use pixodrome_engine::{
    CatalogueError, ChoiceError, Choices, Machine, Refusal, analyse, compute_plan, load_catalogue,
};

const INSTALLED_CATALOGUE: &str = "/usr/share/pixodrome/modifications.toml";

const USAGE: &str = "\
Usage: pixodrome-cli plan [--add ID]... [--refuse ID]... [--commands] [--json] [--catalogue FILE]
       pixodrome-cli script NAME [--directory DIR]

plan shows what Pixodrome would do on this machine, and why. Changes nothing.

  --add ID          add this modification, with all it needs
  --refuse ID       leave out this modification, and those that need it, or
                    leave this leftover in place
  --commands        also show the exact commands, and what they do
  --json            write the whole plan in JSON, commands included
  --catalogue FILE  read this catalogue instead of the installed one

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
}

/// The terminal that shows the output.
#[derive(Debug, Clone, Copy)]
pub struct Terminal {
    /// How many characters fit on a line.
    pub columns: usize,
}

enum Request {
    Plan(Options),
    Script { name: String, directory: String },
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
    terminal: Option<Terminal>,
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
    let options = match request {
        Request::Plan(options) => options,
        Request::Script { name, directory } => {
            let path = format!("{directory}/{name}");
            return match machine.read_file(&path) {
                Ok(script) => {
                    let display = Display::new(terminal, machine);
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
    match show_plan(&options, machine, terminal, output) {
        Ok(written) => written.map(|()| Exit::Success),
        Err(failure) => {
            if options.json {
                json::write_failure(output, &failure)?;
            } else {
                writeln!(errors, "{}", text::failure(&failure))?;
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

/// Text and JSON differ only in how they write the same plan.
fn show_plan(
    options: &Options,
    machine: &dyn Machine,
    terminal: Option<Terminal>,
    output: &mut dyn Write,
) -> Result<io::Result<()>, Failure> {
    let mut analysis = analyse(machine).map_err(Failure::Machine)?;
    let path = || options.catalogue.clone();
    let source =
        machine
            .read_file(&options.catalogue)
            .map_err(|error| Failure::UnreadableCatalogue {
                path: path(),
                error,
            })?;
    let catalogue = load_catalogue(&source).map_err(|error| Failure::Catalogue {
        path: path(),
        error,
    })?;
    analysis.check_states(machine, &catalogue);
    let plan = compute_plan(&catalogue, &analysis, &options.choices).map_err(Failure::Choices)?;
    Ok(if options.json {
        json::write_plan(output, &analysis, &plan)
    } else {
        let display = options.commands.then(|| Display::new(terminal, machine));
        text::write_plan(output, &analysis, &plan, display.as_ref())
    })
}

fn parse(arguments: &[String]) -> Result<Request, String> {
    match arguments {
        [command, rest @ ..] if command == "plan" => parse_plan(rest).map(Request::Plan),
        [command, rest @ ..] if command == "script" => parse_script(rest),
        [other, ..] => Err(format!("unknown command {other:?}")),
        [] => Err("a command is needed".into()),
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
            "--add" => {
                let id = arguments.next().ok_or("--add needs an identifier")?;
                options.choices.added.push(id.clone());
            }
            "--refuse" => {
                let id = arguments.next().ok_or("--refuse needs an identifier")?;
                options.choices.refused.push(id.clone());
            }
            other => return Err(format!("unknown option {other:?}")),
        }
    }
    Ok(options)
}
