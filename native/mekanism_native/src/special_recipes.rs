//! The three special crafting recipes of Mekanism (Wave 8), without Horizon types so their tests
//! run in `logic/energy`; the grid glue is `crafting_recipes.rs`.
//!
//! Upstream (Mekanism 26.3), `common/recipe/bin/BinExtractRecipe`, `BinInsertRecipe`, `BinRecipe`
//! and `ClearConfigurationRecipe`; the clearable set follows the tag
//! `mekanism:data_component_type/config/clearable`.
//!
//! - **Bin extract**: a grid holding only one bin (one item, not a stack) with contents gives
//!   `min(contents, max stack)` of the stored item; the bin stays in its cell with those taken out.
//! - **Bin insert**: one bin plus at least one other item, all of one type, gives the bin with one
//!   item per filled cell inserted (as many as fit); the cells whose item did not fit keep it.
//! - **Clear configuration**: a grid holding only one stack with configuration data gives one of
//!   it with that data removed.
//!
//! Not ported: upstream's `FROM_RECIPE` follow-up that moves the *excess* of a stacked input
//! into the bin after the take (`BinInsertRecipe.onCrafting`; Horizon's `item_crafted` only
//! hears, it cannot change the grid), and the creative bin as an insert target.

use crate::bin::{self, Contents, Tier};

/// One filled cell of the grid.
#[derive(Clone, Debug)]
pub struct Cell {
    pub id: String,
    pub count: u32,
    /// No damage and no components: what a bin can store.
    pub plain: bool,
    /// The bin's tier and contents when the cell holds a bin item.
    pub bin: Option<(&'static Tier, Contents)>,
}

impl Cell {
    pub fn bin_of(id: &str, count: u32, contents: Contents) -> Option<Cell> {
        Some(Cell { id: id.to_owned(), count, plain: false, bin: Some((bin::tier_of(id)?, contents)) })
    }

    pub fn plain(id: &str, count: u32) -> Cell {
        Cell { id: id.to_owned(), count, plain: true, bin: None }
    }
}

/// What a bin extract makes: the item and how many, the bin's cell and its contents afterwards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extract {
    pub cell: usize,
    pub item: String,
    pub count: u32,
    pub after: Contents,
}

/// What a bin insert makes: the bin's cell and contents afterwards, the type put in and how many,
/// and the cells whose item did not fit and stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Insert {
    pub cell: usize,
    pub item: String,
    pub inserted: u32,
    pub after: Contents,
    pub left: Vec<usize>,
}

/// `BinExtractRecipe`: only one bin, one item, with something in it.
pub fn bin_extract(grid: &[Option<Cell>], max_stack: impl Fn(&str) -> u32) -> Option<Extract> {
    let mut found = None;
    for (i, c) in grid.iter().enumerate() {
        let Some(c) = c else { continue };
        let (_, _) = c.bin.as_ref()?;
        if found.is_some() || c.count > 1 {
            return None;
        }
        found = Some(i);
    }
    let cell = found?;
    let (tier, contents) = grid[cell].as_ref()?.bin.as_ref()?;
    let item = contents.item.clone()?;
    if contents.count <= 0 && !tier.creative {
        return None;
    }
    let count = (contents.count.max(0) as u32).min(max_stack(&item).max(1));
    let mut after = contents.clone();
    let taken = after.extract(tier, count);
    (taken == count && count > 0).then_some(Extract { cell, item, count, after })
}

/// `BinInsertRecipe`: one bin plus items of one plain type; one of each filled cell goes in.
pub fn bin_insert(grid: &[Option<Cell>]) -> Option<Insert> {
    let mut bin_cell = None;
    let mut item: Option<&str> = None;
    let mut filled = Vec::new();
    for (i, c) in grid.iter().enumerate() {
        let Some(c) = c else { continue };
        if c.bin.is_some() {
            if bin_cell.is_some() || c.count > 1 {
                return None;
            }
            bin_cell = Some(i);
        } else {
            if !c.plain || item.is_some_and(|have| have != c.id) {
                return None;
            }
            item = Some(&c.id);
            filled.push(i);
        }
    }
    let (cell, item) = (bin_cell?, item?);
    let (tier, contents) = grid[cell].as_ref()?.bin.as_ref()?;
    let mut after = contents.clone();
    let mut inserted = 0;
    let mut left = Vec::new();
    for &i in &filled {
        if after.insert(tier, item, 1) == 1 {
            inserted += 1;
        } else {
            left.push(i);
        }
    }
    // The creative bin takes the type but uses nothing of the offer (`Contents::insert` returns 0).
    (inserted > 0).then(|| Insert { cell, item: item.to_owned(), inserted, after, left })
}

