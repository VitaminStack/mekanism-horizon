//! Mekanism Additions' balloon (`EntityBalloon`, `ItemBalloon`): the native general entity type
//! `mekanismadditions:balloon`, its tick and the balloon items' clicks. The rules are in `balloon_logic.rs`.
//!
//! Upstream: `src/additions/java/mekanism/additions/common/entity/EntityBalloon.java`,
//! `item/ItemBalloon.java`, `registries/AdditionsEntityTypes.java` (`BALLOON`). Since Wave 6
//! `mekanismadditions` is a namespace of this package (docs/sessions/w6-additions-fold.md), so the type
//! keeps upstream's id.
//!
//! **Server only.** At Horizon `8a268c6` / `11cd4438` a general entity row ticks, saves and keeps its
//! attachments, but is never sent to clients (tracking is the design's stage 5,
//! `docs/design/mod-api/general-entity-types.md`): it is not drawn, cannot be clicked or hit, and gets no
//! hurt hook. What a player sees is the balloon's effect: a latched mob floats, the pop sound and dust.
//! Because nothing can hit it:
//! - hitting the mob a balloon is latched to pops that balloon (upstream: hitting the balloon);
//! - balloons do not latch to players (upstream does): a player could not get rid of it.
//!
//! Each balloon's data (colour, latch) is an attachment of its row (`DATA`), saved with it.
//! `summon` may return before the row has joined (inside a transaction), so a new balloon's data also
//! waits in `PENDING` by UUID and is written on its first tick.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, Compound, EntityRef, GeneralEntityCategory, GeneralSavePolicy,
    Hand, Holder, HostSide, InteractionResult, ItemStack, ParticleKey, ParticleOptions, Registrar, ServerHost,
    SoundSource, Tag,
};

use crate::balloon_logic::{self as logic, Latch};
use crate::compat::{self, HostExt, ServerExt};

/// `AdditionsSounds.POP` (`sounds.json`: `entity.balloon.pop`).
const POP_SOUND: &str = "mekanismadditions:entity.balloon.pop";
const AIR: &str = "minecraft:air";
const REPLACEABLE: &str = "minecraft:replaceable";

/// One balloon's saved data: colour index into `logic::COLORS` and what it hangs on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Data {
    pub color: usize,
    pub latch: Latch,
    /// The motion kept for the next tick (`getDeltaMovement`), for a free balloon.
    pub motion: [f64; 3],
}

impl Default for Data {
    fn default() -> Self {
        Self { color: logic::DEFAULT_COLOR, latch: Latch::None, motion: [0.0, 0.04, 0.0] }
    }
}

/// Upstream's save keys: `color` (`SerializationConstants.COLOR`), `latched` (block pos),
/// `latched_entity` (here the network id, upstream an `EntityReference` UUID).
fn encode(d: &Data) -> Result<Compound, AttachmentError> {
    let mut c = Compound::new();
    c.insert("color".into(), Tag::String(logic::COLORS[d.color.min(17)].0.into()));
    match d.latch {
        Latch::None => {}
        Latch::Block(p) => {
            c.insert("latched".into(), Tag::IntArray(p.to_vec()));
        }
        Latch::Entity(id) => {
            c.insert("latched_entity".into(), Tag::Int(id as i32));
        }
    }
    c.insert("motion".into(), Tag::List(d.motion.iter().map(|v| Tag::Double(v.to_bits())).collect()));
    Ok(c)
}

fn decode(c: &Compound) -> Result<Data, AttachmentError> {
    let mut d = Data::default();
    if let Some(Tag::String(s)) = c.get(&"color".into()) {
        let s = s.to_string_lossy();
        d.color = logic::COLORS.iter().position(|(n, _)| *n == s).unwrap_or(logic::DEFAULT_COLOR);
    }
    if let Some(Tag::IntArray(p)) = c.get(&"latched".into()) {
        if p.len() == 3 {
            d.latch = Latch::Block([p[0], p[1], p[2]]);
        }
    } else if let Some(Tag::Int(id)) = c.get(&"latched_entity".into()) {
        d.latch = Latch::Entity(*id as u32);
    }
    if let Some(Tag::List(m)) = c.get(&"motion".into()) {
        for (i, v) in m.iter().take(3).enumerate() {
            if let Tag::Double(v) = v {
                d.motion[i] = f64::from_bits(*v);
            }
        }
    }
    Ok(d)
}

