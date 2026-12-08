//! The host side of the module system (W6): the Modification Station, the Meka-Tool and the
//! MekaSuit. Rules and numbers are Horizon-free in `module.rs`; this stores them on the stacks
//! and wires them to Horizon's hooks. See docs/sessions/w6-modules-meka.md.
//!
//! Stack data (`minecraft:custom_data`):
//! - a module item: `mekanism_module` = its type id (upstream: the `mekanism:module_type`
//!   component), plus `custom_model_data` (the type's path, for its model), `item_name` and
//!   `rarity`, the same as the importer writes into the module recipes;
//! - a module container: `mekanism_modules`, a list of `{id, count, enabled, mode, values}` in
//!   install order, and its energy under `horizon_energy` like the other gear.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use mod_api::{
    AttributeModifier, AttributeOperation, BreakBlockEvent, ClientHost, Compound, EquipmentSlotGroup, Flow, Host,
    HostSide, HostTransaction, Identifier, InventoryTickEvent, ItemAttributeModifierEvent, ItemBarEvent, ItemStack,
    LivingIncomingDamageEvent, ModContainer, ModEnergyBuffer, PlayerBreakSpeedEvent, ServerHost, Tag, Text,
};

use crate::compat::{self, BlockEntityTickEvent, ContainerAcceptsEvent, HostExt, MenuButtonEvent, NativeScreen, ScreenDrawEvent, ServerExt};
use crate::module::{self, Button, Container, Def, Installed, Modules};
use crate::{cube, gear, generator, generators, items, key, read_energy, write_int, ENERGY};

const MODULES_KEY: &str = "mekanism_modules";
const TYPE_KEY: &str = "mekanism_module";
const ENERGY_KEY: &str = compat::ITEM_ENERGY_KEY;
const ENERGY_COLOR: u32 = 0x2ED8FF;
/// What the vein mining unit follows past the start block: `mekanism:atomic_disassembler_ore`.
const ORE_TAG: &str = "mekanism:atomic_disassembler_ore";
/// How long a snapshot of a player's worn suit counts (the damage hook has no host).
const SNAP_LIFE: Duration = Duration::from_millis(1_000);
/// `inventory_tick` slot numbers of the armour (feet to head), both numberings as `worn.rs`.
const ARMOR_SLOTS: [(Container, [i32; 2]); 4] = [
    (Container::Boots, [100, 36]),
    (Container::Pants, [101, 37]),
    (Container::Body, [102, 38]),
    (Container::Helmet, [103, 39]),
];

// --- stack data ----------------------------------------------------------------------------------

/// The module type of a module item.
pub fn type_of(stack: &ItemStack) -> Option<&'static Def> {
    match compat::custom_data(stack)?.get(&TYPE_KEY.into()) {
        Some(Tag::String(s)) => module::find(&s.to_string_lossy()),
        _ => None,
    }
}

pub fn container_of(stack: &ItemStack) -> Option<Container> {
    Container::of(items::item_of(stack))
}

pub fn read_data(data: &Compound) -> Modules {
    let Some(Tag::List(list)) = data.get(&key(data, MODULES_KEY)) else { return Modules::default() };
    let mut out = Modules::default();
    for entry in list {
        let Tag::Compound(c) = entry else { continue };
        let Some(Tag::String(id)) = c.get(&"id".into()) else { continue };
        let Some(def) = module::find(&id.to_string_lossy()) else { continue };
        if out.get(def.id).is_some() {
            continue;
        }
        let int = |k: &str| match c.get(&k.into()) {
            Some(Tag::Int(v)) => *v,
            Some(Tag::Byte(v)) => i32::from(*v),
            _ => 0,
        };
        let values: Vec<u32> = match c.get(&"values".into()) {
            Some(Tag::IntArray(v)) => v.iter().map(|&x| x as u32).collect(),
            _ => Vec::new(),
        };
        let count = int("count").clamp(0, 255) as u8;
        if count == 0 {
            continue;
        }
        out.0.push(Installed::restore(def, count, int("enabled") != 0, int("mode") != 0, &values));
    }
    out
}

pub fn write_data(data: &mut Compound, m: &Modules) {
    let list: Vec<Tag> = m
        .0
        .iter()
        .map(|i| {
            let mut c = Compound::new();
            c.insert("id".into(), Tag::String(i.def.id.into()));
            c.insert("count".into(), Tag::Int(i32::from(i.count)));
            c.insert("enabled".into(), Tag::Byte(i8::from(i.enabled)));
            c.insert("mode".into(), Tag::Byte(i8::from(i.mode_change)));
            c.insert("values".into(), Tag::IntArray(i.values.iter().map(|&v| v as i32).collect()));
            Tag::Compound(c)
        })
        .collect();
    if list.is_empty() {
        data.remove(&key(data, MODULES_KEY));
    } else {
        data.insert(key(data, MODULES_KEY), Tag::List(list));
    }
}

pub fn modules_of(stack: &ItemStack) -> Modules {
    compat::custom_data(stack).map(|d| read_data(&d)).unwrap_or_default()
}

fn energy_in(data: &Compound) -> i32 {
    read_energy(data, ENERGY_KEY).max(0)
}

/// A module container's stored energy.
pub fn energy_of(stack: &ItemStack) -> i32 {
    compat::custom_data(stack).map_or(0, |d| energy_in(&d))
}

/// Add `d` FE (negative: take) to the module container in a player's `slot`, read fresh.
pub fn add_energy(host: &mut dyn ServerHost, uuid: u128, slot: i32, d: i32) {
    items::rewrite_slot(host, uuid, slot, move |s| edit(s, |_, e| *e = e.saturating_add(d)));
}

/// The tank a module adds to its piece (`ItemMekaSuitArmor` tank specs): hydrogen for the
/// Jetpack Unit, `24,000 mB` a unit, in the body armour; nutritional paste for the Nutritional
/// Injection Unit, 128,000 mB, in the helmet. `(chemical, capacity)`.
pub fn tank(stack: &ItemStack) -> Option<(&'static str, i32)> {
    let m = modules_of(stack);
    match container_of(stack)? {
        Container::Body => match m.count("mekanism:jetpack_unit") {
            0 => None,
            n => Some((gear::HYDROGEN, module::jetpack_capacity(n))),
        },
        Container::Helmet if m.count("mekanism:nutritional_injection_unit") > 0 => Some((gear::NUTRITIONAL_PASTE, module::PASTE_CAPACITY)),
        _ => None,
    }
}

