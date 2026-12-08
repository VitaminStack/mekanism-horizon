//! The old host calls (Horizon fdc87ae, `horizon_client::mod_api::Host`) over the new mod API
//! (Horizon 8a268c6: typed hosts, level/player/block entity handles, capabilities).
//!
//! The glue files keep their old call shapes (`host.block(pos)`, `host.change_mod_block_entity(..)`,
//! `host.fluid_insert(..)` returning what did not fit, ...): each is written here once, with the
//! same meaning as before, so behaviour stays as it was. `HostExt` holds what both sides can do
//! (`&dyn Host`), `ServerExt` the server's writes and players (`&mut dyn ServerHost`), `ClientExt` the
//! client's own services (`&dyn ClientHost`). Differences the new API forces are noted where they are
//! (docs/sessions/w3-pin-move.md, "Behaviour risks"); `TODO(pin-move)` marks workarounds the new API
//! makes unnecessary.
#![allow(dead_code)]

use mod_api::{
    BlockEntityRef, BlockKey, BlockState, BlockUpdateFlags, ClientHost, Compound, Direction, DrawContext,
    EquipmentSlot, Hand, Host, HostTransaction, ItemStack, LevelRef, LightLayer,
    NeighbourUpdate, ServerHost, SoundSource, Tag, Text,
};
pub use mod_api::item::containers::ModBlockEntityFields;

/// The old `ModBlockEntity` read from another position: its id (the block entity type, here the
/// block id), its saved compound without `id`/`x`/`y`/`z`/`Items`, its item slots and its menu data
/// slots. Derefs to the fields as the old struct did (`entity.nbt`, `entity.items`, `entity.data`).
#[derive(Clone, Debug, Default)]
pub struct ModBlockEntity {
    pub id: String,
    pub fields: ModBlockEntityFields,
}

impl std::ops::Deref for ModBlockEntity {
    type Target = ModBlockEntityFields;
    fn deref(&self) -> &ModBlockEntityFields {
        &self.fields
    }
}

impl std::ops::DerefMut for ModBlockEntity {
    fn deref_mut(&mut self) -> &mut ModBlockEntityFields {
        &mut self.fields
    }
}

/// The old `NativeServerPlayer`: a snapshot of a player on the server.
#[derive(Clone, Debug, Default)]
pub struct ServerPlayer {
    pub uuid: u128,
    pub name: String,
    /// Operator level, 0 to 4.
    pub permission: u8,
    pub dimension: String,
    pub position: [f64; 3],
    /// 0 survival, 1 creative, 2 adventure, 3 spectator.
    pub game_mode: i32,
    pub health: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub entity_id: u32,
}

/// The old `NativeFluidTank`: one tank of a block as a face sees it.
#[derive(Clone, Debug, Default)]
pub struct FluidTank {
    pub tank: usize,
    pub fluid: Option<String>,
    pub amount: i32,
    pub capacity: i32,
    pub can_fill: bool,
    pub can_drain: bool,
}

/// The old `NativePlayer`: the client's own player.
#[derive(Clone, Debug, Default)]
pub struct LocalPlayer {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub dimension: String,
}

/// Saved keys the game adds to `BlockEntityRef::data` that the old `nbt` did not hold.
const NOT_NBT: [&str; 5] = ["id", "x", "y", "z", "Items"];

fn level_in_place(host: &dyn Host) -> Option<LevelRef> {
    host.level(host.dimension())
}

/// The stack of `item` (an id), `count` of it, without components.
pub fn stack_of(host: &dyn Host, item: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, item)?, count)
}

pub fn item_key(host: &dyn Host, item: &str) -> Option<mod_api::ItemKey> {
    host.item_key(&mod_api::Identifier::parse(item).ok()?)
}

/// The id of the item a stack holds (the old `stack.item`).
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// The stack's `minecraft:custom_data` compound (the old `stack.custom_data()`).
pub fn custom_data(stack: &ItemStack) -> Option<Compound> {
    match stack.components()?.as_nbt().get(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(c)) => Some(c.clone()),
        _ => None,
    }
}

/// Replace the stack's `minecraft:custom_data` (empty removes it).
pub fn set_custom_data(stack: &mut ItemStack, data: Compound) {
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let _ = stack.apply_components(&patch);
}

fn read_fields(host: &dyn Host, be: BlockEntityRef) -> Option<ModBlockEntity> {
    let id = be.kind(host)?.id(host);
    let mut nbt = be.data(host)?;
    for k in NOT_NBT {
        nbt.remove(&k.into());
    }
    let mut items = Vec::new();
    loop {
        match be.item_slot(host, items.len() as u32) {
            Ok(stack) => items.push(stack),
            Err(_) => break,
        }
    }
    let data = be.data_slots(host).unwrap_or_default();
    Some(ModBlockEntity { id, fields: ModBlockEntityFields { nbt, items, data } })
}

