//! Fusion Reactor (M10/M12): Fusion Reactor Frame, Controller, Port, Logic Adapter, Laser Focus
//! Matrix and Reactor Glass, the Hohlraum. Host-free structure check and simulation only, so the
//! tests run in `logic/energy`; the Horizon glue is `fusions.rs` (`docs/sessions/w5-fusion-lasers.md`).
//!
//! Ported from Mekanism 26.3 (paths below `src/generators/java/mekanism/generators/common/`):
//! - `content/fusion/FusionReactorValidator.java`: the fixed 5x5x5 shape (`ALLOWED_GRID` on every
//!   face, the corners ignored), the controller on top in the middle, the casing types;
//! - `content/fusion/FusionReactorMultiblockData.java`: `tick` (Hohlraum ignition, fuel injection,
//!   burning, plasma/case/water/air heat transfer, passive energy), `addTemperatureFromEnergyInput`
//!   (lasers), the injection rate and the tank sizes it sets, the derived ignition and maximum
//!   temperatures, `getPassiveGeneration`, `getSteamPerTick`, `getMinInjectionRate`;
//! - `content/fusion/FusionReactorCache.java`: merging (plasma and rate the highest, burning if any);
//! - `tile/fusion/TileEntityFusionReactorLogicAdapter.java`: the logic modes and the cooling toggle;
//! - `tile/fusion/TileEntityLaserFocusMatrix.java`: a laser's energy heats the plasma; a creative
//!   player's right click sets it to 10 x the burn temperature;
//! - `config/GeneratorsConfig.java:82-87, 195-212`: hohlraum and fusion values;
//! - `src/main/java/mekanism/common/util/HeatUtils.java`: steam efficiency 0.2, water enthalpy.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::multiblock::{Cell, Def, Outcome, Pos, Rules, Structure, Type};

pub const FRAME: &str = "mekanismgenerators:fusion_reactor_frame";
pub const CONTROLLER: &str = "mekanismgenerators:fusion_reactor_controller";
pub const PORT: &str = "mekanismgenerators:fusion_reactor_port";
pub const LOGIC_ADAPTER: &str = "mekanismgenerators:fusion_reactor_logic_adapter";
pub const LASER_FOCUS_MATRIX: &str = "mekanismgenerators:laser_focus_matrix";
/// Reactor glass interfaces with the reactor (`TileEntityReactorGlass`) on the non-frame places.
pub const GLASS: &str = "mekanismgenerators:reactor_glass";
pub const HOHLRAUM: &str = "mekanismgenerators:hohlraum";

pub const DEUTERIUM: &str = "mekanism:chemical/deuterium";
pub const TRITIUM: &str = "mekanism:chemical/tritium";
pub const FUEL: &str = "mekanism:chemical/fusion_fuel";
pub const STEAM: &str = "mekanism:chemical/steam";
pub const WATER: &str = crate::chemicals::WATER;

/// `FusionReactorMultiblockData.DEFAULT_INJECTION_RATE`.
pub const DEFAULT_INJECTION_RATE: i32 = 2;
/// `MAX_INJECTION`: the GUI's limit.
pub const MAX_INJECTION: i32 = 98;
/// `BURN_TEMPERATURE` (K): the plasma burns at or above this.
pub const BURN_TEMPERATURE: f64 = 100_000_000.0;
/// `BURN_RATIO`.
pub const BURN_RATIO: f64 = 1.0;
/// `PLASMA_HEAT_CAPACITY`.
pub const PLASMA_HEAT_CAPACITY: f64 = 100.0;
/// `CASE_HEAT_CAPACITY`: the casing's heat equals its temperature.
pub const CASE_HEAT_CAPACITY: f64 = 1.0;
/// `PLASMA_CASE_CONDUCTIVITY`.
pub const PLASMA_CASE_CONDUCTIVITY: f64 = 0.2;
/// `GeneratorsConfig.energyPerFusionFuel`.
pub const ENERGY_PER_FUEL: f64 = 10_000_000.0;
/// `fusionThermocoupleEfficiency`.
pub const THERMOCOUPLE_EFFICIENCY: f64 = 0.05;
/// `fusionCasingThermalConductivity`.
pub const CASING_THERMAL_CONDUCTIVITY: f64 = 0.1;
/// `fusionWaterHeatingRatio`.
pub const WATER_HEATING_RATIO: f64 = 0.3;
/// `fusionFuelCapacity` (mB): each of the deuterium, tritium and D-T fuel tanks.
pub const FUEL_CAPACITY: i64 = 1_000;
/// `fusionEnergyCapacity` (FE).
pub const ENERGY_CAPACITY: i64 = 1_000_000_000;
/// `fusionWaterPerInjection`: water tank size per unit of injection rate.
pub const WATER_PER_INJECTION: i64 = 1_000_000;
/// `fusionSteamPerInjection`: steam tank size per unit of injection rate.
pub const STEAM_PER_INJECTION: i64 = 100_000_000;
/// `hohlraumMaxGas` (mB of D-T fuel).
pub const HOHLRAUM_CAPACITY: i64 = 10;
/// `hohlraumFillRate` (mB/t).
pub const HOHLRAUM_FILL_RATE: i64 = 1;
/// `HeatUtils.getSteamEnergyEfficiency`.
pub const STEAM_EFFICIENCY: f64 = 0.2;
/// `HeatUtils.getWaterThermalEnthalpy` (`maxEnergyPerSteam`).
pub const WATER_ENTHALPY: f64 = crate::boiler::WATER_ENTHALPY;
/// `HeatAPI.EPSILON`.
const HEAT_EPSILON: f64 = 1e-6;
/// `TileEntityLaserFocusMatrix.onRightClick` (creative).
pub const CREATIVE_IGNITION: f64 = 10.0 * BURN_TEMPERATURE;

