//! The plan of the real catalogue on the delicate machines of the spec.

mod fake_machine;

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use fake_machine::{
    FakeMachine, LOCAL_CERTIFICATE, LOCAL_KEY_CHECK, enrolled_local_key, unknown_mok,
};
use pixodrome_engine::{
    ActionKind, Analysis, Answer, Catalogue, ChoiceError, Choices, DRIVER_MODULE_CHECK,
    DRIVER_MODULE_KERNELS, DRIVER_SIGNATURE_CHECK, Detection, Disposition, EXPECTED_RESTART,
    ExcludedReason, FORMER_KEY_KERNELS_CHECK, FORMER_LOCAL_KEY, FORMER_PERSONAL_KEY, FedoraDefault,
    KERNEL_IN_USE_CHECK, KernelRefusal, LOCAL_KEY, LeftInPlaceReason, LeftoverOutcome,
    LeftoverRole, Machine, Modification, Objection, Obstacle, OlderKernelPossible, Plan,
    REBUILD_DRIVER, RefusedKernels, RetainedReason, Role, SecureBootEffect, SecureBootState,
    SoftwareLoss, StartingKernel, State, TakesEffect, UndeterminedReason, Warning, WayOut, analyse,
    compute_plan, load_catalogue, notices_here, objections, precautions, uninstall_objections,
    user_data,
};

const V2_FLAGS: &str = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3";
const V3_FLAGS: &str = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 \
    abm avx avx2 bmi1 bmi2 f16c fma movbe xsave";

const RADEON_RX_7900: &str = "0x744c";
const RTX_5090: &str = "0x2b85";
const GTX_1070: &str = "0x1b81";
/// In no list: more recent than them.
const UNKNOWN_NVIDIA: &str = "0xffff";

/// A machine with TPM 2.0, IOMMU and no modification applied.
fn machine(card: &str, flags: &str, secure_boot: bool) -> FakeMachine {
    let vendor = if card == RADEON_RX_7900 {
        "0x1002"
    } else {
        "0x10de"
    };
    FakeMachine::fedora("45", "GNOME")
        .pci(&[(vendor, card, "0x030000")])
        .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
        .secure_boot(secure_boot, None)
        .dir("/sys/class/tpm", &["tpm0"])
        .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
        .dir("/sys/class/iommu", &["ivhd0"])
        .other_commands(1)
}

fn catalogue() -> Catalogue {
    load_catalogue(include_str!("../../../modifications.toml")).unwrap()
}

/// The decision about the kernel, the driver and the key finds its entries by their role.
#[test]
fn the_catalogue_carries_out_every_step_of_the_decision() {
    let catalogue = catalogue();
    let modifications = catalogue.modifications.iter();
    let roles = modifications.filter_map(|m| m.role.map(|role| (role, m.id.as_str())));
    let found: Vec<_> = roles.collect();
    assert_eq!(
        found,
        [
            (Role::EnrolLocalKey, "secure-boot-mok"),
            (Role::EnrolUniversalBlueKey, "universal-blue-key"),
            (Role::PerformanceDriver, "nvidia-driver"),
            (Role::PerformanceDriver580, "nvidia-driver-580xx"),
            (Role::ProtectedDriver, "nvidia-signed"),
            (Role::ProtectedDriver580, "nvidia-signed-580xx"),
            (Role::InstallCachyosLto, "kernel-cachyos-lto"),
            (Role::InstallCachyosGcc, "kernel-cachyos-gcc"),
            (Role::InstallCachyosLts, "kernel-cachyos-lts"),
            (Role::SignCachyos, "kernel-cachyos-local-signing"),
            (Role::CachyosByDefault, "kernel-cachyos-default"),
            (Role::FedoraByDefault, "kernel-fedora-default"),
            (Role::RemoveLocalKey, "akmods-key-removal"),
            (Role::AddEacEntry, "eac-boot-entry"),
        ]
    );
    let leftovers = catalogue.leftovers.iter();
    let roles = leftovers.filter_map(|l| l.role.map(|role| (role, l.id.as_str())));
    let found: Vec<_> = roles.collect();
    assert_eq!(
        found,
        [
            (LeftoverRole::OtherCachyos, "other-cachyos-kernel"),
            (LeftoverRole::OtherDriver, "nvidia-rpmfusion"),
        ]
    );
}

/// Those of Fedora and of RPM Fusion that need it, whatever the version of Fedora.
const OBS_OF_FEDORA: [&str; 12] = [
    "obs-studio",
    "obs-studio-devel",
    "obs-studio-libs",
    "obs-studio-plugin-browser",
    "obs-studio-plugin-distroav",
    "obs-studio-plugin-droidcam",
    "obs-studio-plugin-pwvideo",
    "obs-studio-plugin-vaapi",
    "obs-studio-plugin-vkcapture",
    "obs-studio-plugin-vlc-video",
    "obs-studio-plugin-webkitgtk",
    "obs-studio-plugin-x264",
];

/// What the virtual camera brings to be built on this computer, and that leaves with it.
const CAMERA_REMOVES: [&str; 5] = [
    "v4l2loopback*",
    "akmod-v4l2loopback",
    "kmod-v4l2loopback*",
    "akmods",
    "kernel-devel-matched",
];

/// Whoever installed it: its package or its Flatpak alone tells it, and the user can see whether it is open.
#[test]
fn each_software_is_uninstalled_only_once_installed_and_closed() {
    let catalogue = catalogue();
    let software = catalogue.modifications.iter().filter(|m| m.is_software());
    let software: Vec<_> = software.map(|m| m.id.as_str()).collect();
    // Each of the second, the third and the sixth has its file of tests.
    assert_eq!(
        software,
        [
            "steam",
            "epic-games",
            "davinci-resolve",
            "pixodrome-converter",
            "obs-studio",
            "obs-virtual-camera",
            "openrgb",
            "fastfetch"
        ]
    );
    for (id, is_installed, is_open, removes) in [
        (
            "steam",
            "rpm -q steam",
            "pgrep -x steam",
            &["steam", "steam-arch-transition"][..],
        ),
        (
            "obs-studio",
            "command -v flatpak > /dev/null || exit 1\n\
             /usr/libexec/pixodrome/pixodrome-flatpak-from flathub com.obsproject.Studio",
            "pgrep -x obs",
            &[
                &OBS_OF_FEDORA[..],
                &["obs-studio-plugin-vkcapture-hook-libs"],
                &CAMERA_REMOVES[..],
            ]
            .concat(),
        ),
        (
            "openrgb",
            "rpm -q openrgb",
            r"ps -C openrgb -o unit= | grep -qvE '^ *openrgb\.service *$'",
            &["openrgb"],
        ),
        (
            "fastfetch",
            "rpm -q fastfetch",
            "pgrep -x fastfetch",
            &["fastfetch"],
        ),
        (
            "pixodrome-converter",
            "rpm -q pixodrome-converter",
            "pgrep -x pixodrome-conve",
            &["pixodrome-converter"],
        ),
    ] {
        let found = |installed, open| {
            // No other form of it either.
            let machine = FakeMachine::fedora("45", "GNOME")
                .other_commands(1)
                .command(is_installed, installed, "")
                .command(is_open, open, "");
            let run = |script: &str, limit| machine.run(script, limit);
            uninstall_objections(&[id], &catalogue, &run)
        };
        let id = id.to_owned();
        assert_eq!(found(0, 1), []);
        assert_eq!(found(0, 0), [Objection::SoftwareOpen { id: id.clone() }]);
        assert_eq!(found(1, 0), [Objection::NotInstalled { id: id.clone() }]);
        let step = catalogue.uninstall_step(&id).unwrap();
        assert_eq!(step.removes(), removes);
        if id != "obs-studio" {
            assert_eq!(
                step.commands().map(str::trim),
                Some(&*format!("dnf remove -y {id}"))
            );
        }
    }
    // Nothing says whether an app uses the virtual camera. That it leaves before OBS Studio:
    // `tests/obs-studio.sh`.
    let camera = catalogue.uninstall_step("obs-virtual-camera").unwrap();
    let command = "/usr/libexec/pixodrome/pixodrome-camera remove";
    assert_eq!(camera.commands().map(str::trim), Some(command));
    assert_eq!(camera.removes(), CAMERA_REMOVES);
    // What replaces the OBS Studio of Fedora removes the same packages.
    let mut software = catalogue.modifications.iter();
    let obs = software.find(|m| m.id == "obs-studio").unwrap();
    assert_eq!(obs.removes, OBS_OF_FEDORA);
    for other in catalogue.modifications.iter().filter(|m| !m.is_software()) {
        assert!(catalogue.uninstall_step(&other.id).is_none());
    }
}

/// `tests/user-data.sh` tries what finds the folders of Steam.
#[test]
fn each_software_says_where_the_data_of_the_user_are() {
    let catalogue = catalogue();
    let software = catalogue.modifications.iter().filter(|m| m.is_software());
    let software = software.map(|m| (m.id.as_str(), m.uninstall.as_ref().unwrap()));
    for (id, uninstall) in software {
        let places: &[&str] = match id {
            "steam" => &["~/.local/share/Steam", "~/.steam"],
            "epic-games" => &["~/Games", "~/.local/share/com.epicgames.eglv2"],
            "obs-studio" => &["~/.var/app/com.obsproject.Studio", "~/.config/obs-studio"],
            "openrgb" => &["~/.config/OpenRGB", "/etc/openrgb"],
            "fastfetch" => &[
                "~/.config/fastfetch",
                "~/fastfetch",
                "~/.local/share/fastfetch",
            ],
            // The videos that it converts are wherever the user has them: its notice says it.
            "obs-virtual-camera" | "pixodrome-converter" => &[],
            // The others are where the folders of the user are: `tests/davinci-resolve.sh`.
            "davinci-resolve" => &[
                "~/DaVinci Resolve Media",
                "~/.local/share/DaVinciResolve/configs",
                "~/.local/share/DaVinciResolve/Fusion",
                "~/.local/share/DaVinciResolve/Added LUTs",
            ],
            _ => panic!("{id}: where are its data?"),
        };
        // All of them are there, in the home directory of alice.
        let machine = places.iter().fold(
            FakeMachine::fedora("45", "GNOME").other_commands(0),
            |machine, place| {
                let script = "/usr/libexec/pixodrome/pixodrome-user-data";
                let real = place.replace('~', "/home/alice");
                machine
                    .printing_command(
                        &format!("{script} places '{place}'"),
                        &format!("{real}\0{real}\0"),
                    )
                    .printing_command(&format!("{script} size '{real}'"), "1\n")
            },
        );
        let data = user_data(uninstall, &machine);
        let found: Vec<_> = data.iter().map(|d| d.path.clone().unwrap()).collect();
        let expected = places.iter().map(|place| place.replace('~', "/home/alice"));
        assert_eq!(found, Vec::from_iter(expected), "{id}");
        assert!(data.iter().all(|data| data.bytes == Some(1)), "{id}");
    }
}

fn analysis(machine: &FakeMachine, catalogue: &Catalogue) -> Analysis {
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, catalogue);
    analysis
}

fn plan_with<'a>(
    catalogue: &'a Catalogue,
    machine: &FakeMachine,
    added: &[&str],
    refused: &[&str],
) -> Plan<'a> {
    let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    let choices = Choices {
        added: owned(added),
        refused: owned(refused),
    };
    let mut plan = compute_plan(catalogue, &analysis(machine, catalogue), &choices).unwrap();
    // It comes with every driver to build: kept_kernel.rs tests it.
    plan.warnings
        .retain(|warning| !matches!(warning, Warning::OlderKernelPossible { .. }));
    plan
}

/// The modifications on which the machines of the spec differ.
const DELICATE: [&str; 13] = [
    "secure-boot-mok",
    SIGNED_KEY,
    "nvidia-driver",
    "nvidia-driver-580xx",
    "nvidia-signed",
    "nvidia-signed-580xx",
    REMOVAL,
    "cuda",
    "cuda-580xx",
    "kernel-cachyos-lto",
    "kernel-cachyos-gcc",
    "kernel-cachyos-lts",
    "eac-boot-entry",
];

/// Those that the plan retains.
fn delicate(plan: &Plan) -> Vec<String> {
    let ids = plan.retained.iter().map(|r| r.modification.id.clone());
    ids.filter(|id| DELICATE.contains(&id.as_str())).collect()
}

/// Those that the plan retains, or that wait for the local key.
fn decided(plan: &Plan) -> Vec<String> {
    let planned = [delicate(plan), after_the_local_key(plan)].concat();
    let ids = DELICATE.iter().map(|id| id.to_string());
    ids.filter(|id| planned.contains(id)).collect()
}

/// Those that wait until the local key is enrolled.
fn after_the_local_key(plan: &Plan) -> Vec<String> {
    let excluded = plan.excluded.iter();
    excluded
        .filter(|e| matches!(e.reason, ExcludedReason::AwaitingLocalKey { .. }))
        .map(|e| e.modification.id.clone())
        .collect()
}

fn reason<'p>(plan: &'p Plan, id: &str) -> &'p ExcludedReason {
    let mut excluded = plan.excluded.iter();
    &excluded.find(|e| e.modification.id == id).unwrap().reason
}

fn reasons(plan: &Plan, id: &str) -> Vec<ExcludedReason> {
    let mut excluded = plan.excluded.iter();
    let excluded = excluded.find(|e| e.modification.id == id).unwrap();
    let main = std::iter::once(&excluded.reason);
    main.chain(&excluded.other_reasons).cloned().collect()
}

fn retained_reason<'p>(plan: &'p Plan, id: &str) -> &'p RetainedReason {
    let mut retained = plan.retained.iter();
    &retained.find(|r| r.modification.id == id).unwrap().reason
}

#[test]
fn gives_the_results_that_the_spec_expects() {
    let catalogue = catalogue();
    let amd_signed = ["secure-boot-mok", "kernel-cachyos-lto"];
    for (name, machine, added, expected) in [
        (
            "current NVIDIA",
            machine(RTX_5090, V3_FLAGS, false),
            &[][..],
            &["nvidia-driver", "cuda"][..],
        ),
        (
            "current NVIDIA, CachyOS",
            machine(RTX_5090, V3_FLAGS, false),
            &["kernel-cachyos-gcc"],
            &["nvidia-driver", "cuda", "kernel-cachyos-gcc"],
        ),
        (
            "current NVIDIA, Protected Games",
            machine(RTX_5090, V3_FLAGS, false),
            &["nvidia-signed"],
            &["nvidia-signed", "eac-boot-entry"],
        ),
        (
            "current NVIDIA, Secure Boot",
            machine(RTX_5090, V3_FLAGS, true),
            &[],
            &[SIGNED_KEY, "nvidia-signed", "eac-boot-entry"],
        ),
        (
            "AMD, Secure Boot",
            machine(RADEON_RX_7900, V3_FLAGS, true),
            &[],
            &["eac-boot-entry"],
        ),
        (
            "AMD, Secure Boot, CachyOS",
            machine(RADEON_RX_7900, V3_FLAGS, true),
            &["kernel-cachyos-lto"],
            &amd_signed,
        ),
        (
            "AMD",
            machine(RADEON_RX_7900, V3_FLAGS, false),
            &[],
            &["eac-boot-entry"],
        ),
        (
            "current NVIDIA, Secure Boot, unknown MOK",
            machine(RTX_5090, V3_FLAGS, true).secure_boot(true, Some(&unknown_mok())),
            &[],
            &[],
        ),
        (
            "AMD, Secure Boot, unknown MOK",
            machine(RADEON_RX_7900, V3_FLAGS, true).secure_boot(true, Some(&unknown_mok())),
            &["kernel-cachyos-lto"],
            &amd_signed,
        ),
        // The same rules for the 580 series and for an older processor.
        (
            "NVIDIA 580",
            machine(GTX_1070, V3_FLAGS, false),
            &[],
            &["nvidia-driver-580xx", "cuda-580xx"],
        ),
        (
            "NVIDIA 580, v2",
            machine(GTX_1070, V2_FLAGS, false),
            &["kernel-cachyos-lts"],
            &["nvidia-driver-580xx", "cuda-580xx", "kernel-cachyos-lts"],
        ),
        (
            "NVIDIA 580, older than v2",
            machine(GTX_1070, "pni ssse3", false),
            &[],
            &["nvidia-driver-580xx", "cuda-580xx"],
        ),
        (
            "NVIDIA 580, Secure Boot",
            machine(GTX_1070, V3_FLAGS, true),
            &[],
            &[SIGNED_KEY, "nvidia-signed-580xx", "eac-boot-entry"],
        ),
        (
            "NVIDIA, v2",
            machine(RTX_5090, V2_FLAGS, false),
            &["kernel-cachyos-lts"],
            &["nvidia-driver", "cuda", "kernel-cachyos-lts"],
        ),
        (
            "NVIDIA, v2, Secure Boot",
            machine(RTX_5090, V2_FLAGS, true),
            &[],
            &[SIGNED_KEY, "nvidia-signed", "eac-boot-entry"],
        ),
        (
            "AMD, v2, Secure Boot",
            machine(RADEON_RX_7900, V2_FLAGS, true),
            &["kernel-cachyos-lts"],
            &["secure-boot-mok", "kernel-cachyos-lts"],
        ),
        // The "Performance" driver needs the local key with Secure Boot.
        (
            "current NVIDIA, Secure Boot, Performance",
            machine(RTX_5090, V3_FLAGS, true),
            &["nvidia-driver"],
            &["secure-boot-mok", "nvidia-driver", "cuda"],
        ),
        (
            "current NVIDIA, Secure Boot, Performance with a MOK",
            machine(RTX_5090, V3_FLAGS, true),
            &["nvidia-driver", "secure-boot-mok"],
            &["secure-boot-mok", "nvidia-driver", "cuda"],
        ),
    ] {
        let plan = plan_with(&catalogue, &machine, added, &[]);
        assert_eq!(decided(&plan), expected, "{name}");
    }
}

/// The kernel of Fedora has the module too: it does not come with those of CachyOS.
#[test]
fn ntsync_comes_with_every_kernel() {
    let catalogue = catalogue();
    let kernels = [
        "kernel-cachyos-lto",
        "kernel-cachyos-gcc",
        "kernel-cachyos-lts",
    ];
    for card in [RADEON_RX_7900, RTX_5090, GTX_1070] {
        let machine = machine(card, V3_FLAGS, false);
        for refused in [&[][..], &kernels[..]] {
            let plan = plan_with(&catalogue, &machine, &[], refused);
            let reason = retained_reason(&plan, "ntsync");
            assert_eq!(*reason, RetainedReason::UsefulToEveryone, "{card}");
        }
    }
}

#[test]
fn says_what_secure_boot_changes_on_this_machine() {
    use SecureBootEffect::*;
    let catalogue = catalogue();
    let eac = |missing| EacV2Possible {
        missing,
        unknown_key: false,
    };
    let part = |machine: &FakeMachine| plan_with(&catalogue, machine, &[], &[]).secure_boot;
    let effects = |kernel, driver: Option<SecureBootEffect>| {
        let missing = Vec::new();
        let first = [StartupChecked, eac(missing), WindowsGamesPossible];
        Vec::from_iter(first.into_iter().chain([kernel]).chain(driver))
    };
    let without = |driver: Option<SecureBootEffect>| {
        let first = [
            StartupNotChecked,
            EacV2Impossible,
            CachyosWithoutFirmwareStep,
        ];
        Vec::from_iter(first.into_iter().chain(driver))
    };
    for (secure_boot, state) in [(true, SecureBootState::On), (false, SecureBootState::Off)] {
        for flags in [V3_FLAGS, V2_FLAGS] {
            let amd = part(&machine(RADEON_RX_7900, flags, secure_boot)).unwrap();
            assert_eq!(amd.state, state);
            assert_eq!(amd.on, effects(CachyosOnRequest, None));
            assert_eq!(amd.off, without(None));
            for card in [RTX_5090, GTX_1070] {
                let nvidia = part(&machine(card, flags, secure_boot)).unwrap();
                assert_eq!(nvidia.state, state);
                assert_eq!(nvidia.on, effects(CachyosOnRequest, Some(ProtectedGames)));
                assert_eq!(nvidia.off, without(Some(PerformanceDriver)));
            }
        }
    }
    let amd = || machine(RADEON_RX_7900, V3_FLAGS, true);
    let in_setup_mode = part(&amd().setup_mode(None)).unwrap();
    assert_eq!(in_setup_mode.state, SecureBootState::SetupMode);
    // The key of an older Pixodrome signs nothing new.
    let with_key = part(&amd().personal_key()).unwrap();
    assert_eq!(with_key.on, effects(CachyosOnRequest, None));

    let list = unknown_mok();
    let unknown = part(&amd().secure_boot(true, Some(&list))).unwrap();
    let refused = EacV2Possible {
        missing: Vec::new(),
        unknown_key: true,
    };
    assert_eq!(unknown.on[1], refused);

    // Fortnite needs more than Secure Boot, and an old processor has no CachyOS kernel.
    let bare = amd()
        .dir("/sys/class/tpm", &[])
        .file("/proc/cpuinfo", "flags : sse2\n");
    let bare = part(&bare).unwrap();
    let missing = vec![Detection::Tpm2];
    let on = [StartupChecked, eac(missing), WindowsGamesPossible];
    assert_eq!(bare.on, on);
    assert_eq!(bare.off, [StartupNotChecked, EacV2Impossible]);

    // Nothing is assumed, and nothing is said without UEFI.
    let unreadable = amd().unreadable_dir("/sys/firmware/efi/efivars", ErrorKind::PermissionDenied);
    let unreadable = part(&unreadable).unwrap();
    assert_eq!(unreadable.state, SecureBootState::Undetermined);
    assert_eq!(part(&amd().dir("/sys/firmware/efi", &[])), None);
}

/// What is said of the driver and of the kernel is what the plan does, not only what the
/// card allows.
#[test]
fn says_of_the_driver_and_of_the_kernel_what_the_plan_does() {
    use SecureBootEffect::*;
    let catalogue = catalogue();
    // Without what does not depend on the plan.
    let said = |machine: &FakeMachine, added: &[&str], refused: &[&str]| {
        let part = plan_with(&catalogue, machine, added, refused).secure_boot;
        let part = part.unwrap();
        [part.on, part.off].map(|mut effects| {
            effects.retain(|effect| {
                !matches!(
                    effect,
                    StartupChecked
                        | StartupNotChecked
                        | EacV2Possible { .. }
                        | EacV2Impossible
                        | WindowsGamesPossible
                )
            });
            effects
        })
    };
    let nvidia = |secure_boot| machine(RTX_5090, V3_FLAGS, secure_boot);
    let applied = |machine: FakeMachine, id: &str| {
        let check = check_of(&catalogue, id);
        machine
            .command(&check, 0, "")
            .command(DRIVER_KEY_CHECK, 0, "")
    };
    let kept = |id: &str| DriverKept { id: id.to_owned() };
    let performance = "nvidia-driver";

    // An unknown MOK key rules Protected Games out, and nothing takes its place.
    let list = unknown_mok();
    let unknown = nvidia(true).secure_boot(true, Some(&list));
    let [on, _] = said(&unknown, &[], &[]);
    assert_eq!(on, [CachyosOnRequest, NoDriver]);
    // This choice gives up the key that would sign the CachyOS kernel.
    let [on, _] = said(&unknown, &["nvidia-signed"], &[]);
    assert_eq!(on, [ProtectedGames]);

    // Performance stays with Secure Boot already on, but gives way before it is turned on.
    let [on, _] = said(&applied(nvidia(true), performance), &[], &[]);
    assert_eq!(on, [CachyosOnRequest, kept(performance)]);
    let [on, off] = said(&applied(nvidia(false), performance), &[], &[]);
    assert_eq!(on, [CachyosOnRequest, ProtectedGames]);
    assert_eq!(off, [CachyosWithoutFirmwareStep, PerformanceDriver]);
    // The personal key of an older Pixodrome has signed it.
    let signed = applied(nvidia(false).personal_key(), performance);
    let [on, off] = said(&signed, &[], &[]);
    assert_eq!(on, [CachyosOnRequest, PerformanceDriver]);
    assert_eq!(off, [CachyosWithoutFirmwareStep, PerformanceDriver]);

    // The driver of RPM Fusion stays, unless Secure Boot is turned on.
    let [on, off] = said(&with_rpm_fusion(&catalogue, nvidia(false)), &[], &[]);
    assert_eq!(on[1], ProtectedGames);
    assert_eq!(off.last(), Some(&kept(RPM_FUSION)));
    let [on, _] = said(&with_rpm_fusion(&catalogue, nvidia(true)), &[], &[]);
    assert_eq!(on[1], kept(RPM_FUSION));
    // Protected Games stays without Secure Boot, and the CachyOS kernel out with it.
    let [_, off] = said(&applied(nvidia(false), "nvidia-signed"), &[], &[]);
    assert_eq!(off, [ProtectedGames]);

    // The choices of the user.
    let [on, off] = said(&nvidia(false), &[], &["nvidia-signed", performance]);
    assert_eq!(on, [CachyosOnRequest, NoDriver]);
    assert_eq!(off, [CachyosWithoutFirmwareStep, NoDriver]);
    let amd = machine(RADEON_RX_7900, V3_FLAGS, false);
    let [on, off] = said(&amd, &[], &["kernel-cachyos-lto"]);
    assert_eq!(on, [CachyosOnRequest]);
    assert_eq!(off, []);

    let there = with_kernel_and_local_key(&catalogue, RADEON_RX_7900, true);
    let [on, _] = said(&there, &[], &[]);
    assert_eq!(on[0], CachyosSigned);
    let [on, _] = said(&there, &[], &[LOCAL_SIGNING]);
    let refused = RefusedKernelsInstalled(not_signed(&["kernel-cachyos-lto"]));
    assert_eq!(on, [CachyosOnRequest, refused]);

    // In Setup Mode, Secure Boot comes back with the factory keys.
    let [on, off] = said(&nvidia(false).setup_mode(None), &[], &[]);
    assert_eq!(on, [CachyosOnRequest, ProtectedGames]);
    assert_eq!(off, [CachyosWithoutFirmwareStep, PerformanceDriver]);
    let amd = machine(RADEON_RX_7900, V3_FLAGS, false).setup_mode(None);
    let [on, off] = said(&amd, &[], &[]);
    assert_eq!(on, [CachyosOnRequest]);
    assert_eq!(off, [CachyosWithoutFirmwareStep]);
}

/// Secure Boot will refuse these kernels, that the plan installs, once it is on.
fn unsigned(kernel: &str) -> Warning {
    let kernels = vec![kernel.to_owned()];
    Warning::UnsignedKernels { kernels }
}

/// Without this one, for the tests about the others.
fn other_warnings(plan: &Plan) -> Vec<Warning> {
    let warnings = plan.warnings.iter();
    let others = warnings.filter(|w| !matches!(w, Warning::UnsignedKernels { .. }));
    others.cloned().collect()
}

#[test]
fn warns_that_the_kernel_to_install_is_not_signed() {
    let catalogue = catalogue();
    for (card, flags, kernel) in [
        (RADEON_RX_7900, V3_FLAGS, "kernel-cachyos-lto"),
        (RADEON_RX_7900, V2_FLAGS, "kernel-cachyos-lts"),
        (RTX_5090, V3_FLAGS, "kernel-cachyos-gcc"),
    ] {
        let warnings = |machine: &FakeMachine, added: &[&str], refused: &[&str]| {
            plan_with(&catalogue, machine, added, refused).warnings
        };
        let machine = |secure_boot| machine(card, flags, secure_boot);
        assert_eq!(
            warnings(&machine(false), &[kernel], &[]),
            [unsigned(kernel)]
        );
        assert_eq!(warnings(&machine(false), &[], &[]), []);
        // Once it is there, only the part about Secure Boot says it.
        let check = check_of(&catalogue, kernel);
        let installed = machine(false).command(&check, 0, "");
        assert_eq!(warnings(&installed, &[], &[]), []);
        // Without UEFI, there is no Secure Boot to turn on.
        let old = machine(false).dir("/sys/firmware/efi", &[]);
        assert_eq!(warnings(&old, &[kernel], &[]), []);
        // It would be signed, or it does not come.
        for signed in [machine(false).setup_mode(None), machine(true)] {
            let warnings = warnings(&signed, &[kernel], &[]);
            assert!(!warnings.contains(&unsigned(kernel)), "{warnings:?}");
        }
    }
}

#[test]
fn says_which_installed_kernel_secure_boot_would_refuse() {
    let catalogue = catalogue();
    let refused = |machine: &FakeMachine| {
        let part = plan_with(&catalogue, machine, &[], &[])
            .secure_boot
            .unwrap();
        part.on.into_iter().find_map(|effect| match effect {
            SecureBootEffect::RefusedKernelsInstalled(refused) => Some(refused.kernels),
            _ => None,
        })
    };
    let kernel = |id: &str| Some(vec![id.to_owned()]);
    let lto = check_of(&catalogue, "kernel-cachyos-lto");
    let amd = |secure_boot| machine(RADEON_RX_7900, V3_FLAGS, secure_boot);
    assert_eq!(refused(&amd(false)), None);
    for secure_boot in [true, false] {
        let installed = amd(secure_boot).command(&lto, 0, "");
        assert_eq!(refused(&installed), kernel("kernel-cachyos-lto"));
    }
    // Also one that no longer suits the machine, as after a change of card.
    let gcc = check_of(&catalogue, "kernel-cachyos-gcc");
    let installed = amd(false).command(&gcc, 0, "");
    assert_eq!(refused(&installed), kernel("kernel-cachyos-gcc"));
    // Signed with a key that the firmware has.
    let signed = with_former_key(amd(true).command(&lto, 0, ""), 0);
    assert_eq!(refused(&signed), None);
}

/// What to do before Secure Boot is turned on, and whether a restart comes first. The
/// root helper accepts the list.
fn before_secure_boot(
    catalogue: &Catalogue,
    machine: &FakeMachine,
) -> Result<(Vec<String>, bool), Obstacle> {
    let analysis = analysis(machine, catalogue);
    let choices = Choices::default();
    let plan = compute_plan(catalogue, &analysis, &choices).unwrap();
    let precautions = precautions(catalogue, &analysis, &choices, &plan)?;
    let ids = precautions.plan.ids_to_run();
    let run = |script: &str, limit| machine.run(script, limit);
    assert_eq!(objections(&ids, catalogue, &analysis, &run, &run), []);
    let ids = ids.into_iter().map(str::to_owned).collect();
    Ok((ids, precautions.restart_first))
}

fn first(ids: &[&str], restart_first: bool) -> Result<(Vec<String>, bool), Obstacle> {
    let ids = ids.iter().map(|id| id.to_string()).collect();
    Ok((ids, restart_first))
}

#[test]
fn nothing_comes_before_secure_boot_if_it_refuses_nothing() {
    let catalogue = catalogue();
    for card in [RADEON_RX_7900, RTX_5090, GTX_1070] {
        let machine = machine(card, V3_FLAGS, false);
        assert_eq!(before_secure_boot(&catalogue, &machine), first(&[], false));
    }
}

#[test]
fn the_fedora_kernel_becomes_the_default_before_secure_boot() {
    let catalogue = catalogue();
    let fedora = "kernel-fedora-default";
    for (flags, kernel) in [
        (V3_FLAGS, "kernel-cachyos-lto"),
        (V2_FLAGS, "kernel-cachyos-lts"),
    ] {
        let check = check_of(&catalogue, kernel);
        let installed = machine(RADEON_RX_7900, flags, false).command(&check, 0, "");
        let before = before_secure_boot(&catalogue, &installed);
        assert_eq!(before, first(&[fedora], false));
        let done = installed.command(&check_of(&catalogue, fedora), 0, "");
        assert_eq!(before_secure_boot(&catalogue, &done), first(&[], false));
        // Whether it is there is unknown: nothing is assumed.
        let unknown = machine(RADEON_RX_7900, flags, false).command(&check, 126, "");
        let ids = vec![kernel.to_owned()];
        assert_eq!(
            before_secure_boot(&catalogue, &unknown),
            Err(Obstacle::Undetermined { ids })
        );
    }
}

#[test]
fn protected_games_and_its_key_come_before_secure_boot() {
    let catalogue = catalogue();
    for (card, performance, signed) in [
        (RTX_5090, "nvidia-driver", "nvidia-signed"),
        (GTX_1070, "nvidia-driver-580xx", "nvidia-signed-580xx"),
    ] {
        let check = |id| check_of(&catalogue, id);
        let terra = |machine: FakeMachine| machine.command(&check("terra"), 0, "");
        let off = || terra(machine(card, V3_FLAGS, false));
        let before = |machine: &FakeMachine| before_secure_boot(&catalogue, machine);
        let all = [SIGNED_KEY, signed];
        let installed = off().command(&check(performance), 0, "");
        assert_eq!(before(&installed), first(&all, true));
        let rpm_fusion = with_rpm_fusion(&catalogue, off());
        assert_eq!(before(&rpm_fusion), first(&all, true));
        // The key that keeps protected games out goes away with it.
        let akmods = installed
            .secure_boot(false, Some(&enrolled_local_key()))
            .local_key()
            .command(&check(MOK), 0, "");
        let with_removal = [SIGNED_KEY, signed, FEDORA, REMOVAL];
        assert_eq!(before(&akmods), first(&with_removal, true));
        // The kernel comes last, once the one of the driver is there.
        let both =
            off()
                .command(&check(performance), 0, "")
                .command(&check("kernel-cachyos-gcc"), 0, "");
        let with_kernel = [SIGNED_KEY, signed, "kernel-fedora-default"];
        assert_eq!(before(&both), first(&with_kernel, true));

        // The user did not accept the key on the MOK screen: it is asked for again.
        let applied = off().command(&check(signed), 0, "");
        let without_key = with_signed_key(&catalogue, applied, false);
        assert_eq!(before(&without_key), first(&[SIGNED_KEY], true));
        let ready = with_signed_key(&catalogue, without_key, true);
        assert_eq!(before(&ready), first(&[], false));

        // Whether RPM Fusion is there is unknown.
        let unknown = with_rpm_fusion_answer(&catalogue, off(), 126);
        let ids = vec![RPM_FUSION.to_owned()];
        assert_eq!(before(&unknown), Err(Obstacle::Undetermined { ids }));

        // Both answer that they are there: nothing would run to replace the other one.
        let two = ready.command(&check(performance), 0, "");
        let ids = vec![performance.to_owned()];
        assert_eq!(before(&two), Err(Obstacle::NotReady { ids }));
    }
}

#[test]
fn a_refused_precaution_is_an_obstacle_before_secure_boot() {
    let catalogue = catalogue();
    let check = check_of(&catalogue, "nvidia-driver");
    let machine = machine(RTX_5090, V3_FLAGS, false).command(&check, 0, "");
    let analysis = analysis(&machine, &catalogue);
    let choices = Choices {
        refused: vec!["nvidia-signed".into()],
        ..Choices::default()
    };
    let plan = compute_plan(&catalogue, &analysis, &choices).unwrap();
    let id = "nvidia-signed".to_owned();
    assert_eq!(
        precautions(&catalogue, &analysis, &choices, &plan).unwrap_err(),
        Obstacle::Unavailable { id }
    );
}

