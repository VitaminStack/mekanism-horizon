//! Logistical Transporters (M08): the rules that need no Horizon types, so their
//! tests run in `logic/energy`. The host side (tick, container, arms) is in
//! `transporters.rs`.
//!
//! Values from Mekanism 26.3: `TransporterTier` (pull amount 1 / 16 / 32 / 64
//! items, speed 5 / 10 / 20 / 50), `LogisticalTransporterBase` (a stack's
//! `progress` grows by the speed each tick and passes on at 100; `getCost` is
//! the Ultimate's speed divided by the tier's), `RestrictiveTransporter` (a
//! Basic one that costs 1,000) and `DiversionTransporter` (a Basic one with a
//! `DiversionControl` per side: disabled, high, low).
//!
//! Horizon has no transmitter networks, so each transporter is a block entity
//! of its own holding the stacks in transit (see `transporters.rs`). A stack
//! that has dwelt `ceil(100 / speed)` ticks in a block looks for the cheapest
//! way to an inventory (`route`, Dijkstra over the transporter blocks, a
//! transporter's cost per block entered) and is handed on: into the next
//! transporter or the inventory. Nothing leaves a transporter before the next
//! holder has taken it, so no item is lost or made (`tests::items_are_conserved`).
//!
//! Not ported: colours, the stack-by-stack path prediction of the network,
//! idle paths (a stack with no way to go waits where it is), the Configurator.

use super::{bin, cube, machine, storage};

pub type Pos = [i32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Logistical,
    Restrictive,
    Diversion,
}

#[derive(Clone, Copy, Debug)]
pub struct Tier {
    pub block: &'static str,
    pub variant: Variant,
    /// Items a Pull side takes per attempt (`TransporterTier.getPullAmount`).
    pub pull: u32,
    /// Progress a stack gains per tick (`TransporterTier.getSpeed`); 100 passes it on.
    pub speed: i32,
}

const fn tier(block: &'static str, variant: Variant, pull: u32, speed: i32) -> Tier {
    Tier { block, variant, pull, speed }
}

pub const TRANSPORTERS: [Tier; 6] = [
    tier("mekanism:basic_logistical_transporter", Variant::Logistical, 1, 5),
    tier("mekanism:advanced_logistical_transporter", Variant::Logistical, 16, 10),
    tier("mekanism:elite_logistical_transporter", Variant::Logistical, 32, 20),
    tier("mekanism:ultimate_logistical_transporter", Variant::Logistical, 64, 50),
    // Both take the Basic tier's values.
    tier("mekanism:restrictive_transporter", Variant::Restrictive, 1, 5),
    tier("mekanism:diversion_transporter", Variant::Diversion, 1, 5),
];

pub fn tier_of(block: &str) -> Option<&'static Tier> {
    TRANSPORTERS.iter().find(|t| t.block == block)
}

/// What the Ultimate's speed is to this one's, times two (`getCost`: Basic 10,
/// Advanced 5, Elite 2.5, Ultimate 1; the Restrictive 1,000). Whole numbers.
pub fn cost(t: &Tier) -> u32 {
    match t.variant {
        Variant::Restrictive => 2_000,
        _ => (100 / t.speed) as u32,
    }
}

/// Ticks a stack stays in one block before it is passed on.
pub fn dwell_ticks(t: &Tier) -> i32 {
    (100 + t.speed - 1) / t.speed
}

/// Mekanism's `ConnectionType`, per side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    /// Joins neighbours and takes what is pushed in; sends items on.
    Normal = 0,
    /// Only sends out of this side (never takes from it).
    Push = 1,
    /// Pulls items out of the inventory on this side.
    Pull = 2,
    /// No connection.
    None = 3,
}

impl Connection {
    pub fn from_byte(b: u8) -> Connection {
        match b {
            1 => Connection::Push,
            2 => Connection::Pull,
            3 => Connection::None,
            _ => Connection::Normal,
        }
    }
    /// The Configurator's order.
    pub fn next(self) -> Connection {
        match self {
            Connection::Normal => Connection::Push,
            Connection::Push => Connection::Pull,
            Connection::Pull => Connection::None,
            Connection::None => Connection::Normal,
        }
    }
}

/// Mekanism's `DiversionControl`: when a side connects (redstone-controlled).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Diversion {
    Disabled = 0,
    High = 1,
    Low = 2,
}

impl Diversion {
    pub fn from_byte(b: u8) -> Diversion {
        match b {
            1 => Diversion::High,
            2 => Diversion::Low,
            _ => Diversion::Disabled,
        }
    }
    pub fn next(self) -> Diversion {
        match self {
            Diversion::Disabled => Diversion::High,
            Diversion::High => Diversion::Low,
            Diversion::Low => Diversion::Disabled,
        }
    }
    /// `modeReqsMet`: High needs a redstone signal, Low none.
    pub fn met(self, powered: bool) -> bool {
        match self {
            Diversion::Disabled => true,
            Diversion::High => powered,
            Diversion::Low => !powered,
        }
    }
}

/// The saved sides of one transporter: connection per side, and the diversion
/// control per side (only a Diversion Transporter uses the latter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sides {
    pub connection: [Connection; 6],
    pub diversion: [Diversion; 6],
}

impl Default for Sides {
    fn default() -> Self {
        Sides { connection: [Connection::Normal; 6], diversion: [Diversion::Disabled; 6] }
    }
}

impl Sides {
    pub fn to_bytes(&self) -> ([u8; 6], [u8; 6]) {
        (self.connection.map(|c| c as u8), self.diversion.map(|d| d as u8))
    }
    pub fn from_bytes(connection: &[u8], diversion: &[u8]) -> Sides {
        let mut s = Sides::default();
        for d in 0..6 {
            s.connection[d] = Connection::from_byte(connection.get(d).copied().unwrap_or(0));
            s.diversion[d] = Diversion::from_byte(diversion.get(d).copied().unwrap_or(0));
        }
        s
    }
}

/// What a transporter block offers its neighbours, given the redstone state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Link {
    /// Per-block cost of entering it (`cost`).
    pub cost: u32,
    /// Sides it joins a neighbour on (not off, and its diversion rule is met).
    pub connect: [bool; 6],
    /// Sides it may deliver an item out of (connected, and not a Pull side).
    pub send: [bool; 6],
    /// The transporter's own colour (`LogisticalTransporter.getColor`, an index into
    /// `sorter::COLORS`); none lets every stack and every neighbour through.
    pub color: Option<u8>,
    /// The links depend on something other than the blocks and their saved sides (a Diversion
    /// Transporter's redstone), so a route through it is not cached.
    pub volatile: bool,
}

/// `LogisticalTransporterBase.isValidTransmitterBasic`: two transporters join up when either has
/// no colour or both have the same one.
pub fn colors_join(a: Option<u8>, b: Option<u8>) -> bool {
    a.is_none() || b.is_none() || a == b
}

