//! Worn and held powered gear (M11): Jetpack, Free Runners, Scuba Mask and Tank, Electric Bow
//! and Flamethrower. Rules and numbers are in `gear.rs`; this wires them to Horizon's hooks.
//! See docs/sessions/m11-gear.md for what each hook gives and where this differs from Mekanism.
//!
//! State sits in the stack's `custom_data` like the hand-held gear (`items.rs`): hydrogen or
//! oxygen as `mekanism_fluid`/`mekanism_amount`, energy as `horizon_energy`, the mode as the
//! byte `mekanism_mode`.
//!
//! Three hooks (`living_fall`, `living_breathe`) get no `Host`, so `inventory_tick` keeps a
//! short-lived snapshot of what each player wears, per entity id. A snapshot older than
//! `SNAP_LIFE` is ignored, so taking the gear off ends its effect within a second. What those
//! hooks use up is booked in `costs` and paid at the next `inventory_tick` of the slot.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mod_api::{
    ClientHost, ClientTickPostEvent, Compound, EquipmentSlot, Flow, HostSide, IPayloadContext, IPayloadHandler,
    InventoryTickEvent, ItemStack, LivingBreatheEvent, LivingFallEvent, OnUseTickEvent, PayloadBytes,
    PayloadHandleError, PayloadId, PlayerRef, ReleaseUsingEvent, ServerHost, Tag, Text, UseAnimation,
    UseAnimationEvent, UseDurationEvent,
};

use super::compat::{ClientExt, HostExt, ServerExt};
use super::gear::{self, FlameMode, JetMode, RunnerMode};
use super::items::{edit_data, energy_of, fluid_of, item_of, rewrite_slot, set_energy, set_fluid, slot_stack};
use super::key;

const ITEM_MODE: &str = "mekanism_mode";
/// How long a snapshot of worn gear counts.
const SNAP_LIFE: Duration = Duration::from_millis(1_000);
/// How long a thrust message of the client counts.
const THRUST_LIFE: Duration = Duration::from_millis(300);
/// Client to server: one byte, 1 while the jetpack pushes.
const THRUST_CHANNEL: &str = "mekanism:jet_thrust";
/// Server to client: `[mode, has_fuel, mB a tick]`, mode 255 when no jetpack is worn.
const STATE_CHANNEL: &str = "mekanism:jet_state";
/// The armour slots `inventory_tick` reports: 100 to 103 (feet to head), as the hook's doc says;
/// 36 to 39 as docs/ITEM_HOOKS.md has it.
const FEET: [i32; 2] = [100, 36];
const CHEST: [i32; 2] = [102, 38];
/// Eye height of a standing player.
const EYE: f64 = 1.62;
/// Use ticks the flamethrower can be held: vanilla's bow and crossbow take 72000.
const FLAME_USE_TICKS: i32 = 72_000;
/// The ammunition the Electric Bow shoots.
const ARROW: &str = "minecraft:arrow";

#[derive(Clone, Copy)]
struct Snap {
    at: Instant,
    boots: Option<(RunnerMode, i32)>,
    scuba: bool,
}

/// What the client knows of the worn jetpack.
#[derive(Default)]
struct Client {
    mode: Option<JetMode>,
    fuel: bool,
    /// mB the worn jetpack burns a tick: the thrust is 0.15 for each.
    units: u8,
    at: Option<Instant>,
    last: Option<[f64; 3]>,
    thrusting: bool,
    sent: Option<Instant>,
}

