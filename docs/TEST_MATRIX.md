# Test matrices (M13)

As of 07.12.2026, state of `main` at `82d7108` (Wave 1 and Wave 2 merged). Work of the parallel Wave 3 sessions (HDPE/plastic, turbine/fission logic, content parity) is **not** included.

Every cell comes from [TESTLOG.md](TESTLOG.md) or a note in [TODO.md](../TODO.md); nothing here is a new test result. Where two documents disagree, the newer dated entry wins (see "Doc conflicts" at the end). The bundled checklist for everything still open: [INGAME_CHECKLIST_WAVE3.md](INGAME_CHECKLIST_WAVE3.md); Waves 3 to 5 (built later, not in these matrices yet): [INGAME_CHECKLIST_WAVE3-5.md](INGAME_CHECKLIST_WAVE3-5.md), which maps its checks to the part 2 rows.

## Legend

| Cell | Meaning |
|---|---|
| `ok DD.MM` | Confirmed in game on that date (year 2026). The source column names the TESTLOG section. |
| `built` | Code/content exists, not tested in game (for Wave 2: native code never compiled). |
| `blocked (X)` | Cannot be built or tested now; reason X below. |
| `n.a.` | The aspect does not apply to this block, or upstream has no such feature here. |

"Energy ok" means the machine ran on a supplied Creative Energy Cube (or another logged source) in that test, or the TODO note names its FE/t as tested. It does not cover the no-energy stop unless the cell says so.

Blocker codes:

- **S**: Horizon sides are static per block type at the pin `fdc87ae` (no side configuration, auto-eject or per-side I/O per block entity). Solved at Horizon `8a268c6`; needs the pin move (TODO M00).
- **R**: Horizon gives native mods no vanilla crafting recipes at `fdc87ae`. Solved at `8a268c6`; needs the pin move.

Source keys (TESTLOG sections): **M04** = "M04 Heat and Solar Generator", **P0** = "P0 refactor", **M05** = "M05 Osmium Compressor, Combiner, Precision Sawmill", **Sep** = "M06 Electrolytic Separator, Rotary Condensentrator", **Pur** = "M06 Purification Chamber, Chemical Injection Chamber", **Oxi** = "M06 Chemical Oxidizer, Chemical Infuser", **Gas** = "M04 Gas-Burning Generator, M06 Electric Pump, Fluidic Plenisher", **Ore** = "M06 Dissolution Chamber, Washer, Crystallizer and ore chain", **Acc** = "M06 acceptance", **W1** = "Wave 1 acceptance", **Tanks** = "M06 Tanks", **M01** = "M01", **Bins** = "M08 Bins, Personal Chest, Personal Barrel". "TODO" = the item note in TODO.md.

## 1. Machines and generators: recipes, energy, fluids, chemicals, GUI, side settings

"Recipes" also covers the main function of blocks without recipes (fuel, mining, teleport, filter conversion).

### Generators

| Block | Recipes / function | Energy | Fluids | Chemicals | GUI | Side settings | Source |
|---|---|---|---|---|---|---|---|
| Heat Generator | ok 09.11 (coal to lava) | ok 09.11 (front into cube) | ok 09.11 (lava tank, lava neighbors) | n.a. | ok 09.11 | blocked (S) | M04 |
| Solar Generator | ok 09.11 (day/night/rain/Nether) | ok 09.11 (down only) | n.a. | n.a. | ok 09.11 | blocked (S) | M04 |
| Advanced Solar Generator | ok 09.11 | ok 09.11 | n.a. | n.a. | built (P0 logs the bounding-block GUI only generically) | blocked (S) | M04, P0 |
| Wind Generator | ok 09.11 (height, weather) | ok 09.11 | n.a. | n.a. | ok 09.11 (through bounding blocks) | blocked (S) | M04, P0, TODO M04 |
| Bio Generator | ok 09.11 (Bio Fuel) | ok 09.11 | ok 09.11 (200 mB tank) | n.a. | built | blocked (S) | M04, TODO M04 |
| Gas-Burning Generator | ok 11.11 (hydrogen) | ok 11.11 (front into cube) | n.a. | ok 11.11 | ok 11.11 | blocked (S) | Gas, TODO M04 |

### Machine framework (all machines in `machine::MACHINES`)

| Aspect | Status | Source |
|---|---|---|
| Energy slot: Energy Tablet charges the machine | ok 18.11 | W1 |
| Speed upgrade x8 (Enrichment Chamber: 20 ticks, 9,500 FE buffer) | ok 18.11 | W1 |
| Upgrades and energy survive a restart | ok 18.11 | W1 |
| Energy upgrade | built | TODO M07 |
| Muffling upgrade | built | TODO M07 |
| Chemical, Anchor, Filter, Stone Generator, XP upgrades | n.a. (items without effect) | TODO M07 |
| Redstone modes Disabled/High/Low/Pulse | built | TODO M05 |
| Configurator: rotate | ok 18.11 | W1 |
| Configurator other modes, side config, auto-eject | blocked (S) | TODO M05, M07 |

