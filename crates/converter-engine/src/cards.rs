//! The graphics cards of this computer that could write a video, and which one does: the most
//! powerful of those whose driver accepts it. What they answer, and why they are asked each time:
//! documentations/recherche-convertisseur.md, "Carte graphique".

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::process::Command;
use std::time::Duration;
use std::{cmp, fs};

use crate::decide::NewImage;
use crate::follow::{self, End, Reports};
use crate::formats::CardFormat;
use crate::tools::{Codecs, Program};
use crate::{Computer, Stop, Tools, arguments};

/// A driver that does not answer for so long is blocked. The usual answer takes 0.2 s.
const PATIENCE: Duration = Duration::from_secs(20);

/// Who made a card: each driver is asked in its own way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Maker {
    Nvidia,
    Amd,
    Intel,
}

/// A graphics card, whether its processor contains it or not. For NVIDIA, all its cards: its
/// driver gives the fastest one that knows the format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub maker: Maker,
    /// Where it is plugged, such as `0000:03:00.0`: unlike the number of its device, it never
    /// changes from one start to another.
    pub address: String,
    /// The name of its device in `/dev/dri`, read at each launch.
    device: Option<String>,
}

/// Which of the two writes the files after editing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Preference {
    /// The card if it can, except for the uses where a better image matters more than the time:
    /// see [`crate::Use`].
    #[default]
    Automatic,
    Processor,
    /// The card for each file that it can write.
    Card,
}

impl Maker {
    /// From the driver of the kernel. Others, such as the free one for NVIDIA, write no video.
    fn of_driver(name: &str) -> Option<Self> {
        match name {
            "nvidia" => Some(Self::Nvidia),
            "amdgpu" | "radeon" => Some(Self::Amd),
            "i915" | "xe" => Some(Self::Intel),
            _ => None,
        }
    }

    pub(crate) fn encoder(self, format: &CardFormat) -> &'static str {
        match self {
            Self::Nvidia => format.nvenc,
            Self::Amd | Self::Intel => format.vaapi,
        }
    }
}

impl Card {
    /// What `ffmpeg` has to be told before the video that it reads.
    pub(crate) fn arguments(&self) -> Vec<String> {
        let device = self.device.iter().flat_map(|device| {
            let device = format!("vaapi=card:/dev/dri/{device}");
            ["-init_hw_device", &device, "-filter_hw_device", "card"].map(str::to_owned)
        });
        device.collect()
    }

    /// How the images are sent to it, after all that the processor does to them.
    pub(crate) fn last_filter(&self, deep: bool) -> String {
        let pixels = if deep { "p010" } else { "nv12" };
        let sent = if self.device.is_some() {
            ",hwupload"
        } else {
            ""
        };
        format!("format={pixels}{sent}")
    }

    /// In AV1, cards of AMD accept any size, but add black lines to what is not made of whole
    /// blocks of 64 × 16 pixels: 1920 × 1080 becomes 1920 × 1082. Nothing says it.
    fn writes_this_size(&self, new: &NewImage) -> bool {
        let whole = new.width.is_multiple_of(64) && new.height.is_multiple_of(16);
        whole || (self.maker, new.encoder) != (Maker::Amd, "av1_vaapi")
    }

    pub(crate) fn prepare(&self, command: &mut Command) {
        if self.maker == Maker::Nvidia {
            // `ffmpeg` takes the first one that knows the format.
            command.env("CUDA_DEVICE_ORDER", "FASTEST_FIRST");
        }
    }
}

/// A card as the system shows it.
struct Found {
    card: Card,
    /// Whether it has its own memory, unlike the one of a processor.
    dedicated: bool,
    /// In bytes, if the system says it.
    memory: u64,
}

/// The cards, and what each driver answered during this launch.
pub(crate) struct Cards<'a> {
    tools: &'a Tools,
    codecs: &'a Codecs,
    preference: Preference,
    /// The most powerful first.
    cards: Vec<Card>,
    /// For what was asked: several videos often need the same.
    answers: BTreeMap<Vec<String>, bool>,
}

impl<'a> Cards<'a> {
    pub fn find(tools: &'a Tools, codecs: &'a Codecs, preference: Preference) -> Self {
        Self {
            tools,
            codecs,
            preference,
            cards: match preference {
                Preference::Processor => Vec::new(),
                _ => find(&tools.computer),
            },
            answers: BTreeMap::new(),
        }
    }