#[derive(Default)]
pub struct State {
    snaps: Mutex<HashMap<u32, Snap>>,
    /// Energy the boots still owe for a fall, by entity id (overwritten, never added: the hook
    /// runs on both sides).
    fall_cost: Mutex<HashMap<u32, i32>>,
    /// When a player's client last said the jetpack pushes.
    thrust: Mutex<HashMap<u128, Instant>>,
    /// When the server last saw a jetpack thrust, by entity id.
    thrust_eid: Mutex<HashMap<u32, Instant>>,
    /// The state last sent to a player's client: `[mode, has_fuel]`, and when.
    told: Mutex<HashMap<u128, ([u8; 3], Instant)>>,
    /// Players whose step height this mod raised.
    stepped: Mutex<HashSet<u128>>,
    /// Energy a bow shot owes, by player.
    bow_cost: Mutex<HashMap<u128, i32>>,
    /// mB of hydrogen a flamethrower owes, by player.
    flame_cost: Mutex<HashMap<u128, i32>>,
    client: Mutex<Client>,
}

fn mode_byte(stack: &ItemStack) -> Option<u8> {
    super::compat::custom_data(stack).and_then(|d| match d.get(&key(&d, ITEM_MODE)) {
        Some(Tag::Byte(b)) => Some(*b as u8),
        _ => None,
    })
}

fn set_mode(stack: &mut ItemStack, byte: u8) {
    edit_data(stack, |d| {
        d.insert(key(d, ITEM_MODE), Tag::Byte(byte as i8));
    });
}

/// Whether `item` is one of the jetpacks, boots, scuba tanks or flamethrower whose chemical is
/// stored in the stack, and which chemical it is.
pub fn chemical_of(item: &str) -> Option<&'static str> {
    match item {
        gear::JETPACK | gear::JETPACK_ARMORED | gear::FLAMETHROWER => Some(gear::HYDROGEN),
        gear::SCUBA_TANK => Some(gear::OXYGEN),
        _ => None,
    }
}