/// `ModuleJetpackUnit.onRemoved` and the paste tank alike: what no longer fits the tank is let out.
fn clamp_tank(stack: &mut ItemStack) {
    let (fluid, have) = items::fluid_of(stack);
    let Some(fluid) = fluid else { return };
    let cap = tank(stack).filter(|(f, _)| *f == fluid).map_or(0, |(_, c)| c);
    if have > cap {
        items::set_fluid(stack, Some(&fluid), cap);
    }
}

/// Energy capacity and charge rate of a module container (`ModuleEnergyUnit`).
fn limits(data: &Compound) -> (i32, i32) {
    let m = read_data(data);
    (m.capacity(), m.charge_rate())
}

/// The energy rule of the Meka gear for `compat::CustomDataEnergy::with_rule`.
pub fn energy_rule(item: &str) -> Option<fn(&Compound) -> (i32, i32)> {
    Container::of(item).map(|_| limits as fn(&Compound) -> (i32, i32))
}

/// Change a stack's modules and energy together.
fn edit(stack: &mut ItemStack, change: impl FnOnce(&mut Modules, &mut i32)) {
    items::edit_data(stack, |d| {
        let mut m = read_data(d);
        let mut energy = energy_in(d);
        change(&mut m, &mut energy);
        write_data(d, &m);
        let energy = energy.clamp(0, m.capacity());
        d.insert(key(d, ENERGY_KEY), Tag::Int(energy));
    });
    clamp_tank(stack);
}

/// A stack of `n` modules of type `def`, as the module recipes make them.
pub fn module_stack(host: &dyn Host, def: &Def, n: u32) -> Option<ItemStack> {
    let mut stack = compat::stack_of(host, module::MODULE, n)?;
    let (ns, path) = def.id.split_once(':')?;
    let mut data = Compound::new();
    data.insert(TYPE_KEY.into(), Tag::String(def.id.into()));
    let mut model = Compound::new();
    model.insert("strings".into(), Tag::List(vec![Tag::String(path.into())]));
    let mut name = Compound::new();
    name.insert("translate".into(), Tag::String(format!("module.{ns}.{path}").as_str().into()));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    patch.insert("minecraft:custom_model_data".into(), Tag::Compound(model));
    patch.insert("minecraft:item_name".into(), Tag::Compound(name));
    patch.insert("minecraft:rarity".into(), Tag::String(module::rarity(def.id).into()));
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

fn give(host: &mut dyn ServerHost, player: u128, stack: ItemStack, pos: [i32; 3]) {
    let res = mod_api::ItemResource::of(&stack);
    let count = stack.count();
    let given = match host.player(player) {
        Some(p) => match p.entity().capability(host, &mod_api::ENTITY_ITEMS, ()) {
            Some(cap) => host.transaction(|h, tx| Ok::<u32, ()>(cap.insert_any(h, tx, &res, count))).unwrap_or(0),
            None => 0,
        },
        None => 0,
    };
    if given < count {
        let mut rest = stack;
        if rest.set_count(count - given).is_ok() {
            if let Some(level) = host.level(host.dimension()) {
                let [x, y, z] = pos.map(f64::from);
                let _ = level.spawn_item(host, x + 0.5, y + 1.0, z + 0.5, rest, 10);
            }
        }
    }
}

fn humanize(id: &str) -> String {
    module::path(id)
        .split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The name of a config value, as the screen and the tooltip show it.
fn value_name(def: &Def, i: usize, v: u32) -> String {
    match def.configs.get(i).map(|c| c.kind) {
        Some(module::Kind::Bool { .. }) => if v != 0 { "on" } else { "off" }.to_owned(),
        Some(module::Kind::Enum { values, .. }) => values.get(v as usize).copied().unwrap_or("?").to_owned(),
        Some(module::Kind::Color { .. }) => format!("#{v:08X}"),
        None => String::new(),
    }
}

// --- item hooks: bar, tooltip ----------------------------------------------------------------------

pub fn bar(event: &mut ItemBarEvent<'_>) {
    if container_of(event.stack).is_none() {
        return;
    }
    let Some(data) = compat::custom_data(event.stack) else { return };
    let fill = energy_in(&data) as f32 / limits(&data).0.max(1) as f32;
    *event.bar = Some((((fill.clamp(0.0, 1.0) * 13.0).round() as i32).max(i32::from(fill > 0.0)), ENERGY_COLOR));
}

/// The stored energy and the installed modules; a module item names its type.
pub fn tooltip(stack: &ItemStack) -> Vec<(Text, u32)> {
    let grey = 0xFF_AAAAAA;
    if let Some(def) = type_of(stack) {
        let on: Vec<&str> = def
            .on
            .iter()
            .map(|c| match c {
                Container::Tool => "Meka-Tool",
                Container::Helmet => "MekaSuit Helmet",
                Container::Body => "MekaSuit Body Armor",
                Container::Pants => "MekaSuit Pants",
                Container::Boots => "MekaSuit Boots",
            })
            .collect();
        let mut lines = vec![
            (Text::translate(format!("description.{}", def.id.replace(':', ".")), Vec::new()), grey),
            (Text::literal(format!("Max installed: {}", def.max)), grey),
            (Text::literal(format!("Fits: {}", on.join(", "))), grey),
        ];
        if let Some(reason) = module::unavailable(def.id) {
            lines.push((Text::literal(reason), 0xFF_FF5555));
        }
        return lines;
    }
    if container_of(stack).is_none() {
        return Vec::new();
    }
    let data = compat::custom_data(stack).unwrap_or_default();
    let m = read_data(&data);
    let mut lines = vec![(
        Text::literal(format!("Stored: {} / {} FE", cube::si(energy_in(&data) as i64), cube::si(m.capacity() as i64))),
        grey,
    )];
    if let Some((fluid, cap)) = tank(stack) {
        let name = if fluid == gear::HYDROGEN { "Hydrogen" } else { "Nutritional Paste" };
        lines.push((Text::literal(format!("{name}: {} / {cap} mB", items::fluid_of(stack).1)), grey));
    }
    for i in &m.0 {
        let state = if i.enabled { "" } else { " (off)" };
        lines.push((Text::literal(format!("{} x{}{state}", humanize(i.def.id), i.count)), grey));
    }
    lines
}

// --- the Modification Station -------------------------------------------------------------------

pub(super) fn container() -> ModContainer {
    ModContainer {
        slots: 3,
        faces: std::array::from_fn(|_| vec![module::SLOT_MODULE, module::SLOT_CONTAINER]),
        inputs: vec![module::SLOT_MODULE, module::SLOT_CONTAINER, module::SLOT_ENERGY],
        outputs: Vec::new(),
        menu: Some(module::STATION.to_owned()),
    }
}

/// Takes energy on every side (upstream: the back only) and gives none.
pub(super) fn energy_buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: module::STATION_CAPACITY,
        max_insert: module::STATION_CAPACITY,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    }
}