/// The `custom_data` keys of the port that hold what upstream stores in a component of the tag
/// `mekanism:data_component_type/config/clearable`: side configuration and eject, redstone
/// control, the Configurator's, tanks', rotary and cable modes, the Sorter's, Oredictionificator's,
/// Digital Miner's and Dimensional Stabilizer's settings, the Robit's name and skin.
pub const CLEARABLE: &[&str] = &[
    "mekanism_config_items",
    "mekanism_config_fluids",
    "mekanism_config_chemicals",
    "mekanism_config_energy",
    "mekanism_strict_input",
    "mekanism_redstone",
    "mekanism_sides",
    "mekanism_mode",
    "mekanism_modes",
    "mekanism_rotary_mode",
    "mekanism_sorter_filters",
    "mekanism_sorter",
    "mekanism_sorter_rr",
    "mekanism_sorter_delay",
    "mekanism_od_filters",
    "mekanism_dm_radius",
    "mekanism_dm_min_y",
    "mekanism_dm_max_y",
    "mekanism_dm_flags",
    "mekanism_dm_tag",
    "mekanism_stabilizer_chunks",
    "mekanism_robit_name",
    "mekanism_robit_skin",
];

/// `ClearConfigurationRecipe`: only one stack, and at least one clearable key on it. Returns the
/// keys to remove.
pub fn clear_configuration<'a>(grid: &[Option<Vec<&'a str>>]) -> Option<Vec<&'a str>> {
    let mut found = None;
    for c in grid.iter().flatten() {
        if found.is_some() {
            return None;
        }
        found = Some(c);
    }
    let keys: Vec<&str> = found?.iter().copied().filter(|k| CLEARABLE.contains(k)).collect();
    (!keys.is_empty()).then_some(keys)
}

