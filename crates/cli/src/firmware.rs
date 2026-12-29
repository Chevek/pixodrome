//! The steps to follow in the settings of the firmware, where Pixodrome is no
//! longer there to help. The sources of each path are in
//! `documentations/secure-boot.md`.

use std::io::{self, Write};

use pixodrome_engine::Brand;

use crate::apply::write_numbered;
use crate::style::{Style, Styles};
use crate::text::FACTORY_KEYS;

const OPEN_SETTINGS: &str = "Restart into the firmware settings, also called BIOS: answer the \
     question below, or later run systemctl reboot --firmware-setup.";
const TAKE_A_PHOTO: &str = "Take a photo of the steps below, or write them down";
const NOT_TRIED: &str = "This path comes from documentation about this brand. Pixodrome has not \
     tried it on a real computer, and the names may differ on yours.";

/// The setting that turns Secure Boot on or off.
struct Switch {
    open: &'static str,
    on: &'static str,
    off: &'static str,
    /// To add to `on` if the firmware has a personal key, which it must keep.
    with_personal_key: &'static str,
}

const ANY_SWITCH: Switch = Switch {
    open: "Open \"Secure Boot\", often in \"Security\" or \"Boot\". You may first have to show the \
           advanced settings, often with F7.",
    on: "Turn Secure Boot on.",
    off: "Turn Secure Boot off.",
    with_personal_key: " If there is a \"Secure Boot Mode\", leave it on \"Custom\".",
};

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
    let switch = switch(brand);
    let is_sourced = switch.is_some();
    let switch = switch.unwrap_or(ANY_SWITCH);
    let turn_on = format!("{}{}", switch.on, switch.with_personal_key);
    let last = "Save and exit, often with F10. Back in Fedora, run Pixodrome again: it checks \
                whether Secure Boot is on.";
    let steps = [OPEN_SETTINGS, switch.open, &turn_on, last].map(String::from);
    write_numbered(output, styles, &steps)?;
    writeln!(
        output,
        "\n{} {KEEP_KEY} {FACTORY_KEYS}.",
        styles.paint(Style::Warning, "Do not restore")
    )?;
    if is_sourced {
        writeln!(output, "{NOT_TRIED}")?;
    }
    writeln!(
        output,
        "If you do not find these choices, or if Secure Boot is already on there, leave without \
         saving: nothing changes, and Fedora starts as before."
    )
}

/// What the user wants to do with Secure Boot, in the settings of the firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    On,
    Off,
}

pub struct ChangeSteps {
    pub turn: Turn,
    /// Whether Pixodrome has just prepared this computer for it.
    pub is_prepared: bool,
    /// It must stay in the firmware.
    pub has_personal_key: bool,
}

/// How the user turns Secure Boot on or off, to be read just before the restart.
pub fn write_change_steps(
    output: &mut dyn Write,
    styles: Styles,
    brand: Option<Brand>,
    change: &ChangeSteps,
) -> io::Result<()> {
    let ChangeSteps {
        turn,
        is_prepared,
        has_personal_key,
    } = *change;
    let title = match turn {
        Turn::On => "To turn Secure Boot on",
        Turn::Off => "To turn Secure Boot off",
    };
    let title = styles.paint(Style::Action, title);
    if is_prepared {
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
    let switch = switch(brand);
    let is_sourced = switch.is_some();
    let switch = switch.unwrap_or(ANY_SWITCH);
    let setting = match turn {
        Turn::On => switch.on,
        Turn::Off => switch.off,
    };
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
            "{} {KEEP_KEY} {FACTORY_KEYS}.",
            styles.paint(Style::Warning, "Do not restore")
        )?;
    }
    if turn == Turn::On {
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
     personal key.";

/// If a source names it: see `documentations/secure-boot.md`.
fn switch(brand: Option<Brand>) -> Option<Switch> {
    Some(match brand? {
        Brand::AsusDesktop => Switch {
            open: "Press F7 for \"Advanced Mode\", then open \"Boot\" and \"Secure Boot\".",
            on: "Set \"OS Type\" to \"Windows UEFI mode\", even for Fedora.",
            off: "Set \"OS Type\" to \"Other OS\".",
            with_personal_key: " \"Other OS\" turns Secure Boot off. Leave \"Secure Boot Mode\" \
                                    on \"Custom\".",
        },
        Brand::AsusLaptop => Switch {
            open: "Press F7 for the advanced settings, then open \"Security\" and \"Secure Boot\".",
            on: "Set \"Secure Boot Control\" to \"Enabled\".",
            off: "Turn \"Secure Boot Control\" off.",
            with_personal_key: "",
        },
        Brand::MsiDesktop => Switch {
            open: "Press F7 for the advanced mode, then open \"Settings\", \"Security\" and \"Secure Boot\".",
            on: "Turn \"Secure Boot\" on.",
            off: "Turn \"Secure Boot\" off.",
            with_personal_key: " Leave \"Secure Boot Mode\" on \"Custom\": \"Standard\" loads the \
                                    factory keys.",
        },
        Brand::GigabyteDesktop => return None,
        Brand::Thinkpad => Switch {
            open: "Open \"Security\", then \"Secure Boot\".",
            on: "Turn \"Secure Boot\" on.",
            off: "Turn \"Secure Boot\" off.",
            with_personal_key: "",
        },
        Brand::FrameworkLaptop => Switch {
            open: "Open \"Administer Secure Boot\".",
            on: "Turn \"Enforce Secure Boot\" on.",
            off: "Turn \"Enforce Secure Boot\" off.",
            with_personal_key: "",
        },
    })
}
