//! Which catalogues are refused, and what the refusal names.

use pixodrome_engine::{CatalogueError, Place, Rule, Violation, load_catalogue};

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
        (
            "auto",
            "choice = \"driver\"\ndefault_when = [\"secureboot\"]",
            "default_when",
            "secureboot",
        ),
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
        "requires_if_secure_boot",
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
    for field in [
        "requires",
        "requires_any",
        "requires_if_secure_boot",
        "requires_if_nvidia",
    ] {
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
fn replaces_only_another_member_of_its_group() {
    let group = |replaces: &str| {
        catalogue(&[
            ("some", "auto", &format!("choice = \"g\"\n{replaces}")),
            ("other", "auto", "choice = \"g\""),
            ("third", "auto", ""),
        ])
    };
    let field = || "replaces".to_owned();
    assert_eq!(violations(&group("replaces = [\"other\"]")), []);
    for id in ["some", "third"] {
        let (field, id) = (field(), id.to_owned());
        assert_eq!(
            violations(&group(&format!("replaces = [\"{id}\"]"))),
            [of("some", Rule::OutsideGroup { field, id })]
        );
    }
    let (field, id) = (field(), "none".into());
    assert_eq!(
        violations(&group("replaces = [\"none\"]")),
        [of("some", Rule::UnknownReference { field, id })]
    );
}

#[test]
fn undoes_only_what_it_conflicts_with() {
    let both = |undoes: &str| {
        catalogue(&[
            (
                "some",
                "auto",
                &format!("conflicts = [\"other\"]\n{undoes}"),
            ),
            ("other", "auto", "conflicts = [\"some\"]"),
            ("third", "auto", ""),
        ])
    };
    assert_eq!(violations(&both("undoes = [\"other\"]")), []);
    let id = "third".into();
    assert_eq!(
        violations(&both("undoes = [\"other\", \"third\"]")),
        [of("some", Rule::UndoneWithoutConflict { id })]
    );
    let (field, id) = ("undoes".into(), "none".into());
    assert_eq!(
        violations(&both("undoes = [\"none\"]")),
        [of("some", Rule::UnknownReference { field, id })]
    );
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
fn needs_a_choice_group_for_default_when() {
    let fields = "default = false\ndefault_when = [\"secure-boot\"]";
    let source = catalogue(&[("signed", "optional", fields)]);
    assert_eq!(
        violations(&source),
        [of("signed", Rule::DefaultWhenWithoutChoice)]
    );
    let fields = format!("{fields}\nchoice = \"nvidia\"");
    let source = catalogue(&[("signed", "optional", &fields)]);
    assert_eq!(violations(&source), []);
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

#[test]
fn accepts_the_real_catalogue() {
    let source = include_str!("../../../modifications.toml");
    if let Err(error) = load_catalogue(source) {
        panic!("{error}");
    }
}

#[test]
fn an_essential_modification_only_requires_essential_ones() {
    for field in [
        "requires",
        "requires_any",
        "requires_if_secure_boot",
        "requires_if_nvidia",
    ] {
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

#[test]
fn a_modification_only_prefers_one_of_its_alternative_prerequisites() {
    let source = |fields: &str| {
        catalogue(&[
            ("key", "auto", ""),
            ("mok", "auto", ""),
            ("other", "auto", ""),
            ("driver", "auto", fields),
        ])
    };
    for field in ["requires_any", "requires_if_secure_boot"] {
        let prefers = |id: &str| {
            let when = "prefers_when = [\"unknown-mok\"]";
            source(&format!(
                "{field} = [\"key\", \"mok\"]\nprefers = [\"{id}\"]\n{when}"
            ))
        };
        assert_eq!(violations(&prefers("mok")), []);
        for id in ["other", "nothing"] {
            let rule = Rule::NotAnAlternative { id: id.into() };
            assert_eq!(violations(&prefers(id)), [of("driver", rule)]);
        }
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
    assert_eq!(violations(&fields("prefers = [\"steam\"]")), []);
    let whole = |by: &str| fields(&format!("keeps_whole = \"Repo\"\nfiltered_by = \"{by}\""));
    assert_eq!(violations(&whole("steam")), []);
    for (source, field) in [
        (fields("prefers = [\"driver\"]"), "prefers"),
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
    let preference = "prefers = [\"steam\"]\nprefers_when = ";
    assert_eq!(violations(&fields(&format!("{preference}[\"uefi\"]"))), []);
    let message = load_catalogue(&fields(&format!("{preference}[\"moon\"]")));
    let message = message.unwrap_err().to_string();
    let start = "1 error\n- leftover foreign: invalid `prefers_when`: ";
    assert!(message.starts_with(start), "{message}");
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
fn what_lifts_an_exclusion_ends_a_detection_of_it_and_only_comes_with_it() {
    let source = |signed: &str, removal: &str| {
        catalogue(&[
            ("other", "auto", ""),
            ("signed", "auto", signed),
            ("removal", "auto", removal),
        ])
    };
    let when_none = "when_none = [\"unknown-mok\"]";
    let signed = format!("{when_none}\nruled_out_unless = \"removal\"");
    let (on_demand, after) = ("on_demand = true", "requires_any = [\"signed\"]");
    let if_nvidia = "requires_if_nvidia = [\"signed\"]";
    let when = "when = [\"unknown-mok\"]";
    let removal = [on_demand, if_nvidia, when].join("\n");
    assert_eq!(violations(&source(&signed, &removal)), []);
    let removal = [on_demand, after, when].join("\n");
    assert_eq!(violations(&source(&signed, &removal)), []);
    // Or only if the user asks for it.
    let optional = |default| {
        let source = source(&signed, &[after, when, default].join("\n"));
        source.replace(
            "id = \"removal\"\nmode = \"auto\"",
            "id = \"removal\"\nmode = \"optional\"",
        )
    };
    assert_eq!(violations(&optional("default = false")), []);
    let id = "removal".into();
    assert_eq!(
        violations(&optional("default = true")),
        [of("signed", Rule::CannotLift { id })]
    );

    let refused = || {
        [of(
            "signed",
            Rule::CannotLift {
                id: "removal".into(),
            },
        )]
    };
    let nothing_to_lift = "ruled_out_unless = \"removal\"";
    assert_eq!(violations(&source(nothing_to_lift, &removal)), refused());
    for removal in [
        [on_demand, after, "when = [\"uefi\"]"],
        // It could come by itself, for something else, or first.
        [after, when, ""],
        [on_demand, when, "requires_any = [\"other\"]"],
    ] {
        let source = source(&signed, &removal.join("\n"));
        assert_eq!(violations(&source), refused(), "{removal:?}");
        assert_eq!(
            load_catalogue(&source).unwrap_err().to_string(),
            "1 error\n- signed: `ruled_out_unless` names `removal`, which must never come by itself, need \
             this one, and name in `when` a detection of its `when_none`"
        );
    }

    let unknown = format!("{when_none}\nruled_out_unless = \"nothing\"");
    let (field, id) = ("ruled_out_unless".into(), "nothing".into());
    assert_eq!(
        violations(&source(&unknown, &removal)),
        [of("signed", Rule::UnknownReference { field, id })]
    );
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
