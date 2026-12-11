//! Mekanism's side configuration and the Configurator's modes, without Horizon types, so
//! `logic/energy` tests them with plain `cargo test` (it includes this file by path).
//!
//! Upstream (Mekanism 26.3): `TileComponentConfig` keeps one `ConfigInfo` per `TransmissionType`:
//! a `DataType` for each `RelativeSide` and an `ejecting` flag (`TileComponentEjector`). Each data
//! type stands for a set of slots, tanks or the energy container (`ISlotInfo`), which the side
//! reaches. The Configurator (`ItemConfigurator`) views and cycles a side's data type, empties an
//! inventory, rotates and dismantles.
//!
//! Here: machines (`machine::MACHINES`) have item, fluid, chemical and energy configs; the Energy
//! Cube keeps its own energy config (`cube::Sides`, NBT `mekanism_sides`). A machine's config is
//! saved per transmission as NBT `mekanism_config_<items|fluids|chemicals|energy>`: a byte array of
//! the six data types (upstream ordinals) by relative side in `cube`'s order (front, back, left,
//! right, top, bottom; upstream's `RelativeSide` order is front, left, right, back, top, bottom),
//! then one byte, 1 when that transmission ejects. A machine without the key behaves exactly as
//! before side configuration existed: `legacy` is that behaviour as a config.

use super::cube;
use super::factory::Factory;
use super::machine::{Machine, Op};

/// Mekanism's `DataType`, with its ordinals (saved and in menu data).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataType {
    None = 0,
    Input = 1,
    Input1 = 2,
    Input2 = 3,
    Output = 4,
    Output1 = 5,
    Output2 = 6,
    InputOutput = 7,
    Energy = 8,
    Extra = 9,
}

pub const DATA_TYPES: [DataType; 10] = [
    DataType::None,
    DataType::Input,
    DataType::Input1,
    DataType::Input2,
    DataType::Output,
    DataType::Output1,
    DataType::Output2,
    DataType::InputOutput,
    DataType::Energy,
    DataType::Extra,
];

impl DataType {
    /// Unknown ordinals read as none (`ByIdMap.OutOfBoundsStrategy.ZERO`).
    pub fn from_byte(b: u8) -> DataType {
        DATA_TYPES.get(b as usize).copied().unwrap_or(DataType::None)
    }

    /// `DataType.canOutput`: what the ejector pushes out of.
    pub fn can_output(self) -> bool {
        matches!(self, DataType::Output | DataType::Output1 | DataType::Output2 | DataType::InputOutput)
    }

    /// Whether a side of this type lets things in. Upstream's slot infos: input types take, output
    /// types give, input/output, energy and extra both (`TileComponentConfig.setupItemIOConfig`).
    pub fn can_input(self) -> bool {
        !matches!(self, DataType::None | DataType::Output | DataType::Output1 | DataType::Output2)
    }

    /// `MekanismLang.SIDE_DATA_*`.
    pub fn name(self) -> &'static str {
        match self {
            DataType::None => "None",
            DataType::Input => "Input",
            DataType::Input1 => "Input (1)",
            DataType::Input2 => "Input (2)",
            DataType::Output => "Output",
            DataType::Output1 => "Output (1)",
            DataType::Output2 => "Output (2)",
            DataType::InputOutput => "Input/Output",
            DataType::Energy => "Energy",
            DataType::Extra => "Extra",
        }
    }

    /// A short label for a side button.
    pub fn short(self) -> &'static str {
        match self {
            DataType::None => "-",
            DataType::Input | DataType::Input1 | DataType::Input2 => "I",
            DataType::Output | DataType::Output1 | DataType::Output2 => "O",
            DataType::InputOutput => "IO",
            DataType::Energy => "E",
            DataType::Extra => "X",
        }
    }

    /// The data type's `EnumColor` as ARGB (gray, dark red, orange, dark blue, dark aqua, purple,
    /// dark green, yellow).
    pub fn argb(self) -> u32 {
        match self {
            DataType::None => 0xFF6B7075,
            DataType::Input | DataType::Input1 => 0xFFAA0000,
            DataType::Input2 => 0xFFFFA500,
            DataType::Output | DataType::Output1 => 0xFF0000AA,
            DataType::Output2 => 0xFF00AAAA,
            DataType::InputOutput => 0xFFAA00AA,
            DataType::Energy => 0xFF00AA00,
            DataType::Extra => 0xFFFFFF55,
        }
    }
}

/// Mekanism's `TransmissionType` as far as it is ported (no heat), in the Configurator's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transmission {
    Item = 0,
    Fluid = 1,
    Chemical = 2,
    Energy = 3,
}

pub const TRANSMISSIONS: [Transmission; 4] = [Transmission::Item, Transmission::Fluid, Transmission::Chemical, Transmission::Energy];

impl Transmission {
    /// The NBT key of a machine's config of this transmission (`TransmissionType.getTransmission`).
    pub fn key(self) -> &'static str {
        match self {
            Transmission::Item => "mekanism_config_items",
            Transmission::Fluid => "mekanism_config_fluids",
            Transmission::Chemical => "mekanism_config_chemicals",
            Transmission::Energy => "mekanism_config_energy",
        }
    }

    /// A row label that fits left of the side buttons on the side config panel.
    pub fn label(self) -> &'static str {
        match self {
            Transmission::Item => "Item",
            Transmission::Fluid => "Fluid",
            Transmission::Chemical => "Chem",
            Transmission::Energy => "Enrg",
        }
    }

    /// `MekanismLang.TRANSMISSION_TYPE_*`.
    pub fn name(self) -> &'static str {
        match self {
            Transmission::Item => "Items",
            Transmission::Fluid => "Fluids",
            Transmission::Chemical => "Chemicals",
            Transmission::Energy => "Energy",
        }
    }
}

/// One transmission's config: a data type by relative side (`cube`'s order) and whether it ejects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub sides: [DataType; 6],
    pub eject: bool,
}

impl Config {
    /// The saved form: six data type ordinals, then the eject flag.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b: Vec<u8> = self.sides.iter().map(|&d| d as u8).collect();
        b.push(self.eject as u8);
        b
    }

    /// The saved form read back; none unless it has the six sides (a missing eject byte is off).
    pub fn from_bytes(b: &[u8]) -> Option<Config> {
        if b.len() < 6 {
            return None;
        }
        Some(Config {
            sides: std::array::from_fn(|i| DataType::from_byte(b[i])),
            eject: b.get(6).is_some_and(|&e| e != 0),
        })
    }

    /// The relative sides of data type `d` turned to world directions (`getSidesForData`).
    pub fn sides_of(&self, d: DataType, facing: usize) -> Vec<usize> {
        (0..6).filter(|&rel| self.sides[rel] == d).map(|rel| cube::absolute(rel, facing)).collect()
    }
}

