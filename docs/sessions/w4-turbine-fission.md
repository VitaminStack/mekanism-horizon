# Wave 4: Industrial Turbine and Fission Reactor wired to Horizon (M09, M10, M12)

Branch `claude/w4-turbine-fission-a975a9`. Built and type-checked against Horizon `8a268c6`. **Not tested in game.**

The host-free logic from Wave 3 (`turbine.rs`, `fission.rs`, `docs/sessions/w3-turbine-fission-logic.md`) is now connected to the multiblock framework (`multiblocks.rs`, `docs/sessions/m09-multiblocks.md`). It has host glue, blocks with menus and screens. The nuclear fuel chain is complete up to Fissile Fuel.

## Files

| File | What |
|---|---|
| `native/mekanism_native/src/multiblock.rs` | `Type::Turbine`, `Type::Fission` |
| `native/mekanism_native/src/turbine.rs` | `DEF`, blade add/remove rules (`TileEntityTurbineRotor`), screen data (32 ints), dump button |
| `native/mekanism_native/src/turbines.rs` | new: master NBT, valve/vent ticks, blades on rotors, screen, dump button |
| `native/mekanism_native/src/fission.rs` | `DEF`, `Logic`/`PortMode` cycling, `Reactor::clamp_to`, screen data (41 ints), buttons |
| `native/mekanism_native/src/fissions.rs` | new: master NBT, meltdown, radiation, port/logic adapter ticks, screen, buttons |
| `native/mekanism_native/src/radiations.rs` | `radiate` (radiation into the world at a position), `irradiate_players_in` (dose to players in a box) |
| `native/mekanism_native/src/multiblocks.rs` | Turbine/Fission arms: classify, postcheck, merge, link, inherit, member/master tick, screens, buttons, buffers; logic adapter reset on unform |
| `native/mekanism_native/src/lib.rs` | `mod turbine/turbines/fission/fissions`; `accepts_fluid` for multiblocks; rotor right click; logic adapter in `block_signal`; `multiblocks::screen(def)` |
| `scripts/gen_resources.py` | Turbine Casing and Fission Reactor Casing as shell blocks (barrel template, `formed`, menu); Turbine Rotor `blades` state + loot; Yellow Cake Uranium item |
| `scripts/import_generator_extras.py` | Turbine Valve/Vent, Fission Reactor Port/Logic Adapter as shell blocks (`formed`, menu); logic adapter `active` |
| content (generated) | block JSONs, menus, rotor loot, yellow cake item/model/texture, recipes `processing/uranium/yellow_cake_uranium.json` (enriching) and `uranium_oxide.json` (oxidizing) |

## Structures

### Industrial Turbine (`TurbineValidator`)

- Cuboid with an odd footprint, 5x3x5 to 17x18x17. Edges: Turbine Casing. Faces: casing, Turbine Valve, Turbine Vent, Structural Glass or Reactor Glass.
- Inside: one column of Turbine Rotors from the floor up in the centre, a Rotational Complex on top. The whole layer of the complex is filled with Pressure Dispersers (`mekanism:pressure_disperser`). Electromagnetic Coils touch the complex (above it) and each other. Saturating Condensers go anywhere above the complex.
- Turbine Vents only on faces above the complex layer; at least one. Coils: at least one per 4 blades. At least one blade.
- Steam enters through valves (any face); energy goes out of valves; vents push condensed water out (condensers), else the steam leaves as dumped/vented.

### Fission Reactor (`FissionReactorValidator`)

- Cuboid 3x3x3 to 18x18x18. Edges: Fission Reactor Casing. Faces: casing, Fission Reactor Port, Fission Reactor Logic Adapter, Reactor Glass (structural glass is refused, as upstream).
- Inside: columns of Fission Fuel Assemblies, each topped by exactly one Control Rod Assembly. Air everywhere else.
- Ports by block state `mode` (cycled with the screen button): `input` (coolant water/sodium and fissile fuel in), `output_waste` (nuclear waste out), `output_coolant` (steam or superheated sodium out).

## Values and upstream sources

All values are the ones in `turbine.rs`/`fission.rs` with their upstream paths (Mekanism 26.3). New in this session:

