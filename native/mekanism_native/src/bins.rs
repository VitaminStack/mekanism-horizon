//! The host side of the Bins (M08): tick, hoppers, clicks, the item that keeps
//! the contents and the item and count drawn on the front. The rules and values
//! are Horizon-free in `bin.rs`; read its header for what is and is not ported.
//!
//! The count lives in the block-entity NBT (`mekanism_bin_*`); the container's
//! two slots only serve hoppers. Every operation pulls the output window back
//! into the count, does its work and refills the window (`open` / `close`), so
//! the count and the window never disagree. A broken bin remembers its contents
//! from `destroy_block` to `loot_drops`, which put them on the item's
//! `minecraft:custom_data`; placing the item restores them.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    BlockEntityDrawContext, ClientHost, Compound, Direction, Host, ItemDisplayContext, ItemStack, ModContainer,
    ServerHost, Tag, Text,
};

use crate::compat::{self, BlockEntityTickEvent, HostExt, ModBlockEntity, ServerExt};

use crate::bin::{self, Contents, Tier};
use crate::{cube, facing, key, offset, read_energy, write_int};

const ITEM: &str = "mekanism_bin_item";
const COUNT: &str = "mekanism_bin_count";
const LOCK: &str = "mekanism_bin_lock";
const CLICK: &str = "minecraft:ui.button.click";
/// `SoundSource.PLAYERS` and `BLOCKS` ordinals.
const SOUND_PLAYERS: usize = 7;
const SOUND_BLOCKS: usize = 4;

/// What a bin about to break holds, from its break to its drop.
static BROKEN: Mutex<Option<HashMap<(String, [i32; 3]), Contents>>> = Mutex::new(None);
/// Ticks until each bin ejects next (not saved).
static EJECT: Mutex<Option<HashMap<(String, [i32; 3]), u8>>> = Mutex::new(None);

fn with_map<K: Eq + std::hash::Hash, V, R>(
    map: &Mutex<Option<HashMap<K, V>>>,
    f: impl FnOnce(&mut HashMap<K, V>) -> R,
) -> R {
    f(map.lock().unwrap().get_or_insert_with(HashMap::new))
}

fn read_string(nbt: &Compound, name: &'static str) -> Option<String> {
    match nbt.get(&key(nbt, name)) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()).filter(|s| !s.is_empty()),
        _ => None,
    }
}

fn read_byte(nbt: &Compound, name: &'static str) -> bool {
    matches!(nbt.get(&key(nbt, name)), Some(Tag::Byte(b)) if *b != 0)
}

/// The contents kept in `nbt` (the block entity's, or a bin item's custom data).
pub(crate) fn read(nbt: &Compound, t: &Tier) -> Contents {
    let mut c = Contents {
        item: read_string(nbt, ITEM),
        count: read_energy(nbt, COUNT).clamp(0, t.capacity),
        locked: read_byte(nbt, LOCK),
    };
    if t.creative && c.item.is_some() {
        c.count = t.capacity;
    }
    c
}

/// `read`'s writer; each field only on change, as a write marks the entity changed.
pub(crate) fn write(nbt: &mut Compound, c: &Contents) {
    let k = key(nbt, ITEM);
    match &c.item {
        Some(item) if nbt.get(&k) != Some(&Tag::String(item.as_str().into())) => {
            nbt.insert(k, Tag::String(item.as_str().into()));
        }
        None if nbt.contains_key(&k) => {
            nbt.remove(&k);
        }
        _ => {}
    }
    write_int(nbt, COUNT, c.count);
    let k = key(nbt, LOCK);
    if read_byte(nbt, LOCK) != c.locked {
        nbt.insert(k, Tag::Byte(c.locked as i8));
    }
}

/// The id of the item a stack holds, without a host (`accepts` gets none, and the
/// `change_mod_block_entity` closures cannot reach theirs). Empty for an unknown key.
fn id_of(stack: &ItemStack) -> String {
    compat::item_id_hostless(stack).unwrap_or_default().to_owned()
}

/// A plain stack of `item`, without a host (the window is refilled inside
/// `change_mod_block_entity`, whose closure cannot reach the host).
/// TODO(pin-move): `mod_api::__private::item_key` is the hidden host-free id -> `ItemKey` lookup;
/// a public one (or a host in the closure) would replace it.
pub(crate) fn plain_stack(item: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(mod_api::__private::item_key(item)?, count)
}

/// A stack the bin can keep: plain and undamaged.
pub(crate) fn storable(stack: &ItemStack) -> bool {
    bin::storable(stack.damage(), stack.components().is_some())
}

