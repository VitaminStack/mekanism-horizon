//! The host side of the Industrial Turbine (M09): the master's steam, water and energy in NBT,
//! the valves' and vents' exchange with it, Turbine Blades on rotors, the screen. Rules and values
//! are in `turbine.rs` (Mekanism's `TurbineValidator`/`TurbineMultiblockData`), the structure in
//! `multiblocks.rs`.
//!
//! - The master (the lowest corner casing) holds the `Turbine` state as longs
//!   (`mekanism_mb_turbine_*`) and the layout the postcheck found (`mekanism_mb_turbine_l_*`). The
//!   layout is read again on every re-validation (every 20 ticks), so blades added to a running
//!   turbine count from then on (upstream bumps the count at once).
//! - A Turbine Valve keeps two Horizon buffers: a steam tank (input only) that it empties into the
//!   master each tick (`Turbine::insert_steam`, which also counts the steam input for dumping), and an
//!   energy buffer it refills from the master and offers to the Mekanism blocks beside it (`give`);
//!   cables and other mods' blocks pull from the buffer. Upstream's valve exposes the multiblock's own
//!   tank and energy container.
//! - A Turbine Vent pushes the master's condensed water straight into the blocks beside it
//!   (upstream `ResourceUtils.emit` from the vent tank). It declares one output tank that stays empty,
//!   so pipes see it.
//! - Turbine Blades sit on rotors as the block state `blades` ("0", "1", "2"), not in a block entity:
//!   the rotor has none here. Right click with a blade adds one, right click without one takes one
//!   (`BlockTurbineRotor`, `TileEntityTurbineRotor.addBlade`/`removeBlade`); the loot table drops them.

use mod_api::{ClientHost, Compound, Direction, Host, ModEnergyBuffer, ModFluidTanks, ServerHost, Tag};

use crate::compat::{self, BlockEntityTickEvent, HostExt, ScreenDrawEvent, ServerExt};

use super::dynamic_tanks::{read_long, write_long};
use super::frequency::Tank;
use super::multiblock::{Pos, Structure};
use super::multiblocks::read_pos;
use super::turbine::{self as t, DumpMode, Layout, Turbine};
use super::{cube, give, key, offset, read_energy, tank, write_int, ENERGY};

const STEAM: &str = "mekanism_mb_turbine_steam";
const WATER: &str = "mekanism_mb_turbine_water";
const STORED: &str = "mekanism_mb_turbine_energy";
const DUMP: &str = "mekanism_mb_turbine_dump";
const INPUT: &str = "mekanism_mb_turbine_input";
const LAST_INPUT: &str = "mekanism_mb_turbine_last_input";
/// The last tick's flow (mB), for the screen and the production rate.
const FLOW: &str = "mekanism_mb_turbine_flow";
const L_LENGTH: &str = "mekanism_mb_turbine_l_length";
const L_WIDTH: &str = "mekanism_mb_turbine_l_width";
const L_VOLUME: &str = "mekanism_mb_turbine_l_volume";
const L_LOWER: &str = "mekanism_mb_turbine_l_lower";
const L_BLADES: &str = "mekanism_mb_turbine_l_blades";
const L_COILS: &str = "mekanism_mb_turbine_l_coils";
const L_CONDENSERS: &str = "mekanism_mb_turbine_l_condensers";
const L_VENTS: &str = "mekanism_mb_turbine_l_vents";
const MASTER: &str = "mekanism_mb_master";

/// The rotor's block state holding its blades.
const BLADES: &str = "blades";
pub(super) const BLADE: &str = "mekanismgenerators:turbine_blade";
/// The valve's steam buffer: what pipes and tubes move into it between ticks (the Ultimate
/// Pressurized Tube's rate, as the Boiler Valve's). Own adaptation.
pub(super) const STEAM_BUFFER: i32 = 256_000;
/// The valve's energy buffer. Own adaptation: the largest turbine's energy capacity
/// (17 x 18 x 17 x 100 FE), so one valve can hand out what any turbine holds.
pub(super) const ENERGY_BUFFER: i32 = (t::MAX_BASE * crate::multiblock::MAX_SIZE * t::MAX_BASE) * t::ENERGY_PER_VOLUME as i32;

