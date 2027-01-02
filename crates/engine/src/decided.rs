//! From the decision about the kernel, the driver and the key to the plan: what comes in this pass,
//! what waits, and why the rest does not come. The choices of the user become a [`Wish`], the
//! decision gives the steps, and each step is an entry of the catalogue. The other modifications
//! follow their own rules around it, in `resolution.rs`, and never change it.

mod explained;
mod readiness;

use crate::decision::{
    Contradiction, Decision, Driver, Entries, Facts, Followed, InstalledDriver, LocalKey, Module,
    Note, Obstacle, Part, Series, Step, Wish, follow,
};
use crate::driver_module::{is_driver, repair as repair_of_driver};
use crate::local_key_first::NextPass;
use crate::plan::Settled;
use crate::resolution::{Resolution, Selection};
use crate::role::{LeftoverRole, Role};
use crate::secure_boot::{RefusedKernels, installed_kernels};
use crate::software_conflicts::in_the_way;
use crate::software_module::ModuleObstacle;
use crate::states::Presence;
use crate::suitability::{
    exclude_each_other, lift_of, may_have_its_hardware, suits, unsuited_reasons,
};
use explained::{DRIVERS, Explained};

use crate::{
    Analysis, Answer, Catalogue, ChoiceError, Choices, Detection, ExcludedReason, Modification,
    State, cachyos,
};

/// When what waits for a key is to come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Passes {
    /// Once the MOK screen has confirmed the key.
    AsNeeded,
    /// Secure Boot is still off: missing this screen loses nothing yet.
    AllAtOnce,
}

/// Everything about the kernel, the driver and the key comes from the decision.
pub(crate) fn settle<'a>(
    entries: &Entries<'a>,
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    choices: &Choices,
    passes: Passes,
) -> Result<Settled<'a>, ChoiceError> {
    let follower = Follower::new(entries, catalogue, analysis, choices)?;
    let all: Vec<_> = follower.asked.iter().collect();
    let mut followed = follower
        .follow(&all)
        .map_err(|reason| follower.error(reason))?;
    if passes == Passes::AllAtOnce {
        let decision = &mut followed.decision;
        decision.notes.retain(|note| *note != Note::KeyFirst);
        decision.now.extend(follower.told_later(decision));
        decision.later.clear();
    }
    follower.settle(followed)
}

/// A choice that the plan does not follow, and why.
pub(crate) type LeftOut = (String, Vec<ExcludedReason>);

/// A step that the user asks for, by its name or for another modification that needs it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Asked<'a> {
    choice: &'a Modification,
    entry: &'a Modification,
}

pub(crate) struct Follower<'a, 'i> {
    entries: &'i Entries<'a>,
    catalogue: &'a Catalogue,
    analysis: &'i Analysis,
    choices: &'i Choices,
    facts: Facts,
    asked: Vec<Asked<'a>>,
}

impl<'a, 'i> Follower<'a, 'i> {
    fn new(
        entries: &'i Entries<'a>,
        catalogue: &'a Catalogue,
        analysis: &'i Analysis,
        choices: &'i Choices,
    ) -> Result<Self, ChoiceError> {
        let added = || {
            let ids = choices.added.iter();
            ids.filter_map(|id| catalogue.modifications.iter().find(|m| m.id == *id))
        };
        let named = added().filter(|m| m.role.is_some());
        let mut follower = Self {
            entries,
            catalogue,
            analysis,
            choices,
            facts: Facts::new(entries, analysis),
            asked: named
                .map(|m| Asked {
                    choice: m,
                    entry: m,
                })
                .collect(),
        };
        // What another addition needs, unless it is there without being asked for. What one of them
        // brings may take the place of what the others rely on.
        let resolution = Resolution::new(catalogue, analysis, choices);
        let others = added().filter(|m| m.role.is_none() && resolution.possible(&m.id).is_some());
        let mut needs: Vec<_> = others
            .flat_map(|choice| {
                let needed = follower.needed_by(choice).into_iter();
                needed.map(move |needed| (choice, needed))
            })
            .collect();
        loop {
            let all: Vec<_> = follower.asked.iter().collect();
            let steps = follower.follow(&all).map(|followed| {
                let mut steps = follower.all_steps(&followed);
                steps.extend(follower.left_as_is(&followed.decision));
                steps
            });
            let steps = steps.unwrap_or_default();
            let is_missing = |(_, needed): &(_, Vec<&Modification>)| {
                !needed.iter().any(|entry| follower.has(&steps, entry))
            };
            let Some(place) = needs.iter().position(is_missing) else {
                break;
            };
            let (choice, needed) = needs.remove(place);
            let entry = follower.for_this_computer(&needed);
            if choices.refused.contains(&entry.id) {
                return Err(ChoiceError::PrerequisiteRefused {
                    choice: choice.id.clone(),
                    prerequisite: entry.id.clone(),
                });
            }
            follower.asked.push(Asked { choice, entry });
        }
        Ok(follower)
    }

