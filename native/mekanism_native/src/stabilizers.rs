//! The host side of the Dimensional Stabilizer (Wave 6): energy, the grid screen and the chunk
//! tickets. The grid, usage and button rules are Horizon-free in `stabilizer.rs`.
//!
//! Chunk loading uses Horizon's ticket controllers (NeoForge's `TicketController`): one controller
//! `mekanism:chunk_loader` (upstream's id), registered in `Hooks::register`. While the stabilizer runs
//! it holds each chunk of its grid with a natural-spawning ticket owned by its block
//! (`TicketOwner::Block`); when it stops, the tickets go. Horizon saves them with the world
//! (`data/horizon/mod_chunk_tickets.dat`).
//!
//! Which tickets a stabilizer holds is asked from the level (`mod_forced_chunks`) only when what it
//! wants changed since the last tick (an in-memory note per position), so a restart or another
//! dimension starts by reconciling. A stabilizer that is replaced or removed (broken, blown up, boxed,
//! `/setblock`) is heard in `block_changed`; its tickets are released at the start of the next
//! server tick (`block_changed` cannot write).
//!
//! Not ported: the Energy Upgrade (upstream's only upgrade for it): the buffer stays 60 FE, so at most
//! four chunks run, as upstream without upgrades; redstone control and the comparator signal; the
//! visuals tab (the chunk outline); the grid kept in the item when broken; `allowChunkloading`
//! (always on) and the computer methods.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use mod_api::{ClientHost, Compound, ItemStack, ModContainer, ModEnergyBuffer, ServerHost, Tag, TicketController, TicketOwner};

use crate::compat::{self, BlockEntityTickEvent, ContainerAcceptsEvent, HostExt, MenuButtonEvent, NativeScreen, ScreenDrawEvent, ServerExt};
use crate::stabilizer::{self, Grid};
use crate::{generator, generators, heaters, item_buffer, key, read_energy, write_int, ENERGY};

/// The grid (`SerializationConstants.STABILIZER_CHUNKS_TO_LOAD`): one byte per cell, `x * 5 + z`.
const GRID: &str = "mekanism_stabilizer_chunks";
/// Upstream's controller id (`TileComponentChunkLoader.TICKET_CONTROLLER`).
const CONTROLLER_NAME: &str = "chunk_loader";

static CONTROLLER: OnceLock<TicketController> = OnceLock::new();
/// The chunks each stabilizer was last brought to hold, by dimension and position.
static APPLIED: Mutex<Option<HashMap<(String, [i32; 3]), Vec<[i32; 2]>>>> = Mutex::new(None);
/// Removed stabilizers whose tickets go at the next server tick.
static RELEASE: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

fn applied<R>(f: impl FnOnce(&mut HashMap<(String, [i32; 3]), Vec<[i32; 2]>>) -> R) -> R {
    let mut guard = APPLIED.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

/// Registers the controller (from `Hooks::register`, once).
pub(super) fn register(r: &mut dyn mod_api::Registrar) {
    let controller = r.register_ticket_controller(CONTROLLER_NAME, false);
    let _ = CONTROLLER.set(controller);
}

pub(super) fn container() -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| vec![0]),
        inputs: vec![0],
        outputs: Vec::new(),
        menu: Some(stabilizer::BLOCK.to_owned()),
    }
}

/// `FixedUsageEnergyContainer.input`: takes energy on every side, gives none.
pub(super) fn energy_buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: stabilizer::CAPACITY,
        max_insert: stabilizer::CAPACITY,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    }
}

pub(super) fn screen() -> NativeScreen {
    NativeScreen {
        width: generator::WIDTH,
        height: generator::HEIGHT,
        slots: vec![Some(stabilizer::ENERGY_SLOT)],
        inventory_y: generator::INVENTORY_Y,
        inventory_x: 8.0,
        own_labels: true,
        own_background: false,
        ..Default::default()
    }
}

