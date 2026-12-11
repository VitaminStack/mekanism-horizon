//! The host side of every processing machine in `machine::MACHINES`: its
//! tick, container, screen and drawing, one implementation for all of them.

use mod_api::{ClientHost, Compound, Direction, Host, ItemStack, ModContainer, ModFluidTanks, ServerHost, Tag};

use crate::compat::{self, BlockEntityTickEvent, HostExt, NativeScreen, ScreenDrawEvent, ServerExt};

use super::machine::{self, Buffer, Fluid, FluidTanks, Machine, Op, Tank};
use super::recipe::{ChemicalInput, Nucleosynthesis, Reaction, Recipes};
use super::upgrade::{self, Installed, Redstone, Upgrade};
use super::{ENERGY, ITEM_ENERGY, PROGRESS, cube, facing, gauge, generator, infuser, item_buffer, key, merged, offset, read_energy, shrink, write_int};
use super::chemicals;
use super::itemslots::{self, Role};

/// Block entity NBT of the M07 machine framework: installed upgrades by `Upgrade::index`, the redstone
/// control mode, whether the neighbours were powered the tick before (for Pulse), and a pending
/// "take one out" request (`Upgrade::index` + 1, from the GUI button).
pub(super) const UPGRADE_KEYS: [&str; 4] =
    ["mekanism_upgrade_speed", "mekanism_upgrade_energy", "mekanism_upgrade_muffling", "mekanism_upgrade_chemical"];
/// `SerializationConstants.USED_SO_FAR`: the per-tick chemical an operation has used so far (constant use).
pub(super) const USED_SO_FAR: &str = "mekanism_used_so_far";
const REDSTONE: &str = "mekanism_redstone";
const POWERED: &str = "mekanism_powered";
const UNINSTALL: &str = "mekanism_uninstall";

/// The upgrades a machine's saved data holds.
pub fn installed(nbt: &Compound) -> Installed {
    std::array::from_fn(|i| read_energy(nbt, UPGRADE_KEYS[i]).clamp(0, Upgrade::from_index(i).max() as i32) as u32)
}

/// The upgrade input slot installs what it holds (as much as there is room for); a pending request
/// moves one installed upgrade of a kind into the output slot, when that takes it
/// (`TileComponentUpgrade`: the input slot installs, the output slot receives).
fn manage_upgrades(host: &dyn Host, m: &Machine, items: &mut [Option<ItemStack>], up: &mut Installed, uninstall: i32) {
    let (Some(input), Some(output)) = (m.upgrade_slot(), m.upgrade_out_slot()) else { return };
    super::upgradehost::manage(host, items, (input, output), &upgrade::KINDS, &|k| m.supports(k), up, uninstall);
}

/// The energy slot: an Energy Tablet or cube gives the machine energy, at its charge rate; any other
/// item with an energy conversion recipe (redstone) is used up for its energy when it all fits
/// (`EnergyInventorySlot.fillContainerOrConvert`).
fn charge_from_slot(host: &dyn Host, m: &Machine, items: &mut [Option<ItemStack>], energy: &mut i32, recipes: &mut Recipes) {
    let Some(slot) = m.energy_slot() else { return };
    charge_stack(host, &mut items[slot], m.capacity(), energy, recipes);
}

/// `charge_from_slot` on one slot of any block with an energy slot (the Digital Miner, the pumps).
pub(super) fn charge_stack(host: &dyn Host, slot: &mut Option<ItemStack>, capacity: i32, energy: &mut i32, recipes: &mut Recipes) {
    let Some(stack) = slot.as_mut() else { return };
    let Some((_, rate)) = item_buffer(&compat::item_id(host, stack)) else {
        let found = recipes
            .energy_conversions(host)
            .iter()
            .find(|c| c.input.test(host, stack) && stack.count() >= c.count)
            .map(|c| (c.count, c.output));
        if let Some((count, output)) = found
            && let Some((now, left)) = crate::special_recipes::convert_energy(*energy, capacity, stack.count(), count, output)
        {
            *energy = now;
            if left > 0 {
                let _ = stack.set_count(left);
            } else {
                *slot = None;
            }
        }
        return;
    };
    let held = compat::custom_data(stack).map_or(0, |d| read_energy(&d, ITEM_ENERGY)).max(0);
    let moved = upgrade::charge(*energy, capacity, held, rate);
    if moved > 0 {
        *energy += moved;
        // The stack's custom data changed in place: its other components (enchantments) stay.
        let mut d = compat::custom_data(stack).unwrap_or_default();
        d.insert(key(&d, ITEM_ENERGY), Tag::Int(held - moved));
        compat::set_custom_data(stack, d);
    }
}

/// Whether `stack` is an energy item or has an energy conversion: what an energy slot takes. The client
/// does not get the data pack's recipes, so with none known (or the table busy) it allows the item and the
/// server decides.
pub fn energy_slot_accepts(host: &dyn Host, recipes: &std::sync::Mutex<Recipes>, stack: &ItemStack) -> bool {
    if item_buffer(&compat::item_id(host, stack)).is_some() {
        return true;
    }
    let Ok(mut recipes) = recipes.try_lock() else { return true };
    let conversions = recipes.energy_conversions(host);
    conversions.is_empty() || conversions.iter().any(|c| c.input.test(host, stack))
}

/// Block entity NBT of a machine with a chemical buffer: `Buffer::types`
/// index + 1 (0 while empty) and the amount in mB. The names date from the
/// Metallurgic Infuser, the first such machine; saved worlds keep them.
pub const BUFFER_TYPE: &str = "mekanism_infuse_type";
pub const BUFFER: &str = "mekanism_infuse";
/// The Rotary Condensentrator's mode: 1 turns fluid into chemical, 0 (and unset) the other way.
const MODE: &str = "mekanism_rotary_mode";

pub fn read_tank(nbt: &Compound, b: &Buffer) -> Tank {
    let kind = read_energy(nbt, BUFFER_TYPE);
    let amount = read_energy(nbt, BUFFER).clamp(0, b.max);
    if kind < 1 || kind as usize > b.types.len() || amount == 0 {
        return Tank::default();
    }
    Tank { kind: kind as usize - 1, amount }
}

/// Contents of the machine's Horizon fluid tanks (`fluids` in the NBT, as
/// Horizon keeps them: one compound per tank, in tank order, `minecraft:empty`
/// for none), `count` of them. Other blocks fill and drain these between ticks.
pub(super) fn read_fluids(nbt: &Compound, count: usize) -> Vec<Fluid> {
    let mut fluids = vec![Fluid::default(); count];
    if let Some(Tag::List(list)) = nbt.get(&key(nbt, "fluids")) {
        for (slot, tag) in fluids.iter_mut().zip(list) {
            let Tag::Compound(tank) = tag else { continue };
            let id = match tank.get(&key(tank, "Fluid")) {
                Some(Tag::String(s)) => Some(s.to_string_lossy()).filter(|s| s != "minecraft:empty"),
                _ => None,
            };
            let amount = read_energy(tank, "Amount");
            if id.is_some() && amount > 0 {
                *slot = Fluid { id, amount };
            }
        }
    }
    fluids
}

