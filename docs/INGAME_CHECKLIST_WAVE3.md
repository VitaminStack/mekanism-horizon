# In-game checklist, Wave 3 bundle

Covers every `built` cell of [TEST_MATRIX.md](TEST_MATRIX.md) (matrix 1 by feature steps, matrix 2 by one persistence sweep per world), grouped by test world. State: `main` at `82d7108` (07.12.2026). Expected results come from the session docs in [sessions/](sessions/) and the test plans in [TESTLOG.md](TESTLOG.md); nothing here has been run yet. Steps already accepted on 13.11 and 18.11.2026 are left out.

Tags per step:

- **[ctl]**: every action is a chat command (`/setblock`, `/item replace`, `/tp`, restart) that `horizon-ctl command` can send, and `/data get block ...` reads the result.
- **[ctl+shot]**: like [ctl], but the result is visual (GUI, model): needs a screenshot.
- **[hand]**: needs you: GUI clicks, right-clicks, survival breaking, sound, movement, a second player.

`horizon-ctl`: `%APPDATA%\horizon-launcher\versions\<native>\horizon-ctl.exe state|command|setblock|quit`. Wait for `player.block_pos` in `state` before the first world command (earlier ones crash Horizon).

**Do not move** while running the commands of one world: all `~` coordinates are relative to where you stand. Start on flat ground with about 12 free blocks around you.

Since the pin move and Waves 3 to 5, some steps here are out of date (build section 0, A1.4, A7.3, B1, B3 rates, C1.5): see "Superseded WAVE3 steps" in [INGAME_CHECKLIST_WAVE3-5.md](INGAME_CHECKLIST_WAVE3-5.md), which bundles everything built since Wave 2 and refers back to this list for the Wave 1 and 2 steps.

Write results into `docs/TESTLOG.md` as one table per world (date, build, test, ok/failed), then update the cells in `docs/TEST_MATRIX.md`.

---

## 0. Build (once)

- [ ] **0.1** (Obsolete since Wave 4: the smelter reads `minecraft:smelting` directly, `scripts/gen_smelting.py` is gone, see `docs/sessions/w4-vanilla-recipes.md`.)
- [ ] **0.2** Native build. **Wave 2 native code was never compiled**: expect compile errors on the first run and report them first [hand]:
  ```powershell
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File ".\scripts\Build-Native.ps1" -TrustNativeCode
  ```
- [ ] **0.3** Content build [hand]:
  ```powershell
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File ".\scripts\Build-Content.ps1"
  ```
- [ ] **0.4** Start Horizon; `horizon-mods.txt` has `mod.mekanism:true`, `mod.mekanismgenerators:true`, `mod.mekanismtools:true`, `mod.mekanismadditions:true`. Expected: no loading errors (only the known warning for `mekanism:salt`). [hand]

## Energy rig

The Energy Cube outputs at its front; `facing` names the direction the front points (`cube.rs`, `absolute`). Rig for a machine at `~1 ~ ~Z`:

```
/setblock ~1 ~ ~Z <machine id>
/setblock ~2 ~ ~Z mekanism:creative_energy_cube[facing=west]
```

Unverified: whether `/setblock` with `[facing=west]` and without the place hook gives the cube its default sides (output at the front). If the machine gets no energy, use one of the confirmed ways instead: place the cube by hand 2 blocks in front of you (its front faces you) and the machine into the gap, or rotate the cube with a Configurator (right-click the face toward the machine; confirmed 18.11.2026).

Slot numbers (`machine.rs`, test `slots_keep_their_saved_order`; `factory.rs`, `Factory::slots`): simple machines input `container.0`, output `container.1`, energy slot `container.2`, upgrade input `container.3`. Factories with `p` processes: inputs `0..p-1`, outputs `p..2p-1`, Sawing secondary `2p..3p-1`, shared slot after those.

---

## World A: "W3Machines" (creative, flat)