/// The personal key signs neither the driver of Universal Blue, nor one that another
/// source brought: nothing says that Secure Boot would accept them.
#[test]
fn the_personal_key_does_not_make_every_driver_ready_for_secure_boot() {
    let catalogue = catalogue();
    let enrolled = |card| {
        let machine = machine(card, V3_FLAGS, false).personal_key();
        machine.command(&check_of(&catalogue, "terra"), 0, "")
    };
    let undetermined = |id: &str| {
        let ids = vec![id.to_owned()];
        Err(Obstacle::Undetermined { ids })
    };
    for (card, performance, signed) in [
        (RTX_5090, "nvidia-driver", "nvidia-signed"),
        (GTX_1070, "nvidia-driver-580xx", "nvidia-signed-580xx"),
    ] {
        let check = |id: &str| check_of(&catalogue, id);
        let before = |machine: &FakeMachine| before_secure_boot(&catalogue, machine);
        // Protected Games is there without its own key.
        let protected = enrolled(card).command(&check(signed), 0, "");
        assert_eq!(before(&protected), first(&[SIGNED_KEY], true));
        let protected = with_signed_key(&catalogue, protected, true);
        assert_eq!(before(&protected), first(&[], false));

        // The key that signed the driver of RPM Fusion is not known.
        let rpm_fusion = with_rpm_fusion(&catalogue, enrolled(card));
        assert_eq!(before(&rpm_fusion), first(&[SIGNED_KEY, signed], true));
        let perhaps = with_rpm_fusion_answer(&catalogue, enrolled(card), 126);
        assert_eq!(before(&perhaps), undetermined(RPM_FUSION));

        // Performance: whether it is there, then which key signed it. It is replaced on a doubt.
        let perhaps = enrolled(card).command(&check(performance), 126, "");
        assert_eq!(before(&perhaps), undetermined(performance));
        let built = enrolled(card).command(&check(performance), 0, "");
        let unread = built.command(DRIVER_KEY_CHECK, 126, "");
        assert_eq!(before(&unread), first(&[SIGNED_KEY, signed], true));
    }
}

/// The firmware has the personal key of an older Pixodrome. The code says whether it signed the
/// CachyOS kernels that are there.
fn with_former_key(machine: FakeMachine, code: i32) -> FakeMachine {
    let machine = machine.personal_key();
    machine.command(FORMER_KEY_KERNELS_CHECK, code, "")
}

const OTHER_CACHYOS: &str = "other-cachyos-kernel";

/// Its package was removed, which leaves the kernel, or the catalogue does not have it. It
/// is seen, but no modification looks applied because of it.
#[test]
fn a_cachyos_kernel_that_no_modification_shows_counts_for_secure_boot() {
    let catalogue = catalogue();
    let leftover = catalogue.leftovers.iter().find(|l| l.id == OTHER_CACHYOS);
    let check = leftover.unwrap().check.trim().to_owned();
    let with = |machine: FakeMachine, code| machine.command(&check, code, "");
    let kernels = vec![OTHER_CACHYOS.to_owned()];
    let sign = sign_kernels();

    for card in [RADEON_RX_7900, RTX_5090] {
        // Off: the kernel of Fedora comes first, unless nothing tells.
        let off = with(machine(card, V3_FLAGS, false), 0);
        assert_eq!(
            before_secure_boot(&catalogue, &off),
            first(&[FEDORA], false)
        );
        let perhaps = with(machine(card, V3_FLAGS, false), 126);
        let ids = kernels.clone();
        let undetermined = Err(Obstacle::Undetermined { ids });
        assert_eq!(before_secure_boot(&catalogue, &perhaps), undetermined);

        // On: the plan repairs, and says so.
        let on = with(machine(card, V3_FLAGS, true), 0);
        let plan = plan_with(&catalogue, &on, &[], &[]);
        let mut warnings = plan.warnings.iter();
        let told = warnings.find_map(|warning| match warning {
            Warning::RefusedKernels { refused, ways, .. } => Some((&refused.kernels, ways)),
            _ => None,
        });
        let (told, ways) = told.expect("nothing is said of this kernel");
        assert_eq!(*told, kernels);
        assert_eq!(ways.contains(&sign), card == RADEON_RX_7900);
        let repair = RetainedReason::RefusedKernels(not_signed(&[OTHER_CACHYOS]));
        assert_eq!(*retained_reason(&plan, FEDORA), repair);
        let mut excluded = plan.excluded.iter();
        let kernel = excluded
            .find(|e| e.modification.is_cachyos_kernel())
            .unwrap();
        assert_eq!(kernel.state, Some(State::ToDo));
        let perhaps = with(machine(card, V3_FLAGS, true), 126);
        assert_eq!(refusal(&plan_with(&catalogue, &perhaps, &[], &[])), None);
    }

    // The personal key of an older Pixodrome signed it: every CachyOS kernel is checked.
    for secure_boot in [true, false] {
        let signed = with(machine(RADEON_RX_7900, V3_FLAGS, secure_boot), 0);
        let signed = with_former_key(signed, 0);
        assert_eq!(refusal(&plan_with(&catalogue, &signed, &[], &[])), None);
        if !secure_boot {
            assert_eq!(before_secure_boot(&catalogue, &signed), first(&[], false));
        }
    }
}

const DRIVER_KEY_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-driver-key check";
const CACHYOS: [&str; 5] = [
    "kernel-cachyos-lto",
    "kernel-cachyos-default",
    "cachyos-settings",
    "ananicy-cpp",
    "sched-ext",
];

fn entry_later(driver: &str) -> Warning {
    Warning::EacEntryLater {
        id: EAC.into(),
        after: REMOVAL.into(),
        add: vec![driver.into()],
    }
}

/// Either driver would do, but the choices must name the one that the user took: with the
/// other one, they would contradict each other.
#[test]
fn with_two_cards_the_second_pass_keeps_the_chosen_driver() {
    let catalogue = catalogue();
    let cards = [RTX_5090, GTX_1070].map(|card| ("0x10de", card, "0x030000"));
    let list = unknown_mok();
    let machine = || machine(RTX_5090, V3_FLAGS, true).pci(&cards);
    for driver in ["nvidia-signed", "nvidia-signed-580xx"] {
        for machine in [
            machine().secure_boot(true, Some(&list)),
            machine().setup_mode(Some(&list)),
        ] {
            let expected = entry_later(driver);
            let plan = plan_with(&catalogue, &machine, &[driver], &[]);
            assert!(plan.warnings.contains(&expected), "{:?}", plan.warnings);
            // Once it is applied, until the restart.
            let applied = machine.command(&check_of(&catalogue, driver), 0, "").file(
                EXPECTED_RESTART,
                r#"{"modifications":["akmods-key-removal"]}"#,
            );
            let plan = plan_with(&catalogue, &applied, &[], &[]);
            assert!(plan.warnings.contains(&expected), "{:?}", plan.warnings);
        }
    }
}

/// Every driver replaces every other one, of its series or not. The key of the one that leaves
/// no longer counts.
#[test]
fn a_driver_that_is_replaced_no_longer_counts() {
    let catalogue = catalogue();
    let cards = [RTX_5090, GTX_1070].map(|card| ("0x10de", card, "0x030000"));
    for old in ["nvidia-driver", "nvidia-driver-580xx"] {
        let machine = machine(RTX_5090, V3_FLAGS, false)
            .pci(&cards)
            .setup_mode(None)
            .command(&check_of(&catalogue, old), 0, "")
            .command(DRIVER_KEY_CHECK, 1, "");
        // The keys of the drivers "Protected Games" are confirmed: they come in one pass.
        let machine = with_signed_key(&catalogue, machine, true);
        for added in NVIDIA.into_iter().filter(|id| *id != old) {
            let plan = plan_with(&catalogue, &machine, &[added], &[]);
            let retained = added.into();
            let replaced = *reason(&plan, old) == ExcludedReason::OtherChoice { retained };
            let warnings = &plan.warnings;
            let later = |w: &Warning| matches!(w, Warning::LocalKeyFirst { kept, .. } if kept.iter().any(|id| id == old));
            let is_told = replaced || warnings.iter().any(later);
            assert!(is_told, "{warnings:?}");
            let is_told = |w: &Warning| matches!(w, Warning::NotReadyForSecureBoot { modifications, .. } if modifications.iter().any(|m| m.id == old));
            assert!(!warnings.iter().any(is_told), "{warnings:?}");
        }
    }
}

const EAC: &str = "eac-boot-entry";

/// The Setup Mode is Secure Boot to come: the same plan, but for what to do in the firmware.
#[test]
fn in_setup_mode_the_plan_is_the_one_of_secure_boot() {
    let catalogue = catalogue();
    let lists = [None, Some(unknown_mok())];
    let there: [&[&str]; 6] = [
        &[],
        &["kernel-cachyos-lto", "kernel-cachyos-default"],
        &["kernel-cachyos-gcc", "nvidia-driver"],
        &["nvidia-driver-580xx"],
        &["nvidia-signed", SIGNED_KEY],
        &[FEDORA],
    ];
    let choices: [&[&str]; 6] = [
        &[],
        &["kernel-cachyos-lto"],
        &["nvidia-driver"],
        &["nvidia-signed"],
        &["secure-boot-mok"],
        &[REMOVAL],
    ];
    for card in [RADEON_RX_7900, RTX_5090, GTX_1070] {
        for list in &lists {
            for (there, added) in there.iter().flat_map(|t| choices.map(|c| (*t, c))) {
                let machine = machine(card, V3_FLAGS, true);
                let machine = there.iter().fold(machine, |machine, id| {
                    machine.command(&check_of(&catalogue, id), 0, "")
                });
                let on = machine.copy().secure_boot(true, list.as_deref());
                let in_setup_mode = machine.setup_mode(list.as_deref());
                let plans = [on, in_setup_mode].map(|machine| {
                    let choices = Choices {
                        added: added.iter().map(|id| id.to_string()).collect(),
                        refused: Vec::new(),
                    };
                    let analysis = analysis(&machine, &catalogue);
                    let plan = compute_plan(&catalogue, &analysis, &choices);
                    plan.map(|plan| {
                        let retained = plan.retained.iter();
                        let retained = retained.map(|r| (r.modification.id.clone(), r.to_run()));
                        let excluded = plan.excluded.iter();
                        let excluded =
                            excluded.map(|e| (e.modification.id.clone(), e.reason.clone()));
                        (Vec::from_iter(retained), Vec::from_iter(excluded))
                    })
                });
                assert_eq!(plans[0], plans[1], "{card}, {there:?}, {added:?}");
            }
        }
    }
}

#[test]
fn with_secure_boot_the_cachyos_kernel_and_its_key_only_come_on_request() {
    let catalogue = catalogue();
    for (flags, kernel) in [
        (V3_FLAGS, "kernel-cachyos-lto"),
        (V2_FLAGS, "kernel-cachyos-lts"),
    ] {
        let machine = || machine(RADEON_RX_7900, flags, true);
        let key = ExcludedReason::KeyOnRequest {
            key: "secure-boot-mok".into(),
        };
        let plan = plan_with(&catalogue, &machine(), &[], &[]);
        assert_eq!(delicate(&plan), ["eac-boot-entry"]);
        assert_eq!(plan.warnings, []);
        assert_eq!(*reason(&plan, kernel), key);
        let kept_out = |id: &str| plan.excluded.iter().any(|e| e.modification.id == id);
        assert!(CACHYOS[1..].iter().all(|id| kept_out(id)));
    }
}

const FEDORA: &str = "kernel-fedora-default";
const CACHYOS_DEFAULT: &str = "kernel-cachyos-default";
const ARC_B580: &str = "0xe20b";

fn not_signed(kernels: &[&str]) -> RefusedKernels {
    RefusedKernels {
        kernels: kernels.iter().map(|id| id.to_string()).collect(),
        cause: KernelRefusal::NotSigned,
    }
}

/// Secure Boot refuses this kernel, which is installed.
fn refused_kernel(kernel: &str, fedora_default: FedoraDefault, ways: &[WayOut]) -> Warning {
    Warning::RefusedKernels {
        refused: not_signed(&[kernel]),
        fedora_default,
        ways: ways.to_vec(),
    }
}

fn sign_kernels() -> WayOut {
    let add = vec!["secure-boot-mok".to_owned()];
    WayOut::SignKernels { add }
}

/// The user turned Secure Boot on after the CachyOS kernel, without Pixodrome.
fn refusing(catalogue: &Catalogue, machine: FakeMachine, applied: &[&str]) -> FakeMachine {
    let applied = applied.iter().chain(&["kernel-cachyos-default"]);
    applied.fold(machine, |machine, id| {
        machine.command(&check_of(catalogue, id), 0, "")
    })
}

#[test]
fn a_refused_kernel_gives_its_place_back_to_the_fedora_one() {
    let catalogue = catalogue();
    let intel = |flags| {
        let machine = machine(RADEON_RX_7900, flags, true);
        machine.pci(&[("0x8086", ARC_B580, "0x030000")])
    };
    for (machine, kernel) in [
        (
            machine(RADEON_RX_7900, V3_FLAGS, true),
            "kernel-cachyos-lto",
        ),
        (
            machine(RADEON_RX_7900, V2_FLAGS, true),
            "kernel-cachyos-lts",
        ),
        (intel(V3_FLAGS), "kernel-cachyos-lto"),
        (intel(V2_FLAGS), "kernel-cachyos-lts"),
    ] {
        let machine = refusing(&catalogue, machine, &[kernel]);
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        let ways = [
            WayOut::StayOnFedora,
            sign_kernels(),
            WayOut::TurnSecureBootOff,
        ];
        let expected = refused_kernel(kernel, FedoraDefault::ToRun, &ways);
        assert_eq!(plan.warnings, [expected]);
        let RetainedReason::RefusedKernels(RefusedKernels { kernels, .. }) =
            retained_reason(&plan, FEDORA)
        else {
            panic!("{:?}", retained_reason(&plan, FEDORA));
        };
        assert_eq!(kernels, &[kernel]);
        assert!(plan.ids_to_run().contains(&FEDORA));
        let with = vec![FEDORA.to_owned()];
        let incompatible = ExcludedReason::Incompatible { with };
        assert_eq!(*reason(&plan, "kernel-cachyos-default"), incompatible);

        // The user sees it and can refuse it.
        let plan = plan_with(&catalogue, &machine, &[], &[FEDORA]);
        assert_eq!(*reason(&plan, FEDORA), ExcludedReason::Refused);
        let expected = refused_kernel(kernel, FedoraDefault::LeftOut, &ways);
        assert_eq!(plan.warnings, [expected]);

        // Once done, the kernel is still refused.
        let done = machine.command(&check_of(&catalogue, FEDORA), 0, "");
        let done = done.command(&check_of(&catalogue, "kernel-cachyos-default"), 1, "");
        let plan = plan_with(&catalogue, &done, &[], &[]);
        assert!(!plan.ids_to_run().contains(&FEDORA));
        let expected = refused_kernel(kernel, FedoraDefault::Done, &ways);
        assert_eq!(plan.warnings, [expected]);
    }
}

/// What the plan says about a refused kernel, if it does.
fn refusal<'p>(plan: &'p Plan) -> Option<(FedoraDefault, &'p [WayOut])> {
    plan.warnings.iter().find_map(|warning| match warning {
        Warning::RefusedKernels {
            fedora_default,
            ways,
            ..
        } => Some((*fedora_default, &ways[..])),
        _ => None,
    })
}

#[test]
fn the_cachyos_kernel_is_the_default_one_again_only_once_signed() {
    let catalogue = catalogue();
    let (lto, cachyos) = ("kernel-cachyos-lto", "kernel-cachyos-default");
    let check = |id| check_of(&catalogue, id);
    let repaired = |machine: FakeMachine| {
        let machine = machine.command(&check(lto), 0, "");
        machine.command(&check(FEDORA), 0, "")
    };
    let amd = |secure_boot| machine(RADEON_RX_7900, V3_FLAGS, secure_boot);

    // It waits for its signature, even if the user asks for it.
    for added in [&[lto][..], &[cachyos], &[lto, cachyos]] {
        for machine in [
            refusing(&catalogue, amd(true), &[lto]),
            amd(true).command(&check(lto), 0, ""),
        ] {
            let plan = plan_with(&catalogue, &machine, added, &[]);
            let ran = plan.ids_to_run();
            assert!(ran.contains(&FEDORA) && !ran.contains(&cachyos), "{ran:?}");
            let (state, ways) = refusal(&plan).unwrap();
            assert_eq!(state, FedoraDefault::ToRun);
            assert!(!ways.contains(&sign_kernels()), "already asked for");
            // Only the key, if the user asks for what it signs.
            assert!(ran.contains(&MOK));
        }
    }
    // The personal key of an older Pixodrome signed it, or not.
    let with_key = |code| with_former_key(repaired(amd(true)), code);
    let plan = plan_with(&catalogue, &with_key(0), &[], &[]);
    let ran = plan.ids_to_run();
    assert!(ran.contains(&cachyos) && !ran.contains(&FEDORA) && !ran.contains(&MOK));
    assert_eq!(refusal(&plan), None);
    let plan = plan_with(&catalogue, &with_key(1), &[], &[]);
    assert!(!plan.ids_to_run().contains(&cachyos));
    let ways = [
        WayOut::StayOnFedora,
        sign_kernels(),
        WayOut::TurnSecureBootOff,
    ];
    assert_eq!(refusal(&plan), Some((FedoraDefault::Done, &ways[..])));

    // Secure Boot is off again: back to what the computer was.
    let plan = plan_with(&catalogue, &repaired(amd(false)), &[], &[]);
    assert!(plan.ids_to_run().contains(&cachyos));
    assert_eq!(refusal(&plan), None);
}

/// The kernel made for an NVIDIA card, once that card is gone: what signs the other CachyOS
/// kernels signs this one too.
#[test]
fn a_kernel_for_a_card_that_is_gone_is_signed_with_the_others() {
    let catalogue = catalogue();
    let (gcc, lto) = ("kernel-cachyos-gcc", "kernel-cachyos-lto");
    let check = |id| check_of(&catalogue, id);
    let with_gcc = |secure_boot| {
        let machine = machine(RADEON_RX_7900, V3_FLAGS, secure_boot);
        machine.command(&check(gcc), 0, "")
    };
    let with_key = || {
        with_gcc(true)
            .secure_boot(true, Some(&enrolled_local_key()))
            .local_key()
            .dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.fc45.x86_64"])
    };

    // This plan signs it with the one of this computer, then once it is signed.
    let plan = plan_with(&catalogue, &with_key(), &[lto], &[FEDORA]);
    for id in [lto, LOCAL_SIGNING, "kernel-cachyos-default"] {
        assert!(plan.ids_to_run().contains(&id), "{id}");
    }
    assert_eq!(refusal(&plan), None);
    let signed = with_key().command(&check(LOCAL_SIGNING), 0, "");
    let plan = plan_with(&catalogue, &signed, &[], &[FEDORA]);
    assert_eq!(refusal(&plan), None);
    // The personal key of an older Pixodrome signed it.
    let former = |secure_boot| with_former_key(with_gcc(secure_boot), 0);
    let plan = plan_with(&catalogue, &former(true), &[], &[FEDORA]);
    assert_eq!(refusal(&plan), None);
    let ready = before_secure_boot(&catalogue, &former(false));
    assert_eq!(ready, first(&[], false));

    // Without this signature, or without the key, it is still refused.
    let plan = plan_with(&catalogue, &with_key(), &[], &[FEDORA, LOCAL_SIGNING]);
    assert!(refusal(&plan).is_some());
    let plan = plan_with(&catalogue, &with_gcc(true), &[], &[]);
    let ways = [
        WayOut::StayOnFedora,
        sign_kernels(),
        WayOut::TurnSecureBootOff,
    ];
    assert_eq!(refusal(&plan), Some((FedoraDefault::ToRun, &ways[..])));
}

/// Next to an NVIDIA card, a CachyOS kernel that only the former personal key signed starts, but refuses the
/// driver. It is announced for that, and not as if nothing signed it.
#[test]
fn a_signed_kernel_next_to_an_nvidia_card_refuses_its_driver() {
    let catalogue = catalogue();
    let other = catalogue.leftovers.iter().find(|l| l.id == OTHER_CACHYOS);
    let other = other.unwrap().check.trim().to_owned();
    let check = |id| check_of(&catalogue, id);
    for (kernel, found) in [
        ("kernel-cachyos-gcc", check("kernel-cachyos-gcc")),
        ("kernel-cachyos-lto", check("kernel-cachyos-lto")),
        (OTHER_CACHYOS, other),
    ] {
        let signed = |card, secure_boot| {
            let machine = machine(card, V3_FLAGS, secure_boot);
            with_former_key(machine.command(&found, 0, ""), 0)
        };
        let refused = RefusedKernels {
            kernels: vec![kernel.into()],
            cause: KernelRefusal::RefusesDriver,
        };
        for card in [RTX_5090, GTX_1070, UNKNOWN_NVIDIA] {
            let plan = plan_with(&catalogue, &signed(card, true), &[], &[]);
            let repair = RetainedReason::RefusedKernels(refused.clone());
            assert_eq!(*retained_reason(&plan, FEDORA), repair, "{kernel}");

            let plan = plan_with(&catalogue, &signed(card, true), &[], &[FEDORA]);
            let told = plan.warnings.iter().find_map(|warning| match warning {
                Warning::RefusedKernels { refused, .. } => Some(refused),
                _ => None,
            });
            assert_eq!(told, Some(&refused));
            let installed = SecureBootEffect::RefusedKernelsInstalled(refused.clone());
            assert!(plan.secure_boot.unwrap().on.contains(&installed));

            // Nothing tells which driver would be for a card that is in no list.
            if card != UNKNOWN_NVIDIA {
                assert_eq!(
                    before_secure_boot(&catalogue, &signed(card, false)),
                    first(&[FEDORA], false)
                );
            }
        }
        // Any other card accepts it.
        let plan = plan_with(&catalogue, &signed(RADEON_RX_7900, true), &[], &[FEDORA]);
        assert_eq!(refusal(&plan), None, "{kernel}");
    }
}

/// The installed kernels that the plan says Secure Boot refuses, whether it is on or not.
fn installed(plan: &Plan) -> Option<RefusedKernels> {
    let mut effects = plan.secure_boot.as_ref().unwrap().on.iter();
    effects.find_map(|effect| match effect {
        SecureBootEffect::RefusedKernelsInstalled(refused) => Some(refused.clone()),
        _ => None,
    })
}

/// The firmware has the personal key of an older Pixodrome, and nothing tells whether it signed the
/// kernel. Next to an NVIDIA card, it is refused either way, and only the cause is unknown.
#[test]
fn a_kernel_is_not_said_unsigned_if_its_signature_gives_no_answer() {
    let catalogue = catalogue();
    let with = |card, kernel, secure_boot, code| {
        let machine = machine(card, V3_FLAGS, secure_boot);
        with_former_key(machine.command(&check_of(&catalogue, kernel), 0, ""), code)
    };
    // The keys of the firmware cannot be read: the detection does not answer either.
    let unread = |card, kernel, secure_boot| {
        let db = "/sys/firmware/efi/efivars/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f";
        with(card, kernel, secure_boot, 126).unreadable(db, ErrorKind::PermissionDenied)
    };
    for secure_boot in [true, false] {
        for kernel in ["kernel-cachyos-lto", "kernel-cachyos-gcc"] {
            for machine in [
                with(RADEON_RX_7900, kernel, secure_boot, 126),
                unread(RADEON_RX_7900, kernel, secure_boot),
            ] {
                let plan = plan_with(&catalogue, &machine, &[], &[]);
                assert_eq!((refusal(&plan), installed(&plan)), (None, None));
                assert_eq!(*reason(&plan, FEDORA), ExcludedReason::NotSelected);
                // Nor does it become the default one on a guess, where Secure Boot is on.
                let ran = plan.ids_to_run().contains(&"kernel-cachyos-default");
                assert_eq!(ran, !secure_boot && kernel == "kernel-cachyos-lto");
            }
        }
    }

    let gcc = "kernel-cachyos-gcc";
    for (code, cause) in [
        (1, KernelRefusal::NotSigned),
        (0, KernelRefusal::RefusesDriver),
        (126, KernelRefusal::Undetermined),
    ] {
        let refused = RefusedKernels {
            kernels: vec![gcc.to_owned()],
            cause,
        };
        for card in [RTX_5090, UNKNOWN_NVIDIA] {
            let machine = with(card, gcc, true, code);
            let plan = plan_with(&catalogue, &machine, &[], &[]);
            assert_eq!(installed(&plan).as_ref(), Some(&refused));
            assert!(refusal(&plan).is_some());
            let because = RetainedReason::RefusedKernels(refused.clone());
            assert_eq!(*retained_reason(&plan, FEDORA), because);
        }
    }
    let plan = plan_with(&catalogue, &unread(RTX_5090, gcc, true), &[], &[]);
    assert_eq!(installed(&plan).unwrap().cause, KernelRefusal::Undetermined);
}

/// A CachyOS kernel that is there is perhaps signed: nothing says that the kernel is the one of
/// Fedora, even if no kernel of the catalogue suits the processor.
#[test]
fn a_doubt_on_the_key_does_not_hide_an_installed_kernel() {
    let catalogue = catalogue();
    let other = catalogue.leftovers.iter().find(|l| l.id == OTHER_CACHYOS);
    let other_check = other.unwrap().check.trim().to_owned();
    let with = |flags| with_former_key(machine(RADEON_RX_7900, flags, true), 126);
    let on_request = |plan: &Plan| {
        let on = &plan.secure_boot.as_ref().unwrap().on;
        on.contains(&SecureBootEffect::CachyosOnRequest)
    };
    let plan = plan_with(&catalogue, &with(V3_FLAGS), &[], &[]);
    assert!(on_request(&plan));
    for flags in [V3_FLAGS, V2_FLAGS, "cx16"] {
        let machine = with(flags).command(&other_check, 0, "");
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        assert!(!on_request(&plan), "{flags}");
        assert_eq!(refusal(&plan), None, "{flags}");
    }
}

#[test]
fn nothing_is_said_of_a_refused_kernel_on_a_guess() {
    let catalogue = catalogue();
    let lto = "kernel-cachyos-lto";
    let amd = || machine(RADEON_RX_7900, V3_FLAGS, true);
    let unreadable = amd().unreadable_dir("/sys/firmware/efi/efivars", ErrorKind::PermissionDenied);
    let unreadable = refusing(&catalogue, unreadable, &[lto]);
    let unanswered = amd().command(&check_of(&catalogue, lto), 126, "");
    for machine in [amd(), unreadable, unanswered] {
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        assert_eq!(refusal(&plan), None);
        assert_eq!(*reason(&plan, FEDORA), ExcludedReason::NotSelected);
    }
}

#[test]
fn protected_games_comes_first_for_a_refused_kernel_with_performance() {
    let catalogue = catalogue();
    let list = unknown_mok();
    for (card, performance, signed) in [
        (RTX_5090, "nvidia-driver", "nvidia-signed"),
        (GTX_1070, "nvidia-driver-580xx", "nvidia-signed-580xx"),
    ] {
        let gcc = "kernel-cachyos-gcc";
        let nvidia = || refusing(&catalogue, machine(card, V3_FLAGS, true), &[gcc]);
        let applied = || nvidia().command(&check_of(&catalogue, performance), 0, "");
        let protected_games = WayOut::ProtectedGames {
            add: vec![signed.into()],
        };
        let (stay, off) = (WayOut::StayOnFedora, WayOut::TurnSecureBootOff);
        let ways = |machine: &FakeMachine, added: &[&str]| {
            let plan = plan_with(&catalogue, machine, added, &[]);
            assert!(plan.ids_to_run().contains(&FEDORA));
            refusal(&plan).unwrap().1.to_vec()
        };

        // Both only on request: the driver stays.
        let plan = plan_with(&catalogue, &applied(), &[], &[]);
        let first = [protected_games.clone(), sign_kernels(), off.clone()];
        let expected = refused_kernel(gcc, FedoraDefault::ToRun, &first);
        assert_eq!(plan.warnings[0], expected);
        assert!(
            !plan
                .retained
                .iter()
                .any(|r| r.modification.choice.is_some())
        );
        assert!(plan.ids_to_run().contains(&FEDORA));

        // Nothing tells that this driver does not work: it stays until its key is confirmed.
        let plan = plan_with(&catalogue, &applied(), &[signed], &[]);
        assert_eq!(delicate(&plan), [SIGNED_KEY]);
        assert!(plan.ids_to_run().contains(&FEDORA));
        assert_eq!(after_the_local_key(&plan), [signed, "eac-boot-entry"]);
        // The new driver brings its own kernel, which becomes the default one.
        let confirmed = with_signed_key(&catalogue, applied(), true);
        let plan = plan_with(&catalogue, &confirmed, &[signed], &[]);
        let place = |id: &str| plan.ids_to_run().iter().position(|run| *run == id).unwrap();
        assert!(place(signed) < place(FEDORA));
        assert_eq!(refusal(&plan).unwrap().1, [stay.clone(), off.clone()]);
        // The local key that comes with this driver signs the kernel too.
        let with_the_key = [stay.clone(), off.clone()];
        assert_eq!(ways(&applied(), &[performance]), with_the_key);
        let plan = plan_with(&catalogue, &applied(), &[], &["secure-boot-mok"]);
        let without = [protected_games.clone(), off.clone()];
        assert_eq!(refusal(&plan).unwrap().1, without);
        // A MOK key already lets the driver load, but only the user asks for the local one.
        let enrolled = applied().secure_boot(true, Some(&list));
        let loaded = [protected_games.clone(), sign_kernels(), off.clone()];
        assert_eq!(ways(&enrolled, &[]), loaded);

        let rpm_fusion = with_rpm_fusion(&catalogue, nvidia());
        let first = [protected_games, sign_kernels(), off.clone()];
        assert_eq!(ways(&rpm_fusion, &[]), first);
        // Without a driver to change, there is nothing else to do.
        assert_eq!(ways(&nvidia(), &[]), [stay.clone(), off.clone()]);
        let free = nvidia().command(&check_of(&catalogue, signed), 0, "");
        assert_eq!(ways(&free, &[]), [stay, off]);
    }
}

/// Without Secure Boot, with what this check finds already applied.
fn machine_with(card: &str, check: &str) -> FakeMachine {
    machine(card, V3_FLAGS, false).command(check, 0, "")
}

#[test]
fn the_fedora_kernel_becomes_the_default_again_only_on_request() {
    let catalogue = catalogue();
    let (fedora, cachyos) = ("kernel-fedora-default", "kernel-cachyos-default");
    for (card, kernel) in [
        (RADEON_RX_7900, "kernel-cachyos-lto"),
        (RTX_5090, "kernel-cachyos-gcc"),
    ] {
        let kernel_check = check_of(&catalogue, kernel);
        let machine = machine_with(card, &kernel_check);
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        assert_eq!(*reason(&plan, fedora), ExcludedReason::NotSelected);
        retained_reason(&plan, cachyos);
        // The CachyOS kernel stays, in the startup menu.
        let plan = plan_with(&catalogue, &machine, &[fedora], &[]);
        assert_eq!(*retained_reason(&plan, fedora), RetainedReason::Chosen);
        retained_reason(&plan, kernel);
        let with = vec![fedora.to_owned()];
        let incompatible = ExcludedReason::Incompatible { with };
        assert_eq!(*reason(&plan, cachyos), incompatible);
        // Each undoes the other: none is said to stay on the system.
        let applied =
            |id| machine_with(card, &kernel_check).command(&check_of(&catalogue, id), 0, "");
        let plan = plan_with(&catalogue, &applied(cachyos), &[fedora], &[]);
        assert_eq!(other_warnings(&plan), []);
        let plan = plan_with(&catalogue, &applied(fedora), &[], &[]);
        retained_reason(&plan, cachyos);
        assert_eq!(other_warnings(&plan), []);
    }
    // After the driver that brings its own kernel, which then stays the default one.
    let machine = machine(RTX_5090, V3_FLAGS, false);
    let plan = plan_with(&catalogue, &machine, &["nvidia-signed", fedora], &[]);
    let place = |id: &str| plan.ids_to_run().iter().position(|run| *run == id);
    assert!(place("nvidia-signed").unwrap() < place(fedora).unwrap());
}