### Processing machines

| Block | Recipes / function | Energy | Fluids | Chemicals | GUI | Side settings | Source |
|---|---|---|---|---|---|---|---|
| Enrichment Chamber | ok 09.11 | ok 09.11 | n.a. | n.a. | ok 18.11 | blocked (S) | M04, M05, W1 |
| Crusher | ok 09.11 | ok 09.11 | n.a. | n.a. | built | blocked (S) | M04, P0 |
| Metallurgic Infuser | ok 09.11 | ok 09.11 | n.a. | ok 09.11 (infuse types, dump) | ok 09.11 (tooltips, dump) | blocked (S) | P0, TODO M05 |
| Energized Smelter | built | built | n.a. | n.a. | built | blocked (S) | TODO M05 |
| Precision Sawmill | ok 09.11 | ok 09.11 | n.a. | n.a. | built | blocked (S) | M05 |
| Osmium Compressor | ok 09.11 | ok 09.11 | n.a. | ok 09.11 (osmium tank) | ok 09.11 | blocked (S) | M05 |
| Combiner | ok 09.11 | ok 09.11 | n.a. | n.a. | built | blocked (S) | M05 |
| Purification Chamber | ok 10.11 | ok 10.11 | n.a. | ok 10.11 (oxygen from flint) | ok 10.11 | blocked (S) | Pur |
| Chemical Injection Chamber | ok 10.11 | ok 10.11 | n.a. | ok 10.11 (HCl from salt) | built | blocked (S) | Pur |
| Chemical Oxidizer | ok 10.11 | ok 10.11 | n.a. | ok 10.11 | ok 10.11 | blocked (S) | Oxi |
| Chemical Infuser | ok 10.11 | ok 10.11 | n.a. | ok 10.11 | ok 10.11 | blocked (S) | Oxi |
| Electrolytic Separator | ok 10.11 | ok 10.11 | ok 10.11 (water, brine) | ok 10.11 | ok 10.11 | blocked (S) | Sep |
| Rotary Condensentrator | ok 10.11 (both modes) | ok 10.11 | ok 10.11 | ok 10.11 | ok 10.11 | blocked (S) | Sep |
| Chemical Dissolution Chamber | ok 11.11 | ok 11.11 | n.a. | ok 11.11 | ok 11.11 | blocked (S) | Ore |
| Chemical Washer | ok 11.11 | ok 11.11 | ok 11.11 (water) | ok 11.11 | ok 11.11 | blocked (S) | Ore |
| Chemical Crystallizer | ok 11.11 | ok 11.11 | n.a. | ok 11.11 | ok 11.11 | blocked (S) | Ore |
| Pressurized Reaction Chamber | ok 13.11 | ok 13.11 (run without energy not tested) | ok 13.11 (water) | ok 13.11 | ok 13.11 | blocked (S) | Acc |
| Isotopic Centrifuge | ok 13.11 | ok 13.11 (stop without energy not tested) | n.a. | ok 13.11 | built | blocked (S) | Acc |
| Solar Neutron Activator | ok 13.11 (noon, night, roof; other biomes not tested) | n.a. (no energy) | n.a. | ok 13.11 | ok 13.11 | blocked (S) | Acc |
| Nutritional Liquifier | ok 13.11 | ok 13.11 | ok 13.11 (paste) | n.a. | built | blocked (S) | Acc |
| Pigment Extractor | ok 13.11 | ok 13.11 | n.a. | ok 13.11 | built | blocked (S) | Acc |
| Pigment Mixer | ok 13.11 | ok 13.11 | n.a. | ok 13.11 | built | blocked (S) | Acc |
| Painting Machine | ok 13.11 | ok 13.11 | n.a. | ok 13.11 | ok 13.11 | blocked (S) | Acc |
| Electric Pump | ok 11.11 (water, lava) | ok 11.11 | ok 11.11 | n.a. | built | blocked (S) | Gas |
| Fluidic Plenisher | ok 11.11 | ok 11.11 | ok 11.11 | n.a. | ok 11.11 | blocked (S) | Gas |
| Factories (9 types x 4 tiers = 36 blocks: Enriching, Crushing, Compressing, Combining, Purifying, Injecting, Infusing, Sawing, Smelting) | built | built | n.a. | built (shared tank: Compressing, Purifying, Injecting, Infusing) | built | blocked (S) | TODO M07 |
| Tier Installers (4) | built | n.a. | n.a. | n.a. | n.a. | n.a. | TODO M07 |

### Special machines

