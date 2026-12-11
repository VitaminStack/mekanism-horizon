//! Mekanism for Horizon: the native half of the `mekanism` package (Horizon 8a268c6), shipped with
//! the content of `mekanism` and `mekanismgenerators` (scripts/assemble_mekanism.py).
//!
//! Every block this mod runs is one `Kind`, found by `kind`; each hook matches on it once. Modules:
//! - `cube`: energy cube tiers, side config and menu data (Horizon-free).
//! - `energy`: which blocks take energy from a neighbour, and how much (Horizon-free).
//! - `machine`, `infuser`: the processing machines' table and operation (Horizon-free);
//!   `process`: their tick, container and screen; `recipe`: Mekanism's recipe files.
//! - `generator` (Horizon-free) and `generators`: Heat, Solar, Bio, Advanced
//!   Solar, Wind and Gas-Burning Generator.
//! - `chemicals`, `tank` (Horizon-free) and `tanks`: fluids, chemicals and the
//!   Fluid and Chemical Tanks (M06).
//! - `frequency`, `teleporter` (Horizon-free), `teleporters` and `entangloporter`: frequencies, the
//!   Teleporter, the Portable Teleporter and the Quantum Entangloporter (M08).
//! - `qio` (Horizon-free) and `qios`: the QIO Drive Array, Dashboard, Importer, Exporter and
//!   Redstone Adapter (M08), dispatched through `special`.
//! - `gear` (Horizon-free) and `items`: Dictionary, Canteen, Gauge Dropper and Atomic
//!   Disassembler (M11; hooks in docs/ITEM_HOOKS.md).
//! - `seismic` (Horizon-free) and `seismics`: Seismic Vibrator and Seismic Reader (M08).
//! - `security` (Horizon-free) and `securities`: owners, security modes, trusted lists,
//!   the Security Desk and `/mekanism_security` (M08).
//! - `compat`: the old host calls and event shapes over the new API (docs/sessions/w3-pin-move.md).
//! - `sideconfig` (Horizon-free) and `sideconfigs`: side configuration, auto-eject and the
//!   Configurator's modes on capabilities per side (docs/sessions/w4-sided-io.md).
//!
//! How it plugs into Horizon 8a268c6 (`Hooks::register`):
//! - One block entity type per block, its id the block id (`content_ids::BLOCKS`), so the `id` of
//!   every saved block entity stays valid; one `MekBlock` part on each, carrying its `Kind`: the
//!   block entity hooks (tick, screens, menu buttons, drawing) and the block hooks (placement facing,
//!   redstone signal).
//! - The energy buffer, fluid tanks and container of each block: `r.block_energy`, `r.block_fluids`
//!   (with a filtering `FLUIDS` provider, `fluid_filter`) and `r.block_container`. Horizon saves the
//!   energy as `energy` (Tag::Int) and the tanks as `fluids`, as before.
//! - `MekItem` on every item of the package (`content_ids::ITEMS`): tooltips, use, ticks, bars and
//!   placement. Item energy (`ITEM_ENERGY`) keeps `minecraft:custom_data.horizon_energy`
//!   (`compat::CustomDataEnergy`).
//! - `MachineMenu` on each machine menu: the energy and upgrade slots' rules.
//! - Global hooks: clicks, breaking, drops, players, radiation, commands.
//!
//! Energy is Horizon's i32 (see `energy.rs` and docs/ENERGY-UNITS.md).
//!
//! Known API gaps (see docs/ENERGY-CUBE.md): Horizon's energy faces are per block
//! type, not per block entity, so other mods may still fill or drain any side;
//! a trait mod has no energy helper for other mods' blocks, so pushes reach
//! only Mekanism blocks (docs/upstream/horizon-energy-host.md).

#[allow(dead_code)] // the upstream values, not registered yet (baby_logic.rs)
mod baby_logic;
mod balloon;
pub mod balloon_logic;
mod alarms;
mod assemblicator;
mod assemblicators;
mod bin;
mod boiler;
mod boilers;
mod bins;
mod crafting_recipes;
mod special_recipes;
mod card;
mod cardboard;
mod cardboards;
mod cards;
mod chargepad;
mod chargepads;
mod chemicals;
mod compat;
mod content_ids;
mod cube;
mod dictionary_tags;
mod dynamic_tank;
mod dynamic_tanks;
mod energy;
mod evaporation;
mod evaporations;
mod factories;
mod factory;
mod entangloporter;
mod fluid_filter;
mod frequency;
mod gear;
mod generator;
mod generators;
mod heater;
mod heaters;
mod induction;
mod inductions;
mod infuser;
mod itemslots;
mod items;
mod machine;
mod multiblock;
mod multiblocks;
mod process;
mod qio;
mod qios;
mod qio_portable;
mod robit;
mod robits;
mod pump;
mod pumps;
mod radiation;
mod radiations;
mod readers;
mod sorter;
mod sorters;
mod miner;
mod miners;
mod oredict;
mod oredict_tags;
mod oredicts;
mod recipe;
mod securities;
mod security;
mod sideconfig;
mod sideconfigs;
mod seismic;
mod seismics;
mod special;
mod sps;
mod stabilizer;
mod stabilizers;
mod spss;
mod storage;
mod storages;
mod tank;
mod tanks;
mod teleporter;
mod teleporters;
mod network;
mod transmitter;
mod transmitters;
mod persist;
mod upgrade;
mod upgradehost;
mod transporter;
mod transporters;
mod turbine;
mod turbines;
mod fission;
mod fissions;
mod fusion;
mod fusions;
mod laser;
mod lasers;
mod worn;
mod obsidian_tnt;
mod mektools;
mod walkie;
mod mob_gear;
mod module;
mod modules;
mod suit;

use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};

use compat::{
    BlockEntityTickEvent, ContainerAcceptsEvent, HostExt, MenuButtonEvent, ModBlockEntity, NativeScreen,
    ScreenDrawEvent, ServerExt,
};
use cube::{Mode, Sides};
use machine::Machine;
use mod_api::{
    BlockEntityPart, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockEntityTickReply,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockPart, BlockSignalEvent, BlockState, BreakBlockEvent,
    CanEatEvent, CanPlaceItemEvent, ChunkUnloadEvent, ClientHost, ClientTickPostEvent, Compound, DrawContext,
    Flow, Hooks, Host, HostSide, InteractionResult, InventoryTickEvent, ItemBarEvent, ItemPart,
    ItemStack, LeftClickBlockEvent, LevelHost, LevelRandomHost, LevelSide, LivingBreatheEvent,
    LivingEntityUseItemFinishEvent, LivingEntityUseItemStartEvent, LivingFallEvent, LivingIncomingDamageEvent,
    LoopContext, LootDropsEvent, MenuPart, MenuSlotRulesEvent, ModContainer, ModEnergyBuffer, ModFluidTanks,
    OnBlockPlacedByEvent, OnEquipEvent, OnUseTickEvent, PlayerDiedEvent, PlayerTickPostEvent, RegisterCommandsEvent,
    RegisteredPlayerCommandEvent, Registrar, RegistrationContext, RightClickBlockEvent, ScreenClickEvent, ScreenEvent,
    ScreenTooltipEvent, ServerHost, ServerTickEvent, StandaloneModelsEvent, StateForPlacementEvent, Tag, Text,
    TooltipEvent, UseAnimationEvent, UseDurationEvent, UseItemEvent, WorldSavedEvent,
};
use mod_api::item::containers::ModBlockEntityFields;

/// Debug blocks for testing the cubes (TODO N08): the source pushes energy into
/// neighbouring cubes, the sink pulls it out, each by the cube's own per-call limit.
const DEBUG_SOURCE: &str = "mekanism:debug_energy_source";
const DEBUG_SINK: &str = "mekanism:debug_energy_sink";
/// Mekanism `GearConfig`: tablet max energy 1,000,000, charge rate 5,000.
const TABLET: &str = "mekanism:energy_tablet";
const TABLET_CAPACITY: i32 = 1_000_000;
const TABLET_RATE: i32 = 5_000;

/// Block entity NBT: the energy Horizon keeps (`energy`) and the side config by
/// relative side (`mekanism_sides`, 6 bytes of `cube::Mode`). Cube items carry
/// both in `minecraft:custom_data`, the energy as Horizon's `horizon_energy`.
const ENERGY: &str = "energy";
const SIDES: &str = "mekanism_sides";
const ITEM_ENERGY: &str = "horizon_energy";
/// A processing machine's progress in ticks.
const PROGRESS: &str = "mekanism_progress";
/// Registered by `data/mekanism/horizon/menu/energy_cube.json`.
const CUBE_MENU: &str = "mekanism:energy_cube";
/// `SoundSource.BLOCKS` and `WEATHER` ordinals.
const SOUND_BLOCKS: usize = 4;
const SOUND_WEATHER: usize = 3;

/// The Configurator (`ItemConfigurator`).
const CONFIGURATOR: &str = "mekanism:configurator";

/// Capacity and charge rate of an item that holds energy: tablets, cubes and the gear.
fn item_buffer(item: &str) -> Option<(i32, i32)> {
    items::energy_buffer(item)
        .or_else(|| (item == TABLET).then_some((TABLET_CAPACITY, TABLET_RATE)))
        .or_else(|| cube::tier(item))
}

