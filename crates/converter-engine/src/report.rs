//! What became of a video: why nothing can start, or how the production of a file ended.
//! Only facts: each interface makes its sentences.

use std::path::PathBuf;
use std::time::Duration;

use crate::Format;
use crate::tools::Program;

/// Why nothing starts. Nothing was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    ToolMissing(Program),
    /// It does not answer as expected. In its own words.
    ToolFailed {
        program: Program,
        detail: String,
    },
    FileMissing,
    /// A folder, or something else than a file.
    NotAFile,
    /// In the words of the system.
    FileUnreadable {
        detail: String,
    },
    /// Something else than a video, or a damaged one. In the words of `ffprobe`, if it is the
    /// one that refused it.
    NotAVideo {
        detail: Option<String>,
    },
    /// This `ffmpeg` cannot read this codec, named as `ffprobe` does.
    CannotRead {
        codec: String,
        /// Whether the one of RPM Fusion is another one, which can.
        rpm_fusion_can: bool,
    },
    /// This `ffmpeg` cannot write with this encoder.
    CannotWrite {
        encoder: &'static str,
        /// The same.
        rpm_fusion_can: bool,
    },
    /// The format to write does not accept so small an image. Each is a width, then a height.
    ImageTooSmall {
        format: &'static Format,
        size: (u64, u64),
        smallest: (u64, u64),
    },
    /// The format to write only accepts a width, in pixels, that `step` divides.
    WidthNotAccepted {
        format: &'static Format,
        width: u64,
        step: u64,
    },
    FolderMissing(PathBuf),
    FolderNotWritable(PathBuf),
    /// Its disk cannot contain a file of this size, in bytes, even empty: it is in FAT32.
    TooLargeForDisk {
        folder: PathBuf,
        size: u64,
        largest: u64,
    },
    /// Even the lowest quality would be over the limit of the service, in bytes.
    TooLongForLimit {
        limit: u64,
        /// How long the video could be for a good image.
        good_up_to: Duration,
    },
}

/// How the production of a file ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Where the file is: under another number than decided if this name was taken since.
    Done {
        file: PathBuf,
        size: u64,
        /// How much of the video it contains, if that is clearly not the whole: `ffmpeg`
        /// reports no failure for a download that stopped halfway.
        only: Option<Duration>,
        /// Why the processor made it instead of the graphics card: the card failed for this
        /// file, or for an earlier one of the same work.
        card_failed: Option<Failure>,
    },
    Failed(Failure),
    /// The user stopped the work, before this file or during it. Nothing is left of it.
    Stopped,
}

/// Nothing is left of what was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// In the words of `ffmpeg`.
    Ffmpeg { detail: String },
    /// `ffmpeg` did nothing for this long, and nobody waits for it any more. It was killed, if the
    /// system could do it.
    FfmpegBlocked { after: Duration },
    /// The system ended `ffmpeg`, as it does when the memory runs out, or refused to give it
    /// more.
    OutOfMemory,
    /// The new file could not be created, or finished. In the words of the system.
    File { detail: String },
    /// The disk became full: the new file is larger than estimated, or something else was
    /// written there.
    DiskFull,
    /// The new file is larger than estimated, and than what its disk accepts: it is in FAT32.
    TooLargeForDisk,
    /// The new file is over the limit of the service, though it was made twice. In bytes.
    OverLimit { size: u64, limit: u64 },
}
