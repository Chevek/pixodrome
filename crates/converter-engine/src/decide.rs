//! Which files to make from a video, and what prevents it. Nothing is written.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rustix::fs::{Access, access};

use crate::before_editing::{self, ImageReason, KeptSound, Quality};
use crate::cards::{Card, Cards, Preference};
use crate::describe::{Container, Sound};
use crate::files::{Name, folder_of};
use crate::formats::{ImageSize, dnxhr_bytes};
use crate::quality::{Goal, Level};
use crate::size_limit::SMALLEST_LIMIT;
use crate::tools::Codecs;
use crate::uses::{Limit, Use};
use crate::{Format, Rate, Refusal, Video, after_editing, encoder, readings, resolve};

/// What the user wants to do with a video.
#[derive(Debug, Clone)]
pub enum Wanted {
    /// A file that DaVinci Resolve reads.
    BeforeEditing(Quality),
    /// The same in this format, one of [`crate::formats::BEFORE_EDITING`], even if DaVinci
    /// Resolve already reads the video.
    BeforeEditingIn(&'static Format),
    /// A file for each use: at least one, such as [`crate::uses::DEFAULT`]. Those of
    /// [`crate::other_formats`] too.
    AfterEditing(Vec<&'static Use>),
}

#[derive(Debug, Clone)]
pub struct Request<'a> {
    pub wanted: Wanted,
    /// After editing, the limits that the user changes, in bytes.
    pub limits: &'a [(&'static Use, u64)],
    /// After editing, to read the video twice for each file whose limit takes bits away: its
    /// busiest moments look better, but it takes longer.
    pub read_twice: bool,
    /// After editing, who converts the image. Two readings always need the processor.
    pub preference: Preference,
    /// Where the new files go: beside the original without one.
    pub folder: Option<&'a Path>,
}

/// What no video can change: the user has to ask something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrongRequest {
    /// Only the processor reads a video twice.
    TwoReadingsByCard,
    /// Under this many bytes, a limit leaves nothing to a video.
    LimitTooSmall { least: u64 },
}

impl Request<'_> {
    /// To call before [`crate::prepare`], and as soon as the user chooses.
    pub fn check(&self) -> Result<(), WrongRequest> {
        if self.read_twice && self.preference == Preference::Card {
            return Err(WrongRequest::TwoReadingsByCard);
        }
        let least = SMALLEST_LIMIT;
        match self.limits.iter().any(|(_, bytes)| *bytes < least) {
            true => Err(WrongRequest::LimitTooSmall { least }),
            false => Ok(()),
        }
    }
}

#[derive(Debug)]
pub struct Decision {
    /// Empty if the video is already as wanted, or if each use is refused.
    pub outputs: Vec<Output>,
    /// They do not prevent the others.
    pub refused: Vec<RefusedUses>,
    /// The sounds that nothing here can read: no new file has them.
    pub left_out: Vec<Sound>,
}

/// Uses for which no file can be made from a video.
#[derive(Debug)]
pub struct RefusedUses {
    pub uses: Vec<&'static Use>,
    pub refusal: Refusal,
}

/// A file to make.
#[derive(Debug, Clone)]
pub struct Output {
    /// What it is for, after editing: several uses if they need the same. Empty before editing.
    pub uses: Vec<&'static Use>,
    /// None if the image is copied as it is.
    pub image: Option<NewImage>,
    /// In the order of the video.
    pub sounds: Vec<KeptSound>,
    /// How long the video could be for a good image, if a limit makes this one bad.
    pub good_up_to: Option<Duration>,
    /// Those that could be read, but that its uses do not take.
    pub other_sounds: Vec<Sound>,
    pub file: PathBuf,
    /// Estimated, in bytes.
    pub size: u64,
    /// Whether the user wants a graphics card, but none here writes this: the processor does.
    pub lacks_card: bool,
    /// The size with the other [`Quality`]. None if it would change nothing.
    pub other_size: Option<u64>,
    /// The file is never over them: those of its uses that have one.
    pub limits: Vec<(&'static Use, Limit)>,
    pub(crate) container: Container,
    pub(crate) name: Name,
}

/// What a file contains. Two uses that have the same need only one file.
#[derive(Debug, PartialEq)]
pub(crate) struct Recipe {
    pub image: Option<NewImage>,
    pub sounds: Vec<KeptSound>,
    pub container: Container,
    /// See [`Output::good_up_to`].
    pub good_up_to: Option<Duration>,
    /// Whether a limit takes bits away from the image.
    pub limited: bool,
}

/// What the image is converted to.
#[derive(Debug, Clone, PartialEq)]
pub struct NewImage {
    pub format: &'static Format,
    /// Why it cannot be copied. None after editing, where it never is.
    pub reason: Option<ImageReason>,
    /// Once it is upright.
    pub width: u64,
    pub height: u64,
    pub per_second: Rate,
    /// Whether it was in HDR, and is not any more.
    pub loses_hdr: bool,
    /// Whether what was behind it could be seen, and cannot any more.
    pub loses_transparency: bool,
    /// As `ffmpeg` names it, such as `libx264`.
    pub encoder: &'static str,
    /// The graphics card that writes it. None if the processor does.
    pub card: Option<Card>,
    /// None if the format says it.
    pub(crate) goal: Option<Goal>,
    /// How its pixels are stored, if the format leaves the choice.
    pub(crate) pixels: Option<String>,
    /// Other arguments of `ffmpeg`.
    pub(crate) options: &'static [&'static str],
}

