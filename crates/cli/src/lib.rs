//! The Pixodrome command: it only displays the plan of the engine, in English.
//! Every rule belongs to the engine.

mod text;

use std::io::{self, Write};

use pixodrome_engine::{ChoiceError, Choices, Machine, analyse, compute_plan, load_catalogue};

const INSTALLED_CATALOGUE: &str = "/usr/share/pixodrome/modifications.toml";

const USAGE: &str = "\
Usage: pixodrome-cli plan [--add ID]... [--refuse ID]... [--commands] [--catalogue FILE]

Shows what Pixodrome would do on this machine, and why. Changes nothing.

  --add ID          add this modification, with all it needs
  --refuse ID       leave out this modification, and those that need it
  --commands        also show the exact commands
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
    let mut analysis = match analyse(machine) {
        Ok(analysis) => analysis,
        Err(refusal) => {
            writeln!(
                errors,
                "No plan for this machine: {}.",
                text::refusal(&refusal)
            )?;
            return Ok(Exit::UnsupportedMachine);
        }
    };
    let path = &options.catalogue;
    let source = match machine.read_file(path) {
        Ok(source) => source,
        Err(error) => {
            writeln!(errors, "Cannot read the catalogue {path}: {error}")?;
            return Ok(Exit::InvalidCatalogue);
        }
    };
    let catalogue = match load_catalogue(&source) {
        Ok(catalogue) => catalogue,
        Err(error) => {
            writeln!(errors, "The catalogue {path} is invalid: {error}")?;
            return Ok(Exit::InvalidCatalogue);
        }
    };
    analysis.check_states(machine, &catalogue);
    let plan = match compute_plan(&catalogue, &analysis, &options.choices) {
        Ok(plan) => plan,
        Err(error) => {
            writeln!(
                errors,
                "No plan for these choices: {}.",
                text::choice_error(&error)
            )?;
            return Ok(match error {
                ChoiceError::Unknown { .. } | ChoiceError::EssentialRefused { .. } => {
                    Exit::WrongUsage
                }
                ChoiceError::AddedAndRefused { .. }
                | ChoiceError::PrerequisiteRefused { .. }
                | ChoiceError::Incompatible { .. } => Exit::IncompatibleChoices,
            });
        }
    };
    text::write_plan(output, &analysis, &plan, options.commands)?;
    Ok(Exit::Success)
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
        catalogue: INSTALLED_CATALOGUE.into(),
        choices: Choices::default(),
    };
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--commands" => options.commands = true,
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
