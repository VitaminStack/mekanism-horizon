# In-game checklist, Waves 3 to 5 bundle

One list for everything built since Wave 2 and not tested in game: the pin move to Nightly `nightly-2026-12-06-11cd443` (pin `11cd4438`), Wave 3 (content parity, HDPE/plastic, turbine/fission logic), Wave 4 (sided I/O, mod fluids, vanilla recipes, turbine/fission wiring, bow/TNT/removal hooks) and Wave 5 (networks, logistics, nuclear chain, fusion/lasers, paxel/walkie). State: `main` at `b9da416` (08.12.2026). Nothing here has been run yet.

Expected values come from the session docs in [sessions/](sessions/) (named per step). Values marked **derived** are computed here from the formulas in a session doc; they are not stated there.

**Wave 1 and 2 leftovers** (factories, QIO, Seismic Vibrator, Security Desk, radiation items, Boiler, Evaporation, Jetpacks, LAN security) stay in [INGAME_CHECKLIST_WAVE3.md](INGAME_CHECKLIST_WAVE3.md). This document does not repeat them. Where a group here uses the same setup, it says "also run WAVE3 &lt;step&gt;" so you can do both in one go. Some WAVE3 steps are out of date; see [Superseded WAVE3 steps](#superseded-wave3-steps).

**Do not tick `[x]` in TODO.md from this list.** Fill in the checkboxes here and send the [report](#report-back) back; a session then writes the results into `TODO.md`, `docs/TESTLOG.md` and `docs/TEST_MATRIX.md`.

## Plan: two game sessions

| Session | Sections | World |
|---|---|---|
| 1 | 0 (build, smoke), 1 (energy, networks), 2 (machines, sided I/O), 3 (fluids, buckets), 5 (logistics), 9 (restart sweep for 1 to 5) | old 0.2.0 world copy + new creative flat world `W6Base` |
| 2 | 4 (multiblocks, nuclear), 6 (gear, items), 7 (Tools/Additions), 9 (restart sweep for 4), 8 (destructive, separate world) | creative flat world `W6Reactors`, then throwaway world `W6Boom` |

The Wave 1 and 2 items of WAVE3 (factories, Tier Installers, QIO, Seismic Vibrator, Security Desk, radiation gear, Jetpacks, LAN security) are a separate pass with WAVE3 worlds A to F; this plan runs only the WAVE3 steps it cites.

Minimum per TODO item: the checks marked **★** are the ones that confirm the item. The other checks are detail; skip them if time is short.

## Conventions

- **TODO key** at the end of each check names the `TODO.md` item it confirms. The keys are listed in [TODO keys](#todo-keys) with the first words of the item, so the report maps straight onto `TODO.md`.
- **Do not move** while you run the commands of one group: all `~` coordinates are relative to where you stand. Start each group on flat ground with about 20 free blocks around you, at least 30 blocks away from the last group. **At the start of each group, note your block position from F3 (X Y Z).** Whenever you walked or teleported during a group, run `/tp @s X Y Z` with those numbers before the next `~` command.
- `/fill ... hollow` has never been tried in Horizon. If it is refused, build the shell by hand (or with `/fill` per face).
- `horizon-ctl`: `%APPDATA%\horizon-launcher\versions\<native>\horizon-ctl.exe state|command|setblock|quit`. Wait for `player.block_pos` in `state` before the first world command (earlier ones crash Horizon).
- Read values with `/data get block <x y z>` where a check names an NBT key.

### Energy rig

As in WAVE3 "Energy rig": machine at `~1 ~ ~Z`, `/setblock ~2 ~ ~Z mekanism:creative_energy_cube[facing=west]`. If the machine gets no energy, place the cube by hand with its front toward the machine, or turn it with the Configurator (Rotate mode).

### Supply rig (fluids and chemicals)

Chemicals are Horizon tank contents with the id `mekanism:chemical/<name>`. A creative tank stays full once it holds something (`tanks.rs`), so one fill gives an endless source:

```
/setblock ~X ~1 ~Z mekanism:creative_chemical_tank
/data merge block ~X ~1 ~Z {fluids:[{Fluid:"mekanism:chemical/steam",Amount:1000}]}
```

Unverified: the exact `/data merge` form. It follows `tanks.rs` `read_fluid` (Horizon's `fluids` list, keys `Fluid` and `Amount`); earlier runs used `/data merge` on tanks (TESTLOG, M06) but did not log the command. Then open the tank screen and set auto-eject (down), and put a `mekanism:basic_pressurized_tube` (chemicals) or `mekanism:basic_mechanical_pipe` (fluids) below it, touching the target. For water: `mekanism:creative_fluid_tank`, right click with a water bucket.

**Feeding a multiblock port or valve.** A port or valve in a shell face touches exactly one outside block, so it takes one feed or one output, never both. The groups below give each feed its own port with exact coordinates: the tube (or pipe) goes in the outside block Q of the port, the creative tank on top of Q (`Q` + 1 in y), auto-eject down. Tube networks hold one chemical each: keep feeds with different chemicals on different faces so their tubes do not touch.

Ids used below: `steam`, `sodium`, `fissile_fuel`, `deuterium`, `tritium`, `fusion_fuel`, `polonium`, `antimatter`, `nuclear_waste`, `hydrogen` (all `mekanism:chemical/...`, `chemicals_table.rs`, `fission.rs`, `fusion.rs`, `sps.rs`). The turbine valve takes only `mekanism:chemical/steam`, not the world fluid `mekanism:steam` (`turbines.rs` `accepts`).

---

## 0. Build and pin smoke test (session 1)

Source: [w3-pin-move.md](sessions/w3-pin-move.md) §6, [w4-mod-fluids.md](sessions/w4-mod-fluids.md) §5.1.

- [ ] **S0.1** Build the native package from `main` (`b9da416` or later). The build asks you to type `BUILD` unless you add `-Confirmed`. TODO: M00 pin
  ```powershell
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File ".\scripts\Build-Native.ps1" -TrustNativeCode
  ```
  Expected: a new `native-11cd443-*` version; the script selects it for instance `horizon` and removes older ones.
- [ ] **S0.2** Build the content mods (`mekanismtools`, `mekanismadditions`). Expected: `horizon-mods/` holds no `mekanism.hmod` or `mekanismgenerators.hmod` (the script removes them). TODO: M00 pin
  ```powershell
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File ".\scripts\Build-Content.ps1"
  ```
- [ ] **S0.3 ★** `<game folder>\horizon-mods.txt` (or the launcher's mod list) has `mod.mekanism:true`, `mod.mekanismtools:true`, `mod.mekanismadditions:true` ([INSTALL.md](INSTALL.md); new mods start off). `mekanismgenerators` is no separate mod any more: it is a namespace of the `mekanism` package. Start Horizon (instance `horizon`, Nightly `nightly-2026-12-06-11cd443`). Expected: the mod list shows `mekanism` (native package, with the `mekanismgenerators` namespace), `mekanismtools`, `mekanismadditions`; the launcher log shows no "declared twice", no registration refusal and no namespace clash; only the known warning for the placed feature `mekanism:salt`. TODO: M00 pin
- [ ] **S0.4** Log: no tag load errors for `c:entity_type/*`, `mekanism:entity_type/*`, `mekanism:damage_type/*`, `minecraft:damage_type/*` ([w3-content-parity.md](sessions/w3-content-parity.md) 5). TODO: M02 assets
- [ ] **S0.5 ★** Create the creative flat world `W6Base`. Expected: it loads, no crash; `/give @s mekanism:creative_energy_cube` works. TODO: M00 pin
- [ ] **S0.6 ★** **Old world from 0.2.0** (copy it first): energy cubes keep energy and side config; machines keep items, progress, energy; fluid and chemical tanks keep contents (a brine tank keeps its amount); generators keep fuel and energy. Machines next to pipes, hoppers and cubes work as before: a hopper above fills the input, from a side the second slot, a hopper below takes outputs; chemical machines eject into tubes on every side; cables power machines on every side ([w4-sided-io.md](sessions/w4-sided-io.md) 1, [w4-mod-fluids.md](sessions/w4-mod-fluids.md) 4). TODO: M00 pin
- [ ] **S0.7** Old world: an Assemblicator placed before the pin move opens its screen, or works after being broken and placed again ([w4-vanilla-recipes.md](sessions/w4-vanilla-recipes.md) §4). TODO: M05 Assemblicator
- [ ] **S0.8** Smoke rounds, each a few seconds, in `W6Base` (w3-pin-move §6 steps 3 to 12): Energy Cube side buttons cycle and it ejects into a neighbouring cube; broken cube item keeps energy (tooltip); Enrichment Chamber runs with its loop sound; energy and upgrade slots refuse wrong items, also by shift-click; a bucket fills and empties a Fluid Tank; a Chemical Tank refuses water from a pipe; Heat Generator with lava runs; Wind Generator draws its blades; Advanced Solar top renders; Bin left/right click and front item; Energy Tablet charges in a machine's energy slot; Portable Teleporter works; Jetpack rises; Atomic Disassembler hits with bonus damage and uses energy; Canteen drinks. Expected: all as on 0.2.0. Note each failure separately. TODO: M00 pin

## 1. Energy and transmitter networks (session 1, `W6Base`)

Source: [w5-networks.md](sessions/w5-networks.md) "In-game checklist", throughput per tier from its "Throughput" section. Replaces WAVE3 B1.

Setup: `/time set noon`. `/give @s mekanism:basic_universal_cable 192`, `/give @s mekanismgenerators:solar_generator 4`, `/give @s mekanism:basic_energy_cube`, `/give @s mekanism:configurator`, `/give @s mekanism:network_reader`.

- [ ] **E1 ★** `/setblock ~1 ~1 ~ mekanismgenerators:solar_generator`, the first cable directly below it (`/setblock ~1 ~ ~ mekanism:basic_universal_cable`; the Solar Generator outputs only downward), then `/fill ~2 ~ ~ ~20 ~ ~ mekanism:basic_universal_cable` and `/setblock ~21 ~ ~ mekanism:basic_energy_cube`. Expected: the cube charges; energy arrives in the same tick it enters (no walking along the line). Known: no cable arm toward the generator. TODO: M03 cables
- [ ] **E2** Cube full: the 10 cables nearest the cube store up to 80,000 FE (8,000 per Basic cable; read 2 or 3 cables with `/data get block`, key `energy`, or use the Network Reader, check L6). Break one cable in the middle: both halves keep their energy minus the broken cable's share. TODO: M03 cables
- [ ] **E3** Capacity per tier: replace one Basic cable with `mekanism:ultimate_universal_cable`. Expected: the Network Reader (L6) lists it in the same network and the capacity grows by 8,184,000 (cable 8,000 / 128,000 / 1,024,000 / 8,192,000). Whether mixed tiers join one network is not stated in the session doc: note what happens. TODO: M03 cables
- [ ] **E4 ★** Load test: a 150-cable Basic line over several chunks from 4 Solar Generators (each with a cable of the line directly below it) to 6 machines (Energy rig without the creative cube). Check TPS (F3 or `/debug start`) with the line empty, flowing and backed up (machines off): no visible lag spike. Note the stored energy of 3 cables. TODO: M03 load test
- [ ] **E5** Chunk border: walk away until half of the E4 line unloads, come back. Expected: energy flows again, the 3 noted cables hold the same total as before. TODO: M03 cables
- [ ] **E6 ★** Configurator, Configurate mode (sneak + use in the air until the action bar says `Configurate`): right click a cable shows "Connection type: Normal"; sneak + right click cycles Push, Pull, None. None removes the arm and splits the network. Pull on the side of an Energy Cube draws from it. A generator pushing into a Push side is refused. TODO: M03 cables
- [ ] **E7** Only if a mod with FE blocks is installed: the cable shows an arm and charges it; Pull takes from it. TODO: M03 cables
- [ ] **E8** Conductors: Heat Generator with lava, `mekanism:basic_thermodynamic_conductor` line; set one side to None with the Configurator. Expected: no heat through that side. Also run WAVE3 B3.4 (higher tiers lose less heat). TODO: M06 conductors

## 2. Machines and sided I/O (session 1, `W6Base`)

Source: [w4-sided-io.md](sessions/w4-sided-io.md) §5, [w4-vanilla-recipes.md](sessions/w4-vanilla-recipes.md) §6.

### 2a. Side configuration, auto-eject, Configurator

Setup: Energy rig with `mekanism:enrichment_chamber` at Z = 0, `mekanism:chemical_oxidizer` at Z = 3, `mekanism:electrolytic_separator` at Z = 6. Chests, hoppers, `mekanism:basic_pressurized_tube`, `mekanism:basic_mechanical_pipe` by hand. `/give @s mekanism:configurator`.

- [ ] **M1 ★** Enrichment Chamber screen, click `I/O` (top right). Expected: rows Item and Enrg with the old layout: top `I`, bottom `O`, the others `I`; energy `I` everywhere; eject Off. Click `I/O` again: normal screen back. A Chemical Infuser shows rows Chem (all `IO`, eject On) and Enrg. TODO: M05 machines I/O
- [ ] **M2 ★** Items: set the chamber's top to `-`: a hopper above stops filling it. Set a side to `O`, eject On: outputs go into a chest on that side every half second (10 ticks); eject Off: they stay. Bottom `-`: a hopper below takes nothing. TODO: M05 machines I/O
- [ ] **M3** Tanks: Chemical Oxidizer with sulfur dust (`/give @s mekanism:dust_sulfur 16`), one side `-`, eject On: a tube on that side gets nothing, tubes on `O` sides get sulfur dioxide; eject Off: nothing is pushed. Separator: Fluids `I` on one side only; a pipe on another side cannot fill it. TODO: M05 machines I/O
- [ ] **M4** Energy: set the chamber's energy side facing the cube to `-`: the cube's output into it stops; a cube on another side still charges it. TODO: M05 machines I/O
- [ ] **M5 ★** Configurator mode change: sneak + use in the air cycles Configurate (Items), (Fluids), (Chemicals), (Energy), Empty, Rotate, Wrench; action bar `Configurator State: <mode>`, tooltip `State: <mode>`. A Configurator from the old world starts in Rotate. TODO: M07 Configurator
- [ ] **M6** Configurate (Items): right click a chamber side shows `Current Items behavior: Input`; sneak + right click changes it; the `I/O` tab shows the change. Configurate (Energy) on an Energy Cube cycles none/input/output and the port model follows. TODO: M07 Configurator
- [ ] **M7** Empty: input, output, energy and upgrade slots drop out of the clicked face. Rotate + sneak: the front turns away from the clicked face. TODO: M07 Configurator
- [ ] **M8** Wrench + sneak: the chamber goes into the inventory; an Energy Cube keeps its energy; a Fluid Tank its contents. Without sneaking the screen opens. In creative the Wrench drops nothing (known). TODO: M07 Configurator

### 2b. Energized Smelter and Smelting Factory

Also run WAVE3 A1 (except A1.4's note "only with step 0.1": the smelter reads vanilla recipes now).

- [ ] **M9 ★** Energy rig with `mekanism:energized_smelter` at Z = 9: raw iron, iron ore, sand, an oak log (charcoal), `mekanism:dust_osmium` all smelt; a Mekanism Tools furnace recipe too if one exists. `mekanism:basic_smelting_factory` does the same per process (3 processes). TODO: M05 Smelter
- [ ] **M10** A running Smelting Factory shows its lit front, not a missing texture ([w3-content-parity.md](sessions/w3-content-parity.md) 3). TODO: M02 assets
- [ ] **M11** `/reload` with a data pack that removes `minecraft:iron_ingot_from_smelting_raw_iron`: the smelter stops taking raw iron. A data pack that adds a furnace recipe: the smelter takes the new input right after `/reload`. Tick time with many smelters stays flat. Skip if you have no test data pack. TODO: M05 Smelter

### 2c. Formulaic Assemblicator and Crafting Formula

Setup: Energy rig with `mekanism:formulaic_assemblicator` at Z = 12. `/give @s mekanism:crafting_formula 2`, `/give @s minecraft:oak_planks 64`, a cake's ingredients.

- [ ] **M12 ★** Manual: planks in the grid, the mark turns green; "1" crafts sticks into the output; "*" crafts until the grid is empty. A cake recipe leaves 3 buckets in the outputs. TODO: M05 Assemblicator
- [ ] **M13 ★** Encode: blank formula in the formula slot, valid grid, press "E": the formula shows the encoded model and tooltip ("Encoded", ingredients). Sneak + use in the air: blank again, stacks with a new one. TODO: M11 Crafting Formula
- [ ] **M14 ★** Auto mode: encoded formula, ingredients in stock, press "a": fills the grid and crafts every 2 s (40 ticks) at 5 FE/t; without energy it waits. Stock runs dry, then refill by a hopper on top: crafting resumes without a button. TODO: M05 Assemblicator
- [ ] **M15** Stock control "s": two stock slots per formula cell; a hopper on top fills only matching slots. Without a formula "V" empties the grid into stock; with one "F" fills it. TODO: M05 Assemblicator
- [ ] **M16** Power from a Universal Cable beside it (no energy slot item). TODO: M05 Assemblicator
- [ ] **M17** Planks in the grid (green), break it, place a fresh one at the same spot within a minute, put dirt in its grid: the mark stays red. TODO: M05 Assemblicator
- [ ] **M18** Invalid formula: encode from a data-pack recipe, remove the recipe, `/reload`, put the formula back: red model, "Invalid". Skip without a test data pack. TODO: M11 Crafting Formula

## 3. Fluids, chemicals and buckets (session 1, `W6Base`)

Source: [w4-mod-fluids.md](sessions/w4-mod-fluids.md) §5.

- [ ] **F1 ★** Creative search finds `mekanism:brine_bucket` and `mekanismgenerators:deuterium_bucket`. `/give @s mekanism:brine_bucket`: brine colour in the opening. Place it: brine source in brine's tint, flows 7 blocks like water; an empty bucket takes it back. TODO: M06 fluids
- [ ] **F2** `/give @s mekanism:steam_bucket`: steam texture. `/give @s mekanism:heavy_water_bucket`: water texture in dark blue. TODO: M06 fluids
- [ ] **F3** Electric Pump (Energy rig) over a pool of placed brine: pumps brine into a Fluid Tank above, the sources disappear. Fluidic Plenisher with lithium from a tank above (`/give @s mekanism:lithium_bucket`): places lithium sources below. TODO: M06 fluids
- [ ] **F4 ★** Electrolytic Separator: right click with a heavy water bucket fills it (empty bucket back); makes deuterium (left) and oxygen (right) at 8 FE per operation. A lava bucket is refused, and the screen opens. Full inventory: emptying a brine bucket into it drops the empty bucket on top. TODO: M12 Gen fluids
- [ ] **F5 ★** Rotary Condensentrator: chemical deuterium to liquid deuterium and back; same for tritium and D-T fuel. An empty bucket on it takes 1,000 mB of liquid deuterium (`mekanismgenerators:deuterium_bucket`). TODO: M12 Gen fluids
- [ ] **F6** Chemical Washer: a water bucket fills its water tank. Electric Pump: an empty bucket takes from its tank. A Chemical Tank ignores a fluid bucket (the fluid is placed in the world instead). TODO: M06 fluids
- [ ] **F7 ★** Networks: a pump into 30 Basic Mechanical Pipes to a Fluid Tank; when the tank is full the network holds 60,000 mB (2,000 per pipe). Two lines with water and lava joined by an empty pipe stay two networks and never mix. Pull on the side of a Fluid Tank: 250 mB/t (Basic). A Mekanism tank above a pipe is not filled from it ([w5-networks.md](sessions/w5-networks.md) pipes 1 to 3). TODO: M06 pipes
- [ ] **F8** A tube with hydrogen from an Electrolytic Separator to a Chemical Tank; note the amounts for the restart sweep (R1). TODO: M06 pipes
- [ ] **F9** Also run WAVE3 B3.1 to B3.3 (higher pipe/tube tiers) here; expected pull per tick for pipes 250 / 1,000 / 8,000 / 32,000 mB, tubes 750 / 2,000 / 64,000 / 256,000 mB. TODO: M06 pipes

## 4. Multiblocks and the nuclear chain (session 2, `W6Reactors`)

Structures form within about 10 s (polling); members show `formed=true`.

### 4a. Boiler and Thermal Evaporation (Wave 2, in WAVE3)

- [ ] **B1** Run WAVE3 C1 (Thermal Evaporation) and C2 (Boiler) here. Corrections: C1.5 brine can now come from `mekanism:brine_bucket` on the valve instead of `/data merge`. Keep the Boiler: its valve's "Output Steam" feeds the turbine (T5). TODO: M09 Evaporation, M09 Boiler

### 4b. Industrial Turbine, smallest 5x5x5

Source: [w4-turbine-fission.md](sessions/w4-turbine-fission.md) "Turbine", values [w3-turbine-fission-logic.md](sessions/w3-turbine-fission-logic.md). Origin `~2 ~ ~2` (lowest corner).

```
/fill ~2 ~ ~2 ~6 ~4 ~6 mekanismgenerators:turbine_casing hollow
/setblock ~4 ~1 ~4 mekanismgenerators:turbine_rotor
/fill ~3 ~2 ~3 ~5 ~2 ~5 mekanism:pressure_disperser
/setblock ~4 ~2 ~4 mekanismgenerators:rotational_complex
/setblock ~4 ~3 ~4 mekanismgenerators:electromagnetic_coil
/setblock ~2 ~3 ~4 mekanismgenerators:turbine_vent
/setblock ~4 ~1 ~2 mekanismgenerators:turbine_valve
/setblock ~6 ~1 ~4 mekanismgenerators:turbine_valve
/give @s mekanismgenerators:turbine_blade 2
```

Feeds: steam valve `~4 ~1 ~2` (north face), Q = `~4 ~1 ~1`: `/setblock ~4 ~1 ~1 mekanism:basic_pressurized_tube`, steam tank `~4 ~2 ~1` (Supply rig with `mekanism:chemical/steam`; place it in T3). Energy valve `~6 ~1 ~4` (east face): `/setblock ~7 ~1 ~4 mekanism:basic_energy_cube`. Vent `~2 ~3 ~4` (west face): `/setblock ~1 ~3 ~4 mekanism:basic_fluid_tank` (T4).

- [ ] **T1 ★** Open the shell beside the rotor: `/setblock ~2 ~1 ~4 minecraft:air`. Through the hole, right click the rotor twice with a blade (state `blades=2`); right click with an empty hand gives one back (then put it in again). Close the shell: `/setblock ~2 ~1 ~4 mekanismgenerators:turbine_casing`. Expected: all members `formed=true`; the casing screen shows steam 0 / capacity, energy, flow, blades 2, coils 1, vents 1. **Derived:** steam capacity 1,600,000 mB (lower volume 5 x 5 x 1 rotor = 25, x 64,000). TODO: M09 Turbine
- [ ] **T2** An even width (rebuild 6 wide) does not form. TODO: M09 Turbine
- [ ] **T3 ★** Steam in: `/setblock ~4 ~2 ~1 mekanism:creative_chemical_tank`, `/data merge block ~4 ~2 ~1 {fluids:[{Fluid:"mekanism:chemical/steam",Amount:1000}]}`, auto-eject down into the tube at `~4 ~1 ~1` (or the Boiler's valve output into that tube). Expected: flow > 0, energy rises, the cube at `~7 ~1 ~4` beside the energy valve receives energy. **Derived:** max flow 32,000 mB/t (vents 1 x 32,000 is below 25 x 8 dispersers x 1,280). TODO: M09 Turbine
- [ ] **T4** `/setblock ~4 ~3 ~3 mekanismgenerators:saturating_condenser` (above the complex), `/setblock ~1 ~3 ~4 mekanism:basic_fluid_tank` (outside the vent): water comes out of the vent into that tank; with a full vent tank nothing runs. Without a condenser, no water. TODO: M09 Turbine
- [ ] **T5** Dump button cycles Idle / Dumping excess / Dumping. Dumping with steam in: steam drops, no energy. TODO: M09 Turbine
- [ ] **T6** Break a casing: all members unform. Place it again: re-forms with the same steam and energy. Break the rotor with 2 blades: drops the rotor + 2 blades. TODO: M09 Turbine

### 4c. Fuel chain and fission fuel

Source: [w4-turbine-fission.md](sessions/w4-turbine-fission.md) "Fuel chain", [w5-nuclear-chain.md](sessions/w5-nuclear-chain.md). Energy rig for each machine.

- [ ] **N1 ★** `/give @s mekanism:ingot_uranium 4`: Enrichment Chamber makes 2 Yellow Cake Uranium per ingot; Chemical Oxidizer makes 250 mB uranium oxide per yellow cake; Chemical Infuser with hydrofluoric acid + uranium oxide makes uranium hexafluoride; Isotopic Centrifuge makes fissile fuel. Hydrofluoric acid via the Supply rig (`mekanism:chemical/hydrofluoric_acid`) if the chain is too long. TODO: M10 fuel chain

### 4d. Fission Reactor 5x5x5

Source: [w4-turbine-fission.md](sessions/w4-turbine-fission.md) "Fission Reactor". New area, origin `~2 ~ ~2`.

```
/fill ~2 ~ ~2 ~6 ~4 ~6 mekanismgenerators:fission_reactor_casing hollow
/setblock ~4 ~1 ~4 mekanismgenerators:fission_fuel_assembly
/setblock ~4 ~2 ~4 mekanismgenerators:fission_fuel_assembly
/setblock ~4 ~3 ~4 mekanismgenerators:control_rod_assembly
/setblock ~2 ~2 ~4 mekanismgenerators:fission_reactor_port
/setblock ~4 ~4 ~3 mekanismgenerators:fission_reactor_port
/setblock ~6 ~2 ~4 mekanismgenerators:fission_reactor_port
/setblock ~4 ~2 ~2 mekanismgenerators:fission_reactor_port
/setblock ~4 ~2 ~6 mekanismgenerators:fission_reactor_logic_adapter
```

Ports and their outside blocks:

| Port | Role (screen button) | Outside |
|---|---|---|
| `~2 ~2 ~4` (west) | input: coolant | `/setblock ~1 ~2 ~4 mekanism:basic_mechanical_pipe`, `/setblock ~1 ~3 ~4 mekanism:creative_fluid_tank` (water bucket, auto-eject down) |
| `~4 ~4 ~3` (roof) | input: fissile fuel | `/setblock ~4 ~5 ~3 mekanism:basic_pressurized_tube`, `/setblock ~4 ~6 ~3 mekanism:creative_chemical_tank` + `/data merge block ~4 ~6 ~3 {fluids:[{Fluid:"mekanism:chemical/fissile_fuel",Amount:1000}]}`, auto-eject down |
| `~6 ~2 ~4` (east) | Output Coolant | `/setblock ~7 ~2 ~4 mekanism:basic_chemical_tank` |
| `~4 ~2 ~2` (north) | Output Waste | `/setblock ~4 ~2 ~1 mekanism:basic_chemical_tank` |
| adapter `~4 ~2 ~6` (south) | logic adapter | `~4 ~2 ~7`: lever or `minecraft:redstone_lamp` (X5) |

- [ ] **X1 ★** Formed within 10 s. Screen: temperature about 300 K, fuel capacity 16,000 mB (2 assemblies x 8,000), rate limit 0.1 mB/t. **Derived:** cooled coolant capacity 12,500,000 mB (volume 125 x 100,000). Set the port at `~6 ~2 ~4` to Output Coolant and `~4 ~2 ~2` to Output Waste (screen button). TODO: M10 Fission
- [ ] **X2** A column without a control rod (`/setblock ~4 ~3 ~4 minecraft:air`) does not form; put the rod back. Structural glass on a face is refused; `mekanismgenerators:reactor_glass` is allowed. TODO: M10 Fission
- [ ] **X3 ★** Feeds as in the table: water into `~2 ~2 ~4`, fissile fuel into `~4 ~4 ~3`. Coolant and fuel bars fill. Activate: burn = rate limit, temperature rises, steam leaves the Output Coolant port into the tank at `~7 ~2 ~4`, nuclear waste leaves the Output Waste port into the tank at `~4 ~2 ~1`. SCRAM stops it. Rate buttons step 0.1 / 1, clamped to 0..2 mB/t. TODO: M10 Fission
- [ ] **X4** Sodium as coolant: replace the coolant feed with a tube at `~1 ~2 ~4` and a creative chemical tank of `mekanism:chemical/sodium` at `~1 ~3 ~4`; empty the tank at `~7 ~2 ~4` first (break and replace it). Expected: superheated sodium leaves the Output Coolant port. TODO: M10 Fission
- [ ] **X5** Logic adapter: Activation mode, a lever at `~4 ~2 ~7` turns the reactor on/off; Temperature/Damaged/Depleted/Critical Waste modes light a `minecraft:redstone_lamp` at `~4 ~2 ~7` when the condition holds (dust may not connect; the lamp reads it). TODO: M10 Fission
- [ ] **X6** Hot zone, survival: while it burns, `/gamemode survival` and `/tp @s ~3 ~1 ~3` (inside the shell; with your noted position: X+3, Y+1, Z+3). An opened roof would unform the reactor. Dosimeter (`/give @s mekanism:dosimeter`) dose rises. TODO: M10 Fission, M10 radiation
- [ ] **X7** Break and re-place a casing: contents, damage and rate limit kept. TODO: M10 Fission

Meltdown and waste overflow are in section 8 (throwaway world).

### 4e. Pellets, SPS, Antiprotonic Nucleosynthesizer

Source: [w5-nuclear-chain.md](sessions/w5-nuclear-chain.md). Gives:

```
/give @s mekanism:pellet_polonium 64
/give @s mekanism:pellet_plutonium 16
/give @s mekanism:pellet_antimatter 4
/give @s mekanism:reprocessed_fissile_fragment 4
/give @s mekanism:sps_casing 128
/give @s mekanism:sps_port 4
/give @s mekanism:supercharged_coil 2
/give @s mekanism:antiprotonic_nucleosynthesizer
/give @s mekanism:debug_radioactive_source
```

- [ ] **P1 ★** Crafting/recipe book: SPS Casing, SPS Port, Supercharged Coil (needs `mekanism:laser`), Antiprotonic Nucleosynthesizer, Fusion Reactor Frame (`#c:pellets/polonium`), Hyper-Dense/Time-Dilating/Supermassive QIO drives craft. TODO: M10 pellets, M12 Frame
- [ ] **P2 ★** Chain: debug radioactive source next to a Chemical Tank (nuclear waste), waste into an Isotopic Centrifuge (10 mB waste -> 1 mB plutonium) and a Solar Neutron Activator (10 mB -> 1 mB polonium); Pressurized Reaction Chamber with fluorite dust (`/give @s mekanism:dust_fluorite 4`), 1,000 mB water and 1,000 mB plutonium (or polonium), 100 ticks: one pellet + 1,000 mB spent nuclear waste. Shortcut: Supply rig with `mekanism:chemical/plutonium`. TODO: M10 pellets
- [ ] **P3** Plutonium pellet in the Chemical Injection Chamber with salt (hydrogen chloride): 4 fragments; a fragment in the Chemical Oxidizer: 2,000 mB fissile fuel. TODO: M10 fuel chain
- [ ] **P4 ★** SPS 7x7x7, new area, origin `~2 ~ ~2`. The cut corners take any block (`sps.rs` `ALLOWED_GRID`), so a full hollow cube works:
  ```
  /fill ~2 ~ ~2 ~8 ~6 ~8 mekanism:sps_casing hollow
  /setblock ~2 ~3 ~5 mekanism:sps_port
  /setblock ~3 ~3 ~5 mekanism:supercharged_coil
  /setblock ~8 ~3 ~5 mekanism:sps_port
  /setblock ~7 ~3 ~5 mekanism:supercharged_coil
  /setblock ~5 ~6 ~5 mekanism:sps_port
  /setblock ~5 ~3 ~2 mekanism:sps_port
  ```
  Ports: `~2 ~3 ~5` and `~8 ~3 ~5` energy (coil behind), `~5 ~6 ~5` (roof) polonium in, `~5 ~3 ~2` (north) antimatter out. Expected: casing screen "formed" (a coil placed into a finished shell can take up to 200 ticks), coils turn toward their ports. Remove a port: not formed. A coil not behind a port blocks forming ("a coil is not connected to a port"). TODO: M10 SPS
- [ ] **P5 ★** Energy: `/setblock ~1 ~3 ~5 mekanism:creative_energy_cube[facing=east]` and `/setblock ~9 ~3 ~5 mekanism:creative_energy_cube[facing=west]` (fronts on the coil ports; if they do not charge, turn them with the Configurator). Polonium: `/setblock ~5 ~7 ~5 mekanism:basic_pressurized_tube`, `/setblock ~5 ~8 ~5 mekanism:creative_chemical_tank` + `/data merge block ~5 ~8 ~5 {fluids:[{Fluid:"mekanism:chemical/polonium",Amount:1000}]}`, auto-eject down. Output: port `~5 ~3 ~2` to output (screen button, model changes), `/setblock ~5 ~3 ~1 mekanism:basic_chemical_tank`. Expected: progress rises; 1,000 mB polonium + 1,000,000,000 FE -> 1 mB antimatter, which arrives in the tank at `~5 ~3 ~1`. The roof port (no coil) passes no energy. TODO: M10 SPS
- [ ] **P6** Break and rebuild the SPS: tanks and progress survive. TODO: M10 SPS
- [ ] **P7** Antimatter: Chemical Crystallizer 1,000 mB -> Antimatter Pellet; pellet in the Oxidizer -> 1,000 mB antimatter. TODO: M10 pellets
- [ ] **P8 ★** Nucleosynthesizer (Energy rig): antimatter by tube, coal in slot 0: diamond after 1,000 ticks at 15 FE/t, 4 mB antimatter used at the end. Speed/energy upgrades stay in the upgrade slot without effect; muffling silences it. TODO: M10 Nucleosynthesizer

### 4f. Lasers and Fusion Reactor

Source: [w5-fusion-lasers.md](sessions/w5-fusion-lasers.md). `/give @s mekanism:laser 4`, `/give @s mekanism:laser_amplifier 2`, `/give @s mekanism:laser_tractor_beam`.

- [ ] **U1** Craft or give the three; place facing each of the six ways. Right click on a Laser opens nothing. TODO: M10 Lasers
- [ ] **U2 ★** Laser powered by cables (20 FE/t, buffer 80 FE): `active` while firing; digs stone in about 7,500 ticks (150,000 FE); bedrock never; a mob in the beam takes damage and burns. `/tick rate 1000` speeds this up. TODO: M10 Lasers
- [ ] **U3** Laser into an amplifier: it fills (buffer 5,000,000 FE); min/max/delay on its screen; redstone control High stops it without a signal; output Entity Detection gives 15 while a mob stands in its beam; Energy Contents follows the buffer. TODO: M10 Lasers
- [ ] **U4** Amplifier into a tractor beam aimed at a block: drops land in its 27 slots; dropped items in the beam are taken; a hopper below pulls them out. TODO: M10 Lasers
- [ ] **U5 ★** Fusion Reactor, new area, origin `~2 ~ ~2`. The ignored cells of each face take any block (session doc "Structure"), so a full frame shell works; members go on the 5 casing cells of a face (centre and its 4 neighbours):
  ```
  /fill ~2 ~ ~2 ~6 ~4 ~6 mekanismgenerators:fusion_reactor_frame hollow
  /setblock ~4 ~4 ~4 mekanismgenerators:fusion_reactor_controller
  /setblock ~2 ~2 ~4 mekanismgenerators:fusion_reactor_port
  /setblock ~6 ~2 ~4 mekanismgenerators:fusion_reactor_port
  /setblock ~4 ~2 ~2 mekanismgenerators:fusion_reactor_port
  /setblock ~4 ~2 ~6 mekanismgenerators:fusion_reactor_port
  /setblock ~5 ~2 ~2 mekanismgenerators:fusion_reactor_logic_adapter
  /setblock ~4 ~3 ~6 mekanismgenerators:laser_focus_matrix
  /setblock ~4 ~ ~4 mekanismgenerators:reactor_glass
  ```
  Ports: `~2 ~2 ~4` (west) deuterium in: tube `~1 ~2 ~4`, creative chemical tank `~1 ~3 ~4` with `mekanism:chemical/deuterium`; `~6 ~2 ~4` (east) tritium in: tube `~7 ~2 ~4`, tank `~7 ~3 ~4` with `mekanism:chemical/tritium`; `~4 ~2 ~2` (north) water in: pipe `~4 ~2 ~1`, creative fluid tank `~4 ~3 ~1`; `~4 ~2 ~6` (south) output: `/setblock ~4 ~2 ~7 mekanism:basic_energy_cube`. Adapter `~5 ~2 ~2`: lamp at `~5 ~2 ~1`. Expected: all members `formed`, the controller lights up (`active`). If the full shell is refused, build only the frame grid of the session doc ("Structure"). TODO: M10 Fusion
- [ ] **U6** Hohlraum: `/give @s mekanismgenerators:hohlraum`, right click a Chemical Tank holding D-T fuel (`mekanism:chemical/fusion_fuel`): fills with 10 mB. Only a Hohlraum fits the controller's slot. TODO: M10 Fusion
- [ ] **U7 ★** Deuterium and tritium feeds on (west and east ports, input mode); rate buttons -10/-2/+2/+10 change the injection rate (even, default 2). Creative right click on the Laser Focus Matrix (plasma to 1e9 K) with the Hohlraum in: the Hohlraum is used up and the reactor burns; energy rises; the port at `~4 ~2 ~6` in output mode (screen button) feeds the cube at `~4 ~2 ~7`. Laser ignition (about 1e9 FE in a short time) is optional. TODO: M10 Fusion
- [ ] **U8** Water feed on (north port): replace the cube at `~4 ~2 ~7` with `mekanism:basic_chemical_tank`; steam comes out of the output-mode port into it. TODO: M10 Fusion
- [ ] **U9** Logic adapter Ready/Capacity/Depleted give redstone at the right times (lamp at `~5 ~2 ~1`); breaking it or the reactor stops it. TODO: M10 Fusion
- [ ] **U10** Break a frame: the reactor dissolves; rebuild: the state comes back. TODO: M10 Fusion

## 5. Logistics (session 1, `W6Base`)

Source: [w5-logistics.md](sessions/w5-logistics.md) §7, Entangloporter: `CHANGELOG.md` "Wave 5 review fixes", `entangloporter.rs` header.

Gives: `/give @s mekanism:logistical_sorter 2`, `/give @s mekanism:basic_logistical_transporter 32`, `/give @s mekanism:configuration_card`, `/give @s mekanism:network_reader`, `/give @s mekanism:chargepad`, `/give @s mekanism:quantum_entangloporter 3`.

- [ ] **L1** Crafting: Logistical Sorter, Configuration Card, Network Reader, Chargepad craft; the Security Desk recipe appears too. TODO: M07 Sorter, M07 Card and Reader, M08 Chargepad
- [ ] **L2 ★** Sorter: chest behind it, transporter line in front to two chests, auto-eject on: items go out every half second (10 ticks); the sorter shows its active model while sending. TODO: M07 Sorter
- [ ] **L3** Filters: +Item with an iron ingot on the cursor: only iron goes out; a second filter (+Mod `minecraft`) and the up/down buttons change which wins. +Tag with an ingot, click the label to cycle its tags. Size mode 4..8: 3 items in the chest, nothing goes; 10 items, 8 go. TODO: M07 Sorter
- [ ] **L4** Round robin with two destination chests: alternating stacks. Redstone mode High: no sends without a signal. Sorter in front of a plain chest (no transporter): items are inserted. TODO: M07 Sorter
- [ ] **L5 ★** Card: sneak + click a configured Crusher (side config from M6, a redstone mode), click another Crusher (same config and mode), click `mekanism:elite_crushing_factory` (accepted, "Injected"), click an Enrichment Chamber (red "Unequal"), sneak + use in the air (cleared, plain model). On sorters: filters copied. TODO: M07 Card and Reader
- [ ] **L6 ★** Reader on the E1 cable line, on the F7 pipe with water, on the Energy Cube (connected sides): prints transmitters, acceptors, stored, capacity. TODO: M07 Card and Reader
- [ ] **L7 ★** Chargepad (Energy rig): stand on it with a discharged Energy Tablet or Atomic Disassembler: it charges (up to 1,024 FE per tick, buffer 4,096 FE), pressure plate clicks on start and stop; step off, it stops. Charge the Electric Bow for G1 here. TODO: M08 Chargepad
- [ ] **L8 ★** Entangloporter, chunk unload without duplication (re-test after `e121476`). Base: E1 and E2 on channel 1, nothing attached. `/tp @s ~600 ~ ~600`, place E3 on channel 1, put 10 diamonds into E3's slot (screen), `/tp` back to the base (E3's chunk unloads with its window). Save and quit, restart. At the base: hopper under E2 into chest A, wait 10 s, count A. Then `/tp` to E3, hopper under E3 into chest B, wait 10 s, count B; `/tp` back, wait 10 s, count A again. Expected: A + B = exactly 10 diamonds; more than 10 is the duplication bug. Repeat once with 1,000 mB water and with hydrogen (Gauge Dropper or a tank under the hopper's place); also run WAVE3 B4.1 to B4.3 here. TODO: M08 Entangloporter

## 6. Gear and items (session 2)

- [ ] **G1 ★** Electric Bow ([w4-bow-tnt-hooks.md](sessions/w4-bow-tnt-hooks.md) 1 to 5), survival, charged, `/give @s minecraft:arrow 16`: right click draws with the bow pose; release after about 1 s shoots (crit particles at full draw); one arrow and 120 FE gone. A 2-tick tap shoots nothing. No arrows: no shot, no energy used. Below 120 FE: no shot, arrow stays. Sneak + right click "fire mode on": next arrow burns, sets the target on fire, 1,200 FE per shot. Creative: shoots without arrows or energy; arrow cannot be picked up. Survival arrows can be picked up. TODO: M11 Electric Bow
- [ ] **G2 ★** HDPE chain ([w3-hdpe-plastic.md](sessions/w3-hdpe-plastic.md)): substrate + ethene + oxygen in the Pressurized Reaction Chamber gives `mekanism:hdpe_pellet`; 3 pellets in the Enrichment Chamber give 1 `mekanism:hdpe_sheet`; 2x2 pellets give `mekanism:hdpe_rod`; 2 rods give `mekanism:hdpe_stick`. Pigment Mixer and Solar Neutron Activator recipes show and craft. Names: uncommon yellow, elytra epic purple. TODO: M06 HDPE
- [ ] **G3 ★** `/give @s mekanism:hdpe_elytra` (or craft it): wear in the chest slot, glide like an elytra with firework boost; wings use the HDPE texture; durability 648 drops while gliding; at 1 left it stops gliding and shows the broken model; repair with an HDPE Sheet in the anvil; Unbreaking/Mending apply. TODO: M11 Elytra
- [ ] **G4** Languages ([w3-content-parity.md](sessions/w3-content-parity.md) 1, 2): English names unchanged ("Speed Upgrade"); German, French, Chinese (Simplified) show translated names; untranslated keys fall back to English, not the raw key. TODO: M02 assets
- [ ] **G5** Radiation tags (w3-content-parity 4): near a radioactive source with a shield raised you still take damage; no knockback from radiation damage. Run in section 8's world. TODO: M02 assets

## 7. Tools and Additions (session 2)

Source: [w5-entities-paxel.md](sessions/w5-entities-paxel.md), [w3-hdpe-plastic.md](sessions/w3-hdpe-plastic.md). Needs `mekanismtools` and `mekanismadditions`.

- [ ] **A1 ★** `/give @s mekanismtools:iron_paxel`: right click grass, dirt, podzol, coarse dirt, mycelium, rooted dirt from the top or a side: dirt path, shovel sound, 1 durability gone. With a block above or from below: nothing. On a log: stripped. Creative: no damage. TODO: M12 Paxel
- [ ] **A2** Tooltip "HP: 500" on the iron paxel (2 x 250), drops when damaged; `/give @s mekanismtools:steel_helmet` has an HP line too; a vanilla iron pickaxe has none. TODO: M12 Paxel
- [ ] **A3** Hard difficulty, many `/summon minecraft:zombie` a few ticks apart: about 10 % with Mekanism armour from boots up (at low regional difficulty the chance drops to 0), rarely a Mekanism sword, spear or shovel. Piglins only Refined Glowstone armour. Wither skeletons and drowned never. TODO: M12 Paxel
- [ ] **A4 ★** `/give @s mekanismadditions:walkie_talkie`: tooltip "off" (red), "Channel: 1", "Voice server disabled.". Sneak + right click: on, model channel 1. Right click: action bar "Channel changed to: 2"; eight clicks wrap back to 2. Sneak + right click: off. Same in the off hand. Crafts from osmium ingot, steel ingots, basic circuit. TODO: M12 Walkie
- [ ] **A5** `/summon mekanismadditions:baby_creeper` fails; no balloons, no spawn eggs (not built, expected). TODO: M12 Walkie
- [ ] **A6 ★** Crafting: 4 `mekanism:hdpe_sheet` + black dye: 4 `mekanismadditions:black_plastic`; 8 sheets + dye: 8 `mekanismadditions:black_plastic_transparent`; panes, sheets, dye, glowstone dust: 2 Glow Panels (light 15). Also run WAVE3 A7.1, A7.2, A7.5 here. TODO: M12 Plastic recipes

## 8. Destructive checks (session 2, throwaway world `W6Boom`)

**Warning:** radiation lasts hours and spreads up to 80 blocks; explosions break the area. Use a separate world. Radiation reset: close the game and delete `<world>/mekanism_horizon/radiation.txt`. Carry `/give @s mekanism:geiger_counter`.

- [ ] **D1 ★** Obsidian TNT ([w4-bow-tnt-hooks.md](sessions/w4-bow-tnt-hooks.md) 6, 7): `/give @s mekanismadditions:obsidian_tnt 4`, flint and steel: 5 s fuse, crater clearly larger than vanilla TNT (radius 12); the primed block looks like obsidian TNT. Redstone and fire: same. Next to exploding TNT: chain with a short fuse, radius 12. Vanilla TNT beside it still has 4 s and radius 4. TODO: M12 Obsidian TNT
- [ ] **D2 ★** Radiation release on any removal (w4-bow-tnt-hooks 8): `/setblock ~1 ~ ~ mekanism:debug_radioactive_source`, `/setblock ~2 ~ ~ mekanism:basic_chemical_tank` (fills with nuclear waste). Blow the tank up with TNT: the Geiger Counter shows radiation at its place. Again with `/setblock ~2 ~ ~ minecraft:air`: same. Breaking by hand: radiation once (not double), the dropped tank is empty. TODO: M10 radiation
- [ ] **D3** Fission waste overflow: rebuild the 4d reactor here with its commands and feeds, but `/setblock ~4 ~2 ~2 mekanismgenerators:fission_reactor_casing` instead of the Output Waste port; keep burning until the waste tank is full: radiation is released at the centre. TODO: M10 Fission
- [ ] **D4 ★** Meltdown: the 4d reactor rebuilt here with the fuel feed only (no coolant feed), rate at max (2 mB/t), activate. Damage climbs past 100 %, then one or more explosions (expect about 1 to 3) within 5 s at random reactor blocks, radiation around it; then damage 75 %, reactor off. Rebuild: no new explosions. TODO: M10 Fission

## 9. Restart sweep (once per session, at the end)

One save-and-quit covers the persistence checks of all groups. Before quitting, note the values named here (`/data get block` or the screens).

- [ ] **R1 ★** Session 1, after sections 1 to 5, with everything loaded: `/tp @s ~3000 ~ ~3000`, wait 5 s, back; then save and quit (`horizon-ctl quit`), restart, open `W6Base`. Expected: cable stored energy (E4 total unchanged), pipe and tube amounts (F7, F8), side configs and eject flags (M2 to M4; a pipe connected before follows the config), Assemblicator in auto mode keeps progress, mode and stock control (M14), sorter filters, settings and items in transit (L2 to L4), Card contents, Chargepad buffer, Entangloporter totals (L8). TODO: M03 cables, M06 pipes, M05 machines I/O, M05 Assemblicator, M07 Sorter
- [ ] **R2 ★** Session 2, after section 4: the same `/tp` and restart in `W6Reactors`. Expected: turbine steam, energy and dump mode; fission contents, damage and rate limit; SPS tanks and progress; fusion plasma, tanks, rate; amplifier settings and tractor beam contents. TODO: M09 Turbine, M10 Fission, M10 SPS, M10 Fusion, M10 Lasers

## 10. Multiplayer (optional, LAN)

Run with WAVE3 world F.

- [ ] **LAN1** A second player sees placed mod fluids and bucket colours ([w4-mod-fluids.md](sessions/w4-mod-fluids.md) 12) and the same `I/O` panel state after a change ([w4-sided-io.md](sessions/w4-sided-io.md) 8). TODO: M06 fluids, M05 machines I/O

---

## Superseded WAVE3 steps

[INGAME_CHECKLIST_WAVE3.md](INGAME_CHECKLIST_WAVE3.md) was written at `82d7108` (07.12.2026, pin `fdc87ae`). Use these instead:

| WAVE3 step | Why | Use |
|---|---|---|
| 0.1 to 0.4 (build) | Native code is compiled now; one native package; pin `11cd4438` | S0.1 to S0.3 |
| A1.4 "only with step 0.1" | The smelter reads `minecraft:smelting` directly (Wave 4) | M9 |
| A7.3 "right-click does nothing" (Turbine Valve/Vent, Fission Port, Logic Adapters, Fusion Controller/Port) | These blocks work since Waves 4 and 5 | 4b, 4d, 4f |
| B1.1 to B1.4 (per-block cables) | Cables form networks (Wave 5) | E1 to E6 |
| B3 expected rates | Pipes and tubes are networks; pull rates per tier | F7, F9 |
| C1.5 "no mod-fluid buckets" | `mekanism:brine_bucket` exists (Wave 4) | B1 note |

## TEST_MATRIX part 2 rows

[TEST_MATRIX.md](TEST_MATRIX.md) part 2 ("Block entities: break, chunk unload, restart, multiplayer") rows this list covers:

| Part 2 row | Checks |
|---|---|
| Energy Cubes | M6, M8 (break with energy), R1 (side config after restart, open since M01) |
| Fluid / Chemical Tanks | F6, M8 (Wrench keeps contents), D2 (break releases radiation) |
| Energized Smelter | M9, R1 |
| Electric Pump, Fluidic Plenisher | F3, F6 |
| Machines (all processing rows) | S0.6 (old world), M1 to M8, R1 |
| Universal Cables | E2 (break), E5 (chunk unload), R1 (restart) |
| Mechanical Pipes, Pressurized Tubes | F7, F8, R1 |
| Thermodynamic Conductors | E8 |
| Thermal Evaporation Plant, Thermoelectric Boiler | B1 (WAVE3 C1, C2, C5) |
| Quantum Entangloporter | L8 (chunk unload re-test: the 18.11 "ok" predates `e121476`), R1 |
| Radioactive Waste Barrel | D2 (with WAVE3 D) |
| Multiplayer column | LAN1 (with WAVE3 F8) |

No row yet (Wave 3 to 5 block entities): Formulaic Assemblicator, Industrial Turbine, Fission Reactor, Fusion Reactor, SPS, Antiprotonic Nucleosynthesizer, Laser, Laser Amplifier, Laser Tractor Beam, Logistical Sorter, Chargepad. Their break/restart checks are T6, X7, U10, P6, P8, U4, L2, L7 and R1, R2.

## TODO keys

| Key | `TODO.md` item (first words) | Confirming checks (★) |
|---|---|---|
| M00 pin | M00 "Move the Horizon pin from `fdc87ae`..." | S0.3, S0.5, S0.6 |
| M02 assets | M02 "Integrate original textures, models, blockstates..." (Wave 3 content parity) | S0.4, M10, G2, G4 |
| M03 cables | M03 "Universal Cables (four tiers)..." | E1, E6, R1 |
| M03 load test | M03 "Load test: 100+ cables and cubes..." | E4, R1 |
| M05 machines I/O | M05 "Machine inventories, menus, GUI, upgrades, auto-eject, sided I/O..." | M1, M2, R1 |
| M05 Smelter | M05 "Energized Smelter." | M9 |
| M05 Assemblicator | M05 "Formulaic Assemblicator." | M12, M14, R1 |
| M06 fluids | M06 "Fluids: water, steam, brine, lithium..." | F1 |
| M06 pipes | M06 "Mechanical Pipes and Pressurized Tubes" (Wave 5 networks note; item is ticked for the old logic) | F7, R1 |
| M06 conductors | M06 "Thermodynamic Conductors and heat system" (Wave 5 None side; item is ticked) | E8 |
| M06 HDPE | M06 "Pressurized Reaction Chamber, Isotopic Centrifuge, Solar Neutron Activator" and "Nutritional Liquifier, Pigment Extractor, Pigment Mixer..." (ticked; only their Wave 3 HDPE notes are untested) | G2 |
| M07 Configurator | M07 "Configurator: rotate, side selection, redstone modes." | M5 |
| M07 Card and Reader | M07 "Configuration Card and Network Reader." and M11 "... Network Reader ..." | L5, L6 |
| M07 Sorter | M07 "Logistical Sorter and production-ready automation." | L2, R1 |
| M08 Chargepad | M08 "Chargepad." | L7 |
| M08 Entangloporter | M08 "Quantum Entangloporter with energy, items, fluids and chemicals." | L8 |
| M09 Evaporation | M09 "Thermal Evaporation Plant..." | WAVE3 C1 |
| M09 Boiler | M09 "Thermoelectric Boiler..." | WAVE3 C2 |
| M09 Turbine | M09 "Industrial Turbine: rotor, coil, vent..." and M12 Generators "Industrial Turbine, Fission Reactor, Fusion Reactor..." | T1, T3, R2 |
| M10 fuel chain | M10 "Nuclear fuel and uranium/fissile recipe chains." | N1 |
| M10 Fission | M10 "Fission Reactor: casings, ports, logic..." and M12 Generators multiblock item | X1, X3, D4, R2 |
| M10 radiation | M10 "Radiation system, Radioactive Waste Barrel..." (Wave 4 removal hook part) | D2 |
| M10 pellets | M10 "Plutonium, polonium, pellets and their processing." | P1, P2 |
| M10 Fusion | M10 "Fusion Reactor, Hohlraum, fuel, laser ignition." and M12 Generators multiblock item | U5, U7, R2 |
| M10 SPS | M10 "SPS (Supercritical Phase Shifter)..." | P4, P5, R2 |
| M10 Nucleosynthesizer | M10 "Antiprotonic Nucleosynthesizer." | P8 |
| M10 Lasers | M10 "Laser, Laser Amplifier, Laser Tractor Beam." | U2, R2 |
| M11 Electric Bow | M11 "Electric Bow." | G1 |
| M11 Elytra | M11 "HDPE-Reinforced Elytra." | G3 |
| M11 Crafting Formula | M11 "Crafting Formula ..." | M13 |
| M12 Gen fluids | M12 Generators "Chemicals/fluids deuterium, tritium, fusion fuel, bioethanol..." | F4, F5 |
| M12 Frame | M12 Generators "Fusion Reactor Frame is not craftable until..." | P1 |
| M12 Paxel | M12 Tools "Paxel as a shovel..." | A1 |
| M12 Plastic recipes | M12 Additions "Plastic base recipe and Glow Panel recipe." | A6 |
| M12 Obsidian TNT | M12 Additions "Obsidian TNT with radius 12 and fuse time..." | D1 |
| M12 Walkie | M12 Additions "Balloons, Walkie-Talkies, baby mobs..." (Walkie-Talkie part only; the rest is blocked) | A4 |

## Report back

Send one block per game session. One line per check: id, `ok` / `fail` / `skip`, and for `fail` what you saw (numbers, chat text, log line). Screenshots only for `fail`.

```
Session: 1   Date: DD.MM.2026   Native build: native-11cd443-XXXXXXXXXXXX   main: <commit>
S0.1 ok
S0.3 fail  log: "<shortest decisive line>"
E1   ok
E2   fail  halves kept 40,000 and 0 after the break
M9   skip  no data pack
...
Other: <crashes, lag, anything not on the list>
```

A session that reads the report marks a TODO item confirmed only when all its ★ checks above are `ok`; `fail` lines go into `docs/KNOWN_ISSUES.md` or new TODO notes, and every result into `docs/TESTLOG.md` and `docs/TEST_MATRIX.md`.