impl State {
    /// The armour slots and the held bow and flamethrower, once a tick each.
    pub fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let Some(player) = host.acting_player() else { return };
        let eid = player.entity_id as u32;
        if FEET.contains(&event.slot) {
            self.boots(host, player.uuid, eid, event.slot);
        } else if CHEST.contains(&event.slot) {
            self.chest(host, player.uuid, eid, event.slot);
        } else if event.selected {
            self.held(host, player.uuid, event.slot);
        }
    }

    /// Mutate the stack in `slot` of player `uuid` in place (item and count stay).
    fn rewrite(host: &mut dyn ServerHost, uuid: u128, slot: i32, change: impl FnOnce(&mut ItemStack)) {
        rewrite_slot(host, uuid, slot, change);
    }

    fn boots(&self, host: &mut dyn ServerHost, uuid: u128, eid: u32, slot: i32) {
        let worn = slot_stack(host, uuid, slot)
            .filter(|s| matches!(item_of(s), gear::FREE_RUNNERS | gear::FREE_RUNNERS_ARMORED));
        let Some(stack) = worn else {
            self.boots_off(host, uuid, eid);
            return;
        };
        let owed = self.fall_cost.lock().unwrap().remove(&eid).unwrap_or(0);
        let energy = (energy_of(&stack) - owed).max(0);
        if owed > 0 {
            Self::rewrite(host, uuid, slot, |s| set_energy(s, energy));
        }
        let mode = RunnerMode::from_byte(mode_byte(&stack).unwrap_or(0));
        self.snap(eid, |s| s.boots = Some((mode, energy)));
        let sneaking = host.entity(eid).and_then(|e| e.is_shift_key_down(&*host)).unwrap_or(false);
        let want = gear::step_height(mode, energy, sneaking);
        let base = host.attribute(uuid, "minecraft:step_height").map(|a| a.0);
        if base.is_some_and(|b| (b - want).abs() > 1e-6) {
            host.set_attribute_base(uuid, "minecraft:step_height", want);
        }
        self.stepped.lock().unwrap().insert(uuid);
    }

    /// Free Runners taken off: the step height goes back. `inventory_tick` reaches only slots that
    /// hold an item, so an emptied feet slot is noticed here, once a player tick (server side, after
    /// the player's tick, for `player`).
    pub fn player_tick(&self, host: &mut dyn ServerHost, player: PlayerRef) {
        let uuid = player.uuid();
        if !self.stepped.lock().unwrap().contains(&uuid) {
            return;
        }
        let runners = FEET.iter().any(|&slot| {
            slot_stack(host, uuid, slot).is_some_and(|s| matches!(item_of(&s), gear::FREE_RUNNERS | gear::FREE_RUNNERS_ARMORED))
        });
        if !runners {
            self.boots_off(host, uuid, player.entity().id());
        }
    }

    fn boots_off(&self, host: &mut dyn ServerHost, uuid: u128, eid: u32) {
        self.snaps.lock().unwrap().entry(eid).and_modify(|s| s.boots = None);
        self.fall_cost.lock().unwrap().remove(&eid);
        if self.stepped.lock().unwrap().remove(&uuid) {
            host.set_attribute_base(uuid, "minecraft:step_height", gear::BASE_STEP_HEIGHT);
        }
    }

    fn snap(&self, eid: u32, change: impl FnOnce(&mut Snap)) {
        let mut snaps = self.snaps.lock().unwrap();
        let s = snaps.entry(eid).or_insert(Snap { at: Instant::now(), boots: None, scuba: false });
        change(s);
        s.at = Instant::now();
    }

    fn chest(&self, host: &mut dyn ServerHost, uuid: u128, eid: u32, slot: i32) {
        let stack = slot_stack(host, uuid, slot);
        let item = stack.as_ref().map_or("", item_of);
        match item {
            gear::SCUBA_TANK => {
                let stack = stack.unwrap();
                let (fluid, oxygen) = fluid_of(&stack);
                let oxygen = if fluid.as_deref() == Some(gear::OXYGEN) { oxygen } else { 0 };
                let on = mode_byte(&stack).unwrap_or(1) != 0;
                let mask = host
                    .player_equipment(uuid, EquipmentSlot::Head)
                    .is_some_and(|m| item_of(&m) == gear::SCUBA_MASK);
                let active = gear::scuba_active(mask, oxygen, on);
                self.snap(eid, |s| s.scuba = active);
                if active {
                    let air = host.entity(eid).and_then(|e| e.air_supply(&*host)).unwrap_or(gear::MAX_AIR);
                    let used = gear::scuba_use(air, oxygen);
                    Self::rewrite(host, uuid, slot, |s| set_fluid(s, Some(gear::OXYGEN), oxygen - used));
                }
                self.tell(host, uuid, None);
            }
            gear::JETPACK | gear::JETPACK_ARMORED => {
                self.snap(eid, |s| s.scuba = false);
                let stack = stack.unwrap();
                let mode = JetMode::from_byte(mode_byte(&stack).unwrap_or(0));
                self.jet(host, uuid, eid, slot, &stack, mode, gear::JET_FUEL_PER_TICK);
            }
            // The MekaSuit's Jetpack Unit (W6): the same jetpack, its mode and thrust from the
            // module's config.
            super::module::BODYARMOR => {
                self.snap(eid, |s| s.scuba = false);
                let stack = stack.unwrap();
                let m = super::modules::modules_of(&stack);
                match m.enabled("mekanism:jetpack_unit") {
                    Some(unit) => {
                        let mode = JetMode::from_byte(unit.get("jetpack_mode") as u8);
                        self.jet(host, uuid, eid, slot, &stack, mode, super::module::jet_fuel(unit));
                    }
                    None => self.tell(host, uuid, None),
                }
            }
            _ => {
                self.snap(eid, |s| s.scuba = false);
                self.tell(host, uuid, None);
            }
        }
    }

    /// One tick of a worn jetpack burning `per_tick` mB while the client says it pushes (less when
    /// less is left: the push scales down with it, as `useJetpackFuel`).
    #[allow(clippy::too_many_arguments)]
    fn jet(&self, host: &mut dyn ServerHost, uuid: u128, eid: u32, slot: i32, stack: &ItemStack, mode: JetMode, per_tick: i32) {
        let (fluid, fuel) = fluid_of(stack);
        let fuel = if fluid.as_deref() == Some(gear::HYDROGEN) { fuel } else { 0 };
        let fresh = self.thrust.lock().unwrap().get(&uuid).is_some_and(|t| t.elapsed() < THRUST_LIFE);
        let burn = per_tick.min(fuel);
        if fresh && mode != JetMode::Disabled && burn > 0 {
            self.thrust_eid.lock().unwrap().insert(eid, Instant::now());
            // Creative flight uses no fuel, as in Mekanism.
            if host.acting_player().is_some_and(|p| p.game_mode != 1) {
                Self::rewrite(host, uuid, slot, |s| {
                    let (_, have) = fluid_of(s);
                    set_fluid(s, Some(gear::HYDROGEN), (have - burn).max(0))
                });
            }
        }
        let units = per_tick.min(fuel.max(1)).clamp(1, 255) as u8;
        self.tell(host, uuid, Some([mode.byte(), u8::from(fuel > 0), units]));
    }

    /// Tell a player's client what the worn jetpack is, when it changes and every second:
    /// `[mode, has_fuel, mB burnt a tick]`.
    fn tell(&self, host: &mut dyn ServerHost, uuid: u128, now: Option<[u8; 3]>) {
        let now = now.unwrap_or([255, 0, 1]);
        let mut told = self.told.lock().unwrap();
        let due = told.get(&uuid).is_none_or(|(last, at)| *last != now || at.elapsed() > Duration::from_secs(1));
        if due && !(now[0] == 255 && !told.contains_key(&uuid)) {
            told.insert(uuid, (now, Instant::now()));
            drop(told);
            if let Some(p) = host.player(uuid) {
                let _ = p.send_payload(host, &PayloadId(STATE_CHANNEL.into()), PayloadBytes(now.to_vec()));
            }
        }
    }

    /// The main-hand stack: pay for bow shots and flamethrower fuel booked since the last tick.
    /// A booking stays until the selected slot holds the item that booked it and the write lands:
    /// shooting and then switching the hotbar slot before this tick does not make the shot free.
    /// (Earlier shots' unpaid energy and fuel already count against the next one.)
    fn held(&self, host: &mut dyn ServerHost, uuid: u128, slot: i32) {
        let booked = self.bow_cost.lock().unwrap().contains_key(&uuid) || self.flame_cost.lock().unwrap().contains_key(&uuid);
        if !booked {
            return;
        }
        let Some(stack) = slot_stack(host, uuid, slot) else { return };
        match item_of(&stack) {
            gear::ELECTRIC_BOW => {
                let Some(cost) = self.bow_cost.lock().unwrap().remove(&uuid) else { return };
                if !rewrite_slot(host, uuid, slot, |s| set_energy(s, energy_of(s) - cost)) {
                    *self.bow_cost.lock().unwrap().entry(uuid).or_insert(0) += cost;
                }
            }
            gear::FLAMETHROWER => {
                let Some(cost) = self.flame_cost.lock().unwrap().remove(&uuid) else { return };
                let paid = rewrite_slot(host, uuid, slot, |s| {
                    let (_, have) = fluid_of(s);
                    set_fluid(s, Some(gear::HYDROGEN), (have - cost).max(0));
                });
                if !paid {
                    *self.flame_cost.lock().unwrap().entry(uuid).or_insert(0) += cost;
                }
            }
            _ => {}
        }
    }

    fn fresh(&self, entity: u32) -> Option<Snap> {
        self.snaps.lock().unwrap().get(&entity).copied().filter(|s| s.at.elapsed() < SNAP_LIFE)
    }

    /// Free Runners take fall damage off for energy; a jetpack that pushed a moment ago ends the fall.
    pub fn living_fall(&self, event: &mut LivingFallEvent<'_>) -> Flow {
        if self.thrust_eid.lock().unwrap().get(&event.entity).is_some_and(|t| t.elapsed() < Duration::from_millis(500))
        {
            return Flow::Cancel;
        }
        let Some((mode, energy)) = self.fresh(event.entity).and_then(|s| s.boots) else { return Flow::Continue };
        let Some(fall) = gear::absorb_fall(mode, energy, event.distance, event.multiplier) else {
            return Flow::Continue;
        };
        self.fall_cost.lock().unwrap().insert(event.entity, fall.cost);
        if fall.cancel {
            return Flow::Cancel;
        }
        event.distance = fall.distance;
        Flow::Continue
    }

    /// A scuba set breathes for the player: no air used, the supply refilled.
    pub fn living_breathe(&self, event: &mut LivingBreatheEvent<'_>) {
        if self.fresh(event.entity).is_some_and(|s| s.scuba) {
            event.can_breathe = true;
            event.consume = 0;
            event.refill = gear::MAX_AIR;
        }
    }

    /// `ItemElectricBow.releaseUsing`: a draw let go shoots an arrow as `BowItem` does, and only
    /// when the bow pays for it. Horizon draws and shoots only `minecraft:bow` itself, so the
    /// shot is ours: an arrow summoned from the eye with the draw's speed. Creative players shoot
    /// without energy or arrows (`MekanismUtils.isPlayingMode`). The energy is booked here and
    /// paid at the main hand's next `inventory_tick` (`held`), as the stack is read-only here.
    pub fn release_using(&self, host: HostSide, event: &mut ReleaseUsingEvent<'_>) {
        // `entity` is None for the player whose hand acts; mobs do not hold this bow.
        if item_of(event.stack) != gear::ELECTRIC_BOW || event.entity.is_some() {
            return;
        }
        // The world changes only where it runs; a client's own release shoots nothing.
        let HostSide::Server(host) = host else { return };
        let Some(player) = host.acting_player() else { return };
        if player.game_mode == 3 {
            return;
        }
        let power = gear::bow_power(gear::BOW_USE_TICKS - event.time_left);
        if power < gear::BOW_MIN_POWER {
            return;
        }
        let creative = player.game_mode == 1;
        let fire = mode_byte(event.stack).unwrap_or(0) != 0;
        if !creative {
            let owed = self.bow_cost.lock().unwrap().get(&player.uuid).copied().unwrap_or(0);
            if !gear::bow_can_shoot(energy_of(event.stack) - owed, fire) || host.take_items(ARROW, 1) == 0 {
                return;
            }
        }
        let dimension = host.dimension().to_owned();
        let from = [player.position[0], player.position[1] + EYE - 0.1, player.position[2]];
        let arrow = arrow_nbt(&player, power, fire, creative);
        if host.summon(&dimension, ARROW, from, arrow).is_none() {
            if !creative {
                host.give_items(ARROW, 1);
            }
            return;
        }
        if !creative {
            *self.bow_cost.lock().unwrap().entry(player.uuid).or_insert(0) += gear::bow_cost(fire);
        }
        // `BowItem.shootProjectile`'s sound, at the middle of its random pitch.
        let pitch = 1.0 / 1.4 + power * 0.5;
        host.play_sound("minecraft:entity.arrow.shoot", player.position, 7, 1.0, pitch);
        event.used = true;
    }

    /// Sneaking with the item in hand changes its mode (Free Runners, Jetpack, Scuba Tank, Bow,
    /// Flamethrower). The armour pieces would otherwise equip themselves.
    pub fn use_item(&self, host: &mut dyn ServerHost, items: &super::items::State, stack: &ItemStack) -> Flow {
        if !host.sneaking() {
            return Flow::Continue;
        }
        let (next, name): (u8, String) = match item_of(stack) {
            gear::FREE_RUNNERS | gear::FREE_RUNNERS_ARMORED => {
                let m = RunnerMode::from_byte(mode_byte(stack).unwrap_or(0)).next();
                (m.byte(), format!("Free Runners: {}", m.name()))
            }
            gear::JETPACK | gear::JETPACK_ARMORED => {
                let m = JetMode::from_byte(mode_byte(stack).unwrap_or(0)).next();
                (m.byte(), format!("Jetpack: {}", m.name()))
            }
            gear::FLAMETHROWER => {
                let m = FlameMode::from_byte(mode_byte(stack).unwrap_or(0)).next();
                (m.byte(), format!("Flamethrower: {}", m.name()))
            }
            gear::SCUBA_TANK => {
                let on = mode_byte(stack).unwrap_or(1) == 0;
                (u8::from(on), format!("Scuba Tank: {}", if on { "on" } else { "off" }))
            }
            gear::ELECTRIC_BOW => {
                let on = mode_byte(stack).unwrap_or(0) == 0;
                (u8::from(on), format!("Electric Bow: fire mode {}", if on { "on" } else { "off" }))
            }
            _ => return Flow::Continue,
        };
        let Some(player) = host.acting_player() else { return Flow::Continue };
        host.action_bar(player.uuid, Text::literal(name));
        items.edit_held(host, move |s| set_mode(s, next));
        Flow::Cancel
    }
}

