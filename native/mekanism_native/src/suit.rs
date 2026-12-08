//! The MekaSuit's worn module effects (W6): what the helmet, body armour, pants and boots do each
//! tick. Numbers are Horizon-free in `module.rs`; `modules.rs` calls `State::tick` from the armour
//! slots' `inventory_tick` and writes the energy and paste change back in one slot write.
//! See docs/sessions/w6-modules-meka.md.
//!
//! Server side, each tick of a worn piece: Vision Enhancement (night vision), Nutritional
//! Injection, Electrolytic Breathing, Inhalation Purification, Solar Recharging (helmet); Charge
//! Distribution, Gravitational Modulating (flight), Dosimeter and Geiger (body); Locomotive Boosting
//! (energy), Geothermal Generator (pants); Magnetic Attraction and the Hydraulic Propulsion jump
//! (energy, boots). The Jetpack Unit is the Jetpack's code in `worn.rs`.
//!
//! Horizon's client owns the player's motion (`entity_set_velocity` refuses players), so the
//! Locomotive Boosting push, the Gravitational Modulating boost and the boosted jump are the
//! client's: `client_tick` reads the worn stacks (equipment and abilities read on both sides) and
//! pushes; the server pays for sprinting itself and is told of jumps and boosts on
//! `mekanism:suit_use`. The boost key is the left Control key (Mekanism's default).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mod_api::{
    ActiveEffect, ClientHost, EffectCategory, EquipmentSlot, IPayloadContext, IPayloadHandler, ItemPlace, ItemStack,
    HostTransaction, PayloadBytes, PayloadHandleError, PayloadId, PlayerRef, ServerHost,
};

use crate::compat::{self, HostExt, ServerExt, ServerPlayer};
use crate::items::{fluid_of, item_of, rewrite_slot, set_fluid, slot_stack};
use crate::module::{self, Container, Modules};
use crate::{gear, generator, modules};

/// Client to server: 1 = the boost key pushed the flight, 2 = a boosted jump.
const USE_CHANNEL: &str = "mekanism:suit_use";
const USE_BOOST: u8 = 1;
const USE_JUMP: u8 = 2;
/// How long a boost message counts, and how often the client repeats it.
const BOOST_LIFE: Duration = Duration::from_millis(300);
const BOOST_RESEND: Duration = Duration::from_millis(100);
/// How long the server's last sight of a powered piece counts (as `modules::SNAP_LIFE`).
const SNAP_LIFE: Duration = Duration::from_millis(1_000);
/// The boost key (`MekanismKeyHandler.boostKey`: left Control).
const BOOST_KEY: &str = "key.keyboard.left.control";
const NIGHT_VISION: &str = "minecraft:night_vision";
/// The player's main inventory slots `inventory_tick` and `ItemPlace` number 0 to 35; the off
/// hand is -106 as `chargepad::player_slots` has it; the chest slot 102.
const OFF_HAND: i32 = -106;
const CHEST_SLOT: i32 = 102;
const EYE: f64 = 1.62;

/// What one piece's tick changes on its own stack: energy (+ gained, - used) and paste.
#[derive(Default)]
pub struct Change {
    pub energy: i32,
    pub paste: i32,
}

/// The piece's energy as the tick spends it. Creative and spectator players use none
/// (`IModule.useAllEnergy` with a player not in playing mode).
struct Budget {
    energy: i32,
    playing: bool,
}

impl Budget {
    fn has(&self, cost: i32) -> bool {
        !self.playing || self.energy >= cost
    }

    fn take(&mut self, cost: i32) -> bool {
        if !self.playing {
            return true;
        }
        if self.energy < cost {
            return false;
        }
        self.energy -= cost;
        true
    }
}

#[derive(Default)]
struct Client {
    /// The local player's entity id, for the jump hook.
    me: Option<u32>,
    jumped: bool,
    boost_sent: Option<Instant>,
}

#[derive(Default)]
pub struct State {
    /// Players the Gravitational Modulating Unit lets fly, and when the powered unit last ticked.
    flight: Mutex<HashMap<u128, Instant>>,
    /// Players the Vision Enhancement Unit gives night vision, and when it last ticked.
    vision: Mutex<HashMap<u128, Instant>>,
    /// When a player's client last said the boost key pushed the flight.
    boost: Mutex<HashMap<u128, Instant>>,
    /// Players whose client made a boosted jump the boots have not paid for yet.
    jumps: Mutex<HashSet<u128>>,
    /// When the Dosimeter or Geiger Unit last showed its reading, per player.
    readout: Mutex<HashMap<u128, Instant>>,
    client: Mutex<Client>,
}

