# In-game checklist, Wave 3 bundle

Everything marked `built` in [TEST_MATRIX.md](TEST_MATRIX.md), grouped by test world. State: `main` at `82d7108` (07.12.2026). Expected results come from the session docs in [sessions/](sessions/) and the test plans in [TESTLOG.md](TESTLOG.md); nothing here has been run yet.

Tags per step:

- **[ctl]**: `horizon-ctl command` can run it, and `/data get block ...` reads the result. No human needed.
- **[ctl+shot]**: like [ctl], but the result is visual (GUI, model): needs a screenshot.
- **[hand]**: needs you: sound, movement, mouse clicks in a GUI, hand placing, or a second player.

`horizon-ctl`: `%APPDATA%\horizon-launcher\versions\<native>\horizon-ctl.exe state|command|setblock|quit`. Wait for `player.block_pos` in `state` before the first world command (earlier ones crash Horizon).

All `~` coordinates are relative to where you stand. Stand on flat ground with free space around you (about 6 blocks each way).

Write results into `docs/TESTLOG.md` as one table per world (date, build, test, ok/failed).

---

## 0. Build (once)

- [ ] **0.1** Vanilla furnace recipes for the smelter (local, not committed) [hand]:
  ```powershell
  python scripts/gen_smelting.py --vanilla "<path to the Minecraft client jar>"
  ```
- [ ] **0.2** Native build. **Wave 2 native code was never compiled**: expect compile errors on the first run and report them first [hand]:
  ```powershell
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File ".\scripts\Build-Native.ps1" -TrustNativeCode
  ```
- [ ] **0.3** Content build [hand]:
  ```powershell
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File ".\scripts\Build-Content.ps1"
  ```
- [ ] **0.4** Start Horizon, `horizon-mods.txt` has `mod.mekanism:true`, `mod.mekanismgenerators:true`, `mod.mekanismtools:true`, `mod.mekanismadditions:true`. Expected: no loading errors (only the known warning for `mekanism:salt`). [hand]

## Energy rig (used in worlds A to C)

A machine gets power from a Creative Energy Cube whose **front** (output side) touches it. The cube's front faces the player who places it.

1. `/give @s mekanism:creative_energy_cube`
2. Place the cube by hand on the floor **2 blocks** in front of you. Its front now faces you.
3. Place the machine by hand into the gap between you and the cube.

Alternative: place both with `/setblock`, then right-click the cube with a Configurator (`/give @s mekanism:configurator`) on the face toward the machine (rotate mode, confirmed 18.11.2026).

---

## World A: "W3Machines" (creative, flat)

### A1. Energized Smelter (TESTLOG test plan 30.11.2026)

- [ ] **A1.1** `/give @s mekanism:energized_smelter`, place with the energy rig, open it. Expected: title, input/output slot, energy bar, progress, energy and upgrade slots. [ctl+shot]
- [ ] **A1.2** `/give @s mekanism:dust_iron 8`, put it in the input. Expected: 1 iron ingot per 200 ticks, 5 FE/t, lit model while running. [ctl]
- [ ] **A1.3** Smelter sound loops while it runs. [hand]
- [ ] **A1.4** `/give @s minecraft:raw_iron 4`, `/give @s minecraft:sand 4`, `/give @s minecraft:cobblestone 4`, one after another. Expected: iron ingot, glass, stone (only with step 0.1; without it they stay in the input). [ctl]
- [ ] **A1.5** `/give @s mekanism:dust_bronze 4`. Expected: bronze ingot. [ctl]
- [ ] **A1.6** Fill the output with a different item, then take the cube away. Expected: pauses, nothing consumed. [ctl]
- [ ] **A1.7** `/give @s mekanism:upgrade_speed 8`, put all 8 in. Expected: 20 ticks per operation. [ctl]
- [ ] **A1.8** `/give @s mekanism:basic_tier_installer`, right-click the running smelter with it. Expected: becomes a Basic Smelting Factory with 3 processes, items kept, facing kept, installer used up (survival). [ctl+shot]
- [ ] **A1.9** `/give @s mekanism:advanced_smelting_factory`, `/give @s mekanism:elite_smelting_factory`, `/give @s mekanism:ultimate_smelting_factory`. Expected: 5 / 7 / 9 parallel processes, 200 ticks each. [ctl+shot]

