//! Electric machines: the table every processing machine is one entry of
//! (Enrichment Chamber, Crusher, Energized Smelter, Metallurgic Infuser, Osmium Compressor,
//! Combiner, Precision Sawmill, Purification Chamber, Chemical Injection
//! Chamber, Chemical Oxidizer, Chemical Infuser, Electrolytic Separator, Rotary
//! Condensentrator, Chemical Dissolution Chamber, Chemical Washer, Chemical
//! Crystallizer, Nutritional Liquifier, Pigment Extractor, Pigment Mixer,
//! Painting Machine, Pressurized Reaction Chamber, Isotopic Centrifuge, Solar
//! Neutron Activator, Antiprotonic Nucleosynthesizer), and the operation they share. The parts that
//! need no Horizon types, so their tests run in `logic/energy`; recipes are in
//! `recipe.rs`, the tick and screen in `process.rs`.
//!
//! A new machine of this kind is one more entry in `MACHINES` plus its content
//! files (block, menu, recipes): the hooks in `lib.rs` find it through `find`.
//!
//! Values from Mekanism 26.3: `TileEntityElectricMachine`,
//! `TileEntityAdvancedElectricMachine` (`MAX_GAS` 210), `TileEntityCombiner`,
//! `TileEntityPrecisionSawmill` (`BASE_TICKS_REQUIRED` 10 s each, slot
//! positions), `UsageConfig` (enrichmentChamber 5, crusher 8, energizedSmelter 5,
//! metallurgicInfuser 5, osmiumCompressor 15, combiner 5, precisionSawmill 5,
//! purificationChamber 10, chemicalInjectionChamber 15, chemicalOxidizer 15,
//! chemicalInfuser 15 per tick), `TileEntityChemicalOxidizer` (`BASE_TICKS_REQUIRED`
//! 5 s, `MAX_GAS` 10 buckets), `TileEntityChemicalInfuser` (three tanks of
//! `MAX_GAS`, one operation per tick), `TileEntityElectrolyticSeparator`
//! (`MAX_FLUID` 24 buckets in, `MAX_GAS` 2,400 per output, usage 2 x hydrogen's
//! fuel energy density 2, one operation per tick), `TileEntityRotaryCondensentrator`
//! (`CAPACITY` 10 buckets each, `UsageConfig.rotaryCondensentrator` 2, one
//! operation per tick, `mode` false = chemical to fluid) and
//! `TileEntityChemicalDissolutionChamber` (usage 16, `BASE_TICKS_REQUIRED` 5 s, two
//! tanks of `MAX_CHEMICAL` 10 buckets), `TileEntityChemicalWasher` (usage 5, one
//! operation per tick, water and two slurry tanks of 10 buckets),
//! `TileEntityChemicalCrystallizer` (usage 15, 10 s, one input tank of 10
//! buckets), `TileEntityNutritionalLiquifier` (usage 8, 5 s, paste tank of 10
//! buckets), `TileEntityPigmentExtractor` (usage 5, 5 s, pigment tank of 20 buckets),
//! `TileEntityPigmentMixer` (usage 5, one operation per tick, inputs of 1 bucket and
//! an output of 2), `TileEntityPaintingMachine` (usage 5, 10 s, pigment tank of 15
//! buckets), `TileEntityPressurizedReactionChamber` (`UsageConfig.pressurizedReactionBase` 2
//! plus each recipe's `energy_required`, `duration` per recipe, `MAX_FLUID` and `MAX_GAS` 10
//! buckets), `TileEntityIsotopicCentrifuge` (usage 8, one operation per tick, 10 buckets per
//! tank), `TileEntitySolarNeutronActivator` (no energy; `maxSolarNeutronActivatorRate` 64 mB/t
//! at peak, scaled by the biome and the sun) and `AttributeEnergy.STORAGE_MULTIPLIER`
//! (storage 4 x usage; the Reaction Chamber's follows its longest recipe, see `PRC_STORAGE`).
//!
//! Energy slot, upgrades and redstone control are in `upgrade.rs` and `process.rs`
//! (M07 machine framework). Not ported: side config (Horizon's sides are static per block type).

use std::sync::atomic::{AtomicU64, Ordering};

use super::chemicals;
use super::infuser;
use super::itemslots::{self, Role};
use super::upgrade;

/// A chemical a buffer takes: Mekanism id, English name, bar colour.
pub type Chemical = (&'static str, &'static str, u32);

/// A chemical buffer filled from an item slot (Mekanism's
/// `ChemicalInventorySlot.fillOrConvert` by `chemical_conversion` recipes):
/// the Metallurgic Infuser's infuse buffer, the Osmium Compressor's tank.
pub struct Buffer {
    /// The slot whose items are converted into the buffer.
    pub slot: usize,
    /// What it takes; the index + 1 is what the NBT and menu data store.
    pub types: &'static [Chemical],
    pub max: i32,
    /// Screen rect of its gauge, and of its dump button if it has one.
    pub gauge: [f32; 4],
    pub dump: Option<[f32; 4]>,
}

impl Buffer {
    pub fn type_index(&self, id: &str) -> Option<usize> {
        self.types.iter().position(|(t, ..)| *t == id)
    }
}

/// A buffer's contents: one type at a time, as Mekanism's chemical tank.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tank {
    /// `Buffer::types` index; meaningless while `amount` is 0.
    pub kind: usize,
    pub amount: i32,
}

impl Tank {
    /// Whether `amount` of `kind` fits whole under `max` (Mekanism converts
    /// one item only when all its output fits).
    pub fn fits(&self, kind: usize, amount: i32, max: i32) -> bool {
        (self.amount == 0 || self.kind == kind) && amount > 0 && self.amount + amount <= max
    }

    pub fn add(&mut self, kind: usize, amount: i32, max: i32) {
        debug_assert!(self.fits(kind, amount, max));
        if self.amount == 0 {
            self.kind = kind;
        }
        self.amount += amount;
    }

    pub fn has(&self, kind: usize, amount: i32) -> bool {
        self.amount > 0 && self.kind == kind && self.amount >= amount
    }

    /// Whether `kind` may go in: the buffer is empty or holds it already.
    pub fn takes(&self, kind: usize) -> bool {
        self.amount == 0 || self.kind == kind
    }

    pub fn take(&mut self, amount: i32) {
        self.amount = (self.amount - amount).max(0);
    }
}

/// A Horizon fluid tank's contents (`fluids` in the block-entity NBT): a fluid
/// or chemical id (`chemicals::chemical`) and millibuckets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fluid {
    pub id: Option<String>,
    pub amount: i32,
}

impl Fluid {
    /// Whether `amount` of `id` fits whole under `max`.
    pub fn fits(&self, id: &str, amount: i32, max: i32) -> bool {
        amount > 0 && self.id.as_deref().is_none_or(|have| have == id) && self.amount + amount <= max
    }

    pub fn add(&mut self, id: &str, amount: i32) {
        self.id.get_or_insert_with(|| id.to_owned());
        self.amount += amount;
    }

    pub fn has(&self, id: &str, amount: i32) -> bool {
        self.id.as_deref() == Some(id) && self.amount >= amount
    }

    pub fn take(&mut self, amount: i32) {
        self.amount = (self.amount - amount).max(0);
        if self.amount == 0 {
            self.id = None;
        }
    }
}

/// One Horizon fluid tank of a machine: its capacity in mB and the screen rect
/// of its gauge.
pub struct FluidTank {
    pub gauge: [f32; 4],
    pub max: i32,
}

/// A machine's fluid and chemical tanks as Horizon fluid tanks
/// (`block_entity_fluids`), in tank order (also the menu data order). Other
/// blocks fill `inputs` and drain `outputs`; the machine also ejects its output
/// tanks into its neighbours.
pub struct FluidTanks {
    pub tanks: &'static [FluidTank],
    pub inputs: &'static [usize],
    pub outputs: &'static [usize],
}

impl FluidTanks {
    pub const fn count(&self) -> usize {
        self.tanks.len()
    }

    /// Every gauge, in tank order.
    pub fn gauges(&self) -> impl Iterator<Item = [f32; 4]> + '_ {
        self.tanks.iter().map(|t| t.gauge)
    }
}

/// The Chemical Infuser's and Pigment Mixer's input check (`containsRecipe(type, otherTank.resource())`):
/// chemical `id` may go into one input tank when some recipe pairs it with what the other tank holds,
/// with any partner while the other is empty. `pairs` are the recipes' two inputs.
pub fn pair_allows(pairs: &[(&str, &str)], id: &str, other: Option<&str>) -> bool {
    pairs.iter().any(|&(a, b)| [(a, b), (b, a)].iter().any(|&(x, y)| x == id && other.is_none_or(|o| o == y)))
}

/// One operation that takes `input` (tank, id, mB) from one tank and puts every
/// output into its own: all or nothing. Does nothing and returns false unless
/// the input is there and each output fits whole (`Fluid::fits`, by the tank's
/// capacity). The Electrolytic Separator (one fluid, two chemicals) and the
/// Rotary Condensentrator (one for one) are this.
pub fn convert(tanks: &mut [Fluid], t: &FluidTanks, input: (usize, &str, i32), outputs: &[(usize, &str, i32)]) -> bool {
    let tank = |i: usize| tanks.get(i);
    if !tank(input.0).is_some_and(|f| f.has(input.1, input.2)) {
        return false;
    }
    if !outputs.iter().all(|&(i, id, n)| tank(i).is_some_and(|f| f.fits(id, n, t.tanks[i].max))) {
        return false;
    }
    tanks[input.0].take(input.2);
    for &(i, id, n) in outputs {
        tanks[i].add(id, n);
    }
    true
}

/// One operation of the Chemical Washer (`washing`): takes the fluid from tank
/// 0 and the dirty slurry from tank 1 and puts the clean slurry into tank 2.
/// All or nothing, as `convert`.
pub fn wash(tanks: &mut [Fluid], t: &FluidTanks, fluid: (&str, i32), dirty: (&str, i32), clean: (&str, i32)) -> bool {
    let [water, slurry, out] = tanks else { return false };
    if !(water.has(fluid.0, fluid.1) && slurry.has(dirty.0, dirty.1) && out.fits(clean.0, clean.1, t.tanks[WASHER_OUTPUT].max)) {
        return false;
    }
    water.take(fluid.1);
    slurry.take(dirty.1);
    out.add(clean.0, clean.1);
    true
}

/// One operation of a machine that mixes two chemicals (`chemical_infusing`):
/// takes `left` and `right` from the input tanks, in either order (Mekanism's
/// orderless recipe), and puts `out` into the output tank. Does nothing and
/// returns false unless both are there and the output fits whole. Each
/// chemical is a tank id and an amount.
pub fn infuse(tanks: &mut [Fluid], max: i32, left: (&str, i32), right: (&str, i32), out: (&str, i32)) -> bool {
    let [a, b, o] = tanks else { return false };
    if !o.fits(out.0, out.1, max) {
        return false;
    }
    let straight = a.has(left.0, left.1) && b.has(right.0, right.1);
    if !straight && !(a.has(right.0, right.1) && b.has(left.0, left.1)) {
        return false;
    }
    let (first, second) = if straight { (left.1, right.1) } else { (right.1, left.1) };
    a.take(first);
    b.take(second);
    o.add(out.0, out.1);
    true
}

/// Whether the Pressurized Reaction Chamber can run a recipe: its fluid (tank 0) and chemical
/// (tank 1) are there, and `out` (a chemical for tank 2) fits whole.
pub fn can_react(tanks: &[Fluid], t: &FluidTanks, fluid: (&str, i32), gas: (&str, i32), out: Option<(&str, i32)>) -> bool {
    let [water, input, output] = tanks else { return false };
    water.has(fluid.0, fluid.1)
        && input.has(gas.0, gas.1)
        && out.is_none_or(|(id, n)| output.fits(id, n, t.tanks[PRC_OUTPUT].max))
}

/// The end of a Pressurized Reaction Chamber operation: takes the fluid and the chemical and adds
/// `out`. Call after `can_react`; returns false and changes nothing otherwise.
pub fn react(tanks: &mut [Fluid], t: &FluidTanks, fluid: (&str, i32), gas: (&str, i32), out: Option<(&str, i32)>) -> bool {
    if !can_react(tanks, t, fluid, gas, out) {
        return false;
    }
    tanks[0].take(fluid.1);
    tanks[1].take(gas.1);
    if let Some((id, n)) = out {
        tanks[PRC_OUTPUT].add(id, n);
    }
    true
}

/// Up to `ops` operations of a chemical `input` (tank 0) turning into `output` (tank 1), each
/// all or nothing, as `OneInputCachedRecipe` limits them by the input held and the room left.
/// Returns how many ran. The Isotopic Centrifuge (one a tick) and the Solar Neutron Activator.
pub fn transmute(tanks: &mut [Fluid], t: &FluidTanks, input: (&str, i32), output: (&str, i32), ops: i32) -> i32 {
    let [src, dst] = tanks else { return 0 };
    let held = if src.id.as_deref() == Some(input.0) { src.amount / input.1 } else { 0 };
    let room = if dst.id.as_deref().is_none_or(|have| have == output.0) { (t.tanks[1].max - dst.amount) / output.1 } else { 0 };
    let n = ops.min(held).min(room);
    if n <= 0 {
        return 0;
    }
    src.take(n * input.1);
    dst.add(output.0, n * output.1);
    n
}

/// `maxSolarNeutronActivatorRate` at its default: mB per tick at a peak multiplier of 1.
pub const SNA_RATE: f32 = 64.0;

/// What the Solar Neutron Activator produces per tick: the best it can in this biome
/// (`peak_multiplier` from `generator::peak_multiplier`) and what the sun lets it now
/// (0 without sun), as `TileEntitySolarNeutronActivator.recalculateProductionRate`.
pub fn activation_rate(peak_multiplier: f32, brightness: f32, sees_sun: bool) -> (f32, f32) {
    let peak = SNA_RATE * peak_multiplier;
    (peak, if sees_sun { peak * brightness.max(0.0) } else { 0.0 })
}

/// Ticks one operation takes and how many run at once for a production `rate`: below 1 mB/t one
/// every `ceil(1 / rate)` ticks, else `floor(rate)` each tick; none without production.
pub fn activation_schedule(rate: f32) -> (i32, i32) {
    if rate <= 0.0 {
        (1, 0)
    } else if rate < 1.0 {
        ((1.0 / rate).ceil() as i32, 1)
    } else {
        (1, rate as i32)
    }
}

