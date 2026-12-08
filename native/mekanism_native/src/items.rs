//! The hand-held gear (M11): Dictionary, Canteen, Gauge Dropper and Atomic Disassembler.
//! Rules and numbers are in `gear.rs`; this wires them to Horizon's item hooks, which
//! `lib.rs` forwards here (see docs/ITEM_HOOKS.md for which hooks exist and which do not).
//!
//! Item state lives in the stack's `minecraft:custom_data`, in the keys the tank items
//! already use (`mekanism_fluid`, `mekanism_amount`), plus `mekanism_mode`; the energy is
//! Horizon's own `horizon_energy` (`item_energy_buffer`).
//!
//! Hooks: `right_click_block` (a block under the cursor, also machines and tanks that open a
//! menu), `use_item` (in the air), `use_duration`/`use_animation`/`living_entity_use_item_start`/
//! `living_entity_use_item_finish` (drinking), `living_incoming_damage_v2` (weapon bonus),
//! `destroy_block` (vein mining), `inventory_tick` (which slot is the main hand),
//! `item_bar` and `tooltip`.
//!
//! A hook that changes the stack in hand does it through `set_inventory_slot`: the hooks
//! give the stack by reference, and `carried_stack` works only inside `inventory_tick`.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{
    BreakBlockEvent, CanEatEvent, ClientHost, Compound, Direction, Flow, Host, HostSide, HostTransaction,
    InventoryTickEvent, ItemBarEvent, ItemPlace, ItemStack, LevelRandomHost, LivingEntityUseItemFinishEvent,
    LivingEntityUseItemStartEvent, LivingIncomingDamageEvent, OnEquipEvent, ServerHost, Tag, Text, UseAnimation,
    UseAnimationEvent, UseDurationEvent,
};

use super::compat::{self, HostExt, ServerExt};
use super::gear::{self, Mode};
use super::{chemicals, dictionary_tags, key, read_energy, ITEM_ENERGY};

const ITEM_FLUID: &str = "mekanism_fluid";
const ITEM_AMOUNT: &str = "mekanism_amount";
const ITEM_MODE: &str = "mekanism_mode";
/// The tag of blocks the vein mode breaks together (`mekanism:atomic_disassembler_ore`).
const VEIN_TAG: &str = "mekanism:atomic_disassembler_ore";
/// Item bar colours (`rgb`).
const ENERGY_COLOR: u32 = 0x2ED8FF;
/// How long after a block click the `use_item` of the same click is ignored.
const CLICK_SPAN: Duration = Duration::from_millis(250);
const PASTE_COLOR: u32 = 0xEB6CA3;
const FLUID_COLOR: u32 = 0x3F76E4;

#[derive(Default)]
pub struct State {
    /// When a gear item last took a right click on a block: the same click then reaches `use_item`,
    /// which must not act on it again.
    clicked: Mutex<HashMap<u128, Instant>>,
    /// Food points a drink gave, added to the player at their next `inventory_tick`.
    fed: Mutex<HashMap<u128, i32>>,
    /// Changes of the main-hand stack waiting for the next `inventory_tick`.
    pending: Mutex<HashMap<u128, Vec<Edit>>>,
    /// The item each player holds in the off hand, from `on_equip`: the host has no inventory read
    /// for the off hand. Empty until the player changes it, so a login with the item is not seen.
    off_hand: Mutex<HashMap<u128, String>>,
    /// Set while a vein breaks, so its own `destroy_block` calls do not start another vein.
    veining: AtomicBool,
    /// Disassembler hits whose weapon bonus is still to be paid, by the attacker's entity id:
    /// `living_incoming_damage` has no host, so `server_tick` queues their energy drain.
    hits: Mutex<Vec<i32>>,
}

/// The disassembler's energy buffer, for `item_energy_buffer`.
pub fn energy_buffer(item: &str) -> Option<(i32, i32)> {
    match item {
        gear::DISASSEMBLER => Some((gear::DISASSEMBLER_CAPACITY, gear::DISASSEMBLER_RATE)),
        gear::ELECTRIC_BOW => Some((gear::BOW_CAPACITY, gear::BOW_RATE)),
        gear::FREE_RUNNERS | gear::FREE_RUNNERS_ARMORED => Some((gear::RUNNERS_CAPACITY, gear::RUNNERS_RATE)),
        _ => None,
    }
}