/// `read_fluids`' writer; only on change, as each write marks the entity changed.
pub(super) fn write_fluids(nbt: &mut Compound, fluids: &[Fluid]) {
    if read_fluids(nbt, fluids.len()) == fluids && matches!(nbt.get(&key(nbt, "fluids")), Some(Tag::List(l)) if l.len() == fluids.len()) {
        return;
    }
    let list = fluids
        .iter()
        .map(|f| {
            let mut tank = Compound::new();
            tank.insert(key(&tank, "Fluid"), Tag::String(f.id.as_deref().unwrap_or("minecraft:empty").into()));
            tank.insert(key(&tank, "Amount"), Tag::Int(f.amount));
            Tag::Compound(tank)
        })
        .collect();
    nbt.insert(key(nbt, "fluids"), Tag::List(list));
}

/// The most a machine ejects from its output tank per tick (Mekanism's
/// `chemicalAutoEjectRate`).
const EJECT_RATE: i32 = 1_024;

/// Push the output tank into the neighbouring blocks' tanks through the sides
/// `dirs` (`sideconfigs::eject_dirs`: by the side config, every side before one
/// was saved); what they refuse stays.
fn eject(host: &mut dyn ServerHost, pos: [i32; 3], out: &mut Fluid, dirs: &[usize]) {
    let Some(id) = out.id.clone() else { return };
    let mut budget = EJECT_RATE.min(out.amount);
    for &dir in dirs {
        if budget <= 0 {
            break;
        }
        let left = host.fluid_insert(offset(pos, dir), Direction::ALL[cube::opposite(dir)], &id, budget);
        let moved = (budget - left).clamp(0, budget);
        out.take(moved);
        budget -= moved;
    }
}

/// The tanks the machine ejects from: its output tanks; the Rotary
/// Condensentrator's are whichever its mode makes the operation's output.
fn ejecting(m: &Machine, t: &FluidTanks, rotary_mode: bool) -> Vec<usize> {
    if matches!(m.op, Op::Rotate(_)) {
        vec![if rotary_mode { machine::ROTARY_CHEMICAL } else { machine::ROTARY_FLUID }]
    } else {
        t.outputs.to_vec()
    }
}

/// After the tick: eject the output tanks. Apart from `tick` because the host
/// asks `accepts` of the neighbour meanwhile, which takes the recipe lock `tick`
/// is called with.
pub fn eject_output(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, m: &Machine) {
    let Some(t) = m.tanks else { return };
    let pos = event.pos;
    let mut fluids = read_fluids(&event.entity.nbt, t.count());
    let before = fluids.clone();
    let facing = facing(host, pos);
    for i in ejecting(m, t, read_energy(&event.entity.nbt, MODE) != 0) {
        let dirs = crate::sideconfigs::eject_dirs(m, &event.entity.nbt, i, facing);
        eject(host, pos, &mut fluids[i], &dirs);
    }
    if fluids == before {
        return;
    }
    let e = &mut *event.entity;
    write_fluids(&mut e.nbt, &fluids);
    // The menu shows the new contents at once.
    for (i, f) in fluids.iter().enumerate().filter(|(i, f)| **f != before[*i]) {
        let kind = f.id.as_deref().and_then(chemicals::index).map_or(0, |k| k as i32 + 1);
        if let Some(slot) = e.data.get_mut(machine::DATA_BUFFER + 2 * i) {
            *slot = f.amount;
        }
        if let Some(slot) = e.data.get_mut(machine::DATA_BUFFER + 2 * i + 1) {
            *slot = kind;
        }
    }
}

/// One tick of the Chemical Infuser: the first recipe the two input tanks
/// satisfy (either way round) with room in the output tank runs, once, at
/// `usage`; without energy it waits. Returns whether it ran.
fn mix(host: &dyn Host, m: &Machine, t: &FluidTanks, recipes: &mut Recipes, fluids: &mut [Fluid], energy: &mut i32) -> bool {
    if *energy < m.usage {
        return false;
    }
    let ran = recipes.infusing(host, m.recipe).iter().any(|r| {
        machine::infuse(fluids, t.tanks[t.outputs[0]].max, (&r.left.0, r.left.1), (&r.right.0, r.right.1), (&r.output.0, r.output.1))
    });
    if ran {
        *energy -= m.usage;
    }
    ran
}

/// One tick of the Electrolytic Separator: the first recipe whose fluid is in
/// the input tank, with room in both output tanks, runs once at `usage` times
/// its `energy_multiplier`; without energy it waits. Returns whether it ran.
fn separate(host: &dyn Host, m: &Machine, t: &FluidTanks, recipes: &mut Recipes, fluids: &mut [Fluid], energy: &mut i32) -> bool {
    if *energy < m.usage {
        return false;
    }
    let cost = recipes.separating(host, m.recipe).iter().find_map(|r| {
        let cost = m.usage.saturating_mul(r.energy_multiplier);
        (*energy >= cost
            && machine::convert(
                fluids,
                t,
                (machine::SEPARATOR_INPUT, &r.input.0, r.input.1),
                &[(machine::SEPARATOR_LEFT, &r.left.0, r.left.1), (machine::SEPARATOR_RIGHT, &r.right.0, r.right.1)],
            ))
        .then_some(cost)
    });
    if let Some(cost) = cost {
        *energy -= cost;
    }
    cost.is_some()
}

/// One tick of the Rotary Condensentrator in its mode (`fluid_to_chemical`):
/// the first recipe whose input the source tank holds, with room in the other
/// tank, runs once at `usage`; without energy it waits. Returns whether it ran.
fn rotate(
    host: &dyn Host,
    m: &Machine,
    t: &FluidTanks,
    recipes: &mut Recipes,
    fluids: &mut [Fluid],
    energy: &mut i32,
    fluid_to_chemical: bool,
) -> bool {
    if *energy < m.usage {
        return false;
    }
    let ran = recipes.rotating(host, m.recipe).iter().any(|r| {
        if fluid_to_chemical {
            machine::convert(
                fluids,
                t,
                (machine::ROTARY_FLUID, &r.fluid, r.fluid_in),
                &[(machine::ROTARY_CHEMICAL, &r.chemical, r.chemical_out)],
            )
        } else {
            machine::convert(
                fluids,
                t,
                (machine::ROTARY_CHEMICAL, &r.chemical, r.chemical_in),
                &[(machine::ROTARY_FLUID, &r.fluid, r.fluid_out)],
            )
        }
    });
    if ran {
        *energy -= m.usage;
    }
    ran
}