/// Both slots exist, and the window's stack goes back into the count.
fn open(e: &mut ModBlockEntity, t: &Tier) -> Contents {
    e.items.resize(bin::SLOTS, None);
    let mut c = read(&e.nbt, t);
    if let Some(w) = e.items[bin::WINDOW].take() {
        let id = id_of(&w);
        if c.item.is_none() {
            c.item = Some(id.clone());
        }
        if !t.creative && c.item.as_deref() == Some(id.as_str()) {
            c.count = (c.count + w.count() as i32).min(t.capacity);
        }
    }
    // Emptied by a hopper since the last tick: an unlocked bin forgets its type.
    if c.count <= 0 && !c.locked {
        c.item = None;
    }
    c
}

/// The count refills the window to one stack and everything is saved.
fn close(e: &mut ModBlockEntity, t: &Tier, mut c: Contents, max_stack: u32) {
    // pin-move: the old `ItemStack::new` took any id; an id with no item key now leaves the
    // window empty and the whole count in the NBT, instead of losing what was taken out.
    if let Some((item, mut window)) = c.item.clone().and_then(|i| plain_stack(&i, 1).map(|s| (i, s))) {
        let n = bin::refill(0, max_stack);
        let taken = c.extract(t, n);
        if taken > 0 && window.set_count(taken).is_ok() {
            e.items[bin::WINDOW] = Some(window);
            // The window keeps the type, the saved NBT too (the client draws it from there).
            c.item = Some(item);
        }
    }
    write(&mut e.nbt, &c);
}

fn max_stack(host: &dyn Host, item: &str) -> u32 {
    let size = host.max_stack(item).unwrap_or(64).max(1);
    with_map(&MAX_STACKS, |m| m.insert(item.to_owned(), size));
    size
}

/// Stack sizes the bins looked up (Wave 8): the crafting recipes `crafting_recipes.rs` run without
/// a host, so they use the last size a bin (or a bin's item in the player's hands) saw.
static MAX_STACKS: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

/// The stack size of `item` as the bins last saw it; 64 for an item no bin has looked up yet.
pub(crate) fn known_max_stack(item: &str) -> u32 {
    with_map(&MAX_STACKS, |m| m.get(item).copied()).unwrap_or(64)
}

/// The stack size of the bin's item, for refilling the window.
fn stack_size_of(host: &dyn Host, e: &ModBlockEntity, t: &Tier) -> u32 {
    read(&e.nbt, t)
        .item
        .or_else(|| e.items.get(bin::WINDOW).and_then(|s| s.as_ref()).map(id_of))
        .map_or(64, |item| max_stack(host, &item))
}

/// The stack size of the item the bin at `pos` keeps (64 when it is empty).
fn size_at(host: &dyn Host, pos: [i32; 3], t: &Tier) -> u32 {
    host.mod_block_entity(pos).map_or(64, |e| stack_size_of(host, &e, t))
}

/// Hoppers reach both slots from every side: they fill the input and take the window.
pub(super) fn container() -> ModContainer {
    ModContainer {
        slots: bin::SLOTS,
        faces: std::array::from_fn(|_| vec![bin::WINDOW, bin::INPUT]),
        inputs: vec![bin::INPUT],
        outputs: vec![bin::WINDOW],
        menu: None,
    }
}

/// A hopper puts only an item the bin keeps, plain, into the input slot.
pub(super) fn accepts(t: &Tier, e: &ModBlockEntity, slot: usize, stack: &ItemStack) -> bool {
    slot == bin::INPUT
        && storable(stack)
        && open_view(e, t).accepts(&id_of(stack))
}

/// What the bin holds including the window, which keeps the type while the count is empty.
fn open_view(e: &ModBlockEntity, t: &Tier) -> Contents {
    let mut c = read(&e.nbt, t);
    if c.item.is_none() {
        c.item = e.items.get(bin::WINDOW).and_then(|s| s.as_ref()).map(id_of);
    }
    c
}

/// One bin tick: the input goes into the count, the window is refilled and
/// an active bin pushes the window into the block below every half second.
pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, t: &Tier) {
    let pos = event.pos;
    let size = stack_size_of(host, event.entity, t);
    let e = &mut *event.entity;
    let mut c = open(e, t);
    if let Some(stack) = e.items[bin::INPUT].take() {
        let id = compat::item_id(host, &stack);
        if storable(&stack) && c.accepts(&id) {
            let moved = c.insert(t, &id, stack.count());
            let used = if t.creative { stack.count() } else { moved };
            e.items[bin::INPUT] = crate::shrink(&stack, used);
        } else {
            e.items[bin::INPUT] = Some(stack);
        }
    }
    close(e, t, c, size);

    let place = (host.dimension().to_owned(), pos);
    let active = host.block_property(pos, "active").as_deref() == Some("true");
    let due = with_map(&EJECT, |m| {
        if !active {
            m.remove(&place);
            return false;
        }
        let left = m.entry(place).or_insert(0);
        *left = left.saturating_sub(1);
        if *left == 0 {
            *left = bin::EJECT_TICKS;
            true
        } else {
            false
        }
    });
    if due && let Some(stack) = e.items[bin::WINDOW].take() {
        let rest = host.insert_item(offset(pos, cube::DOWN), Direction::Up, stack);
        e.items[bin::WINDOW] = rest.filter(|s| s.count() > 0);
    }
}

