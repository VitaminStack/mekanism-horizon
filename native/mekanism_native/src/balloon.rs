//! Mekanism Additions' balloon (`EntityBalloon`, `ItemBalloon`, `BalloonRenderer`): the entity type
//! `mekanismadditions:balloon`, its tick, its drawing and the balloon items' clicks. The rules are in
//! `balloon_logic.rs`.
//!
//! Upstream: `src/additions/java/mekanism/additions/common/entity/EntityBalloon.java`,
//! `item/ItemBalloon.java`, `registries/AdditionsEntityTypes.java` (`BALLOON`),
//! `client/render/entity/BalloonRenderer.java`. Since Wave 6 `mekanismadditions` is a namespace of this
//! package (docs/sessions/w6-additions-fold.md), so the type keeps upstream's id.
//!
//! **Why a parrot.** Horizon `8a268c6`'s native general entity types are not sent to clients (not drawn,
//! not hittable), so, as the Robit (`robits.rs`), the balloon is a content living type:
//! `data/mekanismadditions/horizon/entity_type/balloon.json` on the parrot template (small, flies, never
//! hostile). The parrot's own behaviour is switched off per entity when it is summoned: `NoAI` (no goals:
//! no wandering, flying about, sitting or following), `NoGravity` (it floats; this code moves it),
//! `Silent` (no parrot sounds or mob imitations), `PersistenceRequired`. Clicks on it are refused (no
//! taming with seeds, no lead, no name tag). What stays of the parrot: its hit box (0.5 x 0.9, upstream
//! 0.4 x 0.45 raised by 0.275) and its health (1, from the content file).
//! - Tick (`entity_tick_post`): rise, follow the latched mob or player and lift it, stay on a block,
//!   pop above the build limit.
//! - Hit (`attack_entity`), or hurt by anything else but upstream's `balloon_invulnerable` damage types
//!   (`living_incoming_damage`): pop (sound, dust in its colour), gone without drops.
//! - Data (colour, latch) in the attachment `mekanismadditions:balloon`, saved with the entity and
//!   synced to clients, where the renderer reads the colour and whether it is latched.
//! - Drawn by an entity renderer: `item/balloon_latched` (latched) or `item/balloon_free`, tinted.
//!
//! Spawning waits for the next server tick (nothing is summoned while the player's state is swapped in,
//! as for the Robit); a balloon that cannot be summoned drops its item back.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, ClientHost, Compound, EntityRef, EntityUuid, Hand, Holder,
    HostSide, Identifier, InteractionResult, ItemStack, ModelRef, ParticleKey, ParticleOptions, Registrar, ServerHost,
    SoundSource, Tag,
};

use crate::balloon_logic::{self as logic, Latch};
use crate::compat::{self, HostExt, ServerExt};

/// `AdditionsSounds.POP` (`sounds.json`: `entity.balloon.pop`).
const POP_SOUND: &str = "mekanismadditions:entity.balloon.pop";
const AIR: &str = "minecraft:air";
const REPLACEABLE: &str = "minecraft:replaceable";
/// `AdditionsTags.DamageTypes.BALLOON_INVULNERABLE`: `#minecraft:is_fall` (fall, stalagmite),
/// `#neoforge:is_magic` (magic, indirect magic), drown, fly into wall. The tags are not read: these are
/// their vanilla 26.3 members.
const INVULNERABLE: [&str; 6] = [
    "minecraft:fall",
    "minecraft:stalagmite",
    "minecraft:magic",
    "minecraft:indirect_magic",
    "minecraft:drown",
    "minecraft:fly_into_wall",
];

/// One balloon's data: colour index into `logic::COLORS` and what it hangs on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Data {
    pub color: usize,
    pub latch: Latch,
}

impl Default for Data {
    fn default() -> Self {
        Self { color: logic::DEFAULT_COLOR, latch: Latch::None }
    }
}

fn uuid_ints(u: u128) -> Vec<i32> {
    vec![(u >> 96) as i32, (u >> 64) as i32, (u >> 32) as i32, u as i32]
}

