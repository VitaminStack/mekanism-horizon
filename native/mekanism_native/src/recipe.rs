//! Mekanism's recipe files, shipped by the content mod, parsed once per recipe
//! table: one shape for every processing machine (`Recipe`) and the chemical
//! conversions that fill a machine's chemical buffer (`Conversion`).
//!
//! Shapes read (Mekanism 26.3 serializers):
//! - item to item (`enriching`, `crushing`): `input` {`ingredient`, `count`}, `output`.
//! - item and chemical to item (`metallurgic_infusing`, `compressing`):
//!   `item_input`, `chemical_input` {`ingredient`, `amount`}, `output`, and
//!   `per_tick_usage` (the chemical amount is used every tick, not once).
//! - two items to item (`combining`): `main_input`, `extra_input`, `output`.
//! - item to item and chance item (`sawing`): `input`, `main_output` and/or
//!   `secondary_output` with `secondary_chance`.
//! - item to chemical (`chemical_conversion`): `input`, `output` {`id`, `amount`}.
//! - item to chemical in a tank (`oxidizing`, `pigment_extracting`; `liquification`'s fluid is a
//!   tank id too): the same, read as a `Recipe` whose
//!   `chemical_output` is the tank id (an `output` with an `amount` is a chemical).
//! - two chemicals to chemical (`chemical_infusing`, `pigment_mixing`): `left_input`, `right_input`
//!   {`ingredient`, `amount`}, `output` {`id`, `amount`}, read as an `Infusion`.
//! - fluid to two chemicals (`separating`): `input` {`ingredient`, `amount`},
//!   `output` {`left`, `right`} {`id`, `amount`}, read as a `Separation`. The
//!   importer turns the fluid tag into the fluid's id (`#c:brine` becomes
//!   `mekanism:brine`).
//! - chemical and fluid for each other (`rotary`): `chemical_input`,
//!   `chemical_output`, `fluid_input`, `fluid_output`, read as a `Rotation`.
//! - item and chemical to item (`painting`): `item_input`, `chemical_input` {`ingredient`, `amount`},
//!   `output`; the chemical comes from the machine's input tank and is used once at the end.
//! - item and chemical to chemical (`dissolution`): `item_input`, `chemical_input`
//!   {`ingredient`, `amount`}, `output` {`id`, `amount`}, `per_tick_usage`; a `Recipe`
//!   whose chemical comes from an input tank and goes to the output tank.
//! - fluid and chemical to chemical (`washing`): `fluid_input`, `chemical_input`
//!   {`ingredient`, `amount`}, `output` {`id`, `amount`}, read as a `Washing`.
//! - chemical to item (`crystallizing`): `input` {`ingredient`, `amount`}, `output` {`id`},
//!   read as a `Crystal`.
//! - item, fluid and chemical to item and/or chemical (`reaction`): `item_input` {`ingredient`,
//!   `count`}, `fluid_input` {`ingredient`, `amount`}, `chemical_input` {`ingredient`, `amount`},
//!   `output` {`item` {`id`, `count`}, `chemical` {`id`, `amount`}} (at least one), `duration`
//!   ticks and `energy_required` FE per tick on top of the machine's own, read as a `Reaction`.
//! - chemical to chemical (`centrifuging`, `activating`): `input` {`ingredient`, `amount`},
//!   `output` {`id`, `amount`}, read as a `Transmutation`.
//! - item and chemical to item over a duration (`nucleosynthesizing`): `item_input`, `chemical_input`
//!   {`ingredient`, `amount`}, `output`, `duration` ticks and `per_tick_usage`, read as a `Nucleosynthesis`.
//!
//! - furnace (`minecraft:smelting`, for the Energized Smelter): the game's typed parse, its first
//!   ingredient and result (`Recipe::furnace`), not the file.
//!
//! A recipe that names an unknown item is skipped, as Mekanism skips recipes
//! whose ingredients do not resolve. Chemicals stay ids here: each machine
//! matches them against the types its buffer takes (`machine::Buffer`).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use mod_api::serde_json::Value;
use mod_api::{Host, Ingredient, ItemStack};

