//! The host side of Mechanical Pipes, Pressurized Tubes, Thermodynamic
//! Conductors (M06) and Universal Cables (M03): the tick, the tank and the
//! connection arms. Their Horizon-free rules and values are in `transmitter.rs`.
//!
//! A cable is a block entity with one Horizon energy buffer
//! (`block_entity_energy`, saved as `energy`) that takes energy on every side
//! and gives none through the capability: it moves its own energy on each tick
//! with `transmitter::distribute`, into end points and levelling into other
//! cables through `give`, the call generators and cubes use. Other mods' blocks
//! cannot be reached (docs/upstream/horizon-energy-host.md).
//!
//! A pipe or tube is a block entity with one Horizon block-entity tank
//! (`block_entity_fluids`, API 54) that takes only its own family
//! (`block_entity_accepts_fluid`) and offers nothing to neighbours that ask;
//! it pushes into emptier neighbours itself with `fluid_insert`. A conductor
//! keeps its heat in `mekanism_heat` (the Heat Generator's key) and trades it
//! with neighbours through `change_mod_block_entity`, as the energy cubes do.
//! The six boolean block states `down`..`east` show an arm to every
//! neighbour the block joins; they are set from the tick.

use mod_api::{Direction, ModEnergyBuffer, ModFluidTanks, ServerHost, Tag};

use crate::compat::{self, BlockEntityTickEvent, HostExt, ServerExt};

use super::{acceptor, boiler, boilers, cube, energy, generator, generators, give, induction, key, offset, read_energy, tank, tanks, transmitter, write_int, ENERGY};
use transmitter::{Cell, Kind, Link, Neighbour, Port, Tier};

/// The conductor's heat in Kelvin times its capacity (1), a `Tag::Double`.
const HEAT: &str = generators::HEAT;

fn direction(dir: usize) -> Direction {
    Direction::ALL[dir]
}

/// One tank of the tier's capacity, reached from every side; neighbours may
/// fill it but not empty it (a pipe moves its own contents).
pub(super) fn fluids(t: &Tier) -> ModFluidTanks {
    compat::fluid_tanks(vec![t.capacity], std::array::from_fn(|_| vec![0]), vec![0], Vec::new())
}

/// A cable's buffer: its tier's capacity, any amount in on every side, nothing
/// out through the capability (the cable pushes by itself).
pub(super) fn energy_buffer(t: &Tier) -> Option<ModEnergyBuffer> {
    (t.kind == Kind::Cable).then(|| ModEnergyBuffer {
        capacity: t.capacity,
        max_insert: t.rate,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    })
}

/// Whether the neighbour at `dir` gets an arm: another transmitter of the
/// kind, a block with a tank (pipes and tubes) or a Heat Generator (conductors).
fn connects(host: &mut dyn ServerHost, pos: [i32; 3], dir: usize, t: &Tier) -> bool {
    let np = offset(pos, dir);
    let block = host.block(np);
    if t.joins(&block) {
        return true;
    }
    match t.kind {
        Kind::Conductor => block == generator::HEAT || boiler::DEF.is_member(&block),
        // Cubes, machines and pumps: what `energy::acceptor` knows; and Induction Ports.
        Kind::Cable => block == induction::PORT || energy::acceptor(&block, &[0; 3]).is_some(),
        Kind::Pipe | Kind::Tube => {
            let dimension = host.dimension();
            // A tank of the other family (a fluid tank next to a tube) gets no arm.
            tank::tier_of(&block).is_none_or(|b| Some(b.family) == t.family())
                && host
                    .fluid_tanks(dimension, np, direction(cube::opposite(dir)))
                    .is_some_and(|tanks| !tanks.is_empty())
        }
    }
}

/// Sets each arm's block state, only where it changed.
fn show_arms(host: &mut dyn ServerHost, pos: [i32; 3], t: &Tier) {
    for dir in 0..6 {
        let want = if connects(host, pos, dir, t) { "true" } else { "false" };
        if host.block_property(pos, cube::DIR_NAMES[dir]).as_deref() != Some(want) {
            host.set_block_property_at(pos, cube::DIR_NAMES[dir], want);
        }
    }
}

/// One tick of any of the three kinds.
pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, t: &Tier) {
    show_arms(host, event.pos, t);
    match t.kind {
        Kind::Conductor => heat_tick(host, event, t),
        Kind::Cable => energy_tick(host, event, t),
        Kind::Pipe | Kind::Tube => push_tick(host, event, t),
    }
}

