//! Mekanism's module system (W6), the Horizon-free part: the module types, which item takes
//! which module, the installed modules of one item with their enabled flag and config values,
//! and the numbers the Meka-Tool and the MekaSuit derive from them. `modules.rs` stores this in
//! the stack's `minecraft:custom_data` and wires it to Horizon's hooks.
//!
//! Sources (Mekanism 26.3, `upstream/mekanism-26.3`):
//! - `MekanismModules` and `GeneratorsModules`: ids, max stack sizes, exclusive flags, mode
//!   change, `noDisable`, `disabledByDefault`, configs and their bounds (`addInstalledCountConfig`).
//! - `MekanismDataMapsProvider.gatherSupportedUnits` and `GeneratorsDataMapsProvider`: which item
//!   takes which module.
//! - `ModuleContainer.canInstall/addModule/removeModule/disableOtherExclusives`: the rules.
//! - `ModuleData.ExclusiveFlag`: the flag bits.
//! - `GearConfig` (mekatool, mekasuit), `ItemMekaTool`, `ItemMekaSuitArmor`, `ModuleEnergyUnit`
//!   and the module classes: the derived numbers.
//!
//! Upstream keeps one item `mekanism:module` whose type is the data component
//! `mekanism:module_type`; here the type is `custom_data.mekanism_module` (Horizon content has
//! no mod data components), see docs/sessions/w6-modules-meka.md.

pub const MODULE: &str = "mekanism:module";
pub const STATION: &str = "mekanism:modification_station";
pub const MEKA_TOOL: &str = "mekanism:meka_tool";
pub const HELMET: &str = "mekanism:mekasuit_helmet";
pub const BODYARMOR: &str = "mekanism:mekasuit_bodyarmor";
pub const PANTS: &str = "mekanism:mekasuit_pants";
pub const BOOTS: &str = "mekanism:mekasuit_boots";

/// What kind of module container an item is (`MekanismAPITags.Items.MODULE_CONTAINERS_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    Tool,
    Helmet,
    Body,
    Pants,
    Boots,
}

impl Container {
    pub fn of(item: &str) -> Option<Container> {
        Some(match item {
            MEKA_TOOL => Container::Tool,
            HELMET => Container::Helmet,
            BODYARMOR => Container::Body,
            PANTS => Container::Pants,
            BOOTS => Container::Boots,
            _ => return None,
        })
    }

    /// `ItemMekaSuitArmor.getAbsorption`: the share of a hit each piece may take.
    pub fn absorption(self) -> f32 {
        match self {
            Container::Helmet | Container::Boots => 0.15,
            Container::Body => 0.4,
            Container::Pants => 0.3,
            Container::Tool => 0.0,
        }
    }

    /// `ItemHazmatSuitArmor.getShieldingByArmor`, used by the Radiation Shielding Unit.
    pub fn radiation_shielding(self) -> f64 {
        match self {
            Container::Helmet => 0.25,
            Container::Body => 0.4,
            Container::Pants => 0.2,
            Container::Boots => 0.15,
            Container::Tool => 0.0,
        }
    }
}

// `ModuleData.ExclusiveFlag`: bit = 1 << ordinal.
pub const INTERACT_EMPTY: u8 = 1;
pub const INTERACT_ENTITY: u8 = 2;
pub const INTERACT_BLOCK: u8 = 4;
pub const OVERRIDE_JUMP: u8 = 8;
pub const OVERRIDE_DROPS: u8 = 16;
pub const INTERACT_ANY: u8 = INTERACT_EMPTY | INTERACT_ENTITY | INTERACT_BLOCK;

/// One config value of a module type.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Bool { default: bool },
    /// An enum, stored as its index. With `extra: Some(n)` only the first `installed + n`
    /// values are selectable (`ModuleEnumConfig.createBounded`).
    Enum { values: &'static [&'static str], default: u8, extra: Option<u8> },
    /// An ARGB colour (`ModuleColorConfig`).
    Color { default: u32 },
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// The config's name (upstream `Mekanism.rl(..)` path).
    pub name: &'static str,
    pub kind: Kind,
    /// The config exists only from this many installed modules on (the Hydrostatic Repulsor
    /// Unit's swim boost, `BOOST_STACKS`).
    pub from: u8,
}

const fn bool_cfg(name: &'static str, default: bool) -> Config {
    Config { name, kind: Kind::Bool { default }, from: 0 }
}

const fn enum_cfg(name: &'static str, values: &'static [&'static str], default: u8, extra: Option<u8>) -> Config {
    Config { name, kind: Kind::Enum { values, default, extra }, from: 0 }
}

/// A module type (`ModuleData`).
#[derive(Debug)]
pub struct Def {
    /// The id: `mekanism:energy_unit`.
    pub id: &'static str,
    pub max: u8,
    pub exclusive: u8,
    /// `handlesModeChange`: the mode change key cycles it.
    pub mode_change: bool,
    /// `modeChangeDisabledByDefault`.
    pub mode_change_off: bool,
    /// `noDisable`: always enabled.
    pub no_disable: bool,
    /// `disabledByDefault`.
    pub disabled_default: bool,
    pub configs: &'static [Config],
    pub on: &'static [Container],
}

impl PartialEq for Def {
    fn eq(&self, other: &Def) -> bool {
        self.id == other.id
    }
}

impl Def {
    pub fn supports(&self, c: Container) -> bool {
        self.on.contains(&c)
    }

    pub fn config(&self, name: &str) -> Option<usize> {
        self.configs.iter().position(|c| c.name == name)
    }
}

use Container::{Body, Boots, Helmet, Pants, Tool};
const ALL: &[Container] = &[Tool, Helmet, Body, Pants, Boots];
const ARMOR: &[Container] = &[Helmet, Body, Pants, Boots];

const EXCAVATION: &[&str] = &["off", "slow", "normal", "fast", "super_fast", "extreme"];
const ATTACK: &[&str] = &["off", "low", "med", "high", "extreme", "max"];
const RADIUS5: &[&str] = &["off", "low", "med", "high", "extreme"];
const ULTRA5: &[&str] = &["off", "low", "med", "high", "ultra"];
const JETPACK_MODES: &[&str] = &["normal", "hover", "vector", "disabled"];
const THRUST: &[&str] = &["half", "normal", "fast", "faster", "fastest"];

const fn def(id: &'static str, max: u8, on: &'static [Container]) -> Def {
    Def {
        id,
        max,
        exclusive: 0,
        mode_change: false,
        mode_change_off: false,
        no_disable: false,
        disabled_default: false,
        configs: &[],
        on,
    }
}

/// Every module type, in `MekanismModules` order, then Generators'.
pub static MODULES: &[Def] = &[
    Def { no_disable: true, ..def("mekanism:energy_unit", 8, ALL) },
    Def {
        no_disable: true,
        configs: &[Config { name: "color", kind: Kind::Color { default: 0xFFFF_FFFF }, from: 0 }],
        ..def("mekanism:color_modulation_unit", 1, ARMOR)
    },
    def("mekanism:laser_dissipation_unit", 1, ARMOR),
    def("mekanism:radiation_shielding_unit", 1, ARMOR),
    // Meka-Tool
    Def {
        mode_change: true,
        configs: &[enum_cfg("efficiency", EXCAVATION, 2, Some(2))],
        ..def("mekanism:excavation_escalation_unit", 4, &[Tool])
    },
    Def { configs: &[enum_cfg("bonus_attack_damage", ATTACK, 2, Some(2))], ..def("mekanism:attack_amplification_unit", 4, &[Tool]) },
    Def {
        exclusive: INTERACT_BLOCK,
        configs: &[enum_cfg("farming_radius", ULTRA5, 1, Some(1))],
        ..def("mekanism:farming_unit", 4, &[Tool])
    },
    Def { exclusive: INTERACT_ENTITY | INTERACT_BLOCK, ..def("mekanism:shearing_unit", 1, &[Tool]) },
    Def { exclusive: OVERRIDE_DROPS, ..def("mekanism:silk_touch_unit", 1, &[Tool]) },
    Def { exclusive: OVERRIDE_DROPS, ..def("mekanism:fortune_unit", 3, &[Tool]) },
    Def {
        mode_change: true,
        configs: &[enum_cfg("blast_radius", RADIUS5, 1, Some(1))],
        ..def("mekanism:blasting_unit", 4, &[Tool])
    },
    Def {
        mode_change: true,
        configs: &[bool_cfg("extended_mode", false), enum_cfg("mining_range", RADIUS5, 1, Some(1))],
        ..def("mekanism:vein_mining_unit", 4, &[Tool])
    },
    Def {
        exclusive: INTERACT_ANY,
        configs: &[bool_cfg("teleportation_requires_block", true)],
        ..def("mekanism:teleportation_unit", 1, &[Tool])
    },
    // Helmet
    Def { configs: &[bool_cfg("breathing.held", true)], ..def("mekanism:electrolytic_breathing_unit", 4, &[Helmet]) },
    Def {
        configs: &[
            bool_cfg("purification.beneficial", false),
            bool_cfg("purification.neutral", false),
            bool_cfg("purification.harmful", true),
        ],
        ..def("mekanism:inhalation_purification_unit", 1, &[Helmet])
    },
    Def { mode_change: true, disabled_default: true, ..def("mekanism:vision_enhancement_unit", 4, &[Helmet]) },
    def("mekanism:nutritional_injection_unit", 1, &[Helmet]),
    // Body armor
    def("mekanism:dosimeter_unit", 1, &[Body]),
    def("mekanism:geiger_unit", 1, &[Body]),
    Def {
        mode_change: true,
        exclusive: OVERRIDE_JUMP,
        configs: &[
            enum_cfg("jetpack_mode", JETPACK_MODES, 0, None),
            enum_cfg("jetpack_mult", THRUST, 1, Some(1)),
            enum_cfg("jetpack_mult.hover", THRUST, 1, Some(1)),
        ],
        ..def("mekanism:jetpack_unit", 4, &[Body])
    },
    Def {
        configs: &[bool_cfg("charge_suit", true), bool_cfg("charge_inventory", false)],
        ..def("mekanism:charge_distribution_unit", 1, &[Body])
    },
    Def {
        mode_change: true,
        exclusive: OVERRIDE_JUMP,
        configs: &[enum_cfg("speed_boost", ULTRA5, 1, None)],
        ..def("mekanism:gravitational_modulating_unit", 1, &[Body])
    },
    Def { mode_change: true, mode_change_off: true, ..def("mekanism:elytra_unit", 1, &[Body]) },
    // Pants
    Def {
        mode_change: true,
        configs: &[enum_cfg("sprint_boost", ULTRA5, 1, Some(1))],
        ..def("mekanism:locomotive_boosting_unit", 4, &[Pants])
    },
    def("mekanism:gyroscopic_stabilization_unit", 1, &[Pants]),
    Def {
        configs: &[Config { name: "swim_boost", kind: Kind::Bool { default: true }, from: 4 }],
        ..def("mekanism:hydrostatic_repulsor_unit", 4, &[Pants])
    },
    def("mekanism:motorized_servo_unit", 5, &[Pants]),
    // Boots
    Def {
        configs: &[enum_cfg("jump_boost", ULTRA5, 1, Some(1)), enum_cfg("step_assist", ULTRA5, 1, Some(1))],
        ..def("mekanism:hydraulic_propulsion_unit", 4, &[Boots])
    },
    Def {
        mode_change: true,
        configs: &[enum_cfg("range", ULTRA5, 1, Some(1))],
        ..def("mekanism:magnetic_attraction_unit", 4, &[Boots])
    },
    def("mekanism:frost_walker_unit", 2, &[Boots]),
    def("mekanism:soul_surfer_unit", 3, &[Boots]),
    // Mekanism: Generators
    def("mekanismgenerators:solar_recharging_unit", 8, &[Helmet]),
    def("mekanismgenerators:geothermal_generator_unit", 8, &[Pants]),
];

pub fn find(id: &str) -> Option<&'static Def> {
    MODULES.iter().find(|d| d.id == id)
}

