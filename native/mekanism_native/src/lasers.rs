//! The host side of the Laser, Laser Amplifier and Laser Tractor Beam (M10): firing along the
//! block's `facing`, hurting and igniting the entities in the beam, digging the block it ends on or
//! giving the energy to a receptor, the amplifier's redstone output, the tractor beam's inventory,
//! the screens. Rules and values are host-free in `laser.rs` (`TileEntityBasicLaser` and its kinds).
//!
//! Differences from upstream (see `docs/sessions/w5-fusion-lasers.md`):
//! - The beam is not drawn (upstream sends `LaserParticleData`); the block's `active` state shows
//!   that it fires.
//! - A block is broken with a netherite pickaxe as the tool (upstream: a fully charged Atomic
//!   Disassembler, which is the correct tool for every block); shields do not block the beam.
//! - Horizon's energy faces are fixed per block type: the Laser takes energy on every side.

use std::collections::BTreeMap;
use std::sync::Mutex;

use mod_api::{ClientHost, ClipBlock, ClipFluid, Compound, Host, ItemStack, ModContainer, ModEnergyBuffer, ServerHost, Tag};

use crate::compat::{self, BlockEntityTickEvent, HostExt, MenuButtonEvent, NativeScreen, ScreenDrawEvent, ServerExt};

use crate::laser::{self, Amplifier, Kind, Output};
use crate::upgrade::Redstone;
use crate::dynamic_tanks::{read_long, write_long};
use crate::{cube, facing, fusions, generators, key, machine, read_energy, write_int, ENERGY};

const PROGRESS: &str = "mekanism_laser_progress";
const DIGGING: &str = "mekanism_laser_digging";
const MIN: &str = "mekanism_laser_min";
const MAX: &str = "mekanism_laser_max";
const DELAY: &str = "mekanism_laser_delay";
const TICKS: &str = "mekanism_laser_ticks";
const OUTPUT: &str = "mekanism_laser_output";
const REDSTONE: &str = "mekanism_laser_redstone";
const LAST_POWERED: &str = "mekanism_laser_last_powered";
/// The upstream miner's tool, standing in for the Atomic Disassembler.
const TOOL: &str = "{id:\"minecraft:netherite_pickaxe\",count:1}";

fn read_int(nbt: &Compound, name: &'static str) -> i32 {
    read_energy(nbt, name)
}

fn read_digging(nbt: &Compound) -> Option<[i32; 3]> {
    match nbt.get(&key(nbt, DIGGING)) {
        Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    }
}

fn write_digging(nbt: &mut Compound, at: Option<[i32; 3]>) {
    let k = key(nbt, DIGGING);
    match at {
        Some(p) => {
            let tag = Tag::IntArray(p.to_vec());
            if nbt.get(&k) != Some(&tag) {
                nbt.insert(k, tag);
            }
        }
        None => {
            nbt.remove(&k);
        }
    }
}

fn read_amplifier(nbt: &Compound) -> Amplifier {
    let mut a = Amplifier::default();
    if nbt.contains_key(&key(nbt, MAX)) {
        a.min = read_int(nbt, MIN);
        a.max = read_int(nbt, MAX);
    }
    a.delay = read_int(nbt, DELAY).max(0);
    a.ticks = read_int(nbt, TICKS).max(0);
    a.output = Output::from_index(read_int(nbt, OUTPUT));
    a.redstone = Redstone::from_index(read_int(nbt, REDSTONE));
    a
}

fn write_amplifier(nbt: &mut Compound, a: &Amplifier) {
    write_int(nbt, MIN, a.min);
    write_int(nbt, MAX, a.max);
    write_int(nbt, DELAY, a.delay);
    write_int(nbt, TICKS, a.ticks);
    write_int(nbt, OUTPUT, a.output.index());
    write_int(nbt, REDSTONE, a.redstone.index());
}

pub(super) fn container(k: Kind) -> ModContainer {
    let (slots, menu) = match k {
        // No screen: one hidden slot, no menu.
        Kind::Laser => (1, None),
        Kind::Amplifier => (1, Some(laser::AMPLIFIER)),
        Kind::TractorBeam => (laser::TRACTOR_SLOTS, Some(laser::TRACTOR_BEAM)),
    };
    let all: Vec<usize> = (0..slots as usize).filter(|_| k == Kind::TractorBeam).collect();
    ModContainer {
        slots: slots as usize,
        // The tractor beam's slots are output slots (`OutputInventorySlot`): hoppers take from them.
        faces: std::array::from_fn(|_| if k == Kind::TractorBeam { all.clone() } else { Vec::new() }),
        inputs: Vec::new(),
        outputs: if k == Kind::TractorBeam { all.clone() } else { Vec::new() },
        menu: menu.map(str::to_owned),
    }
}

