//! What the helper accepts to apply.

use pixodrome_engine::{
    Catalogue, Leftover, Machine, Modification, OwnAction, Refusal, analyse_for, objections,
};

use crate::{Executor, RefusalReason, User};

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

/// Finds the whole list in the catalogue, or refuses it with every reason. The
/// interface is not trusted: the machine is analysed again. `machine` reads with
/// the rights of root, but the checks run with those of the user, as for the plan.
pub fn read_list<'a>(
    ids: &[String],
    catalogue: &'a Catalogue,
    user: &User,
    machine: &dyn Machine,
    executor: &dyn Executor,
) -> Result<Vec<Step<'a>>, Vec<RefusalReason>> {
    if ids.is_empty() {
        return Err(vec![RefusalReason::EmptyList]);
    }
    let analysis = analyse_for(machine, || user.desktop(machine)).map_err(|refusal| {
        vec![match refusal {
            Refusal::UnsupportedDesktop { .. } => RefusalReason::UnsupportedDesktop,
            _ => RefusalReason::UnsupportedMachine,
        }]
    })?;
    let ids: Vec<_> = ids.iter().map(String::as_str).collect();
    let as_user = |script: &str, limit| executor.run_as_user(user, script, limit);
    let objections = objections(&ids, catalogue, &analysis, &as_user);
    if !objections.is_empty() {
        return Err(objections.into_iter().map(RefusalReason::List).collect());
    }
    let steps = ids.iter().filter_map(|id| Step::find(catalogue, id));
    Ok(steps.collect())
}