### A1. Energized Smelter (TESTLOG test plan 30.11.2026), Z = 0

- [ ] **A1.1** Rig with `mekanism:energized_smelter`, open it. Expected: title, input/output slot, energy bar, progress, energy and upgrade slots. [ctl+shot]
- [ ] **A1.2** `/item replace block ~1 ~ ~0 container.0 with mekanism:dust_iron 8`. Expected: 1 iron ingot per 200 ticks in `container.1`, 5 FE/t, lit model while running. [ctl]
- [ ] **A1.3** Smelter sound loops while it runs. [hand]
- [ ] **A1.4** Same with `minecraft:raw_iron 4`, then `minecraft:sand 4`, then `minecraft:cobblestone 4`. Expected: iron ingot, glass, stone (only with step 0.1; without it they stay in the input). [ctl]
- [ ] **A1.5** Same with `mekanism:dust_bronze 4`. Expected: bronze ingot. [ctl]
- [ ] **A1.6** `/item replace block ~1 ~ ~0 container.1 with minecraft:dirt 64`, input iron dust. Expected: pauses, nothing consumed. Then empty the output and `/setblock ~2 ~ ~0 minecraft:air`: stops without energy, nothing consumed. Put the cube back. [ctl]
- [ ] **A1.7** `/item replace block ~1 ~ ~0 container.3 with mekanism:upgrade_speed 8`. Expected: 20 ticks per operation. [ctl]
- [ ] **A1.8** `/give @s mekanism:basic_tier_installer`, right-click the running smelter. Expected: Basic Smelting Factory with 3 processes, items and facing kept. [hand]
- [ ] **A1.9** Rigs at Z = 2, 4, 6 with `mekanism:advanced_smelting_factory`, `mekanism:elite_smelting_factory`, `mekanism:ultimate_smelting_factory`; fill every input with iron dust (`container.0` to `container.p-1`). Expected: 5 / 7 / 9 parallel processes, 200 ticks each. [ctl+shot]

### A2. Factories (`sessions/m07-factories.md`)

- [ ] **A2.1** Rig at Z = 8 with `mekanism:basic_enriching_factory`; `/item replace block ~1 ~ ~8 container.0 with minecraft:iron_ore 1`, same for `container.1` and `container.2`. Expected: 3 progress arrows run, after 10 s one dust each in `container.3..5`. [ctl]
- [ ] **A2.2** `/item replace block ~1 ~ ~8 container.3 with minecraft:dirt 64`, ore in `container.0`. Expected: that process stops, the others run; empty it: continues. [ctl]
- [ ] **A2.3** Energy tooltip shows capacity 30 (Basic Enriching). With little energy only the first processes run. [hand]
- [ ] **A2.4** Rig at Z = 10 with `mekanism:basic_combining_factory`: inputs raw iron, shared slot `container.6` cobblestone. Expected: iron ore; one cobblestone per operation. [ctl]
- [ ] **A2.5** Rigs with `mekanism:basic_compressing_factory` (osmium ingot), `basic_purifying_factory` (flint), `basic_injecting_factory` (salt), `basic_infusing_factory` (coal) in the shared slot. Expected: the tank bar fills, the tooltip shows the amount, the dump button empties it. [hand]
- [ ] **A2.6** Rig at Z = 12 with `mekanism:basic_sawing_factory`, oak logs in `container.0..2`. Expected: planks in `3..5`, sometimes sawdust in `6..8`. [ctl]
- [ ] **A2.7** Rig with `mekanism:ultimate_enriching_factory`, open it. Expected: 9 columns, inventory at x 26, nothing overlaps. [ctl+shot]
- [ ] **A2.8** Hopper above the Basic Enriching Factory (`/setblock ~1 ~1 ~8 minecraft:hopper`, `/item replace block ~1 ~1 ~8 container.0 with minecraft:iron_ore 16`). Expected: inputs fill. A hopper below empties the outputs. [ctl]
- [ ] **A2.9** Tier Installer chain on an Enrichment Chamber with items: `/give @s mekanism:basic_tier_installer`, then `advanced_`, `elite_`, `ultimate_tier_installer` on the factory. Expected: contents, energy, progress kept each time; a wrong tier is ignored; Ultimate stays Ultimate. Count items before and after: nothing duplicated or lost. [hand]
- [ ] **A2.10** Factory loop sound plays only while working. [hand]

