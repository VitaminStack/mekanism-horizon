//! The host side of the Logistical Sorter (M07/M08, Wave 5): tick, container, screen and
//! buttons. Filters, settings, the send request, the layout and the menu data are Horizon-free
//! in `sorter.rs`.
//!
//! `TileEntityLogisticalSorter.onUpdateServer`: every 10 ticks (when the redstone mode lets
//! it), the inventory behind the sorter (`pos - facing`) is read through Horizon's item
//! capability; each enabled filter in order offers its matching items, the first offer the
//! front takes is sent, else (auto-eject) an unfiltered item is sent with the default colour.
//! The front is a Logistical Transporter (the stack enters it with the sorter as its origin,
//! routed by `transporter.rs`; round robin aims it at the next destination in turn) or any
//! other inventory (the stack is inserted; at least the filter's `min` must go in). Taking and
//! giving happen in one transaction, so nothing is lost when the front refuses.
//!
//! Saved in the block entity NBT: `mekanism_sorter_filters` (`sorter::save`), `mekanism_sorter`
//! (`Settings::to_bits`), `mekanism_sorter_rr` (`x,y,z` of the last round-robin destination),
//! `mekanism_sorter_scroll`, `mekanism_sorter_delay` (ticks to the next send + 1; 0 or missing: a
//! fresh sorter), and the machines' `mekanism_redstone`/`mekanism_powered`.

use mod_api::{ClientHost, Compound, Direction, DrawContext, HostTransaction, ItemResource, ItemStack, ModContainer, ServerHost, Tag};

use crate::compat::{self, BlockEntityTickEvent, HostExt, MenuButtonEvent, NativeScreen, ScreenDrawEvent, ServerExt};

use crate::sorter::{self, Action, Filter, Global, Kind, RowButton, Settings, Slot};
use crate::upgrade::Redstone;
use crate::{cube, dictionary_tags, facing, key, offset, read_energy, transporter, transporters, write_int};

pub(super) const FILTERS: &str = "mekanism_sorter_filters";
pub(super) const SETTINGS: &str = "mekanism_sorter";
pub(super) const ROUND_ROBIN: &str = "mekanism_sorter_rr";
const SCROLL: &str = "mekanism_sorter_scroll";
pub(super) const REDSTONE: &str = "mekanism_redstone";
const POWERED: &str = "mekanism_powered";

/// `delayTicks` + 1, in the block entity (upstream keeps it in memory): a new sorter at an old
/// position starts fresh and nothing outlives the block.
const DELAY: &str = "mekanism_sorter_delay";

fn read_string(nbt: &Compound, name: &'static str) -> String {
    match nbt.get(&key(nbt, name)) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

fn write_string(nbt: &mut Compound, name: &'static str, value: &str) {
    let k = key(nbt, name);
    if value.is_empty() {
        nbt.remove(&k);
        return;
    }
    let new = Tag::String(value.into());
    if nbt.get(&k) != Some(&new) {
        nbt.insert(k, new);
    }
}

pub(super) fn load(nbt: &Compound) -> (Vec<Filter>, Settings) {
    (sorter::load(&read_string(nbt, FILTERS)), Settings::from_bits(read_energy(nbt, SETTINGS)))
}

fn save(nbt: &mut Compound, filters: &[Filter], s: Settings) {
    write_string(nbt, FILTERS, &sorter::save(filters));
    write_int(nbt, SETTINGS, s.to_bits());
}

fn read_target(nbt: &Compound) -> Option<[i32; 3]> {
    let text = read_string(nbt, ROUND_ROBIN);
    let v: Vec<i32> = text.split(',').filter_map(|p| p.parse().ok()).collect();
    <[i32; 3]>::try_from(v.as_slice()).ok()
}

/// One hidden slot: Horizon opens a menu only for a container. No side reaches it.
pub(super) fn container() -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        menu: Some(sorter::MENU.to_owned()),
    }
}

pub(super) fn screen() -> NativeScreen {
    NativeScreen {
        width: sorter::WIDTH,
        height: sorter::HEIGHT,
        slots: vec![None],
        inventory_y: sorter::INVENTORY_Y,
        inventory_x: sorter::INVENTORY_X,
        own_labels: true,
        own_background: false,
        ..Default::default()
    }
}

fn direction(d: usize) -> Direction {
    Direction::ALL[d]
}