pub(super) fn accepts(event: &ContainerAcceptsEvent<'_>) -> Flow {
    let ok = match event.slot {
        module::SLOT_MODULE => type_of(event.stack).is_some(),
        module::SLOT_CONTAINER => container_of(event.stack).is_some(),
        module::SLOT_ENERGY => crate::item_buffer(items::item_of(event.stack)).is_some(),
        _ => false,
    };
    if ok { Flow::Continue } else { Flow::Cancel }
}

/// Players' clicks into the station's slots follow the same rules as automation.
pub(super) struct Menu;

#[mod_api::horizon_part]
impl mod_api::MenuPart for Menu {
    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main {
            return;
        }
        let ok = match event.slot {
            module::SLOT_MODULE => type_of(event.stack).is_some(),
            module::SLOT_CONTAINER => container_of(event.stack).is_some(),
            module::SLOT_ENERGY => crate::item_buffer(items::item_of(event.stack)).is_some(),
            _ => true,
        };
        event.may_place = event.may_place && ok;
    }
}

// Screen layout: the module list (one row per installed type), the slots, then the inventory.
const LIST_X: f32 = 6.0;
const LIST_Y: f32 = 18.0;
const ROW_H: f32 = 9.0;
const TOGGLE_X: f32 = 6.0;
const CHIP_X: [f32; 3] = [100.0, 116.0, 132.0];
const CHIP_W: f32 = 15.0;
const MODE_X: f32 = 148.0;
const REMOVE_X: f32 = 156.0;
const SLOTS_Y: f32 = 118.0;
const PROGRESS_Y: f32 = 112.0;

pub(super) fn screen() -> NativeScreen {
    NativeScreen {
        width: 176.0,
        height: 228.0,
        slots: vec![Some([26.0, SLOTS_Y]), Some([80.0, SLOTS_Y]), Some([134.0, SLOTS_Y])],
        inventory_y: 146.0,
        inventory_x: 8.0,
        own_labels: true,
        own_background: false,
        ..Default::default()
    }
}