/// What a block of this mod is.
#[derive(Clone, Copy)]
enum Kind {
    Cube { capacity: i32, rate: i32 },
    Debug { source: bool },
    Machine(&'static Machine),
    /// One of `generators::ALL`.
    Generator(&'static str),
    /// A multiblock's bounding block (`generator::BOUNDING`).
    Bounding,
    Tank(&'static tank::Tier),
    /// `tanks::DEBUG_CHEMICAL_SOURCE`.
    DebugChemical,
    /// One of `bin::BINS`.
    Bin(&'static bin::Tier),
    /// `storage::CHEST` or `storage::BARREL`.
    Storage(&'static str),
    /// The Electric Pump, or the Fluidic Plenisher (`pump.rs`).
    Pump { plenisher: bool },
    /// A Mechanical Pipe, Pressurized Tube or Thermodynamic Conductor (`transmitter.rs`).
    Transmitter(&'static transmitter::Tier),
    /// One of `factory::TIERS` x `factory::TYPES` (`factories.rs`).
    Factory(factory::Factory),
    /// A Logistical, Restrictive or Diversion Transporter (`transporter.rs`).
    Transporter(&'static transporter::Tier),
    /// A shell block of a multiblock structure (`multiblocks.rs`).
    Multiblock(&'static multiblock::Def),
    /// `mekanism:teleporter` (`teleporters.rs`; the frame is a plain block).
    Teleporter,
    /// `mekanism:quantum_entangloporter` (`entangloporter.rs`).
    Entangloporter,
    /// A block of M08 (`special.rs`).
    Special(special::Block),
    /// The Radioactive Waste Barrel or the debug radioactive source (M10, `radiations.rs`).
    Radiation(radiations::Block),
}

/// Whether the acting player may break the block at `pos`: only those its security lets in may break
/// an owned block (`BlockMekanism.getDestroyProgress`), and private storage only its owner. Checked
/// for the clicked block and for every block of an area break (vein mining, blasting).
pub(crate) fn may_break(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    if !securities::allowed(host, pos) {
        return false;
    }
    !matches!(kind(&host.block(pos)), Some(Kind::Storage(_))) || storages::allowed(host, pos)
}

/// The blocks whose item keeps energy, contents and upgrades (`persist.rs`).
fn keeps_state(kind: Option<Kind>) -> bool {
    matches!(
        kind,
        Some(Kind::Machine(_) | Kind::Factory(_) | Kind::Pump { .. } | Kind::Special(special::Block::DigitalMiner))
    )
}

fn kind(block: &str) -> Option<Kind> {
    if let Some((capacity, rate)) = cube::tier(block) {
        return Some(Kind::Cube { capacity, rate });
    }
    if block == DEBUG_SOURCE || block == DEBUG_SINK {
        return Some(Kind::Debug { source: block == DEBUG_SOURCE });
    }
    if let Some(m) = machine::find(block) {
        return Some(Kind::Machine(m));
    }
    if block == generator::BOUNDING {
        return Some(Kind::Bounding);
    }
    if let Some(t) = tank::tier_of(block) {
        return Some(Kind::Tank(t));
    }
    if block == tanks::DEBUG_CHEMICAL_SOURCE {
        return Some(Kind::DebugChemical);
    }
    if let Some(t) = bin::tier_of(block) {
        return Some(Kind::Bin(t));
    }
    if let Some(s) = storage::find(block) {
        return Some(Kind::Storage(s));
    }
    if pump::is_either(block) {
        return Some(Kind::Pump { plenisher: pump::is_plenisher(block) });
    }
    if let Some(t) = transmitter::tier_of(block) {
        return Some(Kind::Transmitter(t));
    }
    if let Some(f) = factory::find(block) {
        return Some(Kind::Factory(f));
    }
    if let Some(t) = transporter::tier_of(block) {
        return Some(Kind::Transporter(t));
    }
    if let Some(d) = multiblocks::find(block) {
        return Some(Kind::Multiblock(d));
    }
    if block == "mekanism:teleporter" {
        return Some(Kind::Teleporter);
    }
    if block == "mekanism:quantum_entangloporter" {
        return Some(Kind::Entangloporter);
    }
    if let Some(b) = special::find(block) {
        return Some(Kind::Special(b));
    }
    if let Some(b) = radiations::find(block) {
        return Some(Kind::Radiation(b));
    }
    generators::find(block).map(Kind::Generator)
}

/// Blocks that remember their owner and check security (Mekanism's `Attributes.SECURITY`):
/// machines, factories, generators, pumps, energy cubes, fluid and chemical tanks, the frequency
/// blocks, the M08 special blocks and the personal storage (`Machine`/`Generator` add it; bins drop it
/// with `.without(AttributeSecurity)`). Bins, transmitters and multiblock shells have none here.
fn secured(block: &str) -> bool {
    if matches!(kind(block), Some(Kind::Special(special::Block::Alarm | special::Block::CardboardBox))) {
        // No `Attributes.SECURITY` upstream (`MekanismBlockTypes.INDUSTRIAL_ALARM`, `BlockCardboardBox`).
        return false;
    }
    matches!(
        kind(block),
        Some(Kind::Machine(_) | Kind::Factory(_) | Kind::Generator(_) | Kind::Pump { .. } | Kind::Teleporter
            | Kind::Entangloporter | Kind::Special(_) | Kind::Storage(_) | Kind::Cube { .. } | Kind::Tank(_))
    )
}

/// A key in the compound's own key type (Horizon's NBT string).
fn key<K: From<&'static str>>(_: &BTreeMap<K, Tag>, name: &'static str) -> K {
    name.into()
}

fn read_energy(nbt: &Compound, name: &'static str) -> i32 {
    match nbt.get(&key(nbt, name)) {
        Some(Tag::Int(v)) => *v,
        _ => 0,
    }
}

fn read_sides(nbt: &Compound) -> Option<Sides> {
    match nbt.get(&key(nbt, SIDES)) {
        Some(Tag::ByteArray(b)) => cube::sides_from_bytes(b),
        _ => None,
    }
}

/// Write only on change: a write marks the entity changed (and resyncs it).
fn write_int(nbt: &mut Compound, name: &'static str, value: i32) {
    let k = key(nbt, name);
    if nbt.get(&k) != Some(&Tag::Int(value)) {
        nbt.insert(k, Tag::Int(value));
    }
}

fn facing(host: &dyn Host, pos: [i32; 3]) -> usize {
    host.block_property(pos, "facing")
        .and_then(|f| cube::dir_from_name(&f))
        .unwrap_or(cube::NORTH)
}

fn offset(pos: [i32; 3], dir: usize) -> [i32; 3] {
    let d = cube::OFFSETS[dir];
    [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]
}

/// Show the energy port on each world side whose relative side has a mode.
fn update_ports(host: &mut dyn ServerHost, pos: [i32; 3], sides: &Sides) {
    let f = facing(host, pos);
    for (rel, mode) in sides.iter().enumerate() {
        let dir = cube::absolute(rel, f);
        let want = if *mode == Mode::None { "false" } else { "true" };
        if host.block_property(pos, &format!("port_{}", cube::DIR_NAMES[dir])).as_deref() != Some(want) {
            host.set_block_property_at(pos, &format!("port_{}", cube::DIR_NAMES[dir]), want);
        }
    }
}

/// `count` fewer of the stack; none when that empties it.
fn shrink(stack: &ItemStack, count: u32) -> Option<ItemStack> {
    (stack.count() > count).then(|| stack.clone().shrink(count)).flatten()
}

/// The output slot with `out` added, if it all fits (same item and components).
fn merged(host: &dyn Host, slot: Option<&ItemStack>, out: &ItemStack) -> Option<ItemStack> {
    let Some(have) = slot else { return Some(out.clone()) };
    let max = host.max_stack_size(out.item()).unwrap_or(64);
    if !(have.is_stackable_with(out) && have.count() + out.count() <= max) {
        return None;
    }
    let mut sum = have.clone();
    sum.set_count(have.count() + out.count()).ok()?;
    Some(sum)
}

/// A vertical gauge filling from the bottom.
fn gauge(host: &dyn Host, batch: &mut dyn DrawContext, rect: [f32; 4], fill: f32, argb: u32) {
    let [x, y, w, h] = rect;
    host.fill(batch, rect, 0xFF242A2F);
    let inner = (h - 2.0) * fill.clamp(0.0, 1.0);
    if inner > 0.0 {
        host.fill(batch, [x + 1.0, y + h - 1.0 - inner, w - 2.0, inner], argb);
    }
}

/// Each block's state is synchronised by its block-entity menu data.
/// Unlike `open_menu`, the block menu works for local and remote players.
#[derive(Default)]
struct MekanismNative {
    /// Energy and sides of cubes a player is breaking, for their drop.
    broken: Mutex<HashMap<(String, [i32; 3]), (i32, Sides)>>,
    /// Contents and mode of tanks a player is breaking, for their drop.
    broken_tanks: Mutex<HashMap<(String, [i32; 3]), tanks::Contents>>,
    /// Upgrades, energy and chemical contents of machines and factories a player is breaking, for
    /// their drop (`persist.rs`).
    broken_machines: Mutex<HashMap<(String, [i32; 3]), Compound>>,
    recipes: Mutex<recipe::Recipes>,
    /// Ticks until each running block's loop sound plays again (not saved).
    hums: Mutex<HashMap<(String, [i32; 3]), i32>>,
    /// The hand-held gear's own state (`items.rs`).
    gear: items::State,
    /// Worn and held powered gear: jetpack, runners, scuba, bow, flamethrower (`worn.rs`).
    worn: worn::State,
    /// The Meka-Tool and MekaSuit (`modules.rs`).
    modules: modules::State,
    /// The MekaSuit's worn module effects (`suit.rs`).
    suit: suit::State,
}

impl MekanismNative {
    /// Mekanism's machines loop their sound while active (its client
    /// `TileTickableSound`); here the server replays the clip each time it
    /// ends, for the players near it, in the `blocks` category.
    fn hum(&self, host: &mut dyn ServerHost, pos: [i32; 3], sound: &str, ticks: i32, active: bool) {
        self.hum_as(host, pos, sound, ticks, active, SOUND_BLOCKS);
    }

    fn hum_as(&self, host: &mut dyn ServerHost, pos: [i32; 3], sound: &str, ticks: i32, active: bool, source: usize) {
        self.hum_at(host, pos, sound, ticks, active, source, 1.0);
    }

    /// The loop at `volume` (muffling upgrades lower it; none is no sound at all).
    #[allow(clippy::too_many_arguments)]
    fn hum_at(&self, host: &mut dyn ServerHost, pos: [i32; 3], sound: &str, ticks: i32, active: bool, source: usize, volume: f32) {
        let place = (host.dimension().to_owned(), pos);
        let mut hums = self.hums.lock().unwrap();
        if !active {
            hums.remove(&place);
            return;
        }
        let left = hums.entry(place).or_insert(0);
        if *left <= 0 {
            let at = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
            if volume > 0.0 {
                host.play_sound(sound, at, source, volume, 1.0);
            }
            *left = ticks;
        }
        *left -= 1;
    }

    fn machine_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, m: &Machine) {
        let active = process::tick(host, event, m, &mut self.recipes.lock().unwrap());
        // After the lock is released: a neighbour's `accepts` hook takes it too.
        process::eject_output(host, event, m);
        sideconfigs::eject_items(host, event, m);
        if !m.sound.is_empty() {
            let volume = upgrade::volume(process::installed(&event.entity.nbt)[upgrade::Upgrade::Muffling.index()]);
            self.hum_at(host, event.pos, m.sound, m.sound_ticks, active, SOUND_BLOCKS, volume);
        }
    }

    fn factory_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, f: &factory::Factory) {
        let active = factories::tick(host, event, f, &mut self.recipes.lock().unwrap());
        sideconfigs::eject_factory_items(host, event, f);
        let (sound, ticks) = factories::sound(f);
        if !sound.is_empty() {
            self.hum(host, event.pos, sound, ticks, active);
        }
    }

    /// Push energy out of the cube's output sides into neighbouring cubes whose
    /// side facing it takes input; at most the cube's transfer rate per tick.
    fn eject(&self, host: &mut dyn ServerHost, pos: [i32; 3], rate: i32, stored: &mut i32, sides: &Sides) -> i32 {
        let f = facing(host, pos);
        let mut budget = rate;
        let mut moved_total = 0;
        for (rel, mode) in sides.iter().enumerate() {
            if *mode != Mode::Output || budget <= 0 || *stored <= 0 {
                continue;
            }
            let moved = give(host, pos, cube::absolute(rel, f), budget, *stored);
            *stored -= moved;
            budget -= moved;
            moved_total += moved;
        }
        moved_total
    }

    /// A cube ejects from its output sides; the creative cube stays full.
    fn cube_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, capacity: i32, rate: i32) {
        let pos = event.pos;

        // Side config: Mekanism's default until the cube has its own.
        let saved = read_sides(&event.entity.nbt);
        let sides = saved.unwrap_or(cube::DEFAULT_SIDES);
        if saved.is_none() {
            let k = key(&event.entity.nbt, SIDES);
            event.entity.nbt.insert(k, Tag::ByteArray(cube::sides_to_bytes(&sides)));
            update_ports(host, pos, &sides);
        }

        let creative = event.entity.id == cube::CREATIVE;
        let mut stored = read_energy(&event.entity.nbt, ENERGY).clamp(0, capacity);
        if creative {
            // The creative cube never runs dry.
            stored = capacity;
        }
        let ejected = self.eject(host, pos, rate, &mut stored, &sides);
        if creative {
            stored = capacity;
        }
        write_int(&mut event.entity.nbt, ENERGY, stored);

        // ContainerData is synchronised by Horizon for both singleplayer and LAN.
        // Each wire entry is 16-bit, so every 32-bit FE amount takes two entries.
        let data = cube::menu_data(stored, ejected, facing(host, pos), &sides);
        if event.entity.data.as_slice() != data.as_slice() {
            event.entity.data = data.to_vec();
        }
    }
}

/// The debug source fills neighbouring cubes, the sink drains them, each by
/// the cube's own rate per tick.
fn debug_tick(host: &mut dyn ServerHost, pos: [i32; 3], source: bool) {
    for dir in 0..6 {
        host.change_mod_block_entity(offset(pos, dir), &mut |m| {
            let Some((capacity, rate)) = cube::tier(&m.id) else { return };
            let stored = read_energy(&m.nbt, ENERGY).clamp(0, capacity);
            let next = if source { stored + rate.min(capacity - stored) } else { stored - rate.min(stored) };
            write_int(&mut m.nbt, ENERGY, next);
        });
    }
}

/// The Configurator in Rotate mode (`ItemConfigurator.useOn`): the clicked face becomes the
/// front. Cubes turn to all six sides, machines, generators and pumps only horizontally.
fn configure(host: &mut dyn ServerHost, pos: [i32; 3], face: [i32; 3]) -> bool {
    let Some(dir) = cube::OFFSETS.iter().position(|o| *o == face) else { return false };
    let turnable = match kind(&host.block(pos)) {
        Some(Kind::Cube { .. }) => true,
        Some(Kind::Machine(_) | Kind::Generator(_) | Kind::Pump { .. }) => dir != cube::UP && dir != cube::DOWN,
        _ => false,
    };
    if !turnable || host.block_property(pos, "facing").is_none() {
        return false;
    }
    host.set_block_property_at(pos, "facing", cube::DIR_NAMES[dir]);
    // A machine's strict input follows its facing, so cached transporter routes may be stale.
    transporters::topology_changed();
    true
}

/// What the block entity `id` with saved data `nbt` takes from a neighbour: `energy::acceptor`
/// with its installed upgrades, an Induction Port in input mode (its Horizon buffer) and an SPS Port.
fn acceptor(id: &str, nbt: &Compound) -> Option<energy::Acceptor> {
    if id == induction::PORT {
        let buffer = induction::PORT_BUFFER;
        return (!inductions::output(nbt)).then_some(energy::Acceptor { capacity: buffer, rate: buffer, sided: false });
    }
    if id == sps::PORT {
        return Some(energy::Acceptor { capacity: sps::PORT_ENERGY, rate: sps::PORT_ENERGY, sided: false });
    }
    energy::acceptor(id, &process::installed(nbt))
}

/// Move up to `budget` of `stored` into the block on side `dir` of `pos`, if
/// it takes energy there (`acceptor`: a cube through a side set to
/// input, a machine on every side, an input port). Returns what moved: what the neighbour
/// gains the giver loses, so none is lost or made.
fn give(host: &mut dyn ServerHost, pos: [i32; 3], dir: usize, budget: i32, stored: i32) -> i32 {
    if budget <= 0 || stored <= 0 {
        return 0;
    }
    let at = offset(pos, dir);
    let their_facing = facing(host, at);
    let mut moved = 0;
    host.change_mod_block_entity(at, &mut |m| {
        let Some(acceptor) = acceptor(&m.id, &m.nbt) else { return };
        if acceptor.sided {
            let their_side = cube::relative(cube::opposite(dir), their_facing);
            if read_sides(&m.nbt).unwrap_or(cube::DEFAULT_SIDES)[their_side] != Mode::Input {
                return;
            }
        } else if !sideconfigs::takes_energy(&m.id, &m.nbt, cube::relative(cube::opposite(dir), their_facing)) {
            return;
        }
        // A cable takes nothing through a Push or None side (`transmitters::accepts_from`).
        if transmitter::tier_of(&m.id).is_some() && !transmitters::accepts_from(&m.nbt, cube::opposite(dir)) {
            return;
        }
        let theirs = read_energy(&m.nbt, ENERGY);
        moved = acceptor.accept(budget, stored, theirs);
        if moved > 0 {
            write_int(&mut m.nbt, ENERGY, theirs + moved);
        }
    });
    moved
}

/// The energy cube's screen: stored energy, throughput and its six side buttons.
fn draw_cube(host: &dyn ClientHost, event: &mut ScreenDrawEvent, capacity: i32, rate: i32) {
    let [x, y] = event.origin;
    let stored = cube::read_amount(event.data, cube::DATA_ENERGY).clamp(0, capacity);
    let ejected = cube::read_amount(event.data, cube::DATA_EJECTED).max(0);
    let progress = stored as f32 / capacity as f32;

    let title = host.screen_title().unwrap_or_else(|| "Energy Cube".to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 7.0], 0x404040, false);
    host.text(
        event.batch,
        &format!("Energy: {} / {} FE", cube::si(stored as i64), cube::si(capacity as i64)),
        [x + 8.0, y + 24.0],
        0x333333,
        false,
    );
    host.fill(event.batch, [x + 8.0, y + 37.0, 160.0, 10.0], 0xFF242A2F);
    if progress > 0.0 {
        host.fill(event.batch, [x + 9.0, y + 38.0, 158.0 * progress, 8.0], 0xFF50C878);
    }
    host.text(
        event.batch,
        &format!("I/O: {} FE/t  Out: {} FE/t", cube::si(rate as i64), cube::si(ejected as i64)),
        [x + 8.0, y + 53.0],
        0x404040,
        false,
    );

    for rel in 0..6 {
        let mode = Mode::from_byte(event.data.get(cube::DATA_SIDES + rel).copied().unwrap_or(0) as u8);
        let [bx, by, w, h] = cube::SIDE_BUTTON_RECTS[rel];
        let color = match mode {
            Mode::None => 0xFF6B7075,
            Mode::Input => 0xFF278447,
            Mode::Output => 0xFFAF4141,
        };
        host.fill(event.batch, [x + bx, y + by, w, h], 0xFF262A2F);
        host.fill(event.batch, [x + bx + 1.0, y + by + 1.0, w - 2.0, h - 2.0], color);
        let status = match mode {
            Mode::None => "Off",
            Mode::Input => "In",
            Mode::Output => "Out",
        };
        let label = format!("{}: {}", cube::REL_BUTTON_NAMES[rel], status);
        host.text(event.batch, &label, [x + bx + 5.0, y + by + 5.0], 0xFFFFFF, true);
    }
    host.text(event.batch, "Left: next  |  Right: previous", [x + 8.0, y + 132.0], 0x555555, false);
    host.text(event.batch, "Inventory", [x + 8.0, y + 145.0], 0x404040, false);
}


/// The mod's state, shared by the hooks and the parts (Horizon builds each part apart from the
/// `Hooks` value, so it lives in one static).
static NATIVE: LazyLock<MekanismNative> = LazyLock::new(MekanismNative::default);

// ---- What each block declares at registration ---------------------------------------------------

/// The block's own menu, not the LAN-only `Host::open_menu` helper.
fn container(kind: Kind, block: &str) -> Option<ModContainer> {
    match kind {
        Kind::Machine(m) => Some(process::container(m)),
        Kind::Factory(f) => Some(factories::container(&f)),
        Kind::Generator(g) => Some(generators::container(g)),
        Kind::Bounding => Some(generators::bounding_container()),
        Kind::Tank(t) => Some(tanks::container(t)),
        Kind::Bin(_) => Some(bins::container()),
        Kind::Storage(_) => Some(storages::container()),
        Kind::Pump { plenisher } => Some(pumps::container(plenisher)),
        Kind::Multiblock(_) => Some(multiblocks::container(block)),
        Kind::Teleporter => Some(teleporters::container()),
        Kind::Entangloporter => Some(entangloporter::container()),
        Kind::Special(b) => special::container(b),
        // One hidden placeholder slot; all interactions are buttons.
        Kind::Cube { .. } => Some(ModContainer {
            slots: 1,
            faces: std::array::from_fn(|_| Vec::new()),
            inputs: Vec::new(),
            outputs: Vec::new(),
            menu: Some(CUBE_MENU.to_owned()),
        }),
        Kind::Transporter(_) => Some(transporters::container()),
        Kind::Debug { .. } | Kind::DebugChemical | Kind::Transmitter(_) => None,
        // The barrel has no menu (sneak + right click tells what it holds).
        Kind::Radiation(_) => None,
    }
}

fn energy_buffer(kind: Kind, block: &str) -> Option<ModEnergyBuffer> {
    match kind {
        // Machines take energy on every side and give none.
        // (the Solar Neutron Activator uses none)
        Kind::Machine(m) => (!m.solar()).then(|| ModEnergyBuffer {
            // Horizon's buffer is one size per block type: the most the energy upgrades allow; the
            // machine's tick keeps the stored energy within its own, upgraded capacity.
            capacity: m.max_capacity(),
            max_insert: m.max_capacity(),
            max_extract: 0,
            insert_faces: [true; 6],
            extract_faces: [false; 6],
        }),
        Kind::Factory(f) => Some(ModEnergyBuffer {
            capacity: f.max_capacity(),
            max_insert: f.max_capacity(),
            max_extract: 0,
            insert_faces: [true; 6],
            extract_faces: [false; 6],
        }),
        Kind::Generator(g) => Some(generators::energy_buffer(g)),
        Kind::Pump { .. } => Some(pumps::energy_buffer()),
        Kind::Multiblock(_) => multiblocks::energy(block),
        Kind::Teleporter => Some(teleporters::energy_buffer()),
        Kind::Entangloporter => Some(entangloporter::energy_buffer()),
        Kind::Cube { capacity, rate } => Some(ModEnergyBuffer {
            capacity,
            max_insert: rate,
            max_extract: rate,
            insert_faces: [true; 6],
            extract_faces: [true; 6],
        }),
        Kind::Transmitter(t) => transmitters::energy_buffer(t),
        Kind::Debug { .. } | Kind::Bounding | Kind::Tank(_) | Kind::DebugChemical | Kind::Bin(_) | Kind::Storage(_) | Kind::Transporter(_) => None,
        Kind::Special(b) => special::energy_buffer(b),
        Kind::Radiation(_) => None,
    }
}

/// One tank per tank block, reached from every side.
fn fluid_tanks(kind: Kind, block: &str) -> Option<ModFluidTanks> {
    match kind {
        Kind::Tank(t) => Some(tanks::fluids(t)),
        Kind::Machine(m) => m.tanks.map(process::fluids),
        Kind::Generator(generator::GAS) => Some(generators::gas_fluids()),
        Kind::Pump { plenisher } => Some(pumps::fluids(plenisher)),
        Kind::Multiblock(_) => multiblocks::fluids(block),
        Kind::Transmitter(t) if t.family().is_some() => Some(transmitters::fluids(t)),
        Kind::Entangloporter => Some(entangloporter::fluids()),
        Kind::Radiation(b) => radiations::fluids(b),
        _ => None,
    }
}

/// A held bucket on a block with fluid tanks other than a Fluid Tank (`tanks::use_bucket_on_tanks`).
fn bucket_on_tanks(host: &mut dyn ServerHost, pos: [i32; 3], face: [i32; 3]) -> Flow {
    let Some((item, _, _)) = host.held() else { return Flow::Continue };
    if tanks::use_bucket_on_tanks(host, pos, face, &item) { Flow::Cancel } else { Flow::Continue }
}

/// Fluid tanks take no chemicals and chemical tanks no fluids (the old `block_entity_accepts_fluid`
/// hook; asked by `fluid_filter` for every fill).
fn accepts_fluid(host: &mut dyn ServerHost, kind: Kind, block: &str, pos: [i32; 3], tank: usize, fluid: &str) -> bool {
    match kind {
        Kind::Tank(t) => tank::accepts(t.family, fluid),
        Kind::Generator(generator::GAS) => generator::gas_fuel(fluid).is_some(),
        Kind::Entangloporter => entangloporter::accepts(tank, fluid),
        // A Boiler Valve takes water into its water tank only, a Turbine Valve steam.
        Kind::Multiblock(_) => multiblocks::accepts(block, tank, fluid),
        // The waste barrel takes only radioactive chemicals.
        Kind::Radiation(b) => radiations::accepts(b, fluid),
        // The plenisher places only what a world holds.
        Kind::Pump { plenisher: true } => pump::Liquid::from_id(fluid).is_some(),
        // Pipes take fluids, tubes chemicals.
        // An empty pipe of a network takes only that network's fluid (`transmitters::network_refuses`).
        Kind::Transmitter(t) => {
            !t.family().is_some_and(|f| !tank::accepts(f, fluid)) && !transmitters::network_refuses(&*host, t, pos, fluid)
        }
        Kind::Machine(m) if m.tanks.is_some() => {
            process::accepts(host, m, &mut NATIVE.recipes.lock().unwrap(), tank, fluid)
        }
        _ => true,
    }
}

/// Capacity and charge rate of an item's energy (`ITEM_ENERGY`): tablets, cubes, the gear and the
/// Portable Teleporter.
fn item_energy(item: &str) -> Option<(i32, i32)> {
    if item == teleporters::PORTABLE {
        return Some((teleporter::PORTABLE_CAPACITY, teleporter::PORTABLE_CHARGE_RATE));
    }
    item_buffer(item)
}

// ---- Block parts --------------------------------------------------------------------------------

/// The part of each block of this mod: its block entity type's hooks and the block's own.
struct MekBlock {
    kind: Kind,
    block: &'static str,
}

/// Run `f` on an old-shaped copy of the entity behind `view`, and write the copy back only if it
/// changed (the old hooks' "write marks the entity changed"). Whether it changed.
fn with_entity(view: &mut mod_api::ModBlockEntityView<'_>, f: impl FnOnce(&mut ModBlockEntity)) -> bool {
    let mut entity = compat::entity_of(view.id(), view);
    f(&mut entity);
    let changed = entity.fields != **view;
    if changed {
        let fields: &mut ModBlockEntityFields = view;
        *fields = entity.fields;
    }
    changed
}

#[mod_api::horizon_part]
impl BlockPart for MekBlock {
    /// Mekanism turns the cube's front toward its placer; machines, generators
    /// and chemical tanks face the placer horizontally (Mekanism's
    /// `AttributeStateFacing`); fluid tanks keep the template's.
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let pitch = match self.kind {
            Kind::Cube { .. } => event.context.pitch,
            // QIO parts but the Drive Array face any of the six ways (`FacePlacementType.SELECTED_FACE`).
            Kind::Special(special::Block::Qio(p)) if p != qios::Part::DriveArray => event.context.pitch,
            // Lasers face any of the six ways (`AttributeStateFacing` with `BlockStateProperties.FACING`).
            Kind::Special(special::Block::Laser(_)) => event.context.pitch,
            Kind::Special(special::Block::Sorter) => event.context.pitch,
            // The Industrial Alarm faces the clicked face (`FacePlacementType.SELECTED_FACE`).
            Kind::Special(special::Block::Alarm) => {
                return level.state_with_property(event.state, "facing", alarms::facing_name(event.context.face)).map(Some);
            }
            // The Dimensional Stabilizer and the Cardboard Box have no facing.
            Kind::Special(special::Block::Stabilizer | special::Block::CardboardBox) => return None,
            Kind::Machine(_) | Kind::Factory(_) | Kind::Generator(_) | Kind::Pump { .. } | Kind::Special(_) => 0.0,
            Kind::Tank(t) if t.family == tank::Family::Chemical => 0.0,
            Kind::Bin(_) => 0.0,
            Kind::Storage(block) if storage::horizontal_only(block) => 0.0,
            Kind::Storage(_) => event.context.pitch,
            Kind::Debug { .. } | Kind::Bounding | Kind::Tank(_) | Kind::DebugChemical | Kind::Transmitter(_) | Kind::Transporter(_) | Kind::Multiblock(_) | Kind::Teleporter => return None,
            Kind::Entangloporter => event.context.pitch,
            Kind::Radiation(_) => 0.0,
        };
        let facing = cube::facing_from_look(event.context.yaw, pitch);
        level.state_with_property(event.state, "facing", cube::DIR_NAMES[facing]).map(Some)
    }

    /// An emitting QIO Redstone Adapter gives a weak signal of 15 on every side (API 38).
    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let dimension = event.dimension.key().id();
        if !event.direct && (qios::emitting(level, pos, event.state)
            || fissions::emitting(level, pos, event.state)
            || fusions::emitting(level, dimension, pos, event.state)) {
            event.signal = 15;
        }
        // A Laser Amplifier's signal follows its output mode.
        if !event.direct {
            if let Some(s) = lasers::signal(level, dimension, pos, event.state) {
                event.signal = event.signal.max(s);
            }
        }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for MekBlock {
    fn block_entity(&self, _level: LevelSide, _event: &mut mod_api::BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let kind = self.kind;
        let changed = with_entity(&mut event.entity, |entity| {
            let mut old = BlockEntityTickEvent { pos, entity };
            NATIVE.tick(host, &mut old, kind);
        });
        if !changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let entity = compat::entity_of(event.entity.id(), event.entity);
        match self.kind {
            Kind::Tank(t) => return tanks::update_tag(&entity.nbt, t),
            Kind::Bin(t) => return Some(bins::update_tag(&entity, t)),
            _ => {}
        }
        if self.block != generator::WIND {
            return None;
        }
        let mut tag = Compound::default();
        write_int(&mut tag, generators::WIND_ACTIVE, read_energy(&entity.nbt, generators::WIND_ACTIVE));
        Some(tag)
    }

    /// A Horizon mod screen replaces the default inventory artwork when the
    /// content menu for this block opens.
    fn screen(&self, _host: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<NativeScreen> {
        match self.kind {
            Kind::Machine(m) => Some(process::screen(m)),
            Kind::Factory(f) => Some(factories::screen(&f)),
            Kind::Generator(g) => Some(generators::screen(g)),
            // Only the Advanced Solar and the Wind Generator are multiblocks: one layout.
            Kind::Bounding => Some(generators::screen(generator::WIND)),
            Kind::Tank(_) => Some(tanks::screen()),
            Kind::Pump { .. } => Some(pumps::screen()),
            Kind::Multiblock(d) => Some(multiblocks::screen(d, event.block)),
            Kind::Teleporter => Some(teleporters::screen()),
            Kind::Entangloporter => Some(entangloporter::screen()),
            Kind::Special(b) => Some(special::screen(b)),
            // The cube's dummy container slot is hidden.
            Kind::Cube { .. } => Some(NativeScreen {
                width: 176.0,
                height: 238.0,
                slots: vec![None],
                inventory_y: 156.0,
                inventory_x: 8.0,
                own_labels: true,
                own_background: false,
                ..Default::default()
            }),
            Kind::Debug { .. } | Kind::DebugChemical | Kind::Bin(_) | Kind::Storage(_) | Kind::Transmitter(_) | Kind::Transporter(_) => None,
            Kind::Radiation(_) => None,
        }
    }

    /// Drawn on top of Horizon's plain panel; no item slots are used for labels.
    fn screen_draw(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenDrawEvent<'_>) {
        let event = &mut ScreenDrawEvent { block: event.block, data: event.data, batch: &mut *event.draw, origin: event.origin };
        match self.kind {
            Kind::Machine(m) => {
                process::draw(host, event, m);
                sideconfigs::draw(host, event, m);
            }
            Kind::Factory(f) => {
                factories::draw(host, event, &f);
                sideconfigs::draw_at(host, event, f.data_side_config());
            }
            Kind::Generator(g) => generators::draw(host, event, g),
            Kind::Bounding => {
                if let Some(g) = generators::bounding_generator(event.data) {
                    generators::draw(host, event, g);
                }
            }
            Kind::Cube { capacity, rate } => draw_cube(host, event, capacity, rate),
            Kind::Tank(t) => tanks::draw(host, event, t),
            Kind::Pump { plenisher } => pumps::draw(host, event, plenisher),
            Kind::Multiblock(_) => multiblocks::draw(host, event),
            Kind::Teleporter => teleporters::draw(host, event),
            Kind::Entangloporter => entangloporter::draw(host, event),
            Kind::Special(b) => special::draw(host, event, b),
            _ => {}
        }
    }

    /// Mouse hits a button, not an inventory slot. The click is sent via a
    /// ContainerButtonClick packet and handled in `menu_button`.
    fn screen_click(&self, _host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        match self.kind {
            Kind::Machine(m) => match sideconfigs::click(m, event.data, event.at, event.right) {
                Some(button) => button,
                None => process::click(m, event.at),
            },
            Kind::Factory(f) => match sideconfigs::click_at(f.data_side_config(), event.data, event.at, event.right) {
                Some(button) => button,
                None => factories::click(&f, event.at),
            },
            Kind::Cube { .. } => cube::side_button_at(event.at, event.right),
            Kind::Tank(_) => tank::button_at(event.at, event.right),
            Kind::Multiblock(_) => multiblocks::click(event.block, event.at, event.right),
            Kind::Teleporter | Kind::Entangloporter => teleporters::panel_click(event.at),
            Kind::Special(b) => special::click(b, event.at, event.right),
            Kind::Pump { plenisher } => pumps::click(plenisher, event.at),
            _ => None,
        }
    }

    fn screen_tooltip(&self, _host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        match self.kind {
            Kind::Machine(m) => {
                event.lines.extend(machine::tooltip(m, event.data, event.at));
                event.lines.extend(sideconfigs::tooltip_at(m, event.data, event.at));
            }
            Kind::Factory(f) => {
                event.lines.extend(factories::tooltip(&f, event.data, event.at));
                event.lines.extend(sideconfigs::tooltip_for(f.data_side_config(), event.data, event.at));
            }
            Kind::Generator(g) => event.lines.extend(generators::tooltip(g, event.data, event.at)),
            Kind::Bounding => {
                if let Some(g) = generators::bounding_generator(event.data) {
                    event.lines.extend(generators::tooltip(g, event.data, event.at));
                }
            }
            Kind::Tank(t) => event.lines.extend(tank::tooltip(t, event.data, event.at)),
            Kind::Pump { .. } => event.lines.extend(pump::tooltip(event.data, event.at)),
            Kind::Multiblock(_) => event.lines.extend(multiblocks::tooltip(event.block, event.data, event.at)),
            Kind::Special(special::Block::Assemblicator) => event.lines.extend(assemblicator::tooltip(event.data, event.at)),
            _ => {}
        }
    }

    /// Button presses update the actual block entity on the server, then
    /// normal ContainerData sync refreshes the screen for every player.
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuButtonEvent<'_>) {
        let (pos, id, player) = (event.context.pos, event.context.id, event.context.player);
        let kind = self.kind;
        let carried = &mut *event.carried;
        with_entity(&mut event.entity, |entity| {
            let mut old = MenuButtonEvent { pos, id, player, entity, carried };
            menu_button(host, &mut old, kind);
        });
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let entity = compat::entity_of(event.entity.id(), event.entity);
        if self.block == generator::WIND {
            let active = read_energy(&entity.nbt, generators::WIND_ACTIVE) != 0;
            generators::draw_wind(host, event.pos, active, event.draw);
        } else if self.block == generator::ADVANCED_SOLAR {
            generators::draw_advanced_solar_top(host, event.pos, event.draw);
        } else if let Kind::Tank(t) = self.kind {
            tanks::draw_contents(host, &entity.nbt, event.draw, t);
        } else if let Kind::Bin(t) = self.kind {
            bins::draw_front(host, &entity.nbt, event.pos, event.draw, t);
        }
    }

    fn block_entity_render_bounding_box(&self, _host: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        if self.block == generator::WIND {
            // The blades reach about four blocks round the hub, four and a half up.
            *event.bounds = [-4.5, 0.0, -4.5, 5.5, 9.0, 5.5];
        } else if self.block == generator::ADVANCED_SOLAR {
            // The panels reach a block past each side, three blocks up.
            *event.bounds = [-1.0, 0.0, -1.0, 2.0, 3.0, 2.0];
        }
    }

    /// A hopper puts into a bin only what the bin keeps (the old `container_accepts`: asked now only
    /// for the container's input slots, with no host and no face).
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let entity = compat::entity_of(event.entity.id(), event.entity);
        let old = ContainerAcceptsEvent { pos: event.pos, entity: &entity, slot: event.slot as usize, stack: event.stack };
        match self.kind {
            Kind::Bin(t) if !bins::accepts(t, &entity, old.slot, old.stack) => Some(false),
            Kind::Special(b) => matches!(special::accepts(&old, b), Flow::Cancel).then_some(false),
            // The Fusion Reactor Controller's slot holds only a Hohlraum.
            Kind::Multiblock(_) if !fusions::accepts_item(&entity.id, old.stack) => Some(false),
            // The tank item slots of a machine take only their own items.
            Kind::Machine(m) => compat::item_id_hostless(event.stack).and_then(|id| m.tail_accepts(event.slot as usize, id)).filter(|ok| !ok),
            _ => None,
        }
    }

    /// Any removal on the server (a player, an explosion, a command): radioactive contents become a
    /// radiation source (`TileEntityMekanism.preRemoveSideEffects`, M10, `radiations::removed`).
    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        let shared = matches!(self.kind, Kind::Entangloporter | Kind::Multiblock(_));
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        radiations::removed(pos, event.entity.id(), &event.entity.nbt, shared);
    }
}

/// The old `menu_button` hook's body, on the old-shaped event.
fn menu_button(host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>, kind: Kind) {
    match kind {
        Kind::Machine(m) => {
            if !sideconfigs::button(host, event.pos, m, &mut event.entity.nbt, event.id) {
                process::button(m, &mut event.entity.nbt, event.id);
            }
        }
        Kind::Factory(f) => {
            if !sideconfigs::factory_button(host, event.pos, &f, &mut event.entity.nbt, event.id) {
                factories::button(&f, &mut event.entity.nbt, event.id);
            }
        }
        Kind::Special(b) => special::button(host, event, b),
        Kind::Tank(t) => {
            if let Some(data) = tanks::button(t, &mut event.entity.nbt, event.id) {
                event.entity.data = data;
            }
        }
        Kind::Multiblock(_) => {
            let entity = &mut **event.entity; // one DerefMut to the fields, so nbt and data borrow apart
            multiblocks::button(host, event.pos, &mut entity.nbt, &mut entity.data, event.id)
        }
        Kind::Pump { plenisher } => pumps::button(&mut event.entity.nbt, plenisher, event.id),
        Kind::Teleporter => teleporters::panel_button(host, &mut event.entity.nbt, frequency::Kind::Teleporter, event.id),
        Kind::Entangloporter => teleporters::panel_button(host, &mut event.entity.nbt, frequency::Kind::Inventory, event.id),
        Kind::Cube { .. } => {
            let Some((rel, forward)) = cube::side_button_action(event.id) else { return };
            let mut sides = read_sides(&event.entity.nbt).unwrap_or(cube::DEFAULT_SIDES);
            sides[rel] = sides[rel].cycle(forward);
            let k = key(&event.entity.nbt, SIDES);
            event.entity.nbt.insert(k, Tag::ByteArray(cube::sides_to_bytes(&sides)));
            update_ports(host, event.pos, &sides);
            sideconfigs::invalidate(host, event.pos);
            let ejected = cube::read_amount(&event.entity.data, cube::DATA_EJECTED);
            let stored = read_energy(&event.entity.nbt, ENERGY);
            event.entity.data = cube::menu_data(stored, ejected, facing(host, event.pos), &sides).to_vec();
        }
        _ => {}
    }
}

// ---- Item and menu parts ------------------------------------------------------------------------

/// The part of every item of the package: the item hooks the old API sent for every stack.
struct MekItem;

#[mod_api::horizon_part]
impl ItemPart for MekItem {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        // Non-empty only for the Meka-Tool, the MekaSuit pieces and module items. `NATIVE.tooltip`
        // has no arm for any of them (no gear, tank, bin or cube line), and `modules::tooltip`
        // already writes their stored energy and tanks, so returning here loses no line.
        let modules = modules::tooltip(event.stack);
        if !modules.is_empty() {
            event.lines.extend(modules);
            return;
        }
        NATIVE.tooltip(host, event);
    }

