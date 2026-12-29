//! What the control asks the actions plugin, and that it lets nothing through when
//! an answer is missing. The real plugin is tried in `tests/containers/`.

use std::fs;
use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pixodrome_application::check::check;
use pixodrome_application::transaction::{
    Action, InstallOnly, Kernels, PlannedPackage, Record, RemovalCause, Removals,
};

/// What the control wrote for the plugin.
#[derive(Clone, Default)]
struct Requests(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Requests {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A new directory for the control, where only "old" may be removed.
fn directory(test: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("removes"), "old\n").unwrap();
    directory
}

fn reply(domain: &str, key: &str, value: &str) -> String {
    format!(
        r#"{{"op":"reply","requested_op":"get","domain":"{domain}","status":"OK","return":{{"{key}":{value}}}}}"#
    )
}

/// The three replies of the plugin, about these packages: action, name, version.
fn replies(packages: &[(&str, &str, &str)], installonly: &[(&str, &str)], limit: &str) -> String {
    let nevra = |name: &str, evr: &str| format!("{name}-0:{evr}.x86_64");
    let packages: Vec<_> = packages
        .iter()
        .map(|(action, name, evr)| {
            let nevra = nevra(name, evr);
            format!(
                r#"{{"action":"{action}","name":"{name}","arch":"x86_64","evr":"{evr}","full_nevra":"{nevra}"}}"#
            )
        })
        .collect();
    let kernels: Vec<_> = installonly
        .iter()
        .map(|(name, evr)| {
            let nevra = nevra(name, evr);
            format!(r#"{{"name":"{name}","arch":"x86_64","full_nevra":"{nevra}"}}"#)
        })
        .collect();
    let limit = format!(r#"[{{"key":"installonly_limit","value":"{limit}"}}]"#);
    [
        reply(
            "trans_packages",
            "trans_packages",
            &format!("[{}]", packages.join(",")),
        ),
        reply("packages", "packages", &format!("[{}]", kernels.join(","))),
        reply("conf", "keys_val", &limit),
        String::new(),
    ]
    .join("\n")
}

/// The result, what was sent to the plugin, and the record.
fn run(test: &str, replies: String) -> (Result<(), String>, String, Option<Record>) {
    let (directory, requests) = (directory(test), Requests::default());
    let result = check(
        directory.clone(),
        Cursor::new(replies),
        requests.clone(),
        Duration::from_secs(10),
    );
    let sent = String::from_utf8(requests.0.lock().unwrap().clone()).unwrap();
    let record = fs::read_to_string(directory.join("transactions.jsonl")).ok();
    let record = record.map(|line| serde_json::from_str(&line).unwrap());
    (result, sent, record)
}

#[test]
fn accepts_a_declared_removal_and_refuses_another_one() {
    let packages = [("E", "old", "1-1"), ("I", "new", "1-1")];
    let (result, sent, record) = run("declared", replies(&packages, &[], "3"));
    assert_eq!(result, Ok(()));
    assert_eq!(sent.lines().count(), 3);
    assert_eq!(record.unwrap().refusal, None);

    let packages = [("E", "older", "1-1"), ("O", "game", "1-1")];
    let (result, sent, record) = run("refused", replies(&packages, &[], "3"));
    // It is the message that blocks.
    assert_eq!(result, Ok(()));
    let refusal = record.unwrap().refusal.unwrap();
    assert!(refusal.contains("[refused]") && refusal.ends_with(": game, older"));
    let error = format!(r#"{{"args":{{"message":"{refusal}"}},"op":"error"}}"#);
    assert_eq!(sent.lines().nth(3), Some(error.as_str()));
}

#[test]
fn only_the_oldest_kernels_may_leave_when_a_newer_one_comes() {
    let unexpected = |packages: &[_], limit| {
        let installed = [("kernel", "1-1"), ("kernel", "2-1"), ("kernel", "3-1")];
        let (_, _, record) = run("kernels", replies(packages, &installed, limit));
        record.unwrap().transaction
    };
    let (new, old) = (("I", "kernel", "4-1"), ("E", "kernel", "1-1"));
    let transaction = unexpected(&[new, old], "3");
    assert_eq!(transaction.unexpected, [""; 0]);
    assert_eq!(transaction.removed[0].cause, RemovalCause::OldKernel);

    let refused = |packages: &[_], limit| {
        assert_eq!(unexpected(packages, limit).unexpected, ["kernel"]);
    };
    refused(&[old], "3"); // no newer one
    refused(&[new, old, ("E", "kernel", "2-1")], "3"); // DNF would keep it
    refused(&[new, old], "4");
    refused(&[new, old], "0"); // DNF keeps them all
    refused(&[("I", "other", "4-1"), old], "3");
    refused(&[new, ("E", "kernel", "3-1")], "3"); // the newest one
}

/// Those of the new kernel came before it, to build its NVIDIA module.
#[test]
fn the_headers_of_an_old_kernel_leave_with_it() {
    let judged = |packages: &[_]| {
        let names = ["kernel-core", "kernel-devel"];
        let installed = names.map(|name| ["1-1", "2-1", "3-1"].map(|evr| (name, evr)));
        let (_, _, record) = run("headers", replies(packages, &installed.concat(), "3"));
        record.unwrap().transaction
    };
    let (new, old) = (("I", "kernel-core", "4-1"), ("E", "kernel-core", "1-1"));
    let transaction = judged(&[new, old, ("E", "kernel-devel", "1-1")]);
    assert_eq!(transaction.unexpected, [""; 0]);
    assert_eq!(transaction.removed[1].cause, RemovalCause::OldKernel);
    for other in [("E", "kernel-devel", "2-1"), ("E", "kernel-tools", "1-1")] {
        assert_eq!(judged(&[new, old, other]).unexpected, [other.1]);
    }
}

/// A kernel of the archive of Fedora comes, for the NVIDIA driver: DNF keeps all the others.
/// If the driver cannot be built for it, only its headers came, and they leave.
#[test]
fn an_older_kernel_takes_no_other_package_away() {
    let judged = |packages: &[_], limit| {
        let installed = [
            ("kernel-core", "7.4.1-1"),
            ("kernel-devel", "7.4.1-1"),
            ("kernel-core", "7.4.2-1"),
            ("kernel-devel", "7.4.2-1"),
            ("kernel-devel", "7.3.9-1"),
            ("kernel-other-devel", "7.4.1-1"),
        ];
        let (_, _, record) = run("older-kernel", replies(packages, &installed, limit));
        record.unwrap().transaction
    };
    let older = ("I", "kernel-core", "7.3.9-1");
    let transaction = judged(&[older, ("I", "kernel", "7.3.9-1")], "0");
    assert_eq!(transaction.unexpected, [""; 0]);
    assert_eq!(transaction.installed.len(), 2);
    for other in ["7.4.1-1", "7.4.2-1"] {
        let transaction = judged(&[older, ("E", "kernel-core", other)], "0");
        assert_eq!(transaction.unexpected, ["kernel-core"], "{other}");
    }

    let headers = ("E", "kernel-devel", "7.3.9-1");
    let transaction = judged(&[headers], "3");
    assert_eq!(transaction.unexpected, [""; 0]);
    assert_eq!(transaction.removed[0].cause, RemovalCause::Removed);
    // Those of a kernel that is there or that comes, and what is not the headers of a kernel.
    for refused in [
        &[("E", "kernel-devel", "7.4.1-1")][..],
        &[headers, older],
        &[headers, ("E", "kernel-core", "7.4.1-1")],
        &[("E", "kernel-devel", "7.2.1-1")],
        &[("E", "kernel-headers", "7.3.9-1")],
        &[("E", "tool-devel", "7.3.9-1")],
    ] {
        assert_eq!(judged(refused, "3").unexpected.len(), 1, "{refused:?}");
    }
}

/// `make install` or another tool may have brought the running kernel without a package.
#[test]
fn the_headers_of_the_running_kernel_never_leave_without_being_declared() {
    let evr = "7.3.9-300.fc45";
    let nevra = format!("kernel-devel-0:{evr}.x86_64");
    let headers = PlannedPackage {
        action: Action::Remove,
        name: "kernel-devel".into(),
        arch: "x86_64".into(),
        evr: evr.into(),
        full_nevra: nevra.clone(),
    };
    let installed = [InstallOnly {
        name: "kernel-devel".into(),
        arch: "x86_64".into(),
        full_nevra: nevra,
    }];
    let accepts = |running: &str| {
        let kernels = Kernels {
            installed: &installed,
            running,
            default: None,
            limit: 3,
            requires: &|_| Vec::new(),
        };
        let packages = std::slice::from_ref(&headers);
        Record::judge(packages, &kernels, Removals::Declared(&[]), "token")
            .refusal
            .is_none()
    };
    assert!(accepts("7.4.2-300.fc45.x86_64"));
    assert!(!accepts("7.3.9-300.fc45.x86_64"));
}

#[test]
fn neither_the_running_kernel_nor_the_newest_one_is_an_old_one() {
    let nevra = |evr: &str| format!("kernel-core-0:{evr}.x86_64");
    // 10 comes after 9, and a release candidate before its version.
    let versions = ["7.9-300.fc45", "7.10~rc1-1.fc45", "7.10-300.fc45"];
    let installed = versions.map(|evr| InstallOnly {
        name: "kernel-core".into(),
        arch: "x86_64".into(),
        full_nevra: nevra(evr),
    });
    let is_old = |evr: &str, running: &str| {
        let package = |action, evr: &str| PlannedPackage {
            action,
            name: "kernel-core".into(),
            arch: "x86_64".into(),
            evr: evr.into(),
            full_nevra: nevra(evr),
        };
        let packages = [
            package(Action::Install, "7.11-300.fc45"),
            package(Action::Remove, evr),
        ];
        let kernels = Kernels {
            installed: &installed,
            running,
            default: None,
            limit: 3,
            requires: &|_| Vec::new(),
        };
        let record = Record::judge(&packages, &kernels, Removals::Declared(&[]), "token");
        record.refusal.is_none()
    };
    let old = versions.map(|evr| is_old(evr, "7.8-300.fc45.x86_64"));
    assert_eq!(old, [true, true, false]);
    let old = versions.map(|evr| is_old(evr, "7.9-300.fc45.x86_64"));
    assert_eq!(old, [false, true, false]);
}

/// Before the restart that starts it, the kernel kept for the NVIDIA driver is the oldest one,
/// and DNF would remove it first.
#[test]
fn the_default_kernel_never_leaves_even_if_another_one_runs() {
    let package = |action, name: &str, evr: &str| PlannedPackage {
        action,
        name: name.into(),
        arch: "x86_64".into(),
        evr: evr.into(),
        full_nevra: format!("{name}-0:{evr}.x86_64"),
    };
    let names = ["kernel-core", "kernel-devel"];
    let installed = names.map(|name| {
        ["7.2.15-1", "7.3.3-1", "7.3.4-1"].map(|evr| InstallOnly {
            name: name.into(),
            arch: "x86_64".into(),
            full_nevra: format!("{name}-0:{evr}.x86_64"),
        })
    });
    let installed = installed.concat();
    let declared = ["kernel*".to_owned()];
    let judge = |leaving: &[(&str, &str)], default, removals| {
        let kernels = Kernels {
            installed: &installed,
            running: "7.3.4-1.x86_64",
            default,
            limit: 3,
            requires: &|_| Vec::new(),
        };
        let mut packages = names
            .map(|name| package(Action::Install, name, "7.3.6-1"))
            .to_vec();
        packages.extend(
            leaving
                .iter()
                .map(|(name, evr)| package(Action::Remove, name, evr)),
        );
        Record::judge(&packages, &kernels, removals, "token").transaction
    };
    let (kept, other) = (Some("7.2.15-1.x86_64"), Some("7.3.4-1.x86_64"));
    let whole = [("kernel-core", "7.2.15-1"), ("kernel-devel", "7.2.15-1")];
    for removals in [
        Removals::Declared(&[]),
        Removals::Declared(&declared),
        Removals::ToConfirm,
    ] {
        assert_eq!(judge(&whole, kept, removals).unexpected, names);
        assert_eq!(
            judge(&whole[..1], kept, removals).unexpected,
            ["kernel-core"]
        );
        assert_eq!(
            judge(&whole[1..], kept, removals).unexpected,
            ["kernel-devel"]
        );
        // Once another one starts by default, it is an old kernel like any other.
        let transaction = judge(&whole, other, removals);
        assert_eq!(transaction.unexpected, [""; 0]);
        assert!(
            transaction
                .removed
                .iter()
                .all(|one| one.cause == RemovalCause::OldKernel)
        );
        let next = [("kernel-core", "7.3.3-1"), ("kernel-devel", "7.3.3-1")];
        assert_eq!(judge(&next, kept, removals).unexpected, [""; 0]);
    }
}

#[test]
fn lets_nothing_through_without_every_answer() {
    let good = replies(&[("I", "new", "1-1")], &[], "3");
    assert_eq!(run("closed", good.clone()).0, Ok(()));
    let first = good.lines().next().unwrap().to_owned() + "\n";
    for wrong in [
        String::new(),
        "nonsense\n".into(),
        first.clone(),
        good.replacen("\"OK\"", "\"ERROR\"", 1),
        // The plugin leaves out what it does not know.
        good.replacen(r#""evr":"1-1","#, "", 1),
        good.replacen(r#""action":"I""#, r#""action":"X""#, 1),
        good.replace(r#""value":"3""#, r#""value":"""#),
        good.replacen("trans_packages", "packages", 1),
    ] {
        let (result, _, record) = run("closed", wrong.clone());
        assert!(result.is_err(), "{wrong}");
        assert_eq!(record, None, "{wrong}");
    }

    // What may be removed cannot be read.
    for directory in ["/nowhere", "", "relative"] {
        let result = check(
            directory.into(),
            Cursor::new(good.clone()),
            Requests::default(),
            Duration::from_secs(10),
        );
        assert!(result.is_err(), "{directory}");
    }
}

#[test]
fn does_not_wait_for_ever() {
    /// A plugin that never answers.
    struct Silent;
    impl Read for Silent {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            std::thread::sleep(Duration::from_secs(60));
            Ok(0)
        }
    }
    let start = std::time::Instant::now();
    let result = check(
        directory("silent"),
        std::io::BufReader::new(Silent),
        Requests::default(),
        Duration::from_millis(200),
    );
    assert!(result.unwrap_err().contains("no answer"));
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn only_the_running_kernel_is_blocked_when_the_user_confirms_the_removals() {
    let (running, arch) = ("7.0-300.fc45", "x86_64");
    let judge = |removed: &[&str]| {
        let packages = removed.iter().map(|name| PlannedPackage {
            action: Action::Remove,
            name: (*name).into(),
            arch: arch.into(),
            evr: running.into(),
            full_nevra: format!("{name}-0:{running}.{arch}"),
        });
        let packages: Vec<_> = packages.collect();
        let installed = [InstallOnly {
            name: "kernel-core".into(),
            arch: arch.into(),
            full_nevra: format!("kernel-core-0:{running}.{arch}"),
        }];
        let kernels = Kernels {
            installed: &installed,
            running: &format!("{running}.{arch}"),
            default: None,
            limit: 3,
            requires: &|_| Vec::new(),
        };
        Record::judge(&packages, &kernels, Removals::ToConfirm, "token")
    };
    // Tools with the version of the kernel are not the kernel.
    let accepted = judge(&["kernel-tools", "game"]);
    assert_eq!(accepted.refusal, None);
    assert_eq!(accepted.transaction.to_confirm, ["game", "kernel-tools"]);
    let refused = judge(&["kernel-core", "game"]);
    assert_eq!(refused.transaction.unexpected, ["kernel-core"]);
    assert!(refused.refusal.unwrap().ends_with(": kernel-core"));
}

#[test]
fn a_file_of_the_helper_says_that_the_user_confirms_the_removals() {
    let directory = directory("to-confirm");
    fs::write(directory.join("removals-to-confirm"), "").unwrap();
    let requests = Requests::default();
    let result = check(
        directory.clone(),
        Cursor::new(replies(&[("E", "game", "1-1")], &[], "3")),
        requests.clone(),
        Duration::from_secs(10),
    );
    assert_eq!(result, Ok(()));
    let record = fs::read_to_string(directory.join("transactions.jsonl")).unwrap();
    let record: Record = serde_json::from_str(&record).unwrap();
    assert_eq!(record.refusal, None);
    assert_eq!(record.transaction.to_confirm, ["game"]);
}
