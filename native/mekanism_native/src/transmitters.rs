//! The host side of Mechanical Pipes, Pressurized Tubes, Thermodynamic
//! Conductors (M06) and Universal Cables (M03): the network tick, the tank and
//! the connection arms. Their Horizon-free rules and values are in
//! `transmitter.rs` and `network.rs` (Wave 5, docs/sessions/w5-networks.md).
//!
//! Cables, pipes and tubes form networks (`network::Networks`, one set per
//! dimension and kind, in memory). Each keeps its share of the network's buffer
//! in its own saved data:
//! - **Cable:** the Horizon energy buffer (`block_entity_energy`, saved as
//!   `energy`). It takes energy on every side and gives none through the
//!   capability.
//! - **Pipe or tube:** the Horizon block-entity tank (`block_entity_fluids`).
//!   It takes only its own family (`block_entity_accepts_fluid`).
//!
//! What flows in lands in the share of the transmitter it entered. In its tick,
//! each member sends its share to all acceptors of the network:
//! - Mekanism blocks through `give`, which keeps their side config and upgrades.
//! - Other mods' blocks through Horizon's `ENERGY` or `FLUIDS` capability.
//!
//! A member also pulls on its Pull sides and passes its excess to emptier members
//! (`network.rs`).
//!
//! The side modes (`ConnectionType`) are saved in `mekanism_modes`, the
//! transporters' key. The Configurator in a Configurate mode shows the clicked
//! side's mode; with sneak it cycles the mode (`configure`).
//!
//! A conductor keeps its heat in `mekanism_heat` (the Heat Generator's key) and
//! trades it with neighbours through `change_mod_block_entity`, as the energy
//! cubes do. Upstream's heat network has no shared buffer either.
//!
//! The six boolean block states `down`..`east` show an arm to every neighbour
//! the block connects to:
//! - Network members redraw them when the registry marks them (formation, a
//!   change next to them, a chunk load).
//! - Conductors redraw them on every tick.
//!
//! Registry events (block changes, chunk loads and unloads, a mode change) are
//! applied at once when the registry is free. During a network tick they are
//! queued (a host call may change a block) and applied before the next one.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, TryLockError};

use mod_api::{Compound, Direction, ModEnergyBuffer, ModFluidTanks, ServerHost, Tag, Text};

use crate::compat::{self, BlockEntityTickEvent, HostExt, ServerExt};
use crate::network::{self, Connection, Networks, Node, Own, Target};

use super::{acceptor, boiler, boilers, cube, energy, generator, generators, give, heater, induction, key, kind, offset, read_energy, tank, tanks, transmitter, write_int, ENERGY};
use transmitter::{Cell, Kind, Tier};

/// The conductor's heat in Kelvin times its capacity (1), a `Tag::Double`.
const HEAT: &str = generators::HEAT;
/// The six side modes (`ConnectionType` ordinals), as the transporters save theirs.
const MODES: &str = "mekanism_modes";

/// An acceptor reached through `give` (a Mekanism block) or through the capability (any other).
const TAG_MEKANISM: u8 = 0;
const TAG_CAPABILITY: u8 = 1;

/// Server ticks, for the network's once-per-tick saturation mark.
static TICK: AtomicU64 = AtomicU64::new(0);
/// Whether any network was ever formed (skips the work for every block change before).
static ANY: AtomicBool = AtomicBool::new(false);
static REGISTRY: Mutex<Option<Registry>> = Mutex::new(None);
static QUEUE: Mutex<Vec<Event>> = Mutex::new(Vec::new());

/// The networks per dimension and kind (cables, pipes, tubes).
type Registry = HashMap<(String, Kind), Networks>;

/// A change the networks must hear of. Block and chunk events reach the networks of every
/// dimension: `block_changed` names its dimension through `LevelDimension`, the tick through
/// `host.dimension()`, and no source here shows that both spell it alike. A network of another
/// dimension at the same coordinates is only searched again, which loses nothing.
enum Event {
    Replaced([i32; 3]),
    ChunkLoaded([i32; 2]),
    ChunkUnloaded([i32; 2]),
    /// A level closed, or the server stops: every network is dropped and searched again from the
    /// shares (the events above may not have named this world's dimension alike either).
    Reset,
}