fn playing(p: &ServerPlayer) -> bool {
    matches!(p.game_mode, 0 | 2)
}

fn block_of(v: [f64; 3]) -> [i32; 3] {
    v.map(|c| c.floor() as i32)
}

/// The hydrogen tank of a stack that takes it: a jetpack or flamethrower, or MekaSuit body armour
/// with a Jetpack Unit. `(have, capacity)`; None for anything else or another chemical inside.
fn hydrogen_room(stack: &ItemStack) -> Option<(i32, i32)> {
    let capacity = match modules::tank(stack) {
        Some((gear::HYDROGEN, cap)) => cap,
        Some(_) => return None,
        None if crate::worn::chemical_of(item_of(stack)) == Some(gear::HYDROGEN) => gear::CHEMICAL_CAPACITY,
        None => return None,
    };
    let (fluid, have) = fluid_of(stack);
    if fluid.as_deref().is_some_and(|f| f != gear::HYDROGEN) {
        return None;
    }
    Some((have, capacity))
}

/// Add `n` mB of hydrogen to the stack in `slot` (read fresh), within its tank.
fn add_hydrogen(host: &mut dyn ServerHost, uuid: u128, slot: i32, n: i32) {
    if n <= 0 {
        return;
    }
    rewrite_slot(host, uuid, slot, move |s| {
        if let Some((have, cap)) = hydrogen_room(s) {
            set_fluid(s, Some(gear::HYDROGEN), (have + n).min(cap));
        }
    });
}

impl State {
    /// One tick of a worn piece `c` in `slot` holding `m` and `energy` (what it owes already paid).
    pub fn tick(&self, host: &mut dyn ServerHost, p: &ServerPlayer, c: Container, stack: &ItemStack, m: &Modules, energy: i32) -> Change {
        let mut b = Budget { energy, playing: playing(p) };
        let mut change = Change::default();
        match c {
            Container::Helmet => {
                self.vision(host, p, m, &mut b);
                change.paste -= self.nutrition(host, p, m, stack, &mut b);
                self.breathing(host, p, m, &mut b);
                self.inhalation(host, p, m, &mut b);
                change.energy += self.solar(host, p, m, energy, m.capacity());
            }
            Container::Body => {
                change.energy += self.distribute(host, p, m, &mut b);
                self.gravity(host, p, m, &mut b);
                self.readings(host, p, m);
            }
            Container::Pants => {
                self.sprint(host, p, m, &mut b);
                change.energy += self.geothermal(host, p, m, energy, m.capacity());
            }
            Container::Boots => {
                self.magnet(host, p, m, &mut b);
                self.jump(p, m, &mut b);
            }
            Container::Tool => {}
        }
        change.energy -= energy - b.energy;
        change
    }

    // --- helmet ---------------------------------------------------------------------------------

    /// `ModuleVisionEnhancementUnit`: 500 FE a tick for hidden night vision, refreshed before it
    /// would blink. Only night vision this unit gave (at most 220 ticks long) is taken away.
    fn vision(&self, host: &mut dyn ServerHost, p: &ServerPlayer, m: &Modules, b: &mut Budget) {
        let on = m.enabled("mekanism:vision_enhancement_unit").is_some() && b.take(module::VISION_ENERGY);
        if !on {
            self.vision_off(host, p.uuid);
            return;
        }
        let Some(key) = host.effect_key(NIGHT_VISION) else { return };
        let Some(living) = host.entity(p.entity_id).and_then(|e| host.living(e)) else { return };
        let left = living.effect(&*host, key).map(|e| e.duration);
        if left.is_none_or(|d| d >= 0 && d < module::VISION_REFRESH) {
            let effect = ActiveEffect::new(key, module::VISION_TICKS, 0, true, false, false);
            living.add_effect(host, &effect);
        }
        self.vision.lock().unwrap().insert(p.uuid, Instant::now());
    }

    fn vision_off(&self, host: &mut dyn ServerHost, uuid: u128) {
        if self.vision.lock().unwrap().remove(&uuid).is_none() {
            return;
        }
        let Some(key) = host.effect_key(NIGHT_VISION) else { return };
        let Some(living) = host.player(uuid).and_then(|pl| host.living(pl.entity())) else { return };
        if living.effect(&*host, key).is_some_and(|e| e.duration >= 0 && e.duration <= module::VISION_TICKS) {
            living.remove_effect(host, key);
        }
    }

