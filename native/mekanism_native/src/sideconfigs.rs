//! Side configuration on Horizon 8a268c6 (Wave 4, `docs/sessions/w4-sided-io.md`): Mekanism's
//! `TileComponentConfig`, `TileComponentEjector` and `ItemConfigurator` over capabilities per
//! `BlockSide`. The rules without Horizon types are in `sideconfig.rs`.
//!
//! - **Capabilities.** For each machine an `ITEMS` and an `ENERGY` provider, and for each Energy
//!   Cube an `ENERGY` provider, registered `before_game`, answer a lookup through a side with the
//!   game's own handler of the whole block entity (asked again with no side), narrowed to what the
//!   side's data type reaches. Fluids and chemicals share Horizon's `FLUIDS` capability; its
//!   `before_game` provider is `fluid_filter`'s, which takes the gate `fluid_gate` makes. A
//!   machine without a saved config of a transmission gets no gate: the lookup falls through to
//!   the block's static sides, exactly as before. A side set to none answers a handler that holds
//!   and takes nothing (a provider's none would fall through to the static sides).
//! - **Changes** to a config call `LevelRef::invalidate_capabilities`, so kept lookups
//!   (`BlockCapabilityCache`) ask again.
//! - **Ejector.** Output tanks eject through the sides `eject_dirs` names; output item slots
//!   through `eject_items`, every ten ticks (`TICKS_PER_HALF_SECOND`). Energy: the cube already
//!   ejects through its output sides (lib.rs `cube_tick`); machines give no energy.
//! - **Configurator.** `use_on` (right click on a block, server) by mode; `use_item` (sneak + use in
//!   the air) cycles the mode, saved on the item as `mekanism_mode`.
//! - **Screen.** A tab on every machine screen switches to a panel with one row per transmission
//!   the machine has: six side buttons (left click next, right click previous) and the eject toggle.
//!   The panel reads the menu data `sideconfig::pack` writes (`menu_data`).
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use mod_api::{
    BlockEntityRef, BlockSide, Capability, ClientHost, Compound, Direction, EnergyHandler, Flow, Hand, Host,
    ItemResource, ItemStack, Registrar, ResourceHandler, ServerHost, Tag, Text, Transaction, ENERGY, ITEMS,
};

use crate::compat::{self, BlockEntityTickEvent, HostExt, ScreenDrawEvent, ServerExt};
use crate::machine::Machine;
use crate::sideconfig::{self as sc, Config, ConfiguratorMode, DataType, Transmission};
use crate::{cube, fluid_filter, items, Kind};

/// The Configurator's mode on the item (the Atomic Disassembler's key).
const ITEM_MODE: &str = "mekanism_mode";
/// Ticks between two item ejections (`MekanismUtils.TICKS_PER_HALF_SECOND`).
const ITEM_EJECT_DELAY: u8 = 10;
/// How long after a Configurator click on a block the in-air use the client sends after it is
/// ignored (as `items.rs` `CLICK_SPAN`): a sneak-click on a block must not change the mode.
const CLICK_SPAN: Duration = Duration::from_millis(250);
static CLICKED: LazyLock<Mutex<HashMap<u128, Instant>>> = LazyLock::new(Default::default);

// ---- Saved config --------------------------------------------------------------------------------

/// The saved config of `t`; none on a block entity from before side configuration.
pub fn saved(nbt: &Compound, t: Transmission) -> Option<Config> {
    match nbt.get(&crate::key(nbt, t.key())) {
        Some(Tag::ByteArray(b)) => Config::from_bytes(b),
        _ => None,
    }
}

/// The config of `t` machine `m` works by: the saved one, else how it behaved before.
pub fn config(m: &Machine, nbt: &Compound, t: Transmission) -> Option<Config> {
    saved(nbt, t).or_else(|| sc::legacy(m, t))
}

/// NBT key of a machine's strict input (`sideconfig::Strict`).
const STRICT: &str = "mekanism_strict_input";

/// The strict input saved in a machine's `nbt`; off without the key.
pub fn strict(nbt: &Compound) -> sc::Strict {
    match nbt.get(&crate::key(nbt, STRICT)) {
        Some(Tag::ByteArray(b)) => sc::Strict::from_bytes(b).unwrap_or_default(),
        _ => sc::Strict::default(),
    }
}

/// A newly placed machine starts with upstream's layouts (`sideconfig::default_config`), unless an
/// item carries its own (restored after this). Only transmissions without a saved config.
pub fn write_factory_defaults(nbt: &mut Compound, f: &crate::factory::Factory) {
    for t in sc::TRANSMISSIONS {
        if saved(nbt, t).is_none() {
            if let Some(c) = sc::factory_default(f, t) {
                write(nbt, t, &c);
            }
        }
    }
}

