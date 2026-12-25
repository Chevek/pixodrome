use crate::transaction::Transaction;
use pixodrome_engine::UndeterminedReason;
use serde::{Deserialize, Serialize};

/// To increase when an interface that reads the events would no longer
/// understand them. A new event, code or field does not increase it.
pub const FORMAT: u32 = 1;

/// What the helper tells the interface, one JSON object per line. The format is
/// described in `docs/evenements-json.md`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum Event {
    /// The whole list is refused: no command was run. Nothing follows.
    Refused {
        format: u32,
        reasons: Vec<RefusalReason>,
    },
    /// The list is accepted.
    Started {
        format: u32,
        steps: Vec<String>,
    },
    StepStarted {
        id: String,
        /// Counted from 1.
        position: usize,
        total: usize,
    },
    /// A line of the output of the commands in progress, errors included.
    Output {
        id: String,
        line: String,
    },
    /// DNF calculated what it would do, and did nothing yet. It goes on unless a
    /// removal is unexpected; it can still fail afterwards.
    Transaction {
        /// The step in progress. A program that an earlier step left in the
        /// background may also be at the origin of it.
        id: String,
        #[serde(flatten)]
        transaction: Transaction,
    },
    StepFinished {
        id: String,
        outcome: Outcome,
    },
    /// Always the last one.
    Report(Report),
    /// An event of a newer helper: to ignore.
    #[serde(other)]
    Unknown,
}

/// Why the helper refuses a list.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum RefusalReason {
    /// Not started by `pkexec` from the session of an ordinary user.
    NoSessionUser,
    /// The installed catalogue cannot be read, or is invalid.
    InvalidCatalogue,
    EmptyList,
    /// The control of the DNF transactions does not block an unexpected removal:
    /// its plugin is absent or disabled, or does not answer.
    TransactionsNotControlled,
    /// The catalogue has no such modification, and no such leftover with its own
    /// commands.
    Unknown {
        id: String,
    },
}

/// What the application did of each step, in the order of the list.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Report {
    pub steps: Vec<StepReport>,
}

impl Report {
    /// Whether every step is confirmed.
    pub fn is_complete(&self) -> bool {
        let mut steps = self.steps.iter();
        steps.all(|step| step.outcome == Outcome::Applied)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct StepReport {
    pub id: String,
    pub outcome: Outcome,
}

/// What became of a modification, or of a leftover with its own commands.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum Outcome {
    /// Its commands succeeded and its check confirms it, if it has one.
    Applied,
    /// Its commands succeeded, but its check gave no answer.
    Unconfirmed {
        reason: UndeterminedReason,
    },
    /// Its root commands succeeded. Its commands in the session of the user, and
    /// then its check, remain.
    SessionPending,
    Failed {
        reason: FailureReason,
    },
    /// The application ended before it.
    NotStarted,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum FailureReason {
    /// `null` if a signal ended the commands.
    CommandFailed { exit_code: Option<i32> },
    /// The commands could not be started.
    CommandNotRun,
    /// The commands succeeded, but the check says that it is still to do.
    StillToDo,
    /// DNF would have removed these packages, whose removal is not declared. The
    /// transaction was blocked; those before it may have been done.
    UnexpectedRemoval { packages: Vec<String> },
    /// The control of the DNF transactions no longer works. The commands were not
    /// run.
    TransactionsNotControlled,
    /// DNF changed packages during the commands, without any record of the control.
    UncontrolledTransaction,
}