fn apply(registry: &mut Registry, event: Event) {
    match event {
        Event::Replaced(pos) => registry.values_mut().for_each(|nets| nets.block_replaced(pos)),
        Event::ChunkLoaded(chunk) => registry.values_mut().for_each(|nets| nets.chunk_loaded(chunk)),
        Event::ChunkUnloaded(chunk) => registry.values_mut().for_each(|nets| nets.chunk_unloaded(chunk)),
        Event::Reset => registry.clear(),
    }
}

fn drain(registry: &mut Registry) {
    let queued = std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|p| p.into_inner()));
    for event in queued {
        apply(registry, event);
    }
}

/// Applies `event` now, or queues it while a network tick holds the registry.
fn post(event: Event) {
    if !ANY.load(Ordering::Relaxed) {
        return;
    }
    let mut guard = match REGISTRY.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => {
            QUEUE.lock().unwrap_or_else(|p| p.into_inner()).push(event);
            return;
        }
    };
    let registry = guard.get_or_insert_with(HashMap::new);
    drain(registry);
    apply(registry, event);
}

/// Runs `f` on the networks of `kind` in `dimension`, after the queued events. `None` when the
/// registry is held already.
///
/// `f` calls the host while it holds the lock (`give`, `fluid_insert`, `energy_insert`,
/// `fluid_extract_exact`, `change_mod_block_entity`). Those calls run other mods' capability
/// handlers and our own providers. Nothing checked proves that none of them can tick a block entity
/// or fire a hook that reaches here again on the same thread, and a std `Mutex` is not re-entrant.
/// So this only tries the lock. A nested call gets `None`: that transmitter skips its network step
/// for the tick, and its share stays in its own saved data (nothing is lost). Events from inside
/// `f` are queued by `post`.
fn with_networks<R>(dimension: &str, kind: Kind, f: impl FnOnce(&mut Networks) -> R) -> Option<R> {
    ANY.store(true, Ordering::Relaxed);
    let mut guard = match REGISTRY.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => return None,
    };
    let registry = guard.get_or_insert_with(HashMap::new);
    drain(registry);
    Some(f(registry.entry((dimension.to_owned(), kind)).or_default()))
}

/// Whether the network of the pipe or tube at `pos` holds a fluid other than `fluid`, so that the fill is
/// refused (the empty-pipe gap of Wave 5). Looks only: when the registry is held (a network tick is
/// inserting right now) the answer is no and the fill goes through as before.
pub(super) fn network_refuses(host: &dyn ServerHost, t: &Tier, pos: [i32; 3], fluid: &str) -> bool {
    if matches!(t.kind, Kind::Cable | Kind::Conductor) {
        return false;
    }
    with_networks(host.dimension(), t.kind, |nets| nets.refuses(pos, fluid)).unwrap_or(false)
}

/// Counts server ticks (`lib.rs` `server_tick`).
pub(super) fn server_tick() {
    TICK.fetch_add(1, Ordering::Relaxed);
}

/// A block changed (`lib.rs` `block_changed`). Only a change to another block matters: a state
/// change of the same block (an arm, a machine turning on) changes no network.
pub(super) fn block_changed(pos: [i32; 3], replaced: bool) {
    if replaced {
        post(Event::Replaced(pos));
    }
}

pub(super) fn chunk_loaded(chunk: [i32; 2]) {
    post(Event::ChunkLoaded(chunk));
}

/// The chunk was saved before this: its transmitters' shares stay in it.
pub(super) fn chunk_unloaded(chunk: [i32; 2]) {
    post(Event::ChunkUnloaded(chunk));
}

pub(super) fn level_unloaded() {
    post(Event::Reset);
}

/// The server stops: nothing of this world may reach the next one opened.
pub(super) fn server_stopping() {
    post(Event::Reset);
}

fn direction(dir: usize) -> Direction {
    Direction::ALL[dir]
}

fn read_modes(nbt: &Compound) -> [Connection; 6] {
    match nbt.get(&key(nbt, MODES)) {
        Some(Tag::ByteArray(b)) => network::modes_from_bytes(b),
        _ => [Connection::Normal; 6],
    }
}

fn write_modes(nbt: &mut Compound, modes: &[Connection; 6]) {
    let k = key(nbt, MODES);
    let tag = Tag::ByteArray(network::modes_to_bytes(modes));
    if nbt.get(&k) != Some(&tag) {
        nbt.insert(k, tag);
    }
}

/// Whether the transmitter saved as `nbt` takes what its neighbour pushes through side `dir`
/// (`ConnectionType.canAccept`: Normal and Pull). `give` asks it for cables.
pub(super) fn accepts_from(nbt: &Compound, dir: usize) -> bool {
    network::accepts(read_modes(nbt)[dir])
}

