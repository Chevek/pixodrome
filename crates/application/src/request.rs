//! What the helper accepts to apply.

use pixodrome_engine::{Catalogue, Leftover, Modification, OwnAction};

use crate::RefusalReason;

/// One entry of the list, with its commands from the installed catalogue.
#[derive(Debug, Clone, Copy)]
pub enum Step<'a> {
    Modification(&'a Modification),
    /// A leftover with its own commands.
    Leftover(&'a Leftover, &'a OwnAction),
}

impl<'a> Step<'a> {
    pub fn id(&self) -> &'a str {
        match self {
            Self::Modification(modification) => &modification.id,
            Self::Leftover(leftover, _) => &leftover.id,
        }
    }

    /// Run as root.
    pub fn commands(&self) -> &'a str {
        match self {
            Self::Modification(modification) => &modification.commands,
            Self::Leftover(_, action) => &action.commands,
        }
    }

    /// The packages that its commands may remove.
    pub fn removes(&self) -> &'a [String] {
        match self {
            Self::Modification(modification) => &modification.removes,
            Self::Leftover(_, action) => &action.removes,
        }
    }

    fn find(catalogue: &'a Catalogue, id: &str) -> Option<Self> {
        let modification = catalogue.modifications.iter().find(|m| m.id == id);
        modification.map(Self::Modification).or_else(|| {
            let leftover = catalogue.leftovers.iter().find(|l| l.id == id)?;
            Some(Self::Leftover(leftover, leftover.own_action()?))
        })
    }
}

/// Finds the whole list in the catalogue, or refuses it with every reason.
pub fn read_list<'a>(
    ids: &[String],
    catalogue: &'a Catalogue,
) -> Result<Vec<Step<'a>>, Vec<RefusalReason>> {
    if ids.is_empty() {
        return Err(vec![RefusalReason::EmptyList]);
    }
    let (mut steps, mut reasons) = (Vec::new(), Vec::new());
    for id in ids {
        match Step::find(catalogue, id) {
            Some(step) => steps.push(step),
            None => reasons.push(RefusalReason::Unknown { id: id.clone() }),
        }
    }
    if reasons.is_empty() {
        Ok(steps)
    } else {
        Err(reasons)
    }
}
