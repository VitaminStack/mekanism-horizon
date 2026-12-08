//! The host side of the Cardboard Box (Wave 6): boxing a block with its block entity data, putting
//! it back, and the filled box as an item. The rules are Horizon-free in `cardboard.rs`.
//!
//! - **Boxing** (an empty box in the main hand, not sneaking, right click on a block): the block's
//!   state (`block_state_string`) and its block entity's whole saved data (`BlockEntityRef::data`,
//!   `saveWithoutMetadata`; for this mod's blocks that is every `mekanism_*` key, the energy, tanks
//!   and `Items`) go into the box's own block entity under `mekanism_block_data`. The block entity
//!   is removed first (`remove_block_entity`: its contents go with the data, nothing spills), then the
//!   box replaces the block (`storage=true`). One empty box is used up (not in creative mode).
//! - **Unboxing** (sneak, empty hand, right click on a filled box): the saved state is set again and
//!   its block entity gets the saved data (`replace_data`); only then an empty box drops. A state
//!   that no longer parses leaves the box as it is.
//! - **Breaking a filled box** drops it with the data in `minecraft:custom_data` (upstream copies
//!   `mekanism:block_data`); placing that item makes a filled box again.
//!
//! Blocks of this mod that are tied to their position or to other blocks are refused (`bound`):
//! multiblock shells and bounding blocks, the multiblock generators, the Digital Miner, Seismic
//! Vibrator and Security Desk (two high), QIO blocks, the Teleporter and the Quantum Entangloporter
//! (frequency registries). Boxing replaces the block without `break_block`, so their bookkeeping would
//! be skipped.
//!
//! Not ported: the `UPDATE_SUPPRESS_DROPS` item monitor (not needed: the block entity is gone before
//! the block), the break and place events fired for protection mods (`canReplace`), the "unbox"
//! advancement, `strictUnboxing` and the client update of the box's model data.

use std::sync::Mutex;

use mod_api::{BlockUpdateFlags, Compound, ItemStack, ServerHost, Tag};

use crate::cardboard::{self, BreakMemory, Target};
use crate::compat::{self, HostExt, ServerExt};
use crate::{generator, kind, radiations, special, Kind};

pub use crate::cardboard::BLOCK;

/// The boxed block: `{state: "<block>[props]", nbt: {...}}` (upstream `MekanismDataComponents.BLOCK_DATA`).
const DATA: &str = "mekanism_block_data";
const STATE: &str = "state";
const NBT: &str = "nbt";

/// What filled boxes broken by a player this tick held, for their drop (`cardboard::BreakMemory`).
static BROKEN: Mutex<Option<BreakMemory<Compound>>> = Mutex::new(None);

fn broken_map<R>(f: impl FnOnce(&mut BreakMemory<Compound>) -> R) -> R {
    let mut guard = BROKEN.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(BreakMemory::default))
}

/// The start of a server tick: entries of breaks that made no drop are dropped.
pub(super) fn server_tick() {
    broken_map(BreakMemory::end_tick);
}

/// This mod's blocks that cannot move alone (see the module notes).
fn bound(block: &str) -> bool {
    match kind(block) {
        Some(Kind::Multiblock(_) | Kind::Bounding | Kind::Teleporter | Kind::Entangloporter) => true,
        Some(Kind::Generator(g)) => generator::is_multiblock(g),
        Some(Kind::Special(b)) => matches!(
            b,
            special::Block::DigitalMiner | special::Block::SeismicVibrator | special::Block::SecurityDesk | special::Block::Qio(_)
        ),
        _ => block == generator::BOUNDING,
    }
}

fn box_data(nbt: &Compound) -> Option<Compound> {
    match nbt.get(&DATA.into()) {
        Some(Tag::Compound(c)) => c.get(&STATE.into()).is_some().then(|| c.clone()),
        _ => None,
    }
}