/// Upstream's save keys: `color` (`SerializationConstants.COLOR`), `latched` (block pos),
/// `latched_entity` (the entity's UUID, as `EntityReference` saves it).
fn encode(d: &Data) -> Result<Compound, AttachmentError> {
    let mut c = Compound::new();
    c.insert("color".into(), Tag::String(logic::COLORS[d.color.min(logic::COLORS.len() - 1)].0.into()));
    match d.latch {
        Latch::None => {}
        Latch::Block(p) => {
            c.insert("latched".into(), Tag::IntArray(p.to_vec()));
        }
        Latch::Entity(u) => {
            c.insert("latched_entity".into(), Tag::IntArray(uuid_ints(u)));
        }
    }
    Ok(c)
}

fn decode(c: &Compound) -> Result<Data, AttachmentError> {
    let mut d = Data::default();
    if let Some(Tag::String(s)) = c.get(&"color".into()) {
        let s = s.to_string_lossy();
        d.color = logic::COLORS.iter().position(|(n, _)| *n == s).unwrap_or(logic::DEFAULT_COLOR);
    }
    match (c.get(&"latched".into()), c.get(&"latched_entity".into())) {
        (Some(Tag::IntArray(p)), _) if p.len() == 3 => d.latch = Latch::Block([p[0], p[1], p[2]]),
        (_, Some(Tag::IntArray(u))) if u.len() == 4 => {
            let w = |i: usize| u128::from(u[i] as u32);
            d.latch = Latch::Entity(w(0) << 96 | w(1) << 64 | w(2) << 32 | w(3));
        }
        _ => {}
    }
    Ok(d)
}

static DATA: AttachmentType<Data> = AttachmentType {
    namespace: "mekanismadditions",
    name: "balloon",
    default: Data::default,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: false,
    // The renderer needs the colour and whether it is latched (upstream: spawn data + synced data).
    sync: true,
};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A balloon to summon next server tick: where, with what, the item to give back if it fails, and the
/// replaceable blocks to clear once it is summoned (`ItemBalloon.useOn`).
struct Spawn {
    dimension: String,
    pos: [f64; 3],
    data: Data,
    item: ItemStack,
    clear: Vec<[i32; 3]>,
}

static SPAWNS: Mutex<Vec<Spawn>> = Mutex::new(Vec::new());
/// A new balloon's data, until a tick has read it back stored (it is written at once too).
static INIT: Mutex<BTreeMap<u32, Data>> = Mutex::new(BTreeMap::new());
/// Each free balloon's motion for its next tick (`getDeltaMovement`); not saved (a reload starts at
/// 0.04 up, where a free balloon's motion settles anyway).
static MOTION: Mutex<BTreeMap<u32, [f64; 3]>> = Mutex::new(BTreeMap::new());
/// Balloons hit or hurt since the last server tick, popped there: `living_incoming_damage` has no host, and
/// `attack_entity` runs with the attacking player's state swapped in (as the Robit defers its work).
static HURT: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());
/// `minecraft:dust`, requested in `register`.
static DUST: OnceLock<ParticleKey> = OnceLock::new();

/// `Hooks::register`: the dust particle key (the entity type is a content file).
pub fn register(r: &mut dyn Registrar) {
    let _ = DUST.set(r.particle_key("minecraft:dust"));
}

fn data(host: &mut dyn ServerHost, id: u32) -> Data {
    match DATA.get_existing(host, Holder::Entity(id)) {
        Ok(Some(d)) => {
            lock(&INIT).remove(&id);
            d
        }
        _ => {
            let Some(d) = lock(&INIT).get(&id).copied() else { return Data::default() };
            let _ = DATA.set(host, Holder::Entity(id), d);
            d
        }
    }
}

fn set_data(host: &mut dyn ServerHost, id: u32, d: Data) {
    let _ = DATA.set(host, Holder::Entity(id), d);
}