/// The size is fixed: 5 on every axis (`FusionReactorValidator.BOUNDS`).
pub const SIZE: i32 = 5;
pub const RULES: Rules =
    Rules { min: SIZE, max: SIZE, footprint: None, open_top: false, one_controller: true, interior_blocks: false };

/// The members with a block entity, for `multiblocks.rs` (`find`, `is_member`). The shape is checked by
/// `validate` (the generic cuboid check wants frame edges, which the fusion reactor does not have).
pub const DEF: Def = Def {
    ty: Type::Fusion,
    rules: RULES,
    frames: &[FRAME],
    plain: &[GLASS],
    valves: &[PORT, LOGIC_ADAPTER, LASER_FOCUS_MATRIX],
    controllers: &[CONTROLLER],
    interior: &[],
};

/// `getCasingType`: the frame is a frame, the port a valve, the controller itself; the logic adapter,
/// the laser focus matrix and reactor glass may stand on the non-frame places, like ports.
pub fn classify(block: &str) -> Cell {
    match block {
        FRAME => Cell::Frame,
        CONTROLLER => Cell::Controller,
        PORT | LOGIC_ADAPTER | LASER_FOCUS_MATRIX | GLASS => Cell::Valve,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" => Cell::Air,
        _ => Cell::Foreign,
    }
}

/// `ALLOWED_GRID`: on each face, 0 = ignored, 1 = frame, 2 = any reactor casing.
const GRID: [[u8; 5]; 5] = [[0, 0, 1, 0, 0], [0, 1, 2, 1, 0], [1, 2, 2, 2, 1], [0, 1, 2, 1, 0], [0, 0, 1, 0, 0]];

const NEIGHBORS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// What a place of the 5x5x5 box demands (`getStructureRequirement`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Need {
    Ignored,
    Frame,
    Casing,
    Inner,
}

fn need(rel: Pos) -> Need {
    let edge = |v: i32| v == 0 || v == SIZE - 1;
    let Some(axis) = (0..3).find(|&a| edge(rel[a])) else { return Need::Inner };
    let others: Vec<usize> = (0..3).filter(|&a| a != axis).collect();
    // The grid is symmetric, so on an edge it does not matter which face is asked.
    match GRID[rel[others[0]] as usize][rel[others[1]] as usize] {
        0 => Need::Ignored,
        1 => Need::Frame,
        _ => Need::Casing,
    }
}

/// `FusionReactorValidator` with `CuboidStructureValidator.validateNode`: the connected reactor
/// blocks around `seed` span exactly 5x5x5; on every face the grid's frame places hold frames and its
/// casing places any reactor block; the inside is air; the controller stands in the middle of the top
/// face and nowhere else.
pub fn validate(seed: Pos, classify: &mut dyn FnMut(Pos) -> Cell) -> Outcome {
    let mut memo: HashMap<Pos, Cell> = HashMap::new();
    let mut at = |p: Pos| *memo.entry(p).or_insert_with(|| classify(p));
    let shell = |c: Cell| matches!(c, Cell::Frame | Cell::Valve | Cell::Controller);
    match at(seed) {
        Cell::Unloaded => return Outcome::Unloaded,
        c if shell(c) => {}
        _ => return Outcome::Invalid("not part of a structure"),
    }
    let mut seen: HashSet<Pos> = HashSet::from([seed]);
    let mut queue = VecDeque::from([seed]);
    let (mut lo, mut hi) = (seed, seed);
    while let Some(p) = queue.pop_front() {
        for d in NEIGHBORS {
            let n = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            if seen.contains(&n) {
                continue;
            }
            match at(n) {
                Cell::Unloaded => return Outcome::Unloaded,
                c if shell(c) => {
                    seen.insert(n);
                    for a in 0..3 {
                        lo[a] = lo[a].min(n[a]);
                        hi[a] = hi[a].max(n[a]);
                        if hi[a] - lo[a] + 1 > SIZE {
                            return Outcome::Invalid("too large");
                        }
                    }
                    queue.push_back(n);
                }
                _ => {}
            }
        }
    }
    if (0..3).any(|a| hi[a] - lo[a] + 1 != SIZE) {
        return Outcome::Invalid("too small");
    }
    let mut s = Structure { min: lo, max: hi, shell: Vec::new(), valves: Vec::new(), controllers: Vec::new(), interior: Vec::new() };
    for y in lo[1]..=hi[1] {
        for x in lo[0]..=hi[0] {
            for z in lo[2]..=hi[2] {
                let p = [x, y, z];
                let cell = at(p);
                if cell == Cell::Unloaded {
                    return Outcome::Unloaded;
                }
                let rel = [x - lo[0], y - lo[1], z - lo[2]];
                let controller_place = rel == [2, SIZE - 1, 2];
                if cell == Cell::Controller && !controller_place {
                    return Outcome::Invalid("controller conflict");
                }
                if controller_place && cell != Cell::Controller {
                    return Outcome::Invalid("no controller");
                }
                let fits = match need(rel) {
                    Need::Inner => cell == Cell::Air,
                    Need::Frame => cell == Cell::Frame,
                    Need::Casing => shell(cell),
                    Need::Ignored => true,
                };
                if !fits {
                    return Outcome::Invalid(match need(rel) {
                        Need::Inner => "inside must be empty",
                        Need::Frame => "frame missing",
                        _ => "wall must be reactor casing",
                    });
                }
                match cell {
                    Cell::Frame => s.shell.push(p),
                    Cell::Valve => {
                        s.shell.push(p);
                        s.valves.push(p);
                    }
                    Cell::Controller => {
                        s.shell.push(p);
                        s.controllers.push(p);
                    }
                    _ => {}
                }
            }
        }
    }
    Outcome::Formed(s)
}