fn string_of(c: &Compound, name: &str) -> Option<String> {
    match c.get(&name.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// The right click of `lib.rs` (before the block's own use): box the block, or unbox a filled box.
/// Whether it was the box's (the click then stops).
pub(super) fn right_click(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    let held = host.held();
    let sneaking = host.sneaking();
    let block = host.block(pos);
    match held {
        Some((item, _, plain)) if item == BLOCK && plain && !sneaking && block != BLOCK => box_block(host, pos, &block),
        None if sneaking && block == BLOCK => unbox(host, pos),
        _ => false,
    }
}

/// `ItemBlockCardboardBox.onItemUseFirst`. A refused block is still the box's click (upstream: FAIL).
fn box_block(host: &mut dyn ServerHost, pos: [i32; 3], block: &str) -> bool {
    let dimension = host.dimension().to_owned();
    let Some(level) = host.level(&dimension) else { return false };
    let Some(state) = level.block_state(&*host, pos) else { return false };
    let entity = host.mod_block_entity(pos);
    let target = Target {
        block,
        destroy_speed: mod_api::HostBlockStates::block_states(&*host).destroy_speed(state),
        blacklisted: host.block_name_in_tag(block, cardboard::BLACKLIST_TAG).unwrap_or(false),
        bound: bound(block),
        radioactive: entity.as_ref().is_some_and(|e| radiations::dumped_by(&e.id, &e.nbt, false) > 0.0),
    };
    if cardboard::may_box(&target).is_err() {
        return true;
    }
    let Some(state_string) = host.block_state_string(state) else { return true };
    let Some(box_state) = host.block_state_id(&format!("{BLOCK}[storage=true]")) else { return true };
    let saved = match host.block_entity(level, pos) {
        Some(be) => {
            let Some(data) = be.data(&*host) else { return true };
            // Contents leave with the data: the removal drops nothing.
            if !level.remove_block_entity(host, pos) {
                return true;
            }
            Some(data)
        }
        None => None,
    };
    let mut data = Compound::new();
    data.insert(STATE.into(), Tag::String(state_string.as_str().into()));
    if let Some(nbt) = saved.clone() {
        data.insert(NBT.into(), Tag::Compound(nbt));
    }
    if !level.set_block(host, pos, box_state, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS).unwrap_or(false) {
        // The swap failed after the block entity was removed: put it back, or hand the data out.
        if let Some(nbt) = saved {
            if !restore(host, level, pos, state, nbt) {
                drop_filled(host, level, pos, data);
            }
        }
        return true;
    }
    host.change_mod_block_entity(pos, &mut |m| {
        m.nbt.insert(DATA.into(), Tag::Compound(data.clone()));
    });
    let creative = host.acting_player().is_some_and(|p| p.game_mode == 1);
    if !creative {
        host.take_items(BLOCK, 1);
    }
    true
}

/// After a failed swap: the original block gets a block entity with `nbt` again. The block entity
/// was removed, so a missing one is made by setting the state anew (through air: the same state
/// is no change). Whether the data is back in the world.
fn restore(host: &mut dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3], state: mod_api::BlockState, nbt: Compound) -> bool {
    let flags = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS;
    if host.block_entity(level, pos).is_none() {
        if level.block_state(&*host, pos) == Some(state) {
            // Air takes nothing with it: the block entity is already gone.
            let Some(air) = host.block_state_id("minecraft:air") else { return false };
            if !level.set_block(host, pos, air, flags).unwrap_or(false) {
                return false;
            }
        }
        if !level.set_block(host, pos, state, flags).unwrap_or(false) {
            return false;
        }
    }
    match host.block_entity(level, pos) {
        Some(be) => be.replace_data(host, nbt).is_ok(),
        None => false,
    }
}

/// The last resort when nothing could be put back: a filled box item with the data drops at `pos`
/// (the held empty box is used for it), so the contents are never lost.
fn drop_filled(host: &mut dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3], data: Compound) {
    let Some(mut filled) = compat::stack_of(&*host, BLOCK, 1) else { return };
    let mut custom = compat::custom_data(&filled).unwrap_or_default();
    custom.insert(DATA.into(), Tag::Compound(data));
    compat::set_custom_data(&mut filled, custom);
    let _ = level.pop_resource(host, pos, filled);
    let creative = host.acting_player().is_some_and(|p| p.game_mode == 1);
    if !creative {
        host.take_items(BLOCK, 1);
    }
}

/// `BlockCardboardBox.useWithoutItem` with sneak.
fn unbox(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    let Some(data) = host.mod_block_entity(pos).and_then(|e| box_data(&e.nbt)) else { return false };
    let Some(state_string) = string_of(&data, STATE) else { return true };
    let Some(state) = host.block_state_id(&state_string) else { return true };
    let dimension = host.dimension().to_owned();
    let Some(level) = host.level(&dimension) else { return true };
    if !level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS).unwrap_or(false) {
        return true;
    }
    if let Some(Tag::Compound(nbt)) = data.get(&NBT.into()) {
        if let Some(be) = host.block_entity(level, pos) {
            let _ = be.replace_data(host, nbt.clone());
        }
    }
    if let Some(empty) = compat::stack_of(&*host, BLOCK, 1) {
        let _ = level.pop_resource(host, pos, empty);
    }
    true
}

/// A player breaks a filled box: remember what it held, for the drop.
pub(super) fn broken(host: &mut dyn ServerHost, pos: [i32; 3]) {
    if host.block(pos) != BLOCK {
        return;
    }
    let dimension = host.dimension().to_owned();
    let data = host.mod_block_entity(pos).and_then(|e| box_data(&e.nbt));
    broken_map(|m| m.broken(&dimension, pos, data));
}

/// The box's drop keeps what it held (`copy_components` of `mekanism:block_data`).
pub(super) fn fill_drops(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], drops: &mut [ItemStack]) {
    let live = host.mod_block_entity(pos).filter(|e| e.id == BLOCK).map(|e| box_data(&e.nbt));
    let Some(data) = broken_map(|m| m.drop_data(dimension, pos, live)) else { return };
    for drop in drops.iter_mut() {
        if compat::item_id(&*host, drop) != BLOCK {
            continue;
        }
        let mut custom = compat::custom_data(drop).unwrap_or_default();
        custom.insert(DATA.into(), Tag::Compound(data.clone()));
        compat::set_custom_data(drop, custom);
        // One box holds one block.
        return;
    }
}

/// Placing a filled box: the box takes the data back and shows `storage=true`
/// (`BlockCardboardBox.getStateForPlacement`). Whether the stack was a box.
pub(super) fn place(host: &mut dyn ServerHost, pos: [i32; 3], stack: &ItemStack) -> bool {
    if compat::item_id(&*host, stack) != BLOCK {
        return false;
    }
    let Some(data) = compat::custom_data(stack).and_then(|c| box_data(&c)) else { return true };
    host.change_mod_block_entity(pos, &mut |m| {
        m.nbt.insert(DATA.into(), Tag::Compound(data.clone()));
    });
    host.set_block_property_at(pos, "storage", "true");
    true
}

/// The filled box's tooltip: the block it holds.
pub(super) fn tooltip(stack: &ItemStack) -> Option<String> {
    let data = compat::custom_data(stack).and_then(|c| box_data(&c))?;
    let state = string_of(&data, STATE)?;
    Some(format!("Block: {}", cardboard::state_block(&state)))
}
