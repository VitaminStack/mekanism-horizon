//! The host side of QIO (M08): Drive Array, Dashboard, Importer, Exporter and Redstone Adapter,
//! one `special::Block::Qio(Part)` each. The rules (drive limits, insert order, filters, the
//! adapter's output) are Horizon-free in `qio.rs`; read its header.
//!
//! - A QIO block is bound to a `frequency::Kind::Qio` frequency with the shared frequency panel
//!   (`teleporters.rs`). Drive Arrays report to the registry each tick (`touch`); the others find
//!   the network as the drive arrays active on their frequency in the same dimension.
//! - The drive stacks are the only copy of the contents: `open` reads every drive of the
//!   network's loaded arrays, `store` writes back each drive that changed in the same tick
//!   (`change_mod_block_entity`), so a drive taken out at any time carries what it holds.
//!   Contents are `minecraft:custom_data.mekanism_qio`, a compound of item id to count (Long).
//! - Dashboard: Horizon's mod screens get only integer menu data, so the item list cannot be
//!   drawn. Instead its 27 slots are a window on the network, as the entangloporter's: every
//!   tick it puts what the slots hold back into the network, then fills them with the current
//!   page (a stack of each type, most first). Taking a stack takes it from the network; putting
//!   a stack in stores it.
//! - Importer/Exporter: Horizon has no simulated extract, so each has a hidden buffer slot for
//!   what could not go back where it came from; nothing is dropped.
//! - Redstone Adapter: `block_signal` may not read the world and its level host cannot name a
//!   state's block, so the tick sets the block's `active` property and records the emitting
//!   adapters' positions (`EMITTING`); `lib.rs` answers from both.

use std::collections::BTreeSet;
use std::sync::Mutex;

use mod_api::{BlockState, ClientHost, Compound, Direction, Flow, Host, ItemStack, LevelHost, ModContainer, ServerHost, Tag};

use crate::compat::{
    self, BlockEntityTickEvent, ContainerAcceptsEvent, HostExt, MenuButtonEvent, NativeScreen, ScreenDrawEvent, ServerExt,
};

use crate::entangloporter::{plain_kind, stack_of};
use crate::frequency::{self as freq, Identity, Kind as FKind, Member};
use crate::qio::{self, Drive, Network};
use crate::{cube, key, read_energy, write_int};
use super::teleporters as tp;

pub const DRIVE_ARRAY: &str = "mekanism:qio_drive_array";
pub const DASHBOARD: &str = "mekanism:qio_dashboard";
pub const IMPORTER: &str = "mekanism:qio_importer";
pub const EXPORTER: &str = "mekanism:qio_exporter";
pub const REDSTONE_ADAPTER: &str = "mekanism:qio_redstone_adapter";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Part {
    DriveArray,
    Dashboard,
    Importer,
    Exporter,
    RedstoneAdapter,
}

pub fn find(block: &str) -> Option<Part> {
    match block {
        DRIVE_ARRAY => Some(Part::DriveArray),
        DASHBOARD => Some(Part::Dashboard),
        IMPORTER => Some(Part::Importer),
        EXPORTER => Some(Part::Exporter),
        REDSTONE_ADAPTER => Some(Part::RedstoneAdapter),
        _ => None,
    }
}

/// The drive contents in a drive stack's custom data.
const ITEMS: &str = "mekanism_qio";
/// Block entity NBT: Dashboard page, Importer/Exporter "without filter" (1/0, missing = default),
/// Redstone Adapter threshold and inversion.
const PAGE: &str = "mekanism_qio_page";
const WITHOUT: &str = "mekanism_qio_without";
const THRESHOLD: &str = "mekanism_qio_threshold";
const INVERTED: &str = "mekanism_qio_inverted";

/// The Dashboard's window: 3 rows of 9.
const VIEW: usize = 27;
/// Importer/Exporter: 9 filter slots (an item in a slot names its type), then the buffer.
const FILTERS: usize = 9;
const BUFFER: usize = 9;
/// How many slots of a neighbouring inventory an Importer scans (as `transporters.rs`; Horizon
/// cannot list another block's slots).
const SCAN_SLOTS: usize = 54;