/// What both sides can ask: the old `Host` reads, on the level in place.
pub trait HostExt {
    fn h(&self) -> &dyn Host;

    /// The block id at `pos`; `minecraft:air` where nothing is loaded.
    fn block(&self, pos: [i32; 3]) -> String {
        let host = self.h();
        level_in_place(host)
            .and_then(|l| l.block(host, pos))
            .map(|k| k.id(host))
            .unwrap_or_else(|| "minecraft:air".to_owned())
    }
    fn block_property(&self, pos: [i32; 3], key: &str) -> Option<String> {
        let host = self.h();
        level_in_place(host)?.block_property(host, pos, key)
    }
    /// `(block, sky)` light at `pos`; `(0, 0)` where nothing is loaded.
    fn light(&self, pos: [i32; 3]) -> (u8, u8) {
        let host = self.h();
        let Some(l) = level_in_place(host) else { return (0, 0) };
        let get = |layer| l.brightness(host, layer, pos).unwrap_or(0).clamp(0, 15) as u8;
        (get(LightLayer::Block), get(LightLayer::Sky))
    }
    /// The biome at `pos`: the server's, or on a client the one its chunks carry.
    fn biome(&self, pos: [i32; 3]) -> Option<String> {
        let host = self.h();
        let l = level_in_place(host)?;
        l.biome_at(host, pos).or_else(|| l.client_biome(host, pos))
    }
    fn weather(&self) -> (f32, f32) {
        let host = self.h();
        level_in_place(host).and_then(|l| l.weather(host)).unwrap_or((0.0, 0.0))
    }
    fn day_time(&self) -> i64 {
        let host = self.h();
        level_in_place(host).and_then(|l| l.day_time(host)).unwrap_or(0)
    }
    /// `(min_y, height)` of the level in place.
    fn world_height(&self) -> (i32, i32) {
        let host = self.h();
        level_in_place(host).and_then(|l| l.height(host)).unwrap_or((-64, 384))
    }
    /// The strongest redstone signal into `pos` (0 on a client). The dimension must be the level in place.
    fn neighbor_signal(&self, _dimension: &str, pos: [i32; 3]) -> i32 {
        let host = self.h();
        level_in_place(host).and_then(|l| l.best_neighbor_signal(host, pos)).unwrap_or(0)
    }
    /// A copy of the mod block entity at `pos` (none for the one ticking now, as before).
    fn mod_block_entity(&self, pos: [i32; 3]) -> Option<ModBlockEntity> {
        let host = self.h();
        self.mod_block_entity_in(host.dimension(), pos)
    }
    /// `mod_block_entity` in the loaded level `dimension` (for hooks whose level in place is not
    /// the one they act on, such as a menu click).
    fn mod_block_entity_in(&self, dimension: &str, pos: [i32; 3]) -> Option<ModBlockEntity> {
        let host = self.h();
        let be = host.block_entity(host.level(dimension)?, pos)?;
        read_fields(host, be)
    }
    fn default_state(&self, block: &str) -> Option<BlockState> {
        let host = self.h();
        host.block_state_default(host.block_key(block)?)
    }
    fn block_name_in_tag(&self, block: &str, tag: &str) -> Result<bool, ()> {
        let host = self.h();
        let key: BlockKey = host.block_key(block).ok_or(())?;
        host.block_in_tag(key, tag).ok_or(())
    }
    fn server_item_in_tag(&self, stack: &ItemStack, tag: &str) -> Result<bool, ()> {
        let host = self.h();
        let tags = host.tags();
        let key = tags.key(&mod_api::Identifier::parse(tag).map_err(|_| ())?).ok_or(())?;
        tags.is_in_tag(stack.item(), key).ok_or(())
    }
    fn max_stack(&self, item: &str) -> Option<u32> {
        let host = self.h();
        host.max_stack_size(item_key(host, item)?)
    }
    fn recipe_result_json(&self, json: &mod_api::serde_json::Value) -> Option<ItemStack> {
        self.h().recipe_result(&json.to_string()).ok().flatten()
    }
    fn recipe_ingredient_json(&self, json: &mod_api::serde_json::Value) -> Option<mod_api::Ingredient> {
        self.h().recipe_ingredient(&json.to_string()).ok().flatten()
    }
    fn player_food(&self, uuid: u128) -> Option<(i32, f32, f32)> {
        let host = self.h();
        let f = host.player(uuid)?.food(host)?;
        Some((f.level, f.saturation, f.exhaustion))
    }
    fn held_stack(&self, uuid: u128) -> Option<ItemStack> {
        let host = self.h();
        host.living(host.player(uuid)?.entity())?.hand_item(host, Hand::Main)
    }
    fn player_equipment(&self, uuid: u128, slot: EquipmentSlot) -> Option<ItemStack> {
        let host = self.h();
        host.living(host.player(uuid)?.entity())?.equipment(host, slot)
    }
    fn attribute(&self, uuid: u128, attribute: &str) -> Option<(f64, f64)> {
        let host = self.h();
        let l = host.living(host.player(uuid)?.entity())?;
        Some((l.attribute_base(host, attribute)?, l.attribute_value(host, attribute)?))
    }