/// The rarity a module item has (the `minecraft:rarity` of upstream's module recipes, datagen
/// `MekanismRecipeProvider`/`ModuleRecipeProvider`): the importer writes the same into the recipes,
/// so a module taken out at the Modification Station stacks with a crafted one.
pub fn rarity(id: &str) -> &'static str {
    match path(id) {
        "elytra_unit" | "gravitational_modulating_unit" | "teleportation_unit" => "epic",
        "attack_amplification_unit" | "color_modulation_unit" | "dosimeter_unit" | "electrolytic_breathing_unit"
        | "energy_unit" | "excavation_escalation_unit" | "farming_unit" | "geiger_unit" | "laser_dissipation_unit"
        | "radiation_shielding_unit" | "shearing_unit" => "uncommon",
        _ => "rare",
    }
}

/// The path of a module id, for its model case and lang key (`energy_unit`).
pub fn path(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, p)| p)
}

/// One installed module type on an item (`Module`).
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub def: &'static Def,
    pub count: u8,
    pub enabled: bool,
    /// `handle_mode_change`.
    pub mode_change: bool,
    /// One value per `def.configs` entry: a bool as 0/1, an enum as its index, a colour as ARGB.
    pub values: Vec<u32>,
}

impl Installed {
    fn new(def: &'static Def, count: u8) -> Installed {
        let values = def
            .configs
            .iter()
            .map(|c| match c.kind {
                Kind::Bool { default } => u32::from(default),
                Kind::Enum { default, .. } => u32::from(default),
                Kind::Color { default } => default,
            })
            .collect();
        Installed {
            def,
            count,
            enabled: def.no_disable || !def.disabled_default,
            mode_change: def.mode_change && !def.mode_change_off,
            values,
        }
    }

    /// An installed module read back from a stack: missing config values take their defaults,
    /// enums are kept within their bound and `noDisable` modules stay on.
    pub fn restore(def: &'static Def, count: u8, enabled: bool, mode_change: bool, values: &[u32]) -> Installed {
        let mut m = Installed::new(def, count.clamp(1, def.max));
        m.enabled = enabled || def.no_disable;
        m.mode_change = mode_change && def.mode_change;
        for (slot, v) in m.values.iter_mut().zip(values) {
            *slot = *v;
        }
        m.clamp();
        m
    }

    /// Whether config `i` exists at the installed count.
    pub fn has(&self, i: usize) -> bool {
        self.def.configs.get(i).is_some_and(|c| self.count >= c.from)
    }

    /// How many values config `i` may take now (`createBounded`).
    pub fn bound(&self, i: usize) -> u32 {
        match self.def.configs.get(i).map(|c| c.kind) {
            Some(Kind::Bool { .. }) => 2,
            Some(Kind::Enum { values, extra, .. }) => {
                let n = values.len() as u32;
                extra.map_or(n, |e| (u32::from(self.count) + u32::from(e)).min(n))
            }
            _ => u32::MAX,
        }
    }

    /// Config `i`'s value: its default where the config does not exist yet.
    pub fn value(&self, i: usize) -> u32 {
        if !self.has(i) {
            return match self.def.configs.get(i).map(|c| c.kind) {
                Some(Kind::Bool { default }) => u32::from(default),
                _ => 0,
            };
        }
        self.values.get(i).copied().unwrap_or(0)
    }

    pub fn get(&self, name: &str) -> u32 {
        self.def.config(name).map_or(0, |i| self.value(i))
    }

    /// Keep every enum within its bound after the count changed (`ModuleEnumConfig` clamps).
    fn clamp(&mut self) {
        for i in 0..self.values.len() {
            let bound = self.bound(i);
            if bound != u32::MAX && self.values[i] >= bound {
                self.values[i] = bound.saturating_sub(1);
            }
        }
    }
}

/// The modules installed on one item, in install order (`ModuleContainer.typedModules`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Modules(pub Vec<Installed>);

/// Why a module cannot go in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Unsupported,
    Full,
    /// The module cannot work in Horizon (`unavailable`).
    Unavailable,
}

/// Why a module type cannot work in Horizon, for the ones the station refuses to install.
/// - Color Modulation: this port has no worn MekaSuit look to colour (upstream draws OBJ models,
///   docs/HORIZON_REQUESTS.md §9), and the station has no colour input.
pub fn unavailable(id: &str) -> Option<&'static str> {
    match id {
        "mekanism:color_modulation_unit" => Some("Not available here: the MekaSuit has no worn look to colour, and the station has no colour input"),
        _ => None,
    }
}

impl Modules {
    pub fn get(&self, id: &str) -> Option<&Installed> {
        self.0.iter().find(|m| m.def.id == id)
    }

    fn get_mut(&mut self, id: &str) -> Option<&mut Installed> {
        self.0.iter_mut().find(|m| m.def.id == id)
    }

    /// The module if it is installed and enabled (`getIfEnabled`).
    pub fn enabled(&self, id: &str) -> Option<&Installed> {
        self.get(id).filter(|m| m.enabled)
    }

    pub fn count(&self, id: &str) -> u8 {
        self.get(id).map_or(0, |m| m.count)
    }

    /// `ModuleContainer.canInstall`.
    pub fn can_install(&self, container: Container, def: &Def) -> Result<(), Refusal> {
        if unavailable(def.id).is_some() {
            return Err(Refusal::Unavailable);
        }
        if !def.supports(container) {
            return Err(Refusal::Unsupported);
        }
        if self.count(def.id) >= def.max {
            return Err(Refusal::Full);
        }
        Ok(())
    }

    /// `ModuleContainer.addModule`: up to `n` more, within the max; how many went in.
    pub fn install(&mut self, container: Container, def: &'static Def, n: u8) -> u8 {
        if self.can_install(container, def).is_err() || n == 0 {
            return 0;
        }
        let added = match self.get_mut(def.id) {
            Some(m) => {
                let added = n.min(def.max - m.count);
                m.count += added;
                m.clamp();
                added
            }
            None => {
                let added = n.min(def.max);
                self.0.push(Installed::new(def, added));
                added
            }
        };
        self.disable_other_exclusives(def.id);
        added
    }

    /// `ModuleContainer.removeModule`: up to `n` fewer; how many came out.
    pub fn remove(&mut self, id: &str, n: u8) -> u8 {
        let Some(i) = self.0.iter().position(|m| m.def.id == id) else { return 0 };
        let m = &mut self.0[i];
        let removed = n.min(m.count);
        m.count -= removed;
        if m.count == 0 {
            self.0.remove(i);
        } else {
            m.clamp();
        }
        removed
    }

