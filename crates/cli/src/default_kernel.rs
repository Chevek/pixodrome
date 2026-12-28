//! What to say when the startup menu ignores the default kernel, or may do so.

use pixodrome_engine::{FOLLOW_DEFAULT_KERNEL, SHOW_DEFAULT_ENTRY};

/// True in the plan and in the report, whatever is applied or failed.
pub fn ignored(driver: Option<&str>, kernel_choice: Option<&str>) -> String {
    format!(
        "the startup menu of this computer always starts the same line, whatever the default \
         kernel is (the kernel is the core of the system), because GRUB_DEFAULT is not \"saved\" \
         in the file /etc/default/grub. Until you correct this, what Pixodrome says and does \
         about the default kernel has no effect: {}. Pixodrome does not change this file. Run \
         this command yourself: {FOLLOW_DEFAULT_KERNEL} (then run Pixodrome again)",
        consequences(driver, kernel_choice)
    )
}

pub fn unknown(driver: Option<&str>, kernel_choice: Option<&str>) -> String {
    format!(
        "Pixodrome could not read the file /etc/default/grub, and does not know whether the \
         startup menu of this computer starts the default kernel, the core of the system. If \
         it does not: {}. To know it, run this command: {SHOW_DEFAULT_ENTRY} (the \
         last line that it shows must be GRUB_DEFAULT=saved). If it is not, run this one too: \
         {FOLLOW_DEFAULT_KERNEL} (then run Pixodrome again)",
        consequences(driver, kernel_choice)
    )
}

fn consequences(driver: Option<&str>, kernel_choice: Option<&str>) -> String {
    let driver = driver.map(|driver| {
        format!(
            "the kernel that starts may not have {driver}, which the graphics card then cannot use"
        )
    });
    let choice = kernel_choice.map(|choice| format!("{choice} cannot work"));
    let all: Vec<_> = driver.into_iter().chain(choice).collect();
    all.join(", and ")
}
