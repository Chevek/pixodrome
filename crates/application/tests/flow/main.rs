//! The flow, called as a window calls it: what the interface receives, what is saved on the
//! disk and what is asked of the desktop. On a simulated computer, whose state directory is
//! a real one. One module for each part of `crates/application/src/flow/`.

mod authorisation;
mod background_build;
mod before_updates;
mod code;
mod end;
#[path = "../fake_computer/mod.rs"]
mod fake_computer;
mod license;
mod plan;
mod preliminaries;
mod remote;
mod restart;
mod resume;
mod search;
mod secure_boot;
mod support;
mod unfinished;
mod updates_first;
