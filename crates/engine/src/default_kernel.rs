//! The startup menu may ignore the default kernel: choosing one then has no effect. The
//! plan tells it before anything is installed, and only the user corrects it.

use crate::driver_module::is_driver;
use crate::{Analysis, Answer, Catalogue, Choices, Detection, Modification, Role, Warning};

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
    let choices = [Role::FedoraByDefault, Role::CachyosByDefault].map(Some);
    let is_kernel_choice = |m: &Modification| choices.contains(&m.role);
    let first = |is_of_kind: &dyn Fn(&Modification) -> bool| {
        let mut modifications = catalogue.modifications.iter();
        let found = modifications.find(|m| is_of_kind(m) && is_concerned(m));
        found.map(|m| m.id.clone())
    };
    let (driver, kernel_choice) = (first(&is_driver), first(&is_kernel_choice));
    if driver.is_none() && kernel_choice.is_none() {
        return None;
    }
    (answer != Answer::Yes).then_some(Warning::DefaultKernelIgnored {
        is_known: answer == Answer::No,
        driver,
        kernel_choice,
    })
}

/// Whether these choices put the kernel of Fedora by default.
pub fn asks_for_fedora(catalogue: &Catalogue, choices: &Choices) -> bool {
    names(catalogue, &choices.added, |m| {
        m.role == Some(Role::FedoraByDefault)
    })
}

/// These choices, with that of the kernel of Fedora, which the user made before. The kernel of CachyOS
/// undoes it: asked for now, or by default since then.
pub fn with_fedora_kept(catalogue: &Catalogue, analysis: &Analysis, choices: Choices) -> Choices {
    let is_fedora = |m: &Modification| m.role == Some(Role::FedoraByDefault);
    let is_cachyos = |m: &Modification| m.role == Some(Role::CachyosByDefault);
    let default = catalogue.with_role(Role::CachyosByDefault);
    let is_undone = default.is_some_and(|m| analysis.is_applied(m))
        || names(catalogue, &choices.refused, is_fedora)
        || names(catalogue, &choices.added, |m| {
            is_cachyos(m) || m.is_cachyos_kernel()
        });
    let mut choices = choices;
    if let Some(fedora) = catalogue.with_role(Role::FedoraByDefault)
        && !is_undone
        && !choices.added.contains(&fedora.id)
    {
        choices.added.push(fedora.id.clone());
    }
    choices
}

fn names(catalogue: &Catalogue, ids: &[String], is: impl Fn(&Modification) -> bool) -> bool {
    let mut modifications = catalogue.modifications.iter();
    modifications.any(|m| is(m) && ids.contains(&m.id))
}
