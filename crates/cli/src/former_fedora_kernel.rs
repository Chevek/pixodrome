//! What to say of a kernel that stayed the one of the former version of Fedora.

use pixodrome_engine::FormerFedoraKernel;

pub fn warning(left: &FormerFedoraKernel, is_replaced: bool) -> String {
    let FormerFedoraKernel {
        kernel,
        kernel_fedora,
        fedora,
        is_available,
    } = left;
    let end = if is_replaced {
        "This plan replaces it, together with the driver"
    } else if *is_available {
        "A newer kernel is ready with this driver, but this plan leaves the driver out: see why below"
    } else {
        "Pixodrome knows of nothing newer to replace it with yet: run it again later"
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