    /// Hand-held gear (M11), `items.rs`. The old hook ran on the server only.
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        matches!(NATIVE.use_item(host, event), Flow::Cancel).then_some(InteractionResult::Success)
    }

    /// The Meka-Tool's Shearing Unit (W6, `modules.rs`).
    fn item_interact_mob(&self, host: HostSide, event: &mut mod_api::ItemInteractMobEvent<'_>) -> Option<InteractionResult> {
        modules::interact_mob(host, event)
    }

    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        NATIVE.gear.inventory_tick(host, event);
        NATIVE.worn.inventory_tick(host, event);
        NATIVE.modules.inventory_tick(host, event);
        teleporters::inventory_tick(host, event);
    }

    fn item_bar(&self, _host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        NATIVE.gear.bar(event);
        modules::bar(event);
        teleporters::bar(event);
    }

    fn use_duration(&self, _host: &dyn Host, event: &mut UseDurationEvent<'_>) {
        NATIVE.gear.use_duration(event);
        NATIVE.worn.use_duration(event);
    }

    fn use_animation(&self, _host: &dyn ClientHost, event: &mut UseAnimationEvent<'_>) {
        NATIVE.gear.use_animation(event);
        NATIVE.worn.use_animation(event);
    }

    fn on_use_tick(&self, host: HostSide, event: &mut OnUseTickEvent<'_>) {
        NATIVE.worn.on_use_tick(host, event);
    }

    /// The Electric Bow's shot (M11), `worn.rs`.
    fn release_using(&self, host: HostSide, event: &mut mod_api::ReleaseUsingEvent<'_>) {
        NATIVE.worn.release_using(host, event);
    }

    /// Placing a cube or tank item restores what it carries (the old `place_block`).
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        NATIVE.place_block(host, event.pos, event.stack);
    }
}

