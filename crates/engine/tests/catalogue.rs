//! Which catalogues are refused, and what the refusal names.

use pixodrome_engine::{CatalogueError, Mode, Place, Rule, Violation, load_catalogue};

/// A small catalogue: each modification is its identifier, its mode and the
/// fields that matter to the test.
fn catalogue(modifications: &[(&str, &str, &str)]) -> String {
    let mut source = String::from("format = 1\n");
    for (id, mode, fields) in modifications {
        source.push_str(&format!(
            "[[modification]]\nid = \"{id}\"\nmode = \"{mode}\"\ntitle = \"\"\nwindows = \"\"\nsummary = \"\"\ncommands = \"\"\n{fields}\n"
        ));
    }
    source
}

/// The place and the rule of each violation.
fn violations(source: &str) -> Vec<(Place, Rule)> {
    match load_catalogue(source) {
        Ok(_) => Vec::new(),
        Err(CatalogueError::Invalid(violations)) => violations
            .into_iter()
            .map(|Violation { place, rule }| (place, rule))
            .collect(),
        Err(error) => panic!("{error}"),
    }
}

fn of(id: &str, rule: Rule) -> (Place, Rule) {
    (Place::Modification(id.into()), rule)
}

#[test]
fn refuses_unknown_fields() {
    let source = catalogue(&[("driver", "auto", "when_non = [\"secure-boot\"]")]);
    let field = "when_non".into();
    assert_eq!(
        violations(&source),
        [of("driver", Rule::UnknownField { field })]
    );

    let source = format!("version = 2\n{}", catalogue(&[]));
    let field = "version".into();
    assert!(violations(&source).contains(&(Place::WholeFile, Rule::UnknownField { field })));
}

#[test]
fn refuses_unknown_modes_desktops_and_detections() {
    for (mode, fields, field, value) in [
        ("automatic", "", "mode", "automatic"),
        (
            "auto",
            "desktops = [\"gnome\", \"xfce\"]",
            "desktops",
            "xfce",
        ),
        (
            "auto",
            "when = [\"gpu-amd\", \"gpu-amdd\"]",
            "when",
            "gpu-amdd",
        ),
        ("auto", "when_any = [\"tpm\"]", "when_any", "tpm"),
        ("auto", "when_none = [\"mok\"]", "when_none", "mok"),
    ] {
        let found = violations(&catalogue(&[("some", mode, fields)]));
        let [
            (
                Place::Modification(id),
                Rule::InvalidValue {
                    field: found,
                    message,
                },
            ),
        ] = &found[..]
        else {
            panic!("{field}: {found:?}");
        };
        assert_eq!((id.as_str(), found.as_str()), ("some", field));
        assert!(message.contains(&format!("`{value}`")), "{message}");
    }
}

#[test]
fn refuses_missing_fields() {
    let source = "format = 1\n[[modification]]\nid = \"some\"\nmode = \"auto\"\ntitle = \"\"\nwindows = \"\"\nsummary = \"\"\n";
    let field = "commands".into();
    assert_eq!(
        violations(source),
        [of("some", Rule::MissingField { field })]
    );

    // What its commands do, in plain words.
    let source = catalogue(&[("some", "auto", "")]).replace("summary = \"\"\n", "");
    let field = "summary".into();
    assert_eq!(
        violations(&source),
        [of("some", Rule::MissingField { field })]
    );
    let message = load_catalogue(&source).unwrap_err().to_string();
    assert_eq!(message, "1 error\n- some: missing field `summary`");

    // Without an identifier, the modification is named by its place.
    let source = catalogue(&[("first", "auto", "")])
        + "[[modification]]\nmode = \"auto\"\ntitle = \"\"\nwindows = \"\"\nsummary = \"\"\ncommands = \"\"\n";
    let field = "id".into();
    assert_eq!(
        violations(&source),
        [of("#2", Rule::MissingField { field })]
    );
}

#[test]
fn refuses_unknown_formats() {
    let source = catalogue(&[("some", "auto", "")]);
    let other = source.replace("format = 1", "format = 2");
    assert_eq!(
        violations(&other),
        [(Place::WholeFile, Rule::UnknownFormat { found: 2 })]
    );
    let none = source.replace("format = 1", "");
    let field = "format".into();
    assert_eq!(
        violations(&none),
        [(Place::WholeFile, Rule::MissingField { field })]
    );
}

#[test]
fn refuses_duplicate_identifiers() {
    let source = catalogue(&[("key", "auto", ""), ("key", "auto", ""), ("a", "auto", "")]);
    assert_eq!(violations(&source), [of("key", Rule::DuplicateId)]);
}

#[test]
fn refuses_references_to_nothing() {
    for field in [
        "requires",
        "requires_any",
        "requires_if_nvidia",
        "conflicts",
    ] {
        let fields = format!("{field} = [\"key\", \"kye\"]");
        let key = match field {
            "conflicts" => "conflicts = [\"some\"]",
            _ => "",
        };
        let source = catalogue(&[("key", "auto", key), ("some", "auto", &fields)]);
        let rule = Rule::UnknownReference {
            field: field.into(),
            id: "kye".into(),
        };
        assert_eq!(violations(&source), [of("some", rule)]);
    }
}

#[test]
fn refuses_prerequisites_placed_lower() {
    for field in ["requires", "requires_any", "requires_if_nvidia"] {
        // A modification is not above itself either.
        for id in ["key", "some"] {
            let fields = format!("{field} = [\"{id}\"]");
            let source = catalogue(&[("some", "auto", &fields), ("key", "auto", "")]);
            let rule = Rule::PrerequisiteBelow {
                field: field.into(),
                id: id.into(),
            };
            assert_eq!(violations(&source), [of("some", rule)]);
        }
    }
}

