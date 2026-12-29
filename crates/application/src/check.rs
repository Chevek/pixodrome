//! The control of one DNF transaction (docs/adr/0007). The actions plugin of
//! libdnf5 starts `pixodrome-transaction-check` once DNF has calculated what it
//! would do, and before it does anything. Whatever goes wrong here must block the
//! transaction: DNF blocks it if the program does not end well.

use std::fs::OpenOptions;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::transaction::{InstallOnly, Kernels, PlannedPackage, Record, Removals};

/// Names the directory of the commands in progress. Every `dnf` started with it is
/// controlled, those of the scripts included. The file for the plugin,
/// `packaging/pixodrome.actions`, names it too.
pub const VARIABLE: &str = "PIXODROME_TRANSACTIONS";

/// In this directory, the packages that may be removed, one per line.
pub(crate) const REMOVES: &str = "removes";
/// In this directory, only for the preliminary update: the user will confirm the removals.
pub(crate) const TO_CONFIRM: &str = "removals-to-confirm";
/// In this directory, what the control wrote: a [`Record`] per line.
pub(crate) const RECORDS: &str = "transactions.jsonl";

/// Without a limit, a plugin that does not answer would block DNF for ever.
pub const LIMIT: Duration = Duration::from_secs(30);

/// Judges the transaction that the plugin describes on `replies`, asked through
/// `requests`, and writes a record of it. Only `Ok` lets the transaction go on, and
/// only if no refusal was sent.
pub fn check(
    directory: PathBuf,
    replies: impl BufRead + Send + 'static,
    requests: impl Write + Send + 'static,
    limit: Duration,
) -> Result<(), String> {
    let (sender, result) = mpsc::channel();
    thread::spawn(move || sender.send(judge(&directory, Plugin { replies, requests })));
    // The program ends right after: the thread that waits ends with it.
    result.recv_timeout(limit).unwrap_or_else(|_| {
        Err(format!(
            "no answer from DNF after {} seconds",
            limit.as_secs()
        ))
    })
}

fn judge<R: BufRead, W: Write>(directory: &Path, mut plugin: Plugin<R, W>) -> Result<(), String> {
    if !directory.is_absolute() {
        return Err(format!("{VARIABLE} does not name a directory"));
    }
    let removes = std::fs::read_to_string(directory.join(REMOVES))
        .map_err(|error| format!("cannot read the declared removals: {error}"))?;
    let declared: Vec<_> = removes.lines().map(str::to_owned).collect();
    let removals = match directory.join(TO_CONFIRM).exists() {
        true => Removals::ToConfirm,
        false => Removals::Declared(&declared),
    };
    let token = directory.file_name().unwrap_or_default().to_string_lossy();

    let output = ["action", "name", "arch", "evr", "full_nevra"];
    let packages: Vec<PlannedPackage> =
        plugin.get("trans_packages", json!({ "output": output }))?;
    let installed: Vec<InstallOnly> = plugin.get(
        "packages",
        json!({
            "output": ["name", "arch", "full_nevra"],
            "filters": [{ "key": "installonly" }, { "key": "installed" }],
            "params": [{ "key": "IGNORE_EXCLUDES" }],
        }),
    )?;
    let running = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map_err(|error| format!("cannot tell the running kernel: {error}"))?;
    let default = default_kernel();
    let kernels = Kernels {
        installed: &installed,
        running: running.trim(),
        default: default.as_deref(),
        limit: plugin.installonly_limit()?,
        requires: &requires,
    };
    let record = Record::judge(&packages, &kernels, removals, &token);

    // Before the refusal: DNF listens to nothing after it.
    write_record(&directory.join(RECORDS), &record)
        .map_err(|error| format!("cannot record the transaction: {error}"))?;
    match record.refusal {
        Some(message) => plugin.send(json!({ "op": "error", "args": { "message": message } })),
        None => Ok(()),
    }
}

/// In a single write: a program in the background may record at the same time.
fn write_record(path: &Path, record: &Record) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(record)?;
    line.push(b'\n');
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(&line)
}

/// The kernel that starts by default, as `uname -r` gives it. `None` without an answer, as with
/// another startup menu than that of Fedora: refusing then would block every update for ever.
fn default_kernel() -> Option<String> {
    let output = Command::new("/usr/bin/grubby")
        .arg("--default-kernel")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let path = String::from_utf8(output.stdout).ok()?;
    // Without a partition for /boot: /boot/boot/vmlinuz-...
    let (_, version) = path.trim().rsplit_once("/vmlinuz-")?;
    output.status.success().then(|| version.to_owned())
}

/// What an installed package requires. Without an answer, nothing: its removal must
/// then be declared.
fn requires(nevra: &str) -> Vec<String> {
    let output = Command::new("/usr/bin/rpm")
        .args(["-q", "--requires", "--", nevra])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match output {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

/// The JSON dialogue with the actions plugin: one line per request, one per reply.
struct Plugin<R, W> {
    replies: R,
    requests: W,
}

impl<R: BufRead, W: Write> Plugin<R, W> {
    fn send(&mut self, request: Value) -> Result<(), String> {
        writeln!(self.requests, "{request}")
            .and_then(|()| self.requests.flush())
            .map_err(|error| format!("cannot write to DNF: {error}"))
    }

    /// The plugin leaves out an attribute that it does not know, without a word:
    /// reading the reply fails then, as every field is needed.
    fn get<T: DeserializeOwned>(&mut self, domain: &str, args: Value) -> Result<T, String> {
        let wrong = |what: &str| format!("DNF gives no {domain}: {what}");
        self.send(json!({ "op": "get", "domain": domain, "args": args }))?;
        let mut line = String::new();
        let read = self.replies.read_line(&mut line);
        read.map_err(|error| wrong(&error.to_string()))?;
        let mut reply: Value =
            serde_json::from_str(&line).map_err(|error| wrong(&error.to_string()))?;
        if reply["status"] != "OK" || reply["domain"] != domain {
            return Err(wrong(&line));
        }
        let key = if domain == "conf" { "keys_val" } else { domain };
        serde_json::from_value(reply["return"][key].take())
            .map_err(|error| wrong(&error.to_string()))
    }

    fn installonly_limit(&mut self) -> Result<usize, String> {
        let values: Vec<Value> = self.get("conf", json!({ "key": "installonly_limit" }))?;
        let value = values.first().and_then(|value| value["value"].as_str());
        value
            .and_then(|value| value.parse().ok())
            .ok_or("DNF gives no installonly_limit".into())
    }
}