### A2. Factories (`sessions/m07-factories.md`)

- [ ] **A2.1** `/give @s mekanism:basic_enriching_factory`, energy rig, `/give @s minecraft:iron_ore 3`, one ore per input. Expected: 3 progress arrows run, after 10 s one dust each. [ctl]
- [ ] **A2.2** Output full: that arrow stops; empty it: it continues. [ctl]
- [ ] **A2.3** Energy tooltip shows capacity 30 (Basic Enriching). With little energy only the first processes run. [hand]
- [ ] **A2.4** `/give @s mekanism:basic_combining_factory`: extra item in the shared slot (7,57) is used per operation. [ctl]
- [ ] **A2.5** `/give @s mekanism:basic_compressing_factory`, `/give @s mekanism:ingot_osmium 4`: an item in the tank slot fills the bar; the dump button empties it. Repeat with `basic_purifying_factory` (flint), `basic_injecting_factory` (salt), `basic_infusing_factory` (coal). [hand]
- [ ] **A2.6** `/give @s mekanism:basic_sawing_factory`, oak logs in: secondary output (sawdust) appears at the bottom row. [ctl]
- [ ] **A2.7** `/give @s mekanism:ultimate_enriching_factory`: GUI 9 columns, inventory at x 26, nothing overlaps. [ctl+shot]
- [ ] **A2.8** Hopper on top fills the inputs, hopper below empties the outputs, hopper at the side fills the shared slot. [ctl]
- [ ] **A2.9** Tier Installer chain on an Enrichment Chamber with items: `/give @s mekanism:basic_tier_installer`, then `advanced_`, `elite_`, `ultimate_tier_installer` on the factory. Expected: contents, energy, progress kept each time; a wrong tier is ignored; Ultimate stays Ultimate. Count items before and after: nothing duplicated or lost. [ctl]
- [ ] **A2.10** Break a filled factory (survival): drop is the block, contents fall as items, no duplicate. [ctl]
- [ ] **A2.11** Factory loop sound plays only while working. [hand]

### A3. Machine framework leftovers (`sessions/m07-machine-framework.md`)

- [ ] **A3.1** `/give @s mekanism:upgrade_energy 8` into an Enrichment Chamber. Expected: capacity and usage change as in the tooltip. Click `E`: one upgrade goes to the output. [hand]
- [ ] **A3.2** `/give @s mekanism:upgrade_muffling`, insert into a running Crusher. Expected: silent; remove it: sound back. [hand]
- [ ] **A3.3** `/give @s minecraft:lever`, lever next to a machine. Button `RS:` to High: runs only with signal; Low: only without; Pulse: one operation tick per flip. [ctl]
- [ ] **A3.4** Restart: redstone mode stays. [ctl]
- [ ] **A3.5** Shift-click an upgrade and an Energy Tablet from the inventory: they go to the right slots, not elsewhere (known gap: shift-click into these slots may be missing). [hand]

### A4. GUIs never checked (screenshot each, look for overlap)

- [ ] **A4.1** Open and screenshot: Crusher, Precision Sawmill, Combiner, Chemical Injection Chamber, Isotopic Centrifuge, Nutritional Liquifier, Pigment Extractor, Pigment Mixer, Electric Pump, Bio Generator, Digital Miner. Commands:
  `/give @s mekanism:crusher`, `/give @s mekanism:precision_sawmill`, `/give @s mekanism:combiner`, `/give @s mekanism:chemical_injection_chamber`, `/give @s mekanism:isotopic_centrifuge`, `/give @s mekanism:nutritional_liquifier`, `/give @s mekanism:pigment_extractor`, `/give @s mekanism:pigment_mixer`, `/give @s mekanism:electric_pump`, `/give @s mekanismgenerators:bio_generator`, `/give @s mekanism:digital_miner`. [ctl+shot]

