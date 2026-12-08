//! The host side of the Fission Reactor (M10): the master's reactor state in NBT, the ports'
//! and logic adapters' exchange with it, the meltdown, radiation, the screens. Rules and values
//! are in `fission.rs` (Mekanism's `FissionReactorValidator`/`FissionReactorMultiblockData`), the
//! structure in `multiblocks.rs`.
//!
//! - The master (the lowest corner casing) holds the `Reactor` (`mekanism_mb_fission_*`) and the
//!   layout the postcheck found (`mekanism_mb_fission_l_*`), read again on every re-validation.
//! - A Fission Reactor Port keeps three Horizon tanks: coolant in (water or sodium, tank 0), fissile
//!   fuel in (tank 1) and an output tank (tank 2) that stays empty and only lets pipes connect. In
//!   Input mode (block state `mode`) it empties tanks 0 and 1 into the reactor each tick; in Output
//!   Waste or Output Coolant mode it pushes the reactor's waste or heated coolant straight into the
//!   blocks beside it (upstream emits from the multiblock's tanks). Horizon's fluid filter has no
//!   position, so a port takes coolant and fuel in every mode; outside Input mode it holds them until
//!   it is switched back (upstream exposes no input tank then).
//! - A Logic Adapter keeps its mode (`mekanism_fission_logic`). In Activation mode a change of the
//!   redstone signal into it turns the reactor on or off (upstream `onPowerChange`); in the other
//!   modes its block state `active` (signal 15, `lib.rs` `block_signal`) follows `adapter_outputs`.
//! - Meltdown (`Meltdown`/`MeltdownLevelData`): it runs in the master's NBT for 100 ticks; every
//!   tick an explosion happens with chance 1/10 x heat / 512,000 at a random block of the bounds,
//!   as a primed TNT with `explosion_power` 8 (no fire: Horizon has no explosion call). The first one
//!   is the "meltdown happened" (`BlockMekanism.onBlockExploded`): radiation, damage 75, off.
//!   Upstream's meltdown lives in world data and goes on when the reactor is gone; here it stops
//!   with the master.

use std::collections::BTreeSet;
use std::sync::Mutex;

use mod_api::{ClientHost, Compound, Direction, Host, ModFluidTanks, ServerHost, Tag};

use crate::compat::{self, BlockEntityTickEvent, HostExt, NativeScreen, ScreenDrawEvent, ServerExt};

use super::dynamic_tanks::{read_long, write_long};
use super::fission::{self as f, Coolant, Layout, Logic, PortMode, Reactor};
use super::frequency::Tank;
use super::generators::read_double;
use super::multiblock::{Pos, Structure};
use super::multiblocks::{read_pos, MAX, MIN};
use super::turbines::{read_fluids, write_fluids};
use super::{cube, generator, key, machine, offset, radiations, read_energy, write_int};