/// The arrow a bow draw of `power` shoots (`BowItem.shootProjectile`: `shootFromRotation(power * 3,
/// inaccuracy 1)`, critical at full power; `ProjectileWeaponItem.useAmmo`: pickup only for an
/// arrow that was used up), as `/summon` takes it. The fire mode lights it as Flame does.
fn arrow_nbt(player: &super::compat::ServerPlayer, power: f32, fire: bool, creative: bool) -> Compound {
    let dir = gear::look(player.yaw, player.pitch);
    let speed = f64::from(power) * gear::BOW_SPEED;
    let double = |v: f64| Tag::Double(v.to_bits());
    let float = |v: f32| Tag::Float(v.to_bits());
    let u = player.uuid;
    let mut nbt = Compound::default();
    nbt.insert(key(&nbt, "Motion"), Tag::List(dir.iter().map(|d| double(d * speed)).collect()));
    nbt.insert(key(&nbt, "Rotation"), Tag::List(vec![float(player.yaw), float(player.pitch)]));
    nbt.insert(key(&nbt, "Owner"), Tag::IntArray(vec![(u >> 96) as i32, (u >> 64) as i32, (u >> 32) as i32, u as i32]));
    nbt.insert(key(&nbt, "pickup"), Tag::Byte(if creative { 2 } else { 1 }));
    nbt.insert(key(&nbt, "crit"), Tag::Byte(i8::from(power >= 1.0)));
    nbt.insert(key(&nbt, "damage"), double(gear::ARROW_DAMAGE));
    if fire {
        nbt.insert(key(&nbt, "Fire"), Tag::Short((gear::BOW_FIRE_SECONDS * 20) as i16));
    }
    nbt
}

