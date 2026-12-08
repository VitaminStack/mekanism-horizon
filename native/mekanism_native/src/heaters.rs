//! The host side of the Resistive Heater and the Fuelwood Heater (Wave 6): ticks, containers,
//! energy buffer, screens and the heat exchange with their neighbours. Values and rules are
//! Horizon-free in `heater.rs` (docs/sessions/w6-heaters-utility.md).
//!
//! Heat moves once per pair and tick:
//! - A Thermodynamic Conductor next to a heater moves heat both ways in its own tick
//!   (`transmitters::heat_tick`), as it does with the Heat Generator.
//! - A heater moves heat into a formed Thermoelectric Boiler (both ways, `boilers::conduct`: the
//!   boiler does not tick into its neighbours) and into a Heat Generator (both ways, same reason).
//! - Next to another heater, each heater only pushes into the colder one.
//!
//! Not ported: redstone control (upstream `canFunction`; it always runs here), the muffling
//! upgrade, the usage text field (four buttons instead), the energy usage and heat kept in the
//! item when broken, the Fuelwood Heater's particles, and the computer methods.

use mod_api::{ClientHost, Compound, ItemStack, ModContainer, ModEnergyBuffer, ServerHost, Tag};

use crate::compat::{self, BlockEntityTickEvent, ContainerAcceptsEvent, HostExt, MenuButtonEvent, NativeScreen, ScreenDrawEvent, ServerExt};
use crate::heater::{self, Fire, HeatView};
use crate::transmitter::Cell;
use crate::{boilers, generator, generators, item_buffer, key, offset, read_energy, shrink, upgrade, write_int, ENERGY, ITEM_ENERGY, SOUND_BLOCKS};

/// The heat, as the Heat Generator and the conductors keep it (Kelvin times capacity, `Tag::Double`).
const HEAT: &str = generators::HEAT;
/// The Resistive Heater's usage in FE/t (`SerializationConstants.ENERGY_USAGE`).
const USAGE: &str = "mekanism_energy_usage";
/// The Fuelwood Heater's fire (`SerializationConstants.BURN_TIME`, `MAX_BURN_TIME`).
const BURN: &str = "mekanism_burn_time";
const MAX_BURN: &str = "mekanism_max_burn_time";

/// One slot each: the Resistive Heater's energy slot, the Fuelwood Heater's fuel slot. Hoppers
/// reach it from every side.
pub(super) fn container(block: &str) -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| vec![0]),
        inputs: vec![0],
        outputs: Vec::new(),
        menu: Some(block.to_owned()),
    }
}

/// The Resistive Heater takes energy (upstream: its left and right sides; Horizon's faces are per
/// block type, so every side) and gives none. Its buffer is one size for the block type, the
/// largest a usage allows; the tick keeps the stored energy within 4 ticks of the usage.
pub(super) fn energy_buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: heater::MAX_CAPACITY,
        max_insert: heater::MAX_CAPACITY,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    }
}

pub(super) fn screen(block: &str) -> NativeScreen {
    let slot = if block == heater::RESISTIVE { heater::ENERGY_SLOT } else { heater::FUEL_SLOT };
    NativeScreen {
        width: generator::WIDTH,
        height: generator::HEIGHT,
        slots: vec![Some(slot)],
        inventory_y: generator::INVENTORY_Y,
        inventory_x: 8.0,
        own_labels: true,
        own_background: false,
        ..Default::default()
    }
}

/// The energy slot takes only what holds energy (`EnergyInventorySlot`). The fuel slot takes
/// anything: whether an item burns is a server tag question the hook cannot ask without a host.
pub(super) fn accepts(event: &ContainerAcceptsEvent<'_>, block: &str) -> bool {
    block != heater::RESISTIVE || compat::item_id_hostless(event.stack).is_some_and(|id| item_buffer(id).is_some())
}

fn read_heat(nbt: &Compound, ambient: f64) -> f64 {
    generators::read_double(nbt, HEAT).unwrap_or_else(|| heater::initial_heat(ambient))
}

