//! The Network Reader (M07, Wave 5): a right click on a block prints upstream's
//! `ItemNetworkReader.useOn` lines in chat.
//!
//! - On a transmitter (cable, pipe, tube, conductor, Logistical Transporter): its network's
//!   transmitters and acceptors; for buffered networks (energy, fluids, chemicals) what is needed,
//!   the buffer and the capacity; for conductors the clicked one's temperature.
//! - On a Heat Generator: its temperature.
//! - On any other block entity: for each network touching it, the transmission type and the
//!   block's sides it is connected on.
//!
//! **Hook point for shared networks.** Horizon has no transmitter networks yet: each transmitter
//! is its own block entity (`transmitter.rs`, `transporter.rs`). `read_network` is the one place
//! that turns the world into a network summary: today it walks the connected transmitters of the
//! clicked one's kind along their arms (block states) and sums the per-block buffers. When shared
//! networks exist (session w5-networks), replace its body with a lookup of the network that holds
//! `pos`; the printing below only needs a `Network`.
//!
//! Not given (upstream prints a line only when it has a value, `sendMessageIfNonNull`):
//! throughput (no per-network flow is counted per tick), the debug network list (sneak on air).

use std::collections::{BTreeSet, HashSet, VecDeque};

use mod_api::{Flow, ServerHost, Text};

use crate::compat::{self, HostExt, ServerExt};
use crate::{chemicals, cube, generator, generators, induction, offset, read_energy, tanks, transmitter, transporter, ENERGY};

pub const ITEM: &str = "mekanism:network_reader";

/// At most this many transmitters are walked for one network.
const LIMIT: usize = 4_096;

type Pos = [i32; 3];

/// What a transmitter network is, as far as the reader tells.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Energy,
    Fluids,
    Chemicals,
    Heat,
    Items,
}

impl Kind {
    fn of(block: &str) -> Option<Kind> {
        if let Some(t) = transmitter::tier_of(block) {
            return Some(match t.kind {
                transmitter::Kind::Cable => Kind::Energy,
                transmitter::Kind::Pipe => Kind::Fluids,
                transmitter::Kind::Tube => Kind::Chemicals,
                transmitter::Kind::Conductor => Kind::Heat,
            });
        }
        transporter::tier_of(block).map(|_| Kind::Items)
    }

    /// `TransmissionType`'s name (`transmission.mekanism.*`).
    fn label(self) -> Text {
        let (key, fallback) = match self {
            Kind::Energy => ("energy", "Energy"),
            Kind::Fluids => ("fluids", "Fluids"),
            Kind::Chemicals => ("chemicals", "Chemicals"),
            Kind::Heat => ("heat", "Heat"),
            Kind::Items => ("items", "Items"),
        };
        compat::translate_with_fallback(&format!("transmission.mekanism.{key}"), fallback, &[])
    }
}

/// A network's summary: what `DynamicNetwork` and its data handler tell the reader.
pub struct Network {
    pub kind: Kind,
    pub transmitters: Vec<Pos>,
    /// Non-transmitter blocks an arm of the network reaches.
    pub acceptors: BTreeSet<Pos>,
    /// Energy (FE) or mB held, and the capacity: buffered networks only.
    pub stored: i64,
    pub capacity: i64,
    /// The fluid or chemical held (the first found).
    pub contents: Option<String>,
    /// Mean temperature (K): heat networks only.
    pub mean_temperature: Option<f64>,
}

fn joined(host: &dyn mod_api::Host, pos: Pos, dir: usize) -> bool {
    host.block_property(pos, cube::DIR_NAMES[dir]).as_deref() == Some("true")
}

fn ambient(host: &dyn mod_api::Host, pos: Pos) -> f64 {
    generator::ambient_temp(generator::climate(host.biome(pos).as_deref()).0 as f64)
}