const HEAT: &str = "mekanism_mb_fission_heat";
const HEAT_CAPACITY: &str = "mekanism_mb_fission_heat_capacity";
const AMBIENT: &str = "mekanism_mb_fission_ambient";
const COOLANT: &str = "mekanism_mb_fission_coolant";
const COOLANT_KIND: &str = "mekanism_mb_fission_coolant_kind";
const FUEL: &str = "mekanism_mb_fission_fuel";
const HEATED: &str = "mekanism_mb_fission_heated";
const HEATED_KIND: &str = "mekanism_mb_fission_heated_kind";
const WASTE: &str = "mekanism_mb_fission_waste";
const DAMAGE: &str = "mekanism_mb_fission_damage";
const RATE_LIMIT: &str = "mekanism_mb_fission_rate_limit";
const BURN_REMAINING: &str = "mekanism_mb_fission_burn_remaining";
const PARTIAL_WASTE: &str = "mekanism_mb_fission_partial_waste";
const ACTIVE: &str = "mekanism_mb_fission_active";
const FORCE_DISABLE: &str = "mekanism_mb_fission_force_disable";
/// The last tick's burn (mB, a double) and boil (mB) rates, for the screens.
const LAST_BURN: &str = "mekanism_mb_fission_last_burn";
const LAST_BOIL: &str = "mekanism_mb_fission_last_boil";
/// A running meltdown: ticks it has existed + 1 (0: none), its magnitude (the heat when it began)
/// and whether its first explosion (the "meltdown happened") went off.
const MD_TICKS: &str = "mekanism_mb_fission_meltdown_ticks";
const MD_MAGNITUDE: &str = "mekanism_mb_fission_meltdown_magnitude";
const MD_HAPPENED: &str = "mekanism_mb_fission_meltdown_happened";
const L_VOLUME: &str = "mekanism_mb_fission_l_volume";
const L_SHELL: &str = "mekanism_mb_fission_l_shell";
const L_ASSEMBLIES: &str = "mekanism_mb_fission_l_assemblies";
const L_SURFACE: &str = "mekanism_mb_fission_l_surface";
/// A logic adapter's own mode and the last redstone signal it saw (Activation mode).
const LOGIC: &str = "mekanism_fission_logic";
const LAST_POWERED: &str = "mekanism_fission_last_powered";
const MASTER: &str = "mekanism_mb_master";

/// `Meltdown.DURATION`: 5 seconds.
const MELTDOWN_TICKS: i32 = 100;
/// `MekanismUtils.TICKS_PER_HALF_SECOND`: an explosion is tried on one tick in ten.
const MELTDOWN_TRY_ONE_IN: f64 = 10.0;
/// The ports' tanks: what pipes and tubes move between ticks (the Ultimate Pressurized Tube's
/// rate, as the Boiler Valve's). Own adaptation.
const BUFFER: i32 = 256_000;
const TANK_COOLANT: usize = 0;
const TANK_FUEL: usize = 1;

fn read_f64(nbt: &Compound, name: &'static str) -> Option<f64> {
    read_double(nbt, name)
}

fn write_f64(nbt: &mut Compound, name: &'static str, v: f64) {
    let k = key(nbt, name);
    let tag = Tag::Double(v.to_bits());
    if nbt.get(&k) != Some(&tag) {
        nbt.insert(k, tag);
    }
}

fn read_int(nbt: &Compound, name: &'static str) -> i32 {
    read_energy(nbt, name)
}

fn coolant_of(i: i32) -> Coolant {
    if i == 1 { Coolant::Sodium } else { Coolant::Water }
}

fn coolant_index(c: Coolant) -> i32 {
    (c == Coolant::Sodium) as i32
}

/// The reactor's state; a missing heat means the ambient temperature, a missing rate limit the
/// default burn rate (`FissionReactorCache.getRateLimit`).
fn read_reactor(nbt: &Compound) -> Reactor {
    let ambient = read_f64(nbt, AMBIENT).unwrap_or(generator::AMBIENT_TEMP);
    let heat_capacity = read_f64(nbt, HEAT_CAPACITY).unwrap_or(0.0);
    Reactor {
        heat: read_f64(nbt, HEAT).unwrap_or(heat_capacity * ambient),
        heat_capacity,
        ambient,
        coolant: read_long(nbt, COOLANT),
        coolant_kind: coolant_of(read_int(nbt, COOLANT_KIND)),
        fuel: read_long(nbt, FUEL),
        heated: read_long(nbt, HEATED),
        heated_kind: coolant_of(read_int(nbt, HEATED_KIND)),
        waste: read_long(nbt, WASTE),
        damage: read_f64(nbt, DAMAGE).unwrap_or(0.0),
        rate_limit: read_f64(nbt, RATE_LIMIT).unwrap_or(f::DEFAULT_BURN_RATE),
        burn_remaining: read_f64(nbt, BURN_REMAINING).unwrap_or(0.0),
        partial_waste: read_f64(nbt, PARTIAL_WASTE).unwrap_or(0.0),
        active: read_int(nbt, ACTIVE) != 0,
        force_disable: read_int(nbt, FORCE_DISABLE) != 0,
    }
}