/// The id of a stack's item, also where a hook gives no host.
pub(super) fn item_of(stack: &ItemStack) -> &'static str {
    compat::item_id_hostless(stack).unwrap_or("")
}

/// Change the stack in `slot` (`inventory_tick` numbering) of player `uuid` in place. Every change
/// here is one of `custom_data`, so item and count stay; unlike `set_carried`, a worn piece is not
/// equipped again (no equip sound or attribute update each tick).
pub(super) fn rewrite_slot(host: &mut dyn ServerHost, uuid: u128, slot: i32, change: impl FnOnce(&mut ItemStack)) -> bool {
    let place = ItemPlace::PlayerSlot { player: uuid, slot };
    let mut change = Some(change);
    host.transaction(|h, tx| Ok::<bool, ()>(change.take().is_some_and(|c| place.edit(h, tx, c))))
        .unwrap_or(false)
}

/// A copy of the stack in `slot` (`inventory_tick` numbering) of player `uuid`.
pub(super) fn slot_stack(host: &mut dyn ServerHost, uuid: u128, slot: i32) -> Option<ItemStack> {
    ItemPlace::PlayerSlot { player: uuid, slot }.stack(host)
}

pub(super) fn fluid_of(stack: &ItemStack) -> (Option<String>, i32) {
    let Some(data) = compat::custom_data(stack) else { return (None, 0) };
    let amount = read_energy(&data, ITEM_AMOUNT);
    let fluid = match data.get(&key(&data, ITEM_FLUID)) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    };
    if amount <= 0 { (None, 0) } else { (fluid, amount) }
}

pub(super) fn energy_of(stack: &ItemStack) -> i32 {
    compat::custom_data(stack).map_or(0, |d| read_energy(&d, ITEM_ENERGY)).max(0)
}

fn mode_of(stack: &ItemStack) -> Mode {
    let byte = compat::custom_data(stack).and_then(|d| match d.get(&key(&d, ITEM_MODE)) {
        Some(Tag::Byte(b)) => Some(*b as u8),
        _ => None,
    });
    Mode::from_byte(byte.unwrap_or(0))
}

/// SNBT of the tags the gear keeps in `custom_data`; any other kind is left out.
fn snbt(tag: &Tag) -> Option<String> {
    Some(match tag {
        Tag::Byte(n) => format!("{n}b"),
        Tag::Int(n) => n.to_string(),
        Tag::Long(n) => format!("{n}L"),
        Tag::String(s) => format!("{:?}", s.to_string_lossy()),
        Tag::ByteArray(bytes) => {
            format!("[B;{}]", bytes.iter().map(|b| format!("{}b", *b as i8)).collect::<Vec<_>>().join(","))
        }
        Tag::Compound(c) => {
            let entries: Vec<_> = c
                .iter()
                .filter_map(|(k, v)| Some(format!("{:?}:{}", k.to_string_lossy(), snbt(v)?)))
                .collect();
            format!("{{{}}}", entries.join(","))
        }
        _ => return None,
    })
}

/// Change the stack's custom data in place: its other components (enchantments) stay.
pub(super) fn edit_data(stack: &mut ItemStack, change: impl FnOnce(&mut Compound)) {
    let mut data = compat::custom_data(stack).unwrap_or_default();
    change(&mut data);
    compat::set_custom_data(stack, data);
}

pub(super) fn set_fluid(stack: &mut ItemStack, fluid: Option<&str>, amount: i32) {
    edit_data(stack, |d| match fluid.filter(|_| amount > 0) {
        Some(f) => {
            d.insert(key(d, ITEM_FLUID), Tag::String(f.into()));
            d.insert(key(d, ITEM_AMOUNT), Tag::Int(amount));
        }
        None => {
            d.remove(&key(d, ITEM_FLUID));
            d.remove(&key(d, ITEM_AMOUNT));
        }
    });
}

pub(super) fn set_energy(stack: &mut ItemStack, energy: i32) {
    let capacity = energy_buffer(item_of(stack)).map_or(gear::DISASSEMBLER_CAPACITY, |b| b.0);
    edit_data(stack, |d| {
        d.insert(key(d, ITEM_ENERGY), Tag::Int(energy.clamp(0, capacity)));
    });
}