/// What one data type of one transmission reaches on a block: slots or tanks by their index in the
/// block entity (empty for energy, which is the one buffer).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slots {
    pub data: DataType,
    pub of: Vec<usize>,
}

/// Whether tank `tank` of machine `m` holds a fluid (else a chemical): the Separator's, Washer's and
/// Reaction Chamber's first, the Rotary Condensentrator's second and the Liquifier's paste.
pub fn fluid_tank(m: &Machine, tank: usize) -> bool {
    match m.op {
        Op::Separate | Op::Wash | Op::React => tank == 0,
        Op::Rotate(_) => tank == super::machine::ROTARY_FLUID,
        _ => m.block == "mekanism:nutritional_liquifier",
    }
}

/// The data types machine `m` supports for transmission `t` and what each reaches, in upstream
/// ordinal order (`ConfigInfo.addSlotInfo` as `TileComponentConfig.setupItemIOConfig`,
/// `setupItemIOExtraConfig`, `setupIOConfig`, `setupInputConfig` and `setupOutputConfig` set them up).
/// Empty when `m` has no config of `t`. Not ported: the energy slot (`DataType.ENERGY`), and the
/// `_1`/`_2` data types of machines with two inputs or outputs of one kind (one data type covers both).
pub fn layout(m: &Machine, t: Transmission) -> Vec<Slots> {
    let mut out = Vec::new();
    let mut push = |data, of: Vec<usize>| {
        if !of.is_empty() {
            out.push(Slots { data, of });
        }
    };
    match t {
        Transmission::Item => {
            // The tank item slots join: fill slots are inputs, drain and output slots outputs (a machine
            // without an item input, such as the Infuser, has only those).
            let input: Vec<usize> = m.input.into_iter().chain(m.tail_inputs()).collect();
            let outputs = [m.outputs(), m.tail_outputs()].concat();
            let both = if input.is_empty() || outputs.is_empty() { Vec::new() } else { [input.clone(), outputs.clone()].concat() };
            push(DataType::Input, input);
            push(DataType::Output, outputs);
            push(DataType::InputOutput, both);
            push(DataType::Extra, second(m).into_iter().collect());
        }
        Transmission::Fluid | Transmission::Chemical => {
            let Some(tanks) = m.tanks else { return out };
            let fluid = t == Transmission::Fluid;
            let kind = |list: &[usize]| list.iter().copied().filter(|&i| fluid_tank(m, i) == fluid).collect::<Vec<_>>();
            let (ins, outs) = (kind(tanks.inputs), kind(tanks.outputs));
            let mut both: Vec<usize> = ins.iter().chain(&outs).copied().collect();
            both.sort_unstable();
            both.dedup();
            let both = if ins.is_empty() || outs.is_empty() { Vec::new() } else { both };
            push(DataType::Input, ins);
            push(DataType::Output, outs);
            push(DataType::InputOutput, both);
        }
        Transmission::Energy => {
            // `setupInputConfig(ENERGY, energyContainer)`; the Solar Neutron Activator has none.
            if !m.solar() {
                out.push(Slots { data: DataType::Input, of: Vec::new() });
            }
        }
    }
    out
}

/// The machine's second item input: the slot that fills its chemical buffer, else the Combiner's
/// extra input (upstream's `EXTRA` slot).
fn second(m: &Machine) -> Option<usize> {
    m.buffer.map(|b| b.slot).or(m.extra)
}

/// What data type `d` reaches of `t` on `m`: none when `m` does not support it (or for `NONE`).
pub fn slots_of(m: &Machine, t: Transmission, d: DataType) -> Option<Slots> {
    layout(m, t).into_iter().find(|s| s.data == d)
}

/// Whether `m` supports data type `d` for `t` (`ConfigInfo.supports`; none always).
pub fn supports(m: &Machine, t: Transmission, d: DataType) -> bool {
    d == DataType::None || slots_of(m, t, d).is_some()
}

/// The next (or previous) supported data type after `d` (`ConfigInfo.incrementDataType`).
pub fn cycle(m: &Machine, t: Transmission, d: DataType, forward: bool) -> DataType {
    let n = DATA_TYPES.len();
    let at = d as usize;
    (1..=n)
        .map(|step| if forward { (at + step) % n } else { (at + n - step) % n })
        .map(|i| DATA_TYPES[i])
        .find(|&next| supports(m, t, next))
        .unwrap_or(DataType::None)
}

/// The config that matches how machine `m` behaved before side configuration existed (its block's
/// static Horizon sides): the item faces of `process::container` (the top fills the input, the
/// bottom gives the outputs, the four others fill the second input or the input), every tank and
/// the energy buffer on every side, and the output tanks ejected to every side. None when `m` has
/// no config of `t`. Machines only face horizontally, so top and bottom are up and down.
pub fn legacy(m: &Machine, t: Transmission) -> Option<Config> {
    let types = layout(m, t);
    if types.is_empty() {
        return None;
    }
    let has = |d: DataType| types.iter().any(|s| s.data == d);
    let pick = |order: &[DataType]| order.iter().copied().find(|&d| has(d)).unwrap_or(DataType::None);
    let sides = match t {
        Transmission::Item => {
            // A machine whose only item slots are tank item slots had no item faces before.
            if m.input.is_none() && m.outputs().is_empty() && second(m).is_none() {
                [DataType::None; 6]
            } else {
                let horizontal = pick(&[DataType::Extra, DataType::Input]);
                let mut s = [horizontal; 6];
                s[cube::TOP] = pick(&[DataType::Input]);
                s[cube::BOTTOM] = pick(&[DataType::Output]);
                s
            }
        }
        _ => [pick(&[DataType::InputOutput, DataType::Input, DataType::Output]); 6],
    };
    // The machines always pushed their output tanks out; they never pushed items.
    let eject = matches!(t, Transmission::Fluid | Transmission::Chemical) && types.iter().any(|s| s.data.can_output());
    Some(Config { sides, eject })
}

// ---- Upstream's default layouts (`AttachedSideConfig`, `LightConfigInfo`) ----------------------------

/// What `AttachedSideConfig.LightConfigInfo` calls its layouts, by relative side (`cube`'s order).
/// Upstream's data types are kept as they are (`Input1`, `Energy`...); `adapt` maps them to what
/// `layout` supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Light {
    Machine,
    Extra,
    InputOnly,
    OutNoEject,
    OutEject,
    OutEjectLeft,
    FrontOutNoEject,
    FrontOutEject,
    RightOutput,
    TwoOutput,
    TwoOutputItem,
    TwoInputAndOut,
    TwoInputItem,
}

