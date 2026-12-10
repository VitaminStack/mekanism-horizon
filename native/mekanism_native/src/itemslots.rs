//! Item slots that fill a machine's tank from an item or drain it into one: Mekanism's
//! `ChemicalInventorySlot.fill`/`drain` and `FluidInventorySlot.fill` (+ the output slot an emptied
//! bucket goes to), for the Chemical Oxidizer, Chemical Infuser and Chemical Washer.
//! No Horizon types: the rules work on plain contents, the host wiring is in `process.rs`.
//!
//! Upstream: `TileEntityChemicalOxidizer` (drain slot), `TileEntityChemicalInfuser` (fill left, fill
//! right, drain output), `TileEntityChemicalWasher` (fluid fill slot, fluid output slot, slurry drain
//! slot), `ChemicalInventorySlot`, `FluidInventorySlot`, `ResourceHandlerSlot.fillContainerFromSlot`/
//! `drainContainerIntoSlot` (the whole transferable amount in one go, no rate limit).
//!
//! Chemical items here are the ones that already keep a chemical in `minecraft:custom_data`
//! (`mekanism_fluid`, `mekanism_amount`): the Chemical Tank items, the Jetpacks, the Scuba Tank, the
//! Flamethrower and the Gauge Dropper. Fluid items are the filled buckets (`chemicals::bucket_fluid`).

use super::chemicals;
use super::gear;
use super::machine::Fluid;
use super::tank;

/// What one item or tank holds: the tank id and millibuckets.
pub type Held = (Option<String>, i32);

/// What an item slot does with a tank of the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Empties a chemical item into the tank (`ChemicalInventorySlot.fill`).
    ChemicalFill(usize),
    /// Empties the tank into a chemical item (`ChemicalInventorySlot.drain`).
    ChemicalDrain(usize),
    /// Empties a filled bucket into the tank (`FluidInventorySlot.fill`).
    FluidFill(usize),
    /// Fills an empty bucket from the tank (`FluidInventorySlot.drain`).
    FluidDrain(usize),
    /// The Rotary Condensentrator's chemical slot (`ChemicalInventorySlot.rotary`): fills the tank from
    /// the item while the machine turns chemical into fluid, drains the tank into it while it turns fluid
    /// into chemical.
    ChemicalRotary(usize),
    /// The Rotary Condensentrator's fluid slot (`FluidInventorySlot.rotary`), the other way round.
    FluidRotary(usize),
    /// Takes what another slot hands on (the emptied or filled bucket): `OutputInventorySlot`.
    Output,
}

impl Role {
    /// Whether the slot is an input of the machine's item config (`DataType.INPUT`): it takes items in.
    pub fn is_input(self) -> bool {
        matches!(self, Role::ChemicalFill(_) | Role::FluidFill(_) | Role::ChemicalRotary(_) | Role::FluidRotary(_))
    }

    /// Whether the slot is an output of the item config (`DataType.OUTPUT`): drain and output slots.
    pub fn is_output(self) -> bool {
        matches!(self, Role::ChemicalDrain(_) | Role::FluidDrain(_) | Role::Output)
    }
}

/// A slot after the energy and upgrade slots: its place on the screen and what it does.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub pos: [f32; 2],
    pub role: Role,
    /// The tail index of the `Output` slot the item moves to when this slot is done with it (an
    /// emptied or filled bucket, and in the Rotary Condensentrator a chemical item); none keeps it here.
    pub out: Option<usize>,
}

impl Slot {
    pub const fn new(pos: [f32; 2], role: Role) -> Slot {
        Slot { pos, role, out: None }
    }

    /// Hands the item on to tail slot `out` when done.
    pub const fn to(mut self, out: usize) -> Slot {
        self.out = Some(out);
        self
    }
}

/// How much a chemical item holds and which chemical it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Container {
    pub capacity: i32,
    /// Only this chemical (Jetpack: hydrogen); None for any.
    pub only: Option<&'static str>,
    /// A Creative Chemical Tank: gives without losing and takes nothing.
    pub infinite: bool,
}

