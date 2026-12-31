//! The NVIDIA driver is installed, but the kernel in use does not have its module: what the
//! plan says of it, and what `apply` allows until the driver works.

use std::io::{self, Write};

use pixodrome_engine::{Desktop, OlderKernelPossible, Plan, UnfinishedDriver, Warning};

use crate::apply::Situation;
use crate::kept_kernel;
use crate::style::Style;
use crate::text::UPDATE_WITH_DNF;
use crate::unfinished_driver;

/// Fedora hides its startup menu. This shows it once, for a minute: read in
/// /etc/grub.d/12_menu_auto_hide.
pub const SHOW_MENU: &str = "sudo grub2-editenv - set menu_show_once=1";

pub fn explanation(
    kernels: Option<&[String]>,
    repair: Option<&str>,
    drivers: &[String],
    older_kernel: Option<&OlderKernelPossible>,
    unfinished: Option<&UnfinishedDriver>,
    desktop: Option<Desktop>,
) -> String {
    let updater = match desktop {
        Some(_) => "the app store of your desktop",
        None => UPDATE_WITH_DNF,
    };
    let mut text = String::from(
        "the NVIDIA driver is installed, but the Linux kernel in use does not have its module, \
         the part that drives the graphics card. Until it does, the display depends on nouveau, \
         the free driver of Fedora, which is slower, and Pixodrome only applies what repairs the \
         NVIDIA driver",
    );
    if let Some(unfinished) = unfinished {
        text.push_str(&format!(". {}", unfinished_driver::reason(unfinished)));
    }
    let start = match kernels {
        None => ". Pixodrome could not find out whether another installed kernel has it".into(),
        Some([]) => ". No installed kernel has it".into(),
        Some([kernel]) => format!(
            ". The kernel {kernel} has it. To start with it: run {SHOW_MENU}, restart, then \
             choose the line with {kernel} in the startup menu"
        ),
        Some([kernel, others @ ..]) => format!(
            ". The kernel {kernel} has it, and so do: {}. To start with it: run {SHOW_MENU}, \
             restart, then choose the line with {kernel} in the startup menu",
            others.join(", ")
        ),
    };
    text.push_str(&start);
    let has_another = kernels.is_some_and(|kernels| !kernels.is_empty());
    match repair {
        Some(repair) => {
            text.push_str(&format!(
                ". This plan repairs the driver, with {repair} below"
            ));
            if let Some(unfinished) = unfinished {
                text.push_str(&unfinished_driver::solution(unfinished));
            }
            if !has_another {
                text.push_str(&format!(
                    ". If that fails, install the system updates with {updater}, restart, then try \
                     again: they may bring a driver made for this kernel"
                ));
            }
            if let Some(possible) = older_kernel {
                text.push_str(&format!(". For this, {}", kept_kernel::possible(possible)));
            }
        }
        None if !has_another && !drivers.is_empty() => text.push_str(&format!(
            ". This plan has no repair. To install a driver again, run pixodrome-cli apply with \
             --add {}",
            drivers.join(" or --add ")
        )),
        None if !has_another => text.push_str(&format!(
            ". This plan has no repair, and Pixodrome has no other driver to propose. Install the \
             system updates with {updater}, then restart: they may bring a driver made for this \
             kernel"
        )),
        None => {}
    }
    text
}

/// Whether only the repair of the driver may be applied. It then comes before the system
/// updates, which could bring another kernel without the module.
pub fn is_missing(plan: &Plan) -> bool {
    let first = plan.warnings.first();
    matches!(first, Some(Warning::DriverModuleMissing { .. }))
}

pub fn write_nothing_allowed(situation: &Situation, output: &mut dyn Write) -> io::Result<()> {
    let nothing = "Nothing can be applied until the NVIDIA driver works.";
    let nothing = situation.styles.paint(Style::Warning, nothing);
    writeln!(
        output,
        "\n{nothing} The first warning above says what to do. Nothing was changed."
    )
}

/// After the report, whatever became of the repair.
pub fn write_rest(situation: &Situation, output: &mut dyn Write) -> io::Result<()> {
    if !is_missing(situation.plan) {
        return Ok(());
    }
    writeln!(
        output,
        "\n{}: this plan was only for the NVIDIA driver. Once it works, run pixodrome-cli apply \
         again, with your other choices.",
        situation
            .styles
            .paint(Style::Action, "The rest comes later")
    )
}