/// What a machine does each tick; the item machines share one operation, the
/// others work on their fluid and chemical tanks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    /// Items (and a chemical buffer) in, items or a chemical in a tank out.
    Item,
    /// Two chemicals mix into a third (`chemical_infusing`).
    Infuse,
    /// A fluid splits into two chemicals (`separating`): tank 0 in, tanks 1 and 2 out.
    Separate,
    /// Chemical (tank 0) and fluid (tank 1) turn into each other (`rotary`), by
    /// a mode a button toggles; the rect is that button.
    Rotate([f32; 4]),
    /// A fluid (tank 0) and a slurry (tank 1) make a slurry (tank 2): the Chemical Washer (`washing`).
    Wash,
    /// A chemical (tank 0) turns into an item in the output slot, over `ticks`: the Chemical
    /// Crystallizer (`crystallizing`).
    Crystallize,
    /// An item (slot 0), a fluid (tank 0) and a chemical (tank 1) make an item and/or a chemical
    /// (tank 2) over each recipe's own duration and energy: the Pressurized Reaction Chamber (`reaction`).
    React,
    /// A chemical (tank 0) turns into another (tank 1), one operation a tick: the Isotopic
    /// Centrifuge (`centrifuging`).
    Transmute,
    /// The same, at the rate the sun and biome allow, without energy: the Solar Neutron Activator
    /// (`activating`).
    Activate,
    /// An item (slot 0) and a chemical (tank 0) make an item (slot 1) over each recipe's own duration:
    /// the Antiprotonic Nucleosynthesizer (`nucleosynthesizing`).
    Nucleosynthesize,
}

#[derive(Clone, Copy)]
pub struct Machine {
    pub block: &'static str,
    /// Registered by `data/mekanism/horizon/menu/<id>.json`.
    pub menu: &'static str,
    /// Mekanism's recipe type, shipped by the content mod (shapes: `recipe.rs`).
    pub recipe: &'static str,
    pub name: &'static str,
    pub usage: i32,
    /// Mekanism's loop while running (`tile.machine.<id>` in `sounds.json`)
    /// and its clip length in ticks, after which it is played again.
    pub sound: &'static str,
    pub sound_ticks: i32,
    /// Ticks one operation takes (`BASE_TICKS_REQUIRED`); the Chemical
    /// Infuser, which mixes every tick, has 1.
    pub ticks: i32,
    /// Slots, by their index in the block entity's saved items. A machine
    /// without an item input or output (the infuser, the oxidizer's output)
    /// has none.
    pub input: Option<usize>,
    pub output: Option<usize>,
    /// The Combiner's second item input (`extra_input`).
    pub extra: Option<usize>,
    /// The Precision Sawmill's output for its chance-based `secondary_output`.
    pub secondary: Option<usize>,
    pub buffer: Option<&'static Buffer>,
    pub op: Op,
    /// Chemical and fluid tanks that are Horizon fluid tanks (the Oxidizer's
    /// output, the Infuser's three, the Separator's three, the Rotary's two).
    pub tanks: Option<&'static FluidTanks>,
    /// Slots after `slot_pos` that no screen shows (Horizon needs at least one).
    pub hidden: usize,
    /// Slot positions by slot index, and screen rects (x, y, w, h) from the
    /// screen's top left, as in Mekanism's GUI for the machine (176 x 166).
    pub slot_pos: &'static [[f32; 2]],
    /// Item slots that fill or drain a tank, after the energy and upgrade slots (so the saved order of
    /// every other slot stays; `itemslots.rs`).
    pub tail: &'static [itemslots::Slot],
    pub energy_gauge: [f32; 4],
    pub progress_bar: [f32; 4],
    /// Energy it stores in FE (`AttributeEnergy.STORAGE_MULTIPLIER` x usage unless set otherwise).
    pub storage: i32,
}

impl Machine {
    pub const fn capacity(&self) -> i32 {
        self.storage
    }

    /// Slots of the machine's own work (see `all_slots` for what the block entity saves).
    pub const fn slots(&self) -> usize {
        self.slot_pos.len() + self.hidden
    }

    /// Every slot the block entity saves: the machine's own, then the energy slot, the upgrade input
    /// and the upgrade output (`EXTRA_SLOTS`; none on the Solar Neutron Activator, which uses no
    /// energy and takes no upgrade here). Appended, so the saved order of the others does not move.
    pub const fn all_slots(&self) -> usize {
        self.slots() + self.extra_slots() + self.tail.len()
    }

    /// The energy slot, upgrade input and upgrade output (none on the Solar Neutron Activator).
    pub const fn extra_slots(&self) -> usize {
        if self.solar() { 0 } else { EXTRA_SLOTS }
    }

    /// What a player may put in tank item slot `slot` (`itemslots::accepts`); None for another slot.
    pub fn tail_accepts(&self, slot: usize, item: &str) -> Option<bool> {
        let role = self.tail.get(slot.checked_sub(self.tail_start())?)?.role;
        // The Dissolution Chamber's acid slot also takes sulfur dust, which it converts (`chemical_conversion`).
        let converts = matches!(role, itemslots::Role::ChemicalFill(_))
            && self.block == "mekanism:chemical_dissolution_chamber"
            && item == "mekanism:dust_sulfur";
        Some(converts || itemslots::accepts(role, item))
    }

    /// The tank item slots that take items in (`DataType.INPUT` of the item config), by slot index.
    pub fn tail_inputs(&self) -> Vec<usize> {
        self.tail_where(|r| r.is_input())
    }

    /// The tank item slots that give items (`DataType.OUTPUT`: drain slots and output slots).
    pub fn tail_outputs(&self) -> Vec<usize> {
        self.tail_where(|r| r.is_output())
    }

    /// Every tank item slot that takes items from a hopper: all but the output slots.
    pub fn tail_where_not_output(&self) -> Vec<usize> {
        self.tail_where(|r| r != Role::Output)
    }

    fn tail_where(&self, pick: impl Fn(Role) -> bool) -> Vec<usize> {
        let start = self.tail_start();
        self.tail.iter().enumerate().filter(|(_, s)| pick(s.role)).map(|(i, _)| start + i).collect()
    }

    /// Every slot that gives items through hoppers and ejectors: the machine's outputs and the tank item
    /// output slots (emptied or filled buckets). The drain slots only take items in through the sides: their
    /// chemical item would leave half filled (upstream lets it go once it is full; this port leaves it).
    pub fn item_outputs(&self) -> Vec<usize> {
        [self.outputs(), self.tail_where(|r| r == Role::Output)].concat()
    }

    /// Index of the first tank item slot (`tail`).
    pub const fn tail_start(&self) -> usize {
        self.slots() + self.extra_slots()
    }

    /// The energy slot (`EnergyInventorySlot`): an Energy Tablet or cube charges the machine.
    pub const fn energy_slot(&self) -> Option<usize> {
        if self.solar() { None } else { Some(self.slots()) }
    }

    /// The upgrade input slot: an upgrade item put in is installed (`upgrade.rs`).
    pub const fn upgrade_slot(&self) -> Option<usize> {
        if self.solar() { None } else { Some(self.slots() + 1) }
    }

    /// The upgrade output slot, a results slot: an uninstalled upgrade lands in it.
    pub const fn upgrade_out_slot(&self) -> Option<usize> {
        if self.solar() { None } else { Some(self.slots() + 2) }
    }

    /// The machine as its installed upgrades make it: `UpgradeUtils.getTicks` and `getEnergyPerTick`
    /// on its table values. The Reaction Chamber's duration is its recipe's and the Solar Neutron
    /// Activator has no upgrades, so those keep their ticks.
    ///
    /// Capacity follows `MachineEnergyContainer.updateMaxEnergy`: a machine that takes speed upgrades
    /// stores its upgraded usage times `max(STORAGE_MULTIPLIER, ticks)` once an upgrade changed it,
    /// so eight speed upgrades (100x usage) still fit one tick's energy. The Reaction Chamber, whose
    /// recipe energy sets its buffer here, keeps `getMaxEnergy` on its table storage.
    pub fn upgraded(&self, installed: &upgrade::Installed) -> Machine {
        let [speed, energy, _, _] = *installed;
        // Kinds the machine does not take count as none (its buffer is declared from `max_capacity`).
        let speed = if self.supports(upgrade::Upgrade::Speed) { speed } else { 0 };
        let energy = if self.supports(upgrade::Upgrade::Energy) { energy } else { 0 };
        let mut m = *self;
        if self.solar() {
            return m;
        }
        if !self.recipe_duration() {
            m.ticks = upgrade::ticks(self.ticks as u32, speed) as i32;
        }
        m.usage = upgrade::energy_per_tick(self.usage as u64, speed, energy).min(i32::MAX as u64) as i32;
        m.storage = if matches!(self.op, Op::React) {
            upgrade::max_energy(self.storage as u64, energy).min(i32::MAX as u64) as i32
        } else if speed == 0 && energy == 0 {
            self.storage
        } else {
            (m.usage as u64 * STORAGE_MULTIPLIER.max(m.ticks as u64)).min(i32::MAX as u64) as i32
        };
        m
    }

    /// The most energy any upgrades let it store (what Horizon's static buffer is declared with).
    pub fn max_capacity(&self) -> i32 {
        let (speed, energy) = (upgrade::Upgrade::Speed.max(), upgrade::Upgrade::Energy.max());
        (0..=speed)
            .flat_map(|s| (0..=energy).map(move |e| [s, e, 0, 0]))
            .map(|installed| self.upgraded(&installed).storage)
            .max()
            .unwrap_or(self.storage)
    }

    /// Length of the menu data the machine's tanks, buffer and mode need; the redstone mode and the
    /// installed upgrades follow (`DATA_REDSTONE`...).
    pub fn data_len(&self) -> usize {
        DATA_BUFFER
            + 2 * self.buffer.is_some() as usize
            + self.tanks.map_or(0, |t| 2 * t.count())
            + matches!(self.op, Op::Rotate(_)) as usize
            + 2 * self.solar() as usize
    }

    /// Index of the redstone mode in the menu data; the installed speed, energy and muffling upgrades
    /// follow it.
    pub fn data_redstone(&self) -> usize {
        self.data_len()
    }

    /// Index of the side config in the menu data (`sideconfig::pack`: two entries per transmission),
    /// after all the others (none of the extras on the Solar Neutron Activator).
    pub fn data_side_config(&self) -> usize {
        self.data_len() + if self.solar() { 0 } else { DATA_EXTRA }
    }

    /// Menu data entries the machine has in all.
    pub fn data_slots(&self) -> usize {
        self.data_side_config() + super::sideconfig::DATA_LEN
    }

    /// The upgrades a menu's data shows.
    pub fn installed_from_data(&self, data: &[i32]) -> upgrade::Installed {
        let at = self.data_redstone() + 1;
        std::array::from_fn(|i| data.get(at + i).copied().unwrap_or(0).max(0) as u32)
    }

    /// Every output slot: the output, then the secondary one.
    pub fn outputs(&self) -> Vec<usize> {
        self.output.into_iter().chain(self.secondary).collect()
    }

    /// Whether it works on its fluid and chemical tanks alone (no item input).
    pub fn tank_op(&self) -> bool {
        !matches!(self.op, Op::Item | Op::Crystallize | Op::React | Op::Nucleosynthesize)
    }

    /// Whether it needs no energy (the Solar Neutron Activator).
    pub const fn solar(&self) -> bool {
        matches!(self.op, Op::Activate)
    }

    /// Highest value the saved progress takes: the reaction chamber and the nucleosynthesizer count
    /// their recipe's duration.
    pub const fn max_progress(&self) -> i32 {
        if self.recipe_duration() { 65_535 } else { self.ticks }
    }

    /// Whether each recipe sets the operation's duration (`duration`), not the table's `ticks`.
    pub const fn recipe_duration(&self) -> bool {
        matches!(self.op, Op::React | Op::Nucleosynthesize)
    }

    /// Whether the machine takes upgrades of `kind` (`AttributeUpgradeSupport`): the nucleosynthesizer only
    /// muffling (`upgrade_support/nucleosynthesizer`: muffling and XP containment, which is item-only here),
    /// every other machine all three.
    ///
    /// Chemical upgrades only on the machines of `upgrade_support/default_advanced_machine` (Purification
    /// Chamber, Chemical Injection Chamber, Chemical Dissolution Chamber, see `advanced`).
    pub fn supports(&self, kind: upgrade::Upgrade) -> bool {
        match kind {
            upgrade::Upgrade::Chemical => self.advanced(),
            upgrade::Upgrade::Anchor | upgrade::Upgrade::Filter | upgrade::Upgrade::StoneGenerator => false,
            _ => !matches!(self.op, Op::Nucleosynthesize) || matches!(kind, upgrade::Upgrade::Muffling),
        }
    }

    /// `AttributeUpgradeSupport.DEFAULT_ADVANCED_MACHINE_UPGRADES` and `useStatisticalMechanics`: the
    /// machines whose per-tick chemical is randomised (`StatUtils.inversePoisson`).
    pub fn advanced(&self) -> bool {
        matches!(
            self.block,
            "mekanism:purification_chamber" | "mekanism:chemical_injection_chamber" | "mekanism:chemical_dissolution_chamber"
        )
    }

    /// The tank an item machine takes its chemical from (the Dissolution Chamber's
    /// acid), when it has no buffer filled from an item.
    pub fn chemical_tank(&self) -> Option<usize> {
        if self.buffer.is_some() || !matches!(self.op, Op::Item) {
            return None;
        }
        self.tanks.and_then(|t| t.inputs.first().copied())
    }
}

/// Mekanism's `GuiElectricMachine`: input above the bar's start, output right.
const ELECTRIC_SLOT_POS: [[f32; 2]; 2] = [[64.0, 17.0], [116.0, 35.0]];
const ELECTRIC_ENERGY_GAUGE: [f32; 4] = [164.0, 16.0, 6.0, 54.0];
const ELECTRIC_PROGRESS_BAR: [f32; 4] = [86.0, 38.0, 28.0, 8.0];

/// One item in, one item out.
const fn electric(
    block: &'static str,
    recipe: &'static str,
    name: &'static str,
    usage: i32,
    sound: &'static str,
    sound_ticks: i32,
) -> Machine {
    Machine {
        block,
        menu: block,
        recipe,
        name,
        usage,
        sound,
        sound_ticks,
        ticks: TICKS,
        input: Some(0),
        output: Some(1),
        extra: None,
        secondary: None,
        buffer: None,
        op: Op::Item,
        tanks: None,
        hidden: 0,
        slot_pos: &ELECTRIC_SLOT_POS,
        tail: &[],
        energy_gauge: ELECTRIC_ENERGY_GAUGE,
        progress_bar: ELECTRIC_PROGRESS_BAR,
        storage: 4 * usage,
    }
}