/// One tick of the Chemical Washer: the first recipe whose water and dirty
/// slurry the input tanks hold, with room in the output tank, runs once at
/// `usage`; without energy it waits. Returns whether it ran.
fn wash(host: &dyn Host, m: &Machine, t: &FluidTanks, recipes: &mut Recipes, fluids: &mut [Fluid], energy: &mut i32) -> bool {
    if *energy < m.usage {
        return false;
    }
    let ran = recipes.washing(host, m.recipe).iter().any(|r| {
        machine::wash(fluids, t, (&r.fluid.0, r.fluid.1), (&r.chemical.0, r.chemical.1), (&r.output.0, r.output.1))
    });
    if ran {
        *energy -= m.usage;
    }
    ran
}

/// One tick of the Chemical Crystallizer: the recipe the input tank holds the
/// chemical of runs over `ticks` at `usage`, using it up when the item lands in
/// the output slot. It starts over when the tank runs short and waits while the
/// slot has no room or there is no energy. Returns whether it is running.
fn crystallize(
    host: &dyn Host,
    m: &Machine,
    recipes: &mut Recipes,
    items: &mut [Option<ItemStack>],
    fluids: &mut [Fluid],
    energy: &mut i32,
    progress: &mut i32,
) -> bool {
    let Some(slot) = m.output else { return false };
    let Some(r) = recipes.crystallizing(host, m.recipe).iter().find(|r| fluids[0].has(&r.chemical.0, r.chemical.1)) else {
        *progress = 0;
        return false;
    };
    let Some(out) = merged(host, items[slot].as_ref(), &r.output) else { return false };
    let active = *energy >= m.usage;
    if machine::step(m.usage, m.ticks, energy, progress) {
        fluids[0].take(r.chemical.1);
        items[slot] = Some(out);
    }
    active
}

/// The reaction recipe the items and tanks fit now, if any.
fn reaction<'a>(
    host: &dyn Host,
    m: &Machine,
    recipes: &'a mut Recipes,
    items: &[Option<ItemStack>],
    fluids: &[Fluid],
) -> Option<&'a Reaction> {
    let slot = m.input?;
    recipes.reacting(host, m.recipe).iter().find(|r| {
        items[slot].as_ref().is_some_and(|s| r.item.test(host, s) && s.count() >= r.count)
            && fluids[0].has(&r.fluid.0, r.fluid.1)
            && fluids[1].has(&r.chemical.0, r.chemical.1)
    })
}

/// One tick of the Pressurized Reaction Chamber: the first recipe whose item, fluid and chemical it
/// holds runs over its `duration` at `usage` plus the recipe's own energy, and at the end takes
/// them and adds its outputs (the item to the output slot, the chemical to tank 2). Progress
/// starts over when no recipe fits and waits while the outputs have no room or energy runs out.
/// Returns whether it is running.
fn react(
    host: &dyn Host,
    m: &Machine,
    t: &FluidTanks,
    recipes: &mut Recipes,
    items: &mut [Option<ItemStack>],
    fluids: &mut [Fluid],
    energy: &mut i32,
    progress: &mut i32,
) -> bool {
    let (Some(input), Some(output)) = (m.input, m.output) else { return false };
    let Some(r) = reaction(host, m, recipes, items, fluids) else {
        *progress = 0;
        return false;
    };
    let out = r.item_output.as_ref().map(|o| merged(host, items[output].as_ref(), o));
    let fluid = (r.fluid.0.as_str(), r.fluid.1);
    let gas = (r.chemical.0.as_str(), r.chemical.1);
    let chemical = r.chemical_output.as_ref().map(|(id, n)| (id.as_str(), *n));
    if out.as_ref().is_some_and(Option::is_none) || !machine::can_react(fluids, t, fluid, gas, chemical) {
        return false;
    }
    let usage = m.usage + r.energy;
    let active = *energy >= usage;
    if machine::step(usage, r.duration, energy, progress) {
        machine::react(fluids, t, fluid, gas, chemical);
        items[input] = items[input].as_ref().and_then(|s| shrink(s, r.count));
        if let Some(Some(o)) = out {
            items[output] = Some(o);
        }
    }
    active
}

/// The nucleosynthesizing recipe the item and the tank fit now, if any (a per-tick chemical needs one
/// tick's amount).
fn nucleosynthesis<'a>(
    host: &dyn Host,
    m: &Machine,
    recipes: &'a mut Recipes,
    items: &[Option<ItemStack>],
    fluids: &[Fluid],
) -> Option<&'a Nucleosynthesis> {
    let slot = m.input?;
    recipes.nucleosynthesizing(host, m.recipe).iter().find(|r| {
        items[slot].as_ref().is_some_and(|s| r.item.test(host, s) && s.count() >= r.count)
            && fluids[0].has(&r.chemical.0, r.chemical.1)
    })
}

/// One tick of the Antiprotonic Nucleosynthesizer (`TwoInputCachedRecipe`): the first recipe whose item and
/// chemical it holds runs over its `duration` at `usage`, and at the end takes the item and the chemical and
/// adds the output (a `per_tick_usage` recipe takes its chemical every tick it advances instead). Progress
/// starts over when no recipe fits and waits while the output has no room or energy runs out. Returns
/// whether it is running.
fn nucleosynthesize(
    host: &dyn Host,
    m: &Machine,
    recipes: &mut Recipes,
    items: &mut [Option<ItemStack>],
    fluids: &mut [Fluid],
    energy: &mut i32,
    progress: &mut i32,
) -> bool {
    let (Some(input), Some(output)) = (m.input, m.output) else { return false };
    let Some(r) = nucleosynthesis(host, m, recipes, items, fluids) else {
        *progress = 0;
        return false;
    };
    let Some(out) = merged(host, items[output].as_ref(), &r.output) else { return false };
    let active = *energy >= m.usage;
    if active && r.per_tick {
        fluids[0].take(r.chemical.1);
    }
    if machine::step(m.usage, r.duration, energy, progress) {
        if !r.per_tick {
            fluids[0].take(r.chemical.1);
        }
        items[input] = items[input].as_ref().and_then(|s| shrink(s, r.count));
        items[output] = Some(out);
    }
    active
}

/// One tick of the Isotopic Centrifuge: one operation of the first recipe whose chemical the input
/// tank holds, at `usage`; without energy or room it waits. Returns whether it ran.
fn centrifuge(host: &dyn Host, m: &Machine, t: &FluidTanks, recipes: &mut Recipes, fluids: &mut [Fluid], energy: &mut i32) -> bool {
    if *energy < m.usage {
        return false;
    }
    let ran = recipes
        .transmuting(host, m.recipe)
        .iter()
        .any(|r| machine::transmute(fluids, t, (&r.input.0, r.input.1), (&r.output.0, r.output.1), 1) > 0);
    if ran {
        *energy -= m.usage;
    }
    ran
}

/// The Activator's best and current rate in mB/t at `pos` (`machine::activation_rate`), from the
/// biome and the sky as the Solar Generator reads them.
fn sunlight(host: &dyn Host, pos: [i32; 3]) -> (f32, f32) {
    let dimension = host.dimension();
    let sky_light = dimension != "minecraft:the_nether" && dimension != "minecraft:the_end";
    let (rain, thunder) = host.weather();
    let darkness = generator::sky_darkness(host.day_time(), rain, thunder);
    let sees = generator::sees_sun(sky_light, darkness, host.light(offset(pos, cube::UP)).1);
    let peak = generator::peak_multiplier(generator::climate(host.biome(pos).as_deref()));
    machine::activation_rate(peak, 1.0 - darkness, sees)
}

