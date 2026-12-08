//! The Robit's host side (Wave 6). Values and the Horizon-free parts are in `robit.rs`.
//!
//! Upstream (`EntityRobit`, `ItemRobit`, Mekanism 26.3) the Robit is its own `PathfinderMob`. Horizon
//! 8a268c6's general entity types (`declare_general_entity`) are not sent to clients, not drawn, not
//! clickable and do not move, so the Robit is a content living type on the cat template
//! (`data/mekanism/horizon/entity_type/robit.json`): a tamed cat follows its owner, teleports to them
//! when far away, does not attack and sits when told. On top of it:
//! - Placing: the item on a Chargepad that is not charging (`ItemRobit.useOn`) summons a Robit there
//!   (next server tick: nothing is summoned while the player's state is swapped in), owned by the
//!   player, with the item's energy, inventory and name; the item is used up (not in creative).
//! - State (owner, home, energy, follow, pick-up, smelting progress, skin) in the entity attachment
//!   `mekanism:robit`, the 29 slots in `mekanism:robit_items` (Horizon's `ITEM_STACKS` codec).
//! - Follow: the cat's own following (`Sitting` false); not following, it sits.
//! - Every tick (`entity_tick_post`): travel energy while following, pick-up of items in reach and a
//!   walk to the nearest item within 10 blocks, smelting, going home when out of energy off a
//!   Chargepad, and once a second the home check (no Chargepad at home: it drops as an item).
//! - Damage costs energy and never hurts it (`living_incoming_damage`), except `/kill`.
//! - Right click: its window (a mod chest menu, as the Portable QIO Dashboard's). Sneak + Configurator:
//!   picked up as an item that keeps energy, inventory, name and skin. Name tags and leads keep
//!   their vanilla use.
//! - Charging: the Chargepad gives a Robit on it up to 1,024 a tick (`chargepads.rs`).
//! - Drawn with its own model (`mekanism:robit/robit`, base skin) by an entity renderer.
//!
//! Not ported (see `docs/sessions/w6-robit-qio.md`): the crafting window, the repair (anvil) window,
//! the skin selection and drawing other skins, the energy slot, security modes, the holiday skins.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use mod_api::{
    AttachmentCodec, AttachmentType, ClientHost, Compound, EntityRef, Holder, HostSide, HostTransaction, Identifier,
    InteractionResult, ItemPlace, ItemResource, ItemStack, MenuReplace, ModelRef, ServerHost, Tag, Text,
};

use crate::chargepad;
use crate::compat::{self, HostExt, ServerExt};
use crate::items::edit_data;
use crate::machine;
use crate::robit::{self, ENTITY, INVENTORY, ITEM, MAX_ENERGY, SLOTS, SMELT_IN, SMELT_OUT};
use super::qio_portable::give;

/// The Robit's state; see the module doc.
static STATE: AttachmentType<Compound> = AttachmentType {
    namespace: "mekanism",
    name: "robit",
    default: Compound::new,
    codec: Some(AttachmentCodec { encode: |c| Ok(c.clone()), decode: |c| Ok(c.clone()) }),
    copy_on_death: false,
    sync: false,
};

/// The Robit's 29 slots (`INVENTORY`, `SMELT_IN`, `SMELT_OUT`).
static ITEMS: AttachmentType<mod_api::StackList<ItemResource>> = AttachmentType {
    namespace: "mekanism",
    name: "robit_items",
    default: Vec::new,
    codec: Some(mod_api::ITEM_STACKS),
    copy_on_death: false,
    sync: false,
};

// State keys.
const OWNER: &str = "owner";
const HOME: &str = "home";
const HOME_DIM: &str = "home_dimension";
const ENERGY: &str = "energy";
const FOLLOW: &str = "follow";
const PICKUP: &str = "drop_pickup";
const PROGRESS: &str = "progress";
const SKIN: &str = "skin";
/// `MekanismRobitSkins.BASE`.
const BASE_SKIN: &str = "mekanism:robit";

// The item variant's custom data (`getItemVariant`): energy as every Mekanism item keeps it, the
// slots in `ITEM_STACKS`' form, the entity's `CustomName`, the skin.
const ITEM_SLOTS: &str = "mekanism_robit_items";
const ITEM_NAME: &str = "mekanism_robit_name";
const ITEM_SKIN: &str = "mekanism_robit_skin";

const SOUND_NEUTRAL: usize = 6;

// --- state ---------------------------------------------------------------------------------------

fn int(c: &Compound, k: &'static str) -> i32 {
    match c.get(&k.into()) {
        Some(Tag::Int(n)) => *n,
        Some(Tag::Byte(n)) => i32::from(*n),
        _ => 0,
    }
}

fn set_int(c: &mut Compound, k: &'static str, v: i32) {
    c.insert(k.into(), Tag::Int(v));
}