fn read_int(nbt: &Compound, name: &'static str) -> i32 {
    read_energy(nbt, name)
}

fn read_turbine(nbt: &Compound) -> Turbine {
    Turbine {
        steam: read_long(nbt, STEAM),
        water: read_long(nbt, WATER),
        energy: read_long(nbt, STORED),
        dump: DumpMode::from_index(read_int(nbt, DUMP)),
        steam_input: read_long(nbt, INPUT),
        last_steam_input: read_long(nbt, LAST_INPUT),
    }
}

fn write_turbine(nbt: &mut Compound, s: &Turbine) {
    write_long(nbt, STEAM, s.steam);
    write_long(nbt, WATER, s.water);
    write_long(nbt, STORED, s.energy);
    write_int(nbt, DUMP, s.dump.index());
    write_long(nbt, INPUT, s.steam_input);
    write_long(nbt, LAST_INPUT, s.last_steam_input);
}

/// The stored layout. Only the vents' number is kept, so their positions are placeholders
/// (`Layout::max_flow_rate` counts them).
fn read_layout(nbt: &Compound) -> Layout {
    Layout {
        length: read_int(nbt, L_LENGTH),
        width: read_int(nbt, L_WIDTH),
        volume: read_long(nbt, L_VOLUME),
        lower_volume: read_long(nbt, L_LOWER),
        blades: read_int(nbt, L_BLADES).max(0) as u32,
        coils: read_int(nbt, L_COILS).max(0) as u32,
        condensers: read_int(nbt, L_CONDENSERS).max(0) as u32,
        vents: vec![[0; 3]; read_int(nbt, L_VENTS).max(0) as usize],
        ..Layout::default()
    }
}

fn write_layout(nbt: &mut Compound, l: &Layout) {
    write_int(nbt, L_LENGTH, l.length);
    write_int(nbt, L_WIDTH, l.width);
    write_long(nbt, L_VOLUME, l.volume);
    write_long(nbt, L_LOWER, l.lower_volume);
    write_int(nbt, L_BLADES, l.blades as i32);
    write_int(nbt, L_COILS, l.coils as i32);
    write_int(nbt, L_CONDENSERS, l.condensers as i32);
    write_int(nbt, L_VENTS, l.vents.len() as i32);
}

pub(super) fn has_contents(nbt: &Compound) -> bool {
    let s = read_turbine(nbt);
    s.steam > 0 || s.water > 0 || s.energy > 0
}

/// What the members of a new structure carried (`MultiblockCache.merge`): the contents add up,
/// the dump mode is the last cache's (`TurbineCache.merge`).
pub(super) fn merge(parts: &[Compound]) -> Compound {
    let mut sum = Turbine::default();
    let mut any = false;
    for p in parts.iter().filter(|p| has_contents(p) || nbt_has(p, DUMP)) {
        let s = read_turbine(p);
        sum.steam = sum.steam.saturating_add(s.steam);
        sum.water = sum.water.saturating_add(s.water);
        sum.energy = sum.energy.saturating_add(s.energy);
        sum.dump = s.dump;
        any = true;
    }
    let mut out = Compound::new();
    if any {
        write_turbine(&mut out, &sum);
    }
    out
}

fn nbt_has(nbt: &Compound, name: &'static str) -> bool {
    nbt.contains_key(&key(nbt, name))
}

pub(super) fn inherit(heir: &mut Compound, from: &Compound) {
    let merged = merge(&[heir.clone(), from.clone()]);
    write_turbine(heir, &read_turbine(&merged));
}

/// Drop the shared state (a member that is not the master holds none).
pub(super) fn clear(nbt: &mut Compound) {
    for name in [STEAM, WATER, STORED, INPUT, LAST_INPUT, L_VOLUME, L_LOWER] {
        write_long(nbt, name, 0);
    }
    for name in [DUMP, FLOW, L_LENGTH, L_WIDTH, L_BLADES, L_COILS, L_CONDENSERS, L_VENTS] {
        let k = key(nbt, name);
        nbt.remove(&k);
    }
}