static DATA: AttachmentType<Data> = AttachmentType {
    namespace: "mekanismadditions",
    name: "balloon",
    default: Data::default,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: false,
    sync: false,
};

/// New balloons' data by UUID, until their first tick writes it.
static PENDING: LazyLock<Mutex<HashMap<u128, Data>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
/// `minecraft:dust`, requested in `register`.
static DUST: OnceLock<ParticleKey> = OnceLock::new();

/// `Hooks::register`: the entity type and its part, the dust particle key.
pub fn register(r: &mut dyn Registrar) {
    // `EntityType.Builder.of(EntityBalloon::new, MobCategory.MISC).sized(0.4F, 0.45F)`; vanilla's builder
    // defaults: tracking range 5 chunks, update interval 3.
    if let Err(e) = r.declare_general_entity(
        logic::ENTITY,
        GeneralEntityCategory::Misc,
        logic::WIDTH,
        logic::HEIGHT,
        GeneralSavePolicy::Save,
        true,
        5,
        3,
        1,
        &[],
    ) {
        eprintln!("mekanism: no entity type {}: {e:?}", logic::ENTITY);
        return;
    }
    r.entity_part(logic::ENTITY, BalloonPart);
    let _ = DUST.set(r.particle_key("minecraft:dust"));
}

struct BalloonPart;

#[mod_api::horizon_part]
impl mod_api::EntityPart for BalloonPart {
    fn general_entity_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::GeneralEntityTickEvent<'_>) {
        tick(host, event.entity);
    }
}

/// Is `e` a balloon? `EntityRef::kind` answers nothing for general rows, so a balloon is a row
/// holding `DATA` (or one still waiting in `PENDING`).
fn data_of(host: &mut dyn ServerHost, e: EntityRef) -> Option<Data> {
    if let Ok(Some(d)) = DATA.get_existing(host, Holder::Entity(e.id())) {
        return Some(d);
    }
    let uuid = e.uuid(host)?;
    PENDING.lock().unwrap().get(&uuid).copied()
}

fn set_data(host: &mut dyn ServerHost, e: EntityRef, d: Data) {
    let _ = DATA.set(host, Holder::Entity(e.id()), d);
}

/// `EntityBalloon.tick`, server side.
fn tick(host: &mut dyn ServerHost, me: EntityRef) {
    let holder = Holder::Entity(me.id());
    let mut d = match DATA.get_existing(host, holder) {
        Ok(Some(d)) => d,
        _ => {
            let pending = me.uuid(host).and_then(|u| PENDING.lock().unwrap().remove(&u));
            pending.unwrap_or_default()
        }
    };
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
    // A latched block turned air: no longer latched. A latched entity gone or dead: no longer latched.
    if let Latch::Block(b) = d.latch {
        if host.block(b) == AIR {
            d.latch = Latch::None;
        }
    }
    let mut latched = None;
    if let Latch::Entity(id) = d.latch {
        latched = host.entity(id).filter(|e| host.entity_is_valid(*e)).filter(|e| {
            host.living(*e).and_then(|l| l.alive(&*host)).unwrap_or(false)
        });
        if latched.is_none() {
            d.latch = Latch::None;
        }
    }
    match (d.latch, latched) {
        (Latch::Block(_), _) => {
            let _ = me.set_velocity(host, [0.0; 3]);
        }
        (Latch::Entity(_), Some(entity)) => follow(host, me, pos, entity),
        _ => {
            let on_ground = me.on_ground(&*host).unwrap_or(false);
            let (moved, kept) = logic::free_motion(d.motion, on_ground);
            let to = [pos[0] + moved[0], pos[1] + moved[1], pos[2] + moved[2]];
            // `move(MoverType.SELF, ...)`: a block in the way stops the balloon (no sliding along it).
            let b = logic::bounding_box(to);
            let blocked = level
                .collision_boxes(&*host, [b[0][0], b[0][1], b[0][2], b[1][0], b[1][1], b[1][2]])
                .is_some_and(|boxes| !boxes.is_empty());
            if !blocked {
                let _ = me.teleport_to(host, to, None);
            }
            d.motion = kept;
        }
    }
    set_data(host, me, d);
}