/// One tick of the Solar Neutron Activator at production `rate`: every `ceil(1 / rate)` ticks one
/// operation (`rate` below 1), else `floor(rate)` of them each tick, of the first recipe whose
/// chemical the input tank holds. Without sun, input or room it waits. Returns whether it is running.
fn activate(host: &dyn Host, m: &Machine, t: &FluidTanks, recipes: &mut Recipes, fluids: &mut [Fluid], rate: f32, progress: &mut i32) -> bool {
    let (required, ops) = machine::activation_schedule(rate);
    if ops == 0 {
        return false;
    }
    let Some(r) = recipes
        .transmuting(host, m.recipe)
        .iter()
        .find(|r| fluids[0].has(&r.input.0, r.input.1) && fluids[1].fits(&r.output.0, r.output.1, t.tanks[1].max))
    else {
        return false;
    };
    *progress += 1;
    if *progress >= required {
        *progress = 0;
        machine::transmute(fluids, t, (&r.input.0, r.input.1), (&r.output.0, r.output.1), ops);
    }
    true
}

/// The machine's tanks as Horizon's fluid tanks: from every side, the inputs
/// take and the outputs give.
pub fn fluids(t: &FluidTanks) -> ModFluidTanks {
    compat::fluid_tanks(
        t.tanks.iter().map(|t| t.max).collect(),
        std::array::from_fn(|_| (0..t.count()).collect()),
        t.inputs.to_vec(),
        t.outputs.to_vec(),
    )
}

/// Whether tank `tank` takes `fluid`: what one of the machine's recipes uses
/// as the input that tank holds. Output tanks take nothing from outside (the
/// Rotary's two are both inputs: a chemical in the chemical tank, a fluid in
/// the fluid tank).
pub fn accepts(host: &mut dyn ServerHost, m: &Machine, recipes: &mut Recipes, tank: usize, fluid: &str) -> bool {
    let host: &dyn Host = &*host;
    let chemical = chemicals::is_chemical(fluid);
    match m.op {
        // An item machine's input tank takes the chemicals its recipes use up (the Dissolution Chamber's
        // acid); one without (the Oxidizer) has none.
        Op::Item => {
            chemical
                && m.tanks.is_some_and(|t| t.inputs.contains(&tank))
                && recipes.processing(host, m.recipe).iter().any(|r| {
                    r.chemical.as_ref().is_some_and(|c| chemicals::from_recipe(&c.id).as_deref() == Some(fluid))
                })
        }
        Op::Wash => match tank {
            0 => !chemical && recipes.washing(host, m.recipe).iter().any(|r| r.fluid.0 == fluid),
            1 => chemical && recipes.washing(host, m.recipe).iter().any(|r| r.chemical.0 == fluid),
            _ => false,
        },
        Op::Crystallize => chemical && recipes.crystallizing(host, m.recipe).iter().any(|r| r.chemical.0 == fluid),
        Op::React => match tank {
            0 => !chemical && recipes.reacting(host, m.recipe).iter().any(|r| r.fluid.0 == fluid),
            1 => chemical && recipes.reacting(host, m.recipe).iter().any(|r| r.chemical.0 == fluid),
            _ => false,
        },
        Op::Transmute | Op::Activate => {
            tank == 0 && chemical && recipes.transmuting(host, m.recipe).iter().any(|r| r.input.0 == fluid)
        }
        Op::Nucleosynthesize => tank == 0 && chemical && recipes.nucleosynthesizing(host, m.recipe).iter().any(|r| r.chemical.0 == fluid),
        Op::Infuse => chemical && recipes.infusing(host, m.recipe).iter().any(|r| r.partner(fluid).is_some()),
        Op::Separate => {
            tank == machine::SEPARATOR_INPUT && !chemical && recipes.separating(host, m.recipe).iter().any(|r| r.input.0 == fluid)
        }
        Op::Rotate(_) => recipes.rotating(host, m.recipe).iter().any(|r| {
            if tank == machine::ROTARY_CHEMICAL { chemical && r.chemical == fluid } else { !chemical && r.fluid == fluid }
        }),
    }
}

/// This tick's multiplier of a recipe's per-tick chemical (`ChemicalUsageMultiplier`). `base` is the
/// machine's table entry, `m` the upgraded one (its ticks), `used` what the operation took so far and
/// `progress` its operating ticks. The advanced machines (Purification, Injection, Dissolution) roll
/// `inversePoisson(10^(2 * speed/8 - chemical/8))`; the others spread `UpgradeUtils.getBaseUsage` over the
/// operation's ticks (`constantUse`).
pub(super) fn chemical_multiplier(base: &Machine, m: &Machine, up: &Installed, used: u32, progress: i32) -> u32 {
    let speed = if base.supports(Upgrade::Speed) { up[Upgrade::Speed.index()] } else { 0 };
    let chemical = if base.supports(Upgrade::Chemical) { up[Upgrade::Chemical.index()] } else { 0 };
    if base.advanced() {
        upgrade::inverse_poisson(upgrade::gas_per_tick_mean(speed, chemical, true), machine::random())
    } else {
        let total = upgrade::base_usage(base.ticks as u32, speed, chemical, false);
        upgrade::constant_use(total, used, m.ticks as u32, progress.max(0) as u32)
    }
}

/// Moves the item of slot `at` on to its `out` slot when that one takes it whole (`merged`); true when moved.
fn hand_on(host: &dyn Host, items: &mut [Option<ItemStack>], at: usize, out: Option<usize>) -> bool {
    let Some(out) = out else { return false };
    let Some(stack) = items[at].clone() else { return false };
    let Some(placed) = merged(host, items[out].as_ref(), &stack) else { return false };
    items[out] = Some(placed);
    items[at] = None;
    true
}