/// The energy slot takes only what holds energy.
pub(super) fn accepts(event: &ContainerAcceptsEvent<'_>) -> bool {
    compat::item_id_hostless(event.stack).is_some_and(|id| item_buffer(id).is_some())
}

fn read_grid(nbt: &Compound) -> Grid {
    match nbt.get(&key(nbt, GRID)) {
        Some(Tag::ByteArray(b)) => Grid::from_bytes(b),
        _ => Grid::default(),
    }
}

fn write_grid(nbt: &mut Compound, grid: &Grid) {
    let k = key(nbt, GRID);
    let tag = Tag::ByteArray(grid.to_bytes());
    if nbt.get(&k) != Some(&tag) {
        nbt.insert(k, tag);
    }
}

/// Brings the stabilizer's tickets in `dimension` to `wanted`. Asks the level only when `wanted`
/// changed since the last call for this position.
pub(super) fn sync(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], wanted: Vec<[i32; 2]>) {
    let place = (dimension.to_owned(), pos);
    if applied(|a| a.get(&place) == Some(&wanted)) {
        return;
    }
    if set_tickets(host, dimension, pos, &wanted) {
        applied(|a| a.insert(place, wanted));
    }
}

/// Releases what the owner holds outside `wanted` and holds the rest of `wanted`. False when the
/// controller or the level is missing (nothing changed, tried again next tick).
fn set_tickets(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], wanted: &[[i32; 2]]) -> bool {
    let Some(&controller) = CONTROLLER.get() else { return false };
    let Some(level) = host.level(dimension) else { return false };
    let owner = TicketOwner::Block(pos);
    let Some(tickets) = level.mod_forced_chunks(&*host, controller) else { return false };
    let mine: Vec<([i32; 2], bool)> = tickets.into_iter().filter(|(o, _, _)| *o == owner).map(|(_, c, n)| (c, n)).collect();
    // A ticket of the other kind (not natural-spawning) is not upstream's: release it too.
    let held: Vec<[i32; 2]> = mine.iter().filter(|(_, n)| *n).map(|(c, _)| *c).collect();
    let (release, hold) = stabilizer::diff(&held, wanted);
    for (chunk, natural) in mine {
        if !natural || release.contains(&chunk) {
            if let Some(c) = level.chunk_ref(&*host, chunk) {
                c.set_mod_forced(host, controller, owner, false, natural);
            }
        }
    }
    for chunk in hold {
        if let Some(c) = level.chunk_ref(&*host, chunk) {
            c.set_mod_forced(host, controller, owner, true, true);
        }
    }
    true
}

pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent) {
    let pos = event.pos;
    let grid = read_grid(&event.entity.nbt);
    let mut energy = read_energy(&event.entity.nbt, ENERGY).clamp(0, stabilizer::CAPACITY);
    let mut items: Vec<Option<ItemStack>> = event.entity.items.clone();
    items.resize(1, None);
    heaters::charge(&*host, &mut items, &mut energy, stabilizer::CAPACITY);
    let (left, active) = stabilizer::run(energy, grid.usage());
    energy = left;
    let want = if active { "true" } else { "false" };
    if host.block_property(pos, "active").as_deref() != Some(want) {
        host.set_block_property_at(pos, "active", want);
    }
    let wanted = if active { grid.chunks(stabilizer::chunk_of(pos)) } else { Vec::new() };
    let dimension = host.dimension().to_owned();
    sync(host, &dimension, pos, wanted);

    let e = &mut *event.entity;
    if e.items != items {
        e.items = items;
    }
    write_int(&mut e.nbt, ENERGY, energy);
    write_grid(&mut e.nbt, &grid);
    let data = stabilizer::menu_data(energy, active, &grid).to_vec();
    if e.data != data {
        e.data = data;
    }
}