fn write_reactor(nbt: &mut Compound, r: &Reactor) {
    write_f64(nbt, HEAT, r.heat);
    write_f64(nbt, HEAT_CAPACITY, r.heat_capacity);
    write_f64(nbt, AMBIENT, r.ambient);
    write_long(nbt, COOLANT, r.coolant);
    write_int(nbt, COOLANT_KIND, coolant_index(r.coolant_kind));
    write_long(nbt, FUEL, r.fuel);
    write_long(nbt, HEATED, r.heated);
    write_int(nbt, HEATED_KIND, coolant_index(r.heated_kind));
    write_long(nbt, WASTE, r.waste);
    write_f64(nbt, DAMAGE, r.damage);
    write_f64(nbt, RATE_LIMIT, r.rate_limit);
    write_f64(nbt, BURN_REMAINING, r.burn_remaining);
    write_f64(nbt, PARTIAL_WASTE, r.partial_waste);
    write_int(nbt, ACTIVE, r.active as i32);
    write_int(nbt, FORCE_DISABLE, r.force_disable as i32);
}

/// The stored layout (counts only: `Layout`'s position lists stay empty).
fn read_layout(nbt: &Compound) -> Layout {
    Layout {
        volume: read_long(nbt, L_VOLUME),
        shell_blocks: read_int(nbt, L_SHELL).max(0) as usize,
        fuel_assemblies: read_int(nbt, L_ASSEMBLIES).max(0) as u32,
        surface_area: read_int(nbt, L_SURFACE).max(0) as u32,
        ..Layout::default()
    }
}

fn write_layout(nbt: &mut Compound, l: &Layout) {
    write_long(nbt, L_VOLUME, l.volume);
    write_int(nbt, L_SHELL, l.shell_blocks as i32);
    write_int(nbt, L_ASSEMBLIES, l.fuel_assemblies as i32);
    write_int(nbt, L_SURFACE, l.surface_area as i32);
}

fn has_key(nbt: &Compound, name: &'static str) -> bool {
    nbt.contains_key(&key(nbt, name))
}

pub(super) fn has_contents(nbt: &Compound) -> bool {
    has_key(nbt, HEAT_CAPACITY)
}

/// What the members of a new structure carried (`MultiblockCache.merge`, `FissionReactorCache.merge`):
/// tanks add up (a second coolant kind is lost), heat and heat capacity add up (their weighted mean
/// temperature until `validated` sets the new capacity), the damage and the rate limit are the
/// highest, burn remainders and partial waste add up, active or force-disabled if any was.
pub(super) fn merge(parts: &[Compound]) -> Compound {
    let mut sum: Option<Reactor> = None;
    for p in parts.iter().filter(|p| has_contents(p)) {
        let r = read_reactor(p);
        let Some(s) = sum.as_mut() else {
            sum = Some(r);
            continue;
        };
        s.heat += r.heat;
        s.heat_capacity += r.heat_capacity;
        if s.coolant == 0 || s.coolant_kind == r.coolant_kind {
            s.coolant = s.coolant.saturating_add(r.coolant);
            if r.coolant > 0 {
                s.coolant_kind = r.coolant_kind;
            }
        }
        if s.heated == 0 || s.heated_kind == r.heated_kind {
            s.heated = s.heated.saturating_add(r.heated);
            if r.heated > 0 {
                s.heated_kind = r.heated_kind;
            }
        }
        s.fuel = s.fuel.saturating_add(r.fuel);
        s.waste = s.waste.saturating_add(r.waste);
        s.damage = s.damage.max(r.damage);
        s.rate_limit = s.rate_limit.max(r.rate_limit);
        s.burn_remaining += r.burn_remaining;
        s.partial_waste += r.partial_waste;
        s.active |= r.active;
        s.force_disable |= r.force_disable;
    }
    let mut out = Compound::new();
    if let Some(s) = sum {
        write_reactor(&mut out, &s);
    }
    out
}