impl NewImage {
    /// As the original, in another format.
    pub(crate) fn before_editing(
        video: &Video,
        format: &'static Format,
        reason: ImageReason,
    ) -> Self {
        let (width, height) = video.image.upright();
        Self {
            format,
            reason: Some(reason),
            width,
            height,
            per_second: video.image.per_second,
            loses_hdr: false,
            loses_transparency: video.image.transparent && !format.image.transparent,
            encoder: format.image.encoder,
            card: None,
            pixels: match format.image.size {
                ImageSize::Lossless { .. } => resolve::ffv1_pixels(&video.image.pixels),
                _ => None,
            },
            goal: (format.image.size == ImageSize::Varies)
                .then(|| Goal::level(Level::High, None, width * height)),
            options: &[],
        }
    }

    /// Estimated, in bytes.
    pub(crate) fn bytes(&self, video: &Video) -> u64 {
        let seconds = video.duration.as_secs_f64();
        let bytes = |bits_per_pixel: f64| {
            (bits_per_pixel * self.pixels_per_second() * seconds / 8.0) as u64
        };
        match (&self.format.image.size, self.goal) {
            (
                ImageSize::Dnxhr {
                    bytes_for_255_blocks,
                },
                _,
            ) => dnxhr_bytes(*bytes_for_255_blocks, &video.image, seconds),
            (
                ImageSize::Around {
                    hundredths_per_pixel,
                },
                _,
            ) => bytes(*hundredths_per_pixel as f64 / 100.0),
            (ImageSize::Lossless { percent }, _) => {
                bytes(video.image.bits_per_pixel * *percent as f64 / 100.0)
            }
            (ImageSize::Varies, Some(goal)) => {
                goal.bytes(self.encoder, self.pixels_per_second(), seconds)
            }
            (ImageSize::Varies, None) => 0,
        }
    }

    /// Whether a usual computer needs many times longer to make it than to play it.
    pub fn is_very_slow(&self) -> bool {
        encoder::is_very_slow(self.encoder)
    }

    pub(crate) fn is_from_two_readings(&self) -> bool {
        matches!(self.goal, Some(Goal::TwoReadings { .. }))
    }

    pub(crate) fn pixels_per_second(&self) -> f64 {
        self.width as f64 * self.height as f64 * self.per_second.per_second()
    }
}

impl Output {
    /// Whether the size is only a rough estimate, as it depends on what the video shows.
    pub fn size_varies(&self) -> bool {
        let image = self.image.as_ref();
        image.is_some_and(|new| !matches!(new.format.image.size, ImageSize::Dnxhr { .. }))
    }

    /// Whether the file says all that the video says of itself, such as when and where it was
    /// filmed. Never for a file to share.
    pub fn keeps_details(&self) -> bool {
        self.uses.iter().all(|one| one.keeps_details)
    }

    /// In bytes: a file for several uses respects the limit of each. None without a limit.
    pub fn smallest_limit(&self) -> Option<u64> {
        self.limits.iter().map(|(_, limit)| limit.bytes).min()
    }

    /// Whether a graphics card converts the image.
    pub fn is_by_card(&self) -> bool {
        self.image.as_ref().is_some_and(|new| new.card.is_some())
    }

    /// The same file without the graphics card. None if it does not need one.
    pub(crate) fn by_processor(&self) -> Option<Self> {
        let mut same = self.clone();
        let image = same.image.as_mut()?;
        image.card.take()?;
        image.encoder = image.format.image.encoder;
        Some(same)
    }

