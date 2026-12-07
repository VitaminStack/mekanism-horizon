# W3 – Industrial Turbine and Fission Reactor logic (session `w3-turbine-fission-logic`)

Branch `claude/w3-turbine-fission-logic-f334e2`, base `main` @ 82d7108. Wave 3.

## What was ported

The host-independent simulation logic of the Industrial Turbine (M09) and the Fission Reactor (M10): structure postchecks, tick math, capacities, dumping, damage and meltdown. **Logic built and unit-tested, not wired to Horizon; wiring after the pin move** (Horizon `fdc87ae` to GitLab `8a268c6`). No host glue, no hook dispatch, no block registration and no content changes, so nothing here has to be ported twice.

### Files

| File | Content |
|---|---|
| `native/mekanism_native/api/src/turbine.rs` | Classification, `layout` (postcheck), `Layout` derived values, `Turbine` state, `tick`, dump modes (11 tests) |
| `native/mekanism_native/api/src/fission.rs` | Classification, `layout` (postcheck), `Layout` capacities, `Reactor` state, `tick` (burn, coolant, environment, damage), meltdown, logic adapter (14 tests) |
| `logic/energy/src/lib.rs` | Two `#[path]` modules so the tests run with `cargo test --manifest-path logic/energy/Cargo.toml` |

The native `lib.rs` has **no** `mod turbine; mod fission;` yet: nothing there calls them, and the wiring session adds the lines together with the host glue. The files use only `crate::multiblock`, `crate::boiler`, `crate::generator` and `crate::chemicals` constants, which both crates have.

Neither file touches `multiblock.rs`: `Def` needs a `Type` and adding `Type::Turbine`/`Type::Fission` would change the match arms in `multiblocks.rs`. Each file has its own `classify` and `RULES` for `multiblock::validate`, and `layout` runs on the `Structure` it returns.

## Values and their source (upstream Java)

Upstream checkout: `upstream/mekanism-26.3` (commit `5ec01ae`). `G/` = `src/generators/java/mekanism/generators/common/`. Every constant also has its path and line in a comment in the code.

### Industrial Turbine

| Value | Source |
|---|---|
| Bounds 5x3x5 up to 17x18x17 (`MAX_BASE` = `MAX_SIZE` made odd), length and width odd | `G/content/turbine/TurbineValidator.java:36,40,67` |
| Casing = frame, valve = valve, vent = `OTHER` (faces only); inside: Pressure Disperser, rotor, complex, coil, condenser | `TurbineValidator.java:44-63` |
| Structural glass and reactor glass are allowed on faces | `TileEntityStructuralGlass.java:29` (not for reactors), `TileEntityReactorGlass.java:16` |
| Exactly one Rotational Complex in the center column; rotors only in the center column | `TurbineValidator.java:80-100` |
| Too narrow if `(min(l, w) - 3) / 2 < (complexY - minY + 1) / 4` (integer division) | `TurbineValidator.java:107-111` |
| Full disperser plane at the complex height except the center, no other dispersers | `TurbineValidator.java:124-142` |
| Condensers above the complex; vents at or above the complex, at least one | `TurbineValidator.java:145-149,186-198` |
| Contiguous rotors from the complex down to the floor; blades summed (max 2 per rotor), at least 1 | `TurbineValidator.java:152-173`, `G/tile/turbine/TileEntityTurbineRotor.java:88,92` |
| Coils = flood from the block above the complex; any unconnected coil fails | `TurbineValidator.java:179-184` |
| `lowerVolume` = length x width x rotors | `TurbineValidator.java:200` |
| Dispersers = (l - 2)(w - 2) - 1 | `G/content/turbine/TurbineMultiblockData.java:245` |
| Steam capacity = lowerVolume x 64,000 mB | `TurbineMultiblockData.java:249`, `G/config/GeneratorsConfig.java:153` |
| Energy capacity = volume x 100 FE (`docs/ENERGY-UNITS.md`: 26.3 counts FE) | `TurbineMultiblockData.java:260`, `GeneratorsConfig.java:149` |
| Vent tank and water output = condensers x 64,000 mB | `TurbineMultiblockData.java:106,286`, `GeneratorsConfig.java:147` |
| Max flow = min(lowerVolume x dispersers x 1,280, vents x 32,000) | `TurbineMultiblockData.java:206-209`, `GeneratorsConfig.java:143,145` |
| Energy multiplier = 5 / 28 x min(blades, coils x 4) / 100 FE per mB | `TurbineMultiblockData.java:211-215`, `GeneratorsConfig.java:141,155,157`, `TurbineValidator.java:37` |
| Tick: proportion = stored / capacity, rate = min(needed / multiplier, min(stored, maxFlow)) x proportion; energy = (int)(multiplier x rate), flow = (int) rate; water = min(flow, water output) | `TurbineMultiblockData.java:135-172` |
| Full vent tank: nothing commits (no energy, no steam used), but the flow is still reported | `TurbineMultiblockData.java:155-168` |
| Dump: Dumping removes clamp(lastInput x 2, stored / 50, stored); Dumping Excess removes min(stored - 85 % of capacity, that amount) | `TurbineMultiblockData.java:179-181,197-199`, `src/main/java/mekanism/common/util/ChemicalUtils.java:80-103`, `src/main/java/mekanism/common/config/GeneralConfig.java:174` |
| `Mth.EPSILON` 1.0E-5F as the flow threshold | Minecraft `Mth`, used in `TurbineMultiblockData.java:146,153` |