/// `GuiModificationStation`, reduced: one row per installed module with its switch, up to three
/// config values (a click cycles one), the mode-change key mark and a remove button.
pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent) {
    let [x, y] = event.origin;
    let d = |i: usize| event.data.get(i).copied().unwrap_or(0);
    let title = host.screen_title().unwrap_or_else(|| "Modification Station".to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    host.fill(event.batch, [x + LIST_X - 2.0, y + LIST_Y - 2.0, 162.0 - LIST_X, ROW_H * module::MAX_TYPES as f32 + 2.0], 0xFF1E2A1E);
    let mut rows = 0;
    for row in 0..module::MAX_TYPES {
        let at = module::DATA_MODULES + 2 * row;
        let Some(s) = module::unpack([d(at), d(at + 1)]) else { continue };
        rows += 1;
        let ry = y + LIST_Y + row as f32 * ROW_H;
        let mark = if s.enabled { 0xFF3CFE9A } else { 0xFF555555 };
        host.fill(event.batch, [x + TOGGLE_X, ry + 1.0, 6.0, 6.0], mark);
        let mut name = humanize(s.def.id);
        name.truncate(14);
        host.text(event.batch, &format!("{name} x{}", s.count), [x + TOGGLE_X + 9.0, ry], 0x3CFE9A, false);
        for (c, cx) in CHIP_X.iter().enumerate() {
            if c >= s.def.configs.len() || s.count < s.def.configs[c].from {
                continue;
            }
            let mut v = value_name(s.def, c, s.values[c]);
            v.truncate(3);
            host.fill(event.batch, [x + cx, ry, CHIP_W, ROW_H - 1.0], 0xFF2F4F2F);
            host.text(event.batch, &v, [x + cx + 1.0, ry], 0xFFFFFF, false);
        }
        if s.def.mode_change {
            host.text(event.batch, "M", [x + MODE_X, ry], if s.mode_change { 0xFFD24F } else { 0x666666 }, false);
        }
        host.text(event.batch, "-", [x + REMOVE_X + 2.0, ry], 0xFF5555, false);
    }
    if rows == 0 {
        host.text(event.batch, "Put a Meka-Tool or MekaSuit", [x + LIST_X + 2.0, y + LIST_Y + 2.0], 0xAAAAAA, false);
        host.text(event.batch, "piece in the right slot.", [x + LIST_X + 2.0, y + LIST_Y + 12.0], 0xAAAAAA, false);
    }
    let progress = d(module::DATA_PROGRESS);
    host.fill(event.batch, [x + 26.0, y + PROGRESS_Y, 108.0, 3.0], 0xFF333333);
    host.fill(event.batch, [x + 26.0, y + PROGRESS_Y, 108.0 * progress as f32 / module::STATION_TICKS as f32, 3.0], 0xFF3CFE9A);
    generators::energy_bar(host, event.batch, event.origin, d(module::DATA_ENERGY), module::STATION_CAPACITY);
    host.text(event.batch, "Inventory", [x + 8.0, y + 136.0], 0x404040, false);
}

pub(super) fn click(at: [f32; 2]) -> Option<i32> {
    let [cx, cy] = at;
    if cy < LIST_Y || cy >= LIST_Y + ROW_H * module::MAX_TYPES as f32 {
        return None;
    }
    let row = ((cy - LIST_Y) / ROW_H) as usize;
    let b = if (TOGGLE_X..TOGGLE_X + 8.0).contains(&cx) {
        Button::Toggle
    } else if let Some(c) = CHIP_X.iter().position(|x| (*x..*x + CHIP_W).contains(&cx)) {
        Button::Cycle(c as u8)
    } else if (MODE_X..MODE_X + 8.0).contains(&cx) {
        Button::ModeChange
    } else if (REMOVE_X..REMOVE_X + 8.0).contains(&cx) {
        Button::Remove
    } else {
        return None;
    };
    Some(module::button_id(row, b))
}

/// A press on the server: the change goes into the container in its slot; a removed module goes
/// to the player (`removeModule`), or drops on the station when the inventory is full.
pub(super) fn button(host: &mut dyn ServerHost, event: &mut MenuButtonEvent) {
    let Some((row, b)) = module::parse_button(event.id) else { return };
    let Some(Some(stack)) = event.entity.items.get_mut(module::SLOT_CONTAINER) else { return };
    if container_of(stack).is_none() {
        return;
    }
    let mut removed = None;
    let mut changed = false;
    edit(stack, |m, _| {
        let (c, r) = m.press(row, b);
        changed = c;
        removed = r;
    });
    if !changed {
        return;
    }
    if let Some(def) = removed {
        if let Some(out) = module_stack(&*host, def, 1) {
            give(host, event.player, out, event.pos);
        }
    }
}

/// `TileEntityModificationStation.onUpdateServer`: charge from the energy slot, count the progress
/// while a module fits the container, then install as many of the stack as fit.
pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent) {
    let e = &mut *event.entity;
    if e.items.len() < 3 {
        e.items.resize(3, None);
    }
    let mut energy = read_energy(&e.nbt, ENERGY).clamp(0, module::STATION_CAPACITY);
    // The energy slot: an item that holds energy gives some, at its own rate.
    if let Some(stack) = e.items[module::SLOT_ENERGY].as_mut() {
        if let Some((_, rate)) = crate::item_buffer(&compat::item_id(&*host, stack)) {
            let mut d = compat::custom_data(stack).unwrap_or_default();
            let held = energy_in(&d);
            let moved = held.min(rate).min(module::STATION_CAPACITY - energy).max(0);
            if moved > 0 {
                energy += moved;
                d.insert(key(&d, ENERGY_KEY), Tag::Int(held - moved));
                compat::set_custom_data(stack, d);
            }
        }
    }
    let def = e.items[module::SLOT_MODULE].as_ref().and_then(type_of);
    let target = e.items[module::SLOT_CONTAINER].as_ref().and_then(|s| Some((container_of(s)?, modules_of(s))));
    let can = match (def, &target) {
        (Some(def), Some((c, m))) => m.can_install(*c, def).is_ok(),
        _ => false,
    };
    let progress = e.data.get(module::DATA_PROGRESS).copied().unwrap_or(0);
    let (energy, progress, install) = module::station_tick(energy, progress, can);
    if install {
        if let (Some(def), Some((c, _))) = (def, target) {
            let n = e.items[module::SLOT_MODULE].as_ref().map_or(0, |s| s.count()).min(u32::from(def.max)) as u8;
            let mut added = 0;
            if let Some(stack) = e.items[module::SLOT_CONTAINER].as_mut() {
                edit(stack, |m, _| added = m.install(c, def, n));
            }
            if added > 0 {
                let left = e.items[module::SLOT_MODULE].take().and_then(|s| s.shrink(u32::from(added)));
                e.items[module::SLOT_MODULE] = left;
            }
        }
    }
    write_int(&mut e.nbt, ENERGY, energy);
    let mut data = vec![0; module::STATION_DATA];
    data[module::DATA_ENERGY] = energy;
    data[module::DATA_PROGRESS] = progress;
    if let Some(s) = e.items[module::SLOT_CONTAINER].as_ref().filter(|s| container_of(s).is_some()) {
        for (i, m) in modules_of(s).0.iter().take(module::MAX_TYPES).enumerate() {
            let [head, values] = module::pack(m);
            data[module::DATA_MODULES + 2 * i] = head;
            data[module::DATA_MODULES + 2 * i + 1] = values;
        }
    }
    if e.data != data {
        e.data = data;
    }
}

// The station's bounding blocks: above, right and right-above of its front (`MODIFICATION_STATION`'s
// `HandleBoundingBlock`; right = `MekanismUtils.getRight(facing)` = counter-clockwise).
fn right_of(facing: usize) -> usize {
    match facing {
        cube::NORTH => cube::WEST,
        cube::WEST => cube::SOUTH,
        cube::SOUTH => cube::EAST,
        _ => cube::NORTH,
    }
}

fn parts(pos: [i32; 3], facing: usize) -> [[i32; 3]; 3] {
    let r = cube::OFFSETS[right_of(facing)];
    let side = [pos[0] + r[0], pos[1], pos[2] + r[2]];
    [[pos[0], pos[1] + 1, pos[2]], side, [side[0], side[1] + 1, side[2]]]
}

fn is_station(host: &dyn Host, pos: [i32; 3]) -> bool {
    host.mod_block_entity(pos).is_some_and(|e| e.id == module::STATION)
}

/// The station whose bounding block sits at `pos`.
pub(super) fn main_of(host: &dyn Host, pos: [i32; 3]) -> Option<[i32; 3]> {
    if host.block(pos) != generator::BOUNDING {
        return None;
    }
    let mut candidates = vec![[pos[0], pos[1] - 1, pos[2]]];
    for dir in [cube::NORTH, cube::SOUTH, cube::WEST, cube::EAST] {
        let o = cube::OFFSETS[dir];
        let beside = [pos[0] - o[0], pos[1], pos[2] - o[2]];
        candidates.push(beside);
        candidates.push([beside[0], beside[1] - 1, beside[2]]);
    }
    candidates.into_iter().find(|&c| is_station(host, c) && parts(c, crate::facing(host, c)).contains(&pos))
}

/// No room for the bounding blocks: the station drops as an item, as the miner does.
pub(super) fn place(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let ps = parts(pos, crate::facing(&*host, pos));
    if !ps.iter().all(|&p| generators::is_air(&*host, p)) {
        host.destroy_block(pos, None, false);
        return;
    }
    generators::set_parts(host, &ps, generator::BOUNDING, None);
}