/// Earlier applications wait for a restart.
fn expecting(machine: FakeMachine, modifications: &[&str], unfinished: &[&str]) -> FakeMachine {
    let expected = format!(r#"{{"modifications":{modifications:?},"unfinished":{unfinished:?}}}"#);
    machine.file(EXPECTED_RESTART, &expected)
}

#[test]
fn what_was_just_applied_is_not_undone_before_its_restart() {
    let catalogue = catalogue();
    let cachyos = "kernel-cachyos-default";
    let lto = check_of(&catalogue, "kernel-cachyos-lto");
    let applied = |id| machine_with(RADEON_RX_7900, &lto).command(&check_of(&catalogue, id), 0, "");
    let waiting = || expecting(applied(FEDORA), &[FEDORA], &[]);
    let plan = plan_with(&catalogue, &waiting(), &[], &[]);
    assert!(!plan.ids_to_run().contains(&cachyos));
    let undone = vec![FEDORA.to_owned()];
    let left_out = ExcludedReason::UndoesBeforeRestart { undone };
    assert_eq!(*reason(&plan, cachyos), left_out);

    // The user can ask for it, and the root helper accepts it.
    let machine = waiting();
    let plan = plan_with(&catalogue, &machine, &[cachyos], &[]);
    assert_eq!(*retained_reason(&plan, cachyos), RetainedReason::Chosen);
    let run = |script: &str, limit| machine.run(script, limit);
    let analysis = analysis(&machine, &catalogue);
    assert_eq!(
        objections(&plan.ids_to_run(), &catalogue, &analysis, &run, &run),
        []
    );

    // Already undone, or without a restart to wait for: nothing to protect.
    let undone = expecting(applied(cachyos), &[FEDORA, cachyos], &[]);
    for machine in [undone, applied(FEDORA)] {
        retained_reason(&plan_with(&catalogue, &machine, &[], &[]), cachyos);
    }

    // What it left unfinished does not count any more: it would never be tried again.
    let machine = expecting(applied(FEDORA), &[FEDORA], &[cachyos, "cachyos-settings"]);
    let plan = plan_with(&catalogue, &machine, &[], &[]);
    let Some(Warning::RestartExpected(expected)) = plan.warnings.first() else {
        panic!("{:?}", plan.warnings);
    };
    assert_eq!(expected.unfinished, ["cachyos-settings"]);
}

#[test]
fn a_resumed_preparation_says_whether_a_restart_comes_first() {
    let catalogue = catalogue();
    let check = |id| check_of(&catalogue, id);
    let kernel = "kernel-cachyos-gcc";
    let signed = "nvidia-signed";
    let nvidia = || {
        let machine = machine_with(RTX_5090, &check(kernel));
        machine.command(&check("terra"), 0, "")
    };
    // The driver was replaced, and its key was already there.
    let replaced = with_signed_key(&catalogue, nvidia().command(&check(signed), 0, ""), true);
    let waiting = expecting(replaced, &[signed], &[FEDORA]);
    let before = before_secure_boot(&catalogue, &waiting);
    assert_eq!(before, first(&[FEDORA], true));

    // The failure removed the other driver: this one is still to install.
    let removed = expecting(nvidia(), &[FEDORA], &[signed]).command(&check(FEDORA), 0, "");
    let before = before_secure_boot(&catalogue, &removed);
    assert_eq!(before, first(&[SIGNED_KEY, signed], true));

    // What it undoes is not to finish first, but the rest is.
    let amd = || machine_with(RADEON_RX_7900, &check("kernel-cachyos-lto"));
    let default = expecting(amd(), &["countme"], &["kernel-cachyos-default"]);
    let before = before_secure_boot(&catalogue, &default);
    assert_eq!(before, first(&[FEDORA], true));
    let other = expecting(amd(), &["countme"], &["kernel-cachyos-lts"]);
    let ids = vec!["kernel-cachyos-lts".to_owned()];
    assert_eq!(
        before_secure_boot(&catalogue, &other),
        Err(Obstacle::Unfinished { ids })
    );
}

#[test]
fn asking_for_the_kernel_takes_the_firmware_of_no_maker() {
    let catalogue = catalogue();
    let first = Warning::LocalKeyFirst {
        key: MOK.into(),
        waiting: CACHYOS.map(String::from).into(),
        kept: vec![],
        refused_driver: None,
        starts_on: Some(StartingKernel::Fedora),
    };
    let amd = machine(RADEON_RX_7900, V3_FLAGS, true);
    let plan = plan_with(&catalogue, &amd, &["kernel-cachyos-lto"], &[]);
    assert_eq!(plan.warnings, [first]);
    assert_eq!(delicate(&plan), [MOK]);
}

#[test]
fn says_why_protected_games_leaves_out_cuda_and_the_kernel() {
    let catalogue = catalogue();
    let machine = machine(RTX_5090, V3_FLAGS, false);
    let added = ["nvidia-signed"];
    let plan = plan_with(&catalogue, &machine, &added, &[]);
    let signed = || "nvidia-signed".to_owned();
    assert_eq!(
        *reason(&plan, "nvidia-driver"),
        ExcludedReason::OtherChoice { retained: signed() }
    );
    let missing = vec!["nvidia-driver".into()];
    assert_eq!(
        *reason(&plan, "cuda"),
        ExcludedReason::MissingPrerequisites { missing }
    );
    let with = vec![signed()];
    assert_eq!(
        reasons(&plan, "kernel-cachyos-gcc"),
        [
            ExcludedReason::NotSelected,
            ExcludedReason::Incompatible { with }
        ]
    );
}

#[test]
fn refusing_the_preselected_driver_leaves_the_free_one() {
    let catalogue = catalogue();
    for (card, secure_boot, refused) in [
        (RTX_5090, false, "nvidia-driver"),
        (RTX_5090, true, "nvidia-signed"),
        (GTX_1070, false, "nvidia-driver-580xx"),
        (GTX_1070, true, "nvidia-signed-580xx"),
    ] {
        let machine = machine(card, V3_FLAGS, secure_boot);
        assert_eq!(
            other_warnings(&plan_with(&catalogue, &machine, &[], &[])),
            []
        );
        let plan = plan_with(&catalogue, &machine, &[], &[refused]);
        let mut retained = plan.retained.iter();
        assert!(!retained.any(|r| r.modification.choice.is_some()));
        assert_eq!(
            other_warnings(&plan),
            [Warning::NvidiaFreeDriver],
            "{refused}"
        );
    }
    // Nothing to say about a machine without an NVIDIA card.
    let amd = machine(RADEON_RX_7900, V3_FLAGS, false);
    assert_eq!(other_warnings(&plan_with(&catalogue, &amd, &[], &[])), []);
}

const NVIDIA: [&str; 4] = [
    "nvidia-driver",
    "nvidia-driver-580xx",
    "nvidia-signed",
    "nvidia-signed-580xx",
];

/// Empty if root has nothing to do.
fn root_commands(modification: &Modification) -> &str {
    modification.commands.as_deref().unwrap_or_default()
}

/// The net is there even when the driver does not come after all.
#[test]
fn every_nvidia_driver_first_installs_what_replaces_a_missing_module() {
    let catalogue = catalogue();
    for id in NVIDIA {
        let mut all = catalogue.modifications.iter();
        let commands = root_commands(all.find(|m| m.id == id).unwrap());
        let position = |start| commands.lines().position(|line| line.starts_with(start));
        let driver = position("/usr/libexec/pixodrome/pixodrome-nvidia-signed").unwrap();
        let nouveau = position("/usr/libexec/pixodrome/pixodrome-nouveau install");
        assert!(nouveau.unwrap() < driver, "{id}");
        // The signed one does it itself.
        let rule = position("/usr/libexec/pixodrome/pixodrome-default-kernel install");
        assert!(
            id.starts_with("nvidia-signed") || rule.unwrap() < driver,
            "{id}"
        );
    }
}

/// Removing Pixodrome would take the plugin of DNF away, and the kernel that starts by default
/// would no longer follow the updates.
#[test]
fn what_chooses_the_default_kernel_keeps_the_plugin_of_dnf() {
    let catalogue = catalogue();
    for id in NVIDIA.into_iter().chain([FEDORA, "kernel-cachyos-default"]) {
        let mut all = catalogue.modifications.iter();
        let commands = root_commands(all.find(|m| m.id == id).unwrap());
        let keeps = |line: &str| {
            line.starts_with("dnf mark user -y ") && line.ends_with("libdnf5-plugin-actions")
        };
        assert!(commands.lines().any(keeps), "{id}");
    }
}

/// The root helper accepts this list, whatever driver repairs the display.
#[test]
fn without_its_module_only_an_nvidia_driver_and_what_it_needs_are_left() {
    let catalogue = catalogue();
    for (card, by_itself, others) in [
        (
            RTX_5090,
            "nvidia-driver",
            ["nvidia-driver", "nvidia-signed"],
        ),
        (
            GTX_1070,
            "nvidia-driver-580xx",
            ["nvidia-driver-580xx", "nvidia-signed-580xx"],
        ),
    ] {
        let machine = || {
            machine(card, V3_FLAGS, false)
                .command(DRIVER_MODULE_CHECK, 1, "")
                .command(DRIVER_MODULE_KERNELS, 0, "")
        };
        let review = |plan: &Plan| {
            let (machine, ids) = (machine(), plan.ids_to_run());
            let run = |script: &str, limit| machine.run(script, limit);
            let analysis = analysis(&machine, &catalogue);
            assert_eq!(objections(&ids, &catalogue, &analysis, &run, &run), []);
        };
        let plan = plan_with(&catalogue, &machine(), &[], &[]);
        assert_eq!(plan.ids_to_run(), ["terra", by_itself]);
        review(&plan);
        for driver in others {
            let plan = plan_with(&catalogue, &machine(), &[driver], &[]);
            let ids = plan.ids_to_run();
            assert!(ids.contains(&driver), "{ids:?}");
            assert!(!ids.contains(&EAC) && !ids.contains(&"multimedia-codecs"));
            let missing = Warning::DriverModuleMissing {
                kernels: Some(vec![]),
                repair: Some(driver.into()),
                drivers: vec![],
                older_kernel: older_kernel(driver),
                unfinished: None,
            };
            assert_eq!(plan.warnings[0], missing);
            review(&plan);
        }
        let plan = plan_with(&catalogue, &machine(), &[], &others);
        assert_eq!(plan.ids_to_run(), [""; 0]);
    }
}

/// Only a driver built here may lack a recent kernel, and the repair says it.
fn older_kernel(driver: &str) -> Option<OlderKernelPossible> {
    let series = driver.strip_prefix("nvidia-driver")?;
    Some(OlderKernelPossible {
        driver: driver.into(),
        protected_games: vec![format!("nvidia-signed{series}")],
    })
}

/// The kernel in use may have lost the module of the old driver, or never had it.
#[test]
fn after_a_change_of_card_the_repair_is_the_driver_of_the_new_one() {
    let catalogue = catalogue();
    let in_place = |id| {
        let mut all = catalogue.modifications.iter();
        let driver = all.find(|m| m.id == id).unwrap();
        driver.check_in_place.clone().unwrap()
    };
    for (card, old, terra, signed) in [
        (
            RTX_5090,
            "nvidia-driver-580xx",
            "nvidia-driver",
            "nvidia-signed",
        ),
        (
            GTX_1070,
            "nvidia-driver",
            "nvidia-driver-580xx",
            "nvidia-signed-580xx",
        ),
    ] {
        for (secure_boot, by, expected) in [
            (false, terra, vec!["terra", terra]),
            (true, signed, vec!["terra", SIGNED_KEY, signed]),
        ] {
            let machine = machine(card, V3_FLAGS, secure_boot)
                .command(in_place(old).trim(), 0, "")
                .command(DRIVER_MODULE_CHECK, 1, "")
                .command(DRIVER_MODULE_KERNELS, 0, "");
            let plan = plan_with(&catalogue, &machine, &[], &[]);
            assert_eq!(plan.ids_to_run(), expected);
            let missing = Warning::DriverModuleMissing {
                kernels: Some(vec![]),
                repair: Some(by.into()),
                drivers: vec![],
                older_kernel: older_kernel(by),
                unfinished: None,
            };
            assert_eq!(plan.warnings[0], missing);
            let retained = by.into();
            let replaced = ExcludedReason::OtherChoice { retained };
            assert!(reasons(&plan, old).contains(&replaced));
        }
    }
}

#[test]
fn never_changes_an_applied_driver_by_itself() {
    let catalogue = catalogue();
    let with = |script: &str, code, secure_boot, added: &[&str], refused: &[&str]| {
        let machine = machine(RTX_5090, V3_FLAGS, secure_boot).command(script, code, "");
        let plan = plan_with(&catalogue, &machine, added, refused);
        let states = plan.retained.iter().map(|r| r.state.clone());
        let applied = states
            .filter(|state| matches!(state, State::Done | State::UpdateAvailable))
            .count();
        (decided(&plan), applied, other_warnings(&plan))
    };
    let driver = "rpm -q akmod-nvidia nvidia-driver && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check";
    let signed = "/usr/libexec/pixodrome/pixodrome-nvidia-signed check open";

    // Secure Boot is on without a key for it: nothing asks for one by itself.
    // The protected games refuse this driver, so their entry does not come.
    let (ids, _, warnings) = with(driver, 0, true, &[], &[]);
    assert_eq!(ids, [""; 0]);
    // No key that could have signed this driver is there.
    let told = |w: &Warning| matches!(w, Warning::NvidiaKeyMissing { .. });
    assert_eq!(warnings.len(), 1);
    assert!(warnings.iter().all(told), "{warnings:?}");
    let performance = ["secure-boot-mok", "nvidia-driver", "cuda"];
    let (ids, applied, warnings) = with(driver, 0, true, &["nvidia-driver"], &[]);
    assert_eq!((ids, applied), (performance.map(String::from).into(), 1));
    assert!(warnings.iter().all(told), "{warnings:?}");
    for code in [0, 10] {
        let (ids, applied, _) = with(signed, code, false, &[], &[]);
        let protected = ["nvidia-signed", "eac-boot-entry"];
        assert_eq!((ids, applied), (protected.map(String::from).into(), 1));
    }

    // Changing on request replaces the first one, and the plan says so.
    let applied = || "nvidia-driver".to_owned();
    let machine_with = machine(RTX_5090, V3_FLAGS, false).command(driver, 0, "");
    let plan = plan_with(&catalogue, &machine_with, &["nvidia-signed"], &[]);
    assert_eq!(other_warnings(&plan), []);
    let retained = "nvidia-signed".into();
    let replaced = ExcludedReason::OtherChoice { retained };
    assert_eq!(*reason(&plan, "nvidia-driver"), replaced);
    // With Secure Boot, only once the MOK screen has confirmed the key of the new one.
    let first = Warning::LocalKeyFirst {
        key: SIGNED_KEY.into(),
        waiting: vec!["nvidia-signed".into(), "eac-boot-entry".into()],
        kept: vec![applied()],
        refused_driver: Some(applied()),
        starts_on: Some(StartingKernel::Fedora),
    };
    assert_eq!(with(driver, 0, true, &["nvidia-signed"], &[]).2, [first]);
    let both = ["nvidia-driver", "nvidia-signed"];
    let (ids, _, warnings) = with(driver, 0, false, &[], &both);
    assert_eq!(ids, [""; 0]);
    assert_eq!(warnings, [Warning::AppliedRefused { id: applied() }]);
}

const RPM_FUSION: &str = "nvidia-rpmfusion";

/// The driver of RPM Fusion is on this machine.
fn with_rpm_fusion(catalogue: &Catalogue, machine: FakeMachine) -> FakeMachine {
    with_rpm_fusion_answer(catalogue, machine, 0)
}

/// The check of this driver ends with this code.
fn with_rpm_fusion_answer(catalogue: &Catalogue, machine: FakeMachine, code: i32) -> FakeMachine {
    let mut leftovers = catalogue.leftovers.iter();
    let leftover = leftovers.find(|l| l.id == RPM_FUSION).unwrap();
    machine.command(leftover.check.trim(), code, "")
}

#[test]
fn never_replaces_the_driver_of_rpm_fusion_by_itself() {
    let catalogue = catalogue();
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let [driver, signed, cuda] =
            ["nvidia-driver", "nvidia-signed", "cuda"].map(|id| format!("{id}{suffix}"));
        for (secure_boot, unknown_key) in [(false, false), (true, false), (true, true)] {
            let list = unknown_mok();
            let bare = || {
                machine(card, V3_FLAGS, secure_boot)
                    .secure_boot(secure_boot, unknown_key.then_some(&list[..]))
            };
            let case = format!("{card}, {secure_boot}, {unknown_key}");
            let plan = plan_with(&catalogue, &with_rpm_fusion(&catalogue, bare()), &[], &[]);
            let mut retained = plan.retained.iter();
            assert!(!retained.any(|r| r.modification.choice.is_some()), "{case}");
            // In particular, no word of the free driver.
            assert_eq!(other_warnings(&plan), [], "{case}");
            let leftover = RPM_FUSION.to_owned();
            assert_eq!(
                *reason(&plan, &driver),
                ExcludedReason::LeftoverInPlace { leftover },
                "{case}"
            );
            // Its module, signed on the machine, could not be loaded there.
            let mut excluded = plan.excluded.iter();
            let entry = excluded.find(|e| e.modification.id == "eac-boot-entry");
            let entry = entry.unwrap();
            let leftovers = vec![RPM_FUSION.to_owned()];
            let incompatible = ExcludedReason::LeftoverIncompatible { leftovers };
            if unknown_key {
                assert_eq!(entry.other_reasons, [incompatible], "{case}");
            } else {
                assert_eq!(entry.reason, incompatible, "{case}");
            }
            let missing = vec![driver.clone()];
            assert_eq!(
                *reason(&plan, &cuda),
                ExcludedReason::MissingPrerequisites { missing },
                "{case}"
            );
            let leftover = RPM_FUSION.to_owned();
            let expected = if unknown_key {
                self::unknown_key(Some(REMOVAL))
            } else {
                ExcludedReason::LeftoverInPlace { leftover }
            };
            assert_eq!(*reason(&plan, &signed), expected, "{case}");
            let candidates = vec![driver.clone(), signed.clone()];
            let [planned] = &plan.leftovers[..] else {
                panic!("{case}: {:?}", plan.leftovers);
            };
            assert_eq!(planned.leftover.id, RPM_FUSION);
            assert_eq!(
                planned.outcome,
                LeftoverOutcome::LeftInPlace(LeftInPlaceReason::OnlyOnRequest { candidates }),
                "{case}"
            );
            // Without it, a driver is retained as before, unless an unknown key is there.
            let plan = plan_with(&catalogue, &bare(), &[], &[]);
            let decided = decided(&plan);
            assert!(
                decided.contains(&driver) || decided.contains(&signed) || unknown_key,
                "{case}"
            );
        }
    }
}

#[test]
fn performance_replaces_the_driver_of_rpm_fusion_and_keeps_its_enrolled_key() {
    let catalogue = catalogue();
    let list = unknown_mok();
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let [driver, cuda] = ["nvidia-driver", "cuda"].map(|id| format!("{id}{suffix}"));
        // The answer about the driver, Secure Boot, an unknown key, what the user
        // decides besides the driver, and the key that is retained.
        type Case<'c> = (
            i32,
            bool,
            bool,
            &'c [&'c str],
            &'c [&'c str],
            Option<&'c str>,
        );
        let mok = "secure-boot-mok";
        let cases: [Case; 7] = [
            (0, false, false, &[], &[], None),
            (0, false, true, &[], &[], None),
            (0, true, true, &[], &[], Some(mok)),
            // No key is enrolled yet, or the user asks for it.
            (0, true, false, &[], &[], Some(mok)),
            (0, true, false, &[mok], &[], Some(mok)),
            // The driver is not there, or perhaps not.
            (1, true, true, &[], &[], Some(mok)),
            (126, true, true, &[], &[], Some(mok)),
        ];
        for (code, secure_boot, enrolled, added, refused, expected) in cases {
            let case = format!("{driver}, {code}, {enrolled}, {added:?}, {refused:?}");
            let bare = machine(card, V3_FLAGS, secure_boot)
                .secure_boot(secure_boot, enrolled.then_some(&list[..]));
            let machine = with_rpm_fusion_answer(&catalogue, bare, code);
            let added = [&[driver.as_str()], added].concat();
            let plan = plan_with(&catalogue, &machine, &added, refused);
            let mut ids = Vec::from_iter(expected);
            ids.extend([driver.as_str(), cuda.as_str()]);
            let ids_of_plan = decided(&plan);
            let without_kernel = ids_of_plan.iter().filter(|id| !id.starts_with("kernel"));
            assert_eq!(Vec::from_iter(without_kernel), ids, "{case}");
            let by = driver.clone();
            // Nothing is replaced before the key that signs the new one is confirmed.
            if secure_boot && code == 1 {
                assert_eq!(after_the_local_key(&plan), [""; 0], "{case}");
                continue;
            }
            if secure_boot {
                assert_eq!(after_the_local_key(&plan), ids[1..], "{case}");
                let told = other_warnings(&plan);
                assert!(
                    matches!(told[0], Warning::LocalKeyFirst { .. }),
                    "{case}: {told:?}"
                );
                continue;
            }
            assert_eq!(other_warnings(&plan), [], "{case}");
            assert_eq!(
                *outcome(&plan, RPM_FUSION),
                LeftoverOutcome::Replaced { by },
                "{case}"
            );
        }
    }
}

#[test]
fn performance_keeps_the_enrolled_key_once_applied() {
    let catalogue = catalogue();
    let list = unknown_mok();
    let mok = "secure-boot-mok";
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let driver = format!("nvidia-driver{suffix}");
        let driver = driver.as_str();
        let check = format!(
            "rpm -q akmod-nvidia{suffix} nvidia-driver{suffix} && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check"
        );
        let enrolled = || {
            let machine = machine(card, V3_FLAGS, true).secure_boot(true, Some(&list));
            with_rpm_fusion_answer(&catalogue, machine, 1)
        };
        let keys = |plan: &Plan| -> Vec<String> {
            let ids = decided(plan).into_iter();
            ids.filter(|id| id.starts_with("secure-boot")).collect()
        };

        // The user switches, then comes back once it is done.
        let before = with_rpm_fusion(&catalogue, enrolled());
        let first = plan_with(&catalogue, &before, &[driver], &[]);
        assert_eq!(keys(&first), [mok]);
        let after = enrolled().command(&check, 0, "");
        let next = plan_with(&catalogue, &after, &[], &[]);
        // Only the user asks for the local key.
        assert_eq!(keys(&next), [""; 0]);
        assert_eq!(
            *retained_reason(&next, driver),
            RetainedReason::AlreadyApplied
        );
        assert!(next.leftovers.is_empty());
        assert_eq!(next.warnings, []);
        // These remain impossible with this key, unless the user asks for the driver.
        assert_eq!(*reason(&next, "eac-boot-entry"), unknown_key(None));
        let signed = format!("nvidia-signed{suffix}");
        assert_eq!(*reason(&next, &signed), unknown_key(Some(REMOVAL)));

        let plan = plan_with(&catalogue, &after, &[driver], &[]);
        assert_eq!(keys(&plan), [mok]);
        assert!(delicate(&plan).contains(&driver.to_owned()));

        // In every other case, the choice of the key does not change.
        let unanswered = enrolled().failing_command(&check, ErrorKind::TimedOut);
        for machine in [enrolled(), unanswered] {
            assert_eq!(keys(&plan_with(&catalogue, &machine, &[], &[])), [""; 0]);
            assert_eq!(
                keys(&plan_with(&catalogue, &machine, &[driver], &[])),
                [mok]
            );
        }
        let without_mok = after.secure_boot(true, None);
        let plan = plan_with(&catalogue, &without_mok, &[], &[]);
        assert_eq!(keys(&plan), [""; 0]);
        let without_secure_boot = without_mok.secure_boot(false, Some(&list));
        let plan = plan_with(&catalogue, &without_secure_boot, &[], &[]);
        assert_eq!(keys(&plan), [""; 0]);
    }
}

/// Its key cannot be asked for there, and the protected games need Secure Boot. Where it is only off,
/// the user can still turn it on.
#[test]
fn the_protected_driver_needs_a_firmware_that_has_secure_boot() {
    let catalogue = catalogue();
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let performance = format!("nvidia-driver{suffix}");
        let signed = format!("nvidia-signed{suffix}");
        let check = check_of(&catalogue, &signed);
        let off = || machine(card, V3_FLAGS, false);
        let asked = [signed.as_str()];

        let plan = plan_with(&catalogue, &off(), &asked, &[]);
        assert!(plan.ids_to_run().contains(&signed.as_str()));

        let plan = plan_with(&catalogue, &off().without_secure_boot(), &asked, &[]);
        let detections = vec![Detection::SecureBootAvailable];
        let missing = ExcludedReason::NotDetected { detections };
        assert_eq!(*reason(&plan, &signed), missing);
        assert!(plan.ids_to_run().contains(&performance.as_str()));

        // It is already there: the one that suits this computer replaces it.
        let installed = || off().command(&check, 0, "");
        let plan = plan_with(&catalogue, &installed(), &[], &[]);
        assert!(!plan.ids_to_run().contains(&performance.as_str()));
        let plan = plan_with(&catalogue, &installed().without_secure_boot(), &[], &[]);
        assert!(plan.ids_to_run().contains(&performance.as_str()));
        assert_eq!(*reason(&plan, &signed), missing);
    }
}

/// The one that the documentation of Fedora has the user enrol, or that Pixodrome asked for.
#[test]
fn the_local_key_that_is_enrolled_is_used_again() {
    let catalogue = catalogue();
    let list = enrolled_local_key();
    let mok = "secure-boot-mok";
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let driver = format!("nvidia-driver{suffix}");
        let driver = driver.as_str();
        let signed = format!("nvidia-signed{suffix}");
        let enrolled = || {
            machine(card, V3_FLAGS, true)
                .secure_boot(true, Some(&list))
                .local_key()
        };
        // Without a driver, the user chooses it, as with any unknown key.
        let plan = plan_with(&catalogue, &enrolled(), &[], &[]);
        assert_eq!(delicate(&plan), [""; 0]);
        let to_play = Warning::ProtectedGamesOnRequest {
            add: vec![signed.clone()],
        };
        assert_eq!(plan.warnings, [to_play, Warning::NvidiaFreeDriver]);
        assert_eq!(*reason(&plan, &signed), unknown_key(Some(REMOVAL)));

        let plan = plan_with(&catalogue, &enrolled(), &[driver], &[]);
        assert!(delicate(&plan).contains(&mok.to_owned()), "{suffix}");
        let list = plan.ids_to_run();
        assert!(list.contains(&driver) && !list.contains(&mok), "{list:?}");
        // The root helper finds it too, but not if akmods made another key since.
        const ROOT_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-signatures enrolled /etc/pki/akmods/certs/public_key.der";
        let refused = |machine: &FakeMachine| {
            let run = |script: &str, limit| machine.run(script, limit);
            objections(&list, &catalogue, &analyse(machine).unwrap(), &run, &run)
        };
        assert_eq!(refused(&enrolled().command(ROOT_CHECK, 0, "")), []);
        let missing = Objection::MissingPrerequisite {
            id: driver.into(),
            candidates: vec![mok.into()],
        };
        for code in [1, 126] {
            // Whatever the copy says.
            let changed = enrolled().command(ROOT_CHECK, code, "");
            assert_eq!(refused(&changed), std::slice::from_ref(&missing));
        }

        // The user can still ask for the other driver. What is there is then not said to be in the
        // way.
        let in_the_way = |plan: &Plan| {
            let mut warnings = plan.warnings.iter();
            warnings.any(|w| matches!(w, Warning::AppliedIncompatible { .. }))
        };
        let plan = plan_with(&catalogue, &enrolled(), &[&signed], &[]);
        assert_eq!(delicate(&plan), [SIGNED_KEY, &signed, REMOVAL]);
        assert!(!in_the_way(&plan));
    }
}

/// The driver that the former key signed still works: only the next one would be refused.
#[test]
fn a_local_key_made_again_is_to_enrol_without_a_false_alarm() {
    let catalogue = catalogue();
    let driver_check = "rpm -q akmod-nvidia nvidia-driver && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check";
    let with_signer = |code| {
        machine(RTX_5090, V3_FLAGS, true)
            .secure_boot(true, Some(&enrolled_local_key()))
            .bytes(LOCAL_KEY, b"another certificate")
            .bytes(FORMER_LOCAL_KEY, LOCAL_CERTIFICATE)
            .command(LOCAL_KEY_CHECK, 1, "")
            .command(driver_check, 0, "")
            .command(DRIVER_KEY_CHECK, code, "")
    };
    let missing = |plan: &Plan| {
        let mut warnings = plan.warnings.iter();
        warnings.any(|w| matches!(w, Warning::NvidiaKeyMissing { .. }))
    };
    let keys = |plan: &Plan| {
        let mut ids = plan
            .ids_to_run()
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        ids.retain(|id| id.starts_with("secure-boot"));
        ids
    };
    let plan = plan_with(&catalogue, &with_signer(0), &[], &[]);
    assert!(!missing(&plan));
    // Only the user asks for a local key.
    assert_eq!(keys(&plan), [""; 0]);
    let asked = plan_with(&catalogue, &with_signer(0), &["nvidia-driver"], &[]);
    assert_eq!(keys(&asked), ["secure-boot-mok"]);
    assert!(missing(&plan_with(&catalogue, &with_signer(1), &[], &[])));

    // What the kernel in use accepts counts more than any list of keys.
    let accepted = with_signer(1).command(DRIVER_SIGNATURE_CHECK, 0, "");
    assert!(!missing(&plan_with(&catalogue, &accepted, &[], &[])));
    // Perhaps the key of today signed this driver: building it again is only for later, if this
    // key is not enough.
    let refused = with_signer(1).command(DRIVER_SIGNATURE_CHECK, 1, "");
    let plan = plan_with(&catalogue, &refused, &[], &[]);
    let expected = Warning::NvidiaKeyMissing {
        driver: "nvidia-driver".into(),
        keys: vec!["secure-boot-mok".into()],
        planned_key: None,
        replaced_by: None,
        ways: vec![
            WayOut::ProtectedGames {
                add: vec!["nvidia-signed".into()],
            },
            WayOut::SignDriver {
                add: vec!["nvidia-driver".into()],
            },
            WayOut::TurnSecureBootOff,
        ],
        rebuild_once_accepted: Some(REBUILD_DRIVER),
    };
    assert!(plan.warnings.contains(&expected), "{:?}", plan.warnings);
}

/// The packages of the driver are there, but not its module: it is repaired, and neither
/// the other driver nor another key takes the place of what is there.
#[test]
fn a_driver_without_its_module_is_repaired_and_not_replaced() {
    let catalogue = catalogue();
    let list = unknown_mok();
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let driver = format!("nvidia-driver{suffix}");
        let cuda = format!("cuda{suffix}");
        let packages = format!("rpm -q akmod-nvidia{suffix} nvidia-driver{suffix}");
        let without_module = |secure_boot| {
            machine(card, V3_FLAGS, secure_boot)
                .secure_boot(secure_boot, secure_boot.then_some(&list))
                .command(&packages, 0, "")
        };
        // The repair signs it with the local key. Nothing tells that this driver does not work: its
        // repair waits for this key, which is perhaps the unknown one. Nobody has to ask for it again.
        let key = "secure-boot-mok";
        for (secure_boot, added, keys, waiting) in [
            (false, &[][..], &[][..], &[][..]),
            (true, &[], &[key], &[driver.as_str(), cuda.as_str()]),
            (
                true,
                &[driver.as_str()],
                &[key],
                &[driver.as_str(), cuda.as_str()],
            ),
        ] {
            let plan = plan_with(&catalogue, &without_module(secure_boot), added, &[]);
            let state = |id: &str| {
                let mut retained = plan.retained.iter();
                retained
                    .find(|r| r.modification.id == id)
                    .map(|r| r.state.clone())
            };
            assert_eq!(after_the_local_key(&plan), waiting);
            let expected = (!secure_boot).then_some(State::ToDo);
            assert_eq!(state(&driver), expected, "{secure_boot}");
            let ids = decided(&plan);
            assert!(!ids.contains(&format!("nvidia-signed{suffix}")), "{ids:?}");
            let retained = ids.iter().filter(|id| id.starts_with("secure-boot"));
            assert_eq!(Vec::from_iter(retained), keys);
        }
        // It stays if the user refuses the repair.
        let plan = plan_with(&catalogue, &without_module(false), &[], &[&driver]);
        let id = driver.clone();
        assert!(plan.warnings.contains(&Warning::AppliedRefused { id }));
    }
}

/// Its key is needed no more once the driver of Universal Blue is there.
const REMOVAL: &str = "akmods-key-removal";

/// The key that Secure Boot needs for the driver of Universal Blue.
const SIGNED_KEY: &str = "universal-blue-key";

