//! Runs an `ffmpeg` until its end, a stop, or until it does nothing any more.

use std::io::{self, BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, ChildStderr, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crate::tools::Patience;
use crate::{Progress, Stop};

/// How an `ffmpeg` ended.
pub(crate) enum End<T> {
    Exited {
        status: ExitStatus,
        /// What was understood from its messages.
        errors: Option<T>,
    },
    /// It did nothing for too long, and was killed.
    Blocked,
}

/// `written` is the file that it writes. `errors` reads its messages in another thread, as a
/// full pipe would block it. `started` is called once, as soon as it runs.
pub(crate) fn run<T: Send + 'static>(
    command: &mut Command,
    started: impl FnOnce(&Child),
    written: &Path,
    patience: &Patience,
    stop: &Stop,
    reports: &mut Reports,
    errors: impl FnOnce(BufReader<ChildStderr>) -> T + Send + 'static,
) -> io::Result<End<T>> {
    // In its own group: Ctrl+C would otherwise reach it too, and its end could be taken for a
    // failure before the stop is known.
    let mut ffmpeg = command
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    stop.started(&ffmpeg);
    let output = ffmpeg.stdout.take().expect("asked for just above");
    let messages = ffmpeg.stderr.take().expect("asked for just above");
    let errors = thread::spawn(move || errors(BufReader::new(messages)));
    let (sender, lines) = mpsc::channel();
    thread::spawn(move || {
        let lines = BufReader::new(output).lines().map_while(Result::ok);
        // Nobody listens any more after a block.
        lines.map(|line| sender.send(line)).find(Result::is_err);
    });

    started(&ffmpeg);
    let mut idle = Idle::default();
    let interval = patience.most / Idle::LOOKS;
    let mut next_look = Instant::now() + interval;
    let (mut finished_speaking, mut blocked) = (false, false);
    loop {
        let left = next_look.saturating_duration_since(Instant::now());
        if finished_speaking {
            // It ends just after.
            if let Some(status) = stop.ended(&mut ffmpeg)? {
                return Ok(if blocked {
                    End::Blocked
                } else {
                    let errors = errors.join().ok();
                    End::Exited { status, errors }
                });
            }
            thread::sleep(left.min(Duration::from_millis(5)));
        } else {
            match lines.recv_timeout(left) {
                Ok(line) => reports.read(&line),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => finished_speaking = true,
            }
        }
        if Instant::now() < next_look {
            continue;
        }
        next_look = Instant::now() + interval;
        if patience.concerns(&ffmpeg) && idle.look(Sign::of(reports, written)) {
            if blocked {
                // The system itself cannot end it, as when a disk does not answer.
                stop.forget();
                return Ok(End::Blocked);
            }
            blocked = true;
            stop.kill();
        }
    }
}

/// What changes while `ffmpeg` works. Its reports are not enough: they go on while it is
/// blocked, and stop while it rearranges a finished file.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sign {
    converted: Option<Duration>,
    size: Option<u64>,
    changed: Option<SystemTime>,
}

impl Sign {
    fn of(reports: &Reports, written: &Path) -> Self {
        let file = written.metadata().ok();
        Self {
            converted: reports.converted,
            size: file.as_ref().map(|file| file.len()),
            changed: file.and_then(|file| file.modified().ok()),
        }
    }
}

/// Counts looks rather than time: a computer that is slow, or a command that was suspended,
/// makes them rarer, and must not pass for a block.
#[derive(Debug, Default)]
struct Idle {
    last: Option<Sign>,
    same: u32,
}

impl Idle {
    const LOOKS: u32 = 20;

    /// Whether nothing changed for too long. Starts again after it says so.
    fn look(&mut self, sign: Sign) -> bool {
        if self.last.replace(sign) != Some(sign) {
            self.same = 0;
            return false;
        }
        self.same += 1;
        let blocked = self.same >= Self::LOOKS;
        if blocked {
            self.same = 0;
        }
        blocked
    }
}

/// Reads what `ffmpeg -progress` writes for programs: lines such as `out_time_us=4000000`,
/// each report ended by `progress=`.
pub(crate) struct Reports<'a> {
    total: Duration,
    watch: &'a mut dyn FnMut(Progress),
    /// How much of the video, once it is known.
    pub converted: Option<Duration>,
    /// How many times faster than the video plays.
    speed: Option<f64>,
}

impl<'a> Reports<'a> {
    pub fn new(total: Duration, watch: &'a mut dyn FnMut(Progress)) -> Self {
        Self {
            total,
            watch,
            converted: None,
            speed: None,
        }
    }

    fn read(&mut self, line: &str) {
        let Some((key, value)) = line.split_once('=') else {
            return;
        };
        let value = value.trim();
        match key {
            // "N/A" before the first image.
            "out_time_us" => self.converted = value.parse().ok().map(Duration::from_micros),
            // Since the start: "2.5x".
            "speed" => {
                let number = value.strip_suffix('x').and_then(|v| v.parse::<f64>().ok());
                self.speed = number.filter(|speed| *speed > 0.0);
            }
            "progress" => {
                if let Some(done) = self.converted {
                    let total = self.total;
                    let left = self.speed.and_then(|speed| {
                        let left = total.saturating_sub(done).as_secs_f64();
                        Duration::try_from_secs_f64(left / speed).ok()
                    });
                    (self.watch)(Progress {
                        done,
                        total,
                        left,
                        reading: None,
                    });
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the whole command cannot show without depending on the speed of the computer.
    #[test]
    fn only_a_long_time_without_any_change_is_a_block() {
        let now = SystemTime::now();
        let sign = |seconds, size, changed| Sign {
            converted: Some(Duration::from_secs(seconds)),
            size: Some(size),
            changed: Some(now + Duration::from_secs(changed)),
        };
        let mut idle = Idle::default();
        let mut looks = |sign, times| (0..times).filter(|_| idle.look(sign)).count();
        assert_eq!(looks(sign(1, 1, 1), Idle::LOOKS), 0);
        // Each of these three is a work.
        assert_eq!(looks(sign(2, 1, 1), Idle::LOOKS), 0);
        assert_eq!(looks(sign(2, 2, 1), Idle::LOOKS), 0);
        assert_eq!(looks(sign(2, 2, 2), Idle::LOOKS), 0);
        assert_eq!(looks(sign(2, 2, 2), 1), 1);
    }
}