### A5. Untested edge cases from earlier rounds

- [ ] **A5.1** Pressurized Reaction Chamber without energy (take the cube away mid-run). Expected per TESTLOG plan: progress reset, energy not consumed. [ctl]
- [ ] **A5.2** Isotopic Centrifuge without energy and with a full output. Expected: stops. [ctl]
- [ ] **A5.3** Solar Neutron Activator in a desert and a jungle (`/tp` there). Expected: rate by biome factor. [ctl]

### A6. Seismic Vibrator and Reader (`sessions/m08-seismic-security.md`)

- [ ] **A6.1** `/give @s mekanism:seismic_vibrator`, place **by hand**. Expected: top bounding block appears; under a ceiling it drops as an item. [hand]
- [ ] **A6.2** Feed it from the energy rig. Expected: screen "Vibrating", energy at most 20 FE; without energy "Idle". [ctl+shot]
- [ ] **A6.3** `/give @s mekanism:seismic_reader`, right-click in the same chunk. Expected: chat shows the column from your feet down plus counts. In another chunk or with the vibrator off: "No vibrations detected". [hand]
- [ ] **A6.4** Break top or bottom: both go; survival drops one vibrator, creative none. [ctl]

### A7. Content leftovers (`sessions/m12-content-parity.md`, WAVE1 checklist part 1)

- [ ] **A7.1** Recolor 4 red Plastic blocks with a dye at the crafting table (`/give @s mekanismadditions:red_plastic 4`, `/give @s minecraft:blue_dye`). Expected: 4 blue Plastic. [hand]
- [ ] **A7.2** Craft, place, break Turbine Valve, Turbine Vent, Fission Reactor Port, Logic Adapters, Fusion Reactor Controller/Port. Expected: model, drop with a pickaxe, right-click does nothing. [hand]

### A8. Persistence sweep (machines whose break/unload/restart is `built` in the matrix)

Setup: in one row, each with the energy rig and a half-finished job: Metallurgic Infuser, Crusher, Purification Chamber, Chemical Injection Chamber, Electrolytic Separator, Chemical Dissolution Chamber, Chemical Washer, Chemical Crystallizer, Electric Pump, Fluidic Plenisher, Energized Smelter, one factory, and the generators Heat, Bio, Gas-Burning, Wind, Advanced Solar. Note items, tank amounts and energy with `/data get block`.

- [ ] **A8.1** `/tp @s ~3000 ~ ~3000`, wait 5 s, `/tp` back. Expected: all values as before. [ctl]
- [ ] **A8.2** Save, quit (`horizon-ctl quit`), restart, reopen the world. Expected: all values as before. [ctl]
- [ ] **A8.3** Break each one (survival, iron pickaxe). Expected: block drops, slot items drop, nothing duplicated. Known: Metallurgic Infuser loses infuse and energy; upgrades are lost on break. [ctl]

---

## World B: "W3Logistics" (creative, flat)

### B1. Generator, cable, cube (TODO M03/M04 survival chain)

- [ ] **B1.1** `/setblock ~2 ~1 ~ mekanismgenerators:solar_generator`, `/setblock ~2 ~ ~ mekanism:basic_universal_cable`, `/setblock ~3 ~ ~ mekanism:basic_energy_cube`, daytime (`/time set noon`). Expected: the cube charges (`/data get block ~3 ~ ~`). Known: no arm toward the generator. [ctl]
- [ ] **B1.2** Add an Enrichment Chamber at the cube's front: it runs on that energy. [ctl]
- [ ] **B1.3** Basic cable fills up to 8,000; swap for `mekanism:advanced_universal_cable`: higher throughput. [ctl]
- [ ] **B1.4** Break a cable, place it again: no error. [ctl]