use crate::compat::HostExt;

use super::chemicals;
use super::infuser;
use super::machine;

/// A chemical a recipe uses from the machine's buffer.
pub struct ChemicalInput {
    /// Mekanism's id (`mekanism:osmium`).
    pub id: String,
    pub amount: i32,
    /// Used every tick of the operation (`per_tick_usage`) rather than once at its end.
    pub per_tick: bool,
}

/// One operation of a processing machine: `count` of `input` (with `extra`
/// and `chemical`, when set) make `output` and, by chance, `secondary`.
pub struct Recipe {
    pub input: Ingredient,
    pub count: u32,
    pub extra: Option<(Ingredient, u32)>,
    pub chemical: Option<ChemicalInput>,
    /// None for a sawing recipe with just a secondary output, and for one
    /// whose output is a chemical.
    pub output: Option<ItemStack>,
    /// A chemical output as (tank id, mB): put in the machine's output tank.
    pub chemical_output: Option<(String, i32)>,
    /// The output and its chance in (0, 1].
    pub secondary: Option<(ItemStack, f64)>,
}

/// An item ingredient with its count (`{ingredient, count}`), count 1 by default.
fn sized(host: &dyn Host, j: &Value) -> Option<(Ingredient, u32)> {
    let count = j["count"].as_u64().map_or(Some(1), |c| u32::try_from(c).ok().filter(|&c| c > 0))?;
    Some((host.recipe_ingredient_json(&j["ingredient"])?, count))
}

/// An optional field: absent is `Some(None)`, present but unreadable is `None`.
fn optional<T>(v: &Value, read: impl FnOnce(&Value) -> Option<T>) -> Option<Option<T>> {
    if v.is_null() { Some(None) } else { read(v).map(Some) }
}

impl Recipe {
    fn parse(host: &dyn Host, j: &Value) -> Option<Self> {
        let item = ["item_input", "main_input", "input"].iter().map(|k| &j[*k]).find(|v| v.is_object())?;
        let (input, count) = sized(host, item)?;
        let chemical = optional(&j["chemical_input"], |c| {
            Some(ChemicalInput {
                id: c["ingredient"].as_str()?.to_owned(),
                amount: positive(&c["amount"])?,
                per_tick: j["per_tick_usage"].as_bool().unwrap_or(false),
            })
        })?;
        let main = if j["output"].is_null() { &j["main_output"] } else { &j["output"] };
        let chemical_output = if main["amount"].is_number() { Some(chemical_stack(main)?) } else { None };
        let output = if chemical_output.is_some() { None } else { optional(main, |o| host.recipe_result_json(o))? };
        let secondary = optional(&j["secondary_output"], |o| {
            let chance = j["secondary_chance"].as_f64().filter(|c| *c > 0.0 && *c <= 1.0)?;
            Some((host.recipe_result_json(o)?, chance))
        })?;
        if output.is_none() && secondary.is_none() && chemical_output.is_none() {
            return None;
        }
        Some(Recipe {
            input,
            count,
            extra: optional(&j["extra_input"], |e| sized(host, e))?,
            chemical,
            output,
            chemical_output,
            secondary,
        })
    }
}

/// Vanilla's furnace recipe type, which the Energized Smelter runs as well as its own.
pub const FURNACE: &str = "minecraft:smelting";

impl Recipe {
    /// A furnace recipe as one of the smelter's (`WrappedSmelterRecipe`): its one ingredient makes its
    /// result, from the game's own parse. One without an ingredient or a result is skipped, as upstream
    /// skips a furnace recipe whose input is empty.
    fn furnace(r: &mod_api::Recipe) -> Option<Self> {
        let input = r.ingredients.first()?.clone();
        let output = r.results.first()?.clone();
        Some(Recipe { input, count: 1, extra: None, chemical: None, output: Some(output), chemical_output: None, secondary: None })
    }
}