    /// Turn a module on or off (`toggleEnabled`); `noDisable` modules stay on. Turning one on
    /// turns off the others that share an exclusive flag with it.
    pub fn set_enabled(&mut self, id: &str, on: bool) -> bool {
        let Some(m) = self.get_mut(id) else { return false };
        if m.def.no_disable || m.enabled == on {
            return false;
        }
        m.enabled = on;
        if on {
            self.disable_other_exclusives(id);
        }
        true
    }

    /// Let module `id` take the mode change key or not; only one module takes it at a time.
    pub fn set_mode_change(&mut self, id: &str, on: bool) -> bool {
        let Some(m) = self.get_mut(id) else { return false };
        if !m.def.mode_change || m.mode_change == on {
            return false;
        }
        m.mode_change = on;
        if on {
            for other in self.0.iter_mut().filter(|o| o.def.id != id) {
                other.mode_change = false;
            }
        }
        true
    }

    /// Set config `i` of module `id`, within its bound. Whether it changed.
    pub fn set_value(&mut self, id: &str, i: usize, value: u32) -> bool {
        let Some(m) = self.get_mut(id) else { return false };
        if !m.has(i) || value >= m.bound(i) || m.values.get(i) == Some(&value) {
            return false;
        }
        m.values[i] = value;
        true
    }

    /// The next value of config `i` (wrapping within its bound).
    pub fn cycle_value(&mut self, id: &str, i: usize) -> bool {
        let Some(m) = self.get(id) else { return false };
        if !m.has(i) {
            return false;
        }
        let bound = m.bound(i);
        if bound == u32::MAX {
            return false;
        }
        let next = (m.value(i) + 1) % bound.max(1);
        self.set_value(id, i, next)
    }

    /// `disableOtherExclusives`: an enabled `id` turns off the other enabled modules that share
    /// an exclusive flag with it, and takes the mode change key from the others.
    fn disable_other_exclusives(&mut self, id: &str) {
        let Some(m) = self.get(id) else { return };
        if !m.enabled {
            return;
        }
        let (flags, takes_mode) = (m.def.exclusive, m.mode_change);
        for other in self.0.iter_mut().filter(|o| o.def.id != id) {
            if flags & other.def.exclusive != 0 && !other.def.no_disable {
                other.enabled = false;
            }
            if takes_mode {
                other.mode_change = false;
            }
        }
    }

    /// The mode change key (here: sneak + use in the air) changes the first enabled module that
    /// takes it. Returns its id and the new state's name.
    pub fn change_mode(&mut self) -> Option<(&'static str, String)> {
        let m = self.0.iter().find(|m| m.enabled && m.mode_change)?;
        let id = m.def.id;
        let name = match id {
            "mekanism:excavation_escalation_unit" => {
                self.cycle_value(id, 0);
                format!("Efficiency: {}", efficiency_of(self.get(id)?.value(0)))
            }
            "mekanism:blasting_unit" => {
                self.cycle_value(id, 0);
                format!("Blast radius: {}", self.get(id)?.value(0))
            }
            "mekanism:vein_mining_unit" => {
                self.cycle_value(id, 0);
                format!("Extended vein mining: {}", if self.get(id)?.value(0) != 0 { "on" } else { "off" })
            }
            "mekanism:jetpack_unit" => {
                self.cycle_value(id, 0);
                format!("Jetpack mode: {}", JETPACK_MODES[self.get(id)?.value(0) as usize])
            }
            "mekanism:magnetic_attraction_unit" | "mekanism:locomotive_boosting_unit" => {
                self.cycle_value(id, 0);
                format!("{}: {}", path(id), ULTRA5[self.get(id)?.value(0) as usize])
            }
            "mekanism:gravitational_modulating_unit" | "mekanism:vision_enhancement_unit" | "mekanism:elytra_unit" => {
                let on = !self.get(id)?.enabled;
                self.set_enabled(id, on);
                format!("{}: {}", path(id), if on { "on" } else { "off" })
            }
            _ => return None,
        };
        Some((id, name))
    }
}

// --- energy (`ModuleEnergyUnit`, `GearConfig`) ------------------------------------------------

/// `mekaToolBaseEnergyCapacity` and `mekaSuitBaseEnergyCapacity`: 16,000,000 FE.
pub const BASE_CAPACITY: i64 = 16_000_000;
/// `mekaToolBaseChargeRate` and `mekaSuitBaseChargeRate`: 100,000 FE/t.
pub const BASE_CHARGE_RATE: i64 = 100_000;

/// `ModuleEnergyUnit.getEnergyCapacity`: the base doubled per installed Energy Unit. Horizon's
/// energy is an i32, so 8 units (4,096,000,000 FE upstream) stop at `i32::MAX`.
pub fn capacity(units: u8) -> i32 {
    (BASE_CAPACITY << units.min(8)).min(i64::from(i32::MAX)) as i32
}

/// `ModuleEnergyUnit.getChargeRate`.
pub fn charge_rate(units: u8) -> i32 {
    (BASE_CHARGE_RATE << units.min(8)).min(i64::from(i32::MAX)) as i32
}

impl Modules {
    pub fn capacity(&self) -> i32 {
        capacity(self.count("mekanism:energy_unit"))
    }

    pub fn charge_rate(&self) -> i32 {
        charge_rate(self.count("mekanism:energy_unit"))
    }
}

// --- Meka-Tool (`ItemMekaTool`, `GearConfig` mekatool) ----------------------------------------

/// `mekaToolBaseEfficiency`.
pub const TOOL_BASE_EFFICIENCY: f32 = 4.0;
/// `mekaToolBaseDamage` and `mekaToolAttackSpeed`.
pub const TOOL_BASE_DAMAGE: f64 = 4.0;
pub const TOOL_ATTACK_SPEED: f64 = -2.4;
/// `mekaToolEnergyUsage`, `mekaToolEnergyUsageSilk`, `mekaToolEnergyUsageWeapon`,
/// `mekaToolEnergyUsageTeleport`, `mekaToolMaxTeleportReach`.
pub const TOOL_ENERGY_USAGE: i32 = 10;
pub const TOOL_ENERGY_SILK: i32 = 100;
pub const TOOL_ENERGY_WEAPON: i32 = 2_000;
pub const TOOL_ENERGY_TELEPORT: i32 = 1_000;
pub const TOOL_TELEPORT_REACH: f64 = 100.0;
/// `disassemblerMiningCount`: most blocks one vein takes per ore kind.
pub const VEIN_COUNT: usize = 128;

/// `ExcavationMode.efficiency` by index.
pub fn efficiency_of(index: u32) -> f32 {
    [0.0, 4.0, 16.0, 32.0, 64.0, 128.0][index.min(5) as usize]
}

/// `AttackDamage.damage` by index.
pub fn attack_of(index: u32) -> i32 {
    [0, 4, 8, 16, 24, 32][index.min(5) as usize]
}

/// `ExcavationRange.range` by index.
pub fn vein_range_of(index: u32) -> i32 {
    [0, 2, 4, 6, 8][index.min(4) as usize]
}

impl Modules {
    /// `ItemMekaTool.getDestroySpeed` with enough energy: the Excavation Escalation Unit's mode, or the base.
    pub fn efficiency(&self) -> f32 {
        self.enabled("mekanism:excavation_escalation_unit").map_or(TOOL_BASE_EFFICIENCY, |m| efficiency_of(m.value(0)))
    }

    pub fn silk(&self) -> bool {
        self.enabled("mekanism:silk_touch_unit").is_some()
    }

    /// `ItemMekaTool.getDestroyEnergy(stack, silk)`: per block before hardness.
    pub fn destroy_energy_base(&self) -> i32 {
        let base = if self.silk() { TOOL_ENERGY_SILK } else { TOOL_ENERGY_USAGE };
        (base as f32 * self.efficiency()).min(i32::MAX as f32) as i32
    }

    /// The Attack Amplification Unit's bonus damage and the energy one hit with it takes.
    pub fn attack_bonus(&self) -> (i32, i32) {
        let bonus = self.enabled("mekanism:attack_amplification_unit").map_or(0, |m| attack_of(m.value(0)));
        (bonus, (f64::from(TOOL_ENERGY_WEAPON) * f64::from(bonus) / 4.0) as i32)
    }

    /// `ItemMekaTool.adjustAttributes`: the attack damage with `energy` stored. Short of a hit's
    /// cost, the bonus scales with the energy left (`MathUtils.divideToLevel`).
    pub fn attack_damage(&self, energy: i32) -> f64 {
        let (bonus, cost) = self.attack_bonus();
        if bonus <= 0 {
            return TOOL_BASE_DAMAGE;
        }
        let share = if energy >= cost { 1.0 } else { f64::from(energy.max(0)) / f64::from(cost) };
        TOOL_BASE_DAMAGE + f64::from(bonus) * share
    }