/// `TransporterStack.canTravelTo`/`TransporterPathfinder.checkPath`: a transporter lets a stack
/// pass when it has no colour or the stack's colour.
pub fn lets_pass(transporter: Option<u8>, stack: Option<u8>) -> bool {
    transporter.is_none() || transporter == stack
}

impl Link {
    pub fn colored(mut self, color: Option<u8>) -> Link {
        self.color = color;
        self
    }

    pub fn of(t: &Tier, sides: &Sides, powered: bool) -> Link {
        let mut link = Link { cost: cost(t), connect: [false; 6], send: [false; 6], color: None, volatile: t.variant == Variant::Diversion };
        for d in 0..6 {
            let on = sides.connection[d] != Connection::None
                && (t.variant != Variant::Diversion || sides.diversion[d].met(powered));
            link.connect[d] = on;
            link.send[d] = on && sides.connection[d] != Connection::Pull;
        }
        link
    }
}

/// What is at a position, as far as a route cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Air, or a block that takes nothing.
    Empty,
    Transporter(Link),
    /// A block with an inventory an item can go into.
    Inventory,
}

pub trait Graph {
    fn at(&mut self, pos: Pos) -> Cell;
    /// Whether the inventory at `inv` takes a stack of `color` through its side `side`
    /// (`TransporterUtils.canInsert`: a machine with strict input and a colour on that side only
    /// takes stacks of that colour). Everything takes everything by default.
    fn takes(&mut self, _inv: Pos, _side: usize, _color: Option<u8>) -> bool {
        true
    }
}

/// What a cached route was asked: everything its answer depends on besides the world's topology.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct RouteKey {
    start: Pos,
    link: Link,
    from: Option<usize>,
    origin: Option<Pos>,
    avoid: Option<Pos>,
    only: Option<Pos>,
    color: Option<u8>,
}

/// Cached routes (`PathfinderCache`): the answer of a search for the same question, kept until the
/// topology changes (`clear`: a block replaced, a chunk loaded or unloaded, a transporter's sides or
/// colour or a machine's strict input changed). A route is only cached when no Diversion Transporter
/// was met on the way (its links follow redstone), and an answer of "no way" is cached too.
#[derive(Debug, Default)]
pub struct PathCache {
    routes: std::collections::HashMap<RouteKey, Option<Hop>>,
    pub hits: u64,
    pub misses: u64,
}

impl PathCache {
    pub fn clear(&mut self) {
        self.routes.clear();
    }
    pub fn len(&self) -> usize {
        self.routes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }
}

/// Where a stack goes next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hop {
    pub dir: usize,
    /// The block in that direction is the inventory itself.
    pub deliver: bool,
}

fn step(pos: Pos, dir: usize) -> Pos {
    let d = cube::OFFSETS[dir];
    [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]
}

/// At most this many blocks are looked at for one route.
pub const SEARCH_LIMIT: usize = 512;

/// The cheapest way from the transporter at `start` (offering `link`) to an
/// inventory: the first side to leave by, and whether that side is the
/// inventory. `from` is the side the stack came in by (not walked back into
/// unless nothing else leads anywhere), `origin` the inventory it was pulled
/// from (never a destination), `avoid` an inventory that refused it (skipped
/// anywhere on the way, so a stack does not shuttle to a full chest).
/// Ties go to the lower side number. None when no inventory can be reached.
pub fn route(g: &mut dyn Graph, start: Pos, link: &Link, from: Option<usize>, origin: Option<Pos>, avoid: Option<Pos>, color: Option<u8>) -> Option<Hop> {
    route_only(g, start, link, from, origin, avoid, None, color, &mut false)
}

/// `route`, limited to the inventory `only` when given (a round-robin destination).
#[allow(clippy::too_many_arguments)]
fn route_only(g: &mut dyn Graph, start: Pos, link: &Link, from: Option<usize>, origin: Option<Pos>, avoid: Option<Pos>, only: Option<Pos>, color: Option<u8>, volatile: &mut bool) -> Option<Hop> {
    *volatile |= link.volatile;
    search(g, start, link, from, origin, avoid, only, color, volatile, None).or_else(|| {
        from.and_then(|_| search(g, start, link, None, origin, avoid, only, color, volatile, None))
    })
}

/// `route_only` through the cache.
#[allow(clippy::too_many_arguments)]
fn route_cached(g: &mut dyn Graph, cache: &mut Option<&mut PathCache>, start: Pos, link: &Link, from: Option<usize>, origin: Option<Pos>, avoid: Option<Pos>, only: Option<Pos>, color: Option<u8>) -> Option<Hop> {
    let key = RouteKey { start, link: *link, from, origin, avoid, only, color };
    if let Some(c) = cache.as_deref_mut() {
        if let Some(hit) = c.routes.get(&key) {
            c.hits += 1;
            return *hit;
        }
        c.misses += 1;
    }
    let mut volatile = false;
    let found = route_only(g, start, link, from, origin, avoid, only, color, &mut volatile);
    if let Some(c) = cache.as_deref_mut() {
        if !volatile {
            c.routes.insert(key, found);
        }
    }
    found
}

/// Every inventory a stack in the transporter at `start` (entered by `from`, pulled from
/// `origin`) can be delivered to, cheapest first (ties by the first side, then by position):
/// the round-robin list of `TransporterPathfinder.getNewRRPath`.
pub fn destinations(g: &mut dyn Graph, start: Pos, link: &Link, from: Option<usize>, origin: Option<Pos>, color: Option<u8>) -> Vec<Pos> {
    let mut found = Vec::new();
    search(g, start, link, from, origin, None, None, color, &mut false, Some(&mut found));
    found.sort();
    let mut out: Vec<Pos> = Vec::new();
    for (_, _, at) in found {
        if !out.contains(&at) {
            out.push(at);
        }
    }
    out
}

/// The round-robin destination after `last` in `list` (`getNewRRPath`): the next one, wrapping,
/// or the first when `last` is not (or no longer) in the list.
pub fn next_round_robin(list: &[Pos], last: Option<Pos>) -> Option<Pos> {
    let i = last.and_then(|l| list.iter().position(|p| *p == l)).map_or(0, |i| (i + 1) % list.len());
    list.get(i).copied()
}