/// Breaking a bounding block breaks the station (which drops, except in creative); breaking the
/// station takes its bounding blocks. Whether `pos` was one of a station's.
pub(super) fn destroy(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    if let Some(main) = main_of(&*host, pos) {
        let creative = host.acting_player().is_some_and(|p| p.game_mode == 1);
        let _ = host.destroy_block(main, None, creative);
        return true;
    }
    if is_station(&*host, pos) {
        let ps = parts(pos, crate::facing(&*host, pos));
        generators::set_parts(host, &ps, "minecraft:air", Some(generator::BOUNDING));
        return true;
    }
    false
}

// --- Meka-Tool and MekaSuit ---------------------------------------------------------------------

/// A worn MekaSuit piece as the damage hook sees it.
#[derive(Clone, Copy)]
struct Piece {
    container: Container,
    energy: i32,
    /// The Inhalation Purification Unit is on (it takes magic damage).
    magic: bool,
    /// The Geothermal Generator Unit's share of fire damage (`module::heat_ratio`).
    heat: f32,
    /// When its slot last ticked: a piece taken off stops counting after `SNAP_LIFE`.
    at: Instant,
}

#[derive(Default)]
pub struct State {
    /// The worn suit pieces per entity id, from `inventory_tick`.
    suits: Mutex<HashMap<u32, Vec<Piece>>>,
    /// Energy the hostless hooks used, per entity id and piece, paid at the next `inventory_tick`.
    owed: Mutex<HashMap<(u32, u8), i32>>,
    /// Energy the Meka-Tool owes for hits, per player entity id.
    hits: Mutex<HashMap<u32, i32>>,
    veining: AtomicBool,
}

/// Damage types the suit leaves alone. Upstream reads the `mekanism:mekasuit_absorption` data map
/// and the `bypasses_armor` tag (hostless here); these are the kinds it never absorbs.
const UNABSORBED: [&str; 8] = [
    "minecraft:out_of_world",
    "minecraft:generic_kill",
    "minecraft:outside_border",
    "minecraft:starve",
    "minecraft:drown",
    "minecraft:in_wall",
    "minecraft:cramming",
    "mekanism:radiation",
];

/// `mekanism:is_preventable_magic`, which the Inhalation Purification Unit takes.
const MAGIC: [&str; 2] = ["minecraft:magic", "minecraft:indirect_magic"];
/// `minecraft:is_fire`, which the Geothermal Generator Unit takes a share of.
const FIRE: [&str; 7] = [
    "minecraft:in_fire",
    "minecraft:campfire",
    "minecraft:on_fire",
    "minecraft:lava",
    "minecraft:hot_floor",
    "minecraft:fireball",
    "minecraft:unattributed_fireball",
];

fn piece_index(c: Container) -> u8 {
    c as u8
}

/// The stack in an entity's main hand, on either side.
fn held(host: &dyn Host, entity: u32) -> Option<ItemStack> {
    let e = host.entity(entity)?;
    host.living(e)?.hand_item(host, mod_api::Hand::Main)
}

impl State {
    /// `ItemMekaTool.getDestroySpeed`: the Excavation Escalation Unit's speed for the Meka-Tool's
    /// base speed (the item's `minecraft:tool` default, 4); short of energy, slower.
    pub fn break_speed(&self, mut host: HostSide, event: &mut PlayerBreakSpeedEvent) {
        let stack = match host.reborrow() {
            HostSide::Server(h) => held(&*h, event.player),
            HostSide::Client(h) => held(&*h, event.player),
        };
        let Some(stack) = stack.filter(|s| container_of(s) == Some(Container::Tool)) else { return };
        let data = compat::custom_data(&stack).unwrap_or_default();
        let m = read_data(&data);
        let energy = energy_in(&data);
        let required = module::destroy_energy(m.destroy_energy_base(), 1.0);
        let speed = if energy < required {
            module::TOOL_BASE_EFFICIENCY * energy as f32 / required.max(1) as f32
        } else {
            m.efficiency()
        };
        event.new_speed = event.new_speed * speed / module::TOOL_BASE_EFFICIENCY;
    }

    /// Mining costs `getDestroyEnergy`; the vein mining unit takes the rest of the vein, each block
    /// at its distance's cost (`ItemMekaTool.mineBlock`).
    pub fn destroy_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        if self.veining.load(Ordering::Relaxed) {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else { return Flow::Continue };
        let Some(held) = host.held_stack(player.uuid).filter(|h| container_of(h) == Some(Container::Tool)) else {
            return Flow::Continue;
        };
        if player.game_mode == 1 {
            return Flow::Continue;
        }
        let data = compat::custom_data(&held).unwrap_or_default();
        let m = read_data(&data);
        let mut energy = energy_in(&data);
        let base = m.destroy_energy_base();
        let first = module::destroy_energy(base, hardness(&*host, &player.dimension, event.pos).unwrap_or(1.0));
        energy -= first.min(energy);
        // The Blasting Unit breaks the plane around the block on the side the player looks at
        // (`IBlastingItem.findPositions`), each at its destroy energy; not while sneaking, and only
        // blocks with a hardness above 0 (`canBlastBlock`).
        let radius = m.enabled("mekanism:blasting_unit").map_or(0, |u| module::blast_radius(u.value(0)));
        if radius > 0 && !host.sneaking() {
            let face = module::hit_face(gear::look(player.yaw, player.pitch));
            self.veining.store(true, Ordering::Relaxed);
            for p in module::blast_positions(event.pos, face, radius) {
                if p == event.pos {
                    continue;
                }
                let block = host.block(p);
                if generators::is_air(&*host, p) || block == "minecraft:water" || block == "minecraft:lava" {
                    continue;
                }
                let Some(hardness) = hardness(&*host, &player.dimension, p).filter(|h| *h > 0.0) else { continue };
                let cost = module::destroy_energy(base, hardness);
                if cost > energy {
                    continue;
                }
                if crate::securities::allowed(host, p) && host.destroy_block(p, Some(&held), false).is_some() {
                    energy -= cost;
                }
            }
            self.veining.store(false, Ordering::Relaxed);
        }
        if let (Some(extended), false) = (m.vein(), host.sneaking()) {
            let block = host.block(event.pos);
            let ore = host.block_name_in_tag(&block, ORE_TAG).unwrap_or(false);
            if ore || extended > 0 {
                let found = module::vein_positions(event.pos, ore, extended, |p| host.block(p) == block);
                self.veining.store(true, Ordering::Relaxed);
                for (p, dist) in found.into_iter().skip(1) {
                    let cost = module::vein_energy(base, hardness(&*host, &player.dimension, p).unwrap_or(1.0), dist, ore);
                    if cost > energy {
                        continue;
                    }
                    // Each block of the vein is checked against its owner's security too.
                    if crate::securities::allowed(host, p) && host.destroy_block(p, Some(&held), false).is_some() {
                        energy -= cost;
                    }
                }
                self.veining.store(false, Ordering::Relaxed);
            }
        }
        crate::NATIVE.gear.edit_held(host, move |s| edit(s, |_, e| *e = energy.min(*e)));
        Flow::Continue
    }