    /// Enchantments the modules give (`EnchantmentAwareModule`): Silk Touch, Fortune per
    /// installed unit, Frost Walker per installed unit.
    pub fn enchantments(&self) -> Vec<(&'static str, u32)> {
        let mut out = Vec::new();
        if self.silk() {
            out.push(("minecraft:silk_touch", 1));
        }
        if let Some(m) = self.enabled("mekanism:fortune_unit") {
            out.push(("minecraft:fortune", u32::from(m.count)));
        }
        if let Some(m) = self.enabled("mekanism:frost_walker_unit") {
            out.push(("minecraft:frost_walker", u32::from(m.count)));
        }
        out
    }

    /// The vein mining settings: `None` without an enabled unit, else the extended range
    /// (0 unless extended mode is on).
    pub fn vein(&self) -> Option<i32> {
        let m = self.enabled("mekanism:vein_mining_unit")?;
        Some(if m.value(0) != 0 { vein_range_of(m.value(1)) } else { 0 })
    }

    /// `ModuleTeleportationUnit`: whether a teleport needs a block under the aim.
    pub fn teleport(&self) -> Option<bool> {
        self.enabled("mekanism:teleportation_unit").map(|m| m.value(0) != 0)
    }
}

/// `ItemMekaTool.getDestroyEnergy(base, hardness)`: half for blocks of no hardness, at least 1.
pub fn destroy_energy(base: i32, hardness: f32) -> i32 {
    if hardness == 0.0 { (base / 2).max(1) } else { base }
}

/// `ItemMekaTool.mineBlock`'s vein cost: `ceil(destroy * 0.5 * distance^(1.5 for ores, else 2))`.
pub fn vein_energy(base: i32, hardness: f32, distance: i32, ore: bool) -> i32 {
    let multiplier = 0.5 * f64::from(distance).powf(if ore { 1.5 } else { 2.0 });
    (f64::from(destroy_energy(base, hardness)) * multiplier).ceil().min(f64::from(i32::MAX)) as i32
}

/// `ModuleVeinMiningUnit.findPositions` from one block: the blocks joined to `start` through
/// all 26 neighbours that `same` accepts, with their distance in steps, `start` first at 0. An
/// ore keeps spreading; other blocks only while the distance is below `extended`. At most
/// `1 + VEIN_COUNT` blocks.
pub fn vein_positions(start: [i32; 3], ore: bool, extended: i32, mut same: impl FnMut([i32; 3]) -> bool) -> Vec<([i32; 3], i32)> {
    let max = 1 + VEIN_COUNT;
    let mut found: Vec<([i32; 3], i32)> = Vec::new();
    let mut seen = std::collections::HashSet::from([start]);
    let mut frontier = std::collections::VecDeque::from([(start, 0)]);
    while let Some((at, dist)) = frontier.pop_front() {
        found.push((at, dist));
        if found.len() >= max {
            break;
        }
        if !(ore || extended > dist) {
            continue;
        }
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let next = [at[0] + dx, at[1] + dy, at[2] + dz];
                    if seen.insert(next) && same(next) {
                        frontier.push_back((next, dist + 1));
                    }
                }
            }
        }
    }
    found
}

/// `ItemMekaTool.use`: energy for a teleport over a squared distance (`ceil(1000 * d² / 10)`).
pub fn teleport_energy(distance_sq: f64) -> i32 {
    (f64::from(TOOL_ENERGY_TELEPORT) * (distance_sq / 10.0)).ceil().min(f64::from(i32::MAX)) as i32
}


// --- Modification Station (`TileEntityModificationStation`) -------------------------------------

/// `MekanismConfig.usage.modificationStation`: 10 FE/t; the buffer holds four ticks of it
/// (`AttributeEnergy` storage multiplier 4).
pub const STATION_USAGE: i32 = 10;
pub const STATION_CAPACITY: i32 = 4 * STATION_USAGE;
/// `BASE_TICKS_REQUIRED`: half a second per install.
pub const STATION_TICKS: i32 = 10;
/// Menu slots: the module, the module container, the energy slot (upstream's order).
pub const SLOT_MODULE: usize = 0;
pub const SLOT_CONTAINER: usize = 1;
pub const SLOT_ENERGY: usize = 2;
/// Menu data (16-bit values): energy, progress, then two packed slots per installed module type.
pub const DATA_ENERGY: usize = 0;
pub const DATA_PROGRESS: usize = 1;
pub const DATA_MODULES: usize = 2;
/// The most module types one item takes: the Meka-Tool's 9 and the Energy Unit, or the body
/// armour's 6 and the 4 every armour piece takes.
pub const MAX_TYPES: usize = 10;
pub const STATION_DATA: usize = DATA_MODULES + 2 * MAX_TYPES;

/// One tick of the station: `(energy, progress, install)`. While a module and a container that
/// takes it sit in their slots and the buffer holds a tick's usage, the progress counts up; at
/// `STATION_TICKS` the module goes in (`install` true) and the count starts over.
pub fn station_tick(energy: i32, progress: i32, can_install: bool) -> (i32, i32, bool) {
    if !can_install || energy < STATION_USAGE {
        return (energy, 0, false);
    }
    let progress = progress + 1;
    if progress >= STATION_TICKS { (energy - STATION_USAGE, 0, true) } else { (energy - STATION_USAGE, progress, false) }
}

pub fn index(id: &str) -> Option<usize> {
    MODULES.iter().position(|d| d.id == id)
}

/// A module of the menu's data: what the screen shows of one installed module type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub def: &'static Def,
    pub count: u8,
    pub enabled: bool,
    pub mode_change: bool,
    /// The first three config values (4 bits each; a colour shows as 0).
    pub values: [u32; 3],
}

/// Two 16-bit data slots: type index + 1 (6 bits), count (4), enabled, mode change; then three
/// config values (4 bits each).
pub fn pack(m: &Installed) -> [i32; 2] {
    let Some(i) = index(m.def.id) else { return [0, 0] };
    let head = (i as u32 + 1) | (u32::from(m.count) << 6) | (u32::from(m.enabled) << 10) | (u32::from(m.mode_change) << 11);
    let mut values = 0;
    for c in 0..3.min(m.def.configs.len()) {
        if !matches!(m.def.configs[c].kind, Kind::Color { .. }) {
            values |= (m.value(c) & 0xF) << (4 * c);
        }
    }
    [head as i32, values as i32]
}

pub fn unpack([head, values]: [i32; 2]) -> Option<Shown> {
    let (v, w) = (head as u32 & 0xFFFF, values as u32 & 0xFFFF);
    let def = MODULES.get(((v & 0x3F) as usize).checked_sub(1)?)?;
    Some(Shown {
        def,
        count: ((v >> 6) & 0xF) as u8,
        enabled: v & (1 << 10) != 0,
        mode_change: v & (1 << 11) != 0,
        values: [w & 0xF, (w >> 4) & 0xF, (w >> 8) & 0xF],
    })
}

/// A station button: row `row` of the list and what it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Toggle,
    ModeChange,
    Remove,
    /// Cycle config `n` (0..3).
    Cycle(u8),
}

pub fn button_id(row: usize, b: Button) -> i32 {
    let action = match b {
        Button::Toggle => 0,
        Button::ModeChange => 1,
        Button::Remove => 2,
        Button::Cycle(n) => 3 + i32::from(n.min(2)),
    };
    row as i32 * 8 + action
}

pub fn parse_button(id: i32) -> Option<(usize, Button)> {
    if id < 0 {
        return None;
    }
    let b = match id % 8 {
        0 => Button::Toggle,
        1 => Button::ModeChange,
        2 => Button::Remove,
        n @ 3..=5 => Button::Cycle((n - 3) as u8),
        _ => return None,
    };
    Some(((id / 8) as usize, b))
}

impl Modules {
    /// Apply a station button to row `row`. `Remove` takes one module out: the caller gives it to
    /// the player. Whether anything changed, and the removed module's type.
    pub fn press(&mut self, row: usize, b: Button) -> (bool, Option<&'static Def>) {
        let Some(m) = self.0.get(row) else { return (false, None) };
        let (id, def, enabled, mode) = (m.def.id, m.def, m.enabled, m.mode_change);
        match b {
            Button::Toggle => (self.set_enabled(id, !enabled), None),
            Button::ModeChange => (self.set_mode_change(id, !mode), None),
            Button::Remove => {
                let n = self.remove(id, 1);
                (n > 0, (n > 0).then_some(def))
            }
            Button::Cycle(c) => (self.cycle_value(id, usize::from(c)), None),
        }
    }
}

// --- MekaSuit (`ItemMekaSuitArmor`, `MekanismStartupConfig`, `GearConfig` mekasuit) -------------

/// `mekaSuitEnergyUsageDamage`: FE per point of damage absorbed.
pub const SUIT_ENERGY_DAMAGE: i32 = 100_000;
/// `mekaSuitUnspecifiedDamageRatio` (damage types without a `mekasuit_absorption` entry).
pub const SUIT_UNSPECIFIED_RATIO: f32 = 1.0;
/// `ItemMekaSuitArmor.absorbDamage`: the share a piece holding `energy` absorbs of a hit of
/// `amount` with `absorption` (already capped by what is left), and the energy it takes.
pub fn absorb(energy: i32, amount: f32, absorption: f32, already: f32, cost_per_point: i32) -> (f32, i32) {
    let absorption = absorption.min(1.0 - already).max(0.0);
    let to_absorb = amount * absorption;
    if to_absorb <= 0.0 {
        return (0.0, 0);
    }
    let usage = (cost_per_point as f32 * to_absorb).ceil() as i64;
    if usage == 0 {
        return (absorption, 0);
    }
    let used = i64::from(energy.max(0)).min(usage);
    if used == usage {
        (absorption, used as i32)
    } else if used > 0 {
        (absorption * (used as f32 / usage as f32), used as i32)
    } else {
        (0.0, 0)
    }
}