fn write_heat(nbt: &mut Compound, heat: f64) {
    let k = key(nbt, HEAT);
    let tag = Tag::Double(heat.to_bits());
    if nbt.get(&k) != Some(&tag) {
        nbt.insert(k, tag);
    }
}

/// The usage a heater's saved data holds (`BASE_USAGE` until set).
fn read_usage(nbt: &Compound) -> i32 {
    match nbt.get(&key(nbt, USAGE)) {
        Some(Tag::Int(v)) => heater::clamp_usage(*v as i64),
        _ => heater::BASE_USAGE,
    }
}

/// `simulateAdjacent` for the neighbours no conductor tick covers (see the module notes), then
/// `simulateEnvironment`. Returns what went to neighbours and to the air, in Kelvin.
fn exchange(host: &mut dyn ServerHost, pos: [i32; 3], cell: &mut Cell, ambient: f64) -> (f64, f64) {
    let mut transfer = 0.0;
    for dir in 0..6 {
        let at = offset(pos, dir);
        if let Some(master) = boilers::heat_master(host, at) {
            let before = cell.heat;
            host.change_mod_block_entity(master, &mut |m| boilers::conduct(&mut m.nbt, cell));
            transfer += ((before - cell.heat) / cell.capacity).max(0.0);
            continue;
        }
        let block = host.block(at);
        if block != generator::HEAT && !heater::is_heater(&block) {
            continue;
        }
        host.change_mod_block_entity(at, &mut |m| {
            if m.id == generator::HEAT {
                let heat = generators::read_double(&m.nbt, HEAT).unwrap_or(generator::HEAT_CAPACITY * ambient);
                let mut other = Cell::generator(heat);
                let out = cell.conduct_into(&mut other);
                let back = other.conduct_into(cell);
                if out + back > 0.0 {
                    transfer += out;
                    write_heat(&mut m.nbt, other.heat);
                }
            } else if heater::is_heater(&m.id) {
                let mut other = heater::cell(read_heat(&m.nbt, ambient));
                let out = cell.conduct_into(&mut other);
                if out > 0.0 {
                    transfer += out;
                    write_heat(&mut m.nbt, other.heat);
                }
            }
        });
    }
    let environment = cell.environment(ambient);
    (transfer, environment)
}

/// Shows `active` on the block (the heaters' `ACTIVE_MELT_LIGHT` model), on change only.
fn show_active(host: &mut dyn ServerHost, pos: [i32; 3], active: bool) {
    let want = if active { "true" } else { "false" };
    if host.block_property(pos, "active").as_deref() != Some(want) {
        host.set_block_property_at(pos, "active", want);
    }
}

/// The energy slot gives the block energy at the item's charge rate (`fillContainerOrConvert`); also the
/// Dimensional Stabilizer's.
pub(super) fn charge(host: &dyn mod_api::Host, items: &mut [Option<ItemStack>], energy: &mut i32, capacity: i32) {
    let Some(stack) = items.first_mut().and_then(Option::as_mut) else { return };
    let Some((_, rate)) = item_buffer(&compat::item_id(host, stack)) else { return };
    let held = compat::custom_data(stack).map_or(0, |d| read_energy(&d, ITEM_ENERGY)).max(0);
    let moved = upgrade::charge(*energy, capacity, held, rate);
    if moved > 0 {
        *energy += moved;
        let mut d = compat::custom_data(stack).unwrap_or_default();
        d.insert(key(&d, ITEM_ENERGY), Tag::Int(held - moved));
        compat::set_custom_data(stack, d);
    }
}

pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, block: &str) {
    if block == heater::RESISTIVE {
        resistive_tick(host, event);
    } else {
        fuelwood_tick(host, event);
    }
}

