//! Transmitter networks (Universal Cables, Mechanical Pipes, Pressurized Tubes): the part that needs
//! no Horizon types, so its tests run in `logic/energy`. The host side is `transmitters.rs`.
//!
//! Upstream (Mekanism 26.3): `DynamicNetwork`, `DynamicBufferedNetwork`,
//! `DynamicBufferedResourceNetwork`, `EnergyNetwork`, `FluidNetwork`, `ChemicalNetwork`,
//! `BufferedResourceTransmitter`, `UniversalCable`, `Transmitter`, `ConnectionType`, `EmitUtils`,
//! `SplitInfo` and `Target`.
//!
//! What upstream does:
//! - Connected transmitters of one type form a network. It has one buffer whose capacity is the sum
//!   of its transmitters' capacities. Every tick it sends the whole buffer to the acceptors on its
//!   sides (`tickEmit`), split evenly between them (`EmitUtils`, `SplitInfo`).
//! - Pipes and tubes holding different resources never join (`isCompatibleWith`,
//!   `isValidTransmitter`).
//! - Each transmitter keeps a share of the buffer for the save (`updateSaveShares`). A network formed
//!   on load takes those shares back in (`absorbBuffer`).
//! - A side is Normal, Push, Pull or None (`ConnectionType`). Push and Normal sides send to their
//!   acceptor. A Pull side takes up to the tier's pull amount per tick from its acceptor
//!   (`pullFromAcceptors`; a cable takes what the network has room for). None connects nothing.
//!
//! How it is done here. Horizon has no per-block-entity save hook. The chunk is saved before
//! `chunk_unload` (Horizon `native_chunks_unloaded`: "after their last save"), and changes made there
//! are lost, so the unload path writes no NBT. So nothing may live only in memory between ticks:
//! - **The share in a transmitter's own saved data is the truth.** That is the cable's `energy`
//!   and the pipe's or tube's tank. The sum of the shares is the network's buffer. A save at any
//!   moment holds every unit exactly once, and old per-block buffers are already valid shares.
//! - **`Networks` holds only the topology:** members, acceptors, capacity, and a mirror of each
//!   share that is used only to plan. It is rebuilt from the world whenever it is unsure (block
//!   changes, chunk loads and unloads, a mode change). Dropping it loses nothing.
//! - **Each member sends its own share** to all acceptors of the whole network, with upstream's even
//!   split, and keeps what they refused. Over one tick every member does this once, so the network
//!   sends its whole buffer per tick, as upstream does.
//! - **Shared capacity.** A member above the network's fill level passes the excess to the emptiest
//!   members below it (`spill`, at most `SPILL_TARGETS` writes per member and tick). Room comes free
//!   where energy or fluid flows in, until the whole network is full. Shares drift towards one level,
//!   as upstream's save shares are level.
//! - **Saturation.** Once the acceptors refused part of a send in a tick, the other members skip
//!   sending in that tick. This bounds block-entity writes on a backed-up network.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::cube;
pub use crate::transporter::Connection;

/// A block position.
pub type Pos = [i32; 3];

/// The most transmitters one search joins into a network, a guard against runaway searches.
pub const MAX_MEMBERS: usize = 16_384;
/// The most members one member spills into per tick.
pub const SPILL_TARGETS: usize = 4;

pub fn offset(pos: Pos, dir: usize) -> Pos {
    let o = cube::OFFSETS[dir];
    [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]]
}

/// The chunk (`[x, z]`) a position is in.
pub fn chunk_of(pos: Pos) -> [i32; 2] {
    [pos[0] >> 4, pos[2] >> 4]
}

/// `ConnectionType.canSendTo`: the network sends to this side's acceptor.
pub fn sends(c: Connection) -> bool {
    matches!(c, Connection::Normal | Connection::Push)
}

/// `ConnectionType.canAccept`: this side's acceptor may fill the transmitter.
pub fn accepts(c: Connection) -> bool {
    matches!(c, Connection::Normal | Connection::Pull)
}

/// The six sides' modes from their saved bytes; missing bytes are Normal.
pub fn modes_from_bytes(bytes: &[u8]) -> [Connection; 6] {
    std::array::from_fn(|i| bytes.get(i).map_or(Connection::Normal, |&b| Connection::from_byte(b)))
}

pub fn modes_to_bytes(modes: &[Connection; 6]) -> Vec<u8> {
    modes.iter().map(|&c| c as u8).collect()
}

/// `EmitUtils.sendToAcceptors`: splits `amount` evenly between `targets` acceptors, the remainder
/// one each to the first ones. `offer(i, amount)` gives `amount` to target `i` and answers what it
/// took (clamped to what was offered). What a target refused is split again between the targets
/// that took their whole share, for up to four passes; upstream gets the same result by asking each
/// target first (`sendPossible`, `shiftNeeded`). Returns what was sent.
pub fn split(amount: i64, targets: usize, offer: &mut dyn FnMut(usize, i64) -> i64) -> i64 {
    let mut open: Vec<usize> = (0..targets).collect();
    let mut sent = 0;
    for _ in 0..4 {
        let left = amount - sent;
        if left <= 0 || open.is_empty() {
            break;
        }
        let k = open.len() as i64;
        let (per, remainder) = (left / k, left % k);
        let mut hungry = Vec::with_capacity(open.len());
        for (j, &i) in open.iter().enumerate() {
            let want = per + i64::from((j as i64) < remainder);
            if want <= 0 {
                hungry.push(i);
                continue;
            }
            let took = offer(i, want).clamp(0, want);
            sent += took;
            if took == want {
                hungry.push(i);
            }
        }
        open = hungry;
    }
    sent
}