- Meltdown (`content/fission/FissionReactorMultiblockData.java` `createMeltdown`, `src/main/java/mekanism/common/lib/radiation/Meltdown.java`): 100 ticks; one try in 10 ticks; chance `heat x 1/512,000` per try; explosion radius 8 at a random block of the bounds; the first one runs `meltdownHappened` (radiation x 50 of the waste and fuel, damage 75, reactor off).
- Hot zone (`FissionReactorMultiblockData.radiateEntities`): once a second on average while burning, players inside the bounds get `lastBurnRate + wasteRadioactivity/3600` Sv, reduced by their shielding.
- Logic adapter (`TileEntityFissionReactorLogicAdapter`): default mode Disabled; Activation turns the reactor on/off on a change of the redstone input; the other modes emit 15 when their condition holds.
- Merging caches (`FissionReactorCache.merge`, `TurbineCache.merge`): tanks and energy add up, the highest damage and rate limit win, `active`/`forceDisable` are kept if any had them; the turbine keeps the last dump mode.
- Fuel chain (`src/datagen/generated/mekanism/data/mekanism/recipe/processing/uranium/`): a uranium ingot (`#c:ingots/uranium`) to 2 Yellow Cake Uranium (Enrichment Chamber), yellow cake to uranium oxide (Chemical Oxidizer); hydrofluoric acid + uranium oxide to uranium hexafluoride (Chemical Infuser), hexafluoride to fissile fuel (Isotopic Centrifuge). Already present: hydrofluoric acid, sulfuric acid, uranium hexafluoride, fissile fuel, rotary recipes, plutonium/polonium (Solar Neutron Activator, `lategame/`).

## Deviations and gaps (own adaptations)

- **Buffers instead of shared tanks.** Horizon tanks belong to one block entity, so valves and ports hold their own buffers and trade with the master every tick:
  - turbine valve: steam 256,000 mB, energy 17x18x17x100 FE (extract only);
  - port: three tanks of 256,000 mB (coolant, fuel, an empty output tank so pipes connect).
  Upstream exposes the multiblock's own tanks. Vents and output ports push straight into the 6 neighbours; nothing can pull from them.
- **Ports take input in every mode.** Horizon's fluid filter knows no position, so a port in an output mode still accepts coolant/fuel. It holds them until it is switched back to `input`.
- **Screens instead of sneak click and the text field.**
  - Port mode is a screen button (upstream: sneak right click with a configurator).
  - The burn rate uses steps of -1/-0.1/+0.1/+1 mB/t (upstream: a text field).
  - The turbine dump mode is a button.
  - There is one screen per reactor block. Upstream's stats and heat tabs are lines of text here.
- **Blades** are the rotor's block state `blades` (0..2), with no rotor block entity. They are not drawn on the rotor and do not spin. A blade taken out with a full inventory is not dropped (`give_items` returns it). Blades on a running turbine count from the next re-validation (every 20 ticks).
- **Meltdown.**
  - Explosions are primed TNT with `explosion_power` 8 and fuse 0 (Horizon has no explosion call), so they make no fire.
  - The meltdown lives in the master's NBT. It stops when the structure unforms (at the latest 20 ticks after the first explosion breaks the shell), so expect about 1 to 3 explosions instead of upstream's 10 or so; upstream keeps it in world data for the full 100 ticks. A re-formed reactor starts without it.
  - `meltdownHappened` runs on the first explosion, not when an explosion destroys a reactor block.
  - Radiation is released at the centre of the bounds.
- **Hot zone** is the whole structure bounds and doses players only. Upstream uses the interior shrunk by one and doses all living entities.
- **Logic adapter** emits on all six sides. Upstream emits only toward the outside. It has no comparator output, and the activation status is shown only in its screen. The native mod has no `is_signal_source` hook (as for the QIO Redstone Adapter), so redstone dust may not visibly connect to it; a lamp or a block beside it reads the signal.
- **Not ported:**
  - computer methods;
  - heat exchange with neighbours (thermodynamic conductors next to a casing);
  - the turbine's comparator output;
  - Fission/Turbine sounds and the formed-structure renderers (CTM textures, fuel glow, steam particles).
