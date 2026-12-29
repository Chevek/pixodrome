//! The former warnings about the kernel, the driver and the key.

use super::EAC_ENTRY;
use crate::driver_module::is_driver;
use crate::local_key_first::NextPass;
use crate::resolution::{NVIDIA_DRIVERS, Resolution, Selection};
use crate::secure_boot::RefusedKernels;
use crate::states::OlderKernel;
use crate::suitability::suits;
use crate::{Answer, Detection, LocalKey, Warning, default_kernel};

impl<'a> Resolution<'a, '_> {
    /// Those of the rules before the decision, for `decision/comparison.rs`.
    pub(crate) fn former_warnings(
        &self,
        selection: &Selection<'a>,
        next_pass: Option<&NextPass>,
        refused_kernels: Option<RefusedKernels>,
    ) -> Vec<Warning> {
        let detected = |detection| self.analysis.detection(detection) == Answer::Yes;
        let refused_driver = self.refused_driver(refused_kernels.as_ref(), next_pass, selection);
        let mut warnings = Vec::from_iter(self.restart_expected(next_pass));
        warnings.extend(default_kernel::warning(
            self.catalogue,
            self.analysis,
            |m| selection.contains(&m.id),
        ));
        warnings.extend(self.refused_kernels_warning(refused_kernels, selection));
        warnings.extend(next_pass.map(Warning::from));
        warnings.extend(self.eac_entry_later(selection));
        warnings.extend(self.protected_games_on_request(selection));
        warnings.extend(self.other_unknown_key(selection));
        warnings.extend(
            self.in_setup_mode()
                .then(|| self.factory_keys(selection, next_pass)),
        );
        warnings.extend(self.former_key(selection));
        warnings.extend(self.unsigned_kernels(selection));
        warnings.extend(self.superseded_kernels(selection));
        let blocked_by = &self.analysis.eac_entry_blocked_by;
        if !blocked_by.is_empty() && selection.contains(EAC_ENTRY) {
            warnings.push(Warning::EacEntryBlocked {
                id: EAC_ENTRY.into(),
                options: blocked_by.clone(),
            });
        }
        for modification in selection.modifications() {
            let id = modification.id.clone();
            warnings.extend(match self.analysis.older_kernel(modification) {
                Some(OlderKernel::Older { kernel, current }) => Some(Warning::OlderKernel {
                    id,
                    kernel: kernel.clone(),
                    current: current.clone(),
                }),
                Some(OlderKernel::Unknown) => Some(Warning::UnknownKernel { id }),
                None => None,
            });
        }
        warnings.extend(self.older_kernel_warning(selection));
        if detected(Detection::GpuNvidiaTooOld) {
            warnings.push(Warning::NvidiaTooOld);
        }
        if detected(Detection::GpuNvidiaCurrent) && detected(Detection::GpuNvidia580xx) {
            warnings.push(Warning::NvidiaTwoSeries);
        }
        if self.leaves_nvidia_free(selection) {
            warnings.push(Warning::NvidiaFreeDriver);
        }
        warnings.extend(refused_driver.map(|(_, warning)| warning));
        warnings.extend(self.what_stays(selection, next_pass, |_| false));
        if let Some(missing) = &self.analysis.missing_module {
            let mut selected = selection.modifications();
            let repair = selected.find(|m| is_driver(m) && self.analysis.state(m).to_run());
            let modifications = self.catalogue.modifications.iter();
            let possible = modifications
                .filter(|m| repair.is_none() && is_driver(m) && self.possible(&m.id).is_some());
            let missing = Warning::DriverModuleMissing {
                kernels: missing.kernels.clone(),
                drivers: possible.map(|m| m.id.clone()).collect(),
                older_kernel: None,
                repair: repair.map(|m| m.id.clone()),
            };
            warnings.insert(0, missing);
        }
        warnings
    }

    /// The kernels to install that nothing signs: with the local key enrolled, their own commands
    /// have them signed. Where Secure Boot is on, they come signed.
    fn unsigned_kernels(&self, selection: &Selection<'a>) -> Option<Warning> {
        if !self.are_detected(&[Detection::Uefi])
            || self.analysis.lacks_secure_boot
            || self.analysis.detection(Detection::SecureBoot) != Answer::No
            || self.analysis.local_key() == LocalKey::Enrolled
        {
            return None;
        }
        let selected = selection.modifications();
        let kernels = selected.filter(|m| m.unsigned_kernel && self.analysis.state(m).to_run());
        let kernels: Vec<_> = kernels.map(|kernel| kernel.id.clone()).collect();
        (!kernels.is_empty()).then_some(Warning::UnsignedKernels { kernels })
    }

    /// The installed kernels that a card of the series 580 rules out, if this selection has
    /// another one.
    fn superseded_kernels(&self, selection: &Selection<'a>) -> Vec<Warning> {
        let Some(by) = selection.modifications().find(|m| m.unsigned_kernel) else {
            return Vec::new();
        };
        let series = Detection::GpuNvidia580xx;
        let modifications = self.catalogue.modifications.iter();
        let superseded = modifications.filter(|m| {
            m.unsigned_kernel
                && m.when_none.contains(&series)
                && self.are_detected(&[series])
                && self.analysis.is_applied(m)
        });
        superseded
            .map(|m| Warning::SupersededKernel {
                installed: m.id.clone(),
                by: by.id.clone(),
            })
            .collect()
    }

    fn leaves_nvidia_free(&self, selection: &Selection<'a>) -> bool {
        let modifications = self.catalogue.modifications.iter();
        let drivers = modifications.filter(|m| m.choice.as_deref() == Some(NVIDIA_DRIVERS));
        let drivers = Vec::from_iter(drivers);
        let leftover = self.leftover_in(NVIDIA_DRIVERS);
        if leftover.is_some_and(|leftover| self.is_found(leftover)) {
            return false;
        }
        drivers.iter().any(|m| suits(m, self.analysis))
            && !drivers
                .iter()
                .any(|m| selection.contains(&m.id) || self.analysis.is_applied(m))
    }
}