pub fn write_defaults(nbt: &mut Compound, m: &Machine) {
    for t in sc::TRANSMISSIONS {
        if saved(nbt, t).is_none() {
            if let Some(c) = sc::default_config(m, t) {
                write(nbt, t, &c);
            }
        }
    }
}

fn write_strict(nbt: &mut Compound, s: &sc::Strict) {
    let k = crate::key(nbt, STRICT);
    if *s == sc::Strict::default() {
        nbt.remove(&k);
    } else {
        nbt.insert(k, Tag::ByteArray(s.to_bytes()));
    }
}

fn write(nbt: &mut Compound, t: Transmission, c: &Config) {
    let k = crate::key(nbt, t.key());
    nbt.insert(k, Tag::ByteArray(c.to_bytes()));
}

/// The front of the block at `at` (`cube`'s direction numbers), north without a `facing`.
fn facing_at(host: &dyn Host, at: BlockSide) -> usize {
    at.level
        .block_property(host, at.pos, "facing")
        .and_then(|f| cube::dir_from_name(&f))
        .unwrap_or(cube::NORTH)
}

/// Kept lookups of the capabilities at `pos` ask again (a side's answer changed).
pub fn invalidate(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let dimension = host.dimension().to_owned();
    if let Some(level) = host.level(&dimension) {
        level.invalidate_capabilities(host, pos);
    }
}

// ---- Capabilities ----------------------------------------------------------------------------------

/// Register the `ITEMS` and `ENERGY` providers of `block` (machines and Energy Cubes).
pub fn register(r: &mut dyn Registrar, block: &'static str, kind: Kind) {
    let key = r.block_key(block);
    match kind {
        Kind::Machine(m) => {
            if !sc::layout(m, Transmission::Item).is_empty() {
                r.block_capability_before_game(&ITEMS, &key, move |host, at, _state, entity| machine_items(host, at, entity, m));
            }
            if !sc::layout(m, Transmission::Energy).is_empty() {
                r.block_capability_before_game(&ENERGY, &key, move |host, at, _state, entity| machine_energy(host, at, entity));
            }
        }
        Kind::Factory(f) => {
            r.block_capability_before_game(&ITEMS, &key, move |host, at, _state, entity| factory_items(host, at, entity, f));
            r.block_capability_before_game(&ENERGY, &key, move |host, at, _state, entity| machine_energy(host, at, entity));
        }
        Kind::Cube { .. } => {
            r.block_capability_before_game(&ENERGY, &key, |host, at, _state, entity| cube_energy(host, at, entity));
        }
        _ => {}
    }
}

/// A machine's slots through one side: those its item data type reaches.
fn machine_items(
    host: &mut dyn ServerHost,
    at: BlockSide,
    entity: Option<BlockEntityRef>,
    m: &'static Machine,
) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    gated_items(host, at, entity, &m.item_outputs(), &|d| sc::slots_of(m, Transmission::Item, d).map_or(Vec::new(), |s| s.of))
}

/// A factory's slots through one side (Wave 9): those its item data type reaches.
fn factory_items(
    host: &mut dyn ServerHost,
    at: BlockSide,
    entity: Option<BlockEntityRef>,
    f: crate::factory::Factory,
) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    let s = f.slots();
    let outputs: Vec<usize> = s.outputs.iter().chain(&s.secondary).copied().collect();
    gated_items(host, at, entity, &outputs, &|d| sc::factory_slots_of(&f, Transmission::Item, d).map_or(Vec::new(), |s| s.of))
}

/// The item handler of a block through one side: the slots `slots_of(data type of the side)` reaches.
fn gated_items(
    host: &mut dyn ServerHost,
    at: BlockSide,
    entity: Option<BlockEntityRef>,
    outputs: &[usize],
    slots_of: &dyn Fn(DataType) -> Vec<usize>,
) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    let face = at.side?;
    let nbt = entity?.data(&*host)?;
    let c = saved(&nbt, Transmission::Item)?;
    let d = c.sides[cube::relative(face as usize, facing_at(&*host, at))];
    // Only the container's output slots give, as through a side before (the game checks
    // `ModContainer::outputs` only for a lookup through a side, not for this one without).
    let slots = slots_of(d).into_iter().map(|slot| (slot, d.can_output() && outputs.contains(&slot))).collect();
    // With no side the provider answers none, so this is the game's handler of every slot, in slot
    // order, with the container's own input rules.
    let inner = at.level.capability(host, &ITEMS, at.pos, None);
    Some(Box::new(GatedItems { inner, slots, input: d.can_input() }))
}

/// The game's item handler of every slot, reaching only `slots` (each with whether it gives),
/// taking only if `input`.
struct GatedItems {
    inner: Option<Capability<dyn ResourceHandler<ItemResource>>>,
    slots: Vec<(usize, bool)>,
    input: bool,
}