/// A `LightConfigInfo`, `no_top` for `LightConfigInfo.without(.., TOP)`.
#[derive(Clone, Copy, Debug)]
struct Spec(Light, bool);

const fn spec(l: Light) -> Spec {
    Spec(l, false)
}

/// The sides and eject flag of `s` (`LightConfigInfo.create` and the constants built by hand).
fn light(s: Spec) -> ([DataType; 6], bool) {
    use DataType::*;
    let mut d = [Input; 6];
    let eject = match s.0 {
        Light::Machine => {
            d[cube::RIGHT] = Output;
            d[cube::BACK] = Energy;
            false
        }
        Light::Extra => {
            d[cube::RIGHT] = Output;
            d[cube::BOTTOM] = Extra;
            d[cube::BACK] = Energy;
            false
        }
        Light::InputOnly => false,
        Light::OutNoEject | Light::OutEject => {
            d[cube::RIGHT] = Output;
            s.0 == Light::OutEject
        }
        Light::OutEjectLeft => {
            d[cube::LEFT] = Output;
            true
        }
        Light::FrontOutNoEject | Light::FrontOutEject => {
            d[cube::FRONT] = Output;
            s.0 == Light::FrontOutEject
        }
        Light::RightOutput => {
            d = [None; 6];
            d[cube::RIGHT] = Output;
            true
        }
        Light::TwoOutput => {
            d = [None; 6];
            d[cube::LEFT] = Output1;
            d[cube::RIGHT] = Output2;
            true
        }
        Light::TwoOutputItem => {
            d = [None; 6];
            d[cube::FRONT] = Input;
            d[cube::LEFT] = Output1;
            d[cube::RIGHT] = Output2;
            d[cube::BACK] = Energy;
            false
        }
        Light::TwoInputAndOut | Light::TwoInputItem => {
            d = [None; 6];
            d[cube::LEFT] = Input1;
            d[cube::RIGHT] = Input2;
            d[cube::FRONT] = Output;
            d[cube::BACK] = if s.0 == Light::TwoInputItem { Energy } else { None };
            s.0 == Light::TwoInputAndOut
        }
    };
    if s.1 {
        d[cube::TOP] = None;
    }
    (d, eject)
}

/// The upstream layout `AttachedSideConfig` gives block `block` for `t`: the item layouts (`item`),
/// the fluid, chemical and energy ones. `AttachedSideConfig.ELECTRIC_MACHINE` and the others are
/// read from `MekanismBlocks` (block to config) and `AttachedSideConfig` (config to layouts).
fn upstream(block: &str, t: Transmission) -> Option<Spec> {
    use Light::*;
    use Transmission::*;
    let no_top = |l| Spec(l, true);
    let name = block.strip_prefix("mekanism:")?;
    Some(match (name, t) {
        // ELECTRIC_MACHINE
        ("enrichment_chamber" | "crusher" | "energized_smelter" | "precision_sawmill", Item) => spec(Machine),
        // EXTRA_MACHINE
        ("combiner" | "formulaic_assemblicator", Item) => spec(Extra),
        // ADVANCED_MACHINE
        ("osmium_compressor" | "metallurgic_infuser", Item) => spec(Extra),
        ("osmium_compressor" | "metallurgic_infuser", Chemical) => spec(OutNoEject),
        // ADVANCED_MACHINE_INPUT_ONLY, PAINTING
        ("purification_chamber" | "chemical_injection_chamber" | "antiprotonic_nucleosynthesizer" | "painting_machine", Item) => spec(Extra),
        ("purification_chamber" | "chemical_injection_chamber" | "antiprotonic_nucleosynthesizer" | "painting_machine", Chemical) => spec(InputOnly),
        // CRYSTALLIZER
        ("chemical_crystallizer", Item) => spec(Machine),
        ("chemical_crystallizer", Chemical) => spec(InputOnly),
        // DISSOLUTION
        ("chemical_dissolution_chamber", Item) => spec(Extra),
        ("chemical_dissolution_chamber", Chemical) => spec(OutEject),
        // CHEMICAL_INFUSING, PIGMENT_MIXER
        ("chemical_infuser" | "pigment_mixer", Item) => spec(TwoInputItem),
        ("chemical_infuser" | "pigment_mixer", Chemical) => spec(TwoInputAndOut),
        // CHEMICAL_OUT_MACHINE
        ("chemical_oxidizer" | "pigment_extractor", Item) => spec(Machine),
        ("chemical_oxidizer" | "pigment_extractor", Chemical) => spec(RightOutput),
        // WASHER
        ("chemical_washer", Item) => spec(Machine),
        ("chemical_washer", Chemical) => spec(OutEject),
        ("chemical_washer", Fluid) => spec(InputOnly),
        // SEPARATOR
        ("electrolytic_separator", Item) => spec(TwoOutputItem),
        ("electrolytic_separator", Chemical) => spec(TwoOutput),
        ("electrolytic_separator", Fluid) => spec(InputOnly),
        // CENTRIFUGE
        ("isotopic_centrifuge", Item) => no_top(Machine),
        ("isotopic_centrifuge", Chemical) => no_top(FrontOutEject),
        // SNA
        ("solar_neutron_activator", Item) => no_top(OutNoEject),
        ("solar_neutron_activator", Chemical) => no_top(FrontOutEject),
        // LIQUIFIER
        ("nutritional_liquifier", Item) => spec(Machine),
        ("nutritional_liquifier", Fluid) => spec(RightOutput),
        // REACTION
        ("pressurized_reaction_chamber", Item) => spec(Machine),
        ("pressurized_reaction_chamber", Fluid) => spec(InputOnly),
        ("pressurized_reaction_chamber", Chemical) => spec(OutEject),
        // ROTARY
        ("rotary_condensentrator", Item) => spec(Machine),
        ("rotary_condensentrator", Chemical) => spec(OutEjectLeft),
        ("rotary_condensentrator", Fluid) => spec(OutEject),
        // Energy: INPUT_ONLY everywhere (no top on the centrifuge and the mixer, none on the SNA).
        ("isotopic_centrifuge" | "pigment_mixer", Energy) => no_top(InputOnly),
        ("solar_neutron_activator", Energy) => return None,
        (_, Energy) => spec(InputOnly),
        _ => return None,
    })
}

/// A data type of upstream's layout as machine `m` supports it for `t`: its own when supported, the
/// `_1`/`_2` ones as the plain input or output (this port has one data type for both), the energy
/// slot and the extra slot of a machine without one as none or the plain input, else none.
fn adapt(m: &Machine, t: Transmission, d: DataType) -> DataType {
    adapt_with(&|x| supports(m, t, x), d)
}

