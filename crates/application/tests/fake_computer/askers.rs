//! Who asks the root helper to apply something: an interface, which can only do it through the flow,
//! or any other program of the user, with the list that it wants.

use pixodrome_application::flow::{
    Preliminaries, PreliminaryInputs, PreliminaryStep as Step, plan,
};
use pixodrome_application::session::{Ending, Helper, LogCopy};
use pixodrome_application::{Event, RefusalReason, Report};
use pixodrome_engine::{
    Analysis, Catalogue, Choices, INSTALLED_CATALOGUE, Machine, analyse, load_catalogue,
};

use super::FakeComputer;

#[allow(dead_code)]
impl FakeComputer {
    /// What the helper answers by itself to these arguments, without the flow: its report, or why it
    /// refuses all of them.
    pub fn ask_root(&self, arguments: &[&str]) -> Result<Report, Vec<RefusalReason>> {
        self.ask_root_telling(arguments).1
    }

    /// The same, with every event.
    pub fn ask_root_telling(
        &self,
        arguments: &[&str],
    ) -> (Vec<Event>, Result<Report, Vec<RefusalReason>>) {
        let arguments: Vec<_> = arguments.iter().map(|one| one.to_string()).collect();
        let mut events = Vec::new();
        let code = self.run(&arguments, &mut |line| {
            events.push(serde_json::from_str(line).unwrap());
        });
        assert_eq!(code.unwrap(), Some(0));
        let answer = match events.last() {
            Some(Event::Report(report)) => Ok(report.clone()),
            Some(Event::Refused { reasons, .. }) => Err(reasons.clone()),
            other => panic!("{arguments:?}: {other:?}"),
        };
        (events, answer)
    }

    /// What an interface reads here before any plan.
    pub fn read(&self) -> (Catalogue, Analysis) {
        let machine = &self.machine;
        let catalogue = load_catalogue(&machine.read_file(INSTALLED_CATALOGUE).unwrap()).unwrap();
        let mut analysis = analyse(machine).unwrap();
        analysis.check_states(machine, &catalogue);
        (catalogue, analysis)
    }

    /// Applies the plan for these choices as an interface does, with this helper. The user says yes
    /// to all that is asked, and the system is up to date.
    pub fn apply(
        &self,
        choices: &Choices,
        helper: &dyn Helper,
        copy: Option<LogCopy>,
        on_event: &mut dyn FnMut(&Event),
    ) -> Ending {
        let machine = &self.machine;
        let (catalogue, analysis) = self.read();
        let planned = plan(machine, &catalogue, &analysis, choices.clone()).unwrap();
        let inputs = PreliminaryInputs {
            plan: &planned.plan,
            choices: &planned.choices,
            offered: &planned.offered,
            catalogue: &catalogue,
            analysis: &analysis,
            agreed_on: None,
            is_attended: true,
        };
        let mut preliminaries = Preliminaries::new(machine, inputs);
        self.agree_to_all(&mut preliminaries);
        let authorisation = preliminaries.authorise().ok().unwrap();
        authorisation.send(helper, self, copy, on_event)
    }

    /// Until nothing comes before the application any more.
    pub fn agree_to_all(&self, preliminaries: &mut Preliminaries) {
        loop {
            match preliminaries.next_step() {
                Step::Search(mut search) => {
                    search.run(&self.machine);
                    preliminaries.searched(search);
                }
                Step::FinalAgreement { changes } => preliminaries.accept(changes),
                Step::Searched { .. } | Step::MokScreenOnSite => {}
                Step::Ready => return,
                other => panic!("{other:?}"),
            }
        }
    }
}
