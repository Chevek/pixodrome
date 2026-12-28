//! The startup menu may ignore the default kernel: choosing one then has no effect. The
//! plan tells it before anything is installed, and only the user corrects it.

use crate::driver_module::is_driver;
use crate::secure_boot::way_back_to_fedora;
use crate::{Analysis, Answer, Catalogue, Detection, Modification, Warning};

/// What the user can run so that the startup menu starts the default kernel. The last value
/// of this file counts: nothing in it is lost.
pub const FOLLOW_DEFAULT_KERNEL: &str = "printf '\\nGRUB_DEFAULT=saved\\n' | sudo tee -a \
    /etc/default/grub && sudo grub2-mkconfig -o /boot/grub2/grub.cfg";
/// What the user can run to see the value that Pixodrome could not read.
pub const SHOW_DEFAULT_ENTRY: &str = "sudo grep GRUB_DEFAULT= /etc/default/grub";

/// What to say of these modifications, if some of them choose the default kernel: a driver
/// for an NVIDIA card, whose module only some kernels have, or the choice of a kernel. Each
/// is alone of its kind in a plan.
pub(crate) fn warning(
    catalogue: &Catalogue,
    analysis: &Analysis,
    is_concerned: impl Fn(&Modification) -> bool,
) -> Option<Warning> {
    let answer = analysis.detection(Detection::DefaultKernelFollowed);
    let fedora = way_back_to_fedora(catalogue);
    // The choice of Fedora, and the one that it undoes.
    let is_kernel_choice =
        |m: &Modification| fedora.is_some_and(|f| f.id == m.id || f.undoes.contains(&m.id));
    let first = |is_of_kind: &dyn Fn(&Modification) -> bool| {
        let mut modifications = catalogue.modifications.iter();
        let found = modifications.find(|m| is_of_kind(m) && is_concerned(m));
        found.map(|m| m.id.clone())
    };
    let (driver, kernel_choice) = (first(&is_driver), first(&is_kernel_choice));
    if driver.is_none() && kernel_choice.is_none() {
        return None;
    }
    match answer {
        Answer::Yes => None,
        Answer::No => Some(Warning::DefaultKernelIgnored {
            driver,
            kernel_choice,
        }),
        Answer::Undetermined => Some(Warning::DefaultKernelUnknown {
            driver,
            kernel_choice,
        }),
    }
}