/// `adapt` for any block: `supported` says which data types it has.
fn adapt_with(supported: &dyn Fn(DataType) -> bool, d: DataType) -> DataType {
    let first_supported = |list: &[DataType]| list.iter().copied().find(|&x| supported(x)).unwrap_or(DataType::None);
    match d {
        DataType::None => DataType::None,
        DataType::Input1 | DataType::Input2 => first_supported(&[d, DataType::Input]),
        DataType::Output1 | DataType::Output2 => first_supported(&[d, DataType::Output]),
        DataType::Extra => first_supported(&[DataType::Extra, DataType::Input]),
        DataType::Energy => first_supported(&[DataType::Energy]),
        _ => first_supported(&[d]),
    }
}

/// The config a newly placed machine `m` starts with for `t` (`AttachedSideConfig` of its block
/// item), adapted to this port's data types; `legacy` for what upstream lists no layout for, none
/// where `m` has no config of `t`.
pub fn default_config(m: &Machine, t: Transmission) -> Option<Config> {
    layout(m, t).first()?;
    let Some(s) = upstream(m.block, t) else { return legacy(m, t) };
    let (sides, eject) = light(s);
    let sides = sides.map(|d| adapt(m, t, d));
    let eject = eject && sides.iter().any(|d| d.can_output());
    Some(Config { sides, eject })
}

// ---- Factories (Wave 9) --------------------------------------------------------------------------------

/// What a factory's data types reach for `t` (items and energy; a factory's chemical tank has no
/// side config here). Upstream: `TileEntityFactory` sets up `setupItemIOExtraConfig` (or
/// `setupItemIOConfig`) over its input, output and extra slots and an input-only energy config.
pub fn factory_layout(f: &Factory, t: Transmission) -> Vec<Slots> {
    let s = f.slots();
    match t {
        Transmission::Item => {
            let outputs: Vec<usize> = s.outputs.iter().chain(&s.secondary).copied().collect();
            let both = [s.inputs.clone(), outputs.clone()].concat();
            let mut out = vec![
                Slots { data: DataType::Input, of: s.inputs.clone() },
                Slots { data: DataType::Output, of: outputs },
                Slots { data: DataType::InputOutput, of: both },
            ];
            if let Some(shared) = s.shared {
                out.push(Slots { data: DataType::Extra, of: vec![shared] });
            }
            out
        }
        Transmission::Energy => vec![Slots { data: DataType::Input, of: Vec::new() }],
        _ => Vec::new(),
    }
}

pub fn factory_slots_of(f: &Factory, t: Transmission, d: DataType) -> Option<Slots> {
    factory_layout(f, t).into_iter().find(|s| s.data == d)
}

pub fn factory_supports(f: &Factory, t: Transmission, d: DataType) -> bool {
    d == DataType::None || factory_slots_of(f, t, d).is_some()
}

/// `cycle` for a factory.
pub fn factory_cycle(f: &Factory, t: Transmission, d: DataType, forward: bool) -> DataType {
    let n = DATA_TYPES.len();
    let at = d as usize;
    (1..=n)
        .map(|step| if forward { (at + step) % n } else { (at + n - step) % n })
        .map(|i| DATA_TYPES[i])
        .find(|&next| factory_supports(f, t, next))
        .unwrap_or(DataType::None)
}

/// A factory before side configuration: its hoppers' faces (`factories::container`): the top fills the
/// inputs, the bottom gives the outputs, the four others the shared slot (the inputs without one).
pub fn factory_legacy(f: &Factory, t: Transmission) -> Option<Config> {
    let types = factory_layout(f, t);
    if types.is_empty() {
        return None;
    }
    let has = |d: DataType| types.iter().any(|s| s.data == d);
    let sides = match t {
        Transmission::Item => {
            let horizontal = if has(DataType::Extra) { DataType::Extra } else { DataType::Input };
            let mut s = [horizontal; 6];
            s[cube::TOP] = DataType::Input;
            s[cube::BOTTOM] = DataType::Output;
            s
        }
        _ => [DataType::Input; 6],
    };
    Some(Config { sides, eject: false })
}

/// A machine's (or factory's) saved config as factory `f` takes it over in a Tier Installer upgrade:
/// each side keeps its data type where `f` supports it, else the nearest it does (`adapt_with`).
pub fn factory_adapt(f: &Factory, t: Transmission, c: Config) -> Config {
    Config { sides: c.sides.map(|d| adapt_with(&|x| factory_supports(f, t, x), d)), eject: false }
}

/// What a newly placed factory starts with: its base machine's upstream layout (a factory item
/// carries its base machine's `AttachedSideConfig`) adapted to the factory's data types.
pub fn factory_default(f: &Factory, t: Transmission) -> Option<Config> {
    factory_legacy(f, t)?;
    let Some(s) = upstream(f.base().block, t) else { return factory_legacy(f, t) };
    let (sides, _) = light(s);
    let sides = sides.map(|d| adapt_with(&|x| factory_supports(f, t, x), d));
    Some(Config { sides, eject: false })
}

/// Menu data the machine's screen draws its side config from: two entries per transmission (16-bit
/// on the wire): sides 0-2 in four bits each, then sides 3-5, the eject flag (bit 12) and whether
/// the machine has this config (bit 13).
pub const DATA_LEN: usize = 8 + STRICT_LEN;

/// Strict input (`TileComponentEjector.strictInput`, `inputColors`): with it on, a Logistical
/// Transporter may only insert a stack whose colour is the colour set for the side it enters by;
/// a side without a colour takes any (`TransporterUtils.canInsert`, `InventoryNetwork`).
/// Saved as NBT `mekanism_strict_input`: one byte for the flag, then six (by relative side, `cube`'s
/// order): 0 none, else colour index + 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Strict {
    pub strict: bool,
    pub colors: [Option<u8>; 6],
}

/// Menu entries of `Strict`: the flag, then the colours of sides 0-2 and 3-5 in five bits each.
pub const STRICT_LEN: usize = 3;

impl Strict {
    /// `TransporterUtils.canInsert`'s check for a stack of `color` entering through relative side `rel`.
    pub fn accepts(&self, rel: usize, color: Option<u8>) -> bool {
        !self.strict || self.colors.get(rel).copied().flatten().is_none_or(|want| Some(want) == color)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        std::iter::once(self.strict as u8).chain(self.colors.iter().map(|c| c.map_or(0, |c| c + 1))).collect()
    }

