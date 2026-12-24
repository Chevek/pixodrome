//! The Pixodrome command: it only displays the plan of the engine, in English.
//! Every rule belongs to the engine.

mod json;
mod text;

use std::io::{self, Write};

use pixodrome_engine::{
    CatalogueError, ChoiceError, Choices, Machine, Refusal, analyse, compute_plan, load_catalogue,
};

const INSTALLED_CATALOGUE: &str = "/usr/share/pixodrome/modifications.toml";

const USAGE: &str = "\
Usage: pixodrome-cli plan [--add ID]... [--refuse ID]... [--commands] [--json] [--catalogue FILE]

Shows what Pixodrome would do on this machine, and why. Changes nothing.

  --add ID          add this modification, with all it needs
  --refuse ID       leave out this modification, and those that need it, or
                    leave this leftover in place
  --commands        also show the exact commands
  --json            write the whole plan in JSON, commands included
  --catalogue FILE  read this catalogue instead of the installed one
";

/// The exit codes of the command. 1 is left to unexpected failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Success = 0,
    WrongUsage = 2,
    UnsupportedMachine = 3,
    IncompatibleChoices = 4,
    InvalidCatalogue = 5,
}

struct Options {
    commands: bool,
    json: bool,
    catalogue: String,
    choices: Choices,
}

/// Runs the command. Fails only if the output cannot be written.
pub fn run(
    arguments: &[String],
    machine: &dyn Machine,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Exit> {
    if arguments.iter().any(|a| a == "--help" || a == "-h") {
        write!(output, "{USAGE}")?;
        return Ok(Exit::Success);
    }
    let options = match parse(arguments) {
        Ok(options) => options,
        Err(message) => {
            write!(errors, "pixodrome-cli: {message}\n\n{USAGE}")?;
            return Ok(Exit::WrongUsage);
        }
    };
    match show_plan(&options, machine, output) {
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
        text::write_plan(output, &analysis, &plan, options.commands)
    })
}

fn parse(arguments: &[String]) -> Result<Options, String> {
    let mut arguments = arguments.iter();
    match arguments.next().map(String::as_str) {
        Some("plan") => {}
        Some(other) => return Err(format!("unknown command {other:?}")),
        None => return Err("a command is needed".into()),
    }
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