/// The latched-entity branch: the balloon sits `getAddedHeight` above the entity; the entity is pushed
/// toward `getTargetElevation` (one block above the first solid block under it).
// Balloons latch to no player here, so upstream's creative-flight case (`isFlying`) does not arise.
fn follow(host: &mut dyn ServerHost, me: EntityRef, pos: [f64; 3], entity: EntityRef) {
    let Some(at) = entity.position(&*host) else { return };
    let height = entity.dimensions(&*host).map_or(1.8, |d| d[1]);
    let added = logic::added_height(height);
    let to = [at[0], at[1] + added, at[2]];
    if to != pos {
        let _ = me.teleport_to(host, to, None);
    }
    let _ = me.set_velocity(host, [0.0; 3]);
    let Some(level) = entity.level(&*host) else { return };
    let motion = entity.velocity(&*host).unwrap_or([0.0; 3]);
    // `getTargetElevation`: the column under the entity, from the block holding its feet down, as
    // collision boxes; the highest top found. Searched 64 blocks deep (upstream: down to y 0).
    let (x, z) = (at[0], at[2]);
    let feet = at[1].floor();
    let column = [x - 1e-3, feet - 64.0, z - 1e-3, x + 1e-3, feet + 1.0, z + 1e-3];
    let top = level
        .collision_boxes(&*host, column)
        .and_then(|boxes| boxes.iter().map(|b| b[4]).filter(|t| *t <= feet + 1.0).reduce(f64::max));
    let Some(top) = top else { return };
    let mut target = logic::target_elevation(top.floor() as i32, top - top.floor());
    if top.fract() == 0.0 {
        target = top + 1.0;
    }
    // `verticalCollision` clamp: the balloon can rise no further.
    let b = logic::bounding_box([to[0], to[1] + 0.04, to[2]]);
    if level
        .collision_boxes(&*host, [b[0][0], b[0][1], b[0][2], b[1][0], b[1][1], b[1][2]])
        .is_some_and(|boxes| !boxes.is_empty())
    {
        target = target.min(to[1] - added);
    }
    let y = logic::lift(at[1], motion[1], target);
    let _ = entity.set_velocity(host, [motion[0], y, motion[2]]);
}

