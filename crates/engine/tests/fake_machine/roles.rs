//! A small catalogue with the roles that the decision needs.

use pixodrome_engine::{INSTALLED_CATALOGUE, LeftoverRole, Role};

use super::FakeMachine;

impl FakeMachine {
    /// Installs a small catalogue whose entries have these roles, so that the decision speaks of the
    /// kernel, the driver and the key. The other roles go to entries that this computer does not have.
    #[allow(dead_code)]
    pub fn with_roles(self, catalogue: &str, roles: &[(&str, &str)]) -> Self {
        let mut machine = self;
        let mut text = catalogue.to_owned();
        for (id, role) in roles {
            let line = format!("id = \"{id}\"\n");
            assert!(text.contains(&line), "{id}");
            text = text.replacen(&line, &format!("{line}role = \"{role}\"\n"), 1);
        }
        let name = |role: serde_json::Value| role.as_str().unwrap().to_owned();
        let is_missing = |role: &String| roles.iter().all(|(_, other)| other != role);
        let modifications = Role::ALL.map(|role| name(serde_json::to_value(role).unwrap()));
        for role in modifications.into_iter().filter(is_missing) {
            let rest = match &role[..] {
                role if role.ends_with("driver-580xx") => {
                    "choice = \"nvidia\"\nwhen = [\"gpu-nvidia-580xx\"]"
                }
                role if role.ends_with("driver") => {
                    "choice = \"nvidia\"\nwhen = [\"gpu-nvidia-current\"]"
                }
                role if role.starts_with("install-cachyos") => "unsigned_kernel = true",
                _ => "",
            };
            text.push_str(&format!(
                "\n[[modification]]\nid = \"no-{role}\"\nrole = \"{role}\"\nmode = \"optional\"\n\
             default = false\n{rest}\ntitle = \"{role}\"\nwindows = \"-\"\nsummary = \"-\"\n\
             check = \"check no-{role}\"\ncommands = \"apply no-{role}\"\n"
            ));
            machine = machine.command(&format!("check no-{role}"), 1, "");
        }
        let leftovers = LeftoverRole::ALL.map(|role| name(serde_json::to_value(role).unwrap()));
        for role in leftovers.into_iter().filter(is_missing) {
            text.push_str(&format!(
                "\n[[leftover]]\nid = \"no-{role}\"\nrole = \"{role}\"\ntitle = \"{role}\"\n\
             explanation = \"-\"\ncheck = \"check no-{role}\"\n"
            ));
            machine = machine.command(&format!("check no-{role}"), 1, "");
        }
        machine.file(INSTALLED_CATALOGUE, &text)
    }
}