/// The driver "Performance" is there, and only root reads the key that would sign it: the kernel
/// in use tells that Secure Boot refuses it, whatever the lists of keys say.
#[test]
fn a_driver_that_secure_boot_refuses_gives_one_warning_with_the_ways_out() {
    let catalogue = catalogue();
    let list = unknown_mok();
    for (card, driver, signed) in [
        (RTX_5090, "nvidia-driver", "nvidia-signed"),
        (GTX_1070, "nvidia-driver-580xx", "nvidia-signed-580xx"),
    ] {
        let applied = |answer| {
            machine(card, V3_FLAGS, true)
                .command(&check_of(&catalogue, driver), 0, "")
                .command(DRIVER_KEY_CHECK, i32::from(answer != 0), "")
                .command(DRIVER_SIGNATURE_CHECK, answer, "")
        };
        let told = |machine: &FakeMachine, added: &[&str], refused: &[&str]| {
            let plan = plan_with(&catalogue, machine, added, refused);
            let warnings = plan.warnings.into_iter();
            Vec::from_iter(warnings.filter_map(|warning| match warning {
                Warning::NvidiaKeyMissing {
                    driver: named,
                    planned_key,
                    replaced_by,
                    ways,
                    rebuild_once_accepted,
                    ..
                } => {
                    assert_eq!(named, driver);
                    // The plan does not know which key signed it, or whether one did: the key of
                    // today may not be enough. Said once, and only of a driver that stays.
                    let signs = |way: &WayOut| matches!(way, WayOut::SignDriver { .. });
                    let rebuilds = |way: &WayOut| matches!(way, WayOut::RebuildDriver { .. });
                    let asks = planned_key.is_some() || ways.iter().any(signs);
                    let asks = asks && replaced_by.is_none();
                    assert_eq!(
                        rebuild_once_accepted,
                        (asks && !ways.iter().any(rebuilds)).then_some(REBUILD_DRIVER)
                    );
                    Some((planned_key, ways))
                }
                Warning::NotReadyForSecureBoot { modifications, .. } => {
                    assert!(modifications.iter().all(|m| m.id != driver), "told twice");
                    None
                }
                _ => None,
            }))
        };
        let protected_games = WayOut::ProtectedGames {
            add: vec![signed.into()],
        };
        let rebuild = WayOut::RebuildDriver {
            command: REBUILD_DRIVER,
        };
        let off = WayOut::TurnSecureBootOff;

        // Most often, the MOK screen was missed.
        let mok = "secure-boot-mok";
        let ask_again = WayOut::SignDriver {
            add: vec![driver.into()],
        };
        let ways = vec![protected_games.clone(), ask_again, off.clone()];
        assert_eq!(told(&applied(1), &[], &[]), [(None, ways)]);
        // What the plan already does is not proposed again, nor what cannot be with it.
        let ways = vec![off.clone()];
        let asked = Some(mok.to_owned());
        assert_eq!(told(&applied(1), &[mok], &[]), [(asked, ways)]);
        // Replaced in this pass, it needs no key: the one of the new driver is told.
        let new = Some(SIGNED_KEY.to_owned());
        assert_eq!(
            told(&applied(1), &[signed], &[]),
            [(new, vec![off.clone()])]
        );

        // A MOK key is, perhaps the one of akmods: only the user asks for it again.
        let unknown = applied(1).secure_boot(true, Some(&list));
        let ask_again = WayOut::SignDriver {
            add: vec![driver.into()],
        };
        let ways = vec![
            protected_games.clone(),
            ask_again,
            rebuild.clone(),
            off.clone(),
        ];
        assert_eq!(told(&unknown, &[], &[]), [(None, ways)]);

        // Accepted, requested, or without an answer: nothing is claimed. Nor without Secure Boot.
        for answer in [0, 10] {
            assert_eq!(told(&applied(answer), &[], &[]), []);
        }
        let unknown = applied(126).secure_boot(true, Some(&list));
        assert_eq!(told(&unknown, &[], &[]), []);
        // But without any key that could have signed it, no kernel accepts it.
        assert_eq!(told(&applied(126), &[], &[]).len(), 1);
        assert_eq!(told(&applied(1).secure_boot(false, None), &[], &[]), []);
        // Another part of the computer already says that the driver has to come back.
        let missing = applied(1).command(DRIVER_MODULE_CHECK, 1, "");
        let missing = missing.command(DRIVER_MODULE_KERNELS, 0, "");
        assert_eq!(told(&missing, &[], &[]), []);
        // A restart is awaited for this driver: the module in use is perhaps the former one.
        let expected = format!(r#"{{"modifications":["{driver}"]}}"#);
        let waits = applied(1).file("/run/pixodrome-restart.json", &expected);
        assert_eq!(told(&waits, &[], &[]), []);
        // Root left the certificate of this key for everyone: it is known not to be enrolled
        // yet, and it still only waits for the MOK screen.
        let known = |machine: FakeMachine| {
            let machine = machine.bytes(LOCAL_KEY, LOCAL_CERTIFICATE);
            machine.command(LOCAL_KEY_CHECK, 1, "")
        };
        assert_eq!(told(&known(applied(10)), &[], &[]), []);
        let waits = known(applied(126)).file("/run/pixodrome-restart.json", &expected);
        assert_eq!(told(&waits, &[], &[]), []);
        assert_eq!(told(&known(applied(126)), &[], &[]).len(), 1);
    }
}

#[test]
fn a_leftover_driver_that_secure_boot_refuses_is_told_too() {
    let catalogue = catalogue();
    let mok = "secure-boot-mok";
    let told = |machine: FakeMachine, added: &[&str]| {
        let machine = with_rpm_fusion(&catalogue, machine).command(DRIVER_SIGNATURE_CHECK, 1, "");
        let plan = plan_with(&catalogue, &machine, added, &[]);
        let mut warnings = plan.warnings.into_iter();
        warnings.find(|warning| matches!(warning, Warning::NvidiaKeyMissing { .. }))
    };
    let expected = |planned: bool, ways: &[WayOut], rebuild: bool| {
        Some(Warning::NvidiaKeyMissing {
            driver: RPM_FUSION.into(),
            keys: vec![mok.into()],
            planned_key: planned.then(|| mok.into()),
            replaced_by: None,
            ways: [ways, &[WayOut::TurnSecureBootOff]].concat(),
            rebuild_once_accepted: rebuild.then_some(REBUILD_DRIVER),
        })
    };
    let protected_games = WayOut::ProtectedGames {
        add: vec!["nvidia-signed".into()],
    };
    // The same akmods builds it, and signs it with the same key.
    let accept = WayOut::SignDriver {
        add: vec![mok.into()],
    };
    let rebuild = WayOut::RebuildDriver {
        command: REBUILD_DRIVER,
    };
    let computer = || machine(RTX_5090, V3_FLAGS, true);
    let ways = [protected_games.clone(), accept.clone()];
    assert_eq!(told(computer(), &[]), expected(false, &ways, true));
    assert_eq!(told(computer(), &[mok]), expected(true, &[], true));
    // Perhaps this key, and then it did not sign this driver.
    let unknown = computer().secure_boot(true, Some(&unknown_mok()));
    let ways = [protected_games, accept, rebuild];
    assert_eq!(told(unknown, &[]), expected(false, &ways, false));
    // The key of today is accepted: another one signed this driver, and this is the repair.
    let enrolled = computer().secure_boot(true, Some(&enrolled_local_key()));
    let [protected_games, _, rebuild] = ways;
    let ways = [protected_games.clone(), rebuild];
    let enrolled = told(enrolled.local_key(), &[]);
    assert_eq!(enrolled, expected(false, &ways, false));
    // The former one is, and not the one of today: building again would do nothing before.
    let replaced = computer()
        .secure_boot(true, Some(&enrolled_local_key()))
        .bytes(LOCAL_KEY, b"another certificate")
        .bytes(FORMER_LOCAL_KEY, LOCAL_CERTIFICATE)
        .command(LOCAL_KEY_CHECK, 1, "");
    let accept = WayOut::SignDriver {
        add: vec![mok.into()],
    };
    let ways = [protected_games, accept];
    assert_eq!(told(replaced, &[]), expected(false, &ways, true));
}

/// A kernel of CachyOS that the former personal key signed refuses the driver, and this is already told.
#[test]
fn a_kernel_that_refuses_the_driver_is_the_only_warning() {
    let catalogue = catalogue();
    let machine = || {
        with_former_key(machine(RTX_5090, V3_FLAGS, true), 0)
            .command(&check_of(&catalogue, "kernel-cachyos-gcc"), 0, "")
            .command(&check_of(&catalogue, "nvidia-driver"), 0, "")
            .command(DRIVER_SIGNATURE_CHECK, 1, "")
    };
    let count = |machine: FakeMachine| {
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        let warnings = plan.warnings.iter();
        let about = warnings.filter(|w| {
            matches!(
                w,
                Warning::NvidiaKeyMissing { .. } | Warning::RefusedKernels { .. }
            )
        });
        about.count()
    };
    assert_eq!(count(machine().command(DRIVER_KEY_CHECK, 0, "")), 1);
    // The driver itself has another key: the kernel of Fedora would refuse it too.
    assert_eq!(count(machine().command(DRIVER_KEY_CHECK, 1, "")), 2);
}

/// Its check, for a key that is enrolled or not.
fn with_signed_key(catalogue: &Catalogue, machine: FakeMachine, enrolled: bool) -> FakeMachine {
    machine.command(&check_of(catalogue, SIGNED_KEY), i32::from(!enrolled), "")
}

fn check_of(catalogue: &Catalogue, id: &str) -> String {
    let mut modifications = catalogue.modifications.iter();
    let modification = modifications.find(|m| m.id == id).unwrap();
    modification.check.as_ref().unwrap().trim().to_owned()
}

#[test]
fn asks_for_the_missing_key_of_the_signed_driver_and_nothing_else() {
    let catalogue = catalogue();
    for (card, signed) in [
        (RTX_5090, "nvidia-signed"),
        (GTX_1070, "nvidia-signed-580xx"),
    ] {
        let key_check = check_of(&catalogue, SIGNED_KEY);
        let missing = |planned: bool, ways: &[WayOut]| Warning::NvidiaKeyMissing {
            driver: signed.into(),
            keys: vec![SIGNED_KEY.into()],
            planned_key: planned.then(|| SIGNED_KEY.into()),
            replaced_by: None,
            ways: [ways, &[WayOut::TurnSecureBootOff]].concat(),
            // Its key is known: nothing is built here.
            rebuild_once_accepted: None,
        };
        let accept = WayOut::SignDriver {
            add: vec![signed.into()],
        };
        let installed = |secure_boot, code| {
            machine(card, V3_FLAGS, secure_boot).command(&check_of(&catalogue, signed), code, "")
        };
        let states = |plan: &Plan| {
            let mut states = [signed, SIGNED_KEY].map(|id| {
                let mut retained = plan.retained.iter();
                retained
                    .find(|r| r.modification.id == id)
                    .map(|r| r.state.clone())
            });
            states.each_mut().map(Option::take)
        };

        // Up to date or not, the driver is there: only its key is to ask for.
        for code in [0, 11, 12] {
            let shown = with_signed_key(&catalogue, installed(true, code), false);
            let plan = plan_with(&catalogue, &shown, &[], &[]);
            assert_eq!(delicate(&plan), [SIGNED_KEY, signed, "eac-boot-entry"]);
            assert_eq!(states(&plan)[1], Some(State::ToDo));
            assert_eq!(states(&plan)[0] == Some(State::Done), code == 0);
            assert_eq!(plan.warnings, [missing(true, &[])]);

            // Refusing it brings no other driver, nor any word of the free one.
            let plan = plan_with(&catalogue, &shown, &[], &[SIGNED_KEY]);
            let mut retained = plan.retained.iter();
            assert!(!retained.any(|r| r.modification.choice.is_some()));
            assert_eq!(plan.warnings, [missing(false, &[])]);
        }

        // The kernel in use tells more than the lists of keys: it was signed again, for example.
        for (answer, expected) in [(0, vec![]), (1, vec![missing(true, &[])])] {
            let shown = with_signed_key(&catalogue, installed(true, 0), false);
            let shown = shown.command(DRIVER_SIGNATURE_CHECK, answer, "");
            assert_eq!(plan_with(&catalogue, &shown, &[], &[]).warnings, expected);
        }

        // Enrolled, or without any answer: no alarm.
        let shown = with_signed_key(&catalogue, installed(true, 0), true);
        let plan = plan_with(&catalogue, &shown, &[], &[]);
        assert_eq!(states(&plan), [Some(State::Done), Some(State::Done)]);
        assert_eq!(plan.warnings, []);
        for silent in [
            installed(true, 0).command(&key_check, 126, ""),
            installed(true, 0).command(&key_check, 126, "bash: mokutil: command not found"),
            installed(true, 0).failing_command(&key_check, ErrorKind::TimedOut),
        ] {
            let plan = plan_with(&catalogue, &silent, &[], &[]);
            assert_eq!(delicate(&plan), [SIGNED_KEY, signed, "eac-boot-entry"]);
            assert_eq!(states(&plan)[0], Some(State::Done));
            assert!(matches!(states(&plan)[1], Some(State::Undetermined { .. })));
            assert_eq!(plan.warnings, []);
        }

        // Without Secure Boot, the driver loads: nothing to say.
        let shown = with_signed_key(&catalogue, installed(false, 0), false);
        let plan = plan_with(&catalogue, &shown, &[], &[]);
        assert_eq!(delicate(&plan), [signed, "eac-boot-entry"]);
        assert_eq!(plan.warnings, []);

        // Not installed yet: the key comes with it, without any alarm.
        let new = machine(card, V3_FLAGS, true);
        let plan = plan_with(&catalogue, &new, &[], &[]);
        assert_eq!(delicate(&plan), [SIGNED_KEY, signed, "eac-boot-entry"]);
        assert_eq!(plan.warnings, []);

        // Neither request was confirmed: the old key keeps the driver out of the
        // plan, which still says that it cannot load, and asks again on request.
        let unknown = installed(true, 0).secure_boot(true, Some(&unknown_mok()));
        let shown = with_signed_key(&catalogue, unknown, false);
        let plan = plan_with(&catalogue, &shown, &[], &[]);
        assert_eq!(
            plan.warnings,
            [missing(false, std::slice::from_ref(&accept))]
        );
        let again = plan_with(&catalogue, &shown, &[signed], &[]);
        assert_eq!(delicate(&again), [SIGNED_KEY, signed, REMOVAL]);
        assert_eq!(states(&again), [Some(State::Done), Some(State::ToDo)]);
    }
}

/// What keeps a modification out as long as an unknown key is enrolled.
fn unknown_key(lifted_by: Option<&str>) -> ExcludedReason {
    ExcludedReason::RuledOut {
        detections: vec![Detection::UnknownMok],
        lifted_by: lifted_by.map(str::to_owned),
    }
}

#[test]
fn protected_games_replaces_the_driver_of_rpm_fusion() {
    let catalogue = catalogue();
    for (card, signed) in [
        (RTX_5090, "nvidia-signed"),
        (GTX_1070, "nvidia-signed-580xx"),
    ] {
        for (code, secure_boot) in [(0, true), (0, false), (126, true)] {
            let bare = machine(card, V3_FLAGS, secure_boot);
            let machine = with_rpm_fusion_answer(&catalogue, bare, code);
            let kept_first = RPM_FUSION.to_owned();
            if secure_boot {
                // The driver that is there stays until the MOK screen has confirmed the key.
                let first = plan_with(&catalogue, &machine, &[signed], &[]);
                assert_eq!(delicate(&first), [SIGNED_KEY]);
                let later = Warning::LocalKeyFirst {
                    key: SIGNED_KEY.into(),
                    waiting: vec![signed.into(), "eac-boot-entry".into()],
                    kept: vec![kept_first],
                    refused_driver: None,
                    starts_on: Some(StartingKernel::Fedora),
                };
                assert_eq!(first.warnings[0], later);
            }
            let machine = with_signed_key(&catalogue, machine, secure_boot);
            let plan = plan_with(&catalogue, &machine, &[signed], &[]);
            let by = signed.to_owned();
            // No key has to go, and the old driver is surely gone once the new one is there.
            let outcome_expected = if code == 0 {
                LeftoverOutcome::Replaced { by }
            } else {
                let reason = UndeterminedReason::CheckNotRun;
                LeftoverOutcome::ReplacedIfPresent { by, reason }
            };
            let mut expected = vec![signed, "eac-boot-entry"];
            if secure_boot {
                expected.insert(0, SIGNED_KEY);
            }
            assert_eq!(delicate(&plan), expected);
            assert_eq!(*outcome(&plan, RPM_FUSION), outcome_expected);
            assert_eq!(plan.warnings, []);
        }
    }
}

#[test]
fn protected_games_removes_the_akmods_key_when_an_unknown_one_is_enrolled() {
    let catalogue = catalogue();
    let list = unknown_mok();
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let [signed, driver] = ["nvidia-signed", "nvidia-driver"].map(|id| format!("{id}{suffix}"));
        let (signed, driver) = (signed.as_str(), driver.as_str());
        let driver_check = format!(
            "rpm -q akmod-nvidia{suffix} nvidia-driver{suffix} && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check"
        );
        let enrolled = |secure_boot, code| {
            let machine =
                machine(card, V3_FLAGS, secure_boot).secure_boot(secure_boot, Some(&list));
            with_rpm_fusion_answer(&catalogue, machine, code)
        };
        // The driver of RPM Fusion, then the one of Terra, then none.
        for (case, machine) in [
            ("RPM Fusion", enrolled(true, 0)),
            ("RPM Fusion, no Secure Boot", enrolled(false, 0)),
            ("Terra", enrolled(true, 1).command(&driver_check, 0, "")),
            ("none", enrolled(true, 1)),
        ] {
            // Nothing changes without a choice of the user.
            let by_itself = plan_with(&catalogue, &machine, &[], &[]);
            let mut retained = by_itself.retained.iter();
            assert!(!retained.any(|r| [signed, REMOVAL].contains(&r.modification.id.as_str())));
            assert_eq!(*reason(&by_itself, signed), unknown_key(Some(REMOVAL)));

            // The new key and the driver first, so that the machine always has one
            // that works.
            let expected = match case {
                "RPM Fusion, no Secure Boot" => vec![signed, REMOVAL],
                _ => vec![SIGNED_KEY, signed, REMOVAL],
            };
            // A driver that is there stays until the MOK screen has confirmed the new key.
            if ["RPM Fusion", "Terra"].contains(&case) {
                let first = plan_with(&catalogue, &machine, &[signed], &[]);
                assert_eq!(delicate(&first), [SIGNED_KEY], "{case}");
                assert_eq!(
                    after_the_local_key(&first),
                    [signed, FEDORA, REMOVAL],
                    "{case}"
                );
            }
            let confirmed = case != "RPM Fusion, no Secure Boot" && case != "none";
            let machine = with_signed_key(&catalogue, machine, confirmed);
            let chosen = plan_with(&catalogue, &machine, &[signed], &[]);
            assert_eq!(delicate(&chosen), expected, "{case}");
            assert_eq!(*retained_reason(&chosen, signed), RetainedReason::Chosen);
            let choice = signed.to_owned();
            assert_eq!(
                *retained_reason(&chosen, REMOVAL),
                RetainedReason::RequiredBy { choice }
            );
            // The entry waits for an analysis without any unknown key.
            assert_eq!(*reason(&chosen, "eac-boot-entry"), unknown_key(None));
            let asked = plan_with(&catalogue, &machine, &[signed, "eac-boot-entry"], &[]);
            assert_eq!(delicate(&asked), expected, "{case}");

            // Refusing the removal leaves the driver out, and says why.
            let refused = plan_with(&catalogue, &machine, &[], &[REMOVAL]);
            let mut excluded = refused.excluded.iter();
            let entry = excluded.find(|e| e.modification.id == signed).unwrap();
            assert_eq!(entry.reason, unknown_key(None), "{case}");
            let missing = vec![REMOVAL.to_owned()];
            let missing = ExcludedReason::MissingPrerequisites { missing };
            assert!(entry.other_reasons.contains(&missing), "{case}");

            let error_with = |added: &[&str], refused: &[&str]| {
                let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
                let choices = Choices {
                    added: owned(added),
                    refused: owned(refused),
                };
                compute_plan(&catalogue, &analysis(&machine, &catalogue), &choices).unwrap_err()
            };
            assert_eq!(
                error_with(&[signed], &[REMOVAL]),
                ChoiceError::PrerequisiteRefused {
                    choice: signed.into(),
                    prerequisite: REMOVAL.into(),
                }
            );
            // Never the request to enrol the key that is to be deleted. Without
            // Secure Boot, that one cannot be asked for.
            let mok = "secure-boot-mok";
            if case.ends_with("no Secure Boot") {
                let plan = plan_with(&catalogue, &machine, &[signed, mok], &[]);
                assert_eq!(delicate(&plan), [signed, REMOVAL]);
                continue;
            }
            assert_eq!(
                error_with(&[signed, mok], &[]),
                ChoiceError::Incompatible {
                    choices: [signed.into(), mok.into()],
                    conflict: [signed.into(), mok.into()],
                }
            );
        }

        // After the restart: both requests confirmed, then only the enrolment,
        // which leaves an unknown key.
        let signed_check = format!(
            "/usr/libexec/pixodrome/pixodrome-nvidia-signed check {}",
            if suffix.is_empty() { "open" } else { "lts" }
        );
        let after = || {
            let machine = enrolled(true, 1).command(&signed_check, 0, "");
            with_signed_key(&catalogue, machine, true)
        };
        let confirmed = plan_with(&catalogue, &after().secure_boot(true, None), &[], &[]);
        assert_eq!(delicate(&confirmed), [SIGNED_KEY, signed, "eac-boot-entry"]);
        assert_eq!(confirmed.warnings, []);
        let unconfirmed = plan_with(&catalogue, &after(), &[], &[]);
        assert_eq!(delicate(&unconfirmed), [""; 0]);
        assert_eq!(*reason(&unconfirmed, signed), unknown_key(Some(REMOVAL)));
        assert_eq!(*reason(&unconfirmed, "eac-boot-entry"), unknown_key(None));
        // The reasons above say it.
        assert_eq!(unconfirmed.warnings, []);
        // Asked again, the driver is done and the removal is not.
        let again = plan_with(&catalogue, &after(), &[signed], &[]);
        let to_run = again.retained.iter().filter(|r| r.to_run());
        let to_run = Vec::from_iter(to_run.map(|r| r.modification.id.as_str()));
        assert!(to_run.contains(&REMOVAL) && !to_run.contains(&signed));
        // The other driver no longer brings the removal.
        let performance = plan_with(&catalogue, &enrolled(true, 0), &[driver], &[]);
        assert!(!delicate(&performance).contains(&REMOVAL.to_owned()));
    }
}

#[test]
fn every_request_for_the_mok_screen_uses_the_code_that_pixodrome_gives() {
    const SCRIPTS: &str = "/usr/libexec/pixodrome";
    // The second one looks at the facts first, then gives the code to the first one: see
    // tests/mok.sh.
    let ask = |id: &str| match id {
        REMOVAL => format!("{SCRIPTS}/pixodrome-local-key-removal ask"),
        _ => format!("{SCRIPTS}/pixodrome-mok --enroll "),
    };
    let catalogue = catalogue();
    let mut ids = Vec::new();
    for m in &catalogue.modifications {
        let commands = root_commands(m);
        // Only this script knows how to give the code, and what to cancel before.
        for option in ["--import", "--delete", "--revoke", "--timeout"] {
            assert!(!commands.contains(&format!("mokutil {option}")), "{}", m.id);
        }
        assert_eq!(
            commands.contains(&ask(&m.id)),
            m.mok_request.is_some(),
            "{}",
            m.id
        );
        if m.mok_request.is_none() {
            continue;
        }
        // Before a program that could read the input too, and nowhere else than there.
        assert!(
            commands.trim().starts_with("read -r code || true #"),
            "{}",
            m.id
        );
        let given = format!("printf '%s\\n' \"$code\" | {}", ask(&m.id));
        assert_eq!(commands.matches(&given).count(), 1, "{}", m.id);
        assert_eq!(commands.matches("$code").count(), 1, "{}", m.id);
        assert!(!commands.contains("export") && !commands.contains("set -x"));
        let notice = m.notice.as_deref().unwrap();
        for advice in [
            "Pixodrome creates it",
            "Write it down",
            "its request is cancelled",
        ] {
            assert!(notice.contains(advice), "{}: {notice}", m.id);
        }
        assert!(!notice.contains("password"), "{}: {notice}", m.id);
        assert!(
            m.summary.contains("in place of any earlier request"),
            "{}",
            m.id
        );
        ids.push(m.id.as_str());
    }
    assert_eq!(
        ids,
        [
            "secure-boot-mok",
            SIGNED_KEY,
            "nvidia-signed",
            "nvidia-signed-580xx",
            REMOVAL
        ]
    );
}

#[test]
fn says_what_all_the_commands_do_in_one_plain_sentence() {
    let catalogue = catalogue();
    let modifications = catalogue.modifications.iter().map(|m| (&m.id, &m.summary));
    let actions = catalogue.leftovers.iter().filter_map(|leftover| {
        let action = leftover.own_action()?;
        Some((&leftover.id, &action.summary))
    });
    for (id, summary) in modifications.chain(actions) {
        assert!(summary.ends_with('.'), "{id}: {summary}");
        assert!(!summary.contains('\n'), "{id}: {summary}");
        // Neither the syntax nor the tools that the reader would have to know.
        for word in ["`", "$", " --", "dnf", "bash", "sudo", "COPR"] {
            assert!(!summary.contains(word), "{id}: {summary}");
        }
    }
}

/// Otherwise each application would do again what is already there.
#[test]
fn a_machine_where_everything_is_done_has_nothing_to_run() {
    let catalogue = catalogue();
    let all = || catalogue.modifications.iter();
    // Without a check, a modification is always to do. This one only comes on request, when the
    // local key is enrolled: no longer once it is done.
    let unchecked: Vec<_> = all().filter(|m| m.check.is_none()).collect();
    assert!(unchecked.iter().all(|m| m.id == REMOVAL));
    assert_eq!(unchecked[0].mode, pixodrome_engine::Mode::Optional);
    assert!(!unchecked[0].default);

    for (card, secure_boot) in [
        (RADEON_RX_7900, true),
        (RADEON_RX_7900, false),
        (RTX_5090, true),
        (RTX_5090, false),
        (GTX_1070, true),
        (GTX_1070, false),
    ] {
        for desktop in ["GNOME", "KDE"] {
            let machine =
                machine(card, V3_FLAGS, secure_boot).env("XDG_CURRENT_DESKTOP", Some(desktop));
            let checks = all().filter_map(|m| m.check.as_ref());
            let done = checks.fold(machine, |machine, check| {
                machine.command(check.trim(), 0, "")
            });
            let plan = plan_with(&catalogue, &done, &[], &[]);
            assert!(plan.retained.len() > 20, "{card}");
            // The helper checks these as root, then leaves them alone.
            let mut to_run = plan.ids_to_run();
            to_run.retain(|id| all().any(|m| m.id == *id && !m.check_needs_root));
            assert_eq!(to_run, [""; 0], "{card} {secure_boot} {desktop}");
        }
    }
}

/// Every identifier with its root commands and the removals that it declares.
fn removals(catalogue: &Catalogue) -> Vec<(&str, &str, &[String])> {
    let modifications = catalogue.modifications.iter();
    let modifications = modifications.map(|m| (&*m.id, root_commands(m), &m.removes[..]));
    let leftovers = catalogue.leftovers.iter().filter_map(|leftover| {
        let action = leftover.own_action()?;
        Some((&*leftover.id, &*action.commands, &action.removes[..]))
    });
    modifications.chain(leftovers).collect()
}

/// The containers check that these are the right packages.
#[test]
fn every_replacement_declares_what_it_removes() {
    let catalogue = catalogue();
    for (id, commands, removes) in removals(&catalogue) {
        let replaces = [
            "dnf swap",
            "dnf remove",
            "--action=remove",
            "--allowerasing",
            "rpm -e",
            "pixodrome-nvidia-signed install",
        ];
        let replaces = replaces.iter().any(|command| commands.contains(command));
        assert_eq!(!removes.is_empty(), replaces, "{id}");
    }
}

/// The scripts of Pixodrome that a check compares with their copy: "cmp -s SOURCE COPY",
/// alone or in a loop "for script in NAME...; do".
fn compared_scripts(check: &str) -> BTreeSet<&str> {
    let mut names = BTreeSet::new();
    let mut in_loop = "";
    for line in check.lines() {
        if let Some(list) = line.trim().strip_prefix("for script in ") {
            in_loop = list.trim_end_matches("; do");
        }
        if let Some((_, compared)) = line.split_once("cmp -s /usr/libexec/pixodrome/") {
            match compared.split_whitespace().next() {
                Some("$script") => names.extend(in_loop.split_whitespace()),
                name => names.extend(name),
            }
        }
    }
    names
}

/// A computer prepared by an older version of Pixodrome keeps its copy: if the check only
/// asks whether there is one, the new script never replaces it.
#[test]
fn a_copied_script_is_compared_with_the_one_of_this_version() {
    let catalogue = catalogue();
    let mut copies = 0;
    for m in &catalogue.modifications {
        let compared = compared_scripts(m.check.as_deref().unwrap_or_default());
        for line in root_commands(m).lines() {
            let line = line.trim();
            if !line.starts_with("install ") && !line.starts_with("cp ") {
                continue;
            }
            for word in line.split_whitespace() {
                if let Some(name) = word.strip_prefix("/usr/libexec/pixodrome/") {
                    copies += 1;
                    assert!(compared.contains(name), "{}: {name} is not compared", m.id);
                }
            }
        }
    }
    assert!(copies >= 8, "only {copies} copies found");
}

/// These would take a transaction out of the control, or let DNF remove what
/// nothing needs any more (docs/adr/0007).
#[test]
fn no_command_escapes_the_control_of_the_transactions() {
    let catalogue = catalogue();
    let commands = removals(&catalogue);
    let commands = commands.iter().map(|(id, commands, _)| (*id, *commands));
    let scripts = [
        include_str!("../../../system/pixodrome-nvidia-signed"),
        include_str!("../../../system/pixodrome-mok"),
        include_str!("../../../system/96-pixodrome-sign.install"),
        include_str!("../../../system/96-pixodrome-nvidia-titles.install"),
        include_str!("../../../system/97-pixodrome-eac.install"),
        include_str!("../../../system/pixodrome-personal-key"),
        include_str!("../../../system/pixodrome-driver-key"),
        include_str!("../../../system/pixodrome-driver-kernel"),
        include_str!("../../../system/pixodrome-fedora-kernel"),
        include_str!("../../../system/pixodrome-driver-module"),
        include_str!("../../../system/pixodrome-nouveau"),
        include_str!("../../../system/pixodrome-default-kernel"),
        include_str!("../../../system/pixodrome-camera"),
        include_str!("../../../system/pixodrome-signatures"),
        include_str!("../../../system/98-pixodrome-driver-default.install"),
        include_str!("../../../system/98-pixodrome-fedora-default.install"),
    ];
    for (id, commands) in commands.chain(scripts.map(|script| ("a script", script))) {
        for escape in [
            "--no-plugins",
            "--disable-plugin",
            "pluginconfpath",
            "plugins=",
            "LIBDNF_PLUGINS_CONFIG_DIR",
            "PIXODROME_TRANSACTIONS",
            "env -i",
            "systemd-run",
            "dnf-3",
            "dnf4",
            "yum ",
            "autoremove",
            "--offline",
            "clean_requirements_on_remove=1",
            "clean_requirements_on_remove=True",
        ] {
            assert!(!commands.contains(escape), "{id}: {escape}");
        }
    }
}

/// What the application relies on when a prerequisite fails: it knows neither the
/// detections, nor an alternative that comes after what needs it.
#[test]
fn a_failed_alternative_says_enough_about_what_needs_it() {
    let catalogue = catalogue();
    let place = |id: &str| catalogue.modifications.iter().position(|m| m.id == id);
    let signatures = [
        Detection::SecureBoot,
        Detection::SetupMode,
        Detection::PersonalKey,
    ];
    for (index, modification) in catalogue.modifications.iter().enumerate() {
        let keys = modification.signed_by.as_slice();
        for id in modification.requires_any.iter().chain(keys) {
            assert!(place(id).unwrap() < index, "{id}, {}", modification.id);
        }
        // They only suit a machine where one of them is needed, or only come with what
        // needs them: before Secure Boot is turned on, for example.
        for id in keys {
            let key = &catalogue.modifications[place(id).unwrap()];
            let only = |when: &[Detection]| {
                !when.is_empty() && when.iter().all(|detection| signatures.contains(detection))
            };
            assert!(
                key.when.iter().any(|d| signatures.contains(d))
                    || only(&key.when_any)
                    || key.on_demand,
                "{id}"
            );
        }
    }
}

/// A CachyOS kernel that is there, and this key in the list of shim.
fn with_kernel_and_local_key(catalogue: &Catalogue, card: &str, secure_boot: bool) -> FakeMachine {
    machine(card, V3_FLAGS, secure_boot)
        .secure_boot(secure_boot, Some(&enrolled_local_key()))
        .local_key()
        .dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64"])
        .command(&check_of(catalogue, "kernel-cachyos-lto"), 0, "")
        .command(&check_of(catalogue, MOK), 0, "")
}

#[test]
fn the_local_key_signs_the_kernels_even_if_secure_boot_is_off() {
    let catalogue = catalogue();
    for card in [RADEON_RX_7900, RTX_5090] {
        for secure_boot in [false, true] {
            let there = with_kernel_and_local_key(&catalogue, card, secure_boot);
            let plan = plan_with(&catalogue, &there, &[], &[]);
            assert!(
                plan.ids_to_run().contains(&LOCAL_SIGNING),
                "{card} {secure_boot}"
            );
            // The root helper accepts it.
            let run = |script: &str, limit| there.run(script, limit);
            let analysis = analyse(&there).unwrap();
            assert_eq!(
                objections(&[LOCAL_SIGNING], &catalogue, &analysis, &run, &run),
                []
            );
        }
    }
    let there = with_kernel_and_local_key(&catalogue, RADEON_RX_7900, true);
    let without_key = |keys: Option<&[u8]>| {
        let machine = there.copy().secure_boot(true, keys);
        machine.command(LOCAL_KEY_CHECK, 1, "")
    };
    for other in [
        // Another key, no key, no kernel.
        without_key(Some(&unknown_mok())),
        without_key(None),
        there.copy().dir("/boot", &["vmlinuz-7.4.0-1.fc45.x86_64"]),
    ] {
        let plan = plan_with(&catalogue, &other, &[], &[]);
        assert!(!plan.ids_to_run().contains(&LOCAL_SIGNING));
    }

    // Without its file, it cannot be signed, nor start by default: the root helper accepts the rest.
    let without_file = there.copy().dir("/boot", &["vmlinuz-7.4.0-1.fc45.x86_64"]);
    let plan = plan_with(&catalogue, &without_file, &[], &[]);
    assert!(!plan.ids_to_run().contains(&"kernel-cachyos-default"));
    let run = |script: &str, limit| without_file.run(script, limit);
    let analysis = analyse(&without_file).unwrap();
    let judged = |list: &[&str]| objections(list, &catalogue, &analysis, &run, &run);
    assert_eq!(judged(&plan.ids_to_run()), []);
    assert_ne!(judged(&["kernel-cachyos-default"]), []);
}

#[test]
fn a_kernel_that_the_local_key_signed_is_not_said_to_be_refused() {
    let catalogue = catalogue();
    let there = with_kernel_and_local_key(&catalogue, RADEON_RX_7900, true);
    let is_refused = |machine: &FakeMachine| {
        let plan = plan_with(&catalogue, machine, &[], &[]);
        let mut warnings = plan.warnings.iter();
        warnings.any(|w| matches!(w, Warning::RefusedKernels { .. }))
    };
    let check = check_of(&catalogue, LOCAL_SIGNING);
    for code in [0, 10] {
        assert!(
            !is_refused(&there.copy().command(&check, code, "")),
            "{code}"
        );
    }
    // Refused by the user, nothing signs it.
    let unsigned = there.copy().command(&check, 1, "");
    let plan = plan_with(&catalogue, &unsigned, &[], &[LOCAL_SIGNING]);
    let mut warnings = plan.warnings.iter();
    assert!(warnings.any(|w| matches!(w, Warning::RefusedKernels { .. })));
}

/// Its commands have it signed as it comes: no warning for the day Secure Boot is on.
#[test]
fn a_kernel_to_install_comes_signed_with_the_enrolled_local_key() {
    let catalogue = catalogue();
    let kernel = "kernel-cachyos-lto";
    let without = machine(RADEON_RX_7900, V3_FLAGS, false);
    let with = without.copy();
    let with = with
        .secure_boot(false, Some(&enrolled_local_key()))
        .local_key();
    let warned = |machine| plan_with(&catalogue, machine, &[kernel], &[]).warnings;
    assert!(warned(&without).contains(&unsigned(kernel)));
    assert!(!warned(&with).contains(&unsigned(kernel)));
}

#[test]
fn the_kernels_are_not_signed_with_a_key_to_remove() {
    let catalogue = catalogue();
    let there = with_kernel_and_local_key(&catalogue, RTX_5090, true);
    let plan = plan_with(&catalogue, &there, &["nvidia-signed"], &[]);
    assert!(plan.ids_to_run().contains(&REMOVAL));
    assert!(!plan.ids_to_run().contains(&LOCAL_SIGNING));
}

#[test]
fn the_akmods_key_is_never_removed_on_a_guess() {
    let catalogue = catalogue();
    let hidden = machine(RTX_5090, V3_FLAGS, true)
        .unreadable_dir("/sys/firmware/efi/efivars", ErrorKind::PermissionDenied);
    for machine in [
        // Whether a key is unknown cannot be read, or none is.
        hidden,
        machine(RTX_5090, V3_FLAGS, true),
        machine(RADEON_RX_7900, V3_FLAGS, true),
    ] {
        for added in [
            &["nvidia-signed"][..],
            &[REMOVAL],
            &["nvidia-signed", REMOVAL],
        ] {
            let plan = plan_with(&catalogue, &machine, added, &[]);
            assert!(!delicate(&plan).contains(&REMOVAL.to_owned()), "{added:?}");
        }
    }
}

#[test]
fn never_says_that_rpm_fusion_is_whole_when_the_filter_may_stay() {
    let catalogue = catalogue();
    let machine = with_leftovers(machine(RADEON_RX_7900, V3_FLAGS, false), &catalogue);
    let packages = "rpmfusion-free-packages";
    let repository = || "RPM Fusion free".to_owned();
    let whole = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::KeepsRepositoryWhole {
        repository: repository(),
    });
    let perhaps_not = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::PerhapsFiltered {
        repository: repository(),
        by: "multimedia-codecs".into(),
    });
    // The commands of the codecs would lift the filter.
    let plan = plan_with(&catalogue, &machine, &[], &[]);
    assert_eq!(*outcome(&plan, packages), whole);
    let plan = plan_with(&catalogue, &machine, &[], &["multimedia-codecs"]);
    assert_eq!(*outcome(&plan, packages), perhaps_not);
    // Their check only succeeds without a filter that blocks something.
    let mut modifications = catalogue.modifications.iter();
    let codecs = modifications.find(|m| m.id == "multimedia-codecs").unwrap();
    let done = machine.command(codecs.check.as_ref().unwrap().trim(), 0, "");
    let plan = plan_with(&catalogue, &done, &[], &["multimedia-codecs"]);
    assert_eq!(*outcome(&plan, packages), whole);
}

#[test]
fn reports_an_applied_kernel_that_secure_boot_rules_out() {
    let catalogue = catalogue();
    let machine = machine(RTX_5090, V3_FLAGS, true).command("rpm -q kernel-cachyos", 0, "");
    let plan = plan_with(&catalogue, &machine, &[], &[]);
    assert_eq!(
        delicate(&plan),
        [SIGNED_KEY, "nvidia-signed", "eac-boot-entry"]
    );
    // That it does not go with this driver either is of no use: it does not start.
    let ways = [WayOut::StayOnFedora, WayOut::TurnSecureBootOff];
    let refused = refused_kernel("kernel-cachyos-gcc", FedoraDefault::ToRun, &ways);
    assert_eq!(plan.warnings, [refused]);
}

#[test]
fn keeps_the_signed_driver_when_an_unknown_key_appears() {
    let catalogue = catalogue();
    let signed = "/usr/libexec/pixodrome/pixodrome-nvidia-signed check open";
    for code in [0, 10, 11, 12] {
        let machine = machine(RTX_5090, V3_FLAGS, true)
            .secure_boot(true, Some(&unknown_mok()))
            .command(signed, code, "");
        let machine = with_signed_key(&catalogue, machine, true);
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        assert!(delicate(&plan).is_empty(), "{:?}", delicate(&plan));
        // In particular, no word of the free driver.
        assert_eq!(plan.warnings, []);
        let in_the_way = unknown_key(Some(REMOVAL));
        assert_eq!(*reason(&plan, "nvidia-signed"), in_the_way);
        let applied = "nvidia-signed".into();
        assert_eq!(
            *reason(&plan, "nvidia-driver"),
            ExcludedReason::OtherApplied { applied }
        );
    }
}

#[test]
fn replaces_the_driver_of_a_card_that_is_gone() {
    let catalogue = catalogue();
    let machine = machine(RTX_5090, V3_FLAGS, false).command(
        "rpm -q akmod-nvidia-580xx nvidia-driver-580xx && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check",
        0,
        "",
    );
    let first = plan_with(&catalogue, &machine, &[], &[]);
    assert_eq!(delicate(&first), ["nvidia-driver", "cuda"]);
    assert_eq!(other_warnings(&first), []);
    let retained = "nvidia-driver".into();
    let replaced = ExcludedReason::OtherChoice { retained };
    assert!(reasons(&first, "nvidia-driver-580xx").contains(&replaced));
    // The card does not use the free driver as long as this one is there.
    let none = plan_with(&catalogue, &machine, &[], &["nvidia-driver"]);
    assert!(!none.warnings.contains(&Warning::NvidiaFreeDriver));
}

/// The 580 driver is not built for the recent kernels of CachyOS: only the LTS one is offered.
#[test]
fn moves_the_series_580_to_the_lts_kernel() {
    const GCC: &str = "kernel-cachyos-gcc";
    const LTS: &str = "kernel-cachyos-lts";
    let catalogue = catalogue();
    let both = [RTX_5090, GTX_1070].map(|card| ("0x10de", card, "0x030000"));
    let with = |card, installed: &[&str]| {
        let machine = machine(card, V3_FLAGS, false);
        installed.iter().fold(machine, |machine, id| {
            machine.command(&check_of(&catalogue, id), 0, "")
        })
    };
    // The name of any variant asks for the one of this computer.
    let moves = |machine: &FakeMachine, added: &[&str]| {
        let plan = plan_with(&catalogue, machine, added, &[]);
        let retained = |id: &str| plan.retained.iter().any(|r| r.modification.id == id);
        let told = Warning::SupersededKernel {
            installed: GCC.into(),
            by: LTS.into(),
        };
        (
            [GCC, LTS].map(retained),
            plan.warnings.contains(&told),
            retained("sched-ext"),
        )
    };
    let only_lts = [false, true];
    let none = ([false; 2], false, false);
    for asked in [GCC, LTS] {
        let machine = with(GTX_1070, &[]);
        assert_eq!(moves(&machine, &[asked]), (only_lts, false, true));
        // Until the user removes the other one, which nothing else does.
        let machine = with(GTX_1070, &[GCC]);
        assert_eq!(moves(&machine, &[asked]), (only_lts, true, true));
    }
    assert_eq!(moves(&with(GTX_1070, &[]), &[]), none);
    assert_eq!(moves(&with(GTX_1070, &[GCC]), &[]), none);
    let machine = with(GTX_1070, &[GCC, LTS]);
    assert_eq!(moves(&machine, &[]), (only_lts, true, true));
    let two_cards = with(RTX_5090, &[GCC]).pci(&both);
    assert_eq!(moves(&two_cards, &[]), none);
    assert_eq!(moves(&two_cards, &[LTS]), (only_lts, true, true));
    // Nothing changes for the current series.
    let current = with(RTX_5090, &[GCC]);
    assert_eq!(moves(&current, &[]), ([true, false], false, true));
}

