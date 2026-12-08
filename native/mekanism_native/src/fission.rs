//! Fission Reactor (M10): Fission Reactor Casing, Port, Logic Adapter, Reactor
//! Glass, Fission Fuel Assembly and Control Rod Assembly. Host-free simulation
//! logic only, so its tests run in `logic/energy`; nothing here is wired to
//! Horizon yet (the host glue comes after the Horizon pin move, see
//! `docs/sessions/w3-turbine-fission-logic.md`).
//!
//! Ported from Mekanism 26.3 (paths below `src/generators/java/mekanism/generators/common/`
//! unless they start with `src/`):
//! - `content/fission/FissionReactorValidator.java`: casing types, inner
//!   blocks, `postcheck` (assembly columns with one control rod on top, fuel
//!   surface area);
//! - `content/fission/FissionReactorMultiblockData.java`: `tick` (burning fuel,
//!   waste, coolant heating, environment loss, damage and meltdown), boil
//!   efficiency, burn rate limits, capacities, `meltdownHappened`;
//! - `tile/fission/TileEntityFissionReactorLogicAdapter.java`: redstone output modes;
//! - `config/GeneratorsConfig.java` fission section: the default config values;
//! - `src/datagen/main/java/mekanism/common/MekanismDataMapsProvider.java:64`:
//!   sodium as coolant (enthalpy 5, conductivity 1).
//!
//! The cuboid itself is checked by `multiblock::validate` (3..=18 per axis,
//! the `CuboidStructureValidator` default); `layout` is the postcheck.

use std::collections::{BTreeMap, HashSet};

use crate::multiblock::{Cell, Def, Pos, Rules, Structure, Type, MAX_SIZE};

pub const CASING: &str = "mekanismgenerators:fission_reactor_casing";
pub const PORT: &str = "mekanismgenerators:fission_reactor_port";
pub const LOGIC_ADAPTER: &str = "mekanismgenerators:fission_reactor_logic_adapter";
/// Only reactor glass: structural glass refuses reactors (`src/main/java/mekanism/common/tile/multiblock/TileEntityStructuralGlass.java:29`).
pub const GLASS: &str = "mekanismgenerators:reactor_glass";
pub const FUEL_ASSEMBLY: &str = "mekanismgenerators:fission_fuel_assembly";
pub const CONTROL_ROD: &str = "mekanismgenerators:control_rod_assembly";

pub const RULES: Rules =
    Rules { min: 3, max: MAX_SIZE, footprint: None, open_top: false, one_controller: false, interior_blocks: true };

/// `FissionReactorMultiblockData.java:76`.
pub const INVERSE_INSULATION: f64 = 10_000.0;
/// `FissionReactorMultiblockData.java:77`.
pub const INVERSE_CONDUCTION: f64 = 10.0;
/// `FissionReactorMultiblockData.java:79` `waterConductivity`.
pub const WATER_CONDUCTIVITY: f64 = 0.5;
/// `FissionReactorMultiblockData.java:81`: above this the reactor takes damage (K).
pub const MIN_DAMAGE_TEMPERATURE: f64 = 1_200.0;
/// `FissionReactorMultiblockData.java:82`: damage stops growing faster above this (K).
pub const MAX_DAMAGE_TEMPERATURE: f64 = 1_800.0;
/// `FissionReactorMultiblockData.java:83`: 100 % damage.
pub const MAX_DAMAGE: f64 = 100.0;
/// `FissionReactorMultiblockData.java:85`: the meltdown explodes with probability
/// heat x this, rolled on 1 in 10 ticks (`src/main/java/mekanism/common/lib/radiation/Meltdown.java:83`).
pub const EXPLOSION_CHANCE: f64 = 1.0 / 512_000.0;

/// `GeneratorsConfig.java:162` `energyPerFissionFuel`: heat per mB of fuel burned.
pub const ENERGY_PER_FUEL: f64 = 1_000_000.0;
/// `GeneratorsConfig.java:164` `casingHeatCapacity`, per shell block.
pub const CASING_HEAT_CAPACITY: f64 = 1_000.0;
/// `GeneratorsConfig.java:166` `surfaceAreaTarget`.
pub const SURFACE_AREA_TARGET: f64 = 4.0;
/// `GeneratorsConfig.java:168` `defaultBurnRate` (mB/t).
pub const DEFAULT_BURN_RATE: f64 = 0.1;
/// `GeneratorsConfig.java:170` `burnPerAssembly` (mB/t per fuel assembly block).
pub const BURN_PER_ASSEMBLY: i64 = 1;
/// `GeneratorsConfig.java:172` `maxFuelPerAssembly`: fuel (and waste) capacity per fuel assembly block.
pub const FUEL_PER_ASSEMBLY: i64 = 8_000;
/// `GeneratorsConfig.java:175` `cooledCoolantPerTank`: mB per block of volume.
pub const COOLED_COOLANT_PER_VOLUME: i64 = 100_000;
/// `GeneratorsConfig.java:177` `heatedCoolantPerTank`: mB per block of volume.
pub const HEATED_COOLANT_PER_VOLUME: i64 = 1_000_000;
/// `GeneratorsConfig.java:179` `excessWaste`: the logic adapter's critical waste level.
pub const EXCESS_WASTE_RATIO: f64 = 0.9;
/// `GeneratorsConfig.java:183` meltdowns `enabled`.
pub const MELTDOWNS_ENABLED: bool = true;
/// `GeneratorsConfig.java:185` meltdowns `radius`.
pub const MELTDOWN_RADIUS: f32 = 8.0;
/// `GeneratorsConfig.java:187` meltdowns `chance`, scaled by damage / 100 %.
pub const MELTDOWN_CHANCE: f64 = 0.001;
/// `GeneratorsConfig.java:189` meltdowns `radiationMultiplier`.
pub const MELTDOWN_RADIATION_MULTIPLIER: f64 = 50.0;
/// `GeneratorsConfig.java:191` `postMeltdownDamage`: 75 % of `MAX_DAMAGE`.
pub const POST_MELTDOWN_DAMAGE: f64 = 0.75 * MAX_DAMAGE;
/// Radioactivity of nuclear waste (Sv/h per mB), `chemical_attribute_radioactivity`.
pub const WASTE_RADIOACTIVITY: f64 = 0.01;
/// Heat changes smaller than this are ignored (`BasicHeatCapacitor.handleHeat`),
/// the value `generator.rs` and `transmitter.rs` already use.
const HEAT_EPSILON: f64 = 1e-6;

pub const FUEL: &str = "mekanism:chemical/fissile_fuel";
pub const WASTE: &str = "mekanism:chemical/nuclear_waste";
pub const STEAM: &str = "mekanism:chemical/steam";
pub const SODIUM: &str = "mekanism:chemical/sodium";
pub const SUPERHEATED_SODIUM: &str = "mekanism:chemical/superheated_sodium";
pub const WATER: &str = crate::chemicals::WATER;