/// One tank of the tier's capacity, reached from every side; neighbours may
/// fill it but not empty it (the network moves its contents).
pub(super) fn fluids(t: &Tier) -> ModFluidTanks {
    compat::fluid_tanks(vec![t.capacity], std::array::from_fn(|_| vec![0]), vec![0], Vec::new())
}

/// The side gate of a pipe's or tube's tank for `fluid_filter`: a side whose mode is Push or None
/// (`ConnectionType.canAccept` false) takes nothing that another mod or Horizon's own fluid path
/// pushes in, as a cable's side does through `give`. Normal and Pull sides fill as before. None for
/// anything but pipes and tubes, and for the internal view (no side).
pub(super) fn fluid_gate(kind: super::Kind) -> Option<std::sync::Arc<super::fluid_filter::Gate>> {
    let super::Kind::Transmitter(t) = kind else { return None };
    t.family()?;
    Some(std::sync::Arc::new(move |host: &mut dyn ServerHost, at: mod_api::BlockSide, entity: Option<mod_api::BlockEntityRef>| {
        let face = at.side? as usize;
        let nbt = entity?.data(&*host)?;
        let fills = network::accepts(read_modes(&nbt)[face]);
        Some(vec![(0, fills, false)])
    }))
}

/// A cable's buffer: its tier's capacity, any amount in on every side, nothing
/// out through the capability (the network sends by itself).
pub(super) fn energy_buffer(t: &Tier) -> Option<ModEnergyBuffer> {
    (t.kind == Kind::Cable).then(|| ModEnergyBuffer {
        capacity: t.capacity,
        max_insert: t.rate,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    })
}

/// A transmitter's share and modes as saved in `nbt`. A share over the tier's capacity (an old
/// save of another tier) is cut to it.
fn node_of(t: &Tier, nbt: &Compound) -> Node {
    let capacity = t.capacity as i64;
    let (amount, fluid) = match t.kind {
        Kind::Cable => (read_energy(nbt, ENERGY) as i64, None),
        // A conductor has no buffer: its heat stays in its own store (`HeatNetwork`).
        Kind::Conductor => (0, None),
        _ => {
            let (fluid, amount) = tanks::read_fluid(nbt);
            (amount as i64, fluid)
        }
    };
    let amount = amount.clamp(0, capacity);
    Node { capacity, amount, fluid: fluid.filter(|_| amount > 0), modes: read_modes(nbt) }
}

fn write_share(t: &Tier, nbt: &mut Compound, node: &Node) {
    let amount = node.amount.clamp(0, t.capacity as i64) as i32;
    match t.kind {
        Kind::Cable => write_int(nbt, ENERGY, amount),
        _ => tanks::write_fluid(nbt, node.fluid.as_deref(), amount),
    }
}

/// Whether the neighbour at `dir` gets an arm: a transmitter of the kind
/// whose facing side is not None, an acceptor (a block with energy or tanks of
/// the family), or a Heat Generator or Boiler (conductors). Never through a None side.
fn connects(host: &mut dyn ServerHost, pos: [i32; 3], dir: usize, t: &Tier, modes: &[Connection; 6]) -> bool {
    if modes[dir] == Connection::None {
        return false;
    }
    let np = offset(pos, dir);
    let block = host.block(np);
    if t.joins(&block) {
        return host.mod_block_entity(np).is_none_or(|m| read_modes(&m.nbt)[cube::opposite(dir)] != Connection::None);
    }
    if transmitter::tier_of(&block).is_some() {
        return false;
    }
    match t.kind {
        Kind::Conductor => block == generator::HEAT || heater::is_heater(&block) || boiler::DEF.is_member(&block),
        // Cubes, machines and pumps (what `energy::acceptor` knows), Induction Ports, and other
        // mods' blocks with energy.
        Kind::Cable => {
            block == induction::PORT
                || energy::acceptor(&block, &[0; 4]).is_some()
                || (kind(&block).is_none() && host.has_energy(np, direction(cube::opposite(dir))))
        }
        Kind::Pipe | Kind::Tube => {
            let dimension = host.dimension();
            // A tank of the other family (a fluid tank next to a tube) gets no arm.
            tank::tier_of(&block).is_none_or(|b| Some(b.family) == t.family())
                && host
                    .fluid_tanks(dimension, np, direction(cube::opposite(dir)))
                    .is_some_and(|tanks| !tanks.is_empty())
        }
    }
}