    // Drawing in a screen (the old `HudBatch` calls): the colour of `text` is 0xRRGGBB, drawn opaque.
    fn text(&self, draw: &mut dyn DrawContext, text: &str, at: [f32; 2], rgb: u32, shadow: bool) {
        draw.text(text, at, 0xFF00_0000 | rgb, shadow);
    }
    fn fill(&self, draw: &mut dyn DrawContext, rect: [f32; 4], argb: u32) {
        draw.fill(rect, argb);
    }
}

macro_rules! host_ext {
    ($($t:ty),*) => {$(
        impl HostExt for $t {
            fn h(&self) -> &dyn Host {
                self
            }
        }
    )*};
}
host_ext!(dyn Host + '_, dyn ServerHost + '_, dyn ClientHost + '_);

fn snapshot_player(host: &dyn Host, p: mod_api::PlayerRef) -> ServerPlayer {
    let e = p.entity();
    let rotation = e.rotation(host).unwrap_or([0.0, 0.0]);
    ServerPlayer {
        uuid: p.uuid(),
        name: p.name(host).unwrap_or_default(),
        permission: p.permission_level(host).unwrap_or(0),
        dimension: p.dimension(host).map(|d| d.to_string()).unwrap_or_default(),
        position: e.position(host).unwrap_or([0.0; 3]),
        game_mode: p.game_mode(host).map_or(0, |m| m as i32),
        health: host.living(e).and_then(|l| l.health(host)).unwrap_or(0.0),
        yaw: rotation[0],
        pitch: rotation[1],
        entity_id: e.id(),
    }
}

/// The old `SoundSource` ordinal.
fn sound_source(ordinal: usize) -> Option<SoundSource> {
    use SoundSource::*;
    [Master, Music, Records, Weather, Blocks, Hostile, Neutral, Players, Ambient, Voice, Ui].get(ordinal).copied()
}

/// The old inventory slot numbering of `carried_stack` (0..35, 100..103 armour feet to head,
/// -106 off hand) as `PlayerRef::set_inventory_slot` numbers it (36..39, 40).
fn inventory_index(slot: i32) -> Option<u32> {
    match slot {
        0..=35 => Some(slot as u32),
        100..=103 => Some((slot - 64) as u32),
        -106 => Some(40),
        _ => None,
    }
}

/// The server's writes and players: the old `Host` methods that change the world.
pub trait ServerExt {
    fn s(&mut self) -> &mut dyn ServerHost;

    /// The player whose action runs the hook.
    fn acting_player(&mut self) -> Option<ServerPlayer> {
        let host = self.s();
        let p = host.players().acting_player()?;
        Some(snapshot_player(&*host, p))
    }
    fn server_players(&mut self) -> Vec<ServerPlayer> {
        let host = self.s();
        let all = host.players().server_players();
        all.into_iter().map(|p| snapshot_player(&*host, p)).collect()
    }
    /// The acting player sneaks (`isSecondaryUseActive`).
    fn sneaking(&mut self) -> bool {
        let host = self.s();
        let Some(p) = host.players().acting_player() else { return false };
        p.is_secondary_use_active(&*host).unwrap_or(false)
    }
    /// The acting player's main hand: item id, count, and whether it has no components.
    fn held(&mut self) -> Option<(String, u32, bool)> {
        let host = self.s();
        let p = host.players().acting_player()?;
        let s = host.living(p.entity())?.hand_item(&*host, Hand::Main)?;
        Some((item_id(&*host, &s), s.count(), s.components().is_none()))
    }

    /// Run `change` on the mod block entity at `pos`, then mark it changed. Writes back what the closure
    /// changed: the saved compound, then the item slots, then the menu data slots (the new API reloads
    /// the entity on a compound write, which empties its data slots, so they are put back after it).
    fn change_mod_block_entity(&mut self, pos: [i32; 3], change: &mut dyn FnMut(&mut ModBlockEntity)) -> bool {
        let dimension = self.s().dimension();
        self.change_mod_block_entity_in(dimension, pos, change)
    }
    /// `change_mod_block_entity` in the loaded level `dimension`.
    fn change_mod_block_entity_in(
        &mut self,
        dimension: &str,
        pos: [i32; 3],
        change: &mut dyn FnMut(&mut ModBlockEntity),
    ) -> bool {
        let host = self.s();
        let Some(level) = host.level(dimension) else { return false };
        let Some(be) = host.block_entity(level, pos) else { return false };
        let Some(before) = read_fields(&*host, be) else { return false };
        let mut after = before.clone();
        change(&mut after);
        if after.nbt != before.nbt {
            // A full replace, with the items, so keys the closure removed go and the slots stay.
            let mut full = after.nbt.clone();
            let items: Vec<Tag> = after
                .items
                .iter()
                .enumerate()
                .filter_map(|(slot, s)| {
                    let mut c = s.as_ref()?.to_nbt(&*host)?;
                    c.insert("Slot".into(), Tag::Byte(slot as i8));
                    Some(Tag::Compound(c))
                })
                .collect();
            if !items.is_empty() {
                full.insert("Items".into(), Tag::List(items));
            }
            if be.replace_data(host, full).is_err() {
                return false;
            }
            let _ = be.set_data_slots(host, after.data.clone());
            return true;
        }
        if after.items != before.items {
            let _ = host.transaction(|h, tx| {
                for (slot, (a, b)) in after.items.iter().zip(&before.items).enumerate() {
                    if a != b {
                        let _ = be.set_item_slot(h, tx, slot as u32, a.clone());
                    }
                }
                Ok::<(), ()>(())
            });
        }
        if after.data != before.data {
            let _ = be.set_data_slots(host, after.data.clone());
        }
        let _ = be.set_changed(host);
        true
    }
    fn set_block_property_at(&mut self, pos: [i32; 3], key: &str, value: &str) -> bool {
        self.s().set_block_property(pos, key, value)
    }
    /// `Level.setBlock` in `dimension`; clients are told as before, whatever the flags.
    fn set_block(&mut self, dimension: &str, pos: [i32; 3], state: BlockState, flags: i32) -> bool {
        let host = self.s();
        let Some(level) = host.level(dimension) else { return false };
        // The old write sent every change to clients whatever the flags; the new one only with CLIENTS.
        let mut flags_typed = BlockUpdateFlags::CLIENTS;
        if flags & 1 != 0 {
            flags_typed = flags_typed | BlockUpdateFlags::NEIGHBORS;
        }
        let flags = flags_typed;
        level.set_block(host, pos, state, flags).unwrap_or(false)
    }
    fn destroy_block(&mut self, pos: [i32; 3], tool: Option<&ItemStack>, collect: bool) -> Option<Vec<ItemStack>> {
        let host = self.s();
        let level = level_in_place(&*host)?;
        level.destroy_block(host, pos, true, tool, collect).ok().flatten()
    }
    fn update_signal_neighbors(&mut self, dimension: &str, pos: [i32; 3]) -> bool {
        let host = self.s();
        let Some(level) = host.level(dimension) else { return false };
        let Some(state) = level.block_state(&*host, pos) else { return false };
        level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours).unwrap_or(false)
    }
    /// `source` is the old `SoundSource` ordinal.
    fn play_sound(&mut self, sound: &str, at: [f64; 3], source: usize, volume: f32, pitch: f32) -> bool {
        let host = self.s();
        let Some(level) = level_in_place(&*host) else { return false };
        let Some(source) = sound_source(source) else { return false };
        level.play_sound(host, sound, at, source, volume, pitch)
    }
    fn tell(&mut self, uuid: u128, line: Text) -> bool {
        let host = self.s();
        host.player(uuid).is_some_and(|p| p.tell(host, line).unwrap_or(false))
    }
    fn action_bar(&mut self, uuid: u128, line: Text) -> bool {
        let host = self.s();
        host.player(uuid).is_some_and(|p| p.action_bar(host, line).unwrap_or(false))
    }

    /// Hopper-style insert into the block at `pos` from `face`; returns what did not go in.
    fn insert_item(&mut self, pos: [i32; 3], face: Direction, stack: ItemStack) -> Option<ItemStack> {
        let host = self.s();
        let Some(level) = level_in_place(&*host) else { return Some(stack) };
        let Some(cap) = level.capability(host, &mod_api::ITEMS, pos, Some(face)) else { return Some(stack) };
        let res = mod_api::ItemResource::of(&stack);
        let count = stack.count();
        let went = host.transaction(|h, tx| Ok::<u32, ()>(cap.insert_any(h, tx, &res, count))).unwrap_or(0);
        if went >= count { None } else { res.to_stack(count - went) }
    }
    /// Take up to `count` from item slot `slot` of the block at `pos`, as `face` sees it.
    fn extract_item(&mut self, _dimension: &str, pos: [i32; 3], face: Direction, slot: usize, count: u32) -> Option<ItemStack> {
        let host = self.s();
        let level = level_in_place(&*host)?;
        let cap = level.capability(host, &mod_api::ITEMS, pos, Some(face))?;
        let res = cap.resource(host, slot)?;
        let n = host.transaction(|h, tx| Ok::<u32, ()>(cap.extract(h, tx, slot, &res, count))).ok()?;
        if n == 0 { None } else { res.to_stack(n) }
    }
    /// The fluid tanks of the block at `pos` as `face` sees them.
    fn fluid_tanks(&mut self, _dimension: &str, pos: [i32; 3], face: Direction) -> Option<Vec<FluidTank>> {
        let host = self.s();
        let level = level_in_place(&*host)?;
        let cap = level.capability(host, &mod_api::FLUIDS, pos, Some(face))?;
        let n = cap.size(host);
        let mut tanks = Vec::with_capacity(n);
        for i in 0..n {
            let res = cap.resource(host, i);
            let amount = cap.amount(host, i) as i32;
            let fluid = res
                .as_ref()
                .filter(|_| amount > 0)
                .and_then(|r| r.fluid().key())
                .map(|k| k.id(&*host));
            // The new handler answers capacity per resource; an empty tank has none, so ask with water: a mod
            // block's tank capacity does not depend on the fluid (the old call needed no fluid at all).
            let probe = res.clone().or_else(|| {
                host.fluid_key("minecraft:water").map(|k| mod_api::FluidResource::of(&mod_api::FluidStack::new(k, 1)))
            });
            let capacity = probe.as_ref().map_or(0, |r| cap.capacity(host, i, r) as i32);
            // TODO(pin-move): the new handler has no can_fill/can_drain; every tank counts as both.
            tanks.push(FluidTank { tank: i, fluid, amount, capacity, can_fill: true, can_drain: true });
        }
        Some(tanks)
    }
    /// Put `amount` of `fluid` into the block at `pos` from `face`; returns what did not fit.
    fn fluid_insert(&mut self, pos: [i32; 3], face: Direction, fluid: &str, amount: i32) -> i32 {
        if amount <= 0 {
            return amount.max(0);
        }
        let host = self.s();
        let Some(level) = level_in_place(&*host) else { return amount };
        let Some(key) = host.fluid_key(fluid) else { return amount };
        let res = mod_api::FluidResource::of(&mod_api::FluidStack::new(key, 1));
        let Some(cap) = level.capability(host, &mod_api::FLUIDS, pos, Some(face)) else { return amount };
        let went = host
            .transaction(|h, tx| Ok::<u32, ()>(cap.insert_any(h, tx, &res, amount as u32)))
            .unwrap_or(0);
        amount - went as i32
    }
    /// Put exactly `amount` of `fluid` into the block at `pos` from `face`, or nothing (one transaction,
    /// aborted when less fits); whether it went in. For a bucket (w4-mod-fluids).
    fn fluid_insert_exact(&mut self, pos: [i32; 3], face: Direction, fluid: &str, amount: i32) -> bool {
        let host = self.s();
        let Some(level) = level_in_place(&*host) else { return false };
        let Some(key) = host.fluid_key(fluid) else { return false };
        let res = mod_api::FluidResource::of(&mod_api::FluidStack::new(key, 1));
        let Some(cap) = level.capability(host, &mod_api::FLUIDS, pos, Some(face)) else { return false };
        let want = amount.max(0) as u32;
        host.transaction(|h, tx| if cap.insert_any(h, tx, &res, want) == want { Ok(()) } else { Err(()) }).is_ok()
    }
    /// Take exactly `amount` from one tank of the block at `pos`, as `face` sees it, whose fluid `pick`
    /// allows, or nothing; the fluid taken. For a bucket (w4-mod-fluids).
    fn fluid_extract_exact(&mut self, pos: [i32; 3], face: Direction, amount: i32, pick: &dyn Fn(&str) -> bool) -> Option<String> {
        let host = self.s();
        let level = level_in_place(&*host)?;
        let cap = level.capability(host, &mod_api::FLUIDS, pos, Some(face))?;
        let want = amount.max(0) as u32;
        for i in 0..cap.size(host) {
            if cap.amount(host, i) < want {
                continue;
            }
            let Some(res) = cap.resource(host, i) else { continue };
            let Some(id) = res.fluid().key().map(|k| k.id(&*host)) else { continue };
            if !pick(&id) {
                continue;
            }
            if host.transaction(|h, tx| if cap.extract(h, tx, i, &res, want) == want { Ok(()) } else { Err(()) }).is_ok() {
                return Some(id);
            }
        }
        None
    }
    /// Take up to `amount` of the first fluid the block at `pos` holds, as `face` sees it.
    fn fluid_extract(&mut self, _dimension: &str, pos: [i32; 3], face: Direction, amount: i32) -> Option<(String, i32)> {
        let host = self.s();
        let level = level_in_place(&*host)?;
        let cap = level.capability(host, &mod_api::FLUIDS, pos, Some(face))?;
        let i = (0..cap.size(host)).find(|&i| cap.amount(host, i) > 0)?;
        let res = cap.resource(host, i)?;
        let n = host.transaction(|h, tx| Ok::<u32, ()>(cap.extract_any(h, tx, &res, amount.max(0) as u32))).ok()?;
        (n > 0).then(|| (res.fluid().key().map(|k| k.id(&*host)).unwrap_or_default(), n as i32))
    }

    /// Whether the block at `pos` answers `ENERGY` (any mod's, or the game's buffer of a mod block)
    /// as `face` sees it (Wave 5 networks: other mods' blocks).
    fn has_energy(&mut self, pos: [i32; 3], face: Direction) -> bool {
        let host = self.s();
        level_in_place(&*host).is_some_and(|level| level.capability(host, &mod_api::ENERGY, pos, Some(face)).is_some())
    }
    /// Put up to `amount` energy into the block at `pos` through `face`; what went in.
    fn energy_insert(&mut self, pos: [i32; 3], face: Direction, amount: i32) -> i32 {
        if amount <= 0 {
            return 0;
        }
        let host = self.s();
        let Some(level) = level_in_place(&*host) else { return 0 };
        let Some(cap) = level.capability(host, &mod_api::ENERGY, pos, Some(face)) else { return 0 };
        let want = amount as u32;
        let went = host.transaction(|h, tx| Ok::<u32, ()>(cap.insert(h, tx, want))).unwrap_or(0);
        went.min(want) as i32
    }
    /// Take up to `amount` energy out of the block at `pos` through `face`; what came out.
    fn energy_extract(&mut self, pos: [i32; 3], face: Direction, amount: i32) -> i32 {
        if amount <= 0 {
            return 0;
        }
        let host = self.s();
        let Some(level) = level_in_place(&*host) else { return 0 };
        let Some(cap) = level.capability(host, &mod_api::ENERGY, pos, Some(face)) else { return 0 };
        let want = amount as u32;
        let came = host.transaction(|h, tx| Ok::<u32, ()>(cap.extract(h, tx, want))).unwrap_or(0);
        came.min(want) as i32
    }

    /// Give the acting player up to `count` of plain `item` where it fits; nothing is dropped.
    fn give_items(&mut self, item: &str, count: u32) -> u32 {
        let host = self.s();
        let Some(p) = host.players().acting_player() else { return 0 };
        let Some(stack) = stack_of(&*host, item, 1) else { return 0 };
        let res = mod_api::ItemResource::of(&stack);
        let Some(cap) = p.entity().capability(host, &mod_api::ENTITY_ITEMS, ()) else { return 0 };
        host.transaction(|h, tx| Ok::<u32, ()>(cap.insert_any(h, tx, &res, count))).unwrap_or(0)
    }
    /// Take up to `count` of plain `item` from the acting player, main hand first.
    fn take_items(&mut self, item: &str, count: u32) -> u32 {
        let host = self.s();
        let Some(p) = host.players().acting_player() else { return 0 };
        let Some(stack) = stack_of(&*host, item, 1) else { return 0 };
        let res = mod_api::ItemResource::of(&stack);
        let hand = mod_api::ItemPlace::PlayerHand { player: p.uuid(), hand: Hand::Main };
        let Some(cap) = p.entity().capability(host, &mod_api::ENTITY_ITEMS, ()) else { return 0 };
        host.transaction(|h, tx| {
            let first = hand.extract(h, tx, &res, count);
            let rest = if first < count { cap.extract_any(h, tx, &res, count - first) } else { 0 };
            Ok::<u32, ()>(first + rest)
        })
        .unwrap_or(0)
    }
    /// A copy of the acting player's stack in `slot` (old numbering; see `inventory_index`).
    fn carried(&mut self, slot: i32) -> Option<ItemStack> {
        let host = self.s();
        let p = host.players().acting_player()?;
        mod_api::ItemPlace::PlayerSlot { player: p.uuid(), slot }.stack(host)
    }
    /// Put `stack` (none or count 0 empties it) into the acting player's `slot`.
    fn set_carried(&mut self, slot: i32, stack: Option<ItemStack>) -> bool {
        let host = self.s();
        let Some(p) = host.players().acting_player() else { return false };
        let Some(index) = inventory_index(slot) else { return false };
        let stack = stack.filter(|s| s.count() > 0);
        p.set_inventory_slot(host, index, stack).is_ok()
    }

    fn hurt_entity(&mut self, _dimension: &str, target: u32, amount: f32, damage_type: &str, attacker: Option<u32>) -> bool {
        let host = self.s();
        let attacker = attacker.and_then(|id| host.entity(id));
        let Some(target) = host.entity(target) else { return false };
        target.hurt(host, damage_type, amount, attacker, attacker).unwrap_or(false)
    }
    fn merge_entity_nbt(&mut self, _dimension: &str, id: u32, nbt: Compound) -> bool {
        let host = self.s();
        host.entity(id).is_some_and(|e| e.merge_nbt(host, nbt))
    }
    fn teleport_player(&mut self, uuid: u128, dimension: &str, pos: [f64; 3], yaw: f32, pitch: f32) -> bool {
        let host = self.s();
        host.player(uuid).is_some_and(|p| p.entity().teleport_to_level(host, dimension, pos, Some([yaw, pitch])))
    }
    fn set_attribute_base(&mut self, uuid: u128, attribute: &str, base: f64) -> bool {
        let host = self.s();
        let Some(p) = host.player(uuid) else { return false };
        host.living(p.entity()).is_some_and(|l| l.set_attribute_base(host, attribute, base))
    }
    fn set_player_status(&mut self, uuid: u128, health: Option<f32>, food: Option<(i32, f32, f32)>, xp: Option<(i32, f32, i32)>) -> bool {
        let host = self.s();
        let Some(p) = host.player(uuid) else { return false };
        let mut ok = true;
        if let Some((level, saturation, exhaustion)) = food {
            ok &= p.set_food_level(host, level);
            ok &= p.set_saturation(host, saturation);
            ok &= p.set_exhaustion(host, exhaustion);
        }
        if let Some((levels, _progress, points)) = xp {
            // TODO(pin-move): no setter for the progress fraction; levels and total points only.
            ok &= p.set_experience_levels(host, levels);
            ok &= p.set_experience_points(host, points);
        }
        if let Some(h) = health {
            ok &= host.living(p.entity()).is_some_and(|l| l.set_health(host, h));
        }
        ok
    }
    /// Every entity of the level in place near `center` (the old `level_entities`, which listed the
    /// whole level; `all_entities` answers nothing while a player hook runs).
    fn entities_near(&mut self, center: [f64; 3], radius: f64) -> Vec<(u32, String, [f64; 3])> {
        let host = self.s();
        let Some(level) = level_in_place(&*host) else { return Vec::new() };
        let min = [center[0] - radius, center[1] - radius, center[2] - radius];
        let max = [center[0] + radius, center[1] + radius, center[2] + radius];
        let found = level.entities_in(&*host, min, max).unwrap_or_default();
        found
            .into_iter()
            .filter_map(|e| Some((e.id(), e.kind(&*host)?.id(&*host), e.position(&*host)?)))
            .collect()
    }
}