// Buttons after the frequency panel's (20..24).
const BUTTON_PAGE_PREV: i32 = 30;
const BUTTON_PAGE_NEXT: i32 = 31;
const BUTTON_WITHOUT: i32 = 32;
const BUTTON_MINUS_64: i32 = 33;
const BUTTON_MINUS_1: i32 = 34;
const BUTTON_PLUS_1: i32 = 35;
const BUTTON_PLUS_64: i32 = 36;
const BUTTON_INVERT: i32 = 37;

const PAGE_PREV_RECT: [f32; 4] = [8.0, 88.0, 20.0, 12.0];
const PAGE_NEXT_RECT: [f32; 4] = [148.0, 88.0, 20.0, 12.0];
const WITHOUT_RECT: [f32; 4] = [8.0, 120.0, 120.0, 14.0];
const ADAPTER_RECTS: [([f32; 4], i32, &str); 5] = [
    ([30.0, 100.0, 24.0, 14.0], BUTTON_MINUS_64, "-64"),
    ([56.0, 100.0, 20.0, 14.0], BUTTON_MINUS_1, "-1"),
    ([78.0, 100.0, 20.0, 14.0], BUTTON_PLUS_1, "+1"),
    ([100.0, 100.0, 24.0, 14.0], BUTTON_PLUS_64, "+64"),
    ([128.0, 100.0, 40.0, 14.0], BUTTON_INVERT, "Invert"),
];

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn menu(part: Part) -> &'static str {
    match part {
        Part::DriveArray => DRIVE_ARRAY,
        Part::Dashboard => DASHBOARD,
        Part::Importer => IMPORTER,
        Part::Exporter => EXPORTER,
        Part::RedstoneAdapter => REDSTONE_ADAPTER,
    }
}

fn slots(part: Part) -> usize {
    match part {
        Part::DriveArray => qio::DRIVE_SLOTS,
        Part::Dashboard => VIEW,
        Part::Importer | Part::Exporter => FILTERS + 1,
        Part::RedstoneAdapter => 1,
    }
}

/// No slot is reachable from outside (hoppers, transporters): the menu is the only way in.
pub fn container(part: Part) -> ModContainer {
    ModContainer {
        slots: slots(part),
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        menu: Some(menu(part).to_owned()),
    }
}

/// The Drive Array takes only drives; the buffer slot takes nothing from players.
pub fn accepts(event: &ContainerAcceptsEvent<'_>, part: Part) -> Flow {
    let refuse = match part {
        // `can_place_item` hands no host: the id comes from the registry table.
        Part::DriveArray => compat::item_id_hostless(event.stack).and_then(qio::drive_tier).is_none(),
        Part::Importer | Part::Exporter => event.slot == BUFFER,
        _ => false,
    };
    if refuse { Flow::Cancel } else { Flow::Continue }
}

pub fn screen(part: Part) -> NativeScreen {
    let (height, inventory_y, slots): (f32, f32, Vec<Option<[f32; 2]>>) = match part {
        Part::DriveArray => (242.0, 160.0, (0..qio::DRIVE_SLOTS).map(|i| Some([34.0 + 18.0 * (i % 6) as f32, 100.0 + 18.0 * (i / 6) as f32])).collect()),
        Part::Dashboard => (258.0, 176.0, (0..VIEW).map(|i| Some([8.0 + 18.0 * (i % 9) as f32, 104.0 + 18.0 * (i / 9) as f32])).collect()),
        Part::Importer | Part::Exporter => (
            228.0,
            146.0,
            (0..FILTERS).map(|i| Some([8.0 + 18.0 * i as f32, 100.0])).chain([Some([152.0, 120.0])]).collect(),
        ),
        Part::RedstoneAdapter => (228.0, 146.0, vec![Some([8.0, 100.0])]),
    };
    NativeScreen {
        width: 176.0,
        height,
        slots,
        inventory_y,
        inventory_x: 8.0,
        own_labels: true,
        own_background: false,
        ..Default::default()
    }
}

// --- the network: the drives of the bound frequency's loaded drive arrays ---

/// Two bindings name the same frequency (a public one ignores the owner).
fn same(a: &Identity, b: &Identity) -> bool {
    a.name == b.name && a.public == b.public && (a.public || a.owner == b.owner)
}