/// A transmitter as a search sees it: its saved share and side modes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub capacity: i64,
    pub amount: i64,
    /// The fluid or chemical held (pipes and tubes); `None` for energy or when empty.
    pub fluid: Option<String>,
    pub modes: [Connection; 6],
}

/// An acceptor the network sends to: the block on side `dir` of `member`. `tag` is the host's
/// note on how it is reached (a Mekanism block or another mod's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub member: Pos,
    pub dir: usize,
    pub tag: u8,
}

/// The world as one network kind (cables, pipes or tubes) sees it.
pub trait World {
    /// The transmitter of this kind at `pos`, if one is there and loaded.
    fn node(&mut self, pos: Pos) -> Option<Node>;
    /// Whether the block on side `dir` of `member` takes from the network (never a transmitter of
    /// this kind), and its tag.
    fn acceptor(&mut self, member: Pos, dir: usize) -> Option<u8>;
    /// Gives up to `amount` of `fluid` (`None` for energy) to `target`; what it took.
    fn emit(&mut self, target: Target, fluid: Option<&str>, amount: i64) -> i64;
    /// Takes up to `max` from the block on side `dir` of `member`: only `fluid` if one is given, else
    /// any it holds of this kind. The fluid and the amount taken.
    fn pull(&mut self, member: Pos, dir: usize, fluid: Option<&str>, max: i64) -> (Option<String>, i64);
    /// Adds up to `amount` of `fluid` to the saved share of member `to`; what it took.
    fn spill(&mut self, to: Pos, fluid: Option<&str>, amount: i64) -> i64;
}

/// The transmitter that ticks: its position, saved share and modes, and its pull per tick.
#[derive(Clone, Debug)]
pub struct Own {
    pub pos: Pos,
    pub node: Node,
    /// The most a Pull side takes per tick (`getTransferRate`; a cable has no such limit).
    pub pull: i64,
}

#[derive(Clone, Debug)]
struct Member {
    net: u32,
    capacity: i64,
    /// The share as last seen: for planning only, the saved data is the truth.
    amount: i64,
    modes: [Connection; 6],
    /// The block should redraw its arms.
    arms: bool,
    /// The server tick it last ticked in, `None` before its first tick in this network.
    last: Option<u64>,
}

#[derive(Clone, Debug)]
struct Net {
    members: Vec<Pos>,
    capacity: i64,
    /// Sum of the members' mirrored shares.
    stored: i64,
    fluid: Option<String>,
    /// The acceptors, found again after a change next to a member.
    targets: Option<Vec<Target>>,
    /// The tick in which acceptors last refused part of a send, and the member that saw it. When
    /// that member ticks again a new tick has begun, even if the tick counter stood still.
    saturated: Option<(u64, Pos)>,
    /// A heat network: the server tick its round last ran in (`HeatNetwork.onUpdate`).
    round: Option<u64>,
    /// A heat network's statistics of its last round.
    heat: Option<HeatStats>,
}

/// What `HeatNetwork` keeps of its last update: the Kelvin moved to acceptors that are no conductor
/// (`heatTransferred`), the Kelvin lost to the air (`heatLost`) and the mean temperature (`meanTemp`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeatStats {
    pub transferred: f64,
    pub lost: f64,
    pub mean: f64,
}

/// The networks of one dimension and one kind.
#[derive(Clone, Debug, Default)]
pub struct Networks {
    members: HashMap<Pos, Member>,
    nets: HashMap<u32, Net>,
    next: u32,
}

impl Networks {
    pub fn network_of(&self, pos: Pos) -> Option<u32> {
        self.members.get(&pos).map(|m| m.net)
    }

    pub fn is_member(&self, pos: Pos) -> bool {
        self.members.contains_key(&pos)
    }

    #[cfg(test)]
    pub fn network_count(&self) -> usize {
        self.nets.len()
    }

    /// Members, summed capacity and the mirrored buffer of network `net`.
    #[cfg(test)]
    pub fn stats(&self, net: u32) -> Option<(usize, i64, i64)> {
        self.nets.get(&net).map(|n| (n.members.len(), n.capacity, n.stored))
    }

    /// Whether `fluid` may not enter member `pos`: its network already holds another fluid (an empty
    /// member would take any, and then split off; upstream's network buffer refuses it at insert).
    /// False for a block that is in no network.
    pub fn refuses(&self, pos: Pos, fluid: &str) -> bool {
        self.network_of(pos).and_then(|net| self.fluid(net)).is_some_and(|have| have != fluid)
    }

    pub fn fluid(&self, net: u32) -> Option<&str> {
        self.nets.get(&net).and_then(|n| n.fluid.as_deref())
    }

    fn dissolve(&mut self, net: u32) {
        if let Some(n) = self.nets.remove(&net) {
            for p in n.members {
                self.members.remove(&p);
            }
        }
    }

    fn touch_neighbours(&mut self, pos: Pos) {
        for dir in 0..6 {
            if let Some(m) = self.members.get_mut(&offset(pos, dir)) {
                m.arms = true;
                let net = m.net;
                if let Some(n) = self.nets.get_mut(&net) {
                    n.targets = None;
                }
            }
        }
    }

    /// The block at `pos` became another block, or a side mode of the transmitter there changed. A member's network is searched again on the next
    /// tick (a split or a merge). Networks next to it find their acceptors again, and their members
    /// there redraw their arms.
    pub fn block_replaced(&mut self, pos: Pos) {
        if let Some(net) = self.network_of(pos) {
            self.dissolve(net);
        }
        self.touch_neighbours(pos);
    }

    /// Chunk `chunk` left the world: its members' networks are searched again from the members still
    /// loaded. Their shares stay in the saved chunk.
    pub fn chunk_unloaded(&mut self, chunk: [i32; 2]) {
        let nets: HashSet<u32> =
            self.members.iter().filter(|(p, _)| chunk_of(**p) == chunk).map(|(_, m)| m.net).collect();
        for net in nets {
            self.dissolve(net);
        }
    }