    /// `ModuleNutritionalInjectionUnit`: paste from the helmet's tank fills the food bar, 50 mB and
    /// 20,000 FE a point, in survival and adventure. Returns the paste used.
    fn nutrition(&self, host: &mut dyn ServerHost, p: &ServerPlayer, m: &Modules, stack: &ItemStack, b: &mut Budget) -> i32 {
        if m.enabled("mekanism:nutritional_injection_unit").is_none() || !b.playing {
            return 0;
        }
        let (fluid, paste) = fluid_of(stack);
        if fluid.as_deref() != Some(gear::NUTRITIONAL_PASTE) {
            return 0;
        }
        let Some((food, saturation, exhaustion)) = host.player_food(p.uuid) else { return 0 };
        let n = module::nutrition(food, paste, b.energy);
        if n == 0 || !b.take(n * module::NUTRITION_ENERGY) {
            return 0;
        }
        let (food, saturation) = module::eat(food, saturation, n, module::PASTE_SATURATION);
        host.set_player_status(p.uuid, None, Some((food, saturation, exhaustion)), None);
        n * module::PASTE_PER_FOOD
    }

    /// `ModuleElectrolyticBreathingUnit`: under water (at eye level) or in rain, splits water for
    /// air and puts the hydrogen into the chest's jetpack and, if set, the held item.
    fn breathing(&self, host: &mut dyn ServerHost, p: &ServerPlayer, m: &Modules, b: &mut Budget) {
        let Some(unit) = m.enabled("mekanism:electrolytic_breathing_unit") else { return };
        let Some(e) = host.entity(p.entity_id) else { return };
        let eye = block_of([p.position[0], p.position[1] + e.eye_height(&*host).unwrap_or(EYE), p.position[2]]);
        let in_water = host.block(eye) == "minecraft:water";
        let in_rain = !in_water && host.level(&p.dimension).and_then(|l| l.is_raining_at(&*host, eye)).unwrap_or(false);
        let rate = module::breathing_rate(unit.count, in_water, in_rain);
        if rate == 0 {
            return;
        }
        let chest = slot_stack(host, p.uuid, CHEST_SLOT).and_then(|s| hydrogen_room(&s)).map_or(0, |(h, c)| c - h);
        let selected = host.player(p.uuid).and_then(|pl| pl.selected_slot(&*host)).map(|s| s as i32);
        let hand = match (unit.get("breathing.held") != 0, selected) {
            (true, Some(slot)) => slot_stack(host, p.uuid, slot).and_then(|s| hydrogen_room(&s)).map_or(0, |(h, c)| c - h),
            _ => 0,
        };
        let air = e.air_supply(&*host).unwrap_or(gear::MAX_AIR);
        let max_air = e.max_air_supply(&*host).unwrap_or(gear::MAX_AIR);
        let energy = if b.playing { b.energy } else { i32::MAX };
        let (oxygen, hydrogen, used) = module::breathe(rate, energy, air, max_air, chest + hand);
        if used == 0 || !b.take(used) {
            return;
        }
        if oxygen > 0 {
            e.set_air_supply(host, air + oxygen);
        }
        let to_chest = hydrogen.min(chest);
        add_hydrogen(host, p.uuid, CHEST_SLOT, to_chest);
        if let Some(slot) = selected {
            add_hydrogen(host, p.uuid, slot, hydrogen - to_chest);
        }
    }