### B2. Transporters (`sessions/m08-cables-transport.md`)

- [ ] **B2.1** Chest A, `mekanism:basic_logistical_transporter`, chest B in a line. Sneak + right-click (empty hand) the transporter side toward A until "Pull". Expected: items move to B, 1 item per 10 ticks. [hand]
- [ ] **B2.2** Same with `mekanism:ultimate_logistical_transporter`: clearly faster. [ctl]
- [ ] **B2.3** B full: items go to a second chest; nothing lost. [ctl]
- [ ] **B2.4** `mekanism:restrictive_transporter` in one branch: used only if there is no other path. [ctl]
- [ ] **B2.5** `mekanism:diversion_transporter`, right-click a side to High: blocks without redstone, opens with `/setblock` of a `minecraft:redstone_block` next to it. [hand]
- [ ] **B2.6** Hopper above a transporter pushes items in. [ctl]
- [ ] **B2.7** Break a transporter with items: items fall out. Restart: items keep moving. Chunk unload (`/tp ~3000 ~ ~3000` and back): same. [ctl]

### B3. Pipes and tubes, higher tiers (TESTLOG "M06 acceptance", not tested row)

- [ ] **B3.1** Creative Fluid Tank (water) above `mekanism:ultimate_mechanical_pipe` chain into a Basic Fluid Tank. Expected rates per tier: Advanced 1,000, Elite 8,000, Ultimate 32,000 mB/t. [ctl]
- [ ] **B3.2** Pressurized Tube with hydrogen into a Chemical Tank, then restart and chunk unload: tube content stays. [ctl]
- [ ] **B3.3** Separator output into an adjacent pipe/tube that forwards to a tank. [ctl]

### B4. Quantum Entangloporter, fluids and chemicals (TESTLOG W1, not tested row)

- [ ] **B4.1** `/give @s mekanism:quantum_entangloporter 2`, both on the same channel (GUI). Basic Fluid Tank with water (2 water buckets) set to auto-eject down onto E1. Expected: water is shared; a Gauge Dropper on E2 draws water. [hand]
- [ ] **B4.2** Same with hydrogen: `mekanism:debug_chemical_source` next to a Chemical Tank above E1. Expected: hydrogen shared to E2. [hand]
- [ ] **B4.3** E2 in the Nether (other dimension). Expected per W1 note: not tested; note what happens. [hand]

### B5. QIO (`sessions/m08-qio.md`)

Give all: `/give @s mekanism:qio_drive_array`, `/give @s mekanism:qio_dashboard`, `/give @s mekanism:qio_importer`, `/give @s mekanism:qio_exporter`, `/give @s mekanism:qio_redstone_adapter`, `/give @s mekanism:qio_drive_base`.

- [ ] **B5.1** Drive Array: channel 1, Set. Expected: online model. Insert the Base drive: `Items: 0 / 16k`, `Types: 0 / 128`. [hand]
- [ ] **B5.2** Dashboard on channel 1: put 64 cobblestone in a slot. Expected: Drive Array shows 64 items; taking it out lowers the count. More than 27 types: page `>`. [hand]
- [ ] **B5.3** Take the drive out and back in (or into a second array): items still there. Break the array: drive drops with contents. [hand]
- [ ] **B5.4** Importer placed while looking at a chest (its back on the chest), channel 1: chest empties at 64 items per half second. Filter item: only that item. [hand]
- [ ] **B5.5** Exporter on another chest: no filter = nothing; "Without filter: On" or a filter item = items arrive. Full chest: nothing lost. [hand]
- [ ] **B5.6** Redstone Adapter, cobblestone in its slot, threshold 64: a lamp next to it lights at 64 or more stored, goes off below; Invert flips it. [hand]
- [ ] **B5.7** A few hundred item types on one drive, drive out and back in: counts unchanged. [hand]
- [ ] **B5.8** Restart: drives, filters, threshold, bindings stay. [ctl]