/// The blades on the rotor at `p` (its block state `blades`).
fn blades_at(host: &dyn Host, p: Pos) -> u32 {
    host.block_property(p, BLADES).and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// `TurbineValidator.postcheck`, reading the interior's blocks and the rotors' blades through `host`.
pub(super) fn layout(host: &dyn Host, s: &Structure) -> Result<Layout, &'static str> {
    t::layout(s, &|p| host.block(p), &|p| blades_at(host, p))
}

/// `merge`, plus the layout `form` found, for `validated` to read.
pub(super) fn merge_with_layout(parts: &[Compound], l: &Layout) -> Compound {
    let mut out = merge(parts);
    write_layout(&mut out, l);
    out
}

/// The master's re-validation: the layout again (blades may have changed).
pub(super) fn revalidated(host: &mut dyn ServerHost, nbt: &mut Compound, s: &Structure) {
    if let Ok(l) = layout(&*host, s) {
        write_layout(nbt, &l);
    }
}

/// After (re-)validation: the contents clamped to the stored layout's capacities.
pub(super) fn validated(nbt: &mut Compound, _s: &Structure) {
    let mut state = read_turbine(nbt);
    state.clamp_to(&read_layout(nbt));
    write_turbine(nbt, &state);
}

pub(super) fn menu_data(nbt: &Compound, formed: bool) -> [i32; t::DATA_LEN] {
    t::menu_data(&read_turbine(nbt), &read_layout(nbt), read_int(nbt, FLOW), formed)
}

/// The master's tick (`TurbineMultiblockData.tick`), then its own screen data. Energy and water
/// leave through the valves and vents in their own ticks.
pub(super) fn master_tick(nbt: &mut Compound, data: &mut Vec<i32>) {
    let mut state = read_turbine(nbt);
    let tick = t::tick(&mut state, &read_layout(nbt));
    write_turbine(nbt, &state);
    write_int(nbt, FLOW, tick.flow);
    let want = menu_data(nbt, true).to_vec();
    if *data != want {
        *data = want;
    }
}

/// A valve's or vent's tick: trade with the master. (The master is the lowest corner, a casing.)
pub(super) fn member_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, master: Pos) {
    if master == event.pos {
        return;
    }
    let id: &str = &event.entity.id;
    if id != t::VALVE && id != t::VENT {
        return;
    }
    let is_valve = id == t::VALVE;
    let Some(m) = host.mod_block_entity(master) else { return };
    let (mut state, l) = (read_turbine(&m.nbt), read_layout(&m.nbt));
    let state0 = state;
    if is_valve {
        // Steam in: the buffer empties into the turbine as far as it fits.
        let mut steam = read_fluids(&event.entity.nbt, 1).remove(0);
        if steam.kind.as_deref() == Some(t::STEAM) && steam.amount > 0 {
            steam.amount -= state.insert_steam(&l, steam.amount);
        } else {
            steam = Tank::default();
        }
        write_fluids(&mut event.entity.nbt, &[steam]);
        // Energy out: refill the buffer, then offer it to the Mekanism blocks beside the valve.
        let mut buffer = read_energy(&event.entity.nbt, ENERGY).clamp(0, ENERGY_BUFFER);
        buffer += state.extract_energy((ENERGY_BUFFER - buffer) as i64) as i32;
        for dir in 0..6 {
            if buffer <= 0 {
                break;
            }
            buffer -= give(host, event.pos, dir, buffer, buffer).clamp(0, buffer);
        }
        write_int(&mut event.entity.nbt, ENERGY, buffer);
    } else if state.water > 0 {
        // Water out: straight from the turbine into the blocks beside the vent.
        let offer = state.water.min(i32::MAX as i64) as i32;
        let mut left = offer;
        for dir in 0..6 {
            if left <= 0 {
                break;
            }
            let refused = host.fluid_insert(offset(event.pos, dir), Direction::ALL[cube::opposite(dir)], t::WATER, left);
            left = refused.clamp(0, left);
        }
        state.extract_water((offer - left) as i64);
    }
    if state != state0 {
        host.change_mod_block_entity(master, &mut |m| write_turbine(&mut m.nbt, &state));
    }
}

