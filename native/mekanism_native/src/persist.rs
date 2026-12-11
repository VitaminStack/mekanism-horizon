//! What a broken machine or factory keeps on its dropped item and gets back when placed (W7).
//!
//! Upstream 26.3 copies the block entity's attachments to the item (`TileEntityMekanism` item
//! attachments: installed upgrades, the energy container, chemical and fluid tanks, redstone control).
//! Here the same entries of the block entity's NBT travel in one `mekanism_kept` compound in the item's
//! `minecraft:custom_data`, in the same way the Energy Cube keeps its energy (`lib.rs` `loot_drops` /
//! `place_block`). Items in the slots are not carried: the game drops those itself.
//!
//! Horizon-free apart from the NBT types, so the copy rules are unit tested.

use super::process::{BUFFER, BUFFER_TYPE, USED_SO_FAR};
use super::upgrade::KEYS as UPGRADE_KEYS;
use super::upgrade::Upgrade;
use super::{Compound, ENERGY, Tag, key, read_energy};

/// The custom data compound that holds the kept entries.
pub const KEPT: &str = "mekanism_kept";

/// Block entity entries an item carries: stored energy, the chemical buffer and its type, the Horizon
/// fluid tanks, the redstone mode, the Rotary Condensentrator's mode, the per-tick chemical used so
/// far, and the installed upgrades (`upgrade::KEYS`, also the Digital Miner's and the pumps').
const ENTRIES: [&str; 12] = [
    ENERGY,
    BUFFER,
    BUFFER_TYPE,
    "fluids",
    "mekanism_redstone",
    "mekanism_rotary_mode",
    USED_SO_FAR,
    // Wave 9: the side configuration and eject per transmission, and strict input (`sideconfig.rs`).
    "mekanism_config_items",
    "mekanism_config_fluids",
    "mekanism_config_chemicals",
    "mekanism_config_energy",
    "mekanism_strict_input",
];

fn is_kept(name: &str) -> bool {
    ENTRIES.contains(&name) || UPGRADE_KEYS.contains(&name)
}

/// The entries of a block entity's NBT an item keeps; nothing at default (zero) values.
pub fn collect(nbt: &Compound) -> Compound {
    let mut kept = Compound::new();
    for (name, tag) in nbt.iter() {
        let name = name.to_string_lossy();
        let name = name.as_str();
        if !is_kept(name) {
            continue;
        }
        let empty = match tag {
            Tag::Int(0) => true,
            Tag::List(l) => l.is_empty(),
            _ => false,
        };
        if !empty {
            kept.insert(name.into(), tag.clone());
        }
    }
    kept
}

/// `collect` of a block entity: radioactive contents are let out as radiation on removal
/// (`radiations::dumped_by`), so the item does not keep them as well.
pub fn collect_of(id: &str, nbt: &Compound) -> Compound {
    let mut kept = collect(nbt);
    if super::radiations::dumped_by(id, nbt, false) > 0.0 {
        for name in [BUFFER, BUFFER_TYPE, "fluids"] {
            kept.remove(&key(&kept, name));
        }
    }
    kept
}

/// Writes kept entries back into a placed block entity's NBT (only the known names, whatever the
/// item's data holds).
pub fn restore(nbt: &mut Compound, kept: &Compound) {
    for (name, tag) in kept.iter() {
        let name = name.to_string_lossy();
        let name = name.as_str();
        if is_kept(name) {
            nbt.insert(name.into(), tag.clone());
        }
    }
}

/// The kept entries of an item's custom data.
pub fn of_item(data: &Compound) -> Option<Compound> {
    match data.get(&key(data, KEPT)) {
        Some(Tag::Compound(c)) if !c.is_empty() => Some(c.clone()),
        _ => None,
    }
}

/// The item's custom data with `kept` added (`existing` is its current data, if any).
pub fn into_item(existing: Option<Compound>, kept: Compound) -> Compound {
    let mut data = existing.unwrap_or_default();
    data.insert(KEPT.into(), Tag::Compound(kept));
    data
}

