# Session w8-missing-native: native work behind `missing` parity entries

Branch `claude/w8-missing-native` (from `origin/ccr-68279614-srx1tu`). Upstream: Mekanism 26.3 `ae01d09a275377d697e466d54f9119dc809df32e` (checkout outside the repo). Horizon SDK for the local checks: `11cd4438f756aa5ed1fb90802dfde0cf7a9e38be`, cloned to `/tmp/horizon`, symlinked as `native/mekanism_native/.horizon/sdk/api` (not committed), `Cargo.lock` copied from it (ignored).

## Result

Parity: done 12,510 -> 12,515 (+5), missing 370 -> 365, blocked 189, 0 regressions. The five: `mekanism:bin_extract`, `bin_insert`, `clear_configuration`, `energy_conversion/redstone`, `energy_conversion/redstone_block`.

## What was built

| What | Where | Upstream source |
|---|---|---|
| Crafting serializers `mekanism:bin_extract`, `bin_insert`, `clear_configuration` (`Registrar::register_crafting_recipe_serializer`, `CraftingRecipeKind`); host-free rules with 7 tests | `src/special_recipes.rs` (rules), `src/crafting_recipes.rs` (grid glue), `lib.rs` (registration), `bins.rs` (`read`/`write`/`storable`/`plain_stack` made `pub(crate)`, stack-size cache `known_max_stack`) | `common/recipe/bin/BinExtractRecipe`, `BinInsertRecipe`, `ClearConfigurationRecipe` |
| Recipe files for them, shipped as upstream's `{"type": ...}`; `import_upstream.py` passes `SPECIAL_CRAFTING` through | `content/mekanism/data/mekanism/recipe/{bin_extract,bin_insert,clear_configuration}.json` | datagen recipes |
| Energy conversion: an item with a `mekanism:energy_conversion` recipe in a machine's energy slot (`process.rs` machines) is used up for its FE when all of it fits; the slot accepts such items. 1 test (`convert_energy`) | `recipe.rs` (`EnergyConversion`, `Recipes::energy_conversions`), `process.rs` (`charge_from_slot`, `energy_slot_accepts`), `lib.rs` (`menu_slot_rules`: one arm), `content/mekanism/data/mekanism/recipe/energy_conversion/{redstone,redstone_block}.json` (10,000 / 90,000 FE; Mekanism 26.3 energy is FE, `docs/ENERGY-UNITS.md`) | `EnergyInventorySlot.fillContainerOrConvert`, datagen `recipe/energy_conversion` |

Rules (as upstream): extract needs one bin (one item) alone in the grid and gives `min(contents, max stack)` of its item, the bin stays in its cell with the rest; insert needs one bin plus items of one type, inserts one per filled cell as far as it fits, the cells that did not fit keep their item; clear configuration needs one stack with a clearable key and gives one with those keys removed. The clearable keys are the port's `custom_data` keys for the components in `mekanism:data_component_type/config/clearable` (list `CLEARABLE` in `special_recipes.rs`).

## Gaps (stay `missing`, with notes in `parity.json`)

- **Bin insert follow-up** (`BinInsertRecipe.onCrafting`: moves the excess of a stacked input into the bin): Horizon's `item_crafted` only hears, it cannot change the grid. The insert itself (one per cell) works. The creative bin is not an insert target (`Contents::insert` takes nothing from the offer).
- **Bin extract amount** uses the stack size the bins last looked up (`known_max_stack`, 64 for an item no bin has seen), because crafting callbacks get no host. For an item with a smaller stack size that no bin saw yet the engine may refuse the result.
- **Energy conversion** only in the energy slot of the `process.rs` machines. Not wired in the Energy Cube, factories, generators and other special machines' energy slots.
- **`chemical_conversion/sulfur_to_sulfuric_acid`**: the Dissolution Chamber's acid is a Horizon fluid tank; filling it from items needs a new conversion role in `itemslots.rs`/`machine.rs`, the files the Wave 8 machine workers edit. Not done to avoid conflicts.
- **`minecraft:damage_type/*` tags and `entity_type/impact_projectiles`**: they only list `mekanism:flamethrower`, `sps` and `disassembling` (and the flame entity). The port defines only `mekanism:laser` and `mekanism:radiation` (`data/mekanism/damage_type`), whose upstream tags are none of these. Defining those three types and dealing them is gameplay work (flamethrower uses `minecraft:on_fire`), not done.
- Clear-configuration reads and removes keys both at the top level of `custom_data` and inside Wave 7's `mekanism_kept` compound (redstone and rotary mode of a machine item); energy, upgrades and contents are kept as upstream. `mekanism_config_*`, `mekanism_sides` and the Sorter/Miner/Oredictionificator keys are listed for later carry-over: today's items do not hold them (KNOWN_ISSUES).
- Energy slot rule: `energy_slot_accepts` runs on the client too, which gets no data-pack recipes; it uses `try_lock` and allows the item when the conversion table is empty or busy, so the server decides and nothing bounces.
- Clear-configuration keys: only keys the port stores in item `custom_data` that map to upstream's components; Robit contents and QIO frequency stay.

## Checks run

`cargo check` and `cargo test --lib` in `native/mekanism_native` against the SDK at `11cd4438f7` (Linux, `CARGO_TARGET_DIR=/tmp/native-check`): compiles, 514 tests pass (includes the 8 new). `cargo test` in `logic/energy`: 514 pass. `validate_content.py` OK, `gen_native_ids.py` (no id change), `parity.py --check` 0 regressions, parity regenerated at `ae01d09`. Not run: the packaged build (`Build-Native.ps1`), `cargo horizon-mod check`, the game.

## In-game checklist

- Crafting table: a Basic Bin with items alone -> a stack of that item appears; taking it leaves the bin with the rest (locked bin keeps its type when empty).
- Bin + 1..8 of the same plain item -> the bin with those items inserted; with a nearly full bin the surplus cells keep their item. Mixed items or two bins: no result.
- A configured machine item (side config, redstone mode, Configurator mode) alone in the grid -> one unconfigured copy.
- A Crusher's energy slot takes redstone dust (+10,000 FE) and redstone blocks (+90,000 FE) only while there is room; the Metallurgic Infuser still takes redstone as input.
