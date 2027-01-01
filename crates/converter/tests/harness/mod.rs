//! The whole command `pixodrome-converter`, with a false `ffmpeg` and a false `ffprobe`
//! (`tests/fake-ffmpeg`). Nothing else is in its PATH: neither root nor Pixodrome.
//!
//! After each run, whatever the test looks at, the files that were there are the same, and no
//! unfinished file is left.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use std::{env, fs, thread};

use serde_json::{Value, json};

/// What the `ffmpeg` of RPM Fusion answers, for the codecs of these tests.
const CODECS: &str = "\
Codecs:
 D..... = Decoding supported
 .E.... = Encoding supported
 -------
 DEVIL. dnxhd                VC3/DNxHD
 DEV.LS h264                 H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10 (decoders: h264 h264_qsv) (encoders: libx264 h264_nvenc h264_vaapi)
 DEV.LS hevc                 H.265 / HEVC (High Efficiency Video Coding) (decoders: hevc hevc_qsv) (encoders: libx265 hevc_nvenc hevc_vaapi)
 DEV.L. apv                  Advanced Professional Video (encoders: liboapv)
 DEV.L. av1                  Alliance for Open Media AV1 (decoders: libdav1d av1) (encoders: libsvtav1 av1_nvenc av1_vaapi)
 DEVIL. cfhd                 GoPro CineForm HD
 DEVI.S ffv1                 FFmpeg video codec #1
 DEVIL. mjpeg                Motion JPEG
 DEV.L. mpeg2video           MPEG-2 video (decoders: mpeg2video mpegvideo)
 DEV.L. mpeg4                MPEG-4 part 2 (encoders: mpeg4 libxvid)
 DEVI.S png                  PNG (Portable Network Graphics) image
 DEVIL. prores               Apple ProRes (iCodec Pro) (encoders: prores prores_aw prores_ks)
 DEV.L. vp8                  On2 VP8 (decoders: vp8 libvpx) (encoders: libvpx)
 DEV.L. vvc                  H.266 / VVC (Versatile Video Coding) (encoders: libvvenc)
 DEV.L. vp9                  Google VP9 (decoders: vp9 libvpx-vp9) (encoders: libvpx-vp9)
 DEA.L. aac                  AAC (Advanced Audio Coding) (decoders: aac aac_fixed) (encoders: aac)
 DEA.L. ac3                  ATSC A/52A (AC-3) (decoders: ac3 ac3_fixed) (encoders: ac3 ac3_fixed)
 DEAI.S alac                 ALAC (Apple Lossless Audio Codec)
 ..A.L. apple_apac           Apple Positional Audio Codec
 DEA.L. eac3                 ATSC A/52B (AC-3, E-AC-3)
 DEAI.S flac                 FLAC (Free Lossless Audio Codec)
 DEA.L. mp2                  MP2 (MPEG audio layer 2) (decoders: mp2float mp2) (encoders: mp2 libtwolame)
 DEA.L. mp3                  MP3 (MPEG audio layer 3) (decoders: mp3float mp3) (encoders: libmp3lame)
 DEAIL. opus                 Opus (Opus Interactive Audio Codec) (decoders: opus libopus) (encoders: opus libopus)
 DEAI.S pcm_s16le            PCM signed 16-bit little-endian
 DEAI.S pcm_s24be            PCM signed 24-bit big-endian
 DEAI.S pcm_s24le            PCM signed 24-bit little-endian
 DEA.L. vorbis               Vorbis (decoders: vorbis libvorbis) (encoders: vorbis libvorbis)
";

/// The description of a video, as `ffprobe` gives it.
#[derive(Clone)]
pub struct Video(Value);