fn read_drive(tier: &'static qio::DriveTier, stack: &ItemStack) -> Drive {
    let pairs = compat::custom_data(stack)
        .and_then(|d| match d.get(&key(&d, ITEMS)) {
            Some(Tag::Compound(c)) => Some(
                c.iter()
                    .filter_map(|(k, v)| {
                        let n = match v {
                            Tag::Long(n) => *n,
                            Tag::Int(n) => i64::from(*n),
                            _ => return None,
                        };
                        (n > 0).then(|| (k.to_string_lossy(), n as u64))
                    })
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .unwrap_or_default();
    Drive::load(tier, pairs)
}

/// The drive stack holding `drive` (an empty drive carries no data).
fn drive_stack(host: &dyn Host, drive: &Drive) -> Option<ItemStack> {
    let id = drive.tier.item;
    let entries: Vec<String> = drive.pairs().map(|(item, n)| format!("{item:?}:{n}L")).collect();
    let text = if entries.is_empty() {
        format!("{{id:{id:?},count:1}}")
    } else {
        format!("{{id:{id:?},count:1,components:{{\"minecraft:custom_data\":{{{ITEMS}:{{{}}}}}}}}}", entries.join(","))
    };
    host.item_from_snbt(&text)
}

pub(super) struct Net {
    /// Where each drive of `net` sits: the array and its slot, in `dimension`.
    at: Vec<([i32; 3], usize)>,
    dimension: String,
    pub(super) net: Network,
    before: Network,
}

/// The network of the frequency `nbt` is bound to, if it is bound to an existing one.
fn open(host: &mut dyn ServerHost, nbt: &Compound) -> Option<Net> {
    let id = tp::bound(nbt, FKind::Qio)?;
    let dimension = host.dimension();
    open_in(host, &id, dimension)
}

/// The network of frequency `id` as seen from the loaded level `dimension`, if the frequency exists.
pub(super) fn open_in(host: &mut dyn ServerHost, id: &Identity, dimension: &str) -> Option<Net> {
    let id = id.clone();
    let members = tp::with(host, |s, now| {
        s.registry.get(&id)?;
        Some(s.registry.active(&id, now, tp::ACTIVE_MS))
    })?;
    let mut net = Network::default();
    let mut at = Vec::new();
    for m in members.into_iter().filter(|m| m.dimension == dimension) {
        // The registry lags behind a broken or rebound array: check the block itself.
        let Some(e) = host.mod_block_entity_in(dimension, m.pos) else { continue };
        if e.id != DRIVE_ARRAY || !tp::bound(&e.nbt, FKind::Qio).is_some_and(|b| same(&b, &id)) {
            continue;
        }
        for (slot, stack) in e.items.iter().enumerate().take(qio::DRIVE_SLOTS) {
            let Some(stack) = stack else { continue };
            let Some(tier) = qio::drive_tier(&compat::item_id(&*host, stack)) else { continue };
            net.drives.push(read_drive(tier, stack));
            at.push((m.pos, slot));
        }
    }
    Some(Net { at, dimension: dimension.to_owned(), before: net.clone(), net })
}

/// Writes back every drive that changed.
pub(super) fn store(host: &mut dyn ServerHost, n: &Net) {
    for (i, drive) in n.net.drives.iter().enumerate() {
        if *drive == n.before.drives[i] {
            continue;
        }
        let Some(stack) = drive_stack(host, drive) else { continue };
        let (pos, slot) = n.at[i];
        // `stack` is a stack of `drive.tier.item`.
        host.change_mod_block_entity_in(&n.dimension, pos, &mut |m| {
            let holds = m.items.get(slot).and_then(|s| s.as_ref()).is_some_and(|s| s.same_item(&stack));
            if holds {
                m.items[slot] = Some(stack.clone());
            }
        });
    }
}

/// Puts `stack` into the network; what did not fit.
pub(super) fn absorb(host: &dyn Host, n: &mut Net, stack: ItemStack) -> Option<ItemStack> {
    let Some(id) = plain_kind(host, &stack) else { return Some(stack) };
    let put = n.net.insert(&id, u64::from(stack.count())) as u32;
    stack.shrink(put)
}

fn stats(net: Option<&Network>) -> Vec<i32> {
    let (count, capacity, types, type_capacity) =
        net.map_or((0, 0, 0, 0), |n| (n.count(), n.capacity(), n.types() as u64, n.type_capacity() as u64));
    [count, capacity, types, type_capacity].into_iter().flat_map(qio::encode48).collect()
}

fn set_data(event: &mut BlockEntityTickEvent, data: Vec<i32>) {
    if event.entity.data != data {
        event.entity.data = data;
    }
}

fn ensure_slots(event: &mut BlockEntityTickEvent, part: Part) {
    if event.entity.items.len() < slots(part) {
        event.entity.items.resize(slots(part), None);
    }
}

pub fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, part: Part) {
    ensure_slots(event, part);
    let mut data = tp::panel_data(&event.entity.nbt, FKind::Qio).to_vec();
    match part {
        Part::DriveArray => {
            if let Some(id) = tp::bound(&event.entity.nbt, FKind::Qio) {
                let me = Member::new(host.dimension(), event.pos);
                tp::with(host, |s, now| s.registry.touch(&id, &me, now));
            }
            // Its own drives (Mekanism's array shows each drive's state).
            let own = Network {
                drives: event
                    .entity
                    .items
                    .iter()
                    .flatten()
                    .filter_map(|s| qio::drive_tier(&compat::item_id(&*host, s)).map(|t| read_drive(t, s)))
                    .collect(),
            };
            data.extend(stats(Some(&own)));
        }
        Part::Dashboard => dashboard(host, event, &mut data),
        Part::Importer | Part::Exporter => {
            let without = without_filter(&event.entity.nbt, part);
            data.push(i32::from(without));
            if super::multiblocks::game_time(host).rem_euclid(qio::TRANSFER_DELAY) == 0 {
                if part == Part::Importer { import(host, event, without) } else { export(host, event, without) }
            }
        }
        Part::RedstoneAdapter => adapter(host, event, &mut data),
    }
    if part != Part::RedstoneAdapter {
        let online = tp::bound(&event.entity.nbt, FKind::Qio)
            .is_some_and(|id| tp::with(host, |s, _| s.registry.get(&id).is_some()));
        set_active(host, event.pos, online);
    }
    set_data(event, data);
}

/// The block's `active` property (its online/emitting model); whether it changed.
fn set_active(host: &mut dyn ServerHost, pos: [i32; 3], on: bool) -> bool {
    let want = if on { "true" } else { "false" };
    if host.block_property(pos, "active").as_deref() == Some(want) {
        return false;
    }
    host.set_block_property_at(pos, "active", want);
    true
}

// --- Dashboard ---

/// Data: panel (4), page, pages, then `stats` (12).
fn dashboard(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, data: &mut Vec<i32>) {
    let Some(mut n) = open(host, &event.entity.nbt) else {
        data.extend([0, 1]);
        data.extend(stats(None));
        return;
    };
    for slot in 0..VIEW {
        if let Some(stack) = event.entity.items[slot].take() {
            event.entity.items[slot] = absorb(host, &mut n, stack);
        }
    }
    let list = n.net.list();
    let pages = qio::pages(list.len(), VIEW);
    let page = (read_energy(&event.entity.nbt, PAGE).max(0) as usize).min(pages - 1);
    let free: Vec<usize> = (0..VIEW).filter(|&i| event.entity.items[i].is_none()).collect();
    for ((id, _), slot) in list.iter().skip(page * VIEW).take(VIEW).zip(free) {
        let max = host.max_stack(id).map_or(64, u64::from);
        let got = n.net.extract(id, max);
        match stack_of(host, id, got as i64, &[]) {
            Some(stack) if got > 0 => event.entity.items[slot] = Some(stack),
            // An id the game no longer knows stays stored.
            _ => {
                n.net.insert(id, got);
            }
        }
    }
    store(host, &n);
    data.extend([page as i32, pages as i32]);
    data.extend(stats(Some(&n.net)));
}

// --- Importer / Exporter ---

fn without_filter(nbt: &Compound, part: Part) -> bool {
    match nbt.get(&key(nbt, WITHOUT)) {
        Some(Tag::Int(v)) => *v != 0,
        // `DEFAULT_IMPORT_WITHOUT_FILTER` true, `DEFAULT_EXPORT_WITHOUT_FILTER` false.
        _ => part == Part::Importer,
    }
}

fn filters(host: &dyn Host, items: &[Option<ItemStack>]) -> Vec<String> {
    items.iter().take(FILTERS).flatten().map(|s| compat::item_id(host, s)).collect()
}

/// The inventory behind the block (`worldPosition.relative(direction.getOpposite())`) and its
/// face that touches the block.
fn back(host: &dyn Host, pos: [i32; 3]) -> ([i32; 3], Direction) {
    let facing = crate::facing(host, pos);
    (crate::offset(pos, cube::opposite(facing)), Direction::ALL[facing])
}

/// `TileEntityQIOImporter.tryImport`, one type per transfer: the buffer first, else the last
/// slot of the inventory behind that has anything, up to `transit` items.
fn import(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, without: bool) {
    let filters = filters(&*host, &event.entity.items);
    let (at, face) = back(host, event.pos);
    if let Some(stack) = event.entity.items[BUFFER].take() {
        let passes = plain_kind(host, &stack).is_some_and(|id| qio::passes(&filters, without, &id));
        let rest = match open(host, &event.entity.nbt).filter(|_| passes) {
            Some(mut n) => {
                let rest = absorb(host, &mut n, stack);
                store(host, &n);
                rest
            }
            None => host.insert_item(at, face, stack),
        };
        event.entity.items[BUFFER] = rest.filter(|s| s.count() > 0);
        return;
    }
    let Some(mut n) = open(host, &event.entity.nbt) else { return };
    if n.net.count() >= n.net.capacity() {
        return;
    }
    let (max_count, _) = qio::transit(0);
    let dimension = host.dimension().to_owned();
    for slot in (0..SCAN_SLOTS).rev() {
        let Some(stack) = host.extract_item(&dimension, at, face, slot, max_count).filter(|s| s.count() > 0) else { continue };
        let passes = plain_kind(host, &stack).is_some_and(|id| qio::passes(&filters, without, &id));
        let rest = if passes { absorb(host, &mut n, stack) } else { Some(stack) };
        // What the network refused goes back; what the inventory refuses waits in the buffer.
        let left = rest.and_then(|r| host.insert_item(at, face, r)).filter(|s| s.count() > 0);
        if left.is_some() {
            event.entity.items[BUFFER] = left;
            break;
        }
        if passes {
            break;
        }
    }
    store(host, &n);
}

/// `TileEntityQIOExporter`, one type per transfer: the buffer first, else the first filtered (or,
/// without filters and with the switch on, the most stored) type, up to `transit` items and one
/// stack. What the inventory refuses goes back to the network, else into the buffer.
fn export(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, without: bool) {
    let filters = filters(&*host, &event.entity.items);
    let (at, face) = back(host, event.pos);
    if let Some(stack) = event.entity.items[BUFFER].take() {
        event.entity.items[BUFFER] = host.insert_item(at, face, stack).filter(|s| s.count() > 0);
        return;
    }
    let Some(mut n) = open(host, &event.entity.nbt) else { return };
    let (max_count, _) = qio::transit(0);
    let next = {
        let host: &dyn Host = &*host;
        qio::export_next(&n.net, &filters, without, u64::from(max_count), |id| host.max_stack(id).map_or(64, u64::from))
    };
    let Some((id, count)) = next else { return };
    let got = n.net.extract(&id, count);
    match stack_of(host, &id, got as i64, &[]) {
        Some(stack) => {
            if let Some(rest) = host.insert_item(at, face, stack).filter(|s| s.count() > 0) {
                event.entity.items[BUFFER] = absorb(host, &mut n, rest);
            }
        }
        None => {
            n.net.insert(&id, got);
        }
    }
    store(host, &n);
}

// --- Redstone Adapter ---

/// Data: panel (4), threshold (3), inverted, stored (3), emitting.
fn adapter(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, data: &mut Vec<i32>) {
    let threshold = read_energy(&event.entity.nbt, THRESHOLD).max(0) as u64;
    let inverted = read_energy(&event.entity.nbt, INVERTED) != 0;
    let target = event.entity.items[0].as_ref().map(|s| compat::item_id(&*host, s));
    let stored = match (&target, open(host, &event.entity.nbt)) {
        (Some(id), Some(n)) => n.net.stored(id),
        _ => 0,
    };
    let emit = qio::emits(stored, threshold, inverted);
    let mut emitting = EMITTING.lock().unwrap_or_else(|e| e.into_inner());
    if emit { emitting.insert(event.pos) } else { emitting.remove(&event.pos) };
    drop(emitting);
    if set_active(host, event.pos, emit) {
        let dimension = host.dimension().to_owned();
        host.update_signal_neighbors(&dimension, event.pos);
    }
    data.extend(qio::encode48(threshold));
    data.push(i32::from(inverted));
    data.extend(qio::encode48(stored));
    data.push(i32::from(emit));
}

/// Positions of the emitting Redstone Adapters, in any dimension (not saved: each adapter's tick
/// fills it again after loading).
static EMITTING: Mutex<BTreeSet<[i32; 3]>> = Mutex::new(BTreeSet::new());

/// Whether the block `state` at `pos` is an emitting Redstone Adapter: an adapter emits there and
/// the state's `active` is true (which also rules out another block in another dimension).
pub fn emitting(level: &dyn LevelHost, pos: [i32; 3], state: BlockState) -> bool {
    level.state_with_property(state, "active", "true") == Some(state)
        && EMITTING.lock().unwrap_or_else(|e| e.into_inner()).contains(&pos)
}

// --- buttons, clicks, drawing ---

pub fn click(part: Part, at: [f32; 2]) -> Option<i32> {
    if let Some(id) = tp::panel_click(at) {
        return Some(id);
    }
    match part {
        Part::Dashboard => [(PAGE_PREV_RECT, BUTTON_PAGE_PREV), (PAGE_NEXT_RECT, BUTTON_PAGE_NEXT)]
            .into_iter()
            .find(|(r, _)| inside(*r, at))
            .map(|(_, id)| id),
        Part::Importer | Part::Exporter => inside(WITHOUT_RECT, at).then_some(BUTTON_WITHOUT),
        Part::RedstoneAdapter => ADAPTER_RECTS.iter().find(|(r, _, _)| inside(*r, at)).map(|(_, id, _)| *id),
        Part::DriveArray => None,
    }
}

pub fn button(host: &mut dyn ServerHost, event: &mut MenuButtonEvent, part: Part) {
    let pages = event.entity.data.get(5).copied().unwrap_or(1).max(1);
    let nbt = &mut event.entity.nbt;
    match event.id {
        freq::BUTTON_PREV..=freq::BUTTON_DELETE => tp::panel_button(host, nbt, FKind::Qio, event.id),
        BUTTON_PAGE_PREV | BUTTON_PAGE_NEXT if part == Part::Dashboard => {
            let page = read_energy(nbt, PAGE).max(0);
            let next = if event.id == BUTTON_PAGE_NEXT { (page + 1).min(pages - 1) } else { (page - 1).max(0) };
            write_int(nbt, PAGE, next);
        }
        BUTTON_WITHOUT if matches!(part, Part::Importer | Part::Exporter) => {
            let on = without_filter(nbt, part);
            write_int(nbt, WITHOUT, i32::from(!on));
        }
        BUTTON_MINUS_64..=BUTTON_PLUS_64 if part == Part::RedstoneAdapter => {
            let step = match event.id {
                BUTTON_MINUS_64 => -64,
                BUTTON_MINUS_1 => -1,
                BUTTON_PLUS_1 => 1,
                _ => 64,
            };
            let t = read_energy(nbt, THRESHOLD).max(0);
            write_int(nbt, THRESHOLD, t.saturating_add(step).max(0));
        }
        BUTTON_INVERT if part == Part::RedstoneAdapter => {
            let inverted = read_energy(nbt, INVERTED) != 0;
            write_int(nbt, INVERTED, i32::from(!inverted));
        }
        _ => {}
    }
}

fn button_box(host: &dyn Host, event: &mut ScreenDrawEvent, rect: [f32; 4], label: &str) {
    let [x, y] = event.origin;
    let [bx, by, w, h] = rect;
    host.fill(event.batch, [x + bx, y + by, w, h], 0xFF262A2F);
    host.fill(event.batch, [x + bx + 1.0, y + by + 1.0, w - 2.0, h - 2.0], 0xFF6B7075);
    host.text(event.batch, label, [x + bx + 4.0, y + by + 2.0], 0xFFFFFF, true);
}

fn stats_lines(d: &[i32]) -> [String; 2] {
    let at = |i: usize| qio::decode48(d.get(i..).unwrap_or(&[]));
    [
        format!("Items: {} / {}", cube::si(at(0) as i64), cube::si(at(3) as i64)),
        format!("Types: {} / {}", at(6), at(9)),
    ]
}

pub fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent, part: Part) {
    let [x, y] = event.origin;
    let fallback = match part {
        Part::DriveArray => "QIO Drive Array",
        Part::Dashboard => "QIO Dashboard",
        Part::Importer => "QIO Importer",
        Part::Exporter => "QIO Exporter",
        Part::RedstoneAdapter => "QIO Redstone Adapter",
    };
    let title = host.screen_title().unwrap_or_else(|| fallback.to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    tp::draw_panel(host, event, "QIO");
    let data: Vec<i32> = event.data.to_vec();
    let d = |i: usize| data.get(i).copied().unwrap_or(0);
    let line = |event: &mut ScreenDrawEvent, text: &str, ty: f32| host.text(event.batch, text, [x + 8.0, y + ty], 0x404040, false);
    match part {
        Part::DriveArray => {
            let [a, b] = stats_lines(data.get(4..).unwrap_or(&[]));
            line(event, &a, 138.0);
            line(event, &b, 149.0);
        }
        Part::Dashboard => {
            let [a, b] = stats_lines(data.get(6..).unwrap_or(&[]));
            line(event, &format!("Page {} / {}", d(4) + 1, d(5).max(1)), 90.0);
            line(event, &format!("{a}   {b}"), 162.0);
            button_box(host, event, PAGE_PREV_RECT, "<");
            button_box(host, event, PAGE_NEXT_RECT, ">");
        }
        Part::Importer | Part::Exporter => {
            line(event, "Filters", 90.0);
            let label = format!("Without filter: {}", if d(4) != 0 { "On" } else { "Off" });
            button_box(host, event, WITHOUT_RECT, &label);
        }
        Part::RedstoneAdapter => {
            let threshold = qio::decode48(data.get(4..).unwrap_or(&[]));
            let stored = qio::decode48(data.get(8..).unwrap_or(&[]));
            line(event, &format!("Threshold: {threshold}{}", if d(7) != 0 { " (inverted)" } else { "" }), 120.0);
            line(event, &format!("Stored: {stored}   Output: {}", if d(11) != 0 { "On" } else { "Off" }), 131.0);
            for (rect, _, label) in ADAPTER_RECTS {
                button_box(host, event, rect, label);
            }
        }
    }
    host.text(event.batch, "Inventory", [x + 8.0, y + screen(part).inventory_y - 11.0], 0x404040, false);
}

// --- breaking ---

/// A broken Drive Array leaves the network (its drives drop with their contents); a broken
/// Dashboard first gives its window back, so only what the network has no room for drops.
pub fn destroy(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let Some(entity) = host.mod_block_entity(pos) else { return };
    match find(&entity.id) {
        Some(Part::DriveArray) => tp::forget(host, pos),
        Some(Part::RedstoneAdapter) => {
            EMITTING.lock().unwrap_or_else(|e| e.into_inner()).remove(&pos);
        }
        Some(Part::Dashboard) => {
            let Some(mut n) = open(host, &entity.nbt) else { return };
            let left: Vec<Option<ItemStack>> =
                entity.items.iter().cloned().map(|s| s.and_then(|s| absorb(host, &mut n, s))).collect();
            store(host, &n);
            host.change_mod_block_entity(pos, &mut |m| {
                m.items = left.clone();
            });
        }
        _ => {}
    }
}
