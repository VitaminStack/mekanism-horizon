//! The host side of the Supercritical Phase Shifter (M10): the master's state in NBT, the ports'
//! exchange with it, the coils, the screens. Shape and process are in `sps.rs`, the structure's
//! links in `multiblocks.rs`.
//!
//! - The master (the lowest casing on a frame position) holds the polonium and antimatter tanks, the
//!   progress (`mekanism_mb_sps_*`) and the energy the ports delivered since its last tick
//!   (`RECEIVED`), which its tick spends (`SPSMultiblockData.tick`).
//! - An SPS Port keeps two Horizon tanks: polonium in (tank 0) and an output tank (tank 1) that stays
//!   empty and only lets pipes connect. In input mode (block state `active` false, upstream's
//!   blockstate) it empties tank 0 into the master each tick; in output mode it pushes the master's
//!   antimatter into the blocks beside it (upstream emits from the multiblock's tank through the
//!   output ports). Horizon's fluid filter has no position, so a port takes polonium in either mode
//!   and holds it in output mode.
//! - A port with a Supercharged Coil right behind it hands all its energy to the master each tick
//!   while the SPS can work (`TileEntitySPSPort.onUpdateServer`); a port without a coil keeps it.
//!   Horizon's energy faces are per block type: a port takes energy in either mode (upstream only in
//!   input mode).
//! - When the SPS forms, each coil is turned toward its port (block state `facing`; upstream the
//!   placer's clicked face).
//! - The port's mode is a button on its screen (upstream: sneak right click).

use mod_api::{ClientHost, Compound, Direction, Host, ModEnergyBuffer, ModFluidTanks, ServerHost, Tag};

use crate::compat::{self, BlockEntityTickEvent, HostExt, NativeScreen, ScreenDrawEvent, ServerExt};

use super::dynamic_tanks::{read_long, write_long};
use super::frequency::Tank;
use super::generators::read_double;
use super::multiblock::{Pos, Structure};
use super::multiblocks::{read_pos, MAX, MIN};
use super::sps::{self as sp, Sps};
use super::turbines::{read_fluids, write_fluids};
use super::{cube, key, machine, offset, read_energy, write_int, ENERGY};

const INPUT: &str = "mekanism_mb_sps_input";
const OUTPUT: &str = "mekanism_mb_sps_output";
const PROCESSED: &str = "mekanism_mb_sps_processed";
const PROGRESS: &str = "mekanism_mb_sps_progress";
/// FE the ports delivered since the master's last tick.
const RECEIVED: &str = "mekanism_mb_sps_received";
/// The last tick's energy and polonium processed, for the screens.
const LAST_RECEIVED: &str = "mekanism_mb_sps_last_received";
const LAST_PROCESSED: &str = "mekanism_mb_sps_last_processed";
const COILS: &str = "mekanism_mb_sps_coils";

const TANK_INPUT: usize = 0;

fn write_f64(nbt: &mut Compound, name: &'static str, v: f64) {
    let k = key(nbt, name);
    if v == 0.0 {
        nbt.remove(&k);
        return;
    }
    let tag = Tag::Double(v.to_bits());
    if nbt.get(&k) != Some(&tag) {
        nbt.insert(k, tag);
    }
}

fn read_sps(nbt: &Compound) -> Sps {
    Sps {
        input: read_long(nbt, INPUT).clamp(0, sp::INPUT_CAPACITY),
        output: read_long(nbt, OUTPUT).clamp(0, sp::OUTPUT_CAPACITY),
        input_processed: read_long(nbt, PROCESSED).clamp(0, sp::INPUT_PER_ANTIMATTER - 1),
        progress: read_double(nbt, PROGRESS).unwrap_or(0.0).clamp(0.0, 1.0),
    }
}

fn write_sps(nbt: &mut Compound, s: &Sps) {
    write_long(nbt, INPUT, s.input);
    write_long(nbt, OUTPUT, s.output);
    write_long(nbt, PROCESSED, s.input_processed);
    write_f64(nbt, PROGRESS, s.progress);
}

pub(super) fn has_contents(nbt: &Compound) -> bool {
    let s = read_sps(nbt);
    s.input > 0 || s.output > 0 || s.input_processed > 0
}

/// What the members of a new structure carried (`MultiblockCache.merge`): the tanks add up to their
/// capacities, the polonium processed toward the next antimatter and the progress are the highest.
pub(super) fn merge(parts: &[Compound]) -> Compound {
    let mut sum = Sps::default();
    for p in parts.iter().filter(|p| has_contents(p)) {
        let s = read_sps(p);
        sum.input = (sum.input + s.input).min(sp::INPUT_CAPACITY);
        sum.output = (sum.output + s.output).min(sp::OUTPUT_CAPACITY);
        sum.input_processed = sum.input_processed.max(s.input_processed);
        sum.progress = sum.progress.max(s.progress);
    }
    let mut out = Compound::new();
    write_sps(&mut out, &sum);
    out
}

