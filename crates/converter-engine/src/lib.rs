//! Converts videos for DaVinci Resolve: what every interface of the converter shares.
//!
//! An interface goes through two calls, and asks the user between them. Before them,
//! [`Request::check`] says whether the choices of the user go together.
//!
//! 1. [`prepare`] describes each video by `ffprobe`, then decides which files to make, how
//!    big, and what prevents it. Nothing is written: all that an interface shows before the
//!    user agrees comes from here, in a [`Batch`].
//! 2. [`Batch::convert`] makes these files one after the other with `ffmpeg`, says how far it
//!    is, and gives a [`Report`]. A [`Stop`] ends it from another thread.
//!
//! The formats are in one table, [`formats`], the uses of a finished video in another,
//! [`uses`], and the formats that the user can ask for instead in [`other_formats`]. [`choices`]
//! says which of them this computer can make. This library gives facts and codes, never
//! sentences: each interface has its own (docs/adr/0012). It shares no code with the engine of
//! Pixodrome, and works without it.

mod after_editing;
mod arguments;
mod batch;
mod before_editing;
mod cards;
mod choices;
mod computer;
mod decide;
mod describe;
mod disks;
mod encoder;
mod files;
mod filters;
mod follow;
pub mod formats;
pub mod other_formats;
mod produce;
mod protection;
mod quality;
mod rate;
mod readings;
mod report;
mod resolve;
mod size_limit;
mod stop;
mod tasks;
mod tools;
pub mod uses;

pub use batch::{Batch, Completion, Event, Overall, Plan, Planned, Report, Reported, prepare};
pub use before_editing::{ImageReason, KeptSound, Quality};
pub use cards::{Card, Maker, Preference};
pub use choices::{Choice, Choices, choices};
pub use computer::Computer;
pub use decide::{Decision, NewImage, Output, RefusedUses, Request, Wanted, WrongRequest};
pub use describe::{Container, Image, Sound, Video};
pub use disks::Disk;
pub use formats::Format;
pub use produce::Progress;
pub use rate::Rate;
pub use readings::Reading;
pub use report::{Failure, Outcome, Refusal};
pub use stop::Stop;
pub use tasks::ShortOfMemory;
pub use tools::{Patience, Program, Tools};
pub use uses::{Limit, Use};