### B6. Persistence sweep

- [ ] **B6.1** Cables, transporters, tubes, QIO blocks: `/tp @s ~3000 ~ ~3000` and back, then restart. Expected: contents unchanged (`/data get block`). [ctl]

---

## World C: "W3Multiblocks" (creative, flat)

Structures form within about 10 s (polling). Feed water with a Basic Fluid Tank (2 water buckets) set to auto-eject down, a `mekanism:basic_mechanical_pipe` below it, touching the valve.

### C1. Thermal Evaporation Plant, 4x4x3 (`sessions/m09-thermal-evaporation.md`)

```
/fill ~1 ~ ~1 ~4 ~2 ~4 mekanism:thermal_evaporation_block hollow
/fill ~2 ~2 ~2 ~3 ~2 ~3 minecraft:air
/setblock ~2 ~1 ~1 mekanism:thermal_evaporation_controller
/setblock ~3 ~1 ~1 mekanism:thermal_evaporation_valve
```

- [ ] **C1.1** Expected: controller `active` (lit front), screen "Height: 3". [ctl+shot]
- [ ] **C1.2** Water into the valve: input gauge rises (capacity 768 B). Without heat: temperature = biome (~300 K), production 0. [ctl]
- [ ] **C1.3** `/give @s mekanismgenerators:advanced_solar_generator 4` on the four top corners, `/time set noon`: temperature climbs, brine in the output gauge. [ctl]
- [ ] **C1.4** Heat Generator with lava, `mekanism:basic_thermodynamic_conductor` touching a plant block: temperature rises. [ctl]
- [ ] **C1.5** Brine as input: liquid lithium. [ctl]
- [ ] **C1.6** Remove a wall block: dissolves; put it back: forms with the contents. Chunk unload and restart: contents and temperature stay. Known: breaking the controller loses the contents. [ctl]
- [ ] **C1.7** Invalid: controller in a top corner, a second controller, a block in the top inside. Expected: no formation. [ctl]

### C2. Thermoelectric Boiler, smallest 3x4x3 (`sessions/m09-boiler.md`)

```
/fill ~1 ~ ~1 ~3 ~3 ~3 mekanism:boiler_casing hollow
/setblock ~2 ~1 ~2 mekanism:superheating_element
/setblock ~2 ~2 ~2 mekanism:pressure_disperser
/setblock ~2 ~1 ~1 mekanism:boiler_valve
```

- [ ] **C2.1** Expected (test `smallest_boiler`): forms; screen Water 0 / 272 B, Steam 0 / 1,440 B, Heaters 1. [ctl+shot]
- [ ] **C2.2** Water into the valve: Water rises. Lava is refused. [ctl]
- [ ] **C2.3** Heat Generator with lava, conductor, boiler casing. Use `/tick rate 1000` (about 5 min per generator at normal speed). Expected: above 373 K boil rate shows, water drops, steam rises, element glows within 20 ticks. [ctl]
- [ ] **C2.4** Valve button "Output Steam": valve texture changes, a `mekanism:basic_pressurized_tube` next to it takes steam. [ctl+shot]
- [ ] **C2.5** Steam full: boil rate 0. [ctl]
- [ ] **C2.6** Break a casing: dissolves; put it back: water, steam, temperature back. Break the master (lowest corner): contents return on re-forming. Chunk unload: stays formed. Restart: contents stay. [ctl]
- [ ] **C2.7** Remove the disperser, or add a second element apart: does not form. [ctl]

### C3. Induction Matrix, higher tiers (TESTLOG W1: only basic tested)

```
/fill ~1 ~ ~1 ~3 ~3 ~3 mekanism:induction_casing hollow
/setblock ~2 ~1 ~2 mekanism:advanced_induction_cell
/setblock ~2 ~2 ~2 mekanism:advanced_induction_provider
/setblock ~2 ~1 ~1 mekanism:induction_port
```

