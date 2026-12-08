//! The host side of the Fusion Reactor (M10/M12): the controller's reactor state in NBT, the ports',
//! logic adapters' and Laser Focus Matrix's exchange with it, the Hohlraum slot, the screens. Rules
//! and values are in `fusion.rs` (Mekanism's `FusionReactorValidator`/`FusionReactorMultiblockData`),
//! the formation in `multiblocks.rs`.
//!
//! - The master is the Fusion Reactor Controller (`Structure::master` picks the controller). It holds
//!   the `Reactor` (`mekanism_mb_fusion_*`) and, in its one item slot, the Hohlraum.
//! - A Fusion Reactor Port keeps five Horizon tanks: deuterium (0), tritium (1), D-T fuel (2) and water
//!   (3) in, and an output tank (4) that stays empty and only lets pipes connect. Its block state
//!   `active` is upstream's mode: off (input) empties tanks 0-3 into the reactor each tick, on (output)
//!   pushes the reactor's steam straight into the blocks beside it and refills the port's energy buffer
//!   from the reactor, which it offers to the Mekanism blocks beside it (`give`). Horizon's energy
//!   faces are fixed per block type, so cables may also pull what is left in the buffer in input mode.
//! - A Logic Adapter keeps its mode (`mekanism_fusion_logic`) and its active-cooling toggle
//!   (`mekanism_fusion_logic_cooled`); its block state `active` (signal 15, `lib.rs` `block_signal`)
//!   follows `fusion::adapter_outputs`.
//! - The Laser Focus Matrix takes a laser's energy as plasma heat (`laser_energy`, from `lasers.rs`);
//!   a creative player's right click heats the plasma to 1 GK (`right_click`).

use std::collections::BTreeSet;
use std::sync::Mutex;

use mod_api::{ClientHost, Compound, Direction, Host, ItemStack, ModEnergyBuffer, ModFluidTanks, ServerHost, Tag};

use crate::compat::{self, BlockEntityTickEvent, HostExt, NativeScreen, ScreenDrawEvent, ServerExt};

use super::dynamic_tanks::{read_long, write_long};
use super::frequency::Tank;
use super::fusion::{self as f, Logic, Reactor};
use super::generators::read_double;
use super::multiblock::Pos;
use super::multiblocks::read_pos;
use super::turbines::{read_fluids, write_fluids};
use super::{cube, generator, give, items, key, machine, offset, read_energy, write_int, ENERGY};

const PLASMA: &str = "mekanism_mb_fusion_plasma";
const CASE: &str = "mekanism_mb_fusion_case";
const AMBIENT: &str = "mekanism_mb_fusion_ambient";
const BURNING: &str = "mekanism_mb_fusion_burning";
const RATE: &str = "mekanism_mb_fusion_rate";
const DEUTERIUM: &str = "mekanism_mb_fusion_deuterium";
const TRITIUM: &str = "mekanism_mb_fusion_tritium";
const FUEL: &str = "mekanism_mb_fusion_fuel";
const WATER: &str = "mekanism_mb_fusion_water";
const STEAM: &str = "mekanism_mb_fusion_steam";
const STORED: &str = "mekanism_mb_fusion_energy";
/// The last tick's burned fuel (mB), for the screens and the logic adapter.
const LAST_BURNED: &str = "mekanism_mb_fusion_last_burned";
/// A logic adapter's own mode and its active-cooling toggle.
const LOGIC: &str = "mekanism_fusion_logic";
const COOLED: &str = "mekanism_fusion_logic_cooled";
const MASTER: &str = "mekanism_mb_master";

/// The ports' tanks: what pipes and tubes move between ticks (the Ultimate Pressurized Tube's rate,
/// as the Fission Reactor Port's). Own adaptation.
const BUFFER: i32 = 256_000;
const TANK_WATER: usize = 3;
const TANK_OUT: usize = 4;
/// The port's energy buffer. Own adaptation: upstream the port exposes the reactor's 1 GFE container;
/// here it refills a buffer of 10 MFE (far above any fusion reactor's output per tick).
const ENERGY_BUFFER: i32 = 10_000_000;