// --- flamethrower ---------------------------------------------------------------------------

impl State {
    /// A flamethrower is held down like a bow, and starts only with hydrogen. The Electric Bow is
    /// drawn as long as vanilla's (`BowItem.getUseDuration`).
    pub fn use_duration(&self, event: &mut UseDurationEvent<'_>) {
        match item_of(event.stack) {
            gear::FLAMETHROWER => event.duration = FLAME_USE_TICKS,
            gear::ELECTRIC_BOW => event.duration = gear::BOW_USE_TICKS,
            _ => {}
        }
    }

    /// The Electric Bow is drawn with the bow pose (`BowItem.getUseAnimation`).
    pub fn use_animation(&self, event: &mut UseAnimationEvent<'_>) {
        if item_of(event.stack) == gear::ELECTRIC_BOW {
            *event.animation = UseAnimation::Bow;
        }
    }

    pub fn can_start(&self, _host: &HostSide, stack: &ItemStack) -> bool {
        item_of(stack) != gear::FLAMETHROWER || fluid_of(stack).1 >= gear::FLAME_FUEL_PER_TICK
    }

    /// Every tick of use: 1 mB of hydrogen, and every `FLAME_INTERVAL` ticks the flame's effect.
    ///
    /// Mekanism shoots an `EntityFlame` that flies 40 blocks; Horizon has no entity type to add,
    /// so the flame is a cone scanned from the player's eye (`gear::in_cone`).
    pub fn on_use_tick(&self, host: HostSide, event: &mut OnUseTickEvent<'_>) {
        if item_of(event.stack) != gear::FLAMETHROWER || event.entity.is_some() {
            return;
        }
        let host = match host {
            HostSide::Server(host) => host,
            HostSide::Client(host) => return Self::flame_here(host, event),
        };
        let Some(player) = host.acting_player() else { return };
        let owed = self.flame_cost.lock().unwrap().get(&player.uuid).copied().unwrap_or(0);
        if fluid_of(event.stack).1 - owed < gear::FLAME_FUEL_PER_TICK {
            return;
        }
        if player.game_mode != 1 {
            *self.flame_cost.lock().unwrap().entry(player.uuid).or_insert(0) += gear::FLAME_FUEL_PER_TICK;
        }
        if event.remaining % gear::FLAME_INTERVAL != 0 {
            return;
        }
        let mode = FlameMode::from_byte(mode_byte(event.stack).unwrap_or(0));
        let from = [player.position[0], player.position[1] + EYE, player.position[2]];
        let dir = gear::look(player.yaw, player.pitch);
        let dimension = host.dimension().to_owned();
        let own = player.entity_id as u32;
        // The old `level_entities` listed the whole level; the cone below keeps only those within
        // `FLAME_RANGE` of the eye (aimed 0.9 above the feet), all inside this box.
        for (id, kind, at) in host.entities_near(from, gear::FLAME_RANGE + 1.0) {
            if id == own || kind == "minecraft:item" || kind == "minecraft:experience_orb" {
                continue;
            }
            // Entity positions are at the feet; aim at the middle of a person.
            let centre = [at[0], at[1] + 0.9, at[2]];
            if !gear::in_cone(from, dir, centre, gear::FLAME_RANGE, gear::FLAME_ANGLE) {
                continue;
            }
            host.hurt_entity(&dimension, id, gear::FLAME_DAMAGE, "minecraft:on_fire", Some(own));
            let mut nbt = Compound::default();
            nbt.insert(key(&nbt, "Fire"), Tag::Short((gear::FLAME_FIRE_SECONDS * 20) as i16));
            host.merge_entity_nbt(&dimension, id, nbt);
        }
        if mode == FlameMode::Inferno {
            Self::ignite(host, &dimension, from, dir);
        }
    }