/// Dijkstra over the transporters from `start`: the best hop to an inventory (`only`: that
/// inventory alone). With `all`, it collects every reachable inventory as (cost, first side,
/// position) and searches on past the best one, up to `SEARCH_LIMIT` blocks.
#[allow(clippy::too_many_arguments)]
fn search(
    g: &mut dyn Graph,
    start: Pos,
    start_link: &Link,
    skip: Option<usize>,
    origin: Option<Pos>,
    avoid: Option<Pos>,
    only: Option<Pos>,
    color: Option<u8>,
    volatile: &mut bool,
    mut all: Option<&mut Vec<(u32, usize, Pos)>>,
) -> Option<Hop> {
    use std::cmp::Reverse;
    use std::collections::{BinaryHeap, HashMap};
    // (cost, first side) of the best way to each transporter block, and of the best inventory.
    let mut best: HashMap<Pos, (u32, usize)> = HashMap::new();
    let mut links: HashMap<Pos, Link> = HashMap::new();
    let mut heap = BinaryHeap::new();
    best.insert(start, (0, 0));
    links.insert(start, *start_link);
    heap.push(Reverse((0u32, 0usize, start)));
    let mut goal: Option<(u32, usize, bool)> = None;
    let mut looked = 0;
    while let Some(Reverse((c, first, pos))) = heap.pop() {
        if best.get(&pos).is_some_and(|&b| b < (c, first)) {
            continue;
        }
        if all.is_none() && goal.is_some_and(|(gc, ..)| c > gc) {
            break;
        }
        looked += 1;
        if looked > SEARCH_LIMIT {
            break;
        }
        let link = links[&pos];
        for d in 0..6 {
            if !link.connect[d] {
                continue;
            }
            if pos == start && (skip == Some(d)) {
                continue;
            }
            let at = step(pos, d);
            let lead = if pos == start { d } else { first };
            match g.at(at) {
                Cell::Inventory => {
                    if link.send[d] && origin != Some(at) && avoid != Some(at) && only.is_none_or(|o| o == at) && g.takes(at, cube::opposite(d), color) {
                        if let Some(all) = all.as_deref_mut() {
                            all.push((c, lead, at));
                        }
                        let cand = (c, lead, pos == start);
                        if goal.is_none_or(|(gc, gf, _)| (cand.0, cand.1) < (gc, gf)) {
                            goal = Some(cand);
                        }
                    }
                }
                Cell::Transporter(next) => {
                    if !next.connect[cube::opposite(d)] || !link.send[d] {
                        continue;
                    }
                    // Colours: the two transporters must join, and the stack may pass the next.
                    if !colors_join(link.color, next.color) || !lets_pass(next.color, color) {
                        continue;
                    }
                    *volatile |= next.volatile;
                    let nc = c + next.cost;
                    if best.get(&at).is_none_or(|&b| (nc, lead) < b) {
                        best.insert(at, (nc, lead));
                        links.insert(at, next);
                        heap.push(Reverse((nc, lead, at)));
                    }
                }
                Cell::Empty => {}
            }
        }
    }
    goal.map(|(_, dir, deliver)| Hop { dir, deliver })
}

/// Whether a block is one an item can be put into: the vanilla containers,
/// Mekanism's machines, bins and personal storage, and any other mod's block
/// (the transporter tries, the block refuses what it cannot take).
pub fn is_inventory_block(id: &str) -> bool {
    if id.is_empty() || id == "minecraft:air" || id == "minecraft:cave_air" || id == "minecraft:void_air" {
        return false;
    }
    let (ns, name) = id.split_once(':').unwrap_or(("minecraft", id));
    match ns {
        "minecraft" => {
            matches!(
                name,
                "chest" | "trapped_chest" | "barrel" | "hopper" | "dropper" | "dispenser" | "furnace" | "blast_furnace"
                    | "smoker" | "brewing_stand" | "crafter" | "chiseled_bookshelf"
            ) || name.ends_with("shulker_box")
        }
        "mekanism" => machine::find(id).is_some() || bin::tier_of(id).is_some() || storage::find(id).is_some(),
        "mekanismgenerators" | "mekanismtools" | "mekanismadditions" => false,
        _ => true,
    }
}

/// A stack in transit: how far along its block it is, the side it came in by
/// and the inventory it was pulled from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Transit {
    pub progress: i32,
    /// Side of this block the stack entered by (`NO_SIDE` for an insert from a hopper).
    pub from: u8,
    pub origin: Option<Pos>,
    /// The inventory that refused the stack last.
    pub refused: Option<Pos>,
    /// The inventory a Logistical Sorter's round robin picked for it (kept apart in NBT,
    /// `mekanism_transit_target`, so old saves read as before); routes go there while it can
    /// be reached.
    pub target: Option<Pos>,
    /// The stack's colour (`TransporterStack.color`, an index into `sorter::COLORS`): the
    /// transporter that took it in, or the Logistical Sorter's. Kept apart in NBT
    /// (`mekanism_transit_color`).
    pub color: Option<u8>,
}

pub const NO_SIDE: u8 = 6;

impl Transit {
    pub const INTS: usize = 10;

    pub fn fresh(from: Option<usize>, origin: Option<Pos>) -> Transit {
        Transit { progress: 0, from: from.map_or(NO_SIDE, |d| d as u8), origin, refused: None, target: None, color: None }
    }

    pub fn to_ints(&self) -> [i32; Transit::INTS] {
        let [x, y, z] = self.origin.unwrap_or([0; 3]);
        let [rx, ry, rz] = self.refused.unwrap_or([0; 3]);
        [self.progress, self.from as i32, self.origin.is_some() as i32, x, y, z, self.refused.is_some() as i32, rx, ry, rz]
    }

    pub fn from_ints(i: &[i32]) -> Transit {
        let get = |n: usize| i.get(n).copied().unwrap_or(0);
        Transit {
            progress: get(0).clamp(0, 1_000),
            from: get(1).clamp(0, NO_SIDE as i32) as u8,
            origin: (get(2) != 0).then(|| [get(3), get(4), get(5)]),
            refused: (get(6) != 0).then(|| [get(7), get(8), get(9)]),
            target: None,
            color: None,
        }
    }

    fn side(v: u8) -> Option<usize> {
        (v < NO_SIDE).then_some(v as usize)
    }
}

/// What a stack does this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Stays in this block.
    Stay,
    /// Offer it to the transporter on this side.
    Forward(usize),
    /// Offer it to the inventory on this side.
    Deliver(usize),
}

/// One tick of one stack: it gains `speed` progress, and once it reaches 100
/// it asks for a route. No route, or none that accepts it, and it waits where
/// it is for another block's time (`progress` back to 0). The caller carries
/// out the action and, when the receiver refuses, calls `refused`.
pub fn advance(t: &mut Transit, speed: i32, g: &mut dyn Graph, pos: Pos, link: &Link, mut cache: Option<&mut PathCache>) -> Action {
    if t.progress < 100 {
        t.progress = (t.progress + speed).min(1_000);
        if t.progress < 100 {
            return Action::Stay;
        }
    }
    let from = Transit::side(t.from);
    // A round-robin target first; once it cannot be reached (gone, full), any inventory.
    let targeted = t.target.and_then(|only| route_cached(g, &mut cache, pos, link, from, t.origin, t.refused, Some(only), t.color));
    if targeted.is_none() {
        t.target = None;
    }
    match targeted.or_else(|| route_cached(g, &mut cache, pos, link, from, t.origin, t.refused, None, t.color)) {
        Some(Hop { dir, deliver: true }) => Action::Deliver(dir),
        Some(Hop { dir, deliver: false }) => Action::Forward(dir),
        None => {
            // Nothing else takes it: try the refusing inventory again later.
            t.progress = 0;
            t.refused = None;
            Action::Stay
        }
    }
}