fn read_f64(nbt: &Compound, name: &'static str) -> Option<f64> {
    read_double(nbt, name)
}

fn write_f64(nbt: &mut Compound, name: &'static str, v: f64) {
    let k = key(nbt, name);
    let tag = Tag::Double(v.to_bits());
    if nbt.get(&k) != Some(&tag) {
        nbt.insert(k, tag);
    }
}

fn read_int(nbt: &Compound, name: &'static str) -> i32 {
    read_energy(nbt, name)
}

fn has_key(nbt: &Compound, name: &'static str) -> bool {
    nbt.contains_key(&key(nbt, name))
}

/// The reactor's state; a missing temperature means the ambient one, a missing rate the default.
fn read_reactor(nbt: &Compound) -> Reactor {
    let ambient = read_f64(nbt, AMBIENT).unwrap_or(generator::AMBIENT_TEMP);
    let mut r = Reactor::new(ambient);
    r.plasma = read_f64(nbt, PLASMA).unwrap_or(ambient);
    r.case_heat = read_f64(nbt, CASE).unwrap_or(ambient * f::CASE_HEAT_CAPACITY);
    r.burning = read_int(nbt, BURNING) != 0;
    if has_key(nbt, RATE) {
        r.injection_rate = read_int(nbt, RATE);
    }
    r.deuterium = read_long(nbt, DEUTERIUM);
    r.tritium = read_long(nbt, TRITIUM);
    r.fuel = read_long(nbt, FUEL);
    r.water = read_long(nbt, WATER);
    r.steam = read_long(nbt, STEAM);
    r.energy = read_long(nbt, STORED);
    r
}

fn write_reactor(nbt: &mut Compound, r: &Reactor) {
    write_f64(nbt, PLASMA, r.plasma);
    write_f64(nbt, CASE, r.case_heat);
    write_f64(nbt, AMBIENT, r.ambient);
    write_int(nbt, BURNING, r.burning as i32);
    write_int(nbt, RATE, r.injection_rate);
    write_long(nbt, DEUTERIUM, r.deuterium);
    write_long(nbt, TRITIUM, r.tritium);
    write_long(nbt, FUEL, r.fuel);
    write_long(nbt, WATER, r.water);
    write_long(nbt, STEAM, r.steam);
    write_long(nbt, STORED, r.energy);
}

pub(super) fn has_contents(nbt: &Compound) -> bool {
    has_key(nbt, RATE)
}

/// What the members of a new structure carried (`FusionReactorCache.merge`, `fusion::merge`).
pub(super) fn merge(parts: &[Compound]) -> Compound {
    let reactors: Vec<Reactor> = parts.iter().filter(|p| has_contents(p)).map(read_reactor).collect();
    let mut out = Compound::new();
    if let Some(r) = f::merge(&reactors) {
        write_reactor(&mut out, &r);
    }
    out
}

pub(super) fn inherit(heir: &mut Compound, from: &Compound) {
    let merged = merge(&[heir.clone(), from.clone()]);
    if has_contents(&merged) {
        write_reactor(heir, &read_reactor(&merged));
    }
}

/// Drop the shared state (a member that is not the master holds none).
pub(super) fn clear(nbt: &mut Compound) {
    for name in [PLASMA, CASE, AMBIENT, BURNING, RATE, LAST_BURNED] {
        let k = key(nbt, name);
        nbt.remove(&k);
    }
    for name in [DEUTERIUM, TRITIUM, FUEL, WATER, STEAM, STORED] {
        write_long(nbt, name, 0);
    }
}

/// After (re-)validation: every tank fits its size.
pub(super) fn validated(nbt: &mut Compound) {
    let mut r = read_reactor(nbt);
    r.clamp();
    write_reactor(nbt, &r);
}

/// A logic adapter was broken, blown up or replaced: it emits no more.
pub(super) fn forget(dimension: &str, pos: Pos) {
    EMITTING.lock().unwrap_or_else(|e| e.into_inner()).remove(&(dimension.to_owned(), pos));
}

