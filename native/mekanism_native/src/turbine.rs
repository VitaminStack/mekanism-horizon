//! Industrial Turbine (M09): Turbine Casing, Turbine Valve, Turbine Vent,
//! Turbine Rotor, Rotational Complex, Pressure Disperser, Electromagnetic Coil
//! and Saturating Condenser. Host-free simulation logic only, so its tests run
//! in `logic/energy`; nothing here is wired to Horizon yet (the host glue comes
//! after the Horizon pin move, see `docs/sessions/w3-turbine-fission-logic.md`).
//!
//! Ported from Mekanism 26.3 (paths below `src/generators/java/mekanism/generators/common/`
//! unless they start with `src/`):
//! - `content/turbine/TurbineValidator.java`: bounds 5x3x5 to 17x18x17, casing
//!   types, inner blocks, `postcheck` (odd footprint, complex, rotors, disperser
//!   plane, coils, condensers, vents, lower volume);
//! - `content/turbine/TurbineMultiblockData.java`: `tick` (steam flow, energy,
//!   condensed water, dumping), flow rate, energy multiplier, capacities;
//! - `config/GeneratorsConfig.java` turbine section: the default config values;
//! - `tile/turbine/TileEntityTurbineRotor.java`: at most two blades per rotor.
//!
//! The cuboid itself is checked by `multiblock::validate` (edges frame, faces
//! frame/valve/other, inside air or inner blocks); `layout` is the postcheck.

use std::collections::{BTreeSet, HashSet, VecDeque};

use crate::multiblock::{Cell, Def, Pos, Rules, Structure, Type, MAX_SIZE};

pub const CASING: &str = "mekanismgenerators:turbine_casing";
pub const VALVE: &str = "mekanismgenerators:turbine_valve";
pub const VENT: &str = "mekanismgenerators:turbine_vent";
pub const ROTOR: &str = "mekanismgenerators:turbine_rotor";
pub const COMPLEX: &str = "mekanismgenerators:rotational_complex";
pub const COIL: &str = "mekanismgenerators:electromagnetic_coil";
pub const CONDENSER: &str = "mekanismgenerators:saturating_condenser";
pub const DISPERSER: &str = "mekanism:pressure_disperser";
/// Structural blocks that may sit on a face (`IStructuralMultiblock.canInterface`):
/// structural glass refuses only reactors
/// (`src/main/java/mekanism/common/tile/multiblock/TileEntityStructuralGlass.java:29`),
/// reactor glass accepts all (`tile/TileEntityReactorGlass.java:16`).
pub const GLASS: [&str; 2] = ["mekanism:structural_glass", "mekanismgenerators:reactor_glass"];

/// The rules `multiblock::validate` checks. Its `min` is one number for all
/// axes, so the 5-block footprint and the odd/17 limit are checked in `layout`.
pub const RULES: Rules =
    Rules { min: 3, max: MAX_SIZE, footprint: None, open_top: false, one_controller: false, interior_blocks: true };
/// `TurbineValidator.java:40`: `new VoxelCuboid(5, 3, 5)` is the smallest turbine.
pub const MIN_BASE: i32 = 5;
/// `TurbineValidator.java:36`: `MAX_SIZE` made odd (17).
pub const MAX_BASE: i32 = if MAX_SIZE % 2 == 0 { MAX_SIZE - 1 } else { MAX_SIZE };
/// `TurbineValidator.java:37`.
pub const MAX_BLADES: f64 = 28.0;
/// `TileEntityTurbineRotor.java:88,92`: a rotor holds at most two blades.
pub const BLADES_PER_ROTOR: u32 = 2;

/// `GeneratorsConfig.java:141` `bladesPerCoil`.
pub const BLADES_PER_COIL: u32 = 4;
/// `GeneratorsConfig.java:143` `ventChemicalFlow`: 32 B/t per vent.
pub const VENT_FLOW: f64 = 32_000.0;
/// `GeneratorsConfig.java:145` `disperserChemicalFlow`: mB/t per disperser and block of lower volume.
pub const DISPERSER_FLOW: f64 = 1_280.0;
/// `GeneratorsConfig.java:147` `condenserRate`: 64 B/t of water per condenser.
pub const CONDENSER_RATE: i64 = 64_000;
/// `GeneratorsConfig.java:149` `energyCapacityPerVolume` (FE per block of volume, `docs/ENERGY-UNITS.md`).
pub const ENERGY_PER_VOLUME: i64 = 100;
/// `GeneratorsConfig.java:153` `chemicalPerTank`: 64 B of steam per block of lower volume.
pub const STEAM_PER_VOLUME: i64 = 64_000;
/// `GeneratorsConfig.java:155` `energyPerSteam`.
pub const ENERGY_PER_STEAM: f64 = 5.0;
/// `GeneratorsConfig.java:157` `steamDivisor`.
pub const STEAM_DIVISOR: f64 = 100.0;
/// `src/main/java/mekanism/common/config/GeneralConfig.java:174` `dumpExcessKeepRatio`.
pub const DUMP_EXCESS_KEEP_RATIO: f64 = 0.85;
/// `net.minecraft.util.Mth.EPSILON` (1.0E-5F), used by `TurbineMultiblockData.java:146,153`.
const MTH_EPSILON: f64 = 1.0e-5_f32 as f64;