impl GatedItems {
    fn inner(&self, index: usize) -> Option<(&Capability<dyn ResourceHandler<ItemResource>>, usize)> {
        Some((self.inner.as_ref()?, self.slots.get(index)?.0))
    }
}

impl ResourceHandler<ItemResource> for GatedItems {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        if self.inner.is_some() { self.slots.len() } else { 0 }
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        let (inner, slot) = self.inner(index)?;
        inner.resource(host, slot)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.inner(index).map_or(0, |(inner, slot)| inner.amount(host, slot))
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> u32 {
        self.inner(index).map_or(0, |(inner, slot)| inner.capacity(host, slot, resource))
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        self.input && self.inner(index).is_some_and(|(inner, slot)| inner.is_valid(host, slot, resource))
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        match self.inner(index).filter(|_| self.input) {
            Some((inner, slot)) => inner.insert(host, tx, slot, resource, amount),
            None => 0,
        }
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        match self.inner(index).filter(|_| self.slots[index].1) {
            Some((inner, slot)) => inner.extract(host, tx, slot, resource, amount),
            None => 0,
        }
    }
}

/// A machine's energy through one side: in only where its energy data type is input.
fn machine_energy(host: &mut dyn ServerHost, at: BlockSide, entity: Option<BlockEntityRef>) -> Option<Box<dyn EnergyHandler>> {
    let face = at.side?;
    let nbt = entity?.data(&*host)?;
    let c = saved(&nbt, Transmission::Energy)?;
    let d = c.sides[cube::relative(face as usize, facing_at(&*host, at))];
    gated_energy(host, at, d.can_input() && d != DataType::None, false)
}

/// An Energy Cube's energy through one side, by its side config (`mekanism_sides`): the static
/// buffer lets every side fill and drain, this keeps other mods to the cube's input and output sides.
fn cube_energy(host: &mut dyn ServerHost, at: BlockSide, entity: Option<BlockEntityRef>) -> Option<Box<dyn EnergyHandler>> {
    let face = at.side?;
    let nbt = entity?.data(&*host)?;
    let sides = crate::read_sides(&nbt).unwrap_or(cube::DEFAULT_SIDES);
    let d = sc::from_cube(sides[cube::relative(face as usize, facing_at(&*host, at))]);
    gated_energy(host, at, d == DataType::Input, d == DataType::Output)
}

fn gated_energy(host: &mut dyn ServerHost, at: BlockSide, input: bool, output: bool) -> Option<Box<dyn EnergyHandler>> {
    let inner = (input || output).then(|| at.level.capability(host, &ENERGY, at.pos, None)).flatten();
    Some(Box::new(GatedEnergy { inner, input, output }))
}

/// The game's energy handler of the whole buffer, filled only if `input` and drained only if `output`.
struct GatedEnergy {
    inner: Option<Capability<dyn EnergyHandler>>,
    input: bool,
    output: bool,
}

impl EnergyHandler for GatedEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.inner.as_ref().map_or(0, |e| e.amount(host))
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        self.inner.as_ref().map_or(0, |e| e.capacity(host))
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        match self.inner.as_ref().filter(|_| self.input) {
            Some(e) => e.insert(host, tx, amount),
            None => 0,
        }
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        match self.inner.as_ref().filter(|_| self.output) {
            Some(e) => e.extract(host, tx, amount),
            None => 0,
        }
    }
}

/// The side gate of a machine's tanks for `fluid_filter`: the tanks a side reaches by its fluid and
/// chemical data types, with whether each fills and drains there. None (no gate) without a side or
/// without a saved fluid or chemical config.
pub fn fluid_gate(kind: Kind) -> Option<Arc<fluid_filter::Gate>> {
    let Kind::Machine(m) = kind else { return None };
    m.tanks?;
    Some(Arc::new(move |host: &mut dyn ServerHost, at: BlockSide, entity: Option<BlockEntityRef>| {
        let face = at.side?;
        let nbt = entity?.data(&*host)?;
        let saved = [Transmission::Fluid, Transmission::Chemical].map(|t| saved(&nbt, t));
        if saved.iter().all(Option::is_none) {
            return None;
        }
        let rel = cube::relative(face as usize, facing_at(&*host, at));
        let mut visible = Vec::new();
        for (t, c) in [Transmission::Fluid, Transmission::Chemical].into_iter().zip(saved) {
            let Some(c) = c.or_else(|| sc::legacy(m, t)) else { continue };
            let d = c.sides[rel];
            if let Some(s) = sc::slots_of(m, t, d) {
                visible.extend(s.of.into_iter().map(|tank| (tank, d.can_input(), d.can_output())));
            }
        }
        visible.sort_unstable_by_key(|v| v.0);
        Some(visible)
    }))
}

