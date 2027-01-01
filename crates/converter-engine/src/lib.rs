//! Converts videos for DaVinci Resolve: what every interface of the converter shares.
//!
//! An interface goes through two calls, and asks the user between them:
//!
//! 1. [`prepare`] describes each video by `ffprobe`, then decides which files to make, how
//!    big, and what prevents it. Nothing is written: all that an interface shows before the
//!    user agrees comes from here, in a [`Batch`].
//! 2. [`Batch::convert`] makes these files one after the other with `ffmpeg`, says how far it
//!    is, and gives a [`Report`]. A [`Stop`] ends it from another thread.
//!
//! The formats are in one table, [`formats`]. This library gives facts and codes, never
//! sentences: each interface has its own (docs/adr/0012). It shares no code with the engine of
//! Pixodrome, and works without it.

mod batch;
mod decide;
mod describe;
mod disks;
mod files;
mod follow;
pub mod formats;
mod produce;
mod report;
mod stop;
mod tools;

pub use batch::{Batch, Completion, Event, Overall, Plan, Planned, Report, Reported, prepare};
pub use decide::{Decision, Output, Request, Wanted};
pub use describe::{Image, Sound, Video};
pub use disks::Disk;
pub use formats::Format;
pub use produce::Progress;
pub use report::{Failure, Outcome, Refusal};
pub use stop::Stop;
pub use tools::{Program, Tools};
