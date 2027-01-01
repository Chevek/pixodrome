//! Whether a graphics card really writes an image: it writes one second of it, which is read
//! again and compared. A driver can announce what it does not do, or write a wrong image and say
//! nothing: one of AMD adds lines to some sizes in AV1. Hence a trial for each size.
//! Measures: documentations/recherche-convertisseur.md, "Carte graphique".
//!
//! The answers are kept between two launches, until a card, a driver, the kernel or `ffmpeg`
//! changes.

use std::collections::{BTreeMap, BTreeSet};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{env, fs, io};

use rustix::fs::{MemfdFlags, memfd_create};
use serde::{Deserialize, Serialize};

use crate::decide::NewImage;
use crate::describe::describe;
use crate::follow::{self, End, Reports};
use crate::quality::{Goal, Level};
use crate::tools::{Program, Tools, file_argument};
use crate::{Stop, arguments};

/// How many images the card writes, in one second.
const IMAGES: usize = 30;

/// How close each image must be to what was asked, from 0 to 1, for its light and for each of its
/// colours. A right one is over 0.97, and one that is late, moved or without its colours, under
/// 0.95.
const CLOSE: f64 = 0.95;

/// A card that does nothing for so long is blocked. Even a slow one starts in less than a second.
const PATIENCE: Duration = Duration::from_secs(20);

/// How long a failure is believed, in seconds: it can come from a moment when the card was busy.
const FAILURE_LASTS: u64 = 24 * 3600;

/// Where the drivers that write a video are, except that of NVIDIA.
const DRIVERS: [&str; 3] = [
    "usr/lib64/dri",
    "usr/lib64/dri-freeworld",
    "usr/lib64/dri-nonfree",
];

/// What is kept between two launches.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Known {
    /// All that the answers depend on: see [`state`].
    state: String,
    /// For each thing to write, when it failed, in seconds since 1970. None if it is right.
    answers: BTreeMap<String, Option<u64>>,
}

pub(crate) struct Trials<'a> {
    tools: &'a Tools,
    known: Known,
    /// Those of this launch are never done twice.
    fresh: BTreeSet<String>,
    /// Whether the user insists: what failed before is tried again.
    insist: bool,
}

impl<'a> Trials<'a> {
    pub fn open(tools: &'a Tools, models: Vec<&str>, insist: bool) -> Self {
        let state = match models.is_empty() {
            // Nothing will be tried.
            true => String::new(),
            false => state(tools, &models),
        };
        let known = tools.answers_of_cards.as_ref();
        let known = known.and_then(|file| fs::read(file).ok());
        let known = known.and_then(|text| serde_json::from_slice::<Known>(&text).ok());
        let known = known.filter(|known| known.state == state);
        Self {
            tools,
            known: known.unwrap_or_else(|| Known {
                state,
                ..Known::default()
            }),
            fresh: BTreeSet::new(),
            insist,
        }
    }

    /// Whether the card of this image writes it. Takes about a second if it is not known yet.
    pub fn passes(&mut self, new: &NewImage) -> bool {
        let card = new.card.as_ref().map_or("", |card| &card.address);
        let (width, height, encoder) = (new.width, new.height, new.encoder);
        let (deep, options) = (new.format.image.deep, new.options.join(" "));
        let what = format!("{card} {encoder} {width}x{height} deep={deep} {options}");
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |now| now.as_secs());
        if let Some(answer) = self.known.answers.get(&what)
            && (self.fresh.contains(&what) || is_believed(*answer, now, self.insist))
        {
            return answer.is_none();
        }
        let right = try_it(new, self.tools).is_some();
        let answer = (!right).then_some(now);
        self.known.answers.insert(what.clone(), answer);
        self.fresh.insert(what);
        // Without it, the next launch tries again.
        let _ = self.save();
        right
    }

    fn save(&self) -> io::Result<()> {
        let Some(file) = &self.tools.answers_of_cards else {
            return Ok(());
        };
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        // Whole at any time, even for another converter.
        let unfinished = file.with_extension(std::process::id().to_string());
        fs::write(&unfinished, serde_json::to_vec(&self.known)?)?;
        fs::rename(&unfinished, file)
    }
}

fn is_believed(failed: Option<u64>, now: u64, insist: bool) -> bool {
    match failed {
        None => true,
        Some(when) => !insist && (when..when + FAILURE_LASTS).contains(&now),
    }
}

/// A card failed during a conversion: whatever was known of it, the next launch tries again.
pub(crate) fn forget(tools: &Tools) {
    if let Some(file) = &tools.answers_of_cards {
        let _ = fs::remove_file(file);
    }
}

/// Where they are kept, in the folder for what can be made again.
pub(crate) fn place() -> Option<PathBuf> {
    let absolute = |name| {
        let folder = env::var_os(name).map(PathBuf::from);
        folder.filter(|folder| folder.is_absolute())
    };
    let folder = absolute("XDG_CACHE_HOME").or_else(|| Some(absolute("HOME")?.join(".cache")))?;
    Some(folder.join("pixodrome-converter/cards.json"))
}

