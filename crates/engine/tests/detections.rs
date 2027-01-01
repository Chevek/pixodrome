//! What the engine finds out about the machine, on simulated machines.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Answer, Brand, Choices, Detection, ExcludedReason, FORMER_LOCAL_KEY, LOCAL_KEY, LocalKey,
    NO_LOCAL_KEY, analyse, compute_plan, known_local_key, load_catalogue,
};

fn answer(machine: &FakeMachine, detection: Detection) -> Answer {
    analyse(machine).unwrap().detection(detection)
}

fn fedora() -> FakeMachine {
    FakeMachine::fedora("45", "GNOME")
}

/// Core 2 Duo of 2006: x86-64 without any later level.
const V1_FLAGS: &str = "fpu vme de pse tsc msr pae mce cx8 apic sep mtrr pge mca cmov pat pse36 \
    clflush dts acpi mmx fxsr sse sse2 ss ht tm pbe syscall nx lm constant_tsc pni dtes64 monitor \
    ds_cpl vmx est tm2 ssse3 cx16 xtpr pdcm lahf_lm";

/// Ivy Bridge of 2012: v2, with a part of v3.
const V2_FLAGS: &str = "fpu vme de pse tsc msr pae mce cx8 apic sep mtrr pge mca cmov pat pse36 \
    clflush mmx fxsr sse sse2 ht syscall nx rdtscp lm constant_tsc pni pclmulqdq ssse3 cx16 \
    sse4_1 sse4_2 popcnt aes xsave avx f16c rdrand lahf_lm fsgsbase smep erms xsaveopt";

/// AMD processor, read on Fedora 45 and shortened: v4.
const V4_FLAGS: &str = "fpu vme de pse tsc msr pae mce cx8 apic sep mtrr pge mca cmov pat pse36 \
    clflush mmx fxsr sse sse2 ht syscall nx rdtscp lm constant_tsc pni pclmulqdq monitor ssse3 \
    fma cx16 sse4_1 sse4_2 movbe popcnt aes xsave avx f16c rdrand lahf_lm abm sse4a fsgsbase bmi1 \
    avx2 smep bmi2 erms avx512f avx512dq avx512cd avx512bw avx512vl";

fn with_processor(flags: &str) -> FakeMachine {
    let core = |number: u32| format!("processor\t: {number}\nflags\t\t: {flags}\nbugs\t\t:\n\n");
    fedora().file("/proc/cpuinfo", &(core(0) + &core(1)))
}

fn processor_levels(flags: &str) -> [Answer; 2] {
    let machine = with_processor(flags);
    [Detection::CpuV3, Detection::CpuV2Only].map(|level| answer(&machine, level))
}

#[test]
fn finds_the_level_of_the_processor() {
    assert_eq!(processor_levels(V4_FLAGS), [Answer::Yes, Answer::No]);
    assert_eq!(processor_levels(V2_FLAGS), [Answer::No, Answer::Yes]);
    assert_eq!(processor_levels(V1_FLAGS), [Answer::No, Answer::No]);
}

#[test]
fn a_level_needs_all_its_instructions() {
    let without = |removed: &str| {
        let flags = V4_FLAGS.split_whitespace().filter(|flag| *flag != removed);
        processor_levels(&flags.collect::<Vec<_>>().join(" "))
    };
    // The x86-64 psABI, with the names of the kernel: `abm` is LZCNT.
    for removed in [
        "avx", "avx2", "bmi1", "bmi2", "f16c", "fma", "abm", "movbe", "xsave",
    ] {
        assert_eq!(without(removed), [Answer::No, Answer::Yes], "{removed}");
    }
    for removed in [
        "cx16", "lahf_lm", "popcnt", "pni", "sse4_1", "sse4_2", "ssse3",
    ] {
        assert_eq!(without(removed), [Answer::No, Answer::No], "{removed}");
    }
}

#[test]
fn an_unreadable_processor_is_undetermined() {
    let unknown = [Answer::Undetermined, Answer::Undetermined];
    let levels = |machine: &FakeMachine| {
        [Detection::CpuV3, Detection::CpuV2Only].map(|level| answer(machine, level))
    };
    assert_eq!(levels(&fedora()), unknown);
    let silent = fedora().file("/proc/cpuinfo", "processor\t: 0\n");
    assert_eq!(levels(&silent), unknown);
}

#[test]
fn finds_btrfs_only_on_the_root() {
    let btrfs = |mounts: &str| {
        let machine = fedora().file("/proc/self/mounts", mounts);
        answer(&machine, Detection::Btrfs)
    };
    let installed = "/dev/mapper/luks / btrfs rw,seclabel,compress=zstd:1,subvol=/root 0 0\n\
        devtmpfs /dev devtmpfs rw,nosuid 0 0\n\
        /dev/nvme0n1p2 /boot ext4 rw,seclabel 0 0\n\
        /dev/mapper/luks /home btrfs rw,seclabel,subvol=/home 0 0\n";
    assert_eq!(btrfs(installed), Answer::Yes);
    let ext4 = "/dev/sda3 / ext4 rw,seclabel 0 0\n/dev/sdb1 /games btrfs rw 0 0\n";
    assert_eq!(btrfs(ext4), Answer::No);
    // The last one mounted covers the others.
    let covered = "rootfs / rootfs rw 0 0\n/dev/sda3 / btrfs rw 0 0\n";
    assert_eq!(btrfs(covered), Answer::Yes);
}

