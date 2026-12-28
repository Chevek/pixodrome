//! What to know before the preliminary update, without root and without downloading any
//! package. The interface asks for it, and shows it, before it starts the helper.

use std::time::Duration;

use pixodrome_engine::Machine;

/// What DNF would download and install, and the space for it. Prints `download BYTES`,
/// then `place NEEDED FREE DEVICE MOUNT`, in bytes, where it downloads, where it installs
/// and on `/boot`.
///
/// - The lists are read again, as [`super::PREPARE`] does: older ones would give another size.
/// - DNF only gives rounded totals: the exact sizes come from the repositories, package by
///   package.
/// - An old version leaves its place as soon as the new one is there, but a package that
///   is only removed leaves last: its space is not counted.
/// - No package owns most of what a kernel puts on `/boot`: the new one is expected to take
///   as much as the largest one there, and a tenth more. The kernels that DNF removes leave
///   before it comes, as `kernel-install` only adds it at the very end.
/// - Before, `pixodrome-module-build` may build the NVIDIA module: it says what this takes,
///   with the headers of the kernel, and in `/tmp`, which then has its place too.
pub const NEEDS: &str = r#"set -o pipefail
work="$(mktemp -d)" || exit 1
trap 'rm -rf -- "$work"' EXIT
# As for the search, a repository that is down is only left out.
skip='--setopt=*.skip_if_unavailable=1'
dnf upgrade --refresh --assumeno "$skip" > "$work/plan" 2> "$work/errors" ||
    grep -qx 'Operation aborted by the user.' "$work/errors" || exit 1

# The packages that are skipped are listed too, under another title.
awk '
    /^[^ ]/ {
        coming = /^(Installing|Upgrading|Downgrading|Reinstalling)( weak)?( dependencies)?:$/
        leaving = /^Removing/
        next
    }
    !NF { coming = leaving = 0; next }
    coming && $1 == "replacing" {
        replaced += $(NF - 1) * 1024 ^ (index("BKMGT", substr($NF, 1, 1)) - 1)
        next
    }
    coming || leaving { print (coming ? "in" : "out"), $1, $3 "." $2 }
    END { printf "replaced %.0f\n", replaced }
' "$work/plan" > "$work/packages" || exit 1
module=/usr/libexec/pixodrome/pixodrome-module-build
: > "$work/module"
if [[ -x $module ]]; then "$module" space < "$work/packages" > "$work/module" || exit 1; fi
{
    awk '$1 == "in" { sub(/^[0-9]+:/, "", $3); print $2 "-" $3 }' "$work/packages"
    awk '$1 == "headers" { print $2 }' "$work/module"
} | sort -u > "$work/coming"
: > "$work/found"
if [[ -s $work/coming ]]; then
    xargs -a "$work/coming" -d '\n' dnf -q repoquery --available "$skip" \
        --queryformat '%{full_nevra} %{downloadsize} %{installsize}\n' > "$work/found" || exit 1
fi
# Several repositories may have the same package.
sort -u -k 1,1 "$work/found" > "$work/sizes"
# Without one of them, the sums would be wrong.
[[ $(wc -l < "$work/coming") == "$(wc -l < "$work/sizes")" ]] || exit 1
read -r download install < <(awk '
    FILENAME != ARGV[2] { if ($1 == "again") again[$2]; next }
    { d += $2; i += $3; sub(/-[0-9]+:/, "-", $1); if ($1 in again) d += $2 }
    END { printf "%.0f %.0f\n", d, i }
' "$work/module" "$work/sizes")
replaced="$(awk '$1 == "replaced" { print $2 }' "$work/packages")"

on_boot() {
    stat --format=%s -- /boot/*-"$1" /boot/*-"$1".* 2> /dev/null | awk '{ s += $1 } END { printf "%.0f\n", s }'
}
kernels() {
    awk -v way="$1" '$1 == way && $2 ~ /^kernel(-.*)?-core$/ && $2 !~ /-modules-/ { sub(/^[0-9]+:/, "", $3); print $3 }' \
        "$work/packages"
}
largest=0 freed=0
for modules in /lib/modules/*/; do
    size="$(on_boot "$(basename "$modules")")"
    (( size <= largest )) || largest=$size
done
for version in $(kernels out); do (( freed += $(on_boot "$version") )); done

place() {
    local needed=$(( $1 > 0 ? $1 : 0 )) space
    space="$(df --block-size=1 --output=avail,source,target -- "$2" | tail -n 1)" || exit 1
    echo "place $needed $space"
}
room() { awk -v path="$1" '$1 == "room" && $3 == path { s += $2 } END { printf "%.0f\n", s }' "$work/module"; }
echo "download $download"
place "$(( download + $(room /var/lib) ))" /var/lib
place "$(( install - replaced + $(room /usr) ))" /usr
if [[ -s $work/module ]]; then place "$(room /tmp)" /tmp; fi
place "$(( $(kernels in | wc -l) * largest * 11 / 10 - freed ))" /boot"#;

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
pub fn update_needs(machine: &dyn Machine) -> Option<UpdateNeeds> {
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
pub fn is_metered(machine: &dyn Machine) -> bool {
    const YES: &str = "u 1";
    const PROBABLY: &str = "u 3";
    matches!(answer(machine, METERED).as_deref(), Some(YES | PROBABLY))
}

/// Whether the computer runs on its battery. Not if this is not known.
pub fn is_on_battery(machine: &dyn Machine) -> bool {
    answer(machine, ON_BATTERY).as_deref() == Some("b true")
}

fn answer(machine: &dyn Machine, script: &str) -> Option<String> {
    let output = machine.run(script, LIMIT).ok()?;
    (output.code == Some(0)).then(|| output.stdout.trim().to_owned())
}