/// Classify a block for `multiblock::validate` (`FissionReactorValidator.getCasingType`
/// and `validateInner`). The logic adapter (`CasingType.OTHER`) and glass are
/// face-only like ports, so they map to `Cell::Valve`; `layout` tells them apart by id.
/// The members with a block entity, for `multiblocks.rs` (`find`, `is_member`). The shape is
/// read by `classify` (reactor glass is face-only, which `Def::classify` cannot say).
pub const DEF: Def = Def {
    ty: Type::Fission,
    rules: RULES,
    frames: &[CASING],
    plain: &[],
    valves: &[PORT, LOGIC_ADAPTER],
    controllers: &[],
    interior: &[FUEL_ASSEMBLY, CONTROL_ROD],
};

pub fn classify(block: &str) -> Cell {
    match block {
        CASING => Cell::Frame,
        PORT | LOGIC_ADAPTER | GLASS => Cell::Valve,
        FUEL_ASSEMBLY | CONTROL_ROD => Cell::Interior,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" => Cell::Air,
        _ => Cell::Foreign,
    }
}

/// Whether `block` carries the structure's link (has a block entity upstream).
pub fn is_member(block: &str) -> bool {
    matches!(block, CASING | PORT | LOGIC_ADAPTER)
}

/// One fuel column (`FormedAssembly`): its lowest fuel assembly and how many are stacked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assembly {
    pub base: Pos,
    pub height: u32,
}

/// What the postcheck finds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// The whole bounding box (`MultiblockData.setVolume`).
    pub volume: i64,
    /// Casing, ports, logic adapters and glass (`locations`): the heat capacity counts them.
    pub shell_blocks: usize,
    /// Fuel assembly blocks (`fuelAssemblies`).
    pub fuel_assemblies: u32,
    /// Exposed faces of all fuel assembly blocks (`surfaceArea`).
    pub surface_area: u32,
    /// Columns, sorted by (x, z).
    pub assemblies: Vec<Assembly>,
    pub ports: Vec<Pos>,
    pub logic_adapters: Vec<Pos>,
}

impl Layout {
    /// `setAssemblies` (`FissionReactorMultiblockData.java:607`); the waste tank
    /// shares the fuel tank's capacity (`:176`).
    pub fn fuel_capacity(&self) -> i64 {
        self.fuel_assemblies as i64 * FUEL_PER_ASSEMBLY
    }

    /// `setVolume` (`FissionReactorMultiblockData.java:615`).
    pub fn coolant_capacity(&self) -> i64 {
        self.volume * COOLED_COOLANT_PER_VOLUME
    }

    /// `setVolume` (`FissionReactorMultiblockData.java:616`).
    pub fn heated_capacity(&self) -> i64 {
        self.volume * HEATED_COOLANT_PER_VOLUME
    }

    /// `onCreated` (`FissionReactorMultiblockData.java:196`).
    pub fn heat_capacity(&self) -> f64 {
        CASING_HEAT_CAPACITY * self.shell_blocks as f64
    }

    /// `getMaxBurnRate` (`FissionReactorMultiblockData.java:595-597`), mB/t.
    pub fn max_burn_rate(&self) -> i64 {
        self.fuel_assemblies as i64 * BURN_PER_ASSEMBLY
    }

    /// `getBoilEfficiency` (`FissionReactorMultiblockData.java:584-592`).
    pub fn boil_efficiency(&self) -> f64 {
        if self.fuel_assemblies == 0 {
            return 0.0;
        }
        let average = self.surface_area as f64 / self.fuel_assemblies as f64;
        (average / SURFACE_AREA_TARGET).min(1.0)
    }
}

const NEIGHBORS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// `FissionReactorValidator.postcheck` (`FissionReactorValidator.java:60-117`) on
/// a cuboid `multiblock::validate` accepted with `RULES` and `classify`.
pub fn layout(s: &Structure, block_at: &dyn Fn(Pos) -> String) -> Result<Layout, &'static str> {
    // Per (x, z): the fuel assemblies and the control rod.
    let mut columns: BTreeMap<(i32, i32), (Vec<i32>, Option<i32>)> = BTreeMap::new();
    let mut fuel: HashSet<Pos> = HashSet::new();
    let mut surface_area = 0u32;
    for &p in &s.interior {
        match block_at(p).as_str() {
            FUEL_ASSEMBLY => {
                columns.entry((p[0], p[2])).or_default().0.push(p[1]);
                // :79-86 six faces, two fewer for each neighbour already counted.
                surface_area += 6;
                for d in NEIGHBORS {
                    if fuel.contains(&[p[0] + d[0], p[1] + d[1], p[2] + d[2]]) {
                        surface_area -= 2;
                    }
                }
                fuel.insert(p);
            }
            CONTROL_ROD => {
                let rod = &mut columns.entry((p[0], p[2])).or_default().1;
                if rod.is_some() {
                    return Err("extra control rod");
                }
                *rod = Some(p[1]);
            }
            _ => {}
        }
    }
    if columns.is_empty() {
        return Err("missing fuel assembly");
    }
    // :133-152 every column: fuel stacked without gaps, the control rod right on top.
    let mut assemblies = Vec::new();
    for (&(x, z), (ys, rod)) in &mut columns {
        let Some(rod) = *rod else { return Err("fuel column without control rod") };
        if ys.is_empty() {
            return Err("control rod without fuel assembly");
        }
        ys.sort_unstable();
        if ys.windows(2).any(|w| w[1] != w[0] + 1) {
            return Err("fuel assemblies not contiguous");
        }
        if rod != ys[ys.len() - 1] + 1 {
            return Err("control rod not on top of the fuel");
        }
        assemblies.push(Assembly { base: [x, ys[0], z], height: ys.len() as u32 });
    }
    let mut ports = Vec::new();
    let mut logic_adapters = Vec::new();
    for &p in &s.valves {
        match block_at(p).as_str() {
            PORT => ports.push(p),
            LOGIC_ADAPTER => logic_adapters.push(p),
            _ => {}
        }
    }
    Ok(Layout {
        volume: s.volume(),
        shell_blocks: s.shell.len(),
        fuel_assemblies: fuel.len() as u32,
        surface_area,
        assemblies,
        ports,
        logic_adapters,
    })
}

/// A cooled coolant (`CooledCoolant`) and what it turns into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coolant {
    /// Water (fluid) to steam.
    Water,
    /// Sodium (chemical) to superheated sodium.
    Sodium,
}

impl Coolant {
    pub fn of(id: &str) -> Option<Coolant> {
        match id {
            WATER => Some(Coolant::Water),
            SODIUM => Some(Coolant::Sodium),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Coolant::Water => WATER,
            Coolant::Sodium => SODIUM,
        }
    }

