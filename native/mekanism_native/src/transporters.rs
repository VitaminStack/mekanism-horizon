//! The host side of the Logistical, Restrictive and Diversion Transporters
//! (M08): the container, the tick, the arms and the clicks. The rules, values
//! and routing are Horizon-free in `transporter.rs`; read its header for what is
//! and is not ported.
//!
//! A transporter is a block entity whose container has eight slots: slot 0 is
//! the intake (what a hopper, a Logistical Sorter or `insert_item` puts in; only
//! this slot is reachable from outside), slots 1..8 hold the stacks in transit.
//! Their progress, entry side and origin are saved next to them (`mekanism_transit`),
//! so nothing is lost on save, load or chunk unload, and a broken transporter
//! spills its slots like any container.
//!
//! A stack moves on only when the next holder has taken it: into the next
//! transporter by `change_mod_block_entity` (its free slot, the progress over 100
//! carried), into an inventory by `insert_item` (what comes back stays).
//! Horizon has no call that lists another block's slots (`container_slots` is not
//! on `Host`), so pulling from an inventory scans its slots with `extract_item`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use mod_api::{Compound, Direction, ItemStack, ModContainer, ServerHost, Tag, Text};

use crate::compat::{BlockEntityTickEvent, HostExt, ModBlockEntity, ServerExt};

use crate::transporter::{self, Action, Cell, Connection, Graph, Link, PathCache, Pos, Sides, Tier, Transit, Variant};
use crate::{cube, key, offset};

/// Slot 0 takes what is put in; slots 1.. hold what travels.
pub(super) const SLOTS: usize = 8;
const MODES: &str = "mekanism_modes";
const DIVERSION: &str = "mekanism_diversion";
const TRANSIT: &str = "mekanism_transit";
/// Per slot `[set, x, y, z]`: a Logistical Sorter's round-robin destination (`Transit::target`).
/// Apart from `TRANSIT`, so saves without it read as before.
const TARGET: &str = "mekanism_transit_target";
/// Per slot one byte, the stack's colour (0 none, else index + 1; `Transit::color`). Left out when
/// no stack has one.
const STACK_COLOR: &str = "mekanism_transit_color";
/// The transporter's own colour (`LogisticalTransporter.color`): an int, 0 none, else index + 1.
const COLOR: &str = "mekanism_color";
/// Ticks between two pulls of a Pull side (the scan of a neighbour's slots is not free).
const PULL_TICKS: u8 = 10;
/// The most slots of a neighbour scanned for one pull (a double chest).
const SCAN_SLOTS: usize = 54;

/// Ticks until each transporter may pull next (not saved).
static PULL: Mutex<Option<HashMap<(String, Pos), u8>>> = Mutex::new(None);

/// The path caches, one per dimension (`transporter::PathCache`, upstream's `PathfinderCache`).
static CACHES: Mutex<Option<HashMap<String, PathCache>>> = Mutex::new(None);
/// Counts topology changes: a cache taken out for a tick is only put back if none happened since.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Every cached route is dropped: a block was replaced, a chunk loaded or unloaded, a world closed,
/// or a transporter's sides or colour or a machine's strict input changed.
pub(super) fn topology_changed() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut guard) = CACHES.lock() {
        if let Some(map) = guard.as_mut() {
            map.clear();
        }
    }
}

/// A chunk of `dimension` loaded or unloaded: that dimension's cache is dropped. If no cache is
/// kept under that spelling of the dimension (the events and `host.dimension()` are not shown to
/// spell it alike), every cache is dropped instead, as `topology_changed` does.
pub(super) fn chunk_changed(dimension: &str) {
    GENERATION.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut guard) = CACHES.lock() {
        if let Some(map) = guard.as_mut() {
            if map.remove(dimension).is_none() {
                map.clear();
            }
        }
    }
}

/// A block changed (`lib.rs` `block_changed`): only another block matters, a state change (an arm
/// drawn, a machine turning on) changes no route.
pub(super) fn block_changed(replaced: bool) {
    if replaced {
        topology_changed();
    }
}

fn direction(dir: usize) -> Direction {
    Direction::ALL[dir]
}

/// Slot 0 for the outside, every side.
pub(super) fn container() -> ModContainer {
    ModContainer {
        slots: SLOTS,
        faces: std::array::from_fn(|_| vec![0]),
        inputs: vec![0],
        outputs: Vec::new(),
        menu: None,
    }
}

fn read_bytes(nbt: &Compound, name: &'static str) -> Vec<u8> {
    match nbt.get(&key(nbt, name)) {
        Some(Tag::ByteArray(b)) => b.clone(),
        _ => Vec::new(),
    }
}