/// The machine's tank item slots (`itemslots.rs`), once a tick: chemical items fill or drain their
/// tank, a bucket in a fluid slot empties into or fills from its tank, and the item moves on to the slot's
/// output slot when it has one (a bucket goes there whenever it changed; a chemical item only in the
/// Rotary Condensentrator, once it is empty or full, as `fillTankFromSlot(outputSlot)`). `rotary` is the
/// Rotary Condensentrator's mode (fluid into chemical).
fn tank_slots(host: &mut dyn ServerHost, m: &Machine, recipes: &mut Recipes, items: &mut [Option<ItemStack>], fluids: &mut [Fluid], rotary: bool) {
    let Some(t) = m.tanks else { return };
    let start = m.tail_start();
    for (i, slot) in m.tail.iter().enumerate() {
        let at = start + i;
        let out = slot.out.map(|o| start + o);
        let Some(stack) = items[at].as_ref() else { continue };
        let item = compat::item_id(host, stack);
        // What the slot does this tick: the Rotary's follow its mode.
        let role = match slot.role {
            Role::ChemicalRotary(tank) if rotary => Role::ChemicalDrain(tank),
            Role::ChemicalRotary(tank) => Role::ChemicalFill(tank),
            Role::FluidRotary(tank) if rotary => Role::FluidFill(tank),
            Role::FluidRotary(tank) => Role::FluidDrain(tank),
            other => other,
        };
        match role {
            Role::Output | Role::FluidRotary(_) | Role::ChemicalRotary(_) => {}
            Role::ChemicalFill(tank) | Role::ChemicalDrain(tank) => {
                // An item that is no chemical container may be a chemical conversion (`chemical_conversion`,
                // sulfur -> sulfuric acid for the Dissolution Chamber): one item gives its amount.
                if matches!(role, Role::ChemicalFill(_)) && itemslots::container(&item).is_none() {
                    let h: &dyn Host = &*host;
                    let candidates: Vec<(String, i32)> = recipes
                        .conversion(h)
                        .iter()
                        .filter(|c| c.input.test(h, stack))
                        .filter_map(|c| Some((chemicals::from_recipe(&c.chemical)?, c.amount)))
                        .collect();
                    let max = t.tanks[tank].max;
                    for (id, amount) in candidates {
                        if fluids[tank].fits(&id, amount, max) && accepts_filling(host, m, recipes, tank, &id, fluids) {
                            fluids[tank].add(&id, amount);
                            let rest = items[at].as_ref().and_then(|st| shrink(st, 1));
                            items[at] = rest;
                            break;
                        }
                    }
                    continue;
                }
                let Some(c) = itemslots::container(&item) else { continue };
                let mut held = super::items::fluid_of(stack);
                let moved = if matches!(role, Role::ChemicalDrain(_)) {
                    itemslots::drain_into_item(&mut fluids[tank], &mut held, &c)
                } else {
                    let ok = held.0.as_deref().is_some_and(|id| accepts_filling(host, m, recipes, tank, id, fluids));
                    itemslots::fill_from_item(&mut fluids[tank], t.tanks[tank].max, &mut held, &c, &|_| ok)
                };
                if moved > 0 && !c.infinite {
                    if let Some(stack) = items[at].as_mut() {
                        super::items::set_fluid(stack, held.0.as_deref(), held.1);
                    }
                }
                // Rotary: the item is done when empty (fill) or full (drain).
                let done = if matches!(role, Role::ChemicalDrain(_)) { held.1 >= c.capacity } else { held.0.is_none() };
                if moved > 0 && done && !c.infinite {
                    hand_on(host, items, at, out);
                }
            }
            Role::FluidFill(tank) => {
                let Some(fluid) = chemicals::bucket_fluid(&item) else { continue };
                let Some(empty) = compat::stack_of(host, itemslots::EMPTY_BUCKET, 1) else { continue };
                let Some((to, placed)) = bucket_target(host, items, at, out, empty) else { continue };
                let ok = accepts(host, m, recipes, tank, fluid);
                if itemslots::empty_bucket(&mut fluids[tank], t.tanks[tank].max, &item, &|_| ok).is_some() {
                    let rest = items[at].as_ref().and_then(|s| shrink(s, 1));
                    if to != at {
                        items[at] = rest;
                    }
                    items[to] = Some(placed);
                }
            }
            Role::FluidDrain(tank) => {
                let Some(bucket) = fluids[tank].id.as_deref().and_then(chemicals::fluid_bucket) else { continue };
                let Some(full) = compat::stack_of(host, &bucket, 1) else { continue };
                let Some((to, placed)) = bucket_target(host, items, at, out, full) else { continue };
                if itemslots::fill_bucket(&mut fluids[tank], &item).is_some() {
                    let rest = items[at].as_ref().and_then(|s| shrink(s, 1));
                    if to != at {
                        items[at] = rest;
                    }
                    items[to] = Some(placed);
                }
            }
        }
    }
}

/// Where the bucket a fluid slot makes goes and what lands there: the output slot when the slot has one
/// and the bucket fits, else (no output slot) a lone bucket is replaced in place. None when it has no place.
fn bucket_target(host: &dyn Host, items: &[Option<ItemStack>], at: usize, out: Option<usize>, made: ItemStack) -> Option<(usize, ItemStack)> {
    match out {
        Some(out) => merged(host, items[out].as_ref(), &made).map(|p| (out, p)),
        None if items[at].as_ref().is_some_and(|s| s.count() == 1) => Some((at, made)),
        None => None,
    }
}

/// `accepts` for a fill from an item, which knows both tanks: an Infuser or Mixer input tank also needs
/// a recipe with what the other tank holds (`machine::pair_allows`).
fn accepts_filling(host: &mut dyn ServerHost, m: &Machine, recipes: &mut Recipes, tank: usize, fluid: &str, fluids: &[Fluid]) -> bool {
    if m.op != Op::Infuse {
        return accepts(host, m, recipes, tank, fluid);
    }
    let h: &dyn Host = &*host;
    let pairs: Vec<(&str, &str)> = recipes.infusing(h, m.recipe).iter().map(|r| (r.left.0.as_str(), r.right.0.as_str())).collect();
    let other = fluids.get(1 - tank.min(1)).and_then(|f| f.id.as_deref());
    machine::pair_allows(&pairs, fluid, other.filter(|_| tank < 2))
}

/// The buffer type a recipe's chemical is, if the machine's buffer takes it.
fn chemical_kind(m: &Machine, c: &ChemicalInput) -> Option<usize> {
    m.buffer?.type_index(&c.id)
}