/// Whether `face` (a unit normal) is the bin's front.
fn is_front(host: &dyn Host, pos: [i32; 3], face: [i32; 3]) -> bool {
    cube::OFFSETS[facing(host, pos)] == face
}

fn click_sound(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let at = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
    host.play_sound(CLICK, at, SOUND_BLOCKS, 0.3, 1.0);
}

fn say(host: &mut dyn ServerHost, line: String) {
    if let Some(p) = host.acting_player() {
        host.action_bar(p.uuid, Text::literal(line));
    }
}

/// Right click on a bin (`BlockBin.useItemOn`): the held stack goes in at the
/// front; sneaking with an empty hand locks the type there, and switches the
/// auto-eject on or off on the other sides. Always takes the click: bins have no screen.
pub(super) fn right_click(host: &mut dyn ServerHost, pos: [i32; 3], face: [i32; 3], t: &'static Tier) {
    let front = is_front(host, pos, face);
    let held = host.held();
    let bin_size = size_at(host, pos, t);
    let sneaking = host.sneaking();
    if sneaking && held.is_none() {
        if front {
            let mut locked = None;
            host.change_mod_block_entity(pos, &mut |m| {
                let mut c = open(m, t);
                if c.toggle_lock(t) {
                    locked = Some((c.locked, c.item.clone()));
                }
                close(m, t, c, bin_size);
            });
            if let Some((now, item)) = locked {
                click_sound(host, pos);
                let name = item.map_or_else(String::new, |i| bin::pretty_name(&i));
                say(host, format!("Bin {}: {name}", if now { "locked" } else { "unlocked" }));
            }
        } else {
            let want = if host.block_property(pos, "active").as_deref() == Some("true") { "false" } else { "true" };
            host.set_block_property_at(pos, "active", want);
            click_sound(host, pos);
        }
        return;
    }
    let Some((item, count, plain)) = held else { return };
    if !front || !plain {
        return;
    }
    let size = max_stack(host, &item);
    // How much the bin takes, before the stack leaves the hand.
    let mut room = 0;
    host.change_mod_block_entity(pos, &mut |m| {
        let mut c = open(m, t);
        let mut probe = c.clone();
        room = if t.creative { count } else { probe.insert(t, &item, count) };
        if t.creative && c.accepts(&item) {
            c.insert(t, &item, 1);
        }
        close(m, t, c, size);
    });
    if room == 0 {
        return;
    }
    let taken = if t.creative { 0 } else { host.take_items(&item, room) };
    if taken == 0 {
        return;
    }
    host.change_mod_block_entity(pos, &mut |m| {
        let mut c = open(m, t);
        c.insert(t, &item, taken);
        close(m, t, c, size);
    });
    let at = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
    host.play_sound("minecraft:entity.item.pickup", at, SOUND_PLAYERS, 0.2, 1.4);
}

/// Left click on the front takes one item, a stack when sneaking
/// (`BlockBin.attack`); the block is still attacked as usual.
pub(super) fn left_click(host: &mut dyn ServerHost, pos: [i32; 3], face: [i32; 3], t: &'static Tier) {
    if !is_front(host, pos, face) {
        return;
    }
    let size = size_at(host, pos, t);
    let mut item = None;
    host.change_mod_block_entity(pos, &mut |m| {
        let c = open(m, t);
        item = c.item.clone();
        close(m, t, c, size);
    });
    let Some(item) = item else { return };
    let want = bin::click_amount(host.sneaking(), size);
    let given = host.give_items(&item, want);
    if given == 0 {
        return;
    }
    host.change_mod_block_entity(pos, &mut |m| {
        let mut c = open(m, t);
        c.extract(t, given);
        close(m, t, c, size);
    });
}