/// The balloons whose box meets `min..max`, with their data.
fn balloons_in(host: &mut dyn ServerHost, dimension: &str, min: [f64; 3], max: [f64; 3]) -> Vec<(EntityRef, Data)> {
    let Some(level) = host.level(dimension) else { return Vec::new() };
    let Some(found) = level.entities_in(&*host, min, max) else { return Vec::new() };
    let balloons: Vec<EntityRef> =
        found.into_iter().filter(|e| e.kind(&*host).is_some_and(|k| k.id(&*host) == logic::ENTITY)).collect();
    balloons.into_iter().map(|e| (e, data(host, e.id()))).collect()
}

/// Whether the game should tell entity ticks (`entity_tick_listened`).
pub fn listened() -> bool {
    true
}

/// `EntityBalloon.tick`, server side.
pub fn entity_tick_post(host: &mut dyn ServerHost, event: &mod_api::EntityTickPostEvent<'_>) {
    if event.kind != logic::ENTITY {
        return;
    }
    let id = event.entity;
    let Some(me) = host.entity(id) else { return };
    if !me.added_to_level(&*host) {
        lock(&MOTION).remove(&id);
        return;
    }
    let mut d = data(host, id);
    let read = d;
    let Some(pos) = me.position(&*host) else { return };
    let Some(level) = me.level(&*host) else { return };
    // `isOutsideBuildHeight`: pop.
    if let Some((min, height)) = level.height(&*host) {
        let y = pos[1].floor() as i32;
        if y < min || y >= min + height {
            pop(host, me, pos, d.color);
            return;
        }
    }
    // A latched block turned air, or a latched entity gone or dead: no longer latched.
    if let Latch::Block(b) = d.latch {
        if host.block(b) == AIR {
            d.latch = Latch::None;
        }
    }
    let mut latched = None;
    if let Latch::Entity(u) = d.latch {
        latched = host
            .entity_by_uuid(EntityUuid(u))
            .filter(|e| host.living(*e).and_then(|l| l.alive(&*host)).unwrap_or(false));
        if latched.is_none() {
            d.latch = Latch::None;
        }
    }
    match (d.latch, latched) {
        (Latch::Block(_), _) => {
            lock(&MOTION).remove(&id);
            let _ = me.set_velocity(host, [0.0; 3]);
        }
        (Latch::Entity(u), Some(entity)) => {
            lock(&MOTION).remove(&id);
            follow(host, me, pos, entity, u);
        }
        _ => {
            let motion = lock(&MOTION).get(&id).copied().unwrap_or([0.0, 0.04, 0.0]);
            let on_ground = me.on_ground(&*host).unwrap_or(false);
            let (moved, kept) = logic::free_motion(motion, on_ground);
            let to = [pos[0] + moved[0], pos[1] + moved[1], pos[2] + moved[2]];
            // `move(MoverType.SELF, ...)`: a block in the way stops the balloon (no sliding along it).
            let b = logic::bounding_box(to);
            let blocked = level
                .collision_boxes(&*host, [b[0][0], b[0][1], b[0][2], b[1][0], b[1][1], b[1][2]])
                .is_some_and(|boxes| !boxes.is_empty());
            if !blocked {
                let _ = me.teleport_to(host, to, None);
            }
            let _ = me.set_velocity(host, [0.0; 3]);
            lock(&MOTION).insert(id, kept);
        }
    }
    if d != read {
        set_data(host, id, d);
    }
}