- **Not ported (fuel chain):** reprocessing. `processing/uranium/reprocessing/from_plutonium.json` and `to_fuel.json` need the Plutonium Pellet and the Reprocessed Fissile Fragment items. The SPS, antimatter pellets and the Fusion Reactor are not ported either.
- **Coolant ids.** Water from pipes is `minecraft:water`; sodium is `mekanism:chemical/sodium` (the chemical, as Mekanism's coolant).

## In-game checklist (bundle with other wave tests)

Build: `scripts/Build-Native.ps1` (native + content package `mekanism`), then start the instance. Use creative mode for building; switch to survival for the radiation checks.

### Turbine, smallest (5x5x5; origin `x,y,z` = lowest corner)

1. Fill the 5x5x5 box with `mekanismgenerators:turbine_casing`. Then make the interior (`x+1..x+3`, `y+1..y+3`, `z+1..z+3`) air.
2. Interior:
   - `turbine_rotor` at `x+2,y+1,z+2`;
   - `rotational_complex` at `x+2,y+2,z+2`;
   - `mekanism:pressure_disperser` at the other 8 blocks of layer `y+2`;
   - `electromagnetic_coil` at `x+2,y+3,z+2`.
3. Shell:
   - `turbine_vent` at `x,y+3,z+2` (face above the complex);
   - `turbine_valve` at `x+2,y+1,z` (any face).
4. Right click the rotor twice with `mekanismgenerators:turbine_blade` (2 blades; state `blades=2`). Right click without a blade: one comes back.
5. Within 10 s all members show `formed=true`. The casing screen shows steam 0 / capacity, energy, flow, blades 2, coils 1, vents 1.
6. Feed steam into the valve: a Boiler's valve output, or a chemical tank with `mekanism:chemical/steam`. Expected:
   - flow > 0 and energy rises;
   - a cable/cube beside the valve receives energy;
   - water appears at the vent only with a Saturating Condenser above the complex.
7. Dump button cycles Idle / Dumping excess / Dumping. With Dumping and steam in, steam drops without energy.
8. Break a casing: all members unform. Re-place it: it re-forms with the same steam/energy.
9. Break the rotor with 2 blades: it drops the rotor + 2 blades.
10. Restart the world: steam, energy and dump mode are kept.

### Fission Reactor (5x5x5)

1. Shell of `mekanismgenerators:fission_reactor_casing`, interior air. Fuel column: `fission_fuel_assembly` at `x+2,y+1,z+2` and `x+2,y+2,z+2`, `control_rod_assembly` at `x+2,y+3,z+2`.
2. Shell members:
   - `fission_reactor_port` at `x,y+2,z+2` (input);
   - `fission_reactor_port` at `x+4,y+2,z+2` (screen button: Output Coolant);
   - `fission_reactor_port` at `x+2,y+2,z` (Output Waste);
   - `fission_reactor_logic_adapter` at `x+2,y+2,z+4`.
3. Formed within 10 s. The screen shows temperature ~300 K, fuel capacity 16,000 mB (2 assemblies x 8,000), coolant capacity, rate limit 0.1 mB/t.
4. Input port: pipe in water, and a chemical tank with `mekanism:chemical/fissile_fuel` (or `/data merge` the port tank). The coolant and fuel bars fill.
5. Activate:
   - burn = rate limit;
   - temperature rises;
   - steam leaves the Output Coolant port into a tank/turbine valve;
   - nuclear waste leaves the Output Waste port.
   SCRAM stops it. Rate buttons step by 0.1/1, clamped to 0..max (2 mB/t here).
6. Logic adapter:
   - Activation mode: a lever turns the reactor on/off;
   - Temperature/Damaged/Depleted/Critical Waste modes: a redstone lamp lights when the condition holds.
7. Hot zone, in survival: stand inside the bounds while it burns (teleport into the interior; a gap in the shell unforms the reactor). The Geiger counter/Dosimeter dose rises.
8. Meltdown, in a throwaway world: no coolant, rate at max, activate. Damage climbs past 100 %, then one or more explosions within 5 s at random blocks of the reactor, and radiation around it. Then damage is 75 % and the reactor is off. Rebuild it: no new explosions.
9. Waste overflow: fill the waste tank (no Output Waste port), keep burning. Radiation is released at the centre.
10. Break and re-place a casing: contents, damage and rate limit are kept. Restart the world: all of these are kept.

### Fuel chain

- Enrichment Chamber: uranium ingot to 2 Yellow Cake Uranium.
- Chemical Oxidizer: yellow cake to 250 mB uranium oxide.
- Chemical Infuser: hydrofluoric acid + uranium oxide to uranium hexafluoride.
- Isotopic Centrifuge: hexafluoride to fissile fuel.

## Checks run

- `cargo check --offline` (local type check from `docs/sessions/w3-pin-move.md`): 0 errors. 41 warnings; the new ones are the unused `turbine::is_member`, `fission::is_member`, `Coolant::id` and `Reactor::new`.
- `cargo test --offline --lib` (native): 347 passed.
- `cargo test --manifest-path logic/energy/Cargo.toml`: 354 passed.
- `python scripts/validate_content.py`: OK.
- `python scripts/parity.py --check`: 0 regressions, 5 newly done. Parity files were not regenerated in this branch; regenerate once after merging.