/// The attribute modifiers the suit's modules add to their piece (`adjustAttributes` of
/// `MotorizedServoUnit`, `GyroscopicStabilizationUnit`, `ModuleHydrostaticRepulsorUnit`,
/// `SoulSurferUnit`, and the Hydraulic Propulsion Unit's step assist): `(attribute, id, amount)`.
pub fn suit_attributes(c: Container, m: &Modules) -> Vec<(&'static str, &'static str, f64)> {
    let mut out = Vec::new();
    match c {
        Container::Pants => {
            if let Some(u) = m.enabled("mekanism:motorized_servo_unit") {
                out.push(("minecraft:sneaking_speed", "mekanism:motorized_servo", (0.15 * f64::from(u.count)).min(1.0)));
            }
            if m.enabled("mekanism:gyroscopic_stabilization_unit").is_some() {
                out.push(("minecraft:submerged_mining_speed", "mekanism:submerged_mining_speed", 1.0));
            }
            if let Some(u) = m.enabled("mekanism:hydrostatic_repulsor_unit") {
                out.push(("minecraft:water_movement_efficiency", "mekanism:water_movement", (f64::from(u.count) / 3.0).min(1.0)));
            }
        }
        Container::Boots => {
            if let Some(u) = m.enabled("mekanism:soul_surfer_unit") {
                out.push(("minecraft:movement_efficiency", "mekanism:movement_efficiency", (f64::from(u.count) / 3.0).min(1.0)));
            }
            if let Some(u) = m.enabled("mekanism:hydraulic_propulsion_unit") {
                let step = [0.0, 0.5, 1.0, 1.5, 2.0][u.get("step_assist").min(4) as usize];
                if step > 0.0 {
                    out.push(("minecraft:step_height", "mekanism:step_assist", step));
                }
            }
        }
        _ => {}
    }
    out
}

// --- suit module effects (`GearConfig` mekasuit, `GeneratorsGearConfig`) -------------------------

/// `mekaSuitEnergyUsageVisionEnhancement`: FE a tick while the Vision Enhancement Unit is on.
pub const VISION_ENERGY: i32 = 500;
/// Night vision lasts this long when given (`ClientTickHandler`: 220 ticks, hidden) and is given
/// again once less than `VISION_REFRESH` ticks are left (below 200 the screen starts to blink).
pub const VISION_TICKS: i32 = 220;
pub const VISION_REFRESH: i32 = 201;

/// `ModuleMagneticAttractionUnit.Range`.
pub const MAGNET_RANGES: [f32; 5] = [0.0, 1.0, 3.0, 5.0, 10.0];
/// `mekaSuitEnergyUsageItemAttraction`: FE per item pulled, times the range.
pub const MAGNET_ENERGY: i32 = 250;

/// The magnet's range for config index `index` (0 = off).
pub fn magnet_range(index: u32) -> f32 {
    MAGNET_RANGES[(index as usize).min(4)]
}

/// `ceil(250 * range)`: FE per item pulled.
pub fn magnet_cost(range: f32) -> i32 {
    (MAGNET_ENERGY as f32 * range).ceil() as i32
}

/// `ModuleMagneticAttractionUnit.pullItem`: the item's new motion. `min(diff, 1)` per axis, less
/// the player's motion, a fifth of it.
pub fn magnet_pull(player: [f64; 3], player_motion: [f64; 3], item: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| ((player[i] - item[i]).min(1.0) - player_motion[i]) * 0.2)
}

/// `mekaSuitEnergyUsageNutritionalInjection`: FE per food point.
pub const NUTRITION_ENERGY: i32 = 20_000;
/// `nutritionalPasteMBPerFood` and `nutritionalPasteSaturation`.
pub const PASTE_PER_FOOD: i32 = 50;
pub const PASTE_SATURATION: f32 = 0.8;
/// `mekaSuitNutritionalMaxStorage`: the helmet's paste tank, 128 buckets.
pub const PASTE_CAPACITY: i32 = 128_000;
pub const MAX_FOOD: i32 = 20;

/// `ModuleNutritionalInjectionUnit.tickServer`: food points to fill from `paste` mB with `energy`
/// FE (all three limits; 0 when full).
pub fn nutrition(food: i32, paste: i32, energy: i32) -> i32 {
    (MAX_FOOD - food).max(0).min(paste.max(0) / PASTE_PER_FOOD).min(energy.max(0) / NUTRITION_ENERGY)
}

/// `FoodData.eat(nutrition, saturationModifier)`: the new food level and saturation.
pub fn eat(food: i32, saturation: f32, n: i32, modifier: f32) -> (i32, f32) {
    let food = (food + n).clamp(0, MAX_FOOD);
    (food, (saturation + n as f32 * modifier * 2.0).clamp(0.0, food as f32))
}

/// FE per unit of breath: 2 x hydrogen's fuel energy density (2 FE/mB, the `chemical_attribute_fuel`
/// data map).
pub const BREATHING_ENERGY: i32 = 4;

/// `ModuleElectrolyticBreathingUnit.getMaxRate`: 2^count in water at eye level, half in rain.
pub fn breathing_rate(count: u8, in_water: bool, in_rain: bool) -> i32 {
    let max = 1 << count.min(8);
    if in_water {
        max
    } else if in_rain {
        max / 2
    } else {
        0
    }
}

/// One tick of breathing: `(air given, hydrogen made, energy used)` at `rate` with `energy` FE, the
/// player's `air` of `max_air`, and room for `room` mB of hydrogen in the jetpack and hand.
pub fn breathe(rate: i32, energy: i32, air: i32, max_air: i32, room: i32) -> (i32, i32, i32) {
    let max_rate = rate.min(energy.max(0) / BREATHING_ENERGY);
    if max_rate <= 0 {
        return (0, 0, 0);
    }
    let hydrogen = room.clamp(0, 2 * max_rate);
    let oxygen = max_rate.min(max_air - air).max(0);
    let used = ((hydrogen + 1) / 2).max(oxygen);
    (oxygen, hydrogen, used * BREATHING_ENERGY)
}

/// `mekaSuitEnergyUsagePotionTick`: FE per effect sped up per tick; each is sped up 9 ticks.
pub const INHALATION_ENERGY: i32 = 40_000;
pub const INHALATION_SPEEDUP: i32 = 9;
/// `mekaSuitMagicDamageRatio` and `mekaSuitEnergyUsageMagicReduce`: the Inhalation Purification
/// Unit takes all magic damage for 1,000 FE a point.
pub const MAGIC_RATIO: f32 = 1.0;
pub const MAGIC_ENERGY: i32 = 1_000;

/// `mekaSuitInventoryChargeRate`: FE a tick the Charge Distribution Unit gives the inventory.
pub const INVENTORY_CHARGE_RATE: i32 = 10_000;

/// `ModuleChargeDistributionUnit.chargeSuit`: the energy of the worn pieces evened out (each
/// `(energy, capacity)`), the total kept; a piece's share never passes its capacity.
pub fn distribute(pieces: &[(i32, i32)]) -> Vec<i32> {
    let total: i64 = pieces.iter().map(|p| i64::from(p.0.max(0))).sum();
    let mut out = vec![0i64; pieces.len()];
    let mut left = total;
    let mut open: Vec<usize> = (0..pieces.len()).collect();
    while left > 0 && !open.is_empty() {
        let share = left / open.len() as i64;
        let extra = left % open.len() as i64;
        let mut next = Vec::new();
        let mut given = 0;
        for (k, &i) in open.iter().enumerate() {
            let want = share + i64::from((k as i64) < extra);
            let room = i64::from(pieces[i].1) - out[i];
            let add = want.min(room);
            out[i] += add;
            given += add;
            if out[i] < i64::from(pieces[i].1) {
                next.push(i);
            }
        }
        left -= given;
        if given == 0 {
            break;
        }
        open = next;
    }
    out.into_iter().map(|v| v as i32).collect()
}

/// `mekaSuitEnergyUsageGravitationalModulation`: FE a tick while flying in survival; the boost key
/// costs 4 times that (`BOOST_ENERGY_MULTIPLIER`).
pub const GRAVITY_ENERGY: i32 = 1_000;
pub const GRAVITY_BOOST_MULTIPLIER: i32 = 4;
/// `SprintBoost` of the Gravitational Modulating and Locomotive Boosting Units.
pub const SPRINT_BOOSTS: [f32; 5] = [0.0, 0.05, 0.1, 0.25, 0.5];
/// `mekaSuitEnergyUsageSprintBoost`.
pub const SPRINT_ENERGY: i32 = 100;

pub fn sprint_boost(index: u32) -> f32 {
    SPRINT_BOOSTS[(index as usize).min(4)]
}

/// `ModuleLocomotiveBoostingUnit.canFunction`: `clampToInt(100 * boost / 0.1)` FE a tick.
pub fn sprint_cost(boost: f32) -> i32 {
    (f64::from(SPRINT_ENERGY) * f64::from(boost) / 0.1).clamp(0.0, f64::from(i32::MAX)) as i32
}

