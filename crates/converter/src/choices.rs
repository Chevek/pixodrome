//! Lists the formats and the uses, and what each one is for. Which of them can be made here
//! comes from the engine; which devices read them, from
//! documentations/recherche-convertisseur.md, "Formats proposés": only what a source confirms.

use std::io::{self, Write};

use pixodrome_converter_engine::{Choice, Choices, Refusal, Tools, choices};
use serde_json::{Value, json};

use crate::{Exit, json, text};

/// `all` also shows what this `ffmpeg` cannot make, and why.
pub fn show(
    all: bool,
    json: bool,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Exit> {
    let found = Tools::find().and_then(|tools| choices(&tools));
    match (&found, json) {
        (Ok(choices), true) => writeln!(output, "{}", for_a_program(choices))?,
        (Ok(choices), false) => write!(output, "{}", for_a_person(choices, all))?,
        (Err(refusal), true) => writeln!(output, "{}", json::refused(refusal))?,
        (Err(refusal), false) => {
            let why = text::refusal("".as_ref(), &[], refusal);
            write!(errors, "{why}{}", text::advice(refusal))?;
        }
    }
    Ok(match found {
        Ok(_) => Exit::Success,
        Err(_) => Exit::NothingConverted,
    })
}

/// What each one is for. Before and after editing, a format of the same name can differ.
fn purpose(code: &str, before_editing: bool) -> &'static str {
    match (code, before_editing) {
        ("dnxhr-hq", _) => "smooth to edit, in high quality. HQX for a video of more than 8 bits",
        ("dnxhr-sq", _) => "the same as --lighter: smaller, with a little less quality",
        ("prores-422-hq", _) => "to exchange with a Mac",
        ("prores-4444", _) => "to keep transparency",
        ("cineform", _) => "another editing format, for a width that is a multiple of 16",
        ("ffv1", _) => "no loss at all, in huge files",
        ("apv", _) => "the most recent editing format",
        ("av1", true) => "small files in high quality, but less smooth to edit",

        ("share-anywhere", _) => "almost everything plays it",
        ("youtube", _) => "the size of the original, in high quality",
        ("tiktok-instagram", _) => "1080p at most",
        ("whatsapp", _) => "720p at most",
        ("discord", _) => "1080p at most",
        ("tv", _) => "a USB drive for a television, 4K at most",
        ("website", _) => "every recent browser plays it, 1080p at most",
        ("copy", _) => "to keep: high quality, HDR, every sound, and when and where it was filmed",

        ("h264", _) => "almost everything, 1080p at most",
        ("h264-simple", _) => "phones and small devices from about 2010, 720p at most",
        ("h265", _) => {
            "4K televisions since about 2015, iPhones since iOS 11, Android since 5.0. \
             Windows needs an extension"
        }
        ("h265-10-bit", _) => {
            "the same with finer colors and HDR: 4K televisions and recent iPhones. \
             Not every Android phone"
        }
        ("vp9", _) => "browsers, Android, iPhones since iOS 17.4. Not for a television",
        ("av1", false) => {
            "Samsung and LG 4K televisions and graphics cards since about 2020, iPhones since \
             the 15 Pro. Not every recent device"
        }
        ("h266", _) => "almost no device yet: to try it",
        ("mpeg2", _) => {
            "DVD players with a USB port, some perhaps without the sound, and most televisions, \
             720 × 576 at most. It does not make a DVD"
        }
        ("xvid", _) => {
            "\"DivX\" players of the 2000s, Samsung and LG televisions, 720 × 576 at most"
        }
        _ => "",
    }
}

fn for_a_person(choices: &Choices, all: bool) -> String {
    let parts = [
        (
            "Before editing, formats that DaVinci Resolve reads:\n\
             pixodrome-converter before-editing --format FORMAT VIDEO...",
            &choices.before_editing,
            true,
        ),
        (
            "After editing, by use:\npixodrome-converter after-editing --for USE,... VIDEO...",
            &choices.uses,
            false,
        ),
        (
            "After editing, other formats, for some devices:\n\
             pixodrome-converter after-editing --format FORMAT,... VIDEO...",
            &choices.other_formats,
            false,
        ),
    ];
    let mut text = String::new();
    let mut missing = 0;
    for (title, list, before_editing) in parts {
        text += &format!("{title}\n\n");
        for (number, choice) in list.iter().enumerate() {
            if choice.refusal.is_some() {
                missing += 1;
                if !all {
                    continue;
                }
            }
            // Only where nothing has to be chosen.
            let usual = number == 0 && !std::ptr::eq(list, &choices.other_formats);
            text += &line(choice, before_editing, usual);
        }
        text += "\n";
    }
    text += "Some files conform to what a maker announces, and still fail on its device.\n";
    if missing > 0 && !all {
        text += &format!(
            "Not shown, as this ffmpeg cannot make them: {missing}. To see them and why:\n\
             pixodrome-converter list --all\n"
        );
    } else if let Some(advice) = refusals(choices)
        .map(text::advice)
        .find(|advice| !advice.is_empty())
    {
        text += &format!("\n{advice}");
    }
    text
}

fn refusals(choices: &Choices) -> impl Iterator<Item = &Refusal> {
    let lists = [
        &choices.before_editing,
        &choices.uses,
        &choices.other_formats,
    ];
    let all = lists.into_iter().flatten();
    all.filter_map(|choice| choice.refusal.as_ref())
}

/// The code in a column, then the rest, on as many lines as needed.
fn line(choice: &Choice, before_editing: bool, usual: bool) -> String {
    let mut words = format!("{} (.{})", choice.name, choice.container.extension());
    if usual {
        words += ", without any choice";
    }
    words += &format!(": {}.", purpose(choice.code, before_editing));
    if choice.very_slow {
        words += " Very slow to make.";
    }
    if let Some(Refusal::CannotWrite { encoder, .. }) = &choice.refusal {
        words += &format!(
            " Not available: this ffmpeg cannot write {}.",
            text::codec(encoder)
        );
    }
    let mut text = format!("  {:<17}", choice.code);
    let mut width = text.chars().count();
    for (number, word) in words.split(' ').enumerate() {
        let length = word.chars().count();
        if number > 0 && width + 1 + length > 80 {
            text += &format!("\n{:19}", "");
            width = 19;
        } else if number > 0 {
            text += " ";
            width += 1;
        }
        text += word;
        width += length;
    }
    text + "\n"
}

fn for_a_program(choices: &Choices) -> Value {
    let list = |choices: &[Choice], before_editing: bool| -> Value {
        let about = choices.iter().map(|choice| {
            let mut about = json!({
                "code": choice.code,
                "name": choice.name,
                "purpose": purpose(choice.code, before_editing),
                "extension": choice.container.extension(),
                "very_slow": choice.very_slow,
                "available": choice.refusal.is_none(),
            });
            if let Some(refusal) = &choice.refusal {
                about["reason"] = json::reason(refusal);
            }
            about
        });
        about.collect()
    };
    json!({
        "event": "choices",
        "format": json::FORMAT,
        "before_editing": list(&choices.before_editing, true),
        "uses": list(&choices.uses, false),
        "other_formats": list(&choices.other_formats, false),
    })
}