/// The Laser takes energy from cables on every side; the receptors take laser energy only.
pub(super) fn energy_buffer(k: Kind) -> ModEnergyBuffer {
    let capacity = k.capacity();
    let external = k.takes_external_energy();
    ModEnergyBuffer {
        capacity,
        max_insert: if external { capacity } else { 0 },
        max_extract: 0,
        insert_faces: [external; 6],
        extract_faces: [false; 6],
    }
}

/// Amplifiers that give a redstone signal now, by dimension and position, and its strength
/// (`block_signal` sees only a state). An entry goes when the block at its place changes (`forget`).
static SIGNALS: Mutex<BTreeMap<(String, [i32; 3]), i32>> = Mutex::new(BTreeMap::new());

fn set_signal(host: &mut dyn ServerHost, pos: [i32; 3], level: i32) {
    let dimension = host.dimension().to_owned();
    let old = {
        let mut map = SIGNALS.lock().unwrap_or_else(|e| e.into_inner());
        let k = (dimension.clone(), pos);
        if level > 0 { map.insert(k, level) } else { map.remove(&k) }
    };
    if old.unwrap_or(0) != level {
        host.update_signal_neighbors(&dimension, pos);
    }
}

/// An amplifier's weak signal on every side (`TileEntityLaserAmplifier.getRedstoneLevel`); its block
/// state must still be an amplifier's (`active` is a property of the laser blocks).
pub fn signal(level: &dyn mod_api::LevelHost, dimension: &str, pos: [i32; 3], state: mod_api::BlockState) -> Option<i32> {
    let s = *SIGNALS.lock().unwrap_or_else(|e| e.into_inner()).get(&(dimension.to_owned(), pos))?;
    level.state_with_property(state, "active", "true").or(level.state_with_property(state, "active", "false"))?;
    Some(s)
}

/// An amplifier that was broken, blown up or replaced gives no signal.
pub(super) fn forget(dimension: &str, pos: [i32; 3]) {
    SIGNALS.lock().unwrap_or_else(|e| e.into_inner()).remove(&(dimension.to_owned(), pos));
}

/// Adds `stack` to the tractor beam's slots (onto matching stacks first, then into empty slots); what
/// did not fit comes back.
fn store(host: &dyn Host, items: &mut [Option<ItemStack>], mut stack: ItemStack) -> Option<ItemStack> {
    let max = host.max_stack(&compat::item_id(host, &stack)).unwrap_or(64);
    for have in items.iter_mut().flatten() {
        if have.is_stackable_with(&stack) && have.count() < max {
            let n = (max - have.count()).min(stack.count());
            let _ = have.set_count(have.count() + n);
            stack = stack.shrink(n)?;
        }
    }
    for slot in items.iter_mut() {
        if slot.is_none() {
            let n = max.min(stack.count());
            let mut part = stack.clone();
            let _ = part.set_count(n);
            *slot = Some(part);
            stack = stack.shrink(n)?;
        }
    }
    Some(stack)
}

/// What a laser at `pos` gives a receptor at `at`: an amplifier or tractor beam stores it, a Laser
/// Focus Matrix heats its reactor. Whether `at` was a receptor (`canLasersDig` false).
fn receive(host: &mut dyn ServerHost, at: [i32; 3], energy: i32) -> bool {
    if fusions::laser_energy(host, at, energy as i64) {
        return true;
    }
    let Some(k) = laser::find(&host.block(at)).filter(|k| k.is_receptor()) else { return false };
    let capacity = k.capacity();
    host.change_mod_block_entity(at, &mut |m| {
        let theirs = read_energy(&m.nbt, ENERGY).clamp(0, capacity);
        write_int(&mut m.nbt, ENERGY, theirs + energy.min(capacity - theirs));
    });
    true
}

