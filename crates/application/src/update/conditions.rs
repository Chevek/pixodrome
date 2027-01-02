//! What to know before the preliminary update, without root and without downloading any
//! package. The interface asks for it, and shows it, before it starts the helper.

use std::time::Duration;

use pixodrome_engine::Machine;

/// What DNF would download and install, and the space for it: `download BYTES`, then lines
/// `place NEEDED FREE DEVICE MOUNT`, in bytes. The script says how it counts.
pub const NEEDS: &str = "/usr/libexec/pixodrome/pixodrome-update-needs";

/// What NetworkManager knows of the main connection.
pub const METERED: &str = "busctl --timeout=3 get-property org.freedesktop.NetworkManager \
     /org/freedesktop/NetworkManager org.freedesktop.NetworkManager Metered";

/// The same answer as the desktops show.
pub const ON_BATTERY: &str = "busctl --timeout=3 get-property org.freedesktop.UPower \
     /org/freedesktop/UPower org.freedesktop.UPower OnBattery";

/// The lists of the repositories were just read, but may have to be read again.
const NEEDS_LIMIT: Duration = Duration::from_secs(180);

const LIMIT: Duration = Duration::from_secs(5);

/// What the updates of the system take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateNeeds {
    /// In bytes. 0 if DNF finds nothing that it can install.
    pub download: u64,
    /// Where they do not fit. Nothing should then be downloaded.
    pub shortages: Vec<Shortage>,
}

/// A file system that is too full, in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortage {
    /// Where it is mounted.
    pub mount: String,
    pub needed: u64,
    pub free: u64,
}

/// To call as the user, before the agreement. It may take a while. `None`: not known.
pub(crate) fn update_needs(machine: &dyn Machine) -> Option<UpdateNeeds> {
    let output = machine.run(NEEDS, NEEDS_LIMIT).ok()?;
    (output.code == Some(0)).then_some(())?;
    let mut lines = output.stdout.lines();
    let download = lines.next()?.strip_prefix("download ")?.parse().ok()?;
    // Two places may share a device, even mounted twice as Btrfs subvolumes are.
    let mut devices: Vec<(&str, Shortage)> = Vec::new();
    for line in lines {
        let mut fields = line.strip_prefix("place ")?.split_whitespace();
        let needed: u64 = fields.next()?.parse().ok()?;
        let free = fields.next()?.parse().ok()?;
        let device = fields.next()?;
        let mount = fields.collect::<Vec<_>>().join(" ");
        match devices.iter_mut().find(|(other, _)| *other == device) {
            Some((_, place)) => place.needed = place.needed.saturating_add(needed),
            None => devices.push((
                device,
                Shortage {
                    mount,
                    needed,
                    free,
                },
            )),
        }
    }
    let places = devices.into_iter().map(|(_, place)| place);
    Some(UpdateNeeds {
        download,
        shortages: places.filter(|place| place.needed > place.free).collect(),
    })
}

/// Whether the connection is limited, or probably is, as that of a phone. Not if this is
/// not known.
pub(crate) fn is_metered(machine: &dyn Machine) -> bool {
    const YES: &str = "u 1";
    const PROBABLY: &str = "u 3";
    matches!(answer(machine, METERED).as_deref(), Some(YES | PROBABLY))
}

/// Whether the computer runs on its battery. Not if this is not known. Only to say: the flow decides
/// nothing from it.
pub fn is_on_battery(machine: &dyn Machine) -> bool {
    answer(machine, ON_BATTERY).as_deref() == Some("b true")
}

fn answer(machine: &dyn Machine, script: &str) -> Option<String> {
    let output = machine.run(script, LIMIT).ok()?;
    (output.code == Some(0)).then(|| output.stdout.trim().to_owned())
}