    /// Chunk `chunk` came into the world: networks with members in it or next to it find their
    /// acceptors again, and those members redraw their arms. Its own transmitters join on their tick.
    pub fn chunk_loaded(&mut self, chunk: [i32; 2]) {
        let mut nets = HashSet::new();
        for (p, m) in self.members.iter_mut() {
            let c = chunk_of(*p);
            if (c[0] - chunk[0]).abs() <= 1 && (c[1] - chunk[1]).abs() <= 1 {
                m.arms = true;
                nets.insert(m.net);
            }
        }
        for net in nets {
            if let Some(n) = self.nets.get_mut(&net) {
                n.targets = None;
            }
        }
    }

    /// Searches the network that `seed` belongs to: every transmitter reached through sides that are
    /// not None at either end, holding nothing or the network's fluid (`isCompatibleWith`). Members of
    /// other networks it reaches leave them, and those networks are searched again. Returns its id.
    pub fn form(&mut self, seed: Pos, seed_node: Node, world: &mut dyn World) -> u32 {
        let mut fluid = seed_node.fluid.clone().filter(|_| seed_node.amount > 0);
        let mut nodes: HashMap<Pos, Node> = HashMap::from([(seed, seed_node)]);
        let mut order = vec![seed];
        let mut queue = VecDeque::from([seed]);
        let mut seen: HashMap<Pos, Option<Node>> = HashMap::new();
        while let Some(p) = queue.pop_front() {
            let modes = nodes[&p].modes;
            for dir in 0..6 {
                if modes[dir] == Connection::None || order.len() >= MAX_MEMBERS {
                    continue;
                }
                let q = offset(p, dir);
                if nodes.contains_key(&q) {
                    continue;
                }
                let Some(other) = seen.entry(q).or_insert_with(|| world.node(q)).clone() else { continue };
                if other.modes[cube::opposite(dir)] == Connection::None {
                    continue;
                }
                // A member of another network holds that network's fluid, even when its own share is empty:
                // taking it would only make that network take it back on its next tick.
                let held = other
                    .fluid
                    .clone()
                    .filter(|_| other.amount > 0)
                    .or_else(|| self.network_of(q).and_then(|n| self.fluid(n)).map(str::to_owned));
                match (&fluid, &held) {
                    (Some(a), Some(b)) if a != b => continue,
                    (None, Some(_)) => fluid = held,
                    _ => {}
                }
                nodes.insert(q, other);
                order.push(q);
                queue.push_back(q);
            }
        }
        let others: HashSet<u32> = order.iter().filter_map(|p| self.network_of(*p)).collect();
        for net in others {
            self.dissolve(net);
        }
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        let (mut capacity, mut stored) = (0, 0);
        for p in &order {
            let n = &nodes[p];
            capacity += n.capacity;
            stored += n.amount;
            self.members.insert(*p, Member { net: id, capacity: n.capacity, amount: n.amount, modes: n.modes, arms: true, last: None });
        }
        self.nets.insert(id, Net { members: order, capacity, stored, fluid, targets: None, saturated: None, round: None, heat: None });
        id
    }

    fn set_mirror(&mut self, pos: Pos, amount: i64) {
        let Some(m) = self.members.get_mut(&pos) else { return };
        let delta = amount - m.amount;
        m.amount = amount;
        if let Some(n) = self.nets.get_mut(&m.net) {
            n.stored += delta;
            if n.stored <= 0 {
                n.stored = n.stored.max(0);
                n.fluid = None;
            }
        }
    }

    fn find_targets(&self, net: u32, world: &mut dyn World) -> Vec<Target> {
        let mut targets = Vec::new();
        let Some(n) = self.nets.get(&net) else { return targets };
        for &p in &n.members {
            let modes = self.members[&p].modes;
            for dir in 0..6 {
                if !sends(modes[dir]) || self.members.contains_key(&offset(p, dir)) {
                    continue;
                }
                if let Some(tag) = world.acceptor(p, dir) {
                    targets.push(Target { member: p, dir, tag });
                }
            }
        }
        targets
    }