/// Horizon's `fluids` list as `Tank`s, `n` of them (the entangloporter's reader, for any count).
pub(super) fn read_fluids(nbt: &Compound, n: usize) -> Vec<Tank> {
    let mut out = vec![Tank::default(); n];
    let Some(Tag::List(list)) = nbt.get(&key(nbt, "fluids")) else { return out };
    for (slot, entry) in out.iter_mut().zip(list) {
        let Tag::Compound(c) = entry else { continue };
        let fluid = match c.get(&key(c, "Fluid")) {
            Some(Tag::String(s)) => Some(s.to_string_lossy()).filter(|s| s != "minecraft:empty"),
            _ => None,
        };
        let amount = i64::from(read_energy(c, "Amount"));
        if fluid.is_some() && amount > 0 {
            *slot = Tank { kind: fluid, amount };
        }
    }
    out
}

/// Write `tanks` as Horizon's `fluids` list, only on change.
pub(super) fn write_fluids(nbt: &mut Compound, tanks: &[Tank]) {
    let want: Vec<Tank> = tanks
        .iter()
        .map(|t| match &t.kind {
            Some(k) if t.amount > 0 => Tank { kind: Some(k.clone()), amount: t.amount },
            _ => Tank::default(),
        })
        .collect();
    if read_fluids(nbt, want.len()) == want {
        return;
    }
    let list = want
        .iter()
        .map(|t| {
            let mut c = Compound::new();
            c.insert(key(&c, "Fluid"), Tag::String(t.kind.as_deref().unwrap_or("minecraft:empty").into()));
            c.insert(key(&c, "Amount"), Tag::Int(t.amount.clamp(0, i64::from(i32::MAX)) as i32));
            Tag::Compound(c)
        })
        .collect();
    nbt.insert(key(nbt, "fluids"), Tag::List(list));
}

/// The valve's steam tank (input on every side); the vent's tank (output, always empty: the water
/// goes straight out, the tank only lets pipes connect).
pub(super) fn fluids(block: &str) -> Option<ModFluidTanks> {
    match block {
        t::VALVE => Some(compat::fluid_tanks(vec![STEAM_BUFFER], std::array::from_fn(|_| vec![0]), vec![0], vec![])),
        t::VENT => Some(compat::fluid_tanks(vec![STEAM_BUFFER], std::array::from_fn(|_| vec![0]), vec![], vec![0])),
        _ => None,
    }
}

/// The valve's steam tank takes only steam.
pub(super) fn accepts(block: &str, fluid: &str) -> bool {
    block != t::VALVE || fluid == t::STEAM
}

/// The valve's energy buffer: taken out on every side, nothing put in.
pub(super) fn energy(block: &str) -> Option<ModEnergyBuffer> {
    (block == t::VALVE).then_some(ModEnergyBuffer {
        capacity: ENERGY_BUFFER,
        max_insert: 0,
        max_extract: ENERGY_BUFFER,
        insert_faces: [false; 6],
        extract_faces: [true; 6],
    })
}