### Fission Reactor

| Value | Source |
|---|---|
| Cuboid 3..=18 per axis (`CuboidStructureValidator` default) | `src/main/java/mekanism/common/lib/multiblock/CuboidStructureValidator.java:25,43` |
| Casing = frame, port = valve, logic adapter = `OTHER` (faces only), reactor glass on faces; inside: fuel assemblies, control rods | `G/content/fission/FissionReactorValidator.java:39-57` |
| Per column (x, z): contiguous fuel assemblies, exactly one control rod right on top | `FissionReactorValidator.java:66-152` |
| Surface area: 6 per fuel assembly, minus 2 per neighboring pair | `FissionReactorValidator.java:79-86` |
| Fuel and waste capacity = fuel assemblies x 8,000 mB | `G/content/fission/FissionReactorMultiblockData.java:176,607`, `GeneratorsConfig.java:172` |
| Cooled coolant = volume x 100,000 mB, heated coolant = volume x 1,000,000 mB | `FissionReactorMultiblockData.java:615-616`, `GeneratorsConfig.java:175,177` |
| Heat capacity = 1,000 x shell blocks; heat starts at capacity x ambient | `FissionReactorMultiblockData.java:182,196`, `GeneratorsConfig.java:164` |
| Max burn rate = fuel assemblies x 1 mB/t; default rate limit 0.1; limit clamped to 0..max | `FissionReactorMultiblockData.java:140,595-597,625-631`, `GeneratorsConfig.java:168,170` |
| Boil efficiency = min(1, surfaceArea / fuelAssemblies / 4) | `FissionReactorMultiblockData.java:584-592`, `GeneratorsConfig.java:166` |
| Burn: toBurn = min(rateLimit, fuel + burnRemaining, maxBurn); heat += toBurn x 1,000,000; waste from `partialWaste` in whole mB; waste that does not fit radiates 0.01 Sv per mB | `FissionReactorMultiblockData.java:496-527`, `GeneratorsConfig.java:162`, `chemical_attribute_radioactivity.json` |
| Coolant: heat = efficiency x (heat - 373.15 x capacity) x conductivity; boiled = clamp((int)(heat / enthalpy), 0, coolant); excess heated coolant is vented | `FissionReactorMultiblockData.java:436-494` |
| Water: conductivity 0.5, enthalpy 10 / 0.2 = 50; sodium: conductivity 1, enthalpy 5 | `FissionReactorMultiblockData.java:79,449-450`, `src/datagen/main/java/mekanism/common/MekanismDataMapsProvider.java:64` |
| Environment: t = (T - ambient) / (10,000 + 10,000 + 10), heat -= t x capacity | `FissionReactorMultiblockData.java:76-77,278-283`, `HeatAPI.AIR_INVERSE_COEFFICIENT` |
| Damage above 1,200 K: += min(T, 1,800) / 12,000 per tick; below: -= (1,200 - T) / 120,000, not below 0; not capped at 100 | `FissionReactorMultiblockData.java:81-83,325-357` |
| Meltdown when damage >= 100 and T >= 1,200 K with chance damage / 100 x 0.001 per tick; force-disable instead if meltdowns are off; lifted when damage < 100 and T < 1,200 K | `FissionReactorMultiblockData.java:336-353`, `GeneratorsConfig.java:183,187` |
| Meltdown: radius 8, explodes with probability heat x 1 / 512,000 on 1 in 10 ticks; afterwards (radiation on) waste x 0.01 x 50 radiation and the waste tank emptied; always damage 75, inactive, heated coolant gone, heat back to ambient | `FissionReactorMultiblockData.java:85,359-398`, `src/main/java/mekanism/common/lib/radiation/Meltdown.java:83`, `GeneratorsConfig.java:185,189,191` |
| Logic adapter: temperature >= 1,200 K, waste >= 90 % of capacity, damage >= 100, fuel empty | `G/tile/fission/TileEntityFissionReactorLogicAdapter.java:108-141`, `GeneratorsConfig.java:179` |
| Hot zone dose = burn rate + waste radioactivity / 3,600 | `FissionReactorMultiblockData.java:529-544` |