    pub fn heated_id(self) -> &'static str {
        match self {
            Coolant::Water => STEAM,
            Coolant::Sodium => SUPERHEATED_SODIUM,
        }
    }

    /// Heat per mB heated: water `getWaterThermalEnthalpy / getSteamEnergyEfficiency`
    /// (10 / 0.2, `FissionReactorMultiblockData.java:450`), sodium 5.
    pub fn enthalpy(self) -> f64 {
        match self {
            Coolant::Water => crate::boiler::WATER_ENTHALPY / crate::boiler::STEAM_EFFICIENCY,
            Coolant::Sodium => 5.0,
        }
    }

    /// Water `waterConductivity` (`:449`), sodium 1.
    pub fn conductivity(self) -> f64 {
        match self {
            Coolant::Water => WATER_CONDUCTIVITY,
            Coolant::Sodium => 1.0,
        }
    }
}

/// The reactor's shared state (what the master keeps).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reactor {
    pub heat: f64,
    pub heat_capacity: f64,
    /// `biomeAmbientTemp`: the average ambient temperature over the structure (K).
    pub ambient: f64,
    /// Cooled coolant (mB) and which one; one merged tank (`MergedTank`).
    pub coolant: i64,
    pub coolant_kind: Coolant,
    pub fuel: i64,
    /// Heated coolant (mB): steam or superheated sodium.
    pub heated: i64,
    pub heated_kind: Coolant,
    pub waste: i64,
    pub damage: f64,
    /// Burn rate the player set (mB/t).
    pub rate_limit: f64,
    pub burn_remaining: f64,
    pub partial_waste: f64,
    pub active: bool,
    /// Stopped after a meltdown was avoided (meltdowns disabled) until it is safe again.
    pub force_disable: bool,
}

impl Reactor {
    /// A freshly formed reactor: heat at the ambient temperature (`BasicHeatCapacitor.getHeat`).
    pub fn new(l: &Layout, ambient: f64) -> Reactor {
        Reactor {
            heat: l.heat_capacity() * ambient,
            heat_capacity: l.heat_capacity(),
            ambient,
            coolant: 0,
            coolant_kind: Coolant::Water,
            fuel: 0,
            heated: 0,
            heated_kind: Coolant::Water,
            waste: 0,
            damage: 0.0,
            rate_limit: DEFAULT_BURN_RATE,
            burn_remaining: 0.0,
            partial_waste: 0.0,
            active: false,
            force_disable: false,
        }
    }

    pub fn temperature(&self) -> f64 {
        if self.heat_capacity > 0.0 { self.heat / self.heat_capacity } else { 0.0 }
    }

    /// `BasicHeatCapacitor.handleHeat`.
    fn handle_heat(&mut self, transfer: f64) {
        if transfer.abs() > HEAT_EPSILON {
            self.heat = (self.heat + transfer).max(0.0);
        }
    }

    /// `setActive` (`FissionReactorMultiblockData.java:567-573`): never on while force-disabled.
    pub fn set_active(&mut self, active: bool) {
        if !active || !self.force_disable {
            self.active = active;
        }
    }

    /// `setForceDisable` (`FissionReactorMultiblockData.java:546-555`).
    fn set_force_disable(&mut self, force_disable: bool) {
        if self.force_disable != force_disable {
            self.force_disable = force_disable;
            if force_disable {
                self.set_active(false);
            }
        }
    }

    /// `setRateLimit` (`FissionReactorMultiblockData.java:625-631`).
    pub fn set_rate_limit(&mut self, l: &Layout, rate: f64) {
        self.rate_limit = rate.clamp(0.0, l.max_burn_rate() as f64);
    }

    /// Fill the coolant tank (a port in input mode). The merged tank holds one
    /// coolant at a time. Returns what fit.
    pub fn insert_coolant(&mut self, l: &Layout, kind: Coolant, amount: i64) -> i64 {
        if self.coolant > 0 && self.coolant_kind != kind {
            return 0;
        }
        let fit = amount.clamp(0, (l.coolant_capacity() - self.coolant).max(0));
        if fit > 0 {
            self.coolant_kind = kind;
            self.coolant += fit;
        }
        fit
    }

    /// Fill the fuel tank. Returns what fit.
    pub fn insert_fuel(&mut self, l: &Layout, amount: i64) -> i64 {
        let fit = amount.clamp(0, (l.fuel_capacity() - self.fuel).max(0));
        self.fuel += fit;
        fit
    }

    /// Take heated coolant (a port in `OUTPUT_COOLANT` mode).
    pub fn extract_heated(&mut self, amount: i64) -> i64 {
        let taken = amount.clamp(0, self.heated);
        self.heated -= taken;
        taken
    }

    /// Take waste (a port in `OUTPUT_WASTE` mode).
    pub fn extract_waste(&mut self, amount: i64) -> i64 {
        let taken = amount.clamp(0, self.waste);
        self.waste -= taken;
        taken
    }

    /// `getDamagePercent` (`FissionReactorMultiblockData.java:600-602`).
    pub fn damage_percent(&self) -> i64 {
        ((self.damage / MAX_DAMAGE) * 100.0).round() as i64
    }

    /// Radioactivity of the waste in the tank and in limbo (`getWasteTankRadioactivity`,
    /// `FissionReactorMultiblockData.java:401-421`), Sv/h.
    pub fn waste_radioactivity(&self) -> f64 {
        WASTE_RADIOACTIVITY * (self.waste as f64 + self.partial_waste)
    }

    /// The dose a burning reactor gives living entities inside it
    /// (`radiateEntities`, `FissionReactorMultiblockData.java:529-544`): the host
    /// applies it on 1 in 20 ticks to entities in the inner box, when it is above
    /// the radiation baseline.
    pub fn hot_zone_dose(&self, last_burn_rate: f64) -> f64 {
        last_burn_rate + self.waste_radioactivity() / 3_600.0
    }

    /// `meltdownHappened` (`FissionReactorMultiblockData.java:365-398`), once the
    /// meltdown's explosion went off. With global radiation on, the waste tank is
    /// emptied and its radiation returned, to release at the structure's center
    /// (only the waste counts: fissile fuel, water and sodium are not radioactive);
    /// with it off, the waste stays.
    pub fn meltdown_happened(&mut self, radiation_enabled: bool) -> f64 {
        let mut radiation = 0.0;
        if radiation_enabled {
            radiation = self.waste_radioactivity() * MELTDOWN_RADIATION_MULTIPLIER;
            self.waste = 0;
        }
        self.heated = 0;
        self.active = false;
        self.damage = POST_MELTDOWN_DAMAGE;
        self.burn_remaining = 0.0;
        self.partial_waste = 0.0;
        self.heat = (self.heat_capacity * self.ambient).max(0.0);
        radiation
    }
}

/// A meltdown to start (`createMeltdown`, `FissionReactorMultiblockData.java:359-362`):
/// the host's meltdown handler explodes the structure's bounds with this heat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meltdown {
    pub heat: f64,
    pub explosion_chance: f64,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tick {
    /// `lastBurnRate` (mB/t).
    pub burn_rate: f64,
    /// `lastBoilRate` (mB/t of coolant heated).
    pub boil_rate: i64,
    /// `lastEnvironmentLoss` (K).
    pub environment_loss: f64,
    /// Radiation of the waste that did not fit (Sv), to release at the center
    /// when global radiation is on (`:513-519`).
    pub radiation: f64,
    pub meltdown: Option<Meltdown>,
}