pub(super) fn inherit(heir: &mut Compound, from: &Compound) {
    let merged = merge(&[heir.clone(), from.clone()]);
    write_sps(heir, &read_sps(&merged));
}

/// Drop the shared state (a member that is not the master holds none).
pub(super) fn clear(nbt: &mut Compound) {
    for name in [INPUT, OUTPUT, PROCESSED, PROGRESS, RECEIVED, LAST_RECEIVED, LAST_PROCESSED, COILS] {
        let k = key(nbt, name);
        nbt.remove(&k);
    }
}

/// After (re-)validation: the number of coils, for the screen.
pub(super) fn validated(nbt: &mut Compound, s: &Structure) {
    write_long(nbt, COILS, s.interior.len() as i64);
}

/// A new structure: each coil faces away from its port, into the SPS.
pub(super) fn formed(host: &mut dyn ServerHost, s: &Structure) {
    for &port in &s.valves {
        let Some(d) = sp::inward(port, s.min, s.max) else { continue };
        let Some(dir) = cube::OFFSETS.iter().position(|o| *o == d) else { continue };
        let coil = offset(port, dir);
        if host.block(coil) == sp::COIL && host.block_property(coil, "facing").as_deref() != Some(cube::DIR_NAMES[dir]) {
            host.set_block_property_at(coil, "facing", cube::DIR_NAMES[dir]);
        }
    }
}

/// A screen's data: the master's state, and the port's mode and energy when it is a port.
fn menu_data(master: &Compound, port: Option<(bool, i32)>, formed: bool) -> [i32; sp::DATA_LEN] {
    let s = read_sps(master);
    let last = read_long(master, LAST_RECEIVED);
    let mut d = [0; sp::DATA_LEN];
    d[sp::DATA_INPUT] = s.input as i32;
    d[sp::DATA_INPUT_CAPACITY] = sp::INPUT_CAPACITY as i32;
    d[sp::DATA_OUTPUT] = s.output as i32;
    d[sp::DATA_OUTPUT_CAPACITY] = sp::OUTPUT_CAPACITY as i32;
    d[sp::DATA_PROGRESS] = (s.scaled_progress() * 1_000.0).round() as i32;
    d[sp::DATA_RATE] = (sp::process_rate(read_double(master, LAST_PROCESSED).unwrap_or(0.0)) * 1_000.0).round() as i32;
    d[sp::DATA_ENERGY] = last.clamp(0, i32::MAX as i64) as i32;
    d[sp::DATA_COILS] = read_long(master, COILS) as i32;
    d[sp::DATA_PORT_MODE] = port.map_or(-1, |(output, _)| output as i32);
    d[sp::DATA_FORMED] = formed as i32;
    d[sp::DATA_PORT_ENERGY] = port.map_or(0, |(_, e)| e);
    d[sp::DATA_ACTIVE] = (last > 0 && s.can_operate()) as i32;
    d
}

fn output_mode(host: &dyn Host, pos: Pos) -> bool {
    host.block_property(pos, "active").as_deref() == Some("true")
}

/// The screen data of the member at `pos` (its own nbt `own`) of an SPS whose master holds `master`.
pub(super) fn member_menu(host: &dyn Host, pos: Pos, own_id: &str, own: &Compound, master: &Compound) -> [i32; sp::DATA_LEN] {
    let port = (own_id == sp::PORT).then(|| (output_mode(host, pos), read_energy(own, ENERGY)));
    menu_data(master, port, true)
}

/// The master's tick: spend the energy the coils delivered.
pub(super) fn master_tick(nbt: &mut Compound, data: &mut Vec<i32>) {
    let mut s = read_sps(nbt);
    let received = read_long(nbt, RECEIVED);
    let processed = s.tick(received);
    write_sps(nbt, &s);
    write_long(nbt, RECEIVED, 0);
    write_long(nbt, LAST_RECEIVED, received);
    write_f64(nbt, LAST_PROCESSED, processed);
    let want = menu_data(nbt, None, true).to_vec();
    if *data != want {
        *data = want;
    }
}