pub(super) fn fluid_line(fluid: Option<&str>, amount: i32, capacity: i32) -> String {
    match fluid {
        Some(f) if amount > 0 => format!("{}: {amount} / {capacity} mB", chemicals::name(f)),
        _ => format!("Empty: 0 / {capacity} mB"),
    }
}

/// The `Direction` of a face normal; up for a normal that is none of the six.
pub(super) fn dir_of(face: [i32; 3]) -> Direction {
    let index = super::cube::OFFSETS.iter().position(|o| *o == face).unwrap_or(1);
    Direction::ALL[index]
}

pub(super) type Edit = Box<dyn FnOnce(&mut ItemStack) + Send>;

impl State {
    /// Queue a change of the main-hand stack. The use hooks run with the player's state swapped in,
    /// where the inventory cannot be written, so `inventory_tick` applies it a moment later.
    // TODO(pin-move): `ItemPlace::PlayerHand { .. }.edit` may change the held stack inside a use hook
    // now (not checked in game); then this queue through `inventory_tick` is not needed. Checked in
    // Horizon `8a268c6` (w4-bow-tnt-hooks): `use_item` writes no stale hand back, but `edit_held` is
    // also reached from `right_click_block`, `living_entity_use_item_finish` and `break_block`
    // (not checked), and an off-hand use would write the main hand at once, where the queue only
    // touches it while it holds an item of this package. Needs the used hand and those paths first.
    pub(super) fn edit_held(&self, host: &mut dyn ServerHost, change: impl FnOnce(&mut ItemStack) + Send + 'static) -> bool {
        let Some(player) = host.acting_player() else { return false };
        self.queue(player.uuid, Box::new(change));
        true
    }

    fn queue(&self, uuid: u128, change: Edit) {
        self.pending.lock().unwrap().entry(uuid).or_default().push(change);
    }