- [ ] **C3.1** Expected: 64 G capacity, 2.048 M transfer. Repeat with `elite_` (512 G, 16.384 M) and `ultimate_` (4 T, 131.072 M). [ctl+shot]
- [ ] **C3.2** Two ports: the transfer is split between them. [ctl]
- [ ] **C3.3** Break the cell: capacity drops, energy clamped. [ctl]
- [ ] **C3.4** Restart and chunk unload: energy stays (Dynamic Tank too). [ctl]

---

## World D: "W3Radiation" (separate world!)

**Warning:** a broken tank with 1,000 mB nuclear waste is a 10 Sv/h source that reaches 80 blocks and takes hours to decay. Use a separate world. Reset: close the game and delete `<world>/mekanism_horizon/radiation.txt`. (`sessions/m10-radiation.md`)

Give all: `/give @s mekanism:debug_radioactive_source`, `/give @s mekanism:basic_chemical_tank`, `/give @s mekanism:dosimeter`, `/give @s mekanism:geiger_counter`, `/give @s mekanism:hazmat_mask`, `/give @s mekanism:hazmat_gown`, `/give @s mekanism:hazmat_pants`, `/give @s mekanism:hazmat_boots`, `/give @s mekanism:radioactive_waste_barrel`, `/give @s mekanism:configurator`.

- [ ] **D1** Recipes at the crafting table: Dosimeter, Geiger Counter, 4 Hazmat pieces, Waste Barrel. Names and textures. [hand]
- [ ] **D2** Chemical Tank next to the Debug Radioactive Source: fills with Nuclear Waste. [ctl]
- [ ] **D3** Waste barrel: tube from the tank fills it from top or bottom, not the sides; hydrogen refused. Sneak + right-click: "Nuclear Waste: N mB (x%)", N drops 1 per second. [hand]
- [ ] **D4** Sneak + right-click the barrel with the Configurator: "Output: on", it empties into a tank below. Again: off. [hand]
- [ ] **D5** Survival: break the full Chemical Tank. Geiger Counter next to it: high level (red); dropped tank is empty. [hand]
- [ ] **D6** Stand near it without Hazmat: Dosimeter dose rises; later damage and hunger. Die: Dosimeter back to 100.000 nSv. [hand]
- [ ] **D7** Wear all 4 Hazmat pieces: dose stops rising. Do the pieces show on the player? [hand]
- [ ] **D8** Creative: no dose, no damage. [hand]
- [ ] **D9** Break the barrel with waste: radiation at its place, dropped barrel empty. [hand]
- [ ] **D10** Save, quit, reload: sources and dose still there. [ctl]

---

## World E: "W3Gear" (survival, with water nearby) (`sessions/m11-gear.md`)

Setup: Chemical Tank with hydrogen (`/give @s mekanism:debug_chemical_source`, `/give @s mekanism:basic_chemical_tank`, place them next to each other).

- [ ] **E1** `/give @s mekanism:jetpack`, right-click the hydrogen tank with it: bar +1,000 mB per click. [hand]
- [ ] **E2** Wear it, hold space: rises, fuel drops 1 mB/tick, no fall damage after thrust; without fuel no thrust. [hand]
- [ ] **E3** Sneak + right-click modes: Hover holds height (Shift descends slowly), Vector pushes in look direction, Disabled does nothing. [hand]
- [ ] **E4** Same E1 to E3 with `/give @s mekanism:jetpack_armored`; check armor value. [hand]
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
- [ ] **F8** Multiplayer column of the matrix: guest opens one machine, one tank, one Bin and an Energy Cube while the owner watches; both see the same contents and progress. [hand]

---

## Count

| Tag | Steps |
|---|---|
| [ctl] | 51 |
| [ctl+shot] | 10 |
| [hand] | 49 |
| Total | 110 |