/// Tooltip lines of a machine item: its energy and installed upgrades.
pub fn tooltip(kept: &Compound) -> Vec<String> {
    let mut lines = Vec::new();
    let energy = read_energy(kept, ENERGY);
    if energy > 0 {
        lines.push(format!("Stored: {energy} FE"));
    }
    for (kind, name) in super::upgrade::ALL.into_iter().zip(UPGRADE_KEYS) {
        let n = read_energy(kept, name);
        if n > 0 {
            lines.push(format!("{}: {n} / {}", Upgrade::label(kind), kind.max()));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(nbt: &mut Compound, name: &str, v: i32) {
        nbt.insert(name.into(), Tag::Int(v));
    }

    #[test]
    fn keeps_energy_upgrades_and_chemical_only() {
        let mut nbt = Compound::new();
        int(&mut nbt, "energy", 1234);
        int(&mut nbt, "mekanism_upgrade_speed", 3);
        int(&mut nbt, "mekanism_upgrade_chemical", 2);
        int(&mut nbt, "mekanism_upgrade_muffling", 0);
        int(&mut nbt, BUFFER, 90);
        int(&mut nbt, BUFFER_TYPE, 2);
        int(&mut nbt, "mekanism_progress", 17);
        int(&mut nbt, "mekanism_uninstall", 1);
        let kept = collect(&nbt);
        assert_eq!(read_energy(&kept, ENERGY), 1234);
        assert_eq!(read_energy(&kept, "mekanism_upgrade_speed"), 3);
        assert_eq!(read_energy(&kept, "mekanism_upgrade_chemical"), 2);
        assert_eq!(read_energy(&kept, BUFFER), 90);
        assert_eq!(read_energy(&kept, BUFFER_TYPE), 2);
        assert!(kept.get(&key(&kept, "mekanism_progress")).is_none(), "progress is not kept");
        assert!(kept.get(&key(&kept, "mekanism_uninstall")).is_none());
        assert!(kept.get(&key(&kept, "mekanism_upgrade_muffling")).is_none(), "zeros are left out");
    }

    #[test]
    fn restore_round_trips_through_the_item_data() {
        let mut nbt = Compound::new();
        int(&mut nbt, "energy", 50);
        int(&mut nbt, "mekanism_upgrade_energy", 8);
        let data = into_item(None, collect(&nbt));
        let mut placed = Compound::new();
        restore(&mut placed, &of_item(&data).unwrap());
        assert_eq!(read_energy(&placed, ENERGY), 50);
        assert_eq!(read_energy(&placed, "mekanism_upgrade_energy"), 8);
        assert!(of_item(&Compound::new()).is_none());
    }

    #[test]
    fn side_config_and_strict_input_travel_on_the_item() {
        let mut nbt = Compound::new();
        nbt.insert("mekanism_config_items".into(), Tag::ByteArray(vec![1, 1, 1, 1, 1, 1, 0]));
        nbt.insert("mekanism_config_fluids".into(), Tag::ByteArray(vec![0; 7]));
        nbt.insert("mekanism_strict_input".into(), Tag::ByteArray(vec![1, 3, 0, 0, 0, 0, 0]));
        let kept = collect(&nbt);
        assert_eq!(kept.len(), 3);
        let mut placed = Compound::new();
        restore(&mut placed, &of_item(&into_item(None, kept)).unwrap());
        assert_eq!(placed.get(&key(&placed, "mekanism_strict_input")), Some(&Tag::ByteArray(vec![1, 3, 0, 0, 0, 0, 0])));
        assert!(placed.get(&key(&placed, "mekanism_config_fluids")).is_some());
        // Every key a Configuration Card copies for side config is a clearable one too.
        for k in ["mekanism_config_items", "mekanism_config_fluids", "mekanism_config_chemicals", "mekanism_config_energy", "mekanism_strict_input"] {
            assert!(crate::special_recipes::CLEARABLE.contains(&k), "{k}");
            assert!(crate::card::KEYS.contains(&k), "{k}");
        }
    }

    #[test]
    fn foreign_names_in_item_data_are_not_written() {
        let mut kept = Compound::new();
        int(&mut kept, "mekanism_owner_stuff", 7);
        int(&mut kept, "energy", 1);
        let mut placed = Compound::new();
        restore(&mut placed, &kept);
        assert_eq!(read_energy(&placed, ENERGY), 1);
        assert!(placed.get(&key(&placed, "mekanism_owner_stuff")).is_none());
    }

    #[test]
    fn tooltip_lists_energy_and_upgrades() {
        let mut kept = Compound::new();
        int(&mut kept, "energy", 10);
        int(&mut kept, "mekanism_upgrade_speed", 2);
        assert_eq!(tooltip(&kept), vec!["Stored: 10 FE".to_owned(), "Speed: 2 / 8".to_owned()]);
    }
}
