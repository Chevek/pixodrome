//! What the plan says without GNOME nor KDE Plasma: another desktop, a console or SSH.

use pixodrome_engine::Desktop;

use crate::text::desktop;

/// `found` is what the session announces.
pub fn untested(found: &str, installed: &[Desktop]) -> String {
    let mut text = format!(
        "Pixodrome is not tested with your desktop, {found:?}, only with GNOME and KDE Plasma. \
         This plan has what suits every desktop, and you can apply it"
    );
    match installed {
        [] => {}
        [only] => text.push_str(&format!(
            ". {} is installed too: for what is made for it, log in to {0}, then run Pixodrome \
             there",
            desktop(*only)
        )),
        several => text.push_str(&format!(
            ". {} are installed too: for what is made for one of them, log in to it, then run \
             Pixodrome there",
            names(several)
        )),
    }
    text
}

/// The session has none. `installed`: none or several.
pub fn none(installed: &[Desktop]) -> String {
    if installed.is_empty() {
        return "no desktop was found: this session has none, and neither GNOME nor KDE Plasma is \
                installed. This plan has what suits every computer, and you can apply it"
            .into();
    }
    format!(
        "{} are both installed, and this session does not tell which one you use. This plan has \
         what suits every desktop, and you can apply it. For what is made for one of them, log in \
         to it, then run Pixodrome there",
        names(installed)
    )
}

fn names(desktops: &[Desktop]) -> String {
    let names: Vec<_> = desktops.iter().copied().map(desktop).collect();
    names.join(" and ")
}