/// Whether `stack` passes `f` (`SorterItemStackFilter`, `SorterTagFilter`, `SorterModIDFilter`).
/// Item filters compare ids only (the filter keeps no components), so fuzzy and exact match alike.
fn matches(host: &dyn mod_api::Host, f: &Filter, stack: &ItemStack, id: &str) -> bool {
    match f.kind {
        Kind::Item => id == f.text,
        Kind::Tag => host.server_item_in_tag(stack, &f.text).unwrap_or(false),
        Kind::Mod => sorter::namespace(id) == f.text,
    }
}

/// Where a send goes.
enum Front {
    /// A Logistical Transporter: enters it by the side facing the sorter.
    Transporter { at: [i32; 3], entered: usize },
    /// Any other inventory with an item capability on the side facing the sorter.
    Inventory { at: [i32; 3], face: Direction },
}

/// Takes `n` from the offer's slots of the home inventory; whether all came.
fn take(h: &mut dyn ServerHost, tx: &mod_api::Transaction, home: &mod_api::Capability<dyn mod_api::ResourceHandler<ItemResource>>, res: &ItemResource, offer: &sorter::Offer, n: u32) -> bool {
    let mut left = n;
    for &(slot, count) in &offer.take {
        if left == 0 {
            break;
        }
        left -= home.extract(h, tx, slot, res, count.min(left));
    }
    left == 0
}

/// `TransitRequest.eject` for one item type: what went out (0: refused, nothing changed).
fn eject(host: &mut dyn ServerHost, sorter_pos: [i32; 3], back: [i32; 3], back_face: Direction, front: &Front, offer: &sorter::Offer, res: &ItemResource, min: u32, target: Option<[i32; 3]>, color: Option<u8>) -> u32 {
    let Some(level) = host.level(host.dimension()) else { return 0 };
    let Some(home) = level.capability(host, &mod_api::ITEMS, back, Some(back_face)) else { return 0 };
    let room = res.to_stack(1).and_then(|s| host.max_stack_size(s.item())).unwrap_or(64);
    match *front {
        Front::Transporter { at, entered } => {
            // One stack fills one transit slot: at most a stack's worth.
            let n = offer.total.min(room);
            if n < min.max(1) {
                return 0;
            }
            let Some(stack) = res.to_stack(n) else { return 0 };
            // The take is committed first: the transporter is a block entity write, outside any
            // transaction. Its room was checked; if it still refuses, the stack goes back home.
            if host.transaction(|h, tx| if take(h, tx, &home, res, offer, n) { Ok(()) } else { Err(()) }).is_err() {
                return 0;
            }
            if transporters::send(host, at, entered, &stack, Some(sorter_pos), target, color) {
                return n;
            }
            let _ = host.transaction(|h, tx| Ok::<u32, ()>(home.insert_any(h, tx, res, n)));
            0
        }
        Front::Inventory { at, face } => {
            let Some(cap) = level.capability(host, &mod_api::ITEMS, at, Some(face)) else { return 0 };
            host.transaction(|h, tx| {
                let went = cap.insert_any(h, tx, res, offer.total);
                if went >= min.max(1) && take(h, tx, &home, res, offer, went) { Ok(went) } else { Err(()) }
            })
            .unwrap_or(0)
        }
    }
}

/// The slots of the inventory behind, with their resources.
fn home_slots(host: &mut dyn ServerHost, back: [i32; 3], face: Direction) -> Option<(Vec<Slot>, Vec<Option<ItemResource>>)> {
    let level = host.level(host.dimension())?;
    let cap = level.capability(host, &mod_api::ITEMS, back, Some(face))?;
    let n = cap.size(host);
    let mut slots = Vec::with_capacity(n);
    let mut resources = Vec::with_capacity(n);
    for i in 0..n {
        let res = cap.resource(host, i);
        let count = if res.is_some() { cap.amount(host, i) } else { 0 };
        let item = res.as_ref().and_then(|r| r.to_stack(1)).map(|s| compat::item_id(host, &s)).unwrap_or_default();
        slots.push(Slot { index: i, item, count });
        resources.push(res);
    }
    Some((slots, resources))
}