impl ServerExt for dyn ServerHost + '_ {
    fn s(&mut self) -> &mut dyn ServerHost {
        self
    }
}

/// The client's own services.
pub trait ClientExt {
    fn c(&self) -> &dyn ClientHost;

    /// The client's own player sneaks (the old `sneaking` on a client).
    fn sneaking_here(&self) -> bool {
        let host = self.c();
        host.local_player().and_then(|p| p.entity().is_shift_key_down(host)).unwrap_or(false)
    }
    /// The client's own player's main hand (the old `held` on a client).
    fn held_here(&self) -> Option<(String, u32, bool)> {
        let host = self.c();
        let p = host.local_player()?;
        let s = host.living(p.entity())?.hand_item(host, Hand::Main)?;
        Some((item_id(host, &s), s.count(), s.components().is_none()))
    }
    fn local_player(&self) -> Option<LocalPlayer> {
        let host = self.c();
        let p = host.local_player()?;
        let pos = p.entity().position(host)?;
        let rot = p.entity().rotation(host).unwrap_or([0.0, 0.0]);
        Some(LocalPlayer {
            x: pos[0],
            y: pos[1],
            z: pos[2],
            yaw: rot[0],
            pitch: rot[1],
            dimension: p.dimension(host).map(|d| d.to_string()).unwrap_or_default(),
        })
    }
}