/// `TileEntityAdvancedElectricMachine` and `TileEntityCombiner`: input 0 above,
/// the second input 1 below it (64, 53), output 2.
const TWO_INPUT_SLOT_POS: [[f32; 2]; 3] = [[64.0, 17.0], [64.0, 53.0], [116.0, 35.0]];

/// The Osmium Compressor's tank (`MAX_GAS`), filled with osmium from ingots
/// and blocks in slot 1; its `GuiChemicalBar` sits between the two slots.
pub const OSMIUM_TANK: Buffer = Buffer {
    slot: 1,
    types: &[("mekanism:osmium", "Osmium", 0xFF52BDCA)],
    max: 210,
    gauge: [68.0, 36.0, 6.0, 12.0],
    dump: None,
};

/// The Purification Chamber's tank: `MAX_GAS` of oxygen, the one chemical its
/// recipes use, from flint in slot 1 (`flint_to_oxygen`, 10 mB each). The gauge
/// is `GuiAdvancedElectricMachine`'s, as the Osmium Compressor's.
pub const OXYGEN_TANK: Buffer = Buffer {
    slot: 1,
    types: &[("mekanism:oxygen", "Oxygen", 0xFF6CE2FF)],
    max: 210,
    gauge: [68.0, 36.0, 6.0, 12.0],
    dump: None,
};

/// The Chemical Injection Chamber's tank: what its recipes use (oxygen to
/// oxidize copper, hydrogen chloride, water vapor), one at a time. Only oxygen
/// (flint) and hydrogen chloride (salt) come from items; water vapor needs a
/// machine that makes it (later work), so its recipes wait for one.
pub const INJECTION_TANK: Buffer = Buffer {
    slot: 1,
    types: &[
        ("mekanism:oxygen", "Oxygen", 0xFF6CE2FF),
        ("mekanism:hydrogen_chloride", "Hydrogen Chloride", 0xFFA8F1E9),
        ("mekanism:water_vapor", "Water Vapor", 0xFFC8C8C8),
    ],
    max: 210,
    gauge: [68.0, 36.0, 6.0, 12.0],
    dump: None,
};

/// `TileEntityPrecisionSawmill`: input 0, output 1, secondary output 2.
const SAWMILL_SLOT_POS: [[f32; 2]; 3] = [[56.0, 17.0], [116.0, 35.0], [132.0, 35.0]];

/// Tank item slots (`itemslots.rs`), in the free spots of the 176 x 166 screen; Mekanism's taller
/// screens put them by the gauges (`GuiChemicalOxidizer`, `GuiChemicalInfuser`, `GuiChemicalWasher`).
/// The Oxidizer's drain slot (Mekanism: 152, 55), under the input.
const OXIDIZER_TAIL: [itemslots::Slot; 1] = [itemslots::Slot::new([26.0, 56.0], Role::ChemicalDrain(0))];
/// The Infuser's left fill slot (Mekanism: 6, 56) and right fill slot (154, 56), and its drain slot
/// (80, 65), here right of the centre gauge.
const INFUSER_TAIL: [itemslots::Slot; 3] = [
    itemslots::Slot::new([6.0, 56.0], Role::ChemicalFill(0)),
    itemslots::Slot::new([113.0, 17.0], Role::ChemicalFill(1)),
    itemslots::Slot::new([113.0, 35.0], Role::ChemicalDrain(2)),
];
/// The Washer's water bucket slot (Mekanism: -21, 71), its empty bucket slot (-21, 102) and its slurry
/// drain slot (152, 56).
const WASHER_TAIL: [itemslots::Slot; 3] = [
    itemslots::Slot::new([4.0, 56.0], Role::FluidFill(0)).to(1),
    itemslots::Slot::new([46.0, 56.0], Role::Output),
    itemslots::Slot::new([110.0, 35.0], Role::ChemicalDrain(2)),
];
/// The Separator's bucket slot and left and right drain slots (Mekanism: 26,35 / 59,52 / 101,52, which lie
/// over this screen's gauges). As upstream, the emptied bucket stays in the fluid slot (no output slot).
const SEPARATOR_TAIL: [itemslots::Slot; 3] = [
    itemslots::Slot::new([3.0, 17.0], Role::FluidFill(SEPARATOR_INPUT)),
    itemslots::Slot::new([52.0, 17.0], Role::ChemicalDrain(SEPARATOR_LEFT)),
    itemslots::Slot::new([136.0, 17.0], Role::ChemicalDrain(SEPARATOR_RIGHT)),
];
/// The Dissolution Chamber's acid fill slot and slurry drain slot.
const DISSOLUTION_TAIL: [itemslots::Slot; 2] = [
    itemslots::Slot::new([28.0, 56.0], Role::ChemicalFill(0)),
    itemslots::Slot::new([110.0, 17.0], Role::ChemicalDrain(1)),
];
/// The Crystallizer's fill slot.
const CRYSTALLIZER_TAIL: [itemslots::Slot; 1] = [itemslots::Slot::new([8.0, 35.0], Role::ChemicalFill(0))];
/// The Isotopic Centrifuge's fill and drain slots.
const CENTRIFUGE_TAIL: [itemslots::Slot; 2] = [
    itemslots::Slot::new([6.0, 56.0], Role::ChemicalFill(0)),
    itemslots::Slot::new([114.0, 17.0], Role::ChemicalDrain(1)),
];

/// The Rotary Condensentrator's chemical slot and its output slot, fluid slot and its output slot
/// (Mekanism: 5,25 / 5,56 / 155,25 / 155,56, the right ones lie over the energy gauge here).
const ROTARY_TAIL: [itemslots::Slot; 4] = [
    itemslots::Slot::new([5.0, 25.0], Role::ChemicalRotary(ROTARY_CHEMICAL)).to(1),
    itemslots::Slot::new([5.0, 56.0], Role::Output),
    itemslots::Slot::new([152.0, 17.0], Role::FluidRotary(ROTARY_FLUID)).to(3),
    itemslots::Slot::new([152.0, 35.0], Role::Output),
];
/// The Nutritional Liquifier's bucket slot (Mekanism: 155,25) and the filled bucket's slot (155,56).
const LIQUIFIER_TAIL: [itemslots::Slot; 2] = [
    itemslots::Slot::new([26.0, 56.0], Role::FluidDrain(0)).to(1),
    itemslots::Slot::new([46.0, 56.0], Role::Output),
];
/// The Pigment Mixer fills left and right and drains the middle as the Infuser (`INFUSER_TAIL`).
/// The Painting Machine's pigment fill slot (Mekanism: 6,56).
const PAINTING_TAIL: [itemslots::Slot; 1] = [itemslots::Slot::new([6.0, 56.0], Role::ChemicalFill(0))];
/// The Solar Neutron Activator's fill and drain slots (Mekanism: 5,56 / 155,56), where Mekanism has them.
const ACTIVATOR_TAIL: [itemslots::Slot; 2] = [
    itemslots::Slot::new([5.0, 56.0], Role::ChemicalFill(0)),
    itemslots::Slot::new([155.0, 56.0], Role::ChemicalDrain(1)),
];

/// The Chemical Oxidizer (`GuiChemicalOxidizer`): the item at (26, 36), the
/// progress bar right of it and the output gauge (`GaugeType.STANDARD`) at
/// (131, 13); it has an item input and no item output.
const OXIDIZER_SLOT_POS: [[f32; 2]; 1] = [[26.0, 36.0]];
pub const OXIDIZER_TANKS: FluidTanks = FluidTanks {
    tanks: &[FluidTank { gauge: [131.0, 13.0, 18.0, 58.0], max: 10_000 }],
    inputs: &[],
    outputs: &[0],
};

/// The Chemical Infuser (`GuiChemicalInfuser`): left and right input gauges at
/// (25, 17) and (133, 17), the output gauge between them (the screen is
/// 176 x 166 here; Mekanism's is taller, with the slots for chemical items).
pub const INFUSER_TANKS: FluidTanks = FluidTanks {
    tanks: &[
        FluidTank { gauge: [25.0, 17.0, 18.0, 54.0], max: 10_000 },
        FluidTank { gauge: [133.0, 17.0, 18.0, 54.0], max: 10_000 },
        FluidTank { gauge: [79.0, 16.0, 18.0, 54.0], max: 10_000 },
    ],
    inputs: &[0, 1],
    outputs: &[2],
};

/// The Electrolytic Separator: the fluid input (`MAX_FLUID`, 24 buckets) and the
/// left and right chemical outputs (`MAX_GAS`). Gauges as `GuiElectrolyticSeparator`
/// has them, without its item slots (fluid, chemical items, energy).
pub const SEPARATOR_TANKS: FluidTanks = FluidTanks {
    tanks: &[
        FluidTank { gauge: [22.0, 17.0, 18.0, 54.0], max: 24_000 },
        FluidTank { gauge: [74.0, 17.0, 18.0, 54.0], max: 2_400 },
        FluidTank { gauge: [114.0, 17.0, 18.0, 54.0], max: 2_400 },
    ],
    inputs: &[0],
    outputs: &[1, 2],
};
pub const SEPARATOR_INPUT: usize = 0;
pub const SEPARATOR_LEFT: usize = 1;
pub const SEPARATOR_RIGHT: usize = 2;

/// The Rotary Condensentrator: the chemical tank left, the fluid tank right
/// (`CAPACITY`, 10 buckets each), the mode button between them. Both tanks fill
/// and drain from outside whatever the mode (Mekanism closes the one that is
/// the operation's output to input and the other to output; Horizon's tank
/// sides are fixed); the machine itself ejects only its output.
pub const ROTARY_TANKS: FluidTanks = FluidTanks {
    tanks: &[
        FluidTank { gauge: [26.0, 17.0, 18.0, 54.0], max: 10_000 },
        FluidTank { gauge: [132.0, 17.0, 18.0, 54.0], max: 10_000 },
    ],
    inputs: &[0, 1],
    outputs: &[0, 1],
};
pub const ROTARY_CHEMICAL: usize = 0;
pub const ROTARY_FLUID: usize = 1;
pub const ROTARY_MODE_BUTTON: [f32; 4] = [44.0, 36.0, 88.0, 16.0];
/// Menu button id of the mode button (the dump button is 100).
pub const BUTTON_MODE: i32 = 101;
/// Cycles the redstone control mode.
pub const BUTTON_REDSTONE: i32 = 102;
/// Takes one upgrade of a kind out (`BUTTON_UNINSTALL` + `Upgrade::index`) into the upgrade output slot.
pub const BUTTON_UNINSTALL: i32 = 110;
/// Menu data after the machine's own: the redstone mode, then the installed speed, energy, muffling and chemical.
pub const DATA_EXTRA: usize = 5;
/// Energy slot, upgrade input and upgrade output.
pub const EXTRA_SLOTS: usize = 3;
/// Their places, in the free band under the output slot (Mekanism puts the energy slot by the input
/// and has the upgrades in a window of their own; this layout keeps one 176 x 166 screen).
pub const ENERGY_SLOT_POS: [f32; 2] = [98.0, 54.0];
pub const UPGRADE_SLOT_POS: [f32; 2] = [118.0, 54.0];
pub const UPGRADE_OUT_POS: [f32; 2] = [138.0, 54.0];
/// The redstone button, and the three small buttons that take one upgrade of a kind out again.
/// The redstone button shows the mode's initial (`RS:H`); its tooltip names the mode. It starts
/// right of the inventory label, which ends near x 55.
pub const REDSTONE_BUTTON: [f32; 4] = [60.0, 73.0, 30.0, 10.0];
pub fn uninstall_button(kind: upgrade::Upgrade) -> [f32; 4] {
    [98.0 + 17.0 * kind.index() as f32, 74.0, 16.0, 9.0]
}

/// The Chemical Dissolution Chamber: the item slot at (28, 36), the acid gauge left
/// of it and the slurry gauge right of the progress bar (the screen is 176 x 166
/// here; Mekanism's has extra slots for chemical items and energy).
const DISSOLUTION_SLOT_POS: [[f32; 2]; 1] = [[28.0, 36.0]];
pub const DISSOLUTION_TANKS: FluidTanks = FluidTanks {
    tanks: &[
        FluidTank { gauge: [6.0, 17.0, 16.0, 54.0], max: 10_000 },
        FluidTank { gauge: [131.0, 17.0, 18.0, 54.0], max: 10_000 },
    ],
    inputs: &[0],
    outputs: &[1],
};

/// The Chemical Washer: water, dirty slurry and clean slurry gauges, 10 buckets each.
pub const WASHER_TANKS: FluidTanks = FluidTanks {
    tanks: &[
        FluidTank { gauge: [22.0, 17.0, 18.0, 54.0], max: 10_000 },
        FluidTank { gauge: [74.0, 17.0, 18.0, 54.0], max: 10_000 },
        FluidTank { gauge: [132.0, 17.0, 18.0, 54.0], max: 10_000 },
    ],
    inputs: &[0, 1],
    outputs: &[2],
};
pub const WASHER_OUTPUT: usize = 2;

/// The Chemical Crystallizer: one input tank and the output slot right of its bar.
const CRYSTALLIZER_SLOT_POS: [[f32; 2]; 1] = [[116.0, 35.0]];
pub const CRYSTALLIZER_TANKS: FluidTanks = FluidTanks {
    tanks: &[FluidTank { gauge: [30.0, 17.0, 18.0, 54.0], max: 10_000 }],
    inputs: &[0],
    outputs: &[],
};

/// The Nutritional Liquifier (`GuiNutritionalLiquifier`): the item at (26, 36), its progress bar right
/// of it and the paste gauge at (131, 13); the output slot (the food's container, a bowl) and the
/// container slots are not ported. Its tank is a fluid tank (`mekanism:nutritional_paste`).
const LIQUIFIER_SLOT_POS: [[f32; 2]; 1] = [[26.0, 36.0]];
pub const LIQUIFIER_TANKS: FluidTanks = FluidTanks {
    tanks: &[FluidTank { gauge: [131.0, 13.0, 18.0, 58.0], max: 10_000 }],
    inputs: &[],
    outputs: &[0],
};

/// The Pigment Extractor (`GuiPigmentExtractor`): item at (26, 36), pigment gauge as the Oxidizer's
/// (`MAX_PIGMENT` 20 buckets).
pub const EXTRACTOR_TANKS: FluidTanks = FluidTanks {
    tanks: &[FluidTank { gauge: [131.0, 13.0, 18.0, 58.0], max: 20_000 }],
    inputs: &[],
    outputs: &[0],
};