fn read_sides(nbt: &Compound) -> Sides {
    Sides::from_bytes(&read_bytes(nbt, MODES), &read_bytes(nbt, DIVERSION))
}

fn write_tag(nbt: &mut Compound, name: &'static str, tag: Tag) {
    let k = key(nbt, name);
    if nbt.get(&k) != Some(&tag) {
        nbt.insert(k, tag);
    }
}

fn read_color(nbt: &Compound) -> Option<u8> {
    match nbt.get(&key(nbt, COLOR)) {
        Some(Tag::Int(v)) => i8::try_from(*v).ok().and_then(transporter::color_from_byte),
        _ => None,
    }
}

fn write_color(nbt: &mut Compound, color: Option<u8>) {
    let k = key(nbt, COLOR);
    match color {
        Some(_) => write_tag(nbt, COLOR, Tag::Int(i32::from(transporter::color_to_byte(color)))),
        None => {
            nbt.remove(&k);
        }
    }
}

fn write_sides(nbt: &mut Compound, sides: &Sides) {
    let (connection, diversion) = sides.to_bytes();
    write_tag(nbt, MODES, Tag::ByteArray(connection.to_vec()));
    write_tag(nbt, DIVERSION, Tag::ByteArray(diversion.to_vec()));
}

/// The transit state of every slot (index 0 unused); a stack without a saved
/// state (an old save, an edited one) starts fresh.
fn read_transit(m_nbt: &Compound, items: &[Option<ItemStack>]) -> Vec<Transit> {
    let saved: &[i32] = match m_nbt.get(&key(m_nbt, TRANSIT)) {
        Some(Tag::IntArray(v)) => v,
        _ => &[],
    };
    let targets: &[i32] = match m_nbt.get(&key(m_nbt, TARGET)) {
        Some(Tag::IntArray(v)) => v,
        _ => &[],
    };
    let mut all: Vec<Transit> = (0..SLOTS)
        .map(|i| match saved.chunks(Transit::INTS).nth(i) {
            Some(c) if c.len() == Transit::INTS && items.get(i).is_some_and(|s| s.is_some()) => {
                let mut t = Transit::from_ints(c);
                t.target = match targets.chunks(4).nth(i) {
                    Some(&[1, x, y, z]) => Some([x, y, z]),
                    _ => None,
                };
                t
            }
            _ => Transit::fresh(None, None),
        })
        .collect();
    transporter::colors_from_bytes(&mut all, &read_bytes(m_nbt, STACK_COLOR));
    // A slot without a stack keeps no state, so no colour either.
    for (t, item) in all.iter_mut().zip(items) {
        if item.is_none() {
            t.color = None;
        }
    }
    all
}

fn write_transit(nbt: &mut Compound, transit: &[Transit]) {
    let flat: Vec<i32> = transit.iter().flat_map(|t| t.to_ints()).collect();
    write_tag(nbt, TRANSIT, Tag::IntArray(flat));
    match transporter::colors_to_bytes(transit) {
        Some(bytes) => write_tag(nbt, STACK_COLOR, Tag::ByteArray(bytes)),
        None => {
            let k = key(nbt, STACK_COLOR);
            nbt.remove(&k);
        }
    }
    if transit.iter().any(|t| t.target.is_some()) {
        let targets: Vec<i32> = transit
            .iter()
            .flat_map(|t| t.target.map_or([0; 4], |[x, y, z]| [1, x, y, z]))
            .collect();
        write_tag(nbt, TARGET, Tag::IntArray(targets));
    } else {
        let k = key(nbt, TARGET);
        nbt.remove(&k);
    }
}

fn free_slot(items: &[Option<ItemStack>]) -> Option<usize> {
    (1..SLOTS).find(|&i| items.get(i).is_none_or(|s| s.is_none()))
}

/// A graph read from the world as it is this tick.
struct World<'a> {
    host: &'a mut dyn ServerHost,
    cache: HashMap<Pos, Cell>,
}