/// A chemical result `{id, amount}` as (tank id, mB).
fn chemical_stack(j: &Value) -> Option<(String, i32)> {
    Some((chemicals::from_recipe(j["id"].as_str()?)?, positive(&j["amount"])?))
}

/// A chemical ingredient `{ingredient, amount}` as (tank id, mB).
fn chemical_ingredient(j: &Value) -> Option<(String, i32)> {
    Some((chemicals::from_recipe(j["ingredient"].as_str()?)?, positive(&j["amount"])?))
}

/// Two chemicals make a third (`chemical_infusing`). The inputs name no side:
/// the machine takes them from its two tanks in either order.
pub struct Infusion {
    pub left: (String, i32),
    pub right: (String, i32),
    pub output: (String, i32),
}

impl Infusion {
    fn parse(_: &dyn Host, j: &Value) -> Option<Self> {
        Some(Infusion {
            left: chemical_ingredient(&j["left_input"])?,
            right: chemical_ingredient(&j["right_input"])?,
            output: chemical_stack(&j["output"])?,
        })
    }

    /// Whether `id` is one of the inputs, and then the other one: what a tank
    /// may hold beside it.
    pub fn partner(&self, id: &str) -> Option<&str> {
        match (self.left.0 == id, self.right.0 == id) {
            (true, _) => Some(&self.right.0),
            (_, true) => Some(&self.left.0),
            _ => None,
        }
    }
}

/// A fluid and a chemical make a chemical (`washing`): the Chemical Washer's
/// dirty slurry and water make clean slurry.
pub struct Washing {
    /// The fluid's tank id and mB.
    pub fluid: (String, i32),
    pub chemical: (String, i32),
    pub output: (String, i32),
}

impl Washing {
    fn parse(_: &dyn Host, j: &Value) -> Option<Self> {
        Some(Washing {
            fluid: fluid_ingredient(&j["fluid_input"])?,
            chemical: chemical_ingredient(&j["chemical_input"])?,
            output: chemical_stack(&j["output"])?,
        })
    }
}

/// A chemical makes an item (`crystallizing`): `chemical` mB of a slurry make `output`.
pub struct Crystal {
    pub chemical: (String, i32),
    pub output: ItemStack,
}

impl Crystal {
    fn parse(host: &dyn Host, j: &Value) -> Option<Self> {
        Some(Crystal { chemical: chemical_ingredient(&j["input"])?, output: host.recipe_result_json(&j["output"])? })
    }
}

/// An item, a fluid and a chemical react into an item and/or a chemical (`reaction`).
pub struct Reaction {
    pub item: Ingredient,
    pub count: u32,
    /// The fluid's tank id and mB.
    pub fluid: (String, i32),
    pub chemical: (String, i32),
    pub item_output: Option<ItemStack>,
    pub chemical_output: Option<(String, i32)>,
    /// Ticks the operation takes.
    pub duration: i32,
    /// FE per tick beyond the machine's base usage.
    pub energy: i32,
}

impl Reaction {
    fn parse(host: &dyn Host, j: &Value) -> Option<Self> {
        let (item, count) = sized(host, &j["item_input"])?;
        let item_output = optional(&j["output"]["item"], |o| host.recipe_result_json(o))?;
        let chemical_output = optional(&j["output"]["chemical"], chemical_stack)?;
        if item_output.is_none() && chemical_output.is_none() {
            return None;
        }
        Some(Reaction {
            item,
            count,
            fluid: fluid_ingredient(&j["fluid_input"])?,
            chemical: chemical_ingredient(&j["chemical_input"])?,
            item_output,
            chemical_output,
            duration: positive(&j["duration"])?,
            energy: j["energy_required"].as_i64().map_or(Some(0), |e| i32::try_from(e).ok().filter(|&e| e >= 0))?,
        })
    }
}

/// A chemical turns into another (`centrifuging`, `activating`).
pub struct Transmutation {
    pub input: (String, i32),
    pub output: (String, i32),
}