    /// The flame's particle, drawn by the client of the player who uses the flamethrower.
    // pin-move: fdc87ae drew it from the same hook on the game that ran the world (the host of a
    // single-player or LAN game only, the client of a remote one had no acting player); the server
    // has no particles now, so each client draws it for its own player, with the stack's fuel (the
    // server's unpaid booking is not known here).
    fn flame_here(host: &mut dyn ClientHost, event: &OnUseTickEvent<'_>) {
        if fluid_of(event.stack).1 < gear::FLAME_FUEL_PER_TICK || event.remaining % gear::FLAME_INTERVAL != 0 {
            return;
        }
        let Some(me) = ClientExt::local_player(&*host) else { return };
        let from = [me.x, me.y + EYE, me.z];
        let dir = gear::look(me.yaw, me.pitch);
        host.flame_particle([from[0] + dir[0], from[1] + dir[1] - 0.2, from[2] + dir[2]], false);
    }

    /// Inferno: the first free block along the flame next to a solid one catches fire.
    fn ignite(host: &mut dyn ServerHost, dimension: &str, from: [f64; 3], dir: [f64; 3]) {
        let cell = |t: f64| [0, 1, 2].map(|i| (from[i] + dir[i] * t).floor() as i32);
        let mut before = cell(0.0);
        let mut t = 0.5;
        while t <= 8.0 {
            let at = cell(t);
            if at != before && host.block(at) != "minecraft:air" {
                if host.block(before) == "minecraft:air" {
                    if let Some(state) = host.default_state("minecraft:fire") {
                        host.set_block(dimension, before, state, 3);
                    }
                }
                return;
            }
            before = at;
            t += 0.5;
        }
    }
}