/// A machine's menu: players' clicks into its energy slot (anything that holds energy) and upgrade
/// slot (upgrades).
struct MachineMenu(&'static Machine);

#[mod_api::horizon_part]
impl MenuPart for MachineMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main {
            return;
        }
        let item = compat::item_id(host, event.stack);
        if self.0.energy_slot() == Some(event.slot) {
            event.may_place = event.may_place
                && (item_buffer(&item).is_some() || process::energy_slot_accepts(host, &NATIVE.recipes, event.stack));
        } else if self.0.upgrade_slot() == Some(event.slot) {
            event.may_place = event.may_place && upgrade::Upgrade::from_item(&item).is_some_and(|k| self.0.supports(k));
        } else if self.0.upgrade_out_slot() != Some(event.slot) && event.slot < self.0.slots() {
            // Shift-click (Horizon routes it over the slots' `may_place`, as `ChestMenu.quickMoveStack`)
            // must reach the energy and upgrade slots, so the machine's own slots (inputs, buffer
            // slot) turn away what only those take: upgrades (no recipe uses them) and energy items
            // (an Energy Tablet, a cube or charged gear is no recipe input).
            let mut only_extras = upgrade::Upgrade::from_item(&item).is_some() || item_buffer(&item).is_some();
            // With tank item slots (`Machine::tail`) chemical tanks and buckets belong there, not in an input.
            if !self.0.tail.is_empty() {
                only_extras |= itemslots::container(&item).is_some()
                    || chemicals::bucket_fluid(&item).is_some()
                    || (item == itemslots::EMPTY_BUCKET && self.0.tail.iter().any(|s| matches!(s.role, itemslots::Role::FluidDrain(_) | itemslots::Role::FluidRotary(_))));
            }
            event.may_place = event.may_place && !only_extras;
        } else if let Some(ok) = self.0.tail_accepts(event.slot, &item) {
            event.may_place &= ok;
        }
    }
}

