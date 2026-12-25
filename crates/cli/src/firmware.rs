//! The steps to follow in the settings of the firmware, where Pixodrome is no
//! longer there to help. The sources of each path are in
//! `documentations/secure-boot-eac.md`.

use std::io::{self, Write};

use pixodrome_engine::Brand;

use crate::apply::write_numbered;
use crate::style::{Style, Styles};
use crate::text::{SETUP_MODE_RISK, with_dependents};

const OPEN_SETTINGS: &str = "Restart into the firmware settings, also called BIOS: answer the \
     question below, or later run systemctl reboot --firmware-setup.";
const NOT_TRIED: &str = "This path comes from documentation about this brand. Pixodrome has not \
     tried it on a real computer, and the names may differ on yours.";

/// What the firmware menus of a brand call the way to the Setup Mode.
struct Path {
    /// From the first screen to the choice that erases the PK.
    steps: &'static [&'static str],
    /// What must not be chosen, and what it would do.
    avoid: &'static str,
}

/// How to reach the Setup Mode, to be read just before the restart. `key` waits
/// for it, with `dependents`. `is_risky` if this computer may then no longer start.
pub fn write_setup_mode_steps(
    output: &mut dyn Write,
    styles: Styles,
    key: &str,
    dependents: &[String],
    brand: Option<Brand>,
    is_risky: bool,
) -> io::Result<()> {
    let with = with_dependents(dependents);
    writeln!(
        output,
        "\n{}: {key} is set aside{with}. Its key can only be enrolled while the \
         firmware is in Setup Mode. The firmware enters it when its platform key, called PK, is \
         erased, often from a menu called \"Custom Mode\". Custom Mode alone is not Setup Mode.\n\n\
         {}: you will not see them in the \
         firmware settings. Have your BitLocker and LUKS recovery keys at hand too: Windows or an \
         encrypted disk may ask for them.\n",
        styles.paint(Style::Action, "Remaining step"),
        styles.paint(
            Style::Action,
            "Take a photo of the steps below, or write them down"
        )
    )?;
    if is_risky {
        writeln!(
            output,
            "{}: {SETUP_MODE_RISK}. Look for your model on the support site of Dell first. If the \
             firmware can erase the PK alone, leave the other keys: Dell describes this black \
             screen after erasing all of them, or the one called \"Microsoft Corporation UEFI CA \
             2011\".\n",
            styles.paint(Style::Warning, "Your computer may no longer start")
        )?;
    }
    let path = path(brand);
    let last = [
        "Expected result: the firmware shows \"Setup Mode\" or \"Setup\", or no PK any more. \
         Secure Boot is then off: this is normal.",
        match brand {
            Some(Brand::GigabyteDesktop) => {
                "In \"Save & Exit\", choose Fedora under \"Boot Override\". Back in Fedora, run \
                 Pixodrome again: it will offer to enrol the key."
            }
            _ => {
                "Save and exit, often with F10. Back in Fedora, run Pixodrome again: it will offer \
                 to enrol the key."
            }
        },
    ];
    let steps = [OPEN_SETTINGS]
        .into_iter()
        .chain(path.steps.iter().copied());
    let steps: Vec<_> = steps.chain(last).map(String::from).collect();
    write_numbered(output, styles, &steps)?;
    let avoid = styles.paint(Style::Warning, "Do not choose");
    writeln!(output, "\n{avoid} {}.", path.avoid)?;
    if brand.is_some() {
        writeln!(output, "{NOT_TRIED}")?;
    }
    writeln!(
        output,
        "If you do not find these choices, leave without saving: nothing changes, and Fedora \
         starts as before."
    )
}

/// How to turn Secure Boot back on without losing the personal key, to be read just
/// before the restart.
pub fn write_secure_boot_steps(
    output: &mut dyn Write,
    styles: Styles,
    brand: Option<Brand>,
) -> io::Result<()> {
    writeln!(
        output,
        "\n{}: your personal key is enrolled, but this firmware did not turn Secure Boot back on by \
         itself. The computer works without it: do this when you like.\n\n\
         {}: you will not see them in the firmware settings.\n",
        styles.paint(Style::Action, "To turn Secure Boot back on"),
        styles.paint(
            Style::Action,
            "Take a photo of the steps below, or write them down"
        )
    )?;
    let path = secure_boot_path(brand);
    let last = "Save and exit, often with F10. Back in Fedora, run Pixodrome again: it checks \
                whether Secure Boot is on.";
    let steps = [OPEN_SETTINGS].into_iter();
    let steps = steps.chain(path.unwrap_or(ANY_SECURE_BOOT_PATH).iter().copied());
    let steps: Vec<_> = steps.chain([last]).map(String::from).collect();
    write_numbered(output, styles, &steps)?;
    writeln!(
        output,
        "\n{} the factory keys, even if the firmware offers it: that would erase your personal key. \
         This choice may be called \"Restore Factory Keys\", \"Install Default Secure Boot Keys\", \
         \"Enroll all Factory Default keys\" or \"Restore Secure Boot to Factory Settings\".",
        styles.paint(Style::Warning, "Do not restore")
    )?;
    if path.is_some() {
        writeln!(output, "{NOT_TRIED}")?;
    }
    writeln!(
        output,
        "If you do not find these choices, or if Secure Boot is already on there, leave without \
         saving: nothing changes, and Fedora starts as before."
    )
}

const ANY_SECURE_BOOT_PATH: &[&str] = &[
    "Open \"Secure Boot\", often in \"Security\" or \"Boot\". You may first have to show the advanced \
     settings, often with F7.",
    "Turn Secure Boot on. If there is a \"Secure Boot Mode\", leave it on \"Custom\".",
];