    /// One tick of the transmitter `own`: joins or finds its network, pulls on its Pull sides, sends
    /// its share to the network's acceptors and passes its excess over the fill level to emptier
    /// members. `own.node` is updated with what it holds after; the caller saves that. Returns
    /// whether its arms should be redrawn.
    pub fn tick_member(&mut self, now: u64, own: &mut Own, world: &mut dyn World) -> bool {
        let pos = own.pos;
        if own.node.amount <= 0 {
            own.node.amount = 0;
            own.node.fluid = None;
        }
        // A changed mode, or a fluid that does not match the network's, means another network.
        if let Some(m) = self.members.get(&pos) {
            let net = m.net;
            let clash = match (&own.node.fluid, self.nets.get(&net).and_then(|n| n.fluid.as_ref())) {
                (Some(a), Some(b)) => a != b,
                _ => false,
            };
            if clash || m.modes != own.node.modes || m.capacity != own.node.capacity {
                self.dissolve(net);
            }
        }
        let net = match self.network_of(pos) {
            Some(net) => net,
            None => self.form(pos, own.node.clone(), world),
        };
        self.set_mirror(pos, own.node.amount);
        if let Some(m) = self.members.get_mut(&pos) {
            m.last = Some(now);
        }
        // The member that saw the acceptors saturated ticks again: a new tick has begun.
        if let Some(n) = self.nets.get_mut(&net) {
            if n.saturated.is_some_and(|(_, p)| p == pos) {
                n.saturated = None;
            }
        }
        if let (Some(n), Some(f)) = (self.nets.get_mut(&net), own.node.fluid.as_ref()) {
            n.fluid.get_or_insert_with(|| f.clone());
        }

        // Pull sides (`pullFromAcceptors`).
        for dir in 0..6 {
            if own.node.modes[dir] != Connection::Pull || self.is_member(offset(pos, dir)) {
                continue;
            }
            let max = (own.node.capacity - own.node.amount).min(own.pull);
            if max <= 0 {
                break;
            }
            let want = own.node.fluid.clone().or_else(|| self.fluid(net).map(str::to_owned));
            let (fluid, got) = world.pull(pos, dir, want.as_deref(), max);
            let got = got.clamp(0, max);
            if got > 0 {
                own.node.amount += got;
                if own.node.fluid.is_none() {
                    own.node.fluid = fluid;
                }
            }
        }
        self.set_mirror(pos, own.node.amount);
        if let (Some(n), Some(f)) = (self.nets.get_mut(&net), own.node.fluid.as_ref()) {
            n.fluid.get_or_insert_with(|| f.clone());
        }

        // Send the own share to the network's acceptors (`tickEmit`).
        let saturated = self.nets.get(&net).is_some_and(|n| n.saturated.is_some_and(|(t, p)| t == now && p != pos));
        if own.node.amount > 0 && !saturated {
            if self.nets.get(&net).is_some_and(|n| n.targets.is_none()) {
                let found = self.find_targets(net, world);
                if let Some(n) = self.nets.get_mut(&net) {
                    n.targets = Some(found);
                }
            }
            // Only through members that tick: a member in a loaded chunk that does not tick (a border
            // chunk) may be the next to leave, and a write next to a leaving chunk can be lost.
            let targets: Vec<Target> = self
                .nets
                .get(&net)
                .and_then(|n| n.targets.as_ref())
                .map(|t| t.iter().filter(|t| self.ticking(t.member, now)).copied().collect())
                .unwrap_or_default();
            if !targets.is_empty() {
                let fluid = own.node.fluid.clone();
                let amount = own.node.amount;
                let sent = split(amount, targets.len(), &mut |i, a| world.emit(targets[i], fluid.as_deref(), a));
                if sent < amount {
                    if let Some(n) = self.nets.get_mut(&net) {
                        n.saturated = Some((now, pos));
                    }
                }
                own.node.amount -= sent;
                if own.node.amount <= 0 {
                    own.node.amount = 0;
                    own.node.fluid = None;
                }
                self.set_mirror(pos, own.node.amount);
            }
        }

        // Pass the excess over the fill level to emptier members (shared capacity).
        self.spill(net, own, world);
        self.set_mirror(pos, own.node.amount);
        self.members.get_mut(&pos).is_some_and(|m| std::mem::take(&mut m.arms))
    }

    /// One tick of the conductor at `pos` (modes `modes`): it joins or finds its heat network, and
    /// when it is the first of that network to tick in `now` it gets the members that take part in
    /// this round (those that ticked in this or the last server tick, in the order the search found
    /// them, itself included) to run `HeatNetwork.onUpdate` on. The others get `None`. The second
    /// value is whether the block should redraw its arms.
    pub fn heat_tick(&mut self, now: u64, pos: Pos, modes: [Connection; 6], world: &mut dyn World) -> (Option<Vec<Pos>>, bool) {
        if let Some(m) = self.members.get(&pos) {
            if m.modes != modes {
                let net = m.net;
                self.dissolve(net);
            }
        }
        let net = match self.network_of(pos) {
            Some(net) => net,
            None => self.form(pos, Node { capacity: 0, amount: 0, fluid: None, modes }, world),
        };
        if let Some(m) = self.members.get_mut(&pos) {
            m.last = Some(now);
        }
        let arms = self.members.get_mut(&pos).is_some_and(|m| std::mem::take(&mut m.arms));
        let Some(n) = self.nets.get(&net) else { return (None, arms) };
        if n.round == Some(now) {
            return (None, arms);
        }
        let round: Vec<Pos> = n.members.iter().copied().filter(|p| *p == pos || self.ticking(*p, now)).collect();
        if let Some(n) = self.nets.get_mut(&net) {
            n.round = Some(now);
        }
        (Some(round), arms)
    }

    /// Records the statistics of the heat round just run by a member at `pos`.
    pub fn set_heat_stats(&mut self, pos: Pos, stats: HeatStats) {
        if let Some(net) = self.network_of(pos) {
            if let Some(n) = self.nets.get_mut(&net) {
                n.heat = Some(stats);
            }
        }
    }

    pub fn heat_stats(&self, pos: Pos) -> Option<HeatStats> {
        self.network_of(pos).and_then(|net| self.nets.get(&net)).and_then(|n| n.heat)
    }

    /// Whether the member at `pos` ticked in this server tick or the one before.
    fn ticking(&self, pos: Pos, now: u64) -> bool {
        self.members.get(&pos).and_then(|m| m.last).is_some_and(|t| t + 1 >= now)
    }