/// The package of the converter is only there once this repository exists: step 8 of the roadmap.
#[test]
fn finds_the_repository_of_pixodrome_only_if_dnf_uses_it() {
    const DIRECTORY: &str = "/etc/yum.repos.d";
    const COPR: &str = "_copr:copr.fedorainfracloud.org:chevek:pixodrome.repo";
    let found = |repository: &str| {
        let machine = fedora()
            .dir(DIRECTORY, &["fedora.repo", COPR, "README"])
            .file(
                &format!("{DIRECTORY}/fedora.repo"),
                "[fedora]\nname=Fedora, not pixodrome\nenabled=1\n",
            )
            .file(&format!("{DIRECTORY}/{COPR}"), repository);
        answer(&machine, Detection::PixodromeRepository)
    };
    let section = "[copr:copr.fedorainfracloud.org:chevek:pixodrome]\nname=Copr repo\n";
    assert_eq!(found(&format!("{section}enabled=1\n")), Answer::Yes);
    // DNF uses it if nothing says the contrary.
    assert_eq!(found(section), Answer::Yes);
    for disabled in ["enabled=0\n", "enabled = false\n"] {
        assert_eq!(found(&format!("{section}{disabled}")), Answer::No);
    }
    let another = format!("{section}enabled=0\n\n[another]\nenabled=1\n");
    assert_eq!(found(&another), Answer::No);
    let second = format!("[another]\nenabled=0\n\n{section}");
    assert_eq!(found(&second), Answer::Yes);
    assert_eq!(found("# [pixodrome]\n"), Answer::No);

    let none = fedora().dir(DIRECTORY, &[]);
    assert_eq!(answer(&none, Detection::PixodromeRepository), Answer::No);
    let missing = fedora().unreadable_dir(DIRECTORY, ErrorKind::NotFound);
    assert_eq!(answer(&missing, Detection::PixodromeRepository), Answer::No);
    let denied = ErrorKind::PermissionDenied;
    let closed = fedora().unreadable_dir(DIRECTORY, denied);
    let unknown = fedora()
        .dir(DIRECTORY, &["mine.repo"])
        .unreadable(&format!("{DIRECTORY}/mine.repo"), denied);
    for machine in [closed, unknown] {
        let answer = answer(&machine, Detection::PixodromeRepository);
        assert_eq!(answer, Answer::Undetermined);
    }
}

#[test]
fn an_unreadable_root_file_system_is_undetermined() {
    assert_eq!(answer(&fedora(), Detection::Btrfs), Answer::Undetermined);
    let empty = fedora().file("/proc/self/mounts", "");
    assert_eq!(answer(&empty, Detection::Btrfs), Answer::Undetermined);
}

#[test]
fn finds_a_tpm_of_version_2() {
    const TPM: &str = "/sys/class/tpm";
    const VERSION: &str = "/sys/class/tpm/tpm0/tpm_version_major";
    let tpm = || fedora().dir(TPM, &["tpm0"]);
    for (machine, expected) in [
        (tpm().file(VERSION, "2\n"), Answer::Yes),
        (tpm().file(VERSION, "1\n"), Answer::No),
        (fedora().dir(TPM, &[]), Answer::No),
        (
            fedora().unreadable_dir(TPM, ErrorKind::NotFound),
            Answer::No,
        ),
        (fedora(), Answer::Undetermined),
        (
            tpm().unreadable(VERSION, ErrorKind::PermissionDenied),
            Answer::Undetermined,
        ),
    ] {
        assert_eq!(answer(&machine, Detection::Tpm2), expected);
    }
}

#[test]
fn finds_an_iommu_even_when_fedora_leaves_it_off() {
    const ACTIVE: &str = "/sys/class/iommu";
    const TABLES: &str = "/sys/firmware/acpi/tables";
    let idle = || fedora().dir(ACTIVE, &[]);
    for (machine, expected) in [
        // AMD, always active.
        (fedora().dir(ACTIVE, &["ivhd0"]), Answer::Yes),
        // Intel: the EAC entry turns on the one that the firmware announces.
        (idle().dir(TABLES, &["APIC", "DMAR", "DSDT"]), Answer::Yes),
        // AMD, turned off by a startup option: this must not hide what can come back.
        (idle().dir(TABLES, &["APIC", "DSDT", "IVRS"]), Answer::Yes),
        (idle().dir(TABLES, &["APIC", "DSDT"]), Answer::No),
        (
            fedora()
                .unreadable_dir(ACTIVE, ErrorKind::NotFound)
                .unreadable_dir(TABLES, ErrorKind::NotFound),
            Answer::No,
        ),
        (idle(), Answer::Undetermined),
        (
            fedora().dir(TABLES, &["APIC", "DSDT"]),
            Answer::Undetermined,
        ),
    ] {
        assert_eq!(answer(&machine, Detection::Iommu), expected);
    }
}

const EFIVARS: &str = "/sys/firmware/efi/efivars";
const GLOBAL: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";
const SHIM: &str = "605dab50-e046-4300-abb6-3dd810dd8b23";