/// Sets each arm's block state, only where it changed.
fn show_arms(host: &mut dyn ServerHost, pos: [i32; 3], t: &Tier, modes: &[Connection; 6]) {
    for dir in 0..6 {
        let want = if connects(host, pos, dir, t, modes) { "true" } else { "false" };
        if host.block_property(pos, cube::DIR_NAMES[dir]).as_deref() != Some(want) {
            host.set_block_property_at(pos, cube::DIR_NAMES[dir], want);
        }
    }
}

/// One tick of any of the four kinds.
pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, t: &Tier) {
    match t.kind {
        Kind::Conductor => conductor_tick(host, event, t),
        Kind::Cable | Kind::Pipe | Kind::Tube => network_tick(host, event, t),
    }
}

/// The world as one network kind sees it, through the host.
struct HostWorld<'a> {
    host: &'a mut dyn ServerHost,
    tier: Tier,
}

impl HostWorld<'_> {
    fn same_kind(&self, block: &str) -> Option<&'static Tier> {
        transmitter::tier_of(block).filter(|o| o.kind == self.tier.kind)
    }
}

impl network::World for HostWorld<'_> {
    fn node(&mut self, pos: [i32; 3]) -> Option<Node> {
        let t = self.same_kind(&self.host.block(pos))?;
        let entity = self.host.mod_block_entity(pos)?;
        Some(node_of(t, &entity.nbt))
    }

    fn acceptor(&mut self, member: [i32; 3], dir: usize) -> Option<u8> {
        let np = offset(member, dir);
        let face = direction(cube::opposite(dir));
        let block = self.host.block(np);
        // No transmitter is an acceptor: one of this kind across a None side is still a transmitter.
        if transmitter::tier_of(&block).is_some() {
            return None;
        }
        match self.tier.kind {
            Kind::Cable => {
                if kind(&block).is_some() {
                    let m = self.host.mod_block_entity(np)?;
                    acceptor(&m.id, &m.nbt).map(|_| TAG_MEKANISM)
                } else {
                    self.host.has_energy(np, face).then_some(TAG_CAPABILITY)
                }
            }
            _ => {
                // A tank of the other family takes nothing; a Mekanism tank above ejects down into the
                // pipe, so sending it back up would loop.
                if let Some(b) = tank::tier_of(&block) {
                    if Some(b.family) != self.tier.family() || dir == cube::UP {
                        return None;
                    }
                }
                let dimension = self.host.dimension();
                self.host.fluid_tanks(dimension, np, face).filter(|tanks| !tanks.is_empty()).map(|_| TAG_CAPABILITY)
            }
        }
    }

    fn emit(&mut self, target: Target, fluid: Option<&str>, amount: i64) -> i64 {
        let amount = amount.clamp(0, i32::MAX as i64) as i32;
        let np = offset(target.member, target.dir);
        let face = direction(cube::opposite(target.dir));
        let took = match (self.tier.kind, fluid) {
            (Kind::Cable, _) if target.tag == TAG_MEKANISM => give(self.host, target.member, target.dir, amount, amount),
            (Kind::Cable, _) => self.host.energy_insert(np, face, amount),
            (_, Some(fluid)) => amount - self.host.fluid_insert(np, face, fluid, amount),
            (_, None) => 0,
        };
        took.clamp(0, amount) as i64
    }

    fn pull(&mut self, member: [i32; 3], dir: usize, fluid: Option<&str>, max: i64) -> (Option<String>, i64) {
        let max = max.clamp(0, i32::MAX as i64) as i32;
        let np = offset(member, dir);
        let face = direction(cube::opposite(dir));
        if transmitter::tier_of(&self.host.block(np)).is_some() {
            return (None, 0);
        }
        if self.tier.kind == Kind::Cable {
            return (None, self.host.energy_extract(np, face, max).clamp(0, max) as i64);
        }
        let Some(family) = self.tier.family() else { return (None, 0) };
        let dimension = self.host.dimension();
        let Some(tanks) = self.host.fluid_tanks(dimension, np, face) else { return (None, 0) };
        // The first tank holding something this family may carry (and the network's fluid, if any).
        let Some((id, amount)) = tanks.iter().find_map(|tk| {
            let id = tk.fluid.as_deref().filter(|_| tk.amount > 0)?;
            (tank::accepts(family, id) && fluid.is_none_or(|f| f == id)).then(|| (id.to_owned(), tk.amount.min(max)))
        }) else {
            return (None, 0);
        };
        match self.host.fluid_extract_exact(np, face, amount, &|f| f == id) {
            Some(_) => (Some(id), amount as i64),
            None => (None, 0),
        }
    }

    fn spill(&mut self, to: [i32; 3], fluid: Option<&str>, amount: i64) -> i64 {
        let kind = self.tier.kind;
        let mut took = 0i64;
        let written = self.host.change_mod_block_entity(to, &mut |m| {
            let Some(t) = transmitter::tier_of(&m.id).filter(|o| o.kind == kind) else { return };
            let mut node = node_of(t, &m.nbt);
            if node.amount > 0 && node.fluid.as_deref() != fluid {
                return;
            }
            took = amount.min(node.capacity - node.amount).max(0);
            if took > 0 {
                node.amount += took;
                node.fluid = fluid.map(str::to_owned);
                write_share(t, &mut m.nbt, &node);
            }
        });
        if written { took } else { 0 }
    }
}