/// The Pigment Mixer: left and right pigment gauges (`MAX_INPUT_PIGMENT`, 1 bucket) and the output
/// between them (`MAX_OUTPUT_PIGMENT`, 2 buckets), laid out as the Chemical Infuser's.
pub const MIXER_TANKS: FluidTanks = FluidTanks {
    tanks: &[
        FluidTank { gauge: [25.0, 17.0, 18.0, 54.0], max: 1_000 },
        FluidTank { gauge: [133.0, 17.0, 18.0, 54.0], max: 1_000 },
        FluidTank { gauge: [79.0, 16.0, 18.0, 54.0], max: 2_000 },
    ],
    inputs: &[0, 1],
    outputs: &[2],
};

/// The Pressurized Reaction Chamber: fluid and chemical input gauges, the small chemical output
/// gauge right of the output slot (the screen is 176 x 166 here, Mekanism's 171 high).
const PRC_SLOT_POS: [[f32; 2]; 2] = [[54.0, 40.0], [116.0, 40.0]];
pub const PRC_TANKS: FluidTanks = FluidTanks {
    tanks: &[
        FluidTank { gauge: [6.0, 16.0, 16.0, 54.0], max: 10_000 },
        FluidTank { gauge: [29.0, 16.0, 16.0, 54.0], max: 10_000 },
        FluidTank { gauge: [141.0, 46.0, 18.0, 26.0], max: 10_000 },
    ],
    inputs: &[0, 1],
    outputs: &[2],
};

/// The Painting Machine (`GuiPaintingMachine`): paintable item (45, 35), painted item (116, 35) and
/// the pigment gauge left (`MAX_PIGMENT`, 15 buckets).
const PAINTING_SLOT_POS: [[f32; 2]; 2] = [[45.0, 35.0], [116.0, 35.0]];
pub const PAINTING_TANKS: FluidTanks = FluidTanks {
    tanks: &[FluidTank { gauge: [25.0, 13.0, 16.0, 58.0], max: 15_000 }],
    inputs: &[0],
    outputs: &[],
};

/// Its chemical output tank.
pub const PRC_OUTPUT: usize = 2;
/// `MekanismConfig.usage.pressurizedReactionBase`; each recipe adds its `energy_required`.
const PRC_USAGE: i32 = 2;
/// What its buffer holds: Mekanism sizes it by the recipe running (energy per tick x its duration,
/// at least 4 ticks); this is the longest shipped one, wood or coal gasification (900 ticks at 2 FE/t).
/// `AttributeEnergy.STORAGE_MULTIPLIER`: ticks of usage a machine stores at least.
const STORAGE_MULTIPLIER: u64 = 4;

pub const PRC_STORAGE: i32 = 1_800;

/// The Isotopic Centrifuge and the Solar Neutron Activator: input and output gauges beside the arrow.
pub const CHEMICAL_TANKS: FluidTanks = FluidTanks {
    tanks: &[
        FluidTank { gauge: [26.0, 14.0, 18.0, 56.0], max: 10_000 },
        FluidTank { gauge: [134.0, 14.0, 18.0, 56.0], max: 10_000 },
    ],
    inputs: &[0],
    outputs: &[1],
};

/// The Antiprotonic Nucleosynthesizer (`TileEntityAntiprotonicNucleosynthesizer`): the antimatter gauge left
/// (`MAX_GAS` 10 buckets), the item input right of it and the output right of the bar. Upstream's screen is
/// wider (196) with the gas-item slot at its left edge; laid out on the 176 x 166 machine screen here.
const NUCLEOSYNTHESIZER_SLOT_POS: [[f32; 2]; 2] = [[54.0, 35.0], [116.0, 35.0]];
pub const NUCLEOSYNTHESIZER_TANKS: FluidTanks = FluidTanks {
    tanks: &[FluidTank { gauge: [26.0, 14.0, 18.0, 56.0], max: 10_000 }],
    inputs: &[0],
    outputs: &[],
};
/// `UsageConfig.antiprotonicNucleosynthesizer` (FE per tick) and `BASE_TICKS_REQUIRED` (20 s, the duration
/// without a recipe; each recipe has its own).
const NUCLEOSYNTHESIZER_USAGE: i32 = 15;
const NUCLEOSYNTHESIZER_TICKS: i32 = 400;

pub const MACHINES: [Machine; 24] = [
    electric(
        "mekanism:enrichment_chamber",
        "mekanism:enriching",
        "Enrichment Chamber",
        5,
        "mekanism:tile.machine.enrichment_chamber",
        82,
    ),
    electric("mekanism:crusher", "mekanism:crushing", "Crusher", 8, "mekanism:tile.machine.crusher", 37),
    // Mekanism's `mekanism:smelting` wraps the furnace recipes: `recipe::Recipes::processing` reads this
    // type and every `minecraft:smelting` recipe.
    electric(
        "mekanism:energized_smelter",
        SMELTING,
        "Energized Smelter",
        5,
        "mekanism:tile.machine.energized_smelter",
        48,
    ),
    Machine {
        block: infuser::BLOCK,
        menu: infuser::MENU,
        recipe: infuser::INFUSING,
        name: "Metallurgic Infuser",
        usage: 5,
        sound: infuser::SOUND,
        sound_ticks: infuser::SOUND_TICKS,
        ticks: TICKS,
        input: Some(infuser::SLOT_INPUT),
        output: Some(infuser::SLOT_OUTPUT),
        extra: None,
        secondary: None,
        buffer: Some(&infuser::BUFFER),
        op: Op::Item,
        tanks: None,
        hidden: 0,
        slot_pos: &infuser::SLOT_POS,
        tail: &[],
        energy_gauge: infuser::ENERGY_GAUGE,
        progress_bar: infuser::PROGRESS_BAR,
        storage: 20,
    },
    Machine {
        output: Some(2),
        buffer: Some(&OSMIUM_TANK),
        slot_pos: &TWO_INPUT_SLOT_POS,
        ..electric(
            "mekanism:osmium_compressor",
            "mekanism:compressing",
            "Osmium Compressor",
            15,
            "mekanism:tile.machine.compressor",
            COMPRESSOR_SOUND_TICKS,
        )
    },
    Machine {
        output: Some(2),
        extra: Some(1),
        slot_pos: &TWO_INPUT_SLOT_POS,
        ..electric(
            "mekanism:combiner",
            "mekanism:combining",
            "Combiner",
            5,
            "mekanism:tile.machine.combiner",
            COMBINER_SOUND_TICKS,
        )
    },
    Machine {
        secondary: Some(2),
        slot_pos: &SAWMILL_SLOT_POS,
        energy_gauge: [164.0, 15.0, 6.0, 54.0],
        progress_bar: [78.0, 38.0, 28.0, 8.0],
        ..electric(
            "mekanism:precision_sawmill",
            "mekanism:sawing",
            "Precision Sawmill",
            5,
            "mekanism:tile.machine.precision_sawmill",
            SAWMILL_SOUND_TICKS,
        )
    },
    Machine {
        output: Some(2),
        buffer: Some(&OXYGEN_TANK),
        slot_pos: &TWO_INPUT_SLOT_POS,
        ..electric(
            "mekanism:purification_chamber",
            "mekanism:purifying",
            "Purification Chamber",
            10,
            "mekanism:tile.machine.purification_chamber",
            PURIFICATION_SOUND_TICKS,
        )
    },
    Machine {
        output: Some(2),
        buffer: Some(&INJECTION_TANK),
        slot_pos: &TWO_INPUT_SLOT_POS,
        ..electric(
            "mekanism:chemical_injection_chamber",
            "mekanism:injecting",
            "Chemical Injection Chamber",
            15,
            "mekanism:tile.machine.chemical_injection_chamber",
            INJECTION_SOUND_TICKS,
        )
    },
    Machine {
        ticks: 100,
        output: None,
        tanks: Some(&OXIDIZER_TANKS),
        slot_pos: &OXIDIZER_SLOT_POS,
        tail: &OXIDIZER_TAIL,
        progress_bar: [64.0, 40.0, 48.0, 8.0],
        ..electric(
            "mekanism:chemical_oxidizer",
            "mekanism:oxidizing",
            "Chemical Oxidizer",
            15,
            "mekanism:tile.machine.chemical_oxidizer",
            OXIDIZER_SOUND_TICKS,
        )
    },
    Machine {
        ticks: 1,
        input: None,
        output: None,
        op: Op::Infuse,
        tanks: Some(&INFUSER_TANKS),
        hidden: 1,
        slot_pos: &[],
        tail: &INFUSER_TAIL,
        // No progress bar: it mixes every tick.
        progress_bar: [0.0; 4],
        ..electric(
            "mekanism:chemical_infuser",
            "mekanism:chemical_infusing",
            "Chemical Infuser",
            15,
            "mekanism:tile.machine.chemical_infuser",
            CHEMICAL_INFUSER_SOUND_TICKS,
        )
    },
    // One operation per tick; no progress bar. Mekanism's usage is 2 x hydrogen's
    // fuel energy density (2).
    Machine {
        ticks: 1,
        input: None,
        output: None,
        op: Op::Separate,
        tanks: Some(&SEPARATOR_TANKS),
        hidden: 1,
        slot_pos: &[],
        tail: &SEPARATOR_TAIL,
        progress_bar: [0.0; 4],
        ..electric(
            "mekanism:electrolytic_separator",
            "mekanism:separating",
            "Electrolytic Separator",
            4,
            "mekanism:tile.machine.electrolytic_separator",
            SEPARATOR_SOUND_TICKS,
        )
    },
    Machine {
        ticks: 1,
        input: None,
        output: None,
        op: Op::Rotate(ROTARY_MODE_BUTTON),
        tanks: Some(&ROTARY_TANKS),
        tail: &ROTARY_TAIL,
        hidden: 1,
        slot_pos: &[],
        progress_bar: [0.0; 4],
        ..electric(
            "mekanism:rotary_condensentrator",
            "mekanism:rotary",
            "Rotary Condensentrator",
            2,
            "mekanism:tile.machine.rotary_condensentrator",
            ROTARY_SOUND_TICKS,
        )
    },
    Machine {
        ticks: 100,
        output: None,
        tanks: Some(&DISSOLUTION_TANKS),
        slot_pos: &DISSOLUTION_SLOT_POS,
        tail: &DISSOLUTION_TAIL,
        progress_bar: [50.0, 40.0, 48.0, 8.0],
        ..electric(
            "mekanism:chemical_dissolution_chamber",
            "mekanism:dissolution",
            "Chemical Dissolution Chamber",
            16,
            "mekanism:tile.machine.chemical_dissolution_chamber",
            DISSOLUTION_SOUND_TICKS,
        )
    },
    Machine {
        ticks: 1,
        input: None,
        output: None,
        op: Op::Wash,
        tanks: Some(&WASHER_TANKS),
        hidden: 1,
        slot_pos: &[],
        tail: &WASHER_TAIL,
        progress_bar: [0.0; 4],
        ..electric(
            "mekanism:chemical_washer",
            "mekanism:washing",
            "Chemical Washer",
            5,
            "mekanism:tile.machine.chemical_washer",
            WASHER_SOUND_TICKS,
        )
    },
    Machine {
        input: None,
        output: Some(0),
        op: Op::Crystallize,
        tanks: Some(&CRYSTALLIZER_TANKS),
        slot_pos: &CRYSTALLIZER_SLOT_POS,
        tail: &CRYSTALLIZER_TAIL,
        progress_bar: [54.0, 40.0, 56.0, 8.0],
        ..electric(
            "mekanism:chemical_crystallizer",
            "mekanism:crystallizing",
            "Chemical Crystallizer",
            15,
            "mekanism:tile.machine.chemical_crystallizer",
            CRYSTALLIZER_SOUND_TICKS,
        )
    },
    Machine {
        ticks: 100,
        output: None,
        tanks: Some(&LIQUIFIER_TANKS),
        slot_pos: &LIQUIFIER_SLOT_POS,
        tail: &LIQUIFIER_TAIL,
        progress_bar: [64.0, 40.0, 48.0, 8.0],
        ..electric(
            "mekanism:nutritional_liquifier",
            "mekanism:liquification",
            "Nutritional Liquifier",
            8,
            "mekanism:tile.machine.nutritional_liquifier",
            LIQUIFIER_SOUND_TICKS,
        )
    },
    Machine {
        ticks: 100,
        output: None,
        tanks: Some(&EXTRACTOR_TANKS),
        slot_pos: &LIQUIFIER_SLOT_POS,
        tail: &OXIDIZER_TAIL,
        progress_bar: [64.0, 40.0, 48.0, 8.0],
        ..electric(
            "mekanism:pigment_extractor",
            "mekanism:pigment_extracting",
            "Pigment Extractor",
            5,
            "mekanism:tile.machine.pigment_extractor",
            EXTRACTOR_SOUND_TICKS,
        )
    },
    // Mixes every tick like the Chemical Infuser; no progress bar.
    Machine {
        ticks: 1,
        input: None,
        output: None,
        op: Op::Infuse,
        tanks: Some(&MIXER_TANKS),
        hidden: 1,
        slot_pos: &[],
        tail: &INFUSER_TAIL,
        progress_bar: [0.0; 4],
        ..electric(
            "mekanism:pigment_mixer",
            "mekanism:pigment_mixing",
            "Pigment Mixer",
            5,
            "mekanism:tile.machine.pigment_mixer",
            MIXER_SOUND_TICKS,
        )
    },
    Machine {
        tanks: Some(&PAINTING_TANKS),
        slot_pos: &PAINTING_SLOT_POS,
        tail: &PAINTING_TAIL,
        progress_bar: [70.0, 40.0, 32.0, 8.0],
        ..electric(
            "mekanism:painting_machine",
            "mekanism:painting",
            "Painting Machine",
            5,
            "mekanism:tile.machine.painting_machine",
            PAINTING_SOUND_TICKS,
        )
    },
    Machine {
        ticks: 100,
        output: Some(1),
        op: Op::React,
        tanks: Some(&PRC_TANKS),
        slot_pos: &PRC_SLOT_POS,
        energy_gauge: [163.0, 21.0, 6.0, 54.0],
        progress_bar: [77.0, 43.0, 28.0, 8.0],
        storage: PRC_STORAGE,
        ..electric(
            "mekanism:pressurized_reaction_chamber",
            "mekanism:reaction",
            "Pressurized Reaction Chamber",
            PRC_USAGE,
            "mekanism:tile.machine.pressurized_reaction_chamber",
            PRC_SOUND_TICKS,
        )
    },
    Machine {
        ticks: 1,
        input: None,
        output: None,
        op: Op::Transmute,
        tanks: Some(&CHEMICAL_TANKS),
        hidden: 1,
        slot_pos: &[],
        tail: &CENTRIFUGE_TAIL,
        energy_gauge: [164.0, 16.0, 6.0, 54.0],
        progress_bar: [64.0, 43.0, 48.0, 8.0],
        ..electric(
            "mekanism:isotopic_centrifuge",
            "mekanism:centrifuging",
            "Isotopic Centrifuge",
            8,
            "mekanism:tile.machine.isotopic_centrifuge",
            CENTRIFUGE_SOUND_TICKS,
        )
    },
    // No energy and no sound; the progress bar shows the sun's share of its best rate.
    Machine {
        ticks: 1,
        input: None,
        output: None,
        op: Op::Activate,
        tanks: Some(&CHEMICAL_TANKS),
        tail: &ACTIVATOR_TAIL,
        hidden: 1,
        slot_pos: &[],
        energy_gauge: [0.0; 4],
        progress_bar: [64.0, 43.0, 48.0, 8.0],
        sound: "",
        sound_ticks: 0,
        ..electric("mekanism:solar_neutron_activator", "mekanism:activating", "Solar Neutron Activator", 0, "", 0)
    },
    Machine {
        ticks: NUCLEOSYNTHESIZER_TICKS,
        op: Op::Nucleosynthesize,
        tanks: Some(&NUCLEOSYNTHESIZER_TANKS),
        slot_pos: &NUCLEOSYNTHESIZER_SLOT_POS,
        progress_bar: [76.0, 40.0, 32.0, 8.0],
        ..electric(
            "mekanism:antiprotonic_nucleosynthesizer",
            "mekanism:nucleosynthesizing",
            "Antiprotonic Nucleosynthesizer",
            NUCLEOSYNTHESIZER_USAGE,
            "mekanism:tile.machine.antiprotonic_nucleosynthesizer",
            NUCLEOSYNTHESIZER_SOUND_TICKS,
        )
    },
];