    /// `ModuleInhalationPurificationUnit`: each effect of a chosen kind runs 9 ticks faster for
    /// 40,000 FE a tick. Infinite effects and this suit's own night vision stay. Horizon has no
    /// call to shorten an effect, so it is given again with the shorter duration.
    fn inhalation(&self, host: &mut dyn ServerHost, p: &ServerPlayer, m: &Modules, b: &mut Budget) {
        let Some(unit) = m.enabled("mekanism:inhalation_purification_unit") else { return };
        if !b.has(module::INHALATION_ENERGY) {
            return;
        }
        let Some(living) = host.entity(p.entity_id).and_then(|e| host.living(e)) else { return };
        let night = host.effect_key(NIGHT_VISION);
        let ours = self.vision.lock().unwrap().contains_key(&p.uuid);
        let wanted = |c: Option<EffectCategory>| match c {
            Some(EffectCategory::Beneficial) => unit.get("purification.beneficial") != 0,
            Some(EffectCategory::Neutral) => unit.get("purification.neutral") != 0,
            Some(EffectCategory::Harmful) => unit.get("purification.harmful") != 0,
            _ => false,
        };
        for effect in living.effects(&*host).unwrap_or_default() {
            if effect.duration < 0 || (ours && Some(effect.id) == night) || !wanted(effect.id.category(&*host)) {
                continue;
            }
            if !b.take(module::INHALATION_ENERGY) {
                break;
            }
            living.remove_effect(host, effect.id);
            let left = effect.duration - module::INHALATION_SPEEDUP;
            if left > 0 {
                let mut shorter = effect;
                shorter.duration = left;
                living.add_effect(host, &shorter);
            }
        }
    }

    /// `ModuleSolarRechargingUnit`: charges while the sun is seen from just above the eyes.
    fn solar(&self, host: &mut dyn ServerHost, p: &ServerPlayer, m: &Modules, energy: i32, capacity: i32) -> i32 {
        let Some(unit) = m.enabled("mekanismgenerators:solar_recharging_unit") else { return 0 };
        if energy >= capacity {
            return 0;
        }
        let at = block_of([p.position[0], p.position[1] + EYE + 0.2, p.position[2]]);
        let sky = p.dimension != "minecraft:the_nether" && p.dimension != "minecraft:the_end";
        let (rain, thunder) = host.weather();
        let darkness = generator::sky_darkness(host.day_time(), rain, thunder);
        let sees = generator::sees_sun(sky, darkness, host.light(at).1);
        let peak = generator::peak_multiplier(generator::climate(host.biome(at).as_deref()));
        module::solar_charge(unit.count, sees, (1.0 - darkness).max(0.0), peak)
    }

    // --- body armour ----------------------------------------------------------------------------

    /// `ModuleChargeDistributionUnit`: up to 10,000 FE a tick into the held items and then the main
    /// inventory, and the worn MekaSuit pieces' energy evened out. Returns this piece's change.
    fn distribute(&self, host: &mut dyn ServerHost, p: &ServerPlayer, m: &Modules, b: &mut Budget) -> i32 {
        let Some(unit) = m.enabled("mekanism:charge_distribution_unit") else { return 0 };
        let mut change = 0;
        if unit.get("charge_inventory") != 0 {
            let mut budget = b.energy.min(module::INVENTORY_CHARGE_RATE).max(0) as u32;
            let selected = host.player(p.uuid).and_then(|pl| pl.selected_slot(&*host)).map_or(0, |s| s as i32);
            let slots = [selected, OFF_HAND].into_iter().chain((0..36).filter(move |&s| s != selected));
            for slot in slots {
                if budget == 0 {
                    break;
                }
                let place = ItemPlace::PlayerSlot { player: p.uuid, slot };
                let Some(cap) = place.capability(host, &mod_api::ITEM_ENERGY) else { continue };
                let went = host.transaction(|h, tx| Ok::<u32, ()>(cap.insert(h, tx, budget))).unwrap_or(0);
                budget -= went.min(budget);
                b.energy -= went as i32;
            }
        }
        if unit.get("charge_suit") != 0 {
            // Every worn piece, read fresh; this one with what it has after the charging above.
            let mut pieces = Vec::new();
            for slot in 100..=103 {
                let Some(s) = slot_stack(host, p.uuid, slot) else { continue };
                if !matches!(modules::container_of(&s), Some(c) if c != Container::Tool) {
                    continue;
                }
                let data = compat::custom_data(&s).unwrap_or_default();
                let mine = slot == CHEST_SLOT;
                let have = if mine { b.energy } else { modules::energy_of(&s) };
                pieces.push((slot, have, modules::read_data(&data).capacity()));
            }
            if pieces.len() > 1 {
                let even = module::distribute(&pieces.iter().map(|&(_, e, c)| (e, c)).collect::<Vec<_>>());
                for (&(slot, have, _), want) in pieces.iter().zip(even) {
                    let d = want - have;
                    if d == 0 {
                        continue;
                    }
                    if slot == CHEST_SLOT {
                        change += d;
                    } else {
                        modules::add_energy(host, p.uuid, slot, d);
                    }
                }
            }
        }
        change
    }