/// The reactor's state, kept by the controller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reactor {
    /// Plasma temperature (K), `plasmaJournal.temperature`.
    pub plasma: f64,
    /// The casing's heat; with heat capacity 1 it is also its temperature (K).
    pub case_heat: f64,
    /// The biome's ambient temperature (`biomeAmbientTemp`).
    pub ambient: f64,
    pub burning: bool,
    pub injection_rate: i32,
    pub deuterium: i64,
    pub tritium: i64,
    pub fuel: i64,
    pub water: i64,
    pub steam: i64,
    pub energy: i64,
}

impl Reactor {
    /// A new reactor at `ambient`.
    pub fn new(ambient: f64) -> Reactor {
        Reactor {
            plasma: ambient,
            case_heat: ambient * CASE_HEAT_CAPACITY,
            ambient,
            burning: false,
            injection_rate: DEFAULT_INJECTION_RATE,
            deuterium: 0,
            tritium: 0,
            fuel: 0,
            water: 0,
            steam: 0,
            energy: 0,
        }
    }

    pub fn case_temperature(&self) -> f64 {
        self.case_heat / CASE_HEAT_CAPACITY
    }

    /// `getMaxWater`: injection rate x water per injection.
    pub fn water_capacity(&self) -> i64 {
        self.injection_rate.max(0) as i64 * WATER_PER_INJECTION
    }

    /// `getMaxSteam`.
    pub fn steam_capacity(&self) -> i64 {
        self.injection_rate.max(0) as i64 * STEAM_PER_INJECTION
    }

    /// `setInjectionRate` (the GUI keeps it even and in 0..=98): the water and steam tanks shrink with it.
    pub fn set_injection_rate(&mut self, rate: i32) {
        self.injection_rate = rate.clamp(0, MAX_INJECTION);
        self.water = self.water.clamp(0, self.water_capacity());
        self.steam = self.steam.clamp(0, self.steam_capacity());
    }

    /// Fit every tank to its size (after loading or merging).
    pub fn clamp(&mut self) {
        self.set_injection_rate(self.injection_rate);
        self.deuterium = self.deuterium.clamp(0, FUEL_CAPACITY);
        self.tritium = self.tritium.clamp(0, FUEL_CAPACITY);
        self.fuel = self.fuel.clamp(0, FUEL_CAPACITY);
        self.energy = self.energy.clamp(0, ENERGY_CAPACITY);
        self.case_heat = self.case_heat.max(0.0);
        self.plasma = self.plasma.max(0.0);
    }

    /// `addTemperatureFromEnergyInput`: a laser's energy heats the plasma, ten times as much while it
    /// does not burn yet.
    pub fn add_laser_energy(&mut self, energy: i64) {
        if energy > 0 {
            let heat = energy as f64 / PLASMA_HEAT_CAPACITY;
            self.plasma += if self.burning { heat } else { heat * 10.0 };
        }
    }

    /// Fill a tank from a port: what went in (the rest stays in the port).
    pub fn insert(&mut self, id: &str, amount: i64) -> i64 {
        let water_capacity = self.water_capacity();
        let (tank, capacity) = match id {
            DEUTERIUM => (&mut self.deuterium, FUEL_CAPACITY),
            TRITIUM => (&mut self.tritium, FUEL_CAPACITY),
            FUEL => (&mut self.fuel, FUEL_CAPACITY),
            WATER => (&mut self.water, water_capacity),
            _ => return 0,
        };
        let moved = amount.clamp(0, (capacity - *tank).max(0));
        *tank += moved;
        moved
    }

    pub fn extract_steam(&mut self, amount: i64) -> i64 {
        let moved = amount.clamp(0, self.steam);
        self.steam -= moved;
        moved
    }

    pub fn extract_energy(&mut self, amount: i64) -> i64 {
        let moved = amount.clamp(0, self.energy);
        self.energy -= moved;
        moved
    }
}

/// What one tick did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tick {
    /// D-T fuel burned (mB), `lastBurned`.
    pub burned: i64,
    /// The Hohlraum was used up for ignition.
    pub hohlraum_used: bool,
    /// Heat the casing gave to the water (`lostToWater`).
    pub to_water: f64,
    /// Heat the casing gave to the air (`lastEnvironmentLoss`), the source of the passive energy.
    pub to_air: f64,
}

/// `FusionReactorMultiblockData.tick`. `hohlraum` is the D-T fuel in a Hohlraum in the controller's
/// slot (None: no Hohlraum).
pub fn tick(r: &mut Reactor, hohlraum: Option<i64>) -> Tick {
    let mut out = Tick::default();
    if r.plasma >= BURN_TEMPERATURE {
        if !r.burning {
            vaporise_hohlraum(r, hohlraum, &mut out);
        }
        if r.burning {
            inject_fuel(r);
            out.burned = burn_fuel(r);
        }
        if out.burned == 0 {
            r.burning = false;
        }
    } else {
        r.burning = false;
    }
    transfer_heat(r, &mut out);
    out
}

/// `vaporiseHohlraum`: a full Hohlraum gives its fuel to the fuel tank (as much as fits) and ignites.
fn vaporise_hohlraum(r: &mut Reactor, hohlraum: Option<i64>, out: &mut Tick) {
    let Some(stored) = hohlraum.filter(|&s| s >= HOHLRAUM_CAPACITY) else { return };
    let needed = FUEL_CAPACITY - r.fuel;
    let available = if needed <= 0 { 0 } else { stored.min(needed) };
    if needed <= 0 || available > 0 {
        r.fuel += available;
        r.burning = true;
        out.hohlraum_used = true;
    }
}

