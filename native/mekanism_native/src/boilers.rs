//! The host side of the Thermoelectric Boiler (M09): the master's water, steam
//! and heat in NBT, the valves' exchange with it, heat from Thermodynamic
//! Conductors, the screen. Rules and values are in `boiler.rs` (Mekanism's
//! `BoilerValidator`/`BoilerMultiblockData`), the structure in `multiblocks.rs`.
//!
//! The master holds water and steam as i64 (`mekanism_mb_water`/`_steam`), the
//! heat as a double (`mekanism_mb_heat`, Kelvin x heat capacity) and the values
//! the postcheck found (capacities, element count). A valve exposes two Horizon
//! tanks, water in (tank 0) and steam out (tank 1), and trades them with the
//! master each tick; in output mode (block state `active`) it pushes its steam
//! into the blocks beside it. The master's biome ambient temperature is kept in
//! `mekanism_mb_ambient` so the hooks without a host position can use it.

use mod_api::{ClientHost, Compound, Direction, Host, ModFluidTanks, ServerHost, Tag};

use crate::compat::{self, BlockEntityTickEvent, HostExt, ScreenDrawEvent, ServerExt};

use super::boiler::{self as b, Boiler, Layout};
use super::dynamic_tanks::{read_long, write_long};
use super::frequency::Tank;
use super::multiblock::Structure;
use super::multiblocks::read_pos;
use super::{cube, entangloporter, generator, generators, key, offset, read_energy, tank, write_int};

const WATER: &str = "mekanism_mb_water";
const STEAM: &str = "mekanism_mb_steam";
const HEAT: &str = "mekanism_mb_heat";
const HEAT_CAPACITY: &str = "mekanism_mb_heat_capacity";
const AMBIENT: &str = "mekanism_mb_ambient";
const WATER_VOLUME: &str = "mekanism_mb_water_volume";
const STEAM_VOLUME: &str = "mekanism_mb_steam_volume";
const ELEMENTS: &str = "mekanism_mb_elements";
const BOIL: &str = "mekanism_mb_boil";
const MAX_BOIL: &str = "mekanism_mb_max_boil";
/// A valve's own mode: 1 output steam, 0 input.
const VALVE_OUTPUT: &str = "mekanism_mb_valve_output";
const MASTER: &str = "mekanism_mb_master";

fn read_f64(nbt: &Compound, name: &'static str) -> Option<f64> {
    generators::read_double(nbt, name)
}

fn write_f64(nbt: &mut Compound, name: &'static str, v: f64) {
    let k = key(nbt, name);
    let tag = Tag::Double(v.to_bits());
    if nbt.get(&k) != Some(&tag) {
        nbt.insert(k, tag);
    }
}

fn ambient(nbt: &Compound) -> f64 {
    read_f64(nbt, AMBIENT).unwrap_or(generator::AMBIENT_TEMP)
}

fn read_layout(nbt: &Compound) -> Layout {
    Layout {
        water_volume: read_long(nbt, WATER_VOLUME),
        steam_volume: read_long(nbt, STEAM_VOLUME),
        elements: read_energy(nbt, ELEMENTS).max(0) as u32,
        disperser_y: 0,
    }
}

fn write_layout(nbt: &mut Compound, l: &Layout) {
    write_long(nbt, WATER_VOLUME, l.water_volume);
    write_long(nbt, STEAM_VOLUME, l.steam_volume);
    write_int(nbt, ELEMENTS, l.elements as i32);
}

/// The boiler's state; a missing heat means the ambient temperature (`BasicHeatCapacitor`).
fn read_boiler(nbt: &Compound) -> Boiler {
    let heat_capacity = read_f64(nbt, HEAT_CAPACITY).unwrap_or(0.0);
    Boiler {
        heat: read_f64(nbt, HEAT).unwrap_or(heat_capacity * ambient(nbt)),
        heat_capacity,
        water: read_long(nbt, WATER),
        steam: read_long(nbt, STEAM),
    }
}

fn write_boiler(nbt: &mut Compound, s: &Boiler) {
    write_f64(nbt, HEAT, s.heat);
    write_f64(nbt, HEAT_CAPACITY, s.heat_capacity);
    write_long(nbt, WATER, s.water);
    write_long(nbt, STEAM, s.steam);
}

pub(super) fn has_contents(nbt: &Compound) -> bool {
    let s = read_boiler(nbt);
    s.water > 0 || s.steam > 0 || s.heat_capacity > 0.0
}

/// What the members of a new structure carried (their caches), added up
/// (`MultiblockCache.merge`); heat and heat capacity add up so the temperature
/// is their weighted mean until `validated` sets the new capacity.
pub(super) fn merge(parts: &[Compound]) -> Compound {
    let mut sum = Boiler::default();
    for p in parts.iter().filter(|p| has_contents(p)) {
        let s = read_boiler(p);
        sum.heat += s.heat;
        sum.heat_capacity += s.heat_capacity;
        sum.water = sum.water.saturating_add(s.water);
        sum.steam = sum.steam.saturating_add(s.steam);
    }
    let mut out = Compound::new();
    if sum.heat_capacity > 0.0 || sum.water > 0 || sum.steam > 0 {
        write_boiler(&mut out, &sum);
    }
    out
}