    fn spill(&mut self, net: u32, own: &mut Own, world: &mut dyn World) {
        let Some(n) = self.nets.get(&net) else { return };
        if n.members.len() < 2 || n.capacity <= 0 || own.node.amount <= 0 {
            return;
        }
        let (stored, capacity) = (n.stored as i128, n.capacity as i128);
        let level = |cap: i64| (cap as i128 * stored / capacity) as i64;
        let mut excess = own.node.amount - level(own.node.capacity);
        if excess <= 0 {
            return;
        }
        // The emptiest members by fill ratio, below the level. Each may take up to its whole room,
        // so a few writes move a large excess; one filled past the level passes it on in its tick.
        // Only members that tick: a share in one that does not would never be sent on.
        let now = self.members.get(&own.pos).and_then(|m| m.last).unwrap_or(0);
        let mut below: Vec<(Pos, i64)> = n
            .members
            .iter()
            .filter(|p| **p != own.pos && self.ticking(**p, now))
            .filter_map(|p| {
                let m = &self.members[p];
                (m.amount < level(m.capacity)).then_some((*p, m.capacity - m.amount))
            })
            .collect();
        below.sort_by(|a, b| {
            let (ma, mb) = (&self.members[&a.0], &self.members[&b.0]);
            (ma.amount as i128 * mb.capacity as i128).cmp(&(mb.amount as i128 * ma.capacity as i128)).then(a.0.cmp(&b.0))
        });
        let fluid = own.node.fluid.clone();
        for (p, room) in below.into_iter().take(SPILL_TARGETS) {
            if excess <= 0 {
                break;
            }
            let want = room.min(excess);
            let took = world.spill(p, fluid.as_deref(), want).clamp(0, want);
            if took > 0 {
                excess -= took;
                own.node.amount -= took;
                let mirror = self.members[&p].amount + took;
                self.set_mirror(p, mirror);
            }
        }
        if own.node.amount <= 0 {
            own.node.amount = 0;
            own.node.fluid = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_NORMAL: [Connection; 6] = [Connection::Normal; 6];

    #[derive(Clone)]
    struct Cell {
        node: Node,
    }

    /// A test world: transmitters of one kind, sinks that take up to `room` and count it, and
    /// sources that give up to what they hold.
    #[derive(Default)]
    struct Fake {
        cells: HashMap<Pos, Cell>,
        sinks: HashMap<Pos, (i64, i64)>,
        sources: HashMap<Pos, (Option<String>, i64)>,
        emits: usize,
    }

    impl Fake {
        fn cable(&mut self, pos: Pos, capacity: i64, amount: i64) {
            self.cells.insert(pos, Cell { node: Node { capacity, amount, fluid: None, modes: ALL_NORMAL } });
        }
        fn pipe(&mut self, pos: Pos, capacity: i64, fluid: &str, amount: i64) {
            let fluid = (amount > 0).then(|| fluid.to_owned());
            self.cells.insert(pos, Cell { node: Node { capacity, amount, fluid, modes: ALL_NORMAL } });
        }
        fn held(&self) -> i64 {
            self.cells.values().map(|c| c.node.amount).sum()
        }
        fn sunk(&self) -> i64 {
            self.sinks.values().map(|s| s.1).sum()
        }
        fn source_left(&self) -> i64 {
            self.sources.values().map(|s| s.1).sum()
        }
        /// One game tick: every transmitter ticks once, in position order.
        fn tick(&mut self, reg: &mut Networks, now: u64) {
            let mut order: Vec<Pos> = self.cells.keys().copied().collect();
            order.sort();
            for pos in order {
                let Some(cell) = self.cells.get(&pos) else { continue };
                let mut own = Own { pos, node: cell.node.clone(), pull: 250 };
                reg.tick_member(now, &mut own, self);
                self.cells.get_mut(&pos).unwrap().node = own.node;
            }
        }
    }

    impl World for Fake {
        fn node(&mut self, pos: Pos) -> Option<Node> {
            self.cells.get(&pos).map(|c| c.node.clone())
        }
        fn acceptor(&mut self, member: Pos, dir: usize) -> Option<u8> {
            self.sinks.contains_key(&offset(member, dir)).then_some(0)
        }
        fn emit(&mut self, target: Target, _fluid: Option<&str>, amount: i64) -> i64 {
            self.emits += 1;
            let sink = self.sinks.get_mut(&offset(target.member, target.dir)).unwrap();
            let took = amount.min(sink.0);
            sink.0 -= took;
            sink.1 += took;
            took
        }
        fn pull(&mut self, member: Pos, dir: usize, fluid: Option<&str>, max: i64) -> (Option<String>, i64) {
            let Some(src) = self.sources.get_mut(&offset(member, dir)) else { return (None, 0) };
            if fluid.is_some() && src.0.as_deref() != fluid {
                return (None, 0);
            }
            let took = max.min(src.1);
            src.1 -= took;
            (src.0.clone(), took)
        }
        fn spill(&mut self, to: Pos, fluid: Option<&str>, amount: i64) -> i64 {
            let Some(cell) = self.cells.get_mut(&to) else { return 0 };
            let n = &mut cell.node;
            if n.amount > 0 && n.fluid.as_deref() != fluid {
                return 0;
            }
            let took = amount.min(n.capacity - n.amount);
            n.amount += took;
            if took > 0 {
                n.fluid = fluid.map(str::to_owned);
            }
            took
        }
    }

    fn line(world: &mut Fake, len: i32, capacity: i64) {
        for x in 0..len {
            world.cable([x, 0, 0], capacity, 0);
        }
    }

    #[test]
    fn split_is_even_with_the_remainder_first() {
        let mut got = vec![0; 3];
        let sent = split(10, 3, &mut |i, a| {
            got[i] += a;
            a
        });
        assert_eq!((sent, got), (10, vec![4, 3, 3]));
    }

    #[test]
    fn split_gives_what_one_refuses_to_the_others() {
        // Target 0 takes at most 10; the other two share the rest.
        let mut room = [10, 1_000, 1_000];
        let sent = split(900, 3, &mut |i, a| {
            let took = a.min(room[i]);
            room[i] -= took;
            took
        });
        assert_eq!(sent, 900);
        assert_eq!(room, [0, 555, 555]);
        // Nobody takes anything: nothing is sent, and a liar is clamped.
        assert_eq!(split(100, 2, &mut |_, _| 0), 0);
        assert_eq!(split(100, 1, &mut |_, a| a + 50), 100);
        assert_eq!(split(0, 3, &mut |_, _| panic!("nothing to send")), 0);
        assert_eq!(split(5, 0, &mut |_, _| panic!("no targets")), 0);
    }

    #[test]
    fn a_line_forms_one_network_with_the_summed_capacity() {
        let mut w = Fake::default();
        line(&mut w, 10, 8_000);
        w.cells.get_mut(&[0, 0, 0]).unwrap().node.amount = 5_000;
        let mut reg = Networks::default();
        w.tick(&mut reg, 1);
        assert_eq!(reg.network_count(), 1);
        let net = reg.network_of([9, 0, 0]).unwrap();
        assert_eq!(reg.stats(net), Some((10, 80_000, 5_000)));
    }

    #[test]
    fn the_whole_buffer_reaches_a_far_acceptor_in_one_tick() {
        let mut w = Fake::default();
        line(&mut w, 100, 8_000);
        for x in 0..100 {
            w.cells.get_mut(&[x, 0, 0]).unwrap().node.amount = 1_000;
        }
        w.sinks.insert([100, 0, 0], (1_000_000, 0));
        let mut reg = Networks::default();
        // In the first tick the members not yet ticked are not used to reach acceptors; from the
        // second, every member's share reaches the far acceptor in the same tick.
        w.tick(&mut reg, 1);
        let first = w.sunk();
        assert_eq!(first, 1_000, "only the last member, next to the acceptor, had ticked");
        w.tick(&mut reg, 2);
        assert_eq!(w.sunk(), 100_000);
        assert_eq!(w.held(), 0);
    }

    #[test]
    fn a_backed_up_network_levels_out_and_conserves_every_tick() {
        // Energy pours into one end of a 120-cable line; a slow sink at the other end. Each tick the
        // total in cables plus the sink equals what came in, and the line holds up to its summed capacity.
        let mut w = Fake::default();
        line(&mut w, 120, 8_000);
        w.sinks.insert([120, 0, 0], (5_000, 0));
        let mut reg = Networks::default();
        let mut added = 0;
        for now in 0..400 {
            // Ingress through the first cable's own buffer, as Horizon's capability does it.
            let first = &mut w.cells.get_mut(&[0, 0, 0]).unwrap().node;
            let put = (first.capacity - first.amount).min(8_000);
            first.amount += put;
            added += put;
            w.tick(&mut reg, now);
            assert_eq!(w.held() + w.sunk(), added, "tick {now}");
            for c in w.cells.values() {
                assert!(c.node.amount >= 0 && c.node.amount <= c.node.capacity);
            }
        }
        assert_eq!(w.sunk(), 5_000);
        // Far more than one cable's 8,000 is stored: the network's capacity is shared.
        assert!(w.held() > 900_000, "held {}", w.held());
    }

    #[test]
    fn a_saturated_network_stops_sending_for_the_tick() {
        let mut w = Fake::default();
        line(&mut w, 50, 8_000);
        for x in 0..50 {
            w.cells.get_mut(&[x, 0, 0]).unwrap().node.amount = 8_000;
        }
        w.sinks.insert([-1, 0, 0], (100, 0));
        let mut reg = Networks::default();
        w.tick(&mut reg, 1);
        assert_eq!(w.sunk(), 100);
        assert_eq!(w.emits, 1, "only the first member offered; the rest saw the network saturated");
    }

    #[test]
    fn placing_a_bridge_merges_and_breaking_it_splits_without_dup() {
        let mut w = Fake::default();
        for x in [0, 1, 2, 4, 5, 6] {
            w.cable([x, 0, 0], 8_000, 3_000);
        }
        let mut reg = Networks::default();
        w.tick(&mut reg, 1);
        assert_eq!(reg.network_count(), 2);
        let total = w.held();
        // Place the bridge.
        w.cable([3, 0, 0], 8_000, 0);
        reg.block_replaced([3, 0, 0]);
        w.tick(&mut reg, 2);
        assert_eq!(reg.network_count(), 1);
        assert_eq!(reg.stats(reg.network_of([0, 0, 0]).unwrap()).map(|s| (s.0, s.1)), Some((7, 56_000)));
        assert_eq!(w.held(), total);
        for now in 3..20 {
            w.tick(&mut reg, now);
        }
        assert_eq!(w.held(), total);
        // Break it: its share goes with it (upstream loses a broken transmitter's share too).
        let lost = w.cells.remove(&[3, 0, 0]).unwrap().node.amount;
        reg.block_replaced([3, 0, 0]);
        w.tick(&mut reg, 20);
        assert_eq!(reg.network_count(), 2);
        assert_eq!(w.held(), total - lost);
        assert_ne!(reg.network_of([0, 0, 0]), reg.network_of([6, 0, 0]));
    }

    #[test]
    fn reload_and_chunk_unload_neither_dup_nor_lose() {
        let mut w = Fake::default();
        // Cables across a chunk border (x 14..18).
        for x in 10..30 {
            w.cable([x, 0, 0], 128_000, (x as i64) * 1_000);
        }
        let total = w.held();
        let mut reg = Networks::default();
        for now in 0..10 {
            w.tick(&mut reg, now);
            assert_eq!(w.held(), total);
        }
        // A restart drops the registry; the saved shares are all there is.
        let mut reg = Networks::default();
        w.tick(&mut reg, 10);
        assert_eq!(w.held(), total);
        assert_eq!(reg.stats(reg.network_of([10, 0, 0]).unwrap()).unwrap().2, total);
        // Chunk 1 unloads: its cables leave the world with their shares saved.
        reg.chunk_unloaded([1, 0]);
        let unloaded: HashMap<Pos, Cell> = w.cells.iter().filter(|(p, _)| chunk_of(**p) == [1, 0]).map(|(p, c)| (*p, c.clone())).collect();
        w.cells.retain(|p, _| chunk_of(*p) != [1, 0]);
        let loaded = w.held();
        for now in 11..20 {
            w.tick(&mut reg, now);
            assert_eq!(w.held(), loaded);
        }
        // It comes back.
        w.cells.extend(unloaded);
        reg.chunk_loaded([1, 0]);
        for now in 20..30 {
            w.tick(&mut reg, now);
            assert_eq!(w.held(), total);
        }
        assert_eq!(reg.network_count(), 1);
    }

    #[test]
    fn pipes_with_different_fluids_never_join() {
        let mut w = Fake::default();
        w.pipe([0, 0, 0], 2_000, "minecraft:water", 1_000);
        w.pipe([1, 0, 0], 2_000, "minecraft:water", 0);
        w.pipe([2, 0, 0], 2_000, "minecraft:lava", 1_000);
        w.pipe([3, 0, 0], 2_000, "minecraft:lava", 500);
        let mut reg = Networks::default();
        for now in 0..20 {
            w.tick(&mut reg, now);
        }
        assert_eq!(reg.network_count(), 2);
        assert_eq!(reg.network_of([0, 0, 0]), reg.network_of([1, 0, 0]));
        assert_ne!(reg.network_of([1, 0, 0]), reg.network_of([2, 0, 0]));
        let lava: i64 = [[2, 0, 0], [3, 0, 0]].iter().map(|p| w.cells[p].node.amount).sum();
        assert_eq!(lava, 1_500);
        assert!(w.cells.values().all(|c| c.node.amount == 0 || c.node.fluid.is_some()));
        assert_eq!(w.cells[&[1, 0, 0]].node.fluid.as_deref().unwrap_or("minecraft:water"), "minecraft:water");
    }

    /// An empty pipe in a water network refuses lava, takes water; a block outside any network refuses nothing.
    #[test]
    fn an_empty_pipe_of_a_network_refuses_another_fluid() {
        let mut w = Fake::default();
        w.pipe([0, 0, 0], 2_000, "minecraft:water", 1_000);
        w.pipe([1, 0, 0], 2_000, "minecraft:water", 0);
        let mut reg = Networks::default();
        for now in 0..5 {
            w.tick(&mut reg, now);
        }
        assert!(reg.refuses([1, 0, 0], "minecraft:lava"));
        assert!(!reg.refuses([1, 0, 0], "minecraft:water"));
        assert!(!reg.refuses([9, 9, 9], "minecraft:lava"), "no network, no refusal");
        // An all-empty network holds no fluid yet: anything may enter.
        let mut e = Fake::default();
        e.pipe([0, 0, 0], 2_000, "minecraft:water", 0);
        let mut reg = Networks::default();
        e.tick(&mut reg, 0);
        assert!(!reg.refuses([0, 0, 0], "minecraft:lava"));
    }

    #[test]
    fn modes_none_push_and_pull() {
        let mut w = Fake::default();
        line(&mut w, 4, 8_000);
        // None between 1 and 2 cuts the line in two.
        w.cells.get_mut(&[1, 0, 0]).unwrap().node.modes[5] = Connection::None;
        let mut reg = Networks::default();
        w.tick(&mut reg, 0);
        assert_eq!(reg.network_count(), 2);

        // Pull: cable 0 pulls from a source at its west side, up to 250 per tick, and never sends there.
        let mut w = Fake::default();
        line(&mut w, 3, 8_000);
        w.cells.get_mut(&[0, 0, 0]).unwrap().node.modes[4] = Connection::Pull;
        w.sources.insert([-1, 0, 0], (None, 1_000));
        w.sinks.insert([3, 0, 0], (100_000, 0));
        let mut reg = Networks::default();
        for now in 0..2 {
            w.tick(&mut reg, now);
        }
        assert_eq!(w.source_left(), 500);
        assert_eq!(w.sunk(), 500);
        // A Push side sends but the network does not list a Pull side's block as an acceptor.
        w.sinks.insert([-1, 0, 0], (100_000, 0));
        let mut reg = Networks::default();
        w.cells.get_mut(&[0, 0, 0]).unwrap().node.amount = 1_000;
        w.cells.get_mut(&[2, 0, 0]).unwrap().node.modes[5] = Connection::Push;
        w.tick(&mut reg, 5);
        w.tick(&mut reg, 6);
        assert_eq!(w.sinks[&[-1, 0, 0]].1, 0, "nothing goes out of a Pull side");
        assert!(w.sinks[&[3, 0, 0]].1 > 500, "a Push side sends");
    }

    #[test]
    fn an_empty_pipe_between_two_fluids_does_not_flip_networks() {
        // 5 mB water at one end, 20 empty pipes, then lava: the lava network never takes the empties
        // from the water network, so neither is searched again each tick.
        let mut w = Fake::default();
        w.pipe([0, 0, 0], 2_000, "minecraft:water", 5);
        for x in 1..21 {
            w.pipe([x, 0, 0], 2_000, "minecraft:water", 0);
        }
        w.pipe([21, 0, 0], 2_000, "minecraft:lava", 2_000);
        w.pipe([22, 0, 0], 2_000, "minecraft:lava", 2_000);
        let mut reg = Networks::default();
        w.tick(&mut reg, 0);
        let ids = (reg.network_of([0, 0, 0]), reg.network_of([20, 0, 0]), reg.network_of([22, 0, 0]));
        assert_eq!(ids.0, ids.1);
        assert_ne!(ids.1, ids.2);
        for now in 1..30 {
            w.tick(&mut reg, now);
            assert_eq!((reg.network_of([0, 0, 0]), reg.network_of([20, 0, 0]), reg.network_of([22, 0, 0])), ids, "tick {now}");
        }
        assert_eq!(w.cells[&[22, 0, 0]].node.amount + w.cells[&[21, 0, 0]].node.amount, 4_000);
    }

    #[test]
    fn nothing_is_spilled_into_or_sent_through_members_that_do_not_tick() {
        // Cables 0..10; 5..10 are in a loaded chunk that does not tick.
        let mut w = Fake::default();
        line(&mut w, 10, 8_000);
        w.sinks.insert([10, 0, 0], (1_000_000, 0));
        w.cells.get_mut(&[0, 0, 0]).unwrap().node.amount = 8_000;
        let mut reg = Networks::default();
        for now in 0..20 {
            for x in 0..5 {
                let pos = [x, 0, 0];
                let mut own = Own { pos, node: w.cells[&pos].node.clone(), pull: 250 };
                reg.tick_member(now, &mut own, &mut w);
                w.cells.get_mut(&pos).unwrap().node = own.node;
            }
        }
        assert!((5..10).all(|x| w.cells[&[x, 0, 0]].node.amount == 0), "no share sits in a member that does not tick");
        assert_eq!(w.sunk(), 0, "the acceptor next to a member that does not tick gets nothing");
        assert_eq!(w.held(), 8_000);
    }

    #[test]
    fn saturation_ends_when_its_member_ticks_again_even_without_a_counter() {
        let mut w = Fake::default();
        line(&mut w, 3, 8_000);
        for x in 0..3 {
            w.cells.get_mut(&[x, 0, 0]).unwrap().node.amount = 1_000;
        }
        w.sinks.insert([-1, 0, 0], (100, 0));
        let mut reg = Networks::default();
        // The counter never moves.
        w.tick(&mut reg, 7);
        assert_eq!(w.sunk(), 100);
        w.sinks.get_mut(&[-1, 0, 0]).unwrap().0 = 10_000;
        w.tick(&mut reg, 7);
        assert_eq!(w.sunk(), 3_000);
    }

    #[test]
    fn modes_round_trip_through_bytes() {
        let modes = [Connection::Normal, Connection::Push, Connection::Pull, Connection::None, Connection::Normal, Connection::Pull];
        assert_eq!(modes_from_bytes(&modes_to_bytes(&modes)), modes);
        assert_eq!(modes_from_bytes(&[]), ALL_NORMAL);
        assert!(sends(Connection::Push) && !sends(Connection::Pull) && !sends(Connection::None));
        assert!(accepts(Connection::Pull) && !accepts(Connection::Push) && accepts(Connection::Normal));
    }

    fn heat_line(f: &mut Fake, from: Pos, len: i32) -> Vec<Pos> {
        let mut out = Vec::new();
        for i in 0..len {
            let p = [from[0] + i, from[1], from[2]];
            f.cable(p, 0, 0);
            out.push(p);
        }
        out
    }

    #[test]
    fn a_heat_network_runs_one_round_per_tick_with_its_ticking_members() {
        let mut f = Fake::default();
        let line = heat_line(&mut f, [0, 0, 0], 4);
        let mut reg = Networks::default();
        // The first to tick runs the round; the rest of the same tick do not. Only members that
        // ticked this or the last tick take part: in the first tick that is the runner alone.
        let (round, arms) = reg.heat_tick(1, line[0], ALL_NORMAL, &mut f);
        assert_eq!(round, Some(vec![line[0]]));
        assert!(arms);
        for p in &line[1..] {
            assert_eq!(reg.heat_tick(1, *p, ALL_NORMAL, &mut f).0, None);
        }
        // Next tick: all four ticked in the tick before, in the search's order.
        let (round, arms) = reg.heat_tick(2, line[2], ALL_NORMAL, &mut f);
        assert_eq!(round.map(|r| r.len()), Some(4));
        assert!(!arms);
        assert_eq!(reg.heat_tick(2, line[0], ALL_NORMAL, &mut f).0, None);
        assert_eq!(reg.network_count(), 1);
    }

    #[test]
    fn heat_networks_merge_split_and_keep_statistics() {
        let mut f = Fake::default();
        let line = heat_line(&mut f, [0, 0, 0], 3);
        let mut reg = Networks::default();
        reg.heat_tick(1, line[0], ALL_NORMAL, &mut f);
        let stats = HeatStats { transferred: 1.5, lost: 0.5, mean: 310.0 };
        reg.set_heat_stats(line[0], stats);
        assert_eq!(reg.heat_stats(line[2]), Some(stats));
        // A block replaced in the middle splits the line: two networks after both ends tick.
        f.cells.remove(&line[1]);
        reg.block_replaced(line[1]);
        reg.heat_tick(2, line[0], ALL_NORMAL, &mut f);
        reg.heat_tick(2, line[2], ALL_NORMAL, &mut f);
        assert_eq!(reg.network_count(), 2);
        assert_ne!(reg.network_of(line[0]), reg.network_of(line[2]));
        assert_eq!(reg.heat_stats(line[0]), None);
        // A None side at one end keeps the conductors apart without any block change.
        f.cable(line[1], 0, 0);
        reg.block_replaced(line[1]);
        let mut modes = ALL_NORMAL;
        modes[cube::EAST] = Connection::None;
        f.cells.get_mut(&line[0]).unwrap().node.modes = modes;
        reg.heat_tick(3, line[0], modes, &mut f);
        reg.heat_tick(3, line[1], ALL_NORMAL, &mut f);
        assert_ne!(reg.network_of(line[0]), reg.network_of(line[1]));
        assert_eq!(reg.network_of(line[1]), reg.network_of(line[2]));
    }
}
