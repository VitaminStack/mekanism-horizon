# M09 – Thermal Evaporation Plant (session `m09-thermal-evaporation`)

Branch `claude/m09-thermal-evaporation-1aff2a`, base `main` @ 89cb3ee. One commit per step, prefix `feat(m09):`.

Status: **built, not tested in game, native code not compiled.**

## What was ported

Thermal Evaporation Block, Thermal Evaporation Valve, Thermal Evaporation Controller: formation (rules already in `multiblock.rs`), heat, the two evaporating recipes, valves, screen.

### Files

| File | Content |
|---|---|
| `native/mekanism_native/api/src/evaporation.rs` | Pure logic: `DEF`, capacities, environment step, temperature multiplier, operation timing, recipes, menu data (10 tests) |
| `native/mekanism_native/api/src/evaporations.rs` | Host: controller tick (environment, solars, recipe, menu data), valve exchange, conductor heat, screen |
| `native/mekanism_native/api/src/multiblocks.rs` | `evaporation::DEF` in `DEFS`; the `Type::Evaporation` arms filled; `MIN`/`MAX` now `pub(super)`; `set_formed` also sets the controller's `active` |
| `native/mekanism_native/api/src/process.rs` | `read_fluids`/`write_fluids` made `pub(super)` (the valve has two tanks) |
| `native/mekanism_native/api/src/lib.rs` | Additive only: `mod evaporation; mod evaporations;` (all hooks route through `Kind::Multiblock`) |
| `logic/energy/src/lib.rs` | Additive: `#[path]` module `evaporation` for the tests |
| `scripts/gen_resources.py` | Additive: the three blocks (barrel template, `formed`; the controller also `active`), menus with 15 data slots |
| `content/mekanism/...` | Generated (`gen_resources.py`) and imported (`import_upstream.py`): block JSON, menus, loot, blockstates, models, textures, crafting recipes, en/de names, `structures/evaporation` tags |

## Values and their source (Mekanism 26.3)

| Value | Source |
|---|---|
| Footprint 4 × 4, height **3**..=18, open top (corners ignored, top ring is a face, top inside air), exactly one controller | `EvaporationValidator` (`MIN_CUBOID 4,3,4`, `MAX_CUBOID 4,18,4`), `EvaporationMultiblockData.MAX_HEIGHT` |
| Input capacity `(volume / 4) × 64 000 mB` with the whole bounding box = 256 000 mB per layer (h = 18: 4 608 000 mB) | `setVolume`, `GeneralConfig.evaporationFluidPerTank` (64 B) |
| Output capacity 10 000 mB | `evaporationOutputTankCapacity` |
| Heat capacity 100 per layer | `evaporationHeatCapacity`, `onCreated` |
| Solar bonus 0.2 K per tick per Advanced Solar Generator on a top corner that sees the sun | `evaporationSolarMultiplier`, `getActiveSolars`/`updateSolars`, `EVAPORATION_SOLAR` only on the Advanced Solar Generator |
| Environment: towards the biome temperature by `0.02 × √|T − biome|` per tick, snaps below 0.001 K | `simulateEnvironment`, `evaporationHeatDissipation` |
| Multiplier `(min(T, 3000) − 300) × 0.4 × height / 18` | `tick()`, `evaporationTempMultiplier`, `MAX_MULTIPLIER_TEMP`, `HeatAPI.AMBIENT_TEMP` |
| `m < 1`: one operation every `ceil(1/m)` ticks; otherwise `floor(m)` operations per tick; progress kept while stalled | `createNewCachedRecipe`, `CachedRecipe.process` |
| 10 mB water → 1 mB brine, 10 mB brine → 1 mB liquid lithium | `recipe/evaporating/brine.json`, `lithium.json` |
| Hardness 5 / resistance 9 | `BlockBasicMultiblock` (as the other M09 casings) |
| Plant heat capacitor: inverse conduction 1, no insulation | `VariableHeatCapacitor.create` → `HeatAPI.DEFAULT_INVERSE_CONDUCTION` 1 / `DEFAULT_INVERSE_INSULATION` 0 |

Equilibrium example: 4 solars hold the plant 1 600 K above the biome (0.8 = 0.02 √d) — so a full 18-high plant with four sunlit Advanced Solar Generators runs at about 640 mB/t of output (multiplier ≈ 640).