/// The latched-entity branch: the balloon sits `getAddedHeight` above the entity; the entity (not a
/// player in creative flight) is pushed toward `getTargetElevation` (one block above the first solid
/// block under it).
fn follow(host: &mut dyn ServerHost, me: EntityRef, pos: [f64; 3], entity: EntityRef, uuid: u128) {
    let Some(at) = entity.position(&*host) else { return };
    let height = entity.dimensions(&*host).map_or(1.8, |d| d[1]);
    let added = logic::added_height(height);
    let to = [at[0], at[1] + added, at[2]];
    if to != pos {
        let _ = me.teleport_to(host, to, None);
    }
    let _ = me.set_velocity(host, [0.0; 3]);
    let player = host.player(uuid);
    if player.is_some_and(|p| p.abilities(&*host).is_some_and(|a| a.flying)) {
        // `isFlying`: creative flight keeps its own height.
        return;
    }
    let Some(level) = entity.level(&*host) else { return };
    let motion = entity.velocity(&*host).unwrap_or([0.0; 3]);
    // `getTargetElevation`: the column under the entity, from the block holding its feet down, as
    // collision boxes; the highest top found, plus one. Searched 64 blocks deep (upstream: down to y 0).
    let (x, z) = (at[0], at[2]);
    let feet = at[1].floor();
    let column = [x - 1e-3, feet - 64.0, z - 1e-3, x + 1e-3, feet + 1.0, z + 1e-3];
    let top = level
        .collision_boxes(&*host, column)
        .and_then(|boxes| boxes.iter().map(|b| b[4]).filter(|t| *t <= feet + 1.0).reduce(f64::max));
    let Some(top) = top else { return };
    let mut target = logic::target_elevation(top.floor() as i32, top - top.floor());
    // `verticalCollision` clamp: the balloon can rise no further.
    let b = logic::bounding_box([to[0], to[1] + 0.04, to[2]]);
    if level
        .collision_boxes(&*host, [b[0][0], b[0][1], b[0][2], b[1][0], b[1][1], b[1][2]])
        .is_some_and(|boxes| !boxes.is_empty())
    {
        target = target.min(to[1] - added);
    }
    let v = [motion[0], logic::lift(at[1], motion[1], target), motion[2]];
    // A player moves on their client: the motion is sent to them (`hurtMarked`).
    match player {
        Some(p) => {
            let _ = p.set_velocity(host, v);
        }
        None => {
            let _ = entity.set_velocity(host, v);
        }
    }
}

/// `EntityBalloon.pop`: the pop sound, ten dust particles in the balloon's colour, gone (no drops).
fn pop(host: &mut dyn ServerHost, me: EntityRef, pos: [f64; 3], color: usize) {
    let b = logic::bounding_box(pos);
    let center = [(b[0][0] + b[1][0]) / 2.0, (b[0][1] + b[1][1]) / 2.0, (b[0][2] + b[1][2]) / 2.0];
    if let Some(level) = me.level(&*host) {
        // `Entity.playSound` uses the entity's sound source: `NEUTRAL` for a `MISC` entity. Played on the
        // level, so the parrot's `Silent` does not mute it.
        let _ = level.play_sound(host, POP_SOUND, center, SoundSource::Neutral, 1.0, 1.0);
        if let Some(&dust) = DUST.get() {
            let argb = logic::tint(color);
            let rgb = [((argb >> 16) & 255) as f32 / 255.0, ((argb >> 8) & 255) as f32 / 255.0, (argb & 255) as f32 / 255.0];
            let options = ParticleOptions::dust(dust, rgb, 1.0);
            // `random.nextFloat()` per axis: a hash stream of the entity and its position.
            let mut seed = u64::from(me.id()) ^ pos[0].to_bits() ^ pos[1].to_bits().rotate_left(21) ^ pos[2].to_bits().rotate_left(42);
            let mut rolls = [0f32; 30];
            for r in rolls.iter_mut() {
                seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
                let mut z = seed;
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                *r = ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32;
            }
            let at: Vec<[f64; 3]> =
                logic::pop_offsets(&rolls).iter().map(|o| [center[0] + o[0], center[1] + o[1], center[2] + o[2]]).collect();
            let _ = level.send_particles_at(host, &options, None, &at, [0.0; 3], 0.0, 1);
        }
    }
    lock(&MOTION).remove(&me.id());
    lock(&INIT).remove(&me.id());
    let _ = DATA.remove(host, Holder::Entity(me.id()));
    let _ = me.discard(host);
}

