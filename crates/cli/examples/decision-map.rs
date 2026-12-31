//! Asks the real engine what it decides on every simulated computer that differs by its card,
//! its processor, its firmware, its keys, and what is already installed. Writes all the answers
//! in JSON, for tools/decision-map.py, which draws them: the map cannot say anything else than
//! the code.
//!
//!     decision-map [CATALOGUE]
//!
//! CATALOGUE replaces modifications.toml, to see what a decision would change before writing any
//! code.
//!
//! An axis is what changes from a computer to another. Add a value here when the code starts to
//! make a new difference: tools/decision-map.py fails if the value has no name in French.

#[path = "../../engine/tests/fake_machine/mod.rs"]
mod fake_machine;
/// The codes of the documented JSON, to write the same ones.
#[allow(dead_code)]
#[path = "../src/json.rs"]
mod json;

use std::collections::HashMap;
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

use fake_machine::{FakeMachine, enrolled_local_key, unknown_mok};
use pixodrome_engine::{
    Analysis, Catalogue, CatalogueError, ChoiceError, Choices, DRIVER_LOCAL_KEY_CHECK,
    DRIVER_MODULE_CHECK, DRIVER_MODULE_KERNELS, DRIVER_SIGNATURE_CHECK, FORMER_KEY_KERNELS_CHECK,
    KEPT_KERNEL_CHECK, KERNEL_IN_USE_CHECK, Modification, Plan, Refusal, UNFINISHED_DRIVER_CHECK,
    Warning, analyse, compute_plan, load_catalogue,
};
use serde_json::{Value, json};

/// What `json.rs` also writes, but never here.
#[allow(dead_code)]
enum Failure {
    Machine(Refusal),
    UnreadableCatalogue { path: String, error: io::Error },
    Catalogue { path: String, error: CatalogueError },
    Choices(ChoiceError),
}

const CATALOGUE: &str = include_str!("../../../modifications.toml");

/// The computer does not answer. One answer at most is missing in each case.
const UNREADABLE: &str = "unreadable";

/// Each axis with its values, in the order of the numbers of a case.
const AXES: [(&str, &[&str]); 8] = [
    (
        "card",
        &[
            "amd",
            "intel-opencl",
            "intel-recent",
            "intel-old",
            "nvidia-current",
            "nvidia-580",
            "nvidia-too-old",
            "nvidia-unknown",
            "nvidia-two-series",
            "amd+nvidia-current",
            "intel+nvidia-current",
            UNREADABLE,
        ],
    ),
    ("processor", &["v3", "v2", "older", UNREADABLE]),
    (
        "firmware",
        &[
            "bios",
            "no-secure-boot",
            "off",
            "on",
            "setup-mode",
            "off+personal-key",
            "on+personal-key",
            UNREADABLE,
        ],
    ),
    // The local key is the one that akmods made here, with the copy that root left of it.
    ("mok", &["none", "unknown", "local", UNREADABLE]),
    // TPM 2.0 and IOMMU, which Easy Anti-Cheat v2 needs.
    ("protections", &["present", "missing"]),
    (
        "driver",
        &[
            "none",
            "performance",
            "no-module",
            "protected",
            "protected-without-key",
            "rpm-fusion",
        ],
    ),
    // Kept: an older one of Fedora, as the driver is not built for the latest.
    // Unfinished: the latest one waits for its driver, which ran out of space.
    (
        "kernel",
        &["fedora", "kept", "unfinished", "cachyos", "other-cachyos"],
    ),
    (
        "wish",
        &[
            "nothing",
            "protected-games",
            "cachyos",
            "performance",
            "performance+mok",
            "cachyos+performance",
            "obs",
        ],
    ),
];

/// What the map is about. The other modifications do not depend on these axes, except while the
/// NVIDIA driver waits for its repair: `tools/decision-map.py` verifies it.
const CATEGORIES: [&str; 3] = ["graphics", "kernel", "security"];
const ALSO: [&str; 4] = ["ntsync", "terra", "obs-studio", "obs-virtual-camera"];

/// The values of a case, one for each axis.
#[derive(Clone, Copy)]
struct Case([usize; AXES.len()]);