// --- jetpack: the client pushes, the server pays ---------------------------------------------

impl State {
    /// The client's thrust message: one byte, 1 while the jetpack pushes.
    fn from_client(&self, player: u128, data: &[u8]) {
        if data.first() == Some(&1) {
            self.thrust.lock().unwrap().insert(player, Instant::now());
        }
    }

    /// The server's word on the worn jetpack: `[mode, has_fuel]`.
    fn from_server(&self, data: &[u8]) {
        if data.len() < 2 {
            return;
        }
        let mut c = self.client.lock().unwrap();
        c.mode = (data[0] != 255).then(|| JetMode::from_byte(data[0]));
        c.fuel = data[1] != 0;
        c.units = data.get(2).copied().unwrap_or(1).max(1);
        c.at = Some(Instant::now());
    }

    /// Mekanism moves the player on the server; Horizon's server cannot set a player's velocity
    /// (`entity_set_velocity` is refused for players), so the client does it: the velocity is
    /// estimated from the last two positions and `push_player` adds the difference.
    pub fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        let Some(me) = ClientExt::local_player(&*host) else { return };
        let here = [me.x, me.y, me.z];
        let mut c = self.client.lock().unwrap();
        let last = c.last.replace(here);
        let known = c.at.is_some_and(|t| t.elapsed() < Duration::from_secs(3));
        let (Some(mode), true, true, Some(last)) = (c.mode, c.fuel, known, last) else {
            c.thrusting = false;
            return;
        };
        let v = [here[0] - last[0], here[1] - last[1], here[2] - last[2]];
        let ascending = host.is_key_down("key.keyboard.space");
        let descending = host.is_key_down("key.keyboard.left.shift");
        // Standing still on the ground shows as no vertical change: the nearest thing to `onGround`.
        let on_ground = v[1].abs() < 1e-4;
        let active = gear::jet_active(mode, ascending, descending, on_ground);
        if active {
            let up = gear::jet_up(me.yaw, me.pitch);
            let thrust = gear::JET_THRUST * f64::from(c.units.max(1));
            let next = gear::jet_motion_at(thrust, mode, v, up, ascending, descending, on_ground, descending);
            host.push_player([
                (next[0] - v[0]) as f32,
                (next[1] - v[1]) as f32,
                (next[2] - v[2]) as f32,
            ]);
        }
        let due = c.sent.is_none_or(|t| t.elapsed() > Duration::from_millis(100));
        if active && due {
            c.sent = Some(Instant::now());
            drop(c);
            let _ = host.send_payload_to_server(&PayloadId(THRUST_CHANNEL.into()), PayloadBytes(vec![1]));
        } else {
            c.thrusting = active;
        }
    }
}

// --- the two channels -----------------------------------------------------------------------

/// The thrust channel's receiver on the server.
struct ThrustFromClient;

impl IPayloadHandler for ThrustFromClient {
    fn handle(&self, payload: PayloadBytes, context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        // Bad bytes or no player are ignored, as the old receive hook did.
        if let Ok(player) = context.player() {
            crate::NATIVE.worn.from_client(player.uuid(), &payload.0);
        }
        Ok(())
    }
}

/// The state channel's receiver on the client.
struct StateFromServer;

impl IPayloadHandler for StateFromServer {
    fn handle(&self, payload: PayloadBytes, _context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        crate::NATIVE.worn.from_server(&payload.0);
        Ok(())
    }
}

/// Declare the jetpack's channels (the old free-form `net_send_*` channels, same ids).
pub fn register(r: &mut dyn mod_api::Registrar) {
    let mut handlers = r.payload_handlers();
    let mut payloads = handlers.registrar("1");
    payloads.play_to_server(PayloadId(THRUST_CHANNEL.into()), Arc::new(ThrustFromClient));
    payloads.play_to_client(PayloadId(STATE_CHANNEL.into()), Some(Arc::new(StateFromServer)));
}