impl Video {
    /// 1080p at 30 images per second, with a stereo sound.
    pub fn h264_aac(seconds: u64) -> Self {
        let duration = format!("{seconds}.000000");
        Self(json!({
            "streams": [
                {
                    "index": 0,
                    "codec_name": "h264",
                    "codec_type": "video",
                    "width": 1920,
                    "height": 1080,
                    "pix_fmt": "yuv420p",
                    "r_frame_rate": "30/1",
                    "avg_frame_rate": "30/1",
                    "disposition": { "attached_pic": 0 },
                },
                {
                    "index": 1,
                    "codec_name": "aac",
                    "codec_type": "audio",
                    "sample_rate": "48000",
                    "channels": 2,
                    "r_frame_rate": "0/0",
                    "avg_frame_rate": "0/0",
                    "disposition": { "attached_pic": 0 },
                },
            ],
            "format": {
                "format_name": "mov,mp4,m4a,3gp,3g2,mj2",
                "duration": duration,
            },
        }))
    }

    /// The same with small images. Its new file is small too: about 700 MB for ten minutes.
    pub fn small(seconds: u64) -> Self {
        Self::h264_aac(seconds)
            .with("/streams/0/width", 320)
            .with("/streams/0/height", 240)
    }

    /// The codec of the image, in a container named as `ffprobe` does.
    pub fn image(self, codec: &str, container: &str) -> Self {
        self.with("/streams/0/codec_name", codec)
            .with("/format/format_name", container)
    }

    /// With these sounds instead of its own, all stereo.
    pub fn sounds(mut self, codecs: &[&str]) -> Self {
        let streams = self.0["streams"].as_array_mut().unwrap();
        let like = streams.remove(1);
        for (index, codec) in (1..).zip(codecs) {
            let mut sound = like.clone();
            sound["index"] = index.into();
            sound["codec_name"] = (*codec).into();
            streams.push(sound);
        }
        self
    }

    /// Something else than an image or a sound, such as a `subtitle`.
    pub fn other(mut self, kind: &str) -> Self {
        let streams = self.0["streams"].as_array_mut().unwrap();
        let index = streams.len();
        streams.push(json!({ "index": index, "codec_type": kind, "codec_name": "ass" }));
        self
    }

    /// When each image is shown, in seconds. `ffprobe` only says it when it is asked to.
    pub fn shown_at(mut self, times: impl Iterator<Item = f64>) -> Self {
        let packets = times.map(|time| json!({ "pts_time": format!("{time:.6}") }));
        self.0["packets"] = packets.collect();
        self
    }

    /// Only messages beside the H.264 image, which can also say where it was filmed, tell a player
    /// where it can start. As the files of many cameras.
    pub fn relies_on_messages(self) -> Self {
        self.with("/format/relies_on_messages", true)
    }

    /// Changes a field, such as `/streams/0/codec_name`. `null` removes it.
    pub fn with(mut self, pointer: &str, value: impl Into<Value>) -> Self {
        let (parent, field) = pointer.rsplit_once('/').unwrap();
        let parent = self.0.pointer_mut(parent).unwrap().as_object_mut().unwrap();
        match value.into() {
            Value::Null => parent.remove(field),
            value => parent.insert(field.into(), value),
        };
        self
    }
}

/// A folder of videos, the false tools, and a false computer.
pub struct Bench {
    root: PathBuf,
    processors: usize,
    free_space: u64,
    hangup: &'static str,
}

/// The file where an `ffmpeg` that is about to do nothing writes its number: see
/// [`Bench::during_conversion`].
const BLOCKED: &str = "PIXODROME_CONVERTER_BLOCKED";

/// Where the command reads how much memory is free, instead of `/`, and how many processors and
/// how much space it believes to have: the same on each computer that runs the tests.
const COMPUTER: &str = "PIXODROME_CONVERTER_COMPUTER";
const PROCESSORS: &str = "PIXODROME_CONVERTER_PROCESSORS";
const FREE_SPACE: &str = "PIXODROME_CONVERTER_FREE_SPACE";

/// A graphics card of the false computer.
pub struct Card {
    /// Of the kernel, such as `amdgpu`.
    pub driver: &'static str,
    /// Where it is plugged, which does not change, such as `0000:03:00.0`.
    pub address: &'static str,
    /// The number of its device, which can change: 128 for `renderD128`.
    pub device: u32,
    /// In MB, for one that has its own.
    pub memory: Option<u64>,
}

pub const AMD: Card = Card {
    driver: "amdgpu",
    address: "0000:03:00.0",
    device: 128,
    memory: Some(16_000),
};