#[test]
fn warns_that_one_of_two_nvidia_series_gets_no_driver() {
    let catalogue = catalogue();
    let cards = |cards: &[&'static str]| {
        let devices: Vec<_> = cards.iter().map(|c| ("0x10de", *c, "0x030000")).collect();
        let machine = machine(RTX_5090, V3_FLAGS, false).pci(&devices);
        other_warnings(&plan_with(&catalogue, &machine, &[], &[]))
    };
    assert_eq!(cards(&[RTX_5090, GTX_1070]), [Warning::NvidiaTwoSeries]);
    assert_eq!(cards(&[RTX_5090, RTX_5090]), []);
    assert_eq!(cards(&[GTX_1070]), []);
}

#[test]
fn names_everything_that_keeps_the_eac_entry_out() {
    let catalogue = catalogue();
    let machine = machine(RTX_5090, V3_FLAGS, false)
        .secure_boot(false, Some(&unknown_mok()))
        .dir("/sys/class/tpm", &[])
        .dir("/sys/class/iommu", &[])
        .dir("/sys/firmware/acpi/tables", &["FACP"]);
    let plan = plan_with(&catalogue, &machine, &[], &[]);
    let mut excluded = plan.excluded.iter();
    let entry = excluded.find(|e| e.modification.id == "eac-boot-entry");
    let entry = entry.unwrap();
    let detections = vec![Detection::Tpm2, Detection::Iommu];
    assert_eq!(entry.reason, ExcludedReason::NotDetected { detections });
    let with = vec!["nvidia-driver".into()];
    assert_eq!(
        entry.other_reasons,
        [unknown_key(None), ExcludedReason::Incompatible { with },]
    );
}

// ─────────────────────── On many simulated machines ───────────────────────
//
// The rules are written again here from the comments of the catalogue, on its
// raw text: nothing comes from the reading or from the helpers of the engine.

/// Repeatable: the same machines and the same choices at every run.
struct Random(u64);

impl Random {
    /// The usual draws, or those of this seed: near numbers give draws that have nothing in common.
    fn new(usual: u64, seed: Option<u64>) -> Self {
        let Some(seed) = seed else {
            return Self(usual);
        };
        let mut mixed = usual ^ seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        // Zero would only give zeros.
        Self((mixed ^ (mixed >> 31)).max(1))
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() >> 32) as usize % limit
    }

    fn pick<'t, T>(&mut self, from: &'t [T]) -> &'t T {
        &from[self.below(from.len())]
    }

    fn one_in(&mut self, times: usize) -> bool {
        self.below(times) == 0
    }
}

struct Entry {
    fields: toml::Table,
    id: String,
}

impl Entry {
    fn text(&self, field: &str) -> Option<&str> {
        self.fields.get(field)?.as_str()
    }

    fn list(&self, field: &str) -> Vec<&str> {
        let values = self.fields.get(field).and_then(|value| value.as_array());
        let values = values.into_iter().flatten();
        values.map(|value| value.as_str().unwrap()).collect()
    }

    fn flag(&self, field: &str) -> bool {
        let value = self.fields.get(field).and_then(|value| value.as_bool());
        value.unwrap_or(false)
    }

    /// About the kernel, the driver or the key, that the decision explains.
    fn has_role(&self) -> bool {
        self.text("role").is_some()
    }

    // What the roles imply, said once more: this model shares no rule with the engine that it judges.

    fn is_cachyos(&self) -> bool {
        self.text("role")
            .is_some_and(|role| role.starts_with("install-cachyos-"))
    }

    fn is_for_protected_games(&self) -> bool {
        matches!(
            self.text("role"),
            Some("protected-driver" | "protected-driver-580xx")
        )
    }

    /// What Pixodrome proposes alone before the user turns Secure Boot on.
    fn comes_before_secure_boot(&self) -> bool {
        self.is_for_protected_games() || self.id == FEDORA
    }

    /// With Secure Boot, one of them comes first.
    fn keys(&self) -> Vec<&'static str> {
        match self.text("role") {
            Some("protected-driver" | "protected-driver-580xx") => vec![SIGNED_KEY],
            Some("performance-driver" | "performance-driver-580xx" | "cachyos-by-default") => {
                vec![MOK]
            }
            _ if self.is_cachyos() => vec![MOK],
            _ => Vec::new(),
        }
    }

    /// The modification that ends what rules this one out, if the user adds this one.
    fn lift(&self) -> Option<&'static str> {
        self.is_for_protected_games().then_some(REMOVAL)
    }

    /// Those that its commands undo.
    fn undoes(&self) -> &'static [&'static str] {
        match &self.id[..] {
            FEDORA => &[CACHYOS_DEFAULT],
            CACHYOS_DEFAULT => &[FEDORA],
            REMOVAL => &[MOK, LOCAL_SIGNING],
            _ => &[],
        }
    }

    fn needs(&self, id: &str) -> bool {
        let fields = ["requires", "requires_any", "requires_if_nvidia"];
        self.keys().contains(&id) || fields.iter().any(|field| self.list(field).contains(&id))
    }

    fn is_software(&self) -> bool {
        self.text("category") == Some("software")
    }

    /// Software that does nothing without a module of the kernel.
    fn needs_module(&self) -> bool {
        self.flag("needs_module")
    }

    /// The software that brings it, whether it needs it or not.
    fn comes_with(&self) -> Option<&str> {
        self.text("selected_with").or(self.text("accompanies"))
    }

    /// Optional, and not to retain unless the user asks for it.
    fn only_on_request(&self) -> bool {
        self.text("mode") == Some("optional")
            && !self.flag("default")
            && self.text("choice").is_none()
    }
}

/// The entries of a kind: `modification` or `leftover`.
fn raw_catalogue(kind: &str) -> Vec<Entry> {
    let mut document: toml::Table = include_str!("../../../modifications.toml").parse().unwrap();
    let Some(toml::Value::Array(entries)) = document.remove(kind) else {
        panic!("no {kind}");
    };
    let entry = |value| match value {
        toml::Value::Table(fields) => Entry {
            id: fields["id"].as_str().unwrap().to_owned(),
            fields,
        },
        _ => panic!("not a table"),
    };
    entries.into_iter().map(entry).collect()
}

/// What is true of a simulated machine: `None` is undetermined. In Setup Mode, as once the factory
/// keys are back: Secure Boot counts as on, and the personal key as gone.
type Facts = BTreeMap<&'static str, Option<bool>>;

struct Simulated {
    machine: FakeMachine,
    desktop: &'static str,
    facts: Facts,
    /// The modifications whose check succeeds.
    done: BTreeSet<String>,
    /// Those, and the ones that are there in a version perhaps outdated, or incomplete.
    applied: BTreeSet<String>,
    /// Those that only root knows to be there.
    known_to_root: BTreeSet<String>,
    /// The incomplete ones: still to do, so nothing can count on them.
    incomplete: BTreeSet<String>,
    /// Those whose missing parts were lost since their commands ran.
    lost: BTreeSet<String>,
    /// Those whose check gives no answer.
    unknown: BTreeSet<String>,
    /// Whether the firmware has the key that signed "Performance".
    signature_accepted: Option<bool>,
    /// Whether the kernel in use accepts the module of the driver.
    driver_accepted: Option<bool>,
    /// Whether Secure Boot is known to accept the kernel in use.
    kernel_in_use_accepted: bool,
    /// Whether the personal key of an older Pixodrome signed the CachyOS kernels that are there.
    former_key_signs_kernels: Option<bool>,
    /// The leftovers that are there, and those whose check gives no answer.
    leftovers: Vec<(String, Option<UndeterminedReason>)>,
    /// What each of those cannot be with.
    leftover_conflicts: Vec<(String, Vec<String>)>,
    /// The modifications that replace each of those if the user adds them.
    replaced_on_request_by: BTreeMap<String, Vec<String>>,
}

impl Simulated {
    /// Whether this leftover is there, or perhaps there.
    fn shows(&self, leftover: &str) -> bool {
        self.leftovers.iter().any(|(id, _)| id == leftover)
    }

    /// The retained modification that replaces this leftover on request, whether
    /// its commands are to run or not.
    fn replacement_on_request<'p>(&self, plan: &'p Plan, leftover: &str) -> Option<&'p str> {
        let mut retained = plan.retained.iter().map(|r| r.modification.id.as_str());
        let replacements = &self.replaced_on_request_by[leftover];
        retained.find(|id| replacements.iter().any(|replacement| replacement == id))
    }

    /// Whether the plan takes this leftover away, on the request of the user.
    fn is_replaced_on_request(&self, plan: &Plan, leftover: &str) -> bool {
        let replacement = self.replacement_on_request(plan, leftover);
        self.is_certain(leftover) && replacement.is_some_and(|id| !self.done.contains(id))
    }

    /// The leftovers, there or perhaps there, that cannot be with it. What the
    /// plan replaces does not count.
    fn leftovers_against(&self, plan: &Plan, id: &str) -> Vec<String> {
        let conflicts = self.leftover_conflicts.iter();
        conflicts
            .filter(|(_, with)| with.iter().any(|with| with == id))
            .filter(|(leftover, _)| !self.is_replaced_on_request(plan, leftover))
            .map(|(leftover, _)| leftover.clone())
            .collect()
    }

    /// Whether the plan retains a driver for which the unknown key already signs, or a CachyOS
    /// kernel and the local key, which is enrolled.
    fn keeps_the_enrolled_key(&self, plan: &Plan) -> bool {
        let mut kernels = plan.retained.iter().map(|r| r.modification);
        if self.facts["cachyos-with-local-key"] == Some(true)
            && self.facts["secure-boot"] == Some(true)
            && kernels.any(|m| m.is_cachyos_kernel() && self.applied.contains(&m.id))
        {
            return true;
        }
        let mut retained = plan.retained.iter().map(|r| r.modification.id.as_str());
        self.facts["unknown-mok"] == Some(true)
            && self.facts["secure-boot"] == Some(true)
            && retained.any(|id| {
                ["nvidia-driver", "nvidia-driver-580xx"].contains(&id) && self.applied.contains(id)
            })
    }

    /// The other drivers that are there, or perhaps, whose card may be there.
    fn drivers_besides(&self, one: &Entry, catalogue: &[Entry]) -> Vec<String> {
        let drivers = catalogue.iter().filter(|other| {
            other.text("choice") == Some("nvidia")
                && other.id != one.id
                && may_have_its_hardware(other, self)
                && (self.applied.contains(&other.id) || self.unknown.contains(&other.id))
        });
        let mut found: Vec<_> = drivers.map(|driver| driver.id.clone()).collect();
        found.extend(self.shows(RPM_FUSION).then(|| RPM_FUSION.into()));
        found
    }

    /// Whether root has to refuse it in the pass that asks for the local key: a kernel, or a driver
    /// if one that works would leave.
    fn waits_for_the_local_key(&self, one: &Entry, catalogue: &[Entry]) -> bool {
        if !one.keys().contains(&MOK) || self.applied.contains(&one.id) || self.done.contains(MOK) {
            return false;
        }
        if one.text("choice") != Some("nvidia") {
            return !is_signed_by_the_former_key(one, self, false);
        }
        // One that Secure Boot refuses does not work.
        !self.drivers_besides(one, catalogue).is_empty() && self.driver_accepted != Some(false)
    }

    /// Whether this module is accepted next to what comes, with the keys that the plan or root knows.
    fn module(&self, comes: impl Fn(&str) -> bool, by_root: bool) -> Module {
        let secure_boot = self.facts["secure-boot"];
        let cachyos = comes(CACHYOS_DEFAULT) || self.applied.contains(CACHYOS_DEFAULT);
        // Where nothing tells the state of Secure Boot, root does not look for the key either.
        let is_known_to_root = secure_boot.is_some() && self.known_to_root.contains(MOK);
        let has_key = self.done.contains(MOK) || by_root && is_known_to_root;
        if cachyos && !comes(FEDORA) || secure_boot == Some(false) {
            Module::Accepted
        } else if comes(REMOVAL) {
            Module::Refused
        } else if has_key {
            Module::Accepted
        } else if comes(MOK) {
            Module::AwaitsKey
        } else if secure_boot.is_none() {
            Module::Unknown
        } else {
            Module::Refused
        }
    }

    /// Whether it is there without its module.
    fn lacks_its_module(&self, one: &Entry) -> bool {
        one.needs_module() && self.applied.contains(&one.id) && !self.done.contains(&one.id)
    }

    /// Whether a kernel or the key changed since: it then comes back by itself.
    fn lost_its_module(&self, one: &Entry) -> bool {
        self.lacks_its_module(one) && self.lost.contains(&one.id)
    }

    fn is_certain(&self, leftover: &str) -> bool {
        let mut leftovers = self.leftovers.iter();
        leftovers.any(|(id, undetermined)| id == leftover && undetermined.is_none())
    }
}

/// Of software, for the kernel that starts by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Module {
    Accepted,
    AwaitsKey,
    Refused,
    Unknown,
}

const CARDS: [&str; 8] = [
    "gpu-amd",
    "gpu-amd-rocm",
    "gpu-intel",
    "gpu-intel-recent",
    "gpu-intel-opencl",
    "gpu-nvidia-current",
    "gpu-nvidia-580xx",
    "gpu-nvidia-too-old",
];

type Card = (&'static str, &'static str, &'static [&'static str]);

const SOME_CARDS: [Card; 8] = [
    ("0x1002", RADEON_RX_7900, &["gpu-amd", "gpu-amd-rocm"]),
    // R9 290X
    ("0x1002", "0x67b0", &["gpu-amd"]),
    // Tiger Lake, Coffee Lake, Haswell.
    (
        "0x8086",
        "0x9a49",
        &["gpu-intel", "gpu-intel-recent", "gpu-intel-opencl"],
    ),
    ("0x8086", "0x3e92", &["gpu-intel", "gpu-intel-recent"]),
    ("0x8086", "0x0412", &["gpu-intel"]),
    ("0x10de", RTX_5090, &["gpu-nvidia-current"]),
    ("0x10de", GTX_1070, &["gpu-nvidia-580xx"]),
    // GTX 780
    ("0x10de", "0x1004", &["gpu-nvidia-too-old"]),
];

fn simulate(random: &mut Random, catalogue: &[Entry], leftovers: &[Entry]) -> Simulated {
    let mut facts = Facts::new();
    let desktop = *random.pick(&["gnome", "kde"]);
    let mut machine = FakeMachine::fedora(random.pick(&["44", "45"]), &desktop.to_uppercase());

    // Up to three cards; sometimes the kernel does not let them be read.
    if random.one_in(12) {
        facts.extend(CARDS.map(|name| (name, None)));
    } else {
        let cards: Vec<_> = (0..random.below(4))
            .map(|_| *random.pick(&SOME_CARDS))
            .collect();
        let devices: Vec<_> = cards
            .iter()
            .map(|(vendor, device, _)| (*vendor, *device, "0x030000"))
            .collect();
        machine = machine.pci(&devices);
        let shown = |name| cards.iter().any(|(_, _, names)| names.contains(&name));
        facts.extend(CARDS.map(|name| (name, Some(shown(name)))));
    }

    let (flags, v3, v2_only) = *random.pick(&[
        (Some(V3_FLAGS), Some(true), Some(false)),
        (Some(V2_FLAGS), Some(false), Some(true)),
        (Some("pni ssse3"), Some(false), Some(false)),
        (None, None, None),
    ]);
    if let Some(flags) = flags {
        machine = machine.file("/proc/cpuinfo", &format!("flags : {flags}\n"));
    }
    let v2 = v3.zip(v2_only).map(|(v3, v2_only)| v3 || v2_only);
    facts.extend([("cpu-x86-64-v3", v3), ("cpu-x86-64-v2-only", v2_only)]);
    facts.extend([("cpu-x86-64-v2", v2)]);

    let firmware = random.below(12);
    let lacks_secure_boot = firmware == 11;
    let (uefi, secure_boot, setup_mode, unknown) = match firmware {
        // A BIOS machine, then one whose firmware variables are hidden.
        0 => (false, Some(false), Some(false), Some(false)),
        1 => (true, None, None, None),
        // The Setup Mode, then a firmware that does not tell it.
        number @ (2 | 3) => (true, Some(false), Some(true), Some(number == 3)),
        4 => (true, Some(false), None, Some(false)),
        // A firmware that does not have Secure Boot.
        11 => (true, Some(false), Some(false), Some(false)),
        number => (true, Some(number % 2 == 0), Some(false), Some(number > 8)),
    };
    let available = secure_boot.map(|_| uefi && !lacks_secure_boot);
    if lacks_secure_boot {
        machine = machine
            .without_secure_boot()
            .unreadable_dir("/sys/firmware/efi/mok-variables", ErrorKind::NotFound);
    } else if !uefi {
        machine = machine.unreadable_dir("/sys/firmware/efi", ErrorKind::NotFound);
    } else if let Some(on) = secure_boot {
        let list = unknown_mok();
        let enrolled = (unknown == Some(true)).then_some(&list[..]);
        machine = match setup_mode {
            Some(true) => machine.setup_mode(enrolled),
            Some(false) => machine.secure_boot(on, enrolled),
            None => machine.secure_boot(on, enrolled).unreadable(
                "/sys/firmware/efi/efivars/SetupMode-8be4df61-93ca-11d2-aa0d-00e098032b8c",
                ErrorKind::PermissionDenied,
            ),
        };
    }
    let personal_key = secure_boot.map(|_| available == Some(true) && random.one_in(4));
    if personal_key == Some(true) {
        machine = machine.personal_key();
    }
    let (counts_as_on, counts_as_enrolled) = match setup_mode {
        Some(true) => (Some(true), Some(false)),
        // The firmware does not tell whether it is in Setup Mode.
        None => (None, personal_key.filter(|has_key| !has_key)),
        Some(false) => (secure_boot, personal_key),
    };
    facts.extend([
        ("personal-key", counts_as_enrolled),
        ("uefi", Some(uefi)),
        ("secure-boot-available", available),
        ("secure-boot", counts_as_on),
        ("setup-mode", setup_mode),
        ("unknown-mok", unknown),
        // No machine has the copy of the local key and another key.
        ("removable-mok", unknown),
    ]);
    // It was the brand: the other draws stay the same.
    random.one_in(4);
    let tpm2 = *random.pick(&[Some(true), Some(true), Some(false), None]);
    if let Some(present) = tpm2 {
        let version = if present { "2\n" } else { "1\n" };
        machine = machine
            .dir("/sys/class/tpm", &["tpm0"])
            .file("/sys/class/tpm/tpm0/tpm_version_major", version);
    }
    let iommu = *random.pick(&[Some(true), Some(true), Some(false), None]);
    if let Some(present) = iommu {
        let units: &[&str] = if present { &["ivhd0"] } else { &[] };
        machine = machine
            .dir("/sys/class/iommu", units)
            .dir("/sys/firmware/acpi/tables", &["FACP"]);
    }
    let btrfs = *random.pick(&[Some(true), Some(false), None]);
    if let Some(present) = btrfs {
        let kind = if present { "btrfs" } else { "ext4" };
        machine = machine.file("/proc/self/mounts", &format!("/dev/sda3 / {kind} rw 0 0\n"));
    }
    facts.extend([("tpm2", tpm2), ("iommu", iommu), ("btrfs", btrfs)]);
    // It changes no choice, only a warning: see `default_kernel.rs`.
    facts.insert("default-kernel-followed", Some(true));
    // Apart, so that the other draws stay the same.
    let repository = Random(random.0.rotate_left(48)).one_in(2);
    if repository {
        machine = machine.pixodrome_repository();
    }
    facts.insert("pixodrome-repository", Some(repository));

    let mut done = BTreeSet::new();
    let mut known_to_root = BTreeSet::new();
    let mut outdated = BTreeSet::new();
    let mut unknown = BTreeSet::new();
    let mut perhaps_incomplete = Vec::new();
    let mut lost = BTreeSet::new();
    let mostly_done = random.one_in(4);
    let (signer, signature_accepted) = *random.pick(&[
        (0, Some(true)),
        (0, Some(true)),
        (1, Some(false)),
        (126, None),
    ]);
    machine = machine.command(DRIVER_KEY_CHECK, signer, "");
    // Apart, so that the other answers stay the same.
    let mut apart = Random(random.0);
    let (answer, driver_accepted) =
        *apart.pick(&[(0, Some(true)), (1, Some(false)), (10, None), (126, None)]);
    machine = machine.command(DRIVER_SIGNATURE_CHECK, answer, "");
    let answer = *apart.pick(&[0, 0, 0, 1, 126]);
    machine = machine.command(KERNEL_IN_USE_CHECK, answer, "");
    let kernel_in_use_accepted = answer == 0;
    let mut with_software = Random(random.0.rotate_left(16));
    for entry in catalogue {
        let Some(check) = entry.text("check") else {
            continue;
        };
        // What comes with other software too: the other draws stay the same.
        let (random, apart) = match entry.comes_with() {
            Some(_) => (&mut with_software, None),
            None => (&mut *random, Some(&mut apart)),
        };
        let succeeds = random.one_in(if mostly_done { 2 } else { 8 });
        // Shim says that it has no key.
        let succeeds = succeeds && !(entry.id == MOK && facts["unknown-mok"] == Some(false));
        // Only one kernel starts by default.
        let mut defaults = [FEDORA, CACHYOS_DEFAULT]
            .iter()
            .filter(|id| **id != entry.id);
        let is_default = [FEDORA, CACHYOS_DEFAULT].contains(&entry.id.as_str());
        let succeeds = succeeds && !(is_default && defaults.any(|id| done.contains(*id)));
        // The packages of one driver take the place of those of the others.
        let is_second_driver = entry.text("choice") == Some("nvidia")
            && NVIDIA
                .iter()
                .any(|id| done.contains(*id) || outdated.contains(*id));
        let succeeds = succeeds && !is_second_driver;
        if let Some(without_root) = entry.text("check_without_root") {
            // Only a key that this list has can be the local key.
            let known = succeeds && facts["unknown-mok"] == Some(true);
            let code = if known { 0 } else { 126 };
            machine = machine.command(without_root.trim(), code, "");
            if known {
                const LIST: &str =
                    "/sys/firmware/efi/efivars/MokListRT-605dab50-e046-4300-abb6-3dd810dd8b23";
                let list = [&[6, 0, 0, 0][..], &enrolled_local_key()].concat();
                machine = machine.bytes(LIST, &list).local_key();
                done.insert(entry.id.clone());
            }
        }
        if succeeds && entry.flag("check_needs_root") {
            known_to_root.insert(entry.id.clone());
        } else if succeeds {
            done.insert(entry.id.clone());
        }
        let code = match random.below(8) {
            1 | 2 | 4 if is_second_driver => 6,
            code => code,
        };
        if !succeeds && [1, 2, 4].contains(&code) && entry.flag("check_reports_updates") {
            outdated.insert(entry.id.clone());
        }
        if !succeeds && [0, 3].contains(&code) {
            unknown.insert(entry.id.clone());
        }
        machine = match code {
            _ if succeeds => machine.command(check.trim(), 0, ""),
            0 => machine.failing_command(check.trim(), ErrorKind::TimedOut),
            1 => machine.command(check.trim(), 10, ""),
            2 => machine.command(check.trim(), 11, ""),
            3 => machine.command(check.trim(), 127, ""),
            4 => machine.command(check.trim(), 12, ""),
            _ => machine.command(check.trim(), 1, ""),
        };
        if let Some(parts) = entry.text("check_parts") {
            let missing = apart.unwrap_or(random).one_in(2);
            machine = machine.printing_command(parts, if missing { "a plugin\n" } else { "" });
            if missing && done.remove(&entry.id) {
                outdated.insert(entry.id.clone());
            }
        }
        if let Some(notice) = entry.fields.get("notice_once_there") {
            machine = machine.command(notice["check"].as_str().unwrap(), 0, "");
        }
        if let Some(script) = entry.text("check_lost") {
            let is_lost = with_software.one_in(2);
            machine = machine.command(script, i32::from(!is_lost), "");
            if is_lost {
                lost.insert(entry.id.clone());
            }
        }
        if let Some(in_place) = entry.text("check_in_place") {
            machine = machine.command(in_place.trim(), 1, "");
            if !succeeds && code == 5 {
                perhaps_incomplete.push(entry);
            }
        }
    }
    let mut incomplete = BTreeSet::new();
    // Its packages take the place of those of another driver.
    for entry in perhaps_incomplete {
        let mut group = catalogue
            .iter()
            .filter(|e| e.text("choice") == entry.text("choice"));
        if !group.any(|e| done.contains(&e.id) || outdated.contains(&e.id)) {
            let in_place = entry.text("check_in_place").unwrap();
            machine = machine.command(in_place.trim(), 0, "");
            outdated.insert(entry.id.clone());
            incomplete.insert(entry.id.clone());
        }
    }
    let mut of_software = Random(random.0.rotate_left(32));
    let is_software = |id: &str| {
        let mut entries = catalogue.iter();
        entries.any(|e| e.id == id && e.text("category") == Some("software"))
    };
    let is_form_of_software = leftovers.iter().filter(|leftover| {
        let mut by = leftover.list("replaced_on_request_by").into_iter();
        by.any(is_software) || leftover.text("counts_as").is_some()
    });
    let software: BTreeSet<_> = is_form_of_software.map(|leftover| &leftover.id).collect();
    let mut shown_leftovers = Vec::new();
    let mut leftover_conflicts = Vec::new();
    let mut replaced_on_request_by = BTreeMap::new();
    for leftover in leftovers {
        let check = leftover.text("check").unwrap().trim();
        // It is there with the personal key, not by chance.
        let drawn = match leftover.id == FORMER_PERSONAL_KEY {
            true => match personal_key {
                Some(true) => 0,
                Some(false) => 2,
                None => 1,
            },
            // Apart: the other draws stay the same.
            false if software.contains(&leftover.id) => of_software.below(6),
            false => random.below(6),
        };
        let reason = match drawn {
            0 => {
                machine = machine.command(check.trim(), 0, "");
                None
            }
            1 => {
                machine = machine.failing_command(check, ErrorKind::TimedOut);
                Some(UndeterminedReason::TimedOut)
            }
            _ => {
                machine = machine.command(check, 1, "");
                continue;
            }
        };
        let owned = |field| {
            leftover
                .list(field)
                .into_iter()
                .map(str::to_owned)
                .collect()
        };
        // Software to do is already there in this form, or perhaps.
        if let Some(software) = leftover.text("counts_as")
            && ![&done, &outdated, &unknown]
                .map(|ids| ids.contains(software))
                .contains(&true)
        {
            let known = if reason.is_none() {
                &mut done
            } else {
                &mut unknown
            };
            known.insert(software.into());
        }
        leftover_conflicts.push((leftover.id.clone(), owned("conflicts")));
        let replacements = owned("replaced_on_request_by");
        replaced_on_request_by.insert(leftover.id.clone(), replacements);
        shown_leftovers.push((leftover.id.clone(), reason));
    }
    // The files of the kernels that are there: only the local key looks for them.
    let applied = &done | &outdated;
    let mut kernels = catalogue.iter().filter(|e| e.is_cachyos());
    let other_kernel = ("other-cachyos-kernel".to_owned(), None);
    let has_cachyos =
        kernels.any(|e| applied.contains(&e.id)) || shown_leftovers.contains(&other_kernel);
    if has_cachyos {
        machine = machine.dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.fc45.x86_64"]);
    }
    let to_sign = match facts["unknown-mok"] {
        Some(false) => Some(false),
        _ if !has_cachyos => Some(false),
        // Without a copy to compare, the unknown key is perhaps this one.
        Some(true) => done.contains(MOK).then_some(true),
        None => None,
    };
    facts.insert("cachyos-with-local-key", to_sign);
    let (answer, signs) = match has_cachyos {
        true => *apart.pick(&[
            (0, Some(true)),
            (0, Some(true)),
            (1, Some(false)),
            (126, None),
        ]),
        false => (1, Some(false)),
    };
    machine = machine.command(FORMER_KEY_KERNELS_CHECK, answer, "");
    // The factory keys erase it.
    let former_key_signs_kernels = match facts["personal-key"] {
        Some(false) => Some(false),
        _ => signs,
    };
    Simulated {
        machine,
        desktop,
        facts,
        applied,
        known_to_root,
        incomplete,
        lost,
        unknown,
        signature_accepted,
        driver_accepted,
        kernel_in_use_accepted,
        former_key_signs_kernels,
        leftovers: shown_leftovers,
        leftover_conflicts,
        replaced_on_request_by,
        done,
    }
}

/// Mostly the modifications that have rules, which are the interesting ones, and
/// sometimes the action of a leftover to refuse.
fn choose(random: &mut Random, catalogue: &[Entry], leftovers: &[Entry]) -> Choices {
    let mut some = |limit| -> Vec<String> {
        let number = random.below(limit);
        let one = |random: &mut Random| {
            if random.one_in(2) {
                random.pick(&DELICATE).to_string()
            } else {
                random.pick(catalogue).id.clone()
            }
        };
        (0..number).map(|_| one(random)).collect()
    };
    let (mut added, mut refused) = (some(4), some(4));
    // Few machines have an unknown key: these choices are too rare otherwise.
    if random.one_in(8) {
        let signed = ["nvidia-signed", "nvidia-signed-580xx"];
        added.push(random.pick(&signed).to_string());
        if random.one_in(3) {
            refused.push(REMOVAL.into());
        }
    }
    for leftover in leftovers.iter().filter(|l| l.text("commands").is_some()) {
        if random.one_in(6) {
            refused.push(leftover.id.clone());
        }
    }
    Choices { added, refused }
}

/// The CachyOS kernel of this computer, whatever Secure Boot allows.
fn variant(simulated: &Simulated) -> String {
    let is = |name: &str| simulated.facts[name] == Some(true);
    let is_too_old = simulated.facts["cpu-x86-64-v2"] == Some(false);
    let id = if is("gpu-nvidia-580xx") || is("cpu-x86-64-v2-only") || is_too_old {
        "lts"
    } else if is("gpu-nvidia-current") {
        "gcc"
    } else {
        "lto"
    };
    format!("kernel-cachyos-{id}")
}

/// What these choices ask for here: each variant stands for the CachyOS kernel.
fn about_this_computer(
    mut choices: Choices,
    catalogue: &[Entry],
    simulated: &Simulated,
) -> Choices {
    let kernels = catalogue.iter().filter(|e| e.is_cachyos());
    let kernels: Vec<_> = kernels.map(|e| e.id.clone()).collect();
    for id in choices.added.iter_mut().filter(|id| kernels.contains(id)) {
        *id = variant(simulated);
    }
    if choices.refused.iter().any(|id| kernels.contains(id)) {
        choices.refused.extend(kernels);
    }
    choices
}

/// Whether the desktop and the facts allow it.
fn suits(entry: &Entry, simulated: &Simulated) -> bool {
    let desktops = entry.list("desktops");
    let is = |name: &&str, value| simulated.facts[name] == Some(value);
    let when_any = entry.list("when_any");
    let depends_on_secure_boot = !entry.keys().is_empty();
    (desktops.is_empty() || desktops.contains(&simulated.desktop))
        && entry.list("when").iter().all(|name| is(name, true))
        && entry.list("when_none").iter().all(|name| is(name, false))
        && (when_any.is_empty() || when_any.iter().any(|name| is(name, true)))
        && !(depends_on_secure_boot && simulated.facts["secure-boot"].is_none())
        && !(entry.is_cachyos() && !knows_the_nvidia_cards(simulated))
}

const LOCAL_SIGNING: &str = "kernel-cachyos-local-signing";
const MOK: &str = "secure-boot-mok";

/// Whether the local key signs those that are there once these are applied, or the first one,
/// which comes signed if this key is enrolled.
fn are_signed_locally(will_be_done: impl Fn(&str) -> bool, simulated: &Simulated) -> bool {
    let comes_signed = simulated.done.contains(MOK) && shows_no_kernel(simulated);
    has_local_signature(&will_be_done, simulated) || comes_signed && !will_be_done(REMOVAL)
}

/// As above, without the one that is still to come.
fn has_local_signature(will_be_done: impl Fn(&str) -> bool, simulated: &Simulated) -> bool {
    simulated.facts["cachyos-with-local-key"] == Some(true)
        && (will_be_done(LOCAL_SIGNING) || simulated.applied.contains(LOCAL_SIGNING))
        && !will_be_done(REMOVAL)
}

/// One may be there all the same, if a check gave no answer.
fn shows_no_kernel(simulated: &Simulated) -> bool {
    let mut kernels = ["lto", "gcc", "lts"].iter();
    !simulated.is_certain(OTHER_CACHYOS)
        && !kernels.any(|name| {
            let kernel = format!("kernel-cachyos-{name}");
            simulated.applied.contains(&kernel)
        })
}

/// Whether the CachyOS kernels are signed once these are applied: nothing if this is not known.
fn are_signed(will_be_done: impl Fn(&str) -> bool, simulated: &Simulated) -> Option<bool> {
    if are_signed_locally(&will_be_done, simulated) {
        return Some(true);
    }
    simulated.former_key_signs_kernels
}

/// Whether what is already there has the signature of the personal key of an older Pixodrome, and
/// does not need the local key. Root does not ask what is there: nothing of a list is.
fn is_signed_by_the_former_key(entry: &Entry, simulated: &Simulated, by_root: bool) -> bool {
    let is_there = !by_root
        && simulated.applied.contains(&entry.id)
        && !simulated.incomplete.contains(&entry.id);
    if entry.text("choice") == Some("nvidia") {
        return is_there
            && simulated.facts["personal-key"] == Some(true)
            && entry.text("check_signer").is_some()
            && simulated.signature_accepted == Some(true);
    }
    simulated.former_key_signs_kernels == Some(true)
        && !may_have_nvidia(simulated)
        && (is_there || !entry.is_cachyos())
}

/// The prerequisites: one of each of these lists is needed.
fn prerequisites<'e>(entry: &'e Entry, simulated: &Simulated, by_root: bool) -> Vec<Vec<&'e str>> {
    let mut lists: Vec<_> = entry
        .list("requires")
        .into_iter()
        .map(|id| vec![id])
        .collect();
    lists.push(entry.list("requires_any"));
    if simulated.facts["secure-boot"] == Some(true)
        && !is_signed_by_the_former_key(entry, simulated, by_root)
    {
        lists.push(entry.keys());
    }
    if may_have_nvidia(simulated) {
        lists.push(entry.list("requires_if_nvidia"));
    }
    lists.retain(|list| !list.is_empty());
    lists
}

/// The detections in the way that the modification which lifts them ends. Empty
/// if anything else is in the way, or if nothing lifts them.
fn lifted(entry: &Entry, catalogue: &[Entry], simulated: &Simulated) -> Vec<String> {
    let lift = entry.lift();
    let Some(lift) = lift.and_then(|id| catalogue.iter().find(|entry| entry.id == id)) else {
        return Vec::new();
    };
    let mut free = Entry {
        fields: entry.fields.clone(),
        id: entry.id.clone(),
    };
    free.fields.remove("when_none");
    let mut in_the_way = entry.list("when_none");
    in_the_way.retain(|name| simulated.facts[name] != Some(false));
    let ended =
        |name: &&str| simulated.facts[name] == Some(true) && lift.list("when").contains(name);
    if suits(&free, simulated) && suits(lift, simulated) && in_the_way.iter().all(ended) {
        in_the_way.into_iter().map(str::to_owned).collect()
    } else {
        Vec::new()
    }
}