const PRC_SOUND_TICKS: i32 = 49;
/// `tile/antiprotonic_nucleosynthesizer.ogg` (231,068 samples at 44.1 kHz) in ticks, rounded up.
const NUCLEOSYNTHESIZER_SOUND_TICKS: i32 = 105;
const CENTRIFUGE_SOUND_TICKS: i32 = 110;

const OXIDIZER_SOUND_TICKS: i32 = 44;
const CHEMICAL_INFUSER_SOUND_TICKS: i32 = 41;
const SEPARATOR_SOUND_TICKS: i32 = 40;
const ROTARY_SOUND_TICKS: i32 = 71;
const DISSOLUTION_SOUND_TICKS: i32 = 25;
const WASHER_SOUND_TICKS: i32 = 81;
const CRYSTALLIZER_SOUND_TICKS: i32 = 51;
const LIQUIFIER_SOUND_TICKS: i32 = 51;
const EXTRACTOR_SOUND_TICKS: i32 = 127;
const MIXER_SOUND_TICKS: i32 = 83;
const PAINTING_SOUND_TICKS: i32 = 40;
/// Clip lengths of `tile/compressor.ogg`, `tile/combiner.ogg` and
/// `tile/precision_sawmill.ogg`, `tile/purification_chamber.ogg` and
/// `tile/chemical_injection_chamber.ogg` in ticks, rounded up.
const COMPRESSOR_SOUND_TICKS: i32 = 57;
const COMBINER_SOUND_TICKS: i32 = 57;
const SAWMILL_SOUND_TICKS: i32 = 34;
const PURIFICATION_SOUND_TICKS: i32 = 72;
const INJECTION_SOUND_TICKS: i32 = 40;

pub fn find(block: &str) -> Option<&'static Machine> {
    MACHINES.iter().find(|m| m.block == block)
}

pub const TICKS: i32 = 200;

/// The Energized Smelter's recipe type; the furnace recipes (`recipe::FURNACE`) are read with it.
pub const SMELTING: &str = "mekanism:smelting";

/// One tick of an operation that can run: spend `usage` and advance, or stall
/// without energy. Returns true when the operation completes this tick, and
/// then progress starts over.
pub fn step(usage: i32, ticks: i32, energy: &mut i32, progress: &mut i32) -> bool {
    if *energy < usage {
        return false;
    }
    *energy -= usage;
    *progress += 1;
    if *progress >= ticks {
        *progress = 0;
        return true;
    }
    false
}

/// A number in [0, 1), as Mekanism's `RandomSource.nextDouble` for the
/// sawmill's secondary output (splitmix64 over a shared counter).
pub fn random() -> f64 {
    static STATE: AtomicU64 = AtomicU64::new(0x853C_49E6_748F_EA9B);
    let mut z = STATE.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// Menu data slots (each a 16-bit wire entry; every value fits one). A machine
/// with a chemical buffer sends two more (amount, type); a machine with fluid
/// tanks sends two per tank (amount, `chemicals::index` + 1, 0 while empty),
/// from `DATA_BUFFER` on, as it has no buffer; the Rotary Condensentrator's
/// mode (0 chemical to fluid, 1 fluid to chemical) follows the tanks.
pub const DATA_ENERGY: usize = 0;
pub const DATA_PROGRESS: usize = 1;
pub const DATA_FACING: usize = 2;
pub const DATA_ACTIVE: usize = 3;
pub const DATA_BUFFER: usize = 4;
/// `Buffer::types` index + 1; 0 while the buffer is empty.
pub const DATA_BUFFER_TYPE: usize = 5;

/// Where the Rotary Condensentrator's mode is in the menu data.
pub const fn data_mode(t: &FluidTanks) -> usize {
    DATA_BUFFER + 2 * t.count()
}

/// Where the Solar Neutron Activator's production rate is, then its best rate, both in hundredths
/// of a mB/t.
pub const fn data_extra(t: &FluidTanks) -> usize {
    data_mode(t)
}

/// The sun's share of the Activator's best rate, from the two menu values, in [0, 1].
pub fn sun_share(rate: i32, peak: i32) -> f32 {
    if peak > 0 { (rate as f32 / peak as f32).clamp(0.0, 1.0) } else { 0.0 }
}

pub fn menu_data(energy: i32, progress: i32, facing: usize, active: bool, tank: Option<Tank>, fluids: &[Fluid]) -> Vec<i32> {
    let mut data = vec![energy, progress, facing as i32, active as i32];
    if let Some(tank) = tank {
        data.extend([tank.amount, if tank.amount > 0 { tank.kind as i32 + 1 } else { 0 }]);
    }
    for f in fluids {
        let kind = f.id.as_deref().and_then(chemicals::index).map_or(0, |i| i as i32 + 1);
        data.extend([f.amount, kind]);
    }
    data
}

/// The name and colour shown for a fluid tank's menu data (type 0 is empty).
pub fn fluid_look(kind: i32) -> (&'static str, u32) {
    (kind as usize).checked_sub(1).and_then(chemicals::entry).unwrap_or(("Empty", 0))
}

/// The Rotary Condensentrator's mode as its button says it (`true` is fluid to chemical).
pub fn rotary_mode_name(fluid_to_chemical: bool) -> &'static str {
    if fluid_to_chemical { "Fluid -> Chemical" } else { "Chemical -> Fluid" }
}

pub const WIDTH: f32 = 176.0;
pub const HEIGHT: f32 = 166.0;
pub const INVENTORY_Y: f32 = 84.0;

pub fn inside(rect: [f32; 4], at: [f32; 2]) -> bool {
    let [x, y, w, h] = rect;
    at[0] >= x && at[0] < x + w && at[1] >= y && at[1] < y + h
}