fn string(c: &Compound, k: &'static str) -> Option<String> {
    match c.get(&k.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn uuid_ints(uuid: u128) -> Vec<i32> {
    (0..4).map(|i| (uuid >> (96 - 32 * i)) as u32 as i32).collect()
}

fn owner(c: &Compound) -> Option<u128> {
    match c.get(&OWNER.into()) {
        Some(Tag::IntArray(v)) if v.len() == 4 => Some(v.iter().fold(0u128, |acc, &n| (acc << 32) | u128::from(n as u32))),
        _ => None,
    }
}

fn home(c: &Compound) -> Option<(String, [i32; 3])> {
    match c.get(&HOME.into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => Some((string(c, HOME_DIM)?, [v[0], v[1], v[2]])),
        _ => None,
    }
}

fn state(host: &mut dyn ServerHost, id: u32) -> Option<Compound> {
    STATE.get_existing(host, Holder::Entity(id)).ok().flatten()
}

/// The stored state, `Err` when the attachment cannot be read: callers that write or discard abort
/// then, rather than acting on a default.
fn read_state(host: &mut dyn ServerHost, id: u32) -> Result<Option<Compound>, ()> {
    STATE.get_existing(host, Holder::Entity(id)).map_err(|_| ())
}

/// The state as the tick needs it: `Err` when the attachment cannot be read (the tick is skipped),
/// `Ok(None)` for a Robit that was never placed from its item.
fn ticked_state(host: &mut dyn ServerHost, id: u32) -> Result<Option<Compound>, ()> {
    match STATE.get_existing(host, Holder::Entity(id)) {
        Err(_) => Err(()),
        Ok(Some(st)) => {
            lock(&INIT).remove(&id);
            Ok(Some(st))
        }
        Ok(None) => {
            // Kept until a read finds the state stored (`Ok(Some)` above).
            let Some((st, list)) = lock(&INIT).get(&id).cloned() else { return Ok(None) };
            save(host, id, st.clone());
            save_slots(host, id, list);
            Ok(Some(st))
        }
    }
}

fn save(host: &mut dyn ServerHost, id: u32, c: Compound) {
    let _ = STATE.set(host, Holder::Entity(id), c);
}

/// The 29 slots; `Err` when the attachment cannot be read (no value is an empty inventory).
fn slots(host: &mut dyn ServerHost, id: u32) -> Result<mod_api::StackList<ItemResource>, ()> {
    let mut list = ITEMS.get_existing(host, Holder::Entity(id)).map_err(|_| ())?.unwrap_or_default();
    list.resize(SLOTS, None);
    Ok(list)
}

fn save_slots(host: &mut dyn ServerHost, id: u32, list: mod_api::StackList<ItemResource>) {
    if list.iter().all(Option::is_none) {
        let _ = ITEMS.remove(host, Holder::Entity(id));
    } else {
        let _ = ITEMS.set(host, Holder::Entity(id), list);
    }
}

fn stack(slot: &Option<(ItemResource, u32)>) -> Option<ItemStack> {
    slot.as_ref().and_then(|(r, n)| r.to_stack(*n))
}

fn limit(host: &mut dyn ServerHost, res: &ItemResource) -> u32 {
    use mod_api::StackedResource;
    res.limit(host, 64).max(1)
}

/// Up to `amount` of `res` into `list[range]`: onto matching slots first, then empty ones. How many went.
fn insert(host: &mut dyn ServerHost, list: &mut mod_api::StackList<ItemResource>, range: std::ops::Range<usize>, res: &ItemResource, amount: u32) -> u32 {
    let max = limit(host, res);
    let mut left = amount;
    for pass in 0..2 {
        for slot in range.clone() {
            if left == 0 {
                return amount;
            }
            let here = &mut list[slot];
            match (here.as_mut(), pass) {
                (Some((r, n)), 0) if r == res && *n < max => {
                    let went = left.min(max - *n);
                    *n += went;
                    left -= went;
                }
                (None, 1) => {
                    let went = left.min(max);
                    *here = Some((res.clone(), went));
                    left -= went;
                }
                _ => {}
            }
        }
    }
    amount - left
}

// --- placing -------------------------------------------------------------------------------------

struct Spawn {
    dimension: String,
    pos: [i32; 3],
    owner: u128,
    item: ItemStack,
}

static SPAWNS: Mutex<Vec<Spawn>> = Mutex::new(Vec::new());
/// Energy to take for hits (`living_incoming_damage` has no host): entity id, energy.
static DRAINS: Mutex<Vec<(u32, i32)>> = Mutex::new(Vec::new());
/// Windows to open next server tick: player, Robit.
static OPENS: Mutex<Vec<(u128, u32)>> = Mutex::new(Vec::new());
/// A placed Robit's first state and slots, until its first tick has seen them stored (written at
/// once too; kept here in case the fresh entity does not take attachments yet).
static INIT: Mutex<BTreeMap<u32, (Compound, mod_api::StackList<ItemResource>)>> = Mutex::new(BTreeMap::new());
/// Each Robit's position at its last tick (`xo`, `yo`, `zo`), for the travel cost.
static LAST: Mutex<BTreeMap<u32, [f64; 3]>> = Mutex::new(BTreeMap::new());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `ItemRobit.useOn`: the item on a Chargepad that is not charging places a Robit there.
pub fn use_item_on_block(host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> bool {
    let HostSide::Server(host) = host else { return false };
    if !matches!(event.phase, mod_api::UsePhase::ItemAfterBlock) {
        return false;
    }
    let click = event.click;
    let Some(item) = click.stack.filter(|s| compat::item_id(&*host, s) == ITEM) else { return false };
    let dimension = click.dimension.key().id().to_string();
    let pos = click.pos;
    let is_pad = host.level(&dimension).and_then(|l| l.block(&*host, pos)).is_some_and(|b| b.id(&*host) == chargepad::BLOCK);
    if !is_pad {
        return false;
    }
    let active = host
        .mod_block_entity_in(&dimension, pos)
        .is_some_and(|be| crate::read_energy(&be.nbt, super::chargepads::ACTIVE) != 0);
    if active {
        return false;
    }
    let mut one = item.clone();
    if one.set_count(1).is_err() {
        return false;
    }
    lock(&SPAWNS).push(Spawn { dimension, pos, owner: click.player, item: one });
    // `stack.consume(1, player)`: not in creative.
    let creative = host.player(click.player).and_then(|p| p.game_mode(&*host)).is_some_and(|m| m as i32 == 1);
    if !creative {
        let rest = if item.count() > 1 {
            let mut r = item.clone();
            r.set_count(item.count() - 1).ok().map(|_| r)
        } else {
            None
        };
        if let Some(p) = host.player(click.player) {
            if let Some(living) = host.living(p.entity()) {
                let _ = living.set_hand_item(host, click.hand, rest);
            }
        }
    }
    *event.cancellation_result = InteractionResult::SuccessServer;
    true
}

fn spawn(host: &mut dyn ServerHost, s: Spawn) {
    let data = compat::custom_data(&s.item).unwrap_or_default();
    let mut nbt = Compound::new();
    // A tamed cat: `Owner` makes it tame (`TamableAnimal.readAdditionalSaveData`); it starts not
    // following (`FOLLOW` defaults to false), so it sits.
    nbt.insert("Owner".into(), Tag::IntArray(uuid_ints(s.owner)));
    nbt.insert("Sitting".into(), Tag::Byte(1));
    nbt.insert("PersistenceRequired".into(), Tag::Byte(1));
    if let Some(name) = data.get(&ITEM_NAME.into()) {
        nbt.insert("CustomName".into(), name.clone());
    }
    let at = [f64::from(s.pos[0]) + 0.5, f64::from(s.pos[1]) + 0.1, f64::from(s.pos[2]) + 0.5];
    let Some(id) = host.summon(&s.dimension, ENTITY, at, nbt) else {
        // Not placed: the item comes back where it was used.
        if let Some(level) = host.level(&s.dimension) {
            let _ = level.spawn_item(host, at[0], at[1], at[2], s.item, 10);
        }
        return;
    };
    let mut st = Compound::new();
    st.insert(OWNER.into(), Tag::IntArray(uuid_ints(s.owner)));
    st.insert(HOME.into(), Tag::IntArray(s.pos.to_vec()));
    st.insert(HOME_DIM.into(), Tag::String(s.dimension.as_str().into()));
    set_int(&mut st, ENERGY, crate::read_energy(&data, crate::ITEM_ENERGY).clamp(0, MAX_ENERGY));
    let skin = string(&data, ITEM_SKIN).unwrap_or_else(|| BASE_SKIN.to_owned());
    st.insert(SKIN.into(), Tag::String(skin.as_str().into()));
    let list = match data.get(&ITEM_SLOTS.into()) {
        Some(Tag::Compound(c)) => (mod_api::ITEM_STACKS.decode)(c).unwrap_or_default(),
        _ => Vec::new(),
    };
    save(host, id, st.clone());
    save_slots(host, id, list.clone());
    lock(&INIT).insert(id, (st, list));
}

/// `getItemVariant` + `drop`: the Robit as an item (energy, slots, name, skin) where it stands.
/// Whether the item entity was spawned: only then may the Robit be discarded.
fn drop_item(host: &mut dyn ServerHost, e: EntityRef, st: &Compound) -> bool {
    let id = e.id();
    let Some(mut item) = compat::stack_of(&*host, ITEM, 1) else { return false };
    let Ok(list) = slots(host, id) else { return false };
    let name = e.nbt(host).and_then(|n| n.get(&"CustomName".into()).cloned());
    edit_data(&mut item, |d| {
        d.insert(crate::ITEM_ENERGY.into(), Tag::Int(int(st, ENERGY)));
        if list.iter().any(Option::is_some) {
            if let Ok(c) = (mod_api::ITEM_STACKS.encode)(&list) {
                d.insert(ITEM_SLOTS.into(), Tag::Compound(c));
            }
        }
        if let Some(n) = name {
            d.insert(ITEM_NAME.into(), n);
        }
        if let Some(skin) = string(st, SKIN) {
            d.insert(ITEM_SKIN.into(), Tag::String(skin.as_str().into()));
        }
    });
    matches!(e.spawn_at_location(host, item, 0.3), Ok(Some(_)))
}

// --- ticking -------------------------------------------------------------------------------------

fn set_follow(host: &mut dyn ServerHost, e: EntityRef, st: &mut Compound, on: bool) {
    st.insert(FOLLOW.into(), Tag::Byte(on as i8));
    let mut sit = Compound::new();
    sit.insert("Sitting".into(), Tag::Byte(!on as i8));
    let _ = e.merge_nbt(host, sit);
}

fn on_chargepad(host: &dyn mod_api::Host, e: EntityRef) -> bool {
    let (Some(level), Some(pos)) = (e.level(host), e.block_position(host)) else { return false };
    level.block(host, pos).is_some_and(|b| b.id(host) == chargepad::BLOCK)
}

/// `goHome`: back onto the home Chargepad, following off.
fn go_home(host: &mut dyn ServerHost, e: EntityRef, st: &mut Compound) {
    let Some((dimension, pos)) = home(st) else { return };
    set_follow(host, e, st, false);
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.1, f64::from(pos[2]) + 0.5];
    let here = e.level(&*host).and_then(|l| l.dimension().id(&*host));
    if here.as_deref() == Some(dimension.as_str()) {
        e.teleport_to(host, at, None);
    } else {
        e.teleport_to_level(host, &dimension, at, None);
    }
}

/// `collectItems`: items in reach into the inventory; one entity a tick, as upstream.
fn collect(host: &mut dyn ServerHost, e: EntityRef, feet: [f64; 3], list: &mut mod_api::StackList<ItemResource>) -> bool {
    let Some(level) = e.level(&*host) else { return false };
    let w = robit::COLLECT_HALF_WIDTH;
    let min = [feet[0] - w, feet[1] - robit::COLLECT_BELOW, feet[2] - w];
    let max = [feet[0] + w, feet[1] + robit::COLLECT_ABOVE, feet[2] + w];
    for found in level.entities_in(&*host, min, max).unwrap_or_default() {
        if found.position(&*host).is_none_or(|p| !robit::in_reach(feet, p)) {
            continue;
        }
        let Some(item) = host.item_entity(found) else { continue };
        let Some(stack) = item.stack(&*host) else { continue };
        // `isItemValid`: not a Robit item, not waiting out its pick-up delay.
        if compat::item_id(&*host, &stack) == ITEM || item.pickup_delay(&*host).is_some_and(|d| d > 0) {
            continue;
        }
        let res = ItemResource::of(&stack);
        let went = insert(host, list, 0..INVENTORY, &res, stack.count());
        if went == 0 {
            continue;
        }
        if went >= stack.count() {
            found.discard(host);
        } else {
            let mut rest = stack.clone();
            if rest.set_count(stack.count() - went).is_ok() {
                let _ = item.set_stack(host, rest);
            }
        }
        host.play_sound("minecraft:entity.item.pickup", feet, SOUND_NEUTRAL, 1.0, 2.0);
        return true;
    }
    false
}

/// `RobitAIPickup`: walk to the nearest item within 10 blocks.
fn seek(host: &mut dyn ServerHost, e: EntityRef, feet: [f64; 3]) {
    let Some(level) = e.level(&*host) else { return };
    let r = robit::PICKUP_RANGE;
    let min = [feet[0] - r, feet[1] - r, feet[2] - r];
    let max = [feet[0] + r, feet[1] + r, feet[2] + r];
    let nearest = level
        .entities_in(&*host, min, max)
        .unwrap_or_default()
        .into_iter()
        .filter(|&f| host.item_entity(f).and_then(|i| i.stack(&*host)).is_some_and(|s| compat::item_id(&*host, &s) != ITEM))
        .filter_map(|f| f.position(&*host))
        .filter(|p| robit::dist_sq(*p, feet) <= r * r)
        .min_by(|a, b| robit::dist_sq(*a, feet).total_cmp(&robit::dist_sq(*b, feet)));
    if let (Some(at), Some(mob)) = (nearest, host.mob(e)) {
        mob.move_to(host, at, 1.0);
    }
}

/// One smelting tick on the input and output slots.
fn smelt(host: &mut dyn ServerHost, st: &mut Compound, list: &mut mod_api::StackList<ItemResource>) -> bool {
    let mut energy = int(st, ENERGY);
    let mut progress = int(st, PROGRESS);
    let input = stack(&list[SMELT_IN]);
    // The recipe list is cloned out so the lock is not held across the host's ingredient tests.
    let found = input.as_ref().and_then(|input| {
        let candidates: Vec<(mod_api::Ingredient, u32, ItemStack)> = lock(&crate::NATIVE.recipes)
            .processing(&*host, machine::SMELTING)
            .iter()
            .filter_map(|r| Some((r.input.clone(), r.count, r.output.clone()?)))
            .collect();
        candidates
            .into_iter()
            .find(|(ingredient, count, _)| ingredient.test(&*host, input) && input.count() >= *count)
            .map(|(_, count, output)| (count, output))
    });
    let out = found.as_ref().and_then(|(_, o)| crate::merged(&*host, stack(&list[SMELT_OUT]).as_ref(), o));
    let before = (energy, progress);
    if robit::smelt_tick(found.is_some(), out.is_some(), &mut energy, &mut progress) {
        if let (Some((count, _)), Some(out)) = (found, out) {
            if let Some((_, n)) = list[SMELT_IN].as_mut() {
                *n -= count.min(*n);
            }
            if list[SMELT_IN].as_ref().is_some_and(|(_, n)| *n == 0) {
                list[SMELT_IN] = None;
            }
            list[SMELT_OUT] = Some((ItemResource::of(&out), out.count()));
        }
    }
    set_int(st, ENERGY, energy);
    set_int(st, PROGRESS, progress);
    before != (energy, progress)
}

/// The Robits in loaded levels (`entity_join_level` / `entity_leave_level`): entity ticks are asked
/// for only while there is one.
static LIVE: Mutex<std::collections::BTreeSet<u32>> = Mutex::new(std::collections::BTreeSet::new());

/// Whether the game should tell entity ticks (`entity_tick_listened`).
pub fn listened() -> bool {
    !lock(&LIVE).is_empty()
}

pub fn entity_join_level(event: &mod_api::EntityJoinLevelEvent<'_>) {
    if event.kind == ENTITY && !event.cancelled {
        lock(&LIVE).insert(event.entity);
    }
}

/// A Robit left its level (killed, discarded, unloaded): its in-memory entries go. Upstream drops
/// nothing on death (`EntityRobit` has no death loot or inventory spill; `/kill` loses its contents).
pub fn entity_leave_level(event: &mod_api::EntityLeaveLevelEvent<'_>) {
    if event.kind == ENTITY {
        forget(event.entity);
    }
}

fn forget(id: u32) {
    lock(&LIVE).remove(&id);
    lock(&LAST).remove(&id);
    lock(&INIT).remove(&id);
}

pub fn server_stopping() {
    lock(&LIVE).clear();
    lock(&LAST).clear();
    lock(&INIT).clear();
    lock(&WINDOWS).clear();
}

pub fn entity_tick_post(host: &mut dyn ServerHost, event: &mod_api::EntityTickPostEvent<'_>) {
    if event.kind != ENTITY {
        return;
    }
    let id = event.entity;
    let Some(e) = host.entity(id) else { return };
    if !e.added_to_level(&*host) {
        forget(id);
        return;
    }
    let mut st = match ticked_state(host, id) {
        Ok(Some(st)) => st,
        // `homeLocation == null`: a Robit not placed from its item (a summon command) goes.
        Ok(None) => {
            e.discard(host);
            return;
        }
        Err(()) => return,
    };
    let read = st.clone();
    let Some(feet) = e.position(&*host) else { return };
    let time = super::multiblocks::game_time(&*host);
    if (time + i64::from(id)).rem_euclid(robit::HOME_CHECK_TICKS) == 0 {
        if let Some((dimension, pos)) = home(&st) {
            let gone = host
                .level(&dimension)
                .filter(|l| l.is_loaded(&*host, pos))
                .is_some_and(|l| l.block(&*host, pos).is_none_or(|b| b.id(&*host) != chargepad::BLOCK));
            // Not dropped (no item spawned): it stays and is checked again next second.
            if gone && drop_item(host, e, &st) {
                e.discard(host);
                forget(id);
                return;
            }
        }
    }
    let mut energy = int(&st, ENERGY);
    // `baseTick`: following an owner more than 2 blocks away costs the distance moved.
    let last = lock(&LAST).insert(id, feet);
    let following = int(&st, FOLLOW) != 0;
    let owner_sq = owner(&st).and_then(|o| host.player(o)).and_then(|p| p.entity().position(&*host)).filter(|_| {
        e.level(&*host).and_then(|l| l.dimension().id(&*host))
            == owner(&st).and_then(|o| host.player(o)).and_then(|p| p.entity().level(&*host)).and_then(|l| l.dimension().id(&*host))
    });
    if robit::pays_travel(following, owner_sq.map(|p| robit::dist_sq(p, feet))) && energy > 0 {
        let moved = last.map_or(0.0, |l| robit::dist_sq(l, feet));
        energy = (energy - robit::travel_energy(moved)).max(0);
    }
    set_int(&mut st, ENERGY, energy);
    let Ok(mut list) = slots(host, id) else { return };
    let mut changed = false;
    if int(&st, PICKUP) != 0 {
        changed |= collect(host, e, feet, &mut list);
        if !changed && (time + i64::from(id)).rem_euclid(10) == 0 {
            seek(host, e, feet);
        }
    }
    if int(&st, ENERGY) == 0 && !on_chargepad(&*host, e) {
        go_home(host, e, &mut st);
    }
    changed |= smelt(host, &mut st, &mut list);
    if changed {
        save_slots(host, id, list);
    }
    if st != read {
        save(host, id, st);
    }
}

/// Hits cost energy and never hurt (`actuallyHurt` restores full health), except `/kill`. True cancels.
pub fn living_incoming_damage(event: &mut mod_api::LivingIncomingDamageEvent<'_>) -> bool {
    if event.kind != ENTITY || event.source.damage_type == "minecraft:generic_kill" {
        return false;
    }
    let Ok(id) = u32::try_from(event.entity) else { return false };
    let energy = robit::damage_energy(event.container.new_damage());
    if energy > 0 {
        lock(&DRAINS).push((id, energy));
    }
    true
}

/// What a Chargepad at `pos` gives the Robits on it (`TileEntityChargepad`: "Robits are handled by
/// this path"): up to `PER_ENTITY` each, from `stored`. Whether one took any.
pub fn charge_on_pad(host: &mut dyn ServerHost, pos: [i32; 3], stored: &mut i32) -> bool {
    let Some(level) = host.level(host.dimension()) else { return false };
    let [x, y, z] = pos.map(f64::from);
    let found = level.entities_in(&*host, [x, y, z], [x + 1.0, y + 0.4, z + 1.0]).unwrap_or_default();
    let mut active = false;
    for e in found {
        if *stored <= 0 {
            break;
        }
        if e.kind(&*host).is_none_or(|k| k.id(&*host) != ENTITY) {
            continue;
        }
        let Some(mut st) = state(host, e.id()) else { continue };
        let energy = int(&st, ENERGY);
        let given = robit::charge(*stored, chargepad::PER_ENTITY, energy);
        if given > 0 {
            set_int(&mut st, ENERGY, energy + given);
            save(host, e.id(), st);
            *stored -= given;
            active = true;
        }
    }
    active
}

// --- interaction and window ----------------------------------------------------------------------

/// `mobInteract`: sneak + Configurator picks it up; otherwise its window. Name tags and leads are
/// left to vanilla. Main hand only, so one click acts once.
pub fn entity_interact(host: HostSide, event: &mut mod_api::EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.kind != ENTITY {
        return None;
    }
    let HostSide::Server(host) = host else { return None };
    let held = event.stack.map(|s| compat::item_id(&*host, s)).unwrap_or_default();
    if matches!(held.as_str(), "minecraft:name_tag" | "minecraft:lead") {
        return None;
    }
    if event.hand != mod_api::Hand::Main {
        return Some(InteractionResult::Pass);
    }
    let sneaking = host.sneaking();
    let Some(player) = host.acting_player() else { return None };
    let id = u32::try_from(event.entity).ok()?;
    let e = host.entity(id)?;
    if sneaking && held == crate::CONFIGURATOR {
        // Only a Robit whose state reads and whose item spawned goes.
        let Ok(Some(st)) = read_state(host, id) else { return Some(InteractionResult::Fail) };
        if !drop_item(host, e, &st) {
            return Some(InteractionResult::Fail);
        }
        e.discard(host);
        forget(id);
        return Some(InteractionResult::SuccessServer);
    }
    lock(&OPENS).push((player.uuid, id));
    Some(InteractionResult::SuccessServer)
}

const ROWS: u8 = 4;
/// The menu's own slots (4 x 9); the player's 36 follow.
const SIZE: usize = 36;
const B_FOLLOW: usize = 27;
const B_PICKUP: usize = 28;
const B_HOME: usize = 29;
const B_INFO: usize = 30;
const M_IN: usize = 32;
const M_PROGRESS: usize = 33;
const M_OUT: usize = 34;
const REFRESH_TICKS: i64 = 10;

/// Open windows: player, (window, Robit).
static WINDOWS: Mutex<BTreeMap<u128, (i32, u32)>> = Mutex::new(BTreeMap::new());

fn named(host: &dyn mod_api::Host, item: &str, name: String) -> Option<ItemStack> {
    let mut stack = compat::stack_of(host, item, 1)?;
    let mut patch = Compound::new();
    let mut text = Compound::new();
    text.insert("text".into(), Tag::String(name.as_str().into()));
    text.insert("italic".into(), Tag::Byte(0));
    patch.insert("minecraft:custom_name".into(), Tag::Compound(text));
    let _ = stack.apply_components(&patch);
    Some(stack)
}

fn view(host: &mut dyn ServerHost, id: u32) -> Vec<Option<ItemStack>> {
    let st = state(host, id).unwrap_or_default();
    let list = slots(host, id).unwrap_or_else(|()| vec![None; SLOTS]);
    let mut items: Vec<Option<ItemStack>> = vec![None; SIZE];
    for (i, slot) in list.iter().take(INVENTORY).enumerate() {
        items[i] = stack(slot);
    }
    let on_off = |b: bool| if b { "On" } else { "Off" };
    let h = &*host;
    items[B_FOLLOW] = named(h, "minecraft:lead", format!("Follow: {}", on_off(int(&st, FOLLOW) != 0)));
    items[B_PICKUP] = named(h, "minecraft:hopper", format!("Drop pickup: {}", on_off(int(&st, PICKUP) != 0)));
    items[B_HOME] = named(h, chargepad::BLOCK, "Go home".to_owned());
    items[B_INFO] = named(h, "minecraft:redstone", format!("Energy: {} / {}", int(&st, ENERGY), MAX_ENERGY));
    let filler = || named(h, "minecraft:gray_stained_glass_pane", " ".to_owned());
    items[31] = filler();
    items[35] = filler();
    items[M_IN] = stack(&list[SMELT_IN]).or_else(|| named(h, "minecraft:light_gray_stained_glass_pane", "Smelting input".to_owned()));
    let percent = int(&st, PROGRESS) * 100 / robit::SMELT_TICKS;
    items[M_PROGRESS] = named(h, "minecraft:furnace", format!("Smelting: {percent}%"));
    items[M_OUT] = stack(&list[SMELT_OUT]).or_else(|| named(h, "minecraft:light_gray_stained_glass_pane", "Smelting output".to_owned()));
    items
}

fn open_pending(host: &mut dyn ServerHost) {
    let pending = std::mem::take(&mut *lock(&OPENS));
    for (uuid, id) in pending {
        if host.entity(id).is_none() {
            continue;
        }
        let items = view(host, id);
        let title = match host.entity(id).and_then(|e| e.nbt(host)).and_then(|n| n.get(&"CustomName".into()).cloned()) {
            Some(Tag::String(s)) => Text::literal(s.to_string_lossy()),
            _ => Text::translate("entity.mekanism.robit", Vec::new()),
        };
        match host.open_menu(uuid, ROWS, title, items, MenuReplace::CloseFirst) {
            Ok(Some(window)) => {
                lock(&WINDOWS).insert(uuid, (window, id));
            }
            _ => {
                host.action_bar(uuid, Text::literal("The Robit could not open its window".to_owned()));
            }
        }
    }
}

pub fn menu_clicked(host: &mut dyn ServerHost, event: &mod_api::MenuClickedEvent) -> bool {
    let Some(&(window, id)) = lock(&WINDOWS).get(&event.uuid) else { return false };
    if window != event.window {
        return false;
    }
    if !matches!(event.mode, 0 | 1) {
        return true;
    }
    let (Ok(slot), Some(menu), Some(e)) = (usize::try_from(event.slot), host.menu(event.uuid, event.window), host.entity(id)) else {
        return true;
    };
    // A read error changes nothing (writing defaults back would lose the Robit's data).
    let (Ok(Some(mut st)), Ok(mut list)) = (read_state(host, id), slots(host, id)) else { return true };
    match slot {
        B_FOLLOW => {
            let on = int(&st, FOLLOW) == 0;
            set_follow(host, e, &mut st, on);
        }
        B_PICKUP => {
            let on = int(&st, PICKUP) == 0;
            st.insert(PICKUP.into(), Tag::Byte(on as i8));
        }
        B_HOME => {
            go_home(host, e, &mut st);
            host.close_menu(event.uuid);
        }
        _ if slot < INVENTORY || slot == M_IN || slot == M_OUT => {
            let index = match slot {
                M_IN => SMELT_IN,
                M_OUT => SMELT_OUT,
                i => i,
            };
            if let Some(held) = stack(&list[index]) {
                // A left click takes the stack, a right click half of it.
                let want = if event.button == 1 && event.mode == 0 { held.count().div_ceil(2) } else { held.count() };
                let went = give(host, menu, SIZE, &held, want);
                if let Some((_, n)) = list[index].as_mut() {
                    *n -= went.min(*n);
                }
                if list[index].as_ref().is_some_and(|(_, n)| *n == 0) {
                    list[index] = None;
                }
            }
        }
        _ if (SIZE..SIZE + 36).contains(&slot) => {
            // The player's stack into the inventory; a right click puts it into the smelting input.
            let place = ItemPlace::MenuSlot { menu, slot };
            if let Some(held) = place.stack(host) {
                let res = ItemResource::of(&held);
                let range = if event.button == 1 && event.mode == 0 { SMELT_IN..SMELT_IN + 1 } else { 0..INVENTORY };
                let mut trial = list.clone();
                let fits = insert(host, &mut trial, range.clone(), &res, held.count());
                let took = host.transaction(|h, tx| Ok::<u32, ()>(place.extract(h, tx, &res, fits))).unwrap_or(0);
                insert(host, &mut list, range, &res, took);
            }
        }
        _ => {}
    }
    save_slots(host, id, list);
    save(host, id, st);
    refresh(host, event.uuid);
    true
}

fn refresh(host: &mut dyn ServerHost, uuid: u128) {
    let Some(&(window, id)) = lock(&WINDOWS).get(&uuid) else { return };
    if host.menu(uuid, window).is_none() || host.entity(id).is_none() {
        lock(&WINDOWS).remove(&uuid);
        return;
    }
    let items = view(host, id);
    let _ = host.menu_set_items(uuid, window, items);
}

pub fn menu_closed(event: &mod_api::MenuClosedEvent) {
    let mut open = lock(&WINDOWS);
    if open.get(&event.uuid).is_some_and(|w| w.0 == event.window) {
        open.remove(&event.uuid);
    }
}

pub fn server_tick(host: &mut dyn ServerHost, game_time: i64) {
    let spawns = std::mem::take(&mut *lock(&SPAWNS));
    for s in spawns {
        spawn(host, s);
    }
    open_pending(host);
    // Hits since the last tick (`onDamageTaken`).
    let drains = std::mem::take(&mut *lock(&DRAINS));
    for (id, drain) in drains {
        if let Some(mut st) = state(host, id) {
            let left = (int(&st, ENERGY) - drain).max(0);
            set_int(&mut st, ENERGY, left);
            save(host, id, st);
        }
    }
    if game_time.rem_euclid(REFRESH_TICKS) == 0 {
        let open: Vec<u128> = lock(&WINDOWS).keys().copied().collect();
        for uuid in open {
            refresh(host, uuid);
        }
    }
}

// --- drawing -------------------------------------------------------------------------------------

/// The base skin's model with its texture (`models/item/robit.json`, over `mekanism:robit/robit`).
pub const MODEL: &str = "mekanism:item/robit";
static RESOLVED: Mutex<Option<ModelRef>> = Mutex::new(None);

/// A handle cleared by a failed draw (or never resolved) is looked up again from the client tick.
pub fn client_tick(host: &mut dyn ClientHost) {
    if lock(&RESOLVED).is_none() {
        model_baking_completed(host);
    }
}

pub fn model_baking_completed(host: &mut dyn ClientHost) {
    let model = Identifier::parse(MODEL).ok().and_then(|id| host.render_assets().model(&id).ok());
    *lock(&RESOLVED) = model;
}

/// `RenderRobit`: the model turned to the body's facing, centred on the feet. The model's face is
/// on its south side, as an entity facing yaw 0.
pub struct Renderer;

impl mod_api::EntityRenderer for Renderer {
    fn submit(&self, entity: &mod_api::EntityRenderState, draw: &mut dyn mod_api::BlockEntityDrawContext) -> Result<(), String> {
        // Resolved in `model_baking_completed`; until then (and after a stale handle) nothing is
        // drawn rather than an `Err`, which would stop the renderer until the next resource load.
        let Some(model) = *lock(&RESOLVED) else { return Ok(()) };
        let yaw = entity.living.map_or(entity.yaw, |l| l.body_rot);
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -yaw, [0.0; 3]);
        draw.translate([-0.5, 0.0, -0.5]);
        let drawn = draw.model(model, 0xFFFF_FFFF);
        draw.pop();
        if drawn.is_err() {
            *lock(&RESOLVED) = None;
        }
        Ok(())
    }
}

pub fn renderer() -> Arc<dyn mod_api::EntityRenderer> {
    Arc::new(Renderer)
}