/// Whether nothing says that its desktop or its hardware is absent.
fn may_have_its_hardware(entry: &Entry, simulated: &Simulated) -> bool {
    let desktops = entry.list("desktops");
    let absent = |name: &&str| simulated.facts[name] == Some(false);
    let when_any = entry.list("when_any");
    (desktops.is_empty() || desktops.contains(&simulated.desktop))
        && !entry.list("when").iter().any(absent)
        && (when_any.is_empty() || !when_any.iter().all(absent))
}

fn in_conflict(one: &Entry, other: &Entry) -> bool {
    let declares = |a: &Entry, b: &Entry| a.list("conflicts").contains(&b.id.as_str());
    let same_choice = one.text("choice").is_some() && one.text("choice") == other.text("choice");
    declares(one, other) || declares(other, one) || same_choice
}

/// The name of a detection in the catalogue.
fn name_of(detection: Detection) -> String {
    let name = toml::Value::try_from(detection).unwrap();
    name.as_str().unwrap().to_owned()
}

/// A list that a bugged interface could send instead of this one.
fn tamper(random: &mut Random, list: &mut Vec<String>, others: &[&Entry]) {
    match random.below(4) {
        0 | 1 => {
            let place = random.below(list.len() + 1);
            // A driver that comes before the local key is too rare otherwise.
            let drivers = others.iter().filter(|e| e.text("choice") == Some("nvidia"));
            let drivers: Vec<_> = drivers.copied().collect();
            let from = if random.one_in(4) { &drivers } else { others };
            list.insert(place, random.pick(from).id.clone());
        }
        2 if !list.is_empty() => {
            list.remove(random.below(list.len()));
        }
        _ if !list.is_empty() => {
            let (one, other) = (random.below(list.len()), random.below(list.len()));
            list.swap(one, other);
        }
        _ => {}
    }
}

/// Whether the root helper may apply this list, by the rules of the ticket.
fn is_acceptable(
    list: &[String],
    catalogue: &[Entry],
    leftovers: &[Entry],
    simulated: &Simulated,
) -> bool {
    let listed = |id: &str| list.iter().position(|listed| listed == id);
    let modification = |id: &String| catalogue.iter().find(|entry| entry.id == *id);
    list.iter().enumerate().all(|(index, id)| {
        let earlier = &list[..index];
        let Some(one) = modification(id) else {
            let leftover = leftovers.iter().find(|entry| entry.id == *id).unwrap();
            let conditions = leftover.list("when_none");
            return leftover.text("commands").is_some()
                && simulated.is_certain(id)
                && conditions
                    .iter()
                    .all(|name| simulated.facts[name] == Some(false))
                && !earlier.contains(id)
                && list[index..]
                    .iter()
                    .all(|later| modification(later).is_none());
        };
        // The modification that lifts an exclusion comes after this one.
        let lift = one
            .lift()
            .filter(|_| !lifted(one, catalogue, simulated).is_empty());
        let lift_comes = |lift| listed(lift).is_some() || simulated.applied.contains(lift);
        let needed = prerequisites(one, simulated, true);
        let ready = |id: &&str| match listed(id) {
            Some(place) => place < index,
            None if simulated.known_to_root.contains(*id) => true,
            None => simulated.applied.contains(*id) && !simulated.incomplete.contains(*id),
        };
        // Software does not come next to what is there and that this list does not replace.
        let is_replaced = |other: &Entry| {
            let mut listed = list.iter().filter_map(modification);
            let choice = other.text("choice");
            listed.any(|l| choice.is_some() && l.text("choice") == choice)
        };
        let is_free = !one.is_software()
            || !catalogue.iter().any(|other| {
                in_conflict(one, other)
                    && listed(&other.id).is_none()
                    && simulated.applied.contains(&other.id)
                    && is_checked(other, catalogue, simulated)
                    && !is_replaced(other)
            });
        let comes = |id: &str| listed(id).is_some();
        let is_accepted = simulated.module(comes, true) == Module::Accepted;
        is_free
            && (!one.needs_module() || is_accepted)
            && lift.map_or(suits(one, simulated), lift_comes)
            && needed.iter().all(|candidates| candidates.iter().any(ready))
            && !earlier.contains(id)
            && (listed(MOK).is_none()
                // Root compares the key itself, where the plan may not know it.
                || simulated.known_to_root.contains(MOK)
                || !simulated.waits_for_the_local_key(one, catalogue))
            && !earlier
                .iter()
                .any(|other| in_conflict(one, modification(other).unwrap_or(one)))
    })
}

/// What the new decision refuses in a list that the rules of the catalogue accept: the driver, the
/// kernel or the protected games would not work any more, or perhaps. Root knows whether the local
/// key is enrolled.
fn breaks_the_decision(list: &[String], catalogue: &[Entry], simulated: &Simulated) -> bool {
    const SIGNED: [&str; 2] = ["nvidia-signed", "nvidia-signed-580xx"];
    const BUILT_HERE: [&str; 2] = ["nvidia-driver", "nvidia-driver-580xx"];
    const CACHYOS: [&str; 3] = [
        "kernel-cachyos-lto",
        "kernel-cachyos-gcc",
        "kernel-cachyos-lts",
    ];
    let fact = |name| simulated.facts[name];
    let listed = |id: &str| list.iter().any(|listed| listed == id);
    let is_on = fact("secure-boot") == Some(true);
    let has_key = simulated.known_to_root.contains(MOK);
    let is_another_key =
        fact("unknown-mok") == Some(true) && !has_key && !simulated.unknown.contains(MOK);

    let may_have_its_card = |id: &&str| {
        let entry = catalogue.iter().find(|entry| entry.id == *id);
        may_have_its_hardware(entry.unwrap(), simulated)
    };
    let mut drivers = vec![SIGNED[0], BUILT_HERE[0], SIGNED[1], BUILT_HERE[1]];
    drivers.retain(may_have_its_card);
    let there = drivers
        .iter()
        .find(|id| simulated.applied.contains(**id))
        .copied()
        .or_else(|| simulated.shows(RPM_FUSION).then_some(RPM_FUSION))
        .or_else(|| {
            let mut drivers = drivers.iter();
            let is_perhaps_there = drivers.any(|id| simulated.unknown.contains(*id));
            is_perhaps_there.then_some("perhaps")
        });
    let is_refused = simulated.driver_accepted == Some(false);
    // Nothing tells that the refused one is the one that is perhaps there.
    let is_certain = there
        .is_some_and(|driver| simulated.applied.contains(driver) || simulated.is_certain(driver));
    let would_lose = there.is_some() && !(is_refused && is_certain);

    list.iter().enumerate().any(|(index, id)| {
        let earlier = &list[..index];
        let is_driver = |id: &str| SIGNED.contains(&id) || BUILT_HERE.contains(&id);
        let new = earlier.iter().find(|id| is_driver(id));
        let driver = new.map(String::as_str).or(there);
        let is_signed = driver.is_some_and(|driver| SIGNED.contains(&driver));
        let has_kernel = CACHYOS
            .iter()
            .any(|id| simulated.applied.contains(*id) || earlier.iter().any(|e| e == id));
        match id.as_str() {
            EAC => fact("secure-boot").is_none() || has_key || driver.is_some() && !is_signed,
            // Its commands stop next to a key that nothing removes.
            SIGNED_KEY => {
                fact("secure-boot-available") == Some(false)
                    || is_another_key && !is_signed && fact("secure-boot").is_some()
            }
            FEDORA => earlier.iter().any(|id| id == CACHYOS_DEFAULT),
            REMOVAL => {
                let supported = ["gpu-nvidia-current", "gpu-nvidia-580xx"];
                let has_nvidia = supported.iter().any(|card| fact(card) == Some(true));
                let starts_fedora = earlier.iter().any(|id| id == FEDORA)
                    || simulated.done.contains(FEDORA) && !simulated.done.contains(CACHYOS_DEFAULT);
                is_another_key
                    || !starts_fedora
                    || BUILT_HERE.iter().any(|id| listed(id))
                    || !is_signed && (has_nvidia || driver.is_some())
            }
            id if SIGNED.contains(&id) => {
                let has_its_key = simulated.done.contains("universal-blue-key");
                let mut kernels = earlier.iter().map(String::as_str);
                is_another_key
                    // Its update has the same signature.
                    || is_on && !has_its_key && would_lose && there != Some(id)
                    || kernels.any(|id| id == CACHYOS_DEFAULT || CACHYOS.contains(&id))
            }
            id if BUILT_HERE.contains(&id) => is_on && !has_key && would_lose,
            id if CACHYOS.contains(&id) || id == CACHYOS_DEFAULT => {
                let by_the_former_key = simulated.former_key_signs_kernels == Some(true)
                    && !may_have_nvidia(simulated)
                    && there.is_none()
                    && id == CACHYOS_DEFAULT;
                // The kernel of this list comes signed, and so do the others with it.
                let is_kernel_signed = earlier
                    .iter()
                    .any(|e| e == LOCAL_SIGNING || CACHYOS.contains(&e.as_str()))
                    || CACHYOS.contains(&id)
                    || simulated.applied.contains(LOCAL_SIGNING)
                        && fact("cachyos-with-local-key") == Some(true);
                let has_signature = has_key && is_kernel_signed || by_the_former_key;
                is_signed
                    || listed(REMOVAL)
                    || is_on && !has_signature
                    || !has_kernel && id == CACHYOS_DEFAULT
            }
            _ => false,
        }
    })
}

/// Whether the user added it, or something retained that needs it.
fn is_asked(one: &Entry, retained: &[&Entry], choices: &Choices) -> bool {
    choices.added.contains(&one.id)
        || retained
            .iter()
            .any(|other| other.needs(&one.id) && is_asked(other, retained, choices))
}

/// Whether the plan knows its state: it can come, or excludes what can, or is a kernel that Secure
/// Boot would refuse, or software to uninstall. What software alone excludes does not count.
fn is_checked(one: &Entry, catalogue: &[Entry], simulated: &Simulated) -> bool {
    let can_come =
        |one: &Entry| suits(one, simulated) || !lifted(one, catalogue, simulated).is_empty();
    let mut others = catalogue.iter().filter(|other| !other.is_software());
    can_come(one)
        || one.is_cachyos()
        || one.is_software()
        || others.any(|other| other.id != one.id && in_conflict(one, other) && can_come(other))
}

/// What is wrong with a plan. An empty list is the only good answer.
fn violations(
    plan: &Plan,
    catalogue: &[Entry],
    simulated: &Simulated,
    choices: &Choices,
) -> Vec<String> {
    let entry = |id: &str| catalogue.iter().find(|entry| entry.id == id).unwrap();
    let retained: Vec<_> = plan
        .retained
        .iter()
        .map(|r| entry(&r.modification.id))
        .collect();
    let place = |id: &str| retained.iter().position(|entry| entry.id == id);
    let is_retained = |id: &str| place(id).is_some();
    let added = |id: &str| choices.added.iter().any(|added| added == id);
    let refused = |id: &str| choices.refused.iter().any(|refused| refused == id);
    let after_key = after_the_local_key(plan);
    let after_key: Vec<_> = after_key.iter().map(|id| entry(id)).collect();
    let planned = [&retained[..], &after_key[..]].concat();
    let is_planned = |id: &str| planned.iter().any(|entry| entry.id == id);
    let mut wrong = Vec::new();
    let mut check = |right: bool, id: &str, rule: &str| {
        if !right {
            wrong.push(format!("{id}: {rule}"));
        }
    };

    // Whose key the MOK screen has not confirmed yet only comes afterwards: a kernel, or a driver
    // if one that works would leave.
    let warned: Vec<_> = plan
        .warnings
        .iter()
        .filter_map(|warning| match warning {
            Warning::LocalKeyFirst {
                key, waiting, kept, ..
            } => Some((key.as_str(), waiting, kept)),
            _ => None,
        })
        .collect();
    let first_key = warned.first().map(|(key, ..)| *key);
    let told = warned.first().map(|(_, waiting, _)| (*waiting).clone());
    let kept = warned.first().map_or(&[][..], |(_, _, kept)| kept);
    let waiting = after_the_local_key(plan);
    let names = |ids: &[String]| BTreeSet::from_iter(ids.iter().cloned());
    check(
        warned.len() <= 1 && names(&told.unwrap_or_default()) == names(&waiting),
        "a key",
        "wrongly announced",
    );
    if let Some(key) = first_key {
        let is_key = [MOK, SIGNED_KEY].contains(&key);
        let comes = is_retained(key) && !simulated.done.contains(key);
        check(is_key && comes, key, "does not come first");
        // The interfaces then speak of the kernel of Fedora, which starts until then.
        let is_kernel = |id: &String| id.starts_with("kernel-cachyos");
        // Or software waits, next to what comes at once.
        let is_software = |id: &String| entry(id).needs_module();
        let is_said = !kept.is_empty() || waiting.iter().any(|id| is_kernel(id) || is_software(id));
        check(is_said, key, "nothing says what stays until then");
    }
    for one in &planned {
        let id = one.id.as_str();
        let waits = !is_retained(id);
        let replaced = simulated.drivers_besides(one, catalogue);
        let keys = one.keys();
        let is_driver = one.text("choice") == Some("nvidia");
        let its_key_is_not_there = simulated.facts["secure-boot"] == Some(true)
            && !keys.is_empty()
            && !keys.iter().any(|key| simulated.applied.contains(*key));
        let lacks_its_key =
            its_key_is_not_there && !is_signed_by_the_former_key(one, simulated, false);
        // One that Secure Boot refuses does not work.
        let may_work = simulated.driver_accepted != Some(false);
        let is_new = !simulated.applied.contains(id);
        if !waits && lacks_its_key && is_new {
            let loses = is_driver && may_work && !replaced.is_empty();
            check(!loses, id, "replaces a driver before its key is confirmed");
            check(is_driver, id, "comes before its key is confirmed");
        }
        if waits && is_driver {
            // Its own update signs it anew. In doubt, it is perhaps the one that works.
            let itself = simulated.applied.contains(id) || replaced.is_empty();
            let itself = itself.then(|| id.to_owned());
            let stays = Vec::from_iter(itself.into_iter().chain(replaced.iter().cloned()));
            check(*kept == stays, id, "wrong driver kept");
            let is_there =
                |id: &str| simulated.unknown.contains(id) || simulated.applied.contains(id);
            let something = !replaced.is_empty() || is_there(id);
            check(its_key_is_not_there && something, id, "waits for nothing");
        }
    }
    let first: Vec<_> = after_key
        .iter()
        .filter(|one| {
            let is_signature = one.id == LOCAL_SIGNING && first_key == Some(MOK);
            let keys = one.keys();
            let has_module = one.needs_module() && first_key == Some(MOK);
            is_signature || has_module || first_key.is_some_and(|key| keys.contains(&key))
        })
        .collect();
    // The rest of what waits needs it, or can only follow the driver.
    let follows = |one: &Entry| {
        let after_driver = [FEDORA, REMOVAL, EAC].contains(&one.id.as_str())
            && first.iter().any(|one| one.text("choice").is_some());
        let lists = prerequisites(one, simulated, false);
        let needs = |list: &Vec<&str>| {
            list.iter().any(|id| waiting.iter().any(|w| w == id))
                && !list.iter().any(|id| is_retained(id))
        };
        // The packages of software that waits.
        let mut dependents = planned
            .iter()
            .filter(|other| other.needs(&one.id))
            .peekable();
        let is_only_for_later = one.flag("on_demand")
            && one.text("role").is_none()
            && dependents.peek().is_some()
            && dependents.all(|other| !is_retained(&other.id));
        // It was not asked for: that software brings it.
        let accompanies = one.text("accompanies").is_some_and(|software| {
            let waits = waiting.iter().any(|w| w == software);
            waits && !added(&one.id) && !simulated.applied.contains(software)
        });
        after_driver || is_only_for_later || accompanies || lists.iter().any(needs)
    };
    for one in &after_key {
        let is_first = first.iter().any(|first| first.id == one.id);
        check(is_first || follows(one), &one.id, "waits for nothing");
    }
    let reminders: Vec<_> = plan
        .warnings
        .iter()
        .filter_map(|warning| match warning {
            Warning::TurnSecureBootBackOn { erases, .. } => Some(erases.as_deref()),
            _ => None,
        })
        .collect();
    let fact = |name| simulated.facts[name];
    let in_setup_mode = fact("setup-mode") == Some(true);
    let expected = if in_setup_mode {
        // Only what is already so counts, and what does not is told.
        let is_ready = is_ready_for_the_factory_keys(plan, catalogue, simulated);
        let is_told = |w: &Warning| {
            matches!(w, Warning::NotReadyForSecureBoot { modifications, .. }
                if !modifications.is_empty())
        };
        let told = plan.warnings.iter().filter(|w| is_told(w)).count();
        check(told == usize::from(!is_ready), "factory keys", "wrong time");
        let former = simulated.is_certain(FORMER_PERSONAL_KEY);
        let erased = former.then_some(FORMER_PERSONAL_KEY);
        Vec::from_iter(is_ready.then_some(erased))
    } else {
        Vec::new()
    };
    check(reminders == expected, "setup mode", "wrong reminder");

    // A kernel only comes next to a driver that it can have, and the plan says why.
    for warning in &plan.warnings {
        if let Warning::KernelNeedsDriver {
            kernel, applied, ..
        } = warning
        {
            let is_right = in_conflict(entry(kernel), entry(applied))
                && simulated.applied.contains(applied)
                && !is_retained(kernel)
                && !is_retained("nvidia-driver")
                && !is_retained("nvidia-driver-580xx");
            check(is_right, kernel, "wrongly left out");
        }
    }
    // A kernel that Secure Boot refuses, and still will, is never the default one.
    let will_be_done = |id: &str| is_retained(id) || simulated.done.contains(id);
    let signed = are_signed(will_be_done, simulated);
    let mut refused_kernels: Vec<_> = catalogue
        .iter()
        .filter(|one| one.is_cachyos() && simulated.applied.contains(&one.id))
        .map(|one| one.id.clone())
        .collect();
    if simulated.is_certain(OTHER_CACHYOS) {
        refused_kernels.push(OTHER_CACHYOS.into());
    }
    // Whether the former key also signed them is not told: only the local one counts then.
    let loses_key = is_retained(REMOVAL)
        && simulated.applied.contains(LOCAL_SIGNING)
        && fact("cachyos-with-local-key") == Some(true);
    let is_refused =
        loses_key || signed == Some(false) || !accept_the_driver(will_be_done, simulated);
    refused_kernels.retain(|_| fact("secure-boot") == Some(true) && is_refused);
    let told = plan.warnings.iter().find_map(|warning| match warning {
        Warning::RefusedKernels {
            refused,
            fedora_default,
            ways,
        } => Some((refused, Some((*fedora_default, ways)))),
        // The driver has the last word: the ways out come once Secure Boot is on.
        Warning::NotReadyForSecureBoot {
            refused: Some(refused),
            ..
        }
        | Warning::TurnSecureBootBackOn {
            refused: Some(refused),
            ..
        } => Some((refused, None)),
        _ => None,
    });
    let expected = match signed {
        _ if loses_key => KernelRefusal::LosesKey,
        Some(true) => KernelRefusal::RefusesDriver,
        None => KernelRefusal::Undetermined,
        // No machine of this test has another key that would sign them.
        Some(false) if is_retained(REMOVAL) => KernelRefusal::LosesKey,
        Some(false) => KernelRefusal::NotSigned,
    };
    check(
        told.is_none_or(|(refused, _)| refused.cause == expected),
        FEDORA,
        "wrong cause",
    );
    let named = told.map(|(refused, _)| refused.kernels.clone());
    check(
        named.unwrap_or_default() == refused_kernels,
        FEDORA,
        "wrong refused kernels",
    );
    let has_ways = told.is_none_or(|(_, ways)| ways.is_some() != in_setup_mode);
    check(has_ways, FEDORA, "ways out at the wrong time");
    if let Some((_, Some((state, ways)))) = told {
        let expected = match (simulated.done.contains(FEDORA), is_retained(FEDORA)) {
            (true, _) => FedoraDefault::Done,
            (false, true) => FedoraDefault::ToRun,
            (false, false) => FedoraDefault::LeftOut,
        };
        check(state == expected, FEDORA, "wrong state");
        let left_out = !is_retained(FEDORA);
        let rival = added("kernel-cachyos-default") && is_retained("kernel-cachyos-default");
        check(!left_out || refused(FEDORA) || rival, FEDORA, "left out");
        check(
            !is_retained("kernel-cachyos-default")
                || refused_kernels.is_empty()
                || rival
                || refused(FEDORA),
            FEDORA,
            "undone",
        );
        let is_right = ways.last() == Some(&WayOut::TurnSecureBootOff);
        check(is_right, FEDORA, "no way back");
    }

    for (index, one) in retained.iter().enumerate() {
        let id = one.id.as_str();
        for other in &retained[index + 1..] {
            check(id != other.id, id, "retained twice");
            let names = format!("{id} and {}", other.id);
            check(!in_conflict(one, other), &names, "incompatible");
        }
        // To refuse what is already there takes nothing away.
        let before = |id: &&str| {
            place(id).is_some_and(|place| place < index) || simulated.done.contains(*id)
        };
        // One that is already there stays there without what waits, and without its key.
        for candidates in prerequisites(one, simulated, false) {
            let waits = |id: &&str| after_key.iter().any(|one| one.id == **id);
            let is_there = !plan.retained[index].to_run();
            // Software whose module comes back stays with the one that it completes.
            let stays =
                |id: &&str| simulated.lost_its_module(one) && simulated.applied.contains(*id);
            let mut candidates = candidates.iter();
            let satisfied = is_there || candidates.any(|id| before(id) || waits(id) || stays(id));
            check(satisfied, id, "no prerequisite before it");
        }
        // What rules it out is only lifted on request, and by what comes with it.
        let lifts = !lifted(one, catalogue, simulated).is_empty();
        let lift = one.lift();
        let follows = lift.is_some_and(|lift| place(lift).is_some_and(|place| place > index));
        check(
            suits(one, simulated) || lifts && is_asked(one, &retained, choices) && follows,
            id,
            "does not suit the machine",
        );
        check(!refused(id), id, "retained although refused");

        // What the user must ask for, directly or not, never comes by itself.
        let needs = |other: &Entry| {
            other.needs(id)
                || other.lift() == Some(id) && !lifted(other, catalogue, simulated).is_empty()
        };
        if one.only_on_request() && !(one.is_cachyos() && simulated.applied.contains(id)) {
            // The user chose the driver that is there, and that this key completes. An unknown one is
            // already enrolled, or perhaps: only root knows whether it is the one of this computer.
            let is_completed = |one: &Entry| {
                one.id.starts_with("nvidia-driver") && simulated.applied.contains(&one.id)
            };
            let completes = simulated.facts["unknown-mok"] != Some(false)
                && simulated.facts["personal-key"] != Some(true)
                && after_key.iter().any(|one| is_completed(one));
            let kept = id == MOK && (simulated.done.contains(MOK) || completes)
                || id == FEDORA && !refused_kernels.is_empty()
                || simulated.lost_its_module(one)
                || one.text("selected_with").is_some_and(is_retained)
                // With the installation of this software, not with its update. Already there, it is only
                // told, even if this software waits.
                || one.text("accompanies").is_some_and(|software| {
                    let is_told = is_planned(software) && !plan.retained[index].to_run();
                    (is_retained(software) || is_told) && !simulated.applied.contains(software)
                });
            let asked =
                kept || added(id) || !choices.added.is_empty() && planned.iter().any(|o| needs(o));
            check(asked, id, "retained although nobody asked for it");
        }
        if one.flag("on_demand") {
            check(planned.iter().any(|o| needs(o)), id, "useless on demand");
        }
        let to_run = plan.retained[index].to_run();
        if one.flag("on_demand") && one.text("role").is_none() && to_run {
            let is_of_use = retained.iter().any(|other| needs(other));
            check(is_of_use, id, "comes before what needs it");
        }
        let is_accepted = simulated.module(is_retained, false) == Module::Accepted;
        check(
            !one.needs_module() || !to_run || is_accepted,
            id,
            "its module is refused",
        );
        check(to_run != simulated.done.contains(id), id, "wrong state");
    }

    for one in catalogue {
        let id = one.id.as_str();
        if one.text("mode") == Some("essential") {
            check(is_retained(id), id, "essential but not retained");
        }
        let shown = plan.excluded.iter().filter(|e| e.modification.id == id);
        let shown = shown.count() + usize::from(is_retained(id));
        // What completes other software goes unsaid without it.
        let completes_nothing = one.comes_with().is_some_and(|software| {
            !is_retained(software)
                && !simulated.applied.contains(software)
                && !simulated.applied.contains(id)
        });
        let is_silent = one.flag("on_demand") || completes_nothing;
        let silent = is_silent && !added(id) && !refused(id)
            || one.is_cachyos() && !simulated.applied.contains(id) && variant(simulated) != id;
        check(shown == 1 || silent && shown == 0, id, "not shown once");
    }

    // An empty plan would break none of the rules above: every exclusion must
    // be justified.
    for excluded in &plan.excluded {
        let one = entry(&excluded.modification.id);
        let id = one.id.as_str();
        // Software also gives way to what is there and that nothing of the plan replaces.
        let is_replaced = |other: &Entry| {
            let same = |r: &&Entry| r.text("choice") == other.text("choice") && r.id != other.id;
            other.text("choice").is_some() && planned.iter().copied().any(|r| same(&r))
        };
        let gives_way_to = |other: &Entry| {
            one.is_software()
                && in_conflict(one, other)
                && simulated.applied.contains(&other.id)
                && is_checked(other, catalogue, simulated)
                && !is_replaced(other)
        };
        let rival = |other: &String| {
            let other = entry(other);
            is_planned(&other.id) && in_conflict(one, other) || gives_way_to(other)
        };
        // These detections, named by one of these fields, all have this answer.
        let answered = |detections: &[Detection], fields: &[&str], answer| {
            let listed: Vec<_> = fields.iter().flat_map(|field| one.list(field)).collect();
            !detections.is_empty()
                && detections.iter().all(|detection| {
                    let name = name_of(*detection);
                    listed.contains(&name.as_str()) && simulated.facts[name.as_str()] == answer
                })
        };
        // Its rival only leaves once the driver that waits takes its place. It may be the driver of a card
        // that left, which `kept` does not name.
        let is_driver = |one: &&Entry| one.text("choice") == Some("nvidia");
        let has_new_driver = retained.iter().any(is_driver);
        let is_kept_out = !has_new_driver
            && after_key.iter().any(is_driver)
            && catalogue
                .iter()
                .any(|other| in_conflict(one, other) && simulated.applied.contains(&other.id));
        let reasons = || std::iter::once(&excluded.reason).chain(&excluded.other_reasons);
        let is_there_or_perhaps =
            |id: &str| simulated.applied.contains(id) || simulated.unknown.contains(id);
        // The local key signs what is built here, and the protected games refuse it.
        let is_for_games = [EAC, REMOVAL].contains(&id);
        let is_justified = |reason: &ExcludedReason| match reason {
            ExcludedReason::OtherDesktop { .. } => {
                !one.list("desktops").contains(&simulated.desktop)
            }
            ExcludedReason::NotDetected { detections } => {
                // The removal is for the driver "Protected Games", which this card does not have.
                let has_no_driver = id == REMOVAL
                    && *detections == [Detection::GpuNvidiaCurrent]
                    && simulated.facts["gpu-nvidia-current"] == Some(false);
                has_no_driver || answered(detections, &["when"], Some(false))
            }
            ExcludedReason::NoneDetected { detections } => {
                answered(detections, &["when_any"], Some(false))
                    && detections.len() == one.list("when_any").len()
            }
            ExcludedReason::RuledOut {
                detections,
                lifted_by,
            } => {
                let lift = one
                    .lift()
                    .filter(|lift| !refused(lift) && !lifted(one, catalogue, simulated).is_empty());
                let is_module = one.needs_module()
                    && *detections == [Detection::SecureBoot]
                    && simulated.module(is_planned, false) == Module::Refused;
                (is_module || answered(detections, &["when_none"], Some(true)))
                    && lifted_by.as_deref() == lift
            }
            ExcludedReason::Undetermined { detections } => {
                let on_secure_boot = !one.keys().is_empty() || id == EAC;
                let is_module = one.needs_module()
                    && *detections == [Detection::SecureBoot]
                    && simulated.module(is_planned, false) == Module::Unknown;
                is_module
                    || detections.iter().all(|detection| {
                        let cards = [Detection::GpuNvidiaCurrent, Detection::GpuNvidia580xx];
                        answered(&[*detection], &["when", "when_any", "when_none"], None)
                            || (one.is_cachyos() || id == REMOVAL)
                                && cards.contains(detection)
                                && simulated.facts[name_of(*detection).as_str()].is_none()
                            || on_secure_boot
                                && [Detection::SecureBoot, Detection::PersonalKey]
                                    .contains(detection)
                                && simulated.facts[name_of(*detection).as_str()].is_none()
                    })
            }
            // Which ones wait is checked above. There is no kernel to sign yet.
            ExcludedReason::AwaitingLocalKey { key } => {
                first_key == Some(key)
                    && (id == LOCAL_SIGNING
                        || suits(one, simulated)
                        || !lifted(one, catalogue, simulated).is_empty())
                    && !refused(id)
                    && (!one.needs_module()
                        || simulated.module(is_retained, false) == Module::AwaitsKey
                        || is_kept_out)
                    && excluded.other_reasons.is_empty()
            }
            ExcludedReason::KeyOnRequest { key } => {
                let is_kernel = one.is_cachyos();
                // The other key for the driver is of no use without Secure Boot, and a kernel only
                // takes the key that can be enrolled now.
                let only_this = |list: &Vec<&str>| {
                    let mut possible = list.iter().filter(|id| suits(entry(id), simulated));
                    possible.next() == Some(&key.as_str())
                        && (possible.next().is_none() || is_kernel)
                };
                key == MOK
                    && is_kernel
                    && !simulated.done.contains(MOK)
                    && !is_planned(key)
                    && !added(id)
                    && prerequisites(one, simulated, false).iter().any(only_this)
            }
            // The local key leaves first, or its own request is still on the MOK screen.
            ExcludedReason::AwaitingKeyRemoval { removal } => {
                id == EAC && removal == REMOVAL && !refused(id)
            }
            // The driver has its module here.
            ExcludedReason::DriverModuleMissing => false,
            // No restart is expected here.
            ExcludedReason::UndoesBeforeRestart { .. } => false,
            ExcludedReason::Refused => refused(id),
            ExcludedReason::NotSelected => {
                // The enrolled key only came with the kernel that is there: the user chooses the driver.
                let brings_kernel = retained.iter().any(|one| one.is_cachyos());
                let is_there =
                    |one: &Entry| one.is_cachyos() && simulated.applied.contains(&one.id);
                let has_kernel = brings_kernel || catalogue.iter().any(is_there);
                let has_its_key = one.keys().contains(&MOK) && is_retained(MOK) && has_kernel;
                // A driver that is there, or perhaps, is only replaced on request.
                let is_driver = one.text("choice") == Some("nvidia")
                    && (is_there_or_perhaps(id)
                        || !simulated.drivers_besides(one, catalogue).is_empty());
                // Neither goes with both. What needs a kernel asks for one too.
                let is_kernel = |id: &String| {
                    let one = catalogue.iter().find(|one| one.id == *id);
                    one.is_some_and(|one| one.is_cachyos())
                };
                let goes_with_none = one.text("choice") == Some("nvidia")
                    && added(EAC)
                    && (brings_kernel || choices.added.iter().any(is_kernel));
                // The kernel of Fedora starts by default already, which this removal needs.
                let leaves_its_place =
                    id == CACHYOS_DEFAULT && refused(FEDORA) && is_retained(REMOVAL);
                (one.only_on_request()
                    || has_its_key
                    || is_driver
                    || goes_with_none
                    || leaves_its_place)
                    && !added(id)
                    && !refused(id)
                    && !simulated.lost_its_module(one)
            }
            ExcludedReason::OtherApplied { applied } => {
                let other = entry(applied);
                simulated.applied.contains(applied)
                    && other.text("choice") == one.text("choice")
                    && other.id != one.id
                    && !is_retained(applied)
            }
            ExcludedReason::LeftoverInPlace { leftover }
            | ExcludedReason::UnsupportedReplacement { leftover } => {
                let supported = matches!(reason, ExcludedReason::LeftoverInPlace { .. });
                let in_group = leftover == RPM_FUSION && one.text("choice") == Some("nvidia");
                let is_software = one.text("category") == Some("software");
                simulated.shows(leftover)
                    && (in_group || is_software && supported && !simulated.applied.contains(id))
                    && simulated.replaced_on_request_by[leftover].contains(&one.id) == supported
            }
            ExcludedReason::LeftoverIncompatible { leftovers } => {
                is_for_games && *leftovers == [RPM_FUSION] && simulated.shows(RPM_FUSION)
                    || !added(id) && *leftovers == simulated.leftovers_against(plan, id)
            }
            ExcludedReason::NotRequired => one.flag("on_demand"),
            ExcludedReason::OtherChoice { retained } => {
                rival(retained) && one.text("choice") == entry(retained).text("choice")
            }
            ExcludedReason::NoSubstitute { preselected } => {
                let first = entry(preselected);
                let empty = !retained
                    .iter()
                    .any(|other| other.text("choice") == one.text("choice"));
                empty && first.id != one.id && first.text("choice") == one.text("choice")
            }
            ExcludedReason::Incompatible { with } => {
                let is_in_place = |other: &String| {
                    plan.warnings.iter().any(|w| {
                        matches!(w, Warning::KernelNeedsDriver { kernel, applied, .. }
                            if kernel == id && applied == other)
                    })
                };
                let is_in_the_way = |other: &String| {
                    let other = entry(other);
                    is_there_or_perhaps(&other.id)
                        && other.text("choice") == Some("nvidia")
                        && (in_conflict(one, other)
                            || is_for_games && !other.comes_before_secure_boot())
                };
                !with.is_empty()
                    && with
                        .iter()
                        .all(|other| rival(other) || is_in_place(other) || is_in_the_way(other))
            }
            ExcludedReason::MissingPrerequisites { missing } => {
                let mut requires = one.list("requires");
                let lift = one.lift().filter(|lift| refused(lift));
                requires.extend(lift.filter(|_| !lifted(one, catalogue, simulated).is_empty()));
                let absent = |id: &String| requires.contains(&id.as_str()) && !is_retained(id);
                // Nothing tells whether the driver for the protected games is there.
                let is_unsure = |id: &String| {
                    is_for_games
                        && entry(id).comes_before_secure_boot()
                        && is_there_or_perhaps(id)
                        && !is_retained(id)
                };
                !missing.is_empty() && missing.iter().all(|id| absent(id) || is_unsure(id))
            }
            ExcludedReason::NoAlternativePrerequisite { candidates } => {
                !candidates.is_empty() && !candidates.iter().any(|id| is_retained(id))
            }
        };
        check(
            reasons().all(is_justified),
            id,
            "excluded for a wrong reason",
        );
        // No cause may be left out, nor told twice.
        let mut named = BTreeSet::new();
        for reason in reasons() {
            let of = |ids: &[String]| ids.to_vec();
            let names = match reason {
                ExcludedReason::NotDetected { detections }
                | ExcludedReason::RuledOut { detections, .. }
                | ExcludedReason::NoneDetected { detections }
                | ExcludedReason::Undetermined { detections } => {
                    detections.iter().map(|d| name_of(*d)).collect()
                }
                ExcludedReason::OtherChoice { retained } => vec![retained.clone()],
                ExcludedReason::Incompatible { with } => of(with),
                ExcludedReason::LeftoverIncompatible { leftovers } => of(leftovers),
                ExcludedReason::Refused => vec!["refused".into()],
                _ => Vec::new(),
            };
            for name in names {
                check(named.insert(name.clone()), id, "a cause named twice");
            }
        }
        let fact = |name: &str| simulated.facts[name];
        // What waits for a key has no other reason.
        let waits = after_key.iter().any(|one| one.id == id);
        let when = one.list("when").into_iter();
        let when = when.filter(|name| !waits && fact(name) != Some(true));
        let when_none = one.list("when_none").into_iter();
        let when_none = when_none.filter(|name| !waits && fact(name) != Some(false));
        let rivals = retained.iter().filter(|other| in_conflict(one, other));
        // Nor has the default place of a kernel that gives way to a driver. The kernel of Fedora
        // only repairs what this leaves: nobody asked for it, and leaving it out would change nothing.
        let gives_way = plan.warnings.iter().any(|w| match w {
            Warning::KernelNeedsDriver { kernel, .. } => {
                one.list("requires_any").contains(&&**kernel)
            }
            // The same, as a way to use the kernel that is there.
            Warning::RefusedKernels { ways, .. } => ways.iter().any(|way| match way {
                WayOut::SignKernels { add } => {
                    let kernels = one.list("requires_any");
                    add.iter().any(|id| kernels.contains(&&**id))
                }
                _ => false,
            }),
            _ => false,
        });
        let mut repaired = plan.retained.iter();
        let is_repair = repaired.any(|r| {
            r.modification.id == FEDORA && matches!(r.reason, RetainedReason::RefusedKernels(_))
        });
        let lacks_kernel = gives_way && is_repair;
        let rivals = rivals.filter(|other| other.id != FEDORA || !waits && !lacks_kernel);
        let causes = when.chain(when_none).chain(rivals.map(|r| r.id.as_str()));
        let leftovers = simulated.leftovers_against(plan, id).into_iter();
        for leftover in leftovers.filter(|_| !added(id) && !waits) {
            let rule = format!("{leftover} is not named");
            check(named.contains(&leftover), id, &rule);
        }
        for cause in causes.chain(refused(id).then_some("refused")) {
            check(named.contains(cause), id, &format!("{cause} is not named"));
        }
        // What excludes a modification that suits the machine is checked too.
        let can_come =
            |one: &Entry| suits(one, simulated) || !lifted(one, catalogue, simulated).is_empty();
        let relevant = is_checked(one, catalogue, simulated);
        check(
            excluded.state.is_some() == relevant,
            id,
            "wrongly checked or not",
        );
        // Not following a choice without an error needs a reason of the machine.
        if added(id) && can_come(one) {
            let needs_the_unsuited = [
                one.list("requires"),
                one.list("requires_any"),
                one.keys(),
                one.list("requires_if_nvidia"),
            ]
            .concat()
            .iter()
            .any(|id| !suits(entry(id), simulated));
            let waits = after_key.iter().any(|one| one.id == id);
            let undone = id == "kernel-cachyos-default" && !refused_kernels.is_empty();
            // The kernel of CachyOS and what needs it, next to a driver that is not for it.
            let kernel_waits = plan.warnings.iter().any(|w| match w {
                Warning::KernelNeedsDriver { kernel, .. } => {
                    kernel == id
                        || prerequisites(one, simulated, false)
                            .concat()
                            .contains(&&**kernel)
                }
                // The way to have it with its driver, next to the one that is refused.
                Warning::RefusedKernels { ways, .. } => ways.iter().any(|way| match way {
                    WayOut::SignKernels { add } => add.iter().any(|added| added == id),
                    _ => false,
                }),
                _ => false,
            });
            let excused =
                one.flag("on_demand") || needs_the_unsuited || waits || undone || kernel_waits;
            // Next to the driver that is there, or to one that is perhaps there, or without knowing
            // the firmware, as the reasons above say.
            let is_about_driver = |reason: &ExcludedReason| match reason {
                ExcludedReason::Incompatible { with } => with
                    .iter()
                    .any(|other| entry(other).text("choice") == Some("nvidia")),
                ExcludedReason::LeftoverIncompatible { .. }
                | ExcludedReason::MissingPrerequisites { .. } => is_for_games,
                ExcludedReason::Undetermined { detections } => {
                    id == EAC && *detections == [Detection::SecureBoot]
                }
                _ => false,
            };
            let key_is_refused = one.keys().iter().any(|key| refused(key));
            // Without this key, it signs nothing that would start.
            let key_leaves = id == LOCAL_SIGNING
                && planned.iter().any(|one| one.id == REMOVAL)
                && excluded.reason
                    == ExcludedReason::Incompatible {
                        with: vec![REMOVAL.into()],
                    };
            // What is there stays, and the reasons above name it.
            let gives_way = one.is_software() && catalogue.iter().any(|other| rival(&other.id));
            let has_no_module =
                one.needs_module() && simulated.module(is_planned, false) != Module::Accepted;
            let excused = excused
                || key_is_refused
                || has_no_module
                || gives_way
                || key_leaves
                || [EAC, REMOVAL, MOK].contains(&id) && is_about_driver(&excluded.reason);
            check(excused, id, "added by the user, but left out");
        }
    }

    // What is applied is never replaced without being asked, even if it no
    // longer suits the machine, unless its hardware is gone.
    let is_applied = |one: &Entry| simulated.applied.contains(&one.id);
    for one in catalogue.iter().filter(|one| is_applied(one)) {
        let id = one.id.as_str();
        let mut rivals: Vec<_> = retained
            .iter()
            .filter(|other| !is_retained(id) && in_conflict(one, other))
            .collect();
        for other in &rivals {
            let same_choice =
                one.text("choice").is_some() && one.text("choice") == other.text("choice");
            let free = !same_choice || is_applied(other) || !may_have_its_hardware(one, simulated);
            let names = format!("{id} by {}", other.id);
            let asked = is_asked(other, &retained, choices);
            check(free || asked, &names, "replaced without being asked");
        }
        // Whatever suits the machine or not, the conflict is reported.
        let reported: Vec<_> = plan
            .warnings
            .iter()
            .filter_map(|warning| match warning {
                Warning::AppliedIncompatible { applied, with } if applied == id => Some(with),
                _ => None,
            })
            .flatten()
            .collect();
        // Except if the commands of one of them end what is applied.
        if rivals.iter().any(|r| r.undoes().contains(&id)) {
            rivals.clear();
        }
        // Software leaves with what the commands of this driver remove, or does nothing with Secure
        // Boot: the plan says it apart.
        let leaves_with = rivals.iter().find(|rival| {
            one.is_software()
                && rival.is_for_protected_games()
                && plan.ids_to_run().contains(&rival.id.as_str())
        });
        // Another key that is enrolled perhaps signed it, and the one that comes will.
        let has_module = one.needs_module() && simulated.applied.contains(id);
        let without_key = simulated.facts["unknown-mok"] == Some(false) && !is_retained(MOK);
        let is_stopped = simulated.facts["secure-boot"] == Some(true)
            && simulated.module(is_retained, false) == Module::Refused
            && without_key
            && (simulated.lacks_its_module(one) || simulated.facts["setup-mode"] == Some(true));
        let starts_cachyos = !is_retained(FEDORA)
            && (is_retained(CACHYOS_DEFAULT) || simulated.applied.contains(CACHYOS_DEFAULT));
        let loses_key = is_retained(REMOVAL) && !starts_cachyos;
        let expected = match leaves_with {
            Some(driver) => Some(SoftwareLoss::RemovedBy {
                by: driver.id.clone(),
            }),
            None if has_module && loses_key => Some(SoftwareLoss::KeyRemoved),
            None => (has_module && is_stopped).then_some(SoftwareLoss::SecureBoot),
        };
        let told = plan.warnings.iter().filter_map(|warning| match warning {
            Warning::SoftwareLost { id: lost, cause } if lost == id => Some(cause.clone()),
            _ => None,
        });
        check(
            Vec::from_iter(told) == Vec::from_iter(expected),
            id,
            "wrongly said to be lost, or not",
        );
        if leaves_with.is_some() {
            rivals.clear();
        }
        // The plan does not look for a driver that is not for this computer.
        if !is_checked(one, catalogue, simulated) {
            rivals.retain(|rival| !rival.is_software());
        }
        // Of the kernel, the driver and the key, one explanation is enough: see below.
        rivals.retain(|rival| !one.has_role() || !rival.has_role());
        if !after_key.is_empty() && kept.iter().any(|kept| kept == id) {
            rivals.clear();
        }
        let as_expected =
            reported.len() == rivals.len() && rivals.iter().all(|r| reported.contains(&&r.id));
        check(as_expected, id, "conflict of what is applied not reported");
        // Nor is the one with a leftover, except for software: the user asked for both.
        let is_silent = one.text("category") == Some("software") || is_retained(id);
        let expected = simulated.leftovers_against(plan, id).into_iter();
        let expected = expected.filter(|leftover| simulated.is_certain(leftover) && !is_silent);
        let reported = plan.warnings.iter().filter_map(|warning| match warning {
            Warning::AppliedIncompatibleLeftover { applied, leftovers } if applied == id => {
                Some(leftovers.clone())
            }
            _ => None,
        });
        let is_right = Vec::from_iter(reported.flatten()) == Vec::from_iter(expected);
        // The decision explains its own apart.
        check(
            is_right || one.has_role(),
            id,
            "conflict of what is applied with a leftover wrongly told",
        );
    }
    // A kernel of CachyOS has no driver for the card next to the driver "Protected Games". Only what
    // keeps this kernel from starting is said in place of this.
    let protected = catalogue.iter().any(|one| {
        let is_selected = planned.iter().any(|other| other.id == one.id);
        one.text("choice") == Some("nvidia")
            && one.comes_before_secure_boot()
            && may_have_its_hardware(one, simulated)
            && is_selected
    });
    for kernel in catalogue.iter().filter(|one| one.is_cachyos()) {
        let is_told = plan.warnings.iter().any(|warning| {
            let kernels = match warning {
                Warning::DriverModuleMissing { .. } => return true,
                Warning::KernelWithoutDriver { kernels, .. }
                | Warning::KernelsUnknown { kernels, .. }
                | Warning::KernelNeedsDriver {
                    installed: kernels, ..
                } => kernels,
                Warning::RefusedKernels { refused, .. }
                | Warning::TurnSecureBootBackOn {
                    refused: Some(refused),
                    ..
                } => &refused.kernels,
                Warning::NotReadyForSecureBoot {
                    modifications,
                    refused,
                } => {
                    let mut ids = modifications.iter().map(|one| &one.id);
                    if ids.any(|id| *id == kernel.id) {
                        return true;
                    }
                    let refused = refused.as_ref().map(|refused| &refused.kernels);
                    return refused.is_some_and(|kernels| kernels.contains(&kernel.id));
                }
                _ => return false,
            };
            kernels.contains(&kernel.id)
        });
        let is_fine = !protected || !is_applied(kernel) || is_told;
        check(is_fine, &kernel.id, "nothing said of its lack of a driver");
    }
    for warning in &plan.warnings {
        match warning {
            Warning::AppliedIncompatible { applied, .. } => {
                check(is_applied(entry(applied)), applied, "not applied");
            }
            Warning::AppliedKept { id } => {
                let kept = is_applied(entry(id)) && !is_retained(id) && !refused(id);
                check(kept, id, "wrongly said to be kept");
            }
            Warning::NvidiaFreeDriver => {
                let mut drivers = catalogue
                    .iter()
                    .filter(|one| one.text("choice") == Some("nvidia"));
                let free = !drivers.any(|one| is_applied(one) || is_retained(&one.id));
                check(free, "nvidia", "a driver is there");
            }
            Warning::NvidiaKeyMissing {
                driver,
                keys,
                planned_key,
                replaced_by,
                ways,
                rebuild_once_accepted,
            } => {
                let built_here = !driver.starts_with("nvidia-signed");
                let rebuilt = rebuild_once_accepted.is_some()
                    || (ways.iter()).any(|way| matches!(way, WayOut::RebuildDriver { .. }));
                check(built_here || !rebuilt, driver, "built nowhere here");
                let is_replaced = replaced_by.is_some();
                check(!is_replaced || !rebuilt, driver, "built again for nothing");
                check(!kept.contains(driver), driver, "told by the next pass");
                let no_key = keys.iter().all(|key| !simulated.applied.contains(key));
                let certain = match simulated.driver_accepted {
                    Some(accepted) => !accepted,
                    None => no_key,
                };
                let on = simulated.facts["secure-boot"] == Some(true);
                let there = driver == RPM_FUSION || is_applied(entry(driver));
                let planned = planned_key.as_ref();
                let signs = |key: &String| {
                    let new = replaced_by.iter().map(|by| entry(by));
                    let mut keys = new.flat_map(|by| by.keys());
                    keys.any(|signs| signs == key)
                };
                let planned = planned
                    .is_none_or(|key| is_retained(key) && (keys.contains(key) || signs(key)));
                check(planned, driver, "wrong key of the plan");
                let mut others = retained
                    .iter()
                    .filter(|one| one.text("choice") == Some("nvidia") && one.id != *driver);
                let other = others.find(|one| plan.ids_to_run().contains(&one.id.as_str()));
                let is_right = replaced_by.as_ref() == other.map(|one| &one.id);
                check(is_right, driver, "wrong driver in its place");
                let off = WayOut::TurnSecureBootOff;
                let is_right = match in_setup_mode {
                    true => !ways.contains(&off),
                    false => ways.last() == Some(&off),
                };
                check(is_right, driver, "no way out");
                check(there && on && certain, driver, "has its key");
            }
            Warning::UnsupportedReplacement { by, .. } => {
                check(false, by, "wrongly said to be unsupported");
            }
            _ => {}
        }
    }

    // Nothing comes by itself next to a leftover that it cannot be with, and
    // the plan tells the conflicts of those that are there.
    for one in &retained {
        let free = simulated.leftovers_against(plan, &one.id).is_empty();
        let asked = is_asked(one, &retained, choices);
        // The driver for the protected games is known to be there, or replaces the other one.
        let mut drivers = catalogue.iter().filter(|driver| {
            driver.comes_before_secure_boot()
                && may_have_its_hardware(driver, simulated)
                && (planned.iter().any(|one| one.id == driver.id) || is_applied(driver))
        });
        let has_driver = one.id == EAC && drivers.next().is_some();
        check(
            free || asked || has_driver,
            &one.id,
            "retained despite a leftover",
        );
    }
    for (leftover, conflicts) in &simulated.leftover_conflicts {
        let certain =
            simulated.is_certain(leftover) && !simulated.is_replaced_on_request(plan, leftover);
        for id in conflicts {
            let told = plan.warnings.iter().any(|warning| match warning {
                Warning::LeftoverIncompatible { leftover: l, with } => {
                    l == leftover && with.contains(id)
                }
                _ => false,
            });
            let expected = certain && is_retained(id);
            check(
                told == expected,
                id,
                "conflict with a leftover not reported",
            );
        }
    }

    // The driver of RPM Fusion is not either, nor what is perhaps this driver.
    let found = (RPM_FUSION.to_owned(), None);
    if simulated.shows(RPM_FUSION) {
        for one in &retained {
            let driver = one.text("choice") == Some("nvidia");
            let free = !driver || is_applied(one) || is_asked(one, &retained, choices);
            check(free, &one.id, "replaces the driver of RPM Fusion");
        }
        let free_driver = plan.warnings.contains(&Warning::NvidiaFreeDriver);
        let told = free_driver && simulated.leftovers.contains(&found);
        check(!told, RPM_FUSION, "the free driver is announced");
    }

    let applied = simulated.keeps_the_enrolled_key(plan);
    // One that still suits the machine is even retained.
    if choices.added.is_empty() && choices.refused.is_empty() {
        let mut drivers = catalogue
            .iter()
            .filter(|one| one.text("choice").is_some() && suits(one, simulated))
            .filter(|one| simulated.applied.contains(&one.id))
            .peekable();
        // It stays on the system without its key, which nobody asked for.
        let lacks_its_key = |one: &Entry| one.keys().contains(&MOK) && !applied;
        let replaced = retained
            .iter()
            .any(|one| one.text("choice").is_some() && !is_applied(one));
        let kept = drivers.peek().is_none()
            || drivers.any(|one| is_retained(&one.id) || lacks_its_key(one) && !replaced);
        check(kept, "choice", "an applied modification was replaced");
    }
    wrong
}