| Block | Recipes / function | Energy | Fluids | Chemicals | GUI | Side settings | Source |
|---|---|---|---|---|---|---|---|
| Oredictionificator | ok 18.11 (filter conversion) | n.a. (no energy) | n.a. | n.a. | ok 18.11 (hint overlaps "Inventory") | blocked (S) | W1 |
| Formulaic Assemblicator | blocked (R) | blocked (R) | n.a. | n.a. | blocked (R) | blocked (S) | W1, TODO M05 |
| Digital Miner | ok 18.11 (inverted filter, Silk Touch, eject) | ok 18.11 | n.a. | n.a. | built | blocked (S) | W1 |
| Seismic Vibrator | built | built | n.a. | n.a. | built | blocked (S) (energy on every side) | TODO M08 |
| Teleporter | ok 18.11 (teleport A to B, too little energy) | ok 18.11 | n.a. | n.a. | ok 18.11 (only the label-overlap defect is logged) | n.a. | W1 |
| Quantum Entangloporter | ok 18.11 (items) | ok 18.11 | built | built | ok 18.11 (only the label-overlap defect is logged) | blocked (S) | W1 |
| QIO Drive Array, Dashboard, Importer, Exporter, Redstone Adapter | built | n.a. (no energy) | n.a. | n.a. | built | n.a. | TODO M08 |
| Security Desk | built | n.a. | n.a. | n.a. | built | n.a. | TODO M08 |
| Radioactive Waste Barrel | built (decay) | n.a. | n.a. | built | n.a. (no menu) | built (output on/off with Configurator) | TODO M10 |

### Multiblocks

| Structure | Recipes / function | Energy | Fluids | Chemicals | GUI | Side settings | Source |
|---|---|---|---|---|---|---|---|
| Dynamic Tank | ok 18.11 (forms, 432,000 mB) | n.a. | ok 18.11 (valve inflow in Both mode) | n.a. (port stores fluids) | built (capacity logged, screen not) | n.a. | W1 |
| Induction Matrix | ok 18.11 (3x4x3, basic cell + provider) | ok 18.11 (port in from Creative Cube, out to Basic Cube) | n.a. | n.a. | built (values logged, screen not) | n.a. | W1 |
| Thermal Evaporation Plant | built (water to brine, brine to lithium) | n.a. | built | n.a. | built | n.a. | TODO M09 |
| Thermoelectric Boiler | built (water + heat to steam) | n.a. | built | n.a. | built | n.a. | TODO M09 |

Not built (no row): Industrial Turbine, Fission Reactor, Fusion Reactor, SPS, Antiprotonic Nucleosynthesizer, Laser, Laser Amplifier, Laser Tractor Beam, Logistical Sorter, Resistive Heater, Fuelwood Heater, Chargepad, Robit (TODO M07 to M10, `docs/KNOWN_ISSUES.md`).

## 2. Block entities: break, chunk unload, restart, multiplayer

Rows follow the native block-entity kinds (`Kind` in `native/mekanism_native/src/lib.rs`); tiers are collapsed into one row. Debug blocks (`debug_*`) are left out. "Break" means: survival break gives the block and keeps or drops the contents without loss or duplicate.

The TODO M13 item also names "new version" (save from an older build loads). No block has a confirmed result for it; the only open check is the Wave 1 step "an old machine from an earlier save loads" (`docs/sessions/m07-machine-framework.md`).

