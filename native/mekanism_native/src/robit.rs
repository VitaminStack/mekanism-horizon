//! The Robit (Wave 6): the parts that need no Horizon types, so their tests run in `logic/energy`.
//! The host side is `robits.rs`.
//!
//! Values from Mekanism 26.3 (`EntityRobit`, `ItemRobit`, `UsageConfig`):
//! - `MAX_ENERGY` 100,000 (`EntityRobit.MAX_ENERGY`; the energy container is `BasicEnergyContainer.input`).
//! - Travel: `ceil(1.5 * sqrt(distance moved this tick squared))` while following an owner more than
//!   2 blocks away (`getRoundedTravelEnergy`, `DISTANCE_MULTIPLIER` 1.5, `distanceToSqr(owner) > 4`).
//! - Damage: `1,000 * damage` energy (`onDamageTaken`); health goes back to full unless killed by
//!   `/kill` (`actuallyHurt`, `DamageTypes.GENERIC_KILL`).
//! - Smelting: 100 ticks (`ticksRequired = 5 * TICKS_PER_SECOND`, double the furnace's speed) at
//!   `usage.energizedSmelter` (5) per tick.
//! - Inventory: 27 slots (3 x 9), a smelting input and output (the energy slot is not ported).
//! - Pick-up: items within the bounding box grown by 1.5 (`collectItems`); the pick-up goal looks 10
//!   blocks around (`RobitAIPickup`).
//! - The home Chargepad is checked once a second (`TICKS_PER_SECOND`).

pub const ENTITY: &str = "mekanism:robit";
pub const ITEM: &str = "mekanism:robit";

pub const MAX_ENERGY: i32 = 100_000;
const DISTANCE_MULTIPLIER: f64 = 1.5;
/// `distanceToSqr(owner) > 4`: no travel cost within 2 blocks of the owner.
pub const FOLLOW_FREE_SQ: f64 = 4.0;
pub const DAMAGE_ENERGY: f32 = 1_000.0;
pub const SMELT_TICKS: i32 = 5 * 20;
pub const SMELT_USAGE: i32 = 5;
pub const HOME_CHECK_TICKS: i64 = 20;
/// The bounding box grown by 1.5 (`inflate(1.5)`) around a 0.6 x 0.65 Robit: half width and height
/// of the box items are taken from, measured from its feet.
pub const COLLECT_HALF_WIDTH: f64 = 0.3 + 1.5;
pub const COLLECT_BELOW: f64 = 1.5;
pub const COLLECT_ABOVE: f64 = 0.65 + 1.5;
/// `RobitAIPickup`'s search radius.
pub const PICKUP_RANGE: f64 = 10.0;

/// The 27 inventory slots, then the smelting input and output.
pub const INVENTORY: usize = 27;
pub const SMELT_IN: usize = 27;
pub const SMELT_OUT: usize = 28;
pub const SLOTS: usize = 29;

/// `getRoundedTravelEnergy`: the energy a move of `moved_sq` (squared blocks) costs.
pub fn travel_energy(moved_sq: f64) -> i32 {
    if moved_sq <= 0.0 || !moved_sq.is_finite() {
        return 0;
    }
    (DISTANCE_MULTIPLIER * moved_sq.sqrt()).ceil().min(f64::from(i32::MAX)) as i32
}

/// `onDamageTaken`: the energy a hit of `damage` costs, clamped to an int.
pub fn damage_energy(damage: f32) -> i32 {
    if damage <= 0.0 || !damage.is_finite() {
        return 0;
    }
    (DAMAGE_ENERGY * damage).min(i32::MAX as f32) as i32
}

/// Whether the follow cost applies this tick: following, owner present more than 2 blocks away.
pub fn pays_travel(following: bool, owner_sq: Option<f64>) -> bool {
    following && owner_sq.is_some_and(|d| d > FOLLOW_FREE_SQ)
}