/// `TileEntityResistiveHeater.onUpdateServer`.
fn resistive_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent) {
    let pos = event.pos;
    let ambient = generator::ambient_temp(generator::climate(host.biome(pos).as_deref()).0 as f64);
    let usage = read_usage(&event.entity.nbt);
    let capacity = heater::capacity(usage);
    let mut energy = read_energy(&event.entity.nbt, ENERGY).clamp(0, capacity);
    let mut items: Vec<Option<ItemStack>> = event.entity.items.clone();
    items.resize(1, None);
    charge(&*host, &mut items, &mut energy, capacity);
    let mut cell = heater::cell(read_heat(&event.entity.nbt, ambient));
    let used = heater::resistive_tick(&mut energy, usage, &mut cell.heat, true);
    let (transfer, environment) = exchange(host, pos, &mut cell, ambient);
    let active = used > 0;
    show_active(host, pos, active);
    // `getVolume`: the square root of the use over 100,000 FE/t.
    let volume = ((used as f64 / 100_000.0) as f32).sqrt().min(1.0);
    crate::NATIVE.hum_at(host, pos, heater::RESISTIVE_SOUND, heater::RESISTIVE_SOUND_TICKS, active, SOUND_BLOCKS, volume);

    let e = &mut *event.entity;
    if e.items != items {
        e.items = items;
    }
    write_int(&mut e.nbt, ENERGY, energy);
    write_heat(&mut e.nbt, cell.heat);
    let view = HeatView { temperature: cell.temperature(), transfer, environment };
    let data = heater::resistive_data(energy, usage, used, view, active).to_vec();
    if e.data != data {
        e.data = data;
    }
}

/// `TileEntityFuelwoodHeater.onUpdateServer`: the fuel slot feeds the fire one item at a time.
fn fuelwood_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent) {
    let pos = event.pos;
    let ambient = generator::ambient_temp(generator::climate(host.biome(pos).as_deref()).0 as f64);
    let mut items: Vec<Option<ItemStack>> = event.entity.items.clone();
    items.resize(1, None);
    let mut fire = Fire {
        burn: read_energy(&event.entity.nbt, BURN).max(0),
        max_burn: read_energy(&event.entity.nbt, MAX_BURN).max(0),
    };
    let mut cell = heater::cell(read_heat(&event.entity.nbt, ambient));
    let host_ref: &dyn mod_api::Host = &*host;
    let active = heater::fuelwood_tick(&mut fire, &mut cell.heat, || {
        // `FuelInventorySlot.burn`: one item of a furnace fuel; a bucket leaves its remainder.
        let Some(stack) = items[0].clone() else { return 0 };
        let Some(time) = generators::burn_time(host_ref, &stack).filter(|t| *t > 0) else { return 0 };
        items[0] = if compat::item_id(host_ref, &stack) == "minecraft:lava_bucket" && stack.count() == 1 {
            host_ref.item_from_snbt("{id:\"minecraft:bucket\",count:1}")
        } else {
            shrink(&stack, 1)
        };
        time
    });
    let (transfer, environment) = exchange(host, pos, &mut cell, ambient);
    show_active(host, pos, active);

    let e = &mut *event.entity;
    if e.items != items {
        e.items = items;
    }
    write_int(&mut e.nbt, BURN, fire.burn);
    write_int(&mut e.nbt, MAX_BURN, fire.max_burn);
    write_heat(&mut e.nbt, cell.heat);
    let data = heater::fuelwood_data(fire, HeatView { temperature: cell.temperature(), transfer, environment }).to_vec();
    if e.data != data {
        e.data = data;
    }
}

/// The Resistive Heater's usage buttons (`GuiInteraction.ENERGY_USAGE`).
pub(super) fn button(event: &mut MenuButtonEvent, block: &str) {
    if block != heater::RESISTIVE {
        return;
    }
    let e = &mut *event.entity;
    let usage = heater::usage_after(read_usage(&e.nbt), event.id);
    let k = key(&e.nbt, USAGE);
    e.nbt.insert(k, Tag::Int(usage));
    let mut data = e.data.clone();
    data.resize(heater::R_DATA_LEN, 0);
    data[heater::R_DATA_USAGE..heater::R_DATA_USAGE + 2].copy_from_slice(&heater::split(usage));
    e.data = data;
}