/// One member's tick (`network::Networks::tick_member`): its share comes from and goes back to its
/// own saved data.
fn network_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, t: &Tier) {
    let pos = event.pos;
    let dimension = host.dimension();
    let node = node_of(t, &event.entity.nbt);
    let modes = node.modes;
    let pull = if t.kind == Kind::Cable { i64::MAX } else { t.rate as i64 };
    let mut own = Own { pos, node, pull };
    let now = TICK.load(Ordering::Relaxed);
    let arms = with_networks(dimension, t.kind, |nets| {
        let mut world = HostWorld { host: &mut *host, tier: *t };
        nets.tick_member(now, &mut own, &mut world)
    })
    .unwrap_or(false);
    write_share(t, &mut event.entity.nbt, &own.node);
    if arms {
        show_arms(host, pos, t, &modes);
    }
}

/// The Configurator in a Configurate mode on a transmitter (`TileEntityTransmitter.onSneakRightClick`
/// with the clicked face as the side looked at): sneaking cycles that side's mode (Normal, Push,
/// Pull, None); without sneaking it shows it. `None` when the block is no transmitter.
pub(super) fn configure(host: &mut dyn ServerHost, pos: [i32; 3], dir: usize, sneaking: bool) -> Option<bool> {
    let t = transmitter::tier_of(&host.block(pos))?;
    let mut modes = [Connection::Normal; 6];
    host.change_mod_block_entity(pos, &mut |e| {
        modes = read_modes(&e.nbt);
        if sneaking {
            modes[dir] = modes[dir].next();
            write_modes(&mut e.nbt, &modes);
        }
    });
    if sneaking {
        // The network is searched again; this block and its neighbours redraw their arms.
        post(Event::Replaced(pos));
        show_arms(host, pos, t, &modes);
    }
    // `MekanismLang.CONNECTION_TYPE` and the `ConnectionType` names.
    let name = match modes[dir] {
        Connection::Normal => "Normal",
        Connection::Push => "Push",
        Connection::Pull => "Pull",
        Connection::None => "None",
    };
    if let Some(player) = host.acting_player() {
        host.action_bar(player.uuid, Text::literal(format!("Connection type: {name}")));
    }
    Some(true)
}

fn write_heat(nbt: &mut mod_api::Compound, heat: f64) {
    let k = key(nbt, HEAT);
    let tag = Tag::Double(heat.to_bits());
    if nbt.get(&k) != Some(&tag) {
        nbt.insert(k, tag);
    }
}

/// A Heat Generator's or a heater's capacitor, as a conductor's neighbour (Wave 6: the Resistive
/// and Fuelwood Heaters, `heater.rs`). Neither pushes into conductors itself, so the conductor moves
/// heat both ways; a missing heat is the ambient temperature times the capacity.
fn heat_source(id: &str, nbt: &mod_api::Compound, ambient: f64) -> Option<Cell> {
    let heat = generators::read_double(nbt, HEAT);
    if id == generator::HEAT {
        Some(Cell::generator(heat.unwrap_or(generator::HEAT_CAPACITY * ambient)))
    } else if heater::is_heater(id) {
        Some(heater::cell(heat.unwrap_or_else(|| heater::initial_heat(ambient))))
    } else {
        None
    }
}

