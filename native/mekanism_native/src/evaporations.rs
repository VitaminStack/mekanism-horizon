//! The host side of the Thermal Evaporation Plant (M09): the controller's
//! contents, temperature and recipe ticks in NBT, the valves' exchange with it,
//! heat from adjacent Thermodynamic Conductors, the solar bonus and the screen.
//! Rules and values are in `evaporation.rs` (Mekanism's
//! `EvaporationMultiblockData`), the structure in `multiblocks.rs`.
//!
//! The controller is always the master (`Structure::master` prefers it). It
//! keeps the input and output tanks as i64 amounts, the temperature in Kelvin
//! and the recipe progress. Every valve has two Horizon tanks: tank 0 (32 B) takes
//! input from pipes, tank 1 (1 B) is refilled from the output tank for pipes to drain.
//! Upstream keeps nothing in the casing either (`persists` is false for fluid
//! and heat), so there is no cache to merge or hand over when blocks break:
//! contents survive only in the controller.

use mod_api::{ClientHost, Compound, Host, ModFluidTanks, ServerHost, Tag};

use crate::compat::{self, BlockEntityTickEvent, HostExt, ScreenDrawEvent, ServerExt};

use super::dynamic_tank::{self as dt, Mode, Stored};
use super::dynamic_tanks::{read_long, write_long};
use super::evaporation as ev;
use super::machine::Fluid;
use super::multiblock::Structure;
use super::multiblocks::{self, read_pos};
use super::transmitter::{self, Cell, Kind};
use super::{chemicals, gauge, generator, generators, key, offset, process, tank};

const INPUT_FLUID: &str = "mekanism_evap_input_fluid";
const INPUT: &str = "mekanism_evap_input";
const OUTPUT_FLUID: &str = "mekanism_evap_output_fluid";
const OUTPUT: &str = "mekanism_evap_output";
const CAPACITY: &str = "mekanism_evap_capacity";
const HEIGHT: &str = "mekanism_evap_height";
const TEMP: &str = "mekanism_evap_temp";
const PROGRESS: &str = "mekanism_evap_progress";

fn read_stored(nbt: &Compound, fluid: &'static str, amount: &'static str) -> Stored {
    let id = match nbt.get(&key(nbt, fluid)) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    };
    Stored::new(id, read_long(nbt, amount))
}

fn write_stored(nbt: &mut Compound, fluid: &'static str, amount: &'static str, s: &Stored) {
    write_long(nbt, amount, s.amount);
    let k = key(nbt, fluid);
    match &s.fluid {
        Some(f) if s.amount > 0 => {
            let tag = Tag::String(f.as_str().into());
            if nbt.get(&k) != Some(&tag) {
                nbt.insert(k, tag);
            }
        }
        _ => {
            nbt.remove(&k);
        }
    }
}

fn read_int(nbt: &Compound, name: &'static str) -> i32 {
    match nbt.get(&key(nbt, name)) {
        Some(Tag::Int(v)) => *v,
        _ => 0,
    }
}

fn write_int(nbt: &mut Compound, name: &'static str, v: i32) {
    let k = key(nbt, name);
    if nbt.get(&k) != Some(&Tag::Int(v)) {
        nbt.insert(k, Tag::Int(v));
    }
}

fn write_temp(nbt: &mut Compound, t: f64) {
    let k = key(nbt, TEMP);
    let tag = Tag::Double(t.to_bits());
    if nbt.get(&k) != Some(&tag) {
        nbt.insert(k, tag);
    }
}

/// `HeatAPI.getAmbientTemp` at `pos` (upstream averages the structure's eight corners).
fn biome_temp(host: &dyn Host, pos: [i32; 3]) -> f64 {
    generator::ambient_temp(generator::climate(host.biome(pos).as_deref()).0 as f64)
}

/// After (re-)validation: input capacity from the volume, the height, contents clamped.
pub(super) fn validated(nbt: &mut Compound, s: &Structure) {
    let capacity = ev::input_capacity(s.volume());
    write_long(nbt, CAPACITY, capacity);
    write_int(nbt, HEIGHT, s.size()[1]);
    let mut input = read_stored(nbt, INPUT_FLUID, INPUT);
    if input.amount > capacity {
        input.amount = capacity;
        write_stored(nbt, INPUT_FLUID, INPUT, &input);
    }
}

