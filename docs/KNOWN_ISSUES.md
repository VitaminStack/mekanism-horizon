# Known Issues

As of 08.12.2026 (after Wave 5; last in-game acceptance: wave 1, 18.11.2026), version 0.2.0 (content mod `mekanismtools` 0.1.0; `mekanismadditions` ships in the native package since Wave 6). Collected from the blocker notes in [TODO.md](../TODO.md), [TOOLS.md](TOOLS.md), [ADDITIONS.md](ADDITIONS.md), [TESTLOG.md](TESTLOG.md) and the wave 1 session notes in [sessions/](sessions/). Content coverage against upstream: [PARITY.md](PARITY.md). Details and reasons are listed there. "Horizon limit" means: Horizon's content path or native hook API (`fdc87ae`, API 411) does not offer it.

## General

- **Prototype.** Use it only in test worlds. Save migrations and ID stability between versions are not guaranteed (M13 open).
- **Native mod required.** Machines, generators, energy and tanks only work with the native mod ([INSTALL.md](INSTALL.md)). It runs without a sandbox, with user permissions.
- **Horizon pin.** Pinned to `8a268c6` (mod API `horizon-mod-api`) since 0.3.0: ported, compiles, **not yet tested in game**; it needs a Nightly of that commit in the launcher. In-game tests so far were with `fdc87ae`. Porting risks: [sessions/w3-pin-move.md](sessions/w3-pin-move.md).
- **One native package.** Since 0.3.0 `mekanism` (with the generators) is one native package in `horizon-native-mods/`; the old content packages `mekanism.hmod` and `mekanismgenerators.hmod` must leave `horizon-mods/` (`Build-Content.ps1` removes them).
- **No configuration.** Values (tiers, energy use, material values, TNT radius) are fixed Mekanism defaults. Horizon content has no config.
- **Multiplayer, mod interop (AE2 and others), performance** with many machines, and shader compatibility are not systematically tested.
- **Transport networks (Wave 7):** cables, pipes, tubes and Thermodynamic Conductors form networks on the shared framework. Logistical Transporters stay one block entity each and route with Dijkstra over their neighbours; since Wave 8 the answers are cached per dimension until any block is replaced, a chunk loads or unloads or a transporter's sides/colour or a machine's strict input change (no `InventoryNetwork` object, so one change anywhere clears every cache of that world); colours and stack merging exist since Wave 7 ([sessions/w7-transport-nets.md](sessions/w7-transport-nets.md)). The Logistical Sorter exists since Wave 5 (gaps under "Bins, Personal Chest, Personal Barrel and Wave 5 logistics").
- **Mekanism energy only.** Cables and machines reach only Mekanism blocks: Horizon gives mods no energy access to foreign blocks.