/// `EntityBalloon.pop`: the pop sound, ten dust particles in the balloon's colour, gone.
fn pop(host: &mut dyn ServerHost, me: EntityRef, pos: [f64; 3], color: usize) {
    let b = logic::bounding_box(pos);
    let center = [(b[0][0] + b[1][0]) / 2.0, (b[0][1] + b[1][1]) / 2.0, (b[0][2] + b[1][2]) / 2.0];
    if let Some(level) = me.level(&*host) {
        // `Entity.playSound` uses the entity's sound source: `NEUTRAL` for a `MISC` entity.
        let _ = level.play_sound(host, POP_SOUND, center, SoundSource::Neutral, 1.0, 1.0);
        if let Some(&dust) = DUST.get() {
            let argb = logic::tint(color);
            let rgb = [((argb >> 16) & 255) as f32 / 255.0, ((argb >> 8) & 255) as f32 / 255.0, (argb & 255) as f32 / 255.0];
            let options = ParticleOptions::dust(dust, rgb, 1.0);
            // `random.nextFloat()` per axis: a hash stream of the row (the level random is not drawn).
            let mut seed = (me.id() as u64) ^ pos[0].to_bits() ^ pos[1].to_bits().rotate_left(21) ^ pos[2].to_bits().rotate_left(42);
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
    let _ = DATA.remove(host, Holder::Entity(me.id()));
    let _ = me.discard(host);
}

/// A fresh UUID for a new balloon (the `summon` record needs one): random v4 bits from the clock,
/// the counter and the position.
fn new_uuid(pos: [f64; 3]) -> u128 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let mut s = t ^ N.fetch_add(1, Ordering::Relaxed).rotate_left(32) ^ pos[0].to_bits() ^ pos[2].to_bits().rotate_left(17);
    let mut next = || {
        s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let raw = ((next() as u128) << 64) | next() as u128;
    (raw & !(0xF << 76) | (0x4 << 76)) & !(0x3 << 62) | (0x2 << 62)
}

/// `AdditionsEntityTypes.BALLOON.create` + `addFreshEntity`: summons a balloon at `pos` with `data`.
fn spawn(host: &mut dyn ServerHost, dimension: &str, pos: [f64; 3], data: Data) -> bool {
    let uuid = new_uuid(pos);
    let mut nbt = Compound::new();
    let words = [(uuid >> 96) as i32, (uuid >> 64) as i32, (uuid >> 32) as i32, uuid as i32];
    nbt.insert("UUID".into(), Tag::IntArray(words.to_vec()));
    PENDING.lock().unwrap().insert(uuid, data);
    let Some(id) = host.summon(dimension, logic::ENTITY, pos, nbt) else {
        PENDING.lock().unwrap().remove(&uuid);
        return false;
    };
    if host.entity(id).is_some() && DATA.set(host, Holder::Entity(id), data).is_ok() {
        PENDING.lock().unwrap().remove(&uuid);
    }
    true
}

/// `stack.consume(1, player)`: one fewer in the hand, nothing taken in creative.
fn consume(host: &mut dyn ServerHost, player: u128, hand: Hand, stack: &ItemStack) {
    let Some(p) = host.player(player) else { return };
    if p.game_mode(&*host).is_some_and(|m| m as i32 == 1) {
        return;
    }
    let Some(living) = host.living(p.entity()) else { return };
    let left = stack.count().saturating_sub(1);
    let out = if left == 0 {
        None
    } else {
        let mut s = stack.clone();
        let _ = s.set_count(left);
        Some(s)
    };
    let _ = living.set_hand_item(host, hand, out);
}

/// Every balloon whose box meets `min..max`, with its data.
fn balloons_in(host: &mut dyn ServerHost, dimension: &str, min: [f64; 3], max: [f64; 3]) -> Vec<(EntityRef, Data)> {
    let Some(level) = host.level(dimension) else { return Vec::new() };
    let Some(found) = level.entities_in(&*host, min, max) else { return Vec::new() };
    found.into_iter().filter_map(|e| data_of(host, e).map(|d| (e, d))).collect()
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
    if !spawn(host, &dimension, pos, Data { color, ..Data::default() }) {
        *event.cancellation_result = InteractionResult::Fail;
        return true;
    }
    consume(host, click.player, click.hand, click.stack);
    *event.cancellation_result = InteractionResult::SuccessServer;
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
    if let Some(airs) = host.default_state(AIR) {
        host.set_block(&dimension, above, airs, 3);
        host.set_block(&dimension, above2, airs, 3);
    }
    if !spawn(host, &dimension, logic::block_spawn(pos), Data { color, latch: Latch::Block(pos), ..Data::default() }) {
        return fail(event);
    }
    consume(host, click.player, click.hand, stack);
    *event.cancellation_result = InteractionResult::SuccessServer;
    true
}

/// `ItemBalloon.interactLivingEntity`, sneaking: a balloon latched to the clicked mob, unless one is
/// already. Not to players (module docs). `Some` when the click was ours.
pub fn entity_interact(host: HostSide, event: &mut mod_api::EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let HostSide::Server(host) = host else { return None };
    let stack = event.stack?;
    let color = logic::color_of_item(&compat::item_id(&*host, stack))?;
    let player = host.acting_player()?;
    let sneaking = host.player(player.uuid).and_then(|p| p.is_secondary_use_active(&*host)).unwrap_or(false);
    if !sneaking || event.kind == "minecraft:player" {
        return None;
    }
    let id = u32::try_from(event.entity).ok()?;
    let target = host.entity(id)?;
    host.living(target)?;
    let at = target.position(&*host)?;
    let height = target.dimensions(&*host).map_or(1.8, |d| d[1]);
    let bound = logic::latched_search_box(at, height);
    if balloons_in(host, event.dimension, bound[0], bound[1]).iter().any(|(_, d)| d.latch == Latch::Entity(id)) {
        return Some(InteractionResult::Success);
    }
    let data = Data { color, latch: Latch::Entity(id), ..Data::default() };
    if !spawn(host, event.dimension, logic::entity_spawn(at, height), data) {
        return Some(InteractionResult::Fail);
    }
    consume(host, player.uuid, event.hand, stack);
    Some(InteractionResult::SuccessServer)
}

/// Hitting a mob that carries a balloon pops it (stands in for hitting the balloon, which no client can).
/// The blow itself goes on.
pub fn attack_entity(host: &mut dyn ServerHost, event: &mut mod_api::AttackEntityEvent<'_>) {
    let Ok(id) = u32::try_from(event.entity) else { return };
    let Some(target) = host.entity(id) else { return };
    let Some(at) = target.position(&*host) else { return };
    let height = target.dimensions(&*host).map_or(1.8, |d| d[1]);
    let bound = logic::latched_search_box(at, height);
    for (e, d) in balloons_in(host, event.dimension, bound[0], bound[1]) {
        if d.latch == Latch::Entity(id) {
            if let Some(pos) = e.position(&*host) {
                pop(host, e, pos, d.color);
            }
        }
    }
}