/// `injectFuel`: up to the injection rate of D-T fuel, made from equal halves deuterium and tritium.
fn inject_fuel(r: &mut Reactor) {
    let needed = FUEL_CAPACITY - r.fuel;
    let available = 2 * r.deuterium.min(r.tritium);
    let mut amount = needed.min(available.min(r.injection_rate as i64)).max(0);
    amount -= amount % 2;
    let half = amount / 2;
    if half > 0 {
        r.deuterium -= half;
        r.tritium -= half;
        r.fuel += amount;
    }
}

/// `burnFuel`: the hotter above the burn temperature, the more burns; each mB heats the plasma.
fn burn_fuel(r: &mut Reactor) -> i64 {
    if r.fuel <= 0 {
        return 0;
    }
    let want = ((r.plasma - BURN_TEMPERATURE) * BURN_RATIO).clamp(0.0, i32::MAX as f64) as i64;
    let burned = want.clamp(0, r.fuel);
    r.fuel -= burned;
    r.plasma += ENERGY_PER_FUEL * burned as f64 / PLASMA_HEAT_CAPACITY;
    burned
}

/// `transferHeat`: plasma to casing, casing to water (steam), casing to air (the thermocouples' energy).
fn transfer_heat(r: &mut Reactor, out: &mut Tick) {
    let plasma_case = PLASMA_CASE_CONDUCTIVITY * (r.plasma - r.case_temperature());
    if plasma_case.abs() > HEAT_EPSILON {
        r.plasma -= plasma_case / PLASMA_HEAT_CAPACITY;
        r.case_heat = (r.case_heat + plasma_case).max(0.0);
    }
    let case_water = WATER_HEATING_RATIO * (r.case_temperature() - r.ambient);
    if r.water > 0 && case_water.abs() > HEAT_EPSILON {
        let to_vaporize = (STEAM_EFFICIENCY * case_water / WATER_ENTHALPY) as i64;
        let room = (r.steam_capacity() - r.steam).max(0);
        let vaporized = to_vaporize.min(room).min(r.water).max(0);
        if vaporized > 0 {
            r.water -= vaporized;
            r.steam += vaporized;
            out.to_water = vaporized as f64 * WATER_ENTHALPY / STEAM_EFFICIENCY;
            r.case_heat = (r.case_heat - out.to_water).max(0.0);
        }
    }
    let case_air = CASING_THERMAL_CONDUCTIVITY * (r.case_temperature() - r.ambient);
    if case_air.abs() > HEAT_EPSILON {
        r.case_heat = (r.case_heat - case_air).max(0.0);
        out.to_air = case_air;
        let power = (case_air * THERMOCOUPLE_EFFICIENCY).clamp(i32::MIN as f64, i32::MAX as f64) as i64;
        if power > 0 {
            r.energy = (r.energy + power).min(ENERGY_CAPACITY);
        }
    }
}

/// The cooling a derived value assumes: `k` is the water heating ratio when water cooled.
fn cooling(water_cooled: bool) -> f64 {
    if water_cooled { WATER_HEATING_RATIO } else { 0.0 }
}

/// `getIgnitionTemperature`: the plasma temperature at which burning sustains itself.
pub fn ignition_temperature(water_cooled: bool) -> f64 {
    let k = cooling(water_cooled) + CASING_THERMAL_CONDUCTIVITY;
    let e = ENERGY_PER_FUEL * BURN_RATIO;
    BURN_TEMPERATURE * e * (PLASMA_CASE_CONDUCTIVITY + k) / (e * (PLASMA_CASE_CONDUCTIVITY + k) - PLASMA_CASE_CONDUCTIVITY * k)
}

/// `getMaxPlasmaTemperature` at the larger of the injection rate and the last burn.
pub fn max_plasma_temperature(water_cooled: bool, rate: i32, last_burned: i64) -> f64 {
    let k = cooling(water_cooled) + CASING_THERMAL_CONDUCTIVITY;
    let rate = (rate as i64).max(last_burned) as f64;
    rate * ENERGY_PER_FUEL / PLASMA_CASE_CONDUCTIVITY * (PLASMA_CASE_CONDUCTIVITY + k) / k
}

/// `getMaxCasingTemperature`.
pub fn max_casing_temperature(water_cooled: bool, rate: i32, last_burned: i64) -> f64 {
    let rate = (rate as i64).max(last_burned) as f64;
    ENERGY_PER_FUEL * rate / (cooling(water_cooled) + CASING_THERMAL_CONDUCTIVITY)
}

/// `getMinInjectionRate`: the least (even) rate that keeps it burning.
pub fn min_injection_rate(water_cooled: bool) -> i32 {
    let k = cooling(water_cooled) + CASING_THERMAL_CONDUCTIVITY;
    let a = BURN_TEMPERATURE * BURN_RATIO * PLASMA_CASE_CONDUCTIVITY * k
        / (ENERGY_PER_FUEL * BURN_RATIO * (PLASMA_CASE_CONDUCTIVITY + k) - PLASMA_CASE_CONDUCTIVITY * k);
    2 * (a / 2.0).ceil() as i32
}

/// `getPassiveGeneration`: energy per tick at a casing temperature.
pub fn passive_generation(case_temperature: f64) -> i64 {
    (THERMOCOUPLE_EFFICIENCY * CASING_THERMAL_CONDUCTIVITY * case_temperature).clamp(0.0, i64::MAX as f64) as i64
}

/// `getSteamPerTick` at a casing temperature.
pub fn steam_per_tick(case_temperature: f64) -> i64 {
    (STEAM_EFFICIENCY * WATER_HEATING_RATIO * case_temperature / WATER_ENTHALPY).clamp(0.0, i32::MAX as f64) as i64
}