/// One send (`onUpdateServer` when `delayTicks` reaches 0); whether anything went out.
fn operate(host: &mut dyn ServerHost, pos: [i32; 3], nbt: &mut Compound, filters: &[Filter], s: Settings) -> bool {
    let f = facing(host, pos);
    let back = offset(pos, cube::opposite(f));
    let front_pos = offset(pos, f);
    let back_face = direction(f);
    // A transporter answers the item capability (its intake slot) but is no home inventory:
    // upstream's transporters offer none.
    if transporter::tier_of(&host.block(back)).is_some() {
        return false;
    }
    let Some((slots, resources)) = home_slots(host, back, back_face) else { return false };
    let front = if transporter::tier_of(&host.block(front_pos)).is_some() {
        if !transporters::has_room(host, front_pos) {
            return false;
        }
        Front::Transporter { at: front_pos, entered: cube::opposite(f) }
    } else {
        Front::Inventory { at: front_pos, face: direction(cube::opposite(f)) }
    };
    let stack_of = |slot: &Slot| resources[slot.index].as_ref().and_then(|r| r.to_stack(slot.count.max(1)));
    // The filters in order, then auto-eject with the default colour. A filter's stack leaves in the filter's
    // colour as it is (none: colourless), only auto-eject uses the default one (`TileEntityLogisticalSorter`), and only travels through
    // transporters of that colour or none.
    let mut requests: Vec<(Vec<sorter::Offer>, u32, Option<u8>)> = Vec::new();
    for filter in filters.iter().filter(|f| f.enabled) {
        let (min, max) = filter.amounts(s.single_item);
        let offers = sorter::request(&slots, min, max, &mut |slot| {
            stack_of(slot).is_some_and(|stack| matches(&*host, filter, &stack, &slot.item))
        });
        requests.push((offers, min, filter.color));
    }
    if s.auto_eject {
        let max = if s.single_item { 1 } else { sorter::ABSOLUTE_MAX };
        let offers = sorter::request(&slots, 1, max, &mut |slot| {
            let Some(stack) = stack_of(slot) else { return false };
            sorter::unfiltered(filters, &mut |f| matches(&*host, f, &stack, &slot.item))
        });
        requests.push((offers, 1, s.color));
    }
    for (offers, min, color) in requests {
        for offer in &offers {
            let Some((slot, _)) = offer.take.first() else { continue };
            let Some(res) = resources[*slot].clone() else { continue };
            // Slots of the same item with other components (damage, enchantments) are a different
            // resource: only the slots that hold this one are taken.
            let same = |i: usize| resources[i].as_ref().and_then(|r| r.to_stack(1)).is_some_and(|s| res.matches(&s));
            let take: Vec<(usize, u32)> = offer.take.iter().copied().filter(|(i, _)| same(*i)).collect();
            let offer = &sorter::Offer { item: offer.item.clone(), total: take.iter().map(|t| t.1).sum(), take };
            if offer.total < min.max(1) {
                continue;
            }
            let target = match (&front, s.round_robin) {
                (Front::Transporter { at, entered }, true) => {
                    let list = transporters::destinations(host, *at, *entered, Some(pos), color);
                    let next = transporter::next_round_robin(&list, read_target(nbt));
                    if next.is_none() {
                        continue;
                    }
                    next
                }
                _ => None,
            };
            if eject(host, pos, back, back_face, &front, offer, &res, min, target, color) > 0 {
                if let Some([x, y, z]) = target {
                    write_string(nbt, ROUND_ROBIN, &format!("{x},{y},{z}"));
                }
                return true;
            }
        }
    }
    false
}

pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent) {
    let pos = event.pos;
    let dimension = host.dimension().to_owned();
    let left = match read_energy(&event.entity.nbt, DELAY) {
        n if n <= 0 => sorter::FIRST_DELAY,
        n => (n - 2).clamp(0, i32::from(sorter::DELAY)) as u8,
    };
    let mut next = left;
    let (filters, s) = load(&event.entity.nbt);
    let powered = host.neighbor_signal(&dimension, pos) > 0;
    let redstone = Redstone::from_index(read_energy(&event.entity.nbt, REDSTONE));
    let was_powered = read_energy(&event.entity.nbt, POWERED) != 0;
    let mut active = host.block_property(pos, "active").as_deref() == Some("true");
    if left == sorter::INACTIVE_AT && active {
        active = false;
        host.set_block_property_at(pos, "active", "false");
    }
    // `canFunction() && delayTicks == 0`: a sorter the redstone mode stops waits at 0.
    if left == 0 && redstone.active(powered, was_powered) {
        if operate(host, pos, &mut event.entity.nbt, &filters, s) {
            active = true;
            host.set_block_property_at(pos, "active", "true");
        }
        next = sorter::DELAY;
    }
    let e = &mut *event.entity;
    write_int(&mut e.nbt, POWERED, powered as i32);
    write_int(&mut e.nbt, DELAY, i32::from(next) + 1);
    let scroll = sorter::clamp_scroll(read_energy(&e.nbt, SCROLL).max(0) as usize, filters.len());
    let data = sorter::menu_data(&s, &filters, scroll, active, redstone.index());
    if e.data != data {
        e.data = data;
    }
}