    /// The Attack Amplification Unit's hit costs energy (`ItemMekaTool.hurtEnemy`); booked here,
    /// paid by `inventory_tick`.
    pub fn damage(&self, event: &mut LivingIncomingDamageEvent<'_>) {
        if let Some(weapon) = event.weapon.filter(|w| container_of(w) == Some(Container::Tool)) {
            let (bonus, cost) = modules_of(weapon).attack_bonus();
            if bonus > 0 && event.source.causing > 0 {
                *self.hits.lock().unwrap().entry(event.source.causing as u32).or_default() += cost;
            }
        }
        self.absorb(event);
    }

    /// `ItemMekaSuitArmor.absorbDamage`: each worn piece takes its share of the hit for energy.
    /// Not the damage no armour can stop (`UNABSORBED`).
    fn absorb(&self, event: &mut LivingIncomingDamageEvent<'_>) {
        if event.entity < 0 || UNABSORBED.contains(&event.source.damage_type) {
            return;
        }
        let eid = event.entity as u32;
        let mut pieces: Vec<Piece> = match self.suits.lock().unwrap().get(&eid) {
            Some(worn) => worn.iter().filter(|p| p.at.elapsed() < SNAP_LIFE).copied().collect(),
            None => return,
        };
        // Hits since the pieces' last tick already took their share: the snapshot energy less it.
        {
            let owed = self.owed.lock().unwrap();
            for p in &mut pieces {
                p.energy = (p.energy - owed.get(&(eid, piece_index(p.container))).copied().unwrap_or(0)).max(0);
            }
        }
        let amount = event.container.new_damage();
        if amount <= 0.0 {
            return;
        }
        let kind = event.source.damage_type;
        let mut absorbed = 0.0f32;
        let mut used = vec![0i32; pieces.len()];
        // First the modules that take a kind of damage (`ICustomModule.getDamageAbsorbInfo`): the
        // Inhalation Purification Unit magic, the Geothermal Generator Unit fire (for no energy).
        for (i, p) in pieces.iter().enumerate() {
            if p.magic && MAGIC.contains(&kind) && absorbed < 1.0 {
                let (share, cost) = module::absorb(p.energy, amount, module::MAGIC_RATIO, absorbed, module::MAGIC_ENERGY);
                absorbed += share;
                used[i] += cost;
            }
            if p.heat > 0.0 && FIRE.contains(&kind) && absorbed < 1.0 {
                absorbed += module::absorb(p.energy, amount, p.heat, absorbed, 0).0;
            }
        }
        for (i, p) in pieces.iter().enumerate() {
            if absorbed >= 1.0 {
                break;
            }
            let (share, cost) = module::absorb(p.energy - used[i], amount, p.container.absorption() * module::SUIT_UNSPECIFIED_RATIO, absorbed, module::SUIT_ENERGY_DAMAGE);
            absorbed += share;
            used[i] += cost;
        }
        let mut owed = self.owed.lock().unwrap();
        for (p, cost) in pieces.iter().zip(used) {
            if cost > 0 {
                // Added up: several hits before the piece's next tick each pay (the hook runs once
                // per hit, server side).
                *owed.entry((eid, piece_index(p.container))).or_default() += cost;
            }
        }
        if absorbed > 0.0 {
            event.container.set_new_damage(amount * (1.0 - absorbed.min(1.0)));
        }
    }