/// One tick, as Mekanism's `TileEntityElectricMachine` and its kin: the
/// buffer's slot (if any) fills the chemical buffer, then the recipe that the
/// inputs and buffer satisfy runs. Item inputs (and a chemical used once) are
/// used when the operation completes; a per-tick chemical every tick it
/// advances. Progress restarts when no recipe fits, and waits while the outputs
/// have no room or the per-tick chemical runs short. Returns whether it is
/// running, for its loop sound.
pub fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, m: &Machine, recipes: &mut Recipes) -> bool {
    let pos = event.pos;
    let entity = &*event.entity;
    let base = m;
    let mut items: Vec<Option<ItemStack>> = entity.items.clone();
    items.resize(m.all_slots(), None);
    let mut up = installed(&entity.nbt);
    manage_upgrades(host, m, &mut items, &mut up, read_energy(&entity.nbt, UNINSTALL));
    // The machine as its upgrades make it: ticks, energy use and capacity.
    let upgraded = m.upgraded(&up);
    let m = &upgraded;
    let mut energy = read_energy(&entity.nbt, ENERGY).clamp(0, m.capacity());
    charge_from_slot(host, m, &mut items, &mut energy, recipes);
    let mut progress = read_energy(&entity.nbt, PROGRESS).clamp(0, m.max_progress());
    let mut used = read_energy(&entity.nbt, USED_SO_FAR).max(0) as u32;
    // Redstone control (`isRedstoneActivated`); the Solar Neutron Activator is not gated.
    let powered = {
        let dimension = host.dimension().to_owned();
        host.neighbor_signal(&dimension, pos) > 0
    };
    let redstone = Redstone::from_index(read_energy(&entity.nbt, REDSTONE));
    let was_powered = read_energy(&entity.nbt, POWERED) != 0;
    let allowed = m.solar() || redstone.active(powered, was_powered);
    let mut tank = m.buffer.map(|b| read_tank(&entity.nbt, b));
    let mut fluids = m.tanks.map(|t| read_fluids(&entity.nbt, t.count())).unwrap_or_default();
    let mode = read_energy(&entity.nbt, MODE) != 0;

    if let (Some(b), Some(t)) = (m.buffer, tank.as_mut()) {
        if let Some(stack) = &items[b.slot] {
            let fill = recipes
                .conversion(host)
                .iter()
                .filter(|c| c.input.test(host, stack))
                .find_map(|c| b.type_index(&c.chemical).map(|kind| (kind, c.amount)));
            if let Some((kind, amount)) = fill {
                if t.fits(kind, amount, b.max) {
                    t.add(kind, amount, b.max);
                    items[b.slot] = shrink(stack, 1);
                }
            }
        }
    }

    tank_slots(host, m, recipes, &mut items, &mut fluids, mode);
    let chem_tank = m.chemical_tank();
    let h: &dyn Host = &*host;
    let extra = |n: u32, test: &dyn Fn(&ItemStack) -> bool| {
        m.extra.and_then(|e| items[e].as_ref()).is_some_and(|s| test(s) && s.count() >= n)
    };
    let recipe = m.input.filter(|_| m.op == Op::Item).and_then(|slot| items[slot].as_ref()).and_then(|input| {
        recipes.processing(h, m.recipe).iter().find(|r| {
            r.input.test(h, input)
                && input.count() >= r.count
                && r.extra.as_ref().is_none_or(|(ingredient, n)| extra(*n, &|s| ingredient.test(h, s)))
                && r.chemical.as_ref().is_none_or(|c| match (chemical_kind(m, c), tank) {
                    // A per-tick chemical is waited for; one used at the end must be there.
                    (Some(kind), Some(t)) if c.per_tick => t.takes(kind),
                    (Some(kind), Some(t)) => t.has(kind, c.amount),
                    // From an input tank (a chemical is a tank id there).
                    (None, _) => chem_tank.zip(chemicals::from_recipe(&c.id)).is_some_and(|(i, id)| {
                        if c.per_tick { fluids[i].id.as_deref().is_none_or(|have| have == id) } else { fluids[i].has(&id, c.amount) }
                    }),
                    _ => false,
                })
        })
    });
    let mut active = false;
    // The Activator's best and current rate, for its screen.
    let mut sun = None;
    if !allowed {
        // Held by the redstone mode: the progress stays, nothing runs.
    } else if let Some(t) = m.tanks.filter(|_| m.tank_op()) {
        active = match m.op {
            Op::Separate => separate(host, m, t, recipes, &mut fluids, &mut energy),
            Op::Rotate(_) => rotate(host, m, t, recipes, &mut fluids, &mut energy, mode),
            Op::Wash => wash(host, m, t, recipes, &mut fluids, &mut energy),
            Op::Transmute => centrifuge(host, m, t, recipes, &mut fluids, &mut energy),
            Op::Activate => {
                let rates = sunlight(host, pos);
                sun = Some(rates);
                activate(host, m, t, recipes, &mut fluids, rates.1, &mut progress)
            }
            _ => mix(host, m, t, recipes, &mut fluids, &mut energy),
        };
    } else if m.op == Op::Crystallize {
        active = crystallize(host, m, recipes, &mut items, &mut fluids, &mut energy, &mut progress);
    } else if let (Op::React, Some(t)) = (m.op, m.tanks) {
        active = react(host, m, t, recipes, &mut items, &mut fluids, &mut energy, &mut progress);
    } else if m.op == Op::Nucleosynthesize {
        active = nucleosynthesize(host, m, recipes, &mut items, &mut fluids, &mut energy, &mut progress);
    } else {
        match recipe {
            None => {
                progress = 0;
                used = 0;
            }
            Some(r) => {
                // Room for every output (the secondary in full, whatever its chance;
                // a chemical whole, in its tank).
                let out = r.output.as_ref().map(|o| m.output.and_then(|slot| merged(host, items[slot].as_ref(), o)));
                let second = r.secondary.as_ref().map(|(s, chance)| {
                    (m.secondary.and_then(|slot| merged(host, items[slot].as_ref(), s)), *chance)
                });
                let chemical_room = match (&r.chemical_output, m.tanks) {
                    (None, _) => true,
                    (Some((id, n)), Some(t)) => fluids[t.outputs[0]].fits(id, *n, t.tanks[t.outputs[0]].max),
                    (Some(_), None) => false,
                };
                let room = chemical_room
                    && out.as_ref().is_none_or(Option::is_some)
                    && second.as_ref().is_none_or(|s| s.0.is_some());
                // The multiplier of this tick's per-tick chemical (`ChemicalUsageMultiplier`): speed and
                // chemical upgrades change it (`UpgradeUtils`), randomised on the advanced machines.
                let mult = if r.chemical.as_ref().is_some_and(|c| c.per_tick) {
                    chemical_multiplier(base, m, &up, used, progress)
                } else {
                    1
                } as i32;
                let per_tick = r.chemical.as_ref().filter(|c| c.per_tick).and_then(|c| Some((chemical_kind(m, c)?, c.amount.saturating_mul(mult))));
                let fed = per_tick.is_none_or(|(kind, amount)| tank.is_some_and(|t| t.has(kind, amount)));
                // The per-tick chemical of an input tank, as (tank, id, mB).
                let feed = r.chemical.as_ref().filter(|c| c.per_tick).and_then(|c| Some((chem_tank?, chemicals::from_recipe(&c.id)?, c.amount.saturating_mul(mult))));
                let fed = fed && feed.as_ref().is_none_or(|(i, id, n)| fluids[*i].has(id, *n));
                if room && fed {
                    active = energy >= m.usage;
                    if active {
                        used += per_tick.map(|p| p.1).or(feed.as_ref().map(|f| f.2)).unwrap_or(0).max(0) as u32;
                    }
                    if let (true, Some((_, amount)), Some(t)) = (active, per_tick, tank.as_mut()) {
                        t.take(amount);
                    }
                    if let (true, Some((i, _, n))) = (active, &feed) {
                        fluids[*i].take(*n);
                    }
                    if machine::step(m.usage, m.ticks, &mut energy, &mut progress) {
                        used = 0;
                        if let (Some(c), Some(t)) = (r.chemical.as_ref().filter(|c| !c.per_tick), tank.as_mut()) {
                            t.take(c.amount);
                        }
                        if let (Some(c), Some(i)) = (r.chemical.as_ref().filter(|c| !c.per_tick), chem_tank) {
                            fluids[i].take(c.amount);
                        }
                        let slot = m.input.expect("a recipe matched an input");
                        let input = items[slot].as_ref().expect("recipe matched an input");
                        items[slot] = shrink(input, r.count);
                        if let (Some(slot), Some((_, n))) = (m.extra, &r.extra) {
                            let stack = items[slot].as_ref().expect("recipe matched an extra input");
                            items[slot] = shrink(stack, *n);
                        }
                        if let (Some(Some(o)), Some(slot)) = (out, m.output) {
                            items[slot] = Some(o);
                        }
                        if let (Some((id, n)), Some(t)) = (&r.chemical_output, m.tanks) {
                            fluids[t.outputs[0]].add(id, *n);
                        }
                        if let (Some(slot), Some((Some(s), chance))) = (m.secondary, second) {
                            if machine::random() <= chance {
                                items[slot] = Some(s);
                            }
                        }
                    }
                }
            }
        }
    }

    // The model lights up while running; set the property only on change.
    let want = if active { "true" } else { "false" };
    if host.block_property(pos, "active").is_some_and(|have| have != want) {
        host.set_block_property_at(pos, "active", want);
    }
    // A reaction's progress is shown as a share of the recipe's duration, in percent of `m.ticks`.
    let shown = match m.op {
        Op::React if progress > 0 => {
            reaction(host, m, recipes, &items, &fluids).map_or(0, |r| (progress * m.ticks / r.duration).clamp(0, m.ticks))
        }
        Op::React => 0,
        // The same for the nucleosynthesizer's recipe duration.
        Op::Nucleosynthesize if progress > 0 => nucleosynthesis(host, m, recipes, &items, &fluids)
            .map_or(0, |r| (progress * m.ticks / r.duration).clamp(0, m.ticks)),
        Op::Nucleosynthesize => 0,
        // The screen counts in the table's ticks, whatever the speed upgrades make of them.
        _ => (progress as i64 * base.ticks as i64 / m.ticks as i64) as i32,
    };
    // Write only what changed: each write marks the entity changed.
    let facing = facing(host, pos);
    let e = &mut *event.entity;
    if e.items != items {
        e.items = items;
    }
    write_int(&mut e.nbt, ENERGY, energy);
    write_int(&mut e.nbt, PROGRESS, progress);
    write_int(&mut e.nbt, USED_SO_FAR, used.min(i32::MAX as u32) as i32);
    if !m.solar() {
        for (key, n) in UPGRADE_KEYS.into_iter().zip(up) {
            write_int(&mut e.nbt, key, n as i32);
        }
        write_int(&mut e.nbt, POWERED, powered as i32);
        write_int(&mut e.nbt, UNINSTALL, 0);
    }
    if let Some(t) = tank {
        write_int(&mut e.nbt, BUFFER, t.amount);
        write_int(&mut e.nbt, BUFFER_TYPE, if t.amount > 0 { t.kind as i32 + 1 } else { 0 });
    }
    if m.tanks.is_some() {
        write_fluids(&mut e.nbt, &fluids);
    }
    let mut data = machine::menu_data(energy, shown, facing, active, tank, &fluids);
    if matches!(m.op, Op::Rotate(_)) {
        data.push(mode as i32);
    }
    if let Some((peak, rate)) = sun {
        // The Activator's rates in hundredths of a mB/t, after the tanks.
        data.extend([(rate * 100.0).round() as i32, (peak * 100.0).round() as i32]);
    }
    if !m.solar() {
        data.push(redstone.index());
        data.extend(up.map(|n| n as i32));
    }
    // The side config panel's data, last (`machine::data_side_config`).
    data.extend(crate::sideconfigs::menu_data(m, &e.nbt));
    if e.data != data {
        e.data = data;
    }
    active
}