#[test]
fn refuses_conflicts_declared_on_one_side() {
    let one = "conflicts = [\"other\"]";
    for modifications in [
        [("some", "auto", one), ("other", "auto", "")],
        [("other", "auto", ""), ("some", "auto", one)],
    ] {
        let id = "other".into();
        assert_eq!(
            violations(&catalogue(&modifications)),
            [of("some", Rule::OneSidedConflict { id })]
        );
    }
    let both = [
        ("some", "auto", one),
        ("other", "auto", "conflicts = [\"some\"]"),
    ];
    assert_eq!(violations(&catalogue(&both)), []);
}

#[test]
fn needs_a_default_for_optional_modifications_only() {
    let source = catalogue(&[("steam", "optional", "")]);
    assert_eq!(violations(&source), [of("steam", Rule::MissingDefault)]);

    for mode in ["essential", "auto"] {
        for default in ["default = true", "default = false"] {
            let source = catalogue(&[("terra", mode, default)]);
            assert_eq!(violations(&source), [of("terra", Rule::MisplacedDefault)]);
        }
    }
}

#[test]
fn software_is_optional_and_never_selected_at_first() {
    let with = |mode, fields: &str| {
        let fields = format!("category = \"software\"\n{UNINSTALL}\n{fields}");
        violations(&catalogue(&[("steam", mode, &fields)]))
    };
    let selected = |field: &str| {
        let field = field.into();
        of("steam", Rule::SoftwareSelectedAtFirst { field })
    };
    assert_eq!(with("optional", "default = false"), []);
    assert_eq!(with("optional", "default = true"), [selected("default")]);
    // The first possible one of a group is retained, whatever its default.
    let grouped = "default = false\nchoice = \"store\"";
    assert_eq!(with("optional", grouped), [selected("choice")]);
    for mode in ["essential", "auto"] {
        assert_eq!(with(mode, ""), [of("steam", Rule::SoftwareNotOptional)]);
    }
}

#[test]
fn only_software_comes_with_what_it_needs() {
    let with = |category: &str, requires: &str| {
        let studio = format!("category = \"software\"\ndefault = false\n{UNINSTALL}");
        let uninstall = if category == "software" {
            UNINSTALL
        } else {
            ""
        };
        let camera = format!(
            "category = \"{category}\"\ndefault = false\nselected_with = \"studio\"\n\
             {requires}\n{uninstall}"
        );
        violations(&catalogue(&[
            ("studio", "optional", &studio),
            ("camera", "optional", &camera),
        ]))
    };
    let refused = || {
        let id = "studio".into();
        [of("camera", Rule::SelectedWithoutNeed { id })]
    };
    let needs = "requires = [\"studio\"]";
    assert_eq!(with("software", needs), []);
    assert_eq!(with("software", ""), refused());
    assert_eq!(with("tools", needs), refused());
}

/// Root installs the camera, and the studio comes without root: the camera cannot require it.
#[test]
fn only_software_accompanies_other_software_and_without_needing_it() {
    let software = format!("category = \"software\"\ndefault = false\n{UNINSTALL}");
    let with = |fields: &str| {
        violations(&catalogue(&[
            ("tool", "auto", ""),
            ("studio", "optional", &software),
            ("camera", "optional", fields),
        ]))
    };
    let camera = |fields: &str| format!("{software}\n{fields}");
    assert_eq!(with(&camera("accompanies = \"studio\"")), []);
    assert_eq!(
        with(&camera("accompanies = \"studio\"\nrequires = [\"tool\"]")),
        []
    );

    let refused = |id: &str| {
        let id = id.into();
        [of("camera", Rule::AccompaniesWrongly { id })]
    };
    // It would need it: `selected_with` says so.
    for needs in ["requires", "requires_any", "requires_if_nvidia"] {
        let fields = format!("accompanies = \"studio\"\n{needs} = [\"studio\"]");
        assert_eq!(with(&camera(&fields)), refused("studio"), "{needs}");
    }
    let both = "accompanies = \"studio\"\nselected_with = \"studio\"\nrequires = [\"studio\"]";
    assert_eq!(with(&camera(both)), refused("studio"));
    assert_eq!(with(&camera("accompanies = \"tool\"")), refused("tool"));
    assert_eq!(with(&camera("accompanies = \"camera\"")), refused("camera"));
    let tool = "category = \"tools\"\ndefault = false\naccompanies = \"studio\"";
    assert_eq!(with(tool), refused("studio"));
    let (field, id) = ("accompanies".into(), "nothing".into());
    let unknown = of("camera", Rule::UnknownReference { field, id });
    assert_eq!(with(&camera("accompanies = \"nothing\"")), [unknown]);
}

#[test]
fn only_software_says_that_it_needs_a_module() {
    let with = |fields: &str| {
        let fields = format!("default = false\nneeds_module = true\n{fields}");
        violations(&catalogue(&[("camera", "optional", &fields)]))
    };
    assert_eq!(with(&format!("category = \"software\"\n{UNINSTALL}")), []);
    assert_eq!(
        with("category = \"tools\""),
        [of("camera", Rule::ModuleOutsideSoftware)]
    );
}

/// The least that software says of its uninstallation.
const UNINSTALL: &str = "uninstall_summary = \"\"\nuninstall_commands = \"\"";

#[test]
fn software_says_how_to_uninstall_it_and_nothing_else_can() {
    let with = |category: &str, fields: &str| {
        let fields = format!("category = \"{category}\"\ndefault = false\n{fields}");
        violations(&catalogue(&[("steam", "optional", &fields)]))
    };
    assert_eq!(
        with("software", ""),
        [of("steam", Rule::SoftwareWithoutUninstallation)]
    );
    let field = "uninstall_summary".into();
    assert_eq!(
        with("software", "uninstall_commands = \"\""),
        [of("steam", Rule::MissingField { field })]
    );
    let name = "steam/data".into();
    assert_eq!(
        with(
            "software",
            &format!(
                "{UNINSTALL}\nuninstall_removes = [\"steam\", \"steam/data\"]\ncheck_open = \"\""
            )
        ),
        [of("steam", Rule::InvalidPackageName { name })]
    );
    for field in [
        "uninstall_summary = \"\"",
        "uninstall_commands = \"\"",
        "uninstall_removes = []",
        "uninstall_erases = []",
        "check_open = \"\"",
        "user_data = []",
    ] {
        let name = field.split(' ').next().unwrap().to_owned();
        assert_eq!(
            with("tools", field),
            [of(
                "steam",
                Rule::UninstallationOutsideSoftware { field: name }
            )]
        );
    }
}