## Design

- The controller is always the master (`Structure::master` takes the controller first). It keeps input/output as i64 (`mekanism_evap_*` keys), the temperature in Kelvin (heat ÷ capacity: both terms of `simulateEnvironment` scale with the capacity), and the progress.
- Valve: two Horizon tanks. Tank 0 (input side, 32 000 mB) is emptied into the input tank each tick, only for water or brine. Tank 1 (output side, 1 000 mB) is refilled from the output tank, so up to 1 B per valve of product sits in the valves instead of the 10 B output gauge. No auto-eject (as upstream).
- Blocks and valves exchange heat with adjacent Thermodynamic Conductors (both directions, like conductor ↔ Heat Generator). The controller does not (upstream: "it's a screen, mostly").
- All members mirror the controller's menu data, so every shell block opens the screen.

## Gaps

- **Not compiled.** Risk points: `host.weather()`/`day_time()`/`light()`/`biome()` used as in `generators.rs`; `e.data.clone()` on `mod_block_entity`; the `change_mod_block_entity` closure capturing `plant`/`biome`; `match block { dynamic_tank::VALVE => … }` on `&str` constants; `Fluid` struct literal from `machine`.
- Brief said height 4..=18; upstream (and the existing validator rule) is **3**..=18. Upstream followed.
- Biome temperature is read at the controller (upstream averages the 8 corners).
- Heat only from conductors and solars. Resistive Heater / Fuelwood Heater are not ported; Heat Generators reach the plant only through conductors. Conductors themselves do not push into the plant from their tick (`transmitters.rs` matches by id), the plant pulls/pushes from its member ticks instead.
- The conductor exchange applies only the conductor side of the heat model; the conductor's own environment loss still runs in its tick.
- A non-recipe fluid piped into a valve's input tank stays there (Horizon tanks take any fluid).
- The three blocks (like Dynamic Tank and Induction Casing) are not in `mineable/pickaxe`, though `requires_tool` is set: an existing M09 gap (shared tag list in `gen_resources.py`, left for the lead).
- No item slots (buckets), redstone output, environment-loss readout, recipe error flags, experience, computer methods.
- The evaporating recipes are hardcoded in `evaporation::recipe` (`import_upstream.py` does not import `mekanism:evaporating`).
- Contents live only in the controller. Breaking it loses them (no cache hand-over; upstream keeps a multiblock cache).
- `docs/KNOWN_ISSUES.md` and `docs/PARITY.md` not regenerated (shared docs, left for the lead).
- `import_upstream.py` run here also rewrote the Advanced Solar / Wind Generator models and item definitions and re-added `models/block/machine_front_led.json`. Only the latter (parent of the controller's active model) was kept; the generator rewrites were reverted. Lead: check why the importer and the committed generator models differ.

## Checked

| Check | Result |
|---|---|
| `cargo test --manifest-path logic/energy/Cargo.toml` | 276 passed, 0 failed |
| `python scripts/validate_content.py` | OK, 7223 JSON files |
| `python scripts/parity.py --check` | 13069 entries, 0 regressions, 30 newly done |

## In-game checklist

After a manual native + content build:

1. Craft block (4×), valve and controller; names and models in en/de.
2. Build a 4 × 4 × 3 plant: walls of blocks, controller and one valve on a wall face, top layer only the ring (corners free), inside air. Within ~10 s the controller shows `active` (lit front) and the screen shows "Height: 3".
3. Controller in a top corner, a second controller, a 5 × 4 footprint, a block in the top inside: no formation.
4. Pipe water into the valve: the input gauge rises (capacity 768 B at height 3).
5. Without heat: temperature = biome (~300 K), production 0.
6. Four Advanced Solar Generators on the top corners at noon: temperature climbs; production rises; brine appears in the output gauge; a pipe on the valve drains brine.
7. Hot conductor (Heat Generator → Thermodynamic Conductor → plant block): the temperature rises.
8. Switch the input to brine: liquid lithium is produced.
9. Remove a wall block: the structure dissolves; put it back: it forms again with the controller's contents.
10. Unload/reload the chunk: contents and temperature stay.
