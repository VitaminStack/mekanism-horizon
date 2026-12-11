# Changelog

All notable changes, grouped by milestone from [TODO.md](TODO.md). Source: Git history and merged pull requests (#1 to #16). Known gaps: [docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md). The format loosely follows [Keep a Changelog](https://keepachangelog.com/). There is no tagged release yet; the native + content package `mekanism` (with the `mekanismgenerators` namespace and, since Wave 6, `mekanismadditions`) is at 0.3.0, the content mod `mekanismtools` at 0.1.0.

Base: Mekanism 26.3 (Mekanism 10.8.0 alpha), Horizon `8a268c6` (2026-12-07; until 0.3.0 Nightly 2026-11-08 `fdc87ae`).

## [Unreleased] (as of 2026-12-11)

### Wave 10: factory I/O panel, Tier Installer keeps side config (M05, M07)
Built, `cargo check` and `cargo test --lib` (543) pass (local, Horizon `11cd443`), not tested in game; details, gaps and in-game checklist in `docs/sessions/w10-sideconfig-3.md`.
- Factory screens get the machines' I/O panel (tab "I/O"): item and energy side buttons, the eject toggle (item auto-eject of the output and secondary slots through Output sides every 10 ticks) and the strict input row; transporters honour strict input on factories. 32 factory menus get 11 more data entries (`Factory::data_side_config`).
- A Tier Installer upgrade machine to factory (and factory to factory) keeps the item and energy side config (adapted to the factory's data types) and strict input.
- Generators: upstream has no side config for them (`TileEntityGenerator` emits energy through fixed `getEnergySides`), so nothing was built; the energy slot as an item side type and `_1`/`_2` types stay open.

### Wave 10: Digital Miner replace targets and saved search, energy slots, sulfur
Built, `cargo check` and 544 unit tests run locally, not tested in game; values, gaps and checklist in `docs/sessions/w10-miner-chem.md`.
- Digital Miner: a replace target slot under each of the nine item filters and one for the tag filter (the Wave 9 single slot is now filter 1's); the first matching filter's target is placed after mining. The finished search queue is saved with the miner and resumed after a reload.
- Energy slots of the Miner, Electric Pump and Fluidic Plenisher use the machines' charge logic: redstone and other `energy_conversion` items are converted too.
- Chemical Dissolution Chamber: sulfur dust in its acid slot becomes 2 mB sulfuric acid (`chemical_conversion/sulfur_to_sulfuric_acid`, imported); the parity note for `chemical_conversion` is gone.
- Menu of the Miner: 49 slots (was 40).

### Wave 9: Digital Miner closer to upstream
Built, `cargo check` and 535 unit tests run locally, not tested in game; values, gaps and checklist in `docs/sessions/w9-digital-miner.md`.
- Replace target slot (`getReplace`): the mined block is replaced by the block item in it, taken from the miner's inventory or made by the new Stone Generator upgrade (cobblestone, stone); "Replace needed" makes a block wait while nothing can be placed. Stone Generator upgrade (max 1) is accepted by the Miner.
- Item filters can match by mod id (namespace) with the "By mod" toggle (upstream `MinerModIDFilter`).
- Redstone control (Disabled/High/Low/Pulse) gates the mining; energy slot on the Miner and the Electric Pump / Fluidic Plenisher.
- Menus of the Miner (40 slots, 17 data entries) and the pumps (4 slots) grew.

### Wave 9: side configuration defaults, side config on the item, card copies strict input (M05, M07)
Built, `cargo check` and `cargo test --lib` (536) pass (local, Horizon `11cd443`), not tested in game; details, gaps and in-game checklist in `docs/sessions/w9-sideconfig-2.md`.
- A newly placed machine starts with upstream's side layouts (`AttachedSideConfig` / `LightConfigInfo`: all sides input, output right, extra bottom, the two-output/two-input layouts, no top on the Centrifuge and Solar Neutron Activator, eject flags) instead of the pre-Wave 4 static faces (`sideconfig::default_config`, 3 tests). Machines already placed keep what they have.
- A broken machine's item keeps its side config, eject flags and strict input (`mekanism_kept`), and the Clear Configuration recipe clears strict input too.
- The Configuration Card copies strict input (`mekanism_strict_input`).
- Factories (32 blocks) get item and energy side configuration: the Configurator (Configurate Items/Energy, sneak cycles the clicked side) sets which of their input, output and shared slots a side reaches and whether it takes energy, a new factory starts with its base machine's upstream layout, old ones keep their hopper faces (`sideconfig::factory_*`, 2 tests); Card and item keep it like for machines. Factories have no I/O panel and no auto-eject yet, and their chemical tank has no side config.
- Not done (documented): generators still have static sides, the energy slot as an item side type, separate `_1`/`_2` data types.

### Wave 8: transporter path cache, strict input colours (M08)
Built, `cargo check` and `cargo test --lib` pass (local, Horizon `11cd443`), not tested in game; details, gaps and in-game checklist in `docs/sessions/w8-logistics-2.md`.
- Logistical Transporters cache their routes per dimension (`transporter::PathCache`, upstream `PathfinderCache`); the cache is dropped on every block replacement, chunk load/unload, transporter side or colour change and strict input change; routes through Diversion Transporters are never cached.
- Machine strict input (`TileComponentEjector.strictInput`/`inputColors`): a new "Input" row on the machine's I/O panel sets a colour per side and the strict toggle; a Logistical Transporter only delivers a stack to a machine side whose colour matches (or is unset). Menu files get 3 more data entries (`sideconfig::STRICT_LEN`).
- Bin: upstream has no side config or redstone control (`createBin` removes redstone, no `withSideConfig`), so nothing to port; items with components stay refused (host item calls work by item id).

### Wave 8: native work behind missing parity entries
Built, compiles and `cargo test --lib` passes (514 tests, Linux, SDK `11cd4438`), not tested in game; `docs/sessions/w8-missing-native.md`.
- Special crafting recipes `mekanism:bin_extract`, `bin_insert`, `clear_configuration` as crafting serializers (`special_recipes.rs`, `crafting_recipes.rs`).
- Energy conversion (`mekanism:energy_conversion`: redstone dust and block) in the energy slot of the `process.rs` machines.
- Parity: done 12,510 -> 12,515, missing 370 -> 365 (sulfuric acid conversion, damage-type tags and the bin insert follow-up stay, reasons in the session doc).

### Wave 8: upgrades for the Digital Miner, Electric Pump, Fluidic Plenisher and factories (M07)
Built, `cargo check` and unit tests run locally against the pinned SDK `11cd4438`, not tested in game; values, upstream sources, gaps and in-game checklist in `docs/sessions/w8-upgrades-miner-pump.md`.
- Digital Miner: Speed, Energy and Anchor upgrades (Anchor holds the miner's chunk and the chunk being mined through the stabilizer's chunk tickets). Electric Pump: Speed, Energy and Filter (10 mB heavy water per water source). Fluidic Plenisher: Speed and Energy.
- All 32 factories take Speed, Energy and Muffling upgrades, the purifying and injecting ones also Chemical.
- Tier Installer: machine upgrades move into the new factory; items in the energy, upgrade and tank slots drop instead of vanishing.
- Machine, factory, miner and pump items keep upgrades and energy also on explosion or command removal; radioactive contents are not kept (they leave as a radiation source).
- Gaps: Stone Generator and XP Containment upgrades still have no effect; anchor-only blocks have no upgrade slot; hoppers do not reach the new slots.

### Wave 8: tank item slots 2, pair check, pipe fluid ingress
Built, compiles (`cargo check` and `cargo test --lib` at the pin `11cd4438`), rules unit-tested, not tested in game; `docs/sessions/w8-tank-slots-2.md`.
- Tank item slots for the Rotary Condensentrator (mode-dependent chemical and fluid slots with output slots), Nutritional Liquifier (bucket fill), Pigment Extractor, Mixer, Painting Machine and Solar Neutron Activator (upstream's layout of slots; positions approximate). The Reaction Chamber has none upstream.
- Side config and hoppers reach the tank item slots (fills Input, drains and bucket outputs Output); only bucket output slots give.
- Infuser and Mixer item fills check for a recipe with what the other tank holds (`machine::pair_allows`).
- `fluid_filter` hands the block position to the accepts hook; an empty pipe or tube of a network refuses another fluid than the network's.

### Wave 7: content parity (M13)
Built, not tested in game; values, gaps and checklist in `docs/sessions/w7-content-parity.md`.
- `scripts/parity.py` refuses a checkout that is not its own git root (it had recorded local commits as "Upstream"); `docs/PARITY.md` pinned to `ae01d09`.
- Robit entity-type tags (`minecraft:entity_type/*`, `c:entity_type/radiation_immune`) and MekaSuit item tags imported; importer skips mixed-case lang codes (`ry_UA`).
- Parity: **582 missing -> 370 missing + 189 blocked; only 24 newly done** (not 582 ported). `blocked` = real Horizon/host limits only, reason in `BLOCKERS`; empty upstream tags (`miner_blacklist`, `incorrect_for_*`, `speed_up_blacklist`) shipped. 0 regressions.

### Wave 7: transport networks - conductors, transporter colours, stack merging (M06, M08)
Built, `cargo check` passes (local, Horizon `11cd443`, Linux), 12 new host-free tests (494 in all) pass in `logic/energy`, not tested in game; values, gaps and in-game checklist in `docs/sessions/w7-transport-nets.md`.
- Thermodynamic Conductors join the shared transmitter framework (`network.rs`, `Networks::heat_tick`): a connected group is one heat network whose first ticking member runs `HeatNetwork.onUpdate` for all (`transmitter::simulate`), with upstream's adjacent/environment transfer, statistics (`heatTransferred`, `heatLost`, mean) shown by the Network Reader, and arms redrawn by the registry.
- Logistical Transporters carry colours (`LogisticalTransporter.color`): the Configurator in a Configurate mode cycles it (plain click; sneak still cycles the clicked side), stacks take the colour of the transporter or sorter that sent them, routing only enters transporters of the stack's colour or none, and two transporters of different colours do not join. The Logistical Sorter's default and filter colours now act.
- Stacks merge in transit when a stack arrives that goes the same way (same item, colour, entry side, origin, target) and fits; colours are saved apart (`mekanism_transit_color`, `mekanism_color`), old saves read as colourless.
- Pipes and tubes: Push and None sides no longer take fluids from other mods or Horizon's fluid path (`transmitters::fluid_gate`).

### Wave 7: Chemical upgrade, machine items keep their contents, shift-click
Built, `cargo check` and 485 unit tests run locally against the pinned SDK, not tested in game; values, gaps and in-game checklist in `docs/sessions/w7-upgrades-persist.md`.
- Chemical Upgrade (max 8) on the Purification, Injection and Dissolution Chambers; per-tick chemical use follows `UpgradeUtils` (Poisson mean `10^(2*speed/8 - chemical/8)`; constant use for the Compressor and Infuser). Menu data of machines grew by one entry.
- Machine and factory items keep installed upgrades, energy, chemical and fluid contents and redstone mode when broken and restore them on placement.
- Shift-click moves energy items and upgrades into the machine's energy and upgrade slots.

### Wave 7: tank item slots (M06/M07)
Built, compiles (`cargo check` at the pin `11cd4438`), rules unit-tested (`logic/energy`), not tested in game; values with upstream sources, gaps and in-game checklist in `docs/sessions/w7-recipe-outputs.md`.
- Chemical Oxidizer (drain), Chemical Infuser (fill left, fill right, drain), Chemical Washer (water bucket, empty bucket, slurry drain), Electrolytic Separator, Dissolution Chamber, Crystallizer and Isotopic Centrifuge get item slots that move chemicals between tank and item (`itemslots.rs`, `process::tank_slots`): Chemical Tanks (Creative stays full), Jetpack, Scuba Tank, Flamethrower, Gauge Dropper; filled buckets empty into the Washer's and Separator's fluid tank, the empty bucket lands in an output slot.
- Recipe system check: upstream has no item recipe with a chemical second output besides the Reaction Chamber (built) and no fluid-output recipe machine besides Rotary and Liquifier (built); the stale gap notes are corrected.

### Wave 6: Mekanism Additions folded into the native package, balloons (M12)
Built, compiles (`cargo check` against `8a268c6`; API names found in the `11cd4438` prebuilt `libmod_vocab.rmeta`), not tested in game; packaging, migration, values, gaps and in-game checklist in `docs/sessions/w6-additions-fold.md`.
- **Packaging:** `mekanismadditions` is a namespace of the native package `mekanism` (`namespaces` in `content/mekanism/horizon-mod.toml`, `scripts/package_layout.py`), like `mekanismgenerators`; `content/mekanismadditions/horizon-mod.toml` is gone, the content stays in `content/mekanismadditions`. Only `mekanismtools` is still a content-only mod. CI assembles the package.
- **Migration:** same ids; remove the old `mekanismadditions.hmod` (`Build-Content.ps1` does) and its `horizon-mods.txt` line, or Horizon refuses the namespace clash.
- Balloons: 18 colour items with upstream models, 50 recipes (dye, recolour, painting) and the `mekanismadditions:balloons` tag; entity type `mekanismadditions:balloon`, a content living type on the parrot template (its AI, gravity and sounds off per entity) drawn by an entity renderer with upstream's balloon model in its colour (free balloons rise and pop at the build limit, sneak + use latches to a block, mob or player and lifts them, a hit or damage pops it with sound and dust; fall, magic, drowning and wall hits do not). Balloon textures join the block atlas (`import_upstream.py`). Native general entity types were tried first and dropped: Horizon does not send them to clients (not drawn, not hittable).
- Baby mobs and spawn eggs stay blocked (no creeper/skeleton/enderman template); upstream values kept host-free in `baby_logic.rs` with tests. `docs/HORIZON_REQUESTS.md` request 5 updated.

### Wave 6: content parity (M01, M13)
Generated content only, not tested in game; imported entries, gap table (what stays missing and why) and in-game checklist in `docs/sessions/w6-content-parity.md`. Parity 12,124 -> 12,161 of 13,069 done, 0 regressions.
- Dirty Netherite Scrap (`mekanism:dirty_netherite_scrap`, fire resistant) with its Crusher (ancient debris -> 3) and Enrichment Chamber (-> netherite scrap) recipes.
- Armor trims: Mekanism's 12 trim materials (osmium, tin, lead, uranium, bronze, steel, refined obsidian, refined glowstone, fluorite, antimatter, plutonium, polonium) with their palettes; the ingots, the fluorite gem and the pellets provide them. Mekanism Tools armors keep upstream's lighter palette for their own material. The Hazmat Suit takes no trims (`remove` in `minecraft:trimmable_armor`).
- Upgrade recipes use upstream's ids `mekanism:upgrade/<kind>` (were `upgrade_<kind>`); the upgrade item models use upstream's template `item/upgrade`.
- Mekanism Additions plastic fence gates leave `minecraft:mineable/axe` (upstream `remove`); generators add their structure tags to `mekanism:structures`; the two `evaporating` recipes ship (the plant still uses its built-in values).
- Generators: `import_upstream.py` and `gen_additions.py` keep NeoForge `remove` lists in tags; `assemble_mekanism.py` merges them.

### Wave 6: heaters and utility blocks (M06, M08)
Built, compiles (local check at `8a268c6`), not tested in game; values, gaps and in-game checklist in `docs/sessions/w6-heaters-utility.md`.
- Resistive Heater (`heater.rs`, `heaters.rs`): turns 100 FE/t (adjustable up to 9,999,999) into heat at 0.6 efficiency; Fuelwood Heater burns furnace fuel at 400 heat per tick. Both keep `mekanism_heat` and give heat to Thermodynamic Conductors, the Heat Generator and a formed Thermoelectric Boiler.
- Industrial Alarm (`alarms.rs`): faces the clicked face, active with a redstone signal, loops its sound.
- Dimensional Stabilizer (`stabilizer.rs`, `stabilizers.rs`): 5x5 chunk grid GUI, 15 FE/t per chunk, holds chunks with Horizon chunk tickets (controller `mekanism:chunk_loader`).
- Cardboard Box (`cardboard.rs`, `cardboards.rs`): picks up a block with its block entity data and puts it back; upstream blacklist plus position-bound Mekanism blocks refused.
- Sounds `tile.machine.resistive_heater` and `tile.machine.industrial_alarm` imported.

### Wave 6: module system, Modification Station, Meka-Tool, MekaSuit (M11)
Built, compiles at `11cd4438`, rules unit-tested, not tested in game; values with upstream sources, gaps and in-game checklist in `docs/sessions/w6-modules-meka.md`.
- Module system (`module.rs`): all 33 module types of Mekanism and Generators as one item `mekanism:module` (type in `custom_data`), Module Base; install rules (supported item, max count, exclusive flags, mode-change key), per-module enabled flag and config values bounded by the installed count; upstream recipes, textures and names.
- Modification Station: 10 FE/t, installs a module stack every half second, a list to switch, configure and remove modules; three bounding blocks.
- Meka-Tool: energy 16 M FE doubled per Energy Unit (capped at `i32::MAX`), Excavation Escalation speeds, Attack Amplification, Silk Touch, Fortune, Vein Mining (extended mode), Teleportation; sneak + use changes the active module's mode.
- MekaSuit: netherite armour values, damage absorption for energy, Radiation Shielding, Motorized Servo, Gyroscopic Stabilization, Hydrostatic Repulsor, Soul Surfer, step assist, Frost Walker, Elytra Unit.
- Module effects (follow-up, `suit.rs`, numbers in `module.rs`, built, not tested in game): Vision Enhancement (night vision), Nutritional Injection (helmet paste tank 128,000 mB), Electrolytic Breathing, Inhalation Purification (also magic damage), Solar Recharging, Jetpack Unit (the Jetpack's code, 24,000 mB hydrogen per unit, thrust multiplier), Charge Distribution, Gravitational Modulating (flight, boost), Dosimeter and Geiger (action bar), Locomotive Boosting, Geothermal Generator (also fire damage), Magnetic Attraction, Hydraulic Propulsion jump, Laser Dissipation; Meka-Tool Blasting, Farming, Shearing; block hardness read (half energy for soft blocks). Color Modulation is refused at the station with its reason (no worn MekaSuit look to colour, HORIZON_REQUESTS §9, and no colour input at the station); Hydrostatic swim boost needs a swim speed attribute (§10). Movement boosts run on the client, which tells the server on `mekanism:suit_use`.
- Review fixes: block security and storage privacy checked before the Disassembler and Meka-Tool area breaks and for every vein or blasting block of both; damage absorption adds up the energy of several hits in one tick; no lock held across the slot rewrite.

### Wave 6: Robit and Portable QIO Dashboard (M08, M11)
Built, compiles (local check at `8a268c6`, names checked in the `11cd4438` SDK), not tested in game; values, gaps and in-game checklist in `docs/sessions/w6-robit-qio.md`.
- Robit (`robit.rs`, `robits.rs`): content living type `mekanism:robit` on the cat template (follows and teleports to its owner, never attacks), drawn with its own model (base skin). Placed from its item on an idle Chargepad; 100,000 energy in an entity attachment, travel (`ceil(1.5 x distance)`) and hits (1,000 per point, `/kill` excepted) cost energy, out of energy it goes home; the Chargepad charges it (1,024 a tick). Drop pick-up (box grown by 1.5, walks to items within 10 blocks), 27-slot inventory, smelting (100 ticks at 5 a tick), window as 4-row chest menu (follow, pick-up, go home, energy, smelting), sneak + Configurator drops it as an item with energy, inventory, name and skin; home Chargepad gone: it drops. Not ported: crafting and repair windows, skin selection and other skins drawn, energy slot, security.
- Portable QIO Dashboard (`qio_portable.rs`): item with upstream recipe; use opens a 6-row chest menu on its QIO frequency (pages of stored items, take a stack or one, store from the inventory, totals), sneak + use cycles public/private frequencies 1-16.
- Importer: Robit models and 64 skin textures (block atlas source `entity/robit`), the Portable Dashboard's LED layer as a plain sprite; recipes `robit`, `portable_qio_dashboard` and `digital_miner` import now.

### Wave 5: Fusion Reactor and lasers (M10, M12)
Built, compiles (local check at `8a268c6`), not tested in game; values, structure, gaps and in-game checklist in `docs/sessions/w5-fusion-lasers.md`.
- Fusion Reactor (`fusion.rs`, `fusions.rs`): fixed 5x5x5 structure (frame grid, controller top middle, glass/ports/logic adapter/Laser Focus Matrix on casing places) formed through the multiblock framework; plasma and casing temperature model, D-T fuel injection from deuterium and tritium, Hohlraum ignition from the controller's slot, laser heating, passive energy and water-cooled steam; ports (input/output by screen button), logic adapter modes with redstone out, screens with injection rate buttons; state kept in the controller's NBT.
- Laser, Laser Amplifier, Laser Tractor Beam (`laser.rs`, `lasers.rs`): new blocks with upstream recipes; beam along the facing hurts and ignites entities (damage type `mekanism:laser`), digs blocks by hardness, feeds receptors (amplifier, tractor beam, Laser Focus Matrix); amplifier thresholds, delay, redstone control and output modes; tractor beam keeps drops and hit items in 27 slots.
- A Hohlraum fills with D-T fuel by right click on a tank holding it.

### Wave 5: Paxel shovel, Tools tooltip and mob gear, Walkie-Talkie (M12)
Built, compiles (`cargo check` against `8a268c6`), not tested in game; details, blockers and in-game checklist in `docs/sessions/w5-entities-paxel.md`. Native code in the `mekanism` package on global hooks only (no `mekanismtools`/`mekanismadditions` namespace).
- Mekanism Tools: the Paxel turns path blocks into dirt paths (vanilla 26.3 shovel transform: not from below, air above, 1 damage, flatten sound); the axe action is unchanged.
- Mekanism Tools: "HP: N" durability line on every damageable tool, armour piece, shield and paxel (`DISPLAY_HP`).
- Mekanism Tools: zombies, skeletons and piglins spawn with Mekanism armour and zombies with Mekanism weapons at upstream's default chances (`MobEquipmentHelper`); no enchanting.
- Mekanism Additions: Walkie-Talkie item (recipe, models): sneak + use turns it on/off, use while on changes the channel 1..8, tooltip on/off, channel, "Voice server disabled.". No radio (upstream's voice server is off by default; Horizon has no microphone or audio streaming).
- Not built, blockers documented: baby mobs and their spawn eggs (no creeper/skeleton/enderman template for content entity types), balloons (own entity type only possible as `mekanism:balloon`), shield texture (special model renderers draw only JSON models).

### Wave 5: logistics (M07, M08)
Built, compiles at `11cd4438`, not tested in game; details, gaps and in-game checklist in `docs/sessions/w5-logistics.md`.
- Logistical Sorter: pulls from the inventory behind every 10 ticks through the item capability; item, tag and mod id filters (text from the item on the cursor), allow default, size mode, single item, auto-eject, round robin, redstone control and a GUI. Sends into Logistical Transporters with the existing routing (round robin aims a stack at the next destination, `Transit::target`) or inserts into any other inventory. Colours are stored without effect; 26.3 has no material filter.
- Configuration Card: sneak + use copies side config, eject, redstone mode and filters (machines, factories, Energy Cube, Sorter, Oredictionificator, Digital Miner); use pastes onto the same block or a machine/factory of the same type; sneak + use in the air clears; encoded model and tooltip.
- Network Reader: right click on a transmitter prints upstream's network lines (transmitters, acceptors, stored, capacity, temperature) for the connected run of that transmitter kind; on other blocks the connected networks and sides.
- Chargepad: 4,096 FE buffer, charges the items of players standing on it through Horizon's item energy capability (up to 1,024 FE per player per tick), pressure plate clicks. The old Horizon blocker is gone.
- The Security Desk recipe imports now (it needs the Network Reader).

### Wave 5: nuclear chain, SPS and Antiprotonic Nucleosynthesizer (M10)
Built, type-checked at `8a268c6`, not tested in game; details, gaps and in-game checklist in `docs/sessions/w5-nuclear-chain.md`.
- New items Plutonium, Polonium and Antimatter Pellets and Reprocessed Fissile Fragment with upstream's recipes (Pressurized Reaction Chamber, Chemical Injection Chamber, Chemical Oxidizer, Chemical Crystallizer) and the `c:pellets/*` tags. This makes the Fusion Reactor Frame and the Hyper-Dense, Time-Dilating and Supermassive QIO drives craftable.
- Supercritical Phase Shifter (`sps.rs`, `spss.rs`): SPS Casing, SPS Port and Supercharged Coil; 7x7x7 multiblock with upstream's cut corners, coils behind ports, polonium to antimatter (1,000 mB polonium and 1,000,000,000 FE per mB antimatter), ports in input/output mode, screens.
- Antiprotonic Nucleosynthesizer on the machine framework: 23 `mekanism:nucleosynthesizing` recipes, 15 FE/t, duration per recipe, antimatter tank of 10 buckets, muffling upgrade only.
- The Supercharged Coil recipe imports since the merge with the lasers (it needs `mekanism:laser`). Not yet: the SPS kill zone, beams and sound, the Portable QIO Dashboard.

### Wave 5: transmitter networks (M03, M06, M08)
Built, compiles, not tested in game; design, NBT, gaps and in-game checklist (with a 150-cable load test) in `docs/sessions/w5-networks.md`.
- Universal Cables, Mechanical Pipes and Pressurized Tubes form networks as in Mekanism 26.3 (`network.rs`, host-free, tests in `logic/energy`):
  - The shared buffer is the sum of the tiers' capacities.
  - The whole buffer goes to all acceptors every tick, with the even split of `EmitUtils`.
  - Networks merge and split by a search after a place, a break, a chunk load or unload, or a mode change.
  - Pipes and tubes holding different resources never join.
- Saves cannot duplicate or lose content:
  - Each transmitter keeps its share in its own NBT (`energy`, `fluids`), so old per-block buffers are valid shares and need no migration.
  - The in-memory registry holds only the topology.
- Connection modes Normal, Push, Pull and None per side (`mekanism_modes`, as the transporters use it):
  - In Configurate mode the Configurator shows the clicked side's mode; sneaking cycles it.
  - A Pull side takes the tier's pull amount per tick.
  - None also stops heat between conductors.
- Cables reach other mods' blocks through Horizon's `ENERGY` capability, and pipes and tubes reach other mods' tanks through `FLUIDS`, both ways.
- Removed: the per-block evening-out (`transmitter::distribute`, `push_plan`). Network members redraw their arms only after a change next to them instead of every tick.

### In-game checklist for Waves 3 to 5 (2026-12-08)
- `docs/INGAME_CHECKLIST_WAVE3-5.md`: one bundled checklist for two game sessions covering everything built since Wave 2 and not tested in game (pin smoke test, networks, sided I/O, Smelter/Assemblicator, mod fluids, Turbine, Fission, Fusion, lasers, SPS, nuclear chain, logistics incl. the Entangloporter chunk-unload re-test, gear, Tools/Additions, destructive checks), with `/give`/setup commands, expected values, TODO keys, TEST_MATRIX part 2 links and a report-back format. Wave 1/2 steps stay in `docs/INGAME_CHECKLIST_WAVE3.md` (outdated steps listed). Session-doc checklist headers now name Nightly `11cd443` instead of `8a268c6`; stale Reader and roof-gap steps fixed. Notes in `docs/sessions/w6-ingame-checklist.md`. Docs only.

### Wave 5 review fixes (2026-12-08)
- Quantum Entangloporter: a member whose chunk unloads no longer hands its window to the pool. Horizon saves the chunk before `chunk_unload`, so the window was on disk and in the pool at once and existed twice after the reload (`entangloporter::unloaded`). The window now comes back with the chunk; while it is unloaded, the other members do not reach it. Not tested in game.

### Horizon pin moved to the installable Nightly (2026-12-08)
- `content/mekanism/horizon-mod.toml` pins `11cd4438f756aa5ed1fb90802dfde0cf7a9e38be` (`nightly-2026-12-06-11cd443`) instead of GitLab `8a268c6`: the launcher (0.2.109-mirror.5) installs only that Nightly, built off the old GitHub history, and GitLab `8a268c6` has no installable build. The ported code compiles unchanged against its SDK.
- Built for instance `horizon` with `horizon-launcher native-build <package> --instance horizon --version nightly-2026-12-06-11cd443` (`native-11cd443-5a5dfd29e7c6`, 146 s). `--server-output` does not work on Windows for this SDK (server engine only for Linux). Not tested in game.
- `scripts/Install-Horizon-Tool.ps1` still installs `cargo-horizon-mod` from GitLab `8a268c6` (11cd4438 is not on GitLab).
- Wave 5 integration (`test/wave5-acceptance`) builds for the same instance (`native-11cd443-962d5485604a`, 110 s). Porting progress refreshed: parity 12,124 of 13,069 entries done (93 %), `TODO.md` header and pin note, "Not yet ported" in `docs/KNOWN_ISSUES.md`. Not tested in game.

### Wave 4: vanilla recipes (M05, M11)
Built, compiles at `8a268c6`, not tested in game; details and in-game checklist in `docs/sessions/w4-vanilla-recipes.md`.
- Energized Smelter and Smelting Factories read every `minecraft:smelting` recipe (vanilla, all mods, data packs) and any `mekanism:smelting` recipe through `recipes_of_type`, as upstream. `scripts/gen_smelting.py`, its 32 generated `mekanism:smelting` copies and the `--vanilla` step are removed.
- Recipe tables are read once per data load (`tags_updated` with `ServerDataLoad`: world open, `/reload`) instead of on every machine tick; unchanged recipes are not parsed again (`Arc::ptr_eq` on each recipe's file).
- Formulaic Assemblicator memory belongs to one block entity (`mekanism_fa_token`) and expires after 60 s unused.
- Formulaic Assemblicator: crafting grid matched through the game's crafting recipes (`LevelRef::recipe_for`), formula slot, auto mode (40 ticks, 5 FE/t, 20 FE buffer), stock control, fill/empty grid, craft single/all, encode. New menu `formulaic_assemblicator` (35 slots).
- Crafting Formula: encoded formula on the item (`custom_data.mekanism_formula`), invalid mark when its recipe is gone, sneaking use clears it, tooltip, item model by state (`custom_model_data` strings).

### Wave 4: Electric Bow shot, Obsidian TNT, block entity removal (M10, M11, M12)
Built, compiles at `8a268c6`, not tested in game; details, gaps and in-game checklist in `docs/sessions/w4-bow-tnt-hooks.md`.
- Electric Bow shoots: drawn like a bow (`use_duration` 72000, bow pose); `release_using` summons a `minecraft:arrow` with `BowItem`'s draw power, 120 FE per shot (1200 FE in fire mode, a burning arrow), one arrow from the inventory; creative shoots free. The vanilla-bow hooks it used before never fired for a mod item.
- Obsidian TNT (`mekanismadditions`): fuse 100 ticks and blast radius 12 as in Mekanism, set by the `mekanism` package on the primed TNT Horizon spawns (global hooks, no namespace of its own).
- Radioactive contents of a removed block become a radiation source for every removal (explosions, `/setblock`), through `pre_remove_side_effects`; before, only a player's break did it.
- The held-item edit queues (`items.rs`, `teleporters.rs`) stay: a direct write through `ItemPlace::PlayerHand` is not safe yet (off-hand uses, unchecked call paths); the `TODO(pin-move)` notes say why.

### Wave 4: Industrial Turbine and Fission Reactor wired to Horizon (M09, M10, M12)
Built, compiles at `8a268c6`, not tested in game; structures, deviations and in-game checklist in `docs/sessions/w4-turbine-fission.md`.
- Industrial Turbine (`turbines.rs`): forms through the multiblock framework; Turbine Valve takes steam and gives energy, Turbine Vent pushes condensed water; Turbine Blades go into rotors by right click (block state `blades`, dropped with the rotor); screen with flow, energy, production and the dump mode button; state kept in NBT and across re-forming.
- Fission Reactor (`fissions.rs`): forms with fuel assembly columns and control rods; ports by mode (input, output waste, output coolant); logic adapter (activation by redstone, redstone out for temperature/waste/damage/depleted); screen with Activate, SCRAM and burn rate steps; meltdown with explosions and radiation, hot-zone dose, radiation from overflowing waste.
- Fuel chain: new item Yellow Cake Uranium with upstream's recipes (Enrichment Chamber from uranium ingots, Chemical Oxidizer to uranium oxide); ore to fissile fuel is now complete.
- `radiations.rs`: `radiate` and `irradiate_players_in` for multiblocks.

### Wave 4: side configuration, auto-eject and Configurator modes (M05, M07)
Built, compiles at `8a268c6`, not tested in game; details, NBT keys, gaps and in-game checklist in `docs/sessions/w4-sided-io.md`.
- Machines get Mekanism's side configuration per block entity (`TileComponentConfig`): a data type per side for items, fluids, chemicals and energy, enforced through Horizon capabilities per side (`ITEMS`, `FLUIDS`, `ENERGY`), saved as `mekanism_config_<items|fluids|chemicals|energy>`. Machines without it (old worlds) behave as before.
- Auto-eject per transmission (`TileComponentEjector`): output tanks through the configured output sides, output item slots every 10 ticks into neighbours (new; off until switched on).
- Energy Cube: its side config (`mekanism_sides`) now also limits other mods' energy access per side.
- Configurator modes Configurate (items/fluids/chemicals/energy), Empty, Rotate and Wrench (dismantle into the inventory); sneak + use in the air changes the mode. Configurators without a mode rotate as before.
- Machine screens have an `I/O` tab with the side config panel (side buttons and eject toggle); machine menus have 8 more data slots.

### Wave 4: Mekanism fluids as world fluids (M06, M12)
Built, compiles at `8a268c6`, not tested in game; details, gaps and in-game checklist in `docs/sessions/w4-mod-fluids.md`.
- Mekanism's 18 fluids and Mekanism Generators' 4 (`bioethanol`, `deuterium`, `fusion_fuel`, `tritium` in `mekanismgenerators`) are Horizon world fluids: content files `data/<ns>/horizon/fluid/<id>.json` written by `scripts/gen_chemicals.py` give each a source and flowing form, a fluid block and a bucket `<id>_bucket`, with upstream's sprites (`mek_liquid/`), tints, blockstates, bucket models, names and the `c:` fluid and bucket tags. Ids are the tank ids used so far, so saved tanks keep their contents; chemicals stay tank-only.
- Fluid Tank: every world fluid's bucket fills it, and an empty bucket takes 1,000 mB of any fluid that has a bucket. Machines with fluid tanks, the Electric Pump, Fluidic Plenisher and multiblock valves take and give buckets by right click, as a stand-in for upstream's fluid item slots (a whole bucket into a tank whose rules take it, else the screen opens). Electric Pump pumps world fluid sources (used up), Fluidic Plenisher places them.
- Recipes: Rotary Condensentrator deuterium, tritium and D-T fuel; Electrolytic Separator heavy water to deuterium and oxygen at twice the energy (`energy_multiplier`, now read).
- Scripts: the importer resolves `#c:` fluid tags through upstream's tag files and Generators' chemical tags, and keeps world fluids in fluid tags; `parity.py` and `validate_content.py` know world fluid files.

### Horizon pin 8a268c6 (M00)
Ported, compiles at `8a268c6`, not tested in game (needs the new Nightly in the launcher); details, API mapping, risks and in-game checklist in `docs/sessions/w3-pin-move.md`.
- Horizon pin moved from `fdc87ae` to `8a268c6`; the native code uses the new mod API (`horizon-mod-api`: parts, typed hosts, capabilities). Behaviour unchanged by intent; game ids, NBT keys and the save format are unchanged.
- `mekanism` 0.3.0 is one native + content package: the native crate and the namespaces `mekanism` and `mekanismgenerators`, assembled by `scripts/assemble_mekanism.py` into `target/package/mekanism` and built by `scripts/Build-Native.ps1` into `horizon-native-mods/`. `mekanismgenerators` is no separate mod any more; `Build-Content.ps1` removes the old `mekanism.hmod`/`mekanismgenerators.hmod`.
- The crate moved from `native/mekanism_native/api/src` to `native/mekanism_native/src`; paths live in `scripts/package_layout.py`. New `scripts/gen_native_ids.py` (block/item table for registration, checked by `validate_content.py`).

### Wave 3: HDPE chain, plastic and Glow Panels
Content only, not tested in game; details and in-game checklist in `docs/sessions/w3-hdpe-plastic.md`.
- New items `hdpe_sheet`, `hdpe_rod`, `hdpe_stick` (uncommon, as `hdpe_pellet` now too) with upstream's recipes (Enrichment Chamber: 3 pellets to a sheet; rod and stick at the crafting table) and the tag `c:rods/plastic`.
- HDPE-Reinforced Elytra: plain item on the elytra template (vanilla gliding), durability 648, repaired with HDPE sheets, wings from upstream's equipment asset; upstream recipe.
- Now craftable: Pigment Mixer, Solar Neutron Activator, Additions plastic, transparent plastic and Glow Panels (48 recipes).

### Wave 3 content parity (2026-12-07)
Built in session `w3-content-parity`, not tested in game; details in `docs/sessions/w3-content-parity.md`.
- `scripts/import_upstream.py` imports every upstream language file with all its keys (81 languages each for `mekanism` and `mekanismgenerators`), merged over the keys only this port has. Upgrade item names are built only where a language has its own `%1$s` format; otherwise English is used. `mekanism` lang parity 317 -> 3363 of 3363.
- Tags of entity types and damage types (besides blocks and items), filtered to ids that exist here: `c:entity_type/creepers|endermen`, `mekanism:entity_type/*`, `mekanism:damage_type/*`, and the vanilla damage-type tags upstream puts the radiation damage in (bypasses shield/resistance/wolf armor, no knockback, panic).
- Fix: textures of a composite model's children were not followed, so the active Smelting Factory front (`block/factory/smelting/smelting_factory_front_active`) was missing.
- Extra plain models of registered blocks that upstream selects in code (`EXTRA_MODELS`: QIO drive slots, lit Redstone Adapter, Pigment Mixer and Seismic Vibrator shafts, Digital Miner holiday screens, Thermal Evaporation block 4); nothing selects them yet.

### Wave 3: Industrial Turbine and Fission Reactor logic (M09, M10)
- `turbine.rs` and `fission.rs`: host-free simulation logic from upstream 26.3 with source paths and lines: structure postchecks on top of `multiblock::validate`, turbine steam flow, blades/coils/vents/dispersers/condensers, energy output and dumping; fission fuel burn, waste, water and sodium coolant, environment loss, damage and meltdown, burn rate limits, logic adapter modes. 25 unit tests in `logic/energy`.
- Logic built and unit-tested, not wired to Horizon (no host glue, no hooks, no content); wiring after the Horizon pin move. Details: `docs/sessions/w3-turbine-fission-logic.md`.

### M13 test matrices (2026-12-07)
- `docs/TEST_MATRIX.md`: matrix 1 (machines and generators: recipes, energy, fluids, chemicals, GUI, side settings) and matrix 2 (block entities: break, chunk unload, restart, multiplayer), each cell confirmed with date, built, blocked with reason or n.a., taken only from `docs/TESTLOG.md` and `TODO.md`. Lists doc conflicts (e.g. `docs/KNOWN_ISSUES.md` still calls Wave 2 systems not ported).
- `docs/INGAME_CHECKLIST_WAVE3.md`: one bundled in-game checklist for everything built but not tested (Energized Smelter, factories, framework leftovers, transport, QIO, Seismic, Evaporation, Boiler, radiation, gear, LAN security), grouped by test world, with `/give`/`/setblock` commands, expected results and `horizon-ctl` tags.

### Horizon requests checked against the source (2026-12-07)
- `docs/HORIZON_REQUESTS.md`: each request checked against Horizon `fdc87ae`/`99bd965` and the generated native trait. Still missing: 1 (vanilla recipes), 2 (sides per block entity), 3 (mod fluids). Not needed: 4 (Electric Bow: `release_using` + `Host::summon`), 6 (Obsidian TNT: `summon` of primed TNT with `explosion_power`). 5 (entities) mostly not needed, 7 narrowed to the block entity's last NBT on removal.
- Horizon moved from GitHub to [GitLab](https://gitlab.com/horizon-rust/horizon). Checked again at HEAD `8a268c6` (2026-12-07): requests 1, 2, 3 and 7 are solved there (`recipes_of_type` for vanilla types, capabilities per `BlockSide`, content fluids with world block and bucket, hook `pre_remove_side_effects`). Nothing needs to be sent; the blocker is now the pin to `fdc87ae` and the reorganised mod API (new TODO item in M00).
- `TODO.md` and `docs/KNOWN_ISSUES.md`: Electric Bow, Obsidian TNT and the Additions entities are no longer listed as blocked by Horizon.

### Wave 2 (M08, M09, M10/M11)
Built in five sessions, merged in `test/wave2-acceptance`. Native code not compiled, nothing tested in game; details and in-game checklists in `docs/sessions/`.
- M09 Thermal Evaporation Plant: block, valve, controller, brine to lithium with heat and solar bonus (`m09-thermal-evaporation.md`).
- M09 Thermoelectric Boiler: casing, valve, Pressure Disperser, Superheating Element, water + heat to steam (`m09-boiler.md`).
- M10/M11 Radiation: sources and doses, Radioactive Waste Barrel, Dosimeter, Geiger Counter, Hazmat Suit, debug radioactive source (`m10-radiation.md`).
- M08 QIO: Drive Array, four drives, Dashboard, Importer, Exporter, Redstone Adapter (`m08-qio.md`).
- M08 Seismic Vibrator, Seismic Reader, Security Desk (`m08-seismic-security.md`).

### M05/M07 Energized Smelter and Smelting Factories
- Energized Smelter (native, table `machine::MACHINES`, 5 FE/t, 200 ticks) and the four Smelting Factories (`factory::TYPES`), with models, textures, sound, names and recipes from upstream. Not tested in game (test plan in `docs/TESTLOG.md`).
- Workaround for the Horizon limit: `scripts/gen_smelting.py` writes the content mods' furnace recipes once more as `mekanism:smelting`; vanilla's come from the local client jar (`--vanilla`) and are not committed. Other mods' furnace recipes are missing.
- `docs/HORIZON_REQUESTS.md`: proposals for the Horizon API (vanilla recipes for native mods, per-block sides and positions in the container hooks).


### M06 Nutrition and pigments
- Nutritional Liquifier, Pigment Extractor, Pigment Mixer and Painting Machine (native, table `machine::MACHINES`) with 40 nutrition, 275 extraction, 16 mixing and 288 painting recipes, item `dye_base`; not tested in game (test plan in `docs/TESTLOG.md`).

### M06 Pressurized Reaction Chamber, Isotopic Centrifuge, Solar Neutron Activator
- Three native chemistry machines with recipes, models, sounds and names from upstream (`mekanism:reaction`, `centrifuging`, `activating`), new items `substrate` and `hdpe_pellet`, Generators chemicals (Deuterium, Tritium, Fusion Fuel) in the chemistry table. Not tested in game, see [docs/CHEMISTRY.md](docs/CHEMISTRY.md) and [docs/TESTLOG.md](docs/TESTLOG.md).
- Fix: missing bracket in `kind()` (`lib.rs`) from a merge of `main`; the native crate did not compile.

### M06 In-game acceptance (2026-11-13)
- Nutrition/pigments, pipes/tubes/conductors and Advanced Chemistry accepted in game (results in `docs/TESTLOG.md`, "M06 acceptance").
- Fix: pipes fill tanks and machines at the end at the full rate (before, about half because of the fill-fraction rule); tubes no longer get an arm to Fluid Tanks.

### M11 Gear and utilities
- Hook audit and feasibility matrix of all M11 items in `docs/ITEM_HOOKS.md` (Horizon `fdc87ae`, API 411).
- Atomic Disassembler (energy buffer, weapon bonus, vein mode), Canteen, Gauge Dropper and Dictionary as native items (`items.rs`, `gear.rs`) with assets, recipes and names from upstream. Items that are not feasible (Radiation, Modules, QIO) stay unregistered, see `docs/KNOWN_ISSUES.md`.

### M08 Storage
- Bins (Basic to Creative), Personal Chest and Personal Barrel (owner protection without Security Desk). Chargepad is open, see [docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md).

### M13 Documentation
- Install guide, known issues, contributing guide, license review and this changelog.

### M04 Generators
- Gas-Burning Generator (native): chemical tank, fuel values for Hydrogen/Ethene, GUI, sound; `electrolytic_core` and `electrolytic_separator` are craftable.

### M06 Chemistry and machines
- Electric Pump and Fluidic Plenisher (native, `pump.rs`/`pumps.rs`): water and lava out of/into the world, tank 10,000 mB, breadth-first search as upstream.
- Chemical Dissolution Chamber, Chemical Washer and Chemical Crystallizer; crystal, shard and dirty dust items for 7 metals; ore chain (1 ore to 5 ingots) tested in game, see [docs/ORE_PROCESSING.md](docs/ORE_PROCESSING.md).
- Chemical Oxidizer and Chemical Infuser ([#16](https://github.com/VitaminStack/mekanism-horizon/pull/16)). Chemical output goes to output tanks, two chemical inputs; a deadlock when ejecting under the recipe lock was fixed.
- Purification Chamber and Chemical Injection Chamber with clump items ([#14](https://github.com/VitaminStack/mekanism-horizon/pull/14)).
- Fluid and chemical tables from upstream, Fluid and Chemical Tanks (auto-eject, dumping modes, buckets, fluid rendering, GUI) ([#10](https://github.com/VitaminStack/mekanism-horizon/pull/10), [#11](https://github.com/VitaminStack/mekanism-horizon/pull/11)).

### M12 Tools and Additions
- Content mod `mekanismadditions` 0.1.0: 271 blocks (Plastic, Slick, Glow, Reinforced, Road, Transparent, Stairs, Slabs, Fences, Gates, Glow Panels, Obsidian TNT), textures pre-colored per color ([#15](https://github.com/VitaminStack/mekanism-horizon/pull/15)).
- Content mod `mekanismtools` 0.1.0: 91 items (Paxel, tool and armor sets in 6 materials, shields, spears, horse and nautilus armor), 107 recipes ([#13](https://github.com/VitaminStack/mekanism-horizon/pull/13)).

### M05 Machines
- Osmium Compressor, Combiner and Precision Sawmill ([#12](https://github.com/VitaminStack/mekanism-horizon/pull/12)). Fixes: sawdust item, missing `c:` tags.

### P0 Framework
- Shared machine framework: one tick, one recipe cache, energy acceptors; multiblock fixes (bounding blocks) ([#9](https://github.com/VitaminStack/mekanism-horizon/pull/9)).

### M02 Machines and resources
- Enrichment Chamber and Crusher with machine sounds ([#8](https://github.com/VitaminStack/mekanism-horizon/pull/8)).
- Metallurgic Infuser, infuse types and infusing recipes, block sounds as in Mekanism ([#5](https://github.com/VitaminStack/mekanism-horizon/pull/5)).
- Raw materials: ores, ingots, dust, blocks, alloys and worldgen in 26.3 format, assets, recipes, tags and names from upstream (en_us, de_de) (commit `cd48129`, preparatory work in [#1](https://github.com/VitaminStack/mekanism-horizon/pull/1) to [#3](https://github.com/VitaminStack/mekanism-horizon/pull/3)).

### M04 Generators
- Heat Generator and Solar Generator ([#7](https://github.com/VitaminStack/mekanism-horizon/pull/7)).
- Bio Generator with Bio Fuel, Advanced Solar Generator and Wind Generator (multiblock with rotor) ([#8](https://github.com/VitaminStack/mekanism-horizon/pull/8)).

### M03 and M01 Energy
- All five Energy Cube tiers and Energy Tablet ([#2](https://github.com/VitaminStack/mekanism-horizon/pull/2)).
- Basic Energy Cube complete: GUI, side I/O, item energy, saving/chunk reload ([#4](https://github.com/VitaminStack/mekanism-horizon/pull/4), [#5](https://github.com/VitaminStack/mekanism-horizon/pull/5)). Debug energy source and sink for testing.

### M00 Project base
- Basic Energy Cube prototype v0.2.0 (content + native block entity and energy) and project documentation ([#1](https://github.com/VitaminStack/mekanism-horizon/pull/1)).
- CI: content validation and energy tests (`.github/workflows/ci.yml`); workflow that generates the progress block in `README.md` from `TODO.md` ([#3](https://github.com/VitaminStack/mekanism-horizon/pull/3), [#6](https://github.com/VitaminStack/mekanism-horizon/pull/6)).
- Build scripts for content and native, test log `docs/TESTLOG.md`.

## Pull Requests

| PR | Date | Title |
|---|---|---|
| #1 | 2026-11-08 | Basic Energy Cube prototype v0.2.0 and project documentation |
| #2 | 2026-11-09 | Native test, test log and debug energy blocks (N05, N08, N10) |
| #3 | 2026-11-09 | N wrap-up: Energy Cube in-game test (N05-N10) |
| #4 | 2026-11-09 | M01: Basic Energy Cube |
| #5 | 2026-11-09 | Metallurgic Infuser, infusing recipes and block sounds (M02) |
| #6 | 2026-11-09 | docs: sync confirmed progress |
| #7 | 2026-11-09 | Heat and Solar Generator (M04) |
| #8 | 2026-11-09 | M02/M04: Enrichment Chamber, Crusher, Bio, Advanced Solar and Wind Generator |
| #9 | 2026-11-09 | P0: machine framework, recipe cache, energy acceptors; multiblock fixes |
| #10 | 2026-11-09 | M06: fluid/chemical tables, fluid and chemical tanks |
| #11 | 2026-11-09 | docs: tick confirmed TODO items, update README progress |
| #12 | 2026-11-10 | M05: Osmium Compressor, Combiner, Precision Sawmill |
| #13 | 2026-11-10 | feat(m12): Mekanism Tools content mod |
| #14 | 2026-11-10 | feat(m06): Purification Chamber and Chemical Injection Chamber |
| #15 | 2026-11-10 | feat: Mekanism Additions content mod (M12) |
| #16 | 2026-11-10 | feat(m06): Chemical Oxidizer and Chemical Infuser |

## 0.2.0 (2026-11-08)

First prototype: Osmium (ore, ingot, block), Basic Energy Cube with native companion, Windows build scripts, documentation.