### A3. Machine framework leftovers (`sessions/m07-machine-framework.md`)

- [ ] **A3.1** Rig at Z = 14 with `mekanism:enrichment_chamber`; `/item replace block ~1 ~ ~14 container.3 with mekanism:upgrade_energy 8`. Expected: capacity and usage change as in the tooltip. Clicking `E` moves one upgrade to the output. [hand]
- [ ] **A3.2** Rig at Z = 16 with `mekanism:crusher`, cobblestone in, `container.3` with `mekanism:upgrade_muffling 1`. Expected: silent; remove it: sound back. [hand]
- [ ] **A3.3** Enrichment Chamber: button `RS:` to High, `/setblock ~1 ~1 ~14 minecraft:redstone_block` on and `minecraft:air` off. Expected: High runs only with signal, Low only without, Pulse one operation tick per edge. [hand]
- [ ] **A3.4** Restart: redstone mode stays. [ctl]
- [ ] **A3.5** Shift-click an upgrade and an Energy Tablet from the inventory. Expected: they land in the upgrade/energy slot (known gap: shift-click into these slots may be missing). [hand]

### A4. GUIs never checked (screenshot each, look for overlap)

- [ ] **A4.1** Rig each and open it: `mekanism:crusher`, `mekanism:precision_sawmill`, `mekanism:combiner`, `mekanism:chemical_injection_chamber`, `mekanism:isotopic_centrifuge`, `mekanism:nutritional_liquifier`, `mekanism:pigment_extractor`, `mekanism:pigment_mixer`, `mekanism:electric_pump`, `mekanism:digital_miner`, `mekanismgenerators:bio_generator`, `mekanismgenerators:advanced_solar_generator`. [ctl+shot]

### A5. Untested edge cases from earlier rounds

- [ ] **A5.1** Pressurized Reaction Chamber without energy (remove the cube mid-run). Expected per TESTLOG plan: progress reset, energy not consumed. Inputs via `/data merge` as in the M06 runs. [hand]
- [ ] **A5.2** Isotopic Centrifuge without energy and with a full output. Expected: stops. [hand]
- [ ] **A5.3** Solar Neutron Activator in a desert and a jungle. Expected: rate by biome factor. [hand]

### A6. Seismic Vibrator and Reader (`sessions/m08-seismic-security.md`)

- [ ] **A6.1** `/give @s mekanism:seismic_vibrator`, place **by hand**. Expected: top bounding block appears; under a ceiling it drops as an item. [hand]
- [ ] **A6.2** Creative cube with its front on the vibrator. Expected: screen "Vibrating", energy at most 20 FE; without energy "Idle". [ctl+shot]
- [ ] **A6.3** `/give @s mekanism:seismic_reader`, right-click in the same chunk. Expected: chat shows the column from your feet down plus counts. In another chunk or with the vibrator off: "No vibrations detected". [hand]
- [ ] **A6.4** Break top or bottom: both go; survival drops one vibrator, creative none. [hand]

### A7. Content and chain leftovers