/// The receiver turned the offered stack (all or part of it) down.
pub fn refused(t: &mut Transit, action: Action, at: Option<Pos>) {
    t.progress = 0;
    if let (Action::Deliver(d), Some(at)) = (action, at) {
        t.refused = Some(step(at, d));
    }
}

/// What the next block holds a stack by: entered through `entered` (the side
/// of the next block it came through), `carry` progress over 100 kept.
pub fn arrived(t: &Transit, entered: usize) -> Transit {
    Transit { progress: t.progress % 100, from: entered as u8, origin: t.origin, refused: t.refused, target: t.target, color: t.color }
}

/// Whether a stack arriving as `incoming` may join the stack `held` in a transporter: everything
/// that decides where it goes (entry side, origin, refusing inventory, round-robin target,
/// colour) is the same. Only the progress differs, and the merged stack keeps `held`'s.
pub fn mergeable(held: &Transit, incoming: &Transit) -> bool {
    held.from == incoming.from
        && held.origin == incoming.origin
        && held.refused == incoming.refused
        && held.target == incoming.target
        && held.color == incoming.color
}

/// The count of `held` and `add` joined into one stack of at most `max` items; none when they
/// do not fit together (nothing is split, so no item moves between stacks unseen).
pub fn merged_count(held: u32, add: u32, max: u32) -> Option<u32> {
    held.checked_add(add).filter(|n| *n <= max)
}

/// A stack's colours, one byte per slot (0: none, else the colour index + 1); none when no stack
/// has a colour (the key is then left out of the save).
pub fn colors_to_bytes(transit: &[Transit]) -> Option<Vec<u8>> {
    transit.iter().any(|t| t.color.is_some()).then(|| transit.iter().map(|t| t.color.map_or(0, |c| c + 1)).collect())
}

/// Reads `colors_to_bytes` back; a byte that is no colour reads as none.
pub fn colors_from_bytes(transit: &mut [Transit], bytes: &[u8]) {
    for (t, b) in transit.iter_mut().zip(bytes) {
        t.color = b.checked_sub(1).filter(|c| (*c as usize) < super::sorter::COLORS.len());
    }
}

/// A transporter's colour as saved (`mekanism_color`): 0 none, else the colour index + 1.
pub fn color_from_byte(b: i8) -> Option<u8> {
    u8::try_from(b).ok().and_then(|b| b.checked_sub(1)).filter(|c| (*c as usize) < super::sorter::COLORS.len())
}

pub fn color_to_byte(c: Option<u8>) -> i8 {
    c.map_or(0, |c| c as i8 + 1)
}

/// The side a player's look picks on a transporter at `pos`, as Mekanism's per-side hit boxes do:
/// the `joined` arm (`5/16..11/16` across, from the core to the block's face) the ray from `eye`
/// along `dir` meets first. Only joined arms are in the block's shape, so only they can be
/// clicked. None when it meets the core first or misses: then the clicked face counts.
/// Lets a player pick the side that faces a chest, whose own face the chest hides.
pub fn picked_side(pos: Pos, eye: [f64; 3], dir: [f64; 3], joined: [bool; 6]) -> Option<usize> {
    const LO: f64 = 5.0 / 16.0;
    const HI: f64 = 11.0 / 16.0;
    let local = [eye[0] - pos[0] as f64, eye[1] - pos[1] as f64, eye[2] - pos[2] as f64];
    let hit = |min: [f64; 3], max: [f64; 3]| -> Option<f64> {
        let (mut near, mut far) = (0.0f64, f64::INFINITY);
        for a in 0..3 {
            if dir[a].abs() < 1e-12 {
                if local[a] < min[a] || local[a] > max[a] {
                    return None;
                }
                continue;
            }
            let (t1, t2) = ((min[a] - local[a]) / dir[a], (max[a] - local[a]) / dir[a]);
            near = near.max(t1.min(t2));
            far = far.min(t1.max(t2));
        }
        (near <= far).then_some(near)
    };
    let core = hit([LO; 3], [HI; 3]);
    let mut best: Option<(f64, usize)> = None;
    for (side, offset) in cube::OFFSETS.iter().enumerate().filter(|&(side, _)| joined[side]) {
        let (mut min, mut max) = ([LO; 3], [HI; 3]);
        for a in 0..3 {
            match offset[a] {
                -1 => (min[a], max[a]) = (0.0, LO),
                1 => (min[a], max[a]) = (HI, 1.0),
                _ => {}
            }
        }
        if let Some(t) = hit(min, max) {
            if best.is_none_or(|(b, _)| t < b) {
                best = Some((t, side));
            }
        }
    }
    let (t, side) = best?;
    core.is_none_or(|c| t < c).then_some(side)
}

