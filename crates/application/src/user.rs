//! The user who asks for the application, and the desktop of their session, as root finds
//! them without trusting the interface.

use std::time::Duration;

use pixodrome_engine::Machine;

const LIMIT: Duration = Duration::from_secs(15);

/// The user whose session asks for the application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub name: String,
    pub uid: u32,
    pub gid: u32,
    pub home: String,
}

impl User {
    /// The one that `pkexec` names, which the interface cannot choose. `None`
    /// for root, which has no session to prepare.
    pub fn from_pkexec(machine: &dyn Machine) -> Option<Self> {
        let uid: u32 = machine.env_var("PKEXEC_UID")?.parse().ok()?;
        if uid == 0 {
            return None;
        }
        let output = machine.run(&format!("getent passwd {uid}"), LIMIT).ok()?;
        let mut fields = output.stdout.lines().next()?.split(':');
        let name = fields.next().filter(|name| !name.is_empty())?.to_owned();
        let mut fields = fields.skip(1);
        let found: u32 = fields.next()?.parse().ok()?;
        let gid = fields.next()?.parse().ok()?;
        let home = fields.nth(1)?.to_owned();
        (found == uid).then_some(Self {
            name,
            uid,
            gid,
            home,
        })
    }

    /// `XDG_CURRENT_DESKTOP` as the display manager gave it to the session of this
    /// user. The interface cannot choose it: root started the process where it is
    /// read, the child of the leader of the session. `logind` has a property for
    /// the desktop too, but GDM leaves it empty.
    pub(crate) fn desktop(&self, machine: &dyn Machine) -> Option<String> {
        const NAME: &[u8] = b"XDG_CURRENT_DESKTOP=";
        let script = format!(
            r#"session="$(loginctl show-user {} --property=Display --value)" && [[ $session ]] &&
leader="$(loginctl show-session "$session" --property=Leader --value)" && (( leader > 1 )) &&
cat /proc/"$leader"/task/*/children"#,
            self.uid
        );
        let children = machine.run(&script, LIMIT).ok()?.stdout;
        children.split_whitespace().find_map(|child| {
            let environment = machine.read_bytes(&format!("/proc/{child}/environ")).ok()?;
            let mut variables = environment.split(|byte| *byte == 0);
            let value = variables.find_map(|variable| variable.strip_prefix(NAME))?;
            String::from_utf8(value.into()).ok()
        })
    }
}