| Block entity | Break | Chunk unload | Restart | Multiplayer | Source |
|---|---|---|---|---|---|
| Energy Cubes (5 tiers) | ok 09.11 (item keeps energy + sides) | ok 09.11 | ok 09.11 (energy; side setting after restart pending) | built | M01, N09 |
| Fluid / Chemical Tanks (5 tiers each) | ok 09.11 (item keeps contents) | built | ok 13.11 | built | Tanks, Acc |
| Bins (5 tiers) | ok 11.11 (item keeps contents) | built | ok 11.11 | built | Bins |
| Personal Chest / Personal Barrel | ok 11.11 (chest) | built | built | built (owner denial needs a second, non-op player) | Bins |
| Heat Generator | built | built | built | built | - |
| Solar Generator | built | built | ok 09.11 | built | M04 |
| Advanced Solar Generator (+ bounding blocks) | ok 09.11 (all parts vanish, creative no drop) | built | built | built | P0 |
| Wind Generator (+ bounding blocks) | ok 09.11 (all parts vanish, creative no drop) | built | built | built | P0 |
| Bio Generator | built | built | built | built | - |
| Gas-Burning Generator | built | built | built | built | - |
| Enrichment Chamber | built | built | ok 18.11 (upgrades, energy) | built | W1 |
| Crusher | built | built | built | built | - |
| Metallurgic Infuser | built (infuse/energy not kept on the item, KNOWN_ISSUES) | built | built | built | - |
| Energized Smelter | built | built | built | built | - |
| Precision Sawmill | built | built | ok 09.11 | built | M05 |
| Osmium Compressor | built | built | ok 09.11 (osmium tank, progress) | built | M05 |
| Combiner | built | built | ok 09.11 (progress) | built | M05 |
| Purification Chamber | built | built | built | built | Pur |
| Chemical Injection Chamber | built | built | built | built | Pur |
| Chemical Oxidizer | built | built | ok 10.11 | built | Oxi |
| Chemical Infuser | built | built | ok 10.11 | built | Oxi |
| Electrolytic Separator | built | built | built | built | Sep |
| Rotary Condensentrator | built | built | ok 10.11 (mode) | built | Sep |
| Chemical Dissolution Chamber | built | built | built | built | Ore |
| Chemical Washer | built | built | built | built | Ore |
| Chemical Crystallizer | built | built | built | built | Ore |
| Pressurized Reaction Chamber | built | built | ok 13.11 | built | Acc |
| Isotopic Centrifuge | built | built | ok 13.11 | built | Acc |
| Solar Neutron Activator | built | built | ok 13.11 | built | Acc |
| Nutritional Liquifier | built | built | ok 13.11 | built | Acc |
| Pigment Extractor | built | built | ok 13.11 | built | Acc |
| Pigment Mixer | built | built | ok 13.11 | built | Acc |
| Painting Machine | built | built | ok 13.11 | built | Acc |
| Electric Pump | built | built | built | built | Gas |
| Fluidic Plenisher | built | built | built | built | Gas |
| Factories (36) | built | built | built | built | TODO M07 |
| Universal Cables (4 tiers) | built | built | built | built | TODO M03 |
| Mechanical Pipes (4 tiers) | built | built | ok 13.11 (Basic) | built | Acc |
| Pressurized Tubes (4 tiers) | built | built | built | built | Acc |
| Thermodynamic Conductors (4 tiers) | built | built | ok 13.11 (Basic) | built | Acc |
| Logistical / Restrictive / Diversion Transporters | built | built | built | built | W1 |
| Dynamic Tank / Valve | ok 18.11 (dissolve and rebuild keep contents) | ok 18.11 | built | built | W1 |
| Induction Matrix (casing, port, cells, providers) | built | built | built | built | W1 |
| Thermal Evaporation Plant | built | built | built | built | TODO M09 |
| Thermoelectric Boiler | built | built | built | built | TODO M09 |
| Teleporter | built | built | ok 18.11 (frequency) | built | W1 |
| Quantum Entangloporter | built | ok 18.11 (unloaded member returns its window) | ok 18.11 (no duplicate over 3 restarts) | built | W1 |
| Oredictionificator | built | built | ok 18.11 (filters) | built | W1 |
| Digital Miner (+ 17 bounding blocks) | built | built | ok 18.11 (radius only) | built | W1 |
| QIO blocks (5) | built | built | built | built | TODO M08 |
| Seismic Vibrator | built | built | built | built | TODO M08 |
| Security Desk | built | built | built | built (needs a second, non-op player) | TODO M08 |
| Radioactive Waste Barrel | built | built | built | built | TODO M10 |

## Doc conflicts (newer entry wins here; fix in a later docs pass)

- `docs/KNOWN_ISSUES.md`, "Not yet ported" and "Gear and utilities": still lists radiation (Hazmat, Geiger Counter, Dosimeter, Waste Barrel), QIO, Thermal Evaporation Plant and Thermoelectric Boiler as not ported, and Hazmat/Geiger/Dosimeter as not registered. TODO (Wave 2 notes), CHANGELOG (Wave 2) and `scripts/registry.json` say they are built and registered. This matrix uses `built`.
- `docs/KNOWN_ISSUES.md`, "Wave 1" section and TESTLOG W1: Electric Bow listed as a Horizon blocker. TODO M11 (check of 07.12.2026) says not blocked, but the shot is not built yet. The bow is therefore not in the checklist.
- `docs/sessions/m11-gear.md` step 7 expects the bow to shoot (120 FE). Superseded by the TODO note above.
- `docs/sessions/m07-machine-framework.md` says the Energized Smelter stays unported; TODO M05 (30.11.2026) says it is built.
- `docs/sessions/m09-multiblocks.md` lists "a Mekanism energy source next to the Induction Port does not charge"; TESTLOG W1 shows it fixed (`34e1eeb`).

## Counts

Cells per status (both matrices, framework table included; source columns not counted):

| Status | Matrix 1 | Matrix 2 | Total |
|---|---|---|---|
| ok | 123 | 34 | 157 |
| built | 43 | 178 | 221 |
| blocked | 41 | 0 | 41 |
| n.a. | 78 | 0 | 78 |