/// The filter text the item on the cursor gives a filter of `kind` (`current`: the row's text,
/// for cycling tags).
fn text_from(host: &dyn mod_api::Host, stack: &ItemStack, kind: Kind, current: Option<&str>) -> Option<String> {
    let id = compat::item_id(host, stack);
    match kind {
        Kind::Item => Some(id),
        Kind::Mod => Some(sorter::namespace(&id).to_owned()),
        Kind::Tag => {
            let tags: Vec<&str> = dictionary_tags::ITEM_TAGS
                .iter()
                .copied()
                .filter(|t| host.server_item_in_tag(stack, t).unwrap_or(false))
                .collect();
            sorter::next_tag(&tags, current).map(str::to_owned)
        }
    }
}

pub(super) fn button(host: &mut dyn ServerHost, event: &mut MenuButtonEvent) {
    let Some(action) = sorter::action_of(event.id) else { return };
    let carried = event.carried.clone();
    let e = &mut *event.entity;
    if action == Action::Global(Global::Redstone, false) || action == Action::Global(Global::Redstone, true) {
        let next = Redstone::from_index(read_energy(&e.nbt, REDSTONE)).next();
        write_int(&mut e.nbt, REDSTONE, next.index());
        if let Some(d) = e.data.get_mut(sorter::DATA_REDSTONE) {
            *d = next.index();
        }
        return;
    }
    let (mut filters, mut s) = load(&e.nbt);
    let mut scroll = sorter::clamp_scroll(read_energy(&e.nbt, SCROLL).max(0) as usize, filters.len());
    let kind = match action {
        Action::Global(Global::NewItem, _) => Some((Kind::Item, None)),
        Action::Global(Global::NewTag, _) => Some((Kind::Tag, None)),
        Action::Global(Global::NewMod, _) => Some((Kind::Mod, None)),
        Action::Row(row, RowButton::Label, _) => filters.get(scroll + row).map(|f| (f.kind, Some(f.text.clone()))),
        _ => None,
    };
    let text = match (kind, carried.as_ref()) {
        (Some((k, current)), Some(stack)) => text_from(host, stack, k, current.as_deref()),
        _ => None,
    };
    if !sorter::apply(&mut filters, &mut s, &mut scroll, action, text.as_deref()) {
        return;
    }
    save(&mut e.nbt, &filters, s);
    write_int(&mut e.nbt, SCROLL, scroll as i32);
    let (_, active) = sorter::settings_of(&e.data);
    let redstone = read_energy(&e.nbt, REDSTONE);
    e.data = sorter::menu_data(&s, &filters, scroll, active, redstone);
}

pub(super) fn click(at: [f32; 2], right: bool) -> Option<i32> {
    sorter::button_at(at, right)
}

/// Turns a newly placed sorter away from an inventory when there is none behind it
/// (`TileEntityLogisticalSorter.onPlace`).
pub(super) fn place(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let f = facing(host, pos);
    let has_items = |host: &mut dyn ServerHost, at: [i32; 3], face: usize| {
        transporter::tier_of(&host.block(at)).is_none()
            && host.level(host.dimension()).and_then(|l| l.capability(host, &mod_api::ITEMS, at, Some(direction(face)))).is_some()
    };
    if has_items(host, offset(pos, cube::opposite(f)), f) {
        return;
    }
    for d in 0..6 {
        if has_items(host, offset(pos, d), cube::opposite(d)) {
            host.set_block_property_at(pos, "facing", cube::DIR_NAMES[cube::opposite(d)]);
            return;
        }
    }
}