/// `FusionReactorCache.merge` plus the general cache merge: tanks and energy add up (then fit their
/// tanks), the plasma temperature and the injection rate are the highest, burning if any burned. The
/// casing heat is the highest (own choice: upstream keeps one heat capacitor per cache).
pub fn merge(parts: &[Reactor]) -> Option<Reactor> {
    let mut it = parts.iter().copied();
    let mut sum = it.next()?;
    for r in it {
        sum.plasma = sum.plasma.max(r.plasma);
        sum.case_heat = sum.case_heat.max(r.case_heat);
        sum.injection_rate = sum.injection_rate.max(r.injection_rate);
        sum.burning |= r.burning;
        sum.deuterium = sum.deuterium.saturating_add(r.deuterium);
        sum.tritium = sum.tritium.saturating_add(r.tritium);
        sum.fuel = sum.fuel.saturating_add(r.fuel);
        sum.water = sum.water.saturating_add(r.water);
        sum.steam = sum.steam.saturating_add(r.steam);
        sum.energy = sum.energy.saturating_add(r.energy);
    }
    sum.clamp();
    Some(sum)
}

/// `FusionReactorLogic`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Logic {
    #[default]
    Disabled,
    /// The plasma is hot enough to ignite.
    Ready,
    /// The plasma is at its maximum temperature.
    Capacity,
    /// No fuel and not enough deuterium/tritium for one injection.
    Depleted,
}

impl Logic {
    pub fn from_index(i: i32) -> Logic {
        match i {
            1 => Logic::Ready,
            2 => Logic::Capacity,
            3 => Logic::Depleted,
            _ => Logic::Disabled,
        }
    }

    pub fn index(self) -> i32 {
        self as i32
    }

    pub fn next(self) -> Logic {
        Logic::from_index((self.index() + 1) % 4)
    }

    pub fn name(self) -> &'static str {
        match self {
            Logic::Disabled => "Disabled",
            Logic::Ready => "Ready",
            Logic::Capacity => "Capacity",
            Logic::Depleted => "Depleted",
        }
    }
}

/// `TileEntityFusionReactorLogicAdapter.checkMode`: whether the adapter emits.
pub fn adapter_outputs(logic: Logic, water_cooled: bool, r: &Reactor, last_burned: i64) -> bool {
    match logic {
        Logic::Disabled => false,
        Logic::Ready => r.plasma >= ignition_temperature(water_cooled),
        Logic::Capacity => r.plasma >= max_plasma_temperature(water_cooled, r.injection_rate, last_burned),
        Logic::Depleted => {
            let portion = (r.injection_rate / 2) as i64;
            r.fuel == 0 && (portion == 0 || r.deuterium < portion || r.tritium < portion)
        }
    }
}

// --- screens (`GuiFusionReactorController` and its Heat, Fuel and Stats tabs, as text) ---

pub const DATA_PLASMA: usize = 0;
pub const DATA_CASE: usize = 3;
pub const DATA_ENERGY: usize = 6;
pub const DATA_DEUTERIUM: usize = 9;
pub const DATA_TRITIUM: usize = 12;
pub const DATA_FUEL: usize = 15;
pub const DATA_WATER: usize = 18;
pub const DATA_STEAM: usize = 21;
pub const DATA_RATE: usize = 24;
pub const DATA_BURNING: usize = 25;
pub const DATA_BURNED: usize = 26;
pub const DATA_PORT_OUTPUT: usize = 27;
pub const DATA_LOGIC: usize = 28;
pub const DATA_LOGIC_COOLED: usize = 29;
pub const DATA_LOGIC_STATUS: usize = 30;
pub const DATA_FORMED: usize = 31;
pub const DATA_HOHLRAUM: usize = 32;
pub const DATA_LEN: usize = 33;

/// One member's own part of its screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    pub last_burned: i64,
    pub port_output: bool,
    pub logic: Logic,
    pub logic_cooled: bool,
    pub logic_status: bool,
    pub formed: bool,
    /// D-T fuel in the controller's Hohlraum (-1: none).
    pub hohlraum: i64,
}

pub fn menu_data(r: &Reactor, m: &Menu) -> [i32; DATA_LEN] {
    use crate::dynamic_tank::encode_long as e;
    let mut d = [0; DATA_LEN];
    let longs = [
        (DATA_PLASMA, r.plasma.round().clamp(0.0, i64::MAX as f64) as i64),
        (DATA_CASE, r.case_temperature().round().clamp(0.0, i64::MAX as f64) as i64),
        (DATA_ENERGY, r.energy),
        (DATA_DEUTERIUM, r.deuterium),
        (DATA_TRITIUM, r.tritium),
        (DATA_FUEL, r.fuel),
        (DATA_WATER, r.water),
        (DATA_STEAM, r.steam),
    ];
    for (at, v) in longs {
        d[at..at + 3].copy_from_slice(&e(v));
    }
    d[DATA_RATE] = r.injection_rate;
    d[DATA_BURNING] = r.burning as i32;
    d[DATA_BURNED] = m.last_burned.clamp(0, i32::MAX as i64) as i32;
    d[DATA_PORT_OUTPUT] = m.port_output as i32;
    d[DATA_LOGIC] = m.logic.index();
    d[DATA_LOGIC_COOLED] = m.logic_cooled as i32;
    d[DATA_LOGIC_STATUS] = m.logic_status as i32;
    d[DATA_FORMED] = m.formed as i32;
    d[DATA_HOHLRAUM] = m.hohlraum.clamp(-1, i32::MAX as i64) as i32;
    d
}

