//! Obsidian TNT of Mekanism: Additions (M12): fuse and blast radius as in Mekanism.
//!
//! `mekanismadditions` is a content-only mod; its block takes over the `minecraft:tnt` template, so
//! Horizon primes it as vanilla TNT (fuse 80 ticks, power 4). This package only listens to global
//! hooks and names the block by its id, so it needs no part on the block and owns no
//! `mekanismadditions` namespace. Without that mod the block never appears and nothing happens.
//!
//! Mekanism spawns its own `EntityObsidianTNT` (`BlockObsidianTNT.createAndAddEntity`,
//! `wasExploded`). Here the primed TNT Horizon spawns at the block is changed as it joins the
//! level (`/data merge entity` semantics): `fuse`, `explosion_power` and `block_state`, the
//! values `EntityObsidianTNT.setData` sets.
//!
//! Which primed TNT is ours: Horizon tells `block_changed` when the block is taken out (fire,
//! redstone, a blast, after a flint and steel), and `tnt_primed` when it is lit (with the block
//! still there for a flint and steel, already gone for fire and redstone; not for a blast). The
//! entity joins later, between the tick's phases, at the block's bottom centre.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use mod_api::{Compound, EntityJoinLevelEvent, ServerHost, Tag, TntPrimedEvent};

use crate::compat::HostExt;
use crate::key;

pub const BLOCK: &str = "mekanismadditions:obsidian_tnt";
/// `AdditionsConfig.obsidianTNTDelay`: 5 seconds.
pub const FUSE: i16 = 100;
/// `AdditionsConfig.obsidianTNTBlastRadius`.
pub const POWER: f32 = 12.0;
/// Server ticks a removed or lit block waits for its primed TNT to join.
const WAIT_TICKS: u64 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cause {
    /// Lit by a player, fire, redstone, an arrow or a dispenser: the full fuse.
    Lit,
    /// Set off by a blast (`wasExploded`): Horizon's short random fuse stays. Mekanism draws it
    /// from its own fuse (12 to 36 ticks); vanilla's is 10 to 29.
    Blast,
}

struct Waiting {
    dimension: String,
    pos: [i32; 3],
    cause: Cause,
    tick: u64,
}

static WAITING: Mutex<Vec<Waiting>> = Mutex::new(Vec::new());
static TICK: AtomicU64 = AtomicU64::new(0);

fn waiting() -> std::sync::MutexGuard<'static, Vec<Waiting>> {
    WAITING.lock().unwrap_or_else(|e| e.into_inner())
}

/// `block_changed`: the block `old` at `pos` was replaced by another block. A primed TNT that
/// joins there next is ours, set off by a blast unless `tnt_primed` says it was lit.
pub fn removed(old: &str, dimension: &str, pos: [i32; 3]) {
    if old != BLOCK {
        return;
    }
    let mut w = waiting();
    if !w.iter().any(|e| e.dimension == dimension && e.pos == pos) {
        let tick = TICK.load(Ordering::Relaxed);
        w.push(Waiting { dimension: dimension.to_owned(), pos, cause: Cause::Blast, tick });
    }
}

/// `tnt_primed`: TNT at the position is lit. Ours when the block is still there (a flint and
/// steel) or was just taken out (fire, redstone).
pub fn tnt_primed(host: &mut dyn ServerHost, event: &mut TntPrimedEvent) {
    let dimension = host.dimension();
    let pos = event.pos;
    let mut w = waiting();
    if let Some(e) = w.iter_mut().find(|e| e.dimension == dimension && e.pos == pos) {
        e.cause = Cause::Lit;
    } else if host.block(pos) == BLOCK {
        let tick = TICK.load(Ordering::Relaxed);
        w.push(Waiting { dimension: dimension.to_owned(), pos, cause: Cause::Lit, tick });
    }
}

/// `entity_join_level`: a fresh primed TNT at a waiting block becomes Obsidian TNT.
pub fn entity_join_level(host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) {
    if event.kind != "minecraft:tnt" || event.loaded_from_disk {
        return;
    }
    let cause = {
        let mut w = waiting();
        if w.is_empty() {
            return;
        }
        let Some(at) = w.iter().position(|e| e.dimension == event.dimension && near(e.pos, event.pos)) else { return };
        w.remove(at).cause
    };
    let mut state = Compound::default();
    state.insert(key(&state, "Name"), Tag::String(BLOCK.into()));
    let mut nbt = Compound::default();
    nbt.insert(key(&nbt, "block_state"), Tag::Compound(state));
    nbt.insert(key(&nbt, "explosion_power"), Tag::Float(POWER.to_bits()));
    if cause == Cause::Lit {
        nbt.insert(key(&nbt, "fuse"), Tag::Short(FUSE));
    }
    if let Some(entity) = host.entity(event.entity) {
        entity.merge_nbt(host, nbt);
    }
}

/// The start of a server tick: what waited too long is forgotten.
pub fn server_tick() {
    let now = TICK.fetch_add(1, Ordering::Relaxed) + 1;
    let mut w = waiting();
    if !w.is_empty() {
        w.retain(|e| e.tick + WAIT_TICKS > now);
    }
}

/// Whether an entity at `at` stands where TNT primed from the block at `pos` starts: its bottom
/// centre, or a little above after a tick of its first hop (0.2 blocks up). Below the next block's
/// bottom, so TNT primed from the block above is not taken for this one.
fn near(pos: [i32; 3], at: [f64; 3]) -> bool {
    at[0].floor() as i32 == pos[0]
        && at[2].floor() as i32 == pos[2]
        && at[1] >= f64::from(pos[1]) - 0.5
        && at[1] < f64::from(pos[1]) + 1.0
}