/// One `FissionReactorMultiblockData.tick` (`FissionReactorMultiblockData.java:200-248`)
/// without the emitting: the host then gives heated coolant to handlers next to
/// ports in `OUTPUT_COOLANT` mode and waste to those in `OUTPUT_WASTE` mode
/// (upstream emits between the coolant step and the environment loss; neither
/// reads the tanks emitted from). `roll` is a random number in `[0, 1)` for the
/// meltdown chance.
pub fn tick(r: &mut Reactor, l: &Layout, roll: f64) -> Tick {
    let mut out = Tick::default();
    if r.active {
        burn(r, l, &mut out);
    }
    handle_coolant(r, l, &mut out);
    // :227 `simulateEnvironment` (:278-283).
    let inverse = crate::generator::AIR_INVERSE_COEFFICIENT + (INVERSE_INSULATION + INVERSE_CONDUCTION);
    let t = (r.temperature() - r.ambient) / inverse;
    r.handle_heat(-t * r.heat_capacity);
    out.environment_loss = t.max(0.0);
    out.meltdown = handle_damage(r, roll, MELTDOWNS_ENABLED);
    out
}

/// `burnFuel` (`FissionReactorMultiblockData.java:496-527`).
fn burn(r: &mut Reactor, l: &Layout, out: &mut Tick) {
    let mut stored = r.fuel as f64 + r.burn_remaining;
    let to_burn = r.rate_limit.min(stored).min(l.max_burn_rate() as f64);
    stored -= to_burn;
    r.fuel = (stored as i64).min(l.fuel_capacity());
    r.burn_remaining = stored % 1.0;
    r.handle_heat(to_burn * ENERGY_PER_FUEL);
    r.partial_waste += to_burn;
    let new_waste = r.partial_waste.floor() as i64;
    if new_waste > 0 {
        r.partial_waste %= 1.0;
        let fit = new_waste.min((l.fuel_capacity() - r.waste).max(0));
        r.waste += fit;
        out.radiation = (new_waste - fit) as f64 * WASTE_RADIOACTIVITY;
    }
    out.burn_rate = to_burn;
}

/// `handleCoolant` (`FissionReactorMultiblockData.java:436-486`).
fn handle_coolant(r: &mut Reactor, l: &Layout, out: &mut Tick) {
    if r.coolant <= 0 {
        return;
    }
    let kind = r.coolant_kind;
    let heat = l.boil_efficiency() * (r.heat - crate::boiler::BOIL_TEMP * r.heat_capacity);
    let case_heat = heat * kind.conductivity();
    let boil = ((case_heat / kind.enthalpy()) as i32).clamp(0, r.coolant.min(i32::MAX as i64) as i32) as i64;
    if boil > 0 {
        r.coolant -= boil;
        // :476 heated coolant that does not fit (or is the other kind) is vented.
        if r.heated == 0 || r.heated_kind == kind {
            r.heated_kind = kind;
            r.heated += boil.min((l.heated_capacity() - r.heated).max(0));
        }
        r.handle_heat(-(boil as f64 * kind.enthalpy()));
        out.boil_rate = boil;
    }
}

/// `handleDamage` (`FissionReactorMultiblockData.java:325-357`).
fn handle_damage(r: &mut Reactor, roll: f64, meltdowns: bool) -> Option<Meltdown> {
    let temp = r.temperature();
    if temp > MIN_DAMAGE_TEMPERATURE {
        r.damage += temp.min(MAX_DAMAGE_TEMPERATURE) / (MIN_DAMAGE_TEMPERATURE * 10.0);
    } else {
        let repair = (MIN_DAMAGE_TEMPERATURE - temp) / (MIN_DAMAGE_TEMPERATURE * 100.0);
        r.damage = (r.damage - repair).max(0.0);
    }
    let meltdown = Meltdown { heat: r.heat, explosion_chance: EXPLOSION_CHANCE, radius: MELTDOWN_RADIUS };
    if r.damage >= MAX_DAMAGE && temp >= MIN_DAMAGE_TEMPERATURE {
        if r.force_disable && meltdowns {
            r.set_force_disable(false);
            return Some(meltdown);
        } else if roll < (r.damage / MAX_DAMAGE) * MELTDOWN_CHANCE {
            if meltdowns {
                return Some(meltdown);
            }
            r.set_force_disable(true);
        }
    } else if r.damage < MAX_DAMAGE && temp < MIN_DAMAGE_TEMPERATURE {
        r.set_force_disable(false);
    }
    None
}

impl Logic {
    pub const ALL: [Logic; 6] =
        [Logic::Disabled, Logic::Activation, Logic::Temperature, Logic::CriticalWasteLevel, Logic::Damaged, Logic::Depleted];

    pub fn index(self) -> i32 {
        Logic::ALL.iter().position(|&l| l == self).unwrap_or(0) as i32
    }

    pub fn from_index(i: i32) -> Logic {
        usize::try_from(i).ok().and_then(|i| Logic::ALL.get(i).copied()).unwrap_or_default()
    }

    /// The next mode (the adapter's mode buttons cycle through `VALUES`).
    pub fn next(self) -> Logic {
        Logic::from_index((self.index() + 1) % Logic::ALL.len() as i32)
    }

    /// `GeneratorsLang.REACTOR_LOGIC_*`.
    pub fn name(self) -> &'static str {
        match self {
            Logic::Disabled => "Disabled",
            Logic::Activation => "Activation",
            Logic::Temperature => "Temperature",
            Logic::CriticalWasteLevel => "Critical Waste Level",
            Logic::Damaged => "Damaged",
            Logic::Depleted => "Depleted",
        }
    }
}

/// `FissionPortMode`, the port's block state `mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PortMode {
    #[default]
    Input,
    OutputWaste,
    OutputCoolant,
}

impl PortMode {
    pub const ALL: [PortMode; 3] = [PortMode::Input, PortMode::OutputWaste, PortMode::OutputCoolant];

    /// The block state value (`AttributeStateFissionPortMode`).
    pub fn state(self) -> &'static str {
        match self {
            PortMode::Input => "input",
            PortMode::OutputWaste => "output_waste",
            PortMode::OutputCoolant => "output_coolant",
        }
    }

    pub fn from_state(v: Option<&str>) -> PortMode {
        PortMode::ALL.into_iter().find(|m| Some(m.state()) == v).unwrap_or_default()
    }

    pub fn index(self) -> i32 {
        PortMode::ALL.iter().position(|&m| m == self).unwrap_or(0) as i32
    }

    pub fn from_index(i: i32) -> PortMode {
        usize::try_from(i).ok().and_then(|i| PortMode::ALL.get(i).copied()).unwrap_or_default()
    }

    /// `FissionPortMode.getNext` (the order of the enum: input, output waste, output coolant).
    pub fn next(self) -> PortMode {
        PortMode::from_index((self.index() + 1) % PortMode::ALL.len() as i32)
    }

    pub fn name(self) -> &'static str {
        match self {
            PortMode::Input => "Input",
            PortMode::OutputWaste => "Output Waste",
            PortMode::OutputCoolant => "Output Coolant",
        }
    }
}