    /// Gives this image to the best card that writes it, if it should be one. `suits` says
    /// whether all its uses are happy with it. Returns whether the user wants a card in vain.
    pub fn take(&mut self, new: &mut NewImage, suits: bool) -> bool {
        let wanted = match self.preference {
            Preference::Processor => false,
            Preference::Automatic => suits,
            Preference::Card => true,
        };
        // Only an encoder of the processor makes a file from two readings.
        if !wanted || new.is_from_two_readings() {
            return false;
        }
        if let Some(format) = &new.format.image.card {
            for card in &self.cards.clone() {
                let encoder = card.maker.encoder(format);
                let by_card = NewImage {
                    encoder,
                    card: Some(card.clone()),
                    ..new.clone()
                };
                let possible = self.codecs.can_write(encoder) && card.writes_this_size(&by_card);
                if possible && self.accepts(card, &by_card) {
                    *new = by_card;
                    return false;
                }
            }
        }
        self.preference == Preference::Card
    }

    /// Asks the driver, by opening its encoder for one image as the conversion will.
    fn accepts(&mut self, card: &Card, new: &NewImage) -> bool {
        let question = question(card, new);
        if let Some(answer) = self.answers.get(&question) {
            return *answer;
        }
        let answer = ask(card, &question, self.tools);
        self.answers.insert(question, answer);
        answer
    }
}

/// The arguments of `ffmpeg`.
fn question(card: &Card, new: &NewImage) -> Vec<String> {
    let source = format!("color=size={}x{}", new.width, new.height);
    let filter = card.last_filter(new.format.image.deep);
    let mut words = card.arguments();
    let mut add = |more: &[&str]| words.extend(more.iter().map(|word| (*word).to_owned()));
    add(&["-f", "lavfi", "-i", &source, "-frames:v", "1"]);
    for word in arguments::encoder(new, 1) {
        add(&[&word]);
    }
    add(&["-vf", &filter, "-f", "null", "-"]);
    words
}

fn ask(card: &Card, question: &[String], tools: &Tools) -> bool {
    let mut command = tools.command(Program::Ffmpeg);
    card.prepare(&mut command);
    command.args(["-v", "error", "-nostdin", "-nostats"]);
    command.args(["-progress", "pipe:1"]).args(question);
    let mut ignore = |_| ();
    let end = follow::run(
        &mut command,
        |_| (),
        Path::new("/dev/null"),
        tools.patience.min(PATIENCE),
        &Stop::default(),
        &mut Reports::new(Duration::from_secs(1), &mut ignore),
        // Its reason interests nobody: the processor does it.
        |mut errors| drop(io::copy(&mut errors, &mut io::sink())),
    );
    matches!(end, Ok(End::Exited { status, .. }) if status.success())
}

/// From the most powerful to the least.
fn find(computer: &Computer) -> Vec<Card> {
    let folder = computer.path("sys/bus/pci/devices");
    let devices = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<_> = devices
        .filter_map(|device| read(computer, &device.path()))
        .collect();
    found.sort_by(|a, b| {
        let power = |found: &Found| {
            (
                found.dedicated,
                cmp::Reverse(found.card.maker),
                found.memory,
            )
        };
        let address = |found: &Found| found.card.address.clone();
        power(b)
            .cmp(&power(a))
            .then_with(|| address(a).cmp(&address(b)))
    });
    found.dedup_by(|a, b| (a.card.maker, b.card.maker) == (Maker::Nvidia, Maker::Nvidia));
    found.into_iter().map(|found| found.card).collect()
}

/// None if it is not a graphics card, or if its driver writes no video.
fn read(computer: &Computer, folder: &Path) -> Option<Found> {
    let about = fs::read_to_string(folder.join("uevent")).ok()?;
    let value = |name: &str| about.lines().find_map(|line| line.strip_prefix(name));
    // "3" is a screen controller, whatever it is exactly.
    let class = value("PCI_CLASS=").filter(|class| class.len() == 5 && class.starts_with('3'));
    class?;
    let maker = Maker::of_driver(value("DRIVER=")?)?;
    let address = folder.file_name()?.to_str()?.to_owned();
    let exists = |device: &String| computer.path("dev/dri").join(device).exists();
    let names = fs::read_dir(folder.join("drm")).into_iter().flatten();
    let mut names = names
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok());
    let device = names.find(|name| name.starts_with("renderD") && exists(name));
    if maker != Maker::Nvidia && device.is_none() {
        // As in a container that was not given the card.
        return None;
    }
    let memory = fs::read_to_string(folder.join("mem_info_vram_total"));
    let memory = memory.ok().and_then(|bytes| bytes.trim().parse().ok());
    Some(Found {
        dedicated: match maker {
            Maker::Nvidia => true,
            // Only such a card says who made its memory.
            Maker::Amd => folder.join("mem_info_vram_vendor").exists(),
            // The one of a processor is always there.
            Maker::Intel => address != "0000:00:02.0",
        },
        memory: memory.unwrap_or(0),
        card: Card {
            device: device.filter(|_| maker != Maker::Nvidia),
            maker,
            address,
        },
    })
}