pub(super) fn inherit(heir: &mut Compound, from: &Compound) {
    let merged = merge(&[heir.clone(), from.clone()]);
    write_boiler(heir, &read_boiler(&merged));
}

/// Drop the shared state (a member that is not the master holds none).
pub(super) fn clear(nbt: &mut Compound) {
    for name in [WATER, STEAM, WATER_VOLUME, STEAM_VOLUME] {
        write_long(nbt, name, 0);
    }
    for name in [HEAT, HEAT_CAPACITY, ELEMENTS, BOIL, MAX_BOIL] {
        let k = key(nbt, name);
        nbt.remove(&k);
    }
}

/// `BoilerValidator.postcheck`, reading the interior's blocks through `host`.
pub(super) fn layout(host: &dyn Host, s: &Structure) -> Result<Layout, &'static str> {
    b::layout(s, &|p| host.block(p))
}

/// `merge`, plus the layout `form` found, for `validated` to read.
pub(super) fn merge_with_layout(parts: &[Compound], l: &Layout) -> Compound {
    let mut out = merge(parts);
    write_layout(&mut out, l);
    out
}

/// The master's re-validation: the layout again (elements may have changed), and the elements' glow.
pub(super) fn revalidated(host: &mut dyn ServerHost, nbt: &mut Compound, s: &Structure) {
    if let Ok(l) = layout(&*host, s) {
        write_layout(nbt, &l);
    }
    show_elements(host, nbt, s);
}

/// After (re-)validation: the heat capacity from the shell (the heat follows with the
/// ambient temperature's worth), contents clamped to the stored layout's capacities.
pub(super) fn validated(nbt: &mut Compound, s: &Structure) {
    let l = read_layout(nbt);
    let mut state = read_boiler(nbt);
    let capacity = b::heat_capacity(s.shell.len());
    if read_f64(nbt, HEAT_CAPACITY).is_none() {
        state.heat = capacity * ambient(nbt);
    } else if state.heat_capacity != capacity {
        state.heat = b::resize_heat(state.heat, state.heat_capacity, capacity, ambient(nbt));
    }
    state.heat_capacity = capacity;
    state.water = state.water.min(l.water_capacity());
    state.steam = state.steam.min(l.steam_capacity());
    write_boiler(nbt, &state);
}

/// The elements glow while the boiler is at boiling temperature (upstream's `hotMap`).
/// Set on re-validation, every 20 ticks.
pub(super) fn show_elements(host: &mut dyn ServerHost, nbt: &Compound, s: &Structure) {
    let want = if read_boiler(nbt).hot() { "true" } else { "false" };
    for &p in &s.interior {
        if host.block(p) == b::ELEMENT && host.block_property(p, "active").as_deref() != Some(want) {
            host.set_block_property_at(p, "active", want);
        }
    }
}

fn output(nbt: &Compound) -> bool {
    matches!(nbt.get(&key(nbt, VALVE_OUTPUT)), Some(Tag::Byte(1)))
}

pub(super) fn menu_data(nbt: &Compound, formed: bool, valve: Option<&Compound>) -> [i32; b::DATA_LEN] {
    b::menu_data(&b::Menu {
        boiler: read_boiler(nbt),
        layout: read_layout(nbt),
        boil_rate: read_energy(nbt, BOIL).max(0) as i64,
        max_boil: read_energy(nbt, MAX_BOIL).max(0) as i64,
        output: valve.is_some_and(output),
        formed,
    })
}

/// The master's tick: environment loss and boiling (`BoilerMultiblockData.tick`),
/// then its own screen data.
pub(super) fn master_tick(host: &mut dyn ServerHost, pos: [i32; 3], nbt: &mut Compound, data: &mut Vec<i32>, is_valve: bool) {
    let amb = generator::ambient_temp(generator::climate(host.biome(pos).as_deref()).0 as f64);
    if read_f64(nbt, AMBIENT) != Some(amb) {
        write_f64(nbt, AMBIENT, amb);
    }
    let mut state = read_boiler(nbt);
    let t = b::tick(&mut state, &read_layout(nbt), amb);
    write_boiler(nbt, &state);
    write_int(nbt, BOIL, t.boil_rate.min(i32::MAX as i64) as i32);
    write_int(nbt, MAX_BOIL, t.max_boil.min(i32::MAX as i64) as i32);
    let nbt: &Compound = nbt;
    let want = menu_data(nbt, true, is_valve.then_some(nbt)).to_vec();
    if *data != want {
        *data = want;
    }
}