pub(super) fn inherit(heir: &mut Compound, from: &Compound) {
    let merged = merge(&[heir.clone(), from.clone()]);
    if has_contents(&merged) {
        write_reactor(heir, &read_reactor(&merged));
    }
}

/// Drop the shared state (a member that is not the master holds none).
pub(super) fn clear(nbt: &mut Compound) {
    for name in [
        HEAT, HEAT_CAPACITY, AMBIENT, COOLANT_KIND, HEATED_KIND, DAMAGE, RATE_LIMIT, BURN_REMAINING, PARTIAL_WASTE,
        ACTIVE, FORCE_DISABLE, LAST_BURN, LAST_BOIL, MD_TICKS, MD_MAGNITUDE, MD_HAPPENED, L_SHELL, L_ASSEMBLIES,
        L_SURFACE,
    ] {
        let k = key(nbt, name);
        nbt.remove(&k);
    }
    for name in [COOLANT, FUEL, HEATED, WASTE, L_VOLUME] {
        write_long(nbt, name, 0);
    }
}

/// A newly formed master: a meltdown left in its NBT from an earlier structure does not go on.
pub(super) fn formed(nbt: &mut Compound) {
    for name in [MD_TICKS, MD_MAGNITUDE, MD_HAPPENED] {
        let k = key(nbt, name);
        nbt.remove(&k);
    }
}

/// A logic adapter was broken: it emits no more.
pub(super) fn forget(pos: Pos) {
    EMITTING.lock().unwrap_or_else(|e| e.into_inner()).remove(&pos);
}

/// `FissionReactorValidator.postcheck`, reading the interior's blocks through `host`.
pub(super) fn layout(host: &dyn Host, s: &Structure) -> Result<Layout, &'static str> {
    f::layout(s, &|p| host.block(p))
}

/// `merge`, plus the layout `form` found, for `validated` to read.
pub(super) fn merge_with_layout(parts: &[Compound], l: &Layout) -> Compound {
    let mut out = merge(parts);
    write_layout(&mut out, l);
    out
}

/// The master's re-validation: the layout again (assemblies may have changed).
pub(super) fn revalidated(host: &mut dyn ServerHost, nbt: &mut Compound, s: &Structure) {
    if let Ok(l) = layout(&*host, s) {
        write_layout(nbt, &l);
    }
}

/// After (re-)validation: the heat follows the new heat capacity, the contents fit the new tanks.
pub(super) fn validated(nbt: &mut Compound, _s: &Structure) {
    let mut r = read_reactor(nbt);
    r.clamp_to(&read_layout(nbt));
    write_reactor(nbt, &r);
}

fn logic(nbt: &Compound) -> Logic {
    Logic::from_index(read_int(nbt, LOGIC))
}

/// A member's screen data: the master's reactor and the member's own modes.
fn data_for(master: &Compound, port: Option<PortMode>, adapter: Option<(Logic, bool)>, formed: bool) -> [i32; f::DATA_LEN] {
    let (logic, logic_status) = adapter.unwrap_or_default();
    f::menu_data(&read_reactor(master), &read_layout(master), &f::Menu {
        burn_rate: read_f64(master, LAST_BURN).unwrap_or(0.0),
        boil_rate: read_long(master, LAST_BOIL),
        port: port.unwrap_or_default(),
        logic,
        logic_status,
        formed,
    })
}

/// The screen data of the member at `pos` (its own nbt `own`) of a reactor whose master holds `master`.
pub(super) fn member_menu(host: &dyn Host, pos: Pos, own_id: &str, own: &Compound, master: &Compound) -> [i32; f::DATA_LEN] {
    let port = (own_id == f::PORT).then(|| PortMode::from_state(host.block_property(pos, "mode").as_deref()));
    let adapter = (own_id == f::LOGIC_ADAPTER).then(|| {
        let l = logic(own);
        let status = if l == Logic::Activation { read_int(own, LAST_POWERED) != 0 } else { emits(host, pos) };
        (l, status)
    });
    data_for(master, port, adapter, true)
}