/// A menu of a block that is no `Machine` but has an upgrade input slot (Digital Miner, Electric Pump,
/// Fluidic Plenisher): that slot takes the block's upgrade kinds only, its other slots turn upgrades away
/// so a shift-click reaches it.
struct UpgradeMenu {
    kinds: &'static [upgrade::Upgrade],
    input: usize,
    /// The block's energy slot, if it has one: it takes energy items only, the slots before the upgrade
    /// slot turn them away so a shift-click reaches it.
    energy: Option<usize>,
    /// The Digital Miner's replace target slot: block items only.
    replace: Option<std::ops::Range<usize>>,
}

#[mod_api::horizon_part]
impl MenuPart for UpgradeMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main {
            return;
        }
        let item = compat::item_id(host, event.stack);
        if event.slot == self.input {
            event.may_place = event.may_place && upgrade::Upgrade::from_item_in(self.kinds, &item).is_some();
        } else if self.replace.as_ref().is_some_and(|r| r.contains(&event.slot)) {
            event.may_place = event.may_place && host.default_state(&item).is_some();
        } else if self.energy == Some(event.slot) {
            event.may_place = event.may_place && process::energy_slot_accepts(host, &NATIVE.recipes, event.stack);
        } else if event.slot < self.input {
            let is_upgrade = upgrade::ALL.iter().any(|k| k.item() == item);
            let turn_away = is_upgrade || (self.energy.is_some() && item_buffer(&item).is_some());
            event.may_place = event.may_place && !turn_away;
        }
    }
}

// ---- The old hooks' bodies that use the mod's state ----------------------------------------------