impl Reactor {
    /// A structure formed again around a cache (or re-validated): the heat follows a new heat
    /// capacity (`BasicHeatCapacitor.updateHeatAndCapacity`) and the contents fit the new tanks.
    pub fn clamp_to(&mut self, l: &Layout) {
        let capacity = l.heat_capacity();
        if self.heat_capacity != capacity {
            self.heat = crate::boiler::resize_heat(self.heat, self.heat_capacity, capacity, self.ambient);
            self.heat_capacity = capacity;
        }
        self.coolant = self.coolant.clamp(0, l.coolant_capacity());
        self.fuel = self.fuel.clamp(0, l.fuel_capacity());
        self.waste = self.waste.clamp(0, l.fuel_capacity());
        self.heated = self.heated.clamp(0, l.heated_capacity());
        self.rate_limit = self.rate_limit.clamp(0.0, l.max_burn_rate() as f64);
    }
}

/// What the reactor screens show (`GuiFissionReactor`, `GuiFissionReactorStats`, the port and
/// logic adapter screens). Longs take three ints; rates are thousandths of a mB.
pub const DATA_TEMPERATURE: usize = 0;
pub const DATA_DAMAGE: usize = 3;
pub const DATA_BURN: usize = 4;
pub const DATA_RATE_LIMIT: usize = 5;
pub const DATA_MAX_BURN: usize = 6;
pub const DATA_COOLANT: usize = 7;
pub const DATA_COOLANT_CAPACITY: usize = 10;
pub const DATA_COOLANT_KIND: usize = 13;
pub const DATA_FUEL: usize = 14;
pub const DATA_FUEL_CAPACITY: usize = 17;
pub const DATA_HEATED: usize = 20;
pub const DATA_HEATED_CAPACITY: usize = 23;
pub const DATA_HEATED_KIND: usize = 26;
pub const DATA_WASTE: usize = 27;
pub const DATA_BOIL: usize = 30;
pub const DATA_ACTIVE: usize = 33;
pub const DATA_FORCE_DISABLED: usize = 34;
pub const DATA_PORT_MODE: usize = 35;
pub const DATA_LOGIC: usize = 36;
pub const DATA_LOGIC_STATUS: usize = 37;
pub const DATA_ASSEMBLIES: usize = 38;
pub const DATA_EFFICIENCY: usize = 39;
pub const DATA_FORMED: usize = 40;
pub const DATA_LEN: usize = 41;

/// What one screen needs besides the reactor: the last tick's rates and the member's own modes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Menu {
    pub burn_rate: f64,
    pub boil_rate: i64,
    pub port: PortMode,
    pub logic: Logic,
    pub logic_status: bool,
    pub formed: bool,
}

fn milli(v: f64) -> i32 {
    (v * 1_000.0).round().clamp(0.0, i32::MAX as f64) as i32
}

pub fn menu_data(r: &Reactor, l: &Layout, m: &Menu) -> [i32; DATA_LEN] {
    use crate::dynamic_tank::encode_long as e;
    let mut d = [0; DATA_LEN];
    let longs = [
        (DATA_TEMPERATURE, r.temperature().round() as i64),
        (DATA_COOLANT, r.coolant),
        (DATA_COOLANT_CAPACITY, l.coolant_capacity()),
        (DATA_FUEL, r.fuel),
        (DATA_FUEL_CAPACITY, l.fuel_capacity()),
        (DATA_HEATED, r.heated),
        (DATA_HEATED_CAPACITY, l.heated_capacity()),
        (DATA_WASTE, r.waste),
        (DATA_BOIL, m.boil_rate),
    ];
    for (at, v) in longs {
        d[at..at + 3].copy_from_slice(&e(v));
    }
    d[DATA_DAMAGE] = r.damage_percent().clamp(0, i32::MAX as i64) as i32;
    d[DATA_BURN] = milli(m.burn_rate);
    d[DATA_RATE_LIMIT] = milli(r.rate_limit);
    d[DATA_MAX_BURN] = l.max_burn_rate().min(i32::MAX as i64) as i32;
    d[DATA_COOLANT_KIND] = (r.coolant_kind == Coolant::Sodium) as i32;
    d[DATA_HEATED_KIND] = (r.heated_kind == Coolant::Sodium) as i32;
    d[DATA_ACTIVE] = r.active as i32;
    d[DATA_FORCE_DISABLED] = r.force_disable as i32;
    d[DATA_PORT_MODE] = m.port.index();
    d[DATA_LOGIC] = m.logic.index();
    d[DATA_LOGIC_STATUS] = m.logic_status as i32;
    d[DATA_ASSEMBLIES] = l.fuel_assemblies.min(0xFFFF) as i32;
    d[DATA_EFFICIENCY] = milli(l.boil_efficiency());
    d[DATA_FORMED] = m.formed as i32;
    d
}

/// The screen's text lines (upstream's gauges and stats as text).
pub fn lines(data: &[i32]) -> Vec<String> {
    let l = |at| crate::dynamic_tank::read_long(data, at);
    let int = |at: usize| data.get(at).copied().unwrap_or(0);
    let amount = crate::dynamic_tank::amount_text;
    let rate = |at: usize| format!("{:.3}", int(at).max(0) as f64 / 1_000.0);
    let status = if int(DATA_ACTIVE) != 0 {
        "Active"
    } else if int(DATA_FORCE_DISABLED) != 0 {
        "Disabled (damage)"
    } else {
        "Inactive"
    };
    let (coolant, heated) = if int(DATA_COOLANT_KIND) != 0 { ("Sodium", "Superheated Sodium") } else { ("Water", "Steam") };
    let heated = if int(DATA_HEATED_KIND) != 0 { "Superheated Sodium" } else if l(DATA_HEATED) > 0 { "Steam" } else { heated };
    vec![
        format!("Status: {status}  Damage: {} %", int(DATA_DAMAGE)),
        format!("Temp: {} K  Assemblies: {}", l(DATA_TEMPERATURE), int(DATA_ASSEMBLIES)),
        format!("Burn: {} / {} mB/t  Max: {}", rate(DATA_BURN), rate(DATA_RATE_LIMIT), int(DATA_MAX_BURN)),
        format!("Fuel: {} / {}", amount(l(DATA_FUEL)), amount(l(DATA_FUEL_CAPACITY))),
        format!("Waste: {} / {}", amount(l(DATA_WASTE)), amount(l(DATA_FUEL_CAPACITY))),
        format!("{coolant}: {} / {}", amount(l(DATA_COOLANT)), amount(l(DATA_COOLANT_CAPACITY))),
        format!("{heated}: {} / {}", amount(l(DATA_HEATED)), amount(l(DATA_HEATED_CAPACITY))),
        format!("Boil: {} mB/t  Efficiency: {} %", l(DATA_BOIL), (int(DATA_EFFICIENCY) + 5) / 10),
    ]
}