    /// Pays what the hostless hooks used, and keeps the snapshot of the worn suit.
    pub fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let Some(player) = host.acting_player() else { return };
        let eid = player.entity_id;
        if event.selected && container_of(event.stack) == Some(Container::Tool) {
            // Taken out first: the lock is not held across the host call.
            let cost = self.hits.lock().unwrap().remove(&eid);
            if let Some(cost) = cost {
                items::rewrite_slot(host, player.uuid, event.slot, move |s| edit(s, |_, e| *e -= cost));
            }
            return;
        }
        let Some(&(c, _)) = ARMOR_SLOTS.iter().find(|(_, s)| s.contains(&event.slot)) else { return };
        let worn = container_of(event.stack) == Some(c);
        let mut suits = self.suits.lock().unwrap();
        let entry = suits.entry(eid).or_default();
        entry.retain(|p| p.container != c);
        if !worn {
            return;
        }
        let owed = self.owed.lock().unwrap().remove(&(eid, piece_index(c))).unwrap_or(0);
        let data = compat::custom_data(event.stack).unwrap_or_default();
        let m = read_data(&data);
        let energy = (energy_in(&data) - owed).max(0);
        let magic = c == Container::Helmet && m.enabled("mekanism:inhalation_purification_unit").is_some();
        let heat = m.enabled("mekanismgenerators:geothermal_generator_unit").map_or(0.0, |u| module::heat_ratio(u.count));
        entry.push(Piece { container: c, energy, magic, heat, at: Instant::now() });
        drop(suits);
        // The worn modules' effects (`suit.rs`), then one write of what changed.
        let change = crate::NATIVE.suit.tick(host, &player, c, event.stack, &m, energy);
        let energy_change = change.energy - owed;
        let paste = change.paste;
        // The Elytra Unit makes the body armour a glider while it is on (`ModuleElytraUnit`).
        let glide = c == Container::Body && m.enabled("mekanism:elytra_unit").is_some();
        let has_glide = event.stack.components().is_some_and(|x| x.as_nbt().contains_key(&"minecraft:glider".into()));
        if energy_change != 0 || paste != 0 || glide != has_glide {
            items::rewrite_slot(host, player.uuid, event.slot, move |s| {
                if energy_change != 0 {
                    edit(s, |_, e| *e = e.saturating_add(energy_change));
                }
                if paste != 0 {
                    let (_, have) = items::fluid_of(s);
                    items::set_fluid(s, Some(gear::NUTRITIONAL_PASTE), (have + paste).max(0));
                }
                if glide != has_glide {
                    set_glider(s, glide);
                }
            });
        }
    }

    /// Sneak + use in the air is the mode-change key here (upstream: a key binding): it changes the
    /// module that takes the key. Without a sneak, the Teleportation Unit teleports.
    pub fn use_item(&self, host: &mut dyn ServerHost, stack: &ItemStack) -> Flow {
        if container_of(stack) != Some(Container::Tool) {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else { return Flow::Continue };
        if crate::NATIVE.gear.clicked_block(player.uuid) {
            return Flow::Continue;
        }
        if host.sneaking() {
            let mut m = modules_of(stack);
            if let Some((_, text)) = m.change_mode() {
                crate::NATIVE.gear.edit_held(host, move |s| edit(s, |x, _| *x = m));
                host.action_bar(player.uuid, Text::literal(text));
            }
            return Flow::Cancel;
        }
        let m = modules_of(stack);
        let Some(needs_block) = m.teleport() else { return Flow::Continue };
        self.teleport(host, &player, needs_block, energy_in(&compat::custom_data(stack).unwrap_or_default()));
        Flow::Cancel
    }

    /// `ItemMekaTool.use` with the Teleportation Unit: to the block looked at within 100 blocks
    /// (or the end of the look without one, if allowed), on top of it, for `1000 * d² / 10` FE.
    fn teleport(&self, host: &mut dyn ServerHost, player: &compat::ServerPlayer, needs_block: bool, energy: i32) {
        let eye = [player.position[0], player.position[1] + 1.62, player.position[2]];
        let dir = gear::look(player.yaw, player.pitch);
        let passable = |host: &dyn Host, p: [i32; 3]| {
            let b = host.block(p);
            generators::is_air(host, p) || b == "minecraft:water" || b == "minecraft:lava"
        };
        let mut target = None;
        let mut t = 0.0;
        while t <= module::TOOL_TELEPORT_REACH {
            let p = [eye[0] + dir[0] * t, eye[1] + dir[1] * t, eye[2] + dir[2] * t].map(|v| v.floor() as i32);
            if !passable(&*host, p) {
                target = Some(p);
                break;
            }
            t += 0.25;
        }
        let pos = match target {
            Some(p) => p,
            None if !needs_block => {
                let r = module::TOOL_TELEPORT_REACH;
                [eye[0] + dir[0] * r, eye[1] + dir[1] * r - 1.0, eye[2] + dir[2] * r].map(|v| v.floor() as i32)
            }
            None => return,
        };
        let up = [pos[0], pos[1] + 1, pos[2]];
        let up2 = [pos[0], pos[1] + 2, pos[2]];
        if !passable(&*host, up) || !passable(&*host, up2) {
            return;
        }
        let to = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 1.0, f64::from(pos[2]) + 0.5];
        let d2: f64 = (0..3).map(|i| (to[i] - player.position[i]).powi(2)).sum();
        if d2 < 5.0 {
            return;
        }
        let cost = module::teleport_energy(d2);
        if energy < cost {
            host.action_bar(player.uuid, Text::literal(format!("Meka-Tool: needs {cost} FE to teleport")));
            return;
        }
        if host.teleport_player(player.uuid, &player.dimension, to, player.yaw, player.pitch) {
            crate::NATIVE.gear.edit_held(host, move |s| edit(s, |_, e| *e -= cost));
            host.play_sound("minecraft:entity.enderman.teleport", to, 7, 1.0, 1.0);
        }
    }
}

/// A block's hardness (`BlockState.getDestroySpeed`): -1 for unbreakable ones.
fn hardness(host: &dyn ServerHost, dimension: &str, pos: [i32; 3]) -> Option<f32> {
    let state = host.level(dimension)?.block_state(host, pos)?;
    mod_api::HostBlockStates::block_states(host).destroy_speed(state)
}

/// The state `to` replaces the block at `pos` with: its default, with the old block's `axis` (a
/// stripped log lies as the log did).
fn transformed(host: &dyn ServerHost, dimension: &str, pos: [i32; 3], to: &str) -> Option<mod_api::BlockState> {
    let new = host.default_state(to)?;
    let old = host.level(dimension)?.block_state(host, pos)?;
    let states = mod_api::HostBlockStates::block_states(host);
    match old.property(&states, "axis") {
        Ok(Some(axis)) => Some(new.with(&states, "axis", axis).unwrap_or(new)),
        _ => Some(new),
    }
}

/// The side a click's normal points out of: 0 down, 1 up, 2 north, 3 south, 4 west, 5 east.
fn face_index(face: [i32; 3]) -> usize {
    match face {
        [0, -1, 0] => 0,
        [0, 1, 0] => 1,
        [0, 0, -1] => 2,
        [0, 0, 1] => 3,
        [-1, 0, 0] => 4,
        _ => 5,
    }
}