/// What a bin about to break holds, remembered for its drop; the window is
/// emptied so the container's own drop does not repeat it.
pub(super) fn broken(host: &mut dyn ServerHost, pos: [i32; 3], t: &'static Tier) {
    let mut held = Contents::default();
    host.change_mod_block_entity(pos, &mut |m| {
        held = open(m, t);
        write(&mut m.nbt, &held);
    });
    let place = (host.dimension().to_owned(), pos);
    with_map(&BROKEN, |m| m.insert(place, held));
    with_map(&EJECT, |m| m.remove(&(host.dimension().to_owned(), pos)));
}

/// A broken bin's item keeps its contents (Mekanism's loot table copies the slot).
pub(super) fn fill_drops(host: &dyn Host, dimension: &str, pos: [i32; 3], drops: &mut [ItemStack]) {
    let Some(c) = with_map(&BROKEN, |m| m.remove(&(dimension.to_owned(), pos))) else { return };
    let Some(item) = c.item.as_deref() else { return };
    for drop in drops.iter_mut() {
        let id = compat::item_id(host, drop);
        if bin::tier_of(&id).is_none() {
            continue;
        }
        let snbt = format!(
            "{{id:\"{}\",count:{},components:{{\"minecraft:custom_data\":{{{ITEM}:\"{item}\",{COUNT}:{},{LOCK}:{}b}}}}}}",
            id,
            drop.count(),
            c.count,
            c.locked as i32
        );
        if let Some(stack) = host.item_from_snbt(&snbt) {
            *drop = stack;
        }
    }
}

/// Placing a bin item restores what it carries.
pub(super) fn place(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], stack: &ItemStack, t: &'static Tier) {
    with_map(&BROKEN, |m| m.remove(&(dimension.to_owned(), pos)));
    let Some(data) = compat::custom_data(stack) else { return };
    let c = read(&data, t);
    if c.item.is_none() {
        return;
    }
    let size = c.item.as_deref().map_or(64, |i| max_stack(host, i));
    host.change_mod_block_entity(pos, &mut |m| {
        if bin::tier_of(&m.id).is_none() {
            return;
        }
        m.items.resize(bin::SLOTS, None);
        close(m, t, c.clone(), size);
    });
}

/// A bin item's contents, for its tooltip.
pub(super) fn tooltip(_host: &dyn Host, stack: &ItemStack, t: &Tier) -> (Text, u32) {
    let c = compat::custom_data(stack).map_or_else(Contents::default, |d| read(&d, t));
    let cap = if t.creative { "Infinite".to_owned() } else { format!("{} items", t.capacity) };
    (Text::literal(format!("{} (capacity {cap})", bin::label(t, &c, 0))), 0xFF_AAAAAA)
}

/// What a bin sends its clients: the item, the total and the lock, for `draw_front`.
pub(super) fn update_tag(e: &ModBlockEntity, t: &Tier) -> Compound {
    let mut c = read(&e.nbt, t);
    if let (Some(w), false) = (e.items.get(bin::WINDOW).and_then(|s| s.as_ref()), t.creative) {
        c.count = (c.count + w.count() as i32).min(t.capacity);
    }
    let mut tag = Compound::new();
    write(&mut tag, &c);
    tag
}

/// Item and count on the front, as Mekanism's `RenderBin` shows them: the item
/// above, its count below. Kept until the block entity changes.
pub(super) fn draw_front(host: &dyn ClientHost, nbt: &Compound, pos: [i32; 3], draw: &mut dyn BlockEntityDrawContext, t: &Tier) {
    let c = read(nbt, t);
    let Some(item) = c.item.as_deref() else { return };
    draw.push();
    // A frame whose +z points out of the front, the way an item frame's and a sign's do.
    draw.rotate_about([0.0, 1.0, 0.0], crate::generators::facing_degrees(facing(host, pos)) + 180.0, [0.5, 0.0, 0.5]);
    draw.push();
    draw.translate([0.5, 0.62, 1.02]);
    draw.scale([0.6, 0.6, 0.02]);
    if let Some(stack) = compat::stack_of(host, item, 1) {
        draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
    }
    draw.pop();
    draw.push();
    let shown = bin::short_count(bin::front_count(t, c.count));
    let text = Text::literal(shown.clone());
    draw.translate([0.5, 0.31, 1.03]);
    draw.scale([1.0 / 48.0, -1.0 / 48.0, 1.0 / 48.0]);
    // Centred by an estimate of six font pixels a glyph.
    let width = shown.chars().count() as f32 * 6.0;
    // The old outline 0 meant none; `Some(0)` would ring the glyphs black. The colour stays 0xRRGGBB.
    let _ = draw.text(&text, [-width / 2.0, 0.0], 0xFFFFFF, false, None);
    draw.pop();
    draw.pop();
    draw.keep();
}