/// Whether the block entity `id` (saved data `nbt`) takes energy from a Mekanism neighbour through
/// its relative side `rel` (lib.rs `give`, which writes the energy directly): a machine only where
/// its energy config is input; anything else as before.
pub fn takes_energy(id: &str, nbt: &Compound, rel: usize) -> bool {
    let Some(Kind::Machine(_) | Kind::Factory(_)) = crate::kind(id) else { return true };
    saved(nbt, Transmission::Energy).is_none_or(|c| c.sides[rel] == DataType::Input)
}

// ---- Ejector ---------------------------------------------------------------------------------------

/// The world directions machine `m` ejects tank `tank` through, in direction order: the sides
/// whose data type gives out and reaches it, while that transmission ejects. Before side
/// configuration (no saved config): every side.
pub fn eject_dirs(m: &Machine, nbt: &Compound, tank: usize, facing: usize) -> Vec<usize> {
    let t = if sc::fluid_tank(m, tank) { Transmission::Fluid } else { Transmission::Chemical };
    let Some(c) = config(m, nbt, t).filter(|c| c.eject) else { return Vec::new() };
    let mut dirs: Vec<usize> = (0..6)
        .filter(|&rel| c.sides[rel].can_output() && sc::slots_of(m, t, c.sides[rel]).is_some_and(|s| s.of.contains(&tank)))
        .map(|rel| cube::absolute(rel, facing))
        .collect();
    dirs.sort_unstable();
    dirs
}

static ITEM_DELAY: LazyLock<Mutex<HashMap<(String, [i32; 3]), u8>>> = LazyLock::new(Default::default);

/// `block_changed`: a block other than the one before stands at `pos` (removed, replaced), so its
/// item eject countdown goes. Every dimension's entry at `pos` goes: one that was not replaced only
/// ejects up to half a second early.
pub fn block_changed(pos: [i32; 3], replaced: bool) {
    if replaced {
        ITEM_DELAY.lock().unwrap().retain(|(_, at), _| *at != pos);
    }
}

/// `level_unload`: the countdowns of `dimension` go with it.
pub fn level_unloaded(dimension: &str) {
    ITEM_DELAY.lock().unwrap().retain(|(d, _), _| d != dimension);
}

/// Push the machine's output slots into the neighbours on its item output sides, every ten ticks,
/// while its item config ejects (`TileComponentEjector.outputItems`). Machines never ejected items
/// before, so a machine without a saved item config does not.
pub fn eject_items(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, m: &Machine) {
    let Some(c) = saved(&event.entity.nbt, Transmission::Item).filter(|c| c.eject) else { return };
    let pos = event.pos;
    {
        let mut delay = ITEM_DELAY.lock().unwrap();
        let left = delay.entry((host.dimension().to_owned(), pos)).or_insert(0);
        if *left > 0 {
            *left -= 1;
            return;
        }
        *left = ITEM_EJECT_DELAY - 1;
    }
    let facing = crate::facing(&*host, pos);
    let outputs = m.item_outputs();
    let mut items = event.entity.items.clone();
    for d in [DataType::Output, DataType::InputOutput] {
        let Some(s) = sc::slots_of(m, Transmission::Item, d) else { continue };
        for dir in c.sides_of(d, facing) {
            for &slot in s.of.iter().filter(|slot| outputs.contains(slot)) {
                let Some(stack) = items.get_mut(slot).and_then(Option::take) else { continue };
                let rest = host.insert_item(crate::offset(pos, dir), Direction::ALL[cube::opposite(dir)], stack);
                items[slot] = rest;
            }
        }
    }
    if items != event.entity.items {
        event.entity.items = items;
    }
}

// ---- Configurator ----------------------------------------------------------------------------------

fn mode_of(stack: &ItemStack) -> ConfiguratorMode {
    let byte = compat::custom_data(stack).and_then(|d| match d.get(&crate::key(&d, ITEM_MODE)) {
        Some(Tag::Byte(b)) => Some(*b as u8),
        _ => None,
    });
    ConfiguratorMode::from_ordinal(byte)
}

/// The acting player's main hand stack, if it is a Configurator.
fn held_configurator(host: &mut dyn ServerHost) -> Option<ItemStack> {
    let player = host.players().acting_player()?;
    let stack = host.living(player.entity())?.hand_item(&*host, Hand::Main)?;
    (compat::item_id(&*host, &stack) == crate::CONFIGURATOR).then_some(stack)
}