/// Hoppers as on a furnace: the bottom takes the outputs; the top fills the
/// input, and the sides fill the buffer's slot, the extra input or, without
/// either, the input (Mekanism's side config is not ported).
pub fn container(m: &Machine) -> ModContainer {
    let second = m.buffer.map(|b| b.slot).or(m.extra);
    let side: Vec<usize> = second.or(m.input).into_iter().collect();
    let mut inputs: Vec<usize> = second.into_iter().collect();
    inputs.extend(m.input);
    // The tank item slots take items in through a side that reaches them (`sideconfigs::machine_items`);
    // the legacy faces below do not list them, so a machine without a saved config behaves as before.
    inputs.extend(m.tail_where_not_output());
    ModContainer {
        slots: m.all_slots(),
        faces: [m.outputs(), m.input.into_iter().collect(), side.clone(), side.clone(), side.clone(), side],
        inputs,
        outputs: m.item_outputs(),
        menu: Some(m.menu.to_owned()),
    }
}

pub fn screen(m: &Machine) -> NativeScreen {
    NativeScreen {
        width: machine::WIDTH,
        height: machine::HEIGHT,
        slots: m
            .slot_pos
            .iter()
            .map(|&p| Some(p))
            .chain((0..m.hidden).map(|_| None))
            .chain([machine::ENERGY_SLOT_POS, machine::UPGRADE_SLOT_POS, machine::UPGRADE_OUT_POS].into_iter().take(m.extra_slots()).map(Some))
            .chain(m.tail.iter().map(|s| Some(s.pos)))
            .collect(),
        inventory_y: machine::INVENTORY_Y,
        inventory_x: 8.0,
        own_labels: true,
        own_background: false,
        ..Default::default()
    }
}

