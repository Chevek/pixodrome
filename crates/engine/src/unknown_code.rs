//! A code of a newer Pixodrome: the package can be updated while an interface is open, and
//! a new code does not increase the format.
//!
//! An enum that such a program writes has a last variant for it, `#[serde(untagged)]`, so
//! that the line that carries the code is kept: `Other(UnknownCode)` if its codes are in
//! `code`, `Other(String)` if they are plain texts. This program never makes one itself. A
//! `match` names it rather than `_`, for the compiler to ask for the sentence of each new
//! code.

use serde::{Deserialize, Serialize};

/// The code itself, for the user to read, without what came with it. Also a known code
/// whose own fields cannot be understood.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct UnknownCode {
    pub code: String,
}
