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
const TAKE_A_PHOTO: &str = "Take a photo of the steps below, or write them down";
const NOT_TRIED: &str = "This path comes from documentation about this brand. Pixodrome has not \
     tried it on a real computer, and the names may differ on yours.";

/// What the firmware menus of a brand call the way to the Setup Mode.
struct Path {
    /// From the first screen to the choice that erases the PK.
    steps: &'static [&'static str],
    /// What must not be chosen, and what it would do.
    avoid: &'static str,
    /// The beginning of a warning, if these steps erase the list of forbidden programs
    /// too, or may do so.
    erases_dbx: Option<&'static str>,
    /// From the first screen to the choice that turns Secure Boot on, if a source
    /// names it.
    secure_boot: Option<&'static [&'static str]>,
    /// The same way without a personal key, in both directions.
    switch: Option<Switch>,
}

/// The setting that turns Secure Boot on or off.
struct Switch {
    open: &'static str,
    on: &'static str,
    off: &'static str,
}

const ANY_SWITCH: Switch = Switch {
    open: "Open \"Secure Boot\", often in \"Security\" or \"Boot\". You may first have to show the \
           advanced settings, often with F7.",
    on: "Turn Secure Boot on.",
    off: "Turn Secure Boot off.",
};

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
        styles.paint(Style::Action, TAKE_A_PHOTO)
    )?;
    if is_risky {
        writeln!(
            output,
            "{}: {SETUP_MODE_RISK}. Look for your model on the support site of Dell first. If the \
             firmware can erase the PK alone, leave the other keys: Dell describes this black \
             screen after erasing all of them, or the one called \"Microsoft Corporation UEFI CA \
             2011\". But Dell does not say that erasing the PK alone is safe. If Windows uses \
             BitLocker, turn it off first, as Dell advises.\n\n\
             {}, which restores the factory keys, so without your personal key:\n\
             - black screen, with a light that blinks 3 times in amber, then 2 times in white: \
             connect the monitor to the output of the motherboard, not to the graphics card. In \
             the BIOS, open \"Security\", set \"Secure Boot\" and \"Custom Mode\" to \"Enabled\", choose \
             \"Reset All Keys\", then \"Yes\", and save. Then connect the monitor to the graphics \
             card again.\n\
             - \"No Bootable Device\", or \"Windows Boot Manager has been blocked by the current \
             security policy\": in the BIOS, turn Secure Boot off, choose \"Reset All Keys\" in \
             \"Expert Key Management\", then turn Secure Boot on again in \"Deployed Mode\". Then \
             update the BIOS.\n",
            styles.paint(Style::Warning, "Your computer may no longer start"),
            styles.paint(
                Style::Action,
                "If it does not start, this is the repair that Dell gives"
            )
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
    if let Some(erases) = path.erases_dbx {
        writeln!(
            output,
            "{}, the list of programs known to be unsafe: Secure Boot then no longer refuses them, and \
             Pixodrome does not put it back. An update called \"UEFI dbx\", in Software or Discover, \
             may do so: Pixodrome has not checked.",
            styles.paint(Style::Warning, erases)
        )?;
    }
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
        styles.paint(Style::Action, TAKE_A_PHOTO)
    )?;
    let path = path(brand).secure_boot;
    let last = "Save and exit, often with F10. Back in Fedora, run Pixodrome again: it checks \
                whether Secure Boot is on.";
    let steps = [OPEN_SETTINGS].into_iter();
    let steps = steps.chain(path.unwrap_or(ANY_SECURE_BOOT_PATH).iter().copied());
    let steps: Vec<_> = steps.chain([last]).map(String::from).collect();
    write_numbered(output, styles, &steps)?;
    writeln!(
        output,
        "\n{} {KEEP_KEY}",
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

/// How the user turns Secure Boot on or off, to be read just before the restart.
/// `changed` if Pixodrome has just prepared this computer for it. A personal key must
/// stay in the firmware.
pub fn write_change_steps(
    output: &mut dyn Write,
    styles: Styles,
    brand: Option<Brand>,
    turn_on: bool,
    changed: bool,
    has_personal_key: bool,
) -> io::Result<()> {
    let title = if turn_on {
        "To turn Secure Boot on"
    } else {
        "To turn Secure Boot off"
    };
    let title = styles.paint(Style::Action, title);
    if changed {
        writeln!(output, "\n{title}: this computer is ready for it.")?;
    } else {
        writeln!(
            output,
            "\n{title}: this plan was not applied, and nothing was changed."
        )?;
    }
    writeln!(
        output,
        "\n{}: have your BitLocker recovery key at hand, and suspend BitLocker in Windows. \
         Otherwise Windows may ask for that key. Have your LUKS recovery key at hand too, if an \
         encrypted disk opens without a password.\n\n\
         {}: you will not see them in the firmware settings.\n",
        styles.paint(
            Style::Action,
            "Before that, if this computer also has Windows"
        ),
        styles.paint(Style::Action, TAKE_A_PHOTO)
    )?;
    let path = path(brand);
    let is_sourced = path.switch.is_some();
    let switch = path.switch.unwrap_or(ANY_SWITCH);
    let setting = if turn_on { switch.on } else { switch.off };
    let steps = [
        OPEN_SETTINGS.into(),
        switch.open.into(),
        format!("{setting} Change nothing else, and leave the keys as they are."),
        "Save and exit, often with F10.".into(),
        "Back in Fedora, run Pixodrome again: it reads the new state, and its plan follows it."
            .into(),
    ];
    write_numbered(output, styles, &steps)?;
    writeln!(output)?;
    if has_personal_key {
        writeln!(
            output,
            "{} {KEEP_KEY}",
            styles.paint(Style::Warning, "Do not restore")
        )?;
    }
    if turn_on {
        writeln!(
            output,
            "If Fedora does not start any more, turn Secure Boot off again in the same place."
        )?;
    }
    if is_sourced {
        writeln!(output, "{NOT_TRIED}")?;
    }
    writeln!(
        output,
        "If you do not find these choices, leave without saving: nothing changes, and Fedora \
         starts as before."
    )
}

const KEEP_KEY: &str = "the factory keys, even if the firmware offers it: that would erase your \
     personal key. This choice may be called \"Restore Factory Keys\", \"Reset All Keys\", \"Install \
     Default Secure Boot Keys\", \"Enroll all Factory Default keys\" or \"Restore Secure Boot to \
     Factory Settings\".";

const ANY_SECURE_BOOT_PATH: &[&str] = &[
    "Open \"Secure Boot\", often in \"Security\" or \"Boot\". You may first have to show the advanced \
     settings, often with F7.",
    "Turn Secure Boot on. If there is a \"Secure Boot Mode\", leave it on \"Custom\".",
];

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
            erases_dbx: Some("This may also erase the dbx"),
            secure_boot: Some(&[
                "Press F7 for \"Advanced Mode\", then open \"Boot\" and \"Secure Boot\".",
                "Set \"OS Type\" to \"Windows UEFI mode\", even for Fedora: \"Other OS\" turns Secure \
                 Boot off. Leave \"Secure Boot Mode\" on \"Custom\".",
            ]),
            switch: Some(Switch {
                open: "Press F7 for \"Advanced Mode\", then open \"Boot\" and \"Secure Boot\".",
                on: "Set \"OS Type\" to \"Windows UEFI mode\", even for Fedora.",
                off: "Set \"OS Type\" to \"Other OS\".",
            }),
        },
        Some(Brand::AsusLaptop) => Path {
            steps: &[
                "Press F7 for the advanced settings, then open \"Security\" and \"Secure Boot\".",
                "Open \"Key Management\".",
                "Choose \"Reset To Setup Mode\", then \"Yes\".",
            ],
            avoid: "\"Restore Factory Keys\", even if the firmware offers it: that puts the PK back \
                    and leaves Setup Mode",
            erases_dbx: Some("This may also erase the dbx"),
            secure_boot: Some(&[
                "Press F7 for the advanced settings, then open \"Security\" and \"Secure Boot\".",
                "Set \"Secure Boot Control\" to \"Enabled\".",
            ]),
            switch: Some(Switch {
                open: "Press F7 for the advanced settings, then open \"Security\" and \"Secure Boot\".",
                on: "Set \"Secure Boot Control\" to \"Enabled\".",
                off: "Turn \"Secure Boot Control\" off.",
            }),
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
            erases_dbx: Some("This also erases the dbx"),
            secure_boot: Some(&[
                "Press F7 for the advanced mode, then open \"Settings\", \"Security\" and \"Secure \
                 Boot\".",
                "Turn \"Secure Boot\" on. Leave \"Secure Boot Mode\" on \"Custom\": \"Standard\" loads \
                 the factory keys.",
            ]),
            switch: Some(Switch {
                open: "Press F7 for the advanced mode, then open \"Settings\", \"Security\" and \"Secure Boot\".",
                on: "Turn \"Secure Boot\" on.",
                off: "Turn \"Secure Boot\" off.",
            }),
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
            erases_dbx: None,
            secure_boot: None,
            switch: None,
        },
        Some(Brand::Thinkpad) => Path {
            steps: &[
                "Open \"Security\", then \"Secure Boot\". Leave \"Secure Boot\" on.",
                "Choose \"Reset to Setup Mode\", and confirm.",
            ],
            avoid: "\"Clear All Secure Boot Keys\", which also erases the list of forbidden \
                    programs, nor \"Restore Factory Keys\", which puts the PK back and leaves Setup \
                    Mode",
            erases_dbx: None,
            secure_boot: Some(&[
                "Open \"Security\", then \"Secure Boot\".",
                "Turn \"Secure Boot\" on.",
            ]),
            switch: Some(Switch {
                open: "Open \"Security\", then \"Secure Boot\".",
                on: "Turn \"Secure Boot\" on.",
                off: "Turn \"Secure Boot\" off.",
            }),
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
            erases_dbx: None,
            secure_boot: Some(&[
                "Open \"Administer Secure Boot\".",
                "Turn \"Enforce Secure Boot\" on.",
            ]),
            switch: Some(Switch {
                open: "Open \"Administer Secure Boot\".",
                on: "Turn \"Enforce Secure Boot\" on.",
                off: "Turn \"Enforce Secure Boot\" off.",
            }),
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
            avoid: "\"Restore Factory Keys\", \"Reset All Keys\", \"Install Default Secure Boot \
                    Keys\" or \"Enroll all Factory Default keys\", even if the firmware offers it: \
                    that puts the PK back and leaves Setup Mode",
            erases_dbx: None,
            secure_boot: None,
            switch: None,
        },
    }
}