    /// Whether the image is smaller than that of the video.
    pub fn is_reduced(&self, video: &Video) -> bool {
        let (width, height) = video.image.upright();
        // One pixel less only makes an even number.
        let image = self.image.as_ref();
        image.is_some_and(|new| new.width + 1 < width || new.height + 1 < height)
    }

    fn new(video: &Video, recipe: Recipe, size: u64, purpose: &str, folder: &Path) -> Self {
        let extension = recipe.container.extension();
        let name = Name::new(&video.path, folder, purpose, extension);
        Self {
            uses: Vec::new(),
            image: recipe.image,
            sounds: recipe.sounds,
            good_up_to: recipe.good_up_to,
            other_sounds: Vec::new(),
            file: name.available(&BTreeSet::new()),
            size,
            lacks_card: false,
            other_size: None,
            limits: Vec::new(),
            container: recipe.container,
            name,
        }
    }
}

impl RefusedUses {
    /// Once for all the uses that have the same reason.
    pub(crate) fn add(list: &mut Vec<Self>, uses: &[&'static Use], refusal: Refusal) {
        match list.iter_mut().find(|known| known.refusal == refusal) {
            Some(known) => known.uses.extend(uses),
            None => list.push(Self {
                uses: uses.to_vec(),
                refusal,
            }),
        }
    }
}

/// For one video. [`crate::prepare`] decides what depends on the others: whether there is
/// enough space, and another name if one of them already has this one.
pub(crate) fn decide(
    video: &Video,
    request: &Request,
    codecs: &Codecs,
    cards: &mut Cards,
) -> Result<Decision, Refusal> {
    let folder = request.folder.unwrap_or_else(|| folder_of(&video.path));
    match &request.wanted {
        Wanted::BeforeEditing(quality) => before(video, *quality, None, folder, codecs),
        Wanted::BeforeEditingIn(format) => {
            before(video, Quality::High, Some(*format), folder, codecs)
        }
        Wanted::AfterEditing(uses) => after(video, uses, request, folder, codecs, cards),
    }
}

fn before(
    video: &Video,
    quality: Quality,
    chosen: Option<&'static Format>,
    folder: &Path,
    codecs: &Codecs,
) -> Result<Decision, Refusal> {
    let plan = before_editing::plan(video, quality, chosen, codecs)?;
    let mut outputs = Vec::new();
    if !plan.already_read {
        check_folder(folder)?;
        let size = before_editing::size(video, &plan);
        let other_size = match chosen {
            Some(_) => None,
            None => before_editing::other_size(video, &plan, quality),
        };
        let recipe = Recipe {
            image: plan.image,
            sounds: plan.sounds,
            container: plan.container,
            good_up_to: None,
            limited: false,
        };
        outputs.push(Output {
            other_size,
            ..Output::new(video, recipe, size, "DaVinci Resolve", folder)
        });
    }
    Ok(Decision {
        outputs,
        refused: Vec::new(),
        left_out: plan.left_out,
    })
}

fn after(
    video: &Video,
    uses: &[&'static Use],
    request: &Request,
    folder: &Path,
    codecs: &Codecs,
    cards: &mut Cards,
) -> Result<Decision, Refusal> {
    let limits = request.limits;
    let plan = after_editing::plan(video, uses, limits, codecs)?;
    check_folder(folder)?;
    let files = plan.files.into_iter().map(|(uses, mut recipe)| {
        if request.read_twice {
            readings::ask(&mut recipe);
        }
        let by_card = uses.iter().all(|usage| usage.by_card);
        let image = recipe.image.as_mut();
        let lacks_card = image.is_some_and(|new| cards.take(new, by_card));
        let names: Vec<_> = uses.iter().map(|usage| usage.name).collect();
        let other_sounds = after_editing::other_sounds(&recipe, video, &plan.left_out);
        let size = after_editing::size(video, &recipe);
        let limit = |usage: &&'static Use| Some((*usage, usage.limit(limits)?));
        Output {
            limits: uses.iter().filter_map(limit).collect(),
            uses,
            lacks_card,
            other_sounds,
            ..Output::new(video, recipe, size, &names.join(", "), folder)
        }
    });
    Ok(Decision {
        outputs: files.collect(),
        refused: plan.refused,
        left_out: plan.left_out,
    })
}

fn check_folder(folder: &Path) -> Result<(), Refusal> {
    if !folder.is_dir() {
        return Err(Refusal::FolderMissing(folder.to_owned()));
    }
    // Also refused on a card that is locked against writing.
    access(folder, Access::WRITE_OK | Access::EXEC_OK)
        .map_err(|_| Refusal::FolderNotWritable(folder.to_owned()))
}
