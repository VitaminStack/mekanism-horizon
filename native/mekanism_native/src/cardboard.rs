//! The Cardboard Box (Mekanism core, Wave 6): which blocks it may take, without Horizon types, so
//! the tests run in `logic/energy`. Hooks are in `cardboards.rs`.
//!
//! Upstream: `ItemBlockCardboardBox.onItemUseFirst` (an empty box, not sneaking, on a block: refuse
//! the tag `mekanism:cardboard_blacklist`, air, an unbreakable block (`getDestroySpeed == -1`), a block
//! that cannot be relocated alone (`getRelocability`: the tag `c:relocation_not_supported`, which the
//! blacklist includes; radioactive contents; blocks with bounding blocks), a namespace in
//! `general.cardboardModBlacklist` (`GeneralConfig`, empty by default), a player who may not break
//! it or use the block (`canReplace`, security)), and `BlockCardboardBox.useWithoutItem` (sneak with
//! an empty hand: put the block back, drop an empty box).

use std::collections::HashMap;

pub const BLOCK: &str = "mekanism:cardboard_box";
/// `MekanismTags.Blocks.CARDBOARD_BLACKLIST`.
pub const BLACKLIST_TAG: &str = "mekanism:cardboard_blacklist";
/// `general.cardboardModBlacklist`: empty by default (`defineListAllowEmpty("modBlacklist", ArrayList::new, ..)`;
/// `Mekanism.MODID` there is only the new entry the config screen suggests).
pub const MOD_BLACKLIST: &[&str] = &[];

/// Why the box does not take a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Air,
    /// Destroy speed -1 (bedrock, barriers, end portal frames).
    Unbreakable,
    /// In `mekanism:cardboard_blacklist` (spawners, trial spawners, vaults, buffered transmitters, the box).
    Blacklisted,
    /// Its namespace is in `cardboardModBlacklist`.
    ModBlacklisted,
    /// A block of this mod that is tied to its position or to other blocks (bounding blocks, multiblock
    /// parts, frequency blocks): upstream's `BlockRelocability.Multiblock` or position-bound state.
    Bound,
    /// Radioactive contents (`ITileRadioactive.getRadiationScale > 0`).
    Radioactive,
}

/// What the hook knows about the clicked block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target<'a> {
    /// The block id (`minecraft:chest`).
    pub block: &'a str,
    /// `BlockState.getDestroySpeed` (none: unknown, refused as unbreakable).
    pub destroy_speed: Option<f32>,
    pub blacklisted: bool,
    pub bound: bool,
    pub radioactive: bool,
}

