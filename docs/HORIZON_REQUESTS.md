# Requests for the Horizon API

Drafts for issues or pull requests in Horizon, for the parts of Mekanism that the native hook API cannot express. Base: Horizon `fdc87ae` (nightly 2026-11-08, native hooks API 411), the version this port is pinned to. Every finding below comes from this repository's notes (paths in each section). The Horizon source after `fdc87ae` was **not** checked: a newer build may already offer some of this. Check that before sending a request.

Order: by how much of Mekanism one change unlocks.

| # | Request | Unlocks | Workaround now |
|---|---|---|---|
| 1 | Vanilla recipes for native mods | Energized Smelter and Smelting Factories with all furnace recipes, Formulaic Assemblicator, Crafting Formula | Furnace recipes copied as `mekanism:smelting` (`scripts/gen_smelting.py`), without other mods' recipes |
| 2 | Sides per block entity, position in the container hooks | Side configuration of all machines, Configurator modes, Rotary Condensentrator input/output by mode, Chemical Washer input check, Gas-Burning Generator front | none |
| 3 | Mod fluids (fluid, world block, bucket) | 22 buckets and 22 fluid blocks of Mekanism and Generators, Fluidic Plenisher with Mekanism fluids | fluids only in tanks |
| 4 | Projectiles from mod items | Electric Bow | none (a hitscan shot would not be a bow) |
| 5 | Native entities | Robit, Balloons, baby mobs, spawn eggs, walkie-talkie network | none |
| 6 | Explosion strength | Obsidian TNT radius 12 and fuse time | vanilla TNT behavior |
| 7 | Saved data per entity, block breaks without a player | Radiation doses of mobs, radiation from blocks broken by explosions or pistons | only players carry a dose; only player breaks let radiation out |

## 1. Vanilla recipes for native mods

**Problem.** A native mod can read recipe types outside `minecraft`, but no `minecraft:*` type. Mekanism's Energized Smelter runs every furnace recipe, and the Formulaic Assemblicator every crafting recipe.

**State at `fdc87ae`** (from [sessions/m08-special-machines.md](sessions/m08-special-machines.md), "Blockers", and [sessions/m07-machine-framework.md](sessions/m07-machine-framework.md)):
- `native_recipes_of_type` returns only `recipes().custom.get(kind)` (`crates/horizon-client/src/game/native_hooks.rs:11288-11293`).
- `custom_type` (`crafting.rs:1333-1337`) keeps only types with `:` and without the prefix `minecraft:`. The loader (`crafting.rs:1546-1559`) routes `minecraft:crafting_*` into `crafting` and the cooking types into `cooking`; neither is exposed.
- `native_recipes` (`native_hooks.rs:11359`) is not in the host trait; `docs/native-mods.md:4999-5001` lists `recipes` under "not yet in the trait".

**Proposal.** Either of these, read-only:
- `recipes_of_type("minecraft:smelting")` (and the other cooking and crafting types) returns the recipes as the JSON the loader read, as it does for custom types today; or
- `recipes` in the host trait, as `docs/native-mods.md` already plans.

A helper that matches a crafting grid (`match_crafting(grid) -> Option<ItemStack>`) would spare every mod its own shaped/shapeless matcher, but the JSON is enough.

**Unlocks.** Energized Smelter and the 4 Smelting Factories with every mod's furnace recipes (and without the copy step), the Formulaic Assemblicator and the Crafting Formula. `scripts/gen_smelting.py` and the `mekanism:smelting` copies can then go.

## 2. Sides per block entity and the position in the container hooks

**Problem.** Mekanism lets the player choose per machine and per side what goes in or out (items, fluids, chemicals, energy, heat), and the Configurator switches it. In Horizon the sides belong to the block type.

**State at `fdc87ae`** (from [sessions/m07-machine-framework.md](sessions/m07-machine-framework.md), [CHEMISTRY.md](CHEMISTRY.md), [ENERGY-CUBE.md](ENERGY-CUBE.md), [GENERATORS.md](GENERATORS.md)):
- Hopper faces are part of `ModContainer` (`faces`), declared once per block type.
- Energy faces (`insert_faces`/`extract_faces`) are per block type.
- `block_entity_accepts_fluid` gets the block, the tank number and the fluid, but no position and no block entity data. So the Rotary Condensentrator cannot refuse input by its mode, the Chemical Washer cannot refuse the wrong slurry, and the Gas-Burning Generator's tank is open on all sides.