    /// `ModuleGravitationalModulatingUnit`: creative-style flight while the unit holds 1,000 FE,
    /// 1,000 FE a tick while flying in survival; the client's boost costs 4 times that.
    fn gravity(&self, host: &mut dyn ServerHost, p: &ServerPlayer, m: &Modules, b: &mut Budget) {
        if !playing(p) {
            return;
        }
        let Some(unit) = m.enabled("mekanism:gravitational_modulating_unit") else {
            self.flight_off(host, p.uuid);
            return;
        };
        let Some(player) = host.player(p.uuid) else { return };
        let Some(abilities) = player.abilities(&*host) else { return };
        if !b.has(module::GRAVITY_ENERGY) {
            self.flight_off(host, p.uuid);
            return;
        }
        if !abilities.may_fly {
            let mut a = abilities;
            a.may_fly = true;
            player.set_abilities(host, a);
        }
        self.flight.lock().unwrap().insert(p.uuid, Instant::now());
        if abilities.flying {
            b.take(module::GRAVITY_ENERGY);
            let boosting = self.boost.lock().unwrap().get(&p.uuid).is_some_and(|t| t.elapsed() < BOOST_LIFE);
            if boosting && module::sprint_boost(unit.get("speed_boost")) > 0.0 {
                b.take((module::GRAVITY_BOOST_MULTIPLIER - 1) * module::GRAVITY_ENERGY);
            }
        }
    }

    /// Take back the flight this mod gave (survival and adventure only).
    fn flight_off(&self, host: &mut dyn ServerHost, uuid: u128) {
        self.flight.lock().unwrap().remove(&uuid);
        let Some(player) = host.player(uuid) else { return };
        let mode = player.game_mode(&*host).map(|g| g as i32);
        if !matches!(mode, Some(0 | 2)) {
            return;
        }
        if let Some(mut a) = player.abilities(&*host).filter(|a| a.may_fly || a.flying) {
            a.may_fly = false;
            a.flying = false;
            player.set_abilities(host, a);
        }
    }