/// The one of a processor.
pub const SMALL_AMD: Card = Card {
    driver: "amdgpu",
    address: "0000:59:00.0",
    device: 129,
    memory: None,
};

pub const INTEL: Card = Card {
    driver: "i915",
    address: "0000:00:02.0",
    device: 128,
    memory: None,
};

pub const NVIDIA: Card = Card {
    driver: "nvidia",
    address: "0000:01:00.0",
    device: 129,
    memory: None,
};

/// A command in progress.
pub struct Running<'a> {
    bench: &'a Bench,
    before: BTreeMap<PathBuf, Vec<u8>>,
    command: Child,
}

/// What a run said and did.
pub struct Run {
    pub exit: i32,
    pub output: String,
    pub errors: String,
    /// What was not there before, in any folder.
    pub new_files: Vec<PathBuf>,
}

impl Bench {
    /// The name is the one of the test: each has its own folder.
    pub fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        // A folder where nobody can write, from an interrupted test.
        let _ = Command::new("chmod")
            .arg("-Rf")
            .arg("u+rwX")
            .arg(&root)
            .output();
        let _ = fs::remove_dir_all(&root);
        let bench = Self {
            root,
            processors: 32,
            free_space: 1_000_000_000_000,
            hangup: "--default-signal=HUP",
        };
        for folder in ["bin", "videos", "ffmpeg/requests", "ffmpeg/fails"] {
            fs::create_dir_all(bench.root.join(folder)).unwrap();
        }
        let bench = bench.memory(64_000, 64_000);
        let tool = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fake-ffmpeg");
        for name in ["ffmpeg", "ffprobe"] {
            symlink(&tool, bench.root.join("bin").join(name)).unwrap();
        }
        bench.codecs(CODECS);
        bench
    }

    /// A path in the folder of the videos, where the command runs.
    pub fn path(&self, name: impl AsRef<Path>) -> PathBuf {
        self.root.join("videos").join(name)
    }

    pub fn video(self, name: impl AsRef<Path>, video: Video) -> Self {
        let description = serde_json::to_string_pretty(&video.0).unwrap();
        self.file(name, &description)
    }

    pub fn file(self, name: impl AsRef<Path>, content: &str) -> Self {
        fs::write(self.path(name), content).unwrap();
        self
    }

    pub fn folder(self, name: &str) -> Self {
        fs::create_dir(self.path(name)).unwrap();
        self
    }

    pub fn without_tool(self, name: &str) -> Self {
        fs::remove_file(self.root.join("bin").join(name)).unwrap();
        self
    }

    /// `ffmpeg` does not know this codec: it can neither read nor write it.
    pub fn without_codec(self, codec: &str) -> Self {
        let line = format!(" {codec} ");
        let known = fs::read_to_string(self.root.join("ffmpeg/codecs")).unwrap();
        let left: Vec<_> = known.lines().filter(|l| !l.contains(&line)).collect();
        self.codecs(&left.join("\n"));
        self
    }

    fn codecs(&self, codecs: &str) {
        fs::write(self.root.join("ffmpeg/codecs"), codecs).unwrap();
    }

    /// `ffmpeg` fails halfway if this word is one of its arguments, or `always`.
    pub fn ffmpeg_fails(self, word: &str, message: &str) -> Self {
        fs::write(self.root.join("ffmpeg/fails").join(word), message).unwrap();
        self
    }

    /// Commands of bash, in the folder of the videos, in the middle of the conversion. To do nothing
    /// until the command gives up, they first write `$$` in `../blocked`: it then waits for half a
    /// second. It never gives up another one, however slow the computer is.
    pub fn during_conversion(self, commands: &str) -> Self {
        fs::write(self.root.join("ffmpeg/during"), commands).unwrap();
        self
    }

    /// As `nohup` starts a command.
    pub fn ignoring_hangup(mut self) -> Self {
        self.hangup = "--ignore-signal=HUP";
        self
    }

    pub fn processors(mut self, count: usize) -> Self {
        self.processors = count;
        self
    }

    /// Of the whole computer, and what is free now, in MB. A large and free one if the test says
    /// nothing.
    pub fn memory(self, total: u64, free: u64) -> Self {
        let text = format!(
            "MemTotal: {} kB\nMemAvailable: {} kB\n",
            total * 1_000_000 / 1024,
            free * 1_000_000 / 1024
        );
        self.computer("proc/meminfo", &text)
    }

    /// A file of the false computer, such as `proc/self/cgroup`.
    pub fn computer(self, file: &str, content: &str) -> Self {
        let file = self.root.join("computer").join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
        self
    }

    /// Adds a graphics card, and what its driver lets `ffmpeg` write, such as `h264_vaapi ok`: see
    /// `tests/fake-ffmpeg`.
    pub fn card(self, card: &Card, writes: &[&str]) -> Self {
        let (device, folder) = (
            format!("renderD{}", card.device),
            format!("sys/bus/pci/devices/{}", card.address),
        );
        let uevent = format!(
            "DRIVER={}\nPCI_CLASS=30000\nPCI_ID=1234:5678\nPCI_SLOT_NAME={}\n",
            card.driver, card.address
        );
        let mut bench = self
            .computer(&format!("{folder}/uevent"), &uevent)
            .computer(&format!("{folder}/drm/{device}/dev"), "226:128\n")
            .computer(&format!("dev/dri/{device}"), "");
        if card.driver == "amdgpu" {
            let memory = card.memory.unwrap_or(512) * 1_000_000;
            let file = format!("{folder}/mem_info_vram_total");
            bench = bench.computer(&file, &format!("{memory}\n"));
            if card.memory.is_some() {
                let file = format!("{folder}/mem_info_vram_vendor");
                bench = bench.computer(&file, "hynix\n");
            }
        }
        let name = match card.driver {
            "nvidia" => "nvidia",
            _ => &device,
        };
        let cards = bench.root.join("ffmpeg/cards");
        fs::create_dir_all(&cards).unwrap();
        fs::write(cards.join(name), writes.join("\n") + "\n").unwrap();
        bench
    }

    /// Adds a program of this computer to those that the command finds.
    pub fn with_tool(self, name: &str) -> Self {
        symlink(
            Path::new("/usr/bin").join(name),
            self.root.join("bin").join(name),
        )
        .unwrap();
        self
    }

    /// A program of bash that stands in for this one. `$root` is the folder of the test.
    pub fn with_false_tool(self, name: &str, commands: &str) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let tool = self.root.join("bin").join(name);
        let root = self.root.display();
        fs::write(
            &tool,
            format!("#!/usr/bin/bash\nPATH=/usr/bin root='{root}'\n{commands}\n"),
        )
        .unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        self
    }

    /// On each disk, in bytes. A thousand GB if the test says nothing.
    pub fn free_space(mut self, bytes: u64) -> Self {
        self.free_space = bytes;
        self
    }

    /// Runs the command in the folder of the videos, with these lines typed.
    pub fn run<A: AsRef<OsStr>>(&self, arguments: &[A], answers: &str) -> Run {
        self.start(arguments, answers).end()
    }

    /// The same, for a test that acts before the end.
    pub fn start<A: AsRef<OsStr>>(&self, arguments: &[A], answers: &str) -> Running<'_> {
        let before = self.files();
        // What runs in the background, as in tools/check.sh, starts with SIGINT ignored.
        let mut command = Command::new("/usr/bin/env")
            .args(["--default-signal=INT", self.hangup])
            .arg(env!("CARGO_BIN_EXE_pixodrome-converter"))
            .args(arguments)
            .current_dir(self.path(""))
            .env_clear()
            .env("PATH", self.root.join("bin"))
            .env("FAKE_FFMPEG", self.root.join("ffmpeg"))
            .env(COMPUTER, self.root.join("computer"))
            .env(PROCESSORS, self.processors.to_string())
            .env(FREE_SPACE, self.free_space.to_string())
            .env(BLOCKED, self.root.join("blocked"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // It may have ended without asking anything.
        let _ = command.stdin.take().unwrap().write_all(answers.as_bytes());
        Running {
            bench: self,
            before,
            command,
        }
    }

    /// The files of the folder of the videos and of those in it, with their content.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let mut folders = vec![self.path("")];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    // Empty if the test forbids to read it.
                    files.insert(path.clone(), fs::read(&path).unwrap_or_default());
                }
            }
        }
        files
    }

    /// The arguments of each conversion asked to `ffmpeg`.
    pub fn conversions(&self) -> Vec<Vec<OsString>> {
        let mut requests = self.requests();
        // The others only ask something, and write no file.
        requests.retain(|words| !words.iter().any(|word| word == "lavfi" || word == "-"));
        requests
    }

    /// The same for each question to the driver of a graphics card.
    pub fn questions(&self) -> Vec<Vec<OsString>> {
        let mut requests = self.requests();
        requests.retain(|words| words.iter().any(|word| word == "lavfi"));
        requests
    }

    /// How many times `ffprobe` was asked about each image of a whole video.
    pub fn whole_readings(&self) -> usize {
        let has = |words: &[OsString], wanted: &str| words.iter().any(|word| word == wanted);
        let requests = self.all_requests().into_iter();
        requests
            .filter(|words| has(words, "packet=pts_time") && !has(words, "-read_intervals"))
            .count()
    }

    /// Those to `ffmpeg` about a video.
    fn requests(&self) -> Vec<Vec<OsString>> {
        let mut requests = self.all_requests();
        requests.retain(|words| words[0] == "ffmpeg" && words.iter().any(|word| word == "-i"));
        requests
    }

    fn all_requests(&self) -> Vec<Vec<OsString>> {
        use std::os::unix::ffi::OsStringExt;
        let requests = fs::read_dir(self.root.join("ffmpeg/requests")).unwrap();
        let mut requests: Vec<_> = requests.map(|request| request.unwrap().path()).collect();
        requests.sort();
        requests
            .iter()
            .map(|request| {
                let words = fs::read(request).unwrap();
                let words = words.strip_suffix(b"\0").unwrap();
                words
                    .split(|byte| *byte == 0)
                    .map(|word| OsString::from_vec(word.to_vec()))
                    .collect::<Vec<_>>()
            })
            .collect()
    }
}