impl ClientExt for dyn ClientHost + '_ {
    fn c(&self) -> &dyn ClientHost {
        self
    }
}

// ---- The old block entity events, as the glue files take them ----------------------------------
//
// The new parts hand out `ModBlockEntityView`s (no `id` field, a write-checking view) and draw
// contexts in place of `HudBatch`; lib.rs builds these old-shaped events from them, so the glue's
// `event.entity.id`, `event.entity.nbt`, `event.pos`, `event.id` and `host.text(event.batch, ..)` stay.

/// The old `BlockEntityTickEvent`: the entity is out of the world during the call, as before.
pub struct BlockEntityTickEvent<'a> {
    pub pos: [i32; 3],
    pub entity: &'a mut ModBlockEntity,
}

/// The old `ScreenDrawEvent`: `batch` is the new draw context.
pub struct ScreenDrawEvent<'a> {
    pub block: &'a str,
    pub data: &'a [i32],
    pub batch: &'a mut dyn DrawContext,
    pub origin: [f32; 2],
}

/// The old `MenuButtonEvent`, plus the clicking player and the stack on their cursor.
pub struct MenuButtonEvent<'a> {
    pub pos: [i32; 3],
    pub id: i32,
    pub player: u128,
    pub entity: &'a mut ModBlockEntity,
    pub carried: &'a mut Option<ItemStack>,
}