/// The network of the transmitter at `pos`: the hook point (see the module doc). Today: the
/// transmitters of its kind joined to it by arms, and the sum of their own buffers.
pub fn read_network(host: &mut dyn ServerHost, pos: Pos) -> Option<Network> {
    let kind = Kind::of(&host.block(pos))?;
    let mut seen = HashSet::from([pos]);
    let mut queue = VecDeque::from([pos]);
    let mut net = Network {
        kind,
        transmitters: Vec::new(),
        acceptors: BTreeSet::new(),
        stored: 0,
        capacity: 0,
        contents: None,
        mean_temperature: None,
    };
    let mut temperatures = 0.0;
    while let Some(p) = queue.pop_front() {
        let block = host.block(p);
        net.transmitters.push(p);
        let nbt = host.mod_block_entity(p).map(|m| m.nbt.clone()).unwrap_or_default();
        if let Some(t) = transmitter::tier_of(&block) {
            match t.kind {
                transmitter::Kind::Cable => {
                    net.stored += i64::from(read_energy(&nbt, ENERGY));
                    net.capacity += i64::from(t.capacity);
                }
                transmitter::Kind::Pipe | transmitter::Kind::Tube => {
                    let (fluid, amount) = tanks::read_fluid(&nbt);
                    if net.contents.is_none() {
                        net.contents = fluid.clone();
                    }
                    if fluid.is_some() && fluid == net.contents {
                        net.stored += i64::from(amount);
                    }
                    net.capacity += i64::from(t.capacity);
                }
                transmitter::Kind::Conductor => {
                    let heat = generators::read_double(&nbt, generators::HEAT).unwrap_or_else(|| ambient(host, p));
                    temperatures += transmitter::Cell::conductor(t, Some(heat), 0.0).temperature();
                }
            }
        }
        for d in 0..6 {
            if !joined(host, p, d) {
                continue;
            }
            let np = offset(p, d);
            if Kind::of(&host.block(np)) == Some(kind) {
                if net.transmitters.len() + queue.len() < LIMIT && seen.insert(np) {
                    queue.push_back(np);
                }
            } else {
                net.acceptors.insert(np);
            }
        }
    }
    if kind == Kind::Heat {
        net.mean_temperature = Some(temperatures / net.transmitters.len() as f64);
    }
    Some(net)
}

fn colored(text: Text, color: &str) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(color.to_owned());
    text.with_style(style)
}

/// `NETWORK_READER_*` lines: gray label, dark gray value.
fn line(host: &mut dyn ServerHost, player: u128, key: &str, fallback: &str, value: Text) {
    let text = compat::translate_with_fallback(&format!("network_reader.mekanism.{key}"), fallback, &[colored(value, "dark_gray")]);
    host.tell(player, colored(text, "gray"));
}

/// `displayBorder`: `------------- [title] -------------`.
fn border(host: &mut dyn ServerHost, player: u128, title: Text) {
    let dashes = colored(Text::literal("-------------"), "gray");
    let text = compat::translate_with_fallback("network_reader.mekanism.border", "%1$s %2$s %1$s", &[dashes, colored(title, "dark_blue")]);
    host.tell(player, text);
}

fn bracketed(inner: Text) -> Text {
    compat::translate_with_fallback("generic.mekanism.square_bracket", "[%1$s]", &[inner])
}

fn end_border(host: &mut dyn ServerHost, player: u128) {
    border(host, player, Text::literal("[=======]"));
}

fn temperature(kelvin: f64) -> Text {
    Text::literal(format!("{kelvin:.2} K"))
}

fn mekanism() -> Text {
    compat::translate_with_fallback("constants.mekanism.mod_name", "Mekanism", &[])
}

