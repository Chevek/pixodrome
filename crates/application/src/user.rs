//! The user who asks for the application, as root finds them without trusting the interface.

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
}
