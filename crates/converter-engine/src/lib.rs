//! Converts videos for DaVinci Resolve: what every interface of the converter shares.
//!
//! An interface goes through four times, each in its module:
//!
//! 1. [`describe`]: what a video contains, by `ffprobe`.
//! 2. [`decide`]: which files to make, how big, and what prevents it. Nothing is written:
//!    all that an interface shows before the user agrees comes from here.
//! 3. [`produce`]: makes one of these files with `ffmpeg`, and says how far it is.
//! 4. [`Outcome`]: what became of it.
//!
//! The formats are in one table, [`formats`]. This library gives facts and codes, never
//! sentences: each interface has its own (docs/adr/0012). It shares no code with the engine of
//! Pixodrome, and works without it.

mod arguments;
mod before_editing;
mod decide;
mod describe;
mod files;
pub mod formats;
mod produce;
mod rate;
mod report;
mod resolve;
mod tools;

pub use before_editing::{ImageReason, KeptSound, Quality};
pub use decide::{Decision, Output, Request, Wanted, decide};
pub use describe::{Container, Image, Sound, Video, describe};
pub use formats::Format;
pub use produce::{Progress, produce};
pub use rate::Rate;
pub use report::{Failure, Outcome, Refusal};
pub use tools::{Codecs, Program, Tools};