/// `getActiveSolars`: Advanced Solar Generators on the four top corners that see the sun
/// (the generator's own rule: at least five of the nine spots over its panel).
fn active_solars(host: &dyn Host, lo: [i32; 3], hi: [i32; 3]) -> u32 {
    let dimension = host.dimension();
    let sky_light = dimension != "minecraft:the_nether" && dimension != "minecraft:the_end";
    let (rain, thunder) = host.weather();
    let darkness = generator::sky_darkness(host.day_time(), rain, thunder);
    if !generator::sees_sun(sky_light, darkness, 15) {
        return 0;
    }
    let corners = [[lo[0], hi[1], lo[2]], [hi[0], hi[1], lo[2]], [lo[0], hi[1], hi[2]], [hi[0], hi[1], hi[2]]];
    corners
        .into_iter()
        .filter(|&c| host.block(c) == generator::ADVANCED_SOLAR)
        .filter(|&c| {
            (-1..=1).flat_map(|x| (-1..=1).map(move |z| [c[0] + x, c[1] + 3, c[2] + z])).filter(|&p| host.light(p).1 >= 15).count() > 4
        })
        .count() as u32
}

/// The controller's tick: environment, recipe, menu data.
pub(super) fn master_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent) {
    let pos = event.pos;
    let biome = biome_temp(&*host, pos);
    let entity = &mut **event.entity; // one DerefMut to the fields, so nbt and data borrow apart
    let nbt = &mut entity.nbt;
    let height = read_int(nbt, HEIGHT);
    let (Some(lo), Some(hi)) = (read_pos(nbt, multiblocks::MIN), read_pos(nbt, multiblocks::MAX)) else { return };
    let solars = active_solars(&*host, lo, hi);
    let temp = generators::read_double(nbt, TEMP).unwrap_or(biome);
    let (temp, _loss) = ev::environment(temp, solars, biome);
    let m = ev::multiplier(temp, height);
    let mut input = read_stored(nbt, INPUT_FLUID, INPUT);
    let mut output = read_stored(nbt, OUTPUT_FLUID, OUTPUT);
    let mut progress = read_int(nbt, PROGRESS);
    let running = ev::process(&mut input, &mut output, m, &mut progress);
    write_temp(nbt, temp);
    write_stored(nbt, INPUT_FLUID, INPUT, &input);
    write_stored(nbt, OUTPUT_FLUID, OUTPUT, &output);
    write_int(nbt, PROGRESS, progress);
    let gain = if running { ev::gain(m) } else { 0.0 };
    let data = ev::menu_data(&input, read_long(nbt, CAPACITY), &output, temp, gain, height).to_vec();
    if entity.data != data {
        entity.data = data;
    }
}