/// `ModuleFarmingUnit.onItemUse`: the Meka-Tool strips, flattens or tills the block clicked and
/// the ones around it that turn into the same block, 10 FE each (none in creative).
pub fn use_on_block(host: &mut dyn ServerHost, held: &ItemStack, pos: [i32; 3], face: [i32; 3]) -> Flow {
    let m = modules_of(held);
    let Some(unit) = m.enabled("mekanism:farming_unit") else { return Flow::Continue };
    let diameter = module::FARMING_DIAMETERS[(unit.value(0) as usize).min(4)];
    let Some(player) = host.acting_player() else { return Flow::Continue };
    if diameter == 0 {
        return Flow::Continue;
    }
    let face = face_index(face);
    let air_above = |host: &dyn ServerHost, p: [i32; 3]| generators::is_air(host, [p[0], p[1] + 1, p[2]]);
    let Some((tool, to)) = module::farm_transform(&host.block(pos), face, air_above(&*host, pos)) else { return Flow::Continue };
    let cost = if player.game_mode == 1 { 0 } else { module::FARMING_ENERGY };
    let mut energy = energy_of(held);
    if energy < cost {
        return Flow::Continue;
    }
    let mut used = 0;
    let mut changed = 0;
    for p in std::iter::once(pos).chain(module::farm_positions(pos, face, (diameter - 1) / 2, tool).into_iter().filter(|p| *p != pos)) {
        if energy < cost {
            break;
        }
        let same = module::farm_transform(&host.block(p), face, air_above(&*host, p));
        if same.as_ref().is_none_or(|(t, b)| *t != tool || *b != to) {
            continue;
        }
        let Some(state) = transformed(&*host, &player.dimension, p, &to) else { continue };
        if host.set_block(&player.dimension, p, state, 3) {
            energy -= cost;
            used += cost;
            changed += 1;
        }
    }
    if changed == 0 {
        return Flow::Continue;
    }
    let sound = match tool {
        module::Farm::Strip => "minecraft:item.axe.strip",
        module::Farm::Flatten => "minecraft:item.shovel.flatten",
        module::Farm::Till => "minecraft:item.hoe.till",
    };
    host.play_sound(sound, [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5], 4, 1.0, 1.0);
    if used > 0 {
        crate::NATIVE.gear.edit_held(host, move |s| edit(s, |_, e| *e -= used));
    }
    Flow::Cancel
}

/// `ModuleShearingUnit.onInteract`: the Meka-Tool shears a mob for 10 FE (none in creative). The
/// server decides; the client passes.
pub fn interact_mob(host: HostSide, event: &mod_api::ItemInteractMobEvent<'_>) -> Option<mod_api::InteractionResult> {
    if event.hand != mod_api::Hand::Main || event.entity < 0 || container_of(event.stack) != Some(Container::Tool) {
        return None;
    }
    modules_of(event.stack).enabled("mekanism:shearing_unit")?;
    let HostSide::Server(host) = host else { return None };
    let player = host.acting_player()?;
    let cost = if player.game_mode == 1 { 0 } else { module::SHEAR_ENTITY_ENERGY };
    if energy_of(event.stack) < cost {
        return None;
    }
    let mob = host.entity(event.entity as u32).and_then(|e| host.mob(e))?;
    if !mob.shear(host) {
        return None;
    }
    if cost > 0 {
        crate::NATIVE.gear.edit_held(host, move |s| edit(s, |_, e| *e -= cost));
    }
    Some(mod_api::InteractionResult::Success)
}

fn set_glider(stack: &mut ItemStack, on: bool) {
    let mut patch = Compound::new();
    if on {
        patch.insert("minecraft:glider".into(), Tag::Compound(Compound::new()));
        let _ = stack.apply_components(&patch);
    } else if let Some(c) = stack.components() {
        let mut all = c.as_nbt().clone();
        all.remove(&"minecraft:glider".into());
        let _ = stack.set_components(all);
    }
}

// --- hostless item hooks: attributes and enchantments ---------------------------------------------

fn id(text: &str) -> Option<Identifier> {
    Identifier::parse(text).ok()
}

fn slot_group(c: Container) -> EquipmentSlotGroup {
    match c {
        Container::Tool => EquipmentSlotGroup::MainHand,
        Container::Helmet => EquipmentSlotGroup::Head,
        Container::Body => EquipmentSlotGroup::Chest,
        Container::Pants => EquipmentSlotGroup::Legs,
        Container::Boots => EquipmentSlotGroup::Feet,
    }
}

/// `ItemMekaTool.adjustAttributes` (attack damage with the Attack Amplification Unit) and the
/// suit modules' attributes (`module::suit_attributes`).
pub fn attributes(event: &mut ItemAttributeModifierEvent<'_>) {
    let Some(c) = container_of(event.stack) else { return };
    let data = compat::custom_data(event.stack).unwrap_or_default();
    let m = read_data(&data);
    let add = |event: &mut ItemAttributeModifierEvent<'_>, attribute: &str, modifier: &str, amount: f64| {
        if let (Some(a), Some(mid)) = (id(attribute), id(modifier)) {
            event.modifiers.replace(a, AttributeModifier::new(mid, amount, AttributeOperation::AddValue), slot_group(c));
        }
    };
    if c == Container::Tool {
        add(event, "minecraft:attack_damage", "minecraft:base_attack_damage", m.attack_damage(energy_in(&data)));
        add(event, "minecraft:attack_speed", "minecraft:base_attack_speed", module::TOOL_ATTACK_SPEED);
        return;
    }
    for (attribute, modifier, amount) in module::suit_attributes(c, &m) {
        add(event, attribute, modifier, amount);
    }
}

/// Silk Touch, Fortune and Frost Walker of the installed units (`EnchantmentAwareModule`).
pub fn enchantments(event: &mut mod_api::GetEnchantmentLevelEvent<'_>) {
    if container_of(event.stack).is_none() {
        return;
    }
    for (enchantment, level) in modules_of(event.stack).enchantments() {
        if let Some(e) = id(enchantment) {
            if event.enchantments.level(&e) < level {
                event.enchantments.set(e, level);
            }
        }
    }
}

/// The Laser Dissipation Unit of the armour an entity wears: summed dissipation and refraction.
pub fn laser_shielding(host: &dyn Host, entity: mod_api::EntityRef) -> (f32, f32) {
    let Some(living) = host.living(entity) else { return (0.0, 0.0) };
    let mut out = (0.0, 0.0);
    for slot in [mod_api::EquipmentSlot::Head, mod_api::EquipmentSlot::Chest, mod_api::EquipmentSlot::Legs, mod_api::EquipmentSlot::Feet] {
        let Some(stack) = living.equipment(host, slot) else { continue };
        match container_of(&stack) {
            Some(c) if modules_of(&stack).enabled("mekanism:laser_dissipation_unit").is_some() => {
                let (d, r) = module::laser(c);
                out.0 += d;
                out.1 += r;
            }
            _ => {}
        }
    }
    out
}

/// The Radiation Shielding Unit shields like the Hazmat piece of the same slot.
pub fn radiation_shielding(stack: &ItemStack) -> f64 {
    match container_of(stack) {
        Some(c) if modules_of(stack).enabled("mekanism:radiation_shielding_unit").is_some() => c.radiation_shielding(),
        _ => 0.0,
    }
}