pub const STEAM: &str = "mekanism:chemical/steam";
pub const WATER: &str = crate::chemicals::WATER;

/// Classify a block for `multiblock::validate` (`TurbineValidator.getCasingType`
/// and `validateInner`). Vents (`CasingType.OTHER`) and glass are face-only like
/// valves, so they map to `Cell::Valve`; `layout` tells them apart by id.
/// The members with a block entity, for `multiblocks.rs` (`find`, `is_member`). The shape is
/// read by `classify` (glass is face-only here, which `Def::classify` cannot say).
pub const DEF: Def = Def {
    ty: Type::Turbine,
    rules: RULES,
    frames: &[CASING],
    plain: &[],
    valves: &[VALVE, VENT],
    controllers: &[],
    interior: &[ROTOR, COMPLEX, DISPERSER, COIL, CONDENSER],
};

pub fn classify(block: &str) -> Cell {
    match block {
        CASING => Cell::Frame,
        VALVE | VENT => Cell::Valve,
        b if GLASS.contains(&b) => Cell::Valve,
        ROTOR | COMPLEX | DISPERSER | COIL | CONDENSER => Cell::Interior,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" => Cell::Air,
        _ => Cell::Foreign,
    }
}

/// Whether `block` carries the structure's link (has a block entity upstream).
pub fn is_member(block: &str) -> bool {
    matches!(block, CASING | VALVE | VENT)
}

/// What the postcheck finds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// X size (`length()`).
    pub length: i32,
    /// Z size (`width()`).
    pub width: i32,
    /// The whole bounding box (`MultiblockData.setVolume`).
    pub volume: i64,
    /// `length * width * rotor count` (`TurbineValidator.java:200`).
    pub lower_volume: i64,
    pub blades: u32,
    /// Coils connected to the block above the complex (`TurbineValidator.java:179`).
    pub coils: u32,
    pub condensers: u32,
    pub complex: Pos,
    /// Vents (fluid output), sorted.
    pub vents: Vec<Pos>,
    /// Turbine Valves (steam input, energy output), sorted.
    pub valves: Vec<Pos>,
}

impl Layout {
    /// `getDispersers` (`TurbineMultiblockData.java:245`).
    pub fn dispersers(&self) -> i64 {
        (self.length as i64 - 2) * (self.width as i64 - 2) - 1
    }

    /// `getSteamCapacity` (`TurbineMultiblockData.java:249`).
    pub fn steam_capacity(&self) -> i64 {
        self.lower_volume * STEAM_PER_VOLUME
    }

    /// `setVolume` (`TurbineMultiblockData.java:260`).
    pub fn energy_capacity(&self) -> i64 {
        self.volume * ENERGY_PER_VOLUME
    }

    /// The vent tank's capacity when formed (`TurbineMultiblockData.java:106`), and
    /// `getMaxWaterOutput` (`:286`): the same value.
    pub fn max_water_output(&self) -> i64 {
        self.condensers as i64 * CONDENSER_RATE
    }

    /// `getMaxFlowRateDouble` (`TurbineMultiblockData.java:206-209`).
    pub fn max_flow_rate(&self) -> f64 {
        let rate = self.lower_volume as f64 * (self.dispersers() as f64 * DISPERSER_FLOW);
        rate.min(self.vents.len() as f64 * VENT_FLOW)
    }

    /// `getEnergyMultiplier` (`TurbineMultiblockData.java:211-215`): FE per mB of steam.
    pub fn energy_multiplier(&self) -> f64 {
        let base = (ENERGY_PER_STEAM / MAX_BLADES) * self.blades.min(self.coils * BLADES_PER_COIL) as f64;
        base / STEAM_DIVISOR
    }

    /// `getMaxFlowRate` (`TurbineMultiblockData.java:280`).
    pub fn max_flow(&self) -> i32 {
        self.max_flow_rate() as i32
    }

    /// `getMaxProduction` (`TurbineMultiblockData.java:275`): FE per tick.
    pub fn max_production(&self) -> i32 {
        (self.energy_multiplier() * self.max_flow_rate()) as i32
    }

    /// `getProductionRate` (`TurbineMultiblockData.java:270`) for a tick's flow.
    pub fn production(&self, flow: i32) -> i32 {
        (self.energy_multiplier() * flow as f64) as i32
    }
}

const NEIGHBORS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// `FormationProtocol.explore`: how many positions `ok` accepts that connect to `start`.
fn explore(start: Pos, ok: &dyn Fn(Pos) -> bool) -> u32 {
    if !ok(start) {
        return 0;
    }
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        for d in NEIGHBORS {
            let n = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            if !seen.contains(&n) && ok(n) {
                seen.insert(n);
                queue.push_back(n);
            }
        }
    }
    seen.len() as u32
}

