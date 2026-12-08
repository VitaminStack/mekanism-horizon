//! The Chargepad (M08, Wave 5): the parts that need no Horizon types, so their tests run in
//! `logic/energy`. The host side is `chargepads.rs`.
//!
//! Values from Mekanism 26.3: `UsageConfig.chargePad` (1,024, the energy one charge operation
//! moves, used as a limit per entity per tick), `AttributeEnergy.STORAGE_MULTIPLIER` (4: the
//! buffer is four ticks of usage), `TileEntityChargepad` (the box entities are charged in:
//! the block's footprint, 0.4 high; spectators skipped).

pub const BLOCK: &str = "mekanism:chargepad";
/// `usage.chargepad`: energy given to one entity per tick.
pub const PER_ENTITY: i32 = 1_024;
/// `STORAGE_MULTIPLIER * usage`.
pub const CAPACITY: i32 = 4 * PER_ENTITY;
/// Half of a player's width (0.6) and its height (1.8), for the overlap with the box.
const HALF_WIDTH: f64 = 0.3;
const HEIGHT: f64 = 1.8;
/// The box's height above the block's bottom (`AABB(.., y + 0.4, ..)`).
const BOX_HEIGHT: f64 = 0.4;

/// Whether a player with feet at `feet` overlaps the pad's box at `pos`, as
/// `getEntitiesOfClass(LivingEntity, AABB)` tests the player's bounding box (strict overlap).
pub fn on_pad(pos: [i32; 3], feet: [f64; 3]) -> bool {
    let [x, y, z] = pos.map(f64::from);
    feet[0] + HALF_WIDTH > x
        && feet[0] - HALF_WIDTH < x + 1.0
        && feet[2] + HALF_WIDTH > z
        && feet[2] - HALF_WIDTH < z + 1.0
        && feet[1] < y + BOX_HEIGHT
        && feet[1] + HEIGHT > y
}

/// Player inventory slots in the order `PlayerInvWrapper` lists them (main, armour, off hand),
/// numbered as `ItemPlace::PlayerSlot` takes them.
pub fn player_slots() -> impl Iterator<Item = i32> {
    (0..36).chain(100..=103).chain(std::iter::once(-106))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_on_the_base_is_on_the_pad() {
        let pos = [10, 64, -5];
        // The base is 1/16 high: a player stands at y + 0.0625.
        assert!(on_pad(pos, [10.5, 64.0625, -4.5]));
        // Partly over the edge still counts (the box overlaps the player's).
        assert!(on_pad(pos, [11.2, 64.0625, -4.5]));
        assert!(!on_pad(pos, [11.31, 64.0625, -4.5]));
        // Jumping above 0.4 leaves it; standing in the block below does not reach it.
        assert!(!on_pad(pos, [10.5, 64.4, -4.5]));
        assert!(!on_pad(pos, [10.5, 62.2, -4.5]));
        assert!(on_pad(pos, [10.5, 62.3, -4.5]));
    }

    #[test]
    fn slots_cover_inventory_armour_and_off_hand() {
        let s: Vec<i32> = player_slots().collect();
        assert_eq!(s.len(), 41);
        assert_eq!(s[0], 0);
        assert_eq!(&s[36..40], &[100, 101, 102, 103]);
        assert_eq!(s[40], -106);
    }

    #[test]
    fn buffer_is_four_ticks_of_usage() {
        assert_eq!(CAPACITY, 4_096);
    }
}