/// One smelting tick (`OneInputCachedRecipe` with energy per tick): with a recipe and room for its
/// output, spends `SMELT_USAGE` and advances; at `SMELT_TICKS` the operation completes (true) and
/// the progress starts over. Without a recipe, room or energy, the progress stays (an unpowered
/// machine pauses, a changed input resets: `has_recipe` false).
pub fn smelt_tick(has_recipe: bool, room: bool, energy: &mut i32, progress: &mut i32) -> bool {
    if !has_recipe {
        *progress = 0;
        return false;
    }
    if !room || *energy < SMELT_USAGE {
        return false;
    }
    *energy -= SMELT_USAGE;
    *progress += 1;
    if *progress >= SMELT_TICKS {
        *progress = 0;
        return true;
    }
    false
}

/// Whether an item entity at `item` lies in the collect box of a Robit with feet at `feet`.
pub fn in_reach(feet: [f64; 3], item: [f64; 3]) -> bool {
    (item[0] - feet[0]).abs() <= COLLECT_HALF_WIDTH
        && (item[2] - feet[2]).abs() <= COLLECT_HALF_WIDTH
        && item[1] >= feet[1] - COLLECT_BELOW
        && item[1] <= feet[1] + COLLECT_ABOVE
}

/// The squared distance between two points.
pub fn dist_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

/// Energy a Chargepad gives a Robit this tick: at most `per_entity` and what the pad holds, up to
/// what the Robit has room for.
pub fn charge(stored_pad: i32, per_entity: i32, robit_energy: i32) -> i32 {
    per_entity.min(stored_pad).min(MAX_ENERGY - robit_energy.clamp(0, MAX_ENERGY)).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn travel_rounds_up() {
        assert_eq!(travel_energy(0.0), 0);
        // One block: 1.5, rounded up.
        assert_eq!(travel_energy(1.0), 2);
        // Four blocks: 6.
        assert_eq!(travel_energy(16.0), 6);
        assert_eq!(travel_energy(f64::NAN), 0);
    }

    #[test]
    fn damage_costs_a_thousand_a_point() {
        assert_eq!(damage_energy(1.0), 1_000);
        assert_eq!(damage_energy(2.5), 2_500);
        assert_eq!(damage_energy(-1.0), 0);
        assert_eq!(damage_energy(f32::INFINITY), 0);
    }

    #[test]
    fn travel_only_far_from_owner() {
        assert!(!pays_travel(true, Some(4.0)));
        assert!(pays_travel(true, Some(4.1)));
        assert!(!pays_travel(false, Some(100.0)));
        assert!(!pays_travel(true, None));
    }

    #[test]
    fn smelting_takes_100_ticks_of_5() {
        let (mut energy, mut progress) = (SMELT_USAGE * SMELT_TICKS, 0);
        for _ in 0..SMELT_TICKS - 1 {
            assert!(!smelt_tick(true, true, &mut energy, &mut progress));
        }
        assert!(smelt_tick(true, true, &mut energy, &mut progress));
        assert_eq!((energy, progress), (0, 0));
        // Out of energy: paused, not reset.
        progress = 10;
        assert!(!smelt_tick(true, true, &mut energy, &mut progress));
        assert_eq!(progress, 10);
        // A missing recipe resets.
        assert!(!smelt_tick(false, true, &mut energy, &mut progress));
        assert_eq!(progress, 0);
    }

    #[test]
    fn reach_box() {
        let feet = [0.0, 64.0, 0.0];
        assert!(in_reach(feet, [1.8, 64.0, -1.8]));
        assert!(!in_reach(feet, [1.9, 64.0, 0.0]));
        assert!(in_reach(feet, [0.0, 62.5, 0.0]));
        assert!(!in_reach(feet, [0.0, 66.2, 0.0]));
    }

    #[test]
    fn charging_respects_room_and_pad() {
        assert_eq!(charge(4_096, 1_024, 0), 1_024);
        assert_eq!(charge(500, 1_024, 0), 500);
        assert_eq!(charge(4_096, 1_024, MAX_ENERGY - 10), 10);
        assert_eq!(charge(4_096, 1_024, MAX_ENERGY), 0);
    }
}