/// A port's tick: polonium in or antimatter out, and its energy to the master through its coil.
pub(super) fn member_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, master: Pos) {
    if master == event.pos || event.entity.id != sp::PORT {
        return;
    }
    let pos = event.pos;
    let Some(m) = host.mod_block_entity(master) else { return };
    let (Some(lo), Some(hi)) = (read_pos(&m.nbt, MIN), read_pos(&m.nbt, MAX)) else { return };
    let mut s = read_sps(&m.nbt);
    let s0 = s;
    let mut tanks = read_fluids(&event.entity.nbt, 2);
    if !output_mode(host, pos) {
        let t = &mut tanks[TANK_INPUT];
        if t.kind.as_deref() == Some(sp::POLONIUM) {
            let moved = t.amount.min(sp::INPUT_CAPACITY - s.input).max(0);
            s.input += moved;
            t.amount -= moved;
        }
    } else if s.output > 0 {
        // Antimatter out: straight from the SPS into the blocks beside the port.
        let offer = s.output.min(i32::MAX as i64) as i32;
        let mut left = offer;
        for dir in 0..6 {
            if left <= 0 {
                break;
            }
            let refused = host.fluid_insert(offset(pos, dir), Direction::ALL[cube::opposite(dir)], sp::ANTIMATTER, left);
            left = refused.clamp(0, left);
        }
        s.output -= (offer - left) as i64;
    }
    tanks[1] = Tank::default();
    write_fluids(&mut event.entity.nbt, &tanks);
    // `canSupplyCoilEnergy`: a coil behind the port and an SPS that can work.
    let coil = sp::inward(pos, lo, hi)
        .and_then(|d| cube::OFFSETS.iter().position(|o| *o == d))
        .is_some_and(|dir| host.block(offset(pos, dir)) == sp::COIL);
    let energy = read_energy(&event.entity.nbt, ENERGY);
    let fed = if coil && energy > 0 && s.can_operate() { energy } else { 0 };
    if fed > 0 {
        write_int(&mut event.entity.nbt, ENERGY, 0);
    }
    if s != s0 || fed > 0 {
        host.change_mod_block_entity(master, &mut |m| {
            write_long(&mut m.nbt, INPUT, s.input);
            write_long(&mut m.nbt, OUTPUT, s.output);
            let received = read_long(&m.nbt, RECEIVED).saturating_add(fed as i64);
            write_long(&mut m.nbt, RECEIVED, received);
        });
    }
}

/// The port's tanks: polonium in, the output tank (empty) for pipes to connect.
pub(super) fn fluids(block: &str) -> Option<ModFluidTanks> {
    (block == sp::PORT).then(|| {
        compat::fluid_tanks(
            vec![sp::INPUT_CAPACITY as i32, sp::OUTPUT_CAPACITY as i32],
            std::array::from_fn(|_| vec![0, 1]),
            vec![0],
            vec![1],
        )
    })
}

/// Tank 0 takes polonium, tank 1 nothing.
pub(super) fn accepts(block: &str, tank: usize, fluid: &str) -> bool {
    block != sp::PORT || (tank == TANK_INPUT && fluid == sp::POLONIUM)
}

/// The port's energy buffer (`StorageConfig.spsPort`), filled from any side.
pub(super) fn energy(block: &str) -> Option<ModEnergyBuffer> {
    (block == sp::PORT).then_some(ModEnergyBuffer {
        capacity: sp::PORT_ENERGY,
        max_insert: sp::PORT_ENERGY,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    })
}

/// The SPS screens: as the reactor screens, tall enough for the lines and the port's button.
pub(super) fn screen() -> NativeScreen {
    NativeScreen {
        width: 176.0,
        height: 238.0,
        slots: vec![None],
        inventory_y: 156.0,
        inventory_x: 8.0,
        own_labels: true,
        own_background: false,
        ..Default::default()
    }
}

pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent) {
    let [x, y] = event.origin;
    let data = event.data;
    let title = host.screen_title().unwrap_or_else(|| "Supercritical Phase Shifter".to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    host.text(event.batch, "Inventory", [x + 8.0, y + 146.0], 0x404040, false);
    if data.get(sp::DATA_FORMED).copied().unwrap_or(0) == 0 {
        host.text(event.batch, "Not part of a formed structure", [x + 8.0, y + 24.0], 0xAA3333, false);
        return;
    }
    for (i, line) in sp::lines(data).iter().enumerate() {
        host.text(event.batch, line, [x + 8.0, y + 17.0 + 10.0 * i as f32], 0x333333, false);
    }
    if event.block == sp::PORT {
        let output = data.get(sp::DATA_PORT_MODE).copied().unwrap_or(0) == 1;
        let [bx, by, bw, bh] = sp::MODE_RECT;
        host.fill(event.batch, [x + bx, y + by, bw, bh], 0xFF262A2F);
        host.fill(event.batch, [x + bx + 1.0, y + by + 1.0, bw - 2.0, bh - 2.0], 0xFF3E7BB6);
        let label = if output { "Port: Output" } else { "Port: Input" };
        host.text(event.batch, label, [x + bx + 3.0, y + by + 3.0], 0xFFFFFF, true);
    }
}

pub(super) fn button_at(block: &str, at: [f32; 2]) -> Option<i32> {
    (block == sp::PORT && machine::inside(sp::MODE_RECT, at)).then_some(sp::BUTTON_PORT_MODE)
}

/// The port's mode button: toggles its block state `active` (upstream: sneak right click).
pub(super) fn button(host: &mut dyn ServerHost, pos: Pos, data: &mut Vec<i32>, id: i32) {
    if id != sp::BUTTON_PORT_MODE || host.block(pos) != sp::PORT {
        return;
    }
    let output = !output_mode(&*host, pos);
    host.set_block_property_at(pos, "active", if output { "true" } else { "false" });
    if let Some(slot) = data.get_mut(sp::DATA_PORT_MODE) {
        *slot = output as i32;
    }
}
