//! Mekanism's three special crafting recipes (Wave 8): `mekanism:bin_extract`,
//! `mekanism:bin_insert` and `mekanism:clear_configuration`, registered as crafting serializers
//! (`Registrar::register_crafting_recipe_serializer`). The rules are Horizon-free in
//! `special_recipes.rs`; this file turns the grid into its cells and the plan back into stacks.
//! Values: see there. Not ported: the excess-moving follow-up of the bin insert.

use mod_api::{CraftingGrid, CraftingRecipeCodec, CraftingRecipeKind, ItemStack, Tag};

use crate::bins;
use crate::compat;
use crate::persist;
use crate::special_recipes::{self as rules, Cell};

/// The three kinds share one decode: the recipe file is only `{"type": ...}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    BinExtract,
    BinInsert,
    ClearConfiguration,
}

pub const KINDS: [(&str, Kind); 3] = [
    ("mekanism:bin_extract", Kind::BinExtract),
    ("mekanism:bin_insert", Kind::BinInsert),
    ("mekanism:clear_configuration", Kind::ClearConfiguration),
];

fn cell_of(stack: &ItemStack) -> Option<Cell> {
    let id = compat::item_id_hostless(stack)?;
    let bin = crate::bin::tier_of(id).map(|t| {
        let c = compat::custom_data(stack).map_or_else(Default::default, |d| bins::read(&d, t));
        (t, c)
    });
    Some(Cell { id: id.to_owned(), count: stack.count(), plain: bins::storable(stack), bin })
}

fn cells(grid: &CraftingGrid) -> Vec<Option<Cell>> {
    grid.cells.iter().map(|c| c.as_ref().and_then(cell_of)).collect()
}

/// A filled cell we cannot read (an unknown item key) makes the whole grid not ours.
fn readable(grid: &CraftingGrid) -> bool {
    grid.cells.iter().flatten().all(|s| compat::item_id_hostless(s).is_some())
}

/// The bin stack `stack` with `after` as its contents; the other custom data stays.
fn bin_with(stack: &ItemStack, after: &crate::bin::Contents) -> ItemStack {
    let mut out = stack.clone();
    let mut data = compat::custom_data(stack).unwrap_or_default();
    bins::write(&mut data, after);
    compat::set_custom_data(&mut out, data);
    out
}

/// The `custom_data` keys of a stack, those inside Wave 7's `mekanism_kept` compound (a machine item's
/// redstone and rotary mode) included.
fn keys_of(stack: &ItemStack) -> Vec<String> {
    let Some(data) = compat::custom_data(stack) else { return Vec::new() };
    let mut keys: Vec<String> = data.keys().filter_map(|k| k.to_string().ok()).collect();
    if let Some(Tag::Compound(kept)) = data.get(&persist::KEPT.into()) {
        keys.extend(kept.keys().filter_map(|k| k.to_string().ok()));
    }
    keys
}

fn clear_plan(grid: &CraftingGrid) -> Option<(usize, Vec<String>)> {
    let keys: Vec<Option<Vec<String>>> = grid.cells.iter().map(|c| c.as_ref().map(keys_of)).collect();
    let refs: Vec<Option<Vec<&str>>> = keys.iter().map(|k| k.as_ref().map(|v| v.iter().map(String::as_str).collect())).collect();
    let clear = rules::clear_configuration(&refs)?;
    let index = grid.cells.iter().position(Option::is_some)?;
    Some((index, clear.into_iter().map(str::to_owned).collect()))
}

impl CraftingRecipeKind for Kind {
    type Value = u8;

    fn codec(&self) -> Option<CraftingRecipeCodec<u8>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, _json: &str) -> Result<u8, String> {
        Ok(0)
    }

    fn write(&self, _value: &u8) -> Result<String, String> {
        Ok("{}".to_owned())
    }

    fn matches(&self, _value: &u8, grid: CraftingGrid) -> bool {
        if !readable(&grid) {
            return false;
        }
        match self {
            Kind::BinExtract => rules::bin_extract(&cells(&grid), bins::known_max_stack).is_some(),
            Kind::BinInsert => rules::bin_insert(&cells(&grid)).is_some(),
            Kind::ClearConfiguration => clear_plan(&grid).is_some(),
        }
    }

    fn assemble(&self, _value: &u8, grid: CraftingGrid) -> Option<ItemStack> {
        if !readable(&grid) {
            return None;
        }
        match self {
            Kind::BinExtract => {
                let e = rules::bin_extract(&cells(&grid), bins::known_max_stack)?;
                bins::plain_stack(&e.item, e.count)
            }
            Kind::BinInsert => {
                let i = rules::bin_insert(&cells(&grid))?;
                Some(bin_with(grid.cells[i.cell].as_ref()?, &i.after))
            }
            Kind::ClearConfiguration => {
                let (index, clear) = clear_plan(&grid)?;
                let stack = grid.cells[index].as_ref()?;
                let mut data = compat::custom_data(stack)?;
                for k in &clear {
                    data.remove(&k.as_str().into());
                }
                if let Some(Tag::Compound(kept)) = data.get_mut(&persist::KEPT.into()) {
                    for k in &clear {
                        kept.remove(&k.as_str().into());
                    }
                    if kept.is_empty() {
                        data.remove(&persist::KEPT.into());
                    }
                }
                let mut out = stack.clone();
                out.set_count(1).ok()?;
                // `set_custom_data` replaces the whole compound, an empty one removes it.
                compat::set_custom_data(&mut out, data);
                Some(out)
            }
        }
    }

    fn remaining_items(&self, _value: &u8, grid: CraftingGrid) -> Option<Vec<Option<ItemStack>>> {
        if !readable(&grid) {
            return None;
        }
        let mut rest: Vec<Option<ItemStack>> = vec![None; grid.cells.len()];
        match self {
            Kind::BinExtract => {
                let e = rules::bin_extract(&cells(&grid), bins::known_max_stack)?;
                rest[e.cell] = Some(bin_with(grid.cells[e.cell].as_ref()?, &e.after));
            }
            Kind::BinInsert => {
                let i = rules::bin_insert(&cells(&grid))?;
                for index in i.left {
                    rest[index] = bins::plain_stack(&i.item, 1);
                }
            }
            Kind::ClearConfiguration => return None,
        }
        Some(rest)
    }
}