/// The old `ContainerAcceptsEvent` without host or face (`BlockEntityPart::can_place_item` has
/// neither; it is asked only for the container's input slots).
pub struct ContainerAcceptsEvent<'a> {
    pub pos: [i32; 3],
    pub entity: &'a ModBlockEntity,
    pub slot: usize,
    pub stack: &'a ItemStack,
}

/// The old `NativeScreen` is the new `Screen` (two recipe book fields more: build it with
/// `..Default::default()`).
pub type NativeScreen = mod_api::Screen;

/// A `ModBlockEntity` copy of `fields` under the id `id`.
pub fn entity_of(id: &str, fields: &ModBlockEntityFields) -> ModBlockEntity {
    ModBlockEntity { id: id.to_owned(), fields: fields.clone() }
}

/// `ModFluidTanks` is `#[non_exhaustive]` now: the old struct literal as a function.
pub fn fluid_tanks(
    tanks: Vec<i32>,
    faces: [Vec<usize>; 6],
    inputs: Vec<usize>,
    outputs: Vec<usize>,
) -> mod_api::ModFluidTanks {
    let mut t = mod_api::ModFluidTanks::default();
    t.tanks = tanks;
    t.faces = faces;
    t.inputs = inputs;
    t.outputs = outputs;
    t
}

