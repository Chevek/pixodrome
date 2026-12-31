//! A file that only the user can download: the official page, then the file itself, found or
//! judged with the rights of the user. Root never receives it (docs/adr/0013), and it is never run
//! here. `system/pixodrome-downloaded-file` looks for it.

/// What part of a modification only the user can do.
#[derive(Debug)]
pub enum GuidedStep {
    /// To confirm a key on the MOK screen, at the next start.
    MokScreen,
    /// To download a file, before anything is applied.
    DownloadedFile(DownloadedFile),
}

/// The file that the commands of the session need.
#[derive(Debug)]
pub struct DownloadedFile {
    /// The official page, where the user finds it.
    pub page: String,
    /// What its name may look like, for bash, whatever the case: `Launcher*.AppImage`.
    pub names: Vec<String>,
    /// Succeeds if `$DOWNLOADED_FILE` is this file; otherwise prints why, for the user. Only reads
    /// it.
    pub check: String,
}

/// Whether a browser can be sent there: nothing else than an address, that nobody can change on
/// the way.
pub(crate) fn is_official_page(page: &str) -> bool {
    let rest = page.strip_prefix("https://");
    rest.is_some_and(|rest| {
        rest.starts_with(|c: char| c.is_ascii_alphanumeric())
            && rest.chars().all(|c| c.is_ascii_graphic())
    })
}

/// Whether it can find a file in a directory.
pub(crate) fn is_file_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\0', '\n'])
}