/// The queued spawns and pops, at the start of the server tick.
pub fn server_tick(host: &mut dyn ServerHost) {
    let spawns = std::mem::take(&mut *lock(&SPAWNS));
    for s in spawns {
        spawn(host, s);
    }
    let hurt = std::mem::take(&mut *lock(&HURT));
    for id in hurt {
        let Some(e) = host.entity(id) else { continue };
        if !e.added_to_level(&*host) {
            continue;
        }
        let Some(pos) = e.position(&*host) else { continue };
        let d = data(host, id);
        pop(host, e, pos, d.color);
    }
}

/// `AdditionsEntityTypes.BALLOON.create` + `addFreshEntity`.
fn spawn(host: &mut dyn ServerHost, s: Spawn) {
    let mut nbt = Compound::new();
    // The parrot template's own behaviour off (module docs).
    for key in ["NoAI", "NoGravity", "Silent", "PersistenceRequired"] {
        nbt.insert(key.into(), Tag::Byte(1));
    }
    let Some(id) = host.summon(&s.dimension, logic::ENTITY, s.pos, nbt) else {
        // Not summoned: the item comes back where it was used.
        if let Some(level) = host.level(&s.dimension) {
            let _ = level.spawn_item(host, s.pos[0], s.pos[1], s.pos[2], s.item, 10);
        }
        return;
    };
    set_data(host, id, s.data);
    lock(&INIT).insert(id, s.data);
    // Only now: a failed summon leaves the blocks as they were.
    if !s.clear.is_empty() {
        if let Some(airs) = host.default_state(AIR) {
            for at in s.clear {
                host.set_block(&s.dimension, at, airs, 3);
            }
        }
    }
}

/// `stack.consume(1, player)`: one fewer in the hand, nothing taken in creative. The one used, or
/// `None` without a player.
fn consume(host: &mut dyn ServerHost, player: u128, hand: Hand, stack: &ItemStack) -> Option<ItemStack> {
    let mut one = stack.clone();
    let _ = one.set_count(1);
    let p = host.player(player)?;
    if p.game_mode(&*host).is_some_and(|m| m as i32 == 1) {
        return Some(one);
    }
    let living = host.living(p.entity())?;
    let left = stack.count().saturating_sub(1);
    let out = if left == 0 {
        None
    } else {
        let mut s = stack.clone();
        let _ = s.set_count(left);
        Some(s)
    };
    let _ = living.set_hand_item(host, hand, out);
    Some(one)
}

/// Takes one balloon item and queues its balloon (and the blocks to clear after it). Whether it was queued.
#[allow(clippy::too_many_arguments)]
fn queue(
    host: &mut dyn ServerHost,
    dimension: String,
    pos: [f64; 3],
    data: Data,
    clear: Vec<[i32; 3]>,
    player: u128,
    hand: Hand,
    stack: &ItemStack,
) -> bool {
    let Some(item) = consume(host, player, hand, stack) else { return false };
    lock(&SPAWNS).push(Spawn { dimension, pos, data, item, clear });
    true
}

/// `ItemBalloon.use`: a free balloon beside the player. Returns whether the click was ours.
pub fn right_click_item(host: HostSide, event: &mut mod_api::RightClickItemEvent<'_>) -> bool {
    let click = event.click;
    let HostSide::Server(host) = host else { return false };
    let Some(color) = logic::color_of_item(&compat::item_id(&*host, click.stack)) else { return false };
    let Some(p) = host.player(click.player) else { return false };
    let Some(at) = p.entity().position(&*host) else { return false };
    let yaw = p.entity().body_yaw(&*host).unwrap_or(0.0);
    // `MekanismUtils.isRightArm`: the main hand is the right arm (the main-arm option is not read).
    let pos = logic::free_spawn(at, yaw, click.hand == Hand::Main);
    let dimension = click.dimension.key().id().to_string();
    let data = Data { color, ..Data::default() };
    *event.cancellation_result = if queue(host, dimension, pos, data, Vec::new(), click.player, click.hand, click.stack) {
        InteractionResult::SuccessServer
    } else {
        InteractionResult::Fail
    };
    true
}