/// The screen in Mekanism's layout: progress bar between input and output,
/// energy gauge right; with a chemical buffer, its gauge (and the infuser's
/// dump button). Amounts are in the tooltips (`machine::tooltip`).
pub fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent, m: &Machine) {
    let [x, y] = event.origin;
    let d = |i: usize| event.data.get(i).copied().unwrap_or(0);
    let (energy, progress) = (d(machine::DATA_ENERGY), d(machine::DATA_PROGRESS));
    let title = host.screen_title().unwrap_or_else(|| m.name.to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    let at = |[rx, ry, w, h]: [f32; 4]| [x + rx, y + ry, w, h];
    let installed = m.installed_from_data(event.data);
    if !m.solar() {
        let capacity = m.upgraded(&installed).capacity();
        gauge(host, event.batch, at(m.energy_gauge), energy as f32 / capacity as f32, 0xFF50C878);
    }
    let [px, py, pw, ph] = at(m.progress_bar);
    if pw > 0.0 {
        host.fill(event.batch, [px, py, pw, ph], 0xFF242A2F);
    }
    // The Activator's bar is the sun's share of its best rate; the others' is the operation's progress.
    let done = match m.tanks.filter(|_| m.solar()) {
        Some(t) => machine::sun_share(d(machine::data_extra(t)), d(machine::data_extra(t) + 1)),
        None => progress as f32 / m.ticks as f32,
    };
    if done > 0.0 && pw > 0.0 {
        host.fill(event.batch, [px + 1.0, py + 1.0, (pw - 2.0) * done, ph - 2.0], 0xFF3FA9F5);
    }
    if let Some(t) = m.tanks {
        for (i, rect) in t.gauges().enumerate() {
            let (amount, kind) = (d(machine::DATA_BUFFER + 2 * i), d(machine::DATA_BUFFER + 2 * i + 1));
            gauge(host, event.batch, at(rect), amount as f32 / t.tanks[i].max as f32, machine::fluid_look(kind).1);
        }
    }
    if let (Op::Rotate(button), Some(t)) = (m.op, m.tanks) {
        let [bx, by, bw, bh] = at(button);
        host.fill(event.batch, [bx, by, bw, bh], 0xFF262A2F);
        host.fill(event.batch, [bx + 1.0, by + 1.0, bw - 2.0, bh - 2.0], 0xFF4A6FA5);
        let label = machine::rotary_mode_name(d(machine::data_mode(t)) != 0);
        host.text(event.batch, label, [bx + 4.0, by + 4.0], 0xFFFFFF, true);
    }
    if let Some(b) = m.buffer {
        let (amount, kind) = (d(machine::DATA_BUFFER), d(machine::DATA_BUFFER_TYPE));
        let color = kind.checked_sub(1).and_then(|k| b.types.get(k as usize)).map_or(0, |t| t.2);
        gauge(host, event.batch, at(b.gauge), amount as f32 / b.max as f32, color);
        if let Some(dump) = b.dump {
            let [bx, by, bw, bh] = at(dump);
            host.fill(event.batch, [bx, by, bw, bh], 0xFF262A2F);
            host.fill(event.batch, [bx + 1.0, by + 1.0, bw - 2.0, bh - 2.0], 0xFFAF4141);
            host.text(event.batch, "x", [bx + 6.0, by + 2.0], 0xFFFFFF, true);
            host.text(event.batch, &format!("{energy} FE"), [x + 128.0, y + 6.0], 0x404040, false);
        }
    }
    host.text(event.batch, "Inventory", [x + 8.0, y + machine::INVENTORY_Y - 10.0], 0x404040, false);
    if !m.solar() {
        draw_controls(host, event, m, &installed, [x, y]);
    }
}

/// The redstone button and the installed upgrades, which are also the buttons that take one out.
fn draw_controls(host: &dyn ClientHost, event: &mut ScreenDrawEvent, m: &Machine, installed: &Installed, [x, y]: [f32; 2]) {
    let mode = Redstone::from_index(event.data.get(m.data_redstone()).copied().unwrap_or(0));
    let button = |host: &dyn ClientHost, event: &mut ScreenDrawEvent, [rx, ry, w, h]: [f32; 4], label: &str| {
        host.fill(event.batch, [x + rx, y + ry, w, h], 0xFF262A2F);
        host.fill(event.batch, [x + rx + 1.0, y + ry + 1.0, w - 2.0, h - 2.0], 0xFF4A6FA5);
        host.text(event.batch, label, [x + rx + 3.0, y + ry + 1.0], 0xFFFFFF, true);
    };
    button(host, event, machine::REDSTONE_BUTTON, &format!("RS:{}", &mode.label()[..1]));
    for kind in upgrade::KINDS.into_iter().filter(|k| m.supports(*k)) {
        button(host, event, machine::uninstall_button(kind), &format!("{}{}", &kind.label()[..1], installed[kind.index()]));
    }
}

/// The dump button empties (voids) the buffer, as Mekanism's; the Rotary
/// Condensentrator's mode button turns the operation round.
pub fn click(m: &Machine, at: [f32; 2]) -> Option<i32> {
    if !m.solar() {
        if machine::inside(machine::REDSTONE_BUTTON, at) {
            return Some(machine::BUTTON_REDSTONE);
        }
        if let Some(kind) = upgrade::KINDS.into_iter().find(|k| m.supports(*k) && machine::inside(machine::uninstall_button(*k), at)) {
            return Some(machine::BUTTON_UNINSTALL + kind.index() as i32);
        }
    }
    if let Op::Rotate(button) = m.op {
        return machine::inside(button, at).then_some(machine::BUTTON_MODE);
    }
    let dump = m.buffer.and_then(|b| b.dump)?;
    machine::inside(dump, at).then_some(infuser::BUTTON_DUMP)
}

pub fn button(m: &Machine, nbt: &mut Compound, id: i32) {
    if !m.solar() {
        if id == machine::BUTTON_REDSTONE {
            let next = Redstone::from_index(read_energy(nbt, REDSTONE)).next();
            write_int(nbt, REDSTONE, next.index());
        }
        if (machine::BUTTON_UNINSTALL..machine::BUTTON_UNINSTALL + upgrade::KINDS.len() as i32).contains(&id) {
            write_int(nbt, UNINSTALL, id - machine::BUTTON_UNINSTALL + 1);
        }
    }
    if m.buffer.is_some_and(|b| b.dump.is_some()) && id == infuser::BUTTON_DUMP {
        write_int(nbt, BUFFER, 0);
        write_int(nbt, BUFFER_TYPE, 0);
    }
    if matches!(m.op, Op::Rotate(_)) && id == machine::BUTTON_MODE {
        let mode = read_energy(nbt, MODE) != 0;
        write_int(nbt, MODE, !mode as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(block: &str) -> &'static Machine {
        machine::find(block).unwrap()
    }

    #[test]
    fn only_the_advanced_machines_take_chemical_upgrades() {
        for block in ["mekanism:purification_chamber", "mekanism:chemical_injection_chamber", "mekanism:chemical_dissolution_chamber"] {
            assert!(machine(block).supports(Upgrade::Chemical), "{block}");
        }
        for block in ["mekanism:crusher", "mekanism:osmium_compressor", "mekanism:metallurgic_infuser", "mekanism:chemical_oxidizer"] {
            assert!(!machine(block).supports(Upgrade::Chemical), "{block}");
        }
    }

    #[test]
    fn constant_use_machines_keep_the_total_whatever_the_speed() {
        // Osmium Compressor: no chemical upgrade, so the 200 base ticks' worth is spread over the fewer ticks.
        let base = machine("mekanism:osmium_compressor");
        let up = [8, 0, 0, 0];
        let m = base.upgraded(&up);
        assert!(m.ticks < base.ticks);
        let first = chemical_multiplier(base, &m, &up, 0, 0);
        assert_eq!(first, (base.ticks as u32 / m.ticks as u32).max(1));
        // No upgrades: one a tick.
        let m0 = base.upgraded(&[0; 4]);
        assert_eq!(chemical_multiplier(base, &m0, &[0; 4], 0, 0), 1);
    }

    #[test]
    fn advanced_machines_roll_the_poisson_use() {
        // At no upgrades the mean is 1: always small, never beyond 3 * ceil(1).
        let base = machine("mekanism:purification_chamber");
        let m = base.upgraded(&[0; 4]);
        for _ in 0..200 {
            assert!(chemical_multiplier(base, &m, &[0; 4], 0, 0) <= 3);
        }
    }
}