    /// None unless the seven bytes are there; a byte that is no colour reads as none.
    pub fn from_bytes(b: &[u8]) -> Option<Strict> {
        let [flag, colors @ ..] = b else { return None };
        (colors.len() >= 6).then(|| Strict {
            strict: *flag != 0,
            colors: std::array::from_fn(|i| colors[i].checked_sub(1).filter(|c| (*c as usize) < super::sorter::COLORS.len())),
        })
    }

    pub fn pack(&self) -> [i32; STRICT_LEN] {
        let five = |from: usize| (0..3).fold(0, |acc, i| acc | (self.colors[from + i].map_or(0, |c| i32::from(c) + 1) << (5 * i)));
        [self.strict as i32, five(0), five(3)]
    }

    pub fn unpack(d: [i32; STRICT_LEN]) -> Strict {
        let color = |i: usize| {
            u8::try_from(((d[1 + i / 3] >> (5 * (i % 3))) & 0x1F) - 1).ok().filter(|c| (*c as usize) < super::sorter::COLORS.len())
        };
        Strict { strict: d[0] & 1 != 0, colors: std::array::from_fn(color) }
    }

    /// A click on side `rel` (0-5: next colour, `back`: previous; none between the last and the
    /// first, `TransporterUtils.increment`/`decrement`) or the strict toggle (6).
    pub fn click(&mut self, rel: usize, back: bool) {
        if rel == 6 {
            self.strict = !self.strict;
        } else if rel < 6 {
            let c = self.colors[rel];
            self.colors[rel] = if back { super::sorter::previous_color(c) } else { super::sorter::next_color(c) };
        }
    }
}

pub fn pack(config: Option<Config>) -> [i32; 2] {
    let Some(c) = config else { return [0, 0] };
    let nibbles = |from: usize| (0..3).fold(0, |acc, i| acc | ((c.sides[from + i] as i32) << (4 * i)));
    [nibbles(0), nibbles(3) | (c.eject as i32) << 12 | 1 << 13]
}

pub fn unpack(data: [i32; 2]) -> Option<Config> {
    if data[1] & 1 << 13 == 0 {
        return None;
    }
    let side = |i: usize| DataType::from_byte(((data[i / 3] >> (4 * (i % 3))) & 0xF) as u8);
    Some(Config { sides: std::array::from_fn(side), eject: data[1] & 1 << 12 != 0 })
}

/// The Configurator's mode (`ItemConfigurator.ConfiguratorMode`, upstream ordinals), saved on the
/// item as `minecraft:custom_data.mekanism_mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfiguratorMode {
    Configurate(Transmission),
    Empty,
    Rotate,
    Wrench,
}

/// Modes as the Configurator cycles them; `CONFIGURATE_HEAT` (ordinal 4) is skipped (no heat config).
pub const MODES: [ConfiguratorMode; 7] = [
    ConfiguratorMode::Configurate(Transmission::Item),
    ConfiguratorMode::Configurate(Transmission::Fluid),
    ConfiguratorMode::Configurate(Transmission::Chemical),
    ConfiguratorMode::Configurate(Transmission::Energy),
    ConfiguratorMode::Empty,
    ConfiguratorMode::Rotate,
    ConfiguratorMode::Wrench,
];

impl ConfiguratorMode {
    /// A Configurator without a saved mode rotates, as every Configurator did before its modes were
    /// ported (upstream's new item starts in `CONFIGURATE_ITEMS`).
    pub const DEFAULT: ConfiguratorMode = ConfiguratorMode::Rotate;

    pub fn ordinal(self) -> u8 {
        match self {
            ConfiguratorMode::Configurate(t) => t as u8,
            ConfiguratorMode::Empty => 5,
            ConfiguratorMode::Rotate => 6,
            ConfiguratorMode::Wrench => 7,
        }
    }

    pub fn from_ordinal(b: Option<u8>) -> ConfiguratorMode {
        b.and_then(|b| MODES.iter().copied().find(|m| m.ordinal() == b)).unwrap_or(Self::DEFAULT)
    }

    pub fn next(self) -> ConfiguratorMode {
        let at = MODES.iter().position(|&m| m == self).unwrap_or(0);
        MODES[(at + 1) % MODES.len()]
    }

    /// `MekanismLang.CONFIGURATOR_*`.
    pub fn name(self) -> String {
        match self {
            ConfiguratorMode::Configurate(t) => format!("Configurate ({})", t.name()),
            ConfiguratorMode::Empty => "Empty".to_owned(),
            ConfiguratorMode::Rotate => "Rotate".to_owned(),
            ConfiguratorMode::Wrench => "Wrench".to_owned(),
        }
    }
}

/// The cube's energy side mode as a data type, and back (its config supports none, input, output).
pub fn from_cube(mode: cube::Mode) -> DataType {
    match mode {
        cube::Mode::None => DataType::None,
        cube::Mode::Input => DataType::Input,
        cube::Mode::Output => DataType::Output,
    }
}

// ---- The side config screen (drawn over a machine's screen) -------------------------------------

/// The tab that switches a machine's screen to its side config and back.
pub const TAB: [f32; 4] = [152.0, 3.0, 20.0, 10.0];
/// The first transmission row; each row is `ROW_STEP` lower.
const ROW_Y: f32 = 18.0;
const ROW_STEP: f32 = 13.0;
/// The six side buttons of a row (in `cube`'s relative order) and its eject toggle.
const SIDE_X: f32 = 40.0;
const SIDE_STEP: f32 = 18.0;
const BUTTON: [f32; 2] = [17.0, 11.0];
const EJECT_X: f32 = 150.0;
/// The panel the rows are drawn on.
pub const PANEL: [f32; 4] = [6.0, 15.0, 166.0, 70.0];

/// Menu buttons: `BUTTON_BASE + 16 * transmission + 2 * side + back`; the eject toggle is side 6.
pub const BUTTON_BASE: i32 = 200;

/// The rect of side `rel` (0-5) or the eject toggle (6) in row `row`.
pub fn button_rect(row: usize, rel: usize) -> [f32; 4] {
    let y = ROW_Y + ROW_STEP * row as f32;
    let x = if rel == 6 { EJECT_X } else { SIDE_X + SIDE_STEP * rel as f32 };
    [x, y, BUTTON[0], BUTTON[1]]
}

/// The label's place in row `row`.
pub fn row_label(row: usize) -> [f32; 2] {
    [9.0, ROW_Y + ROW_STEP * row as f32 + 2.0]
}

