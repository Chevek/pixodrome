//! The license of a downloaded file, for an interface that forgets a part of the flow: nothing may
//! be installed without an agreement. What a user sees is tried in `crates/cli/tests/license.rs`.

use pixodrome_application::flow::{
    FileAnswer, LicenseAnswer, LicenseStatus, PreliminaryStep as Step, file_questions,
};
use pixodrome_application::session::Ending;
use pixodrome_application::{GivenFiles, Outcome};
use pixodrome_engine::INSTALLED_CATALOGUE;

use crate::fake_computer::{Execution, FakeComputer};
use crate::preliminaries::lead;
use crate::support::{choices, computer};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "editor"
mode = "optional"
default = false
title = "Editor"
windows = "None"
summary = "Installs an editor."
guided = "downloaded-file"
file_page = "https://editor.example/"
file_names = ["Editor*.zip"]
check_file = "check file"
space_needed = "space"
prepare_file = "prepare"
accepted_license = "~/editor/license.txt"
check = "check editor"
user_commands = "install editor"
"#;

/// Where the interface stops, before it gives these files and applies the plan all the same.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Forgets {
    TheLicense,
    ThePreparation,
    TheQuestion,
    Nothing,
}

fn apply(computer: &FakeComputer, forgets: Forgets) -> Outcome {
    let added = choices(&["editor"], &[]);
    lead(computer, &added, true, |preliminaries| {
        assert_eq!(preliminaries.next_step(), Step::Files);
        let mut files = GivenFiles::for_plan(preliminaries.plan());
        let mut question = file_questions(preliminaries.plan()).remove(0);
        let file = FileAnswer::File("/file".into());
        question
            .answer(&computer.machine, file, &mut files)
            .unwrap();
        if forgets != Forgets::TheLicense {
            let preparation = question.license(&computer.machine, &mut files).unwrap();
            let preparation = preparation.unwrap();
            if forgets != Forgets::ThePreparation {
                let license = preparation.run(&computer.machine, computer, &mut files, &mut |_| {});
                let Ok(LicenseStatus::ToAccept(license)) = license else {
                    panic!("nothing to ask");
                };
                if forgets != Forgets::TheQuestion {
                    license.answer(LicenseAnswer::Accepted, &mut files);
                }
            }
        }
        preliminaries.given(files);
        computer.agree_to_all(preliminaries);
        let authorisation = preliminaries.authorise().ok().unwrap();
        let ending = authorisation.send(computer, computer, None, &mut |_| {});
        let Ending::Finished(report) = ending else {
            panic!("{ending:?}");
        };
        report.steps[0].outcome.clone()
    })
}

#[test]
fn nothing_is_installed_without_the_answer_of_the_user() {
    for forgets in [
        Forgets::TheLicense,
        Forgets::ThePreparation,
        Forgets::TheQuestion,
        Forgets::Nothing,
    ] {
        let script = "/usr/libexec/pixodrome/pixodrome-downloaded-file";
        let mut computer = computer("GNOME").with_home();
        computer.machine = std::mem::take(&mut computer.machine)
            .file(INSTALLED_CATALOGUE, CATALOGUE)
            .command("check editor", 1, "")
            .command(&format!("{script} judge '/file'"), 0, "")
            .command("export DOWNLOADED_FILE='/file'\ncheck file", 0, "")
            .printing_command("export DOWNLOADED_FILE='/file'\nspace", "10\n")
            .printing_command(&format!("{script} free"), "10\n");
        let text = Execution::succeeds().preparing("license.txt", b"Text");
        let install = Execution::succeeds().changing("check editor", 0);
        let computer = computer
            .when_run_in_session("prepare", text)
            .when_run_in_session("install editor", install);
        let outcome = apply(&computer, forgets);
        let installs = computer.executed_in_session();
        let installs = installs.contains(&"install editor".to_owned());
        assert_eq!(installs, forgets == Forgets::Nothing, "{forgets:?}");
        let expected = if installs {
            Outcome::Applied
        } else {
            Outcome::LicenseNotAccepted
        };
        assert_eq!(outcome, expected, "{forgets:?}");
        assert!(!computer.home().join(".local/share/pixodrome").exists());
    }
}