/// The cards, the kernel, the drivers and `ffmpeg`. A file is known by its size and by when it
/// was installed: two builds of the same version can differ, as those of Fedora and of Terra.
fn state(tools: &Tools, models: &[&str]) -> String {
    let path = |file| tools.computer.path(file);
    let read = |file| fs::read_to_string(path(file)).unwrap_or_default();
    let mut parts: Vec<_> = models.iter().map(|model| (*model).to_owned()).collect();
    for file in ["proc/sys/kernel/osrelease", "sys/module/nvidia/version"] {
        parts.push(read(file).trim().to_owned());
    }
    for name in ["LIBVA_DRIVER_NAME", "LIBVA_DRIVERS_PATH"] {
        parts.push(env::var(name).unwrap_or_default());
    }
    let mut files = vec![
        tools.ffmpeg().to_owned(),
        path("usr/lib64/libnvidia-encode.so.1"),
    ];
    for folder in DRIVERS {
        let entries = fs::read_dir(path(folder)).into_iter().flatten().flatten();
        let drivers = entries.map(|entry| entry.path());
        files.extend(drivers.filter(|file| file.to_string_lossy().ends_with("_drv_video.so")));
    }
    files.sort();
    for file in files {
        // What a link leads to.
        if let Ok(about) = file.metadata() {
            let (size, seconds, rest) = (about.len(), about.ctime(), about.ctime_nsec());
            parts.push(format!("{} {size} {seconds}.{rest}", file.display()));
        }
    }
    parts.join("\n")
}

/// None if anything is not as asked.
fn try_it(new: &NewImage, tools: &Tools) -> Option<()> {
    let (width, height, deep) = (new.width, new.height, new.format.image.deep);
    let source = format!("testsrc2=size={width}x{height}:rate={IMAGES}:duration=1");
    // In memory: nothing is left of it, even if this program is killed.
    let memory = memfd_create("pixodrome-converter", MemfdFlags::CLOEXEC).ok()?;
    let file = path_of(&memory);
    write(new, &source, &file, tools)?;

    let written = describe(&file, tools).ok()?.image;
    let right = written.codec == new.format.image.card.as_ref()?.codec
        && (written.width, written.height) == (width, height)
        && written.bits == if deep { 10 } else { 8 }
        && written.is_hdr() == deep;
    (right && is_the_same(&file, &source, deep, tools)?).then_some(())
}

fn path_of(memory: &OwnedFd) -> PathBuf {
    let (process, number) = (std::process::id(), memory.as_raw_fd());
    format!("/proc/{process}/fd/{number}").into()
}

/// As the real conversion, with the usual quality whatever the limit of the file is.
fn write(new: &NewImage, source: &str, file: &Path, tools: &Tools) -> Option<()> {
    let card = new.card.as_ref()?;
    // Enough bits for what is drawn, even in a small image.
    let pixels = (new.width * new.height).max(1920 * 1080);
    let usual = NewImage {
        goal: Some(Goal::level(Level::Good, Some(20), pixels)),
        ..new.clone()
    };
    let mut command = tools.command(Program::Ffmpeg);
    card.prepare(&mut command);
    command.args(["-v", "error", "-nostdin", "-nostats", "-y"]);
    command.args(["-progress", "pipe:1"]);
    command.args(card.arguments());
    command.args(["-f", "lavfi", "-i", source]);
    command.args(arguments::encoder(&usual, 1));
    let mut filters = card.last_filter(new.format.image.deep);
    if new.format.image.deep {
        // It has to keep what says that the image is in HDR.
        let hdr = "setparams=colorspace=bt2020nc:color_primaries=bt2020:color_trc=smpte2084";
        filters = format!("{hdr},{filters}");
    }
    command.args(["-vf", &filters]);
    command.args(["-f", new.format.container.name()]);
    command.arg(file_argument(file));
    let (mut ignore, free) = (|_| (), tools.computer.free_memory());
    let mut reports = Reports::new(Duration::from_secs(1), &mut ignore);
    let started = |ffmpeg: &Child| tools.protection.cover(ffmpeg, free);
    let patience = tools.patience.min(PATIENCE);
    let silent = |mut errors| drop(io::copy(&mut errors, &mut io::sink()));
    let end = follow::run(
        &mut command,
        started,
        file,
        patience,
        &Stop::default(),
        &mut reports,
        silent,
    );
    matches!(end, Ok(End::Exited { status, .. }) if status.success()).then_some(())
}

/// Whether each image of the file is the one that was drawn.
fn is_the_same(file: &Path, source: &str, deep: bool, tools: &Tools) -> Option<bool> {
    let pixels = if deep { "yuv420p10le" } else { "yuv420p" };
    let compare = format!(
        "[0:v]format={pixels}[a];[1:v]format={pixels}[b];[a][b]ssim=stats_file=-:eof_action=endall"
    );
    let answer = tools
        .command(Program::Ffmpeg)
        .args(["-v", "error", "-nostdin", "-nostats", "-i"])
        .arg(file_argument(file))
        .args(["-f", "lavfi", "-i", source, "-lavfi", &compare])
        .args(["-f", "null", "-"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&answer.stdout);
    let images: Vec<_> = text.lines().filter(|line| line.contains("Y:")).collect();
    Some(answer.status.success() && images.len() == IMAGES && images.iter().all(|i| is_close(i)))
}

/// From a line such as `n:1 Y:0.998442 U:0.995713 V:0.997499 All:0.997000 (25.2)`.
fn is_close(image: &str) -> bool {
    let values = |name| image.split(' ').find_map(|word| word.strip_prefix(name));
    let values = ["Y:", "U:", "V:"].map(|name| values(name)?.parse::<f64>().ok());
    values
        .iter()
        .all(|value| value.is_some_and(|value| value >= CLOSE))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole command cannot wait for a day.
    #[test]
    fn a_failure_is_forgotten_after_a_day_or_if_the_user_insists() {
        let (noon, day) = (1_000_000, FAILURE_LASTS);
        assert!(is_believed(Some(noon), noon + day - 1, false));
        assert!(!is_believed(Some(noon), noon + day, false));
        assert!(!is_believed(Some(noon), noon + 1, true));
        // The clock was wrong then.
        assert!(!is_believed(Some(noon), noon - 1, false));
        assert!(is_believed(None, noon + 10 * day, true));
    }
}