impl Graph for World<'_> {
    /// Strict input (`TransporterUtils.canInsert`): a machine whose strict input is on wants the
    /// colour set for the side the stack enters by.
    fn takes(&mut self, inv: Pos, side: usize, color: Option<u8>) -> bool {
        let Some(crate::Kind::Machine(_) | crate::Kind::Factory(_)) = crate::kind(&self.host.block(inv)) else { return true };
        let Some(m) = self.host.mod_block_entity(inv) else { return true };
        let strict = crate::sideconfigs::strict(&m.nbt);
        if !strict.strict {
            return true;
        }
        let rel = cube::relative(side, crate::facing(&*self.host, inv));
        strict.accepts(rel, color)
    }

    fn at(&mut self, pos: Pos) -> Cell {
        if let Some(c) = self.cache.get(&pos) {
            return *c;
        }
        let block = self.host.block(pos);
        let cell = if let Some(t) = transporter::tier_of(&block) {
            let entity = self.host.mod_block_entity(pos);
            let sides = entity.as_ref().map(|m| read_sides(&m.nbt)).unwrap_or_default();
            let color = entity.as_ref().and_then(|m| read_color(&m.nbt));
            let dimension = self.host.dimension().to_owned();
            let powered = t.variant == Variant::Diversion && self.host.neighbor_signal(&dimension, pos) > 0;
            Cell::Transporter(Link::of(t, &sides, powered).colored(color))
        } else if transporter::is_inventory_block(&block) {
            Cell::Inventory
        } else {
            Cell::Empty
        };
        self.cache.insert(pos, cell);
        cell
    }
}

/// Gives the stack to the transporter at `to`, which it enters by `entered`.
/// False when that block has no room (or is not a transporter).
fn receive(host: &mut dyn ServerHost, to: Pos, entered: usize, stack: &ItemStack, transit: &Transit) -> bool {
    let mut taken = false;
    let max = host.max_stack_size(stack.item()).unwrap_or(64).max(1);
    host.change_mod_block_entity(to, &mut |m: &mut ModBlockEntity| {
        if transporter::tier_of(&m.id).is_none() {
            return;
        }
        m.items.resize(SLOTS, None);
        let mut all = read_transit(&m.nbt, &m.items);
        let arrived = transporter::arrived(transit, entered);
        // Stack merging: onto a stack already here that goes the same way (same item, colour,
        // entry side, origin and target), if all of it fits; the stack keeps its own progress.
        let joined = (1..SLOTS).find(|&i| {
            m.items[i].as_ref().is_some_and(|have| {
                have.is_stackable_with(stack)
                    && transporter::mergeable(&all[i], &arrived)
                    && transporter::merged_count(have.count(), stack.count(), max).is_some()
            })
        });
        if let Some(i) = joined {
            let mut more = m.items[i].clone().unwrap();
            let n = more.count() + stack.count();
            if more.set_count(n).is_ok() {
                m.items[i] = Some(more);
                taken = true;
            }
            return;
        }
        let Some(i) = free_slot(&m.items) else { return };
        all[i] = arrived;
        m.items[i] = Some(stack.clone());
        write_transit(&mut m.nbt, &all);
        taken = true;
    });
    taken
}

// ---- For the Logistical Sorter (`sorters.rs`) ----

/// Whether `at` is a transporter with a free slot for one more stack.
pub(super) fn has_room(host: &dyn mod_api::Host, at: Pos) -> bool {
    host.mod_block_entity(at)
        .filter(|m| transporter::tier_of(&m.id).is_some())
        .is_some_and(|m| (1..SLOTS).any(|i| m.items.get(i).is_none_or(|s| s.is_none())))
}

/// The inventories a stack entering the transporter at `at` by its side `entered` (and pulled
/// from `origin`) can reach, cheapest first: the round-robin list.
pub(super) fn destinations(host: &mut dyn ServerHost, at: Pos, entered: usize, origin: Option<Pos>, color: Option<u8>) -> Vec<Pos> {
    let mut world = World { host, cache: HashMap::new() };
    let Cell::Transporter(link) = world.at(at) else { return Vec::new() };
    transporter::destinations(&mut world, at, &link, Some(entered), origin, color)
}

/// Hands `stack` to the transporter at `at`, entering by its side `entered`, pulled from
/// `origin`, in `color` (the sorter's) and, with a round robin, aimed at `target`. False when it
/// has no room.
pub(super) fn send(host: &mut dyn ServerHost, at: Pos, entered: usize, stack: &ItemStack, origin: Option<Pos>, target: Option<Pos>, color: Option<u8>) -> bool {
    let transit = Transit { target, color, ..Transit::fresh(Some(entered), origin) };
    receive(host, at, entered, stack, &transit)
}