/// `TurbineValidator.postcheck` (`TurbineValidator.java:66-203`) plus the
/// bounds of its constructor (`:40`), on a cuboid `multiblock::validate`
/// accepted with `RULES` and `classify`. `block_at` gives block ids, `blades_at`
/// the blades a rotor holds (its block entity state; clamped to 2).
pub fn layout(s: &Structure, block_at: &dyn Fn(Pos) -> String, blades_at: &dyn Fn(Pos) -> u32) -> Result<Layout, &'static str> {
    let [length, _height, width] = s.size();
    if length < MIN_BASE || width < MIN_BASE {
        return Err("too small");
    }
    if length > MAX_BASE || width > MAX_BASE {
        return Err("too large");
    }
    // :67 even length or width.
    if length % 2 != 1 || width % 2 != 1 {
        return Err("turbine must have odd length and width");
    }
    let center_x = s.min[0] + (length - 1) / 2;
    let center_z = s.min[2] + (width - 1) / 2;

    // :80-100 scan the inside.
    let mut complex: Option<Pos> = None;
    let mut rotors: BTreeSet<Pos> = BTreeSet::new();
    let mut dispersers: BTreeSet<Pos> = BTreeSet::new();
    let mut coils = 0usize;
    let mut condensers: Vec<Pos> = Vec::new();
    for &p in &s.interior {
        match block_at(p).as_str() {
            COMPLEX => {
                if complex.is_some() || p[0] != center_x || p[2] != center_z {
                    return Err("rotational complex in a bad place");
                }
                complex = Some(p);
            }
            ROTOR => {
                if p[0] != center_x || p[2] != center_z {
                    return Err("rotor in a bad place");
                }
                rotors.insert(p);
            }
            DISPERSER => {
                dispersers.insert(p);
            }
            COIL => coils += 1,
            CONDENSER => condensers.push(p),
            _ => {}
        }
    }
    let Some(complex) = complex else { return Err("missing rotational complex") };

    // :107-111 the blades need room: integer division as upstream.
    let rotor_span = complex[1] - s.min[1] + 1;
    let inner_radius = (length.min(width) - 3) / 2;
    if inner_radius < rotor_span / 4 {
        return Err("turbine too narrow for its rotors");
    }
    if coils == 0 {
        return Err("missing electromagnetic coils");
    }
    if dispersers.is_empty() {
        return Err("missing pressure dispersers");
    }

    // :124-142 a full plane of dispersers around the complex, and no others.
    let (rx, rz) = ((length - 3) / 2, (width - 3) / 2);
    for x in complex[0] - rx..=complex[0] + rx {
        for z in complex[2] - rz..=complex[2] + rz {
            if x != center_x || z != center_z {
                if !dispersers.remove(&[x, complex[1], z]) {
                    return Err("missing pressure disperser");
                }
            }
        }
    }
    if !dispersers.is_empty() {
        return Err("pressure dispersers in a bad place");
    }

    // :145-149 condensers above the complex only.
    if condensers.iter().any(|c| c[1] <= complex[1]) {
        return Err("saturating condenser below the complex");
    }

    // :152-173 a contiguous column of rotors from the complex down to the floor.
    let mut turbine_height = 0i64;
    let mut blades = 0u32;
    for y in (s.min[1] + 1..complex[1]).rev() {
        let p = [center_x, y, center_z];
        if !rotors.remove(&p) {
            return Err("rotors not contiguous");
        }
        turbine_height += 1;
        blades += blades_at(p).min(BLADES_PER_ROTOR);
    }
    if !rotors.is_empty() {
        return Err("rotors in a bad place");
    }
    if blades == 0 {
        return Err("no turbine blades");
    }

    // :179-184 every coil connected to the block above the complex.
    let connected = explore([complex[0], complex[1] + 1, complex[2]], &|p| block_at(p) == COIL);
    if coils as u32 > connected {
        return Err("electromagnetic coils not connected");
    }

    // :186-198 vents at or above the complex, at least one.
    let mut vents = Vec::new();
    let mut valves = Vec::new();
    for &p in &s.valves {
        match block_at(p).as_str() {
            VENT => {
                if p[1] < complex[1] {
                    return Err("turbine vent below the complex");
                }
                vents.push(p);
            }
            VALVE => valves.push(p),
            _ => {}
        }
    }
    if vents.is_empty() {
        return Err("missing turbine vents");
    }

    Ok(Layout {
        length,
        width,
        volume: s.volume(),
        lower_volume: length as i64 * width as i64 * turbine_height,
        blades,
        coils: connected,
        condensers: condensers.len() as u32,
        complex,
        vents,
        valves,
    })
}

/// `TileEntityChemicalTank.GasMode`, in upstream order (the dump button cycles it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DumpMode {
    #[default]
    Idle,
    DumpingExcess,
    Dumping,
}