/// Buttons of the reactor screens (upstream: Activate, SCRAM and a burn rate text field on the
/// controller screen; the port and the adapter change mode by their own controls).
pub const BUTTON_ACTIVATE: i32 = 240;
pub const BUTTON_SCRAM: i32 = 241;
/// Burn rate steps in thousandths of a mB/t (they replace the text field).
pub const BUTTON_RATE: [(i32, i32); 4] = [(242, -1_000), (243, -100), (244, 100), (245, 1_000)];
pub const BUTTON_PORT_MODE: i32 = 246;
pub const BUTTON_LOGIC_MODE: i32 = 247;
pub const ACTIVATE_RECT: [f32; 4] = [8.0, 100.0, 48.0, 14.0];
pub const SCRAM_RECT: [f32; 4] = [58.0, 100.0, 36.0, 14.0];
pub const RATE_RECTS: [[f32; 4]; 4] =
    [[96.0, 100.0, 18.0, 14.0], [114.0, 100.0, 18.0, 14.0], [132.0, 100.0, 18.0, 14.0], [150.0, 100.0, 18.0, 14.0]];
pub const RATE_LABELS: [&str; 4] = ["-1", "-.1", "+.1", "+1"];
pub const MODE_RECT: [f32; 4] = [8.0, 118.0, 160.0, 14.0];

/// A new rate limit after a step button (`setRateLimit` clamps it to 0..max).
pub fn step_rate(r: &mut Reactor, l: &Layout, step_milli: i32) {
    let next = (r.rate_limit * 1_000.0).round() + step_milli as f64;
    r.set_rate_limit(l, next / 1_000.0);
}

/// `FissionReactorLogic`: what a logic adapter reacts to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Logic {
    /// A new adapter does nothing (`FissionReactorLogic.DISABLED`, the default).
    #[default]
    Disabled,
    /// Redstone in turns the reactor on (`ACTIVATION`): an input, never an output.
    Activation,
    Temperature,
    CriticalWasteLevel,
    Damaged,
    Depleted,
}