impl MekanismNative {
    fn tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>, kind: Kind) {
        match kind {
            Kind::Machine(m) => self.machine_tick(host, event, m),
            Kind::Factory(f) => self.factory_tick(host, event, &f),
            Kind::Generator(g) => self.generator_tick(host, event, g),
            Kind::Cube { capacity, rate } => self.cube_tick(host, event, capacity, rate),
            Kind::Debug { source } => debug_tick(host, event.pos, source),
            Kind::Bounding => generators::bounding_tick(host, event),
            Kind::Tank(t) => tanks::tick(host, event, t),
            Kind::DebugChemical => tanks::debug_tick(host, event.pos),
            Kind::Bin(t) => bins::tick(host, event, t),
            Kind::Storage(_) => {}
            Kind::Pump { plenisher } => pumps::tick(host, event, plenisher),
            Kind::Transmitter(t) => transmitters::tick(host, event, t),
            Kind::Transporter(t) => transporters::tick(host, event, t),
            Kind::Multiblock(d) => multiblocks::tick(host, event, d),
            Kind::Teleporter => teleporters::tick(host, event),
            Kind::Entangloporter => entangloporter::tick(host, event),
            Kind::Special(b) => special::tick(host, event, b),
            Kind::Radiation(b) => radiations::tick(host, event, b),
        }
    }

    /// Buckets on a fluid tank fill or empty it instead of opening its screen.
    fn right_click_block(&self, host: &mut dyn ServerHost, pos: [i32; 3], face: [i32; 3]) -> Flow {
        // A block with an owner lets in only whom its security allows (`securities.rs`); first, so
        // held gear (Gauge Dropper, Dictionary) cannot reach a protected block either.
        if !securities::allowed(host, pos) {
            return Flow::Cancel;
        }
        if matches!(self.gear.right_click_block(host, pos, face), Flow::Cancel) {
            return Flow::Cancel;
        }
        // A Tier Installer turns a machine or a factory into the next factory (`factories::install`).
        if let Some((item, _, _)) = host.held() {
            if factories::installer_tier(&item).is_some() && factories::install(host, pos, &item) {
                return Flow::Cancel;
            }
            // Here, not in `use_item_on`: that runs after the block's own use, which opens the screen.
            if item == CONFIGURATOR && sideconfigs::use_on(host, pos, face) {
                return Flow::Cancel;
            }
            if item == readers::ITEM && matches!(readers::use_on(host, pos), Flow::Cancel) {
                return Flow::Cancel;
            }
            if item == card::ITEM && matches!(cards::use_on(host, &self.gear, pos), Flow::Cancel) {
                return Flow::Cancel;
            }
        }
        // The Cardboard Box takes a block or gives it back (`cardboards.rs`).
        if cardboards::right_click(host, pos) {
            return Flow::Cancel;
        }
        match kind(&host.block(pos)) {
            // Bins have no screen: every click on one is the bin's.
            Some(Kind::Bin(t)) => {
                bins::right_click(host, pos, face, t);
                Flow::Cancel
            }
            Some(Kind::Storage(_)) if !storages::allowed(host, pos) => Flow::Cancel,
            Some(Kind::Special(b)) if !special::may_open(host, pos, b) => Flow::Cancel,
            // A creative player's click on a Laser Focus Matrix ignites the plasma.
            Some(Kind::Multiblock(_)) if fusions::right_click(host, pos) => Flow::Cancel,
            // An empty hand sets a transporter's sides (diversion control, connection).
            Some(Kind::Transporter(t)) => {
                if transporters::right_click(host, pos, face, t) { Flow::Cancel } else { Flow::Continue }
            }
            // A miner's bounding blocks open no screen (the generators' mirror their main block's).
            Some(Kind::Bounding) if special::is_miner_bounding(host, pos) => Flow::Cancel,
            Some(Kind::Radiation(b)) => {
                if radiations::right_click(host, pos, b) { Flow::Cancel } else { Flow::Continue }
            }
            // Turbine Blades on and off a rotor (the rotor has no block entity, so no `Kind`).
            None if turbines::right_click(host, pos) => Flow::Cancel,
            Some(Kind::Tank(t)) => {
                let Some((item, _, _)) = host.held() else { return Flow::Continue };
                if tanks::use_bucket(host, pos, face, &item, t) { Flow::Cancel } else { Flow::Continue }
            }
            // Buckets on the other blocks with fluid tanks (w4-mod-fluids); without a use the screen opens.
            Some(Kind::Machine(m)) if m.tanks.is_some() => bucket_on_tanks(host, pos, face),
            Some(Kind::Pump { .. } | Kind::Multiblock(_)) => bucket_on_tanks(host, pos, face),
            _ => Flow::Continue,
        }
    }

    /// Remember what a cube or tank holds before a player breaks it, for its drop.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let pos = event.pos;
        // Checked first: the Disassembler's and the Meka-Tool's area breaks below must not run for a
        // block the player may not break.
        if !may_break(host, pos) {
            return Flow::Cancel;
        }
        if matches!(self.gear.destroy_block(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        self.modules.destroy_block(host, event);
        self.hums.lock().unwrap().remove(&(host.dimension().to_owned(), pos));
        cardboards::broken(host, pos);
        // A bin remembers its contents.
        match kind(&host.block(pos)) {
            Some(Kind::Bin(t)) => bins::broken(host, pos, t),
            Some(Kind::Teleporter) => teleporters::forget(host, pos),
            Some(Kind::Entangloporter) => entangloporter::broken(host, pos),
            _ => {}
        }
        // Breaking a multiblock takes its bounding blocks with it; breaking a
        // bounding block breaks the main block, which drops (Mekanism's
        // BlockBounding), except for a player in creative mode.
        if special::destroy_block(host, pos) {
        } else if host.block(pos) == generator::BOUNDING {
            if let Some((block, main)) = generators::bounding_main(host, pos) {
                generators::remove_bounding(host, main, block, Some(pos));
                let creative = host.acting_player().is_some_and(|p| p.game_mode == 1);
                // Collected drops are not spawned: a creative break drops nothing.
                let _ = host.destroy_block(main, None, creative);
            }
        } else if let Some(entity) = host.mod_block_entity(pos) {
            if let Some(block) = generators::find(&entity.id).filter(|g| generator::is_multiblock(g)) {
                generators::remove_bounding(host, pos, block, None);
            }
        }
        let broken_block = host.block(pos);
        multiblocks::broken(host, pos, &broken_block);
        if let Some(entity) = host.mod_block_entity(pos) {
            let place = (host.dimension().to_owned(), pos);
            match kind(&entity.id) {
                Some(Kind::Cube { .. }) => {
                    let sides = read_sides(&entity.nbt).unwrap_or(cube::DEFAULT_SIDES);
                    self.broken.lock().unwrap().insert(place, (read_energy(&entity.nbt, ENERGY), sides));
                }
                Some(Kind::Tank(_)) => {
                    self.broken_tanks.lock().unwrap().insert(place, tanks::contents(&entity.nbt));
                }
                k if keeps_state(k) => {
                    let kept = persist::collect_of(&entity.id, &entity.nbt);
                    let mut map = self.broken_machines.lock().unwrap();
                    if kept.is_empty() {
                        map.remove(&place);
                    } else {
                        map.insert(place, kept);
                    }
                }
                _ => {}
            }
        }
        // Radioactive chemicals of a broken block become a radiation source there (on removal,
        // `pre_remove_side_effects`), so its drop loses them (M10, `radiations::dumped_by`).
        if let Some(entity) = host.mod_block_entity(pos) {
            let shared = matches!(kind(&entity.id), Some(Kind::Entangloporter | Kind::Multiblock(_)));
            // `block_changed` records the removal's dimension too; this covers a player's break should
            // it not (the removal hook takes the last record for the position).
            radiations::removing(host.dimension(), pos);
            if radiations::dumped_by(&entity.id, &entity.nbt, shared) > 0.0 {
                let place = (host.dimension().to_owned(), pos);
                if let Some(contents) = self.broken_tanks.lock().unwrap().get_mut(&place) {
                    contents.0 = None;
                    contents.1 = 0;
                }
            }
        }
        Flow::Continue
    }

    /// A broken cube drops an item that keeps its energy and side config
    /// (Mekanism's loot table copies `mekanism:energy` and `mekanism:side_config`).
    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        let Some((pos, _)) = event.context.block else { return };
        let dimension = event.context.dimension.to_string();
        let place = (dimension.clone(), pos);
        bins::fill_drops(host, &dimension, pos, event.drops);
        cardboards::fill_drops(host, &dimension, pos, event.drops);
        if let Some(contents) = self.broken_tanks.lock().unwrap().remove(&place) {
            tanks::fill_drops(host, event.drops, contents);
        }
        // A player's break was snapshotted in `break_block`; for any other removal (an explosion, a
        // command) the entity is still there when the loot is rolled (as the cube's drop relies on),
        // so its state is read now. Only the item of that very block takes it.
        let snapshot = self.broken_machines.lock().unwrap().remove(&place);
        let live = || {
            host.mod_block_entity(pos)
                .filter(|e| keeps_state(kind(&e.id)))
                .map(|e| (Some(e.id.clone()), persist::collect_of(&e.id, &e.nbt)))
        };
        if let Some((only, kept)) = snapshot.map(|k| (None, k)).or_else(live).filter(|(_, k)| !k.is_empty()) {
            for drop in event.drops.iter_mut() {
                let item = compat::item_id(host, drop);
                if keeps_state(kind(&item)) && only.as_ref().is_none_or(|id| *id == item) {
                    let data = persist::into_item(compat::custom_data(drop), kept.clone());
                    compat::set_custom_data(drop, data);
                }
            }
        }
        let remembered = self.broken.lock().unwrap().remove(&place);
        let held = host
            .mod_block_entity(pos)
            .filter(|e| cube::tier(&e.id).is_some())
            .map(|e| (read_energy(&e.nbt, ENERGY), read_sides(&e.nbt).unwrap_or(cube::DEFAULT_SIDES)))
            .or(remembered);
        let Some((energy, sides)) = held else { return };
        for drop in event.drops.iter_mut() {
            let item = compat::item_id(host, drop);
            let Some((capacity, _)) = cube::tier(&item) else { continue };
            let bytes = cube::sides_to_bytes(&sides)
                .iter()
                .map(|b| format!("{b}b"))
                .collect::<Vec<_>>()
                .join(",");
            let snbt = format!(
                "{{id:\"{}\",count:{},components:{{\"minecraft:custom_data\":{{{ITEM_ENERGY}:{},{SIDES}:[B;{bytes}]}}}}}}",
                item,
                drop.count(),
                energy.clamp(0, capacity)
            );
            if let Some(stack) = host.item_from_snbt(&snbt) {
                *drop = stack;
            }
        }
    }

    /// Placing a cube or tank item restores what it carries.
    fn place_block(&self, host: &mut dyn ServerHost, pos: [i32; 3], stack: &ItemStack) {
        let item = compat::item_id(host, stack);
        if secured(&item) {
            securities::stamp(host, pos);
        }
        multiblocks::placed(host, pos, &item);
        if cardboards::place(host, pos, stack) {
            return;
        }
        if keeps_state(kind(&item)) {
            self.broken_machines.lock().unwrap().remove(&(host.dimension().to_owned(), pos));
            // A new machine starts with upstream's side layout; what the item kept overrides it.
            match kind(&item) {
                Some(Kind::Machine(m)) => {
                    host.change_mod_block_entity(pos, &mut |e| {
                        if let Some(Kind::Machine(_)) = kind(&e.id) {
                            sideconfigs::write_defaults(&mut e.nbt, m);
                        }
                    });
                }
                Some(Kind::Factory(f)) => {
                    host.change_mod_block_entity(pos, &mut |e| {
                        if let Some(Kind::Factory(_)) = kind(&e.id) {
                            sideconfigs::write_factory_defaults(&mut e.nbt, &f);
                        }
                    });
                }
                _ => {}
            }
            if let Some(kept) = compat::custom_data(stack).as_ref().and_then(persist::of_item) {
                host.change_mod_block_entity(pos, &mut |m| {
                    if keeps_state(kind(&m.id)) {
                        persist::restore(&mut m.nbt, &kept);
                    }
                });
            }
            // Pipes and hoppers may have cached the side's capability on placement.
            if let Some(Kind::Machine(_) | Kind::Factory(_)) = kind(&item) {
                sideconfigs::invalidate(host, pos);
            }
        }
        if special::place_block(host, &item, pos) {
            return;
        }
        if generator::is_multiblock(&item) {
            generators::place_multiblock(host, pos, &item);
            return;
        }
        if let Some(t) = bin::tier_of(&item) {
            let dimension = host.dimension().to_owned();
            bins::place(host, &dimension, pos, stack, t);
            return;
        }
        if storage::find(&item).is_some() {
            storages::place(host, pos, stack);
            return;
        }
        if let Some(t) = tank::tier_of(&item) {
            self.broken_tanks.lock().unwrap().remove(&(host.dimension().to_owned(), pos));
            tanks::place(host, pos, stack, t);
            return;
        }
        let Some((capacity, _)) = cube::tier(&item) else { return };
        let dimension = host.dimension().to_owned();
        self.broken.lock().unwrap().remove(&(dimension, pos));
        let Some(data) = compat::custom_data(stack) else { return };
        let energy = read_energy(&data, ITEM_ENERGY).clamp(0, capacity);
        let sides = read_sides(&data);
        host.change_mod_block_entity(pos, &mut |m| {
            if cube::tier(&m.id).is_none() {
                return;
            }
            if energy > 0 {
                write_int(&mut m.nbt, ENERGY, energy);
            }
            if let Some(sides) = sides {
                let k = key(&m.nbt, SIDES);
                m.nbt.insert(k, Tag::ByteArray(cube::sides_to_bytes(&sides)));
            }
        });
        if let Some(sides) = sides {
            update_ports(host, pos, &sides);
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let gear = self.gear.tooltip(host, event.stack);
        if !gear.is_empty() {
            event.lines.extend(gear);
            return;
        }
        let item = compat::item_id(host, event.stack);
        if item == teleporters::PORTABLE {
            event.lines.extend(teleporters::tooltip(event.stack));
            return;
        }
        if item == CONFIGURATOR {
            event.lines.push(sideconfigs::tooltip(event.stack));
            return;
        }
        if item == card::ITEM {
            event.lines.extend(cards::tooltip(event.stack).map(|t| (t, 0xFF_AAAAAA)));
            return;
        }
        if item == cardboard::BLOCK {
            event.lines.extend(cardboards::tooltip(event.stack).map(|t| (Text::literal(t), 0xFF_AAAAAA)));
            return;
        }
        if let Some(t) = tank::tier_of(&item) {
            event.lines.push(tanks::tooltip(event.stack, t));
            return;
        }
        if let Some(t) = bin::tier_of(&item) {
            event.lines.push(bins::tooltip(host, event.stack, t));
            return;
        }
        if keeps_state(kind(&item)) {
            if let Some(kept) = compat::custom_data(event.stack).as_ref().and_then(persist::of_item) {
                event.lines.extend(persist::tooltip(&kept).into_iter().map(|l| (Text::literal(l), 0xFF_AAAAAA)));
            }
            return;
        }
        let Some((capacity, _)) = cube::tier(&item) else { return };
        let stored = compat::custom_data(event.stack).map_or(0, |d| read_energy(&d, ITEM_ENERGY));
        let line = compat::translate_with_fallback(
            "gui.mekanism.energy_cube.stored",
            "Stored: %s / %s FE",
            &[Text::literal(cube::si(stored as i64)), Text::literal(cube::si(capacity as i64))],
        );
        event.lines.push((line, 0xFF_AAAAAA));
    }

    fn use_item(&self, host: &mut dyn ServerHost, event: &mut UseItemEvent<'_>) -> Flow {
        // The Meka-Tool's mode change and Teleportation Unit (W6, `modules.rs`).
        if matches!(self.modules.use_item(host, event.stack), Flow::Cancel) {
            return Flow::Cancel;
        }
        // Dosimeter and Geiger Counter (M10, `radiations.rs`).
        if matches!(radiations::use_item(host, event.stack), Flow::Cancel) {
            return Flow::Cancel;
        }
        let item = compat::item_id(host, event.stack);
        if item == teleporters::PORTABLE {
            return teleporters::use_portable(host, event.stack);
        }
        if item == seismic::READER {
            return seismics::use_reader(host);
        }
        if item == CONFIGURATOR {
            return sideconfigs::use_item(host, &self.gear, event.stack);
        }
        if item == card::ITEM {
            return cards::use_item(host, &self.gear);
        }
        if matches!(self.gear.use_item(host, event.stack), Flow::Cancel) {
            return Flow::Cancel;
        }
        self.worn.use_item(host, &self.gear, event.stack)
    }
}