fn emits(host: &dyn Host, pos: Pos) -> bool {
    host.block_property(pos, "active").as_deref() == Some("true")
}

/// A random block inside the master's bounds.
fn random_in(lo: Pos, hi: Pos) -> Pos {
    std::array::from_fn(|a| lo[a] + (machine::random() * (hi[a] - lo[a] + 1) as f64).floor() as i32)
}

/// One tick of a running meltdown (`Meltdown.update`). Whether it is still running.
fn meltdown_tick(host: &mut dyn ServerHost, nbt: &mut Compound, r: &mut Reactor, center: Pos) -> bool {
    let existed = read_int(nbt, MD_TICKS);
    let magnitude = read_f64(nbt, MD_MAGNITUDE).unwrap_or(0.0);
    if machine::random() * MELTDOWN_TRY_ONE_IN < 1.0 && machine::random() < magnitude * f::EXPLOSION_CHANCE {
        if let (Some(lo), Some(hi)) = (read_pos(nbt, MIN), read_pos(nbt, MAX)) {
            let at = random_in(lo, hi);
            if read_int(nbt, MD_HAPPENED) == 0 {
                // `BlockMekanism.onBlockExploded` -> `meltdownHappened`: radiation into the world.
                let radiation = r.meltdown_happened(true);
                radiations::radiate(host, center, radiation);
                write_int(nbt, MD_HAPPENED, 1);
            }
            let mut tnt = Compound::new();
            tnt.insert(key(&tnt, "fuse"), Tag::Short(0));
            tnt.insert(key(&tnt, "explosion_power"), Tag::Float(f::MELTDOWN_RADIUS.to_bits()));
            let dimension = host.dimension().to_owned();
            let _ = host.summon(&dimension, "minecraft:tnt", [at[0] as f64 + 0.5, at[1] as f64 + 0.5, at[2] as f64 + 0.5], tnt);
        }
    }
    if existed >= MELTDOWN_TICKS {
        for name in [MD_TICKS, MD_MAGNITUDE, MD_HAPPENED] {
            let k = key(nbt, name);
            nbt.remove(&k);
        }
        return false;
    }
    write_int(nbt, MD_TICKS, existed + 1);
    true
}

/// The master's tick (`FissionReactorMultiblockData.tick`): a running meltdown, burning, coolant,
/// environment, damage; radiation from overflowing waste and in the hot zone; then its own screen data.
pub(super) fn master_tick(host: &mut dyn ServerHost, pos: Pos, nbt: &mut Compound, data: &mut Vec<i32>) {
    let amb = generator::ambient_temp(generator::climate(host.biome(pos).as_deref()).0 as f64);
    let mut r = read_reactor(nbt);
    r.ambient = amb;
    let l = read_layout(nbt);
    let (lo, hi) = (read_pos(nbt, MIN).unwrap_or(pos), read_pos(nbt, MAX).unwrap_or(pos));
    let center: Pos = std::array::from_fn(|a| (lo[a] + hi[a]) / 2);
    let melting = read_int(nbt, MD_TICKS) > 0 && meltdown_tick(host, nbt, &mut r, center);
    let tick = f::tick(&mut r, &l, machine::random());
    if tick.radiation > 0.0 {
        radiations::radiate(host, center, tick.radiation);
    }
    // `radiateEntities`: once a second on average while burning, the hot zone doses the players in it.
    if tick.burn_rate > 0.0 && machine::random() * 20.0 < 1.0 {
        let dose = r.hot_zone_dose(tick.burn_rate);
        if dose > crate::radiation::BASELINE {
            let min = lo.map(|v| v as f64);
            let max = hi.map(|v| v as f64 + 1.0);
            radiations::irradiate_players_in(host, min, max, dose);
        }
    }
    if let Some(m) = tick.meltdown.filter(|_| !melting) {
        write_int(nbt, MD_TICKS, 1);
        write_f64(nbt, MD_MAGNITUDE, m.heat);
        write_int(nbt, MD_HAPPENED, 0);
    }
    write_reactor(nbt, &r);
    write_f64(nbt, LAST_BURN, tick.burn_rate);
    write_long(nbt, LAST_BOIL, tick.boil_rate);
    let want = data_for(nbt, None, None, true).to_vec();
    if *data != want {
        *data = want;
    }
}