/// Tooltip lines for the gauge, bar or button under `at`, from the menu data.
pub fn tooltip(base: &Machine, data: &[i32], at: [f32; 2]) -> Vec<String> {
    let d = |i: usize| data.get(i).copied().unwrap_or(0);
    let installed = base.installed_from_data(data);
    let machine = &base.upgraded(&installed);
    if !machine.solar() {
        if inside(REDSTONE_BUTTON, at) {
            return vec![format!("Redstone control: {}", upgrade::Redstone::from_index(d(machine.data_redstone())).label())];
        }
        for kind in upgrade::KINDS.into_iter().filter(|k| base.supports(*k)) {
            if inside(uninstall_button(kind), at) {
                return vec![
                    format!("{}: {} / {} installed", kind.label(), installed[kind.index()], kind.max()),
                    "Click to take one out.".to_owned(),
                ];
            }
        }
    }
    if inside(machine.energy_gauge, at) {
        return vec![
            format!("Energy: {} / {} FE", d(DATA_ENERGY), machine.capacity()),
            format!("Usage: {} FE/t", machine.usage),
        ];
    }
    if inside(machine.progress_bar, at) {
        if let Some(t) = machine.tanks.filter(|_| machine.solar()) {
            let (rate, peak) = (d(data_extra(t)), d(data_extra(t) + 1));
            return vec![
                format!("Production: {:.2} mB/t", rate as f32 / 100.0),
                format!("Peak: {:.2} mB/t", peak as f32 / 100.0),
            ];
        }
        return vec![format!("Progress: {}%", d(DATA_PROGRESS) * 100 / base.ticks)];
    }
    if let Some(t) = machine.tanks {
        if let Op::Rotate(button) = machine.op {
            if inside(button, at) {
                return vec![rotary_mode_name(d(data_mode(t)) != 0).to_owned()];
            }
        }
        let hit = t.gauges().position(|g| inside(g, at));
        return hit.map_or_else(Vec::new, |i| {
            let (name, _) = fluid_look(d(DATA_BUFFER + 2 * i + 1));
            vec![format!("{name}: {} / {} mB", d(DATA_BUFFER + 2 * i), t.tanks[i].max)]
        });
    }
    let Some(b) = machine.buffer else { return Vec::new() };
    if inside(b.gauge, at) {
        let kind = d(DATA_BUFFER_TYPE);
        let name = kind.checked_sub(1).and_then(|k| b.types.get(k as usize)).map_or("Empty", |t| t.1);
        return vec![format!("{name}: {} / {} mB", d(DATA_BUFFER), b.max)];
    }
    if b.dump.is_some_and(|r| inside(r, at)) {
        return vec![infuser::DUMP_TOOLTIP.to_owned()];
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(block: &str) -> &'static Machine {
        find(block).unwrap()
    }

    #[test]
    fn values_match_mekanism() {
        let usage = |b: &str| {
            let m = machine(b);
            (m.usage, m.capacity())
        };
        assert_eq!(usage("mekanism:enrichment_chamber"), (5, 20));
        assert_eq!(usage("mekanism:crusher"), (8, 32));
        assert_eq!(usage("mekanism:metallurgic_infuser"), (5, 20));
        assert_eq!(usage("mekanism:osmium_compressor"), (15, 60));
        assert_eq!(usage("mekanism:combiner"), (5, 20));
        assert_eq!(usage("mekanism:precision_sawmill"), (5, 20));
        assert_eq!(usage("mekanism:purification_chamber"), (10, 40));
        assert_eq!(usage("mekanism:chemical_injection_chamber"), (15, 60));
        assert_eq!(machine("mekanism:purification_chamber").buffer.unwrap().max, 210);
        assert_eq!(machine("mekanism:chemical_injection_chamber").buffer.unwrap().max, 210);
        assert_eq!(machine("mekanism:osmium_compressor").buffer.unwrap().max, 210);
        assert!(find("mekanism:basic_energy_cube").is_none());
    }

    /// Slot indices are saved with the block entity: they must not move.
    #[test]
    fn slots_keep_their_saved_order() {
        let slots = |b: &str| {
            let m = machine(b);
            (m.input, m.output, m.extra, m.secondary, m.buffer.map(|b| b.slot), m.slots())
        };
        assert_eq!(slots("mekanism:crusher"), (Some(0), Some(1), None, None, None, 2));
        assert_eq!(slots("mekanism:metallurgic_infuser"), (Some(1), Some(2), None, None, Some(0), 3));
        assert_eq!(slots("mekanism:osmium_compressor"), (Some(0), Some(2), None, None, Some(1), 3));
        assert_eq!(slots("mekanism:combiner"), (Some(0), Some(2), Some(1), None, None, 3));
        assert_eq!(slots("mekanism:precision_sawmill"), (Some(0), Some(1), None, Some(2), None, 3));
        assert_eq!(slots("mekanism:purification_chamber"), (Some(0), Some(2), None, None, Some(1), 3));
        assert_eq!(slots("mekanism:chemical_injection_chamber"), (Some(0), Some(2), None, None, Some(1), 3));
        assert_eq!(slots("mekanism:chemical_oxidizer"), (Some(0), None, None, None, None, 1));
        assert_eq!(slots("mekanism:chemical_infuser"), (None, None, None, None, None, 1));
        assert_eq!(slots("mekanism:electrolytic_separator"), (None, None, None, None, None, 1));
        assert_eq!(slots("mekanism:rotary_condensentrator"), (None, None, None, None, None, 1));
        assert_eq!(slots("mekanism:chemical_dissolution_chamber"), (Some(0), None, None, None, None, 1));
        assert_eq!(slots("mekanism:chemical_washer"), (None, None, None, None, None, 1));
        assert_eq!(slots("mekanism:chemical_crystallizer"), (None, Some(0), None, None, None, 1));
        assert_eq!(slots("mekanism:nutritional_liquifier"), (Some(0), None, None, None, None, 1));
        assert_eq!(slots("mekanism:pigment_extractor"), (Some(0), None, None, None, None, 1));
        assert_eq!(slots("mekanism:pigment_mixer"), (None, None, None, None, None, 1));
        assert_eq!(slots("mekanism:painting_machine"), (Some(0), Some(1), None, None, None, 2));
        assert_eq!(slots("mekanism:pressurized_reaction_chamber"), (Some(0), Some(1), None, None, None, 2));
        assert_eq!(slots("mekanism:isotopic_centrifuge"), (None, None, None, None, None, 1));
        assert_eq!(slots("mekanism:solar_neutron_activator"), (None, None, None, None, None, 1));
    }

    #[test]
    fn every_machine_is_well_formed() {
        for m in &MACHINES {
            // The Solar Neutron Activator has neither energy nor sound.
            assert!(m.solar() || (m.usage > 0 && m.sound_ticks > 0), "{}", m.block);
            let mut used: Vec<usize> = m.input.into_iter().chain(m.output).chain(m.extra).chain(m.secondary).collect();
            used.extend(m.buffer.map(|b| b.slot));
            let n = used.len();
            used.sort();
            used.dedup();
            assert_eq!(used.len(), n, "{}: a slot used twice", m.block);
            assert!(used.iter().all(|&s| s < m.slots()), "{}", m.block);
            assert!(m.slots() >= 1 && m.slot_pos.len() <= m.slots(), "{}: Horizon needs a slot", m.block);
            assert_eq!(MACHINES.iter().filter(|o| o.block == m.block).count(), 1, "{}", m.block);
        }
    }

    #[test]
    fn operation_takes_200_ticks_at_usage() {
        let (mut energy, mut progress) = (i32::MAX, 0);
        let start = energy;
        let done = (1..=TICKS).filter(|_| step(8, TICKS, &mut energy, &mut progress)).count();
        assert_eq!(done, 1);
        assert_eq!(progress, 0);
        assert_eq!(start - energy, TICKS * 8);
    }

    #[test]
    fn no_energy_stalls_without_losing_progress() {
        let (mut energy, mut progress) = (4, 7);
        assert!(!step(5, TICKS, &mut energy, &mut progress));
        assert_eq!((energy, progress), (4, 7));
    }

    #[test]
    fn tank_takes_one_type_up_to_its_max() {
        let mut t = Tank::default();
        assert!(t.fits(0, 1_000, 1_000));
        assert!(!t.fits(0, 1_001, 1_000));
        t.add(0, 990, 1_000);
        assert!(t.fits(0, 10, 1_000));
        assert!(!t.fits(0, 20, 1_000));
        assert!(!t.fits(1, 10, 1_000), "other type while not empty");
        assert!(!t.takes(1) && t.takes(0));
        t.take(990);
        assert!(t.fits(1, 10, 1_000), "empty tank takes any type");
        assert!(!t.fits(1, 0, 1_000));
    }

    #[test]
    fn tank_has_needs_type_and_amount() {
        let mut t = Tank::default();
        assert!(!t.has(0, 0), "empty tank has nothing");
        t.add(2, 20, 1_000);
        assert!(t.has(2, 20));
        assert!(!t.has(2, 21));
        assert!(!t.has(0, 10));
    }

    /// One osmium ingot (200 mB) fits the compressor's 210 mB tank, a second
    /// only once it ran low; a block (1800 mB) never.
    #[test]
    fn compressor_tank_takes_an_ingot_at_a_time() {
        let mut t = Tank::default();
        assert!(!t.fits(0, 1_800, OSMIUM_TANK.max));
        t.add(0, 200, OSMIUM_TANK.max);
        assert!(!t.fits(0, 200, OSMIUM_TANK.max));
        t.take(195);
        assert!(t.fits(0, 200, OSMIUM_TANK.max));
        assert_eq!(OSMIUM_TANK.type_index("mekanism:osmium"), Some(0));
        assert_eq!(OSMIUM_TANK.type_index("mekanism:carbon"), None);
    }

    /// Buffer types are saved as index + 1: their order must not move.
    #[test]
    fn buffer_types_keep_their_saved_order() {
        assert_eq!(OXYGEN_TANK.type_index("mekanism:oxygen"), Some(0));
        assert_eq!(INJECTION_TANK.type_index("mekanism:oxygen"), Some(0));
        assert_eq!(INJECTION_TANK.type_index("mekanism:hydrogen_chloride"), Some(1));
        assert_eq!(INJECTION_TANK.type_index("mekanism:water_vapor"), Some(2));
        assert_eq!(OXYGEN_TANK.type_index("mekanism:hydrogen_chloride"), None);
    }

    /// Flint (10 mB) fills the 210 mB tank 21 times; a tank holding another
    /// chemical takes none until it is empty.
    #[test]
    fn injection_tank_holds_one_chemical() {
        let mut t = Tank::default();
        for _ in 0..21 {
            assert!(t.fits(0, 10, INJECTION_TANK.max));
            t.add(0, 10, INJECTION_TANK.max);
        }
        assert!(!t.fits(0, 10, INJECTION_TANK.max));
        t.take(210);
        t.add(1, 2, INJECTION_TANK.max);
        assert!(!t.fits(0, 10, INJECTION_TANK.max));
    }

    #[test]
    fn random_stays_in_unit_range() {
        let rolls: Vec<f64> = (0..1_000).map(|_| random()).collect();
        assert!(rolls.iter().all(|r| (0.0..1.0).contains(r)));
        let low = rolls.iter().filter(|&&r| r < 0.5).count();
        assert!((350..650).contains(&low), "{low} of 1000 below 0.5");
    }

    #[test]
    fn menu_data_fits_16_bits() {
        let d = menu_data(32, TICKS - 1, 5, true, None, &[]);
        assert_eq!(d.len(), 4);
        assert!(d.iter().all(|v| (0..=0xFFFF).contains(v)));
        let full = Tank { kind: 7, amount: infuser::BUFFER.max };
        let d = menu_data(20, TICKS - 1, 5, true, Some(full), &[]);
        assert!(d.iter().all(|v| (0..=0xFFFF).contains(v)));
        assert_eq!((d[DATA_BUFFER], d[DATA_BUFFER_TYPE]), (1_000, 8));
        let empty = Tank { kind: 3, amount: 0 };
        assert_eq!(menu_data(0, 0, 2, false, Some(empty), &[])[DATA_BUFFER_TYPE], 0);
    }

    #[test]
    fn tooltips_name_what_is_hovered() {
        let m = machine("mekanism:crusher");
        let data = menu_data(16, 100, 2, true, None, &[]);
        assert_eq!(tooltip(m, &data, [165.0, 40.0]), vec!["Energy: 16 / 32 FE", "Usage: 8 FE/t"]);
        assert_eq!(tooltip(m, &data, [90.0, 40.0]), vec!["Progress: 50%"]);
        assert!(tooltip(m, &data, [10.0, 10.0]).is_empty());
    }

    #[test]
    fn infuser_tooltips_name_what_is_hovered() {
        let m = machine("mekanism:metallurgic_infuser");
        let data = menu_data(15, 100, 2, true, Some(Tank { kind: 0, amount: 260 }), &[]);
        assert_eq!(tooltip(m, &data, [8.0, 40.0]), vec!["Carbon: 260 / 1000 mB"]);
        assert_eq!(tooltip(m, &data, [165.0, 40.0])[0], "Energy: 15 / 20 FE");
        assert_eq!(tooltip(m, &data, [80.0, 48.0]), vec!["Progress: 50%"]);
        assert_eq!(tooltip(m, &data, [20.0, 60.0]), vec!["Dump infuse buffer"]);
        assert!(tooltip(m, &data, [90.0, 10.0]).is_empty());
        assert_eq!(tooltip(m, &[], [8.0, 40.0]), vec!["Empty: 0 / 1000 mB"]);
    }

    #[test]
    fn injection_tooltip_names_the_chemical() {
        let m = machine("mekanism:chemical_injection_chamber");
        let data = menu_data(30, 0, 2, true, Some(Tank { kind: 1, amount: 8 }), &[]);
        assert_eq!(tooltip(m, &data, [70.0, 40.0]), vec!["Hydrogen Chloride: 8 / 210 mB"]);
    }

    #[test]
    fn compressor_tooltip_shows_osmium() {
        let m = machine("mekanism:osmium_compressor");
        let data = menu_data(60, 0, 2, false, Some(Tank { kind: 0, amount: 200 }), &[]);
        assert_eq!(tooltip(m, &data, [70.0, 40.0]), vec!["Osmium: 200 / 210 mB"]);
        assert_eq!(tooltip(m, &data, [165.0, 40.0])[0], "Energy: 60 / 60 FE");
    }

    fn fluid(id: &str, amount: i32) -> Fluid {
        Fluid { id: Some(chemicals::chemical(id)), amount }
    }

    #[test]
    fn oxidizer_and_infuser_values_match_mekanism() {
        let ox = machine("mekanism:chemical_oxidizer");
        assert_eq!((ox.usage, ox.capacity(), ox.ticks), (15, 60, 100));
        assert_eq!(ox.tanks.unwrap().tanks[0].max, 10_000);
        assert_eq!(ox.op, Op::Item);
        let inf = machine("mekanism:chemical_infuser");
        assert_eq!((inf.usage, inf.capacity(), inf.ticks), (15, 60, 1));
        assert_eq!(inf.tanks.unwrap().count(), 3);
        assert_eq!(inf.tanks.unwrap().outputs, &[2]);
        assert_eq!(inf.op, Op::Infuse);
        assert!(inf.outputs().is_empty(), "no item output");
    }

    /// Hydrogen and chlorine make hydrogen chloride one to one, whichever tank holds which.
    #[test]
    fn infusing_works_either_way_round() {
        let (h, cl, hcl) = (
            chemicals::chemical("hydrogen"),
            chemicals::chemical("chlorine"),
            chemicals::chemical("hydrogen_chloride"),
        );
        for (a, b) in [(fluid("hydrogen", 5), fluid("chlorine", 5)), (fluid("chlorine", 5), fluid("hydrogen", 5))] {
            let mut tanks = vec![a, b, Fluid::default()];
            assert!(infuse(&mut tanks, 10_000, (&h, 1), (&cl, 1), (&hcl, 1)));
            assert_eq!((tanks[0].amount, tanks[1].amount, tanks[2].amount), (4, 4, 1));
            assert_eq!(tanks[2].id.as_deref(), Some(hcl.as_str()));
        }
    }

    /// Sulfur trioxide takes 1 oxygen and 2 sulfur dioxide for 2 of its own.
    #[test]
    fn infusing_uses_the_recipe_amounts_and_empties_a_tank() {
        let (o, so2, so3) = (
            chemicals::chemical("oxygen"),
            chemicals::chemical("sulfur_dioxide"),
            chemicals::chemical("sulfur_trioxide"),
        );
        let mut tanks = vec![fluid("oxygen", 1), fluid("sulfur_dioxide", 3), Fluid::default()];
        assert!(infuse(&mut tanks, 10_000, (&o, 1), (&so2, 2), (&so3, 2)));
        assert_eq!(tanks[0], Fluid::default(), "an emptied tank forgets its chemical");
        assert_eq!(tanks[1].amount, 1);
        assert_eq!(tanks[2].amount, 2);
        assert!(!infuse(&mut tanks, 10_000, (&o, 1), (&so2, 2), (&so3, 2)), "oxygen is out");
    }

    #[test]
    fn infusing_waits_for_inputs_and_output_room() {
        let (h, cl, hcl) = (
            chemicals::chemical("hydrogen"),
            chemicals::chemical("chlorine"),
            chemicals::chemical("hydrogen_chloride"),
        );
        let run = |tanks: &mut Vec<Fluid>| infuse(tanks, 10_000, (&h, 1), (&cl, 1), (&hcl, 1));
        let mut missing = vec![fluid("hydrogen", 5), Fluid::default(), Fluid::default()];
        assert!(!run(&mut missing));
        assert_eq!(missing[0].amount, 5, "nothing taken");
        let mut full = vec![fluid("hydrogen", 5), fluid("chlorine", 5), fluid("hydrogen_chloride", 10_000)];
        assert!(!run(&mut full));
        assert_eq!((full[0].amount, full[1].amount), (5, 5));
        let mut other = vec![fluid("hydrogen", 5), fluid("chlorine", 5), fluid("oxygen", 1)];
        assert!(!run(&mut other), "output holds another chemical");
        let mut two_same = vec![fluid("hydrogen", 5), fluid("hydrogen", 5), Fluid::default()];
        assert!(!run(&mut two_same));
    }

    #[test]
    fn fluid_tracks_one_chemical() {
        let mut f = Fluid::default();
        assert!(f.fits("a", 10, 10) && !f.fits("a", 11, 10) && !f.fits("a", 0, 10));
        f.add("a", 6);
        assert!(f.fits("a", 4, 10) && !f.fits("b", 1, 10));
        assert!(f.has("a", 6) && !f.has("a", 7) && !f.has("b", 1));
        f.take(100);
        assert_eq!(f, Fluid::default());
    }

    #[test]
    fn fluid_tank_menu_data_and_tooltips() {
        let m = machine("mekanism:chemical_infuser");
        let tanks = [fluid("hydrogen", 9_000), Fluid::default(), fluid("hydrogen_chloride", 1_234)];
        let data = menu_data(45, 0, 2, true, None, &tanks);
        assert_eq!(data.len(), 4 + 6);
        assert!(data.iter().all(|v| (0..=0xFFFF).contains(v)));
        assert_eq!(tooltip(m, &data, [30.0, 40.0]), vec!["Hydrogen: 9000 / 10000 mB"]);
        assert_eq!(tooltip(m, &data, [140.0, 40.0]), vec!["Empty: 0 / 10000 mB"]);
        assert_eq!(tooltip(m, &data, [85.0, 40.0]), vec!["Hydrogen Chloride: 1234 / 10000 mB"]);
        assert_eq!(tooltip(m, &data, [165.0, 40.0])[0], "Energy: 45 / 60 FE");
        assert!(tooltip(m, &data, [60.0, 40.0]).is_empty(), "no progress bar");
        let ox = machine("mekanism:chemical_oxidizer");
        let data = menu_data(60, 50, 2, true, None, &[fluid("sulfur_dioxide", 300)]);
        assert_eq!(tooltip(ox, &data, [140.0, 40.0]), vec!["Sulfur Dioxide: 300 / 10000 mB"]);
        assert_eq!(tooltip(ox, &data, [80.0, 44.0]), vec!["Progress: 50%"]);
    }

    #[test]
    fn separator_and_rotary_values_match_mekanism() {
        let sep = machine("mekanism:electrolytic_separator");
        assert_eq!((sep.usage, sep.capacity(), sep.ticks, sep.op), (4, 16, 1, Op::Separate));
        let caps: Vec<i32> = sep.tanks.unwrap().tanks.iter().map(|t| t.max).collect();
        assert_eq!(caps, [24_000, 2_400, 2_400]);
        assert_eq!((sep.tanks.unwrap().inputs, sep.tanks.unwrap().outputs), (&[0][..], &[1, 2][..]));
        let rot = machine("mekanism:rotary_condensentrator");
        assert_eq!((rot.usage, rot.capacity(), rot.ticks), (2, 8, 1));
        assert!(matches!(rot.op, Op::Rotate(_)));
        assert!(rot.tanks.unwrap().tanks.iter().all(|t| t.max == 10_000));
        assert!(sep.tank_op() && rot.tank_op() && !machine("mekanism:crusher").tank_op());
    }

    /// Water makes 2 hydrogen and 1 oxygen for 2 of itself, into the left and right tanks.
    #[test]
    fn separating_splits_one_fluid_into_two_chemicals() {
        let (h, o) = (chemicals::chemical("hydrogen"), chemicals::chemical("oxygen"));
        let mut tanks = vec![Fluid { id: Some(chemicals::WATER.into()), amount: 3 }, Fluid::default(), Fluid::default()];
        let run = |t: &mut Vec<Fluid>| {
            convert(t, &SEPARATOR_TANKS, (SEPARATOR_INPUT, chemicals::WATER, 2), &[(SEPARATOR_LEFT, &h, 2), (SEPARATOR_RIGHT, &o, 1)])
        };
        assert!(run(&mut tanks));
        assert_eq!((tanks[0].amount, tanks[1].amount, tanks[2].amount), (1, 2, 1));
        assert_eq!(tanks[1].id.as_deref(), Some(h.as_str()));
        assert!(!run(&mut tanks), "one water left, the recipe needs two");
        assert_eq!((tanks[0].amount, tanks[1].amount), (1, 2), "nothing taken");
    }

    /// One full output tank stops the whole operation; nothing is taken.
    #[test]
    fn separating_waits_while_an_output_is_full() {
        let (h, o) = (chemicals::chemical("hydrogen"), chemicals::chemical("oxygen"));
        let mut tanks = vec![
            Fluid { id: Some(chemicals::WATER.into()), amount: 100 },
            Fluid { id: Some(h.clone()), amount: 2_399 },
            Fluid::default(),
        ];
        let go = |t: &mut Vec<Fluid>| {
            convert(t, &SEPARATOR_TANKS, (SEPARATOR_INPUT, chemicals::WATER, 2), &[(SEPARATOR_LEFT, &h, 2), (SEPARATOR_RIGHT, &o, 1)])
        };
        assert!(!go(&mut tanks), "2 more hydrogen would pass 2400");
        assert_eq!((tanks[0].amount, tanks[1].amount, tanks[2].amount), (100, 2_399, 0));
        tanks[1].take(2);
        assert!(go(&mut tanks));
    }

    #[test]
    fn rotary_runs_both_ways_by_tank() {
        let h = chemicals::chemical("hydrogen");
        let lh = "mekanism:hydrogen";
        let mut tanks = vec![Fluid { id: Some(h.clone()), amount: 5 }, Fluid::default()];
        assert!(convert(&mut tanks, &ROTARY_TANKS, (ROTARY_CHEMICAL, &h, 1), &[(ROTARY_FLUID, lh, 1)]));
        assert_eq!((tanks[0].amount, tanks[1].amount), (4, 1));
        assert!(convert(&mut tanks, &ROTARY_TANKS, (ROTARY_FLUID, lh, 1), &[(ROTARY_CHEMICAL, &h, 1)]));
        assert_eq!((tanks[0].amount, tanks[1].amount, tanks[1].id.clone()), (5, 0, None));
        assert!(!convert(&mut tanks, &ROTARY_TANKS, (ROTARY_FLUID, lh, 1), &[(ROTARY_CHEMICAL, &h, 1)]), "fluid tank is empty");
    }

    #[test]
    fn rotary_and_separator_tooltips() {
        let rot = machine("mekanism:rotary_condensentrator");
        let tanks = [fluid("hydrogen", 321), Fluid { id: Some(chemicals::WATER.into()), amount: 7_000 }];
        let mut data = menu_data(8, 0, 2, true, None, &tanks);
        data.push(1);
        assert_eq!(data.len(), data_mode(rot.tanks.unwrap()) + 1);
        assert_eq!(tooltip(rot, &data, [30.0, 40.0]), vec!["Hydrogen: 321 / 10000 mB"]);
        assert_eq!(tooltip(rot, &data, [140.0, 40.0]), vec!["Water: 7000 / 10000 mB"]);
        assert_eq!(tooltip(rot, &data, [60.0, 40.0]), vec!["Fluid -> Chemical"]);
        data[data_mode(rot.tanks.unwrap())] = 0;
        assert_eq!(tooltip(rot, &data, [60.0, 40.0]), vec!["Chemical -> Fluid"]);
        let sep = machine("mekanism:electrolytic_separator");
        let tanks = [Fluid::default(), fluid("hydrogen", 2_400), fluid("oxygen", 10)];
        let data = menu_data(16, 0, 2, true, None, &tanks);
        assert_eq!(tooltip(sep, &data, [80.0, 40.0]), vec!["Hydrogen: 2400 / 2400 mB"]);
        assert_eq!(tooltip(sep, &data, [120.0, 40.0]), vec!["Oxygen: 10 / 2400 mB"]);
        assert_eq!(tooltip(sep, &data, [30.0, 40.0]), vec!["Empty: 0 / 24000 mB"]);
    }

    #[test]
    fn ore_machines_match_mekanism() {
        let dis = machine("mekanism:chemical_dissolution_chamber");
        assert_eq!((dis.usage, dis.capacity(), dis.ticks, dis.op), (16, 64, 100, Op::Item));
        assert_eq!((dis.input, dis.output, dis.chemical_tank()), (Some(0), None, Some(0)));
        assert_eq!((dis.tanks.unwrap().inputs, dis.tanks.unwrap().outputs), (&[0][..], &[1][..]));
        let wash = machine("mekanism:chemical_washer");
        assert_eq!((wash.usage, wash.capacity(), wash.ticks, wash.op), (5, 20, 1, Op::Wash));
        assert_eq!((wash.tanks.unwrap().inputs, wash.tanks.unwrap().outputs), (&[0, 1][..], &[2][..]));
        assert!(wash.tank_op() && wash.chemical_tank().is_none());
        let cry = machine("mekanism:chemical_crystallizer");
        assert_eq!((cry.usage, cry.capacity(), cry.ticks, cry.op), (15, 60, 200, Op::Crystallize));
        assert_eq!((cry.input, cry.output, cry.tank_op()), (None, Some(0), false));
        assert!(cry.tanks.unwrap().tanks.iter().chain(wash.tanks.unwrap().tanks).chain(dis.tanks.unwrap().tanks).all(|t| t.max == 10_000));
        assert_eq!(machine("mekanism:chemical_oxidizer").chemical_tank(), None, "the oxidizer's tank is only an output");
    }

    /// Dirty slurry and 5 mB of water make clean slurry; nothing is taken while any input is short or the output full.
    #[test]
    fn washing_takes_water_and_slurry_for_clean_slurry() {
        let (dirty, clean) = (chemicals::chemical("dirty_copper"), chemicals::chemical("clean_copper"));
        let run = |t: &mut Vec<Fluid>| wash(t, &WASHER_TANKS, (chemicals::WATER, 5), (&dirty, 1), (&clean, 1));
        let mut tanks = vec![Fluid { id: Some(chemicals::WATER.into()), amount: 12 }, fluid("dirty_copper", 3), Fluid::default()];
        assert!(run(&mut tanks));
        assert_eq!((tanks[0].amount, tanks[1].amount, tanks[2].amount), (7, 2, 1));
        assert_eq!(tanks[2].id.as_deref(), Some(clean.as_str()));
        assert!(run(&mut tanks));
        assert!(!run(&mut tanks), "2 water left, the recipe needs 5");
        assert_eq!((tanks[0].amount, tanks[1].amount, tanks[2].amount), (2, 1, 2), "nothing taken");
        let mut full = vec![Fluid { id: Some(chemicals::WATER.into()), amount: 5 }, fluid("dirty_copper", 1), fluid("clean_copper", 10_000)];
        assert!(!run(&mut full), "output tank is full");
        let mut other = vec![Fluid { id: Some(chemicals::WATER.into()), amount: 5 }, fluid("dirty_gold", 1), Fluid::default()];
        assert!(!run(&mut other), "another slurry");
    }

    #[test]
    fn ore_machine_tooltips() {
        let dis = machine("mekanism:chemical_dissolution_chamber");
        let data = menu_data(64, 50, 2, true, None, &[fluid("sulfuric_acid", 40), fluid("dirty_iron", 1_000)]);
        assert_eq!(tooltip(dis, &data, [10.0, 40.0]), vec!["Sulfuric Acid: 40 / 10000 mB"]);
        assert_eq!(tooltip(dis, &data, [140.0, 40.0]), vec!["Dirty Iron Slurry: 1000 / 10000 mB"]);
        assert_eq!(tooltip(dis, &data, [70.0, 43.0]), vec!["Progress: 50%"]);
        let cry = machine("mekanism:chemical_crystallizer");
        let data = menu_data(60, 100, 2, true, None, &[fluid("clean_gold", 200)]);
        assert_eq!(tooltip(cry, &data, [35.0, 40.0]), vec!["Clean Gold Slurry: 200 / 10000 mB"]);
        assert_eq!(tooltip(cry, &data, [80.0, 43.0]), vec!["Progress: 50%"]);
    }

    #[test]
    fn nutrition_and_pigment_machines_match_mekanism() {
        let liq = machine("mekanism:nutritional_liquifier");
        assert_eq!((liq.usage, liq.capacity(), liq.ticks, liq.op), (8, 32, 100, Op::Item));
        assert_eq!((liq.input, liq.output, liq.chemical_tank()), (Some(0), None, None));
        assert_eq!(liq.tanks.unwrap().tanks[0].max, 10_000);
        assert_eq!((liq.tanks.unwrap().inputs, liq.tanks.unwrap().outputs), (&[][..], &[0][..]));
        let ext = machine("mekanism:pigment_extractor");
        assert_eq!((ext.usage, ext.capacity(), ext.ticks, ext.op), (5, 20, 100, Op::Item));
        assert_eq!(ext.tanks.unwrap().tanks[0].max, 20_000);
        assert_eq!((ext.input, ext.output), (Some(0), None));
        let mix = machine("mekanism:pigment_mixer");
        assert_eq!((mix.usage, mix.capacity(), mix.ticks, mix.op), (5, 20, 1, Op::Infuse));
        let caps: Vec<i32> = mix.tanks.unwrap().tanks.iter().map(|t| t.max).collect();
        assert_eq!(caps, [1_000, 1_000, 2_000]);
        assert_eq!((mix.tanks.unwrap().inputs, mix.tanks.unwrap().outputs), (&[0, 1][..], &[2][..]));
        let paint = machine("mekanism:painting_machine");
        assert_eq!((paint.usage, paint.capacity(), paint.ticks, paint.op), (5, 20, 200, Op::Item));
        assert_eq!((paint.input, paint.output, paint.chemical_tank()), (Some(0), Some(1), Some(0)));
        assert_eq!(paint.tanks.unwrap().tanks[0].max, 15_000);
        assert_eq!((paint.tanks.unwrap().inputs, paint.tanks.unwrap().outputs), (&[0][..], &[][..]));
        assert_eq!(paint.outputs(), vec![1]);
    }

    /// A pigment amount in a tank always fits the 16-bit menu data (the biggest tank is 20 buckets).
    #[test]
    fn pigment_tanks_fit_menu_data_when_full() {
        for (block, n) in [("mekanism:pigment_extractor", 1), ("mekanism:painting_machine", 1), ("mekanism:pigment_mixer", 3)] {
            let t = machine(block).tanks.unwrap();
            let full: Vec<Fluid> = t.tanks.iter().map(|k| fluid("red", k.max)).collect();
            assert_eq!(full.len(), n);
            let d = menu_data(machine(block).capacity(), 0, 5, true, None, &full);
            assert!(d.iter().all(|v| (0..=0xFFFF).contains(v)), "{block}");
        }
    }

    /// Red and yellow pigment make orange, 1 + 1 for 2, either way round, until the 2 bucket output is full.
    #[test]
    fn mixing_two_pigments_fills_the_output_then_waits() {
        let (red, yellow, orange) = (chemicals::chemical("red"), chemicals::chemical("yellow"), chemicals::chemical("orange"));
        let max = MIXER_TANKS.tanks[2].max;
        for (a, b) in [(fluid("red", 1_000), fluid("yellow", 1_000)), (fluid("yellow", 1_000), fluid("red", 1_000))] {
            let mut tanks = vec![a, b, Fluid::default()];
            let mut ticks = 0;
            while infuse(&mut tanks, max, (&red, 1), (&yellow, 1), (&orange, 2)) {
                ticks += 1;
            }
            assert_eq!(ticks, 1_000, "one operation per tick until the inputs run out");
            assert_eq!((tanks[0].amount, tanks[1].amount, tanks[2].amount), (0, 0, 2_000));
        }
        let mut full = vec![fluid("red", 10), fluid("yellow", 10), fluid("orange", 1_999)];
        assert!(!infuse(&mut full, max, (&red, 1), (&yellow, 1), (&orange, 2)), "2 more would pass 2000");
        assert_eq!((full[0].amount, full[1].amount, full[2].amount), (10, 10, 1_999), "nothing taken");
    }

    /// The Extractor's output tank takes a dye's 256 mB 78 times, never a partial one, and one pigment at a time.
    #[test]
    fn extractor_output_tank_stops_when_full_or_another_pigment() {
        let max = EXTRACTOR_TANKS.tanks[0].max;
        let mut t = Fluid::default();
        let red = chemicals::chemical("red");
        let mut n = 0;
        while t.fits(&red, 256, max) {
            t.add(&red, 256);
            n += 1;
        }
        assert_eq!((n, t.amount), (78, 19_968));
        assert!(!t.fits(&chemicals::chemical("blue"), 256, max));
        t.take(19_968);
        assert!(t.fits(&chemicals::chemical("blue"), 256, max), "an emptied tank takes any pigment");
    }

    /// The Liquifier's tank is a fluid: paste is the fluid id, a food of 8 points makes 400 mB, 25 foods fill it.
    #[test]
    fn liquifier_paste_tank_holds_whole_foods() {
        let max = LIQUIFIER_TANKS.tanks[0].max;
        let paste = chemicals::from_recipe("mekanism:nutritional_paste").unwrap();
        assert!(!chemicals::is_chemical(&paste));
        let mut t = Fluid::default();
        let mut foods = 0;
        while t.fits(&paste, 400, max) {
            t.add(&paste, 400);
            foods += 1;
        }
        assert_eq!((foods, t.amount), (25, 10_000));
        assert!(!t.fits(&paste, 50, max), "full");
        t.take(400);
        assert!(t.fits(&paste, 400, max));
    }

    #[test]
    fn pigment_tooltips() {
        let mix = machine("mekanism:pigment_mixer");
        let data = menu_data(20, 0, 2, true, None, &[fluid("red", 1_000), fluid("yellow", 400), fluid("orange", 1_500)]);
        assert_eq!(tooltip(mix, &data, [30.0, 40.0]), vec!["Red Pigment: 1000 / 1000 mB"]);
        assert_eq!(tooltip(mix, &data, [140.0, 40.0]), vec!["Yellow Pigment: 400 / 1000 mB"]);
        assert_eq!(tooltip(mix, &data, [85.0, 40.0]), vec!["Orange Pigment: 1500 / 2000 mB"]);
        let paint = machine("mekanism:painting_machine");
        let data = menu_data(20, 100, 2, true, None, &[fluid("blue", 15_000)]);
        assert_eq!(tooltip(paint, &data, [30.0, 40.0]), vec!["Blue Pigment: 15000 / 15000 mB"]);
        assert_eq!(tooltip(paint, &data, [80.0, 43.0]), vec!["Progress: 50%"]);
        let liq = machine("mekanism:nutritional_liquifier");
        let paste = Fluid { id: Some("mekanism:nutritional_paste".into()), amount: 400 };
        let data = menu_data(32, 0, 2, true, None, &[paste]);
        assert_eq!(tooltip(liq, &data, [140.0, 40.0]), vec!["Nutritional Paste: 400 / 10000 mB"]);
    }

    #[test]
    fn advanced_chemistry_machines_match_mekanism() {
        let prc = machine("mekanism:pressurized_reaction_chamber");
        assert_eq!((prc.usage, prc.op, prc.capacity(), prc.max_progress()), (2, Op::React, PRC_STORAGE, 65_535));
        let t = prc.tanks.unwrap();
        assert_eq!((t.inputs, t.outputs), (&[0, 1][..], &[2][..]));
        assert!(!prc.tank_op());
        let cen = machine("mekanism:isotopic_centrifuge");
        assert_eq!((cen.usage, cen.capacity(), cen.ticks, cen.op), (8, 32, 1, Op::Transmute));
        assert!(cen.tank_op() && !cen.solar());
        let sna = machine("mekanism:solar_neutron_activator");
        assert_eq!((sna.usage, sna.capacity(), sna.op, sna.sound), (0, 0, Op::Activate, ""));
        assert!(sna.solar() && sna.tank_op());
        for m in [prc, cen, sna] {
            assert!(m.tanks.unwrap().tanks.iter().all(|t| t.max == 10_000), "{}", m.block);
        }
    }

    fn water(amount: i32) -> Fluid {
        Fluid { id: Some(chemicals::WATER.to_owned()), amount }
    }

    /// Fluid and chemical go in, the chemical output fits whole or nothing runs; a recipe without
    /// a chemical output needs no room.
    #[test]
    fn reaction_takes_fluid_and_chemical_for_a_chemical() {
        let (hydrogen, ethene) = (chemicals::chemical("hydrogen"), chemicals::chemical("ethene"));
        let mut t = [water(10), fluid("hydrogen", 100), Fluid::default()];
        let args = ((chemicals::WATER, 10), (hydrogen.as_str(), 100), Some((ethene.as_str(), 300)));
        assert!(can_react(&t, &PRC_TANKS, args.0, args.1, args.2));
        assert!(react(&mut t, &PRC_TANKS, args.0, args.1, args.2));
        assert_eq!((t[0].amount, t[1].amount, t[2].amount), (0, 0, 300));
        assert_eq!((t[0].id.as_deref(), t[1].id.as_deref(), t[2].id.as_deref()), (None, None, Some(ethene.as_str())));

        let mut full = [water(10), fluid("hydrogen", 100), fluid("ethene", 9_800)];
        assert!(!react(&mut full, &PRC_TANKS, args.0, args.1, args.2), "no room");
        assert_eq!((full[0].amount, full[1].amount, full[2].amount), (10, 100, 9_800), "nothing taken");
        assert!(react(&mut full, &PRC_TANKS, args.0, args.1, None), "an item-only recipe needs no room");
        assert_eq!(full[2].amount, 9_800);

        let mut short = [water(9), fluid("hydrogen", 100), Fluid::default()];
        assert!(!react(&mut short, &PRC_TANKS, args.0, args.1, None), "water short");
        let mut other = [water(10), fluid("hydrogen", 100), fluid("oxygen", 10)];
        assert!(!react(&mut other, &PRC_TANKS, args.0, args.1, args.2), "another chemical in the output");
    }

    #[test]
    fn transmuting_is_limited_by_input_room_and_operations() {
        let (lithium, tritium) = (chemicals::chemical("lithium"), chemicals::chemical("tritium"));
        let run = |t: &mut [Fluid], ops| transmute(t, &CHEMICAL_TANKS, (&lithium, 1), (&tritium, 1), ops);
        let mut t = [fluid("lithium", 5), Fluid::default()];
        assert_eq!(run(&mut t, 3), 3);
        assert_eq!((t[0].amount, t[1].amount), (2, 3));
        assert_eq!(run(&mut t, 64), 2, "only the input there");
        assert_eq!((t[0].amount, t[0].id.is_none(), t[1].amount), (0, true, 5));
        assert_eq!(run(&mut t, 1), 0, "empty");
        let mut full = [fluid("lithium", 50), fluid("tritium", 9_990)];
        assert_eq!(run(&mut full, 64), 10, "room for 10");
        let mut wrong = [fluid("lithium", 50), fluid("hydrogen", 1)];
        assert_eq!(run(&mut wrong, 64), 0, "the output tank holds another chemical");
        let mut other = [fluid("hydrogen", 50), Fluid::default()];
        assert_eq!(run(&mut other, 64), 0, "another input");
        // Two in for three out.
        let mut two = [fluid("lithium", 5), Fluid::default()];
        assert_eq!(transmute(&mut two, &CHEMICAL_TANKS, (&lithium, 2), (&tritium, 3), 64), 2);
        assert_eq!((two[0].amount, two[1].amount), (1, 6));
    }

    #[test]
    fn activator_rate_follows_biome_and_sun() {
        assert_eq!(activation_rate(1.0, 1.0, true), (64.0, 64.0));
        assert_eq!(activation_rate(1.0, 0.5, true), (64.0, 32.0));
        assert_eq!(activation_rate(1.25, 1.0, true), (80.0, 80.0));
        assert_eq!(activation_rate(1.0, 1.0, false), (64.0, 0.0), "no sun");
        assert_eq!(activation_rate(1.0, -0.2, true).1, 0.0, "never below 0");
    }

    #[test]
    fn activator_schedule_is_a_slow_or_a_fast_rate() {
        assert_eq!(activation_schedule(0.0), (1, 0));
        assert_eq!(activation_schedule(-1.0), (1, 0));
        assert_eq!(activation_schedule(0.5), (2, 1));
        assert_eq!(activation_schedule(0.3), (4, 1));
        assert_eq!(activation_schedule(1.0), (1, 1));
        assert_eq!(activation_schedule(41.9), (1, 41));
        assert_eq!(activation_schedule(64.0), (1, 64));
    }

    #[test]
    fn advanced_chemistry_tooltips() {
        let sna = machine("mekanism:solar_neutron_activator");
        let mut data = menu_data(0, 0, 2, false, None, &[fluid("lithium", 40), Fluid::default()]);
        data.extend([4_150, 6_400]);
        assert_eq!(tooltip(sna, &data, [70.0, 46.0]), vec!["Production: 41.50 mB/t", "Peak: 64.00 mB/t"]);
        assert!(tooltip(sna, &data, [167.0, 40.0]).is_empty(), "no energy gauge");
        assert_eq!(sun_share(4_150, 6_400), 4_150.0 / 6_400.0);
        assert_eq!(sun_share(1, 0), 0.0);
        let prc = machine("mekanism:pressurized_reaction_chamber");
        let data = menu_data(900, 25, 2, true, None, &[water(1), fluid("hydrogen", 100), Fluid::default()]);
        assert_eq!(tooltip(prc, &data, [90.0, 46.0]), vec!["Progress: 25%"]);
        assert_eq!(tooltip(prc, &data, [166.0, 40.0]), vec!["Energy: 900 / 1800 FE", "Usage: 2 FE/t"]);
    }

    /// Tank item slots follow the energy and upgrade slots, name real tanks and, for a bucket, an output slot.
    #[test]
    fn a_fill_needs_a_recipe_with_the_other_tank() {
        let pairs = [("hydrogen", "chlorine"), ("sulfur_dioxide", "oxygen")];
        assert!(pair_allows(&pairs, "hydrogen", None), "an empty other tank takes any partner");
        assert!(pair_allows(&pairs, "chlorine", Some("hydrogen")), "either order");
        assert!(!pair_allows(&pairs, "oxygen", Some("hydrogen")), "oxygen pairs only with sulfur dioxide");
        assert!(!pair_allows(&pairs, "lava", None), "no recipe uses it");
        assert!(pair_allows(&pairs, "oxygen", Some("sulfur_dioxide")));
    }

    #[test]
    fn tank_item_slots_are_well_formed() {
        let with: Vec<_> = MACHINES.iter().filter(|m| !m.tail.is_empty()).map(|m| m.block).collect();
        assert_eq!(with.len(), 13, "{with:?}");
        for m in MACHINES.iter().filter(|m| !m.tail.is_empty()) {
            assert_eq!(m.tail_start(), m.slots() + if m.solar() { 0 } else { EXTRA_SLOTS });
            assert_eq!(m.all_slots(), m.tail_start() + m.tail.len());
            let tanks = m.tanks.expect("tank item slots need tanks").count();
            for s in m.tail {
                match s.role {
                    Role::ChemicalFill(t) | Role::ChemicalDrain(t) | Role::FluidFill(t) => assert!(t < tanks, "{}", m.block),
                    Role::ChemicalRotary(t) | Role::FluidRotary(t) | Role::FluidDrain(t) => assert!(t < tanks, "{}", m.block),
                    Role::Output => {}
                }
                // A slot that hands its item on names an output slot of the tail.
                if let Some(out) = s.out {
                    assert_eq!(m.tail[out].role, Role::Output, "{}", m.block);
                }
            }
        }
        // The Washer: water bucket, empty bucket, slurry drain; the Infuser fills left and right, drains the middle.
        assert_eq!(machine("mekanism:chemical_washer").tail[0].role, Role::FluidFill(0));
        assert_eq!(machine("mekanism:chemical_infuser").tail[2].role, Role::ChemicalDrain(2));
        assert_eq!(machine("mekanism:chemical_oxidizer").tail[0].role, Role::ChemicalDrain(0));
    }

    #[test]
    fn extra_slots_come_after_the_saved_ones() {
        let crusher = machine("mekanism:crusher");
        assert_eq!((crusher.slots(), crusher.all_slots()), (2, 5));
        assert_eq!((crusher.energy_slot(), crusher.upgrade_slot(), crusher.upgrade_out_slot()), (Some(2), Some(3), Some(4)));
        // The Activator uses no energy and takes no upgrade.
        let sna = machine("mekanism:solar_neutron_activator");
        assert_eq!((sna.all_slots(), sna.energy_slot(), sna.upgrade_out_slot()), (sna.slots() + sna.tail.len(), None, None));
        assert_eq!(sna.tail_start(), sna.slots(), "its tank item slots follow its own slot");
    }

    #[test]
    fn upgrades_change_ticks_usage_and_capacity_as_upstream() {
        let crusher = machine("mekanism:crusher");
        let max = crusher.upgraded(&[8, 0, 0, 0]);
        assert_eq!((max.ticks, max.usage), (crusher.ticks / 10, crusher.usage * 100));
        // Upstream sizes the buffer to usage x max(4, ticks) once an upgrade is in.
        assert_eq!(max.storage, max.usage * max.ticks);
        let frugal = crusher.upgraded(&[0, 8, 0, 0]);
        assert_eq!((frugal.ticks, frugal.usage, frugal.storage), (crusher.ticks, 1, crusher.ticks));
        assert_eq!(crusher.max_capacity(), max.storage);
        let chamber = machine("mekanism:enrichment_chamber").upgraded(&[8, 0, 0, 0]);
        assert!(chamber.storage >= chamber.usage, "eight speed upgrades still fit one tick");
        let washer = machine("mekanism:chemical_washer").upgraded(&[8, 0, 0, 0]);
        assert_eq!(washer.storage, washer.usage * 4);
        let none = crusher.upgraded(&[0; 4]);
        assert_eq!((none.ticks, none.usage, none.storage), (crusher.ticks, crusher.usage, crusher.storage));
        let sna = machine("mekanism:solar_neutron_activator");
        assert_eq!(sna.upgraded(&[8, 8, 4, 0]).ticks, sna.ticks);
    }

    /// The menu JSONs `scripts/gen_resources.py` writes carry the slot and data counts the hooks assume.
    #[test]
    fn menu_files_match_the_table() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/mekanism/data/mekanism/horizon/menu");
        if !dir.is_dir() {
            return; // run from the native crate, which has no content folder next to it
        }
        let number = |text: &str, name: &str| -> usize {
            let at = text.find(&format!("\"{name}\": ")).unwrap() + name.len() + 4;
            text[at..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap()
        };
        for m in &MACHINES {
            let id = m.menu.strip_prefix("mekanism:").unwrap();
            let text = std::fs::read_to_string(dir.join(format!("{id}.json"))).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert_eq!(number(&text, "slots"), m.all_slots(), "{id} slots");
            assert_eq!(number(&text, "data_slots"), m.data_slots(), "{id} data slots");
            // Output slots of the tail are take-only (`results`).
            let results = &text[text.find("\"results\"").unwrap()..];
            for i in (0..m.tail.len()).filter(|&i| m.tail[i].role == Role::Output) {
                let at = m.tail_start() + i;
                assert!(results.split(|c: char| !c.is_ascii_digit()).any(|n| n == at.to_string()), "{id}: result slot {at}");
            }
        }
    }

    #[test]
    fn nucleosynthesizer_as_upstream() {
        let m = machine("mekanism:antiprotonic_nucleosynthesizer");
        assert_eq!((m.usage, m.ticks, m.storage), (15, 400, 60));
        assert_eq!((m.input, m.output, m.tanks.unwrap().tanks[0].max), (Some(0), Some(1), 10_000));
        assert!(!m.tank_op() && m.recipe_duration(), "an item machine whose recipe sets the duration");
        assert_eq!(m.max_progress(), 65_535, "recipes run up to 1,250 ticks");
        assert!(m.supports(upgrade::Upgrade::Muffling));
        assert!(!m.supports(upgrade::Upgrade::Speed) && !m.supports(upgrade::Upgrade::Energy));
        assert!(machine("mekanism:crusher").supports(upgrade::Upgrade::Speed));
        // Two own slots, then energy, upgrade in and out; one tank of data.
        assert_eq!((m.all_slots(), m.data_len()), (5, 6));
        assert_eq!(m.max_capacity(), 60, "no energy upgrade grows its buffer");
        assert_eq!(m.upgraded(&[8, 8, 1, 0]).usage, 15);
    }
}