/// A temperature as upstream shows it (`MekanismUtils.getTemperatureDisplay`, Kelvin with an SI prefix).
pub fn temperature_text(kelvin: f64) -> String {
    const PREFIXES: [(f64, &str); 4] = [(1e12, "T"), (1e9, "G"), (1e6, "M"), (1e3, "k")];
    for (scale, p) in PREFIXES {
        if kelvin >= scale {
            return format!("{:.2} {p}K", kelvin / scale);
        }
    }
    format!("{kelvin:.1} K")
}

/// The screen's text lines.
pub fn lines(data: &[i32]) -> Vec<String> {
    let l = |at| crate::dynamic_tank::read_long(data, at);
    let int = |at: usize| data.get(at).copied().unwrap_or(0);
    let amount = crate::dynamic_tank::amount_text;
    let rate = int(DATA_RATE);
    let (water_cap, steam_cap) = (rate.max(0) as i64 * WATER_PER_INJECTION, rate.max(0) as i64 * STEAM_PER_INJECTION);
    let case = l(DATA_CASE) as f64;
    let hohlraum = match int(DATA_HOHLRAUM) {
        n if n < 0 => "none".to_owned(),
        n => format!("{n} / {HOHLRAUM_CAPACITY} mB"),
    };
    vec![
        format!("{}  Injection: {rate} mB/t  Burned: {}", if int(DATA_BURNING) != 0 { "Burning" } else { "Not burning" }, int(DATA_BURNED)),
        format!("Plasma: {}  Case: {}", temperature_text(l(DATA_PLASMA) as f64), temperature_text(case)),
        format!("Ignition: {} (air) / {} (water)", temperature_text(ignition_temperature(false)), temperature_text(ignition_temperature(true))),
        format!("Energy: {} / {} FE", l(DATA_ENERGY), ENERGY_CAPACITY),
        format!("Producing: {} FE/t  Steam: {} mB/t", passive_generation(case), steam_per_tick(case)),
        format!("D: {} T: {} D-T: {} / {}", l(DATA_DEUTERIUM), l(DATA_TRITIUM), l(DATA_FUEL), FUEL_CAPACITY),
        format!("Water: {} / {}", amount(l(DATA_WATER)), amount(water_cap)),
        format!("Steam: {} / {}", amount(l(DATA_STEAM)), amount(steam_cap)),
        format!("Hohlraum: {hohlraum}"),
    ]
}

/// Buttons: injection rate steps (even, as the GUI demands), the port's mode, the adapter's mode and cooling.
pub const BUTTON_RATE: [(i32, i32); 4] = [(260, -10), (261, -2), (262, 2), (263, 10)];
pub const BUTTON_PORT_MODE: i32 = 264;
pub const BUTTON_LOGIC_MODE: i32 = 265;
pub const BUTTON_LOGIC_COOLED: i32 = 266;
pub const RATE_RECTS: [[f32; 4]; 4] =
    [[8.0, 110.0, 22.0, 14.0], [32.0, 110.0, 22.0, 14.0], [56.0, 110.0, 22.0, 14.0], [80.0, 110.0, 22.0, 14.0]];
pub const RATE_LABELS: [&str; 4] = ["-10", "-2", "+2", "+10"];
pub const MODE_RECT: [f32; 4] = [8.0, 127.0, 110.0, 14.0];
pub const COOLED_RECT: [f32; 4] = [120.0, 127.0, 48.0, 14.0];
/// The Hohlraum slot of the controller's screen.
pub const HOHLRAUM_SLOT: [f32; 2] = [150.0, 108.0];

