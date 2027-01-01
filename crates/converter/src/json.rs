//! Says the same to a program: one JSON object per line, described in
//! `docs/convertisseur-json.md`. The codes are here.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pixodrome_converter_engine::{
    Batch, Card, Completion, Event, Failure, ImageReason, KeptSound, Maker, Outcome, Output, Plan,
    Planned, Preference, Quality, Refusal, Report, Use, Video, Wanted,
};
use serde_json::{Value, json};

use crate::convert::View;

/// Increased when a program that exists would no longer understand.
pub const FORMAT: u32 = 1;

/// Instead of a format or of an encoder.
const COPIED: &str = "copied";

pub struct Json<'a> {
    pub output: &'a mut dyn Write,
}

impl Json<'_> {
    fn write(&mut self, event: &Value) -> io::Result<()> {
        writeln!(self.output, "{event}")?;
        self.output.flush()
    }
}

impl View for Json<'_> {
    fn refused(&mut self, _: &[PathBuf], refusal: &Refusal) -> io::Result<()> {
        self.write(&refused(refusal))
    }

    fn decided(&mut self, batch: &Batch) -> io::Result<()> {
        let videos = batch.videos.iter().map(|planned| {
            let mut about = video(planned, |plan| {
                let outputs = plan.decision.outputs.iter();
                outputs
                    .map(|output| decided_file(&plan.video, output))
                    .collect()
            });
            if let Ok(plan) = &planned.plan {
                about["left_out"] = left_out(plan);
            }
            about
        });
        let disks = batch.disks.iter().map(|disk| {
            json!({
                "folder": place(&disk.folder),
                "needed": disk.needed,
                "free": disk.free,
            })
        });
        let memory = batch.short_of_memory.map(
            |short| json!({ "code": "memory-short", "needed": short.needed, "free": short.free }),
        );
        self.write(&json!({
            "event": "decided",
            "format": FORMAT,
            "action": match batch.wanted {
                Wanted::BeforeEditing(_) | Wanted::BeforeEditingIn(_) => "before-editing",
                Wanted::AfterEditing(_) => "after-editing",
            },
            "lighter": matches!(batch.wanted, Wanted::BeforeEditing(Quality::Lighter)),
            "read_twice": batch.read_twice,
            "with": match batch.preference {
                Preference::Automatic => "automatic",
                Preference::Processor => "processor",
                Preference::Card => "card",
            },
            "videos": videos.collect::<Vec<_>>(),
            "disks": disks.collect::<Vec<_>>(),
            "warnings": memory.into_iter().collect::<Vec<_>>(),
            "unfinished": batch.left_over.iter().map(|file| place(file)).collect::<Vec<_>>(),
        }))
    }

    fn disk_full(&mut self, batch: &Batch) -> io::Result<()> {
        let reason = batch.full_disk().map(|disk| {
            json!({
                "code": "not-enough-space",
                "folder": place(&disk.folder),
                "needed": disk.needed_at_once(),
                "free": disk.free,
            })
        });
        self.write(&json!({ "event": "refused", "format": FORMAT, "reason": reason }))
    }

    fn ask(&mut self, _: &Batch) -> io::Result<()> {
        self.write(&json!({ "event": "question" }))
    }

    fn declined(&mut self) -> io::Result<()> {
        self.write(&json!({ "event": "declined" }))
    }

    fn event(&mut self, batch: &Batch, event: &Event) {
        let _ = match event {
            Event::Started { number, output } => self.write(&with_uses(
                output,
                json!({
                    "event": "file-started",
                    "position": number + 1,
                    "video": given(&batch.videos[*number].path),
                    "file": place(&output.file),
                }),
            )),
            Event::Progress { number, file, all } => {
                let mut about = json!({
                    "event": "progress",
                    "position": number + 1,
                    "share": share(file.share()),
                    "seconds_left": file.left.map(seconds),
                    "all_share": share(all.share),
                    "all_seconds_left": all.left.map(seconds),
                });
                if let Some(reading) = &file.reading {
                    about["reading"] = reading.number.into();
                    about["reading_share"] = share(reading.share).into();
                }
                self.write(&about)
            }
            Event::Again {
                number,
                output,
                size,
                limit,
            } => self.write(&with_uses(
                output,
                json!({
                    "event": "file-again",
                    "position": number + 1,
                    "size": size,
                    "limit": limit,
                }),
            )),
            Event::CardFailed {
                number,
                output,
                failure,
            } => self.write(&with_uses(
                output,
                json!({
                    "event": "card-failed",
                    "position": number + 1,
                    "reason": reason_of_failure(failure),
                }),
            )),
            Event::Finished {
                number,
                output,
                outcome,
            } => self.write(&json!({
                "event": "file-finished",
                "position": number + 1,
                "result": result(output, outcome),
            })),
        };
    }

    fn report(&mut self, report: &Report) {
        let videos = report.videos.iter().map(|reported| {
            video(reported.planned, |plan| {
                let files = plan.decision.outputs.iter().zip(&reported.outcomes);
                let files = files.map(|(output, outcome)| result(output, outcome));
                files.collect()
            })
        });
        let _ = self.write(&json!({
            "event": "report",
            "completion": match report.completion() {
                Completion::Whole => "whole",
                Completion::Partial => "partial",
                Completion::Nothing => "nothing",
            },
            "videos": videos.collect::<Vec<_>>(),
        }));
    }
}