/// A valve's tick: trade its buffers with the master and, in output mode, push the
/// steam buffer into the neighbours. (The master is the lowest corner, always a casing.)
pub(super) fn member_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, master: [i32; 3]) {
    if &*event.entity.id != b::VALVE || master == event.pos {
        return;
    }
    let Some(m) = host.mod_block_entity(master) else { return };
    let master_nbt = m.nbt.clone();
    let (mut state, l) = (read_boiler(&master_nbt), read_layout(&master_nbt));
    let state0 = state;
    let [water, steam] = entangloporter::read_tanks(&event.entity.nbt);
    let (mut w, mut s) = (if water.kind.as_deref() == Some(b::WATER) { water.amount } else { 0 }, steam.amount);
    let out = output(&event.entity.nbt);
    b::valve_exchange(&mut w, &mut s, &mut state, &l, out);
    if out && s > 0 {
        let offer = s.min(i32::MAX as i64) as i32;
        let mut left = offer;
        for dir in 0..6 {
            if left <= 0 {
                break;
            }
            let refused = host.fluid_insert(offset(event.pos, dir), Direction::ALL[cube::opposite(dir)], b::STEAM, left);
            left = refused.clamp(0, left);
        }
        s -= (offer - left) as i64;
    }
    let tanks = [
        Tank { kind: Some(b::WATER.to_owned()), amount: w },
        Tank { kind: Some(b::STEAM.to_owned()), amount: s },
    ];
    entangloporter::write_tanks(&mut event.entity.nbt, &tanks);
    if state != state0 {
        host.change_mod_block_entity(master, &mut |m| write_boiler(&mut m.nbt, &state));
    }
}

/// The valve's tanks: water in on every side, steam out on every side.
pub(super) fn fluids() -> ModFluidTanks {
    compat::fluid_tanks(vec![b::BUFFER, b::BUFFER], std::array::from_fn(|_| vec![0, 1]), vec![0], vec![1])
}

/// The valve's water tank takes only water, its steam tank nothing from outside.
pub(super) fn accepts(block: &str, tank: u32, fluid: &str) -> bool {
    block != b::VALVE || (tank == 0 && fluid == b::WATER)
}

/// The formed boiler a neighbour at `pos` belongs to: its master's position.
pub(super) fn heat_master(host: &mut dyn ServerHost, pos: [i32; 3]) -> Option<[i32; 3]> {
    if !b::DEF.is_member(&host.block(pos)) {
        return None;
    }
    let e = host.mod_block_entity(pos)?;
    read_pos(&e.nbt, MASTER)
}

/// One conductor side against the boiler (`simulateAdjacent` both ways): heat flows
/// to the colder of the two.
pub(super) fn conduct(nbt: &mut Compound, cell: &mut super::transmitter::Cell) {
    let mut state = read_boiler(nbt);
    if state.heat_capacity <= 0.0 {
        return;
    }
    let mut boiler = state.cell();
    if cell.conduct_into(&mut boiler) + boiler.conduct_into(cell) > 0.0 {
        state.heat = boiler.heat;
        write_f64(nbt, HEAT, state.heat);
    }
}

pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent) {
    let [x, y] = event.origin;
    let data = event.data;
    let title = host.screen_title().unwrap_or_else(|| "Thermoelectric Boiler".to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    let inventory = [x + 8.0, y + tank::INVENTORY_Y - 10.0];
    if data.get(b::DATA_FORMED).copied().unwrap_or(0) == 0 {
        host.text(event.batch, "Not part of a formed structure", [x + 8.0, y + 24.0], 0xAA3333, false);
        host.text(event.batch, "Inventory", inventory, 0x404040, false);
        return;
    }
    for (i, line) in b::lines(data).iter().enumerate() {
        host.text(event.batch, line, [x + 8.0, y + 17.0 + 10.0 * i as f32], 0x333333, false);
    }
    if event.block == b::VALVE {
        let [bx, by, bw, bh] = b::MODE_BUTTON;
        let out = data.get(b::DATA_MODE).copied().unwrap_or(0) != 0;
        host.fill(event.batch, [x + bx, y + by, bw, bh], 0xFF262A2F);
        host.fill(event.batch, [x + bx + 1.0, y + by + 1.0, bw - 2.0, bh - 2.0], if out { 0xFFAF4141 } else { 0xFF3E7BB6 });
        host.text(event.batch, &format!("Valve: {}", b::mode_name(out)), [x + bx + 5.0, y + by + 3.0], 0xFFFFFF, true);
        // The button takes the "Inventory" label's place.
        return;
    }
    host.text(event.batch, "Inventory", inventory, 0x404040, false);
}

/// The mode button of a valve screen (the casing has none).
pub(super) fn button_at(block: &str, at: [f32; 2]) -> Option<i32> {
    (block == b::VALVE && super::machine::inside(b::MODE_BUTTON, at)).then_some(b::BUTTON_MODE)
}

/// The valve toggles between input and output steam; block state `active` shows it.
pub(super) fn button(host: &mut dyn ServerHost, pos: [i32; 3], nbt: &mut Compound, data: &mut Vec<i32>, id: i32) {
    if id != b::BUTTON_MODE || host.block(pos) != b::VALVE {
        return;
    }
    let k = key(nbt, VALVE_OUTPUT);
    let next = !output(nbt);
    nbt.insert(k, Tag::Byte(next as i8));
    if let Some(slot) = data.get_mut(b::DATA_MODE) {
        *slot = next as i32;
    }
    host.set_block_property_at(pos, "active", if next { "true" } else { "false" });
}