/// Takes `tier.pull` items from the first non-empty slot of each Pull side's inventory.
fn pull(host: &mut dyn ServerHost, e: &mut ModBlockEntity, pos: Pos, t: &Tier, sides: &Sides, color: Option<u8>, transit: &mut [Transit]) {
    if !sides.connection.contains(&Connection::Pull) || free_slot(&e.items).is_none() {
        return;
    }
    let place = (host.dimension().to_owned(), pos);
    let due = {
        let mut guard = PULL.lock().unwrap();
        let left = guard.get_or_insert_with(HashMap::new).entry(place.clone()).or_insert(0);
        *left = left.saturating_sub(1);
        if *left == 0 {
            *left = PULL_TICKS;
            true
        } else {
            false
        }
    };
    if !due {
        return;
    }
    for d in 0..6 {
        if sides.connection[d] != Connection::Pull {
            continue;
        }
        let Some(slot) = free_slot(&e.items) else { return };
        let np = offset(pos, d);
        if !transporter::is_inventory_block(&host.block(np)) {
            continue;
        }
        let dimension = place.0.as_str();
        for from in 0..SCAN_SLOTS {
            if let Some(stack) = host.extract_item(dimension, np, direction(cube::opposite(d)), from, t.pull).filter(|s| s.count() > 0) {
                e.items[slot] = Some(stack);
                transit[slot] = Transit { color, ..Transit::fresh(Some(d), Some(np)) };
                break;
            }
        }
    }
}

/// Sets each arm's block state: a side that is on and has a transporter or an
/// inventory beyond it.
fn show_arms(host: &mut dyn ServerHost, pos: Pos, sides: &Sides, color: Option<u8>) {
    for dir in 0..6 {
        let np = offset(pos, dir);
        let block = host.block(np);
        // Two transporters of different colours do not join (`isValidTransmitterBasic`).
        let joins = if transporter::tier_of(&block).is_some() {
            let theirs = host.mod_block_entity(np).and_then(|m| read_color(&m.nbt));
            transporter::colors_join(color, theirs)
        } else {
            transporter::is_inventory_block(&block)
        };
        let on = sides.connection[dir] != Connection::None && joins;
        let want = if on { "true" } else { "false" };
        if host.block_property(pos, cube::DIR_NAMES[dir]).as_deref() != Some(want) {
            host.set_block_property_at(pos, cube::DIR_NAMES[dir], want);
        }
    }
}

pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, t: &'static Tier) {
    let pos = event.pos;
    let sides = read_sides(&event.entity.nbt);
    show_arms(host, pos, &sides, read_color(&event.entity.nbt));
    let e = &mut *event.entity;
    e.items.resize(SLOTS, None);
    let mut transit = read_transit(&e.nbt, &e.items);
    let dimension = host.dimension().to_owned();
    let powered = t.variant == Variant::Diversion && host.neighbor_signal(&dimension, pos) > 0;
    // A stack put in or pulled here takes the transporter's colour (`createInsertStack`).
    let color = read_color(&e.nbt);
    let link = Link::of(t, &sides, powered).colored(color);

    // What was put in goes into a free slot of the line.
    if e.items[0].is_some() {
        if let Some(i) = free_slot(&e.items) {
            e.items[i] = e.items[0].take();
            transit[i] = Transit { color, ..Transit::fresh(None, None) };
        }
    }
    pull(host, e, pos, t, &sides, color, &mut transit);

    let generation = GENERATION.load(Ordering::Relaxed);
    let mut routes = CACHES.lock().ok().and_then(|mut g| g.get_or_insert_with(HashMap::new).remove(&dimension)).unwrap_or_default();
    let mut world = World { host, cache: HashMap::new() };
    for i in 1..SLOTS {
        let Some(stack) = e.items[i].clone() else { continue };
        let action = transporter::advance(&mut transit[i], t.speed, &mut world, pos, &link, Some(&mut routes));
        match action {
            Action::Stay => {}
            Action::Forward(d) => {
                if receive(world.host, offset(pos, d), cube::opposite(d), &stack, &transit[i]) {
                    e.items[i] = None;
                } else {
                    transporter::refused(&mut transit[i], action, Some(pos));
                }
            }
            Action::Deliver(d) => {
                let rest = world.host.insert_item(offset(pos, d), direction(cube::opposite(d)), stack.clone()).filter(|s| s.count() > 0);
                if let Some(rest) = rest {
                    e.items[i] = Some(rest);
                    transporter::refused(&mut transit[i], action, Some(pos));
                } else {
                    e.items[i] = None;
                }
            }
        }
    }
    // The cache goes back unless the topology changed meanwhile (a host call may change a block).
    if GENERATION.load(Ordering::Relaxed) == generation {
        if let Ok(mut g) = CACHES.lock() {
            g.get_or_insert_with(HashMap::new).insert(dimension, routes);
        }
    }
    write_transit(&mut e.nbt, &transit);
}