/// `TileEntityBasicLaser.fireLaser`: one shot of `firing` FE along the block's facing. Whether an
/// entity was in the beam.
fn fire(host: &mut dyn ServerHost, pos: [i32; 3], k: Kind, firing: i32, nbt: &mut Compound, items: &mut [Option<ItemStack>]) -> bool {
    let dimension = host.dimension().to_owned();
    let Some(level) = host.level(&dimension) else { return false };
    let face = facing(&*host, pos);
    let d = cube::OFFSETS[face].map(f64::from);
    let axis = (0..3).find(|&a| d[a] != 0.0).unwrap_or(0);
    let from: [f64; 3] = std::array::from_fn(|a| pos[a] as f64 + 0.5 + d[a] * 0.501);
    let mut to: [f64; 3] = std::array::from_fn(|a| from[a] + d[a] * (laser::RANGE - 0.002));
    let hit = level.clip(&*host, from, to, ClipBlock::Outline, ClipFluid::None).filter(|h| !h.miss);
    if let Some(h) = hit {
        to = h.location;
    }
    let (lo, hi) = laser::beam_box(from, to, axis, laser::energy_scale(firing));
    let mut entities: Vec<(f64, mod_api::EntityRef)> = level
        .entities_in(&*host, lo, hi)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| {
            let p = e.position(&*host)?;
            Some(((0..3).map(|a| (p[a] - from[a]).powi(2)).sum::<f64>(), e))
        })
        .collect();
    entities.sort_by(|a, b| a.0.total_cmp(&b.0));
    let hit_entity = !entities.is_empty();
    let mut remaining = firing;
    for (_, e) in entities {
        if remaining <= 0 {
            break;
        }
        // The tractor beam takes the items it hits (`handleHitItem`).
        if k == Kind::TractorBeam {
            if let Some(item) = host.item_entity(e) {
                if let Some(stack) = item.stack(&*host) {
                    match store(&*host, items, stack) {
                        None => {
                            e.discard(host);
                        }
                        Some(rest) => {
                            let _ = item.set_stack(host, rest);
                        }
                    }
                }
                continue;
            }
        }
        // Worn MekaSuit pieces with the Laser Dissipation Unit take a share of the beam and let
        // another share through (`TileEntityBasicLaser`, `LaserDissipationHandler`).
        let (dissipation, refraction) = super::modules::laser_shielding(&*host, e);
        if dissipation > 0.0 {
            remaining = (remaining as f32 * (1.0 - dissipation.min(1.0))) as i32;
            if remaining <= 0 {
                break;
            }
        }
        let refracted = (remaining as f32 * refraction.min(1.0)) as i32;
        let damage = laser::damage(remaining - refracted);
        if damage <= 0.0 {
            if refracted > 0 {
                continue;
            }
            break;
        }
        if !e.fire_immune(&*host).unwrap_or(true) {
            e.set_remaining_fire_ticks(host, laser::fire_ticks(remaining));
        }
        if e.hurt(host, laser::DAMAGE_TYPE, damage, None, None).unwrap_or(false) {
            remaining -= laser::energy_for_damage(damage, remaining);
        }
    }
    // What is left digs the block the beam ends on, or goes to a receptor.
    let target = hit.map(|h| h.block).filter(|_| remaining > 0);
    let Some(at) = target else {
        write_digging(nbt, None);
        write_long(nbt, PROGRESS, 0);
        return hit_entity;
    };
    if read_digging(nbt) != Some(at) {
        write_digging(nbt, Some(at));
        write_long(nbt, PROGRESS, 0);
    }
    if receive(host, at, remaining) {
        return hit_entity;
    }
    let Some(state) = level.block_state(&*host, at) else { return hit_entity };
    let hardness = mod_api::HostBlockStates::block_states(&*host).destroy_speed(state).unwrap_or(-1.0);
    let (progress, broke) = laser::dig(read_long(nbt, PROGRESS), remaining, hardness);
    write_long(nbt, PROGRESS, progress);
    if broke {
        let tool = host.item_from_snbt(TOOL);
        if k == Kind::TractorBeam {
            // Drops go into the beam's slots; what does not fit lands two blocks in front of it.
            let drops = host.destroy_block(at, tool.as_ref(), true).unwrap_or_default();
            let drop_at = cube::OFFSETS[face].map(|v| v * 2);
            let drop_at = [pos[0] + drop_at[0], pos[1] + drop_at[1], pos[2] + drop_at[2]];
            for drop in drops {
                if let Some(rest) = store(&*host, items, drop) {
                    let _ = level.pop_resource(host, drop_at, rest);
                }
            }
        } else {
            let _ = host.destroy_block(at, tool.as_ref(), false);
        }
        write_digging(nbt, None);
    }
    hit_entity
}