/// The Configurator used on the block at `pos` through `face` (`ItemConfigurator.useOn`), on the
/// server. Whether it acted (the block's own use is then cancelled).
pub fn use_on(host: &mut dyn ServerHost, pos: [i32; 3], face: [i32; 3]) -> bool {
    let Some(stack) = held_configurator(host) else { return false };
    if let Some(player) = host.acting_player() {
        let mut clicked = CLICKED.lock().unwrap();
        // Clicks no in-air use followed go once they are too old to matter.
        clicked.retain(|_, t| t.elapsed() < CLICK_SPAN);
        clicked.insert(player.uuid, Instant::now());
    }
    let Some(dir) = cube::OFFSETS.iter().position(|o| *o == face) else { return false };
    let sneaking = host.sneaking();
    match mode_of(&stack) {
        // Transmitters: the clicked side's connection mode (`transmitters::configure`).
        ConfiguratorMode::Configurate(t) => match crate::transmitters::configure(host, pos, dir, sneaking) {
            Some(acted) => acted,
            // Transporters: colour, connection and diversion (`transporters::configure`).
            None => match crate::transporters::configure(host, pos, dir, sneaking) {
                Some(acted) => acted,
                None => configurate(host, pos, dir, t, sneaking),
            },
        },
        ConfiguratorMode::Empty => empty(host, pos, dir),
        // Sneaking turns the front away from the clicked face.
        ConfiguratorMode::Rotate => {
            let to = if sneaking { cube::OFFSETS[cube::opposite(dir)] } else { face };
            crate::configure(host, pos, to)
        }
        // `TileEntityMekanism.tryWrenchDismantle`: sneak + use takes the block into the inventory;
        // without sneaking the block opens as usual.
        ConfiguratorMode::Wrench => sneaking && dismantle(host, pos),
    }
}

/// Configurate mode: show the clicked side's data type of `t`; sneaking, set it to the next one.
fn configurate(host: &mut dyn ServerHost, pos: [i32; 3], dir: usize, t: Transmission, sneaking: bool) -> bool {
    let rel = cube::relative(dir, crate::facing(&*host, pos));
    let (shown, changed) = match crate::kind(&host.block(pos)) {
        Some(Kind::Machine(m)) => {
            let Some(legacy) = sc::legacy(m, t) else { return false };
            let mut shown = legacy.sides[rel];
            let mut changed = false;
            host.change_mod_block_entity(pos, &mut |e| {
                let mut c = saved(&e.nbt, t).unwrap_or(legacy);
                if sneaking {
                    let next = sc::cycle(m, t, c.sides[rel], true);
                    changed = next != c.sides[rel];
                    c.sides[rel] = next;
                    if changed {
                        write(&mut e.nbt, t, &c);
                    }
                }
                shown = c.sides[rel];
            });
            (shown, changed)
        }
        Some(Kind::Factory(f)) => {
            let Some(legacy) = sc::factory_legacy(&f, t) else { return false };
            let mut shown = legacy.sides[rel];
            let mut changed = false;
            host.change_mod_block_entity(pos, &mut |e| {
                let mut c = saved(&e.nbt, t).unwrap_or(legacy);
                if sneaking {
                    let next = sc::factory_cycle(&f, t, c.sides[rel], true);
                    changed = next != c.sides[rel];
                    c.sides[rel] = next;
                    if changed {
                        write(&mut e.nbt, t, &c);
                    }
                }
                shown = c.sides[rel];
            });
            (shown, changed)
        }
        Some(Kind::Cube { .. }) if t == Transmission::Energy => {
            let mut sides = cube::DEFAULT_SIDES;
            host.change_mod_block_entity(pos, &mut |e| {
                sides = crate::read_sides(&e.nbt).unwrap_or(cube::DEFAULT_SIDES);
                if sneaking {
                    sides[rel] = sides[rel].cycle(true);
                    let k = crate::key(&e.nbt, crate::SIDES);
                    e.nbt.insert(k, Tag::ByteArray(cube::sides_to_bytes(&sides)));
                }
            });
            if sneaking {
                crate::update_ports(host, pos, &sides);
            }
            (sc::from_cube(sides[rel]), sneaking)
        }
        _ => return false,
    };
    if changed {
        invalidate(host, pos);
    }
    if let Some(player) = host.acting_player() {
        let line = match changed {
            // `MekanismLang.CONFIGURATOR_TOGGLE_MODE` / `CONFIGURATOR_VIEW_MODE`.
            true => format!("{} behavior changed to: {}", t.name(), shown.name()),
            false => format!("Current {} behavior: {}", t.name(), shown.name()),
        };
        host.action_bar(player.uuid, Text::literal(line));
    }
    true
}

