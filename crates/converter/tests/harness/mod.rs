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
use std::process::{Command, Stdio};
use std::{env, fs};

use serde_json::{Value, json};

/// What the `ffmpeg` of RPM Fusion answers, for the codecs of these tests.
const CODECS: &str = "\
Codecs:
 D..... = Decoding supported
 .E.... = Encoding supported
 -------
 DEVIL. dnxhd                VC3/DNxHD
 DEV.LS h264                 H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10 (decoders: h264 h264_qsv) (encoders: libx264 h264_vaapi)
 DEV.LS hevc                 H.265 / HEVC (High Efficiency Video Coding) (decoders: hevc hevc_qsv) (encoders: libx265 hevc_vaapi)
 DEVIL. mjpeg                Motion JPEG
 DEA.L. aac                  AAC (Advanced Audio Coding) (decoders: aac aac_fixed) (encoders: aac)
 DEA.L. mp3                  MP3 (MPEG audio layer 3) (decoders: mp3float mp3) (encoders: libmp3lame)
 DEAI.S pcm_s16le            PCM signed 16-bit little-endian
";

/// The description of a video, as `ffprobe` gives it.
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

/// A folder of videos, and the false tools.
pub struct Bench {
    root: PathBuf,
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
        let bench = Self { root };
        for folder in ["bin", "videos", "ffmpeg/requests", "ffmpeg/fails"] {
            fs::create_dir_all(bench.root.join(folder)).unwrap();
        }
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
        let left: Vec<_> = CODECS.lines().filter(|l| !l.contains(&line)).collect();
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

    /// Commands of bash, in the folder of the videos, in the middle of the conversion.
    pub fn during_conversion(self, commands: &str) -> Self {
        fs::write(self.root.join("ffmpeg/during"), commands).unwrap();
        self
    }

    /// Runs the command in the folder of the videos, with these lines typed.
    pub fn run<A: AsRef<OsStr>>(&self, arguments: &[A], answers: &str) -> Run {
        let before = self.files();
        let mut command = Command::new(env!("CARGO_BIN_EXE_pixodrome-converter"))
            .args(arguments)
            .current_dir(self.path(""))
            .env_clear()
            .env("PATH", self.root.join("bin"))
            .env("FAKE_FFMPEG", self.root.join("ffmpeg"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // It may have ended without asking anything.
        let _ = command.stdin.take().unwrap().write_all(answers.as_bytes());
        let ended = command.wait_with_output().unwrap();

        let after = self.files();
        for (path, content) in &before {
            assert_eq!(after.get(path), Some(content), "{} changed", path.display());
        }
        let new_files: Vec<_> = after
            .into_keys()
            .filter(|path| !before.contains_key(path))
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
            .filter(|words| words[0] == "ffmpeg" && words.iter().any(|word| word == "-i"))
            .collect()
    }
}

/// Whether the request contains these arguments, one after the other.
pub fn asks(request: &[OsString], words: &[&str]) -> bool {
    request.windows(words.len()).any(|part| part == words)
}