#[test]
fn a_notice_is_only_about_one_of_the_alternatives() {
    let with = |id: &str| {
        let fields = format!(
            "requires_any = [\"card\"]\nnotice_if_only = {{ id = \"{id}\", says = \"Slow.\" }}"
        );
        violations(&catalogue(&[
            ("card", "auto", ""),
            ("tool", "auto", &fields),
        ]))
    };
    assert_eq!(with("card"), []);
    let field = "notice_if_only".into();
    let message = "`requires_any` does not name `other`".into();
    assert_eq!(
        with("other"),
        [of("tool", Rule::InvalidValue { field, message })]
    );
}

#[test]
fn software_says_exactly_where_the_data_of_the_user_are() {
    let with = |field: &str| {
        let fields = format!("category = \"software\"\ndefault = false\n{UNINSTALL}\n{field}");
        violations(&catalogue(&[("steam", "optional", &fields)]))
    };
    let invalid = |field: &str, message: &str| {
        let (field, message) = (field.into(), message.into());
        [of("steam", Rule::InvalidValue { field, message })]
    };
    let found =
        r#"user_data = [{ holds = "games", path = "~/Games" }, { holds = "games", find = "" }]"#;
    assert_eq!(with(found), []);
    assert_eq!(with(r#"uninstall_erases = ["/opt/steam", "~/.steam"]"#), []);
    for path in [
        "",
        "/",
        "~",
        "~/",
        "Games",
        "$HOME/Games",
        "~/Games/",
        "~//Games",
        "~/../bob",
        "/opt/.",
    ] {
        let why = format!("{path:?} is not a full path, nor one that starts with `~/`");
        let erases = format!("uninstall_erases = [\"{path}\"]");
        assert_eq!(with(&erases), invalid("uninstall_erases", &why));
        let data = format!("user_data = [{{ holds = \"games\", path = \"{path}\" }}]");
        assert_eq!(with(&data), invalid("user_data", &why));
    }
    let one = "either `path` or `find` is needed, and not both";
    for data in [
        r#"{ holds = "games" }"#,
        r#"{ holds = "games", path = "/opt/steam", find = "" }"#,
    ] {
        assert_eq!(
            with(&format!("user_data = [{data}]")),
            invalid("user_data", one)
        );
    }
}

#[test]
fn reports_all_the_errors_at_once() {
    let source = catalogue(&[
        ("first", "sometimes", "wen = []\nguidded = true"),
        ("second", "optional", "requires = [\"third\", \"nothing\"]"),
        ("third", "auto", "conflicts = [\"first\"]"),
    ])
    .replace("format = 1", "format = 7");
    let message = load_catalogue(&source).unwrap_err().to_string();
    assert_eq!(
        message,
        "\
8 errors
- unknown format 7, expected 1
- first: invalid `mode`: unknown variant `sometimes`, expected one of `essential`, `auto`, `optional`
- first: unknown field `guidded`
- first: unknown field `wen`
- second: missing `default`: an optional modification must have one
- second: `requires` names `third`, which must be placed higher in the file
- second: `requires` names `nothing`, which does not exist
- third: conflicts with `first`, which does not declare it in return"
    );
}

/// Whoever adds a kernel or a card series from an older example learns what holds the rule now.
#[test]
fn a_former_field_is_refused_and_leads_to_the_role() {
    for (field, value) in [
        ("needs_setup_mode", "true"),
        ("unsigned_kernel", "true"),
        ("before_secure_boot", "true"),
        ("requires_if_secure_boot", "[\"steam\"]"),
        ("default_when", "[\"secure-boot\"]"),
        ("prefers", "[\"steam\"]"),
        ("prefers_when", "[\"unknown-mok\"]"),
        ("ruled_out_unless", "\"steam\""),
        ("undoes", "[\"steam\"]"),
        ("replaces", "[\"steam\"]"),
    ] {
        let line = format!("{field} = {value}");
        let source = catalogue(&[("steam", "auto", ""), ("some", "auto", &line)]);
        let message = load_catalogue(&source).unwrap_err().to_string();
        assert_eq!(
            message,
            format!(
                "1 error\n- some: unknown field `{field}`: what it said now follows from `role`"
            )
        );
        let leftover = with_leftovers(&[&format!(
            "id = \"old\"\ntitle = \"\"\nexplanation = \"\"\ncheck = \"\"\n{line}"
        )]);
        let message = load_catalogue(&leftover).unwrap_err().to_string();
        assert!(message.ends_with("now follows from `role`"), "{message}");
    }
}

#[test]
fn accepts_the_real_catalogue() {
    let source = include_str!("../../../modifications.toml");
    if let Err(error) = load_catalogue(source) {
        panic!("{error}");
    }
}

/// What the roles imply, and that nothing checks when the file is read: small catalogues leave it out.
#[test]
fn the_real_catalogue_goes_along_with_its_roles() {
    let catalogue = load_catalogue(include_str!("../../../modifications.toml")).unwrap();
    let place = |id: &str| {
        let mut all = catalogue.modifications.iter();
        all.position(|m| m.id == id).unwrap()
    };
    let entry = |id: &str| &catalogue.modifications[place(id)];
    // The commands follow the order of the file: a key comes before what it signs.
    for (id, key) in [
        ("nvidia-driver", "secure-boot-mok"),
        ("nvidia-driver-580xx", "secure-boot-mok"),
        ("nvidia-signed", "universal-blue-key"),
        ("nvidia-signed-580xx", "universal-blue-key"),
        ("kernel-cachyos-lto", "secure-boot-mok"),
        ("kernel-cachyos-gcc", "secure-boot-mok"),
        ("kernel-cachyos-lts", "secure-boot-mok"),
        ("kernel-cachyos-default", "secure-boot-mok"),
    ] {
        assert_eq!(entry(id).signed_by.as_deref(), Some(key), "{id}");
        assert!(place(key) < place(id), "{id}");
    }
    let signed = catalogue.modifications.iter();
    assert_eq!(signed.filter(|m| m.signed_by.is_some()).count(), 8);
    // What undoes another one never comes with it.
    for (id, undone) in [
        ("kernel-fedora-default", "kernel-cachyos-default"),
        ("kernel-cachyos-default", "kernel-fedora-default"),
        ("akmods-key-removal", "secure-boot-mok"),
        ("akmods-key-removal", "kernel-cachyos-local-signing"),
    ] {
        assert!(entry(id).conflicts.iter().any(|other| other == undone));
    }
    // The removal of the local key ends what rules these drivers out. It never comes by itself, nor
    // before them.
    let removal = entry("akmods-key-removal");
    assert!(!removal.default && removal.mode == Mode::Optional);
    for id in ["nvidia-signed", "nvidia-signed-580xx"] {
        assert!(entry(id).when_none.iter().all(|d| removal.when.contains(d)));
        assert!(removal.requires_if_nvidia.iter().any(|other| other == id));
        assert!(place(id) < place(&removal.id));
    }
}

#[test]
fn an_essential_modification_only_requires_essential_ones() {
    for field in ["requires", "requires_any", "requires_if_nvidia"] {
        let requires = format!("{field} = [\"update\", \"key\"]");
        let source = |mode| {
            catalogue(&[
                ("update", "essential", ""),
                ("key", "auto", ""),
                ("terra", mode, &requires),
            ])
        };
        let rule = Rule::EssentialNeedsRefusable {
            field: field.into(),
            id: "key".into(),
        };
        assert_eq!(violations(&source("essential")), [of("terra", rule)]);
        assert_eq!(violations(&source("auto")), []);
    }
}

/// A leftover with these fields, after a modification named `steam`.
fn with_leftovers(leftovers: &[&str]) -> String {
    let mut source = catalogue(&[("steam", "auto", "")]);
    for fields in leftovers {
        source.push_str(&format!("[[leftover]]\n{fields}\n"));
    }
    source
}

fn leftover(id: &str, rule: Rule) -> (Place, Rule) {
    (Place::Leftover(id.into()), rule)
}

#[test]
fn refuses_leftovers_whose_identifier_is_already_used() {
    let fields =
        |id: &str| format!("id = \"{id}\"\ntitle = \"\"\nexplanation = \"\"\ncheck = \"\"");
    let accepted = with_leftovers(&[&fields("lha"), &fields("unace")]);
    assert_eq!(violations(&accepted), []);
    for id in ["steam", "lha"] {
        let source = with_leftovers(&[&fields("lha"), &fields(id)]);
        assert_eq!(violations(&source), [leftover(id, Rule::DuplicateId)]);
    }
}

#[test]
fn refuses_leftovers_with_unknown_missing_or_wrong_fields() {
    const FIELDS: [&str; 4] = [
        "id = \"lha\"",
        "title = \"\"",
        "explanation = \"\"",
        "check = \"\"",
    ];
    let source = with_leftovers(&[&[&FIELDS[..], &["windows = \"\""]].concat().join("\n")]);
    let field = "windows".into();
    assert_eq!(
        violations(&source),
        [leftover("lha", Rule::UnknownField { field })]
    );
    for (index, field) in ["id", "title", "explanation", "check"].iter().enumerate() {
        let mut fields = FIELDS.to_vec();
        fields.remove(index);
        let name = if *field == "id" { "#1" } else { "lha" };
        let field = field.to_string();
        assert_eq!(
            violations(&with_leftovers(&[&fields.join("\n")])),
            [leftover(name, Rule::MissingField { field })]
        );
    }
    let source = with_leftovers(&[&FIELDS.join("\n").replace("check = \"\"", "check = 1")]);
    let message = load_catalogue(&source).unwrap_err().to_string();
    assert!(
        message.starts_with("1 error\n- leftover lha: invalid `check`: "),
        "{message}"
    );
}

#[test]
fn refuses_a_leftover_in_a_group_that_does_not_exist() {
    let fields = "id = \"foreign\"\ntitle = \"\"\nexplanation = \"\"\ncheck = \"\"";
    let source = |group: &str| {
        let mut source = catalogue(&[("driver", "auto", "choice = \"nvidia\"")]);
        source.push_str(&format!("[[leftover]]\n{fields}\nchoice = \"{group}\"\n"));
        source
    };
    assert_eq!(violations(&source("nvidia")), []);
    let rule = Rule::UnknownReference {
        field: "choice".into(),
        id: "nvdia".into(),
    };
    assert_eq!(violations(&source("nvdia")), [leftover("foreign", rule)]);
}

#[test]
fn refuses_a_leftover_that_conflicts_with_nothing_known() {
    let fields = "id = \"foreign\"\ntitle = \"\"\nexplanation = \"\"\ncheck = \"\"";
    let source = |ids: &str| with_leftovers(&[&format!("{fields}\nconflicts = [{ids}]")]);
    assert_eq!(violations(&source("\"steam\"")), []);
    let rule = Rule::UnknownReference {
        field: "conflicts".into(),
        id: "entry".into(),
    };
    assert_eq!(
        violations(&source("\"steam\", \"entry\"")),
        [leftover("foreign", rule)]
    );
}

#[test]
fn an_entry_without_identifier_is_not_a_duplicate() {
    let source = with_leftovers(&["title = \"\"\nexplanation = \"\"\ncheck = \"\""])
        .replace("id = \"steam\"\n", "");
    let missing = || Rule::MissingField { field: "id".into() };
    assert_eq!(
        violations(&source),
        [of("#1", missing()), leftover("#1", missing())]
    );
}

#[test]
fn a_leftover_is_only_replaced_by_a_modification_that_exists() {
    let fields = |id: &str, by: &str| {
        format!(
            "id = \"{id}\"\ntitle = \"\"\nexplanation = \"\"\ncheck = \"\"\nreplaced_by = \"{by}\""
        )
    };
    assert_eq!(
        violations(&with_leftovers(&[&fields("old-steam", "steam")])),
        []
    );
    // Another leftover replaces nothing.
    for by in ["steam-flatpak", "old-steam"] {
        let source = with_leftovers(&[&fields("old-steam", "steam"), &fields("lha", by)]);
        let (field, id) = ("replaced_by".into(), by.into());
        assert_eq!(
            violations(&source),
            [leftover("lha", Rule::UnknownReference { field, id })]
        );
    }
}

#[test]
fn a_leftover_only_names_modifications_and_detections_that_exist() {
    let fields = |extra: &str| {
        let common = "id = \"foreign\"\ntitle = \"\"\nexplanation = \"\"\ncheck = \"\"";
        with_leftovers(&[&format!("{common}\n{extra}")])
    };
    let whole = |by: &str| fields(&format!("keeps_whole = \"Repo\"\nfiltered_by = \"{by}\""));
    assert_eq!(violations(&whole("steam")), []);
    for (source, field) in [
        (
            fields("replaced_on_request_by = [\"driver\"]"),
            "replaced_on_request_by",
        ),
        (whole("driver"), "filtered_by"),
    ] {
        let (field, id) = (field.to_owned(), "driver".to_owned());
        assert_eq!(
            violations(&source),
            [leftover("foreign", Rule::UnknownReference { field, id })]
        );
    }
}

fn bare(id: &str) -> String {
    format!("id = \"{id}\"\ntitle = \"\"\nexplanation = \"\"\ncheck = \"\"")
}

/// This leftover after `steam` and `fast`, the only member of its group.
fn in_group(fields: &str) -> String {
    let fast = "[[modification]]\nid = \"fast\"\nmode = \"auto\"\nchoice = \"nvidia\"\n\
                title = \"\"\nwindows = \"\"\nsummary = \"\"\ncommands = \"\"\n";
    with_leftovers(&[]) + fast + &format!("[[leftover]]\n{fields}\n")
}

/// A leftover named `lha` with these additional fields.
fn lha(fields: &str) -> String {
    with_leftovers(&[&format!(
        "id = \"lha\"\ntitle = \"\"\nexplanation = \"\"\ncheck = \"\"\n{fields}"
    )])
}

#[test]
fn a_leftover_has_only_one_way_to_end() {
    let ways = [
        (
            "commands",
            "action = \"remove\"\nsummary = \"\"\ncommands = \"\"\nwhen_none = [\"gpu-intel\"]",
        ),
        ("replaced_by", "replaced_by = \"fast\""),
        (
            "replaced_on_request_by",
            "choice = \"nvidia\"\nreplaced_on_request_by = [\"fast\"]",
        ),
        (
            "keeps_whole",
            "keeps_whole = \"Repo\"\nfiltered_by = \"fast\"",
        ),
    ];
    let lha = |fields: &str| in_group(&format!("{}\n{fields}", bare("lha")));
    for (index, (field, way)) in ways.iter().enumerate() {
        assert_eq!(violations(&lha(way)), [], "{field}");
        for (other_field, other) in &ways[index + 1..] {
            let fields = vec![field.to_string(), other_field.to_string()];
            assert_eq!(
                violations(&lha(&format!("{way}\n{other}"))),
                [leftover("lha", Rule::SeveralOutcomes { fields })]
            );
        }
    }
    let message = load_catalogue(&lha(&format!("{}\n{}", ways[0].1, ways[3].1)));
    assert_eq!(
        message.unwrap_err().to_string(),
        "1 error\n- leftover lha: only one of these fields is possible: `commands`, `keeps_whole`"
    );
}

#[test]
fn a_leftover_is_only_replaced_on_request_by_its_own_group() {
    let source = |choice: &str| {
        let ids = "replaced_on_request_by = [\"fast\", \"steam\"]";
        in_group(&format!("{}\n{choice}\n{ids}", bare("lha")))
    };
    let outside = |id: &str| {
        let (field, id) = ("replaced_on_request_by".into(), id.into());
        leftover("lha", Rule::OutsideGroup { field, id })
    };
    assert_eq!(
        violations(&source("choice = \"nvidia\"")),
        [outside("steam")]
    );
    assert_eq!(violations(&source("")), [outside("fast"), outside("steam")]);
    let message = load_catalogue(&source("choice = \"nvidia\"")).unwrap_err();
    assert_eq!(
        message.to_string(),
        "1 error\n- leftover lha: `replaced_on_request_by` names `steam`, which is not another \
         member of the same `choice` group"
    );
}

/// Otherwise nothing would ever read these fields.
#[test]
fn another_form_is_one_of_software() {
    let source = |fields: &str| {
        let software = "[[modification]]\nid = \"studio\"\nmode = \"optional\"\ndefault = false\n\
                        category = \"software\"\ntitle = \"\"\nwindows = \"\"\nsummary = \"\"\n\
                        commands = \"\"\nuninstall_summary = \"\"\nuninstall_commands = \"\"\n";
        with_leftovers(&[]) + software + &format!("[[leftover]]\n{}\n{fields}\n", bare("lha"))
    };
    for named in [
        "counts_as = \"studio\"",
        "replaced_on_request_by = [\"studio\"]",
        "conflicts = [\"studio\"]",
    ] {
        assert_eq!(violations(&source(named)), [], "{named}");
        let removed = source(&format!("{named}\nremoved_with = \"rm\""));
        assert_eq!(violations(&removed), [], "{named}");
    }
    let outside = |field: &str| {
        let field = field.into();
        leftover("lha", Rule::OtherFormOutsideSoftware { field })
    };
    for (fields, field) in [
        ("counts_as = \"steam\"", "counts_as"),
        ("removed_with = \"rm\"", "removed_with"),
        ("uninstalled_as = \"steam\"", "uninstalled_as"),
        ("uninstalled_as = \"nothing\"", "uninstalled_as"),
        (
            "conflicts = [\"steam\"]\nremoved_with = \"rm\"",
            "removed_with",
        ),
    ] {
        assert_eq!(violations(&source(fields)), [outside(field)], "{fields}");
    }
    // Its commands remove this form, or the user does.
    let form = "replaced_on_request_by = [\"studio\"]\nuninstalled_as = \"studio\"";
    assert_eq!(violations(&source(form)), []);
    let fields = vec!["removed_with".into(), "uninstalled_as".into()];
    assert_eq!(
        violations(&source(&format!("{form}\nremoved_with = \"rm\""))),
        [leftover("lha", Rule::SeveralOutcomes { fields })]
    );
    let message = load_catalogue(&source("counts_as = \"steam\"")).unwrap_err();
    assert_eq!(
        message.to_string(),
        "1 error\n- leftover lha: `counts_as` is only for another form of software, and this \
         leftover names none"
    );
}

#[test]
fn a_repository_kept_whole_comes_with_what_filters_it() {
    for (fields, missing) in [
        ("keeps_whole = \"Repo\"", "filtered_by"),
        ("filtered_by = \"steam\"", "keeps_whole"),
    ] {
        let field = missing.into();
        assert_eq!(
            violations(&lha(fields)),
            [leftover("lha", Rule::MissingField { field })]
        );
    }
}

#[test]
fn the_commands_of_a_leftover_come_with_what_they_do() {
    for (fields, missing) in [
        ("summary = \"\"\ncommands = \"\"", &["action"][..]),
        ("action = \"remove\"\ncommands = \"\"", &["summary"]),
        ("action = \"remove\"", &["summary", "commands"]),
        // A sentence about nothing, then a condition of nothing.
        ("summary = \"\"", &["action", "commands"]),
        ("when_none = []", &["action", "summary", "commands"]),
    ] {
        let missing = missing.iter().map(|field| {
            let field = field.to_string();
            leftover("lha", Rule::MissingField { field })
        });
        assert_eq!(
            violations(&lha(fields)),
            Vec::from_iter(missing),
            "{fields}"
        );
    }
}

#[test]
fn refuses_an_unknown_action_or_detection_of_a_leftover() {
    for (fields, field) in [
        ("action = \"erase\"\nwhen_none = []", "action"),
        (
            "action = \"remove\"\nwhen_none = [\"gpu-intl\"]",
            "when_none",
        ),
    ] {
        let source = lha(&format!("summary = \"\"\ncommands = \"\"\n{fields}"));
        let message = load_catalogue(&source).unwrap_err().to_string();
        let expected = format!("1 error\n- leftover lha: invalid `{field}`: unknown variant");
        assert!(message.starts_with(&expected), "{message}");
    }
}

#[test]
fn reads_the_packages_that_the_commands_may_remove() {
    let source = catalogue(&[
        (
            "codecs",
            "auto",
            "removes = [\"ffmpeg-free\", \"libx264-*\"]",
        ),
        ("fonts", "auto", ""),
    ]) + "[[leftover]]\nid = \"old\"\ntitle = \"\"\nexplanation = \"\"\ncheck = \"\"\n\
          action = \"remove\"\nsummary = \"\"\ncommands = \"\"\nremoves = [\"old-tool\"]\n";
    let catalogue = load_catalogue(&source).unwrap();
    assert_eq!(
        catalogue.modifications[0].removes,
        ["ffmpeg-free", "libx264-*"]
    );
    assert_eq!(catalogue.modifications[1].removes, [""; 0]);
    let action = catalogue.leftovers[0].own_action().unwrap();
    assert_eq!(action.removes, ["old-tool"]);
}

#[test]
fn refuses_what_cannot_name_a_package_to_remove() {
    // A pattern that could accept every package would switch the control off.
    for name in [
        "",
        "*",
        "-*",
        "*-free",
        "lib*-free",
        "l*",
        "two names",
        "a?c",
        "[ab]cd",
        "vim\n",
    ] {
        let quoted = name.escape_default();
        let source = catalogue(&[("some", "auto", &format!("removes = [\"{quoted}\"]"))]);
        let refused = Rule::InvalidPackageName { name: name.into() };
        assert_eq!(violations(&source), [of("some", refused)], "{name:?}");
    }
    let source = catalogue(&[("some", "auto", "removes = \"vim\"")]);
    assert!(matches!(
        &violations(&source)[..],
        [(_, Rule::InvalidValue { field, .. })] if field == "removes"
    ));
}

#[test]
fn a_leftover_without_commands_removes_nothing() {
    let source = catalogue(&[("some", "auto", "")])
        + "[[leftover]]\nid = \"old\"\ntitle = \"\"\nexplanation = \"\"\ncheck = \"\"\n\
           replaced_by = \"some\"\nremoves = [\"*\"]\n";
    let found = violations(&source);
    let place = Place::Leftover("old".into());
    let name = "*".to_owned();
    assert!(found.contains(&(place.clone(), Rule::InvalidPackageName { name })));
    let fields = vec!["removes".to_owned(), "replaced_by".to_owned()];
    assert!(found.contains(&(place, Rule::SeveralOutcomes { fields })));
}

#[test]
fn an_effect_waits_for_a_restart_or_a_new_session() {
    let loaded = |fields: &str| violations(&catalogue(&[("key", "auto", fields)]));
    assert_eq!(loaded("takes_effect = \"new-session\""), []);
    let pending = "check_pending = \"\"";
    assert_eq!(
        loaded(&format!("takes_effect = \"restart\"\n{pending}")),
        []
    );
    for effect in ["", "takes_effect = \"new-session\"\n"] {
        assert_eq!(
            loaded(&format!("{effect}{pending}")),
            [of("key", Rule::CheckPendingWithoutRestart)]
        );
    }
    let needed = "needed_to_start = true";
    assert_eq!(loaded(&format!("takes_effect = \"restart\"\n{needed}")), []);
    assert_eq!(
        loaded(needed),
        [of("key", Rule::NeededToStartWithoutRestart)]
    );
    let off = "check_extensions_off = \"\"";
    assert_eq!(loaded(&format!("user_commands = \"\"\n{off}")), []);
    assert_eq!(
        loaded(off),
        [of("key", Rule::CheckExtensionsOffWithoutUserCommands)]
    );
    let source = catalogue(&[("key", "auto", "takes_effect = \"later\"")]);
    assert_eq!(
        load_catalogue(&source).unwrap_err().to_string(),
        "1 error\n- key: invalid `takes_effect`: unknown variant `later`, expected `restart` or \
         `new-session`"
    );
}

/// A small catalogue where root has nothing to do for these ones.
fn for_the_user(modifications: &[(&str, &str, &str)]) -> String {
    catalogue(modifications).replace("commands = \"\"\n", "user_commands = \"\"\n")
}

#[test]
fn the_commands_of_the_session_are_enough() {
    let loaded = load_catalogue(&for_the_user(&[("menu", "auto", "")])).unwrap();
    let menu = &loaded.modifications[0];
    assert_eq!(menu.commands, None);
    assert_eq!(menu.user_commands.as_deref(), Some(""));

    // For an uninstallation too, whatever installed it.
    let software = "default = false\ncategory = \"software\"\nuninstall_summary = \"\"\n";
    let store = |commands: &str| {
        let fields = format!("{software}{commands} = \"\"");
        violations(&catalogue(&[("store", "optional", &fields)]))
    };
    assert_eq!(store("uninstall_commands"), []);
    assert_eq!(store("uninstall_user_commands"), []);
    assert_eq!(
        violations(&catalogue(&[("store", "optional", software)])),
        [of("store", Rule::SoftwareWithoutUninstallation)]
    );
    let field = "uninstall_user_commands".into();
    let tool = catalogue(&[("tool", "auto", "uninstall_user_commands = \"\"")]);
    assert_eq!(
        violations(&tool),
        [of("tool", Rule::UninstallationOutsideSoftware { field })]
    );
}

/// Root would never read them: they would be ignored in silence.
#[test]
fn what_is_only_for_root_needs_root_commands() {
    for (field, value) in [
        ("check_needs_root", "true"),
        ("mok_request", "\"\""),
        ("removes", "[\"menu\"]"),
        ("takes_effect", "\"restart\""),
    ] {
        let fields = format!("{field} = {value}");
        assert_eq!(violations(&catalogue(&[("menu", "auto", &fields)])), []);
        let field = field.into();
        assert_eq!(
            violations(&for_the_user(&[("menu", "auto", &fields)])),
            [of("menu", Rule::RootFieldWithoutCommands { field })]
        );
    }
    let next_session = "takes_effect = \"new-session\"";
    assert_eq!(
        violations(&for_the_user(&[("menu", "auto", next_session)])),
        []
    );
    let software = "default = false\ncategory = \"software\"\nuninstall_summary = \"\"\n\
                    uninstall_user_commands = \"\"\nuninstall_removes = [\"store\"]";
    let source = catalogue(&[("store", "optional", software)]);
    assert_eq!(
        load_catalogue(&source).unwrap_err().to_string(),
        "1 error\n- store: `uninstall_removes` is only for what root runs, and it has no commands \
         for root"
    );
}

/// Root goes first, with a single password.
#[test]
fn root_never_waits_for_the_session() {
    let menu = for_the_user(&[("menu", "auto", "")]);
    for field in ["requires", "requires_any", "requires_if_nvidia"] {
        let needs = format!("{field} = [\"menu\"]");
        let after = |source: String| {
            let added = source.replace("format = 1\n", "");
            load_catalogue(&format!("{menu}{added}"))
        };
        assert!(after(for_the_user(&[("theme", "auto", &needs)])).is_ok());
        let error = after(catalogue(&[("theme", "auto", &needs)])).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!(
                "1 error\n- theme: `{field}` names `menu`, which only runs in the session, after \
                 the commands of root"
            )
        );
    }
}

/// Every role, each on its own entry: the steps of the decision, then what the machine may have.
fn with_roles(modifications: &[&str], leftovers: &[&str]) -> String {
    let entries: Vec<_> = modifications
        .iter()
        .enumerate()
        .map(|(index, role)| (format!("m{index}"), format!("role = \"{role}\"")))
        .collect();
    let entries: Vec<_> = entries
        .iter()
        .map(|(id, fields)| (id.as_str(), "auto", fields.as_str()))
        .collect();
    let mut source = catalogue(&entries);
    for (index, role) in leftovers.iter().enumerate() {
        source.push_str(&format!(
            "[[leftover]]\nid = \"l{index}\"\ntitle = \"\"\nexplanation = \"\"\ncheck = \"\"\n\
             role = \"{role}\"\n"
        ));
    }
    source
}

const ROLES: [&str; 14] = [
    "enrol-universal-blue-key",
    "enrol-local-key",
    "performance-driver",
    "performance-driver-580xx",
    "protected-driver",
    "protected-driver-580xx",
    "fedora-by-default",
    "install-cachyos-lto",
    "install-cachyos-gcc",
    "install-cachyos-lts",
    "sign-cachyos",
    "cachyos-by-default",
    "remove-local-key",
    "add-eac-entry",
];
const LEFTOVER_ROLES: [&str; 2] = ["other-cachyos", "other-driver"];

#[test]
fn each_role_has_one_entry() {
    assert_eq!(violations(&with_roles(&ROLES, &LEFTOVER_ROLES)), []);

    for missing in ROLES {
        let others: Vec<_> = ROLES.into_iter().filter(|role| *role != missing).collect();
        let role = missing.into();
        assert_eq!(
            violations(&with_roles(&others, &LEFTOVER_ROLES)),
            [(Place::WholeFile, Rule::MissingRole { role })]
        );
    }
    let source = with_roles(&ROLES, &LEFTOVER_ROLES[..1]);
    assert_eq!(
        load_catalogue(&source).unwrap_err().to_string(),
        "1 error\n- no entry has the role `other-driver`"
    );

    let twice: Vec<_> = ROLES.into_iter().chain(["sign-cachyos"]).collect();
    let source = with_roles(&twice, &LEFTOVER_ROLES);
    let role = "sign-cachyos".into();
    assert_eq!(
        violations(&source),
        [of("m14", Rule::DuplicateRole { role })]
    );
    assert_eq!(
        load_catalogue(&source).unwrap_err().to_string(),
        "1 error\n- m14: another entry already has the role `sign-cachyos`"
    );
    let twice = ["other-cachyos", "other-driver", "other-driver"];
    let role = "other-driver".into();
    let place = Place::Leftover("l2".into());
    assert_eq!(
        violations(&with_roles(&ROLES, &twice)),
        [(place, Rule::DuplicateRole { role })]
    );
}

#[test]
fn a_role_is_of_its_kind_of_entry() {
    for (modifications, leftovers) in [
        (&["other-driver"][..], &[][..]),
        (&[][..], &["enrol-local-key"][..]),
        (&["performance"][..], &[][..]),
    ] {
        let found = violations(&with_roles(modifications, leftovers));
        let is_refused =
            |rule: &Rule| matches!(rule, Rule::InvalidValue { field, .. } if field == "role");
        assert!(found.iter().any(|(_, rule)| is_refused(rule)), "{found:?}");
    }
}

/// The small catalogues of the tests say nothing of the kernel, the driver and the key. The one of
/// Pixodrome does: see `real_catalogue.rs`.
#[test]
fn a_catalogue_without_any_role_is_accepted() {
    assert_eq!(violations(&catalogue(&[("some", "auto", "")])), []);
}

/// A modification that only runs in the session, with these fields.
fn with_a_file(fields: &str) -> String {
    format!(
        "format = 1\n[[modification]]\nid = \"launcher\"\nmode = \"auto\"\ntitle = \"\"\n\
         windows = \"\"\nsummary = \"\"\nuser_commands = \"\"\n{fields}\n"
    )
}

const FILE: &str = "guided = \"downloaded-file\"\nfile_page = \"https://launcher.example/\"\n\
                    file_names = [\"Launcher*.AppImage\"]\ncheck_file = \"\"\n";

#[test]
fn a_downloaded_file_has_its_page_its_names_and_its_check() {
    assert_eq!(violations(&with_a_file(FILE)), []);
    let missing = |field: &str| {
        let field = field.into();
        of("launcher", Rule::MissingField { field })
    };
    assert_eq!(
        violations(&with_a_file("guided = \"downloaded-file\"")),
        ["file_page", "file_names", "check_file"].map(missing)
    );
}

#[test]
fn only_a_downloaded_file_has_these_fields() {
    for guided in ["guided = \"mok-screen\"", ""] {
        let field = "file_page".into();
        assert_eq!(
            violations(&with_a_file(&format!(
                "{guided}\nfile_page = \"https://a.example/\""
            ))),
            [of("launcher", Rule::FileFieldOutsideGuidedStep { field })]
        );
    }
}

/// docs/adr/0013: nothing proves where it comes from.
#[test]
fn root_never_receives_a_downloaded_file() {
    let source = with_a_file(&format!("{FILE}commands = \"\""));
    assert_eq!(
        violations(&source),
        [of("launcher", Rule::DownloadedFileForRoot)]
    );
}

#[test]
fn refuses_a_page_that_a_browser_cannot_trust_and_names_that_find_nothing() {
    for (field, right, wrong) in [
        (
            "file_page",
            "https://launcher.example/",
            "http://launcher.example/",
        ),
        (
            "file_page",
            "https://launcher.example/",
            "https://launcher.example/ --help",
        ),
        ("file_page", "https://launcher.example/", "https://"),
        ("file_names", "Launcher*.AppImage", "Downloads/Launcher"),
        ("file_names", "[\"Launcher*.AppImage\"]", "[]"),
    ] {
        let source = with_a_file(&FILE.replace(right, wrong));
        let found = violations(&source);
        assert!(
            matches!(&found[..], [(_, Rule::InvalidValue { field: found, .. })] if found == field),
            "{wrong}: {found:?}"
        );
    }
}

/// What a license adds to [`FILE`].
const LICENSE: &str = "space_needed = \"\"\nprepare_file = \"\"\n\
                       accepted_license = \"~/.local/share/launcher/license.txt\"\n";

#[test]
fn a_license_says_how_to_read_it_and_where_its_accepted_text_stays() {
    assert_eq!(violations(&with_a_file(&format!("{FILE}{LICENSE}"))), []);
    let fields = ["space_needed", "prepare_file", "accepted_license"];
    for line in LICENSE.lines() {
        let others = fields.iter().filter(|field| !line.starts_with(**field));
        let missing = others.map(|field| {
            let field = field.to_string();
            of("launcher", Rule::MissingField { field })
        });
        assert_eq!(
            violations(&with_a_file(&format!("{FILE}{line}"))),
            Vec::from_iter(missing)
        );
    }
}

#[test]
fn a_license_comes_with_a_downloaded_file_only() {
    let refused = ["space_needed", "prepare_file", "accepted_license"].map(|field| {
        let field = field.into();
        of("launcher", Rule::FileFieldOutsideGuidedStep { field })
    });
    for guided in ["guided = \"mok-screen\"\n", ""] {
        let source = with_a_file(&format!("{guided}{LICENSE}"));
        assert_eq!(violations(&source), refused);
    }
}