/// Whether the CachyOS kernels can be used with Secure Boot, once signed: they refuse the
/// driver of an NVIDIA card, unless the local key signs both.
fn accept_the_driver(will_be_done: impl Fn(&str) -> bool, simulated: &Simulated) -> bool {
    let has_driver = may_have_nvidia(simulated) || simulated.shows(RPM_FUSION);
    !has_driver || are_signed_locally(will_be_done, simulated)
}

fn knows_the_nvidia_cards(simulated: &Simulated) -> bool {
    let mut cards = ["gpu-nvidia-current", "gpu-nvidia-580xx"].iter();
    cards.all(|card| simulated.facts[card].is_some())
}

fn may_have_nvidia(simulated: &Simulated) -> bool {
    let mut cards = ["gpu-nvidia-current", "gpu-nvidia-580xx"].iter();
    cards.any(|card| simulated.facts[card] != Some(false))
}

/// What Secure Boot would refuse, or what nothing says it would accept, once these are
/// applied: the kernel that starts by default, or the driver of the NVIDIA card.
fn not_accepted(ids: &[&str], catalogue: &[Entry], simulated: &Simulated) -> Option<String> {
    refused_kernel_by_default(ids, catalogue, simulated)
        .or_else(|| refused_driver(ids, catalogue, simulated))
}

fn refused_kernel_by_default(
    ids: &[&str],
    catalogue: &[Entry],
    simulated: &Simulated,
) -> Option<String> {
    let will_be = |id: &str| ids.contains(&id) || simulated.done.contains(id);
    let signs =
        are_signed(will_be, simulated) == Some(true) && accept_the_driver(will_be, simulated);
    // The key that signs the next kernel has perhaps not signed one that no check could see.
    let signs_all = has_local_signature(will_be, simulated)
        || simulated.former_key_signs_kernels == Some(true) && !may_have_nvidia(simulated);
    let starts_fedora = will_be(FEDORA) && !ids.contains(&"kernel-cachyos-default");
    if !starts_fedora {
        let mut kernels = catalogue.iter().filter(|e| e.is_cachyos());
        let refused = kernels.find(|kernel| {
            let id = kernel.id.as_str();
            let is_there = ids.contains(&id) || simulated.applied.contains(id);
            is_there && !signs || simulated.unknown.contains(id) && !signs_all
        });
        if let Some(kernel) = refused {
            return Some(kernel.id.clone());
        }
        if simulated.shows(OTHER_CACHYOS) && !signs_all {
            return Some(OTHER_CACHYOS.into());
        }
    }
    None
}

fn refused_driver(ids: &[&str], catalogue: &[Entry], simulated: &Simulated) -> Option<String> {
    let will_be = |id: &str| ids.contains(&id) || simulated.done.contains(id);
    let has_its_key = |driver: &Entry| {
        let keys = driver.keys();
        keys.into_iter().any(will_be)
    };
    let mut drivers = catalogue
        .iter()
        .filter(|e| e.text("choice") == Some("nvidia") && may_have_its_hardware(e, simulated));
    let is_new = |e: &&Entry| ids.contains(&e.id.as_str()) && !simulated.done.contains(&e.id);
    if let Some(new) = drivers.clone().find(is_new) {
        return (!has_its_key(new)).then(|| new.id.clone());
    }
    if simulated.shows(RPM_FUSION) {
        return Some(RPM_FUSION.into());
    }
    if let Some(there) = drivers.clone().find(|e| simulated.applied.contains(&e.id)) {
        let is_signed =
            there.text("check_signer").is_none() || simulated.signature_accepted == Some(true);
        let has_its_key =
            has_its_key(there) || is_signed_by_the_former_key(there, simulated, false);
        return (!has_its_key || !is_signed).then(|| there.id.clone());
    }
    let perhaps = drivers.find(|e| simulated.unknown.contains(&e.id));
    perhaps.map(|e| e.id.clone())
}

/// Whether the next start is known to be accepted once the factory keys are back, whatever this plan
/// does: its restart comes first.
fn is_ready_for_the_factory_keys(plan: &Plan, catalogue: &[Entry], simulated: &Simulated) -> bool {
    let changes_the_start = plan.retained.iter().any(|r| {
        let m = r.modification;
        let is_only_unsure = simulated.applied.contains(&m.id)
            && !simulated.incomplete.contains(&m.id)
            && matches!(r.state, State::Undetermined { .. });
        (m.needed_to_start || m.mok_request.is_some())
            && m.takes_effect == Some(TakesEffect::Restart)
            && r.to_run()
            && !is_only_unsure
    });
    // The driver is judged apart: here, the kernel itself tells whether it accepts it.
    let drivers = |one: &&Entry| one.text("choice") == Some("nvidia");
    // One for a card that is gone drives nothing.
    let is_there =
        |one: &Entry| simulated.applied.contains(&one.id) && may_have_its_hardware(one, simulated);
    let signed = |one: &Entry| {
        simulated.driver_accepted == Some(true)
            && (one.text("check_signer").is_none() || simulated.signature_accepted == Some(true))
    };
    // RPM Fusion has one for the older cards too.
    let has_no_card =
        !may_have_nvidia(simulated) && simulated.facts["gpu-nvidia-too-old"] == Some(false);
    // Next to a card that is unknown, nothing tells whether the driver that is there is the right one.
    let is_card_known = ["gpu-nvidia-current", "gpu-nvidia-580xx"]
        .iter()
        .all(|name| simulated.facts[name].is_some());
    // One that is there for certain is the one in use.
    let there = catalogue.iter().filter(drivers).find(|one| is_there(one));
    let driver_starts = has_no_card
        || if let Some(there) = there {
            is_card_known && signed(there)
        } else if simulated.shows(RPM_FUSION) {
            let is_certain = simulated.is_certain(RPM_FUSION);
            is_card_known && is_certain && simulated.driver_accepted == Some(true)
        } else {
            let mut others = catalogue.iter().filter(drivers);
            !others.any(|one| {
                simulated.unknown.contains(&one.id) && may_have_its_hardware(one, simulated)
            })
        };
    // If both kernels are said to be the default one, the plan keeps the one of CachyOS.
    let default = "kernel-cachyos-default";
    let keeps_it = (plan.retained.iter()).any(|r| r.modification.id == default);
    let kept = Vec::from_iter(keeps_it.then_some(default));
    let refused = refused_kernel_by_default(&kept, catalogue, simulated);
    !changes_the_start && driver_starts && refused.is_none() && simulated.kernel_in_use_accepted
}

/// Whether what is said of the driver and of the kernel is what this plan does. The plan
/// is the one of a machine where Secure Boot is in the state that is told, and `asked` is what
/// it would be if the user asked for the CachyOS kernel.
fn is_told(
    effects: &[SecureBootEffect],
    is_on: bool,
    plan: &Plan,
    asked: Option<&Plan>,
    catalogue: &[Entry],
    simulated: &Simulated,
) -> bool {
    use SecureBootEffect::*;
    let entry = |id: &str| catalogue.iter().find(|entry| entry.id == id).unwrap();
    let retained = plan.retained.iter().map(|r| r.modification.id.clone());
    let retained = Vec::from_iter(retained);
    let mut planned = after_the_local_key(plan);
    planned.extend(retained.clone());
    let told: Vec<_> = effects.iter().map(|effect| format!("{effect:?}")).collect();
    let tells = |effect: SecureBootEffect| told.contains(&format!("{effect:?}"));
    let is_nvidia = ["gpu-nvidia-current", "gpu-nvidia-580xx"]
        .iter()
        .any(|name| simulated.facts[name] == Some(true));

    let mut drivers = planned.iter().map(|id| entry(id));
    let driver = drivers.find(|e| e.text("choice") == Some("nvidia"));
    let there = catalogue.iter().find(|e| {
        e.text("choice") == Some("nvidia")
            && simulated.applied.contains(&e.id)
            && may_have_its_hardware(e, simulated)
            // Not checked if nothing of its group suits the machine.
            && plan.excluded.iter().all(|x| x.modification.id != e.id || x.state.is_some())
    });
    let kept = there.map(|e| e.id.clone());
    let kept = kept.or(simulated.shows(RPM_FUSION).then(|| RPM_FUSION.into()));
    let expected = match (driver, kept) {
        (Some(driver), _) if driver.comes_before_secure_boot() => ProtectedGames,
        (Some(_), _) => PerformanceDriver,
        (None, Some(id)) => DriverKept { id },
        (None, None) => NoDriver,
    };
    let is_driver = |effect: &&SecureBootEffect| {
        matches!(
            effect,
            ProtectedGames | PerformanceDriver | DriverKept { .. } | NoDriver
        )
    };
    let about_driver: Vec<_> = effects.iter().filter(is_driver).collect();
    // One that the plan leaves as it is: what signed it is only read with Secure Boot on.
    let stays_as_is = |effect: &SecureBootEffect| {
        *effect == PerformanceDriver
            && matches!(&expected, DriverKept { id } if ["nvidia-driver", "nvidia-driver-580xx"].contains(&id.as_str()))
    };
    let is_right = match about_driver[..] {
        [effect] => is_nvidia && (*effect == expected || stays_as_is(effect)),
        [] => !is_nvidia,
        _ => false,
    };

    let has_kernel = |ids: &[String]| ids.iter().any(|id| entry(id).is_cachyos());
    let signs = |plan: &Plan| {
        let is_retained = |id: &str| plan.retained.iter().any(|r| r.modification.id == id);
        let will_be = |id: &str| is_retained(id) || simulated.done.contains(id);
        are_signed(will_be, simulated) == Some(true) && accept_the_driver(will_be, simulated)
    };
    let would_sign = signs(plan) || asked.is_some_and(signs);
    // A driver that is there may be in its way: the plan then promises nothing.
    let would_come = asked.is_some_and(|asked| {
        let mut retained = asked.retained.iter().map(|r| entry(&r.modification.id));
        let kernel = retained.find(|one| one.is_cachyos());
        kernel.is_some()
    });
    is_right
        && if is_on {
            (!tells(CachyosSigned) || would_sign)
                && !(tells(CachyosOnRequest) && has_kernel(&retained) && signs(plan))
        } else {
            tells(CachyosWithoutFirmwareStep) == (has_kernel(&planned) || would_come)
        }
}

/// Whether the choices really contradict each other as the error says.
fn is_justified(error: &ChoiceError, choices: &Choices, catalogue: &[Entry]) -> bool {
    let entry = |id: &str| catalogue.iter().find(|entry| entry.id == id).unwrap();
    let (added, refused) = (&choices.added, &choices.refused);
    match error {
        ChoiceError::Unknown { .. } => false,
        ChoiceError::EssentialRefused { id } => {
            refused.contains(id) && entry(id).text("mode") == Some("essential")
        }
        ChoiceError::AddedAndRefused { id } => added.contains(id) && refused.contains(id),
        ChoiceError::PrerequisiteRefused {
            choice,
            prerequisite,
        } => added.contains(choice) && refused.contains(prerequisite),
        ChoiceError::Incompatible {
            choices: [one, other],
            conflict: [left, right],
        } => {
            // This place needs a kernel that the driver excludes.
            let mut both = [left.as_str(), right.as_str()].into_iter();
            let is_place = both.clone().any(|id| id == CACHYOS_DEFAULT)
                && both.any(|id| entry(id).comes_before_secure_boot());
            // This kernel needs the key that goes.
            let mut both = [left.as_str(), right.as_str()].into_iter();
            let is_key = both.clone().any(|id| [REMOVAL, EAC].contains(&id))
                && both.any(|id| entry(id).is_cachyos());
            let conflict = in_conflict(entry(left), entry(right)) || is_place || is_key;
            added.contains(one) && added.contains(other) && conflict
        }
    }
}

/// Which machines and choices are drawn: another number, or several, like `1-200`. Or a single
/// [`Case`], as a failure names it.
const SEEDS: &str = "PIXODROME_SEEDS";

/// Always the same machines, unless [`SEEDS`] asks for others. The command that tries many is in
/// docs/architecture.md.
#[test]
fn respects_every_rule_on_many_machines() {
    let Ok(asked) = std::env::var(SEEDS) else {
        return tell(&respects_every_rule(None, processors(), None), 1);
    };
    if let Some(case) = Case::read(&asked) {
        return tell(&respects_every_rule(case.seed, 1, Some(&case)), 1);
    }
    let (first, last) = asked.split_once('-').unwrap_or((&asked, &asked));
    let number = |text: &str| -> u64 {
        let expected = "a number, two like 1-200, or a case like 7:1934:3";
        text.parse().expect(expected)
    };
    let (first, last) = (number(first), number(last));
    if first == last {
        return tell(&respects_every_rule(Some(first), processors(), None), 1);
    }
    let next = AtomicU64::new(first);
    let failed = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..processors() {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed > last {
                        break;
                    }
                    let cases = respects_every_rule(Some(seed), 1, None);
                    failed.lock().unwrap().extend(cases);
                }
            });
        }
    });
    tell(&failed.into_inner().unwrap(), last + 1 - first);
}

/// Fails with the name of each case that failed, whose message is above.
fn tell(failed: &[Case], tried: u64) {
    let seeds: BTreeSet<_> = failed.iter().map(|case| case.seed).collect();
    let mut cases: Vec<_> = failed.iter().map(Case::to_string).collect();
    cases.sort();
    assert!(
        failed.is_empty(),
        "{} of {tried} seeds fail. To try a single case again, {SEEDS}=CASE, with one of these: {}",
        seeds.len(),
        cases.join(" ")
    );
}

/// One plan of a draw. Written `SEED:MACHINE:TURN`, or `usual:MACHINE:TURN` for the draw that is
/// always the same.
struct Case {
    seed: Option<u64>,
    machine: usize,
    /// Which of the choices that are tried on this machine.
    turn: usize,
}

impl Case {
    fn read(text: &str) -> Option<Self> {
        let parts: Vec<_> = text.split(':').collect();
        let [seed, machine, turn] = parts[..] else {
            return None;
        };
        let case = Self {
            seed: match seed {
                "usual" => None,
                seed => Some(seed.parse().ok()?),
            },
            machine: machine.parse().ok()?,
            turn: turn.parse().ok()?,
        };
        // Another one would try nothing, and succeed.
        (case.machine < MACHINES && case.turn < CHOICES).then_some(case)
    }
}

impl std::fmt::Display for Case {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self.seed {
            Some(seed) => write!(f, "{seed}")?,
            None => f.write_str("usual")?,
        }
        write!(f, ":{}:{}", self.machine, self.turn)
    }
}

#[test]
fn a_case_is_read_as_it_is_written() {
    for text in ["1023:1934:3", "usual:0:11"] {
        assert_eq!(Case::read(text).unwrap().to_string(), text);
    }
    for text in ["7", "1-200", "7:2000:0", "7:0:12", "7:0", "x:0:0"] {
        assert!(Case::read(text).is_none(), "{text}");
    }
}

fn processors() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// With 1,500, one draw in five misses a kernel compiled with GCC that comes after a key.
const MACHINES: usize = 2_000;
const CHOICES: usize = 12;
/// Of the messages of each thread, for one draw: when all is broken, a few are enough.
const TOLD: usize = 10;

/// What the machines showed, to know that they are varied enough.
#[derive(Default)]
struct Seen<'c> {
    failed: Vec<Case>,
    retained: BTreeSet<String>,
    excluded: BTreeSet<String>,
    replaced: BTreeSet<String>,
    perhaps_replaced: BTreeSet<String>,
    lifting: BTreeSet<(&'c str, &'static str)>,
    after_key: BTreeSet<String>,
    own_outcomes: BTreeSet<(String, &'static str)>,
    later_seen: BTreeSet<Option<bool>>,
    plans: usize,
    errors: BTreeMap<String, usize>,
    precautions_seen: BTreeMap<&'static str, usize>,
    tampered: BTreeMap<String, usize>,
}

impl Seen<'_> {
    fn add(&mut self, other: Self) {
        fn count<K: Ord>(all: &mut BTreeMap<K, usize>, more: BTreeMap<K, usize>) {
            for (key, times) in more {
                *all.entry(key).or_insert(0) += times;
            }
        }
        self.failed.extend(other.failed);
        self.retained.extend(other.retained);
        self.excluded.extend(other.excluded);
        self.replaced.extend(other.replaced);
        self.perhaps_replaced.extend(other.perhaps_replaced);
        self.lifting.extend(other.lifting);
        self.after_key.extend(other.after_key);
        self.own_outcomes.extend(other.own_outcomes);
        self.later_seen.extend(other.later_seen);
        self.plans += other.plans;
        count(&mut self.errors, other.errors);
        count(&mut self.precautions_seen, other.precautions_seen);
        count(&mut self.tampered, other.tampered);
    }
}

/// Shares the machines between this number of threads: the same ones, whatever the number. Returns
/// what failed. With `only`, tries nothing else.
fn respects_every_rule(seed: Option<u64>, threads: usize, only: Option<&Case>) -> Vec<Case> {
    let (catalogue, raw) = (catalogue(), raw_catalogue("modification"));
    let raw_leftovers = raw_catalogue("leftover");
    let mut seen = Seen::default();
    std::thread::scope(|scope| {
        let (catalogue, raw, raw_leftovers) = (&catalogue, &raw[..], &raw_leftovers[..]);
        let share = |rest| {
            let is_mine = move |machine, turn| {
                machine % threads == rest
                    && only.is_none_or(|case| (case.machine, case.turn) == (machine, turn))
            };
            move || try_machines(catalogue, raw, raw_leftovers, seed, is_mine)
        };
        let shares: Vec<_> = (0..threads).map(|rest| scope.spawn(share(rest))).collect();
        for share in shares {
            seen.add(
                share
                    .join()
                    .expect("a machine is not the simulated one: see above"),
            );
        }
    });
    let Seen {
        failed,
        retained,
        excluded,
        replaced,
        perhaps_replaced,
        lifting,
        after_key,
        own_outcomes,
        later_seen,
        plans,
        errors,
        precautions_seen,
        tampered,
    } = seen;

    // Other draws may miss a rare case, without breaking any rule.
    if seed.is_some() || only.is_some() || !failed.is_empty() {
        return failed;
    }
    // The machines and the choices are varied enough to mean something.
    let all: BTreeSet<_> = raw.iter().map(|entry| entry.id.clone()).collect();
    assert_eq!(retained, all, "never retained");
    let refusable = raw.iter().filter(|e| e.text("mode") != Some("essential"));
    let refusable: BTreeSet<_> = refusable.map(|entry| entry.id.clone()).collect();
    assert_eq!(excluded, refusable, "never excluded");
    let replaceable = raw_leftovers.iter().filter(|l| {
        l.text("replaced_by").is_some() || !l.list("replaced_on_request_by").is_empty()
    });
    let replaceable: BTreeSet<_> = replaceable.map(|entry| entry.id.clone()).collect();
    assert_eq!(replaced, replaceable, "never replaced");
    assert_eq!(perhaps_replaced, replaceable, "never perhaps replaced");
    // The drivers of each series, the kernels with what goes with them, and what comes after the
    // driver "Protected Games".
    let drivers = NVIDIA.iter().chain(&["cuda", "cuda-580xx"]);
    let kernels = [
        "kernel-cachyos-gcc",
        "kernel-cachyos-lts",
        "ksm",
        LOCAL_SIGNING,
    ];
    let kernels = CACHYOS.iter().chain(&kernels);
    let others = &[FEDORA, REMOVAL, EAC];
    let expected = drivers
        .chain(kernels)
        .chain(others)
        // DaVinci Resolve needs the driver, and its packages are of no use without it.
        .chain(&[
            "obs-virtual-camera",
            "davinci-resolve",
            "davinci-resolve-packages",
        ]);
    let expected = expected.map(|id| id.to_string());
    assert_eq!(after_key, expected.collect(), "never after a key");
    // The removal with each signed driver, and the refusals that forbid both.
    let signed = ["nvidia-signed", "nvidia-signed-580xx"];
    let expected = signed
        .iter()
        .flat_map(|id| ["retained", "refused"].map(|end| (*id, end)));
    let expected = expected.chain([("none", "retained")]);
    assert_eq!(lifting, expected.collect(), "never lifted or never refused");
    for leftover in raw_leftovers
        .iter()
        .filter(|l| l.text("commands").is_some())
    {
        let depends = !leftover.list("when_none").is_empty();
        let kinds = ["run", "refused", "ruled out", "undetermined"];
        for kind in &kinds[..if depends { 4 } else { 2 }] {
            let seen = own_outcomes.contains(&(leftover.id.clone(), *kind));
            assert!(seen, "{} never {kind}", leftover.id);
        }
    }
    assert!(plans > MACHINES * CHOICES / 2, "only {plans} plans");
    assert_eq!(later_seen.len(), 2);
    // Every objection and lists still right.
    assert_eq!(precautions_seen.len(), 8, "{precautions_seen:?}");
    println!("{precautions_seen:?}");
    assert_eq!(tampered.len(), 17, "{tampered:?}");
    assert_eq!(errors.len(), 4, "{errors:?}");
    failed
}

