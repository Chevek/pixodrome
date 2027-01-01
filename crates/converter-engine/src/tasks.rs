//! How many tasks at once a conversion runs: as many as they make it faster, and as the free
//! memory allows. Each of them keeps whole images. The image looks the same with any number of
//! them. Measures: documentations/recherche-convertisseur.md, "Mémoire".

use std::iter::successors;

use crate::encoder::{self, Cost};
use crate::{Computer, Output, Video};

/// To read the video, and to write the new image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tasks {
    pub read: usize,
    pub write: usize,
}

/// Even as slow as possible, a file needs more memory than what is free. In bytes, and an
/// estimate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortOfMemory {
    pub needed: u64,
    /// Without what is left to the other software that is open.
    pub free: u64,
}

/// Right before each conversion, as the free memory changes during a long work. With it, the
/// most memory that the conversion can take, in bytes: all that is free, or what it needs if
/// the user wants it in spite of [`ShortOfMemory`].
pub(crate) fn choose(video: &Video, output: &Output, computer: &Computer) -> (Tasks, u64) {
    let free = computer.free_memory();
    let mut paces = paces(video, output, computer.processors);
    let fits = |tasks: &Tasks| memory(video, output, *tasks) <= free;
    let tasks = paces.find(fits).unwrap_or(SLOWEST);
    (tasks, free.max(memory(video, output, tasks)))
}

/// None if there is enough memory.
pub(crate) fn short(video: &Video, output: &Output, computer: &Computer) -> Option<ShortOfMemory> {
    let (needed, free) = (memory(video, output, SLOWEST), computer.free_memory());
    (needed > free).then_some(ShortOfMemory { needed, free })
}

const SLOWEST: Tasks = Tasks { read: 1, write: 1 };

/// From the fastest to the slowest.
fn paces(video: &Video, output: &Output, processors: usize) -> impl Iterator<Item = Tasks> {
    let most = |cost: Cost| (cost.most_tasks)(processors).max(1);
    let fastest = Tasks {
        read: most(encoder::cost_to_read(&video.image.codec)),
        write: output
            .image
            .as_ref()
            .map_or(1, |new| most(encoder::cost(new))),
    };
    let half = |tasks: &Tasks| {
        (*tasks != SLOWEST).then(|| Tasks {
            read: tasks.read.div_ceil(2),
            write: tasks.write.div_ceil(2),
        })
    };
    successors(Some(fastest), half)
}

/// How much a conversion takes at most, in bytes.
fn memory(video: &Video, output: &Output, tasks: Tasks) -> u64 {
    let of = |cost: Cost, tasks: usize, width: u64, height: u64| {
        let for_each_pixel = cost.fixed + cost.per_task * tasks as f64;
        cost.always + for_each_pixel * width as f64 * height as f64
    };
    let mut bytes = ALWAYS;
    // Otherwise, it is copied without being decoded.
    if let Some(new) = &output.image {
        let (image, read) = (&video.image, encoder::cost_to_read(&video.image.codec));
        bytes += of(read, tasks.read, image.width, image.height);
        bytes += of(encoder::cost(new), tasks.write, new.width, new.height);
        if new.loses_hdr {
            bytes += LESS_LIGHT * new.width as f64 * new.height as f64;
        }
    }
    (bytes * MARGIN) as u64
}

/// What `ffmpeg` takes whatever the image, in bytes.
const ALWAYS: f64 = 80e6;

/// For each pixel of a new image that loses HDR: its light is computed with large numbers.
const LESS_LIGHT: f64 = 45.0;

/// Another video, another version of an encoder, and the sounds.
const MARGIN: f64 = 1.1;