/// A new injection rate after a step button: even, 0..=98.
pub fn step_rate(r: &mut Reactor, step: i32) {
    let next = r.injection_rate.saturating_add(step);
    r.set_injection_rate(next - next.rem_euclid(2));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A complete reactor at `o`: frames on the grid's frame places, frames on its casing places
    /// (unless `casing` says otherwise), the controller on top, air inside and in the corners.
    fn reactor_world(o: Pos, casing: &[(Pos, Cell)]) -> HashMap<Pos, Cell> {
        let mut w = HashMap::new();
        for x in 0..5 {
            for y in 0..5 {
                for z in 0..5 {
                    let rel = [x, y, z];
                    let cell = match need(rel) {
                        Need::Inner | Need::Ignored => Cell::Air,
                        Need::Frame | Need::Casing => Cell::Frame,
                    };
                    w.insert([o[0] + x, o[1] + y, o[2] + z], cell);
                }
            }
        }
        w.insert([o[0] + 2, o[1] + 4, o[2] + 2], Cell::Controller);
        for &(rel, c) in casing {
            w.insert([o[0] + rel[0], o[1] + rel[1], o[2] + rel[2]], c);
        }
        w
    }

    fn run(w: &HashMap<Pos, Cell>, seed: Pos) -> Outcome {
        validate(seed, &mut |p| w.get(&p).copied().unwrap_or(Cell::Air))
    }

    #[test]
    fn the_grid_is_a_diamond_on_each_face() {
        let walls = (0..5).flat_map(|x| (0..5).flat_map(move |y| (0..5).map(move |z| [x, y, z])))
            .filter(|&r| need(r) != Need::Inner);
        let (mut frames, mut casings) = (0, 0);
        for r in walls {
            match need(r) {
                Need::Frame => frames += 1,
                Need::Casing => casings += 1,
                _ => {}
            }
        }
        // 6 faces x 5 casing places (a plus), 8 frames per face, the 4 edge middles shared by two faces.
        assert_eq!(casings, 6 * 5);
        assert_eq!(frames, 6 * 4 + 12);
        assert_eq!(need([0, 0, 0]), Need::Ignored, "corners");
        assert_eq!(need([0, 0, 2]), Need::Frame, "edge middle");
        assert_eq!(need([2, 4, 2]), Need::Casing, "top middle");
        assert_eq!(need([2, 2, 2]), Need::Inner);
    }

    #[test]
    fn a_complete_reactor_forms_from_any_member() {
        let w = reactor_world([10, 60, -4], &[([0, 2, 2], Cell::Valve), ([2, 0, 2], Cell::Valve)]);
        let Outcome::Formed(s) = run(&w, [10, 62, -4]) else { panic!("{:?}", run(&w, [10, 62, -4])) };
        assert_eq!(s.size(), [5, 5, 5]);
        assert_eq!(s.controllers, vec![[12, 64, -2]]);
        assert_eq!(s.master(|_| true), Some([12, 64, -2]), "the controller holds the state");
        assert_eq!(s.valves.len(), 2);
        assert_eq!(s.shell.len(), 6 * 5 + 6 * 4 + 12);
        assert_eq!(run(&w, [14, 62, -2]), Outcome::Formed(s));
    }

    #[test]
    fn broken_reactors_are_refused() {
        let w = reactor_world([0, 0, 0], &[([0, 0, 2], Cell::Valve)]);
        assert_eq!(run(&w, [2, 4, 2]), Outcome::Invalid("frame missing"), "a port on a frame place");
        let w = reactor_world([0, 0, 0], &[([2, 2, 2], Cell::Foreign)]);
        assert_eq!(run(&w, [2, 4, 2]), Outcome::Invalid("inside must be empty"));
        let w = reactor_world([0, 0, 0], &[([2, 4, 2], Cell::Frame)]);
        assert_eq!(run(&w, [2, 4, 2]), Outcome::Invalid("no controller"));
        let w = reactor_world([0, 0, 0], &[([2, 0, 2], Cell::Controller)]);
        assert_eq!(run(&w, [2, 4, 2]), Outcome::Invalid("controller conflict"));
        let w = reactor_world([0, 0, 0], &[([1, 2, 0], Cell::Air)]);
        assert_eq!(run(&w, [2, 4, 2]), Outcome::Invalid("wall must be reactor casing"));
        let w = reactor_world([0, 0, 0], &[([4, 4, 4], Cell::Unloaded)]);
        assert_eq!(run(&w, [2, 4, 2]), Outcome::Unloaded, "an unloaded corner neither forms nor dissolves");
        let w = reactor_world([0, 0, 0], &[([2, 2, 4], Cell::Unloaded)]);
        assert_eq!(run(&w, [2, 4, 2]), Outcome::Unloaded);
        let mut w = reactor_world([0, 0, 0], &[]);
        w.insert([2, 5, 2], Cell::Frame);
        assert_eq!(run(&w, [2, 4, 2]), Outcome::Invalid("too large"));
        assert_eq!(classify(GLASS), Cell::Valve);
        assert_eq!(classify("minecraft:stone"), Cell::Foreign);
    }

    #[test]
    fn derived_values_match_upstream() {
        // Air cooled: k = 0.1; water cooled: k = 0.4 (config defaults).
        let air = ignition_temperature(false);
        assert!((air - 1e8 * 1e7 * 0.3 / (1e7 * 0.3 - 0.02)).abs() < 1.0);
        assert!(ignition_temperature(true) > 1e8 && ignition_temperature(true) < 1.0000001e8);
        assert!((max_plasma_temperature(false, 2, 0) - 2.0 * 1e7 / 0.2 * 0.3 / 0.1).abs() < 1e-3);
        assert!((max_casing_temperature(true, 2, 0) - 2e7 / 0.4).abs() < 1e-6);
        assert_eq!(max_casing_temperature(false, 2, 10), 1e8 / 0.1, "the larger of rate and last burn");
        assert_eq!(min_injection_rate(false), 2);
        assert_eq!(min_injection_rate(true), 2);
        assert_eq!(passive_generation(1_000_000.0), 5_000);
        assert_eq!(steam_per_tick(1_000_000.0), 6_000);
    }

    #[test]
    fn laser_heat_is_ten_times_as_strong_before_ignition() {
        let mut r = Reactor::new(300.0);
        r.add_laser_energy(1_000);
        assert!((r.plasma - 400.0).abs() < 1e-9);
        r.burning = true;
        r.add_laser_energy(1_000);
        assert!((r.plasma - 410.0).abs() < 1e-9);
        r.add_laser_energy(-5);
        assert!((r.plasma - 410.0).abs() < 1e-9);
    }

    #[test]
    fn cold_plasma_does_not_burn_and_cools_to_the_casing() {
        let mut r = Reactor::new(300.0);
        r.plasma = 10_300.0;
        let t = tick(&mut r, Some(HOHLRAUM_CAPACITY));
        assert_eq!(t.burned, 0);
        assert!(!t.hohlraum_used && !r.burning);
        // 0.2 x 10,000 = 2,000 heat moves: plasma -20 K, casing +2,000 K, then 10 % of that to the air.
        assert!((r.plasma - 10_280.0).abs() < 1e-6);
        assert!((r.case_temperature() - (2_300.0 - 200.0)).abs() < 1e-6);
        assert!((t.to_air - 200.0).abs() < 1e-6);
        assert_eq!(r.energy, 10, "5 % of the heat the air takes");
    }

    #[test]
    fn hohlraum_ignites_and_injection_keeps_it_burning() {
        let mut r = Reactor::new(300.0);
        r.plasma = BURN_TEMPERATURE + 5.0;
        r.deuterium = 500;
        r.tritium = 500;
        // A Hohlraum that is not full does not ignite.
        let t = tick(&mut r, Some(9));
        assert!(!t.hohlraum_used && !r.burning);
        r.plasma = BURN_TEMPERATURE + 5.0;
        let t = tick(&mut r, Some(HOHLRAUM_CAPACITY));
        assert!(t.hohlraum_used && r.burning);
        // 10 from the Hohlraum + 2 injected, then 5 burned (plasma 5 K above the burn temperature).
        assert_eq!(t.burned, 5);
        assert_eq!((r.deuterium, r.tritium, r.fuel), (499, 499, 7));
        assert!(r.plasma > BURN_TEMPERATURE);
        // Without a Hohlraum it keeps burning on injected fuel.
        let t = tick(&mut r, None);
        assert!(r.burning && t.burned > 0);
    }

    #[test]
    fn burning_stops_without_fuel() {
        let mut r = Reactor::new(300.0);
        r.plasma = 2.0 * BURN_TEMPERATURE;
        r.burning = true;
        let t = tick(&mut r, None);
        assert_eq!(t.burned, 0);
        assert!(!r.burning);
    }

    #[test]
    fn injection_takes_even_amounts_from_both_tanks() {
        let mut r = Reactor::new(300.0);
        r.injection_rate = 10;
        r.deuterium = 3;
        r.tritium = 100;
        inject_fuel(&mut r);
        assert_eq!((r.deuterium, r.tritium, r.fuel), (0, 97, 6));
        r.fuel = FUEL_CAPACITY - 1;
        r.deuterium = 100;
        inject_fuel(&mut r);
        assert_eq!(r.fuel, FUEL_CAPACITY - 1, "an odd room injects nothing");
    }

    #[test]
    fn a_hot_casing_boils_water_into_steam() {
        let mut r = Reactor::new(300.0);
        r.case_heat = 100_300.0;
        r.plasma = 100_300.0;
        r.water = 1_000_000;
        let t = tick(&mut r, None);
        // 0.3 x 100,000 heat -> 0.2 x 30,000 / 10 = 600 mB steam; 600 x 10 / 0.2 = 30,000 heat used.
        assert_eq!(r.steam, 600);
        assert_eq!(r.water, 1_000_000 - 600);
        assert!((t.to_water - 30_000.0).abs() < 1e-6);
        let mut dry = Reactor::new(300.0);
        dry.case_heat = 100_300.0;
        tick(&mut dry, None);
        assert_eq!(dry.steam, 0, "no water, no steam");
    }

    #[test]
    fn tanks_and_injection_rate() {
        let mut r = Reactor::new(300.0);
        assert_eq!(r.water_capacity(), 2_000_000);
        assert_eq!(r.steam_capacity(), 200_000_000);
        assert_eq!(r.insert(WATER, 5_000_000), 2_000_000);
        assert_eq!(r.insert(DEUTERIUM, 1_500), 1_000);
        assert_eq!(r.insert(STEAM, 5), 0, "steam only comes out");
        r.steam = 150_000_000;
        step_rate(&mut r, -2);
        assert_eq!((r.injection_rate, r.water, r.steam), (0, 0, 0), "rate 0 empties water and steam");
        step_rate(&mut r, 10);
        step_rate(&mut r, 10);
        assert_eq!(r.injection_rate, 20);
        for _ in 0..20 {
            step_rate(&mut r, 10);
        }
        assert_eq!(r.injection_rate, MAX_INJECTION);
        r.set_injection_rate(7);
        step_rate(&mut r, 2);
        assert_eq!(r.injection_rate, 8, "kept even");
        assert_eq!(r.extract_energy(5), 0);
    }

    #[test]
    fn logic_adapter_modes() {
        let mut r = Reactor::new(300.0);
        assert!(!adapter_outputs(Logic::Disabled, false, &r, 0));
        assert!(!adapter_outputs(Logic::Ready, false, &r, 0));
        r.plasma = 2.0 * BURN_TEMPERATURE;
        assert!(adapter_outputs(Logic::Ready, false, &r, 0));
        assert!(!adapter_outputs(Logic::Capacity, false, &r, 0));
        r.plasma = 1e9;
        assert!(adapter_outputs(Logic::Capacity, false, &r, 0));
        assert!(adapter_outputs(Logic::Depleted, false, &r, 0), "no fuel at all");
        r.deuterium = 1;
        r.tritium = 1;
        assert!(!adapter_outputs(Logic::Depleted, false, &r, 0), "enough for one injection of 2");
        assert_eq!(Logic::Depleted.next(), Logic::Disabled);
    }

    #[test]
    fn merging_caches() {
        let mut a = Reactor::new(300.0);
        a.plasma = 5e7;
        a.deuterium = 700;
        a.burning = true;
        let mut b = Reactor::new(300.0);
        b.injection_rate = 20;
        b.deuterium = 700;
        b.energy = 10;
        let m = merge(&[a, b]).unwrap();
        assert_eq!((m.plasma, m.deuterium, m.injection_rate, m.energy), (5e7, FUEL_CAPACITY, 20, 10));
        assert!(m.burning);
        assert_eq!(merge(&[]), None);
    }

    #[test]
    fn screen_data_round_trip() {
        let mut r = Reactor::new(300.0);
        r.plasma = 123_456_789.0;
        r.water = 5_000;
        let d = menu_data(&r, &Menu { last_burned: 4, hohlraum: -1, formed: true, ..Menu::default() });
        assert_eq!(crate::dynamic_tank::read_long(&d, DATA_PLASMA), 123_456_789);
        assert_eq!(d[DATA_RATE], 2);
        assert_eq!(d[DATA_BURNED], 4);
        assert_eq!(d[DATA_HOHLRAUM], -1);
        let lines = lines(&d);
        assert!(lines[1].starts_with("Plasma: 123.46 MK"), "{}", lines[1]);
        assert!(lines[8].ends_with("none"));
        assert_eq!(temperature_text(300.0), "300.0 K");
    }
}
