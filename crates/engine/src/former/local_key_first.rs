//! What the former plan kept for the next pass, until the MOK screen confirms the key.

use crate::driver_module::DriverSignature;
use crate::local_key_first::{LOCAL_KEY_REQUEST, NextPass, OnMachine, kept_instead_of};
use crate::resolution::{Resolution, Selection};
use crate::states::Presence;
use crate::{Modification, Warning};

impl<'a> NextPass<'a> {
    /// Nothing if all that is selected can come in this pass.
    pub(crate) fn new(resolution: &Resolution<'a, '_>, selection: &Selection<'a>) -> Option<Self> {
        let analysis = resolution.analysis;
        // The driver in use does not work: replacing it is the repair.
        if analysis.missing_module.is_some() {
            return None;
        }
        let to_run = |m: &Modification| analysis.state(m).to_run();
        let mut selected = selection.modifications();
        let key = selected.find(|m| m.id == LOCAL_KEY_REQUEST && to_run(m))?;
        let found = OnMachine {
            modification: &|m| match analysis.state(m).into() {
                Presence::Absent if analysis.is_applied(m) => Presence::Found,
                presence => presence,
            },
            leftover: &|leftover| analysis.presence(leftover),
            refuses_driver: &|| analysis.driver_signature == DriverSignature::Refused,
        };
        let mut kept = Vec::new();
        let mut waits = |m: &Modification| {
            let instead = to_run(m)
                .then(|| kept_instead_of(m, resolution.catalogue, analysis, &found))
                .flatten();
            let waits = instead.is_some();
            kept.extend(instead.into_iter().flatten());
            waits
        };
        let first: Vec<_> = selection.modifications().filter(|m| waits(m)).collect();
        if first.is_empty() {
            return None;
        }
        let waiting = resolution.held_back_by(selection, |m| first.iter().any(|f| f.id == m.id));
        Some(Self { key, waiting, kept })
    }
}

impl From<&NextPass<'_>> for Warning {
    fn from(next: &NextPass) -> Self {
        Self::LocalKeyFirst {
            key: next.key.id.clone(),
            waiting: next.waiting.iter().map(|m| m.id.clone()).collect(),
            kept: next.kept.iter().map(|id| id.to_string()).collect(),
            refused_driver: None,
        }
    }
}