fn logic(nbt: &Compound) -> (Logic, bool) {
    (Logic::from_index(read_int(nbt, LOGIC)), read_int(nbt, COOLED) != 0)
}

/// The D-T fuel in a Hohlraum (None: the stack, whose item is `id`, is no Hohlraum).
fn hohlraum_fuel(id: Option<&str>, stack: &ItemStack) -> Option<i64> {
    if id != Some(f::HOHLRAUM) {
        return None;
    }
    let (fluid, amount) = items::fluid_of(stack);
    Some(if fluid.as_deref() == Some(f::FUEL) { amount as i64 } else { 0 })
}

/// The controller's slot takes only a Hohlraum.
pub(super) fn accepts_item(block: &str, stack: &ItemStack) -> bool {
    block != f::CONTROLLER || hohlraum_fuel(compat::item_id_hostless(stack), stack).is_some()
}

fn data_for(master: &Compound, port_output: bool, adapter: Option<(Logic, bool, bool)>, hohlraum: i64) -> [i32; f::DATA_LEN] {
    let (logic, logic_cooled, logic_status) = adapter.unwrap_or_default();
    f::menu_data(&read_reactor(master), &f::Menu {
        last_burned: read_long(master, LAST_BURNED),
        port_output,
        logic,
        logic_cooled,
        logic_status,
        formed: true,
        hohlraum,
    })
}

/// The screen data of the member at `pos` (its own nbt `own`) of a reactor whose master holds `master`.
pub(super) fn member_menu(host: &dyn Host, pos: Pos, own_id: &str, own: &Compound, master: &Compound) -> [i32; f::DATA_LEN] {
    let port_output = own_id == f::PORT && active(host, pos);
    let adapter = (own_id == f::LOGIC_ADAPTER).then(|| {
        let (l, cooled) = logic(own);
        (l, cooled, active(host, pos))
    });
    data_for(master, port_output, adapter, -1)
}

fn active(host: &dyn Host, pos: Pos) -> bool {
    host.block_property(pos, "active").as_deref() == Some("true")
}

/// The controller's tick (`FusionReactorMultiblockData.tick`): ambient temperature, Hohlraum ignition,
/// burning and heat; a used Hohlraum leaves the slot. Then its own screen data.
pub(super) fn master_tick(host: &mut dyn ServerHost, pos: Pos, nbt: &mut Compound, data: &mut Vec<i32>, slots: &mut [Option<ItemStack>]) {
    let mut r = read_reactor(nbt);
    r.ambient = generator::ambient_temp(generator::climate(host.biome(pos).as_deref()).0 as f64);
    let hohlraum = slots.first().and_then(|s| s.as_ref()).and_then(|s| hohlraum_fuel(Some(&compat::item_id(&*host, s)), s));
    let tick = f::tick(&mut r, hohlraum);
    if tick.hohlraum_used {
        if let Some(slot) = slots.first_mut() {
            *slot = None;
        }
    }
    write_reactor(nbt, &r);
    write_long(nbt, LAST_BURNED, tick.burned);
    let shown = if tick.hohlraum_used { None } else { hohlraum };
    let want = data_for(nbt, false, None, shown.unwrap_or(-1)).to_vec();
    if *data != want {
        *data = want;
    }
}