// ---- Hooks --------------------------------------------------------------------------------------

#[derive(Default)]
struct MekanismMod;

#[mod_api::horizon_mod]
impl Hooks for MekanismMod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // Mekanism's fluids and chemicals live in the tanks by id (`mekanism:brine`, `mekanism:chemical/hydrogen`).
        // The old game took any id string; 8a268c6 resolves only declared fluids (others stay unresolved
        // and unreachable through `FLUIDS`), so each chemical is declared as a tank-only fluid of the
        // package. The fluids are world fluids, declared by their content files (`horizon/fluid/<id>.json`,
        // w4-mod-fluids) under the same ids: a second declaration here would be refused.
        for id in (2..).map_while(chemicals::id_at).filter(|id| chemicals::is_chemical(id)) {
            if let Some(path) = id.strip_prefix("mekanism:") {
                r.declare_fluid(path);
            }
        }
        for (id, kind) in crafting_recipes::KINDS {
            r.register_crafting_recipe_serializer(id, kind);
        }
        for &block in content_ids::BLOCKS {
            let Some(kind) = kind(block) else { continue };
            let ty = r.block_entity_type(block).blocks(&[block]).build();
            if let Err(e) = r.block_entity_part(&ty, MekBlock { kind, block }) {
                eprintln!("mekanism: no part for {block}: {e:?}");
            }
            let key = r.block_key(block);
            if let Some(c) = container(kind, block) {
                r.block_container(&key, c);
            }
            if let Some(e) = energy_buffer(kind, block) {
                r.block_energy(&key, e);
            }
            if let Some(t) = fluid_tanks(kind, block) {
                let gate = sideconfigs::fluid_gate(kind).or_else(|| transmitters::fluid_gate(kind));
                fluid_filter::register(r, block, t.clone(), move |host, pos, tank, fluid| accepts_fluid(host, kind, block, pos, tank, fluid), gate);
                r.block_fluids(&key, t);
            }
            sideconfigs::register(r, block, kind);
        }
        for &item in content_ids::ITEMS {
            let key = r.item_key(item);
            r.item_part(key, MekItem);
            if let Some(rule) = modules::energy_rule(item) {
                // Meka gear: capacity and rate follow the installed Energy Units (W6).
                r.item_capability(&mod_api::ITEM_ENERGY, item, move |_host, place| {
                    compat::CustomDataEnergy::with_rule(place.clone(), rule)
                        .map(|h| Box::new(h) as Box<dyn mod_api::EnergyHandler>)
                });
            } else if let Some((capacity, rate)) = item_energy(item) {
                r.item_capability(&mod_api::ITEM_ENERGY, item, move |_host, place| {
                    compat::CustomDataEnergy::new(place.clone(), capacity, rate, rate)
                        .map(|h| Box::new(h) as Box<dyn mod_api::EnergyHandler>)
                });
            }
        }
        // One part per menu id: Horizon refuses a second part of the same type on one id. The first
        // machine with a menu wins, as the old menu hooks' `MACHINES.iter().find` did.
        let mut menus = std::collections::HashSet::new();
        for m in machine::MACHINES.iter() {
            if menus.insert(m.menu) {
                r.menu_part(m.menu, MachineMenu(m));
            }
        }
        // Factories: their upgrade slot takes the base machine's kinds (chemical on the advanced ones).
        for tier in 0..factory::TIERS.len() {
            for kind in 0..factory::TYPES.len() {
                let f = factory::Factory { tier, kind };
                let kinds: &'static [upgrade::Upgrade] =
                    if f.base().advanced() { &upgrade::KINDS } else { &upgrade::KINDS[..3] };
                r.menu_part(&f.block(), UpgradeMenu { kinds, input: f.upgrade_in(), energy: None, replace: None });
            }
        }
        r.menu_part(assemblicator::MENU, assemblicators::Menu);
        r.menu_part(miner::MENU, UpgradeMenu { kinds: &upgrade::MINER_KINDS, input: miner::UPGRADE_IN, energy: Some(miner::ENERGY_SLOT), replace: Some(miner::REPLACE_FIRST..miner::SLOTS) });
        r.menu_part(pump::PUMP_MENU, UpgradeMenu { kinds: &upgrade::PUMP_KINDS, input: 1, energy: Some(3), replace: None });
        r.menu_part(pump::PLENISHER_MENU, UpgradeMenu { kinds: &upgrade::PLENISHER_KINDS, input: 1, energy: Some(3), replace: None });
        r.menu_part(module::STATION, modules::Menu);
        worn::register(r);
        suit::register(r);
        balloon::register(r);

        stabilizers::register(r);
    }

    /// Buckets on a fluid tank fill or empty it instead of opening its screen. The old hook ran on
    /// the server only; its cancel stopped the click with no swing (`InteractionResult::Fail`).
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else { return Flow::Continue };
        let flow = NATIVE.right_click_block(host, event.click.pos, event.click.hit.face);
        if matches!(flow, Flow::Cancel) {
            *event.cancellation_result = InteractionResult::Fail;
        }
        flow
    }

    /// Left click on a bin's front takes an item.
    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        if let Some(Kind::Bin(t)) = kind(&host.block(event.pos)) {
            bins::left_click(host, event.pos, event.face, t);
        }
        Flow::Continue
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        NATIVE.break_block(host, event)
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        NATIVE.loot_drops(host, event);
    }

    /// The world fluids' flowing sprites (Mekanism's `FluidTypeRenderProperties`): the still sprite and
    /// tint are in their content files; heavy water has none and draws water's textures in its tint.
    fn register_fluid_models(&self, _context: &RegistrationContext, event: &mut mod_api::RegisterFluidModelsEvent<'_>) {
        for (fluid, flowing) in chemicals::WORLD_FLUIDS {
            let Some(flowing) = flowing else { continue };
            let mut model = mod_api::FluidModel::default();
            model.fluid = fluid.to_owned();
            model.flowing = Some(flowing.to_owned());
            model.overlay = Some("minecraft:block/water_overlay".to_owned());
            event.models.push(model);
        }
    }

    /// The Wind Generator's tower and blades (Mekanism's `RenderWindGenerator`) and the
    /// Advanced Solar Generator's top, drawn by their block entities.
    fn standalone_models(&self, _context: &RegistrationContext, event: &mut StandaloneModelsEvent<'_>) {
        event.models.extend(generator::WIND_PARTS.iter().map(|(model, _, _)| (*model).to_owned()));
        event.models.push(generator::ADVANCED_SOLAR_TOP.to_owned());
        event.models.push(robits::MODEL.to_owned());
        event.models.extend(balloon::MODELS.iter().map(|m| (*m).to_owned()));
    }

    fn on_equip(&self, host: &mut dyn ServerHost, event: &mut OnEquipEvent<'_>) {
        NATIVE.gear.on_equip(host, event);
    }

    fn level_unload(&self, _host: &mut dyn ServerHost, event: &mut mod_api::LevelUnloadEvent<'_>) {
        sideconfigs::level_unloaded(event.dimension);
        transmitters::level_unloaded();
        transporters::topology_changed();
    }

    /// The server built its data tables (world open, `/reload`): recipe tables read them again.
    fn tags_updated(&self, _host: HostSide, event: &mut mod_api::TagsUpdatedEvent) {
        if matches!(event.cause, mod_api::TagsUpdateCause::ServerDataLoad { .. }) {
            recipe::data_loaded();
        }
    }

    /// Runs after the chunk's last save (Horizon `native_chunks_unloaded`: "after their last save"),
    /// so block entity writes made here are not saved. Quantum Entangloporters and transmitter networks
    /// only drop the chunk's members from memory and write nothing (the saved windows and shares come
    /// back with the chunk; see `entangloporter::unloaded`).
    fn chunk_unload(&self, host: &mut dyn ServerHost, event: &mut ChunkUnloadEvent<'_>) {
        entangloporter::unloaded(host, event.dimension, event.chunk);
        transmitters::chunk_unloaded(event.chunk);
        transporters::chunk_changed(event.dimension);
    }

    /// Transmitter networks are dropped with the world (`transmitters.rs`).
    fn server_stopping(&self, _host: &mut dyn ServerHost, _event: &mut mod_api::ServerStoppingEvent) {
        transmitters::server_stopping();
        stabilizers::forget_all();
        robits::server_stopping();
    }

    /// Transmitter networks next to a loaded chunk look for their acceptors again (`transmitters.rs`).
    fn chunk_load(&self, _host: &mut dyn ServerHost, event: &mut mod_api::ChunkLoadEvent<'_>) {
        transmitters::chunk_loaded(event.chunk);
        transporters::chunk_changed(event.dimension);
    }

    /// Frequencies are saved with the chunks, never between saves (see `teleporters`).
    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut WorldSavedEvent) {
        teleporters::save(host);
        radiations::save(host);
    }

    /// A player standing in a ready Teleporter's frame is teleported (`teleporters.rs`). The old
    /// hook ran on the server only, for the acting player.
    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(host) = host else { return };
        teleporters::player_tick(host, event.player);
        NATIVE.worn.player_tick(host, event.player);
        NATIVE.suit.player_tick(host, event.player);
        radiations::player_tick(host, event.player);
    }

    // Radiation (M10), `radiations.rs`: sources decay at the start of a running server tick; a
    // death resets the dose.
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, mod_api::ServerTickPhase::ServerTickStart { world_running: true }) {
            radiations::server_tick(host);
            transmitters::server_tick();
            NATIVE.gear.server_tick(host);
            obsidian_tnt::server_tick();
            stabilizers::server_tick(host);
            cardboards::server_tick();
            let time = multiblocks::game_time(host);
            qio_portable::server_tick(host, time);
            robits::server_tick(host, time);
            balloon::server_tick(host);
        }
    }

    /// A block of this package or of Mekanism: Additions replaced by another block: radiation
    /// (`radiations::removing`, for `pre_remove_side_effects`) and Obsidian TNT (`obsidian_tnt.rs`).
    /// A machine's in-memory side config state goes with its block (any block, checked first).
    fn block_changed(&self, level: &dyn LevelHost, event: &mut mod_api::BlockChangedEvent) {
        sideconfigs::block_changed([event.pos.x, event.pos.y, event.pos.z], event.old.block() != event.new.block());
        transmitters::block_changed([event.pos.x, event.pos.y, event.pos.z], event.old.block() != event.new.block());
        transporters::block_changed(event.old.block() != event.new.block());
        // A changed block (broken, blown up, replaced) is no amplifier or fusion logic adapter that emits.
        if event.old.block() != event.new.block() {
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            let dimension = event.dimension.key().id();
            lasers::forget(dimension, pos);
            fusions::forget(dimension, pos);
        }
        let Some(old) = level.state_block(event.old).filter(|b| b.starts_with("mekanism")) else { return };
        if level.state_block(event.new) == Some(old) {
            return;
        }
        let dimension = event.dimension.key().id();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        radiations::removing(dimension, pos);
        obsidian_tnt::removed(old, dimension, pos);
        // A Dimensional Stabilizer's chunk tickets go with it (`stabilizers.rs`).
        if old == stabilizer::BLOCK || old == miner::BLOCK {
            stabilizers::removed(dimension, pos);
        }
    }

    fn tnt_primed(&self, host: &mut dyn ServerHost, event: &mut mod_api::TntPrimedEvent) -> Flow {
        obsidian_tnt::tnt_primed(host, event);
        Flow::Continue
    }

    fn entity_join_level(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityJoinLevelEvent<'_>) -> Flow {
        obsidian_tnt::entity_join_level(host, event);
        robits::entity_join_level(event);
        Flow::Continue
    }

    /// A Robit gone (`robits.rs`): its in-memory entries go, ticks are no longer asked once none is left.
    fn entity_leave_level(&self, _host: &mut dyn ServerHost, event: &mut mod_api::EntityLeaveLevelEvent<'_>) {
        robits::entity_leave_level(event);
    }

    /// Mekanism Tools' paxel as a shovel (`mektools.rs`).
    /// Mekanism Additions' balloons: sneak + use on a block latches one there (`balloon.rs`).
    /// And the Robit item on a Chargepad (`robits.rs`).
    fn use_item_on_block(&self, mut host: HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        if robits::use_item_on_block(host.reborrow(), event)
            || mektools::use_item_on_block(host.reborrow(), event)
            || balloon::use_item_on_block(host, event)
        {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// The Robit's click (`robits.rs`); Mekanism Additions' balloons: sneak + use on a mob latches
    /// one to it (`balloon.rs`).
    fn entity_interact(&self, mut host: HostSide, event: &mut mod_api::EntityInteractEvent<'_>) -> Option<InteractionResult> {
        match robits::entity_interact(host.reborrow(), event) {
            Some(result) => Some(result),
            None => balloon::entity_interact(host, event),
        }
    }

    /// Mekanism Additions' balloons: a hit pops the balloon (`balloon.rs`).
    fn attack_entity(&self, _host: &mut dyn ServerHost, event: &mut mod_api::AttackEntityEvent<'_>) -> Flow {
        if balloon::attack_entity(event) { Flow::Cancel } else { Flow::Continue }
    }

    /// The Robit (`robits.rs`): its tick and its window; the balloon's tick (`balloon.rs`).
    fn entity_tick_listened(&self, _host: &mut dyn ServerHost, event: &mut mod_api::EntityTickListenedEvent) {
        event.listened |= robits::listened() || balloon::listened();
    }

    fn entity_tick_post(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityTickPostEvent<'_>) {
        robits::entity_tick_post(host, event);
        balloon::entity_tick_post(host, event);
    }

    fn register_entity_renderers(&self, _context: &RegistrationContext, event: &mut mod_api::RegisterEntityRenderersEvent<'_>) {
        event.renderers.register(robit::ENTITY.to_owned(), robits::renderer());
        event.renderers.register(balloon_logic::ENTITY.to_owned(), balloon::renderer());
    }

    fn model_baking_completed(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ModelBakingCompletedEvent) {
        robits::model_baking_completed(host);
        balloon::model_baking_completed(host);
    }

    /// Mekanism Tools' spawn equipment for zombies, skeletons and piglins (`mektools.rs`, `mob_gear.rs`).
    fn finalize_spawn(&self, host: &dyn Host, event: &mut mod_api::FinalizeSpawnEvent<'_>) -> Flow {
        mektools::finalize_spawn(host, event);
        Flow::Continue
    }

    /// Mekanism Additions' Walkie-Talkie: on/off and channel (`walkie.rs`); balloons let go (`balloon.rs`).
    /// And the Portable QIO Dashboard (`qio_portable.rs`).
    fn right_click_item(&self, mut host: HostSide, event: &mut mod_api::RightClickItemEvent<'_>) -> Flow {
        if qio_portable::right_click_item(host.reborrow(), event)
            || walkie::right_click_item(host.reborrow(), event)
            || balloon::right_click_item(host, event)
        {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// Clicks in the Portable QIO Dashboard's chest menu (`qio_portable.rs`).
    /// And the Robit's (`robits.rs`).
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClickedEvent) {
        if !robits::menu_clicked(host, event) {
            qio_portable::menu_clicked(host, event);
        }
    }

    fn menu_closed(&self, _host: &mut dyn ServerHost, event: &mut mod_api::MenuClosedEvent) {
        qio_portable::menu_closed(event);
        robits::menu_closed(event);
    }

    /// Mekanism Tools' "HP" durability line (`mektools.rs`) and the Walkie-Talkie's state (`walkie.rs`).
    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        mektools::item_tooltip(host, event);
        walkie::item_tooltip(host, event);
    }

    fn player_died(&self, host: &mut dyn ServerHost, event: &mut PlayerDiedEvent<'_>) {
        radiations::player_died(host, event.player);
    }

    fn living_incoming_damage(&self, level: &mut dyn LevelRandomHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
        NATIVE.gear.damage(level, event);
        NATIVE.modules.damage(event);
        if robits::living_incoming_damage(event) | balloon::living_incoming_damage(event) { Flow::Cancel } else { Flow::Continue }
    }

    // Meka-Tool and MekaSuit (W6, `modules.rs`).
    fn player_break_speed(&self, host: HostSide, event: &mut mod_api::PlayerBreakSpeedEvent) -> Flow {
        NATIVE.modules.break_speed(host, event);
        Flow::Continue
    }

    fn item_attribute_modifier(&self, event: &mut mod_api::ItemAttributeModifierEvent<'_>) {
        modules::attributes(event);
    }

    fn get_enchantment_level(&self, event: &mut mod_api::GetEnchantmentLevelEvent<'_>) {
        modules::enchantments(event);
    }

    fn living_entity_use_item_start(&self, host: HostSide, event: &mut LivingEntityUseItemStartEvent<'_>) -> Flow {
        if !NATIVE.worn.can_start(&host, event.stack) {
            return Flow::Cancel;
        }
        NATIVE.gear.use_start(host, event)
    }

    /// The old hook ran on the server only.
    fn living_entity_use_item_finish(&self, host: HostSide, event: &mut LivingEntityUseItemFinishEvent<'_>) {
        let HostSide::Server(host) = host else { return };
        NATIVE.gear.use_finish(host, event);
    }

    fn can_eat(&self, host: &dyn Host, event: &mut CanEatEvent<'_>) -> Option<bool> {
        NATIVE.gear.can_eat(host, event)
    }

    // Worn and held powered gear (M11), `worn.rs`.
    fn living_fall(&self, _context: &dyn LoopContext, event: &mut LivingFallEvent<'_>) -> Flow {
        NATIVE.worn.living_fall(event)
    }

    fn living_breathe(&self, _context: &dyn LoopContext, event: &mut LivingBreatheEvent<'_>) {
        NATIVE.worn.living_breathe(event);
    }

    /// The local player's jump, for the Hydraulic Propulsion Unit (W6, `suit.rs`).
    fn living_jump(&self, _context: &dyn LoopContext, event: &mut mod_api::LivingJumpEvent<'_>) {
        NATIVE.suit.living_jump(event.entity);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, event: &mut ClientTickPostEvent) {
        NATIVE.worn.client_tick_post(host, event);
        NATIVE.suit.client_tick(host);
        robits::client_tick(host);
        balloon::client_tick(host);
    }

    /// `/mekanism_security trust|untrust|list`: the Security Desk's trusted list (`securities.rs`).
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        securities::register_commands(&mut *event.commands);
    }

    fn registered_player_command(&self, host: &mut dyn ServerHost, event: &mut RegisteredPlayerCommandEvent<'_>) -> Flow {
        securities::perform_command(host, event.player, event.raw)
    }
}