/// `ModuleLocomotiveBoostingUnit.tick`: the boost, a fifth in the air and a fifth in water.
pub fn sprint_push(boost: f32, on_ground: bool, in_water: bool) -> f32 {
    let mut b = boost;
    if !on_ground {
        b /= 5.0;
    }
    if in_water {
        b /= 5.0;
    }
    b
}

/// `Entity.moveRelative(amount, (0, 0, 1))`: forward along the yaw (degrees).
pub fn forward(amount: f32, yaw: f32) -> [f64; 3] {
    let (sin, cos) = (yaw.to_radians().sin(), yaw.to_radians().cos());
    [f64::from(-sin * amount), 0.0, f64::from(cos * amount)]
}

/// `ModuleHydraulicPropulsionUnit.JumpBoost`.
pub const JUMP_BOOSTS: [f32; 5] = [0.0, 0.5, 1.0, 3.0, 5.0];
/// `mekaSuitBaseJumpEnergyUsage`.
pub const JUMP_ENERGY: i32 = 1_000;

pub fn jump_boost(index: u32) -> f32 {
    JUMP_BOOSTS[(index as usize).min(4)]
}

/// `CommonPlayerTickHandler.onLivingJump`: `ceil(1000 * boost / 0.1)` FE a jump.
pub fn jump_cost(boost: f32) -> i32 {
    (JUMP_ENERGY as f32 * boost / 0.1).ceil() as i32
}

/// The upward push of a boosted jump: the square root while the Locomotive Boosting Unit runs.
pub fn jump_push(boost: f32, sprint_boosting: bool) -> f32 {
    if sprint_boosting { boost.sqrt() } else { boost }
}

/// `mekaSuitSolarRechargingRate`: FE a tick at the peak, per unit.
pub const SOLAR_RATE: f64 = 500.0;

/// `ModuleSolarRechargingUnit.tickServer`: `clampToInt(500 * peak * brightness * units)` when the
/// sun is seen (0 otherwise).
pub fn solar_charge(units: u8, sees_sun: bool, brightness: f32, peak: f32) -> i32 {
    if !sees_sun {
        return 0;
    }
    (SOLAR_RATE * f64::from(peak) * f64::from(brightness) * f64::from(units)).clamp(0.0, f64::from(i32::MAX)) as i32
}

/// `mekaSuitGeothermalChargingRate`: FE a tick per unit per scaled degree.
pub const GEOTHERMAL_RATE: f64 = 10.0;
/// `HeatAPI.AMBIENT_TEMP` and lava's temperature (`FluidType` default for hot fluids: 1300 K).
pub const AMBIENT_TEMP: f64 = 300.0;
pub const LAVA_TEMP: f64 = 1_300.0;
/// `mekaSuitHeatDamageReductionRatio`: the share of fire damage the unit takes, at 8 units.
pub const HEAT_RATIO: f32 = 0.8;

/// `ModuleGeothermalGeneratorUnit.tickServer`: `fluid_height` of lava over the legs (0 to
/// `leg_height`; under 0.25 does not count), at least 200 degrees on fire.
pub fn geothermal_charge(units: u8, lava_height: f64, leg_height: f64, on_fire: bool) -> i32 {
    let mut degrees = if lava_height >= 0.25 { (LAVA_TEMP - AMBIENT_TEMP) * lava_height.min(leg_height) / leg_height } else { 0.0 };
    if on_fire && degrees < 200.0 {
        degrees = 200.0;
    }
    (f64::from(units) * GEOTHERMAL_RATE * degrees).clamp(0.0, f64::from(i32::MAX)) as i32
}

/// The share of fire damage the Geothermal Generator Unit takes (no energy).
pub fn heat_ratio(units: u8) -> f32 {
    HEAT_RATIO * f32::from(units.min(8)) / 8.0
}

/// `mekaSuitJetpackMaxStorage`: hydrogen per installed Jetpack Unit (24 buckets).
pub const JETPACK_STORAGE: i32 = 24_000;
/// `ModuleJetpackUnit.ThrustMultiplier`.
pub const THRUST_MULTS: [f32; 5] = [0.5, 1.0, 2.0, 3.0, 4.0];

/// The jetpack unit's hydrogen tank.
pub fn jetpack_capacity(units: u8) -> i32 {
    JETPACK_STORAGE * i32::from(units)
}

/// `ItemMekaSuitArmor.useJetpackFuel`: `ceil(mult)` mB a tick (thrust 0.15 per mB) of the mode's
/// multiplier (hover has its own).
pub fn jet_fuel(jetpack: &Installed) -> i32 {
    let hover = jetpack.get("jetpack_mode") == 1;
    let i = jetpack.get(if hover { "jetpack_mult.hover" } else { "jetpack_mult" });
    THRUST_MULTS[(i as usize).min(4)].ceil() as i32
}

/// `ItemMekaSuitArmor` laser dissipation and refraction per piece (`LaserDissipationHandler`).
pub fn laser(c: Container) -> (f32, f32) {
    match c {
        Container::Helmet => (0.15, 0.2),
        Container::Body => (0.3, 0.4),
        Container::Pants => (0.1875, 0.25),
        Container::Boots => (0.1125, 0.15),
        Container::Tool => (0.0, 0.0),
    }
}

// --- Meka-Tool area modules -----------------------------------------------------------------------

/// `ModuleBlastingUnit.BlastRadius`: the radius per config index.
pub fn blast_radius(index: u32) -> i32 {
    index.min(4) as i32
}

/// `IBlastingItem.findPositions`: the blasted plane around `pos` for the side hit (`face`: 0 down,
/// 1 up, 2 north, 3 south, 4 west, 5 east). Up and down: a flat square; the sides: from one below
/// to `2r - 1` above.
pub fn blast_positions(pos: [i32; 3], face: usize, r: i32) -> Vec<[i32; 3]> {
    if r <= 0 {
        return Vec::new();
    }
    let (lo, hi) = match face {
        0 | 1 => ([-r, 0, -r], [r, 0, r]),
        4 | 5 => ([0, -1, -r], [0, 2 * r - 1, r]),
        _ => ([-r, -1, 0], [r, 2 * r - 1, 0]),
    };
    let mut out = Vec::new();
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                out.push([pos[0] + x, pos[1] + y, pos[2] + z]);
            }
        }
    }
    out
}

/// The side of a block a look direction hits: the opposite of its strongest axis.
pub fn hit_face(look: [f64; 3]) -> usize {
    let a = look.map(f64::abs);
    if a[1] >= a[0] && a[1] >= a[2] {
        if look[1] < 0.0 { 1 } else { 0 }
    } else if a[0] >= a[2] {
        if look[0] < 0.0 { 5 } else { 4 }
    } else if look[2] < 0.0 {
        3
    } else {
        2
    }
}

/// `ModuleFarmingUnit.FarmingRadius`: the diameter per config index.
pub const FARMING_DIAMETERS: [i32; 5] = [0, 1, 3, 5, 7];
/// `mekaToolEnergyUsageHoe`, `...Shovel`, `...Axe`: FE per block.
pub const FARMING_ENERGY: i32 = 10;
/// `mekaToolEnergyUsageShearEntity`: FE per mob sheared.
pub const SHEAR_ENTITY_ENERGY: i32 = 10;

/// The Farming Unit's tools, in the order it tries them (`ModuleFarmingUnit.TOOL_FUNCTIONS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Farm {
    Strip,
    Flatten,
    Till,
}

/// Vanilla's block transforms (the `neoforge:block_transformer` axe, shovel and hoe entries): what
/// the unit makes of `block` clicked on `face` with `air_above`. Stripping logs, wood, stems and
/// hyphae; dirt paths from grass and dirt; farmland from grass, dirt and paths, dirt from coarse
/// and rooted dirt. Not covered: copper scraping and waxing, campfire dousing.
pub fn farm_transform(block: &str, face: usize, air_above: bool) -> Option<(Farm, String)> {
    let name = block.strip_prefix("minecraft:")?;
    let wood = ["_log", "_wood", "_hyphae"].iter().any(|s| name.ends_with(s))
        || matches!(name, "crimson_stem" | "warped_stem" | "bamboo_block");
    if wood && !name.starts_with("stripped_") {
        return Some((Farm::Strip, format!("minecraft:stripped_{name}")));
    }
    let top = face != 0 && air_above;
    if top && matches!(name, "grass_block" | "dirt" | "podzol" | "coarse_dirt" | "mycelium" | "rooted_dirt") {
        return Some((Farm::Flatten, "minecraft:dirt_path".into()));
    }
    match name {
        "dirt_path" if top => Some((Farm::Till, "minecraft:farmland".into())),
        "rooted_dirt" => Some((Farm::Till, "minecraft:dirt".into())),
        _ => None,
    }
}