impl DumpMode {
    pub fn next(self) -> DumpMode {
        match self {
            DumpMode::Idle => DumpMode::DumpingExcess,
            DumpMode::DumpingExcess => DumpMode::Dumping,
            DumpMode::Dumping => DumpMode::Idle,
        }
    }
}

/// The turbine's shared state (what the master keeps).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turbine {
    /// Steam (mB).
    pub steam: i64,
    /// Condensed water in the vent tank (mB).
    pub water: i64,
    /// FE (Mekanism 26.3 counts FE natively, `docs/ENERGY-UNITS.md`).
    pub energy: i64,
    pub dump: DumpMode,
    /// Steam put in since the last tick (`SteamInput` journal).
    pub steam_input: i64,
    /// `lastSteamInput`, what the last tick read from the journal.
    pub last_steam_input: i64,
}

impl Turbine {
    /// A valve inserting steam (`TurbineChemicalTank.insert`): fills up to the
    /// capacity and counts the input for the dumping amount. Returns what fit.
    pub fn insert_steam(&mut self, l: &Layout, amount: i64) -> i64 {
        let fit = amount.clamp(0, (l.steam_capacity() - self.steam).max(0));
        self.steam += fit;
        self.steam_input += fit;
        fit
    }

    /// A vent or pipe taking condensed water out. Returns what was taken.
    pub fn extract_water(&mut self, amount: i64) -> i64 {
        let taken = amount.clamp(0, self.water);
        self.water -= taken;
        taken
    }

    /// A valve giving energy out. Returns what was taken.
    pub fn extract_energy(&mut self, amount: i64) -> i64 {
        let taken = amount.clamp(0, self.energy);
        self.energy -= taken;
        taken
    }