/// The chemical container `item` is, if it is one.
pub fn container(item: &str) -> Option<Container> {
    if let Some(t) = tank::tier_of(item).filter(|t| t.family == tank::Family::Chemical) {
        return Some(Container { capacity: t.capacity, only: None, infinite: t.creative });
    }
    let (capacity, only) = match item {
        gear::JETPACK | gear::JETPACK_ARMORED | gear::FLAMETHROWER => (gear::CHEMICAL_CAPACITY, Some(gear::HYDROGEN)),
        gear::SCUBA_TANK => (gear::CHEMICAL_CAPACITY, Some(gear::OXYGEN)),
        gear::GAUGE_DROPPER => (gear::DROPPER_CAPACITY, None),
        _ => return None,
    };
    Some(Container { capacity, only, infinite: false })
}

/// `ChemicalInventorySlot.fill`: moves what the item holds into `tank` (up to `max`), when the item
/// holds a chemical `accepts` allows and the tank is empty or holds the same. Returns the amount moved.
/// A Creative Chemical Tank stays full.
pub fn fill_from_item(tank: &mut Fluid, max: i32, item: &mut Held, c: &Container, accepts: &dyn Fn(&str) -> bool) -> i32 {
    let Some(id) = item.0.clone().filter(|_| item.1 > 0) else { return 0 };
    if !accepts(&id) || tank.id.as_deref().is_some_and(|have| have != id) {
        return 0;
    }
    let moved = item.1.min(max - tank.amount).max(0);
    if moved == 0 {
        return 0;
    }
    tank.add(&id, moved);
    if !c.infinite {
        item.1 -= moved;
        if item.1 == 0 {
            item.0 = None;
        }
    }
    moved
}

/// `ChemicalInventorySlot.drain`: moves the tank's chemical into the item, as far as the item's
/// capacity goes; the item must be empty or hold the same chemical, and take it (`only`).
/// A Creative Chemical Tank takes nothing. Returns the amount moved.
pub fn drain_into_item(tank: &mut Fluid, item: &mut Held, c: &Container) -> i32 {
    let Some(id) = tank.id.clone().filter(|_| tank.amount > 0) else { return 0 };
    if c.infinite || c.only.is_some_and(|only| only != id) || item.0.as_deref().is_some_and(|have| have != id) {
        return 0;
    }
    let held = if item.0.is_some() { item.1 } else { 0 };
    let moved = tank.amount.min(c.capacity - held).max(0);
    if moved == 0 {
        return 0;
    }
    tank.take(moved);
    item.0 = Some(id);
    item.1 = held + moved;
    moved
}

/// What a player may put in a slot of this role: chemical containers into the chemical slots, filled
/// buckets into the bucket slot, nothing into an output slot (the validators of `ChemicalInventorySlot`
/// and `FluidInventorySlot`).
pub fn accepts(role: Role, item: &str) -> bool {
    match role {
        Role::ChemicalFill(_) | Role::ChemicalDrain(_) => container(item).is_some(),
        Role::FluidFill(_) => chemicals::bucket_fluid(item).is_some(),
        Role::FluidDrain(_) => item == EMPTY_BUCKET,
        Role::ChemicalRotary(_) => container(item).is_some(),
        Role::FluidRotary(_) => chemicals::bucket_fluid(item).is_some() || item == EMPTY_BUCKET,
        Role::Output => false,
    }
}

/// One bucket in millibuckets.
pub const BUCKET: i32 = 1_000;
/// The empty bucket a filled one leaves.
pub const EMPTY_BUCKET: &str = "minecraft:bucket";

/// `FluidInventorySlot.fill` for buckets: a filled bucket whose fluid `accepts` allows empties
/// whole into `tank` when the bucket fits (a bucket is all or nothing). Returns the fluid taken;
/// the caller turns the bucket into `EMPTY_BUCKET`.
pub fn empty_bucket(tank: &mut Fluid, max: i32, item: &str, accepts: &dyn Fn(&str) -> bool) -> Option<&'static str> {
    let fluid = chemicals::bucket_fluid(item)?;
    if !accepts(fluid) || !tank.fits(fluid, BUCKET, max) {
        return None;
    }
    tank.add(fluid, BUCKET);
    Some(fluid)
}