impl Case {
    fn new(mut number: usize) -> Self {
        let mut values = [0; AXES.len()];
        for (value, (_, names)) in values.iter_mut().zip(AXES).rev() {
            *value = number % names.len();
            number /= names.len();
        }
        Self(values)
    }

    fn count() -> usize {
        AXES.iter().map(|(_, names)| names.len()).product()
    }

    fn get(&self, axis: &str) -> &'static str {
        let index = AXES.iter().position(|(name, _)| *name == axis).unwrap();
        AXES[index].1[self.0[index]]
    }

    fn has_current(&self) -> bool {
        self.get("card").contains("nvidia-current") || self.get("card") == "nvidia-two-series"
    }

    fn has_580(&self) -> bool {
        ["nvidia-580", "nvidia-two-series"].contains(&self.get("card"))
    }

    /// The drivers "Performance" and "Protected Games" for this card.
    fn drivers(&self) -> Option<[&'static str; 2]> {
        if self.has_current() {
            Some(["nvidia-driver", "nvidia-signed"])
        } else if self.has_580() {
            Some(["nvidia-driver-580xx", "nvidia-signed-580xx"])
        } else {
            None
        }
    }

    /// Whether one is already there.
    fn has_cachyos(&self) -> bool {
        self.get("kernel").ends_with("cachyos")
    }

    /// The only CachyOS kernel that the catalogue has for this computer.
    fn cachyos(&self) -> Option<&'static str> {
        match self.get("processor") {
            "older" | UNREADABLE => None,
            _ if self.has_580() => Some("kernel-cachyos-lts"),
            "v2" => Some("kernel-cachyos-lts"),
            _ if self.has_current() => Some("kernel-cachyos-gcc"),
            _ => Some("kernel-cachyos-lto"),
        }
    }

    /// Whether this computer can exist, and the wish has a meaning there.
    fn exists(&self) -> bool {
        let has_keys = !["bios", "no-secure-boot"].contains(&self.get("firmware"));
        let doubts = AXES.iter().filter(|(axis, _)| self.get(axis) == UNREADABLE);
        let driver = self.get("driver");
        let wish = self.get("wish");
        doubts.count() <= 1
            && (has_keys || self.get("mok") == "none")
            && (self.get("firmware") != UNREADABLE || self.get("mok") == "none")
            && (self.get("firmware") != "bios" || self.get("protections") == "present")
            && (driver == "none" || self.drivers().is_some())
            && (driver != "protected-without-key" || has_keys)
            && match self.get("kernel") {
                "fedora" => true,
                "kept" | "unfinished" => driver == "performance",
                _ => self.cachyos().is_some(),
            }
            && (!wish.contains("cachyos") || self.cachyos().is_some())
            // The other card only adds its codecs: the same decisions everywhere, checked on all the
            // computers on 29/12/2026. A third of the time went there.
            && (!self.get("card").contains('+') || driver == "none" && self.get("kernel") == "fedora")
            && (!wish.contains("performance") || self.drivers().is_some())
    }

    fn machine(&self, catalogue: &Catalogue) -> FakeMachine {
        const V2: &str = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3";
        const V3: &str = "abm avx avx2 bmi1 bmi2 f16c fma movbe xsave";
        let cards = self.get("card").split('+');
        let cards = cards.flat_map(|card| match card {
            "amd" => vec![("0x1002", "0x744c")],
            "intel-opencl" | "intel" => vec![("0x8086", "0xe20b")],
            "intel-recent" => vec![("0x8086", "0x1912")],
            "intel-old" => vec![("0x8086", "0x0412")],
            "nvidia-current" => vec![("0x10de", "0x2b85")],
            "nvidia-580" => vec![("0x10de", "0x1b81")],
            "nvidia-too-old" => vec![("0x10de", "0x1184")],
            "nvidia-unknown" => vec![("0x10de", "0xffff")],
            "nvidia-two-series" => vec![("0x10de", "0x2b85"), ("0x10de", "0x1b81")],
            UNREADABLE => Vec::new(),
            _ => unreachable!("{card}"),
        });
        let cards: Vec<_> = cards.map(|(vendor, id)| (vendor, id, "0x030000")).collect();
        let flags = match self.get("processor") {
            "v3" => format!("{V2} {V3}"),
            "v2" => V2.into(),
            _ => "pni ssse3".into(),
        };
        let list = match self.get("mok") {
            "local" => enrolled_local_key(),
            _ => unknown_mok(),
        };
        let mok = (self.get("mok") != "none").then_some(&list[..]);
        let has_protections = self.get("protections") == "present";
        let some = |name: &'static str| Vec::from_iter(has_protections.then_some(name));
        let mut machine = FakeMachine::fedora("45", "GNOME")
            .made_by("Somebody", "Somebody", 3, "")
            .dir("/sys/class/tpm", &some("tpm0"))
            .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
            .dir("/sys/class/iommu", &some("ivhd0"))
            .dir("/sys/firmware/acpi/tables", &[])
            .file("/proc/self/mounts", "/dev/sda3 / btrfs rw 0 0\n")
            .other_commands(1);
        // Without these, the simulated computer refuses to answer.
        if self.get("card") != UNREADABLE {
            machine = machine.pci(&cards);
        }
        if self.get("processor") != UNREADABLE {
            machine = machine.file("/proc/cpuinfo", &format!("flags : {flags}\n"));
        }
        let firmware = self.get("firmware");
        machine = match firmware {
            "bios" => machine.dir("/sys/firmware/efi", &[]),
            "no-secure-boot" => machine
                .without_secure_boot()
                .unreadable_dir("/sys/firmware/efi/mok-variables", io::ErrorKind::NotFound),
            "setup-mode" => machine.setup_mode(mok),
            UNREADABLE => machine,
            _ => machine.secure_boot(firmware.starts_with("on"), mok),
        };
        if self.get("mok") == UNREADABLE {
            const MOK_LIST: &str =
                "/sys/firmware/efi/efivars/MokListRT-605dab50-e046-4300-abb6-3dd810dd8b23";
            machine = machine.unreadable(MOK_LIST, io::ErrorKind::PermissionDenied);
        }
        if self.get("mok") == "local" {
            machine = machine.local_key();
        }
        if self.has_cachyos() {
            machine = machine.dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.fc45.x86_64"]);
        }
        let has_personal_key = firmware.ends_with("personal-key");
        if has_personal_key {
            machine = machine.personal_key();
            let mut leftovers = catalogue.leftovers.iter();
            let leftover = leftovers.find(|l| l.id == "former-personal-key").unwrap();
            machine.change_command(&leftover.check, 0, "");
        }
        self.install(&machine, catalogue, has_personal_key);
        machine
    }

    /// What is already there: the answers of the checks of the catalogue.
    fn install(&self, machine: &FakeMachine, catalogue: &Catalogue, has_personal_key: bool) {
        let find = |id: &str| {
            let mut modifications = catalogue.modifications.iter();
            modifications.find(|m| m.id == id).unwrap()
        };
        let succeed = |script: &Option<String>| {
            machine.change_command(script.as_ref().unwrap(), 0, "");
        };
        let applied = |id: &str| succeed(&find(id).check);
        let found = |id: &str| {
            let mut leftovers = catalogue.leftovers.iter();
            let leftover = leftovers.find(|l| l.id == id).unwrap();
            machine.change_command(&leftover.check, 0, "");
        };
        // Signed by the former personal key, by the local one, or by an unknown one.
        let accepts_driver = has_personal_key || ["unknown", "local"].contains(&self.get("mok"));
        if let Some([performance, protected]) = self.drivers() {
            match self.get("driver") {
                "performance" => {
                    succeed(&find(performance).check);
                    if accepts_driver {
                        succeed(&find(performance).check_signer);
                    }
                }
                "no-module" => {
                    succeed(&find(performance).check_in_place);
                    if accepts_driver {
                        succeed(&find(performance).check_signer);
                    }
                    machine.change_command(DRIVER_MODULE_CHECK, 1, "");
                    machine.change_output(DRIVER_MODULE_KERNELS, "7.3.10-300.fc45.x86_64\n");
                }
                "protected" => {
                    applied(protected);
                    applied("universal-blue-key");
                }
                // Its request on the MOK screen was lost, or waits for its answer.
                "protected-without-key" => applied(protected),
                "rpm-fusion" => found("nvidia-rpmfusion"),
                _ => {}
            }
        }
        let is_accepted = match self.get("driver") {
            "performance" | "rpm-fusion" => accepts_driver,
            "protected" => true,
            _ => false,
        };
        machine.change_command(DRIVER_SIGNATURE_CHECK, i32::from(!is_accepted), "");
        let has_local_key = self.get("mok") == "local";
        machine.change_command(DRIVER_LOCAL_KEY_CHECK, i32::from(!has_local_key), "");
        match self.get("kernel") {
            "cachyos" => {
                applied(self.cachyos().unwrap());
                applied("kernel-cachyos-default");
            }
            "other-cachyos" => found("other-cachyos-kernel"),
            "kept" => machine.change_output(KEPT_KERNEL_CHECK, "7.3.8-300 7.4.1-300 580.196.11"),
            "unfinished" => {
                let [performance, _] = self.drivers().unwrap();
                let check = find(performance).check.as_ref().unwrap();
                machine.change_command(check, 1, "");
                succeed(&find(performance).check_in_place);
                let found = "7.4.1-300 7.3.8-300 cut-short /tmp 2988441600 3145728000 -";
                machine.change_output(UNFINISHED_DRIVER_CHECK, found);
            }
            _ => {}
        }
        if self.has_cachyos() {
            // The local key signs it as it is installed.
            machine.change_command(KERNEL_IN_USE_CHECK, i32::from(!has_local_key), "");
            if has_personal_key {
                machine.change_command(FORMER_KEY_KERNELS_CHECK, 0, "");
            }
            if has_local_key {
                applied("kernel-cachyos-local-signing");
            }
        }
    }

    /// What the interface would send for this wish. The plan itself says what to add for the
    /// protected games, once the local key is there.
    fn added(&self, without_wish: &Plan) -> Vec<String> {
        let wish = self.get("wish");
        let proposed = without_wish
            .warnings
            .iter()
            .find_map(|warning| match warning {
                Warning::ProtectedGamesOnRequest { add } => Some(add),
                _ => None,
            });
        if let (Some(add), "protected-games") = (proposed, wish) {
            return add.clone();
        }
        let [performance, protected] = self.drivers().map_or([None; 2], |ids| ids.map(Some));
        let ids = match wish {
            "protected-games" => [Some("eac-boot-entry"), protected],
            "cachyos" => [self.cachyos(), None],
            "performance" => [performance, None],
            "performance+mok" => [performance, Some("secure-boot-mok")],
            "cachyos+performance" => [self.cachyos(), performance],
            "obs" => [Some("obs-studio"), None],
            _ => [None; 2],
        };
        ids.into_iter().flatten().map(str::to_owned).collect()
    }
}