/// What a click at `at` (screen coordinates) on the rows of `rows` (the transmissions the machine
/// has, in drawing order) hits: (transmission, side or 6 for eject).
pub fn hit(rows: &[Transmission], at: [f32; 2]) -> Option<(Transmission, usize)> {
    rows.iter().enumerate().find_map(|(row, &t)| {
        (0..7).find(|&rel| inside(button_rect(row, rel), at)).map(|rel| (t, rel))
    })
}

pub fn inside([x, y, w, h]: [f32; 4], [px, py]: [f32; 2]) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

/// The menu button for a click on side `rel` (6: eject) of `t`.
pub fn button_id(t: Transmission, rel: usize, back: bool) -> i32 {
    BUTTON_BASE + 16 * t as i32 + 2 * rel as i32 + back as i32
}

/// The strict input row's buttons come after the transmissions' (`16 * 4`): side 0-5 and the
/// strict toggle (6), like a transmission row.
pub const STRICT_BASE: i32 = BUTTON_BASE + 64;

pub fn strict_button_id(rel: usize, back: bool) -> i32 {
    STRICT_BASE + 2 * rel as i32 + back as i32
}

/// A strict input menu button id back: (side or 6, back).
pub fn strict_button_action(id: i32) -> Option<(usize, bool)> {
    let n = id.checked_sub(STRICT_BASE).filter(|n| (0..16).contains(n))?;
    let rel = (n / 2) as usize;
    (rel <= 6).then_some((rel, n % 2 == 1))
}

/// The side a click at `at` hits in the strict input row drawn as row `row`.
pub fn strict_hit(row: usize, at: [f32; 2]) -> Option<usize> {
    (0..7).find(|&rel| inside(button_rect(row, rel), at))
}