/// `ItemBalloon.useOn`, sneaking: a balloon latched to the clicked block (or the one below a
/// replaceable block), with two replaceable blocks above it cleared. Returns whether the click was ours.
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> bool {
    if event.phase != mod_api::UsePhase::ItemAfterBlock {
        return false;
    }
    let click = event.click;
    let HostSide::Server(host) = host else { return false };
    let Some(stack) = click.stack else { return false };
    let Some(color) = logic::color_of_item(&compat::item_id(&*host, stack)) else { return false };
    let Some(p) = host.player(click.player) else { return false };
    if !p.is_secondary_use_active(&*host).unwrap_or(false) {
        return false;
    }
    let dimension = click.dimension.key().id().to_string();
    let mut pos = click.pos;
    let fail = |event: &mut mod_api::UseItemOnBlockEvent<'_>| {
        *event.cancellation_result = InteractionResult::Fail;
        true
    };
    let near = balloons_in(
        host,
        &dimension,
        [pos[0] as f64, pos[1] as f64, pos[2] as f64],
        [pos[0] as f64 + 1.0, pos[1] as f64 + 3.0, pos[2] as f64 + 1.0],
    );
    if !near.is_empty() {
        return fail(event);
    }
    let replaceable = |host: &dyn mod_api::Host, at: [i32; 3]| {
        let b = host.block(at);
        b == AIR || host.block_name_in_tag(&b, REPLACEABLE).unwrap_or(false)
    };
    if replaceable(&*host, pos) {
        pos[1] -= 1;
    }
    // `Block.canSupportCenter(UP)`: a collision box covering the top centre of the block.
    let Some(level) = host.level(&dimension) else { return false };
    let (cx, cz, top) = (pos[0] as f64 + 0.5, pos[2] as f64 + 0.5, pos[1] as f64 + 1.0);
    let supports = level
        .collision_boxes(&*host, [cx - 1e-3, top - 1e-3, cz - 1e-3, cx + 1e-3, top - 1e-4, cz + 1e-3])
        .is_some_and(|boxes| boxes.iter().any(|b| b[4] >= top - 1e-6));
    if !supports {
        return fail(event);
    }
    let above = [pos[0], pos[1] + 1, pos[2]];
    let above2 = [pos[0], pos[1] + 2, pos[2]];
    if !(replaceable(&*host, above) && replaceable(&*host, above2)) {
        return fail(event);
    }
    // The two blocks above are cleared when the balloon has been summoned (`spawn`), not before.
    let data = Data { color, latch: Latch::Block(pos) };
    if !queue(host, dimension, logic::block_spawn(pos), data, vec![above, above2], click.player, click.hand, stack) {
        return fail(event);
    }
    *event.cancellation_result = InteractionResult::SuccessServer;
    true
}

/// Clicks on a balloon are refused (the parrot's taming, lead and name tag). With a balloon item while
/// sneaking, `ItemBalloon.interactLivingEntity` latches a balloon to the clicked living entity, player
/// or mob, unless one is already. `Some` when the click was ours.
pub fn entity_interact(host: HostSide, event: &mut mod_api::EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.kind == logic::ENTITY {
        return Some(InteractionResult::Fail);
    }
    let HostSide::Server(host) = host else { return None };
    let stack = event.stack?;
    let color = logic::color_of_item(&compat::item_id(&*host, stack))?;
    let player = host.acting_player()?;
    let sneaking = host.player(player.uuid).and_then(|p| p.is_secondary_use_active(&*host)).unwrap_or(false);
    if !sneaking {
        return None;
    }
    let target = host.entity(u32::try_from(event.entity).ok()?)?;
    host.living(target)?;
    let uuid = target.uuid(host)?;
    let at = target.position(&*host)?;
    let height = target.dimensions(&*host).map_or(1.8, |d| d[1]);
    let bound = logic::latched_search_box(at, height);
    if balloons_in(host, event.dimension, bound[0], bound[1]).iter().any(|(_, d)| d.latch == Latch::Entity(uuid)) {
        return Some(InteractionResult::Success);
    }
    let data = Data { color, latch: Latch::Entity(uuid) };
    let spawn_at = logic::entity_spawn(at, height);
    if !queue(host, event.dimension.to_owned(), spawn_at, data, Vec::new(), player.uuid, event.hand, stack) {
        return Some(InteractionResult::Fail);
    }
    Some(InteractionResult::SuccessServer)
}