pub fn is_air(block: &str) -> bool {
    matches!(block, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

/// The namespace of an id (`minecraft` without one).
pub fn namespace(id: &str) -> &str {
    id.split_once(':').map_or("minecraft", |(ns, _)| ns)
}

/// The block id of a state string as `/setblock` takes it (`minecraft:chest[facing=north]`).
pub fn state_block(state: &str) -> &str {
    state.split_once('[').map_or(state, |(b, _)| b)
}

/// `onItemUseFirst`'s checks, in upstream's order.
pub fn may_box(t: &Target) -> Result<(), Refusal> {
    if t.blacklisted {
        return Err(Refusal::Blacklisted);
    }
    if is_air(t.block) {
        return Err(Refusal::Air);
    }
    if !t.destroy_speed.is_some_and(|s| s >= 0.0) {
        return Err(Refusal::Unbreakable);
    }
    if t.radioactive {
        return Err(Refusal::Radioactive);
    }
    if t.bound {
        return Err(Refusal::Bound);
    }
    if MOD_BLACKLIST.contains(&namespace(t.block)) {
        return Err(Refusal::ModBlacklisted);
    }
    Ok(())
}


/// What filled boxes broken this tick held, for their drop (`loot_drops` comes after `break_block`
/// in the same tick). An entry lives only until the end of the tick: a break that makes no drop
/// (creative mode, a cancelled break) must not fill a later box's drop at the same place.
#[derive(Debug)]
pub struct BreakMemory<T> {
    held: HashMap<(String, [i32; 3]), T>,
}

impl<T> Default for BreakMemory<T> {
    fn default() -> Self {
        Self { held: HashMap::new() }
    }
}

impl<T> BreakMemory<T> {
    /// A box is broken: `data` is what it holds (none: an empty box, which forgets the place).
    pub fn broken(&mut self, dimension: &str, pos: [i32; 3], data: Option<T>) {
        let place = (dimension.to_owned(), pos);
        match data {
            Some(d) => {
                self.held.insert(place, d);
            }
            None => {
                self.held.remove(&place);
            }
        }
    }

    /// The data for a box drop at `pos`. `live` is the box's block entity when it is still there
    /// (`Some(None)`: an empty box): it wins, and the remembered entry is used only when the box
    /// block entity is gone. The entry is taken either way.
    pub fn drop_data(&mut self, dimension: &str, pos: [i32; 3], live: Option<Option<T>>) -> Option<T> {
        let remembered = self.held.remove(&(dimension.to_owned(), pos));
        match live {
            Some(data) => data,
            None => remembered,
        }
    }

    /// The end of a tick: nothing broken earlier may fill a drop.
    pub fn end_tick(&mut self) {
        self.held.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chest() -> Target<'static> {
        Target { block: "minecraft:chest", destroy_speed: Some(2.5), blacklisted: false, bound: false, radioactive: false }
    }

    #[test]
    fn a_chest_can_be_boxed() {
        assert_eq!(may_box(&chest()), Ok(()));
    }

    #[test]
    fn refusals_follow_upstream() {
        assert_eq!(may_box(&Target { blacklisted: true, ..chest() }), Err(Refusal::Blacklisted));
        assert_eq!(may_box(&Target { block: "minecraft:air", ..chest() }), Err(Refusal::Air));
        assert_eq!(may_box(&Target { block: "minecraft:bedrock", destroy_speed: Some(-1.0), ..chest() }), Err(Refusal::Unbreakable));
        assert_eq!(may_box(&Target { destroy_speed: None, ..chest() }), Err(Refusal::Unbreakable));
        assert_eq!(may_box(&Target { radioactive: true, ..chest() }), Err(Refusal::Radioactive));
        assert_eq!(may_box(&Target { bound: true, ..chest() }), Err(Refusal::Bound));
        // Obsidian is hard, not unbreakable.
        assert_eq!(may_box(&Target { block: "minecraft:obsidian", destroy_speed: Some(50.0), ..chest() }), Ok(()));
    }

    #[test]
    fn ids_and_states() {
        assert_eq!(namespace("mekanism:steel_casing"), "mekanism");
        assert_eq!(namespace("stone"), "minecraft");
        assert_eq!(state_block("minecraft:chest[facing=north,type=single]"), "minecraft:chest");
        assert_eq!(state_block("minecraft:stone"), "minecraft:stone");
        assert!(MOD_BLACKLIST.is_empty());
    }

    #[test]
    fn a_filled_box_drop_keeps_its_data() {
        let mut m = BreakMemory::default();
        m.broken("minecraft:overworld", [1, 2, 3], Some("chest"));
        assert_eq!(m.drop_data("minecraft:overworld", [1, 2, 3], None), Some("chest"));
        // Taken: a second drop gets nothing.
        assert_eq!(m.drop_data("minecraft:overworld", [1, 2, 3], None), None);
    }

    #[test]
    fn a_break_without_drop_does_not_fill_a_later_box() {
        let mut m = BreakMemory::default();
        // Creative break of a filled box: no drop hook takes the entry.
        m.broken("minecraft:overworld", [0, 64, 0], Some("chest"));
        m.end_tick();
        // Later an empty box is placed and broken there.
        m.broken("minecraft:overworld", [0, 64, 0], None);
        assert_eq!(m.drop_data("minecraft:overworld", [0, 64, 0], None), None);
        // Same tick, empty box replacing the entry: also nothing.
        m.broken("minecraft:overworld", [0, 64, 0], Some("chest"));
        m.broken("minecraft:overworld", [0, 64, 0], None);
        assert_eq!(m.drop_data("minecraft:overworld", [0, 64, 0], None), None);
    }

    #[test]
    fn a_live_box_entity_wins_over_memory() {
        let mut m = BreakMemory::default();
        m.broken("minecraft:overworld", [5, 5, 5], Some("old"));
        assert_eq!(m.drop_data("minecraft:overworld", [5, 5, 5], Some(None)), None);
        m.broken("minecraft:overworld", [5, 5, 5], Some("old"));
        assert_eq!(m.drop_data("minecraft:overworld", [5, 5, 5], Some(Some("live"))), Some("live"));
        // Another dimension is another place.
        m.broken("minecraft:the_nether", [5, 5, 5], Some("nether"));
        assert_eq!(m.drop_data("minecraft:overworld", [5, 5, 5], None), None);
    }
}