/// Whether a logic adapter outputs redstone (`getStatusServer`,
/// `TileEntityFissionReactorLogicAdapter.java:108-141`).
pub fn adapter_outputs(logic: Logic, r: &Reactor, l: &Layout) -> bool {
    match logic {
        Logic::Disabled | Logic::Activation => false,
        Logic::Temperature => r.temperature() >= MIN_DAMAGE_TEMPERATURE,
        Logic::CriticalWasteLevel => r.waste >= (l.fuel_capacity() as f64 * EXCESS_WASTE_RATIO) as i64,
        Logic::Damaged => r.damage >= MAX_DAMAGE,
        Logic::Depleted => r.fuel == 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::multiblock::{validate, Outcome};
    use std::collections::HashMap;

    struct World(HashMap<Pos, &'static str>);

    impl World {
        /// An `n` x `h` x `n` casing shell from the origin with a port.
        fn shell(n: i32, h: i32) -> World {
            let mut b = HashMap::new();
            for x in 0..n {
                for y in 0..h {
                    for z in 0..n {
                        let wall = x == 0 || y == 0 || z == 0 || x == n - 1 || y == h - 1 || z == n - 1;
                        b.insert([x, y, z], if wall { CASING } else { "minecraft:air" });
                    }
                }
            }
            b.insert([0, 1, 1], PORT);
            World(b)
        }

        /// A fuel column at (x, z) from y 1 with `fuel` assemblies and a rod on top.
        fn column(&mut self, x: i32, z: i32, fuel: i32) {
            for y in 1..=fuel {
                self.0.insert([x, y, z], FUEL_ASSEMBLY);
            }
            self.0.insert([x, fuel + 1, z], CONTROL_ROD);
        }

        fn block(&self, p: Pos) -> String {
            self.0.get(&p).copied().unwrap_or("minecraft:stone").to_string()
        }

        fn check(&self) -> Result<Layout, &'static str> {
            let s = match validate([0, 0, 0], &RULES, &mut |p| classify(&self.block(p))) {
                Outcome::Formed(s) => s,
                Outcome::Invalid(why) => return Err(why),
                Outcome::Unloaded => return Err("unloaded"),
            };
            layout(&s, &|p| self.block(p))
        }
    }

    #[test]
    fn forms_with_columns() {
        let mut w = World::shell(5, 6);
        w.column(1, 1, 3);
        w.column(2, 1, 3);
        w.0.insert([0, 2, 2], LOGIC_ADAPTER);
        w.0.insert([2, 2, 0], GLASS);
        let l = w.check().unwrap();
        assert_eq!(l.volume, 150);
        assert_eq!(l.shell_blocks, 150 - 3 * 4 * 3);
        assert_eq!(l.fuel_assemblies, 6);
        // Two 3-high columns side by side: 6 x 6 faces, 2 vertical joins per column, 3 side joins.
        assert_eq!(l.surface_area, 36 - 2 * (2 + 2 + 3));
        assert_eq!(l.assemblies, vec![Assembly { base: [1, 1, 1], height: 3 }, Assembly { base: [2, 1, 1], height: 3 }]);
        assert_eq!(l.ports, vec![[0, 1, 1]]);
        assert_eq!(l.logic_adapters, vec![[0, 2, 2]]);
        assert_eq!(l.fuel_capacity(), 48_000);
        assert_eq!(l.max_burn_rate(), 6);
        assert_eq!(l.coolant_capacity(), 15_000_000);
        assert_eq!(l.heated_capacity(), 150_000_000);
        assert_eq!(l.heat_capacity(), 1_000.0 * l.shell_blocks as f64);
        assert!((l.boil_efficiency() - 22.0 / 6.0 / 4.0).abs() < 1e-12);
    }

    #[test]
    fn single_assembly_is_fully_efficient() {
        let mut w = World::shell(3, 4);
        w.column(1, 1, 1);
        let l = w.check().unwrap();
        assert_eq!((l.fuel_assemblies, l.surface_area), (1, 6));
        assert_eq!(l.boil_efficiency(), 1.0);
    }

    #[test]
    fn rejects_bad_columns() {
        assert_eq!(World::shell(5, 5).check(), Err("missing fuel assembly"));

        let mut w = World::shell(5, 6);
        w.0.insert([1, 1, 1], FUEL_ASSEMBLY);
        assert_eq!(w.check(), Err("fuel column without control rod"));

        let mut w = World::shell(5, 6);
        w.0.insert([1, 3, 1], CONTROL_ROD);
        assert_eq!(w.check(), Err("control rod without fuel assembly"));

        let mut w = World::shell(5, 6);
        w.column(1, 1, 3);
        w.0.insert([1, 2, 1], "minecraft:air");
        assert_eq!(w.check(), Err("fuel assemblies not contiguous"));

        let mut w = World::shell(5, 6);
        w.column(1, 1, 2);
        w.0.insert([1, 3, 1], "minecraft:air");
        w.0.insert([1, 4, 1], CONTROL_ROD);
        assert_eq!(w.check(), Err("control rod not on top of the fuel"));

        let mut w = World::shell(5, 7);
        w.column(1, 1, 2);
        w.0.insert([1, 4, 1], CONTROL_ROD);
        assert_eq!(w.check(), Err("extra control rod"));

        // Structural glass refuses reactors; reactor glass on an edge fails too.
        let mut w = World::shell(5, 6);
        w.column(1, 1, 1);
        w.0.insert([2, 2, 0], "mekanism:structural_glass");
        assert_eq!(w.check(), Err("wall must be frame or valve"));
        let mut w = World::shell(5, 6);
        w.column(1, 1, 1);
        w.0.insert([0, 2, 0], GLASS);
        assert_eq!(w.check(), Err("edge must be frame"));
    }

    fn layout_1() -> Layout {
        // 5 x 5 x 5, one 1-high assembly (efficiency 1).
        Layout { volume: 125, shell_blocks: 98, fuel_assemblies: 1, surface_area: 6, assemblies: vec![], ports: vec![], logic_adapters: vec![] }
    }

    #[test]
    fn burning_heats_and_makes_waste() {
        let l = Layout { fuel_assemblies: 4, surface_area: 24, ..layout_1() };
        let mut r = Reactor::new(&l, 300.0);
        r.insert_fuel(&l, 10);
        r.set_rate_limit(&l, 2.5);
        r.set_active(true);
        let heat_before = r.heat;
        let out = tick(&mut r, &l, 1.0);
        assert_eq!(out.burn_rate, 2.5);
        assert_eq!(r.fuel, 7);
        assert!((r.burn_remaining - 0.5).abs() < 1e-12);
        assert_eq!(r.waste, 2);
        assert!((r.partial_waste - 0.5).abs() < 1e-12);
        // Heat: + 2.5 M from the fuel, then the environment loss.
        let t = (heat_before + 2_500_000.0) / r.heat_capacity;
        let loss = (t - 300.0) / (10_000.0 + 10_000.0 + 10.0);
        assert!((out.environment_loss - loss).abs() < 1e-9);
        assert!((r.heat - (heat_before + 2_500_000.0 - loss * r.heat_capacity)).abs() < 1e-3);
        // The next tick uses up the remaining half.
        let out = tick(&mut r, &l, 1.0);
        assert_eq!(out.burn_rate, 2.5);
        assert_eq!((r.fuel, r.burn_remaining), (5, 0.0));
        assert_eq!((r.waste, r.partial_waste), (5, 0.0));
    }

    #[test]
    fn burn_rate_limits() {
        let l = layout_1();
        let mut r = Reactor::new(&l, 300.0);
        assert_eq!(r.rate_limit, 0.1);
        r.set_rate_limit(&l, 50.0);
        assert_eq!(r.rate_limit, 1.0);
        r.set_rate_limit(&l, -1.0);
        assert_eq!(r.rate_limit, 0.0);
        // Inactive: nothing burns.
        r.insert_fuel(&l, 100);
        r.set_rate_limit(&l, 1.0);
        assert_eq!(tick(&mut r, &l, 1.0).burn_rate, 0.0);
        assert_eq!(r.fuel, 100);
        // Fuel capacity 8 B per assembly.
        assert_eq!(r.insert_fuel(&l, 10_000), 7_900);
    }

    #[test]
    fn full_waste_tank_radiates() {
        let l = layout_1();
        let mut r = Reactor::new(&l, 300.0);
        r.insert_fuel(&l, 10);
        r.waste = l.fuel_capacity();
        r.set_rate_limit(&l, 1.0);
        r.set_active(true);
        let out = tick(&mut r, &l, 1.0);
        assert_eq!(out.radiation, 0.01);
        assert_eq!(r.waste, l.fuel_capacity());
    }

    #[test]
    fn water_boils_into_steam() {
        let l = layout_1();
        let mut r = Reactor::new(&l, 300.0);
        r.heat = 500.0 * r.heat_capacity;
        assert_eq!(r.insert_coolant(&l, Coolant::Water, 1_000_000), 1_000_000);
        let heat = r.heat;
        let out = tick(&mut r, &l, 1.0);
        // (500 - 373.15) K x capacity x 0.5 / 50 per mB.
        let boil = ((heat - 373.15 * r.heat_capacity) * 0.5 / 50.0) as i64;
        assert_eq!(out.boil_rate, boil);
        assert_eq!((r.coolant, r.heated, r.heated_kind), (1_000_000 - boil, boil, Coolant::Water));
        assert_eq!(Coolant::Water.heated_id(), STEAM);
        // Water's conductivity 0.5 takes half the heat above the boiling point.
        let after_boil = heat - boil as f64 * 50.0;
        assert!((after_boil / r.heat_capacity - (373.15 + 0.5 * (500.0 - 373.15))).abs() < 0.01);
    }

    #[test]
    fn sodium_cools_harder_and_kinds_do_not_mix() {
        let l = layout_1();
        let mut r = Reactor::new(&l, 300.0);
        r.heat = 400.0 * r.heat_capacity;
        r.insert_coolant(&l, Coolant::Sodium, 10_000_000);
        assert_eq!(r.insert_coolant(&l, Coolant::Water, 5), 0);
        let heat = r.heat;
        let out = tick(&mut r, &l, 1.0);
        assert_eq!(out.boil_rate, ((heat - 373.15 * r.heat_capacity) / 5.0) as i64);
        assert_eq!(r.heated_kind, Coolant::Sodium);
        // Heated coolant of the other kind is vented, the coolant still used.
        let mut r = Reactor::new(&l, 300.0);
        r.heat = 400.0 * r.heat_capacity;
        r.heated = 7;
        r.heated_kind = Coolant::Water;
        r.insert_coolant(&l, Coolant::Sodium, 1_000);
        let out = tick(&mut r, &l, 1.0);
        assert_eq!(out.boil_rate, 1_000);
        assert_eq!((r.coolant, r.heated), (0, 7));
    }

    #[test]
    fn cold_reactor_does_not_boil() {
        let l = layout_1();
        let mut r = Reactor::new(&l, 300.0);
        r.insert_coolant(&l, Coolant::Water, 1_000);
        assert_eq!(tick(&mut r, &l, 1.0).boil_rate, 0);
        assert_eq!(r.coolant, 1_000);
    }

    #[test]
    fn damage_grows_and_repairs() {
        let l = layout_1();
        let mut r = Reactor::new(&l, 300.0);
        r.heat = 2_000.0 * r.heat_capacity;
        assert_eq!(handle_damage(&mut r, 1.0, true), None);
        assert!((r.damage - 1_800.0 / 12_000.0).abs() < 1e-12);
        r.heat = 600.0 * r.heat_capacity;
        r.damage = 1.0;
        handle_damage(&mut r, 1.0, true);
        assert!((r.damage - (1.0 - 600.0 / 120_000.0)).abs() < 1e-12);
        r.damage = 0.001;
        handle_damage(&mut r, 1.0, true);
        assert_eq!(r.damage, 0.0);
        assert_eq!(r.damage_percent(), 0);
    }

    #[test]
    fn meltdown_by_chance() {
        let l = layout_1();
        let mut r = Reactor::new(&l, 300.0);
        r.heat = 1_500.0 * r.heat_capacity;
        r.damage = 100.0;
        // Chance (damage / 100) x 0.001: a roll above it, nothing.
        assert_eq!(handle_damage(&mut r, 0.5, true), None);
        let m = handle_damage(&mut r, 0.0, true).unwrap();
        assert_eq!((m.explosion_chance, m.radius), (1.0 / 512_000.0, 8.0));
        assert_eq!(m.heat, r.heat);
        // The explosion went off: waste radiates, the reactor resets.
        r.waste = 1_000;
        r.partial_waste = 0.5;
        r.heated = 50;
        r.set_active(true);
        let mut off = r;
        let radiation = r.meltdown_happened(true);
        assert!((radiation - 0.01 * 1_000.5 * 50.0).abs() < 1e-9);
        assert_eq!((r.waste, r.heated, r.active), (0, 0, false));
        assert_eq!(r.damage, 75.0);
        assert_eq!(r.temperature(), 300.0);
        // Radiation off: the waste stays, the rest resets the same.
        assert_eq!(off.meltdown_happened(false), 0.0);
        assert_eq!((off.waste, off.heated, off.partial_waste, off.damage), (1_000, 0, 0.0, 75.0));
    }

    #[test]
    fn meltdowns_disabled_force_disable() {
        let l = layout_1();
        let mut r = Reactor::new(&l, 300.0);
        r.heat = 1_500.0 * r.heat_capacity;
        r.damage = 100.0;
        r.set_active(true);
        assert_eq!(handle_damage(&mut r, 0.0, false), None);
        assert!(r.force_disable && !r.active);
        r.set_active(true);
        assert!(!r.active);
        // Still too hot: with meltdowns enabled again it melts down at once.
        assert!(handle_damage(&mut r, 1.0, true).is_some());
        assert!(!r.force_disable);
        // Safe again: the force-disable lifts.
        r.force_disable = true;
        r.damage = 50.0;
        r.heat = 300.0 * r.heat_capacity;
        handle_damage(&mut r, 1.0, false);
        assert!(!r.force_disable);
        r.set_active(true);
        assert!(r.active);
    }

    #[test]
    fn logic_adapter() {
        let l = layout_1();
        let mut r = Reactor::new(&l, 300.0);
        assert!(adapter_outputs(Logic::Depleted, &r, &l));
        assert!(!adapter_outputs(Logic::Temperature, &r, &l));
        assert!(!adapter_outputs(Logic::Activation, &r, &l));
        r.heat = 1_200.0 * r.heat_capacity;
        r.waste = 7_200;
        r.damage = 100.0;
        r.fuel = 1;
        assert!(adapter_outputs(Logic::Temperature, &r, &l));
        assert!(adapter_outputs(Logic::CriticalWasteLevel, &r, &l));
        assert!(adapter_outputs(Logic::Damaged, &r, &l));
        assert!(!adapter_outputs(Logic::Depleted, &r, &l));
        r.waste = 7_199;
        assert!(!adapter_outputs(Logic::CriticalWasteLevel, &r, &l));
    }

    #[test]
    fn hot_zone_dose() {
        let l = layout_1();
        let mut r = Reactor::new(&l, 300.0);
        r.waste = 3_600;
        assert!((r.hot_zone_dose(1.0) - (1.0 + 0.01)).abs() < 1e-12);
    }
    #[test]
    fn logic_and_port_modes() {
        assert_eq!(Logic::default(), Logic::Disabled);
        assert!(!adapter_outputs(Logic::Disabled, &Reactor::new(&layout_1(), 300.0), &layout_1()));
        assert_eq!(Logic::Depleted.next(), Logic::Disabled);
        assert_eq!(Logic::from_index(Logic::Damaged.index()), Logic::Damaged);
        assert_eq!(PortMode::from_state(Some("output_coolant")), PortMode::OutputCoolant);
        assert_eq!(PortMode::from_state(None), PortMode::Input);
        assert_eq!(PortMode::OutputCoolant.next(), PortMode::Input);
    }

    #[test]
    fn reform_resizes_heat_and_clamps() {
        let small = layout_1();
        let mut r = Reactor::new(&small, 300.0);
        r.fuel = 8_000;
        r.waste = 5_000;
        r.rate_limit = 1.0;
        let temp = r.temperature();
        let big = Layout { volume: 180, shell_blocks: 130, fuel_assemblies: 2, surface_area: 10, ..small.clone() };
        r.clamp_to(&big);
        assert_eq!(r.heat_capacity, big.heat_capacity());
        assert!((r.temperature() - temp).abs() < 1e-9, "same temperature at ambient");
        let none = Layout { fuel_assemblies: 0, ..small.clone() };
        r.clamp_to(&none);
        assert_eq!((r.fuel, r.waste, r.rate_limit), (0, 0, 0.0));
    }

    #[test]
    fn menu_and_rate_steps() {
        let l = layout_1();
        let mut r = Reactor::new(&l, 300.0);
        step_rate(&mut r, &l, 100);
        assert!((r.rate_limit - 0.2).abs() < 1e-9);
        step_rate(&mut r, &l, 1_000);
        assert_eq!(r.rate_limit, 1.0, "clamped to the max burn rate");
        step_rate(&mut r, &l, -1_000);
        step_rate(&mut r, &l, -1_000);
        assert_eq!(r.rate_limit, 0.0);
        r.fuel = 1_234;
        let d = menu_data(&r, &l, &Menu { burn_rate: 0.1, port: PortMode::OutputWaste, logic: Logic::Damaged, formed: true, ..Menu::default() });
        assert_eq!(crate::dynamic_tank::read_long(&d, DATA_FUEL), 1_234);
        assert_eq!(crate::dynamic_tank::read_long(&d, DATA_TEMPERATURE), 300);
        assert_eq!(d[DATA_BURN], 100);
        assert_eq!(PortMode::from_index(d[DATA_PORT_MODE]), PortMode::OutputWaste);
        assert_eq!(Logic::from_index(d[DATA_LOGIC]), Logic::Damaged);
        assert_eq!(lines(&d).len(), 8);
    }

    #[test]
    fn def_agrees_with_classify() {
        for b in [CASING, PORT, LOGIC_ADAPTER] {
            assert!(DEF.is_member(b) && is_member(b));
        }
        for b in [GLASS, FUEL_ASSEMBLY, CONTROL_ROD] {
            assert!(!DEF.is_member(b) && !is_member(b));
        }
    }
}