/// What the map shows of a plan, each part as a text in JSON: retained, excluded, leftovers,
/// warnings, and the modifications that the map is not about.
type Summary = [Vec<String>; 5];

fn summary(catalogue: &Catalogue, analysis: &Analysis, added: &[String]) -> Summary {
    let choices = Choices {
        added: added.to_vec(),
        refused: Vec::new(),
    };
    let plan = match compute_plan(catalogue, analysis, &choices) {
        Ok(plan) => plan,
        Err(error) => panic!("{added:?}: {error:?}"),
    };
    summary_of(&plan)
}

fn summary_of(plan: &Plan) -> Summary {
    let is_shown = |m: &Modification| {
        let category = m.category.as_deref().unwrap_or_default();
        CATEGORIES.contains(&category) || ALSO.contains(&m.id.as_str())
    };
    let retained = plan.retained.iter().filter(|r| is_shown(r.modification));
    let retained = retained.map(|r| {
        let state = json::state(&r.state, None)["code"].clone();
        let reason = json::retained_reason(&r.reason);
        json!({ "id": r.modification.id, "reason": reason, "state": state, "to_run": r.to_run() })
    });
    let excluded = plan.excluded.iter().filter(|e| is_shown(e.modification));
    let excluded = excluded.map(|e| {
        let state = e
            .state
            .as_ref()
            .map(|s| json::state(s, None)["code"].clone());
        let reasons = [&e.reason].into_iter().chain(&e.other_reasons);
        let reasons: Vec<_> = reasons.map(json::excluded_reason).collect();
        json!({ "id": e.modification.id, "reasons": reasons, "state": state })
    });
    let leftovers = plan.leftovers.iter().map(|planned| {
        let leftover = json::leftover(planned);
        json!({ "id": leftover["id"], "outcome": leftover["outcome"] })
    });
    let others = plan.retained.iter().filter(|r| !is_shown(r.modification));
    let text = |value: Value| value.to_string();
    [
        retained.map(text).collect(),
        excluded.map(text).collect(),
        leftovers.map(text).collect(),
        plan.warnings.iter().map(json::warning).map(text).collect(),
        others.map(|r| text(json!(r.modification.id))).collect(),
    ]
}