/// A port's or logic adapter's tick: trade with the master. (The master is the lowest corner, a casing.)
pub(super) fn member_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, master: Pos) {
    if master == event.pos {
        return;
    }
    let id: &str = &event.entity.id;
    let (is_port, is_adapter) = (id == f::PORT, id == f::LOGIC_ADAPTER);
    if !is_port && !is_adapter {
        return;
    }
    let Some(m) = host.mod_block_entity(master) else { return };
    let mut r = read_reactor(&m.nbt);
    let l = read_layout(&m.nbt);
    let r0 = r;
    let pos = event.pos;
    if is_port {
        let mode = PortMode::from_state(host.block_property(pos, "mode").as_deref());
        let mut tanks = read_fluids(&event.entity.nbt, 3);
        if mode == PortMode::Input {
            let coolant = &mut tanks[TANK_COOLANT];
            if let Some(kind) = coolant.kind.as_deref().and_then(Coolant::of) {
                coolant.amount -= r.insert_coolant(&l, kind, coolant.amount);
            }
            let fuel = &mut tanks[TANK_FUEL];
            if fuel.kind.as_deref() == Some(f::FUEL) {
                fuel.amount -= r.insert_fuel(&l, fuel.amount);
            }
        } else {
            // Waste or heated coolant out: straight from the reactor into the blocks beside the port.
            let (fluid, stored) = match mode {
                PortMode::OutputWaste => (f::WASTE, r.waste),
                _ => (r.heated_kind.heated_id(), r.heated),
            };
            if stored > 0 {
                let offer = stored.min(i32::MAX as i64) as i32;
                let mut left = offer;
                for dir in 0..6 {
                    if left <= 0 {
                        break;
                    }
                    let refused = host.fluid_insert(offset(pos, dir), Direction::ALL[cube::opposite(dir)], fluid, left);
                    left = refused.clamp(0, left);
                }
                let moved = (offer - left) as i64;
                if mode == PortMode::OutputWaste {
                    r.extract_waste(moved);
                } else {
                    r.extract_heated(moved);
                }
            }
        }
        tanks[2] = Tank::default();
        write_fluids(&mut event.entity.nbt, &tanks);
    } else {
        let logic = logic(&event.entity.nbt);
        let mut emit = false;
        if logic == Logic::Activation {
            let dimension = host.dimension().to_owned();
            let powered = host.neighbor_signal(&dimension, pos) > 0;
            if powered != (read_int(&event.entity.nbt, LAST_POWERED) != 0) {
                r.set_active(powered);
                write_int(&mut event.entity.nbt, LAST_POWERED, powered as i32);
            }
        } else {
            emit = f::adapter_outputs(logic, &r, &l);
        }
        set_emitting(host, pos, emit);
    }
    if r != r0 {
        host.change_mod_block_entity(master, &mut |m| write_reactor(&mut m.nbt, &r));
    }
}

/// The logic adapter's redstone output: its block state `active`, and its neighbours told.
pub(super) fn set_emitting(host: &mut dyn ServerHost, pos: Pos, on: bool) {
    let want = if on { "true" } else { "false" };
    {
        let mut set = EMITTING.lock().unwrap_or_else(|e| e.into_inner());
        if on { set.insert(pos); } else { set.remove(&pos); }
    }
    if host.block(pos) != f::LOGIC_ADAPTER || host.block_property(pos, "active").as_deref() == Some(want) {
        return;
    }
    host.set_block_property_at(pos, "active", want);
    let dimension = host.dimension().to_owned();
    host.update_signal_neighbors(&dimension, pos);
}