- [ ] **A7.1** Recolor 4 red Plastic blocks with a dye at the crafting table (`/give @s mekanismadditions:red_plastic 4`, `/give @s minecraft:blue_dye`). Expected: 4 blue Plastic (`sessions/m12-content-parity.md` 1). [hand]
- [ ] **A7.2** Painting Machine: Plastic block + 64 mB pigment gives a colored block; Pigment Extractor: a colored Plastic block gives 48 mB pigment (`m12-content-parity.md` 2, 3). [hand]
- [ ] **A7.3** Craft, place, break Turbine Valve, Turbine Vent, Fission Reactor Port, Logic Adapters, Fusion Reactor Controller/Port. Expected: model, drop with a pickaxe, right-click does nothing (`m12-content-parity.md` 6, 7). [hand]
- [ ] **A7.4** Elite/Ultimate circuits and Reinforced/Atomic Alloy chain: Crusher (obsidian/diamond to dust), Enrichment Chamber (Enriched Diamond/Refined Obsidian), Metallurgic Infuser (TODO M02). [hand]
- [ ] **A7.5** Glow Panel hitbox (fixed in `0cd5d54`, not rechecked; TESTLOG W1): `/give @s mekanismadditions:white_glow_panel`, place, outline matches the panel. [hand]

### A8. Persistence sweep, world A (matrix 2: break, chunk unload, restart)

Setup: one rig per block below in a row at Z = 20 (X = 1, 4, 7, ... so they do not touch), each with a half-finished job or some content. Note items, tanks and energy with `/data get block`.

- Machines: `mekanism:metallurgic_infuser`, `mekanism:enrichment_chamber`, `mekanism:crusher`, `mekanism:precision_sawmill`, `mekanism:osmium_compressor`, `mekanism:combiner`, `mekanism:purification_chamber`, `mekanism:chemical_injection_chamber`, `mekanism:chemical_oxidizer`, `mekanism:chemical_infuser`, `mekanism:electrolytic_separator`, `mekanism:rotary_condensentrator`, `mekanism:chemical_dissolution_chamber`, `mekanism:chemical_washer`, `mekanism:chemical_crystallizer`, `mekanism:pressurized_reaction_chamber`, `mekanism:isotopic_centrifuge`, `mekanism:solar_neutron_activator`, `mekanism:nutritional_liquifier`, `mekanism:pigment_extractor`, `mekanism:pigment_mixer`, `mekanism:painting_machine`, `mekanism:electric_pump`, `mekanism:fluidic_plenisher`, `mekanism:energized_smelter`, `mekanism:basic_enriching_factory`.
- Generators: `mekanismgenerators:heat_generator`, `mekanismgenerators:solar_generator`, `mekanismgenerators:bio_generator`, `mekanismgenerators:gas_burning_generator`, plus `wind_generator` and `advanced_solar_generator` placed by hand (bounding blocks).
- Storage and special: `mekanism:basic_fluid_tank`, `mekanism:basic_chemical_tank`, `mekanism:basic_bin`, `mekanism:personal_chest`, `mekanism:personal_barrel` (by hand: owner), `mekanism:teleporter`, `mekanism:oredictionificator`, `mekanism:digital_miner` (by hand: bounding blocks).

Steps:

- [ ] **A8.1** `/tp @s ~3000 ~ ~3000`, wait 5 s, `/tp @s ~-3000 ~ ~-3000`. Expected: all values as before. [ctl]
- [ ] **A8.2** Save and quit (`horizon-ctl quit`), restart, open the world. Expected: all values as before; Energy Cube side setting kept (open since M01). [ctl]
- [ ] **A8.3** Survival, iron pickaxe: break each one. Expected: block drops, slot items drop, nothing duplicated; tanks/bins/cubes keep contents on the item. Known: Metallurgic Infuser loses infuse and energy, upgrades are lost on break. [hand]

---

## World B: "W3Logistics" (creative, flat)

### B1. Generator, cable, cube (TODO M03/M04 chain)