    /// The steps that this modification needs: one of each list. What can also do with something else,
    /// such as another graphics card, asks for no driver: it takes what comes.
    fn needed_by(&self, modification: &Modification) -> Vec<Vec<&'a Modification>> {
        let each = modification.requires.iter().map(std::slice::from_ref);
        let is_step = |id: &String| {
            let mut modifications = self.catalogue.modifications.iter();
            modifications.any(|m| m.id == *id && m.role.is_some())
        };
        let any = modification.requires_any.as_slice();
        let groups = each.chain(any.iter().all(is_step).then_some(any));
        let steps = groups.map(|ids| {
            let modifications = self.catalogue.modifications.iter();
            modifications
                .filter(|m| m.role.is_some() && ids.contains(&m.id))
                .collect()
        });
        steps.filter(|steps: &Vec<_>| !steps.is_empty()).collect()
    }

    fn for_this_computer(&self, needed: &[&'a Modification]) -> &'a Modification {
        let kernel = cachyos::variant(self.catalogue, self.analysis);
        let kernel = kernel.filter(|kernel| needed.iter().any(|m| m.id == kernel.id));
        kernel.unwrap_or(needed[0])
    }

    /// The decision if the user also asked for this step, besides these. `None` if this contradicts
    /// the rest, if it is not possible here, or if they already ask for it.
    fn once_asked(&self, asked: &[Asked<'a>], step: Step) -> Option<Followed> {
        let entry = self.entries.get(step);
        if self.choices.refused.contains(&entry.id) {
            return None;
        }
        self.if_asked(asked, step, &self.choices.refused)
    }

    /// The same, for what the user may also refuse now.
    fn once_asked_again(&self, step: Step) -> Option<Followed> {
        let mut refused = self.choices.refused.clone();
        refused.retain(|id| *id != self.entries.get(step).id);
        self.if_asked(&self.asked, step, &refused)
    }

    fn if_asked(&self, asked: &[Asked<'a>], step: Step, refused: &[String]) -> Option<Followed> {
        let entry = self.entries.get(step);
        if asked.iter().any(|asked| asked.entry.id == entry.id) {
            return None;
        }
        let one = Asked {
            choice: entry,
            entry,
        };
        let all: Vec<_> = asked.iter().chain([&one]).collect();
        let followed = self.follow_with(&all, refused).ok()?;
        let mut left_out = followed.left_out.iter();
        (!left_out.any(|(part, _)| is_of(entry, *part))).then_some(followed)
    }

    /// Without the others, but with all that the user refuses.
    fn follow(&self, asked: &[&Asked]) -> Result<Followed, Contradiction> {
        self.follow_with(asked, &self.choices.refused)
    }

    fn follow_with(&self, asked: &[&Asked], refused: &[String]) -> Result<Followed, Contradiction> {
        let choices = Choices {
            added: asked.iter().map(|asked| asked.entry.id.clone()).collect(),
            refused: refused.to_vec(),
        };
        let wish = Wish::new(self.entries, &self.facts, &choices)?;
        let followed = follow(&self.facts, &wish)?;
        if wish.local_key {
            return Ok(followed);
        }
        // The driver built here that is there is to complete: it needs the key that will sign it.
        let Some(driver) = self.driver_to_sign_anew() else {
            return Ok(followed);
        };
        let id = self.id(driver);
        let is_asked = asked.iter().any(|asked| asked.entry.id == id);
        let with_key = Wish {
            local_key: true,
            ..wish
        };
        let with_key = if is_asked && !followed.decision.now.contains(&driver) {
            follow(&self.facts, &with_key)?
        } else if self.may_have_its_key() {
            // The user chose this driver before, with what it needs.
            match follow(&self.facts, &with_key) {
                Ok(with_key) if with_key.decision.later.contains(&driver) => with_key,
                Ok(_) | Err(_) => return Ok(followed),
            }
        } else {
            return Ok(followed);
        };
        let is_possible = with_key.left_out.len() == followed.left_out.len();
        Ok(if is_possible { with_key } else { followed })
    }

    fn driver_to_sign_anew(&self) -> Option<Step> {
        let step = self.installed_driver()?;
        let is_built_here = step.driver().is_some_and(Driver::is_built_here);
        (is_built_here && self.facts.driver_to_complete != Answer::No).then_some(step)
    }

    /// Whether an unknown key is enrolled, or perhaps: it is the local one, or was, or signed this
    /// driver. It already keeps the protected games out, and root asks for nothing if it finds that it is
    /// the one of today. Next to the personal key, a warning says what to ask for, one step at a time.
    fn may_have_its_key(&self) -> bool {
        let keys = &self.facts.keys;
        let is_perhaps_there = match keys.local {
            LocalKey::Unverified | LocalKey::Replaced | LocalKey::Unknown => true,
            LocalKey::Absent => keys.other != Answer::No,
            LocalKey::Requested | LocalKey::Enrolled | LocalKey::Leaving => false,
        };
        is_perhaps_there && keys.personal != Answer::Yes
    }

    fn has(&self, steps: &[Step], entry: &Modification) -> bool {
        steps
            .iter()
            .any(|step| self.entries.get(*step).id == entry.id)
    }

    fn id(&self, step: Step) -> String {
        self.entries.get(step).id.clone()
    }

    /// Which choices contradict each other, or what they need and the user refuses.
    fn error(&self, reason: Contradiction) -> ChoiceError {
        for asked in &self.asked {
            if let Err(reason) = self.follow(&[asked]) {
                return self.refused(asked, reason);
            }
        }
        for (index, second) in self.asked.iter().enumerate() {
            for first in &self.asked[..index] {
                match self.follow(&[first, second]) {
                    Ok(_) => {}
                    Err(reason @ Contradiction::NeedsRefused(_)) => {
                        return self.refused(second, reason);
                    }
                    Err(_) => return self.incompatible(first, second),
                }
            }
        }
        match &self.asked[..] {
            [first, .., last] => self.incompatible(first, last),
            [only] => self.refused(only, reason),
            [] => unreachable!("a request for nothing contradicts nothing: {reason:?}"),
        }
    }

    /// Which of what they bring cannot be together: themselves, if nothing else is.
    fn incompatible(&self, first: &Asked<'a>, second: &Asked<'a>) -> ChoiceError {
        let brought = |asked: &Asked<'a>| {
            let steps = self.follow(&[asked]).map(|f| self.all_steps(&f));
            let steps = steps.unwrap_or_default().into_iter();
            let entries = steps.map(|step| self.entries.get(step));
            Vec::from_iter([asked.entry].into_iter().chain(entries))
        };
        let (one, other) = (brought(first), brought(second));
        let mut pairs = one.iter().flat_map(|a| other.iter().map(move |b| (*a, *b)));
        let conflict = pairs.find(|(a, b)| exclude_each_other(a, b) || exclude_each_other(b, a));
        let (a, b) = conflict.unwrap_or((first.entry, second.entry));
        let mut sides = [(first, a), (second, b)];
        // What the user named comes before what another choice brings.
        sides.sort_by_key(|(asked, entry)| asked.entry.id != entry.id);
        ChoiceError::Incompatible {
            choices: sides.map(|(asked, _)| asked.choice.id.clone()),
            conflict: sides.map(|(_, entry)| entry.id.clone()),
        }
    }

    fn refused(&self, asked: &Asked, reason: Contradiction) -> ChoiceError {
        let prerequisite = match reason {
            Contradiction::NeedsRefused(step) => self.id(step),
            Contradiction::ProtectedGamesNeedTheirDriver
            | Contradiction::CachyosWithProtectedDriver
            | Contradiction::CachyosNeedsPerformance
            | Contradiction::LocalKeyWithProtectedGames
            | Contradiction::PerformanceWithProtectedGames
            | Contradiction::TwoDrivers
            | Contradiction::TwoDefaultKernels
            | Contradiction::NotPossibleHere(_) => {
                // The driver that would come if the user did not refuse it.
                let without = self.follow_with(&[asked], &[]).ok();
                let driver = without.and_then(|f| f.decision.goal.driver());
                driver.map_or_else(
                    || asked.entry.id.clone(),
                    |d| self.id(Step::InstallDriver(d)),
                )
            }
        };
        ChoiceError::PrerequisiteRefused {
            choice: asked.choice.id.clone(),
            prerequisite,
        }
    }

    fn settle(&self, followed: Followed) -> Result<Settled<'a>, ChoiceError> {
        let waiting = self.told_later(&followed.decision).into_iter();
        let waiting = waiting.filter(|step| Some(*step) == self.installed_driver());
        let steps = sorted(self.all_steps(&followed).into_iter().chain(waiting));
        let (choices, left_out) = self.without_impossible(&followed, &steps);
        let resolution = Resolution::around_decision(self.catalogue, self.analysis, &choices);
        let essentials = &resolution.essentials;
        // What waits for something else than a key is told apart: see `Warning::EacEntryLater`.
        let next = self.next_steps(&followed);
        let decision = &followed.decision;
        let is_repair = self.analysis.missing_module.is_some();
        // What is already there and that nothing asks for here, as before: a driver whose card is not
        // known to be there, or a signature without any kernel to sign.
        let is_of_no_use = |step: &Step| {
            let entry = self.entries.get(*step);
            let lift = lift_of(entry, self.catalogue, self.analysis);
            let is_named = || self.asked.iter().any(|asked| asked.entry.id == entry.id);
            // The local key leaves once the driver works again.
            let is_lifted = |lift| self.has(&steps, lift) || is_repair && is_named();
            let is_lifted = lift.is_some_and(is_lifted);
            decision.kept.contains(step) && !suits(entry, self.analysis) && !is_lifted
        };
        let is_told = |step: &&Step| {
            let is_later = decision.later.contains(step) && !next.contains(step);
            (is_repair || !is_later) && !is_of_no_use(step)
        };
        let told: Vec<_> = steps.iter().filter(is_told).copied().collect();
        let entries = |steps: &[Step]| -> Vec<_> {
            steps.iter().map(|step| self.entries.get(*step)).collect()
        };
        let as_is = self.left_as_is(decision);
        let mut told = entries(&told);
        // Nobody asks for this key by itself.
        let key = self.entries.get(Step::EnrolUniversalBlueKey);
        let is_used = told.iter().any(|m| m.is_driver_for_secure_boot());
        told.retain(|m| m.id != key.id || is_used);
        told.extend(as_is.map(|step| self.entries.get(step)));
        let in_place = self.driver_in_place(&told, &left_out);
        told.extend(in_place);
        let selection = essentials.clone().with_entries(&told);
        let (selection, _) = resolution.preselect(resolution.follow_choices_from(selection)?);
        let selection = self.attribute(selection);

        let nothing_asked = self.follow(&[]).map_err(|reason| self.error(reason))?;
        let alone = essentials
            .clone()
            .with_entries(&entries(&self.all_steps(&nothing_asked)));
        let (without_additions, _) = resolution.preselect(alone);

        let mut first = entries(&next);
        first.extend(self.software_for_later(&selection, &first));
        let next_pass = (!first.is_empty() && !is_repair)
            .then(|| self.next_pass(&resolution, decision, &steps, &first, &selection));
        let wanted = match &next_pass {
            Some(next) => selection.keeping(|m| !next.has(m)),
            None => selection.clone(),
        };
        // Until the driver works, only what repairs it.
        let ready = if is_repair {
            let to_run =
                |m: &Modification| wanted.contains(&m.id) && self.analysis.state(m).to_run();
            let repair = repair_of_driver(self.catalogue, self.analysis, to_run);
            let now = entries(&decision.now);
            let comes = |m: &Modification| {
                // One that Secure Boot refuses never keeps the default place.
                let is_way_back = m.role == Some(Role::FedoraByDefault);
                let is_now = m.role.is_none() || now.iter().any(|entry| entry.id == m.id);
                is_now && (is_way_back || repair.contains(m.id.as_str()))
            };
            wanted.keeping(|m| !to_run(m) || comes(m))
        } else {
            wanted.clone()
        };
        let refused_kernels = self.refused_kernels(decision);
        let postponed = self.postponed(&followed, &next);
        let order = self.in_order(&ready, &steps);
        let needs_driver = self.kernel_needs_driver(&followed);
        let kernel_needs_driver = needs_driver.is_some();
        let explained = Explained {
            follower: self,
            decision,
            ready: &ready,
            next: next_pass.as_ref(),
            needs_driver,
            order: &order,
        };
        let warnings = resolution.warnings(&ready, next_pass.as_ref(), explained.warnings());
        let repair = self.entries.get(Step::FedoraByDefault);
        let repair = (refused_kernels.is_some() && ready.contains(&repair.id)).then_some(repair);
        Ok(Settled {
            order,
            warnings,
            given_up: self.given_up(&steps),
            kernel_needs_driver,
            selection,
            without_additions,
            next_pass,
            wanted,
            ready,
            refused_kernels,
            are_kernels_unknown: decision.notes.contains(&Note::KernelUnknown),
            repair,
            left_out,
            postponed,
            choices,
        })
    }

    /// The driver that is there, if it stays as it is. Without a known card, nothing asks for it.
    fn left_as_is(&self, decision: &Decision) -> Option<Step> {
        let step = decision.stays_as_is.map(Step::InstallDriver)?;
        suits(self.entries.get(step), self.analysis).then_some(step)
    }

    /// The driver built here that the user asks for and that is there, where only its next signature is
    /// to come: the decision has no step for it. The key of a driver "Protected Games" is needed first.
    fn driver_in_place(
        &self,
        told: &[&'a Modification],
        left_out: &[LeftOut],
    ) -> Option<&'a Modification> {
        let is_left_out = |entry: &Modification| left_out.iter().any(|(id, _)| *id == entry.id);
        let excludes = |m: &Modification, entry: &Modification| {
            is_driver(m) || exclude_each_other(m, entry) || exclude_each_other(entry, m)
        };
        let mut entries = self.asked.iter().map(|asked| asked.entry);
        entries.find(|entry| {
            is_driver(entry)
                && !entry.is_driver_for_secure_boot()
                && suits(entry, self.analysis)
                && self.analysis.is_applied(entry)
                && !self.analysis.state(entry).to_run()
                && !is_left_out(entry)
                && !told.iter().any(|m| excludes(m, entry))
        })
    }

    /// See [`Settled::postponed`].
    fn postponed(&self, followed: &Followed, next: &[Step]) -> Vec<(String, ExcludedReason)> {
        if self.analysis.missing_module.is_some() {
            let asked = self.asked.iter().map(|asked| asked.entry.id.clone());
            let reason = |id| (id, ExcludedReason::DriverModuleMissing);
            return asked.map(reason).collect();
        }
        let entry = Step::AddEacEntry;
        let waits = followed.decision.later.contains(&entry) && !next.contains(&entry);
        let removal = self.entries.get(Step::RemoveLocalKey).id.clone();
        let reason = ExcludedReason::AwaitingKeyRemoval { removal };
        let postponed = waits.then(|| (self.entries.get(entry).id.clone(), reason));
        postponed.into_iter().collect()
    }

    /// What the decision is made of, whether it is there or not, in the order of application. What is
    /// left to do to the driver that is there is not something that a choice brings.
    fn all_steps(&self, followed: &Followed) -> Vec<Step> {
        let decision = &followed.decision;
        let installed = self.installed_driver();
        let later = decision
            .later
            .iter()
            .filter(|step| Some(**step) != installed);
        let steps = decision.kept.iter().chain(&decision.now).chain(later);
        sorted(steps.copied())
    }

    /// What the plan says of the steps of later. A driver that does not work without its key is only told
    /// with this key: once it is accepted, what is left to do to the driver comes by itself.
    fn told_later(&self, decision: &Decision) -> Vec<Step> {
        let works = match self.facts.driver {
            InstalledDriver::Ours { driver, module } => {
                driver.is_built_here() && module != Module::Refused
            }
            InstalledDriver::None
            | InstalledDriver::RpmFusion { .. }
            | InstalledDriver::Unknown => true,
        };
        let installed = self.installed_driver();
        let later = decision.later.iter().copied();
        later
            .filter(|step| works || Some(*step) != installed)
            .collect()
    }

    fn installed_driver(&self) -> Option<Step> {
        match self.facts.driver {
            InstalledDriver::Ours { driver, .. } => Some(Step::InstallDriver(driver)),
            InstalledDriver::None
            | InstalledDriver::RpmFusion { .. }
            | InstalledDriver::Unknown => None,
        }
    }

    /// The steps of the next pass: they wait for a key only. The entry of the protected games also
    /// waits for the local key to leave, which takes one more restart.
    fn next_steps(&self, followed: &Followed) -> Vec<Step> {
        let decision = &followed.decision;
        if !decision.notes.contains(&Note::KeyFirst) {
            return Vec::new();
        }
        let leaves = decision.later.contains(&Step::RemoveLocalKey)
            || decision.now.contains(&Step::RemoveLocalKey);
        let is_next = |step: &Step| *step != Step::AddEacEntry || !leaves;
        let later = self.told_later(decision).into_iter();
        later.filter(is_next).collect()
    }

    /// The software that also waits for this key: it is to sign its module, or the driver that keeps it
    /// out only leaves then. `next`: what does not come in this pass either, perhaps the kernel that
    /// would have this module.
    fn software_for_later(
        &self,
        selection: &Selection<'a>,
        next: &[&'a Modification],
    ) -> Vec<&'a Modification> {
        let comes = |m: &Modification| {
            selection.contains(&m.id) && !next.iter().any(|later| later.id == m.id)
        };
        let awaits = |m: &&Modification| {
            let obstacle = ModuleObstacle::of(m, self.catalogue, self.analysis, comes);
            let is_there = |m: &Modification| self.analysis.is_applied(m);
            let is_kept_out = !in_the_way(m, self.catalogue, comes, is_there).is_empty();
            (obstacle == Some(ModuleObstacle::AwaitsKey) || !next.is_empty() && is_kept_out)
                && self.analysis.state(m).to_run()
        };
        selection.modifications().filter(awaits).collect()
    }

    fn next_pass(
        &self,
        resolution: &Resolution<'a, '_>,
        decision: &Decision,
        steps: &[Step],
        first: &[&'a Modification],
        selection: &Selection<'a>,
    ) -> NextPass<'a> {
        let brings_protected = first.iter().any(|m| m.is_driver_for_secure_boot());
        let key = if brings_protected && !decision.now.contains(&Step::EnrolLocalKey) {
            Step::EnrolUniversalBlueKey
        } else {
            Step::EnrolLocalKey
        };
        let driver = first.iter().find(|m| is_driver(m));
        let mut waiting = first.to_vec();
        while let Some(held) = selection.modifications().find(|m| {
            let is_waiting = |id: &String| waiting.iter().any(|w| w.id == *id);
            let has = |id: &&String| selection.contains(id);
            let mut any = m.requires_any.iter().filter(has).peekable();
            !is_waiting(&m.id)
                && self.analysis.state(m) != State::Done
                && m.role.is_none()
                && (m.requires.iter().any(is_waiting)
                    || any.peek().is_some() && any.all(is_waiting))
        }) {
            waiting.push(held);
        }
        // What only came for software that waits is of no use before it, as without its file.
        while let Some(held) = selection.modifications().find(|m| {
            let is_waiting = |id: &String| waiting.iter().any(|w| w.id == *id);
            let dependents = resolution.dependents(m, selection);
            let is_for_these =
                m.on_demand && !dependents.is_empty() && dependents.iter().all(is_waiting);
            let accompanied = m.accompanies.as_ref().filter(|software| {
                let behind = resolution.software_behind(m, selection);
                behind == Some(software) && selection.choice_behind(&m.id).is_none()
            });
            m.role.is_none()
                && self.analysis.state(m) != State::Done
                && !is_waiting(&m.id)
                && (is_for_these || accompanied.is_some_and(is_waiting))
        }) {
            waiting.push(held);
        }
        let mut order = self.in_order(selection, steps);
        order.retain(|m| waiting.iter().any(|w| w.id == m.id));
        NextPass {
            key: self.entries.get(key),
            waiting: order,
            kept: driver.map_or_else(Vec::new, |driver| {
                // Its own update signs it anew. So does it if nothing else shows what works here.
                let besides = self.drivers_besides(driver);
                let is_there = self.analysis.is_applied(driver) || besides.is_empty();
                let itself = is_there.then_some(driver.id.as_str()).into_iter();
                itself.chain(besides).collect()
            }),
        }
    }

    /// The drivers that are there, or perhaps: modifications, then leftovers.
    fn drivers_besides(&self, driver: &Modification) -> Vec<&'a str> {
        let is_absent = |presence| matches!(presence, Presence::Absent);
        let drivers = self.catalogue.modifications.iter().filter(|m| {
            is_driver(m) && m.id != driver.id && may_have_its_hardware(m, self.analysis) && {
                let (state, is_there) = self.analysis.state_for_decision(m);
                is_there || !is_absent(state.into())
            }
        });
        let leftover = self.entries.leftover(LeftoverRole::OtherDriver);
        let leftover = (!is_absent(self.analysis.presence(leftover))).then_some(&leftover.id);
        let ids = drivers.map(|m| &m.id).chain(leftover);
        ids.map(String::as_str).collect()
    }

    /// The first of these drivers that is only perhaps there, then the one of another program.
    fn unknown_driver(&self, is_it: impl Fn(Driver) -> bool) -> Option<String> {
        let mut drivers = DRIVERS.into_iter().filter(|driver| is_it(*driver));
        let entry = |driver| self.entries.get(Step::InstallDriver(driver));
        let is_unknown = |m: &Modification| {
            let (state, is_there) = self.analysis.state_for_decision(m);
            let is_unanswered = matches!(state, State::Undetermined { .. });
            is_unanswered && !is_there && may_have_its_hardware(m, self.analysis)
        };
        let leftover = self.entries.leftover(LeftoverRole::OtherDriver);
        let presence = self.analysis.presence(leftover);
        let is_leftover = matches!(presence, Presence::Undetermined(_));
        let driver = drivers.find(|driver| is_unknown(entry(*driver)));
        driver
            .map(|driver| entry(driver).id.clone())
            .or(is_leftover.then(|| leftover.id.clone()))
    }

    /// In the order of the decision, which the other modifications follow as they need.
    fn in_order(&self, selection: &Selection<'a>, steps: &[Step]) -> Vec<&'a Modification> {
        let steps: Vec<_> = steps
            .iter()
            .map(|step| self.entries.get(*step))
            .filter(|entry| selection.contains(&entry.id))
            .collect();
        let mut order: Vec<&Modification> = Vec::new();
        while let Some(next) = self.catalogue.modifications.iter().find(|m| {
            let is_placed = |id: &String| order.iter().any(|placed| placed.id == *id);
            let is_ready = |ids: &[String]| {
                let mut needed = ids.iter().filter(|id| selection.contains(id)).peekable();
                needed.peek().is_none() || needed.any(is_placed)
            };
            let mut requires = m.requires.iter().filter(|id| selection.contains(id));
            let mut before = steps.iter().take_while(|entry| entry.id != m.id);
            selection.contains(&m.id)
                && !is_placed(&m.id)
                && requires.all(is_placed)
                && is_ready(&m.requires_any)
                && (m.role.is_none() || before.all(|entry| is_placed(&entry.id)))
        }) {
            order.push(next);
        }
        order
    }

    /// Each step has the choice that names it, or else the first one that brings it.
    fn attribute(&self, selection: Selection<'a>) -> Selection<'a> {
        let brings: Vec<_> = self
            .asked
            .iter()
            .map(|asked| {
                let steps = self.follow(&[asked]).map(|f| self.all_steps(&f));
                (asked, steps.unwrap_or_default())
            })
            .collect();
        selection.with_choices(|entry| {
            entry.role?;
            let named = self.asked.iter().find(|asked| asked.entry.id == entry.id);
            let brought = || {
                let mut brings = brings.iter();
                let is_it = |step: &Step| self.entries.get(*step).id == entry.id;
                brings.find(|(_, steps)| steps.iter().any(is_it))
            };
            let asked = named.or_else(|| brought().map(|(asked, _)| *asked))?;
            Some(asked.choice.id.as_str())
        })
    }

    /// The driver that would come by itself, if the user had not refused it or its key.
    fn given_up(&self, steps: &[Step]) -> Vec<&'a Modification> {
        if self.facts.driver != InstalledDriver::None || steps.iter().any(is_install_of_driver) {
            return Vec::new();
        }
        let all: Vec<_> = self.asked.iter().collect();
        let followed = self.follow_with(&all, &[]).ok();
        let driver = followed.and_then(|f| f.decision.goal.driver());
        let driver = driver.map(|driver| self.entries.get(Step::InstallDriver(driver)));
        driver.into_iter().collect()
    }

    /// The choices that this computer can follow, and why it cannot follow the others.
    fn without_impossible(&self, followed: &Followed, steps: &[Step]) -> (Choices, Vec<LeftOut>) {
        let mut left_out: Vec<LeftOut> = Vec::new();
        for (part, reason) in &followed.left_out {
            let of_part = self.asked.iter().filter(|asked| is_of(asked.entry, *part));
            for asked in of_part {
                let reasons = self.reasons(asked.entry, *reason);
                left_out.extend(reasons.map(|reasons| (asked.entry.id.clone(), reasons)));
            }
        }
        let mut dependents: Vec<LeftOut> = Vec::new();
        for asked in self.asked.iter().filter(|a| a.choice.id != a.entry.id) {
            if self.has(steps, asked.entry) {
                continue;
            }
            let missing = vec![asked.entry.id.clone()];
            let reason = if asked.choice.requires.contains(&asked.entry.id) {
                ExcludedReason::MissingPrerequisites { missing }
            } else {
                let candidates = asked.choice.requires_any.clone();
                ExcludedReason::NoAlternativePrerequisite { candidates }
            };
            dependents.push((asked.choice.id.clone(), vec![reason]));
        }
        left_out.extend(dependents);
        // It comes without being asked for, unless something is in its way.
        let games = self.entries.get(Step::AddEacEntry);
        let is_told = self.choices.refused.contains(&games.id)
            || left_out.iter().any(|(id, _)| *id == games.id);
        if suits(games, self.analysis) && !self.has(steps, games) && !is_told {
            let reasons = self.reasons_if_asked(games);
            left_out.extend(reasons.map(|reasons| (games.id.clone(), reasons)));
        }
        let mut choices = self.choices.clone();
        let is_left_out = |id: &String| left_out.iter().any(|(other, _)| other == id);
        choices.added.retain(|id| !is_left_out(id));
        (choices, left_out)
    }

    /// Why it would not come either if the user asked for it.
    fn reasons_if_asked(&self, entry: &'a Modification) -> Option<Vec<ExcludedReason>> {
        let one = Asked {
            choice: entry,
            entry,
        };
        let all: Vec<_> = self.asked.iter().chain([&one]).collect();
        let reason = match self.follow(&all) {
            Ok(followed) => {
                let mut left_out = followed.left_out.into_iter();
                left_out.find(|(part, _)| is_of(entry, *part))?.1
            }
            Err(reason) => reason,
        };
        self.reasons(entry, reason)
    }

    /// Why this computer cannot follow it, the main reason first. `None` if its conditions in the
    /// catalogue say it already: they name what this computer lacks.
    fn reasons(
        &self,
        entry: &'a Modification,
        reason: Contradiction,
    ) -> Option<Vec<ExcludedReason>> {
        let unsuited = unsuited_reasons(entry, self.analysis);
        let main = match reason {
            // Its place by default only lacks the kernel.
            _ if entry.role == Some(Role::CachyosByDefault) => {
                let candidates = entry.requires_any.clone();
                ExcludedReason::NoAlternativePrerequisite { candidates }
            }
            Contradiction::CachyosNeedsPerformance
            | Contradiction::LocalKeyWithProtectedGames
            | Contradiction::CachyosWithProtectedDriver
            | Contradiction::PerformanceWithProtectedGames
            | Contradiction::ProtectedGamesNeedTheirDriver
            | Contradiction::NeedsRefused(_)
            | Contradiction::TwoDrivers
            | Contradiction::TwoDefaultKernels
            | Contradiction::NotPossibleHere(Obstacle::DriverBuiltHere) => {
                let mut reasons = self.incompatible_with_driver(entry);
                if reasons.is_empty() {
                    // Nothing tells whether the driver that is there is the one that it needs.
                    let missing = self.drivers_besides(entry).into_iter().map(str::to_owned);
                    let missing = Vec::from_iter(missing);
                    let needs = ExcludedReason::MissingPrerequisites { missing };
                    let is_so = reason == Contradiction::NotPossibleHere(Obstacle::DriverBuiltHere);
                    reasons.extend(is_so.then_some(needs));
                }
                // Otherwise, the rest of the plan is in its way, and says it.
                return (!reasons.is_empty())
                    .then(|| reasons.into_iter().chain(unsuited).collect());
            }
            Contradiction::NotPossibleHere(_) if !unsuited.is_empty() => return None,
            Contradiction::NotPossibleHere(obstacle) => missing(obstacle),
        };
        Some(std::iter::once(main).chain(unsuited).collect())
    }

    /// The drivers that are there, or perhaps, and that cannot be with it.
    fn incompatible_with_driver(&self, entry: &Modification) -> Vec<ExcludedReason> {
        let leftover = self.entries.leftover(LeftoverRole::OtherDriver);
        // The local key signs a driver that is built here, and the protected games refuse it.
        let is_for_games = is_of(entry, Part::ProtectedGames);
        let is_in_the_way = |id: &&str| {
            let mut modifications = self.catalogue.modifications.iter();
            let driver = modifications.find(|m| m.id == **id);
            driver.map_or_else(
                || is_for_games || leftover.conflicts.contains(&entry.id),
                |driver| {
                    is_for_games && !driver.is_driver_for_secure_boot()
                        || exclude_each_other(entry, driver)
                        || exclude_each_other(driver, entry)
                },
            )
        };
        let drivers = self.drivers_besides(entry);
        let drivers = drivers.into_iter().filter(is_in_the_way);
        let (leftovers, with): (Vec<_>, Vec<_>) = drivers
            .map(str::to_owned)
            .partition(|id| *id == leftover.id);
        let with = (!with.is_empty()).then_some(ExcludedReason::Incompatible { with });
        let leftovers =
            (!leftovers.is_empty()).then_some(ExcludedReason::LeftoverIncompatible { leftovers });
        with.into_iter().chain(leftovers).collect()
    }

    /// Those that are there, all refused for the same reason.
    fn refused_kernels(&self, decision: &Decision) -> Option<RefusedKernels> {
        decision.notes.iter().find_map(|note| match note {
            Note::KernelRefused(refusal) => Some(RefusedKernels {
                kernels: installed_kernels(self.catalogue, self.analysis),
                cause: (*refusal).into(),
            }),
            _ => None,
        })
    }

    /// The kernel that is asked for next to the driver "Protected Games", which stays.
    fn kernel_needs_driver(&self, followed: &Followed) -> Option<NeedsDriver<'a>> {
        let is_it = |(part, reason): &&(Part, Contradiction)| {
            *part == Part::Kernel && *reason == Contradiction::CachyosNeedsPerformance
        };
        followed.left_out.iter().find(is_it)?;
        let series = match followed.decision.goal.driver()? {
            Driver::Protected(series) | Driver::Performance(series) => series,
        };
        Some(NeedsDriver {
            kernel: cachyos::variant(self.catalogue, self.analysis)?,
            series,
        })
    }
}