/// Draws every machine and its choices, and tries those whose numbers are of this share.
fn try_machines<'c>(
    catalogue: &'c Catalogue,
    raw: &'c [Entry],
    raw_leftovers: &'c [Entry],
    seed: Option<u64>,
    is_mine: impl Fn(usize, usize) -> bool,
) -> Seen<'c> {
    let mut random = Random::new(0x5049_4286_4dfb_4f4d, seed);
    // Apart, so that the machines and the choices stay the same.
    let mut tamperings = Random::new(0x4845_4c50_4552, seed);
    let others: Vec<_> = raw.iter().chain(raw_leftovers).collect();
    let mut seen = Seen::default();
    let Seen {
        failed,
        retained,
        excluded,
        replaced,
        perhaps_replaced,
        lifting,
        after_key,
        own_outcomes,
        later_seen,
        plans,
        errors,
        precautions_seen,
        tampered,
    } = &mut seen;

    for number in 0..MACHINES {
        let simulated = simulate(&mut random, raw, raw_leftovers);
        let drawn: [Choices; CHOICES] = std::array::from_fn(|turn| match turn {
            0 => Choices::default(),
            _ => choose(&mut random, raw, raw_leftovers),
        });
        // Its own draws for each plan: how many one needs depends on it, and a case is tried alone.
        let tamperings: [_; CHOICES] =
            std::array::from_fn(|_| Random::new(0x4845_4c50_4552, Some(tamperings.next())));
        if !(0..CHOICES).any(|turn| is_mine(number, turn)) {
            continue;
        }
        let analysis = analysis(&simulated.machine, catalogue);
        // The root helper checks the states itself.
        let without_states = analyse(&simulated.machine).unwrap();
        for detection in Detection::ALL {
            let name = name_of(detection);
            let expected = match simulated.facts[name.as_str()] {
                Some(true) => Answer::Yes,
                Some(false) => Answer::No,
                None => Answer::Undetermined,
            };
            assert_eq!(analysis.detection(detection), expected, "{name:?}");
        }
        // The same machine, if the user had changed Secure Boot in the firmware.
        let facts = |name| simulated.facts[name];
        let can_change =
            facts("setup-mode") == Some(false) && facts("secure-boot-available") == Some(true);
        let toggled = can_change
            .then(|| facts("secure-boot"))
            .flatten()
            .map(|on| {
                let list = match simulated.done.contains(MOK) {
                    true => enrolled_local_key(),
                    false => unknown_mok(),
                };
                let enrolled = (facts("unknown-mok") == Some(true)).then_some(&list[..]);
                let machine = simulated.machine.copy().secure_boot(!on, enrolled);
                let machine = match facts("personal-key") {
                    Some(true) => machine.personal_key(),
                    _ => machine,
                };
                // What is said of Secure Boot before it is on cannot count on this answer.
                let machine = match on {
                    true => machine,
                    false => machine.command(DRIVER_SIGNATURE_CHECK, 126, ""),
                };
                self::analysis(&machine, catalogue)
            });
        for (turn, (choices, mut tampering)) in drawn.into_iter().zip(tamperings).enumerate() {
            if !is_mine(number, turn) {
                continue;
            }
            // A rule that breaks here does not hide the next ones.
            let tried = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let case = || format!("machine {number}: {:?}\n{choices:?}", simulated.facts);
                let plan = compute_plan(catalogue, &analysis, &choices);
                let choices = about_this_computer(choices.clone(), raw, &simulated);
                let plan = match plan {
                    Ok(plan) => plan,
                    Err(error) => {
                        assert!(is_justified(&error, &choices, raw), "{error:?}\n{}", case());
                        if let ChoiceError::PrerequisiteRefused {
                            choice,
                            prerequisite,
                        } = &error
                            && prerequisite == REMOVAL
                        {
                            let choice = raw.iter().find(|entry| entry.id == *choice).unwrap();
                            assert!(!lifted(choice, raw, &simulated).is_empty(), "{}", case());
                            lifting.insert((choice.id.as_str(), "refused"));
                        }
                        let kind = format!("{error:?}");
                        let kind = kind.split(' ').next().unwrap().to_owned();
                        *errors.entry(kind).or_insert(0) += 1;
                        return;
                    }
                };
                // Refusals alone never bring a member of a group. One that is there may stay.
                let without_refusals = Choices {
                    added: choices.added.clone(),
                    refused: Vec::new(),
                };
                if let Ok(before) = compute_plan(catalogue, &analysis, &without_refusals) {
                    let exclusive = |plan: &Plan| -> Vec<_> {
                        let retained = plan.retained.iter().map(|r| r.modification.id.clone());
                        let mut planned = Vec::from_iter(retained);
                        planned.extend(after_the_local_key(plan));
                        planned.retain(|id| {
                            let mut raw = raw.iter();
                            raw.any(|e| e.id == *id && e.text("choice").is_some())
                        });
                        planned
                    };
                    let (before, after) = (exclusive(&before), exclusive(&plan));
                    let is_new = |id: &String| !simulated.applied.contains(id);
                    let brought = after.iter().any(|id| !before.contains(id) && is_new(id));
                    assert!(!brought, "{before:?} then {after:?}\n{}", case());
                }
                let wrong = violations(&plan, raw, &simulated, &choices);
                let to_run = plan.ids_to_run();
                let there = (
                    &simulated.applied,
                    &simulated.unknown,
                    to_run,
                    &plan.warnings,
                );
                let signatures = (
                    simulated.driver_accepted,
                    simulated.signature_accepted,
                    simulated.kernel_in_use_accepted,
                    simulated.former_key_signs_kernels,
                );
                assert!(
                    wrong.is_empty(),
                    "{wrong:#?}\n{there:?}\n{signatures:?}\n{}",
                    case()
                );
                // The EAC entry is only promised if nothing else than the unknown key keeps it out.
                let mut warnings = plan.warnings.iter();
                let is_later = |w: &&Warning| matches!(w, Warning::EacEntryLater { .. });
                if warnings.any(|w| is_later(&w)) {
                    let mut needed = vec!["secure-boot", "unknown-mok"];
                    let entry = raw.iter().find(|entry| entry.id == EAC).unwrap();
                    needed.extend(entry.list("when"));
                    let is_true = |name: &&str| simulated.facts[*name] == Some(true);
                    assert!(needed.iter().all(is_true), "{}", case());
                    assert!(plan.retained.iter().any(|r| r.modification.id == REMOVAL));
                    assert!(!choices.refused.iter().any(|id| id == EAC), "{}", case());
                    later_seen.insert(simulated.facts["setup-mode"]);
                }
                // The root helper accepts every plan, and nothing that breaks a rule.
                let review = |list: &[String]| {
                    let list: Vec<_> = list.iter().map(String::as_str).collect();
                    let run = |script: &str, limit| simulated.machine.run(script, limit);
                    objections(&list, catalogue, &without_states, &run, &run)
                };
                // Only root can see that the unknown key is not the local one: nothing removes it then,
                // nor asks for the key of a driver that its removal leads to.
                let is_another_key = simulated.facts["unknown-mok"] == Some(true)
                    && !simulated.known_to_root.contains(MOK)
                    && !simulated.unknown.contains(MOK);
                let accepts = |list: &[String]| {
                    let refused = review(list);
                    if is_another_key && breaks_the_decision(list, raw, &simulated) {
                        assert!(!refused.is_empty(), "{list:?}\n{}", case());
                    } else {
                        assert_eq!(refused, [], "{list:?}\n{}", case());
                    }
                };
                // If no card can be read, how much it refuses does not matter.
                let is_unreadable = simulated.facts["gpu-nvidia-current"].is_none();
                // So does it accept what comes before Secure Boot, where the user is asked.
                let is = |detection| analysis.detection(detection);
                let is_off = is(Detection::SecureBootAvailable) == Answer::Yes
                    && is(Detection::SecureBoot) == Answer::No
                    && is(Detection::SetupMode) == Answer::No;
                if is_off && let Ok(first) = precautions(catalogue, &analysis, &choices, &plan) {
                    let ids = first.plan.ids_to_run();
                    let list: Vec<_> = ids.iter().map(|id| id.to_string()).collect();
                    accepts(&list);
                    let refused = not_accepted(&ids, raw, &simulated);
                    assert_eq!(refused, None, "after {ids:?}\n{}", case());
                    let protected = ids.iter().any(|id| id.starts_with("nvidia-signed"));
                    if protected {
                        *precautions_seen.entry("driver").or_insert(0) += 1;
                    }
                    if is(Detection::PersonalKey) == Answer::Yes {
                        let performance = simulated.applied.contains("nvidia-driver");
                        let stays = performance && !protected;
                        let seen = if stays {
                            "signed driver"
                        } else {
                            "personal key"
                        };
                        *precautions_seen.entry(seen).or_insert(0) += 1;
                    }
                    let key = if ids.is_empty() { "ready" } else { "first" };
                    *precautions_seen.entry(key).or_insert(0) += 1;
                }
                // What is said before the plan is what it does, and what it would do if the
                // user had changed Secure Boot.
                if let Some(part) = &plan.secure_boot
                    && let Some(is_on) = simulated.facts["secure-boot"]
                {
                    let side = |is_on| if is_on { &part.on } else { &part.off };
                    let mut asking = choices.clone();
                    asking.added.push(variant(&simulated));
                    let told = |is_on, plan, analysis| {
                        let asked = compute_plan(catalogue, analysis, &asking).ok();
                        let (side, asked) = (side(is_on), asked.as_ref());
                        is_told(side, is_on, plan, asked, raw, &simulated)
                    };
                    assert!(
                        told(is_on, &plan, &analysis),
                        "{:?}\n{}",
                        side(is_on),
                        case()
                    );
                    // Turning it on through Pixodrome may change the driver first, or be
                    // refused: only what stays is compared.
                    let stays = is_on
                        || precautions(catalogue, &analysis, &Choices::default(), &plan).is_ok_and(
                            |first| {
                                let ids = first.plan.ids_to_run();
                                !ids.iter().any(|id| id.starts_with("nvidia-signed"))
                            },
                        );
                    if let Some(other) = &toggled
                        && stays
                        && let Ok(plan) = compute_plan(catalogue, other, &choices)
                    {
                        assert!(told(!is_on, &plan, other), "{:?}\n{}", side(!is_on), case());
                        *precautions_seen.entry("other state").or_insert(0) += 1;
                    }
                }
                let has = |kind: fn(&Warning) -> bool| plan.warnings.iter().any(kind);
                let in_setup_mode = simulated.facts["setup-mode"] == Some(true);
                if in_setup_mode {
                    // When, is checked with the other rules.
                    let seen = match has(|w| matches!(w, Warning::TurnSecureBootBackOn { .. })) {
                        true => "factory keys",
                        false => "factory keys later",
                    };
                    *precautions_seen.entry(seen).or_insert(0) += 1;
                }
                let mut list: Vec<_> = plan.ids_to_run().iter().map(|id| id.to_string()).collect();
                accepts(&list);
                let mut lists = Vec::new();
                // Too rare by chance: the local key, then each driver; or a driver alone, whose key
                // Secure Boot may not have.
                if list.iter().any(|id| id == MOK) || simulated.facts["secure-boot"] == Some(true) {
                    let drivers = raw.iter().filter(|e| e.text("choice") == Some("nvidia"));
                    lists
                        .extend(drivers.map(|e| [&list[..], std::slice::from_ref(&e.id)].concat()));
                }
                // So is what conflicts with a modification that is there.
                let there = |id: &&str| simulated.applied.contains(*id);
                let conflicting = raw.iter().filter(|e| e.list("conflicts").iter().any(there));
                lists
                    .extend(conflicting.map(|e| [&list[..], std::slice::from_ref(&e.id)].concat()));
                tamper(&mut tampering, &mut list, &others);
                lists.push(list);
                for list in lists {
                    let found = review(&list);
                    let right = is_acceptable(&list, raw, raw_leftovers, &simulated)
                        && !breaks_the_decision(&list, raw, &simulated);
                    let is_right = found.is_empty() == right || !found.is_empty() && is_unreadable;
                    assert!(is_right, "{right} {found:?}\n{list:?}\n{}", case());
                    if right {
                        *tampered.entry("accepted".to_owned()).or_insert(0) += 1;
                    }
                    for objection in found {
                        let code = format!("{objection:?}");
                        let code = code.split(' ').next().unwrap().to_owned();
                        *tampered.entry(code).or_insert(0) += 1;
                    }
                }
                assert_eq!(plan.leftovers.len(), simulated.leftovers.len());
                for (planned, (id, undetermined)) in plan.leftovers.iter().zip(&simulated.leftovers)
                {
                    assert_eq!(planned.leftover.id, *id, "{}", case());
                    let drivers = raw.iter().filter(|e| e.text("choice") == Some("nvidia"));
                    let suited = drivers.filter(|driver| {
                        suits(driver, &simulated) || !lifted(driver, raw, &simulated).is_empty()
                    });
                    let suited: Vec<_> = suited.map(|driver| driver.id.clone()).collect();
                    let entry = raw_leftovers.iter().find(|entry| entry.id == *id).unwrap();
                    let replacement = entry.text("replaced_by");
                    let on_request = simulated.replacement_on_request(&plan, id);
                    let is_retained =
                        |by: &str| plan.retained.iter().any(|r| r.modification.id == by);
                    // The commands that would meet it, made to replace it or not.
                    let to_run = |by: &str| is_retained(by) && !simulated.done.contains(by);
                    let replacing = replacement.or(on_request).filter(|by| to_run(by));
                    let right = match &planned.outcome {
                        // Every driver of the catalogue can replace the one of RPM Fusion.
                        LeftoverOutcome::Uncertain { .. } => false,
                        LeftoverOutcome::ReplacedIfPresent { by, reason } => {
                            perhaps_replaced.insert(id.clone());
                            replacing == Some(by.as_str()) && Some(reason) == undetermined.as_ref()
                        }
                        LeftoverOutcome::LeftInPlace(LeftInPlaceReason::Undetermined(reason)) => {
                            replacing.is_none() && Some(reason) == undetermined.as_ref()
                        }
                        _ if undetermined.is_some() => false,
                        LeftoverOutcome::Replaced { by } => {
                            replaced.insert(id.clone());
                            replacing == Some(by.as_str())
                        }
                        LeftoverOutcome::LeftInPlace(_) if replacing.is_some() => false,
                        outcome if entry.text("commands").is_some() => {
                            let having = |answer| -> Vec<&str> {
                                let mut names = entry.list("when_none");
                                names.retain(|name| simulated.facts[name] == answer);
                                names
                            };
                            let (present, open) = (having(Some(true)), having(None));
                            let names = |detections: &[Detection]| -> Vec<_> {
                                detections.iter().map(|d| name_of(*d)).collect()
                            };
                            let refused = choices.refused.contains(id);
                            let free = !refused && present.is_empty() && open.is_empty();
                            assert_eq!(planned.to_run(), free, "{id}\n{}", case());
                            let (kind, right) = match outcome {
                                LeftoverOutcome::OwnAction { kind, absent } => {
                                    let expected = match kind {
                                        ActionKind::Replace => "replace",
                                        ActionKind::Remove => "remove",
                                    };
                                    let same = entry.text("action") == Some(expected);
                                    let all = names(absent) == entry.list("when_none");
                                    ("run", free && same && all)
                                }
                                LeftoverOutcome::LeftInPlace(reason) => match reason {
                                    LeftInPlaceReason::Refused => ("refused", refused),
                                    LeftInPlaceReason::RuledOut { detections } => (
                                        "ruled out",
                                        !present.is_empty() && names(detections) == present,
                                    ),
                                    LeftInPlaceReason::UndeterminedDetections { detections } => (
                                        "undetermined",
                                        present.is_empty()
                                            && !open.is_empty()
                                            && names(detections) == open,
                                    ),
                                    _ => ("other", false),
                                },
                                LeftoverOutcome::Replaced { .. }
                                | LeftoverOutcome::ReplacedIfPresent { .. }
                                | LeftoverOutcome::Uncertain { .. } => ("other", false),
                            };
                            own_outcomes.insert((id.clone(), kind));
                            right
                        }
                        LeftoverOutcome::OwnAction { .. } => false,
                        LeftoverOutcome::LeftInPlace(reason) => match reason {
                            LeftInPlaceReason::Refused
                            | LeftInPlaceReason::DriverModuleMissing
                            | LeftInPlaceReason::RuledOut { .. }
                            | LeftInPlaceReason::UndeterminedDetections { .. } => false,
                            LeftInPlaceReason::Undetermined(_) => false,
                            LeftInPlaceReason::ReplacementDone { by } => {
                                (replacement == Some(by.as_str())
                                    || on_request == Some(by.as_str()))
                                    && is_retained(by)
                                    && simulated.done.contains(by)
                            }
                            LeftInPlaceReason::ReplacementExcluded { by, reason } => {
                                let mut excluded = plan.excluded.iter();
                                let excluded = excluded.find(|e| e.modification.id == *by);
                                let waits =
                                    matches!(reason, ExcludedReason::AwaitingLocalKey { .. });
                                (replacement == Some(by.as_str())
                                    || waits
                                        && entry
                                            .list("replaced_on_request_by")
                                            .contains(&by.as_str()))
                                    && excluded.is_some_and(|e| e.reason == *reason)
                            }
                            LeftInPlaceReason::OnlyReported => {
                                replacement.is_none()
                                    && on_request.is_none()
                                    && entry.text("keeps_whole").is_none()
                                    && (id != RPM_FUSION || suited.is_empty())
                            }
                            LeftInPlaceReason::KeepsRepositoryWhole { repository } => {
                                entry.text("keeps_whole") == Some(repository.as_str())
                                    && (is_retained("multimedia-codecs")
                                        || simulated.done.contains("multimedia-codecs"))
                            }
                            LeftInPlaceReason::PerhapsFiltered { repository, by } => {
                                entry.text("keeps_whole") == Some(repository.as_str())
                                    && by == "multimedia-codecs"
                                    && !is_retained(by)
                                    && !simulated.done.contains(by)
                            }
                            LeftInPlaceReason::OnlyOnRequest { candidates } => {
                                // Software suits every computer.
                                let expected = match id == RPM_FUSION {
                                    true => suited.iter().map(String::as_str).collect(),
                                    false => entry.list("replaced_on_request_by"),
                                };
                                !candidates.is_empty()
                                    && *candidates == expected
                                    && on_request.is_none()
                            }
                        },
                    };
                    assert!(right, "{id}: {:?}\n{}", planned.outcome, case());
                }
                if plan.retained.iter().any(|r| r.modification.id == REMOVAL) {
                    let retained = plan.retained.iter().map(|r| r.modification);
                    let mut drivers = retained.filter(|m| m.choice.as_deref() == Some("nvidia"));
                    // With another card, the removal comes without a driver.
                    let driver = drivers.next().map_or("none", |driver| &driver.id);
                    lifting.insert((driver, "retained"));
                    assert_eq!(simulated.facts["unknown-mok"], Some(true), "{}", case());
                }
                *plans += 1;
                after_key.extend(after_the_local_key(&plan));
                retained.extend(plan.retained.iter().map(|r| r.modification.id.clone()));
                excluded.extend(plan.excluded.iter().map(|e| e.modification.id.clone()));
            }));
            if tried.is_err() {
                let machine = number;
                let case = Case {
                    seed,
                    machine,
                    turn,
                };
                eprintln!("This was the case {case}\n");
                failed.push(case);
                if failed.len() == TOLD {
                    return seen;
                }
            }
        }
    }
    seen
}

#[test]
fn reports_the_leftovers_and_nothing_on_a_new_machine() {
    let catalogue = catalogue();
    let new = machine(RADEON_RX_7900, V3_FLAGS, false);
    assert!(plan_with(&catalogue, &new, &[], &[]).leftovers.is_empty());

    let prepared = with_leftovers(new, &catalogue);
    let plan = plan_with(&catalogue, &prepared, &[], &[]);
    let found: Vec<_> = plan
        .leftovers
        .iter()
        .map(|planned| (planned.leftover.id.as_str(), &planned.outcome))
        .collect();
    let replaced = |by: &str| LeftoverOutcome::Replaced { by: by.into() };
    let reported = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::OnlyReported);
    let repository = "RPM Fusion free".into();
    let whole = LeftInPlaceReason::KeepsRepositoryWhole { repository };
    let whole = LeftoverOutcome::LeftInPlace(whole);
    let own = |kind, absent: &[Detection]| {
        let absent = absent.to_vec();
        LeftoverOutcome::OwnAction { kind, absent }
    };
    let without_intel = own(ActionKind::Remove, &[Detection::GpuIntel]);
    let candidates = vec!["obs-studio".into()];
    let on_request = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::OnlyOnRequest { candidates });
    assert_eq!(
        found,
        [
            ("lact-libadwaita", &replaced("lact")),
            ("mesa-freeworld", &replaced("amd-codecs")),
            (OTHER_CACHYOS, &reported),
            (FORMER_PERSONAL_KEY, &reported),
            ("obs-studio-package", &on_request),
            ("obs-studio-fedora-flatpak", &on_request),
            ("obs-studio-user", &reported),
            ("davinci-resolve-official", &reported),
            ("kernel-cachyos-headers", &own(ActionKind::Replace, &[])),
            ("intel-media-driver", &without_intel),
            ("libva-intel-driver", &without_intel),
            (RPM_FUSION, &reported),
            ("rpmfusion-free-packages", &whole),
            ("epic-games-flathub", &reported),
            ("system-wide-extensions", &reported),
            ("font-downloader", &reported),
            ("davinci-helper", &reported),
            ("unace", &reported),
            ("lha", &reported),
            ("extra-firmware", &reported),
        ]
    );
    // The leftovers change nothing else, except the driver of RPM Fusion, and what counts as installed:
    // what comes with OBS Studio or DaVinci Resolve is then proposed.
    let without_driver = with_rpm_fusion_answer(&catalogue, prepared, 1);
    let plan = plan_with(&catalogue, &without_driver, &[], &[]);
    assert_eq!(plan.leftovers.len(), found.len() - 1);
    let ids = |plan: &Plan| -> Vec<String> {
        let retained = plan.retained.iter().map(|r| r.modification.id.clone());
        let excluded = plan.excluded.iter().map(|e| e.modification.id.clone());
        retained.chain(excluded).collect()
    };
    let leftovers = catalogue.leftovers.iter();
    let counted = leftovers.filter(|l| matches!(l.disposition, Disposition::CountsAs(_)));
    let new = counted.fold(machine(RADEON_RX_7900, V3_FLAGS, false), |new, own| {
        new.command(own.check.trim(), 0, "")
    });
    assert_eq!(ids(&plan), ids(&plan_with(&catalogue, &new, &[], &[])));
}

/// This machine with every leftover of the catalogue.
fn with_leftovers(machine: FakeMachine, catalogue: &Catalogue) -> FakeMachine {
    let leftovers = catalogue.leftovers.iter();
    leftovers.fold(machine, |machine, leftover| {
        machine.command(leftover.check.trim(), 0, "")
    })
}

fn outcome<'p>(plan: &'p Plan, id: &str) -> &'p LeftoverOutcome {
    let mut leftovers = plan.leftovers.iter();
    &leftovers.find(|l| l.leftover.id == id).unwrap().outcome
}

#[test]
fn replaces_lact_and_mesa_unless_their_replacement_is_left_out() {
    let catalogue = catalogue();
    let left = |by: &str, reason| {
        let by = by.into();
        LeftoverOutcome::LeftInPlace(LeftInPlaceReason::ReplacementExcluded { by, reason })
    };

    let amd = with_leftovers(machine(RADEON_RX_7900, V3_FLAGS, false), &catalogue);
    let plan = plan_with(&catalogue, &amd, &[], &["lact"]);
    assert_eq!(
        *outcome(&plan, "lact-libadwaita"),
        left("lact", ExcludedReason::Refused)
    );
    let replaced = LeftoverOutcome::Replaced {
        by: "amd-codecs".into(),
    };
    assert_eq!(*outcome(&plan, "mesa-freeworld"), replaced);

    let nvidia = with_leftovers(machine(RTX_5090, V3_FLAGS, false), &catalogue);
    let plan = plan_with(&catalogue, &nvidia, &[], &[]);
    let detections = vec![Detection::GpuAmd];
    assert_eq!(
        *outcome(&plan, "mesa-freeworld"),
        left("amd-codecs", ExcludedReason::NotDetected { detections })
    );
    let replaced = LeftoverOutcome::Replaced { by: "lact".into() };
    assert_eq!(*outcome(&plan, "lact-libadwaita"), replaced);
}

/// Root does not see it: Pixodrome neither replaces it nor puts a second one next to it.
#[test]
fn the_obs_studio_of_the_user_alone_counts_as_installed() {
    let catalogue = catalogue();
    let mut leftovers = catalogue.leftovers.iter();
    let own = leftovers.find(|l| l.id == "obs-studio-user").unwrap();
    let there = machine(RADEON_RX_7900, V3_FLAGS, false).command(&own.check, 0, "");
    let plan = plan_with(&catalogue, &there, &["obs-studio"], &[]);
    assert!(!plan.ids_to_run().contains(&"obs-studio"));
    let reported = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::OnlyReported);
    assert_eq!(*outcome(&plan, "obs-studio-user"), reported);
}

/// The user does not have to know where it comes from. `tests/obs-studio.sh` tries the commands.
#[test]
fn each_obs_studio_of_fedora_is_uninstalled_like_that_of_flathub() {
    let catalogue = catalogue();
    let mut software = catalogue.modifications.iter();
    let obs = software.find(|m| m.id == "obs-studio").unwrap();
    let uninstall = obs.uninstall.as_ref().unwrap();
    for (form, settings) in [
        (
            "obs-studio-package",
            "~/.config/obs-studio. They stay, but the one of Flathub, that Pixodrome installs, does \
             not read them.",
        ),
        (
            "obs-studio-fedora-flatpak",
            "~/.var/app/com.obsproject.Studio. They stay, and the one of Flathub, that Pixodrome \
             installs, uses them.",
        ),
    ] {
        let mut leftovers = catalogue.leftovers.iter();
        let form = leftovers.find(|leftover| leftover.id == form).unwrap();
        let there = |code| {
            let machine = FakeMachine::fedora("45", "GNOME").other_commands(1);
            let last = form.check.trim().lines().last().unwrap().to_owned();
            machine.command(&form.check, code, "").command(&last, 0, "")
        };
        let objections = |machine: &FakeMachine| {
            let run = |script: &str, limit| machine.run(script, limit);
            uninstall_objections(&["obs-studio"], &catalogue, &run)
        };
        assert_eq!(objections(&there(0)), [], "{}", form.id);
        let notices = notices_here(&uninstall.notices, &there(0));
        assert_eq!(notices.len(), 1, "{notices:?}");
        assert!(notices[0].ends_with(settings), "{notices:?}");
        // Nothing tells where it comes from.
        assert!(matches!(
            objections(&there(126))[..],
            [Objection::InstalledUndetermined { .. }]
        ));
        let open = there(0).command("pgrep -x obs", 0, "");
        let id = "obs-studio".to_owned();
        assert_eq!(objections(&open), [Objection::SoftwareOpen { id }]);
    }
}

/// The report never says that it left: `pixodrome-camera remove` leaves it for another package.
#[test]
fn the_uninstallation_of_obs_studio_says_when_its_virtual_camera_stays() {
    let catalogue = catalogue();
    let mut software = catalogue.modifications.iter();
    let obs = software.find(|m| m.id == "obs-studio").unwrap();
    let needed = "/usr/libexec/pixodrome/pixodrome-camera needed";
    for (code, says) in [
        (
            0,
            &["The virtual camera stays on this computer: another package needs it."][..],
        ),
        (1, &[]),
    ] {
        let machine = FakeMachine::fedora("45", "GNOME").other_commands(1);
        let machine = machine.command(needed, code, "");
        let notices = notices_here(&obs.uninstall.as_ref().unwrap().notices, &machine);
        assert_eq!(notices, says);
    }
}

/// The user sees it in the menu: it is never said to be not installed.
#[test]
fn an_uninstallation_says_how_the_obs_studio_of_the_user_alone_leaves() {
    let catalogue = catalogue();
    let mut leftovers = catalogue.leftovers.iter();
    let form = leftovers.find(|l| l.id == "obs-studio-user").unwrap();
    let there = FakeMachine::fedora("45", "GNOME")
        .other_commands(1)
        .command(&form.check, 0, "");
    let run = |script: &str, limit| there.run(script, limit);
    let another = Objection::AnotherForm {
        id: "obs-studio".into(),
        leftover: form.id.clone(),
        title: form.title.clone(),
        removed_with: "flatpak uninstall --user com.obsproject.Studio".into(),
    };
    let objections = uninstall_objections(&["obs-studio"], &catalogue, &run);
    assert_eq!(objections, [another]);
}

/// The one of Flathub does not read the settings of the packages, and uses those of the other Flatpak.
#[test]
fn replaces_the_obs_studio_of_fedora_only_on_request() {
    let catalogue = catalogue();
    let from = |repository: &str| {
        format!("/usr/libexec/pixodrome/pixodrome-flatpak-from {repository} com.obsproject.Studio")
    };
    let package = "rpm -q rpm || exit 126\nrpm -q obs-studio";
    let flatpak = format!("command -v flatpak || exit 1\n{}", from("fedora"));
    for (id, check, settings) in [
        (
            "obs-studio-package",
            package,
            "~/.config/obs-studio, but the one of Flathub does not read them",
        ),
        (
            "obs-studio-fedora-flatpak",
            &*flatpak,
            "~/.var/app/com.obsproject.Studio, and the one of Flathub uses them",
        ),
    ] {
        let there = machine(RADEON_RX_7900, V3_FLAGS, false).command(check, 0, "");
        let plan = plan_with(&catalogue, &there, &[], &[]);
        assert!(!plan.ids_to_run().contains(&"obs-studio"));
        let excluded = plan
            .excluded
            .iter()
            .find(|e| e.modification.id == "obs-studio");
        let leftover = id.to_owned();
        assert_eq!(
            excluded.unwrap().reason,
            ExcludedReason::LeftoverInPlace { leftover }
        );
        let candidates = vec!["obs-studio".into()];
        let reason = LeftInPlaceReason::OnlyOnRequest { candidates };
        assert_eq!(*outcome(&plan, id), LeftoverOutcome::LeftInPlace(reason));

        let plan = plan_with(&catalogue, &there, &["obs-studio"], &[]);
        let by = "obs-studio".into();
        assert_eq!(*outcome(&plan, id), LeftoverOutcome::Replaced { by });
        assert_eq!(plan.leftovers.len(), 1);
        let explanation = &plan.leftovers[0].leftover.explanation;
        assert!(explanation.contains("quit this one first: it leaves with its plugins"));
        assert!(explanation.contains(settings), "{explanation}");
    }
    // Flatpak cannot tell where it comes from.
    let flathub = format!(
        "command -v flatpak > /dev/null || exit 1\n{}",
        from("flathub")
    );
    let unknown = machine(RADEON_RX_7900, V3_FLAGS, false)
        .command(&flatpak, 126, "")
        .command(&flathub, 126, "");
    let plan = plan_with(&catalogue, &unknown, &[], &[]);
    let reason = UndeterminedReason::CheckNotRun;
    assert_eq!(
        *outcome(&plan, "obs-studio-fedora-flatpak"),
        LeftoverOutcome::LeftInPlace(LeftInPlaceReason::Undetermined(reason.clone()))
    );
    let excluded = plan
        .excluded
        .iter()
        .find(|e| e.modification.id == "obs-studio");
    assert_eq!(
        excluded.unwrap().state,
        Some(State::Undetermined { reason })
    );
}

#[test]
fn removes_the_intel_drivers_only_without_any_intel_card() {
    let catalogue = catalogue();
    let drivers = ["intel-media-driver", "libva-intel-driver"];
    let cards = |devices: &[(&str, &str, &str)]| {
        let machine = machine(RADEON_RX_7900, V3_FLAGS, false).pci(devices);
        with_leftovers(machine, &catalogue)
    };
    let amd = ("0x1002", RADEON_RX_7900, "0x030000");
    let removed = LeftoverOutcome::OwnAction {
        kind: ActionKind::Remove,
        absent: vec![Detection::GpuIntel],
    };
    let detections = vec![Detection::GpuIntel];
    let used = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::RuledOut {
        detections: detections.clone(),
    });
    let unknown =
        LeftoverOutcome::LeftInPlace(LeftInPlaceReason::UndeterminedDetections { detections });
    let hidden = cards(&[amd]).unreadable_dir("/sys/bus/pci/devices", ErrorKind::PermissionDenied);
    for (name, machine, expected) in [
        ("AMD", cards(&[amd]), &removed),
        // Haswell, that the recent driver does not support.
        (
            "old Intel",
            cards(&[("0x8086", "0x0412", "0x030000")]),
            &used,
        ),
        (
            "Intel and AMD",
            cards(&[("0x8086", "0x9a49", "0x030000"), amd]),
            &used,
        ),
        ("hidden cards", hidden, &unknown),
    ] {
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        for driver in drivers {
            assert_eq!(outcome(&plan, driver), expected, "{driver}, {name}");
        }
    }
    let plan = plan_with(&catalogue, &cards(&[amd]), &[], &["intel-media-driver"]);
    let refused = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::Refused);
    assert_eq!(*outcome(&plan, "intel-media-driver"), refused);
    assert_eq!(*outcome(&plan, "libva-intel-driver"), removed);
}

/// Only its own kernel has its module. Until this kernel starts, nothing repairs the driver, and what
/// the user asked for is not said to be impossible.
#[test]
fn the_signed_driver_is_there_while_another_kernel_is_in_use() {
    let catalogue = catalogue();
    for (card, signed) in [
        (RTX_5090, "nvidia-signed"),
        (GTX_1070, "nvidia-signed-580xx"),
    ] {
        let there = machine(card, V3_FLAGS, true)
            .secure_boot(true, Some(&enrolled_local_key()))
            .local_key()
            .command(&check_of(&catalogue, signed), 0, "")
            .command(&check_of(&catalogue, MOK), 0, "")
            .command(DRIVER_MODULE_CHECK, 1, "")
            .command(DRIVER_MODULE_KERNELS, 0, "7.3.0-1.fc44.x86_64\n");
        let there = with_signed_key(&catalogue, there, true);
        let plan = plan_with(&catalogue, &there, &[signed], &[]);
        assert_eq!(decided(&plan), [SIGNED_KEY, signed]);
        assert_eq!(*retained_reason(&plan, signed), RetainedReason::Chosen);
        assert_eq!(plan.ids_to_run(), [""; 0]);
        let is_missing = |w: &Warning| matches!(w, Warning::DriverModuleMissing { .. });
        assert!(plan.warnings.iter().any(is_missing));
    }
}