/// The look direction of a player's `yaw` and `pitch` in degrees (`Entity.calculateViewVector`).
pub fn view_vector(yaw: f32, pitch: f32) -> [f64; 3] {
    let (y, p) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const SLOTS: usize = 8;
    const BASIC: &str = "mekanism:basic_logistical_transporter";
    const ULTIMATE: &str = "mekanism:ultimate_logistical_transporter";

    fn link(block: &str) -> Link {
        Link::of(tier_of(block).unwrap(), &Sides::default(), false)
    }

    /// A little world: transporters and inventories by position, each with the item
    /// count it holds; transporters hold a Vec of stacks (count, Transit).
    #[derive(Default)]
    struct World {
        lines: HashMap<Pos, (Link, Vec<(u32, Transit)>)>,
        inventories: HashMap<Pos, (u32, u32)>, // held, capacity
        speed: HashMap<Pos, i32>,
        /// Strict input: the colour an inventory's side (position, side) wants.
        strict: HashMap<(Pos, usize), u8>,
        asked: usize,
    }

    impl Graph for World {
        fn takes(&mut self, inv: Pos, side: usize, color: Option<u8>) -> bool {
            self.asked += 1;
            self.strict.get(&(inv, side)).is_none_or(|want| Some(*want) == color)
        }
        fn at(&mut self, pos: Pos) -> Cell {
            if let Some((l, _)) = self.lines.get(&pos) {
                Cell::Transporter(*l)
            } else if self.inventories.contains_key(&pos) {
                Cell::Inventory
            } else {
                Cell::Empty
            }
        }
    }

    impl World {
        fn line(&mut self, from: Pos, dir: usize, len: usize, block: &str) -> Pos {
            let mut p = from;
            for _ in 0..len {
                self.lines.insert(p, (link(block), Vec::new()));
                self.speed.insert(p, tier_of(block).unwrap().speed);
                p = step(p, dir);
            }
            p
        }
        fn total(&self) -> u32 {
            self.lines.values().map(|(_, s)| s.iter().map(|(c, _)| *c).sum::<u32>()).sum::<u32>()
                + self.inventories.values().map(|(h, _)| *h).sum::<u32>()
        }
        /// One tick for every stack: forward moves hand the whole stack on if the next
        /// block has room (4 stacks), deliveries fill an inventory up to its capacity.
        fn tick(&mut self) {
            let positions: Vec<Pos> = self.lines.keys().copied().collect();
            for pos in positions {
                let mut stacks = std::mem::take(&mut self.lines.get_mut(&pos).unwrap().1);
                let l = self.lines[&pos].0;
                let speed = self.speed[&pos];
                let mut keep = Vec::new();
                for (count, mut t) in stacks.drain(..) {
                    let action = advance(&mut t, speed, self, pos, &l, None);
                    match action {
                        Action::Stay => keep.push((count, t)),
                        Action::Forward(d) => {
                            let np = step(pos, d);
                            let next = self.lines.get_mut(&np).unwrap();
                            if next.1.len() < SLOTS {
                                next.1.push((count, arrived(&t, cube::opposite(d))));
                            } else {
                                refused(&mut t, action, Some(pos));
                                keep.push((count, t));
                            }
                        }
                        Action::Deliver(d) => {
                            let inv = self.inventories.get_mut(&step(pos, d)).unwrap();
                            let took = count.min(inv.1 - inv.0);
                            inv.0 += took;
                            if took < count {
                                refused(&mut t, action, Some(pos));
                                keep.push((count - took, t));
                            }
                        }
                    }
                }
                self.lines.get_mut(&pos).unwrap().1.extend(keep);
            }
        }
    }

    #[test]
    fn tier_values_match_mekanism() {
        let v: Vec<(u32, i32)> = TRANSPORTERS.iter().map(|t| (t.pull, t.speed)).collect();
        assert_eq!(v, [(1, 5), (16, 10), (32, 20), (64, 50), (1, 5), (1, 5)]);
        assert_eq!(dwell_ticks(tier_of(BASIC).unwrap()), 20);
        assert_eq!(dwell_ticks(tier_of(ULTIMATE).unwrap()), 2);
        // getCost: 50 / speed, the Restrictive 1,000 (both doubled).
        let c: Vec<u32> = TRANSPORTERS.iter().map(cost).collect();
        assert_eq!(c, [20, 10, 5, 2, 2_000, 20]);
    }

    #[test]
    fn a_stack_takes_dwell_ticks_per_block() {
        let mut w = World::default();
        let end = w.line([0, 0, 0], cube::EAST, 3, BASIC);
        w.inventories.insert(end, (0, 64));
        w.lines.get_mut(&[0, 0, 0]).unwrap().1.push((10, Transit::fresh(None, None)));
        let mut arrived_at = None;
        for tick in 1..=200 {
            w.tick();
            if w.inventories[&end].0 == 10 {
                arrived_at = Some(tick);
                break;
            }
        }
        // 20 ticks in each of three blocks, the last tick hands it into the chest.
        assert!(matches!(arrived_at, Some(58..=60)), "{arrived_at:?}");
    }

    #[test]
    fn items_are_conserved() {
        // A junction: a line east with branches to two chests; one chest is tiny.
        let mut w = World::default();
        let mut p = w.line([0, 0, 0], cube::EAST, 4, BASIC);
        w.inventories.insert(p, (0, 1_000));
        p = [2, 0, 0];
        w.lines.insert(step(p, cube::UP), (link(ULTIMATE), Vec::new()));
        w.speed.insert(step(p, cube::UP), 50);
        w.inventories.insert(step(step(p, cube::UP), cube::UP), (0, 7));
        for i in 0..6 {
            w.lines.get_mut(&[0, 0, 0]).unwrap().1.push((16 + i, Transit::fresh(None, None)));
        }
        let total = w.total();
        assert_eq!(total, 6 * 16 + 15);
        for tick in 0..4_000 {
            w.tick();
            assert_eq!(w.total(), total, "tick {tick}");
        }
        // Everything ended in a chest: the near small one is full, the rest in the big one.
        for (p, (_, s)) in &w.lines { assert!(s.is_empty(), "{p:?} {s:?}"); }
        assert_eq!(w.inventories[&[2, 2, 0]].0, 7);
        assert_eq!(w.inventories[&[4, 0, 0]].0, total - 7);
    }

    #[test]
    fn the_cheapest_route_wins_and_restrictive_is_avoided() {
        // Two ways round a block to the same chest: an Ultimate path and a Restrictive one.
        let mut w = World::default();
        let start = [0, 0, 0];
        w.lines.insert(start, (link(BASIC), Vec::new()));
        // North: Restrictive transporter then the chest; south: Ultimate then a chest, one block longer.
        let restrictive = link("mekanism:restrictive_transporter");
        w.lines.insert(step(start, cube::NORTH), (restrictive, Vec::new()));
        w.inventories.insert(step(step(start, cube::NORTH), cube::NORTH), (0, 64));
        w.lines.insert(step(start, cube::SOUTH), (link(ULTIMATE), Vec::new()));
        w.lines.insert(step(step(start, cube::SOUTH), cube::SOUTH), (link(ULTIMATE), Vec::new()));
        w.inventories.insert([0, 0, 3], (0, 64));
        let hop = route(&mut w, start, &link(BASIC), None, None, None, None);
        assert_eq!(hop, Some(Hop { dir: cube::SOUTH, deliver: false }));
        // Without the alternative it still goes through the Restrictive one.
        w.lines.remove(&step(start, cube::SOUTH));
        let hop = route(&mut w, start, &link(BASIC), None, None, None, None);
        assert_eq!(hop, Some(Hop { dir: cube::NORTH, deliver: false }));
    }

    #[test]
    fn ties_go_to_the_lower_side_and_an_adjacent_chest_is_delivered_to() {
        let mut w = World::default();
        let start = [0, 0, 0];
        w.lines.insert(start, (link(BASIC), Vec::new()));
        w.inventories.insert(step(start, cube::EAST), (0, 64));
        w.inventories.insert(step(start, cube::WEST), (0, 64));
        assert_eq!(route(&mut w, start, &link(BASIC), None, None, None, None), Some(Hop { dir: cube::WEST, deliver: true }));
        // The chest the stack was pulled from is never a destination; a refusing one is skipped.
        let origin = Some(step(start, cube::WEST));
        assert_eq!(route(&mut w, start, &link(BASIC), None, origin, None, None), Some(Hop { dir: cube::EAST, deliver: true }));
        assert_eq!(route(&mut w, start, &link(BASIC), None, None, Some(step(start, cube::WEST)), None), Some(Hop { dir: cube::EAST, deliver: true }));
        assert_eq!(route(&mut w, start, &link(BASIC), None, origin, Some(step(start, cube::EAST)), None), None);
    }

    #[test]
    fn round_robin_lists_every_destination_and_a_target_is_followed() {
        // A line east with a chest at its end, and a chest beside the start (west).
        let mut w = World::default();
        let start = [0, 0, 0];
        let end = w.line(start, cube::EAST, 3, BASIC);
        w.inventories.insert(end, (0, 64));
        w.inventories.insert(step(start, cube::WEST), (0, 64));
        let list = destinations(&mut w, start, &link(BASIC), None, None, None);
        assert_eq!(list, vec![step(start, cube::WEST), end], "cheapest first");
        assert_eq!(next_round_robin(&list, None), Some(list[0]));
        assert_eq!(next_round_robin(&list, Some(list[0])), Some(list[1]));
        assert_eq!(next_round_robin(&list, Some(list[1])), Some(list[0]), "wraps");
        assert_eq!(next_round_robin(&list, Some([9, 9, 9])), Some(list[0]), "unknown last: first");
        assert_eq!(next_round_robin(&[], None), None);
        // The origin is not a destination.
        assert_eq!(destinations(&mut w, start, &link(BASIC), None, Some(end), None), vec![step(start, cube::WEST)]);
        // A stack aimed at the far chest goes east, not into the near one, and keeps its target.
        let mut t = Transit { progress: 100, target: Some(end), ..Transit::default() };
        assert_eq!(advance(&mut t, 5, &mut w, start, &link(BASIC), None), Action::Forward(cube::EAST));
        assert_eq!(arrived(&t, cube::WEST).target, Some(end));
        // A target that cannot be reached is dropped: the stack takes the cheapest way.
        let mut lost = Transit { progress: 100, target: Some([50, 0, 0]), ..Transit::default() };
        assert_eq!(advance(&mut lost, 5, &mut w, start, &link(BASIC), None), Action::Deliver(cube::WEST));
        assert_eq!(lost.target, None);
    }

    #[test]
    fn a_stack_goes_back_only_when_nothing_else_leads_anywhere() {
        let mut w = World::default();
        let start = [1, 0, 0];
        w.lines.insert(start, (link(BASIC), Vec::new()));
        w.lines.insert([0, 0, 0], (link(BASIC), Vec::new()));
        w.inventories.insert([-1, 0, 0], (0, 64));
        // Came from the west, the only way on is back west.
        assert_eq!(route(&mut w, start, &link(BASIC), Some(cube::WEST), None, None, None), Some(Hop { dir: cube::WEST, deliver: false }));
        // With a chest on the east side it does not turn round.
        w.inventories.insert([2, 0, 0], (0, 64));
        assert_eq!(route(&mut w, start, &link(BASIC), Some(cube::WEST), None, None, None), Some(Hop { dir: cube::EAST, deliver: true }));
    }

    #[test]
    fn connections_and_diversion_shape_the_graph() {
        let t = tier_of("mekanism:diversion_transporter").unwrap();
        let mut sides = Sides::default();
        sides.diversion[cube::EAST] = Diversion::High;
        sides.diversion[cube::WEST] = Diversion::Low;
        sides.connection[cube::UP] = Connection::Pull;
        sides.connection[cube::DOWN] = Connection::None;
        let off = Link::of(t, &sides, false);
        let on = Link::of(t, &sides, true);
        // High needs power, Low needs none; Disabled always connects.
        assert!(!off.connect[cube::EAST] && off.connect[cube::WEST]);
        assert!(on.connect[cube::EAST] && !on.connect[cube::WEST]);
        assert!(off.connect[cube::NORTH]);
        // A Pull side connects but never delivers; an off side does neither.
        assert!(off.connect[cube::UP] && !off.send[cube::UP]);
        assert!(!off.connect[cube::DOWN] && !off.send[cube::DOWN]);
        // Only a Diversion Transporter has the redstone rule.
        let plain = Link::of(tier_of(BASIC).unwrap(), &sides, false);
        assert!(plain.connect[cube::EAST]);
        // Saved as bytes and read back.
        let (c, d) = sides.to_bytes();
        assert_eq!(Sides::from_bytes(&c, &d), sides);
        assert_eq!(Sides::from_bytes(&[], &[]), Sides::default());
    }

    #[test]
    fn a_stack_with_no_way_on_waits_and_loses_nothing() {
        let mut w = World::default();
        w.lines.insert([0, 0, 0], (link(ULTIMATE), Vec::new()));
        w.speed.insert([0, 0, 0], 50);
        w.lines.get_mut(&[0, 0, 0]).unwrap().1.push((64, Transit::fresh(None, None)));
        for _ in 0..500 {
            w.tick();
            assert_eq!(w.total(), 64);
        }
        assert_eq!(w.lines[&[0, 0, 0]].1.len(), 1);
    }

    #[test]
    fn transit_is_saved_as_ints() {
        let t = Transit { progress: 55, from: 3, origin: Some([-4, 70, 9]), refused: Some([1, 2, 3]), target: None, color: None };
        assert_eq!(Transit::from_ints(&t.to_ints()), t);
        let none = Transit::fresh(None, None);
        assert_eq!(Transit::from_ints(&none.to_ints()), none);
        // Nonsense from an edited save is clamped.
        let bad = Transit::from_ints(&[-5, 99, 0]);
        assert_eq!((bad.progress, bad.from, bad.refused), (0, NO_SIDE, None));
        assert_eq!(Transit::from_ints(&[]), Transit { progress: 0, from: 0, origin: None, refused: None, target: None, color: None });
        assert_eq!(arrived(&Transit { progress: 130, from: 2, origin: None, refused: None, target: None, color: None }, 5).progress, 30);
    }

    fn colored(block: &str, color: u8) -> Link {
        link(block).colored(Some(color))
    }

    #[test]
    fn colours_join_and_pass_as_upstream() {
        assert!(colors_join(None, None) && colors_join(None, Some(3)) && colors_join(Some(3), None));
        assert!(colors_join(Some(3), Some(3)) && !colors_join(Some(3), Some(4)));
        assert!(lets_pass(None, None) && lets_pass(None, Some(2)) && lets_pass(Some(2), Some(2)));
        assert!(!lets_pass(Some(2), None) && !lets_pass(Some(2), Some(5)));
    }

    #[test]
    fn a_coloured_transporter_only_lets_its_colour_through() {
        // start -> red transporter -> chest east; the other way round a plain one, longer.
        let mut w = World::default();
        let start = [0, 0, 0];
        w.lines.insert(start, (link(BASIC), Vec::new()));
        w.lines.insert(step(start, cube::EAST), (colored(BASIC, 1), Vec::new()));
        w.inventories.insert(step(step(start, cube::EAST), cube::EAST), (0, 64));
        // A colourless stack and a blue one cannot enter the red line; a red one can.
        assert_eq!(route(&mut w, start, &link(BASIC), None, None, None, None), None);
        assert_eq!(route(&mut w, start, &link(BASIC), None, None, None, Some(2)), None);
        assert_eq!(route(&mut w, start, &link(BASIC), None, None, None, Some(1)), Some(Hop { dir: cube::EAST, deliver: false }));
        // Two different colours never join, whatever the stack's colour.
        w.lines.insert(step(start, cube::WEST), (colored(BASIC, 4), Vec::new()));
        w.inventories.insert(step(step(start, cube::WEST), cube::WEST), (0, 64));
        let red_start = colored(BASIC, 1);
        assert_eq!(route(&mut w, start, &red_start, None, None, None, Some(4)), None);
        assert_eq!(route(&mut w, start, &red_start, None, None, None, Some(1)), Some(Hop { dir: cube::EAST, deliver: false }));
        // Both colours are listed as destinations only for the stack that may pass.
        assert_eq!(destinations(&mut w, start, &link(BASIC), None, None, Some(4)), vec![[-2, 0, 0]]);
    }

    #[test]
    fn a_coloured_stack_is_delivered_through_matching_transporters_only() {
        let mut w = World::default();
        let end = w.line([0, 0, 0], cube::EAST, 3, BASIC);
        for p in [[0, 0, 0], [1, 0, 0], [2, 0, 0]] {
            w.lines.get_mut(&p).unwrap().0 = colored(BASIC, 7);
        }
        w.inventories.insert(end, (0, 64));
        w.lines.get_mut(&[0, 0, 0]).unwrap().1.push((5, Transit { color: Some(7), ..Transit::fresh(None, None) }));
        w.lines.get_mut(&[0, 0, 0]).unwrap().1.push((3, Transit::fresh(None, None)));
        for _ in 0..400 {
            w.tick();
        }
        // The colourless stack has no way on and waits; the matching one arrived.
        assert_eq!(w.inventories[&end].0, 5);
        assert_eq!(w.total(), 8);
    }

    #[test]
    fn stacks_merge_only_when_they_go_the_same_way() {
        let a = Transit { progress: 40, from: 2, origin: Some([1, 2, 3]), color: Some(3), ..Transit::default() };
        let same = Transit { progress: 0, ..a };
        assert!(mergeable(&a, &same));
        assert!(!mergeable(&a, &Transit { color: None, ..same }));
        assert!(!mergeable(&a, &Transit { from: 3, ..same }));
        assert!(!mergeable(&a, &Transit { origin: None, ..same }));
        assert!(!mergeable(&a, &Transit { refused: Some([0; 3]), ..same }));
        assert!(!mergeable(&a, &Transit { target: Some([0; 3]), ..same }));
        assert_eq!(merged_count(40, 24, 64), Some(64));
        assert_eq!(merged_count(40, 25, 64), None);
        assert_eq!(merged_count(u32::MAX, 1, u32::MAX), None);
    }

    #[test]
    fn colours_survive_a_save_and_a_reload() {
        let mut stacks: Vec<Transit> = (0..SLOTS).map(|_| Transit::fresh(None, None)).collect();
        assert_eq!(colors_to_bytes(&stacks), None);
        stacks[2].color = Some(0);
        stacks[5].color = Some(17);
        let bytes = colors_to_bytes(&stacks).unwrap();
        assert_eq!(bytes, [0, 0, 1, 0, 0, 18, 0, 0]);
        let mut back: Vec<Transit> = (0..SLOTS).map(|_| Transit::fresh(None, None)).collect();
        colors_from_bytes(&mut back, &bytes);
        assert_eq!(back, stacks);
        // Nonsense and short saves read as no colour.
        colors_from_bytes(&mut back, &[99, 0]);
        assert_eq!((back[0].color, back[1].color, back[2].color), (None, None, Some(0)));
        assert_eq!((color_from_byte(0), color_from_byte(18), color_from_byte(19), color_from_byte(-3)), (None, Some(17), None, None));
        assert_eq!(color_to_byte(Some(17)), 18);
    }

    /// What a transporter's save holds for its stacks (the ints and the colour bytes) and a load
    /// reads back, as `transporters.rs` does it: a reload in the middle of a trip changes nothing.
    #[test]
    fn a_reload_in_transit_loses_and_makes_no_item() {
        let mut w = World::default();
        let end = w.line([0, 0, 0], cube::EAST, 5, BASIC);
        for p in [[0, 0, 0], [1, 0, 0], [2, 0, 0], [3, 0, 0], [4, 0, 0]] {
            w.lines.get_mut(&p).unwrap().0 = colored(BASIC, 9);
        }
        w.inventories.insert(end, (0, 1_000));
        for i in 0..5u8 {
            let t = Transit { color: Some(9), origin: Some([-1, 0, i as i32]), ..Transit::fresh(None, None) };
            w.lines.get_mut(&[0, 0, 0]).unwrap().1.push((10 + i as u32, t));
        }
        let total = w.total();
        for tick in 0..300 {
            w.tick();
            if tick % 37 == 0 {
                // Save and load every transporter: ints + target-free colour bytes per stack.
                for (_, stacks) in w.lines.values_mut() {
                    let mut ts: Vec<Transit> = stacks.iter().map(|(_, t)| *t).collect();
                    let flat: Vec<i32> = ts.iter().flat_map(|t| t.to_ints()).collect();
                    let colors = colors_to_bytes(&ts);
                    let mut loaded: Vec<Transit> = flat.chunks(Transit::INTS).map(Transit::from_ints).collect();
                    if let Some(c) = &colors {
                        colors_from_bytes(&mut loaded, c);
                    }
                    ts.clear();
                    for ((_, t), l) in stacks.iter_mut().zip(loaded) {
                        assert_eq!(*t, l);
                        *t = l;
                    }
                }
            }
            assert_eq!(w.total(), total, "tick {tick}");
        }
        assert_eq!(w.inventories[&end].0, total);
    }

    fn hop(w: &mut World, start: Pos, cache: Option<&mut PathCache>, color: Option<u8>) -> Action {
        let mut t = Transit { progress: 100, color, ..Transit::default() };
        advance(&mut t, 5, w, start, &link(BASIC), cache)
    }

    #[test]
    fn a_cached_route_is_used_until_the_topology_changes() {
        let mut w = World::default();
        let start = [0, 0, 0];
        let end = w.line(start, cube::EAST, 3, BASIC);
        w.inventories.insert(end, (0, 64));
        let mut cache = PathCache::default();
        let first = hop(&mut w, start, Some(&mut cache), None);
        assert_eq!(first, Action::Forward(cube::EAST));
        assert_eq!((cache.hits, cache.misses, cache.len()), (0, 1, 1));
        // Same question: answered from the cache, the graph is not asked again.
        let asked = w.asked;
        assert_eq!(hop(&mut w, start, Some(&mut cache), None), first);
        assert_eq!((cache.hits, w.asked), (1, asked));
        // A stack of another colour is another question.
        hop(&mut w, start, Some(&mut cache), Some(2));
        assert_eq!(cache.misses, 2);
        // The chest goes away; the cache still says east until it is cleared (the host clears it on
        // every block change), then there is no way.
        w.inventories.clear();
        assert_eq!(hop(&mut w, start, Some(&mut cache), None), first);
        cache.clear();
        assert!(cache.is_empty());
        assert_eq!(hop(&mut w, start, Some(&mut cache), None), Action::Stay);
        // "No way" is cached as well: a chest that appears later is found after a clear.
        assert_eq!(cache.len(), 1);
        w.inventories.insert(end, (0, 64));
        cache.clear();
        assert_eq!(hop(&mut w, start, Some(&mut cache), None), Action::Forward(cube::EAST));
    }

    #[test]
    fn a_route_through_a_diversion_transporter_is_never_cached() {
        let mut w = World::default();
        let start = [0, 0, 0];
        w.lines.insert(start, (link(BASIC), Vec::new()));
        w.lines.insert(step(start, cube::EAST), (link("mekanism:diversion_transporter"), Vec::new()));
        w.inventories.insert([2, 0, 0], (0, 64));
        let mut cache = PathCache::default();
        assert_eq!(hop(&mut w, start, Some(&mut cache), None), Action::Forward(cube::EAST));
        assert_eq!(hop(&mut w, start, Some(&mut cache), None), Action::Forward(cube::EAST));
        assert_eq!((cache.len(), cache.hits), (0, 0));
    }

    #[test]
    fn strict_input_sends_only_the_matching_colour_to_a_side() {
        // One chest east of the start (adjacent), a machine north with strict input wanting colour 3
        // on the side facing the transporter.
        let mut w = World::default();
        let start = [0, 0, 0];
        w.lines.insert(start, (link(BASIC), Vec::new()));
        let machine = step(start, cube::NORTH);
        w.inventories.insert(machine, (0, 64));
        w.strict.insert((machine, cube::opposite(cube::NORTH)), 3);
        assert_eq!(hop(&mut w, start, None, Some(3)), Action::Deliver(cube::NORTH));
        assert_eq!(hop(&mut w, start, None, Some(4)), Action::Stay);
        assert_eq!(hop(&mut w, start, None, None), Action::Stay);
        // Another side of the machine is unrestricted, and so is a machine without strict input.
        w.strict.clear();
        assert_eq!(hop(&mut w, start, None, None), Action::Deliver(cube::NORTH));
    }

    #[test]
    fn a_cached_world_still_conserves_items_across_reloads() {
        let mut w = World::default();
        let end = w.line([0, 0, 0], cube::EAST, 6, BASIC);
        w.inventories.insert(end, (0, 1_000));
        for i in 0..4 {
            w.lines.get_mut(&[0, 0, 0]).unwrap().1.push((8 + i, Transit::fresh(None, None)));
        }
        let total = w.total();
        // The tick of the test world has no cache; this one checks the cached answers equal the
        // searched ones for every block along the line.
        let mut cache = PathCache::default();
        for x in 0..6 {
            let p = [x, 0, 0];
            let cached = hop(&mut w, p, Some(&mut cache), None);
            let again = hop(&mut w, p, Some(&mut cache), None);
            let plain = hop(&mut w, p, None, None);
            assert_eq!((cached, again), (plain, plain), "block {x}");
        }
        assert_eq!(cache.hits, 6);
        for _ in 0..1_500 {
            w.tick();
            assert_eq!(w.total(), total);
        }
    }

    #[test]
    fn which_blocks_count_as_inventories() {
        for b in ["minecraft:chest", "minecraft:hopper", "minecraft:white_shulker_box", "minecraft:furnace", "create:depot"] {
            assert!(is_inventory_block(b), "{b}");
        }
        for b in ["minecraft:air", "minecraft:stone", "minecraft:iron_block", "mekanism:basic_logistical_transporter", "mekanism:steel_casing", ""] {
            assert!(!is_inventory_block(b), "{b}");
        }
        assert!(is_inventory_block("mekanism:basic_bin"));
        assert!(is_inventory_block("mekanism:enrichment_chamber"));
    }

    #[test]
    fn a_look_at_the_arm_picks_that_side() {
        // Standing west of a transporter at the origin, above a chest on its west, looking down
        // at the west arm: west (4) is picked although the chest hides the west face.
        let eye = [-1.2, 1.6, 0.5];
        let target = [0.15, 0.5, 0.5];
        let dir = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
        let all = [true; 6];
        assert_eq!(picked_side([0, 0, 0], eye, dir, all), Some(4));
        // Straight down the north arm: north.
        assert_eq!(picked_side([0, 0, 0], [0.5, 0.5, -2.0], [0.0, 0.0, 1.0], all), Some(2));
        // Diagonally into the core, past every arm: the clicked face decides.
        assert_eq!(picked_side([0, 0, 0], [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0], all), None);
        // Missing the block entirely.
        assert_eq!(picked_side([0, 0, 0], [5.0, 5.0, 5.0], [1.0, 0.0, 0.0], all), None);
        // Seen from the north, grazing the top of an unjoined north arm on the way to the joined
        // west arm (as in game): west, since the north arm is not there.
        let (eye, target) = ([1.0, 1.27, -1.5], [0.24, 0.57, 0.31]);
        let dir = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
        let west_east = [false, false, false, false, true, true];
        assert_eq!(picked_side([0, 0, 0], eye, dir, west_east), Some(4));
        // Down the unjoined north arm into the core: the clicked face decides.
        assert_eq!(picked_side([0, 0, 0], [0.5, 0.5, -2.0], [0.0, 0.0, 1.0], west_east), None);
    }

    #[test]
    fn view_vector_matches_minecraft() {
        let south = view_vector(0.0, 0.0);
        assert!((south[2] - 1.0).abs() < 1e-9 && south[0].abs() < 1e-9);
        let down = view_vector(0.0, 90.0);
        assert!((down[1] + 1.0).abs() < 1e-9);
    }
}