/// Texts that come back often: each is written once, and named by its number.
#[derive(Default)]
struct Numbers<T>(HashMap<T, usize>);

impl<T: Eq + std::hash::Hash> Numbers<T> {
    fn of(&mut self, item: T) -> usize {
        let next = self.0.len();
        *self.0.entry(item).or_insert(next)
    }

    fn in_order(self) -> Vec<T> {
        let mut items: Vec<_> = self.0.into_iter().collect();
        items.sort_by_key(|(_, number)| *number);
        items.into_iter().map(|(item, _)| item).collect()
    }
}

/// This catalogue cannot be used.
fn stop(path: &str, error: &dyn std::fmt::Display) -> ! {
    eprintln!("{path}: {error}");
    std::process::exit(1);
}

fn main() {
    let path = std::env::args().nth(1);
    let name = path.as_deref().unwrap_or("modifications.toml");
    let source = match &path {
        Some(path) => std::fs::read_to_string(path).unwrap_or_else(|error| stop(name, &error)),
        None => CATALOGUE.into(),
    };
    let catalogue = load_catalogue(&source).unwrap_or_else(|error| stop(name, &error));
    // One machine serves all the wishes, the last axis.
    let wishes = AXES.last().unwrap().1.len();
    let next = AtomicUsize::new(0);
    let answers = Mutex::new(Vec::new());
    let work = || {
        let mut found = Vec::new();
        loop {
            let first = next.fetch_add(wishes, Ordering::Relaxed);
            if first >= Case::count() {
                break;
            }
            let case = Case::new(first);
            if !case.exists() {
                continue;
            }
            let machine = case.machine(&catalogue);
            let mut analysis = analyse(&machine).unwrap();
            analysis.check_states(&machine, &catalogue);
            let alone = compute_plan(&catalogue, &analysis, &Choices::default()).unwrap();
            for number in first..first + wishes {
                let case = Case::new(number);
                if !case.exists() {
                    continue;
                }
                let added = case.added(&alone);
                let answer = if added.is_empty() {
                    summary_of(&alone)
                } else {
                    summary(&catalogue, &analysis, &added)
                };
                found.push((number, added, answer));
            }
        }
        let mut answers = answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.append(&mut found);
    };
    thread::scope(|scope| {
        // The engine starts its own threads for each computer.
        let workers = thread::available_parallelism().map_or(4, |n| n.get().div_ceil(2));
        for _ in 0..workers {
            scope.spawn(work);
        }
    });
    let mut answers = answers.into_inner().unwrap();
    answers.sort();

    let (mut texts, mut plans) = (Numbers::default(), Numbers::default());
    let cases: Vec<_> = answers
        .into_iter()
        .map(|(case, added, answer)| {
            let plan = answer.map(|part| part.into_iter().map(|t| texts.of(t)).collect::<Vec<_>>());
            json!([case, plans.of(plan), added])
        })
        .collect();
    let axes = AXES.map(|(name, values)| json!({ "name": name, "values": values }));
    let (axes, cases, plans) = (json!(axes), json!(cases), json!(plans.in_order()));
    let texts = texts.in_order().join(",");
    println!(r#"{{"axes":{axes},"cases":{cases},"plans":{plans},"texts":[{texts}]}}"#);
}