/// A menu button id back: (transmission, side or 6, back).
pub fn button_action(id: i32) -> Option<(Transmission, usize, bool)> {
    let n = id.checked_sub(BUTTON_BASE).filter(|n| (0..64).contains(n))?;
    let t = *TRANSMISSIONS.get((n / 16) as usize)?;
    let rel = ((n % 16) / 2) as usize;
    (rel <= 6).then_some((t, rel, n % 2 == 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::{self, MACHINES};

    fn by_block(id: &str) -> &'static Machine {
        MACHINES.iter().find(|m| m.block == id).unwrap()
    }

    #[test]
    fn bytes_round_trip_and_old_data_reads_as_none() {
        let c = Config { sides: [DataType::Output, DataType::Input, DataType::Extra, DataType::None, DataType::InputOutput, DataType::Energy], eject: true };
        assert_eq!(Config::from_bytes(&c.to_bytes()), Some(c));
        assert_eq!(Config::from_bytes(&[1, 2, 3]), None);
        // No eject byte: off. Unknown ordinals: none.
        assert_eq!(Config::from_bytes(&[4, 4, 4, 4, 4, 99]).unwrap(), Config { sides: [DataType::Output, DataType::Output, DataType::Output, DataType::Output, DataType::Output, DataType::None], eject: false });
    }

    #[test]
    fn menu_data_round_trips_in_16_bits() {
        for m in &MACHINES {
            for t in TRANSMISSIONS {
                let c = legacy(m, t);
                let packed = pack(c);
                assert!(packed.iter().all(|&v| (0..=0x7FFF).contains(&v)));
                assert_eq!(unpack(packed), c, "{} {t:?}", m.block);
            }
        }
        let all = Config { sides: [DataType::Extra; 6], eject: true };
        assert_eq!(unpack(pack(Some(all))), Some(all));
    }

    #[test]
    fn legacy_items_are_the_old_static_faces() {
        // Enrichment Chamber: top input, bottom output, sides input; nothing ejects items.
        let m = by_block("mekanism:enrichment_chamber");
        let c = legacy(m, Transmission::Item).unwrap();
        assert_eq!(c.sides[cube::TOP], DataType::Input);
        assert_eq!(c.sides[cube::BOTTOM], DataType::Output);
        assert_eq!(c.sides[cube::FRONT], DataType::Input);
        assert!(!c.eject);
        // Osmium Compressor: sides fill the osmium slot (upstream's extra slot).
        let m = by_block("mekanism:osmium_compressor");
        let c = legacy(m, Transmission::Item).unwrap();
        assert_eq!(c.sides[cube::LEFT], DataType::Extra);
        assert_eq!(slots_of(m, Transmission::Item, DataType::Extra).unwrap().of, vec![m.buffer.unwrap().slot]);
        // Each legacy side reaches what the old face reached.
        for m in &MACHINES {
            let Some(c) = legacy(m, Transmission::Item) else { continue };
            let old = [m.outputs(), m.input.into_iter().collect(), second(m).or(m.input).into_iter().collect()];
            // The tank item slots (Wave 8) come on top of what the old faces reached.
            let reach = |rel: usize| {
                slots_of(m, Transmission::Item, c.sides[rel]).map_or(Vec::new(), |s| s.of).into_iter().filter(|&i| i < m.tail_start()).collect::<Vec<_>>()
            };
            assert_eq!(reach(cube::BOTTOM), old[0], "{} bottom", m.block);
            assert_eq!(reach(cube::TOP), old[1], "{} top", m.block);
            assert_eq!(reach(cube::FRONT), old[2], "{} front", m.block);
        }
    }

    /// Tank item slots join the item config: fill slots are inputs, drain slots and buckets' output slots
    /// outputs; only the output slots give through a side.
    #[test]
    fn tank_item_slots_join_the_item_config() {
        let washer = by_block("mekanism:chemical_washer");
        let (inputs, outputs) = (slots_of(washer, Transmission::Item, DataType::Input), slots_of(washer, Transmission::Item, DataType::Output));
        assert_eq!(inputs.unwrap().of, washer.tail_inputs());
        assert_eq!(outputs.unwrap().of, washer.tail_outputs());
        assert_eq!(washer.item_outputs(), vec![washer.tail_start() + 1], "only the empty-bucket slot gives");
        // The Infuser has no item input of its own: fills are its input, the drain its output.
        let infuser = by_block("mekanism:chemical_infuser");
        assert_eq!(slots_of(infuser, Transmission::Item, DataType::Input).unwrap().of.len(), 2);
        assert_eq!(slots_of(infuser, Transmission::Item, DataType::Output).unwrap().of.len(), 1);
        assert!(slots_of(infuser, Transmission::Item, DataType::InputOutput).is_some());
        // ... and before any config exists it reaches nothing, as it never had item faces.
        assert_eq!(legacy(infuser, Transmission::Item).unwrap().sides, [DataType::None; 6]);
        // The Rotary Condensentrator's two input slots and two output slots.
        let rotary = by_block("mekanism:rotary_condensentrator");
        assert_eq!(slots_of(rotary, Transmission::Item, DataType::Input).unwrap().of.len(), 2);
        assert_eq!(rotary.item_outputs().len(), 2);
    }

    #[test]
    fn legacy_tanks_reach_every_tank_and_eject_outputs() {
        for m in &MACHINES {
            let Some(tanks) = m.tanks else {
                assert!(legacy(m, Transmission::Fluid).is_none() && legacy(m, Transmission::Chemical).is_none());
                continue;
            };
            let mut reached: Vec<usize> = [Transmission::Fluid, Transmission::Chemical]
                .into_iter()
                .filter_map(|t| legacy(m, t).and_then(|c| slots_of(m, t, c.sides[cube::FRONT])))
                .flat_map(|s| s.of)
                .collect();
            reached.sort_unstable();
            assert_eq!(reached, (0..tanks.count()).collect::<Vec<_>>(), "{}", m.block);
        }
        let oxidizer = by_block("mekanism:chemical_oxidizer");
        assert_eq!(legacy(oxidizer, Transmission::Chemical), Some(Config { sides: [DataType::Output; 6], eject: true }));
        assert_eq!(legacy(oxidizer, Transmission::Fluid), None);
        let separator = by_block("mekanism:electrolytic_separator");
        assert_eq!(legacy(separator, Transmission::Fluid), Some(Config { sides: [DataType::Input; 6], eject: false }));
        let rotary = by_block("mekanism:rotary_condensentrator");
        assert_eq!(slots_of(rotary, Transmission::Fluid, DataType::InputOutput).unwrap().of, vec![machine::ROTARY_FLUID]);
    }

    #[test]
    fn energy_is_input_only_and_the_activator_has_none() {
        let m = by_block("mekanism:enrichment_chamber");
        assert_eq!(legacy(m, Transmission::Energy), Some(Config { sides: [DataType::Input; 6], eject: false }));
        assert_eq!(cycle(m, Transmission::Energy, DataType::Input, true), DataType::None);
        assert_eq!(cycle(m, Transmission::Energy, DataType::None, true), DataType::Input);
        assert_eq!(legacy(by_block("mekanism:solar_neutron_activator"), Transmission::Energy), None);
    }

    #[test]
    fn cycling_skips_unsupported_types_both_ways() {
        let m = by_block("mekanism:combiner");
        let t = Transmission::Item;
        let forward: Vec<DataType> = std::iter::successors(Some(DataType::None), |&d| Some(cycle(m, t, d, true))).take(6).collect();
        assert_eq!(forward, [DataType::None, DataType::Input, DataType::Output, DataType::InputOutput, DataType::Extra, DataType::None]);
        assert_eq!(cycle(m, t, DataType::None, false), DataType::Extra);
        assert_eq!(cycle(m, t, DataType::Input, false), DataType::None);
    }

    #[test]
    fn configurator_modes_keep_upstream_ordinals() {
        assert_eq!(ConfiguratorMode::from_ordinal(None), ConfiguratorMode::Rotate);
        assert_eq!(ConfiguratorMode::from_ordinal(Some(0)), ConfiguratorMode::Configurate(Transmission::Item));
        assert_eq!(ConfiguratorMode::from_ordinal(Some(3)), ConfiguratorMode::Configurate(Transmission::Energy));
        // Heat (4) is not ported.
        assert_eq!(ConfiguratorMode::from_ordinal(Some(4)), ConfiguratorMode::Rotate);
        assert_eq!(ConfiguratorMode::from_ordinal(Some(7)), ConfiguratorMode::Wrench);
        let all: Vec<_> = std::iter::successors(Some(MODES[0]), |m| Some(m.next())).take(8).collect();
        assert_eq!(all[7], MODES[0]);
        assert_eq!(&all[..7], &MODES);
    }

    #[test]
    fn buttons_round_trip() {
        for t in TRANSMISSIONS {
            for rel in 0..7 {
                for back in [false, true] {
                    assert_eq!(button_action(button_id(t, rel, back)), Some((t, rel, back)));
                }
            }
        }
        assert_eq!(button_action(machine::BUTTON_REDSTONE), None);
        let rows = [Transmission::Item, Transmission::Energy];
        let [x, y, ..] = button_rect(1, 6);
        assert_eq!(hit(&rows, [x + 1.0, y + 1.0]), Some((Transmission::Energy, 6)));
        assert!(button_rect(4, 6)[1] + BUTTON[1] <= PANEL[1] + PANEL[3]);
    }

    #[test]
    fn strict_input_accepts_by_side_colour() {
        let mut s = Strict::default();
        // Off: everything goes in, whatever the colours.
        s.colors[0] = Some(3);
        assert!(s.accepts(0, None) && s.accepts(0, Some(5)));
        s.strict = true;
        assert!(s.accepts(0, Some(3)) && !s.accepts(0, Some(4)) && !s.accepts(0, None));
        // A side without a colour takes anything.
        assert!(s.accepts(1, None) && s.accepts(1, Some(9)));
    }

    #[test]
    fn strict_input_saves_and_packs_in_15_bits() {
        let s = Strict { strict: true, colors: [Some(0), None, Some(17), Some(5), None, Some(1)] };
        assert_eq!(Strict::from_bytes(&s.to_bytes()), Some(s));
        assert_eq!(Strict::unpack(s.pack()), s);
        assert!(s.pack().iter().all(|&v| (0..=0x7FFF).contains(&v)));
        let all = Strict { strict: true, colors: [Some(17); 6] };
        assert_eq!(Strict::unpack(all.pack()), all);
        assert!(all.pack().iter().all(|&v| (0..=0x7FFF).contains(&v)));
        assert_eq!(Strict::from_bytes(&[1, 2]), None);
        // Nonsense colours read as none.
        assert_eq!(Strict::from_bytes(&[0, 99, 0, 0, 0, 0, 0]).unwrap().colors[0], None);
        assert_eq!(Strict::unpack([0, 0, 0]), Strict::default());
    }

    #[test]
    fn strict_input_buttons_cycle_colours_and_toggle() {
        let mut s = Strict::default();
        s.click(2, false);
        assert_eq!(s.colors[2], Some(0));
        s.click(2, true);
        assert_eq!(s.colors[2], None);
        s.click(2, true);
        assert_eq!(s.colors[2], Some(17));
        s.click(6, false);
        assert!(s.strict);
        for rel in 0..7 {
            for back in [false, true] {
                assert_eq!(strict_button_action(strict_button_id(rel, back)), Some((rel, back)));
                assert_eq!(button_action(strict_button_id(rel, back)), None);
            }
        }
        assert_eq!(strict_button_action(button_id(Transmission::Item, 0, false)), None);
        // The row sits under four transmission rows inside the panel.
        assert_eq!(strict_hit(4, [SIDE_X + 1.0, ROW_Y + ROW_STEP * 4.0 + 1.0]), Some(0));
        assert_eq!(strict_hit(4, [EJECT_X + 1.0, ROW_Y + ROW_STEP * 4.0 + 1.0]), Some(6));
        assert_eq!(DATA_LEN, 11);
    }

    #[test]
    fn new_machines_start_with_upstream_layouts() {
        let crusher = by_block("mekanism:crusher");
        // ELECTRIC_MACHINE: every side input, output right; the energy slot (back) is not an item type here.
        let items = default_config(crusher, Transmission::Item).unwrap();
        assert_eq!(items.sides[cube::RIGHT], DataType::Output);
        assert_eq!(items.sides[cube::BACK], DataType::None);
        assert_eq!(items.sides[cube::TOP], DataType::Input);
        assert!(!items.eject);
        let energy = default_config(crusher, Transmission::Energy).unwrap();
        assert_eq!(energy.sides, [DataType::Input; 6]);
        // No fluids on a crusher.
        assert_eq!(default_config(crusher, Transmission::Fluid), None);
    }

    #[test]
    fn upstream_layouts_adapt_to_the_supported_data_types() {
        let sep = by_block("mekanism:electrolytic_separator");
        // TWO_OUTPUT_ITEM: front input, left/right the two outputs (one output type here).
        let items = default_config(sep, Transmission::Item).unwrap();
        assert_eq!(items.sides[cube::FRONT], DataType::Input);
        assert_eq!(items.sides[cube::LEFT], DataType::Output);
        assert_eq!(items.sides[cube::RIGHT], DataType::Output);
        assert_eq!(items.sides[cube::TOP], DataType::None);
        // Chemicals: TWO_OUTPUT ejects through left and right only.
        let chem = default_config(sep, Transmission::Chemical).unwrap();
        assert_eq!((chem.sides[cube::LEFT], chem.sides[cube::RIGHT], chem.sides[cube::FRONT]), (DataType::Output, DataType::Output, DataType::None));
        assert!(chem.eject);
        // The SNA has no top and no energy config.
        let sna = by_block("mekanism:solar_neutron_activator");
        assert_eq!(default_config(sna, Transmission::Item).unwrap().sides[cube::TOP], DataType::None);
        assert_eq!(default_config(sna, Transmission::Energy), None);
    }

    #[test]
    fn every_default_only_uses_supported_data_types() {
        for m in &MACHINES {
            for t in TRANSMISSIONS {
                let Some(c) = default_config(m, t) else { continue };
                assert!(c.sides.iter().all(|&d| supports(m, t, d)), "{} {t:?}: {:?}", m.block, c.sides);
                assert!(!c.eject || c.sides.iter().any(|d| d.can_output()), "{} {t:?} ejects with no output side", m.block);
                assert_eq!(c.sides.len(), 6);
            }
        }
    }

    #[test]
    fn factories_reach_their_slots_by_data_type() {
        use crate::factory::{Factory, TYPES};
        // The Elite Combining Factory: 5 processes, extra slot shared.
        let kind = TYPES.iter().position(|t| t.0 == "combining").unwrap();
        let f = Factory { tier: 2, kind };
        let s = f.slots();
        let input = factory_slots_of(&f, Transmission::Item, DataType::Input).unwrap();
        assert_eq!(input.of, s.inputs);
        assert_eq!(factory_slots_of(&f, Transmission::Item, DataType::Extra).unwrap().of, vec![s.shared.unwrap()]);
        assert_eq!(factory_slots_of(&f, Transmission::Item, DataType::InputOutput).unwrap().of.len(), 2 * f.processes());
        assert_eq!(factory_layout(&f, Transmission::Fluid), Vec::new());
        // Cycling skips what the factory lacks (no second input on an enriching one).
        let enrich = Factory { tier: 0, kind: TYPES.iter().position(|t| t.0 == "enriching").unwrap() };
        assert!(!factory_supports(&enrich, Transmission::Item, DataType::Extra));
        assert_eq!(factory_cycle(&enrich, Transmission::Item, DataType::InputOutput, true), DataType::None);
    }

    #[test]
    fn factory_defaults_follow_the_base_machine_and_legacy_the_hoppers() {
        use crate::factory::{Factory, TYPES};
        let crushing = Factory { tier: 0, kind: TYPES.iter().position(|t| t.0 == "crushing").unwrap() };
        let d = factory_default(&crushing, Transmission::Item).unwrap();
        // ELECTRIC_MACHINE: output right, the rest input, the energy slot (back) not an item type.
        assert_eq!((d.sides[cube::RIGHT], d.sides[cube::TOP], d.sides[cube::BACK]), (DataType::Output, DataType::Input, DataType::None));
        let l = factory_legacy(&crushing, Transmission::Item).unwrap();
        assert_eq!((l.sides[cube::TOP], l.sides[cube::BOTTOM], l.sides[cube::LEFT]), (DataType::Input, DataType::Output, DataType::Input));
        assert_eq!(factory_default(&crushing, Transmission::Energy).unwrap().sides, [DataType::Input; 6]);
        assert_eq!(factory_default(&crushing, Transmission::Chemical), None);
        // Every factory's default only uses types it supports.
        for tier in 0..4 {
            for kind in 0..TYPES.len() {
                let f = Factory { tier, kind };
                for t in TRANSMISSIONS {
                    if let Some(c) = factory_default(&f, t) {
                        assert!(c.sides.iter().all(|&x| factory_supports(&f, t, x)), "{} {t:?}", f.block());
                    }
                }
            }
        }
    }

    #[test]
    fn a_machines_config_carries_over_to_its_factory() {
        use crate::factory::{Factory, TYPES};
        let f = Factory { tier: 1, kind: TYPES.iter().position(|t| t.0 == "enriching").unwrap() };
        // A machine config using the extra type (a factory without a shared slot has none) and eject.
        let c = Config { sides: [DataType::Extra, DataType::Output, DataType::InputOutput, DataType::None, DataType::Energy, DataType::Input], eject: true };
        let t = factory_adapt(&f, Transmission::Item, c);
        assert_eq!(t.sides, [DataType::Input, DataType::Output, DataType::InputOutput, DataType::None, DataType::None, DataType::Input]);
        assert!(!t.eject);
        // A factory with a shared slot keeps the extra type.
        let comb = Factory { tier: 0, kind: TYPES.iter().position(|t| t.0 == "combining").unwrap() };
        assert_eq!(factory_adapt(&comb, Transmission::Item, c).sides[0], DataType::Extra);
    }
}