impl Running<'_> {
    /// Waits until the false `ffmpeg` has written this file, beside the folder of the videos.
    pub fn wait_for(&mut self, name: &str) -> String {
        let file = self.bench.root.join(name);
        loop {
            // Its line is whole.
            if let Ok(content) = fs::read_to_string(&file)
                && content.ends_with('\n')
            {
                return content;
            }
            let ended = self.command.try_wait().unwrap();
            assert!(ended.is_none(), "it ended before {name}: {ended:?}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn signal(&self, name: &str) {
        let process = self.command.id().to_string();
        let sent = Command::new("kill").args(["-s", name, &process]).status();
        assert!(sent.unwrap().success());
    }

    /// Nobody reads what it says any more, as after the closing of a terminal.
    pub fn stop_listening(&mut self) {
        self.command.stdout = None;
        self.command.stderr = None;
    }

    /// The command itself was killed: it gives no result, and can leave an unfinished file.
    pub fn killed(mut self) {
        let ended = self.command.wait().unwrap();
        assert!(!ended.success() && ended.code().is_none(), "{ended}");
    }

    pub fn end(self) -> Run {
        let ended = self.command.wait_with_output().unwrap();
        let after = self.bench.files();
        for (path, content) in &self.before {
            assert_eq!(after.get(path), Some(content), "{} changed", path.display());
        }
        let new_files: Vec<_> = after
            .into_keys()
            .filter(|path| !self.before.contains_key(path))
            .collect();
        for path in &new_files {
            let unfinished = path.extension() == Some(OsStr::new("unfinished"));
            assert!(!unfinished, "{} is left", path.display());
        }
        Run {
            exit: ended.status.code().expect("the command was killed"),
            output: String::from_utf8(ended.stdout).unwrap(),
            errors: String::from_utf8(ended.stderr).unwrap(),
            new_files,
        }
    }
}

/// Whether the request contains these arguments, one after the other.
pub fn asks(request: &[OsString], words: &[&str]) -> bool {
    request.windows(words.len()).any(|part| part == words)
}