/// Offers the buffer to the emptier neighbours (`transmitter::push_plan`).
fn push_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, t: &Tier) {
    let pos = event.pos;
    let (fluid, amount) = tanks::read_fluid(&event.entity.nbt);
    let Some(id) = fluid.filter(|_| amount > 0) else { return };
    let dimension = host.dimension().to_owned();
    let mut neighbours = Vec::new();
    for dir in 0..6 {
        let Some(tanks) = host.fluid_tanks(&dimension, offset(pos, dir), direction(cube::opposite(dir))) else {
            continue;
        };
        // Only the tanks that could take this fluid count.
        let (mut held, mut capacity) = (0, 0);
        for tank in tanks.iter().filter(|tk| tk.fluid.as_deref().is_none_or(|f| f == id)) {
            held += tank.amount;
            capacity += tank.capacity;
        }
        if capacity > 0 {
            neighbours.push(Neighbour { dir, amount: held, capacity, sink: !t.joins(&host.block(offset(pos, dir))) && dir != cube::UP });
        }
    }
    let mut left = amount;
    for (dir, offer) in transmitter::push_plan(amount, t.capacity, t.rate, &neighbours) {
        let refused = host.fluid_insert(offset(pos, dir), direction(cube::opposite(dir)), &id, offer);
        left -= (offer - refused).clamp(0, offer);
    }
    tanks::write_fluid(&mut event.entity.nbt, Some(&id), left);
}

/// Pushes the cable's energy out: first to end points, then levelling into
/// neighbouring cables. Neighbours are read as they are now and given to
/// through `give`, which answers what they really took; only that leaves.
fn energy_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, t: &Tier) {
    let pos = event.pos;
    let stored = read_energy(&event.entity.nbt, ENERGY).clamp(0, t.capacity);
    // Saved amounts outside the buffer (a lower tier's capacity) are clamped once.
    write_int(&mut event.entity.nbt, ENERGY, stored);
    if stored <= 0 {
        return;
    }
    let mut ports = Vec::new();
    for dir in 0..6 {
        let Some(other) = host.mod_block_entity(offset(pos, dir)) else { continue };
        let amount = read_energy(&other.nbt, ENERGY);
        if let Some(o) = transmitter::tier_of(&other.id).filter(|o| o.kind == Kind::Cable) {
            ports.push(Port { dir, link: Link::Cable, amount, capacity: o.capacity });
        } else if let Some(a) = acceptor(&other.id, &other.nbt) {
            ports.push(Port { dir, link: Link::Sink, amount, capacity: a.capacity });
        }
    }
    let moved = transmitter::distribute(stored, t.capacity, t.rate, &ports, &mut |dir, budget| {
        give(host, pos, dir, budget, budget)
    });
    write_int(&mut event.entity.nbt, ENERGY, stored - moved);
}

fn write_heat(nbt: &mut mod_api::Compound, heat: f64) {
    let k = key(nbt, HEAT);
    let tag = Tag::Double(heat.to_bits());
    if nbt.get(&k) != Some(&tag) {
        nbt.insert(k, tag);
    }
}

/// `ITileHeatHandler.simulate` for one conductor: heat to each warmer-than-the-
/// neighbour side (conductors and Heat Generators; a generator that is warmer
/// than the conductor warms it too), then the loss to the air.
fn heat_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, t: &Tier) {
    let pos = event.pos;
    let ambient = generator::ambient_temp(generator::climate(host.biome(pos).as_deref()).0 as f64);
    let mut cell = Cell::conductor(t, generators::read_double(&event.entity.nbt, HEAT), ambient);
    for dir in 0..6 {
        // A formed Thermoelectric Boiler: its heat lives in the master, not the touched casing.
        if let Some(master) = boilers::heat_master(host, offset(pos, dir)) {
            host.change_mod_block_entity(master, &mut |m| boilers::conduct(&mut m.nbt, &mut cell));
            continue;
        }
        host.change_mod_block_entity(offset(pos, dir), &mut |m| {
            if let Some(other) = transmitter::tier_of(&m.id).filter(|o| o.kind == Kind::Conductor) {
                let mut sink = Cell::conductor(other, generators::read_double(&m.nbt, HEAT), ambient);
                if cell.conduct_into(&mut sink) > 0.0 {
                    write_heat(&mut m.nbt, sink.heat);
                }
            } else if m.id == generator::HEAT {
                let heat = generators::read_double(&m.nbt, HEAT).unwrap_or(generator::HEAT_CAPACITY * ambient);
                let mut source = Cell::generator(heat);
                let moved = cell.conduct_into(&mut source) + source.conduct_into(&mut cell);
                if moved > 0.0 {
                    write_heat(&mut m.nbt, source.heat);
                }
            }
        });
    }
    cell.environment(ambient);
    write_heat(&mut event.entity.nbt, cell.heat);
}