impl Transmutation {
    fn parse(_: &dyn Host, j: &Value) -> Option<Self> {
        Some(Transmutation { input: chemical_ingredient(&j["input"])?, output: chemical_stack(&j["output"])? })
    }
}

/// A fluid splits into two chemicals (`separating`).
pub struct Separation {
    /// The fluid's tank id and mB.
    pub input: (String, i32),
    pub left: (String, i32),
    pub right: (String, i32),
    /// `energy_multiplier` (default 1): the machine's usage per operation is multiplied by it
    /// (heavy water to deuterium costs twice water's).
    pub energy_multiplier: i32,
}

impl Separation {
    fn parse(_: &dyn Host, j: &Value) -> Option<Self> {
        Some(Separation {
            input: fluid_ingredient(&j["input"])?,
            left: chemical_stack(&j["output"]["left"])?,
            right: chemical_stack(&j["output"]["right"])?,
            energy_multiplier: if j.get("energy_multiplier").is_some() { positive(&j["energy_multiplier"])? } else { 1 },
        })
    }
}

/// A fluid ingredient `{ingredient, amount}` as (tank id, mB); the importer has
/// resolved a fluid tag to its fluid. A chemical is no fluid.
fn fluid_ingredient(j: &Value) -> Option<(String, i32)> {
    let id = j["ingredient"].as_str().filter(|id| !id.starts_with('#'))?;
    Some((id.to_owned(), positive(&j["amount"])?))
}

/// A chemical and a fluid that turn into each other (`rotary`), with the
/// amounts of each direction.
pub struct Rotation {
    /// The chemical's tank id and the fluid's.
    pub chemical: String,
    pub fluid: String,
    /// Chemical to fluid: `chemical_in` mB of the chemical make `fluid_out` of the fluid.
    pub chemical_in: i32,
    pub fluid_out: i32,
    /// Fluid to chemical.
    pub fluid_in: i32,
    pub chemical_out: i32,
}

impl Rotation {
    fn parse(_: &dyn Host, j: &Value) -> Option<Self> {
        let (chemical, chemical_in) = chemical_ingredient(&j["chemical_input"])?;
        let (fluid, fluid_out) = chemical_stack_raw(&j["fluid_output"])?;
        let fluid_in = positive(&j["fluid_input"]["amount"])?;
        let (out, chemical_out) = chemical_stack(&j["chemical_output"])?;
        (out == chemical).then_some(Rotation { chemical, fluid, chemical_in, fluid_out, fluid_in, chemical_out })
    }
}

/// A result `{id, amount}` with the id as it is (a fluid's tank id).
fn chemical_stack_raw(j: &Value) -> Option<(String, i32)> {
    Some((j["id"].as_str()?.to_owned(), positive(&j["amount"])?))
}

/// One item of `input` gives `amount` of chemical `chemical`.
pub struct Conversion {
    pub input: Ingredient,
    pub chemical: String,
    pub amount: i32,
}

impl Conversion {
    fn parse(host: &dyn Host, j: &Value) -> Option<Self> {
        Some(Conversion {
            input: host.recipe_ingredient_json(&j["input"]["ingredient"])?,
            chemical: j["output"]["id"].as_str()?.to_owned(),
            amount: positive(&j["output"]["amount"])?,
        })
    }
}

/// `mekanism:energy_conversion` (`EnergyInventorySlot.fillOrConvert`): `count` of `input` make `output` FE
/// in a machine's energy slot (Mekanism 26.3 energy is FE, `docs/ENERGY-UNITS.md`).
pub struct EnergyConversion {
    pub input: Ingredient,
    pub count: u32,
    pub output: i32,
}

impl EnergyConversion {
    fn parse(host: &dyn Host, j: &Value) -> Option<Self> {
        let (input, count) = sized(host, &j["input"])?;
        Some(EnergyConversion { input, count, output: positive(&j["output"])? })
    }
}

