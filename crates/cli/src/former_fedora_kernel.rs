//! What to say of a kernel that stayed the one of the former version of Fedora.

use pixodrome_engine::{FormerFedoraKernel, KernelReplacement};

pub fn warning(left: &FormerFedoraKernel, replacement: KernelReplacement) -> String {
    let FormerFedoraKernel {
        kernel,
        kernel_fedora,
        fedora,
        ..
    } = left;
    let end = match replacement {
        KernelReplacement::InThisPlan => "This plan replaces it, together with the driver",
        KernelReplacement::LeftOut => {
            "A newer kernel is ready with this driver, but this plan leaves the driver out: see why below"
        }
        KernelReplacement::NoneYet => {
            "Pixodrome knows of nothing newer to replace it with yet: run it again later"
        }
        // Not only without the network: nothing may be published for this version of Fedora yet.
        KernelReplacement::Unknown => {
            "Pixodrome could not check whether a newer kernel is ready: run it again later, with a \
             working Internet connection"
        }
    };
    // The former version may still be maintained: nothing says that a fix is missing already.
    format!(
        "this computer has Fedora {fedora}, but its Linux kernel, the core of the system, is still \
         {kernel}, made for Fedora {kernel_fedora}. The NVIDIA driver \"Protected Games\" keeps it, \
         and the updates of Fedora do not replace it, even if the desktop says that everything is up \
         to date. Until it is replaced, this kernel gets no more updates: sooner or later, it will lack \
         security fixes. {end}"
    )
}