/// The side a clicked face (a unit normal) is.
fn side_of(face: [i32; 3]) -> Option<usize> {
    (0..6).find(|&d| cube::OFFSETS[d] == face)
}

/// Right click with an empty hand. A Diversion Transporter cycles the
/// diversion control of the side clicked (Mekanism: disabled, high, low); sneaking
/// cycles the connection of the side clicked (normal, push, pull, none), which
/// stands in for the Configurator, not in this repository yet. True when the
/// click was ours.
pub(super) fn right_click(host: &mut dyn ServerHost, pos: Pos, face: [i32; 3], t: &Tier) -> bool {
    if host.held().is_some() {
        return false;
    }
    let sneaking = host.sneaking();
    // `LogisticalTransporter.onRightClick`: a plain click names the colour.
    if !sneaking && t.variant == Variant::Logistical {
        let color = host.mod_block_entity(pos).and_then(|m| read_color(&m.nbt));
        if let Some(p) = host.acting_player() {
            host.action_bar(p.uuid, Text::literal(format!("Current color: {}", color_name(color))));
        }
        return false;
    }
    if !sneaking && t.variant != Variant::Diversion {
        return false;
    }
    // The arm looked at, else the clicked face (a chest hides the face that points at it).
    let picked = host.acting_player().and_then(|p| {
        let eye = [p.position[0], p.position[1] + if sneaking { 1.27 } else { 1.62 }, p.position[2]];
        let joined = std::array::from_fn(|side| {
            host.block_property(pos, cube::DIR_NAMES[side]).as_deref() == Some("true")
        });
        transporter::picked_side(pos, eye, transporter::view_vector(p.yaw, p.pitch), joined)
    });
    let Some(side) = picked.or_else(|| side_of(face)) else { return false };
    let mut line = None;
    host.change_mod_block_entity(pos, &mut |m: &mut ModBlockEntity| {
        let mut sides = read_sides(&m.nbt);
        line = Some(if sneaking {
            sides.connection[side] = sides.connection[side].next();
            format!("{}: {:?}", cube::DIR_NAMES[side], sides.connection[side])
        } else {
            sides.diversion[side] = sides.diversion[side].next();
            format!("{}: {:?}", cube::DIR_NAMES[side], sides.diversion[side])
        });
        write_sides(&mut m.nbt, &sides);
    });
    topology_changed();
    let Some(line) = line else { return false };
    if let Some(p) = host.acting_player() {
        host.action_bar(p.uuid, Text::literal(line));
    }
    true
}

/// `MekanismLang.NONE` or the colour's display name (`EnumColor.getColoredName`).
fn color_name(color: Option<u8>) -> &'static str {
    color.and_then(|c| crate::sorter::COLORS.get(c as usize)).map_or("None", |c| c.1)
}

/// The Configurator in a Configurate mode on a transporter (`TileEntityTransmitter.onSneakRightClick`,
/// `LogisticalTransporter.onConfigure`, `DiversionTransporter.onConfigure`): sneaking cycles the
/// connection of the side looked at; a plain click cycles a Logistical Transporter's colour (none,
/// then each of the 18, then none) and a Diversion Transporter's diversion control of that side.
/// `None` when the block is no transporter. The clicked face stands in for the side looked at, as
/// for the other transmitters.
pub(super) fn configure(host: &mut dyn ServerHost, pos: Pos, face: usize, sneaking: bool) -> Option<bool> {
    let t = transporter::tier_of(&host.block(pos))?;
    let mut line = None;
    host.change_mod_block_entity(pos, &mut |m: &mut ModBlockEntity| {
        let mut sides = read_sides(&m.nbt);
        if sneaking {
            sides.connection[face] = sides.connection[face].next();
            line = Some(format!("Connection type: {:?}", sides.connection[face]));
            write_sides(&mut m.nbt, &sides);
        } else if t.variant == Variant::Logistical {
            let next = crate::sorter::next_color(read_color(&m.nbt));
            write_color(&mut m.nbt, next);
            line = Some(format!("Color: {}", color_name(next)));
        } else if t.variant == Variant::Diversion {
            sides.diversion[face] = sides.diversion[face].next();
            line = Some(format!("{}: {:?}", cube::DIR_NAMES[face], sides.diversion[face]));
            write_sides(&mut m.nbt, &sides);
        }
    });
    topology_changed();
    if let (Some(line), Some(p)) = (line, host.acting_player()) {
        host.action_bar(p.uuid, Text::literal(line));
    }
    Some(true)
}