    /// The Dosimeter and Geiger Units' HUD readings, once a second on the action bar (upstream: a
    /// HUD element).
    fn readings(&self, host: &mut dyn ServerHost, p: &ServerPlayer, m: &Modules) {
        let dose = m.enabled("mekanism:dosimeter_unit").is_some();
        let geiger = m.enabled("mekanism:geiger_unit").is_some();
        if !dose && !geiger {
            return;
        }
        {
            let mut shown = self.readout.lock().unwrap();
            if shown.get(&p.uuid).is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
                return;
            }
            shown.insert(p.uuid, Instant::now());
        }
        if let Some(line) = crate::radiations::suit_readout(host, p, dose, geiger) {
            host.action_bar(p.uuid, line);
        }
    }

    // --- pants ----------------------------------------------------------------------------------

    /// `ModuleLocomotiveBoostingUnit`: sprinting (not gliding) costs `100 * boost / 0.1` FE a tick;
    /// the push is the client's (`client_tick`).
    fn sprint(&self, host: &mut dyn ServerHost, p: &ServerPlayer, m: &Modules, b: &mut Budget) {
        let Some(unit) = m.enabled("mekanism:locomotive_boosting_unit") else { return };
        let boost = module::sprint_boost(unit.get("sprint_boost"));
        if boost <= 0.0 {
            return;
        }
        let Some(e) = host.entity(p.entity_id) else { return };
        let gliding = host.living(e).and_then(|l| l.is_gliding(&*host)).unwrap_or(false);
        if e.is_sprinting(&*host).unwrap_or(false) && !gliding {
            b.take(module::sprint_cost(boost));
        }
    }

    /// `ModuleGeothermalGeneratorUnit`: lava over the legs charges it, as does burning. Horizon tells
    /// whether the player is in lava, not how deep: in lava counts as over the whole legs.
    fn geothermal(&self, host: &mut dyn ServerHost, p: &ServerPlayer, m: &Modules, energy: i32, capacity: i32) -> i32 {
        let Some(unit) = m.enabled("mekanismgenerators:geothermal_generator_unit") else { return 0 };
        if energy >= capacity {
            return 0;
        }
        let Some(e) = host.entity(p.entity_id) else { return 0 };
        let leg = if host.sneaking() { 0.6 } else { 0.7 };
        let lava = if e.is_in_lava(&*host).unwrap_or(false) { leg } else { 0.0 };
        module::geothermal_charge(unit.count, lava, leg, e.is_on_fire(&*host).unwrap_or(false))
    }

    // --- boots ----------------------------------------------------------------------------------

    /// `ModuleMagneticAttractionUnit`: items without a pick-up delay within `4 + range` of the
    /// player's box fly to them, `ceil(250 * range)` FE each.
    fn magnet(&self, host: &mut dyn ServerHost, p: &ServerPlayer, m: &Modules, b: &mut Budget) {
        let Some(unit) = m.enabled("mekanism:magnetic_attraction_unit") else { return };
        let range = module::magnet_range(unit.get("range"));
        if range <= 0.0 {
            return;
        }
        let cost = module::magnet_cost(range);
        if !b.has(cost) {
            return;
        }
        let Some(level) = host.level(&p.dimension) else { return };
        let size = f64::from(4.0 + range);
        let at = p.position;
        let min = [at[0] - 0.3 - size, at[1] - size, at[2] - 0.3 - size];
        let max = [at[0] + 0.3 + size, at[1] + 1.8 + size, at[2] + 0.3 + size];
        let motion = host.entity(p.entity_id).and_then(|e| e.velocity(&*host)).unwrap_or([0.0; 3]);
        for found in level.entities_in(&*host, min, max).unwrap_or_default() {
            let Some(item) = host.item_entity(found) else { continue };
            if item.pickup_delay(&*host).is_some_and(|d| d > 0) {
                continue;
            }
            let Some(pos) = found.position(&*host) else { continue };
            if (0..3).map(|i| (pos[i] - at[i]).powi(2)).sum::<f64>() <= 1e-6 {
                continue;
            }
            if !b.take(cost) {
                break;
            }
            let _ = found.set_velocity(host, module::magnet_pull(at, motion, pos));
        }
    }

    /// The boosted jump the client made (`CommonPlayerTickHandler.onLivingJump`):
    /// `ceil(1000 * boost / 0.1)` FE from the boots.
    fn jump(&self, p: &ServerPlayer, m: &Modules, b: &mut Budget) {
        if !self.jumps.lock().unwrap().remove(&p.uuid) {
            return;
        }
        if let Some(unit) = m.enabled("mekanism:hydraulic_propulsion_unit") {
            let cost = module::jump_cost(module::jump_boost(unit.get("jump_boost")));
            if !b.take(cost) {
                b.energy = 0;
            }
        }
    }

    // --- after the player's tick: what was taken off ----------------------------------------------

    /// Once a player tick (server): flight and night vision of a suit taken off end. A survival
    /// player who may fly without a powered unit loses the flight: the grant is saved with the
    /// player, while this mod's list of grants is not (see the session doc).
    pub fn player_tick(&self, host: &mut dyn ServerHost, player: PlayerRef) {
        let uuid = player.uuid();
        let stale = |map: &Mutex<HashMap<u128, Instant>>| map.lock().unwrap().get(&uuid).is_none_or(|t| t.elapsed() > SNAP_LIFE);
        if stale(&self.flight) {
            let survival = matches!(player.game_mode(&*host).map(|g| g as i32), Some(0 | 2));
            if survival && player.abilities(&*host).is_some_and(|a| a.may_fly) {
                self.flight_off(host, uuid);
            }
        }
        if stale(&self.vision) {
            self.vision_off(host, uuid);
        }
    }

    // --- client: the pushes -----------------------------------------------------------------------

    /// The jump hook (both sides, hostless): note the local player's jump for `client_tick`.
    pub fn living_jump(&self, entity: u32) {
        let mut c = self.client.lock().unwrap();
        if c.me == Some(entity) {
            c.jumped = true;
        }
    }

    /// Each client tick: Locomotive Boosting while sprinting, the Gravitational Modulating boost
    /// while flying with the boost key, the Hydraulic Propulsion jump with the boost key. Each only
    /// when the worn piece holds the energy for it.
    pub fn client_tick(&self, host: &mut dyn ClientHost) {
        let Some(me) = host.local_player() else { return };
        let e = me.entity();
        let Some(living) = host.living(e) else { return };
        let worn = |host: &dyn ClientHost, slot: EquipmentSlot| -> Option<(Modules, i32)> {
            let s = living.equipment(host, slot)?;
            modules::container_of(&s)?;
            Some((modules::modules_of(&s), modules::energy_of(&s)))
        };
        let jumped = {
            let mut c = self.client.lock().unwrap();
            c.me = Some(e.id());
            std::mem::take(&mut c.jumped)
        };
        let yaw = e.rotation(&*host).map_or(0.0, |r| r[0]);
        let boost_key = host.is_key_down(BOOST_KEY);
        let on_ground = e.on_ground(&*host).unwrap_or(true);
        let in_water = e.is_in_water(&*host).unwrap_or(false);
        let sprinting = e.is_sprinting(&*host).unwrap_or(false);
        let gliding = living.is_gliding(&*host).unwrap_or(false);
        let abilities = me.abilities(&*host);
        let flying = abilities.is_some_and(|a| a.flying);
        let creative = abilities.is_some_and(|a| a.instabuild);
        let afford = |energy: i32, cost: i32| creative || energy >= cost;
        let mut push = [0.0f64; 3];
        // Locomotive Boosting.
        let mut sprint_boosting = false;
        if let Some((m, energy)) = worn(&*host, EquipmentSlot::Legs) {
            if let Some(unit) = m.enabled("mekanism:locomotive_boosting_unit") {
                let boost = module::sprint_boost(unit.get("sprint_boost"));
                if boost > 0.0 && sprinting && !gliding && afford(energy, module::sprint_cost(boost)) {
                    sprint_boosting = true;
                    let f = module::forward(module::sprint_push(boost, on_ground, in_water), yaw);
                    (0..3).for_each(|i| push[i] += f[i]);
                }
            }
        }
        // Gravitational Modulating boost.
        let mut boosted = false;
        if let Some((m, energy)) = worn(&*host, EquipmentSlot::Chest) {
            if let Some(unit) = m.enabled("mekanism:gravitational_modulating_unit") {
                let boost = module::sprint_boost(unit.get("speed_boost"));
                let cost = module::GRAVITY_BOOST_MULTIPLIER * module::GRAVITY_ENERGY;
                if boost > 0.0 && flying && boost_key && afford(energy, cost) {
                    boosted = true;
                    let f = module::forward(boost, yaw);
                    (0..3).for_each(|i| push[i] += f[i]);
                }
            }
        }
        // Hydraulic Propulsion jump.
        let mut jump = false;
        if jumped && boost_key {
            if let Some((m, energy)) = worn(&*host, EquipmentSlot::Feet) {
                if let Some(unit) = m.enabled("mekanism:hydraulic_propulsion_unit") {
                    let boost = module::jump_boost(unit.get("jump_boost"));
                    if boost > 0.0 && afford(energy, module::jump_cost(boost)) {
                        jump = true;
                        push[1] += f64::from(module::jump_push(boost, sprint_boosting));
                    }
                }
            }
        }
        if push != [0.0; 3] {
            host.push_player(push.map(|v| v as f32));
        }
        if jump {
            let _ = host.send_payload_to_server(&PayloadId(USE_CHANNEL.into()), PayloadBytes(vec![USE_JUMP]));
        }
        if boosted {
            let mut c = self.client.lock().unwrap();
            if c.boost_sent.is_none_or(|t| t.elapsed() > BOOST_RESEND) {
                c.boost_sent = Some(Instant::now());
                drop(c);
                let _ = host.send_payload_to_server(&PayloadId(USE_CHANNEL.into()), PayloadBytes(vec![USE_BOOST]));
            }
        }
    }

    fn from_client(&self, player: u128, data: &[u8]) {
        match data.first() {
            Some(&USE_BOOST) => {
                self.boost.lock().unwrap().insert(player, Instant::now());
            }
            Some(&USE_JUMP) => {
                self.jumps.lock().unwrap().insert(player);
            }
            _ => {}
        }
    }
}

struct UseFromClient;

impl IPayloadHandler for UseFromClient {
    fn handle(&self, payload: PayloadBytes, context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        if let Ok(player) = context.player() {
            crate::NATIVE.suit.from_client(player.uuid(), &payload.0);
        }
        Ok(())
    }
}

/// Declare the suit's client-to-server channel.
pub fn register(r: &mut dyn mod_api::Registrar) {
    let mut handlers = r.payload_handlers();
    let mut payloads = handlers.registrar("1");
    payloads.play_to_server(PayloadId(USE_CHANNEL.into()), Arc::new(UseFromClient));
}