## Design

- `layout(structure, block_at, ...)` runs after `multiblock::validate(seed, &RULES, classify)` accepted the cuboid. Face-only blocks (vents, logic adapters, glass) are `Cell::Valve` for the validator; `layout` sorts them by block id. Error strings are short English reasons like the boiler's.
- Host state comes in as parameters: blades per rotor (`blades_at`, from the rotor's block entity), steam put in through valves (`Turbine::insert_steam`, counted for the dump amount), the ambient temperature (`Reactor::new`), the meltdown roll (`tick(.., roll)` with a random number in `[0, 1)`).
- Each `tick` leaves out the emitting to neighbours; upstream does it in a place where it changes nothing the tick reads, so the host emits right after `tick`.
- Upstream config values are constants (no config system in this port).

## What wiring needs later (after the pin move)

1. `mod turbine; mod fission;` in `native/mekanism_native/api/src/lib.rs`, host glue `turbines.rs`/`fissions.rs` on the new mod API, and a `Type` per structure in `multiblock.rs`/`multiblocks.rs` (or a `Def` with these `classify` functions).
2. Block entities and NBT for the master state (`Turbine`, `Reactor`) and the layout values (blades per rotor, assemblies), merge on re-form (`Turbine::clamp_to`; the reactor's tanks need the same).
3. Turbine: blades inserted into rotors (item use, max 2 per rotor, stacked upward like `TileEntityTurbineRotor.addBlade`), valve steam input and energy output, vent water output, dump button, rotor rotation from `Tick::flow_rate`.
4. Fission: port modes (Input, Output Waste, Output Coolant) and their tanks, the activate/scram and burn rate GUI, logic adapter redstone (`adapter_outputs`; Activation turns the reactor on), the meltdown explosion and its delayed `meltdown_happened`, radiation through `radiation.rs` (`Tick::radiation`, hot zone dose), heat exchange with adjacent heat handlers.
5. Content: the blocks exist without function (Wave 1); rotor/blade interaction, loot and menus are missing.

## Gaps

- No heat exchange between the reactor casing and neighbours (upstream `MultiblockData` heat handlers); only the environment loss is ported.
- The fission meltdown handler (`MeltdownData`: delayed explosion over the bounds) and entity radiation are host work.
- Fissile fuel, sodium and steam are not radioactive here (upstream data map has no entry), so a meltdown radiates only the waste.
- `BasicHeatCapacitor` ignores transfers below `HeatAPI.EPSILON`; this file uses `1e-6` like `generator.rs` and `transmitter.rs`.
- No menu data and no computer methods.
- Not in game; nothing to test in game until the wiring session.

## Checked

| Check | Result |
|---|---|
| `cargo test --manifest-path logic/energy/Cargo.toml` | 347 passed (25 new: 11 turbine, 14 fission), no warnings |
| `python scripts/validate_content.py` | OK |
| `python scripts/parity.py --check` | 0 regressions (parity not regenerated: no content changed) |

## In-game checklist (for the wiring session)

- [ ] 5x5x5 turbine with one rotor, two blades, complex, disperser plane, coil and vent forms; an even width fails.
- [ ] Steam in through a valve makes energy; production matches `max_production` at full steam; a condenser fills the vent tank and stalls when it is full.
- [ ] Dump modes remove steam as in the table above.
- [ ] 3x4x3 fission reactor with one fuel assembly and a control rod forms; a column without a rod fails.
- [ ] Active reactor with fuel heats, makes waste, boils water to steam and sodium to superheated sodium.
- [ ] Above 1,200 K damage grows; at 100 % a meltdown can happen; the logic adapter outputs in each mode.