/// The CachyOS kernel that is asked for next to the driver "Protected Games" of this series.
struct NeedsDriver<'a> {
    kernel: &'a Modification,
    series: Series,
}

/// What the decision asks of this computer besides the conditions of the catalogue.
fn missing(obstacle: Obstacle) -> ExcludedReason {
    let undetermined = |detections: &[Detection]| ExcludedReason::Undetermined {
        detections: detections.to_vec(),
    };
    let absent = |detection| ExcludedReason::NotDetected {
        detections: vec![detection],
    };
    match obstacle {
        Obstacle::NoSuchCard | Obstacle::DriverBuiltHere => absent(Detection::GpuNvidiaCurrent),
        Obstacle::CardUnknown => {
            undetermined(&[Detection::GpuNvidiaCurrent, Detection::GpuNvidia580xx])
        }
        Obstacle::NoSecureBoot => absent(Detection::SecureBootAvailable),
        Obstacle::FirmwareUnknown => undetermined(&[Detection::SecureBoot]),
        Obstacle::ProcessorTooOld => absent(Detection::CpuV2),
        Obstacle::ProcessorUnknown => undetermined(&[Detection::CpuV2]),
        Obstacle::NothingToSign => absent(Detection::SecureBoot),
        Obstacle::KeysUnknown => undetermined(&[Detection::UnknownMok]),
        Obstacle::OtherUnknownKey | Obstacle::LocalKey => ExcludedReason::RuledOut {
            detections: vec![Detection::UnknownMok],
            lifted_by: None,
        },
        Obstacle::NoTpmOrIommu => absent(Detection::Tpm2),
        Obstacle::TpmOrIommuUnknown => undetermined(&[Detection::Tpm2]),
    }
}

/// In the order of application.
fn sorted(steps: impl Iterator<Item = Step>) -> Vec<Step> {
    let mut steps = Vec::from_iter(steps);
    steps.sort_by_key(Step::place);
    steps
}

fn is_of(entry: &Modification, part: Part) -> bool {
    let role = entry.role;
    match part {
        Part::LocalKey => role == Some(Role::EnrolLocalKey),
        Part::Driver => is_driver(entry),
        Part::ProtectedGames => [Role::AddEacEntry, Role::RemoveLocalKey]
            .map(Some)
            .contains(&role),
        Part::Kernel => entry.is_cachyos_kernel() || role == Some(Role::CachyosByDefault),
    }
}

fn is_install_of_driver(step: &Step) -> bool {
    matches!(step, Step::InstallDriver(_))
}