/// A machine with these variables of the firmware, each with its attributes.
fn with_variables(variables: &[(&str, &str, u8, &[u8])]) -> FakeMachine {
    let names: Vec<_> = variables
        .iter()
        .map(|(name, vendor, ..)| format!("{name}-{vendor}"))
        .collect();
    let machine = fedora().dir(
        EFIVARS,
        &names.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    variables
        .iter()
        .zip(&names)
        .fold(machine, |machine, ((_, _, attributes, value), name)| {
            let content = [&[*attributes, 0, 0, 0], *value].concat();
            machine.bytes(&format!("{EFIVARS}/{name}"), &content)
        })
}

#[test]
fn finds_whether_secure_boot_is_on() {
    let on = ("SecureBoot", GLOBAL, 6, &[1][..]);
    let set_up = ("SetupMode", GLOBAL, 6, &[0][..]);
    for (variables, expected) in [
        (vec![on, set_up], Answer::Yes),
        // The Setup Mode, where the factory keys come back: read on a PC whose keys were erased.
        (
            vec![
                ("SecureBoot", GLOBAL, 6, &[0]),
                ("SetupMode", GLOBAL, 6, &[1]),
            ],
            Answer::Yes,
        ),
        (vec![on, ("SetupMode", GLOBAL, 6, &[1])], Answer::Yes),
        (
            vec![
                ("SetupMode", GLOBAL, 6, &[1]),
                ("SecureBoot", GLOBAL, 6, &[0]),
                ("MokSBStateRT", SHIM, 6, &[1]),
            ],
            Answer::No,
        ),
        // The user turned off the validation in shim: the kernel follows it,
        // unless the variable outlives a reboot, as only a forgery does.
        (
            vec![on, set_up, ("MokSBStateRT", SHIM, 6, &[1])],
            Answer::No,
        ),
        (
            vec![on, set_up, ("MokSBStateRT", SHIM, 7, &[1])],
            Answer::Yes,
        ),
        // A firmware that does not know Secure Boot.
        (vec![("BootOrder", GLOBAL, 7, &[0, 0])], Answer::No),
        // The variables are not mounted.
        (vec![], Answer::Undetermined),
        (vec![on], Answer::Undetermined),
        (
            vec![("SecureBoot", GLOBAL, 6, &[]), set_up],
            Answer::Undetermined,
        ),
    ] {
        let machine = with_variables(&variables);
        assert_eq!(
            answer(&machine, Detection::SecureBoot),
            expected,
            "{variables:?}"
        );
    }
    assert_eq!(
        answer(&fedora(), Detection::SecureBoot),
        Answer::Undetermined
    );
}

#[test]
fn finds_whether_the_firmware_is_in_setup_mode() {
    let secure_boot = |on: u8| {
        (
            "SecureBoot",
            GLOBAL,
            6,
            if on == 1 { &[1][..] } else { &[0] },
        )
    };
    let setup_mode = |value: &'static [u8]| ("SetupMode", GLOBAL, 6, value);
    for (variables, expected) in [
        (vec![secure_boot(0), setup_mode(&[1])], Answer::Yes),
        (vec![secure_boot(1), setup_mode(&[1])], Answer::Yes),
        (vec![secure_boot(1), setup_mode(&[0])], Answer::No),
        (vec![secure_boot(0), setup_mode(&[0])], Answer::No),
        // A firmware that does not know Secure Boot.
        (vec![("BootOrder", GLOBAL, 7, &[0, 0])], Answer::No),
        (vec![secure_boot(0), setup_mode(&[])], Answer::Undetermined),
        (vec![secure_boot(0)], Answer::Undetermined),
        // The variables are not mounted.
        (vec![], Answer::Undetermined),
    ] {
        let machine = with_variables(&variables);
        assert_eq!(
            answer(&machine, Detection::SetupMode),
            expected,
            "{variables:?}"
        );
    }
    assert_eq!(
        answer(&fedora(), Detection::SetupMode),
        Answer::Undetermined
    );
}

/// The certificate inside the shim of Fedora 44 and 45, version 16.1-7.
const FEDORA_KEY: &[u8] = include_bytes!("fixtures/fedora-secure-boot-ca.der");
const UBLUE_KEY: &[u8] = include_bytes!("../../../system/keys/ublue-secure-boot.der");

const X509: [u8; 16] = [
    0xa1, 0x59, 0xc0, 0xa5, 0xe4, 0x94, 0xa7, 0x4a, 0x87, 0xb5, 0xab, 0x15, 0x5c, 0x2b, 0xf0, 0x72,
];
const SHA256: [u8; 16] = [
    0x26, 0x16, 0xc4, 0xc1, 0x4c, 0x50, 0x92, 0x40, 0xac, 0xa9, 0x41, 0xf9, 0x36, 0x93, 0x43, 0x28,
];

/// A key that bears the name of Fedora without being the one of Fedora, as a
/// local akmods key could.
fn local_key() -> Vec<u8> {
    let mut key = FEDORA_KEY.to_vec();
    *key.last_mut().unwrap() ^= 1;
    key
}

/// An `EFI_SIGNATURE_LIST` with one signature, as shim writes them.
fn enrolled(kind: [u8; 16], signature: &[u8]) -> Vec<u8> {
    let signature_size = 16 + signature.len() as u32;
    let mut list = kind.to_vec();
    for size in [28 + signature_size, 0, signature_size] {
        list.extend(size.to_le_bytes());
    }
    list.extend([0; 16]); // the owner
    list.extend(signature);
    list
}

fn unknown_mok(list: &[u8]) -> Answer {
    let machine = with_variables(&[("MokListRT", SHIM, 6, list)]);
    answer(&machine, Detection::UnknownMok)
}

#[test]
fn recognises_keys_by_their_fingerprint() {
    let fedora = enrolled(X509, FEDORA_KEY);
    let ublue = enrolled(X509, UBLUE_KEY);
    let local = enrolled(X509, &local_key());
    assert_eq!(unknown_mok(&fedora), Answer::No);
    assert_eq!(unknown_mok(&[&fedora[..], &ublue].concat()), Answer::No);
    assert_eq!(unknown_mok(&local), Answer::Yes);
    assert_eq!(
        unknown_mok(&[&fedora[..], &local, &ublue].concat()),
        Answer::Yes
    );
}

#[test]
fn an_enrolled_program_is_not_a_recognised_key() {
    assert_eq!(unknown_mok(&enrolled(SHA256, &[7; 32])), Answer::Yes);
    // What shim writes to say that nothing is enrolled.
    assert_eq!(unknown_mok(&enrolled(SHA256, &[0; 32])), Answer::No);
}

#[test]
fn reads_all_the_parts_of_a_long_list_of_keys() {
    let fedora = enrolled(X509, FEDORA_KEY);
    let local = enrolled(X509, &local_key());
    let machine = with_variables(&[
        ("MokListRT", SHIM, 6, &fedora),
        ("MokListRT1", SHIM, 6, &local),
    ]);
    assert_eq!(answer(&machine, Detection::UnknownMok), Answer::Yes);
}

#[test]
fn keys_that_cannot_be_read_are_undetermined() {
    assert_eq!(
        answer(&fedora(), Detection::UnknownMok),
        Answer::Undetermined
    );
    let fedora_key = enrolled(X509, FEDORA_KEY);
    let truncated = &fedora_key[..fedora_key.len() - 1];
    assert_eq!(unknown_mok(truncated), Answer::Undetermined);
    let mut no_size = fedora_key.clone();
    no_size[24..28].fill(0);
    assert_eq!(unknown_mok(&no_size), Answer::Undetermined);
    let hidden = with_variables(&[("MokListRT", SHIM, 6, &fedora_key)]).unreadable(
        &format!("{EFIVARS}/MokListRT-{SHIM}"),
        ErrorKind::PermissionDenied,
    );
    assert_eq!(answer(&hidden, Detection::UnknownMok), Answer::Undetermined);
}

#[test]
fn without_shim_no_key_is_enrolled() {
    const COPIES: &str = "/sys/firmware/efi/mok-variables";
    let no_list = || with_variables(&[("BootOrder", GLOBAL, 7, &[0, 0])]);
    let direct = no_list().unreadable_dir(COPIES, ErrorKind::NotFound);
    assert_eq!(answer(&direct, Detection::UnknownMok), Answer::No);
    // The firmware had no room for the variable; root alone reads the copy.
    let full = no_list().dir(COPIES, &["MokListRT", "SbatLevelRT"]);
    assert_eq!(answer(&full, Detection::UnknownMok), Answer::Undetermined);
}

/// What the analysis says of the local key, with these keys in the list of shim and these
/// copies of the certificate of akmods: the one of today, then the former one.
fn local_key_with(list: &[u8], copies: [Option<&[u8]>; 2]) -> LocalKey {
    let machine = with_variables(&[("MokListRT", SHIM, 6, list)]);
    let copies = [LOCAL_KEY, FORMER_LOCAL_KEY].into_iter().zip(copies);
    let machine = copies.fold(machine, |machine, (path, copy)| match copy {
        Some(copy) => machine.bytes(path, copy),
        None => machine,
    });
    analyse(&machine).unwrap().local_key()
}

/// Another key made on this computer.
fn newer_key() -> Vec<u8> {
    let mut key = local_key();
    key[100] ^= 1;
    key
}

#[test]
fn recognises_the_local_key_by_the_copy_of_its_certificate() {
    let fedora = enrolled(X509, FEDORA_KEY);
    let (local, newer) = (local_key(), newer_key());
    let with_local = [&fedora[..], &enrolled(X509, &local)].concat();
    let with_newer = [&fedora[..], &enrolled(X509, &newer)].concat();
    let with_both = [&with_local[..], &enrolled(X509, &newer)].concat();
    let (local, newer) = (Some(&local[..]), Some(&newer[..]));
    for (case, list, copies, expected) in [
        ("no key", &fedora, [None, None], LocalKey::Absent),
        ("not enrolled", &fedora, [local, None], LocalKey::Absent),
        ("enrolled", &with_local, [local, None], LocalKey::Enrolled),
        ("no copy", &with_local, [None, None], LocalKey::Unverified),
        ("another", &with_newer, [local, None], LocalKey::Absent),
        (
            "made again",
            &with_local,
            [newer, local],
            LocalKey::Replaced,
        ),
        ("both", &with_both, [newer, local], LocalKey::Enrolled),
        ("personal", &with_local, [None, local], LocalKey::Replaced),
        ("removed", &fedora, [newer, local], LocalKey::Absent),
    ] {
        assert_eq!(local_key_with(list, copies), expected, "{case}");
    }
}

/// Root found no key of `akmods`: the unknown one is another key, which Pixodrome never removes.
#[test]
fn an_unknown_key_is_another_one_where_akmods_has_none() {
    let list = enrolled(X509, &local_key());
    let machine = with_variables(&[("MokListRT", SHIM, 6, &list)]);
    let of = |machine: &FakeMachine| {
        let (local, other) = known_local_key(machine);
        (local, other, answer(machine, Detection::RemovableMok))
    };
    let perhaps = (LocalKey::Unverified, Answer::Undetermined, Answer::Yes);
    assert_eq!(of(&machine), perhaps);
    let looked = || machine.copy().bytes(NO_LOCAL_KEY, b"");
    let another = (LocalKey::Absent, Answer::Yes, Answer::No);
    assert_eq!(of(&looked()), another);
    // A copy that cannot be read says the contrary.
    let hidden = looked().unreadable(LOCAL_KEY, ErrorKind::PermissionDenied);
    assert_eq!(of(&hidden), perhaps);
    // akmods made one since then, and lost it: the copy of the former one still counts.
    let former = looked().bytes(FORMER_LOCAL_KEY, &local_key());
    let replaced = (LocalKey::Replaced, Answer::No, Answer::Yes);
    assert_eq!(of(&former), replaced);
}

/// The CachyOS kernel does not accept the modules that such a key signed.
#[test]
fn a_local_key_only_in_the_firmware_is_not_enrolled() {
    const DATABASE: &str = "d719b2cb-3d3a-4596-a3bc-dad00e67656f";
    let key = local_key();
    let machine = with_variables(&[
        ("MokListRT", SHIM, 6, &enrolled(X509, FEDORA_KEY)),
        ("db", DATABASE, 0x27, &enrolled(X509, &key)),
    ])
    .bytes(LOCAL_KEY, &key)
    .dir("/var/lib/sbctl/keys/db", &[]);
    assert_eq!(analyse(&machine).unwrap().local_key(), LocalKey::Absent);
}

#[test]
fn what_cannot_be_read_never_says_that_the_local_key_is_absent() {
    let of = |machine: &FakeMachine| analyse(machine).unwrap().local_key();
    let key = local_key();
    assert_eq!(of(&fedora().bytes(LOCAL_KEY, &key)), LocalKey::Undetermined);
    let list = enrolled(X509, &key);
    let truncated = &list[..list.len() - 1];
    assert_eq!(
        local_key_with(truncated, [Some(&key), None]),
        LocalKey::Undetermined
    );
    // The first part has an unknown key, and the second one cannot be read.
    let half = with_variables(&[
        ("MokListRT", SHIM, 6, &enrolled(X509, &newer_key())),
        ("MokListRT1", SHIM, 6, truncated),
    ])
    .bytes(LOCAL_KEY, &key);
    assert_eq!(of(&half), LocalKey::Undetermined);
    let hidden = with_variables(&[("MokListRT", SHIM, 6, &list)]);
    for error in [ErrorKind::PermissionDenied, ErrorKind::NotFound] {
        let hidden = hidden.copy().unreadable(LOCAL_KEY, error);
        assert_eq!(of(&hidden), LocalKey::Unverified);
    }
    let hidden = hidden
        .bytes(LOCAL_KEY, &newer_key())
        .unreadable(FORMER_LOCAL_KEY, ErrorKind::PermissionDenied);
    assert_eq!(of(&hidden), LocalKey::Unverified);
}

/// Until the next start, shim still has it.
#[test]
fn a_local_key_that_the_next_start_may_remove_is_leaving() {
    let (key, newer) = (local_key(), newer_key());
    let list = enrolled(X509, &key);
    let to_delete = |deleted: &[u8]| {
        with_variables(&[
            ("MokListRT", SHIM, 6, &list),
            ("MokDel", SHIM, 7, &enrolled(X509, deleted)),
        ])
    };
    let of = |machine: FakeMachine| {
        let analysis = analyse(&machine).unwrap();
        (
            analysis.local_key(),
            analysis.detection(Detection::RemovableMok),
        )
    };
    let leaving = (LocalKey::Leaving, Answer::Yes);
    assert_eq!(of(to_delete(&key).bytes(LOCAL_KEY, &key)), leaving);
    let former = |machine: FakeMachine| {
        machine
            .bytes(LOCAL_KEY, &newer)
            .bytes(FORMER_LOCAL_KEY, &key)
    };
    assert_eq!(of(former(to_delete(&key))), leaving);
    // Only root can read this request: until the restart, it counts as the one for this key.
    let hidden = to_delete(&key).bytes(LOCAL_KEY, &key).unreadable(
        &format!("/sys/firmware/efi/efivars/MokDel-{SHIM}"),
        ErrorKind::PermissionDenied,
    );
    assert_eq!(of(hidden), leaving);
    // Another key.
    let another = to_delete(&newer).bytes(LOCAL_KEY, &key);
    assert_eq!(of(another), (LocalKey::Enrolled, Answer::Yes));
    assert_eq!(
        of(former(to_delete(&newer))),
        (LocalKey::Replaced, Answer::Yes)
    );
}

/// Signed as soon as this key is enrolled, whether Secure Boot is on or not.
#[test]
fn the_local_key_signs_the_cachyos_kernels_that_are_there() {
    const FEDORA: &str = "vmlinuz-7.3.9-300.fc45.x86_64";
    const LTS: &str = "vmlinuz-6.18.70-1.cachylts1.fc45.x86_64";
    const EAC: &str = "vmlinuz-7.3.9-1-cachyos-eac";
    let signs = |machine: &FakeMachine| answer(machine, Detection::CachyosWithLocalKey);
    let key = local_key();
    let list = enrolled(X509, &key);
    let with_key = with_variables(&[("MokListRT", SHIM, 6, &list)]).bytes(LOCAL_KEY, &key);
    for (names, expected) in [
        (&[FEDORA, LTS][..], Answer::Yes),
        (&[FEDORA], Answer::No),
        // Its only signature must stay.
        (&[FEDORA, EAC], Answer::No),
        // Neither a kernel nor what a signature left in the middle.
        (&["initramfs-7.4.0-1.cachyos1.fc45.x86_64.img"], Answer::No),
        (&[".pixodrome-signing"], Answer::No),
    ] {
        assert_eq!(signs(&with_key.copy().dir("/boot", names)), expected);
    }
    let hidden = with_key
        .copy()
        .unreadable_dir("/boot", ErrorKind::PermissionDenied);
    assert_eq!(signs(&hidden), Answer::Undetermined);

    let there = |machine: FakeMachine| machine.dir("/boot", &[FEDORA, LTS]);
    let with = |variables: &[(&str, &str, u8, &[u8])]| there(with_variables(variables));
    let fedora_only = enrolled(X509, FEDORA_KEY);
    let not_enrolled = with(&[("MokListRT", SHIM, 6, &fedora_only)]).bytes(LOCAL_KEY, &key);
    assert_eq!(signs(&not_enrolled), Answer::No);
    let made_again = with(&[("MokListRT", SHIM, 6, &list)])
        .bytes(LOCAL_KEY, &newer_key())
        .bytes(FORMER_LOCAL_KEY, &key);
    assert_eq!(signs(&made_again), Answer::No);
    let leaving = [
        ("MokListRT", SHIM, 6, &list[..]),
        ("MokDel", SHIM, 6, &list),
    ];
    assert_eq!(signs(&with(&leaving).bytes(LOCAL_KEY, &key)), Answer::No);
    let another_leaves = [
        ("MokListRT", SHIM, 6, &list[..]),
        ("MokDel", SHIM, 6, &fedora_only),
    ];
    let another_leaves = with(&another_leaves).bytes(LOCAL_KEY, &key);
    assert_eq!(signs(&another_leaves), Answer::Yes);
    // An unknown key, perhaps this one: the next action of root tells.
    let unverified = [("MokListRT", SHIM, 6, &list[..])];
    assert_eq!(signs(&with(&unverified)), Answer::Undetermined);
    assert_eq!(signs(&with_variables(&unverified)), Answer::No);
}

#[test]
fn a_machine_without_uefi_has_neither_secure_boot_nor_enrolled_keys() {
    // The fake machine panics if the variables of the firmware are read.
    let machine =
        FakeMachine::fedora("44", "KDE").unreadable_dir("/sys/firmware/efi", ErrorKind::NotFound);
    for detection in [
        Detection::Uefi,
        Detection::SecureBootAvailable,
        Detection::SecureBoot,
        Detection::SetupMode,
        Detection::PersonalKey,
        Detection::UnknownMok,
    ] {
        assert_eq!(answer(&machine, detection), Answer::No, "{detection:?}");
    }
    assert_eq!(analyse(&machine).unwrap().local_key(), LocalKey::Absent);
}

const CATALOGUE: &str = include_str!("../../../modifications.toml");

/// Why the real catalogue excludes the modification, or `None` if it is
/// retained. Nothing is applied and there is no leftover.
fn why_not(machine: FakeMachine, id: &str) -> Option<ExcludedReason> {
    let machine = machine.other_commands(1);
    let catalogue = load_catalogue(CATALOGUE).unwrap();
    let mut analysis = analyse(&machine).unwrap();
    analysis.check_states(&machine, &catalogue);
    let plan = compute_plan(&catalogue, &analysis, &Choices::default()).unwrap();
    let excluded = plan.excluded.iter().find(|e| e.modification.id == id);
    let retained = plan.retained.iter().any(|r| r.modification.id == id);
    assert!(retained != excluded.is_some(), "{id}");
    excluded.map(|e| e.reason.clone())
}

#[test]
fn says_what_the_eac_entry_lacks() {
    let with_key = |key: &[u8]| {
        with_variables(&[
            ("SecureBoot", GLOBAL, 6, &[0]),
            ("SetupMode", GLOBAL, 6, &[0]),
            ("MokListRT", SHIM, 6, &enrolled(X509, key)),
        ])
    };
    let ready = |key: &[u8]| {
        with_key(key)
            .dir("/sys/class/tpm", &["tpm0"])
            .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
            .dir("/sys/class/iommu", &["ivhd0"])
    };
    let why_not = |machine: FakeMachine| why_not(machine, "eac-boot-entry");
    let lacking = |detections: &[Detection]| {
        let detections = detections.into();
        Some(ExcludedReason::NotDetected { detections })
    };

    assert_eq!(why_not(ready(FEDORA_KEY)), None);
    // As without UEFI: nobody can turn on what this firmware does not have.
    let available = &[Detection::SecureBootAvailable];
    let without_secure_boot = ready(FEDORA_KEY).without_secure_boot();
    assert_eq!(why_not(without_secure_boot), lacking(available));
    let without_uefi = ready(FEDORA_KEY).dir("/sys/firmware/efi", &[]);
    assert_eq!(why_not(without_uefi), lacking(available));
    let no_tpm = || ready(FEDORA_KEY).dir("/sys/class/tpm", &[]);
    assert_eq!(why_not(no_tpm()), lacking(&[Detection::Tpm2]));
    let no_iommu = |machine: FakeMachine| {
        machine
            .dir("/sys/class/iommu", &[])
            .dir("/sys/firmware/acpi/tables", &["DSDT"])
    };
    assert_eq!(
        why_not(no_iommu(ready(FEDORA_KEY))),
        lacking(&[Detection::Iommu])
    );
    assert_eq!(
        why_not(no_iommu(no_tpm())),
        lacking(&[Detection::Tpm2, Detection::Iommu])
    );
    assert_eq!(
        why_not(ready(&local_key())),
        Some(ExcludedReason::RuledOut {
            detections: vec![Detection::UnknownMok],
            lifted_by: None,
        })
    );
}

#[test]
fn an_old_processor_receives_no_cachyos_kernel() {
    let detections = vec![Detection::CpuV2];
    assert_eq!(
        why_not(with_processor(V1_FLAGS), "kernel-cachyos-lts"),
        Some(ExcludedReason::NotDetected { detections })
    );
}

#[test]
fn finds_the_personal_key_in_the_firmware() {
    const DATABASE: &str = "d719b2cb-3d3a-4596-a3bc-dad00e67656f";
    let personal_key = |variables: &[_]| {
        let machine = with_variables(variables)
            .dir("/var/lib/sbctl/keys/db", &["db.key", "db.pem"])
            .unreadable(PUBLIC_COPY, ErrorKind::NotFound);
        answer(&machine, Detection::PersonalKey)
    };
    let db = |content: &'static [u8]| ("db", DATABASE, 0x27, content);
    assert_eq!(personal_key(&[db(b"..Database Key..")]), Answer::Yes);
    assert_eq!(personal_key(&[db(b"Microsoft")]), Answer::No);
    assert_eq!(personal_key(&[("BootOrder", GLOBAL, 7, &[0])]), Answer::No);
    assert_eq!(personal_key(&[db(b"")]), Answer::Undetermined);
    assert_eq!(personal_key(&[]), Answer::Undetermined);
}

const PUBLIC_COPY: &str = "/var/lib/pixodrome/personal-key.pem";

/// Every key of sbctl has the same name: that of another installation must not pass
/// for ours, as nothing here could sign with it.
#[test]
fn the_key_of_another_installation_is_not_the_personal_key() {
    const DATABASE: &str = "d719b2cb-3d3a-4596-a3bc-dad00e67656f";
    let machine = || {
        let db = b"..Microsoft..\x30\x01\x02Database Key\xff..";
        with_variables(&[("db", DATABASE, 0x27, db)])
            .dir("/var/lib/sbctl/keys/db", &["db.key", "db.pem"])
    };
    let answer = |machine: FakeMachine| answer(&machine, Detection::PersonalKey);
    let copy = |base64: &str| {
        let pem = format!("-----BEGIN CERTIFICATE-----\n{base64}\n-----END CERTIFICATE-----\n");
        machine().file(PUBLIC_COPY, &pem)
    };
    // The bytes from 0x30 to 0xff, on two lines, then others with the same name.
    assert_eq!(answer(copy("MAECRGF0YWJh\nc2UgS2V5/w==")), Answer::Yes);
    assert_eq!(answer(copy("MAEDRGF0YWJh\nc2UgS2V5/w==")), Answer::No);
    assert_eq!(answer(machine().file(PUBLIC_COPY, "")), Answer::No);
    let hidden = ErrorKind::PermissionDenied;
    let unreadable = machine().unreadable(PUBLIC_COPY, hidden);
    assert_eq!(answer(unreadable), Answer::Undetermined);

    // The first version of Pixodrome left no copy.
    let first = || machine().unreadable(PUBLIC_COPY, ErrorKind::NotFound);
    assert_eq!(answer(first()), Answer::Yes);
    // The private key is gone, or was never here.
    let keys = "/var/lib/sbctl/keys/db";
    let absent = first().unreadable_dir(keys, ErrorKind::NotFound);
    assert_eq!(answer(absent), Answer::No);
    let gone = copy("MAECRGF0YWJhc2UgS2V5/w==").dir(keys, &["db.pem"]);
    assert_eq!(answer(gone), Answer::No);
    let unknown = first().unreadable_dir(keys, hidden);
    assert_eq!(answer(unknown), Answer::Undetermined);
}

/// grub2-mkconfig runs this file as a shell script: the last value counts.
#[test]
fn finds_whether_the_startup_menu_follows_the_default_kernel() {
    const SETTINGS: &str = "/etc/default/grub";
    let followed = |machine: &FakeMachine| answer(machine, Detection::DefaultKernelFollowed);
    for (line, expected) in [
        ("GRUB_DEFAULT=saved", Answer::Yes),
        ("GRUB_DEFAULT=\"saved\"", Answer::Yes),
        ("GRUB_DEFAULT='saved' # as Fedora does", Answer::Yes),
        ("GRUB_DEFAULT=0\nGRUB_DEFAULT=saved", Answer::Yes),
        ("GRUB_DEFAULT=saved\nGRUB_DEFAULT=0", Answer::No),
        ("GRUB_DEFAULT=\"Fedora Linux\"", Answer::No),
        ("GRUB_DEFAULT=saved-by-me", Answer::No),
        ("#GRUB_DEFAULT=saved", Answer::No),
        ("GRUB_DEFAULT_DTB=saved", Answer::No),
        ("", Answer::No),
    ] {
        let settings = format!("GRUB_TIMEOUT=5\n{line}\nGRUB_ENABLE_BLSCFG=true\n");
        let machine = fedora().file(SETTINGS, &settings);
        assert_eq!(followed(&machine), expected, "{line}");
    }
    // GRUB then takes its own default value, the first entry.
    let absent = fedora().unreadable(SETTINGS, ErrorKind::NotFound);
    assert_eq!(followed(&absent), Answer::No);
    let hidden = fedora().unreadable(SETTINGS, ErrorKind::PermissionDenied);
    assert_eq!(followed(&hidden), Answer::Undetermined);
}

/// The names that computers give themselves, as in the hardware database of
/// systemd and the quirks of the kernel.
#[test]
fn finds_the_brand_whose_firmware_menus_are_known() {
    let brand = |system: &str, board: &str, chassis: u32, version: &str| {
        let machine = fedora().made_by(system, board, chassis, version);
        analyse(&machine).unwrap().brand()
    };
    const ASUS: &str = "ASUSTeK COMPUTER INC.";
    const MSI: &str = "Micro-Star International Co., Ltd.";
    const GIGABYTE: &str = "Gigabyte Technology Co., Ltd.";
    const FRAMEWORK: &str = "Framework";
    const LENOVO: &str = "LENOVO";
    for (system, board, chassis, version, expected) in [
        ("ASUS", ASUS, 3, "System Version", Some(Brand::AsusDesktop)),
        // A motherboard bought alone, whose computer has no name.
        ("System manufacturer", ASUS, 3, "", Some(Brand::AsusDesktop)),
        ("Default string", MSI, 3, "", Some(Brand::MsiDesktop)),
        (
            "To Be Filled By O.E.M.",
            GIGABYTE,
            3,
            "",
            Some(Brand::GigabyteDesktop),
        ),
        ("", GIGABYTE, 7, "", Some(Brand::GigabyteDesktop)),
        (ASUS, ASUS, 10, "1.0", Some(Brand::AsusLaptop)),
        (
            "Micro-Star International Co., Ltd",
            MSI,
            3,
            "1.0",
            Some(Brand::MsiDesktop),
        ),
        (GIGABYTE, GIGABYTE, 3, "-CF", Some(Brand::GigabyteDesktop)),
        (
            LENOVO,
            LENOVO,
            10,
            "ThinkPad X1 Carbon Gen 9",
            Some(Brand::Thinkpad),
        ),
        (FRAMEWORK, FRAMEWORK, 10, "A7", Some(Brand::FrameworkLaptop)),
        // Their menus are not known: a wrong path is worse than none.
        (LENOVO, LENOVO, 10, "IdeaPad 5 Pro 14ACN6", None),
        (LENOVO, LENOVO, 3, "ThinkStation P3", None),
        (MSI, MSI, 10, "REV:1.0", None),
        ("GIGABYTE", "GIGABYTE", 10, "", None),
        (FRAMEWORK, FRAMEWORK, 3, "", None),
        (ASUS, ASUS, 35, "", None),
        (ASUS, ASUS, 2, "", None),
        // Another maker may have changed the firmware of this motherboard.
        ("HP-Pavilion", ASUS, 3, "", None),
        ("ASUS", MSI, 3, "", None),
        ("ASRock", "ASRock", 3, "Default string", None),
        ("QEMU", "", 1, "pc-q35-10.1", None),
    ] {
        let found = brand(system, board, chassis, version);
        assert_eq!(found, expected, "{system}, {board}, {chassis}, {version}");
    }
}

#[test]
fn an_unreadable_brand_is_unknown() {
    assert_eq!(analyse(&fedora()).unwrap().brand(), None);
    for name in ["sys_vendor", "board_vendor", "chassis_type"] {
        for error in [ErrorKind::NotFound, ErrorKind::PermissionDenied] {
            let machine = fedora()
                .made_by("ASUS", "ASUSTeK COMPUTER INC.", 3, "")
                .unreadable(&format!("/sys/class/dmi/id/{name}"), error);
            assert_eq!(analyse(&machine).unwrap().brand(), None, "{name}");
        }
    }
}