/// Nothing can start.
pub fn refused(refusal: &Refusal) -> Value {
    json!({ "event": "refused", "format": FORMAT, "reason": reason(refusal) })
}

fn video(planned: &Planned, files: impl FnOnce(&Plan) -> Vec<Value>) -> Value {
    let video = given(&planned.path);
    match &planned.plan {
        Ok(plan) if plan.is_already_read() => json!({ "video": video, "already_read": true }),
        Ok(plan) => {
            let mut about = json!({ "video": video, "files": files(plan) });
            let refused = plan.decision.refused.iter();
            let refused: Vec<_> = refused
                .map(|each| json!({ "uses": codes(&each.uses), "reason": reason(&each.refusal) }))
                .collect();
            if !refused.is_empty() {
                about["refused_uses"] = refused.into();
            }
            about
        }
        Err(refusal) => json!({ "video": video, "skipped": reason(refusal) }),
    }
}

fn codes(uses: &[&Use]) -> Vec<&'static str> {
    uses.iter().map(|usage| usage.code).collect()
}

/// After editing, what a file is for: a video can have several files of the same format.
fn with_uses(output: &Output, mut about: Value) -> Value {
    if !output.uses.is_empty() {
        about["uses"] = codes(&output.uses).into();
    }
    about
}

fn decided_file(video: &Video, output: &Output) -> Value {
    let after_editing = !output.uses.is_empty();
    let sound = |kept: &KeptSound| {
        let mut about = json!({
            "number": video.number_of(&kept.sound),
            "codec": kept.sound.codec,
            "encoder": kept.encoder.unwrap_or(COPIED),
        });
        if after_editing {
            about["channels"] = kept.channels().into();
        }
        about
    };
    let mut file = json!({
        "format": format(output),
        "codec": video.image.codec,
        "sounds": output.sounds.iter().map(sound).collect::<Vec<_>>(),
        "file": place(&output.file),
        "size": output.size,
        "other_size": output.other_size,
    });
    if let Some(new) = &output.image {
        if let Some(reason) = new.reason {
            file["image_reason"] = match reason {
                ImageReason::Codec => "codec",
                ImageReason::Irregular => "irregular",
                ImageReason::Turned => "turned",
                ImageReason::OldFile => "old-file",
                ImageReason::Chosen => "chosen",
            }
            .into();
        }
        file["made_regular"] = video.image.irregular.into();
        file["transparency_lost"] = new.loses_transparency.into();
        if after_editing {
            file["width"] = new.width.into();
            file["height"] = new.height.into();
            file["images_per_second"] = new.per_second.per_second().into();
            file["hdr_lost"] = new.loses_hdr.into();
            file["very_slow"] = new.is_very_slow().into();
            file["encoder"] = new.encoder.into();
            file["card"] = new.card.as_ref().map(card).into();
            file["card_missing"] = output.lacks_card.into();
        }
    }
    file["size_varies"] = output.size_varies().into();
    if after_editing {
        let others = output.other_sounds.iter();
        let others: Vec<_> = others.map(|sound| video.number_of(sound)).collect();
        file["sounds_not_taken"] = others.into();
        file["details_kept"] = output.keeps_details().into();
        file["read_twice"] = output.is_read_twice().into();
        let limits = output.limits.iter().map(|(usage, limit)| {
            json!({ "use": usage.code, "size": limit.bytes, "checked": limit.checked })
        });
        file["size_limits"] = limits.collect();
        file["good_up_to_seconds"] = output.good_up_to.map(|good| good.as_secs()).into();
    }
    with_uses(output, file)
}

fn card(card: &Card) -> Value {
    let maker = match card.maker {
        Maker::Amd => "amd",
        Maker::Intel => "intel",
        Maker::Nvidia => "nvidia",
    };
    json!({ "maker": maker, "address": card.address })
}

/// What the new files of this video do not have.
fn left_out(plan: &Plan) -> Value {
    let sounds = plan.decision.left_out.iter().map(|sound| {
        json!({
            "code": "sound",
            "number": plan.video.number_of(sound),
            "codec": sound.codec,
        })
    });
    let subtitles = plan
        .leaves_subtitles_out()
        .then(|| json!({ "code": "subtitles" }));
    sounds.chain(subtitles).collect()
}