/// A block's or valve's tick: heat exchange with adjacent conductors (upstream
/// `simulateAdjacent`; the controller does none), and a valve's tank exchange.
pub(super) fn member_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, master: [i32; 3]) {
    let pos = event.pos;
    if master == pos {
        return;
    }
    let biome = biome_temp(&*host, pos);
    // Everything needed from the master, read before the host is borrowed again.
    let Some((height, temp0, input_capacity, mut input, mut output)) = host.mod_block_entity(master).map(|m| {
        (
            read_int(&m.nbt, HEIGHT),
            generators::read_double(&m.nbt, TEMP).unwrap_or(biome),
            read_long(&m.nbt, CAPACITY),
            read_stored(&m.nbt, INPUT_FLUID, INPUT),
            read_stored(&m.nbt, OUTPUT_FLUID, OUTPUT),
        )
    }) else {
        return;
    };
    let capacity = ev::heat_capacity(height);
    if capacity <= 0.0 {
        return;
    }
    let mut plant = Cell { heat: temp0 * capacity, capacity, inverse_conduction: ev::INVERSE_CONDUCTION, inverse_insulation: 0.0 };
    for dir in 0..6 {
        host.change_mod_block_entity(offset(pos, dir), &mut |c| {
            if let Some(t) = transmitter::tier_of(&c.id).filter(|t| t.kind == Kind::Conductor) {
                let mut conductor = Cell::conductor(t, generators::read_double(&c.nbt, generators::HEAT), biome);
                if conductor.conduct_into(&mut plant) + plant.conduct_into(&mut conductor) > 0.0 {
                    let k = key(&c.nbt, generators::HEAT);
                    c.nbt.insert(k, Tag::Double(conductor.heat.to_bits()));
                }
            }
        });
    }
    let temp = plant.temperature();

    let (input0, output0) = (input.clone(), output.clone());
    if &*event.entity.id == ev::VALVE {
        let tanks = process::read_fluids(&event.entity.nbt, 2);
        let mut buffer_in = Stored::new(tanks[0].id.clone(), tanks[0].amount as i64);
        let mut buffer_out = Stored::new(tanks[1].id.clone(), tanks[1].amount as i64);
        let (in0, out0) = (buffer_in.clone(), buffer_out.clone());
        // The input tank only takes recipe inputs (`containsRecipe`).
        if buffer_in.fluid.as_deref().and_then(ev::recipe).is_some() {
            dt::exchange(&mut buffer_in, &mut input, input_capacity, ev::BUFFER, Mode::Fill);
        }
        dt::exchange(&mut buffer_out, &mut output, ev::OUTPUT_CAPACITY, ev::OUTPUT_BUFFER, Mode::Empty);
        if buffer_in != in0 || buffer_out != out0 {
            let fluid = |s: &Stored| Fluid { id: s.fluid.clone(), amount: s.amount.clamp(0, i32::MAX as i64) as i32 };
            process::write_fluids(&mut event.entity.nbt, &[fluid(&buffer_in), fluid(&buffer_out)]);
        }
    }
    if temp != temp0 || input != input0 || output != output0 {
        host.change_mod_block_entity(master, &mut |m| {
            if temp != temp0 {
                write_temp(&mut m.nbt, temp);
            }
            write_stored(&mut m.nbt, INPUT_FLUID, INPUT, &input);
            write_stored(&mut m.nbt, OUTPUT_FLUID, OUTPUT, &output);
        });
    }
}

/// A valve's two tanks, reached from every side: 0 takes input, 1 gives output.
pub(super) fn fluids() -> ModFluidTanks {
    compat::fluid_tanks(vec![ev::BUFFER, ev::OUTPUT_BUFFER], std::array::from_fn(|_| vec![0, 1]), vec![0], vec![1])
}

pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent) {
    let [x, y] = event.origin;
    let data = event.data;
    let title = host.screen_title().unwrap_or_else(|| "Thermal Evaporation Controller".to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    let at = |i: usize| data.get(i).copied().unwrap_or(0);
    if at(ev::DATA_FORMED) == 0 {
        host.text(event.batch, "Not part of a formed structure", [x + 8.0, y + 24.0], 0xAA3333, false);
        host.text(event.batch, "Inventory", [x + 8.0, y + tank::INVENTORY_Y - 10.0], 0x404040, false);
        return;
    }
    let color = |kind: i32| (kind as usize).checked_sub(1).and_then(chemicals::entry).map_or(0, |e| e.1);
    let input = dt::read_long(data, ev::DATA_INPUT) as f32;
    let capacity = dt::read_long(data, ev::DATA_INPUT_CAPACITY).max(1) as f32;
    let [gx, gy, gw, gh] = ev::INPUT_GAUGE;
    gauge(host, event.batch, [x + gx, y + gy, gw, gh], input / capacity, color(at(ev::DATA_INPUT_KIND)));
    let [gx, gy, gw, gh] = ev::OUTPUT_GAUGE;
    let output = at(ev::DATA_OUTPUT) as f32 / ev::OUTPUT_CAPACITY as f32;
    gauge(host, event.batch, [x + gx, y + gy, gw, gh], output, color(at(ev::DATA_OUTPUT_KIND)));
    host.text(event.batch, &format!("Temp: {} K", at(ev::DATA_TEMP)), [x + 32.0, y + 20.0], 0x333333, false);
    host.text(event.batch, &ev::gain_text(data), [x + 32.0, y + 31.0], 0x333333, false);
    host.text(event.batch, &format!("Height: {}", at(ev::DATA_HEIGHT)), [x + 32.0, y + 42.0], 0x404040, false);
    host.text(event.batch, "Inventory", [x + 8.0, y + tank::INVENTORY_Y - 10.0], 0x404040, false);
}