/// `displayTransmitterInfo`.
fn tell_network(host: &mut dyn ServerHost, player: u128, pos: Pos) {
    let Some(net) = read_network(host, pos) else { return };
    border(host, player, bracketed(mekanism()));
    line(host, player, "transmitters", " *Transmitters: %1$s", Text::literal(net.transmitters.len().to_string()));
    line(host, player, "acceptors", " *Acceptors: %1$s", Text::literal(net.acceptors.len().to_string()));
    match net.kind {
        Kind::Energy => {
            // `EnergyNetwork`: needed is the room in the network's buffer.
            line(host, player, "needed", " *Needed: %1$s", Text::literal(induction::energy_text(net.capacity - net.stored)));
            line(host, player, "buffer", " *Buffer: %1$s", Text::literal(induction::energy_text(net.stored)));
            line(host, player, "capacity", " *Capacity: %1$s", Text::literal(net.capacity.to_string()));
        }
        Kind::Fluids | Kind::Chemicals => {
            // `DynamicBufferedResourceNetwork.getStoredInfo`: "None" or "<contents> (<amount> mB)".
            let buffer = match &net.contents {
                Some(id) if net.stored > 0 => compat::translate_with_fallback(
                    "network.mekanism.mb_stored",
                    "%1$s (%2$s mB)",
                    &[Text::literal(chemicals::name(id)), Text::literal(net.stored.to_string())],
                ),
                _ => compat::translate_with_fallback("gui.mekanism.none", "None", &[]),
            };
            line(host, player, "buffer", " *Buffer: %1$s", buffer);
            line(host, player, "capacity", " *Capacity: %1$s", Text::literal(net.capacity.to_string()));
        }
        Kind::Heat => {
            if let Some(mean) = net.mean_temperature {
                let stored = compat::translate_with_fallback("network.mekanism.heat_stored", "%1$s above ambient", &[temperature(mean)]);
                line(host, player, "buffer", " *Buffer: %1$s", stored);
            }
            // `HeatNetwork.getFlowInfo`: what the last round passed to acceptors and lost to the air
            // (Wave 7: the round is the network's own, `transmitters::heat_stats`).
            let dimension = host.dimension().to_owned();
            if let Some(f) = crate::transmitters::heat_stats(&dimension, pos) {
                let (moved, lost) = (temperature(f.transferred), temperature(f.lost));
                let flow = if f.transferred + f.lost == 0.0 {
                    compat::translate_with_fallback("network.mekanism.heat_flow", "%1$s transferred to acceptors, %2$s lost to the environment.", &[moved, lost])
                } else {
                    let efficiency = Text::literal(format!("{}%", (f.transferred / (f.transferred + f.lost) * 10_000.0).round() / 100.0));
                    compat::translate_with_fallback(
                        "network.mekanism.heat_flow.efficiency",
                        "%1$s transferred to acceptors, %2$s lost to the environment, %3$s efficiency.",
                        &[moved, lost, efficiency],
                    )
                };
                line(host, player, "flow", " *Flow: %1$s", flow);
            }
            // The clicked conductor's own temperature (`Capabilities.HEAT` of the tile).
            let nbt = host.mod_block_entity(pos).map(|m| m.nbt.clone()).unwrap_or_default();
            let heat = generators::read_double(&nbt, generators::HEAT).unwrap_or_else(|| ambient(host, pos));
            line(host, player, "temperature", " *Temperature: %1$s", temperature(heat));
        }
        Kind::Items => {}
    }
    end_border(host, player);
}

/// `displayConnectedNetworks`: every network with an arm to `pos`, once. Whether it told any.
fn tell_connected(host: &mut dyn ServerHost, player: u128, pos: Pos) -> bool {
    let mut done: HashSet<Pos> = HashSet::new();
    for d in 0..6 {
        let np = offset(pos, d);
        if done.contains(&np) || Kind::of(&host.block(np)).is_none() || !joined(host, np, cube::opposite(d)) {
            continue;
        }
        let Some(net) = read_network(host, np) else { continue };
        done.extend(net.transmitters.iter().copied());
        let sides: Vec<Text> = (0..6)
            .filter(|&s| net.transmitters.contains(&offset(pos, s)) && joined(host, offset(pos, s), cube::opposite(s)))
            .map(|s| {
                let name = cube::DIR_NAMES[s];
                let fallback = format!("{}{}", name[..1].to_uppercase(), &name[1..]);
                compat::translate_with_fallback(&format!("direction.mekanism.{name}"), &fallback, &[])
            })
            .collect();
        let list = sides.into_iter().reduce(|a, b| compat::translate_with_fallback("generic.mekanism.with_comma", "%1$s, %2$s", &[a, b]));
        border(host, player, bracketed(net.kind.label()));
        line(host, player, "connected", " *Connected sides: %1$s", bracketed(list.unwrap_or_else(|| Text::literal(""))));
        end_border(host, player);
    }
    !done.is_empty()
}

/// A right click with the reader on `pos` (server side); Cancel when it handled the click.
pub(super) fn use_on(host: &mut dyn ServerHost, pos: Pos) -> Flow {
    let Some(player) = host.acting_player() else { return Flow::Continue };
    let block = host.block(pos);
    if Kind::of(&block).is_some() {
        tell_network(host, player.uuid, pos);
    } else if block == generator::HEAT {
        let nbt = host.mod_block_entity(pos).map(|m| m.nbt.clone()).unwrap_or_default();
        let heat = generators::read_double(&nbt, generators::HEAT).unwrap_or_else(|| generator::HEAT_CAPACITY * ambient(host, pos));
        border(host, player.uuid, bracketed(mekanism()));
        line(host, player.uuid, "temperature", " *Temperature: %1$s", temperature(heat / generator::HEAT_CAPACITY));
        end_border(host, player.uuid);
    } else if !tell_connected(host, player.uuid, pos) && host.mod_block_entity(pos).is_none() {
        // Upstream consumes the click on any block entity; a vanilla one (a chest) tells nothing.
        return Flow::Continue;
    }
    Flow::Cancel
}