- [ ] **B1.1** `/time set noon`, `/setblock ~2 ~1 ~ mekanismgenerators:solar_generator`, `/setblock ~2 ~ ~ mekanism:basic_universal_cable`, `/setblock ~3 ~ ~ mekanism:basic_energy_cube`. Expected: the cube charges (`/data get block ~3 ~ ~`). Known: no arm toward the generator. [ctl]
- [ ] **B1.2** `/setblock ~3 ~ ~-1 mekanism:enrichment_chamber` (at the cube's default front, north), `/item replace block ~3 ~ ~-1 container.0 with minecraft:iron_ore 8`. Expected: it runs on that energy. [ctl]
- [ ] **B1.3** `/setblock ~2 ~ ~ mekanism:advanced_universal_cable`. Expected: higher throughput than Basic (Basic holds 8,000). [ctl]
- [ ] **B1.4** `/setblock ~2 ~ ~ minecraft:air`, then the cable again. Expected: no error. [ctl]

### B2. Transporters (`sessions/m08-cables-transport.md`)

- [ ] **B2.1** Chest A, `mekanism:basic_logistical_transporter`, chest B in a line. Sneak + right-click (empty hand) the transporter side toward A until "Pull". Expected: items move to B, 1 item per 10 ticks. [hand]
- [ ] **B2.2** Same with `mekanism:ultimate_logistical_transporter`: clearly faster. [hand]
- [ ] **B2.3** B full: items go to a second chest; nothing lost. [hand]
- [ ] **B2.4** `mekanism:restrictive_transporter` in one branch: used only if there is no other path. [hand]
- [ ] **B2.5** `mekanism:diversion_transporter`, right-click a side to High: blocks without redstone, opens with a `minecraft:redstone_block` next to it. [hand]
- [ ] **B2.6** Hopper above a transporter: `/setblock` the hopper, `/item replace block <hopper> container.0 with minecraft:cobblestone 16`. Expected: items enter the transporter. [ctl]
- [ ] **B2.7** Break a transporter with items (survival): items fall out. [hand]

### B3. Pipes and tubes, higher tiers (TESTLOG "M06 acceptance", not tested row)

- [ ] **B3.1** Creative Fluid Tank with water, auto-eject down, `mekanism:advanced_mechanical_pipe` chain into a Basic Fluid Tank; repeat with `elite_` and `ultimate_`. Expected rates: 1,000 / 8,000 / 32,000 mB/t. [hand]
- [ ] **B3.2** `mekanism:basic_pressurized_tube` chain with hydrogen (`mekanism:debug_chemical_source` next to a Chemical Tank, auto-eject down onto the tube) into a second Chemical Tank. [hand]
- [ ] **B3.3** Separator output into an adjacent pipe/tube that forwards to a tank. [hand]
- [ ] **B3.4** `mekanism:basic_thermodynamic_conductor` chain from a Heat Generator: Advanced to Ultimate tiers lose less heat to the air. [hand]

### B4. Quantum Entangloporter, fluids and chemicals (TESTLOG W1, not tested row)

- [ ] **B4.1** `/give @s mekanism:quantum_entangloporter 2`, both on the same channel (GUI). Basic Fluid Tank with water (2 water buckets), auto-eject down onto E1. Expected (`sessions/m08-teleport-frequency.md` 7): the water is shared with E2. Note how you read it at E2 (for example a Gauge Dropper, which works on machine tanks). [hand]
- [ ] **B4.2** Same with hydrogen from `mekanism:debug_chemical_source` via a Chemical Tank above E1. [hand]
- [ ] **B4.3** E2 in the Nether. Not tested in W1; note what happens. [hand]

### B5. QIO (`sessions/m08-qio.md`)

Give all: `/give @s mekanism:qio_drive_array`, `/give @s mekanism:qio_dashboard`, `/give @s mekanism:qio_importer`, `/give @s mekanism:qio_exporter`, `/give @s mekanism:qio_redstone_adapter`, `/give @s mekanism:qio_drive_base`.

- [ ] **B5.1** Drive Array: channel 1, Set. Expected: online model. Insert the Base drive: `Items: 0 / 16k`, `Types: 0 / 128`. [hand]
- [ ] **B5.2** Dashboard on channel 1: put 64 cobblestone in a slot. Expected: Drive Array shows 64 items; taking it out lowers the count. More than 27 types: page `>`. [hand]
- [ ] **B5.3** Take the drive out and back in (or into a second array): items still there. Break the array: drive drops with contents. [hand]
- [ ] **B5.4** Importer placed while looking at a chest (its back on the chest), channel 1: chest empties at 64 items per half second. Filter item: only that item. [hand]
- [ ] **B5.5** Exporter on another chest: no filter = nothing; "Without filter: On" or a filter item = items arrive. Full chest: nothing lost. [hand]
- [ ] **B5.6** Redstone Adapter, cobblestone in its slot, threshold 64: a lamp next to it lights at 64 or more stored, goes off below; Invert flips it. [hand]
- [ ] **B5.7** A few hundred item types on one drive, drive out and back in: counts unchanged. [hand]

### B6. Persistence sweep, world B

- [ ] **B6.1** With cables, transporters (items in transit), pipes, tubes, conductors (warm), Entangloporters and QIO blocks loaded: `/tp @s ~3000 ~ ~3000`, wait 5 s, back. Expected: contents unchanged (`/data get block`), items keep moving. [ctl]
- [ ] **B6.2** Restart. Expected: the same; QIO drives, filters, threshold and bindings stay. [ctl]
- [ ] **B6.3** Survival: break one cable, pipe, tube, conductor and QIO block each. Expected: block drops, nothing duplicated. [hand]

---

## World C: "W3Multiblocks" (creative, flat)

Structures form within about 10 s (polling). Water feed: Basic Fluid Tank with 2 water buckets, auto-eject down (GUI), `mekanism:basic_mechanical_pipe` below it, touching the valve.

`/fill ... hollow` is vanilla syntax but not used in any earlier test here. If Horizon refuses it, build the shell by hand.

### C1. Thermal Evaporation Plant, 4x4x3 (`sessions/m09-thermal-evaporation.md`)

```
/fill ~1 ~ ~1 ~4 ~2 ~4 mekanism:thermal_evaporation_block hollow
/fill ~2 ~2 ~2 ~3 ~2 ~3 minecraft:air
/setblock ~2 ~1 ~1 mekanism:thermal_evaporation_controller
/setblock ~3 ~1 ~1 mekanism:thermal_evaporation_valve
```

- [ ] **C1.1** Expected: controller `active` (lit front), screen "Height: 3". [ctl+shot]
- [ ] **C1.2** Water feed into the valve. Expected: input gauge rises (capacity 768 B); without heat temperature = biome (~300 K), production 0. [hand]
- [ ] **C1.3** Four `mekanismgenerators:advanced_solar_generator` by hand on the top corners, noon. Expected: temperature climbs, brine in the output gauge. [hand]
- [ ] **C1.4** Heat Generator with lava, `mekanism:basic_thermodynamic_conductor` touching a plant block. Expected: temperature rises. [hand]
- [ ] **C1.5** Brine as input (no mod-fluid buckets: `/data merge` on the valve as in the M06 runs, or a Separator chain). Expected: liquid lithium. [hand]
- [ ] **C1.6** `/setblock ~1 ~1 ~2 minecraft:air`: dissolves; `/setblock ~1 ~1 ~2 mekanism:thermal_evaporation_block`: forms with the contents. [ctl]
- [ ] **C1.7** Invalid: `/setblock ~2 ~2 ~2 mekanism:thermal_evaporation_block` (block in the top inside). Expected: no formation; `air` again: forms. [ctl]

### C2. Thermoelectric Boiler, smallest 3x4x3 (`sessions/m09-boiler.md`)

```
/fill ~6 ~ ~1 ~8 ~3 ~3 mekanism:boiler_casing hollow
/setblock ~7 ~1 ~2 mekanism:superheating_element
/setblock ~7 ~2 ~2 mekanism:pressure_disperser
/setblock ~7 ~1 ~1 mekanism:boiler_valve
```

- [ ] **C2.1** Expected (test `smallest_boiler`): forms; screen Water 0 / 272 B, Steam 0 / 1,440 B, Heaters 1. [ctl+shot]
- [ ] **C2.2** Water feed into the valve: Water rises. Lava is refused. [hand]
- [ ] **C2.3** Heat Generator with lava, conductor, boiler casing; `/tick rate 1000` (about 5 min per generator at normal speed). Expected: above 373 K boil rate shows, water drops, steam rises, element glows within 20 ticks. [hand]
- [ ] **C2.4** Valve button "Output Steam": valve texture changes, a `mekanism:basic_pressurized_tube` next to it takes steam. [hand]
- [ ] **C2.5** Steam full: boil rate 0 (`/data get block` on the lowest corner casing, the master). [ctl]
- [ ] **C2.6** `/setblock ~8 ~2 ~2 minecraft:air`, then `mekanism:boiler_casing` again: dissolves and re-forms with water, steam, temperature. [ctl]
- [ ] **C2.7** Break the master (lowest corner, `~6 ~ ~1`) by hand: contents return on re-forming. [hand]
- [ ] **C2.8** `/setblock ~7 ~2 ~2 minecraft:air` (no disperser): does not form. [ctl]

### C3. Induction Matrix, higher tiers (TESTLOG W1: only basic tested)

```
/fill ~11 ~ ~1 ~13 ~3 ~3 mekanism:induction_casing hollow
/setblock ~12 ~1 ~2 mekanism:advanced_induction_cell
/setblock ~12 ~2 ~2 mekanism:advanced_induction_provider
/setblock ~12 ~1 ~1 mekanism:induction_port
```

- [ ] **C3.1** Expected: 64 G capacity, 2.048 M transfer. Repeat with `elite_` (512 G, 16.384 M) and `ultimate_` (4 T, 131.072 M). [ctl+shot]
- [ ] **C3.2** `/setblock ~12 ~2 ~1 mekanism:induction_port` (second port). Expected: transfer split between both. [ctl]
- [ ] **C3.3** `/setblock ~12 ~1 ~2 minecraft:air`. Expected: capacity drops, energy clamped (no cell: invalid). [ctl]

### C4. Dynamic Tank 3x3x3 (restart open)

```
/fill ~16 ~ ~1 ~18 ~2 ~3 mekanism:dynamic_tank hollow
/setblock ~17 ~1 ~1 mekanism:dynamic_valve
```

- [ ] **C4.1** Forms; water feed into the valve; screen shows the content. [ctl+shot]

### C5. Persistence sweep, world C

- [ ] **C5.1** `/tp @s ~3000 ~ ~3000`, wait 5 s, back. Expected: all four structures formed, contents and temperatures kept. [ctl]
- [ ] **C5.2** Restart. Expected: the same. [ctl]

---

## World D: "W3Radiation" (separate world!)

**Warning:** a broken tank with 1,000 mB nuclear waste is a 10 Sv/h source that reaches 80 blocks and takes hours to decay. Use a separate world. Reset: close the game and delete `<world>/mekanism_horizon/radiation.txt`. (`sessions/m10-radiation.md`)

Give all: `/give @s mekanism:dosimeter`, `/give @s mekanism:geiger_counter`, `/give @s mekanism:hazmat_mask`, `/give @s mekanism:hazmat_gown`, `/give @s mekanism:hazmat_pants`, `/give @s mekanism:hazmat_boots`, `/give @s mekanism:configurator`.

- [ ] **D1** Recipes at the crafting table: Dosimeter, Geiger Counter, 4 Hazmat pieces, Waste Barrel. Names and textures. [hand]
- [ ] **D2** `/setblock ~1 ~ ~ mekanism:debug_radioactive_source`, `/setblock ~2 ~ ~ mekanism:basic_chemical_tank`. Expected: the tank fills with Nuclear Waste (`/data get block ~2 ~ ~`). [ctl]
- [ ] **D3** Tubes do not pull: a Chemical Tank with waste on top (auto-eject down), `mekanism:basic_pressurized_tube` below it, `mekanism:radioactive_waste_barrel` below the tube. Expected: the barrel fills from the top; from the side it does not; hydrogen is refused. Sneak + right-click: "Nuclear Waste: N mB (x%)", N drops 1 per second. [hand]
- [ ] **D4** Sneak + right-click the barrel with the Configurator: "Output: on", it empties into a tank below. Again: off. [hand]
- [ ] **D5** Survival: break the full Chemical Tank. Geiger Counter next to it: high level (red); dropped tank is empty. [hand]
- [ ] **D6** Stand near it without Hazmat: Dosimeter dose rises; later damage and hunger. Die: Dosimeter back to 100.000 nSv. [hand]
- [ ] **D7** Wear all 4 Hazmat pieces: dose stops rising. Do the pieces show on the player? [hand]
- [ ] **D8** Creative: no dose, no damage. [hand]
- [ ] **D9** Break the barrel with waste: radiation at its place, dropped barrel empty. [hand]
- [ ] **D10** Chunk unload (`/tp` away and back), then restart: sources, dose and barrel content still there. [ctl]

---

## World E: "W3Gear" (survival, with water nearby) (`sessions/m11-gear.md`)

Setup: `/setblock ~1 ~ ~ mekanism:debug_chemical_source`, `/setblock ~2 ~ ~ mekanism:basic_chemical_tank` (fills with hydrogen).

- [ ] **E1** `/give @s mekanism:jetpack`, right-click the hydrogen tank with it: bar +1,000 mB per click. [hand]
- [ ] **E2** Wear it, hold space: rises, fuel drops 1 mB/tick, no fall damage after thrust; without fuel no thrust. [hand]
- [ ] **E3** Sneak + right-click modes: Hover holds height (Shift descends slowly), Vector pushes in look direction, Disabled does nothing. [hand]
- [ ] **E4** Same E1 to E3 with `/give @s mekanism:jetpack_armored`; check the armor value. [hand]
- [ ] **E5** `/give @s mekanism:free_runners_armored`, charge with `/give @s mekanism:energy_tablet`, fall 10 blocks: no damage, energy drops; without energy normal damage. [hand]
- [ ] **E6** Recipes of Jetpack, Armored Jetpack, Armored Free Runners at the crafting table. [hand]

---

## World F: LAN, two players (one guest **without** op)

A single-player owner with cheats is level 4 and bypasses all security. Open the world to LAN, join with a second account. (`sessions/m08-seismic-security.md`, `m08-teleport-frequency.md`, `m11-gear.md`)

- [ ] **F1** Owner: `/give @s mekanism:security_desk`, place by hand (two high). Guest right-click: "This Security Desk belongs to ...". [hand]
- [ ] **F2** Owner places an Enrichment Chamber. Desk mode Public: guest opens and breaks it. Private: right-click and break refused. [hand]
- [ ] **F3** Mode Trusted + `/mekanism_security trust <guest>`: guest may use it; `/mekanism_security untrust <guest>` removes access. [hand]
- [ ] **F4** Personal Chest (`/give @s mekanism:personal_chest`): private by default (guest refused); desk Public: guest opens it. [hand]
- [ ] **F5** Restart: desk mode and trusted list stay (`security.txt`). [hand]
- [ ] **F6** Private Teleporter/QIO channel: guest does not see it. [hand]
- [ ] **F7** Guest flies with a Jetpack: thrust smooth or stuttering? Fuel used up on the server? [hand]
- [ ] **F8** Multiplayer column of matrix 2: the guest opens one machine, one tank, one Bin, an Energy Cube, a factory and a QIO Dashboard while the owner watches. Expected: both see the same contents and progress; nothing duplicated when both click. [hand]

---

## Count

| Tag | Steps |
|---|---|
| [ctl] | 31 |
| [ctl+shot] | 9 |
| [hand] | 77 |
| Total | 117 |
