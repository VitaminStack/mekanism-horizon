//! The Configuration Card (M07, Wave 5): what it copies and between which blocks. Horizon-free,
//! so its tests run in `logic/energy`; the host side is `cards.rs`.
//!
//! Upstream (Mekanism 26.3): `ItemConfigurationCard` (sneak + use on a block stores the block's
//! `writeConfigurationData` with its name and type; use pastes it when
//! `isConfigurationDataCompatible`; sneak + use in the air clears it), `TileEntityMekanism`
//! (redstone control), `TileEntityConfigurableMachine` (side config and eject), the factories and
//! their base machines (`MekanismUtils.isSameTypeFactory`: a machine and every tier of its factory
//! take each other's data), `TileEntityLogisticalSorter`, `TileEntityDigitalMiner`,
//! `TileEntityOredictionificator` (filters and settings).

use super::factory;

pub const ITEM: &str = "mekanism:configuration_card";

/// The block entity NBT keys a card carries, when the block has them. Anything else a card's data
/// holds is ignored on paste.
pub const KEYS: [&str; 15] = [
    // Side configuration and eject (`sideconfig.rs`), redstone control (`process.rs`).
    "mekanism_config_items",
    "mekanism_config_fluids",
    "mekanism_config_chemicals",
    "mekanism_config_energy",
    // Strict input and the colour of each side (`TileComponentEjector`, `sideconfig::Strict`).
    "mekanism_strict_input",
    "mekanism_redstone",
    // The Energy Cube's side modes (`lib.rs`).
    "mekanism_sides",
    // Logistical Sorter (`sorters.rs`).
    "mekanism_sorter_filters",
    "mekanism_sorter",
    // Oredictionificator (`oredicts.rs`).
    "mekanism_od_filters",
    // Digital Miner (`miners.rs`).
    "mekanism_dm_radius",
    "mekanism_dm_min_y",
    "mekanism_dm_max_y",
    "mekanism_dm_flags",
    "mekanism_dm_tag",
];

/// Item custom data: the source block's id and the copied keys.
pub const DATA_NAME: &str = "mekanism_card_name";
pub const DATA: &str = "mekanism_card_data";

/// The block whose data a block takes: a factory's base machine, else the block itself.
pub fn family(block: &str) -> &str {
    match factory::find(block) {
        Some(f) => factory::TYPES[f.kind].1,
        None => block,
    }
}

/// `isConfigurationDataCompatible`: the same block, or a machine and its factories.
pub fn compatible(stored: &str, target: &str) -> bool {
    family(stored) == family(target)
}

/// The translation key and fallback name of a block (`getConfigCardName`: its description id).
pub fn name_key(block: &str) -> (String, String) {
    let (ns, path) = block.split_once(':').unwrap_or(("minecraft", block));
    let fallback = path
        .split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ");
    (format!("block.{ns}.{path}"), fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machines_and_their_factories_share_data() {
        assert!(compatible("mekanism:crusher", "mekanism:crusher"));
        assert!(compatible("mekanism:crusher", "mekanism:elite_crushing_factory"));
        assert!(compatible("mekanism:basic_crushing_factory", "mekanism:ultimate_crushing_factory"));
        assert!(!compatible("mekanism:crusher", "mekanism:enrichment_chamber"));
        assert!(!compatible("mekanism:basic_crushing_factory", "mekanism:basic_enriching_factory"));
        assert!(compatible("mekanism:energized_smelter", "mekanism:advanced_smelting_factory"));
        assert!(!compatible("mekanism:basic_energy_cube", "mekanism:elite_energy_cube"));
    }

    #[test]
    fn names_follow_the_description_id() {
        assert_eq!(
            name_key("mekanism:logistical_sorter"),
            ("block.mekanism.logistical_sorter".to_owned(), "Logistical Sorter".to_owned())
        );
    }

    #[test]
    fn keys_are_unique() {
        let mut k = KEYS.to_vec();
        k.sort();
        k.dedup();
        assert_eq!(k.len(), KEYS.len());
    }
}