pub(super) fn click(block: &str, at: [f32; 2]) -> Option<i32> {
    if block != heater::RESISTIVE {
        return None;
    }
    heater::usage_button_at(at)
}

/// `GuiResistiveHeater` / `GuiFuelwoodHeater`: the inner screen (temperature, usage or fuel), the
/// energy bar or the flame, and the heat tab's numbers under the screen.
pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent, block: &str) {
    let [x, y] = event.origin;
    let data = event.data.to_vec();
    let d = |i: usize| data.get(i).copied().unwrap_or(0);
    let resistive = block == heater::RESISTIVE;
    let fallback = if resistive { "Resistive Heater" } else { "Fuelwood Heater" };
    let title = host.screen_title().unwrap_or_else(|| fallback.to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    let [sx, sy, sw, sh] = heater::SCREEN;
    let screen_h = if resistive { sh } else { 28.0 };
    host.fill(event.batch, [x + sx, y + sy, sw, screen_h], 0xFF1C2620);
    let (temp, transfer, loss) = if resistive {
        (d(heater::R_DATA_TEMP), d(heater::R_DATA_TRANSFER), d(heater::R_DATA_LOSS))
    } else {
        (d(heater::F_DATA_TEMP), d(heater::F_DATA_TRANSFER), d(heater::F_DATA_LOSS))
    };
    host.text(event.batch, &format!("Temp: {temp} K"), [x + sx + 3.0, y + sy + 3.0], 0x3CFE9A, false);
    if resistive {
        let usage = heater::joined(&data, heater::R_DATA_USAGE);
        let energy = heater::joined(&data, heater::R_DATA_ENERGY);
        host.text(event.batch, &format!("Usage: {usage} FE/t"), [x + sx + 3.0, y + sy + 14.0], 0x3CFE9A, false);
        let used = heater::joined(&data, heater::R_DATA_USED);
        host.text(event.batch, &format!("Used: {used} FE/t"), [x + sx + 3.0, y + sy + 25.0], 0x3CFE9A, false);
        for (i, step) in heater::USAGE_STEPS.iter().enumerate() {
            let bx = x + heater::button_x(i);
            let by = y + heater::BUTTON_Y;
            host.fill(event.batch, [bx, by, heater::BUTTON_W, heater::BUTTON_H], 0xFF8B8B8B);
            host.fill(event.batch, [bx + 1.0, by + 1.0, heater::BUTTON_W - 2.0, heater::BUTTON_H - 2.0], 0xFF3C3C3C);
            let label = match step.abs() {
                1_000 => format!("{}1k", if *step < 0 { "-" } else { "+" }),
                n => format!("{}{n}", if *step < 0 { "-" } else { "+" }),
            };
            host.text(event.batch, &label, [bx + 2.0, by + 2.0], 0xFFFFFF, false);
        }
        generators::energy_bar(host, event.batch, event.origin, energy, heater::capacity(usage).max(1));
    } else {
        let burn = heater::joined(&data, heater::F_DATA_BURN);
        let max = heater::joined(&data, heater::F_DATA_MAX_BURN);
        host.text(event.batch, &format!("Fuel: {burn}"), [x + sx + 3.0, y + sy + 14.0], 0x3CFE9A, false);
        let [fx, fy, fw, fh] = heater::FLAME;
        host.fill(event.batch, [x + fx, y + fy, fw, fh], 0xFF242A2F);
        if burn > 0 && max > 0 {
            let lit = fh * (burn as f32 / max as f32).clamp(0.0, 1.0);
            host.fill(event.batch, [x + fx + 1.0, y + fy + fh - lit, fw - 2.0, lit], 0xFFE8641E);
        }
    }
    host.text(
        event.batch,
        &format!("Transferred: {:.3} K/t  Dissipated: {:.3} K/t", transfer as f32 / 1_000.0, loss as f32 / 1_000.0),
        [x + 8.0, y + 66.0],
        0x404040,
        false,
    );
    host.text(event.batch, "Inventory", [x + 8.0, y + generator::INVENTORY_Y - 10.0], 0x404040, false);
}