/// `EnergyInventorySlot.fillContainerOrConvert`: `need` of the `have` items in the slot become `output`
/// FE when all of it fits into the container; returns the new energy and the items left.
pub fn convert_energy(energy: i32, capacity: i32, have: u32, need: u32, output: i32) -> Option<(i32, u32)> {
    if need == 0 || have < need || output <= 0 || energy.checked_add(output)? > capacity {
        return None;
    }
    Some((energy + output, have - need))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASIC: &str = "mekanism:basic_bin";

    fn bin_with(item: Option<&str>, count: i32, locked: bool) -> Option<Cell> {
        Cell::bin_of(BASIC, 1, Contents { item: item.map(str::to_owned), count, locked })
    }

    fn stack_size(id: &str) -> u32 {
        if id == "minecraft:ender_pearl" { 16 } else { 64 }
    }

    #[test]
    fn extract_takes_up_to_one_stack_and_keeps_the_bin() {
        let grid = [None, bin_with(Some("minecraft:cobblestone"), 100, false), None, None];
        let e = bin_extract(&grid, stack_size).unwrap();
        assert_eq!((e.cell, e.item.as_str(), e.count, e.after.count), (1, "minecraft:cobblestone", 64, 36));
        let grid = [bin_with(Some("minecraft:ender_pearl"), 100, false)];
        assert_eq!(bin_extract(&grid, stack_size).unwrap().count, 16);
        let grid = [bin_with(Some("minecraft:cobblestone"), 5, false)];
        let e = bin_extract(&grid, stack_size).unwrap();
        assert_eq!((e.count, e.after.item), (5, None), "an emptied unlocked bin forgets its type");
        let grid = [bin_with(Some("minecraft:cobblestone"), 5, true)];
        assert_eq!(bin_extract(&grid, stack_size).unwrap().after.item.as_deref(), Some("minecraft:cobblestone"));
    }

    #[test]
    fn extract_needs_one_bin_with_contents_and_nothing_else() {
        assert!(bin_extract(&[bin_with(None, 0, false)], stack_size).is_none());
        assert!(bin_extract(&[bin_with(Some("minecraft:dirt"), 0, true)], stack_size).is_none());
        let two = [bin_with(Some("minecraft:dirt"), 3, false), bin_with(Some("minecraft:dirt"), 3, false)];
        assert!(bin_extract(&two, stack_size).is_none());
        let other = [bin_with(Some("minecraft:dirt"), 3, false), Some(Cell::plain("minecraft:dirt", 1))];
        assert!(bin_extract(&other, stack_size).is_none());
        let stacked = [Cell::bin_of(BASIC, 2, Contents { item: Some("minecraft:dirt".into()), count: 3, locked: false })];
        assert!(bin_extract(&stacked, stack_size).is_none());
    }

    #[test]
    fn creative_bin_extracts_without_running_dry() {
        let c = Cell::bin_of("mekanism:creative_bin", 1, Contents { item: Some("minecraft:dirt".into()), count: i32::MAX, locked: false });
        let e = bin_extract(&[c], stack_size).unwrap();
        assert_eq!((e.count, e.after.count), (64, i32::MAX));
    }

    #[test]
    fn insert_puts_one_item_per_cell() {
        let grid = [bin_with(Some("minecraft:dirt"), 10, false), Some(Cell::plain("minecraft:dirt", 5)), Some(Cell::plain("minecraft:dirt", 1)), None];
        let i = bin_insert(&grid).unwrap();
        assert_eq!((i.cell, i.inserted, i.after.count), (0, 2, 12));
        assert!(i.left.is_empty());
        let empty = [bin_with(None, 0, false), Some(Cell::plain("minecraft:dirt", 1))];
        let i = bin_insert(&empty).unwrap();
        assert_eq!((i.after.item.as_deref(), i.after.count), (Some("minecraft:dirt"), 1));
    }

    #[test]
    fn insert_leaves_what_does_not_fit_in_its_cell() {
        let full = Cell::bin_of(BASIC, 1, Contents { item: Some("minecraft:dirt".into()), count: 4_095, locked: false });
        let grid = [full, Some(Cell::plain("minecraft:dirt", 1)), Some(Cell::plain("minecraft:dirt", 1))];
        let i = bin_insert(&grid).unwrap();
        assert_eq!((i.inserted, i.after.count, i.left.clone()), (1, 4_096, vec![2]));
        let full = Cell::bin_of(BASIC, 1, Contents { item: Some("minecraft:dirt".into()), count: 4_096, locked: false });
        assert!(bin_insert(&[full, Some(Cell::plain("minecraft:dirt", 1))]).is_none());
    }

    #[test]
    fn insert_refuses_mixed_types_other_types_components_two_bins_and_no_item() {
        let bin = || bin_with(Some("minecraft:dirt"), 1, false);
        assert!(bin_insert(&[bin(), Some(Cell::plain("minecraft:dirt", 1)), Some(Cell::plain("minecraft:stone", 1))]).is_none());
        assert!(bin_insert(&[bin(), Some(Cell::plain("minecraft:stone", 1))]).is_none(), "the bin holds another type");
        let mut damaged = Cell::plain("minecraft:dirt", 1);
        damaged.plain = false;
        assert!(bin_insert(&[bin(), Some(damaged)]).is_none());
        assert!(bin_insert(&[bin(), bin(), Some(Cell::plain("minecraft:dirt", 1))]).is_none());
        assert!(bin_insert(&[bin()]).is_none());
        assert!(bin_insert(&[Some(Cell::plain("minecraft:dirt", 1)), Some(Cell::plain("minecraft:dirt", 1))]).is_none());
        let creative = Cell::bin_of("mekanism:creative_bin", 1, Contents::default());
        assert!(bin_insert(&[creative, Some(Cell::plain("minecraft:dirt", 1))]).is_none());
    }

    #[test]
    fn clear_configuration_needs_one_stack_with_a_clearable_key() {
        let a = vec!["horizon_energy", "mekanism_sides", "mekanism_redstone"];
        assert_eq!(clear_configuration(&[None, Some(a.clone())]).unwrap(), vec!["mekanism_sides", "mekanism_redstone"]);
        assert!(clear_configuration(&[Some(a.clone()), Some(a)]).is_none());
        assert!(clear_configuration(&[Some(vec!["horizon_energy", "mekanism_upgrade_speed"])]).is_none());
        assert!(clear_configuration(&[None, None]).is_none());
        assert!(clear_configuration(&[Some(vec![])]).is_none());
    }

    #[test]
    fn energy_conversion_needs_room_for_the_whole_output() {
        assert_eq!(convert_energy(0, 20_000, 3, 1, 10_000), Some((10_000, 2)));
        assert_eq!(convert_energy(10_001, 20_000, 3, 1, 10_000), None, "no partial conversion");
        assert_eq!(convert_energy(10_000, 20_000, 1, 1, 10_000), Some((20_000, 0)));
        assert_eq!(convert_energy(0, 20_000, 0, 1, 10_000), None);
        assert_eq!(convert_energy(i32::MAX, i32::MAX, 1, 1, 10), None, "no overflow");
    }
}