    /// Apply the queued changes to the main-hand stack, which `carried_stack` reaches only here.
    pub fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        if !event.selected {
            return;
        }
        let Some(player) = host.acting_player() else { return };
        if let Some(gain) = self.fed.lock().unwrap().remove(&player.uuid) {
            if let Some((food, saturation, exhaustion)) = host.player_food(player.uuid) {
                host.set_player_status(player.uuid, None, Some(((food + gain).min(gear::MAX_FOOD), saturation, exhaustion)), None);
            }
        }
        let edits = self.pending.lock().unwrap().remove(&player.uuid).unwrap_or_default();
        if edits.is_empty() {
            return;
        }
        rewrite_slot(host, player.uuid, event.slot, |stack| {
            for edit in edits {
                edit(stack);
            }
        });
    }

    /// The weapon bonuses booked by `damage` are paid from the attacker's main hand, at its next
    /// `inventory_tick`, as before.
    pub fn server_tick(&self, host: &mut dyn ServerHost) {
        let hits = std::mem::take(&mut *self.hits.lock().unwrap());
        if hits.is_empty() {
            return;
        }
        let players = host.server_players();
        for attacker in hits {
            let Some(player) = players.iter().find(|p| p.entity_id as i32 == attacker) else { continue };
            self.queue(player.uuid, Box::new(|s| set_energy(s, energy_of(s) - gear::WEAPON_COST)));
        }
    }

    /// Remember what the off hand holds.
    pub fn on_equip(&self, host: &mut dyn ServerHost, event: &mut OnEquipEvent<'_>) {
        if event.slot != "offhand" {
            return;
        }
        if let Some(player) = host.acting_player() {
            let new = event.new.map(|stack| compat::item_id(&*host, stack));
            let mut held = self.off_hand.lock().unwrap();
            match new {
                Some(item) => held.insert(player.uuid, item),
                None => held.remove(&player.uuid),
            };
        }
    }

    /// Whether the player's last right click was on a block a moment ago: the in-air use the
    /// client sends after it is not one of its own (`use_item` drops it).
    pub(super) fn clicked_block(&self, uuid: u128) -> bool {
        self.clicked.lock().unwrap().get(&uuid).is_some_and(|t| t.elapsed() < CLICK_SPAN)
    }

    /// A right click on a block, before the block's own use. Returns whether it was used.
    pub fn right_click_block(&self, host: &mut dyn ServerHost, pos: [i32; 3], face: [i32; 3]) -> Flow {
        let Some(player) = host.acting_player() else { return Flow::Continue };
        let Some(held) = host.held_stack(player.uuid) else { return Flow::Continue };
        let item = compat::item_id(&*host, &held);
        if matches!(item.as_str(), gear::DICTIONARY | gear::GAUGE_DROPPER | gear::CANTEEN | super::module::MEKA_TOOL)
            || super::worn::chemical_of(&item).is_some()
            || super::modules::tank(&held).is_some()
        {
            self.clicked.lock().unwrap().insert(player.uuid, Instant::now());
        }
        match item.as_str() {
            gear::DICTIONARY => {
                let block = host.block(pos);
                self.dictionary(host, player.uuid, &block, true);
                Flow::Cancel
            }
            gear::GAUGE_DROPPER => {
                let sneaking = host.sneaking();
                self.dropper(host, &held, pos, face, sneaking)
            }
            gear::CANTEEN => self.canteen_fill(host, &held, pos, face),
            // The Meka-Tool's Farming Unit (W6, `modules.rs`).
            super::module::MEKA_TOOL => super::modules::use_on_block(host, &held, pos, face),
            // The MekaSuit's module tanks (W6): hydrogen for the Jetpack Unit, paste for the
            // Nutritional Injection Unit, drawn the same way.
            _ if super::modules::tank(&held).is_some() => match super::modules::tank(&held) {
                Some((chemical, capacity)) => self.chemical_fill(host, &held, chemical, capacity, pos, face),
                None => Flow::Continue,
            },
            // A Hohlraum fills with D-T fuel from a tank holding it (upstream: in a chemical tank's slot).
            super::fusion::HOHLRAUM => {
                self.chemical_fill(host, &held, super::fusion::FUEL, super::fusion::HOHLRAUM_CAPACITY as i32, pos, face)
            }
            item => match super::worn::chemical_of(item) {
                Some(chemical) => self.chemical_fill(host, &held, chemical, gear::CHEMICAL_CAPACITY, pos, face),
                None => Flow::Continue,
            },
        }
    }

    /// An item used in the air: the Dictionary reads the off hand, a sneaking Gauge Dropper
    /// empties itself and a sneaking Disassembler changes its mode.
    pub fn use_item(&self, host: &mut dyn ServerHost, stack: &ItemStack) -> Flow {
        let Some(player) = host.acting_player() else { return Flow::Continue };
        let on_block = self.clicked.lock().unwrap().remove(&player.uuid).is_some_and(|t| t.elapsed() < CLICK_SPAN);
        if on_block {
            return Flow::Cancel;
        }
        match compat::item_id(&*host, stack).as_str() {
            gear::DICTIONARY => {
                let off = self.off_hand.lock().unwrap().get(&player.uuid).cloned();
                match off {
                    Some(item) => self.dictionary(host, player.uuid, &item, false),
                    None => {
                        host.tell(player.uuid, Text::literal("Dictionary: use on a block, or hold an item in the off hand."));
                    }
                }
                Flow::Cancel
            }
            // `ItemCraftingFormula.use`: sneaking clears the formula.
            super::assemblicator::FORMULA_ITEM if host.sneaking() => {
                self.edit_held(host, super::assemblicators::clear_formula);
                Flow::Cancel
            }
            gear::GAUGE_DROPPER if host.sneaking() => {
                self.edit_held(host, |s| set_fluid(s, None, 0));
                host.action_bar(player.uuid, Text::literal("Gauge Dropper emptied"));
                Flow::Cancel
            }
            gear::DISASSEMBLER if host.sneaking() => {
                let mode = mode_of(stack).next();
                self.edit_held(host, move |s| {
                    edit_data(s, |d| {
                        d.insert(key(d, ITEM_MODE), Tag::Byte(mode.byte() as i8));
                    })
                });
                host.action_bar(player.uuid, Text::literal(format!("Disassembler mode: {}", mode.name())));
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    /// Tags of the block at `pos` (`at_block`) or of the item `id`, as chat lines.
    fn dictionary(&self, host: &mut dyn ServerHost, uuid: u128, id: &str, at_block: bool) {
        let mut lines = vec![format!("Tags of {id}:")];
        if at_block {
            let tags: Vec<_> = dictionary_tags::BLOCK_TAGS
                .iter()
                .filter(|t| host.block_name_in_tag(id, t).unwrap_or(false))
                .collect();
            lines.push(format!("Block tags ({}):", tags.len()));
            lines.extend(tags.iter().map(|t| format!("  #{t}")));
        }
        let stack = host.item_from_snbt(&format!("{{id:\"{id}\",count:1}}"));
        let item_tags: Vec<_> = stack.as_ref().map_or_else(Vec::new, |s| {
            dictionary_tags::ITEM_TAGS.iter().filter(|t| host.server_item_in_tag(s, t).unwrap_or(false)).collect()
        });
        lines.push(format!("Item tags ({}):", item_tags.len()));
        lines.extend(item_tags.iter().map(|t| format!("  #{t}")));
        for line in lines {
            host.tell(uuid, Text::literal(line));
        }
    }

    /// Gauge Dropper on a block with fluid tanks: draw from the first tank that has any, or,
    /// sneaking, put the dropper's content into the first tank that takes it.
    fn dropper(&self, host: &mut dyn ServerHost, held: &ItemStack, pos: [i32; 3], face: [i32; 3], sneaking: bool) -> Flow {
        let face = dir_of(face);
        let dimension = host.dimension().to_owned();
        let Some(tanks) = host.fluid_tanks(&dimension, pos, face) else { return Flow::Continue };
        let have = fluid_of(held);
        let moved = if sneaking {
            let Some(fluid) = have.0.clone() else { return Flow::Cancel };
            let room = tanks
                .iter()
                .find(|t| t.fluid.as_deref().map_or(true, |f| f == fluid))
                .map_or(0, |t| t.capacity - t.amount);
            let step = gear::put(&have, room);
            if step <= 0 {
                return Flow::Cancel;
            }
            // `fluid_insert` returns what did not fit; the tank's accept hook may refuse a kind.
            let left = host.fluid_insert(pos, face, &fluid, step);
            Some((fluid, -(step - left)))
        } else {
            let Some(from) = tanks.iter().find_map(|t| Some((t.fluid.clone()?, t.amount))) else {
                return Flow::Cancel;
            };
            gear::draw(&have, &from).and_then(|(fluid, step)| {
                let (got, n) = host.fluid_extract(&dimension, pos, face, step)?;
                (got == fluid && n > 0).then_some((fluid, n))
            })
        };
        if let Some((fluid, delta)) = moved.filter(|(_, d)| *d != 0) {
            let now = (have.1 + delta).clamp(0, gear::DROPPER_CAPACITY);
            self.edit_held(host, move |s| set_fluid(s, Some(&fluid), now));
        }
        Flow::Cancel
    }

    /// A canteen on a tank holding nutritional paste draws a bucket of it: Mekanism fills it in the
    /// Nutritional Liquifier, which does not exist here yet.
    fn canteen_fill(&self, host: &mut dyn ServerHost, held: &ItemStack, pos: [i32; 3], face: [i32; 3]) -> Flow {
        let face = dir_of(face);
        let dimension = host.dimension().to_owned();
        let Some(tanks) = host.fluid_tanks(&dimension, pos, face) else { return Flow::Continue };
        if !tanks.iter().any(|t| t.fluid.as_deref() == Some(gear::NUTRITIONAL_PASTE) && t.amount > 0) {
            return Flow::Continue;
        }
        let have = fluid_of(held).1;
        let step = 1_000.min(gear::CANTEEN_CAPACITY - have);
        if step > 0 {
            if let Some((fluid, n)) = host.fluid_extract(&dimension, pos, face, step) {
                if fluid == gear::NUTRITIONAL_PASTE && n > 0 {
                    self.edit_held(host, move |s| set_fluid(s, Some(gear::NUTRITIONAL_PASTE), have + n));
                }
            }
        }
        Flow::Cancel
    }

    /// A jetpack, scuba tank or flamethrower on a tank holding its chemical draws a bucket of it
    /// per click (Mekanism fills them from a Chemical Tank's item slot or a Rotary Condensentrator).
    fn chemical_fill(&self, host: &mut dyn ServerHost, held: &ItemStack, chemical: &'static str, capacity: i32, pos: [i32; 3], face: [i32; 3]) -> Flow {
        let face = dir_of(face);
        let dimension = host.dimension().to_owned();
        let Some(tanks) = host.fluid_tanks(&dimension, pos, face) else { return Flow::Continue };
        if !tanks.iter().any(|t| t.fluid.as_deref() == Some(chemical) && t.amount > 0) {
            return Flow::Continue;
        }
        let have = fluid_of(held);
        let step = 1_000.min(capacity - have.1);
        if step > 0 && have.0.as_deref().is_none_or(|f| f == chemical) {
            if let Some((fluid, n)) = host.fluid_extract(&dimension, pos, face, step) {
                if fluid == chemical && n > 0 {
                    let now = have.1 + n;
                    self.edit_held(host, move |s| set_fluid(s, Some(chemical), now));
                }
            }
        }
        Flow::Cancel
    }

    /// A canteen cannot be drunk with a full food bar or no paste.
    pub fn use_start(&self, host: HostSide, event: &mut LivingEntityUseItemStartEvent<'_>) -> Flow {
        if item_of(event.stack) != gear::CANTEEN {
            return Flow::Continue;
        }
        let food = match host {
            HostSide::Server(host) => host.acting_player().and_then(|p| host.player_food(p.uuid)).map_or(0, |f| f.0),
            // fdc87ae's `acting_player` was None on a client (no player swapped in), so food read 0.
            HostSide::Client(_) => 0,
        };
        if gear::can_drink(fluid_of(event.stack).1, food) { Flow::Continue } else { Flow::Cancel }
    }

    pub fn use_finish(&self, host: &mut dyn ServerHost, event: &mut LivingEntityUseItemFinishEvent<'_>) {
        if item_of(event.stack) != gear::CANTEEN {
            return;
        }
        let Some(player) = host.acting_player() else { return };
        let Some((food, _, _)) = host.player_food(player.uuid) else { return };
        let stored = fluid_of(event.stack).1;
        let Some((gain, used)) = gear::drink(stored, food) else { return };
        *self.fed.lock().unwrap().entry(player.uuid).or_insert(0) += gain;
        let mut next = event.stack.clone();
        set_fluid(&mut next, Some(gear::NUTRITIONAL_PASTE), stored - used);
        *event.result = Some(next);
    }

    /// The disassembler's weapon bonus, paid in energy; the template's attack is the unpowered one.
    // pin-move: the hook has no host, so the energy drain is queued by the attacker's entity id and
    // reaches the main hand from `server_tick` (up to one tick later than before).
    pub fn damage(&self, _level: &mut dyn LevelRandomHost, event: &mut LivingIncomingDamageEvent<'_>) {
        let Some(weapon) = event.weapon.filter(|w| item_of(w) == gear::DISASSEMBLER) else { return };
        let energy = energy_of(weapon);
        if energy < gear::WEAPON_COST {
            return;
        }
        let amount = event.container.new_damage();
        event.container.set_new_damage(amount + gear::WEAPON_BONUS);
        self.hits.lock().unwrap().push(event.source.causing);
    }

    /// Mining costs energy; without it the block stays. In vein mode an ore takes its vein with it.
    pub fn destroy_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        if self.veining.load(Ordering::Relaxed) {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else { return Flow::Continue };
        let Some(held) = host.held_stack(player.uuid).filter(|h| compat::item_id(&*host, h) == gear::DISASSEMBLER) else {
            return Flow::Continue;
        };
        if player.game_mode == 1 {
            return Flow::Continue;
        }
        let energy = energy_of(&held);
        if energy < gear::MINE_COST {
            return Flow::Cancel;
        }
        let mut spent = gear::MINE_COST;
        let block = host.block(event.pos);
        if mode_of(&held) == Mode::Vein && host.block_name_in_tag(&block, VEIN_TAG).unwrap_or(false) {
            let limit = gear::affordable(energy - spent).min(gear::VEIN_LIMIT);
            let found = gear::vein(event.pos, limit, |p| host.block(p) == block);
            self.veining.store(true, Ordering::Relaxed);
            for p in &found {
                // `false`: the drops spawn as for any break. Each block is checked like the clicked one.
                if crate::may_break(host, *p) && host.destroy_block(*p, Some(&held), false).is_some() {
                    spent += gear::MINE_COST;
                }
            }
            self.veining.store(false, Ordering::Relaxed);
        }
        self.edit_held(host, move |s| set_energy(s, energy_of(s) - spent));
        Flow::Continue
    }

    /// Fill levels of the gear's item bars.
    pub fn bar(&self, event: &mut ItemBarEvent<'_>) {
        let (fill, color) = match item_of(event.stack) {
            gear::DISASSEMBLER => (energy_of(event.stack) as f32 / gear::DISASSEMBLER_CAPACITY as f32, ENERGY_COLOR),
            gear::CANTEEN => (fluid_of(event.stack).1 as f32 / gear::CANTEEN_CAPACITY as f32, PASTE_COLOR),
            gear::GAUGE_DROPPER => (fluid_of(event.stack).1 as f32 / gear::DROPPER_CAPACITY as f32, FLUID_COLOR),
            gear::JETPACK | gear::JETPACK_ARMORED | gear::SCUBA_TANK | gear::FLAMETHROWER => {
                (fluid_of(event.stack).1 as f32 / gear::CHEMICAL_CAPACITY as f32, FLUID_COLOR)
            }
            gear::ELECTRIC_BOW => (energy_of(event.stack) as f32 / gear::BOW_CAPACITY as f32, ENERGY_COLOR),
            gear::FREE_RUNNERS | gear::FREE_RUNNERS_ARMORED => {
                (energy_of(event.stack) as f32 / gear::RUNNERS_CAPACITY as f32, ENERGY_COLOR)
            }
            _ => return,
        };
        *event.bar = Some((((fill.clamp(0.0, 1.0) * 13.0).round() as i32).max(i32::from(fill > 0.0)), color));
    }

    pub fn tooltip(&self, host: &dyn ClientHost, stack: &ItemStack) -> Vec<(Text, u32)> {
        let grey = 0xFF_AAAAAA;
        let item = compat::item_id(host, stack);
        match item.as_str() {
            gear::DISASSEMBLER => vec![
                (Text::literal(format!("Mode: {}", mode_of(stack).name())), grey),
                (
                    Text::literal(format!(
                        "Stored: {} / {} FE",
                        super::cube::si(energy_of(stack) as i64),
                        super::cube::si(gear::DISASSEMBLER_CAPACITY as i64)
                    )),
                    grey,
                ),
            ],
            super::assemblicator::FORMULA_ITEM => super::assemblicators::tooltip(stack),
            gear::CANTEEN => {
                let (fluid, n) = fluid_of(stack);
                vec![(Text::literal(fluid_line(fluid.as_deref(), n, gear::CANTEEN_CAPACITY)), grey)]
            }
            gear::GAUGE_DROPPER => {
                let (fluid, n) = fluid_of(stack);
                vec![(Text::literal(fluid_line(fluid.as_deref(), n, gear::DROPPER_CAPACITY)), grey)]
            }
            gear::JETPACK | gear::JETPACK_ARMORED | gear::SCUBA_TANK | gear::FLAMETHROWER => {
                let (fluid, n) = fluid_of(stack);
                vec![(Text::literal(fluid_line(fluid.as_deref(), n, gear::CHEMICAL_CAPACITY)), grey)]
            }
            gear::ELECTRIC_BOW | gear::FREE_RUNNERS | gear::FREE_RUNNERS_ARMORED => {
                let capacity = energy_buffer(&item).map_or(0, |b| b.0);
                vec![(
                    Text::literal(format!(
                        "Stored: {} / {} FE",
                        super::cube::si(energy_of(stack) as i64),
                        super::cube::si(capacity as i64)
                    )),
                    grey,
                )]
            }
            _ => Vec::new(),
        }
    }

    pub fn use_duration(&self, event: &mut UseDurationEvent<'_>) {
        if item_of(event.stack) == gear::CANTEEN {
            event.duration = gear::CANTEEN_USE_TICKS;
        }
    }

    pub fn use_animation(&self, event: &mut UseAnimationEvent<'_>) {
        if item_of(event.stack) == gear::CANTEEN {
            *event.animation = UseAnimation::Drink;
        }
    }

    /// A canteen is drunk only when hungry and with paste left; other items keep vanilla's answer.
    // pin-move: the hook names no player and `&dyn Host` reaches no acting one, so "hungry" is
    // vanilla's own answer (`vanilla_can_eat`), which is also true for a full player in creative.
    pub fn can_eat(&self, _host: &dyn Host, event: &mut CanEatEvent<'_>) -> Option<bool> {
        let stack = event.stack.filter(|s| item_of(s) == gear::CANTEEN)?;
        let food = if event.vanilla_can_eat { 0 } else { gear::MAX_FOOD };
        Some(gear::can_drink(fluid_of(stack).1, food))
    }
}