/// Logic adapters that emit now (as `qios::EMITTING`: `block_signal` sees only a state, and
/// other blocks have an `active` property too).
static EMITTING: Mutex<BTreeSet<Pos>> = Mutex::new(BTreeSet::new());

/// An emitting logic adapter gives a weak signal of 15 on every side (`getRedstoneLevel`;
/// upstream only toward the outside of the reactor).
pub fn emitting(level: &dyn mod_api::LevelHost, pos: Pos, state: mod_api::BlockState) -> bool {
    level.state_with_property(state, "active", "true") == Some(state)
        && EMITTING.lock().unwrap_or_else(|e| e.into_inner()).contains(&pos)
}

/// The port's tanks: coolant and fuel in, the output tank (empty) for pipes to connect.
pub(super) fn fluids(block: &str) -> Option<ModFluidTanks> {
    (block == f::PORT).then(|| {
        compat::fluid_tanks(vec![BUFFER, BUFFER, BUFFER], std::array::from_fn(|_| vec![0, 1, 2]), vec![0, 1], vec![2])
    })
}

/// Tank 0 takes water or sodium, tank 1 fissile fuel, tank 2 nothing.
pub(super) fn accepts(block: &str, tank: usize, fluid: &str) -> bool {
    block != f::PORT
        || match tank {
            TANK_COOLANT => Coolant::of(fluid).is_some(),
            TANK_FUEL => fluid == f::FUEL,
            _ => false,
        }
}

/// The reactor screens: taller than the tank screen, for the stats and the buttons.
pub(super) fn screen() -> NativeScreen {
    NativeScreen {
        width: 176.0,
        height: 238.0,
        slots: vec![None],
        inventory_y: 156.0,
        inventory_x: 8.0,
        own_labels: true,
        own_background: false,
        ..Default::default()
    }
}

fn draw_button(host: &dyn ClientHost, event: &mut ScreenDrawEvent, rect: [f32; 4], label: &str, argb: u32) {
    let [x, y] = event.origin;
    let [bx, by, bw, bh] = rect;
    host.fill(event.batch, [x + bx, y + by, bw, bh], 0xFF262A2F);
    host.fill(event.batch, [x + bx + 1.0, y + by + 1.0, bw - 2.0, bh - 2.0], argb);
    host.text(event.batch, label, [x + bx + 3.0, y + by + 3.0], 0xFFFFFF, true);
}

pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent) {
    let [x, y] = event.origin;
    let data = event.data;
    let title = host.screen_title().unwrap_or_else(|| "Fission Reactor".to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    host.text(event.batch, "Inventory", [x + 8.0, y + 146.0], 0x404040, false);
    let int = |at: usize| data.get(at).copied().unwrap_or(0);
    if int(f::DATA_FORMED) == 0 {
        host.text(event.batch, "Not part of a formed structure", [x + 8.0, y + 24.0], 0xAA3333, false);
        return;
    }
    for (i, line) in f::lines(data).iter().enumerate() {
        host.text(event.batch, line, [x + 8.0, y + 17.0 + 10.0 * i as f32], 0x333333, false);
    }
    let active = int(f::DATA_ACTIVE) != 0;
    draw_button(host, event, f::ACTIVATE_RECT, "Activate", if active { 0xFF555555 } else { 0xFF3E8E41 });
    draw_button(host, event, f::SCRAM_RECT, "SCRAM", if active { 0xFFAF4141 } else { 0xFF555555 });
    for (rect, label) in f::RATE_RECTS.iter().zip(f::RATE_LABELS) {
        draw_button(host, event, *rect, label, 0xFF3E7BB6);
    }
    if event.block == f::PORT {
        let mode = PortMode::from_index(int(f::DATA_PORT_MODE));
        draw_button(host, event, f::MODE_RECT, &format!("Port: {}", mode.name()), 0xFF3E7BB6);
    } else if event.block == f::LOGIC_ADAPTER {
        let logic = Logic::from_index(int(f::DATA_LOGIC));
        let on = int(f::DATA_LOGIC_STATUS) != 0;
        let status = match (logic, on) {
            (Logic::Activation, true) => "  (powered)",
            (Logic::Activation, false) | (Logic::Disabled, _) => "",
            (_, true) => "  (outputting)",
            (_, false) => "  (idle)",
        };
        draw_button(host, event, f::MODE_RECT, &format!("Logic: {}{status}", logic.name()), if on { 0xFFAF4141 } else { 0xFF3E7BB6 });
    }
}

pub(super) fn button_at(block: &str, at: [f32; 2]) -> Option<i32> {
    let inside = |r| machine::inside(r, at);
    if inside(f::ACTIVATE_RECT) {
        return Some(f::BUTTON_ACTIVATE);
    }
    if inside(f::SCRAM_RECT) {
        return Some(f::BUTTON_SCRAM);
    }
    if let Some(i) = f::RATE_RECTS.iter().position(|&r| inside(r)) {
        return Some(f::BUTTON_RATE[i].0);
    }
    if inside(f::MODE_RECT) {
        return match block {
            f::PORT => Some(f::BUTTON_PORT_MODE),
            f::LOGIC_ADAPTER => Some(f::BUTTON_LOGIC_MODE),
            _ => None,
        };
    }
    None
}

/// The screens' buttons: Activate, SCRAM and the burn rate steps change the reactor in the master
/// (or in the clicked block's own `nbt` when it is the master); the port's mode button cycles its
/// block state `mode` (upstream: sneak right click), the adapter's its logic mode.
pub(super) fn button(host: &mut dyn ServerHost, pos: Pos, nbt: &mut Compound, data: &mut Vec<i32>, id: i32) {
    let block = host.block(pos);
    if id == f::BUTTON_PORT_MODE && block == f::PORT {
        let next = PortMode::from_state(host.block_property(pos, "mode").as_deref()).next();
        host.set_block_property_at(pos, "mode", next.state());
        if let Some(slot) = data.get_mut(f::DATA_PORT_MODE) {
            *slot = next.index();
        }
        return;
    }
    if id == f::BUTTON_LOGIC_MODE && block == f::LOGIC_ADAPTER {
        let next = logic(nbt).next();
        write_int(nbt, LOGIC, next.index());
        // A new Activation mode reacts to the next change of the signal, not to the one standing now.
        let dimension = host.dimension().to_owned();
        let powered = host.neighbor_signal(&dimension, pos) > 0;
        write_int(nbt, LAST_POWERED, powered as i32);
        if let Some(slot) = data.get_mut(f::DATA_LOGIC) {
            *slot = next.index();
        }
        return;
    }
    let step = f::BUTTON_RATE.iter().find(|(b, _)| *b == id).map(|(_, s)| *s);
    if id != f::BUTTON_ACTIVATE && id != f::BUTTON_SCRAM && step.is_none() {
        return;
    }
    let Some(master) = read_pos(nbt, MASTER) else { return };
    let change = |m: &mut Compound| {
        let mut r = read_reactor(m);
        let l = read_layout(m);
        match step {
            Some(s) => f::step_rate(&mut r, &l, s),
            None => r.set_active(id == f::BUTTON_ACTIVATE),
        }
        write_reactor(m, &r);
        (r.active, r.rate_limit)
    };
    let done = if master == pos {
        Some(change(nbt))
    } else {
        let mut done = None;
        host.change_mod_block_entity(master, &mut |m| done = Some(change(&mut m.nbt)));
        done
    };
    if let Some((active, rate)) = done {
        if let Some(slot) = data.get_mut(f::DATA_ACTIVE) {
            *slot = active as i32;
        }
        if let Some(slot) = data.get_mut(f::DATA_RATE_LIMIT) {
            *slot = (rate * 1_000.0).round() as i32;
        }
    }
}