/// Empty mode: everything in the block's slots drops out of the clicked face (machines and
/// factories; `ItemConfigurator` empties any Mekanism tile with an inventory).
fn empty(host: &mut dyn ServerHost, pos: [i32; 3], dir: usize) -> bool {
    if !matches!(crate::kind(&host.block(pos)), Some(Kind::Machine(_) | Kind::Factory(_))) {
        return false;
    }
    // The level first: without one nothing can drop, so nothing is taken.
    let dimension = host.dimension().to_owned();
    let Some(level) = host.level(&dimension) else { return false };
    let mut taken = Vec::new();
    host.change_mod_block_entity(pos, &mut |e| {
        for (slot, item) in e.items.iter_mut().enumerate() {
            if let Some(stack) = item.take_if(|s| s.count() > 0) {
                taken.push((slot, stack));
            }
        }
    });
    let o = cube::OFFSETS[dir];
    let at = |i: usize| pos[i] as f64 + 0.5 + o[i] as f64 * 0.7;
    // A stack that did not spawn goes back into its slot.
    let kept: Vec<_> = taken
        .into_iter()
        .filter(|(_, stack)| !matches!(level.spawn_item(host, at(0), at(1), at(2), stack.clone(), 10), Ok(Some(_))))
        .collect();
    if !kept.is_empty() {
        host.change_mod_block_entity(pos, &mut |e| {
            // Each slot was emptied by this same call, so nothing has filled it since.
            for (slot, stack) in &kept {
                if let Some(item) = e.items.get_mut(*slot) {
                    *item = Some(stack.clone());
                }
            }
        });
    }
    true
}

/// Wrench mode with sneaking: break the block as the player, its drops into their inventory
/// (`WorldUtils.dismantleBlock`), through the same hooks as a break (security, kept contents).
fn dismantle(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    if crate::kind(&host.block(pos)).is_none() {
        return false;
    }
    let Some(player) = host.players().acting_player() else { return false };
    let _ = player.destroy_block(host, pos, true);
    true
}

/// Sneak + use in the air with a Configurator: the next mode (upstream: sneak + scroll or the
/// radial menu, which Horizon lacks).
pub fn use_item(host: &mut dyn ServerHost, gear: &items::State, stack: &ItemStack) -> Flow {
    if compat::item_id(&*host, stack) != crate::CONFIGURATOR {
        return Flow::Continue;
    }
    // The in-air use a client sends right after a click on a block is not one of its own.
    let player = host.acting_player();
    let on_block = player
        .as_ref()
        .and_then(|p| CLICKED.lock().unwrap().remove(&p.uuid))
        .is_some_and(|t| t.elapsed() < CLICK_SPAN);
    if on_block {
        return Flow::Cancel;
    }
    if !host.sneaking() {
        return Flow::Continue;
    }
    let next = mode_of(stack).next();
    gear.edit_held(host, move |s| {
        items::edit_data(s, |d| {
            d.insert(crate::key(d, ITEM_MODE), Tag::Byte(next.ordinal() as i8));
        })
    });
    if let Some(player) = player {
        // `MekanismLang.CONFIGURE_STATE`.
        host.action_bar(player.uuid, Text::literal(format!("Configurator State: {}", next.name())));
    }
    Flow::Cancel
}

/// The Configurator's tooltip line: its mode (`ConfiguratorMode.addToTooltip`).
pub fn tooltip(stack: &ItemStack) -> (Text, u32) {
    (Text::literal(format!("State: {}", mode_of(stack).name())), 0xFF_FF55FF)
}

// ---- Screen ----------------------------------------------------------------------------------------

/// Whether machine screens show the side config panel (client side; one switch for all screens).
static VIEW: AtomicBool = AtomicBool::new(false);

/// The menu data entries of machine `m`'s side config (appended last, `machine::data_side_config`).
pub fn menu_data(m: &Machine, nbt: &Compound) -> [i32; sc::DATA_LEN] {
    menu_data_with(&|t| config(m, nbt, t), nbt)
}

/// A factory's side config entries (appended after its other menu data, `Factory::data_side_config`).
pub fn factory_menu_data(f: &crate::factory::Factory, nbt: &Compound) -> [i32; sc::DATA_LEN] {
    menu_data_with(&|t| saved(nbt, t).or_else(|| sc::factory_legacy(f, t)), nbt)
}

fn menu_data_with(config: &dyn Fn(Transmission) -> Option<Config>, nbt: &Compound) -> [i32; sc::DATA_LEN] {
    let mut out = [0; sc::DATA_LEN];
    for t in sc::TRANSMISSIONS {
        let [a, b] = sc::pack(config(t));
        out[2 * t as usize] = a;
        out[2 * t as usize + 1] = b;
    }
    out[8..8 + sc::STRICT_LEN].copy_from_slice(&strict(nbt).pack());
    out
}

fn shown(at: usize, data: &[i32]) -> Vec<(Transmission, Config)> {
    sc::TRANSMISSIONS
        .into_iter()
        .filter_map(|t| {
            let i = at + 2 * t as usize;
            let packed = [data.get(i).copied().unwrap_or(0), data.get(i + 1).copied().unwrap_or(0)];
            sc::unpack(packed).map(|c| (t, c))
        })
        .collect()
}

/// A click on a machine screen: the tab switches the panel (no button sent); on the panel a side
/// button or eject toggle sends its menu button, and the rest of the panel swallows the click.
/// None where the machine's own controls should get it.
pub fn click(m: &Machine, data: &[i32], at: [f32; 2], right: bool) -> Option<Option<i32>> {
    click_at(m.data_side_config(), data, at, right)
}