// ---- Item energy -------------------------------------------------------------------------------

/// The old game's item energy (fdc87ae `native_item_energy.rs`): an int `horizon_energy` in the
/// stack's `minecraft:custom_data`, absent reading 0. 8a268c6 has no reader of that key and no
/// default item energy, so the mod answers `ITEM_ENERGY` with this handler over the same key, and
/// stacks of existing worlds keep their charge.
pub struct CustomDataEnergy {
    item: mod_api::ItemComponentHandler,
    capacity: u32,
    max_insert: u32,
    max_extract: u32,
    /// Capacity and rate read from the stack's own custom data (the Meka gear's Energy Units).
    rule: Option<fn(&Compound) -> (i32, i32)>,
}

pub const ITEM_ENERGY_KEY: &str = "horizon_energy";

impl CustomDataEnergy {
    pub fn new(place: mod_api::ItemPlace, capacity: i32, max_insert: i32, max_extract: i32) -> Option<Self> {
        let component = mod_api::ComponentId::new("minecraft:custom_data")?;
        Some(Self {
            item: mod_api::ItemComponentHandler::new(place, component),
            capacity: capacity.max(0) as u32,
            max_insert: max_insert.max(0) as u32,
            max_extract: max_extract.max(0) as u32,
            rule: None,
        })
    }