- **Transmitter networks (Wave 5, built, not tested in game).** Universal Cables, pipes and tubes form networks with a shared buffer ([sessions/w5-networks.md](sessions/w5-networks.md)); each transmitter keeps its share in its own NBT. Gaps: (Wave 7: Push/None sides of pipes and tubes now refuse fills from other mods), one push enters at most the touched transmitter's free room, an acceptor's per-insert limit can be met once per member and tick, an empty pipe of a network refuses another fluid since Wave 8 (not while a network tick is inserting, and not for a pipe in no network yet), no network redstone mode (the Network Reader exists since Wave 5). Conductors moved onto the framework in Wave 7; Logistical Transporters keep their per-block logic.
- **Energy to other mods** goes through cables only (Horizon's `ENERGY` capability, Wave 5, not tested in game); cubes and generators still push only into Mekanism blocks.
- **Mod fluids (built, not tested in game).** The 22 Mekanism and Generators fluids are world fluids with block and bucket since Wave 4 (`docs/sessions/w4-mod-fluids.md`). Missing: light level, density, temperature and viscosity (Horizon's world fluid has no such fields), a drinkable Nutritional Paste Bucket, fluid item slots (machines take buckets by right click instead; the Dynamic Tank only on its valves). Tank contents of mod fluids are drawn as water in the fluid's colour.
- **Native tests do not run with `cargo test`.** The crate `native/mekanism_native` depends on Horizon's mod API SDK and is built only by the launcher (a local type check needs the SDK source, see the session doc). CI only checks content validation and `logic/energy`.
- **Line-ending warnings** (`LF will be replaced by CRLF`) on `git add` under Windows are harmless.
- **Parity "blocked" (Wave 7).** Since Wave 7 parity entries that Horizon/host cannot carry are `blocked` with a reason (CTM, OBJ/custom-loader models, Java renderers and worn armour, baby mobs, Mekanism code registries, neoforge namespace); 370 stay `missing`, among them 280 GUI sprites and other assets nothing draws yet. Counts and reasons: [sessions/w7-content-parity.md](sessions/w7-content-parity.md). `docs/PARITY.md` named local commits as "Upstream" in Waves 6/7 before the fix; it now names `ae01d09`. `gen_additions.py` re-tints PNGs byte-differently with newer Pillow (no visible change).
- **Wave 8 special recipes (not tested in game).** Bin insert does not move the excess of stacked inputs into the bin (Horizon's `item_crafted` cannot change the grid); bin extract uses the stack size bins last saw (64 otherwise); energy conversion (redstone) works in the energy slot of `process.rs` machines only. Details: [sessions/w8-missing-native.md](sessions/w8-missing-native.md).
- **Upstream references.** The parity pin is `ae01d09a275377d697e466d54f9119dc809df32e` (branch `26.3`), recorded in `docs/PARITY.md` since Wave 7. `31bb4906` (TODO header, `docs/CHEMISTRY.md`, `docs/GENERATORS.md`) and `330b7b4d` (`docs/TESTLOG.md`) stay as historical references of the comparisons made then.

## Machines and generators

These apply to all of the following: Metallurgic Infuser, Enrichment Chamber, Crusher, Osmium Compressor, Combiner, Precision Sawmill, Purification/Injection Chamber, Chemical Oxidizer and Infuser, Chemical Dissolution Chamber, Washer and Crystallizer.

- Energy slot, upgrade slots and redstone modes (Disabled/High/Low/Pulse) exist since wave 1 ([sessions/m07-machine-framework.md](sessions/m07-machine-framework.md)). Speed x8 is accepted in game; Energy and Muffling are not tested in game. Chemical (Wave 7) and, since Wave 8, Anchor (Digital Miner), Filter (Electric Pump), and speed/energy on the Digital Miner, Electric Pump, Fluidic Plenisher and factories work (built, not tested in game, [sessions/w8-upgrades-miner-pump.md](sessions/w8-upgrades-miner-pump.md)). Redstone and redstone blocks charge the Miner, pumps and plenisher through their energy slots since Wave 10. Stone Generator works since Wave 9 (cobblestone/stone replace target of the Digital Miner); XP Containment is an item without effect (no recipe XP); the anchor-only blocks (Teleporter and others) have no upgrade slot.
- Energy pushed into pumps, plenishers and factories through Horizon's energy capability by another mod can exceed the upgraded capacity (the buffer is declared at the most any upgrades allow); the excess is clamped away at the next tick (as for machines). Cables respect it.
- Wave 7 (not tested in game, [sessions/w7-upgrades-persist.md](sessions/w7-upgrades-persist.md)): machine and factory items keep upgrades, energy and chemical/fluid contents, and shift-click reaches the energy and upgrade slots. Wave 8: factories take upgrades (the Tier Installer moves a machine's over), explosions and commands keep the contents (read from the block entity while the loot is rolled, not tested in game). Missing: hoppers do not reach the energy/upgrade slots; side config and the stored chemical in the tooltip are not on the item; the Digital Miner and pumps have no energy slot, and their buffer is one static size, so the Miner's use is clamped to it with many speed upgrades.
- Side configuration and auto-eject per side exist for machines since Wave 4, not tested in game ([sessions/w4-sided-io.md](sessions/w4-sided-io.md)). Wave 9 (not tested in game, [sessions/w9-sideconfig-2.md](sessions/w9-sideconfig-2.md)): machines placed before Wave 9 keep the old static layout until reconfigured; new machines start with upstream's default layouts, the dropped item keeps side config and strict input, the Configuration Card copies strict input. Missing there: the energy slot as a side type, separate `_1`/`_2` input and output types (upstream's `_1`/`_2` defaults map to the plain input/output), heat. Factories have item and energy side config since Wave 9 (Configurator, Card, kept on the item), and since Wave 10 an I/O panel on their screens with the eject toggle (item auto-eject) and strict input colours, and a Tier Installer upgrade keeps the machine's item/energy side config and strict input ([sessions/w10-sideconfig-3.md](sessions/w10-sideconfig-3.md), not tested in game). Still missing: config for a factory's chemical tank, the energy slot as an item side type (Wave 10: left out, see the session doc). Generators have no side config upstream (fixed energy sides, no ejector component), so nothing is missing there.
- Infuse contents and energy do not stay on the item when the block is broken (Metallurgic Infuser).
- Recipe changes and chunk unload are not tested for every machine.
- Bar colors are approximated. The GUI layout is simplified (176x166 instead of Mekanism's larger interface for the Chemical Infuser).
- Purification/Injection take chemicals from items for now (flint: oxygen, salt: hydrogen chloride). Water vapor recipes only work once a machine exists that produces it.
- Chemical Oxidizer/Infuser: chemical item slots since Wave 7 (built, not tested in game, [sessions/w7-recipe-outputs.md](sessions/w7-recipe-outputs.md)); no auto-eject switch (always all sides), recipe-pair check for item fills since Wave 8 (not for pipes), no arrow animation. Crafting recipes (`mek_data` with Dynamic Tank) are missing until Dynamic Tank/Personal Storage exist. Test with `/give`.
- Item outputs with a chemical second output: upstream has none besides the Reaction Chamber, which is built (`Reaction`); nothing is missing in the recipe system (checked in Wave 7, [sessions/w7-recipe-outputs.md](sessions/w7-recipe-outputs.md)).
- Ore chain ([ORE_PROCESSING.md](ORE_PROCESSING.md)): the Washer takes a water bucket in a slot since Wave 7 (and still by right click); wrong slurry in the Washer input blocks it (Horizon's `accepts` hook does not know the position or the other tank).
- Tank item slots (Waves 7 and 8, built, not tested in game, [sessions/w7-recipe-outputs.md](sessions/w7-recipe-outputs.md), [sessions/w8-tank-slots-2.md](sessions/w8-tank-slots-2.md)): Oxidizer, Infuser, Washer, Electrolytic Separator, Dissolution Chamber, Crystallizer, Isotopic Centrifuge, Rotary Condensentrator, Nutritional Liquifier, Pigment Extractor/Mixer, Painting Machine and Solar Neutron Activator fill or drain chemical items (Chemical Tanks, Jetpack, Scuba Tank, Flamethrower, Gauge Dropper) and buckets. Side config and hoppers reach them (fills are Input, drains and bucket outputs Output; the `_1`/`_2` types are one); hoppers take only from bucket output slots, a filled chemical item stays in its drain slot until taken by hand. The Pressurized Reaction Chamber has no tank item slots upstream. Slots sit in free spots of the 176 x 166 screen, not at Mekanism's places. The Liquifier's food container (bowl) output slot is still missing.
- Machine sounds, tooltips and crafting recipes are not checked in-game everywhere ([TESTLOG.md](TESTLOG.md)).

## Energized Smelter and Smelting Factories (built 30.11.2026, not tested in game)

- Since Wave 4 they read every `minecraft:smelting` recipe (vanilla, all mods, data packs) plus any `mekanism:smelting` recipe through Horizon's `recipes_of_type`, as upstream; the `gen_smelting.py` copies are gone ([sessions/w4-vanilla-recipes.md](sessions/w4-vanilla-recipes.md)). Not tested in game.
- Recipe tables are read once per data load (world open, `/reload`, through `tags_updated`), not per tick.
- Recipe experience is not given or modelled: upstream 26.3 machines pop recipe XP (`TileEntityRecipeMachine`) and take the XP Containment upgrade, which therefore has no effect here.

## Energy Cube

- The per-side path through Horizon's `insert_faces` is not tested with a real source (debug blocks write NBT directly).
- Restart test of the side setting, crafting recipe in-game and tooltip with energy are open.
- Tablet does not stack (`max_stack_size` 1): test open.
- One-time, non-reproducible jump from 252,000 to 504,000 FE in test M01. Probably item energy, not duplication (see TESTLOG).

## Tanks and chemistry

- Fluid display is wrong with a **shader pack** (Bliss). The cause is in Horizon's shader path for `draw_fluid_box`. It is correct without shaders.
- Production of many fluids/chemicals is still missing (Dissolution Chamber, Washer, Crystallizer, Neutron Activator and others).
- **Electric Pump:** pumps water, lava and Mekanism's world fluids (no heavy water through the filter upgrade, no upgrades at all), no fluid container slots, no redstone control, no reset by sneak-right-click (it resets itself when no source is found any more). Water in waterlogged blocks (kelp, seagrass) is not pumped. Tank output goes only upward, like Mekanism.
- **Fluidic Plenisher:** accepts water, lava and Mekanism's world fluids. Replaceable blocks are a fixed list (grass, fern, bush, vines, fire, glow lichen), because Horizon does not expose `canBeReplaced`. No upgrades, no redstone, water in the Nether does not evaporate.
- **Gas-Burning Generator:** tank reachable from all sides, no item slots, see [GENERATORS.md](GENERATORS.md).
- Full tanks, throughput limits and world-restart tests are not complete.

## Bins, Personal Chest, Personal Barrel and Wave 5 logistics

- **Bins hold only plain items.** The Bin rejects items with components (enchantments, names, damage). Mekanism stores the whole stack.
- **Creative Bin:** capacity `i32::MAX` instead of `Long.MAX_VALUE` (Horizon's item counters are 32 bit).
- **Side configuration and redstone control of the Bin:** upstream has none (`MekanismBlockTypes.createBin`: `.without(AttributeRedstone.class)`, no `withSideConfig`), so nothing is missing. The lock only works with sneak-right-click on the front. Items with components stay refused (Wave 8: the host's item calls the bin uses work by item id, see [sessions/w8-logistics-2.md](sessions/w8-logistics-2.md)).
- **Hopper on the Bin:** a hopper sees two slots (input and a window of up to one stack). Whether a hopper below empties it fast enough is not measured.
- **Personal Chest/Barrel security.** The owner is the placer's UUID in the block entity NBT. It is checked on right-click and on break; private unless the owner's Security Desk sets another mode (see the Seismic Vibrator and Security Desk section). Explosions, pistons and mods that read block entities directly bypass it. Operators are always allowed.
- **No custom look in the menu:** it uses `minecraft:generic_9x6`, without a Mekanism texture.
- **Chargepad** (Wave 5, not tested in game): charges through Horizon's item energy capability at the player's slots (the old blocker is gone). It takes energy on every side (upstream: back and bottom only; Horizon's energy faces are per block type), charges no Curios slots, and has no active light or particles. Robits on it are charged since Wave 6.
- **Logistical Sorter** (Wave 5, not tested in game, [sessions/w5-logistics.md](sessions/w5-logistics.md)): filter text comes from the item on the cursor (no text entry in Horizon's mod screens), so there are no wildcards; item filters compare ids only (fuzzy and exact match alike); min/max change by one per click; colours act since Wave 7 (the sent stack takes the filter's or the default colour and only passes transporters of that colour or none; not tested in game); 26.3 has no material filter; items a transporter cannot deliver do not return to the sorter; no sound; a transporter shows no arm toward the sorter; settings are not kept on the item when the sorter is broken; at most 16 filters.
- **Configuration Card** (Wave 5, not tested in game): copies side config, eject, redstone mode and the filters/settings of the Sorter, Oredictionificator and Digital Miner. Not copied: frequencies, QIO filters, upgrades. A paste onto a running Digital Miner does not restart its scan. Machine-to-factory pastes are allowed, but factories read no side config or redstone mode yet.
- **Network Reader** (Wave 5, not tested in game): a network is the connected run of transmitters of one kind (arms of the block states), summed per block, since the port has no shared networks yet; no throughput and no needed amount, at most 4,096 blocks.
- For the in-game test, see [TESTLOG.md](TESTLOG.md), section M08.

## Tools (`mekanismtools`)

See the table in [TOOLS.md](TOOLS.md). In short:

- **Paxel** makes dirt paths since Wave 5 (not tested in game, [sessions/w5-entities-paxel.md](sessions/w5-entities-paxel.md)); the shovel rule is coded from vanilla's `shovel.json`, a data pack that changes it is not followed.
- **Paxel recipe** starts undamaged. It does not average the durability of the ingredients.
- **Shield** shows the vanilla model instead of the Mekanism texture (Horizon's special model renderers draw only JSON models).
- **Durability tooltip** ("HP", Wave 5) is appended at the end of the tooltip. **Mob spawn equipment** (Wave 5) is never enchanted, and its rolls are not drawn from the level's random (seeded by a copy of its state and the spawn position).
- **Armor trims**: Mekanism's trim materials and palettes ship since Wave 6 (not tested in game, [sessions/w6-content-parity.md](sessions/w6-content-parity.md)); no advancements.
- Pending tests: shield blocking, spear, horse/nautilus armor, anvil repair, enchanting, restart, multiplayer.

## Additions (`mekanismadditions`)

See [ADDITIONS.md](ADDITIONS.md). In short:

- **Obsidian TNT** (Wave 4, not tested in game, [sessions/w4-bow-tnt-hooks.md](sessions/w4-bow-tnt-hooks.md)): radius 12 and fuse 100 ticks come from the native code in the `mekanism` package; without it (Additions alone) it explodes like vanilla TNT. Set off by another blast it keeps vanilla's short fuse (10 to 29 ticks instead of 12 to 36). No lava particles, no own entity type (it is a primed `minecraft:tnt`).
- **Plastic Road** has no speed boost. **Glow/Transparent** have no emissive/CTM and no face culling.
- **No lava fluid logging** for fences, slabs and Obsidian TNT.
- **Walkie-Talkie** (Wave 5, not tested in game): on/off and channel only; no radio (upstream's voice server, off by default there, needs microphone input and audio streaming Horizon does not have). The channel changes by a plain right click while on (no mode key).
- **Not built:** baby mobs and spawn eggs (no creeper/skeleton/enderman template for content entity types), balloons (an own entity type only fits as `mekanism:balloon`); see [sessions/w5-entities-paxel.md](sessions/w5-entities-paxel.md).
- Open in-game: crafting in the grid, Slick recipe in the Enrichment Chamber, Slick friction, inventory items, restart/chunk unload.

## Advanced chemistry machines (M06)

Pressurized Reaction Chamber, Isotopic Centrifuge and Solar Neutron Activator are accepted in game since 13.11.2026 ([TESTLOG.md](TESTLOG.md), "M06 acceptance"). Not tested: Reaction Chamber without energy, Activator in other biomes, the 2-block height. In Mekanism, the Centrifuge and the Activator are two blocks high. The second bounding part is missing here (see [CHEMISTRY.md](CHEMISTRY.md)). Reaction recipes with plutonium/polonium pellets are in since Wave 5 (`docs/sessions/w5-nuclear-chain.md`, not tested in game).

## Not yet ported

Missing blocks and items per mod: [PARITY.md](PARITY.md). In short (Mekanism Core unless noted, as of 08.12.2026 after Wave 6):

- **Machines and blocks:** none missing in Mekanism Core since Wave 6 ([PARITY.md](PARITY.md) lists what is left per category).
- **Gear and items:** Upgrade item entry (`mekanism:upgrade`). The Robit (Wave 6, not tested in game) is a cat-template living type: no crafting or repair window, only the base skin drawn, cat sounds and cat habits stay ([sessions/w6-robit-qio.md](sessions/w6-robit-qio.md)). The Portable QIO Dashboard (Wave 6) is a chest menu, not the Dashboard screen.
- **Additions:** balloons (Wave 6, [sessions/w6-additions-fold.md](sessions/w6-additions-fold.md)) are a content living type on the parrot template, as the Robit: drawn by an entity renderer, popped by a hit. Gaps: the parrot's hit box (0.5 x 0.9 instead of 0.4 x 0.45), its own behaviour switched off only through `NoAI`/`NoGravity`/`Silent` in the summon data (not tested in game), free balloons' motion is not saved (a reload restarts it at 0.04 up), the renderer draws the default colour for a frame before the synced colour arrives, and the latched balloon is drawn at the balloon's position (upstream adds the latched entity's interpolated offset). Baby mobs and their spawn eggs are not registered (no stand-in; upstream values only, `baby_logic.rs`).
- **Built, but not tested in game:** Thermal Evaporation Plant, Thermoelectric Boiler (heated coolant not ported), Industrial Turbine and Fission Reactor (Wave 4), Fusion Reactor, Lasers, SPS, pellets and antimatter, Logistical Sorter, Chargepad, Configuration Card, Network Reader (Wave 5), Resistive and Fuelwood Heater, Industrial Alarm, Dimensional Stabilizer, Cardboard Box, Modification Station, Meka-Tool, MekaSuit, Robit, Portable QIO Dashboard (Wave 6). Notes: [TODO.md](../TODO.md) and `sessions/w4-*.md`, `sessions/w5-*.md`, `sessions/w6-*.md`.
- **Horizon limit:** general entity types are not synced, drawn or moved on clients at the pin; the Robit works around it with a cat-template living type ([HORIZON_REQUESTS.md](HORIZON_REQUESTS.md), request 5).

Current status: [TODO.md](../TODO.md).

## Reporting bugs

Open a GitHub issue with the Horizon build (commit/nightly), native build name, mod versions, steps to reproduce and a log excerpt. See [CONTRIBUTING.md](../CONTRIBUTING.md).

## Gear and utilities (M11)

Details and feasibility per item: [ITEM_HOOKS.md](ITEM_HOOKS.md).

- **Items:** The HDPE-Reinforced Elytra is registered since Wave 3 (plain elytra, [sessions/w3-hdpe-plastic.md](sessions/w3-hdpe-plastic.md)). The Crafting Formula works since Wave 4 (encode, invalid mark, sneak-use clear; not tested in game). The Portable QIO Dashboard is registered since Wave 6 (chest-menu window, not tested in game).
- **Wave 6 modules** ([sessions/w6-modules-meka.md](sessions/w6-modules-meka.md)): Modification Station, Meka-Tool and MekaSuit built, not tested in game. Every module type has its effect (follow-up, §3b there) except Color Modulation, which the station refuses (no worn MekaSuit look to colour, [HORIZON_REQUESTS.md](HORIZON_REQUESTS.md) §9, and no colour input at the station), and the Hydrostatic Repulsor's swim boost (no swim speed attribute, §10). Partial: Shearing (mobs only), Farming (vanilla transforms), Gravitational flight is taken from survival players without a powered unit (the grant is saved, the mod's list is not), Dosimeter/Geiger on the action bar, boost key fixed to left Control. Mode-change key is sneak + use on the Meka-Tool only, no Module Tweaker, no worn MekaSuit model, the Meka-Tool shows the Disassembler model.
- **Wave 1 gear** ([sessions/m11-gear.md](sessions/m11-gear.md)): Flamethrower, Free Runners and Scuba are accepted in game. The Flamethrower is a hitscan cone instead of a flame entity, Heat mode acts like Combat. Jetpack, Armored Jetpack and Armored Free Runners are built but not accepted in game. No armor model on the body, no key binding for modes (sneak + right-click instead), the Scuba Tank is on by default.
- **Electric Bow** (Wave 4, not tested in game, [sessions/w4-bow-tnt-hooks.md](sessions/w4-bow-tnt-hooks.md)): shoots plain `minecraft:arrow` only (no spectral or tipped arrows), no bow enchantments (Power, Punch, Infinity, Multishot, Piercing), no random spread, the shooter's own motion is not added. A sneak + right-click (fire mode) may still show a short draw on the client. The energy of a shot is paid at the next tick of the held slot.
- **Atomic Disassembler**: only the modes Normal and Vein Mining (sneak plus right-click). Slow, Fast and Off are missing. The mining speed is a fixed component. Energy only charges through Horizon's cubes and tablet logic, with no charging slot in the item. Without energy it mines nothing.
- **Canteen**: refill by right-click on a tank with Nutritional Paste (1,000 mB), because the Nutritional Liquifier (M06 group 6, untested in-game) only knows vanilla food and does not fill chemical items.
- **Gauge Dropper**: works on block tanks and machines with a fluid tank, not on GUI gauges.
- **Dictionary**: checks a generated tag list (Horizon cannot list tags). So it knows no tags outside the content mods and fewer vanilla tags.
- **Canteen**: gives no saturation. A drunk hunger point drops again at saturation 0 like any other (whether the original gives saturation is not checked).
- **Dictionary (offhand)**: Horizon offers no read access to the offhand. The item there is only recognized after the next swap (`on_equip`), not right after loading the world.
- **Item changes** (energy, fill level, mode) take effect with up to one tick of delay: use hooks must not write the inventory, so the change is applied in the next `inventory_tick`. When the stack is rebuilt, other components are lost, but these items have none.
- **Numeric values** (capacities, costs, step sizes) are Mekanism's default values to the best of our knowledge, not read from the Java source (sparse checkout without `src/main/java`).

## Pipes, Tubes, Conductors (M06)

Basic tiers accepted in game on 13.11.2026. Not tested: Advanced to Ultimate tiers, 200+ pipes, chunk unload, sounds, tooltips, crafting recipes.

- **Networks (Wave 5, not tested in game)**: pipes and tubes share one tank per network (sum of capacities) and send it whole per tick; see [sessions/w5-networks.md](sessions/w5-networks.md). The 13.11.2026 acceptance was of the old per-block logic.
- **Side modes (Wave 5)**: Normal/Push/Pull/None by Configurator (Configurate mode, sneak cycles the clicked face). Push/None do not stop Horizon's own fluid path from filling the pipe.
- **Model**: Mekanism's OBJ models (custom loader) are missing in Horizon. The parts are cuboids. Since wave 1 the selection box follows the arms (`0cd5d54`).
- **Connections** (`down`..`east`) of network members are redrawn only after a change next to them, a formation or a chunk load (Wave 5); conductors too since Wave 7.
- **Heat**: conductors, the Heat Generator, heaters and the Boiler. Since Wave 7 one network round per server tick (first ticking member runs it, only members that ticked in this or the last tick take part); a conductor in a chunk that does not tick sits out and its heat stays put, and a ticking neighbour in the same network exchanges nothing with it that tick. Pipes and tubes give no fluid to other mods on any side (their `fluid_gate` third field, drain, is false; upstream's transmitter handlers do not allow extraction either).

## Wave 1: cables, transport, multiblocks, teleport, special machines (accepted in part on 18.11.2026)

Results: [TESTLOG.md](TESTLOG.md), "Wave 1 acceptance". Session notes: [sessions/](sessions/).

- **Universal Cables** (4 tiers): shared network since Wave 5 (built, not tested in game, [sessions/w5-networks.md](sessions/w5-networks.md)). Generators output only to the front and the bottom, and the cable shows no arm to generators. The Basic Solar Generator outputs only downward. Load test (100+ cables), chunk borders and redstone are open.
- **Logistical Transporters**: accepted in game (Pull by sneak + right-click on an arm, items flow chest to chest). Not tested in game: tier speeds, Restrictive, Diversion with redstone. Dijkstra over at most 512 blocks, colours and stack merging since Wave 7 (not tested in game), no path prediction, path cache and machine strict-input colours since Wave 8 (not tested in game; strict input is set on the machine's I/O panel, not copied by the Configuration Card, and only machines have it, no factories). Two full transporters that want to swap stacks can block each other (nothing is lost).
- **Factories** (36 with the 4 Smelting Factories) and **Tier Installers**: built, not accepted in game. The capacity formula differs from the original.
- **Dynamic Tank** and **Induction Matrix**: accepted in game. Higher cell/provider tiers are untested. Contents live in the master block: if it is destroyed without a neighboring member, they are gone. Forming and dissolving are polled and can take up to about 10 s. No energy/item slots, no redstone output.
- **Teleporter, Portable Teleporter, Quantum Entangloporter**: accepted in game for teleport, items and energy. Entangloporter fluids, chemicals and members in different dimensions are not tested. Frequencies are written only when the world is saved: after a crash, changes since the last autosave are lost, and Entangloporter contents can be duplicated. Channel selection by buttons instead of a text field; GUI labels overlap.
- **Digital Miner**: accepted in game (Wave 1). Wave 8/9 (not tested in game, [sessions/w9-digital-miner.md](sessions/w9-digital-miner.md)): upgrades (speed, energy, anchor, stone generator), energy slot, redstone control, a replace target slot under each item filter and the tag filter (Wave 10; "replacement required" is one toggle for all), item filters by exact block or by mod id, and the finished search queue is saved (every 5 s, up to 60,000 blocks, packed; a loaded running miner with the same settings and filters mines on from it, larger searches still restart). Still simplified: static buffer 100,000 FE (use clamped to it), 9 item filter slots + one block tag (no per-filter enable toggles, no NBT/tag-by-name filters), no XP containment, no pull-from-inventory-above for replacements, no side configuration.
- **Oredictionificator**: accepted in game. At most 8 filters, tags only from the generated table. The GUI hint overlaps "Inventory".
- **Formulaic Assemblicator** (Wave 4, built, not tested in game, [sessions/w4-vanilla-recipes.md](sessions/w4-vanilla-recipes.md)): crafts through the game's crafting recipes. Not ported: upgrades, redstone control, side config and auto-eject, ghost items of the formula in the grid, grid slots locked in auto mode, flushing a cached grid match on `/reload` (it refreshes when the grid changes). Hoppers check stock slots against the formula's stored item ids only: an item that fits through a tag is refused at the hopper. Assemblicators placed before the pin move may need to be re-placed if they have no block entity. Buttons are coloured squares with a letter (tooltips name them).
- **Log**: warning on load for the placed feature `mekanism:salt`.

## Seismic Vibrator and Security Desk (Wave 2, built 06.12.2026, not tested in game)

Details: `docs/sessions/m08-seismic-security.md`.

- **Seismic Vibrator:** takes energy on every side (upstream: back only; Horizon's energy faces are per block type). No energy slot, no piston animation, no vibration game event (sculk sensors), no computer methods. Clicking the top half opens nothing (Horizon has no call to open another block's menu).
- **Seismic Reader:** the column is printed in chat (runs of equal blocks from the feet down, then the counts), not in a screen: Horizon has no item screens. At most 48 runs are listed.
- **Security Desk:** one mode per owner, set at the desk, for all blocks that owner placed; without a desk the block's own default applies (Personal Chest/Barrel private, everything else public). No per-block security tab, no override toggle, no item security (lock/unlock slots), players who lose access keep an open menu until they close it. Trusted players are added with `/mekanism_security trust <player>` (online players only; Horizon's mod screens have no text entry). Operators (level 2+) always have access (upstream's `opsBypassRestrictions` defaults to false). Its crafting recipe (with the Network Reader) is imported since Wave 5.
- **Owners:** only blocks placed after this change have an owner (machines, factories, generators, pumps, energy cubes, fluid and chemical tanks, Teleporter, Quantum Entangloporter, M08 special blocks, personal storage). Bins have no security, as upstream (`createBin` removes it). Transmitters and multiblock shells: no security here (not checked against upstream). A cube or tank item placed again gets the placer as new owner (the owner is not kept on the item).