/// `FlatToolAOEData` (shovel and hoe: a square around the block) and `AxeToolAOEData` (the plane
/// facing the clicked side), `r` blocks out from `pos`.
pub fn farm_positions(pos: [i32; 3], face: usize, r: i32, tool: Farm) -> Vec<[i32; 3]> {
    let reach = match (tool, face) {
        (Farm::Strip, 4 | 5) => [0, r, r],
        (Farm::Strip, 2 | 3) => [r, r, 0],
        _ => [r, 0, r],
    };
    let mut out = Vec::new();
    for x in -reach[0]..=reach[0] {
        for y in -reach[1]..=reach[1] {
            for z in -reach[2]..=reach[2] {
                out.push([pos[0] + x, pos[1] + y, pos[2] + z]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(id: &str) -> &'static Def {
        find(id).unwrap()
    }

    #[test]
    fn table_is_consistent() {
        assert_eq!(MODULES.len(), 33);
        for m in MODULES {
            assert!(m.max >= 1 && !m.on.is_empty(), "{}", m.id);
            assert_eq!(MODULES.iter().filter(|o| o.id == m.id).count(), 1, "{}", m.id);
            for c in m.configs {
                if let Kind::Enum { values, default, .. } = c.kind {
                    assert!((default as usize) < values.len(), "{} {}", m.id, c.name);
                }
            }
        }
        assert_eq!(path("mekanism:energy_unit"), "energy_unit");
        assert_eq!(rarity("mekanism:energy_unit"), "uncommon");
        assert_eq!(rarity("mekanismgenerators:solar_recharging_unit"), "rare");
        let r = Installed::restore(d("mekanism:excavation_escalation_unit"), 9, false, true, &[5]);
        assert_eq!((r.count, r.value(0)), (4, 5));
        let r = Installed::restore(d("mekanism:excavation_escalation_unit"), 1, true, false, &[5]);
        assert_eq!(r.value(0), 2);
        assert!(d("mekanism:energy_unit").supports(Container::Tool));
        assert!(!d("mekanism:jetpack_unit").supports(Container::Tool));
    }

    #[test]
    fn install_respects_support_and_max() {
        let mut m = Modules::default();
        let unit = d("mekanism:energy_unit");
        assert_eq!(m.install(Container::Tool, unit, 3), 3);
        assert_eq!(m.install(Container::Tool, unit, 10), 5);
        assert_eq!(m.count(unit.id), 8);
        assert_eq!(m.can_install(Container::Tool, unit), Err(Refusal::Full));
        assert_eq!(m.install(Container::Tool, unit, 1), 0);
        let jet = d("mekanism:jetpack_unit");
        assert_eq!(m.can_install(Container::Tool, jet), Err(Refusal::Unsupported));
        assert_eq!(m.install(Container::Tool, jet, 1), 0);
        assert_eq!(m.install(Container::Body, jet, 1), 1);
    }

    #[test]
    fn remove_takes_the_entry_when_empty() {
        let mut m = Modules::default();
        let fortune = d("mekanism:fortune_unit");
        m.install(Container::Tool, fortune, 3);
        assert_eq!(m.remove(fortune.id, 1), 1);
        assert_eq!(m.count(fortune.id), 2);
        assert_eq!(m.remove(fortune.id, 5), 2);
        assert!(m.get(fortune.id).is_none());
        assert_eq!(m.remove(fortune.id, 1), 0);
    }

    #[test]
    fn exclusive_modules_switch_each_other_off() {
        let mut m = Modules::default();
        m.install(Container::Tool, d("mekanism:silk_touch_unit"), 1);
        m.install(Container::Tool, d("mekanism:fortune_unit"), 1);
        // The newer one wins on install.
        assert!(!m.get("mekanism:silk_touch_unit").unwrap().enabled);
        assert!(m.get("mekanism:fortune_unit").unwrap().enabled);
        assert!(m.set_enabled("mekanism:silk_touch_unit", true));
        assert!(!m.get("mekanism:fortune_unit").unwrap().enabled);
        assert_eq!(m.enchantments(), vec![("minecraft:silk_touch", 1)]);
        // Energy Units cannot be switched off.
        m.install(Container::Tool, d("mekanism:energy_unit"), 1);
        assert!(!m.set_enabled("mekanism:energy_unit", false));
    }

    #[test]
    fn only_one_module_takes_the_mode_key() {
        let mut m = Modules::default();
        m.install(Container::Tool, d("mekanism:excavation_escalation_unit"), 1);
        m.install(Container::Tool, d("mekanism:vein_mining_unit"), 1);
        assert!(!m.get("mekanism:excavation_escalation_unit").unwrap().mode_change);
        assert!(m.get("mekanism:vein_mining_unit").unwrap().mode_change);
        assert!(m.set_mode_change("mekanism:excavation_escalation_unit", true));
        assert!(!m.get("mekanism:vein_mining_unit").unwrap().mode_change);
        // The elytra unit starts without it.
        let mut b = Modules::default();
        b.install(Container::Body, d("mekanism:elytra_unit"), 1);
        assert!(!b.get("mekanism:elytra_unit").unwrap().mode_change);
    }

    #[test]
    fn enum_configs_are_bounded_by_the_count() {
        let mut m = Modules::default();
        let ex = d("mekanism:excavation_escalation_unit");
        m.install(Container::Tool, ex, 1);
        // 1 installed: off, slow, normal only.
        assert_eq!(m.get(ex.id).unwrap().bound(0), 3);
        assert!(!m.set_value(ex.id, 0, 3));
        m.install(Container::Tool, ex, 3);
        assert!(m.set_value(ex.id, 0, 5));
        assert_eq!(m.efficiency(), 128.0);
        // Taking modules out clamps the mode.
        m.remove(ex.id, 3);
        assert_eq!(m.get(ex.id).unwrap().value(0), 2);
        assert_eq!(m.efficiency(), 16.0);
        m.cycle_value(ex.id, 0);
        assert_eq!(m.efficiency(), 0.0);
    }

    #[test]
    fn swim_boost_exists_from_four_units() {
        let mut m = Modules::default();
        let h = d("mekanism:hydrostatic_repulsor_unit");
        m.install(Container::Pants, h, 3);
        assert!(!m.get(h.id).unwrap().has(0));
        assert!(!m.set_value(h.id, 0, 0));
        m.install(Container::Pants, h, 1);
        assert_eq!(m.get(h.id).unwrap().get("swim_boost"), 1);
    }

    #[test]
    fn energy_doubles_per_unit_and_fits_an_i32() {
        assert_eq!(capacity(0), 16_000_000);
        assert_eq!(capacity(3), 128_000_000);
        assert_eq!(capacity(7), 2_048_000_000);
        assert_eq!(capacity(8), i32::MAX);
        assert_eq!(charge_rate(8), 25_600_000);
    }

    #[test]
    fn meka_tool_numbers() {
        let mut m = Modules::default();
        assert_eq!(m.efficiency(), 4.0);
        assert_eq!(m.destroy_energy_base(), 40);
        assert_eq!(destroy_energy(40, 0.0), 20);
        assert_eq!(destroy_energy(1, 0.0), 1);
        m.install(Container::Tool, d("mekanism:silk_touch_unit"), 1);
        assert_eq!(m.destroy_energy_base(), 400);
        // Attack Amplification: med (8) by default, 4,000 FE a hit.
        m.install(Container::Tool, d("mekanism:attack_amplification_unit"), 1);
        assert_eq!(m.attack_bonus(), (8, 4_000));
        assert_eq!(m.attack_damage(10_000), 12.0);
        assert_eq!(m.attack_damage(2_000), 8.0);
        assert_eq!(teleport_energy(100.0), 10_000);
        // Vein mining: extended needs the flag.
        m.install(Container::Tool, d("mekanism:vein_mining_unit"), 2);
        assert_eq!(m.vein(), Some(0));
        m.set_value("mekanism:vein_mining_unit", 0, 1);
        m.set_value("mekanism:vein_mining_unit", 1, 2);
        assert_eq!(m.vein(), Some(4));
        assert_eq!(vein_energy(40, 3.0, 2, false), 80);
        assert_eq!(vein_energy(40, 3.0, 4, true), 160);
    }

    #[test]
    fn vein_spreads_through_ores_and_stops_in_range() {
        let line = |p: [i32; 3]| p[1] == 0 && p[2] == 0 && (0..10).contains(&p[0]);
        let ore = vein_positions([0, 0, 0], true, 0, line);
        assert_eq!(ore.len(), 10);
        assert_eq!(ore[9], ([9, 0, 0], 9));
        // A non-ore block only spreads below the extended range.
        assert_eq!(vein_positions([0, 0, 0], false, 0, line).len(), 1);
        assert_eq!(vein_positions([0, 0, 0], false, 3, line).len(), 4);
        // At most 1 + 128 blocks.
        assert_eq!(vein_positions([0, 0, 0], true, 0, |p| p[1] == 0 && p[2] == 0).len(), 1 + VEIN_COUNT);
    }

    #[test]
    fn suit_absorbs_with_energy() {
        // Body armor: 40 % of 10 damage = 4 points, 400,000 FE.
        assert_eq!(absorb(1_000_000, 10.0, 0.4, 0.0, SUIT_ENERGY_DAMAGE), (0.4, 400_000));
        // Half the energy: half the share.
        let (share, used) = absorb(200_000, 10.0, 0.4, 0.0, SUIT_ENERGY_DAMAGE);
        assert!((share - 0.2).abs() < 1e-6);
        assert_eq!(used, 200_000);
        assert_eq!(absorb(0, 10.0, 0.4, 0.0, SUIT_ENERGY_DAMAGE), (0.0, 0));
        // Capped by what is left to absorb.
        assert_eq!(absorb(1_000_000, 10.0, 0.4, 0.9, SUIT_ENERGY_DAMAGE).0, 0.1f32.max(1.0 - 0.9));
        let all: f32 = [Container::Helmet, Container::Body, Container::Pants, Container::Boots].iter().map(|c| c.absorption()).sum();
        assert!((all - 1.0).abs() < 1e-6);
    }

    #[test]
    fn suit_module_attributes() {
        let mut p = Modules::default();
        p.install(Container::Pants, d("mekanism:motorized_servo_unit"), 5);
        p.install(Container::Pants, d("mekanism:gyroscopic_stabilization_unit"), 1);
        let a = suit_attributes(Container::Pants, &p);
        assert!((a[0].2 - 0.75).abs() < 1e-9);
        assert_eq!(a[1].0, "minecraft:submerged_mining_speed");
        let mut b = Modules::default();
        b.install(Container::Boots, d("mekanism:hydraulic_propulsion_unit"), 1);
        assert_eq!(suit_attributes(Container::Boots, &b), vec![("minecraft:step_height", "mekanism:step_assist", 0.5)]);
        b.install(Container::Boots, d("mekanism:frost_walker_unit"), 2);
        assert_eq!(b.enchantments(), vec![("minecraft:frost_walker", 2)]);
    }

    #[test]
    fn station_installs_after_ten_ticks() {
        let (mut e, mut p, mut done) = (STATION_CAPACITY, 0, false);
        for _ in 0..STATION_TICKS {
            assert!(!done);
            (e, p, done) = station_tick(e.max(STATION_USAGE), p, true);
        }
        assert!(done);
        assert_eq!(p, 0);
        assert_eq!(station_tick(5, 3, true), (5, 0, false));
        assert_eq!(station_tick(40, 3, false), (40, 0, false));
    }

    #[test]
    fn station_data_round_trips() {
        let mut m = Modules::default();
        m.install(Container::Tool, d("mekanism:vein_mining_unit"), 3);
        m.set_value("mekanism:vein_mining_unit", 0, 1);
        m.set_value("mekanism:vein_mining_unit", 1, 3);
        let s = unpack(pack(&m.0[0])).unwrap();
        assert!(pack(&m.0[0]).iter().all(|v| (0..=0xFFFF).contains(v)));
        assert_eq!(s.def.id, "mekanism:vein_mining_unit");
        assert_eq!((s.count, s.enabled, s.mode_change, s.values), (3, true, true, [1, 3, 0]));
        assert!(unpack([0, 0]).is_none());
        // The fullest containers fit the menu.
        for c in [Container::Tool, Container::Body] {
            assert_eq!(MODULES.iter().filter(|d| d.supports(c)).count(), MAX_TYPES);
        }
        for b in [Button::Toggle, Button::ModeChange, Button::Remove, Button::Cycle(2)] {
            assert_eq!(parse_button(button_id(5, b)), Some((5, b)));
        }
        assert_eq!(m.press(0, Button::Remove), (true, Some(d("mekanism:vein_mining_unit"))));
        assert_eq!(m.count("mekanism:vein_mining_unit"), 2);
        assert_eq!(m.press(3, Button::Toggle), (false, None));
    }

    #[test]
    fn mode_key_cycles_the_active_module() {
        let mut m = Modules::default();
        m.install(Container::Tool, d("mekanism:excavation_escalation_unit"), 4);
        let (id, text) = m.change_mode().unwrap();
        assert_eq!(id, "mekanism:excavation_escalation_unit");
        assert_eq!(text, "Efficiency: 32");
        assert!(Modules::default().change_mode().is_none());
    }

    #[test]
    fn color_modulation_is_refused() {
        let m = Modules::default();
        assert_eq!(m.can_install(Container::Helmet, d("mekanism:color_modulation_unit")), Err(Refusal::Unavailable));
        assert!(unavailable("mekanism:energy_unit").is_none());
    }

    #[test]
    fn suit_numbers_match_upstream() {
        assert_eq!(magnet_cost(magnet_range(1)), 250);
        assert_eq!(magnet_cost(magnet_range(4)), 2_500);
        let v = magnet_pull([0.0, 64.0, 0.0], [0.0; 3], [3.0, 64.5, -0.5]);
        assert!((v[0] + 0.6).abs() < 1e-9 && (v[1] + 0.1).abs() < 1e-9 && (v[2] - 0.1).abs() < 1e-9);
        // 6 food missing, 200 mB = 4 foods, energy for 5.
        assert_eq!(nutrition(14, 200, 100_000), 4);
        assert_eq!(nutrition(20, 50_000, i32::MAX), 0);
        assert_eq!(eat(14, 0.0, 4, PASTE_SATURATION), (18, 6.4));
        assert_eq!(breathing_rate(4, true, true), 16);
        assert_eq!(breathing_rate(4, false, true), 8);
        assert_eq!(breathing_rate(4, false, false), 0);
        // Rate 16, 10 air missing, room for 5 mB: 10 air for 40 FE.
        assert_eq!(breathe(16, 1_000, 290, 300, 5), (10, 5, 40));
        assert_eq!(breathe(16, 3, 0, 300, 100), (0, 0, 0));
        assert_eq!(distribute(&[(100, 1_000), (0, 1_000), (50, 30)]), vec![60, 60, 30]);
        assert_eq!(distribute(&[(7, 100), (0, 100)]).iter().sum::<i32>(), 7);
        assert_eq!(sprint_cost(sprint_boost(1)), 50);
        assert_eq!(sprint_cost(sprint_boost(4)), 500);
        assert!((sprint_push(0.5, false, true) - 0.02).abs() < 1e-6);
        let f = forward(1.0, 90.0);
        assert!((f[0] + 1.0).abs() < 1e-6 && f[2].abs() < 1e-6);
        assert_eq!(jump_cost(jump_boost(1)), 5_000);
        assert_eq!(jump_cost(jump_boost(4)), 50_000);
        assert_eq!(jump_push(4.0, true), 2.0);
        assert_eq!(solar_charge(2, true, 1.0, 1.0), 1_000);
        assert_eq!(solar_charge(2, false, 1.0, 1.0), 0);
        assert_eq!(geothermal_charge(1, 0.7, 0.7, false), 10_000);
        assert_eq!(geothermal_charge(2, 0.0, 0.7, true), 4_000);
        assert_eq!(geothermal_charge(1, 0.2, 0.7, false), 0);
        assert_eq!(heat_ratio(4), 0.4);
        assert_eq!(jetpack_capacity(3), 72_000);
    }

    #[test]
    fn jetpack_fuel_follows_the_mode() {
        let mut m = Modules::default();
        m.install(Container::Body, d("mekanism:jetpack_unit"), 4);
        let id = "mekanism:jetpack_unit";
        assert_eq!(jet_fuel(m.get(id).unwrap()), 1);
        m.set_value(id, 1, 4);
        assert_eq!(jet_fuel(m.get(id).unwrap()), 4);
        m.set_value(id, 0, 1);
        m.set_value(id, 2, 0);
        assert_eq!(jet_fuel(m.get(id).unwrap()), 1);
    }

    #[test]
    fn blasting_planes() {
        assert_eq!(blast_positions([0, 0, 0], 1, 1).len(), 9);
        let side = blast_positions([0, 10, 0], 2, 2);
        assert_eq!(side.len(), 5 * 5);
        assert!(side.iter().all(|p| p[2] == 0 && (9..=13).contains(&p[1])));
        assert!(blast_positions([0, 0, 0], 1, 0).is_empty());
        assert_eq!(hit_face([0.0, -1.0, 0.1]), 1);
        assert_eq!(hit_face([0.9, 0.1, 0.1]), 4);
        assert_eq!(hit_face([0.1, 0.1, -0.9]), 3);
    }

    #[test]
    fn farming_transforms() {
        assert_eq!(farm_transform("minecraft:oak_log", 2, false), Some((Farm::Strip, "minecraft:stripped_oak_log".into())));
        assert_eq!(farm_transform("minecraft:stripped_oak_log", 2, false), None);
        assert_eq!(farm_transform("minecraft:warped_stem", 2, false), Some((Farm::Strip, "minecraft:stripped_warped_stem".into())));
        assert_eq!(farm_transform("minecraft:mushroom_stem", 2, false), None);
        assert_eq!(farm_transform("minecraft:pumpkin_stem", 1, true), None);
        assert_eq!(farm_transform("minecraft:grass_block", 1, true), Some((Farm::Flatten, "minecraft:dirt_path".into())));
        assert_eq!(farm_transform("minecraft:grass_block", 1, false), None);
        assert_eq!(farm_transform("minecraft:dirt_path", 1, true), Some((Farm::Till, "minecraft:farmland".into())));
        assert_eq!(farm_transform("minecraft:stone", 1, true), None);
        assert_eq!(farm_positions([0, 0, 0], 1, 1, Farm::Till).len(), 9);
        assert!(farm_positions([0, 5, 0], 4, 1, Farm::Strip).iter().all(|p| p[0] == 0));
        assert_eq!(FARMING_DIAMETERS[4], 7);
    }
}