/// From the first screen to the choice that turns Secure Boot on, if a source gives
/// its name for this brand.
fn secure_boot_path(brand: Option<Brand>) -> Option<&'static [&'static str]> {
    Some(match brand? {
        Brand::AsusDesktop => &[
            "Press F7 for \"Advanced Mode\", then open \"Boot\" and \"Secure Boot\".",
            "Set \"OS Type\" to \"Windows UEFI mode\", even for Fedora: \"Other OS\" turns Secure Boot \
             off. Leave \"Secure Boot Mode\" on \"Custom\".",
        ],
        Brand::AsusLaptop => &[
            "Press F7 for the advanced settings, then open \"Security\" and \"Secure Boot\".",
            "Set \"Secure Boot Control\" to \"Enabled\".",
        ],
        Brand::MsiDesktop => &[
            "Press F7 for the advanced mode, then open \"Settings\", \"Security\" and \"Secure \
             Boot\".",
            "Turn \"Secure Boot\" on. Leave \"Secure Boot Mode\" on \"Custom\": \"Standard\" loads the \
             factory keys.",
        ],
        Brand::Thinkpad => &[
            "Open \"Security\", then \"Secure Boot\".",
            "Turn \"Secure Boot\" on.",
        ],
        Brand::FrameworkLaptop => &[
            "Open \"Administer Secure Boot\".",
            "Turn \"Enforce Secure Boot\" on.",
        ],
        // No source names the choice.
        Brand::GigabyteDesktop => return None,
    })
}

fn path(brand: Option<Brand>) -> Path {
    match brand {
        Some(Brand::AsusDesktop) => Path {
            steps: &[
                "Press F7 for \"Advanced Mode\", then open \"Boot\" and \"Secure Boot\".",
                "Set \"Secure Boot Mode\" to \"Custom\", then open \"Key Management\".",
                "Choose \"Clear Secure Boot Keys\", then \"Yes\".",
            ],
            avoid: "\"Install Default Secure Boot Keys\", even if the firmware offers it: that puts \
                    the PK back and leaves Setup Mode",
        },
        Some(Brand::AsusLaptop) => Path {
            steps: &[
                "Press F7 for the advanced settings, then open \"Security\" and \"Secure Boot\".",
                "Open \"Key Management\".",
                "Choose \"Reset To Setup Mode\", then \"Yes\".",
            ],
            avoid: "\"Restore Factory Keys\", even if the firmware offers it: that puts the PK back \
                    and leaves Setup Mode",
        },
        Some(Brand::MsiDesktop) => Path {
            steps: &[
                "Press F7 for the advanced mode, then open \"Settings\", \"Security\" and \
                 \"Secure Boot\".",
                "Set \"Secure Boot Mode\" to \"Custom\", then open \"Key Management\".",
                "Set \"Provision Factory Default keys\" to \"Disabled\", or the keys may come back.",
                "Choose \"Delete all Secure Boot variables\", and confirm.",
            ],
            avoid: "\"Enroll all Factory Default keys\", even if the firmware offers it: that puts \
                    the PK back and leaves Setup Mode",
        },
        Some(Brand::GigabyteDesktop) => Path {
            steps: &[
                "Show the \"Advanced Mode\", then open \"Boot\" and \"Secure Boot\".",
                "Set \"Secure Boot Mode\" to \"Custom\".",
                "Choose \"Reset To Setup Mode\", then \"Yes\". If the firmware then asks to reset \
                 without saving, refuse: that would undo it.",
            ],
            avoid: "\"Restore Factory Keys\", even if the firmware offers it: that puts the PK back \
                    and leaves Setup Mode",
        },
        Some(Brand::Thinkpad) => Path {
            steps: &[
                "Open \"Security\", then \"Secure Boot\". Leave \"Secure Boot\" on.",
                "Choose \"Reset to Setup Mode\", and confirm.",
            ],
            avoid: "\"Clear All Secure Boot Keys\", which also erases the list of forbidden \
                    programs, nor \"Restore Factory Keys\", which puts the PK back and leaves Setup \
                    Mode",
        },
        Some(Brand::FrameworkLaptop) => Path {
            steps: &[
                "Open \"Administer Secure Boot\".",
                "Open \"PK Options\", choose to delete, then select each item and confirm \"Delete \
                 this signature\".",
                "Do the same in \"KEK Options\", then in \"DB Options\". Leave the DBX as it is.",
            ],
            avoid: "\"Erase all Secure Boot Settings\": on several models, Fedora can then no longer \
                    read the Secure Boot settings. Nor \"Restore Secure Boot to Factory Settings\", \
                    which puts the PK back and leaves Setup Mode",
        },
        None => Path {
            steps: &[
                "Open \"Secure Boot\", often in \"Security\" or \"Boot\". You may first have to show \
                 the advanced settings, often with F7.",
                "If there is a \"Secure Boot Mode\", set it to \"Custom\". The next choice may then be \
                 in \"Key Management\".",
                "Choose what erases the PK, and confirm. Its name varies: \"Reset to Setup Mode\", \
                 \"Delete PK\" in \"PK Options\", \"Clear Secure Boot Keys\" or \"Delete all Secure \
                 Boot variables\".",
            ],
            avoid: "\"Restore Factory Keys\", \"Install Default Secure Boot Keys\" or \"Enroll all \
                    Factory Default keys\", even if the firmware offers it: that puts the PK back and \
                    leaves Setup Mode",
        },
    }
}