/// A grid button (`GuiInteraction.TOGGLE_CHUNKLOAD`, `ENABLE_RADIUS_CHUNKLOAD`, `DISABLE_RADIUS_CHUNKLOAD`);
/// the tickets follow in the next tick.
pub(super) fn button(_host: &mut dyn ServerHost, event: &mut MenuButtonEvent) {
    let e = &mut *event.entity;
    let mut grid = read_grid(&e.nbt);
    if stabilizer::press(&mut grid, event.id) {
        write_grid(&mut e.nbt, &grid);
        let energy = read_energy(&e.nbt, ENERGY);
        let active = e.data.get(stabilizer::DATA_ACTIVE).copied().unwrap_or(0) != 0;
        e.data = stabilizer::menu_data(energy, active, &grid).to_vec();
    }
}

pub(super) fn click(at: [f32; 2], right: bool) -> Option<i32> {
    stabilizer::button_at(at, right)
}

/// `GuiDimensionalStabilizer`: the 5 x 5 grid (blue: held, grey: not; the middle is the stabilizer's
/// own chunk), the state and the energy bar.
pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent) {
    let [x, y] = event.origin;
    let data = event.data.to_vec();
    let d = |i: usize| data.get(i).copied().unwrap_or(0);
    let title = host.screen_title().unwrap_or_else(|| "Dimensional Stabilizer".to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    let grid = stabilizer::grid_of(&data);
    for gx in 0..stabilizer::DIAMETER {
        for gz in 0..stabilizer::DIAMETER {
            let cx = x + stabilizer::GRID_X + stabilizer::CELL * gx as f32;
            let cy = y + stabilizer::GRID_Y + stabilizer::CELL * gz as f32;
            let middle = gx == stabilizer::DIAMETER / 2 && gz == stabilizer::DIAMETER / 2;
            let color = match (middle, grid.at(gx, gz)) {
                (true, _) => 0xFF1F1FAA,
                (false, true) => 0xFF3F5FD0,
                (false, false) => 0xFF6B6B6B,
            };
            host.fill(event.batch, [cx, cy, stabilizer::CELL, stabilizer::CELL], 0xFF2A2A2A);
            host.fill(event.batch, [cx + 1.0, cy + 1.0, stabilizer::CELL - 2.0, stabilizer::CELL - 2.0], color);
        }
    }
    let (status, color) = if d(stabilizer::DATA_ACTIVE) != 0 { ("Active", 0x3CFE9A) } else { ("Idle", 0xAA3333) };
    host.text(event.batch, status, [x + 8.0, y + 20.0], color, false);
    host.text(event.batch, &format!("{} ch", grid.count()), [x + 8.0, y + 32.0], 0x404040, false);
    host.text(event.batch, &format!("{} FE/t", grid.usage()), [x + 8.0, y + 44.0], 0x404040, false);
    generators::energy_bar(host, event.batch, event.origin, d(stabilizer::DATA_ENERGY), stabilizer::CAPACITY);
    host.text(event.batch, "Inventory", [x + 8.0, y + generator::INVENTORY_Y - 10.0], 0x404040, false);
}

/// A stabilizer was replaced or removed (`block_changed`): its tickets go at the next server tick.
pub(super) fn removed(dimension: &str, pos: [i32; 3]) {
    applied(|a| a.remove(&(dimension.to_owned(), pos)));
    RELEASE.lock().unwrap_or_else(|e| e.into_inner()).push((dimension.to_owned(), pos));
}

/// At the start of a server tick: release the tickets of the stabilizers removed since the last one.
pub(super) fn server_tick(host: &mut dyn ServerHost) {
    let pending = std::mem::take(&mut *RELEASE.lock().unwrap_or_else(|e| e.into_inner()));
    for (dimension, pos) in pending {
        // Placed again at the same spot meanwhile: its own tick keeps what it wants.
        if host.level(&dimension).and_then(|l| l.block_state(&*host, pos)).and_then(|s| host.block_state_string(s)).is_some_and(|s| [stabilizer::BLOCK, crate::miner::BLOCK].iter().any(|b| s == *b || s.starts_with(&format!("{b}[")))) {
            continue;
        }
        set_tickets(host, &dimension, pos, &[]);
    }
}

/// The world closes: what was applied is asked again from the next world.
pub(super) fn forget_all() {
    applied(|a| a.clear());
}