    /// A handler whose capacity and rate (in and out) `rule` reads from the stack's custom data.
    pub fn with_rule(place: mod_api::ItemPlace, rule: fn(&Compound) -> (i32, i32)) -> Option<Self> {
        let mut h = Self::new(place, 0, 0, 0)?;
        h.rule = Some(rule);
        Some(h)
    }

    /// `(capacity, max_insert, max_extract)` for the stack as it is now.
    fn limits(&self, data: &Compound) -> (u32, u32, u32) {
        match self.rule {
            Some(rule) => {
                let (capacity, rate) = rule(data);
                let (capacity, rate) = (capacity.max(0) as u32, rate.max(0) as u32);
                (capacity, rate, rate)
            }
            None => (self.capacity, self.max_insert, self.max_extract),
        }
    }

    fn data(&self, host: &mut dyn ServerHost) -> Compound {
        match self.item.read(host) {
            Some(Tag::Compound(c)) => c,
            _ => Compound::default(),
        }
    }

    fn rewrite(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, energy: u32, moved: u32) -> u32 {
        let mut data = self.data(host);
        data.insert(ITEM_ENERGY_KEY.into(), Tag::Int(energy.min(i32::MAX as u32) as i32));
        if self.item.write(host, tx, Some(Tag::Compound(data))) { moved } else { 0 }
    }
}

impl mod_api::EnergyHandler for CustomDataEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        match self.data(host).get(&ITEM_ENERGY_KEY.into()) {
            Some(Tag::Int(v)) => (*v).max(0) as u32,
            _ => 0,
        }
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        self.limits(&self.data(host)).0
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, amount: u32) -> u32 {
        let held = self.amount(host);
        let (capacity, max_insert, _) = self.limits(&self.data(host));
        match amount.min(max_insert).min(capacity.saturating_sub(held)) {
            0 => 0,
            went => self.rewrite(host, tx, held + went, went),
        }
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, amount: u32) -> u32 {
        let held = self.amount(host);
        let max_extract = self.limits(&self.data(host)).2;
        match amount.min(max_extract).min(held) {
            0 => 0,
            came => self.rewrite(host, tx, held - came, came),
        }
    }
}

/// The old `Text::translate_with_fallback`: a translatable text with a literal fallback template.
pub fn translate_with_fallback(key: &str, fallback: &str, arguments: &[Text]) -> Text {
    Text::new(mod_api::text::TextContent::Translatable {
        key: key.to_owned(),
        fallback: Some(fallback.to_owned()),
        arguments: arguments.to_vec(),
    })
}

/// The id of the item a stack holds, where no host is at hand (`BlockEntityPart::can_place_item`
/// gets none). Reads the mod-side registry table Horizon fills at load through its hidden export.
/// TODO(pin-move): ask Horizon for a public, host-free `ItemKey` -> id, or a host in `can_place_item`.
pub fn item_id_hostless(stack: &ItemStack) -> Option<&'static str> {
    mod_api::__private::item_key_id(stack.item())
}