/// A positive amount that fits i32.
fn positive(v: &Value) -> Option<i32> {
    v.as_i64().and_then(|a| i32::try_from(a).ok()).filter(|&a| a > 0)
}

/// An item and a chemical make an item over the recipe's own duration (`nucleosynthesizing`).
pub struct Nucleosynthesis {
    pub item: Ingredient,
    pub count: u32,
    /// The chemical's tank id and mB: used once at the end, or every tick when `per_tick`.
    pub chemical: (String, i32),
    pub per_tick: bool,
    pub output: ItemStack,
    pub duration: i32,
}

impl Nucleosynthesis {
    fn parse(host: &dyn Host, j: &Value) -> Option<Self> {
        let (item, count) = sized(host, &j["item_input"])?;
        Some(Nucleosynthesis {
            item,
            count,
            chemical: chemical_ingredient(&j["chemical_input"])?,
            per_tick: j["per_tick_usage"].as_bool().unwrap_or(false),
            output: host.recipe_result_json(&j["output"])?,
            duration: positive(&j["duration"])?,
        })
    }
}

/// The server's data generation: bumped by `data_loaded` each time the server has built its data
/// tables (world open, `/reload`). Starts at 1 so a new table (generation 0) always reads once.
static GENERATION: AtomicU64 = AtomicU64::new(1);

/// The `tags_updated` hook with `TagsUpdateCause::ServerDataLoad`: the recipes in force may have
/// changed, so every table reads them again on its next use.
pub fn data_loaded() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// The parsed recipes of one or more types, kept for one data generation (`GENERATION`).
///
/// `recipes_of_type` converts the game's table into a new `Arc<[Recipe]>` on every call, so it is
/// asked only once per generation, not on every machine tick. On a new generation the lists are
/// compared with the last ones recipe by recipe (`Arc::ptr_eq` on each recipe's `json`, the game's
/// own `Arc`, kept alive here so no freed address can come back): unchanged recipes are not parsed
/// again. A table whose types are all empty (asked outside a world) is asked again on the next use.
struct Table<T> {
    generation: u64,
    sources: Vec<Arc<[mod_api::Recipe]>>,
    recipes: Vec<T>,
}

impl<T> Default for Table<T> {
    fn default() -> Self {
        Table { generation: 0, sources: Vec::new(), recipes: Vec::new() }
    }
}

/// Whether two lists of recipes are the same parse of the same files.
fn same(a: &[mod_api::Recipe], b: &[mod_api::Recipe]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| Arc::ptr_eq(&x.json, &y.json))
}

impl<T> Table<T> {
    /// The recipes of `kinds`, in that order, parsed by `parse`.
    fn refresh(&mut self, host: &dyn Host, kinds: &[&str], parse: impl Fn(&dyn Host, &mod_api::Recipe) -> Option<T>) -> &[T] {
        let generation = GENERATION.load(Ordering::Relaxed);
        if generation == self.generation {
            return &self.recipes;
        }
        let all: Vec<Arc<[mod_api::Recipe]>> = kinds.iter().map(|k| host.recipes_of_type(k)).collect();
        let unchanged = all.len() == self.sources.len() && all.iter().zip(&self.sources).all(|(a, b)| same(a, b));
        if !unchanged {
            self.recipes = all.iter().flat_map(|list| list.iter()).filter_map(|r| parse(host, r)).collect();
            self.sources = all;
        }
        if self.sources.iter().any(|list| !list.is_empty()) {
            self.generation = generation;
        }
        &self.recipes
    }

    /// The recipes of one type whose file is read by `parse`.
    fn refresh_json(&mut self, host: &dyn Host, kind: &str, parse: fn(&dyn Host, &Value) -> Option<T>) -> &[T] {
        self.refresh(host, &[kind], |h, r| parse(h, &r.json))
    }
}