**Proposal.**
- The item, fluid and energy access hooks (`accepts`, insert, extract, the faces queries) get the block position (or the block entity's NBT), so a mod can answer per block; or
- a per-block-entity override of the faces, read from the block entity (for example a hook `block_entity_faces(pos, kind) -> faces`).

**Unlocks.** Side configuration of all machines and the Configurator modes; correct Rotary, Washer and generator sides. It also lets the machines auto-eject per side as in Mekanism.

## 3. Mod fluids

**Problem.** Mekanism registers world fluids (brine, lithium, heavy water, steam, the acids and others; Generators adds deuterium, tritium, fusion fuel, bioethanol) with a block and a bucket each. Horizon content has no registry for fluids ([CHEMISTRY.md](CHEMISTRY.md)); tanks store any fluid id, but nothing can be placed or carried in a bucket.

**Proposal.** A content declaration for a fluid (`data/<mod>/horizon/fluid/<id>.json`: textures, color, viscosity, temperature, light) that also registers its source and flowing block and a bucket item, plus the native fluid item API for slot filling (tank to bucket and back).

**Unlocks.** 22 bucket items and 22 fluid blocks, the Fluidic Plenisher and Electric Pump with Mekanism fluids, water buckets for the Washer through the same path.

## 4. Projectiles from mod items

**Problem.** Horizon draws and shoots only `minecraft:bow` (hard-coded), and the host API has no call to spawn an entity or a projectile ([TESTLOG.md](TESTLOG.md), "Wave 1 acceptance"; [sessions/m11-gear.md](sessions/m11-gear.md)). The hooks `arrow_loose`, `entity_shoot_bow` and `living_get_projectile` exist ([ITEM_HOOKS.md](ITEM_HOOKS.md)) but only fire for the vanilla bow.

**Proposal.** A bow component for mod items (draw animation and shot as for `minecraft:bow`), or a host call `spawn_projectile(kind, pos, velocity, nbt)`.

**Unlocks.** Electric Bow. A spawn call would also give the Flamethrower a real flame entity instead of its hitscan cone.

## 5. Native entities

**Problem.** Content `entity_type` files take a vanilla template and attributes: vanilla AI and model under a new id. Own behavior, models, biome spawns, interaction and network data are missing ([ADDITIONS.md](ADDITIONS.md)).

**Proposal.** Native entity hooks: tick, interaction (right-click on the entity), saved data, client sync, and a model or renderer reference; biome spawn rules in content.

**Unlocks.** Robit, the Additions' balloons, baby mobs, spawn eggs and the walkie-talkie network. This is the largest request and the one with the least gain per effort.

## 6. Explosion strength

**Problem.** A content block can only take over the `tnt` template: radius 4, fuse 80 ticks ([ADDITIONS.md](ADDITIONS.md)). Whether the host has a call to cause an explosion was not checked.

**Proposal.** Fields `explosion_power` and `fuse_ticks` on the `tnt` template, or a host call `explode(pos, power, fire)`.

**Unlocks.** Obsidian TNT as in Mekanism (radius 12).

## 7. Saved data per entity, and block breaks without a player

**Problem.** Mekanism keeps a radiation dose on every living entity (`MekanismAttachmentTypes.RADIATION`) and lets a block's radioactive chemicals out whenever the block is removed (`TileEntityMekanism.preRemoveSideEffects`). The port keeps doses per player uuid in its own world file ([sessions/m10-radiation.md](sessions/m10-radiation.md)); a mob has no place for mod data that is saved with it. `destroy_block` is a player's break (`BlockEvent.BreakEvent`), so explosions, pistons and `/setblock` remove a waste barrel without its radiation getting out. Whether a block-entity removal hook exists after `fdc87ae` was not checked.

**Proposal.** A saved, mod-owned compound per entity (read and write by entity id, like the block-entity NBT), and a server hook when a mod block entity is removed for any reason, with its last NBT.

**Unlocks.** Radiation sickness for mobs (and the Dosimeter on a mob), radiation from waste barrels and tanks lost to explosions.

## Not a Horizon limit

Listed as blockers elsewhere, but feasible with today's API:

- **Paxel as a shovel**: the native hook `use_item_on` (API 13) exists ([ITEM_HOOKS.md](ITEM_HOOKS.md)); only the native code is missing.
- **Chargepad**: `player_tick` and `set_inventory_slot` exist; what is missing is our own helper that writes item energy (`horizon_energy`) into other players' items ([KNOWN_ISSUES.md](KNOWN_ISSUES.md)).