/// `skipAttackInteraction`: a player's hit pops the balloon (no damage is dealt), at the next server tick.
/// True cancels the attack.
pub fn attack_entity(event: &mut mod_api::AttackEntityEvent<'_>) -> bool {
    if event.kind != logic::ENTITY {
        return false;
    }
    if let Ok(id) = u32::try_from(event.entity) {
        lock(&HURT).insert(id);
    }
    true
}

/// `hurtServer`: any other damage pops it, except the `balloon_invulnerable` types, which do nothing
/// (and `/kill`, which goes through). The pop waits for the server tick (this hook has no host). True
/// cancels the damage.
pub fn living_incoming_damage(event: &mut mod_api::LivingIncomingDamageEvent<'_>) -> bool {
    if event.kind != logic::ENTITY || event.source.damage_type == "minecraft:generic_kill" {
        return false;
    }
    if !INVULNERABLE.contains(&&*event.source.damage_type) {
        if let Ok(id) = u32::try_from(event.entity) {
            lock(&HURT).insert(id);
        }
    }
    true
}

// --- drawing -------------------------------------------------------------------------------------

/// `AdditionsModelCache.BALLOON` (latched) and `BALLOON_FREE`.
pub const MODELS: [&str; 2] = ["mekanismadditions:item/balloon_latched", "mekanismadditions:item/balloon_free"];
static RESOLVED: Mutex<[Option<ModelRef>; 2]> = Mutex::new([None, None]);
/// Balloons the renderer drew since the last client tick, and their (colour, latched) as the client
/// last read them from the synced attachment (the renderer has no host).
static SEEN: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());
static LOOKS: Mutex<BTreeMap<u32, (usize, bool)>> = Mutex::new(BTreeMap::new());

pub fn model_baking_completed(host: &mut dyn ClientHost) {
    let resolved = MODELS.map(|name| Identifier::parse(name).ok().and_then(|id| host.render_assets().model(&id).ok()));
    *lock(&RESOLVED) = resolved;
}

/// Models looked up again after a failed draw; the synced data of the balloons drawn last frame.
pub fn client_tick(host: &mut dyn ClientHost) {
    if lock(&RESOLVED).iter().any(Option::is_none) {
        model_baking_completed(host);
    }
    let seen = std::mem::take(&mut *lock(&SEEN));
    let mut looks = BTreeMap::new();
    for id in seen {
        if let Ok(Some(d)) = DATA.get_existing(host, Holder::Entity(id)) {
            looks.insert(id, (d.color, d.latch != Latch::None));
        }
    }
    *lock(&LOOKS) = looks;
}

/// `BalloonRenderer`: the balloon model, shifted by `(-0.5, -1, -0.5)`, tinted in its colour.
pub struct Renderer;

impl mod_api::EntityRenderer for Renderer {
    fn submit(&self, entity: &mod_api::EntityRenderState, draw: &mut dyn mod_api::BlockEntityDrawContext) -> Result<(), String> {
        lock(&SEEN).insert(entity.id);
        let (color, latched) = lock(&LOOKS).get(&entity.id).copied().unwrap_or((logic::DEFAULT_COLOR, false));
        let slot = if latched { 0 } else { 1 };
        // Until resolved (and after a stale handle) nothing is drawn rather than an `Err`, which would
        // stop the renderer until the next resource load.
        let Some(model) = lock(&RESOLVED)[slot] else { return Ok(()) };
        draw.push();
        draw.translate([-0.5, -1.0, -0.5]);
        let drawn = draw.model(model, logic::tint(color));
        draw.pop();
        if drawn.is_err() {
            lock(&RESOLVED)[slot] = None;
        }
        Ok(())
    }
}

pub fn renderer() -> Arc<dyn mod_api::EntityRenderer> {
    Arc::new(Renderer)
}
