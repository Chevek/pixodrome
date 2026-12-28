//! The brand of the computer or of its motherboard, for the steps to follow in the firmware.

use serde::Serialize;

use crate::Machine;

/// A family of computers whose firmware menus are documented well enough to name
/// them. The brand alone is not enough: the menus of a laptop differ from those
/// of a motherboard. The sources are in `documentations/secure-boot.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Brand {
    AsusDesktop,
    AsusLaptop,
    MsiDesktop,
    GigabyteDesktop,
    Thinkpad,
    FrameworkLaptop,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Maker {
    Asus,
    Msi,
    Gigabyte,
    Lenovo,
    Framework,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Chassis {
    Desktop,
    Portable,
}

/// `None` if the brand is unknown or unreadable: a wrong path in the firmware
/// would be worse than none.
pub(crate) fn detect(machine: &dyn Machine) -> Option<Brand> {
    let read = |name: &str| {
        let content = machine.read_file(&format!("/sys/class/dmi/id/{name}"));
        Some(content.ok()?.trim().to_owned())
    };
    // The firmware is that of the motherboard, unless the maker of the computer
    // is another one, which may have changed it.
    let maker = maker(&read("board_vendor")?)?;
    let system = read("sys_vendor")?;
    if !is_placeholder(&system) && self::maker(&system) != Some(maker) {
        return None;
    }
    match (maker, chassis(&read("chassis_type")?)?) {
        (Maker::Asus, Chassis::Desktop) => Some(Brand::AsusDesktop),
        (Maker::Asus, Chassis::Portable) => Some(Brand::AsusLaptop),
        (Maker::Msi, Chassis::Desktop) => Some(Brand::MsiDesktop),
        (Maker::Gigabyte, Chassis::Desktop) => Some(Brand::GigabyteDesktop),
        (Maker::Framework, Chassis::Portable) => Some(Brand::FrameworkLaptop),
        // Lenovo gives there the name that the user knows.
        (Maker::Lenovo, Chassis::Portable) => read("product_version")?
            .starts_with("ThinkPad")
            .then_some(Brand::Thinkpad),
        _ => None,
    }
}

/// Whether the computer or its motherboard comes from Dell, or from Alienware, its
/// brand for games. Unlike [`detect`], one name is enough: this one warns of a
/// computer that may no longer start.
pub(crate) fn is_dell(machine: &dyn Machine) -> bool {
    ["sys_vendor", "board_vendor"].iter().any(|name| {
        let content = machine.read_file(&format!("/sys/class/dmi/id/{name}"));
        content.is_ok_and(|vendor| {
            let vendor = vendor.trim().to_lowercase();
            vendor.starts_with("dell") || vendor.starts_with("alienware")
        })
    })
}

/// The case and the end of these names vary between models.
fn maker(vendor: &str) -> Option<Maker> {
    let vendor = vendor.to_lowercase();
    [
        ("asus", Maker::Asus),
        ("micro-star", Maker::Msi),
        ("msi", Maker::Msi),
        ("gigabyte", Maker::Gigabyte),
        ("lenovo", Maker::Lenovo),
        ("framework", Maker::Framework),
    ]
    .into_iter()
    .find_map(|(start, maker)| vendor.starts_with(start).then_some(maker))
}

/// What a motherboard bought alone says of its computer.
fn is_placeholder(vendor: &str) -> bool {
    [
        "",
        "system manufacturer",
        "default string",
        "to be filled by o.e.m.",
    ]
    .contains(&vendor.to_lowercase().as_str())
}

/// From the numbers of SMBIOS. The small and all-in-one computers are neither:
/// some have a firmware of their own.
fn chassis(number: &str) -> Option<Chassis> {
    match number.parse::<u32>().ok()? {
        3..=7 => Some(Chassis::Desktop),
        8..=11 | 14 | 30..=32 => Some(Chassis::Portable),
        _ => None,
    }
}