/// That of the image.
fn format(output: &Output) -> &'static str {
    output.image.as_ref().map_or(COPIED, |new| new.format.code)
}

fn result(output: &Output, outcome: &Outcome) -> Value {
    let format = format(output);
    let mut about = match outcome {
        Outcome::Done {
            file, size, only, ..
        } => {
            let outcome = if only.is_some() { "in-part" } else { "done" };
            let mut about =
                json!({ "format": format, "outcome": outcome, "file": place(file), "size": size });
            if let Some(only) = only {
                about["only_seconds"] = seconds(*only).into();
            }
            about
        }
        Outcome::Failed(failure) => {
            json!({ "format": format, "outcome": "failed", "reason": reason_of_failure(failure) })
        }
        Outcome::Stopped => json!({ "format": format, "outcome": "stopped" }),
    };
    if let Outcome::Done { card_failed, .. } = outcome
        && output.image.is_some()
        && !output.uses.is_empty()
    {
        about["by_card"] = (output.is_by_card() && card_failed.is_none()).into();
        if let Some(failure) = card_failed {
            about["card_failed"] = reason_of_failure(failure);
        }
    }
    with_uses(output, about)
}

fn reason_of_failure(failure: &Failure) -> Value {
    match failure {
        Failure::Ffmpeg { detail } => {
            json!({ "code": "ffmpeg-failed", "detail": detail })
        }
        Failure::FfmpegBlocked { after } => {
            json!({ "code": "ffmpeg-blocked", "seconds": seconds(*after) })
        }
        Failure::OutOfMemory => json!({ "code": "out-of-memory" }),
        Failure::DiskFull => json!({ "code": "disk-full" }),
        Failure::TooLargeForDisk => json!({ "code": "too-large-for-disk" }),
        Failure::OverLimit { size, limit } => {
            json!({ "code": "over-limit", "size": size, "limit": limit })
        }
        Failure::File { detail } => json!({ "code": "file-not-written", "detail": detail }),
    }
}

pub fn reason(refusal: &Refusal) -> Value {
    match refusal {
        Refusal::ToolMissing(program) => {
            json!({ "code": "tool-missing", "program": program.name() })
        }
        Refusal::ToolFailed { program, detail } => {
            json!({ "code": "tool-failed", "program": program.name(), "detail": detail })
        }
        Refusal::FileMissing => json!({ "code": "file-missing" }),
        Refusal::NotAFile => json!({ "code": "not-a-file" }),
        Refusal::FileUnreadable { detail } => {
            json!({ "code": "file-unreadable", "detail": detail })
        }
        Refusal::NotAVideo { detail: None } => json!({ "code": "not-a-video" }),
        Refusal::NotAVideo {
            detail: Some(detail),
        } => json!({ "code": "not-a-video", "detail": detail }),
        Refusal::CannotRead {
            codec,
            rpm_fusion_can,
        } => json!({ "code": "cannot-read", "codec": codec, "rpm_fusion_can": rpm_fusion_can }),
        Refusal::CannotWrite {
            encoder,
            rpm_fusion_can,
        } => {
            json!({ "code": "cannot-write", "encoder": encoder, "rpm_fusion_can": rpm_fusion_can })
        }
        Refusal::ImageTooSmall {
            format,
            size: (width, height),
            smallest: (least_width, least_height),
        } => json!({
            "code": "image-too-small",
            "format": format.code,
            "width": width,
            "height": height,
            "least_width": least_width,
            "least_height": least_height,
        }),
        Refusal::WidthNotAccepted {
            format,
            width,
            step,
        } => json!({
            "code": "width-not-accepted",
            "format": format.code,
            "width": width,
            "multiple_of": step,
        }),
        Refusal::FolderMissing(folder) => {
            json!({ "code": "folder-missing", "folder": place(folder) })
        }
        Refusal::FolderNotWritable(folder) => {
            json!({ "code": "folder-not-writable", "folder": place(folder) })
        }
        Refusal::TooLargeForDisk {
            folder,
            size,
            largest,
        } => json!({
            "code": "too-large-for-disk",
            "folder": place(folder),
            "size": size,
            "largest": largest,
        }),
        Refusal::TooLongForLimit { limit, good_up_to } => json!({
            "code": "too-long-for-limit",
            "limit": limit,
            "good_up_to_seconds": good_up_to.as_secs(),
        }),
    }
}

/// As the user gave it. JSON has no way to write a name that is not in UTF-8.
fn given(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The whole path.
fn place(path: &Path) -> String {
    given(&std::path::absolute(path).unwrap_or_else(|_| path.to_owned()))
}

fn share(share: f64) -> f64 {
    (share * 1000.0).floor() / 1000.0
}

fn seconds(duration: Duration) -> u64 {
    duration.as_secs_f64().ceil() as u64
}