/// A right click on a Turbine Rotor (`BlockTurbineRotor.useItemOn`/`useWithoutItem`): a held blade
/// goes onto the column, else a blade comes off. Whether the click was the rotor's.
pub(super) fn right_click(host: &mut dyn ServerHost, pos: Pos) -> bool {
    if host.block(pos) != t::ROTOR {
        return false;
    }
    // The contiguous rotors of this column, lowest first.
    let mut bottom = pos;
    while host.block([bottom[0], bottom[1] - 1, bottom[2]]) == t::ROTOR {
        bottom[1] -= 1;
    }
    let mut column = Vec::new();
    let mut p = bottom;
    while host.block(p) == t::ROTOR {
        column.push(p);
        p[1] += 1;
    }
    let at = (pos[1] - bottom[1]) as usize;
    let mut blades: Vec<u32> = column.iter().map(|&p| blades_at(&*host, p)).collect();
    let before = blades.clone();
    let held = host.held().map(|(item, _, _)| item);
    let sneaking = host.sneaking();
    if held.as_deref() == Some(BLADE) {
        if sneaking {
            // Vanilla skips the block's use while sneaking with an item in hand.
            return false;
        }
        if t::add_blade(&mut blades, at, true) {
            let creative = host.acting_player().is_some_and(|p| p.game_mode == 1);
            if !creative && host.take_items(BLADE, 1) != 1 {
                return true;
            }
        }
    } else {
        if sneaking && held.is_some() {
            return false;
        }
        if blades[at] == 0 {
            return false;
        }
        // Upstream drops the blade when the inventory is full; `give_items` drops nothing, so a
        // full inventory keeps the blade on the rotor.
        if !t::remove_blade(&mut blades, at) || host.give_items(BLADE, 1) != 1 {
            return true;
        }
    }
    for (i, &p) in column.iter().enumerate() {
        if blades[i] != before[i] {
            host.set_block_property_at(p, BLADES, &blades[i].to_string());
        }
    }
    true
}

pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent) {
    let [x, y] = event.origin;
    let data = event.data;
    let title = host.screen_title().unwrap_or_else(|| "Industrial Turbine".to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    let inventory = [x + 8.0, y + tank::INVENTORY_Y - 10.0];
    if data.get(t::DATA_FORMED).copied().unwrap_or(0) == 0 {
        host.text(event.batch, "Not part of a formed structure", [x + 8.0, y + 24.0], 0xAA3333, false);
        host.text(event.batch, "Inventory", inventory, 0x404040, false);
        return;
    }
    for (i, line) in t::lines(data).iter().enumerate() {
        host.text(event.batch, line, [x + 8.0, y + 17.0 + 10.0 * i as f32], 0x333333, false);
    }
    let [bx, by, bw, bh] = t::DUMP_BUTTON;
    let mode = DumpMode::from_index(data.get(t::DATA_DUMP).copied().unwrap_or(0));
    host.fill(event.batch, [x + bx, y + by, bw, bh], 0xFF262A2F);
    let color = if mode == DumpMode::Idle { 0xFF3E7BB6 } else { 0xFFAF4141 };
    host.fill(event.batch, [x + bx + 1.0, y + by + 1.0, bw - 2.0, bh - 2.0], color);
    host.text(event.batch, &format!("Steam: {}", mode.name()), [x + bx + 5.0, y + by + 3.0], 0xFFFFFF, true);
    // The button takes the "Inventory" label's place, as the Boiler Valve's.
}

/// The dump mode button, on every turbine screen (upstream's is on the steam gauge).
pub(super) fn button_at(at: [f32; 2]) -> Option<i32> {
    super::machine::inside(t::DUMP_BUTTON, at).then_some(t::BUTTON_DUMP)
}

/// `TileEntityTurbineCasing.nextMode`: the dump mode cycles Idle, Dumping Excess, Dumping. The
/// clicked member writes it into the master (or into its own `nbt` when it is the master).
pub(super) fn button(host: &mut dyn ServerHost, pos: Pos, nbt: &mut Compound, data: &mut Vec<i32>, id: i32) {
    if id != t::BUTTON_DUMP {
        return;
    }
    let Some(master) = read_pos(nbt, MASTER) else { return };
    let next = |m: &mut Compound| {
        let mode = DumpMode::from_index(read_int(m, DUMP)).next();
        write_int(m, DUMP, mode.index());
        mode
    };
    let mode = if master == pos {
        next(nbt)
    } else {
        let mut mode = None;
        host.change_mod_block_entity(master, &mut |m| mode = Some(next(&mut m.nbt)));
        match mode {
            Some(m) => m,
            None => return,
        }
    };
    if let Some(slot) = data.get_mut(t::DATA_DUMP) {
        *slot = mode.index();
    }
}