/// Title, four filter rows, the controls and the inventory label.
pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent) {
    let [x, y] = event.origin;
    let data = event.data;
    let batch = &mut *event.batch;
    let title = host.screen_title().unwrap_or_else(|| "Logistical Sorter".to_owned());
    host.text(batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    let at = |[rx, ry, w, h]: [f32; 4]| [x + rx, y + ry, w, h];
    let button = |batch: &mut dyn DrawContext, rect: [f32; 4], color: u32, label: &str| {
        let [bx, by, bw, bh] = at(rect);
        host.fill(batch, [bx, by, bw, bh], 0xFF262A2F);
        host.fill(batch, [bx + 1.0, by + 1.0, bw - 2.0, bh - 2.0], color);
        host.text(batch, label, [bx + 2.0, by + (bh - 8.0) / 2.0], 0xFFFFFF, true);
    };
    let on = |b: bool| if b { 0xFF278447 } else { 0xFF6B7075 };
    let color_of = |c: Option<u8>| c.map_or(0xFF3B4045, |c| 0xFF00_0000 | sorter::COLORS[c as usize].2);
    for row in 0..sorter::VISIBLE {
        let Some(f) = sorter::row_of(data, row) else {
            host.fill(batch, at(sorter::row_rect(row)), 0xFF3B4045);
            continue;
        };
        host.fill(batch, at(sorter::row_rect(row)), 0xFF4A4F55);
        let label = format!("{}: {}", f.kind.label(), short(&f.text, 30));
        button(batch, sorter::row_button_rect(row, RowButton::Label), 0xFF4A6FA5, &label);
        button(batch, sorter::row_button_rect(row, RowButton::Enabled), on(f.enabled), if f.enabled { "On" } else { "--" });
        button(batch, sorter::row_button_rect(row, RowButton::Color), color_of(f.color), "");
        button(batch, sorter::row_button_rect(row, RowButton::AllowDefault), on(f.allow_default), "D");
        button(batch, sorter::row_button_rect(row, RowButton::SizeMode), on(f.size_mode), "S");
        button(batch, sorter::row_button_rect(row, RowButton::Min), 0xFF5A7F4F, &f.min.to_string());
        button(batch, sorter::row_button_rect(row, RowButton::Max), 0xFF5A7F4F, &f.max.to_string());
        if f.kind == Kind::Item {
            button(batch, sorter::row_button_rect(row, RowButton::Fuzzy), on(f.fuzzy), "F");
        }
        button(batch, sorter::row_button_rect(row, RowButton::Up), 0xFF6B7075, "^");
        button(batch, sorter::row_button_rect(row, RowButton::Down), 0xFF6B7075, "v");
        button(batch, sorter::row_button_rect(row, RowButton::Delete), 0xFFAF4141, "x");
    }
    button(batch, sorter::SCROLL_UP, 0xFF6B7075, "^");
    button(batch, sorter::SCROLL_DOWN, 0xFF6B7075, "v");
    let (s, active) = sorter::settings_of(data);
    let redstone = Redstone::from_index(data.get(sorter::DATA_REDSTONE).copied().unwrap_or(0));
    for (rect, g) in sorter::CONTROLS {
        let (color, label) = match g {
            Global::NewItem => (0xFF4A6FA5, "+Item".to_owned()),
            Global::NewTag => (0xFF4A6FA5, "+Tag".to_owned()),
            Global::NewMod => (0xFF4A6FA5, "+Mod".to_owned()),
            Global::Redstone => (0xFF6B7075, format!("RS: {}", redstone.label())),
            Global::AutoEject => (on(s.auto_eject), "Auto-eject".to_owned()),
            Global::RoundRobin => (on(s.round_robin), "Rnd rob".to_owned()),
            Global::SingleItem => (on(s.single_item), "Single".to_owned()),
            Global::Color => (color_of(s.color), "Colour".to_owned()),
            Global::ScrollUp | Global::ScrollDown => continue,
        };
        button(batch, rect, color, &label);
    }
    let count = data.get(sorter::DATA_COUNT).copied().unwrap_or(0);
    let status = format!("{count}/{} filters{}", sorter::MAX_FILTERS, if active { "  - sending" } else { "" });
    host.text(batch, &status, [x + 90.0, y + 6.0], 0x404040, false);
    host.text(batch, "Hold an item, click +Item/+Tag/+Mod or a label", [x + 8.0, y + 153.0], 0x555555, false);
    host.text(batch, "Inventory", [x + sorter::INVENTORY_X, y + sorter::INVENTORY_Y - 10.0], 0x404040, false);
}

fn short(text: &str, n: usize) -> String {
    if text.chars().count() <= n {
        return text.to_owned();
    }
    let mut s: String = text.chars().take(n - 1).collect();
    s.push('~');
    s
}