/// A conductor's tick. The conductors of a connected group form one heat network
/// (`HeatNetwork`, found by the shared framework in `network.rs`). Once per server tick its
/// first member to tick runs the round for all of them (`simulate` in `transmitter.rs`:
/// `HeatNetwork.onUpdate`), so each conductor no longer calculates alone in tick order.
/// Each conductor's heat stays in its own saved data (`mekanism_heat`); a round reads those of the
/// members that ticked in this or the last server tick and writes back what changed.
fn conductor_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, t: &Tier) {
    let pos = event.pos;
    let modes = read_modes(&event.entity.nbt);
    let dimension = host.dimension().to_owned();
    let now = TICK.load(Ordering::Relaxed);
    let (round, arms) = with_networks(&dimension, Kind::Conductor, |nets| {
        let mut world = HostWorld { host: &mut *host, tier: *t };
        nets.heat_tick(now, pos, modes, &mut world)
    })
    .unwrap_or((None, false));
    if arms {
        show_arms(host, pos, t, &modes);
    }
    let Some(members) = round else { return };
    if let Some(stats) = heat_round(host, &members, pos, &mut event.entity.nbt) {
        with_networks(&dimension, Kind::Conductor, |nets| nets.set_heat_stats(pos, stats));
    }
}

/// The last round's statistics of the heat network at `pos` (the Network Reader).
pub(super) fn heat_stats(dimension: &str, pos: [i32; 3]) -> Option<network::HeatStats> {
    with_networks(dimension, Kind::Conductor, |nets| nets.heat_stats(pos)).flatten()
}

/// Runs one `HeatNetwork.onUpdate` over `members` (the ticking conductors of the network, `own`
/// among them: its saved data is `own_nbt`, still held by the tick, so it is read and written there).
/// Blocks that are no conductor of the round trade heat at once: a Heat Generator or a heater
/// (both ways, as the Heat Generator always did) and a formed Boiler.
fn heat_round(host: &mut dyn ServerHost, members: &[[i32; 3]], own: [i32; 3], own_nbt: &mut mod_api::Compound) -> Option<network::HeatStats> {
    let mut list = Vec::with_capacity(members.len());
    let mut ambients = HashMap::new();
    for &p in members {
        let (id, nbt) = if p == own {
            (host.block(p), own_nbt.clone())
        } else {
            // A member broken since the registry last heard of it sits this round out.
            let Some(m) = host.mod_block_entity(p) else { continue };
            (m.id.clone(), m.nbt.clone())
        };
        let Some(tier) = transmitter::tier_of(&id).filter(|o| o.kind == Kind::Conductor) else { continue };
        let ambient = generator::ambient_temp(generator::climate(host.biome(p).as_deref()).0 as f64);
        let cell = Cell::conductor(tier, generators::read_double(&nbt, HEAT), ambient);
        ambients.insert(p, ambient);
        list.push(transmitter::Conductor { pos: p, cell, modes: read_modes(&nbt), ambient });
    }
    if list.is_empty() {
        return None;
    }
    let before: Vec<f64> = list.iter().map(|c| c.cell.heat).collect();
    let round = transmitter::simulate(&mut list, &mut |p, dir, cell| {
        let np = offset(p, dir);
        let ambient = ambients.get(&p).copied().unwrap_or(generator::AMBIENT_TEMP);
        let start = cell.heat;
        // A formed Thermoelectric Boiler: its heat lives in the master, not the touched casing.
        if let Some(master) = boilers::heat_master(host, np) {
            host.change_mod_block_entity(master, &mut |m| boilers::conduct(&mut m.nbt, cell));
        } else {
            host.change_mod_block_entity(np, &mut |m| {
                if let Some(mut source) = heat_source(&m.id, &m.nbt, ambient) {
                    let moved = cell.conduct_into(&mut source) + source.conduct_into(cell);
                    if moved > 0.0 {
                        write_heat(&mut m.nbt, source.heat);
                    }
                }
            });
        }
        // The Kelvin that left the conductor for the outside block.
        ((start - cell.heat) / cell.capacity).max(0.0)
    });
    for (c, was) in list.iter().zip(before) {
        if c.cell.heat.to_bits() == was.to_bits() {
            continue;
        }
        if c.pos == own {
            write_heat(own_nbt, c.cell.heat);
        } else {
            host.change_mod_block_entity(c.pos, &mut |m| write_heat(&mut m.nbt, c.cell.heat));
        }
    }
    Some(network::HeatStats { transferred: round.adjacent, lost: round.lost, mean: round.mean })
}