/// A port's or logic adapter's tick: trade with the master (the controller).
pub(super) fn member_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, master: Pos) {
    if master == event.pos {
        return;
    }
    let id: &str = &event.entity.id;
    let (is_port, is_adapter) = (id == f::PORT, id == f::LOGIC_ADAPTER);
    if !is_port && !is_adapter {
        return;
    }
    let Some(m) = host.mod_block_entity(master) else { return };
    let mut r = read_reactor(&m.nbt);
    let last_burned = read_long(&m.nbt, LAST_BURNED);
    let r0 = r;
    let pos = event.pos;
    if is_port {
        let mut tanks = read_fluids(&event.entity.nbt, 5);
        if !active(host, pos) {
            for tank in tanks.iter_mut().take(TANK_WATER + 1) {
                if let Some(kind) = tank.kind.clone() {
                    tank.amount -= r.insert(&kind, tank.amount);
                    if tank.amount <= 0 {
                        *tank = Tank::default();
                    }
                }
            }
        } else {
            // Steam out: straight from the reactor into the blocks beside the port.
            if r.steam > 0 {
                let offer = r.steam.min(i32::MAX as i64) as i32;
                let mut left = offer;
                for dir in 0..6 {
                    if left <= 0 {
                        break;
                    }
                    let refused = host.fluid_insert(offset(pos, dir), Direction::ALL[cube::opposite(dir)], f::STEAM, left);
                    left = refused.clamp(0, left);
                }
                r.extract_steam((offer - left) as i64);
            }
            // Energy out: refill the buffer, then offer it to the Mekanism blocks beside the port.
            let mut buffer = read_energy(&event.entity.nbt, ENERGY).clamp(0, ENERGY_BUFFER);
            buffer += r.extract_energy((ENERGY_BUFFER - buffer) as i64) as i32;
            for dir in 0..6 {
                if buffer <= 0 {
                    break;
                }
                buffer -= give(host, pos, dir, buffer, buffer).clamp(0, buffer);
            }
            write_int(&mut event.entity.nbt, ENERGY, buffer);
        }
        tanks[TANK_OUT] = Tank::default();
        write_fluids(&mut event.entity.nbt, &tanks);
    } else {
        let (l, cooled) = logic(&event.entity.nbt);
        set_emitting(host, pos, f::adapter_outputs(l, cooled, &r, last_burned));
    }
    if r != r0 {
        host.change_mod_block_entity(master, &mut |m| write_reactor(&mut m.nbt, &r));
    }
}

/// The logic adapter's redstone output: its block state `active`, and its neighbours told.
pub(super) fn set_emitting(host: &mut dyn ServerHost, pos: Pos, on: bool) {
    let want = if on { "true" } else { "false" };
    {
        let mut set = EMITTING.lock().unwrap_or_else(|e| e.into_inner());
        let k = (host.dimension().to_owned(), pos);
        if on { set.insert(k); } else { set.remove(&k); }
    }
    if host.block(pos) != f::LOGIC_ADAPTER || host.block_property(pos, "active").as_deref() == Some(want) {
        return;
    }
    host.set_block_property_at(pos, "active", want);
    let dimension = host.dimension().to_owned();
    host.update_signal_neighbors(&dimension, pos);
}

/// Logic adapters that emit now, by dimension and position (as `fissions::EMITTING`). An entry goes when
/// the block at its place changes (`forget`).
static EMITTING: Mutex<BTreeSet<(String, Pos)>> = Mutex::new(BTreeSet::new());

/// An emitting logic adapter gives a weak signal of 15 on every side (`getRedstoneLevel`).
pub fn emitting(level: &dyn mod_api::LevelHost, dimension: &str, pos: Pos, state: mod_api::BlockState) -> bool {
    level.state_with_property(state, "active", "true") == Some(state)
        && EMITTING.lock().unwrap_or_else(|e| e.into_inner()).contains(&(dimension.to_owned(), pos))
}

/// The reactor a member at `pos` belongs to, changed by `change` (no-op when it is not formed).
fn change_reactor(host: &mut dyn ServerHost, pos: Pos, change: &mut dyn FnMut(&mut Reactor)) -> bool {
    let Some(own) = host.mod_block_entity(pos) else { return false };
    let Some(master) = read_pos(&own.nbt, MASTER) else { return false };
    let mut done = false;
    host.change_mod_block_entity(master, &mut |m| {
        if m.id == f::CONTROLLER {
            let mut r = read_reactor(&m.nbt);
            change(&mut r);
            write_reactor(&mut m.nbt, &r);
            done = true;
        }
    });
    done
}

/// A laser hit the block at `pos` (`ILaserReceptor`): a Laser Focus Matrix takes all of the energy,
/// which heats a formed reactor's plasma (`TileEntityLaserFocusMatrix.receiveLaserEnergy`). Whether
/// the block was a matrix (a laser stops at one, formed or not; `canLasersDig` is false).
pub(super) fn laser_energy(host: &mut dyn ServerHost, pos: Pos, energy: i64) -> bool {
    if host.block(pos) != f::LASER_FOCUS_MATRIX {
        return false;
    }
    change_reactor(host, pos, &mut |r| r.add_laser_energy(energy));
    true
}