#[derive(Default)]
pub struct Recipes {
    processing: HashMap<&'static str, Table<Recipe>>,
    conversion: Table<Conversion>,
    /// By recipe type: the Chemical Infuser and the Pigment Mixer share the shape.
    infusion: HashMap<&'static str, Table<Infusion>>,
    separation: Table<Separation>,
    rotation: Table<Rotation>,
    washing: Table<Washing>,
    crystal: Table<Crystal>,
    reaction: Table<Reaction>,
    /// One table per recipe type: the Centrifuge and the Activator each read their own.
    transmutation: HashMap<&'static str, Table<Transmutation>>,
    nucleosynthesis: Table<Nucleosynthesis>,
    energy_conversion: Table<EnergyConversion>,
}

impl Recipes {
    /// The recipes of a processing machine's type. The Energized Smelter's (`machine::SMELTING`) are
    /// `MekanismRecipeType.getRecipesUncached`'s: the `mekanism:smelting` recipes, then every furnace
    /// recipe (`minecraft:smelting`) of the game, its mods and data packs.
    pub fn processing(&mut self, host: &dyn Host, kind: &'static str) -> &[Recipe] {
        let table = self.processing.entry(kind).or_default();
        if kind == machine::SMELTING {
            table.refresh(host, &[kind, FURNACE], |h, r| if r.kind == FURNACE { Recipe::furnace(r) } else { Recipe::parse(h, &r.json) })
        } else {
            table.refresh_json(host, kind, Recipe::parse)
        }
    }

    /// The Chemical Infuser's and Pigment Mixer's recipes (`kind` is the recipe type).
    pub fn infusing(&mut self, host: &dyn Host, kind: &'static str) -> &[Infusion] {
        self.infusion.entry(kind).or_default().refresh_json(host, kind, Infusion::parse)
    }

    /// The Electrolytic Separator's recipes.
    pub fn separating(&mut self, host: &dyn Host, kind: &'static str) -> &[Separation] {
        self.separation.refresh_json(host, kind, Separation::parse)
    }

    /// The Rotary Condensentrator's recipes.
    pub fn rotating(&mut self, host: &dyn Host, kind: &'static str) -> &[Rotation] {
        self.rotation.refresh_json(host, kind, Rotation::parse)
    }

    /// The Chemical Washer's recipes.
    pub fn washing(&mut self, host: &dyn Host, kind: &'static str) -> &[Washing] {
        self.washing.refresh_json(host, kind, Washing::parse)
    }

    /// The Chemical Crystallizer's recipes.
    pub fn crystallizing(&mut self, host: &dyn Host, kind: &'static str) -> &[Crystal] {
        self.crystal.refresh_json(host, kind, Crystal::parse)
    }

    /// The Pressurized Reaction Chamber's recipes.
    pub fn reacting(&mut self, host: &dyn Host, kind: &'static str) -> &[Reaction] {
        self.reaction.refresh_json(host, kind, Reaction::parse)
    }

    /// The Isotopic Centrifuge's or the Solar Neutron Activator's recipes (`kind` is their type).
    pub fn transmuting(&mut self, host: &dyn Host, kind: &'static str) -> &[Transmutation] {
        self.transmutation.entry(kind).or_default().refresh_json(host, kind, Transmutation::parse)
    }

    /// The Antiprotonic Nucleosynthesizer's recipes.
    pub fn nucleosynthesizing(&mut self, host: &dyn Host, kind: &'static str) -> &[Nucleosynthesis] {
        self.nucleosynthesis.refresh_json(host, kind, Nucleosynthesis::parse)
    }

    /// The chemical conversions (item to chemical) into any buffer.
    pub fn conversion(&mut self, host: &dyn Host) -> &[Conversion] {
        self.conversion.refresh_json(host, infuser::CONVERSION, Conversion::parse)
    }

    /// The item to energy conversions of the machines' energy slots.
    pub fn energy_conversions(&mut self, host: &dyn Host) -> &[EnergyConversion] {
        self.energy_conversion.refresh_json(host, "mekanism:energy_conversion", EnergyConversion::parse)
    }
}
