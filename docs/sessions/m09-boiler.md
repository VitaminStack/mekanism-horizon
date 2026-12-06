# M09 – Thermoelectric Boiler (session `m09-boiler`, wave 2)

Branch `claude/m09-boiler-846c00`, base `main` @ 89cb3ee. Prefix `feat(m09):`.
Status: **built, not tested in game.** The native code was not compiled (no Horizon launcher here).

## What was ported

Boiler Casing, Boiler Valve, Pressure Disperser and Superheating Element as a multiblock on the
wave 1 system (`multiblock.rs`/`multiblocks.rs`). Water and heat become steam. The superheating
capacity and the boil rate follow upstream. Heat comes in through Thermodynamic Conductors.
The Industrial Turbine is not part of this session.

### Files

| File | Content |
|---|---|
| `native/mekanism_native/api/src/boiler.rs` | Pure logic: postcheck (disperser plane, elements, water space, volumes), boiling tick, valve exchange, heat capacity, menu data (13 tests) |
| `native/mekanism_native/api/src/boilers.rs` | Host: master state in NBT, merge/inherit, valve tick (water in, steam out), conductor heat, screen, valve mode button |
| `native/mekanism_native/api/src/multiblock.rs` | Additive: `Type::Boiler`, rules `BOILER` |
| `native/mekanism_native/api/src/multiblocks.rs` | Additive: `boiler::DEF` in `DEFS`, a `Type::Boiler` arm in every dispatch, postcheck in `validate`, layout and element glow on re-validation |
| `native/mekanism_native/api/src/transmitters.rs` | Conductors trade heat with a formed boiler's master and show an arm to boiler casings/valves |
| `native/mekanism_native/api/src/entangloporter.rs` | `read_tanks`/`write_tanks` made `pub(super)` (reused for the valve's two tanks) |
| `native/mekanism_native/api/src/lib.rs` | Additive: `mod boiler; mod boilers;`, `block_entity_accepts_fluid` arm (valve takes water only) |
| `logic/energy/src/lib.rs` | `#[path]` module `boiler` for the tests |
| `scripts/gen_resources.py` | Additive: the four blocks, menus for casing and valve (24 data slots) |
| `scripts/import_upstream.py` | `STATE_RENAMES`: the valve's upstream `mode` blockstate becomes `active` (false input, true output steam) |
| `content/...` | Generated: block JSON, menus, loot, blockstates, models, textures, recipes, lang, `structures/boiler` and `structures/turbine` tags |

## Values and their source (upstream Java, Mekanism 26.3)

| Value | Source |
|---|---|
| Water capacity = water volume × 16 000 mB | `GeneralConfig.boilerWaterPerTank` (`16L * BUCKET_VOLUME`) |
| Steam capacity = steam volume × 160 000 mB | `GeneralConfig.boilerSteamPerTank` |
| Water volume = connected air + shell blocks of the full footprint, floor up to below the disperser plane, without elements | `BoilerValidator.postcheck` (`explore` from `renderLocation.y - 1`) |
| Steam volume = footprint × (top y − disperser y) | `BoilerValidator.postcheck` (`steamHeight`) |
| Exactly one full inner plane of Pressure Dispersers, no others | `BoilerValidator.postcheck` |
| ≥ 1 Superheating Element, all connected and below the plane | `BoilerValidator.postcheck` (`HEATING_ELEMENT_CHECKER`) |
| Air pockets: fail if the air counted from the layer above the floor exceeds the flood (floor included) | `BoilerValidator.postcheck` (kept as upstream, see test `air_pockets_compare_like_upstream`) |
| Boil temperature 373.15 K | `HeatUtils.BASE_BOIL_TEMP` |
| Heat available = (T − 373.15) × heat capacity × 0.7, at most 16 000 000 × elements | `getHeatAvailable`, `boilerWaterConductivity`, `superheatingHeatTransfer` |
| Max boil = floor(0.2 × heat available / 10); boiled = min(max boil, steam room, water) | `BoilerMultiblockData.tick`, `getSteamEnergyEfficiency`, `maxEnergyPerSteam` |
| Heat per mB boiled = 10 / 0.2 = 50 | `BoilerMultiblockData.tick` |
| Boil capacity = 320 000 mB/t per element | `getBoilCapacity` |
| Heat capacity = 50 × shell blocks; inverse insulation 100 000, inverse conduction 1 | `CASING_HEAT_CAPACITY`, `onCreated`, `CASING_INVERSE_*` |
| Environment loss once per tick: (T − ambient) / (10 000 + 100 000 + 1) | `simulateEnvironment`, `HeatAPI.AIR_INVERSE_COEFFICIENT` |
| Capacity change keeps heat + (new − old) × ambient | `BasicHeatCapacitor.updateHeatAndCapacity` |
| Elements glow at T ≥ 373.14 K | `hotMap` in `BoilerMultiblockData.tick` |
| Hardness 5/9 (casing, valve), 3.5/16 (disperser, element) | `BlockBasicMultiblock`, `BlockTile` |
| Valve buffer 256 000 mB per tank | Own adaptation: Ultimate Pressurized Tube rate |

Example (test `smallest_boiler`): 3×4×3, element at y 1, dispersers at y 2 → water 17 × 16 B = 272 B,
steam 9 × 160 B = 1 440 B, 34 shell blocks → heat capacity 1 700.

## Design

- Structure as in wave 1: polling, the master is the lowest corner casing. Postcheck in `multiblocks::validate`
  calls `boilers::layout` (reads the interior block ids).
- Master NBT: `mekanism_mb_water`, `_steam` (i64), `_heat`, `_heat_capacity`, `_ambient` (double),
  `_water_volume`, `_steam_volume`, `_elements`, `_boil`, `_max_boil`. Missing heat means ambient temperature.
- `form` puts the layout into the merged cache; `master_tick` writes it again on every re-validation (20 ticks)
  and sets `active` on the elements.
- Master tick: environment loss, then boiling, then menu data.
- Valve: Horizon tank 0 water (input only, accepts `minecraft:water` only), tank 1 steam (output only).
  Each tick the water goes into the master. In output mode the valve refills its steam tank from the master
  and pushes it with `fluid_insert` into the six neighbours. In input mode leftover steam goes back to the master.
  Mode toggle: button in the valve screen (upstream: sneak right-click), block state `active` shows it.
- Heat: a conductor next to a formed boiler's casing or valve conducts with the master's heat
  (both ways, calorimetry from `transmitter::Cell`, boiler inverse conduction 1).
- Caches: dissolving keeps the state in the master; `merge` adds water, steam, heat and heat capacity;
  `validated` then sets the new heat capacity.

## Gaps

- **Heated coolant not ported**: no superheated sodium input, no cooled coolant output, no `OUTPUT_COOLANT`
  valve mode, no coolant tanks (256 B per volume). Nothing in this port produces superheated sodium yet.
- Steam output is capped by the valve buffer (256 000 mB/t per valve); upstream emits the whole tank.
- No heat input from adjacent Heat Generators or Resistive Heaters directly; only Thermodynamic Conductors.
  Upstream casings also give heat to any adjacent heat handler.
- Element glow only updates on re-validation (every 20 ticks) and stays on after the boiler dissolves while hot.
- No redstone/comparator output, no computer methods, no 3D water/steam rendering, no environment loss shown.
- Screen: text only (water, steam, temperature, superheaters, boil rate, max boil, boil capacity). The valve's
  mode button replaces the "Inventory" label.
- Ambient temperature is the master's biome only; upstream averages it over the structure
  (`calculateAverageAmbientTemperature`).
- Merging caches adds heat and heat capacity; this approximates `ContainerType.HEAT.mergeCapacitors`, which was
  not read.
- `docs/parity.json` not regenerated (`parity.py --check`: 0 regressions, 38 newly done).

## Not compile-verified

Host calls copied from `dynamic_tanks.rs`, `inductions.rs` and `transmitters.rs`, but not built:
- `boilers.rs`: `host.block`, `host.biome`, `host.block_property`/`set_block_property`, `host.mod_block_entity`,
  `host.change_mod_block_entity`, `host.fluid_insert`, `host.screen_title`, `host.text`, `host.fill`;
  `Tag::Double`/`Tag::Byte`; `ModFluidTanks` with two tanks (`inputs: [0]`, `outputs: [1]`).
- `multiblocks.rs`: borrows in `master_tick` (`boilers::revalidated(host, &mut event.entity.nbt, &s)` inside the
  match on `validate`, then `&mut **event.entity` for nbt/data).
- `transmitters.rs`: `boilers::conduct` closure that captures `cell` mutably inside the direction loop.
- `lib.rs`: `event.tank as u32` in `block_entity_accepts_fluid`.
- Horizon behaviour: whether `inputs`/`outputs` of `ModFluidTanks` keep pipes from filling tank 1;
  `set_block_property("active")` on Superheating Elements (no block entity) and from the valve's button hook;
  `state_properties` on the `minecraft:iron_block` template (element) and two boolean properties on the valve.

## Checked

| Check | Result |
|---|---|
| `cargo test --manifest-path logic/energy/Cargo.toml` | 279 passed, 0 failed (13 new in `boiler`) |
| `python scripts/validate_content.py` | OK, 7226 JSON files |
| `python scripts/parity.py --check` | 13069 entries, 0 regressions, 38 newly done |

## In-game test list

Only after a native build. Build: 5×5 footprint, 6 high (y 0..5), casings everywhere on the shell, a valve in a
side wall below the disperser layer, dispersers filling the 3×3 inside at y 3, one or more Superheating Elements at
y 1..2 touching each other, the rest air.
1. The structure forms within about 10 s; the screen shows Water 0 / 1 184 B (3 layers × 25 − 1 element = 74 × 16 B),
   Steam 0 / 8 000 B (25 × 2 layers × 160 B), Temp ≈ 300 K, Heaters 1, Boil Capacity 320.00 k mB/t.
2. Remove one disperser: dissolves ("missing pressure disperser"). Add a disperser above the plane: does not form.
3. No element, or two elements apart: does not form.
4. Pipe water into the valve: Water rises. Lava or another fluid is refused.
5. Heat source: Heat Generator burning lava → Thermodynamic Conductor → boiler casing. Temperature rises; above
   373 K the boil rate shows, water drops, steam rises; the elements glow within 20 ticks. Expect it to be slow
   (also upstream): one generator gives the boiler roughly 15–25 heat per tick, the 5×5×6 boiler needs
   73 K × 5 700 ≈ 416 000 heat to reach 373 K (about 15–25 minutes), and then boils well under 1 mB/t (50 heat per
   mB). For a quicker check use the smallest boiler (3×4×3: 124 000 heat, about 5 minutes per generator) and
   several generators on several conductors/casing faces.
6. Valve button to "Output Steam": the valve's texture changes; a Pressurized Tube next to it takes steam.
7. Steam full: boiling stops (boil rate 0), temperature keeps rising.
8. Break a casing: dissolves; place it again: water, steam and temperature are back.
9. Break the master (lowest corner) by hand: contents go to a neighbour casing and come back on re-forming.
10. Unload/load the chunk: the boiler stays formed, contents kept.

## Merge notes (parallel session `w2-evaporation`)

Trivial conflicts expected in `multiblock.rs` (`Type` enum), `multiblocks.rs` (the `DEFS` line, match arms next to
`Type::Evaporation`), `scripts/gen_resources.py` (M09 block) and the generated `registry.json`/lang files. All boiler
changes are additive; keep both sides.
