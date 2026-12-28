//! What waits because the NVIDIA driver does not build, and why.

use std::io::{self, Write};

use pixodrome_application::update::held::{Held, HeldBack, HeldReason};

use crate::apply::printable;
use crate::style::{Style, Styles};
use crate::text::not_known;

pub fn write_held_back(
    output: &mut dyn Write,
    styles: Styles,
    held_back: &HeldBack,
) -> io::Result<()> {
    for cause in &held_back.causes {
        let kernel = printable(&cause.kernel);
        let version = printable(&cause.version);
        let (what, stays) = match &cause.held {
            Held::Kernel => (
                format!("the Linux kernel {version}"),
                "The kernels already installed stay",
            ),
            Held::Driver => (
                format!("the NVIDIA driver {version}"),
                "The installed one stays",
            ),
            Held::Other(code) => (
                format!("{}, version {version}", not_known("something", code)),
                "What is installed stays",
            ),
        };
        let why = match (&cause.held, &cause.reason) {
            (_, HeldReason::Other(code)) => not_known("the update gave a reason", code),
            (Held::Kernel, HeldReason::NotBuilt | HeldReason::NoHeaders) => {
                "the NVIDIA driver could not be built for it".to_owned()
            }
            (Held::Driver, HeldReason::NotBuilt) => {
                format!("it could not be built for the Linux kernel {kernel}, which stays")
            }
            (Held::Driver, HeldReason::NoHeaders) => format!(
                "it cannot be built for the Linux kernel {kernel}, which stays: no headers \
                 were found for this kernel"
            ),
            (Held::Other(_), HeldReason::NotBuilt | HeldReason::NoHeaders) => {
                format!("the NVIDIA driver could not be built for the Linux kernel {kernel}")
            }
        };
        let label = styles.paint(Style::Warning, "Held back");
        writeln!(output, "{label}: {what}, as {why}. {stays}.")?;
        if let Some(log) = &cause.log {
            writeln!(output, "   The messages of the build: {}", printable(log))?;
        }
    }
    if !held_back.packages.is_empty() {
        let packages = printable(&held_back.packages.join(", "));
        writeln!(output, "   Packages: {packages}")?;
    }
    writeln!(
        output,
        "The next update of the system by Pixodrome tries again."
    )
}