/// One tick (`TileEntityBasicLaser.onUpdateServer`): fire if the buffer holds a whole shot, set the
/// `active` state, the amplifier's signal, the screen data.
pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, k: Kind) {
    let pos = event.pos;
    let e = &mut **event.entity;
    let capacity = k.capacity();
    let mut stored = read_energy(&e.nbt, ENERGY).clamp(0, capacity);
    let mut amp = (k == Kind::Amplifier).then(|| read_amplifier(&e.nbt));
    let allowed = match amp.as_ref() {
        Some(a) => {
            let dimension = host.dimension().to_owned();
            let powered = host.neighbor_signal(&dimension, pos) > 0;
            let last = read_int(&e.nbt, LAST_POWERED) != 0;
            write_int(&mut e.nbt, LAST_POWERED, powered as i32);
            a.redstone.active(powered, last)
        }
        None => true,
    };
    let firing = laser::to_fire(k, stored, amp.as_mut(), allowed);
    let mut hit_entity = false;
    if firing > 0 {
        stored -= firing;
        write_int(&mut e.nbt, ENERGY, stored);
        hit_entity = fire(host, pos, k, firing, &mut e.nbt, &mut e.items);
    } else {
        write_digging(&mut e.nbt, None);
        write_long(&mut e.nbt, PROGRESS, 0);
    }
    let want = if firing > 0 { "true" } else { "false" };
    if host.block_property(pos, "active").as_deref() != Some(want) {
        host.set_block_property_at(pos, "active", want);
    }
    let data = match amp {
        Some(a) => {
            write_amplifier(&mut e.nbt, &a);
            set_signal(host, pos, a.redstone_level(hit_entity, stored));
            laser::amplifier_data(&a, stored, firing).to_vec()
        }
        None if k == Kind::TractorBeam => vec![stored, firing],
        None => Vec::new(),
    };
    if e.data != data {
        e.data = data;
    }
}

pub(super) fn screen(k: Kind) -> NativeScreen {
    match k {
        Kind::TractorBeam => NativeScreen {
            width: 176.0,
            height: 166.0,
            slots: (0..laser::TRACTOR_SLOTS as usize)
                .map(|i| Some([8.0 + 18.0 * (i % 9) as f32, 18.0 + 18.0 * (i / 9) as f32]))
                .collect(),
            inventory_y: 84.0,
            inventory_x: 8.0,
            own_labels: true,
            own_background: false,
            ..Default::default()
        },
        _ => NativeScreen {
            width: 176.0,
            height: 166.0,
            slots: vec![None],
            inventory_y: 84.0,
            inventory_x: 8.0,
            own_labels: true,
            own_background: false,
            ..Default::default()
        },
    }
}

fn draw_button(host: &dyn ClientHost, event: &mut ScreenDrawEvent, rect: [f32; 4], label: &str) {
    let [x, y] = event.origin;
    let [bx, by, bw, bh] = rect;
    host.fill(event.batch, [x + bx, y + by, bw, bh], 0xFF262A2F);
    host.fill(event.batch, [x + bx + 1.0, y + by + 1.0, bw - 2.0, bh - 2.0], 0xFF3E7BB6);
    host.text(event.batch, label, [x + bx + 3.0, y + by + 2.0], 0xFFFFFF, true);
}

/// `GuiLaserAmplifier` (thresholds and delay as text with step buttons) and `GuiLaserTractorBeam`.
pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent, k: Kind) {
    let [x, y] = event.origin;
    let d = |i: usize| event.data.get(i).copied().unwrap_or(0);
    let default_title = if k == Kind::Amplifier { "Laser Amplifier" } else { "Laser Tractor Beam" };
    let title = host.screen_title().unwrap_or_else(|| default_title.to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    host.text(event.batch, "Inventory", [x + 8.0, y + 73.0], 0x404040, false);
    if k != Kind::Amplifier {
        return;
    }
    for (i, line) in laser::amplifier_lines(event.data).iter().enumerate() {
        let row = [8.0, 22.0, 36.0, 50.0, 80.0][i];
        host.text(event.batch, line, [x + 8.0, y + row], 0x333333, false);
    }
    for (id, rect, label) in laser::BUTTONS {
        let label = match id {
            laser::BUTTON_OUTPUT => format!("Out: {}", Output::from_index(d(laser::DATA_OUTPUT)).label()),
            laser::BUTTON_REDSTONE => format!("RS: {}", Redstone::from_index(d(laser::DATA_REDSTONE)).label()),
            _ => label.to_owned(),
        };
        draw_button(host, event, rect, &label);
    }
    generators::energy_bar(host, event.batch, event.origin, d(laser::DATA_ENERGY), laser::AMPLIFIER_CAPACITY);
}

pub(super) fn click(k: Kind, at: [f32; 2]) -> Option<i32> {
    (k == Kind::Amplifier).then(|| laser::BUTTONS.iter().find(|(_, r, _)| machine::inside(*r, at)).map(|b| b.0)).flatten()
}

pub(super) fn button(event: &mut MenuButtonEvent, k: Kind) {
    if k != Kind::Amplifier {
        return;
    }
    let e = &mut *event.entity;
    let mut a = read_amplifier(&e.nbt);
    laser::amplifier_button(&mut a, event.id);
    write_amplifier(&mut e.nbt, &a);
    let stored = read_energy(&e.nbt, ENERGY);
    let fired = e.data.get(laser::DATA_FIRED).copied().unwrap_or(0);
    e.data = laser::amplifier_data(&a, stored, fired).to_vec();
}
