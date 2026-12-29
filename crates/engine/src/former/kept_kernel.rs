//! When the former plan told of an older kernel of Fedora.

use crate::driver_module::is_driver;
use crate::resolution::{Resolution, Selection};
use crate::{OlderKernelPossible, Warning, WayOut};

impl<'a> Resolution<'a, '_> {
    /// At most one of the two: what is known comes before what is only possible.
    pub(crate) fn older_kernel_warning(&self, selection: &Selection<'a>) -> Option<Warning> {
        // It replaces the driver, with its kernel.
        let mut selected = selection.modifications();
        if selected.any(|m| is_driver(m) && m.is_driver_for_secure_boot()) {
            return None;
        }
        let mut selected = selection.modifications();
        let to_run = selected
            .find(|m| m.may_bring_older_kernel() && self.analysis.state(m).to_run())
            .map(|driver| driver.id.clone());
        let mut modifications = self.catalogue.modifications.iter();
        let applied = modifications.find(|m| is_driver(m) && self.is_in_place(m));
        // In place of the driver that the user added, if so, and of its key.
        let is_driver_or_key = |id: &String| {
            let modifications = self.catalogue.modifications.iter();
            let mut drivers = modifications.filter(|m| is_driver(m));
            drivers.any(|m| m.id == *id || m.requires_if_secure_boot.contains(id))
        };
        let mut choices = self.choices.clone();
        choices.added.retain(|id| !is_driver_or_key(id));
        let without_it = Resolution::new(self.catalogue, self.analysis, &choices);
        let protected_games = || match without_it.protected_games_way(applied) {
            Some(WayOut::ProtectedGames { add }) => add,
            _ => Vec::new(),
        };
        if let Some(kept) = self.analysis.kept_kernel.clone() {
            return Some(Warning::KernelKept {
                kept,
                protected_games: protected_games(),
            });
        }
        if !self.analysis.accepts_fedora {
            return None;
        }
        Some(Warning::OlderKernelPossible(OlderKernelPossible {
            driver: to_run?,
            protected_games: protected_games(),
        }))
    }
}