/// `FluidInventorySlot.drain` for buckets: an empty bucket takes a bucket's worth of the tank's fluid
/// when the tank holds one and it has a bucket (chemicals have none). Returns the filled bucket's item id.
pub fn fill_bucket(tank: &mut Fluid, item: &str) -> Option<String> {
    if item != EMPTY_BUCKET || tank.amount < BUCKET {
        return None;
    }
    let bucket = chemicals::fluid_bucket(tank.id.as_deref()?)?;
    tank.take(BUCKET);
    Some(bucket)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fluid(id: &str, amount: i32) -> Fluid {
        Fluid { id: Some(id.to_owned()), amount }
    }
    fn held(id: &str, amount: i32) -> Held {
        (Some(id.to_owned()), amount)
    }
    fn any(_: &str) -> bool {
        true
    }

    #[test]
    fn containers_are_the_chemical_items() {
        assert_eq!(container("mekanism:basic_chemical_tank").map(|c| c.capacity), Some(64_000));
        assert!(container("mekanism:creative_chemical_tank").unwrap().infinite);
        assert_eq!(container("mekanism:jetpack").unwrap().only, Some(gear::HYDROGEN));
        assert_eq!(container("mekanism:scuba_tank").unwrap().only, Some(gear::OXYGEN));
        assert!(container("mekanism:basic_fluid_tank").is_none(), "a fluid tank holds no chemical");
        assert!(container("minecraft:bucket").is_none());
    }

    #[test]
    fn filling_moves_what_fits() {
        let c = container("mekanism:basic_chemical_tank").unwrap();
        let hydrogen = chemicals::chemical("hydrogen");
        let (mut t, mut item) = (fluid(&hydrogen, 9_500), held(&hydrogen, 2_000));
        assert_eq!(fill_from_item(&mut t, 10_000, &mut item, &c, &any), 500);
        assert_eq!((t.amount, item.1), (10_000, 1_500));
        // The tank is full now: nothing moves.
        assert_eq!(fill_from_item(&mut t, 10_000, &mut item, &c, &any), 0);
        // An empty item gives nothing, and the last drop clears the id.
        let mut last = held(&hydrogen, 300);
        let mut empty = Fluid::default();
        assert_eq!(fill_from_item(&mut empty, 10_000, &mut last, &c, &any), 300);
        assert_eq!(last, (None, 0));
        assert_eq!(fill_from_item(&mut empty, 10_000, &mut last, &c, &any), 0);
    }

    #[test]
    fn filling_refuses_another_chemical_or_a_chemical_the_tank_does_not_take() {
        let c = container("mekanism:basic_chemical_tank").unwrap();
        let (h, o) = (chemicals::chemical("hydrogen"), chemicals::chemical("oxygen"));
        let mut t = fluid(&h, 100);
        let mut item = held(&o, 500);
        assert_eq!(fill_from_item(&mut t, 10_000, &mut item, &c, &any), 0);
        let mut empty = Fluid::default();
        assert_eq!(fill_from_item(&mut empty, 10_000, &mut item, &c, &|id| id == h), 0, "the machine's tank refuses it");
        assert_eq!(item.1, 500);
    }

    #[test]
    fn a_creative_tank_fills_without_emptying() {
        let c = container("mekanism:creative_chemical_tank").unwrap();
        let h = chemicals::chemical("hydrogen");
        let mut item = held(&h, i32::MAX);
        let mut t = Fluid::default();
        assert_eq!(fill_from_item(&mut t, 10_000, &mut item, &c, &any), 10_000);
        assert_eq!(item.1, i32::MAX);
        let mut full = fluid(&h, 5_000);
        assert_eq!(drain_into_item(&mut full, &mut (None, 0), &c), 0, "it takes nothing");
    }

    #[test]
    fn draining_stops_at_the_item_capacity() {
        let c = container("mekanism:basic_chemical_tank").unwrap();
        let h = chemicals::chemical("hydrogen");
        let mut t = fluid(&h, 10_000);
        let mut item = held(&h, 60_000);
        assert_eq!(drain_into_item(&mut t, &mut item, &c), 4_000);
        assert_eq!((t.amount, item.1), (6_000, 64_000));
        assert_eq!(drain_into_item(&mut t, &mut item, &c), 0, "the item is full");
        // An empty item takes it all, and an empty tank gives nothing.
        let mut fresh = (None, 0);
        assert_eq!(drain_into_item(&mut t, &mut fresh, &c), 6_000);
        assert_eq!((t.id.clone(), fresh.1), (None, 6_000));
        assert_eq!(drain_into_item(&mut t, &mut fresh, &c), 0);
    }

    #[test]
    fn draining_respects_the_chemical_of_the_item() {
        let (h, o) = (chemicals::chemical("hydrogen"), chemicals::chemical("oxygen"));
        let jetpack = container("mekanism:jetpack").unwrap();
        let mut t = fluid(&o, 1_000);
        assert_eq!(drain_into_item(&mut t, &mut (None, 0), &jetpack), 0, "a jetpack takes only hydrogen");
        let tank_item = container("mekanism:advanced_chemical_tank").unwrap();
        assert_eq!(drain_into_item(&mut t, &mut held(&h, 10), &tank_item), 0, "no mixing");
        assert_eq!(t.amount, 1_000);
    }

    #[test]
    fn slots_take_only_their_items() {
        assert!(accepts(Role::ChemicalFill(0), "mekanism:jetpack"));
        assert!(accepts(Role::ChemicalDrain(0), "mekanism:basic_chemical_tank"));
        assert!(!accepts(Role::ChemicalFill(0), "minecraft:stone"));
        assert!(accepts(Role::FluidFill(0), "minecraft:water_bucket"));
        assert!(!accepts(Role::FluidFill(0), EMPTY_BUCKET));
        assert!(!accepts(Role::Output, EMPTY_BUCKET));
    }

    #[test]
    fn an_empty_bucket_takes_a_bucket_of_the_tank() {
        let mut t = fluid(chemicals::WATER, 2_500);
        assert_eq!(fill_bucket(&mut t, EMPTY_BUCKET).as_deref(), Some("minecraft:water_bucket"));
        assert_eq!(t.amount, 1_500);
        assert_eq!(fill_bucket(&mut t, "minecraft:water_bucket"), None, "only an empty bucket");
        t.amount = 999;
        assert_eq!(fill_bucket(&mut t, EMPTY_BUCKET), None, "less than a bucket");
        let mut chemical = fluid(&chemicals::chemical("hydrogen"), 5_000);
        assert_eq!(fill_bucket(&mut chemical, EMPTY_BUCKET), None, "a chemical has no bucket");
        assert_eq!(chemical.amount, 5_000);
    }

    #[test]
    fn rotary_slots_take_both_kinds_of_their_own() {
        assert!(accepts(Role::ChemicalRotary(0), "mekanism:jetpack") && !accepts(Role::ChemicalRotary(0), "minecraft:bucket"));
        assert!(accepts(Role::FluidRotary(1), "minecraft:water_bucket") && accepts(Role::FluidRotary(1), EMPTY_BUCKET));
        assert!(accepts(Role::FluidDrain(0), EMPTY_BUCKET) && !accepts(Role::FluidDrain(0), "minecraft:water_bucket"));
        assert!(Role::ChemicalRotary(0).is_input() && Role::FluidDrain(0).is_output() && !Role::Output.is_input());
    }

    #[test]
    fn buckets_empty_whole_into_the_water_tank() {
        let water = chemicals::WATER;
        let mut t = Fluid::default();
        assert_eq!(empty_bucket(&mut t, 10_000, "minecraft:water_bucket", &|f| f == water), Some(water));
        assert_eq!(t.amount, BUCKET);
        // Not a bucket, an empty one, a fluid the tank does not take, no room.
        assert_eq!(empty_bucket(&mut t, 10_000, "minecraft:stone", &any), None);
        assert_eq!(empty_bucket(&mut t, 10_000, EMPTY_BUCKET, &any), None);
        assert_eq!(empty_bucket(&mut t, 10_000, "minecraft:lava_bucket", &|f| f == water), None);
        t.amount = 9_500;
        assert_eq!(empty_bucket(&mut t, 10_000, "minecraft:water_bucket", &|f| f == water), None);
        assert_eq!(t.amount, 9_500);
    }
}