/// `TileEntityLaserFocusMatrix.onRightClick`: a creative player heats a formed reactor's plasma to
/// 1 GK. Whether the click was used.
pub(super) fn right_click(host: &mut dyn ServerHost, pos: Pos) -> bool {
    if host.block(pos) != f::LASER_FOCUS_MATRIX || !host.acting_player().is_some_and(|p| p.game_mode == 1) {
        return false;
    }
    change_reactor(host, pos, &mut |r| r.plasma = f::CREATIVE_IGNITION)
}

/// The port's tanks: deuterium, tritium, D-T fuel and water in, the output tank (empty) for pipes.
pub(super) fn fluids(block: &str) -> Option<ModFluidTanks> {
    (block == f::PORT).then(|| {
        compat::fluid_tanks(vec![BUFFER; 5], std::array::from_fn(|_| vec![0, 1, 2, 3, 4]), vec![0, 1, 2, 3], vec![TANK_OUT])
    })
}

/// Each input tank takes its one fluid, the output tank nothing.
pub(super) fn accepts(block: &str, tank: usize, fluid: &str) -> bool {
    block != f::PORT
        || match tank {
            0 => fluid == f::DEUTERIUM,
            1 => fluid == f::TRITIUM,
            2 => fluid == f::FUEL,
            TANK_WATER => fluid == f::WATER,
            _ => false,
        }
}

/// The port's energy buffer: taken out on every side, nothing put in.
pub(super) fn energy(block: &str) -> Option<ModEnergyBuffer> {
    (block == f::PORT).then_some(ModEnergyBuffer {
        capacity: ENERGY_BUFFER,
        max_insert: 0,
        max_extract: ENERGY_BUFFER,
        insert_faces: [false; 6],
        extract_faces: [true; 6],
    })
}

/// The reactor screens; the controller's shows its Hohlraum slot.
pub(super) fn screen(block: &str) -> NativeScreen {
    let slot = (block == f::CONTROLLER).then_some(f::HOHLRAUM_SLOT);
    NativeScreen {
        width: 176.0,
        height: 238.0,
        slots: vec![slot],
        inventory_y: 156.0,
        inventory_x: 8.0,
        own_labels: true,
        own_background: false,
        ..Default::default()
    }
}

fn draw_button(host: &dyn ClientHost, event: &mut ScreenDrawEvent, rect: [f32; 4], label: &str, argb: u32) {
    let [x, y] = event.origin;
    let [bx, by, bw, bh] = rect;
    host.fill(event.batch, [x + bx, y + by, bw, bh], 0xFF262A2F);
    host.fill(event.batch, [x + bx + 1.0, y + by + 1.0, bw - 2.0, bh - 2.0], argb);
    host.text(event.batch, label, [x + bx + 3.0, y + by + 3.0], 0xFFFFFF, true);
}

pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent) {
    let [x, y] = event.origin;
    let data = event.data;
    let title = host.screen_title().unwrap_or_else(|| "Fusion Reactor".to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    host.text(event.batch, "Inventory", [x + 8.0, y + 146.0], 0x404040, false);
    let int = |at: usize| data.get(at).copied().unwrap_or(0);
    if int(f::DATA_FORMED) == 0 {
        host.text(event.batch, "Not part of a formed structure", [x + 8.0, y + 24.0], 0xAA3333, false);
        return;
    }
    for (i, line) in f::lines(data).iter().enumerate() {
        host.text(event.batch, line, [x + 8.0, y + 17.0 + 10.0 * i as f32], 0x333333, false);
    }
    for (rect, label) in f::RATE_RECTS.iter().zip(f::RATE_LABELS) {
        draw_button(host, event, *rect, label, 0xFF3E7BB6);
    }
    if event.block == f::CONTROLLER {
        let [sx, sy] = f::HOHLRAUM_SLOT;
        host.fill(event.batch, [x + sx - 1.0, y + sy - 1.0, 18.0, 18.0], 0xFF8B8B8B);
        host.fill(event.batch, [x + sx, y + sy, 16.0, 16.0], 0xFF373737);
    } else if event.block == f::PORT {
        let mode = if int(f::DATA_PORT_OUTPUT) != 0 { "Output" } else { "Input" };
        draw_button(host, event, f::MODE_RECT, &format!("Port: {mode}"), 0xFF3E7BB6);
    } else if event.block == f::LOGIC_ADAPTER {
        let logic = Logic::from_index(int(f::DATA_LOGIC));
        let on = int(f::DATA_LOGIC_STATUS) != 0;
        let status = match (logic, on) {
            (Logic::Disabled, _) => "",
            (_, true) => "  (outputting)",
            (_, false) => "  (idle)",
        };
        draw_button(host, event, f::MODE_RECT, &format!("Logic: {}{status}", logic.name()), if on { 0xFFAF4141 } else { 0xFF3E7BB6 });
        let cooled = int(f::DATA_LOGIC_COOLED) != 0;
        draw_button(host, event, f::COOLED_RECT, if cooled { "Cooled" } else { "Air" }, 0xFF3E7BB6);
    }
}

pub(super) fn button_at(block: &str, at: [f32; 2]) -> Option<i32> {
    let inside = |r| machine::inside(r, at);
    if let Some(i) = f::RATE_RECTS.iter().position(|&r| inside(r)) {
        return Some(f::BUTTON_RATE[i].0);
    }
    match block {
        f::PORT if inside(f::MODE_RECT) => Some(f::BUTTON_PORT_MODE),
        f::LOGIC_ADAPTER if inside(f::MODE_RECT) => Some(f::BUTTON_LOGIC_MODE),
        f::LOGIC_ADAPTER if inside(f::COOLED_RECT) => Some(f::BUTTON_LOGIC_COOLED),
        _ => None,
    }
}

/// The screens' buttons: the injection rate steps change the reactor in the master (or in the clicked
/// block's own `nbt` when it is the master); the port's button flips its block state `active` (upstream:
/// a Configurator click), the adapter's cycle its logic mode and toggle its cooling assumption.
pub(super) fn button(host: &mut dyn ServerHost, pos: Pos, nbt: &mut Compound, data: &mut Vec<i32>, id: i32) {
    let block = host.block(pos);
    let set = |data: &mut Vec<i32>, at: usize, v: i32| {
        if let Some(slot) = data.get_mut(at) {
            *slot = v;
        }
    };
    if id == f::BUTTON_PORT_MODE && block == f::PORT {
        let output = !active(&*host, pos);
        host.set_block_property_at(pos, "active", if output { "true" } else { "false" });
        set(data, f::DATA_PORT_OUTPUT, output as i32);
        return;
    }
    if (id == f::BUTTON_LOGIC_MODE || id == f::BUTTON_LOGIC_COOLED) && block == f::LOGIC_ADAPTER {
        let (l, cooled) = logic(nbt);
        if id == f::BUTTON_LOGIC_MODE {
            write_int(nbt, LOGIC, l.next().index());
            set(data, f::DATA_LOGIC, l.next().index());
        } else {
            write_int(nbt, COOLED, !cooled as i32);
            set(data, f::DATA_LOGIC_COOLED, !cooled as i32);
        }
        return;
    }
    let Some(step) = f::BUTTON_RATE.iter().find(|(b, _)| *b == id).map(|(_, s)| *s) else { return };
    let Some(master) = read_pos(nbt, MASTER) else { return };
    let change = |m: &mut Compound| {
        let mut r = read_reactor(m);
        f::step_rate(&mut r, step);
        write_reactor(m, &r);
        r.injection_rate
    };
    let rate = if master == pos {
        Some(change(nbt))
    } else {
        let mut done = None;
        host.change_mod_block_entity(master, &mut |m| done = Some(change(&mut m.nbt)));
        done
    };
    if let Some(rate) = rate {
        set(data, f::DATA_RATE, rate);
    }
}