    /// A new layout (re-formed, merged cache): clamp the contents to the new capacities.
    pub fn clamp_to(&mut self, l: &Layout) {
        self.steam = self.steam.clamp(0, l.steam_capacity());
        self.water = self.water.clamp(0, l.max_water_output());
        self.energy = self.energy.clamp(0, l.energy_capacity());
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tick {
    /// Steam that flowed through the blades (`clientFlow`, mB/t).
    pub flow: i32,
    /// `flowRate`: share of the maximum flow, the rotor's rotation (0..=1).
    pub flow_rate: f64,
    /// FE added.
    pub generated: i64,
    /// Water added to the vent tank (mB).
    pub water: i64,
    /// Steam dumped (mB).
    pub dumped: i64,
}

/// One `TurbineMultiblockData.tick` (`TurbineMultiblockData.java:135-195`)
/// without the emitting: after it the host gives the vent tank's water to
/// fluid handlers next to vents and the energy to handlers next to valves.
/// Emitting changes neither steam nor dumping, so its upstream position
/// between flow and dump (`:173-177`) is the same as after this call.
pub fn tick(t: &mut Turbine, l: &Layout) -> Tick {
    let mut out = Tick::default();
    // :138
    t.last_steam_input = std::mem::take(&mut t.steam_input);
    let stored = t.steam;
    let needed = (l.energy_capacity() - t.energy).max(0);
    let capacity = l.steam_capacity();
    if stored > 0 && needed > 0 && capacity > 0 {
        let multiplier = l.energy_multiplier();
        if multiplier >= MTH_EPSILON {
            // :147-152
            let proportion = stored as f64 / capacity as f64;
            let orig_rate = l.max_flow_rate();
            let energy_proportion = needed as f64 / multiplier;
            let available = (stored as f64).min(orig_rate);
            let rate = energy_proportion.min(available) * proportion;
            let generated = (multiplier * rate) as i32;
            if rate > MTH_EPSILON && generated > 0 {
                let flow = rate as i32;
                // :156-157 the energy and the steam must both move in full.
                if generated as i64 <= needed && flow as i64 <= stored {
                    out.flow = flow;
                    out.flow_rate = rate / orig_rate;
                    // :159-163 the water must fit, else nothing commits (the turbine
                    // stalls with a full vent tank, but still reports its flow).
                    let water = (flow as i64).min(l.max_water_output());
                    if water <= l.max_water_output() - t.water {
                        t.energy += generated as i64;
                        t.steam -= flow as i64;
                        t.water += water;
                        out.generated = generated as i64;
                        out.water = water;
                    }
                }
            }
        }
    }
    // :179-181 `ChemicalUtils.dump` with `getDumpingAmount` (:197-199).
    if t.dump != DumpMode::Idle && t.steam > 0 {
        let stored = t.steam;
        let amount = (t.last_steam_input * 2).clamp(stored / 50, stored);
        let to_dump = match t.dump {
            DumpMode::Dumping => amount,
            _ => {
                let target = (capacity as f64 * DUMP_EXCESS_KEEP_RATIO) as i64;
                if target < stored { (stored - target).min(amount) } else { 0 }
            }
        };
        if to_dump > 0 {
            t.steam = (stored - to_dump).max(0);
            out.dumped = stored - t.steam;
        }
    }
    out
}

/// `TileEntityTurbineRotor.addBlade(level, checkBelow)` on a column of contiguous rotors
/// (`blades[0]` is the lowest): a blade goes to the rotor below while it has room, else to
/// this one, else up the column. Whether one was added.
pub fn add_blade(blades: &mut [u32], at: usize, check_below: bool) -> bool {
    if at >= blades.len() {
        return false;
    }
    if check_below && at > 0 && blades[at - 1] < BLADES_PER_ROTOR {
        return add_blade(blades, at - 1, true);
    }
    if blades[at] < BLADES_PER_ROTOR {
        blades[at] += 1;
        return true;
    }
    at + 1 < blades.len() && add_blade(blades, at + 1, false)
}

/// `TileEntityTurbineRotor.removeBlade`: the rotor above gives first, then this one, then the one below.
pub fn remove_blade(blades: &mut [u32], at: usize) -> bool {
    if at >= blades.len() {
        return false;
    }
    if at + 1 < blades.len() && blades[at + 1] > 0 {
        return remove_blade(blades, at + 1);
    }
    if blades[at] > 0 {
        blades[at] -= 1;
        return true;
    }
    at > 0 && remove_blade(blades, at - 1)
}

/// What the turbine screens show (`GuiIndustrialTurbine`, `GuiTurbineStats`): three ints per long.
pub const DATA_STEAM: usize = 0;
pub const DATA_STEAM_CAPACITY: usize = 3;
pub const DATA_ENERGY: usize = 6;
pub const DATA_ENERGY_CAPACITY: usize = 9;
pub const DATA_FLOW: usize = 12;
pub const DATA_MAX_FLOW: usize = 15;
pub const DATA_PRODUCTION: usize = 18;
pub const DATA_MAX_PRODUCTION: usize = 21;
pub const DATA_STEAM_INPUT: usize = 24;
pub const DATA_BLADES: usize = 27;
pub const DATA_COILS: usize = 28;
pub const DATA_VENTS: usize = 29;
pub const DATA_DUMP: usize = 30;
pub const DATA_FORMED: usize = 31;
pub const DATA_LEN: usize = 32;

/// The dump mode button (`GuiGasMode` on the steam gauge upstream), in screen coordinates.
pub const DUMP_BUTTON: [f32; 4] = [8.0, 67.0, 160.0, 14.0];
pub const BUTTON_DUMP: i32 = 230;

impl DumpMode {
    pub fn index(self) -> i32 {
        match self {
            DumpMode::Idle => 0,
            DumpMode::DumpingExcess => 1,
            DumpMode::Dumping => 2,
        }
    }

    pub fn from_index(i: i32) -> DumpMode {
        match i {
            1 => DumpMode::DumpingExcess,
            2 => DumpMode::Dumping,
            _ => DumpMode::Idle,
        }
    }

    /// `GasMode` names, as upstream's tooltips (`TURBINE_DUMPING_*`).
    pub fn name(self) -> &'static str {
        match self {
            DumpMode::Idle => "Idle",
            DumpMode::DumpingExcess => "Dumping Excess Steam",
            DumpMode::Dumping => "Dumping Steam",
        }
    }
}

pub fn menu_data(t: &Turbine, l: &Layout, flow: i32, formed: bool) -> [i32; DATA_LEN] {
    use crate::dynamic_tank::encode_long as e;
    let mut d = [0; DATA_LEN];
    let longs = [
        (DATA_STEAM, t.steam),
        (DATA_STEAM_CAPACITY, l.steam_capacity()),
        (DATA_ENERGY, t.energy),
        (DATA_ENERGY_CAPACITY, l.energy_capacity()),
        (DATA_FLOW, flow as i64),
        (DATA_MAX_FLOW, l.max_flow() as i64),
        (DATA_PRODUCTION, l.production(flow) as i64),
        (DATA_MAX_PRODUCTION, l.max_production() as i64),
        (DATA_STEAM_INPUT, t.last_steam_input),
    ];
    for (at, v) in longs {
        d[at..at + 3].copy_from_slice(&e(v));
    }
    d[DATA_BLADES] = l.blades.min(0xFFFF) as i32;
    d[DATA_COILS] = l.coils.min(0xFFFF) as i32;
    d[DATA_VENTS] = l.vents.len().min(0xFFFF) as i32;
    d[DATA_DUMP] = t.dump.index();
    d[DATA_FORMED] = formed as i32;
    d
}

/// The screen's text lines (upstream's stats and gauges as text).
pub fn lines(data: &[i32]) -> Vec<String> {
    let l = |at| crate::dynamic_tank::read_long(data, at);
    let amount = crate::dynamic_tank::amount_text;
    let fe = |v: i64| format!("{} FE", crate::cube::si(v));
    let int = |at: usize| data.get(at).copied().unwrap_or(0).max(0);
    vec![
        format!("Steam: {} / {}", amount(l(DATA_STEAM)), amount(l(DATA_STEAM_CAPACITY))),
        format!("Energy: {} / {}", fe(l(DATA_ENERGY)), fe(l(DATA_ENERGY_CAPACITY))),
        format!("Flow: {} / {} mB/t  In: {}", l(DATA_FLOW), l(DATA_MAX_FLOW), l(DATA_STEAM_INPUT)),
        format!("Producing: {}/t  Max: {}/t", fe(l(DATA_PRODUCTION)), fe(l(DATA_MAX_PRODUCTION))),
        format!("Blades: {}  Coils: {}  Vents: {}", int(DATA_BLADES), int(DATA_COILS), int(DATA_VENTS)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::multiblock::{validate, Outcome};
    use std::collections::HashMap;

    /// A turbine world: `size` x `height` x `size` casing shell from the origin.
    struct World {
        blocks: HashMap<Pos, &'static str>,
        blades: HashMap<Pos, u32>,
    }

    impl World {
        fn shell(size: i32, height: i32) -> World {
            let mut blocks = HashMap::new();
            for x in 0..size {
                for y in 0..height {
                    for z in 0..size {
                        let wall = x == 0 || y == 0 || z == 0 || x == size - 1 || y == height - 1 || z == size - 1;
                        blocks.insert([x, y, z], if wall { CASING } else { "minecraft:air" });
                    }
                }
            }
            World { blocks, blades: HashMap::new() }
        }

        /// A standard turbine: rotors from y 1 to `complex_y - 1` with 2 blades each,
        /// the complex, the disperser plane, coils above the complex, a vent and a valve.
        fn turbine(size: i32, height: i32, complex_y: i32) -> World {
            let mut w = World::shell(size, height);
            let c = (size - 1) / 2;
            for y in 1..complex_y {
                w.blocks.insert([c, y, c], ROTOR);
                w.blades.insert([c, y, c], 2);
            }
            w.blocks.insert([c, complex_y, c], COMPLEX);
            for x in 1..size - 1 {
                for z in 1..size - 1 {
                    if x != c || z != c {
                        w.blocks.insert([x, complex_y, z], DISPERSER);
                    }
                }
            }
            w.blocks.insert([c, complex_y + 1, c], COIL);
            w.blocks.insert([0, complex_y + 1, c], VENT);
            w.blocks.insert([c, 1, 0], VALVE);
            w
        }

        fn block(&self, p: Pos) -> String {
            self.blocks.get(&p).copied().unwrap_or("minecraft:stone").to_string()
        }

        fn check(&self) -> Result<Layout, &'static str> {
            let s = match validate([0, 0, 0], &RULES, &mut |p| classify(&self.block(p))) {
                Outcome::Formed(s) => s,
                Outcome::Invalid(why) => return Err(why),
                Outcome::Unloaded => return Err("unloaded"),
            };
            layout(&s, &|p| self.block(p), &|p| self.blades.get(&p).copied().unwrap_or(0))
        }
    }

    #[test]
    fn smallest_turbine_forms() {
        let l = World::turbine(5, 5, 2).check().unwrap();
        assert_eq!((l.length, l.width, l.volume), (5, 5, 125));
        assert_eq!(l.lower_volume, 25); // 5 x 5 x 1 rotor
        assert_eq!((l.blades, l.coils, l.condensers), (2, 1, 0));
        assert_eq!(l.complex, [2, 2, 2]);
        assert_eq!(l.vents, vec![[0, 3, 2]]);
        assert_eq!(l.valves, vec![[2, 1, 0]]);
        assert_eq!(l.dispersers(), 8);
    }

    #[test]
    fn rejects_bad_shapes() {
        assert_eq!(World::turbine(6, 5, 2).check(), Err("turbine must have odd length and width"));
        assert_eq!(World::shell(3, 3).check(), Err("too small"));
        // 7 rotors need an inner radius of 2: a 5-wide turbine has 1.
        assert_eq!(World::turbine(5, 11, 8).check(), Err("turbine too narrow for its rotors"));
        assert!(World::turbine(7, 11, 8).check().is_ok());
    }

    #[test]
    fn rejects_bad_parts() {
        let mut w = World::turbine(5, 5, 2);
        w.blocks.insert([2, 2, 2], "minecraft:air");
        assert_eq!(w.check(), Err("missing rotational complex"));

        let mut w = World::turbine(5, 5, 2);
        w.blocks.insert([1, 2, 1], "minecraft:air");
        assert_eq!(w.check(), Err("missing pressure disperser"));

        let mut w = World::turbine(5, 5, 2);
        w.blocks.insert([1, 3, 1], DISPERSER);
        assert_eq!(w.check(), Err("pressure dispersers in a bad place"));

        let mut w = World::turbine(5, 5, 2);
        w.blocks.insert([1, 1, 1], CONDENSER);
        assert_eq!(w.check(), Err("saturating condenser below the complex"));

        let mut w = World::turbine(5, 5, 2);
        w.blocks.insert([1, 1, 1], ROTOR);
        assert_eq!(w.check(), Err("rotor in a bad place"));

        let mut w = World::turbine(5, 5, 2);
        w.blades.clear();
        assert_eq!(w.check(), Err("no turbine blades"));

        let mut w = World::turbine(5, 5, 2);
        w.blocks.insert([0, 1, 2], VENT);
        assert_eq!(w.check(), Err("turbine vent below the complex"));

        let mut w = World::turbine(5, 5, 2);
        w.blocks.insert([0, 3, 2], CASING);
        assert_eq!(w.check(), Err("missing turbine vents"));

        // A coil not connected to the one above the complex.
        let mut w = World::turbine(5, 5, 2);
        w.blocks.insert([1, 3, 1], COIL);
        assert_eq!(w.check(), Err("electromagnetic coils not connected"));

        // Vents and glass are face-only: on an edge the cuboid fails.
        let mut w = World::turbine(5, 5, 2);
        w.blocks.insert([0, 3, 0], VENT);
        assert_eq!(w.check(), Err("edge must be frame"));
    }

    #[test]
    fn rotors_must_reach_the_floor() {
        let mut w = World::turbine(7, 7, 4);
        w.blocks.insert([3, 2, 3], "minecraft:air");
        assert_eq!(w.check(), Err("rotors not contiguous"));
        let mut w = World::turbine(7, 8, 4);
        w.blocks.insert([3, 6, 3], ROTOR);
        assert_eq!(w.check(), Err("rotors in a bad place"));
    }

    #[test]
    fn blades_coils_and_multiplier() {
        let mut w = World::turbine(7, 9, 4);
        // 3 rotors, the middle one with 3 blades counts 2.
        w.blades.insert([3, 2, 3], 3);
        w.blocks.insert([3, 6, 3], COIL);
        w.blocks.insert([3, 5, 2], CONDENSER);
        let l = w.check().unwrap();
        assert_eq!((l.blades, l.coils, l.condensers), (6, 2, 1));
        assert_eq!(l.lower_volume, 7 * 7 * 3);
        assert_eq!(l.dispersers(), 24);
        // 6 blades, 2 coils allow 8: 5 / 28 * 6 / 100.
        assert!((l.energy_multiplier() - 5.0 / 28.0 * 6.0 / 100.0).abs() < 1e-12);
        // Flow: min(147 * 24 * 1280, 1 vent * 32000).
        assert_eq!(l.max_flow(), 32_000);
        assert_eq!(l.max_production(), (5.0 / 28.0 * 6.0 / 100.0 * 32_000.0) as i32);
        assert_eq!(l.steam_capacity(), 147 * 64_000);
        assert_eq!(l.energy_capacity(), 7 * 9 * 7 * 100);
        assert_eq!(l.max_water_output(), 64_000);
    }

    fn big() -> Layout {
        // A 17 x 18 x 17 turbine with 28 blades, 7 coils, 2 condensers and 32 vents.
        Layout {
            length: 17,
            width: 17,
            volume: 17 * 18 * 17,
            lower_volume: 17 * 17 * 14,
            blades: 28,
            coils: 7,
            condensers: 2,
            complex: [8, 15, 8],
            vents: vec![[0, 16, 0]; 32],
            valves: vec![],
        }
    }

    #[test]
    fn tick_turns_steam_into_energy_and_water() {
        let l = big();
        let mut t = Turbine::default();
        assert_eq!(t.insert_steam(&l, 2_000_000), 2_000_000);
        let out = tick(&mut t, &l);
        // Upstream arithmetic, step by step.
        let multiplier = 5.0 / 28.0 * 28.0 / 100.0;
        let proportion = 2_000_000.0 / l.steam_capacity() as f64;
        let orig = l.max_flow_rate();
        assert_eq!(orig, 32.0 * 32_000.0);
        let rate = (l.energy_capacity() as f64 / multiplier).min(2_000_000f64.min(orig)) * proportion;
        assert_eq!(out.flow, rate as i32);
        assert_eq!(out.generated, (multiplier * rate) as i32 as i64);
        assert_eq!(out.water, (rate as i64).min(128_000));
        assert_eq!(t.steam, 2_000_000 - out.flow as i64);
        assert_eq!(t.energy, out.generated);
        assert!((out.flow_rate - rate / orig).abs() < 1e-12);
        assert_eq!(t.last_steam_input, 2_000_000);
        assert_eq!(t.steam_input, 0);
    }

    #[test]
    fn full_vent_tank_stalls_but_reports_flow() {
        let l = big();
        let mut t = Turbine { water: l.max_water_output(), ..Turbine::default() };
        t.insert_steam(&l, 2_000_000);
        let out = tick(&mut t, &l);
        assert!(out.flow > 0);
        assert_eq!((out.generated, out.water), (0, 0));
        assert_eq!((t.steam, t.energy), (2_000_000, 0));
    }

    #[test]
    fn full_energy_buffer_stops_the_flow() {
        let l = big();
        let mut t = Turbine { energy: l.energy_capacity(), ..Turbine::default() };
        t.insert_steam(&l, 1_000);
        assert_eq!(tick(&mut t, &l), Tick::default());
        assert_eq!(t.steam, 1_000);
    }

    #[test]
    fn no_condensers_makes_no_water() {
        let l = Layout { condensers: 0, ..big() };
        let mut t = Turbine::default();
        t.insert_steam(&l, 500_000);
        let out = tick(&mut t, &l);
        assert!(out.generated > 0);
        assert_eq!((out.water, t.water), (0, 0));
    }

    #[test]
    fn dumping_modes() {
        let l = big();
        let cap = l.steam_capacity();
        // Dumping: twice the last input, at least 1/50 of the store.
        let mut t = Turbine { steam: 1_000_000, energy: l.energy_capacity(), dump: DumpMode::Dumping, ..Turbine::default() };
        t.steam_input = 100;
        let out = tick(&mut t, &l);
        assert_eq!(out.dumped, 1_000_000 / 50);
        let mut t = Turbine { steam: 1_000_000, energy: l.energy_capacity(), dump: DumpMode::Dumping, ..Turbine::default() };
        t.steam_input = 300_000;
        assert_eq!(tick(&mut t, &l).dumped, 600_000);
        // Excess: only above 85 % of the capacity.
        let mut t = Turbine { steam: 1_000_000, energy: l.energy_capacity(), dump: DumpMode::DumpingExcess, ..Turbine::default() };
        assert_eq!(tick(&mut t, &l).dumped, 0);
        let mut t = Turbine { steam: cap, energy: l.energy_capacity(), dump: DumpMode::DumpingExcess, ..Turbine::default() };
        t.steam_input = cap;
        let out = tick(&mut t, &l);
        assert_eq!(out.dumped, cap - (cap as f64 * 0.85) as i64);
        assert_eq!(DumpMode::Dumping.next(), DumpMode::Idle);
    }

    #[test]
    fn insert_and_clamp() {
        let l = big();
        let mut t = Turbine::default();
        assert_eq!(t.insert_steam(&l, l.steam_capacity() + 5), l.steam_capacity());
        assert_eq!(t.insert_steam(&l, 5), 0);
        t.water = 10;
        assert_eq!(t.extract_water(20), 10);
        t.energy = 50;
        assert_eq!(t.extract_energy(20), 20);
        let small = Layout { lower_volume: 1, ..big() };
        t.clamp_to(&small);
        assert_eq!(t.steam, 64_000);
    }
    #[test]
    fn blades_fill_from_below_and_leave_from_above() {
        let mut col = [0, 0, 0];
        assert!(add_blade(&mut col, 2, true), "clicking the top rotor fills the lowest first");
        assert_eq!(col, [1, 0, 0]);
        for _ in 0..4 {
            assert!(add_blade(&mut col, 1, true));
        }
        assert_eq!(col, [2, 2, 1]);
        assert!(add_blade(&mut col, 0, true));
        assert!(!add_blade(&mut col, 0, true), "all full");
        assert_eq!(col, [2, 2, 2]);
        assert!(remove_blade(&mut col, 0), "the top rotor gives first");
        assert_eq!(col, [2, 2, 1]);
        let mut col = [2, 0];
        assert!(remove_blade(&mut col, 1), "an empty rotor passes the call down");
        assert_eq!(col, [1, 0]);
        let mut col = [0];
        assert!(!remove_blade(&mut col, 0));
    }

    #[test]
    fn def_agrees_with_classify() {
        for b in [CASING, VALVE, VENT] {
            assert!(DEF.is_member(b) && is_member(b));
        }
        for b in [ROTOR, COMPLEX, COIL, CONDENSER, DISPERSER, GLASS[0], GLASS[1]] {
            assert!(!DEF.is_member(b) && !is_member(b));
        }
    }

    #[test]
    fn menu_round_trip() {
        let l = Layout { length: 5, width: 5, volume: 125, lower_volume: 25, blades: 2, coils: 1, condensers: 0, vents: vec![[0, 4, 2]], ..Layout::default() };
        let t = Turbine { steam: 1_000, energy: 77, dump: DumpMode::Dumping, last_steam_input: 5, ..Turbine::default() };
        let d = menu_data(&t, &l, 12, true);
        assert_eq!(crate::dynamic_tank::read_long(&d, DATA_STEAM_CAPACITY), 25 * STEAM_PER_VOLUME);
        assert_eq!(crate::dynamic_tank::read_long(&d, DATA_ENERGY_CAPACITY), 125 * ENERGY_PER_VOLUME);
        assert_eq!(crate::dynamic_tank::read_long(&d, DATA_FLOW), 12);
        assert_eq!(d[DATA_DUMP], 2);
        assert_eq!(DumpMode::from_index(d[DATA_DUMP]), DumpMode::Dumping);
        assert_eq!(lines(&d).len(), 5);
    }
}
