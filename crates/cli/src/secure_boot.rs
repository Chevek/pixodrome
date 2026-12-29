//! What the user reads about Secure Boot before the plan. The facts and their sources
//! are in `documentations/secure-boot.md`. No figure, no advice.

use std::io::{self, Write};

use pixodrome_engine::{
    KernelRefusal, LocalKey, RefusedKernels, SecureBoot, SecureBootEffect, SecureBootState,
};

use crate::style::{Style, Styles};
use crate::text::detection_names;

/// Shown first, before what was detected.
pub fn write_secure_boot(
    output: &mut dyn Write,
    styles: Styles,
    part: &SecureBoot,
) -> io::Result<()> {
    let SecureBoot {
        state,
        on,
        off,
        local_key,
    } = part;
    let nothing = Vec::new();
    let (title, now, other) = match state {
        SecureBootState::On => (
            "Secure Boot is on.",
            ("Now that it is on", on, false),
            ("If you turn it off", off, true),
        ),
        SecureBootState::Off => (
            "Secure Boot is off.",
            ("Now that it is off", off, false),
            ("If you turn it on", on, false),
        ),
        SecureBootState::SetupMode => (
            "Secure Boot is off: the firmware is in Setup Mode.",
            ("Once it is on again", on, false),
            ("", &nothing, false),
        ),
        SecureBootState::Undetermined => (
            "Secure Boot: undetermined. Pixodrome could not read it in the firmware, and assumes \
             nothing.",
            ("If it is on", on, false),
            ("If it is off", off, false),
        ),
        SecureBootState::Unsupported => (
            "The firmware of this computer does not have Secure Boot.",
            ("Without it", off, false),
            ("", on, false),
        ),
    };
    writeln!(output, "\n{}", styles.paint(Style::Heading, title))?;
    let sides = [now, other].into_iter();
    for (when, effects, is_change) in sides.filter(|(_, effects, _)| !effects.is_empty()) {
        writeln!(output, "   {when}:")?;
        for effect in effects {
            writeln!(output, "   - {}.", sentence(effect, is_change))?;
        }
    }
    let about_cachyos =
        |effect: &SecureBootEffect| matches!(effect, SecureBootEffect::CachyosWithoutFirmwareStep);
    if off.iter().any(about_cachyos) {
        writeln!(
            output,
            "   About the CachyOS kernel: it may improve responsiveness when the processor is \
             very busy. No gain in frames per second is demonstrated."
        )?;
    }
    if *state == SecureBootState::Unsupported {
        return Ok(());
    }
    if let Some(text) = about_local_key(*local_key) {
        writeln!(output, "   {text}")?;
    }
    if *state == SecureBootState::SetupMode {
        return writeln!(
            output,
            "   It is to be turned back on, once the factory keys are back in the firmware. \
             Pixodrome prepares this computer as if it were on, then says when to restore them: \
             not before, or this computer could no longer start."
        );
    }
    writeln!(
        output,
        "   Decide before applying a plan, because it depends on this. Both are possible: \
         Pixodrome recommends neither, and never changes it itself."
    )
}

/// Nothing if there is nothing to know: no such key, or a list that cannot be read.
fn about_local_key(key: LocalKey) -> Option<&'static str> {
    Some(match key {
        LocalKey::Enrolled => {
            "The key that akmods made on this computer is enrolled as a MOK key: Pixodrome uses it \
             again, and asks for nothing on the MOK screen."
        }
        LocalKey::Unverified => {
            "An unknown MOK key is enrolled, perhaps the one that akmods made on this computer. \
             Pixodrome compares them the next time it changes something: if it is this one, it \
             asks for nothing on the MOK screen."
        }
        LocalKey::Replaced => {
            "A former key of akmods is enrolled as a MOK key, but akmods no longer signs with it. It \
             stays enrolled."
        }
        LocalKey::Leaving => {
            "The next start asks to remove the key that akmods made on this computer, on the MOK \
             screen. Pixodrome no longer signs anything with it, unless you miss that screen: it is \
             then still enrolled."
        }
        LocalKey::Absent | LocalKey::Undetermined => return None,
    })
}

fn sentence(effect: &SecureBootEffect, is_change: bool) -> String {
    match effect {
        SecureBootEffect::StartupChecked => "This computer checks what starts".into(),
        SecureBootEffect::StartupNotChecked if is_change => {
            "This computer no longer checks what starts: that removes a protection".into()
        }
        SecureBootEffect::StartupNotChecked => {
            "This computer does not check what starts: that removes a protection".into()
        }
        SecureBootEffect::EacV2Possible {
            missing,
            unknown_key,
        } => {
            let mut text = "Games that need Easy Anti-Cheat v2, like Fortnite, can start under \
                            Linux"
                .to_owned();
            if !missing.is_empty() {
                text += &format!(
                    ". But they also need this, not found on this computer: {}",
                    detection_names(missing)
                );
            }
            if *unknown_key {
                text += ". But they refuse the unknown MOK key of this computer";
            }
            text
        }
        SecureBootEffect::EacV2Impossible => {
            "Games that need Easy Anti-Cheat v2, like Fortnite, do not start under Linux".into()
        }
        SecureBootEffect::WindowsGamesPossible => {
            "Some games for Windows need it too, like Battlefield 6".into()
        }
        SecureBootEffect::CachyosOnRequest => {
            "The kernel is the one of Fedora. The CachyOS kernel only comes in addition, if you \
             ask for it, once you have confirmed a key made on this computer, on a blue screen at \
             the next start"
                .into()
        }
        SecureBootEffect::CachyosSigned => {
            "The CachyOS kernel can start, because a key of this computer signs it".into()
        }
        SecureBootEffect::CachyosImpossible => {
            "The kernel is the one of Fedora: with your NVIDIA card, the CachyOS kernel can only come \
             once Secure Boot is on"
                .into()
        }
        SecureBootEffect::CachyosWithoutFirmwareStep => {
            "The CachyOS kernel only comes in addition, if you ask for it, without a step in the \
             firmware settings"
                .into()
        }
        SecureBootEffect::ProtectedGames => {
            "Pixodrome chooses the NVIDIA driver \"Protected Games\"".into()
        }
        SecureBootEffect::PerformanceDriver => {
            "Pixodrome chooses the NVIDIA driver \"Performance\"".into()
        }
        SecureBootEffect::DriverKept { id } => {
            format!("Pixodrome does not change the NVIDIA driver by itself, because of {id}")
        }
        SecureBootEffect::NoDriver => "Pixodrome chooses no NVIDIA driver by itself".into(),
        SecureBootEffect::RefusedKernelsInstalled(RefusedKernels { kernels, cause }) => {
            let why = match cause {
                KernelRefusal::NotSigned => "not signed for Secure Boot, so it cannot start",
                KernelRefusal::LosesKey => {
                    "Secure Boot refuses it once the key of this computer is removed"
                }
                KernelRefusal::RefusesDriver => "it refuses the NVIDIA driver with Secure Boot",
                KernelRefusal::Undetermined => {
                    "it cannot be used with Secure Boot and the NVIDIA driver"
                }
            };
            format!(
                "Installed on this computer, but {why}: {}",
                kernels.join(", ")
            )
        }
    }
}