/// `click` for a block whose side config entries start at `side_at` in its menu data.
pub fn click_at(side_at: usize, data: &[i32], at: [f32; 2], right: bool) -> Option<Option<i32>> {
    if sc::inside(sc::TAB, at) {
        VIEW.fetch_xor(true, Ordering::Relaxed);
        return Some(None);
    }
    if !VIEW.load(Ordering::Relaxed) {
        return None;
    }
    let rows: Vec<Transmission> = shown(side_at, data).into_iter().map(|(t, _)| t).collect();
    if let Some((t, rel)) = sc::hit(&rows, at) {
        return Some(Some(sc::button_id(t, rel, right)));
    }
    if !rows.is_empty() {
        if let Some(rel) = sc::strict_hit(rows.len(), at) {
            return Some(Some(sc::strict_button_id(rel, right)));
        }
    }
    sc::inside(sc::PANEL, at).then_some(None)
}

/// The tab, and over the machine's screen the panel when it is shown.
pub fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent, m: &Machine) {
    draw_at(host, event, m.data_side_config());
}

/// `draw` for a block whose side config entries start at `side_at` in its menu data.
pub fn draw_at(host: &dyn ClientHost, event: &mut ScreenDrawEvent, side_at: usize) {
    let [x, y] = event.origin;
    let rect = |[rx, ry, w, h]: [f32; 4]| [x + rx, y + ry, w, h];
    let view = VIEW.load(Ordering::Relaxed);
    let [tx, ty, tw, th] = rect(sc::TAB);
    host.fill(event.batch, [tx, ty, tw, th], 0xFF262A2F);
    host.fill(event.batch, [tx + 1.0, ty + 1.0, tw - 2.0, th - 2.0], if view { 0xFFAF8F2F } else { 0xFF4A6FA5 });
    host.text(event.batch, "I/O", [tx + 3.0, ty + 1.0], 0xFFFFFF, true);
    if !view {
        return;
    }
    let [px, py, pw, ph] = rect(sc::PANEL);
    host.fill(event.batch, [px, py, pw, ph], 0xFF262A2F);
    host.fill(event.batch, [px + 1.0, py + 1.0, pw - 2.0, ph - 2.0], 0xFFC6C6C6);
    let rows = shown(side_at, event.data);
    if rows.is_empty() {
        host.text(event.batch, "No side configuration", [px + 6.0, py + 6.0], 0x404040, false);
    }
    for (row, (t, c)) in rows.iter().enumerate() {
        let [lx, ly] = sc::row_label(row);
        host.text(event.batch, t.label(), [x + lx, y + ly], 0x404040, false);
        for rel in 0..7 {
            let [bx, by, bw, bh] = rect(sc::button_rect(row, rel));
            let (color, label) = match rel {
                6 if c.eject => (0xFF278447, "On"),
                6 => (0xFF6B7075, "Off"),
                _ => (c.sides[rel].argb(), c.sides[rel].short()),
            };
            host.fill(event.batch, [bx, by, bw, bh], 0xFF262A2F);
            host.fill(event.batch, [bx + 1.0, by + 1.0, bw - 2.0, bh - 2.0], color);
            host.text(event.batch, label, [bx + 3.0, by + 2.0], 0xFFFFFF, true);
        }
    }
    if rows.is_empty() {
        return;
    }
    // The strict input row: the colour each side wants, and the strict toggle.
    let row = rows.len();
    let strict = sc::Strict::unpack(std::array::from_fn(|i| event.data.get(side_at + 8 + i).copied().unwrap_or(0)));
    let [lx, ly] = sc::row_label(row);
    host.text(event.batch, "Input", [x + lx, y + ly], 0x404040, false);
    for rel in 0..7 {
        let [bx, by, bw, bh] = rect(sc::button_rect(row, rel));
        let (color, label) = match rel {
            6 if strict.strict => (0xFF278447, "On"),
            6 => (0xFF6B7075, "Off"),
            _ => match strict.colors[rel] {
                Some(c) => (0xFF00_0000 | crate::sorter::COLORS[c as usize].2, ""),
                None => (0xFF8B8B8B, "-"),
            },
        };
        host.fill(event.batch, [bx, by, bw, bh], 0xFF262A2F);
        host.fill(event.batch, [bx + 1.0, by + 1.0, bw - 2.0, bh - 2.0], color);
        host.text(event.batch, label, [bx + 3.0, by + 2.0], 0xFFFFFF, true);
    }
}

/// Tooltips of the tab and the panel's buttons.
pub fn tooltip_at(m: &Machine, data: &[i32], at: [f32; 2]) -> Vec<String> {
    tooltip_for(m.data_side_config(), data, at)
}

