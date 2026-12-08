# Session w4-vanilla-recipes: vanilla recipe types on Horizon 8a268c6

TODO M05 (Energized Smelter, Formulaic Assemblicator) and M11 (Crafting Formula). Base: branch
`claude/w3-pin-move-1f5c62` (Horizon `8a268c6` mod API). State: **built, compiles at `8a268c6`
(`cargo check`, 0 errors), not tested in game.**

Upstream: Mekanism 26.3 checkout at parity pin `ae01d09` (`upstream/mekanism-26.3`). Horizon: `upstream/horizon` at
`8a268c6`.

## 1. Energized Smelter and Smelting Factories read `minecraft:smelting`

- `recipe.rs` `Recipes::processing`: for `machine::SMELTING` (`mekanism:smelting`) the table holds the
  `mekanism:smelting` recipes (parsed from their file, as before), then every `minecraft:smelting` recipe from the
  game's typed parse (`Recipe::furnace`: `ingredients[0]` -> `results[0]`, count 1). Upstream:
  `MekanismRecipeType.getRecipesUncached` (`src/main/java/mekanism/common/recipe/MekanismRecipeType.java:340-356`)
  adds every `RecipeType.SMELTING` recipe to `mekanism:smelting`, skipping one with an empty input.
- Upstream ships **no** recipe of type `mekanism:smelting` (checked: `src/datagen/generated` has none; the only hit
  is the `group` of the smelter's crafting recipe). So the copies were a pure workaround and are removed:
  `scripts/gen_smelting.py`, the 32 files under `content/mekanism/data/mekanism/recipe/smelting/`, the `.gitignore`
  line for the vanilla copies, the step in `AGENTS-WINDOWS.md` and `docs/INGAME_CHECKLIST_WAVE3.md` 0.1.
- The type itself stays readable, so a data pack's `mekanism:smelting` recipes still work, as upstream.

### `Table::refresh` cache key

The old key was the slice's address and length. At `8a268c6`, `recipes_of_type` converts the game's table into a
new `Arc<[Recipe]>` on every call (`horizon-gameplay/src/api_values.rs`, `TryIntoApi for RecipeSnapshot`), but each
recipe's `json` is the game's own `Arc<Value>`, cloned. The table now keeps the last lists (so those `json` stay
alive and no address can be reused) and compares them recipe by recipe with `Arc::ptr_eq`; `/reload` parses the
files again, gives new `json` and the table is parsed again. If Horizon ever rebuilt `json` per call, the table would
be parsed every call: correct, only slower.

Gap: the conversion of the whole table per call is still paid on every machine tick (as before for mod types). Not
measured. Noted in `docs/HORIZON_REQUESTS.md` (request 1, observation only).

## 2. Formulaic Assemblicator (M05)

Files: `assemblicator.rs` (Horizon-free: slots, data, buttons, stock map, tooltips; tests in `logic/energy`),
`assemblicators.rs` (host side), dispatched as `special::Block::Assemblicator`. `lib.rs`: two `mod` lines, the menu
part and one screen-tooltip arm. `items.rs`: the formula's tooltip and sneaking use.

Upstream: `common/tile/machine/TileEntityFormulaicAssemblicator.java`, `common/content/assemblicator/RecipeFormula.java`,
`client/gui/machine/GuiFormulaicAssemblicator.java`.

| Value | Here | Upstream |
|---|---|---|
| Ticks per craft | 40 | `BASE_TICKS_REQUIRED = 2 * TICKS_PER_SECOND` |
| Energy use | 5 FE/t while counting | `UsageConfig.formulaicAssemblicator` = 5 |
| Buffer | 20 FE | no storage config: `AttributeEnergy.STORAGE_MULTIPLIER` (4) x usage |
| Slots | 0 formula, 1-18 stock, 19-27 grid, 28-33 output, 34 energy | `getInitialInventory`, same positions |
| Screen | 176 x 230, inventory at y 148 | `DEFAULT_IMAGE_HEIGHT + 64` |
| Buttons | encode (7,45), stock control (26,75), fill/empty (44,75), craft single (71,75), craft all (89,75), auto (107,75) | `GuiFormulaicAssemblicator.addGuiElements` |

Behaviour (port of `onUpdateServer`, `checkFormula`, `recalculateRecipe`, `doSingleCraft`, `moveItemsToGrid`,
`tryMoveToGrid`, `moveItemsToInput`, `organizeStock`, `buildStockControlMap`, `nextMode`, `encodeFormula`):

- **Matching.** The grid (count 1 per cell) goes to `LevelRef::recipe_for("minecraft:crafting", Crafting 3x3)`; the
  answer gives the recipe id, the output and the per-slot remainders (`getRemainingItems`: a cake leaves 3 buckets,
  `native_recipes.rs` test `recipe_for_matches_the_grid_and_returns_what_each_slot_keeps`). With a formula the grid
  counts only when it makes the formula's recipe (same id).
- **Craft** is all or nothing: the output and every remainder must fit the output slots, then one item leaves each
  occupied grid slot.
- **Formula check.** Only `Ok(None)` (no recipe, or a stored item the game no longer knows) marks the formula item
  invalid. A host error leaves the item as it is and tries again next tick.
- **Auto mode:** moves items from stock into the grid, counts 40 ticks at 5 FE/t, crafts, refills. No formula turns
  auto mode off.
- **Stock control:** two stock slots per formula cell, by kind in grid order (`stock_map`); organizing as upstream
  (managed slots first, then the free ones; nothing changes if it would not fit).
- **Unsaved state** (matched recipe, "may try to move", "needs organizing") is kept in memory per dimension and
  position (`MEMORY`), rebuilt as after loading when lost. The match is recomputed when the grid or formula changes;
  a failed lookup is not remembered. A change of the stock slots (hopper, player) re-arms moving and organizing, as
  upstream's `inputSlotChanged` listener.
- **Hoppers** fill the stock slots (all sides but the bottom) and take from the outputs (bottom). Energy from every
  side: Horizon's buffer, and `energy.rs` `acceptor` so cubes and Universal Cables push into it.
- **Players**: the formula slot takes only Crafting Formulas, the energy slot only energy items (menu part).

## 3. Crafting Formula (M11)

Upstream: `common/item/ItemCraftingFormula.java`, `common/component/FormulaComponent.java`.

- Stored in `minecraft:custom_data`: `mekanism_formula`, a list of 9 item NBT compounds (`ItemStack::to_nbt`, count
  1, components kept; empty compound for an empty cell) and `mekanism_formula_invalid` (byte 1) once invalid.
  Upstream's data component `mekanism:formula` (`items`, `invalid`) has no Horizon equivalent for a native mod.
- Encoding: the Assemblicator's encode button, on a blank formula, when the grid makes a recipe.
- Sneaking use clears it (queued through `inventory_tick`, the existing held-item edit path). A cleared formula has
  no leftover data, so it stacks with a new one.
- Tooltip: "Encoded"/"Invalid" and the ingredients with counts (upstream puts the state in the name; Horizon has no
  name hook here, so it is the first tooltip line).
- Item model: upstream selects on its own property `mekanism:crafting_formula`, unknown to Horizon. The native mod
  also writes `minecraft:custom_model_data` strings `encoded`/`invalid`, and `items/crafting_formula.json` selects on
  those (`scripts/import_upstream.py` writes it).

## 4. Gaps

- Assemblicator: no upgrades (speed, energy, muffling), no redstone control or pulse mode, no side config or
  auto-eject, no ghost items of the formula in the grid, grid slots are not locked in auto mode (a misplaced item is
  moved back to stock), buttons are letters on coloured squares.
- After `/reload` a cached grid match stays until the grid or formula changes (upstream flushes on reload).
- Hopper input (`can_place_item` has no host) checks the formula's stored item ids and the stock map only: an item
  that fits the recipe through a tag (other planks) is refused at the hopper; players and the tick accept it.
- Partial insert of a grid stack back into stock (upstream inserts what fits) is all or nothing here.
- Assemblicators placed before this build had no block entity; if one shows no screen, break and place it again.
- Smelter: per-tick table conversion cost (section 1).

## 5. Gates

- `cargo check` at `8a268c6` (local type check from `docs/sessions/w3-pin-move.md`): 0 errors, no new warnings.
- `python scripts/validate_content.py`: OK.
- `cargo test --manifest-path logic/energy/Cargo.toml`: 350 passed (3 new in `assemblicator`).
- `python scripts/parity.py --check`: 0 regressions (parity files not regenerated in this branch).

## 6. In-game checklist

1. Energized Smelter: raw iron, iron ore, sand, a log (charcoal) and a modded furnace recipe (Mekanism Tools ingot if
   installed) smelt. Osmium dust still gives an ingot. A Smelting Factory does the same per process.
2. `/reload` with a data pack that removes `minecraft:iron_ingot_from_smelting_raw_iron`: the smelter stops taking
   raw iron.
3. Assemblicator, manual: put planks in the grid; the mark turns green; "1" crafts sticks into the output, "*" crafts
   until the grid is empty. A cake recipe leaves 3 buckets in the outputs.
4. Encode: blank Crafting Formula in the formula slot, a valid grid, press "E": the formula shows the encoded model
   and tooltip. Sneak-use it in the air: it is blank again and stacks with a new one.
5. Auto mode: encoded formula, ingredients in stock, energy (tablet in the energy slot or a cube next to it), press
   "a": it fills the grid and crafts every 2 seconds, 5 FE/t. Without energy it waits.
6. Stock control "s": stock is organised two slots per formula cell; a hopper on top fills only matching slots.
7. Fill/empty: without a formula "V" empties the grid into stock; with one "F" fills it.
8. Invalid: encode a formula from a data-pack recipe, remove the recipe, `/reload`, put the formula back: it turns
   invalid (red model, "Invalid").
9. Save, quit and reload during auto mode: progress, mode and stock control stay.
10. Auto mode until stock runs dry, then refill stock by hopper: crafting resumes without pressing a button.
11. Power by an Energy Cube or a Universal Cable beside it (not only the energy slot).
12. Performance: with several machines running, watch the tick time. If Horizon rebuilt each recipe's `json` per
    `recipes_of_type` call, every machine table would be parsed again each tick (section 1).