/// `tooltip_at` for a block whose side config entries start at `side_at`.
pub fn tooltip_for(side_at: usize, data: &[i32], at: [f32; 2]) -> Vec<String> {
    if sc::inside(sc::TAB, at) {
        return vec!["Side configuration".to_owned()];
    }
    if !VIEW.load(Ordering::Relaxed) {
        return Vec::new();
    }
    let all = shown(side_at, data);
    let rows: Vec<Transmission> = all.iter().map(|(t, _)| *t).collect();
    if !rows.is_empty() {
        if let Some(rel) = sc::strict_hit(rows.len(), at) {
            let s = sc::Strict::unpack(std::array::from_fn(|i| data.get(side_at + 8 + i).copied().unwrap_or(0)));
            return match rel {
                6 => vec![format!("Strict input {}: logistical transporters only insert the colour set per side", if s.strict { "on" } else { "off" })],
                _ => vec![format!("Input color {}: {}", cube::REL_NAMES[rel], s.colors[rel].map_or("none", |c| crate::sorter::COLORS[c as usize].1))],
            };
        }
    }
    let Some((t, rel)) = sc::hit(&rows, at) else { return Vec::new() };
    let Some((_, c)) = all.iter().find(|(r, _)| *r == t) else { return Vec::new() };
    match rel {
        6 => vec![format!("{}: auto-eject {}", t.name(), if c.eject { "on" } else { "off" })],
        _ => vec![format!("{} {}: {}", t.name(), cube::REL_NAMES[rel], c.sides[rel].name())],
    }
}

/// A side config menu button pressed on machine `m` (server). Whether it was one.
pub fn button(host: &mut dyn ServerHost, pos: [i32; 3], m: &Machine, nbt: &mut Compound, id: i32) -> bool {
    if let Some((rel, back)) = sc::strict_button_action(id) {
        let mut s = strict(nbt);
        s.click(rel, back);
        write_strict(nbt, &s);
        // A route found for a colour may not hold any more.
        crate::transporters::topology_changed();
        return true;
    }
    let Some((t, rel, back)) = sc::button_action(id) else { return false };
    let Some(mut c) = config(m, nbt, t) else { return true };
    if rel == 6 {
        c.eject = !c.eject;
    } else {
        c.sides[rel] = sc::cycle(m, t, c.sides[rel], !back);
    }
    write(nbt, t, &c);
    invalidate(host, pos);
    true
}

/// A side config menu button pressed on factory `f` (server): the same buttons as a machine's,
/// over the factory's item and energy configs (Wave 10). Whether it was one.
pub fn factory_button(host: &mut dyn ServerHost, pos: [i32; 3], f: &crate::factory::Factory, nbt: &mut Compound, id: i32) -> bool {
    if let Some((rel, back)) = sc::strict_button_action(id) {
        let mut s = strict(nbt);
        s.click(rel, back);
        write_strict(nbt, &s);
        crate::transporters::topology_changed();
        return true;
    }
    let Some((t, rel, back)) = sc::button_action(id) else { return false };
    let Some(mut c) = saved(nbt, t).or_else(|| sc::factory_legacy(f, t)) else { return true };
    if rel == 6 {
        c.eject = !c.eject;
    } else {
        c.sides[rel] = sc::factory_cycle(f, t, c.sides[rel], !back);
    }
    write(nbt, t, &c);
    invalidate(host, pos);
    true
}

/// `eject_items` for a factory: its output and secondary slots go out through the Output and
/// InputOutput sides while the item config ejects.
pub fn eject_factory_items(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, f: &crate::factory::Factory) {
    let Some(c) = saved(&event.entity.nbt, Transmission::Item).filter(|c| c.eject) else { return };
    let pos = event.pos;
    {
        let mut delay = ITEM_DELAY.lock().unwrap();
        let left = delay.entry((host.dimension().to_owned(), pos)).or_insert(0);
        if *left > 0 {
            *left -= 1;
            return;
        }
        *left = ITEM_EJECT_DELAY - 1;
    }
    let facing = crate::facing(&*host, pos);
    let s = f.slots();
    let outputs: Vec<usize> = s.outputs.iter().chain(&s.secondary).copied().collect();
    let mut items = event.entity.items.clone();
    for d in [DataType::Output, DataType::InputOutput] {
        let Some(reach) = sc::factory_slots_of(f, Transmission::Item, d) else { continue };
        for dir in c.sides_of(d, facing) {
            for &slot in reach.of.iter().filter(|slot| outputs.contains(slot)) {
                let Some(stack) = items.get_mut(slot).and_then(Option::take) else { continue };
                let rest = host.insert_item(crate::offset(pos, dir), Direction::ALL[cube::opposite(dir)], stack);
                items[slot] = rest;
            }
        }
    }
    if items != event.entity.items {
        event.entity.items = items;
    }
}
