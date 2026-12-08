# Requests for the Horizon API

Drafts for issues or pull requests in Horizon, for the parts of Mekanism that the native hook API cannot express. Base: Horizon `fdc87ae` (nightly 2026-11-08, native hooks API 411), the version this port was pinned to until 0.3.0; since then the pin is `8a268c6` ([sessions/w3-pin-move.md](sessions/w3-pin-move.md)). The findings first came from this repository's notes (paths in each section); the checks of 2026-12-07 (below) compared them with the Horizon source itself, at the pinned commit and at HEAD.

Order: by how much of Mekanism one change unlocks.

| # | Request | Unlocks | Workaround now | Status at `fdc87ae` (pinned) | Status at HEAD `8a268c6` |
|---|---|---|---|---|---|
| 1 | Vanilla recipes for native mods | Energized Smelter and Smelting Factories with all furnace recipes, Formulaic Assemblicator, Crafting Formula | none needed since Wave 4 (copies removed) | **still missing** | solved: `recipes_of_type("minecraft:smelting")`, `LevelRef::recipe_for`; **used** since Wave 4 ([sessions/w4-vanilla-recipes.md](sessions/w4-vanilla-recipes.md)) |
| 2 | Sides per block entity, position in the container hooks | Side configuration of all machines, Configurator modes, Rotary Condensentrator input/output by mode, Chemical Washer input check, Gas-Burning Generator front | none | **still missing** | solved: capabilities per `BlockSide` |
| 3 | Mod fluids (fluid, world block, bucket) | 22 buckets and 22 fluid blocks of Mekanism and Generators, Fluidic Plenisher with Mekanism fluids | fluids only in tanks | **still missing** | solved: content `fluid/` with `world` |
| 4 | Projectiles from mod items | Electric Bow | none (a hitscan shot would not be a bow) | **not needed**: possible with today's API | - |
| 5 | Native entities | Robit, Balloons, baby mobs, spawn eggs, walkie-talkie network | balloons on a parrot-template living type (Wave 6) | **partly needed**: the Robit (cat) and the balloon (parrot) are built on content living types (Wave 6); general entity types are unusable at the pin | **open**: general entities are not tracked to clients (no render, hit, interact); no monster templates for content types |
| 6 | Explosion strength | Obsidian TNT radius 12 and fuse time | vanilla TNT behavior | **not needed**: possible with today's API | - |
| 7 | Saved data per entity, block breaks without a player | Radiation doses of mobs, radiation from blocks broken by explosions or pistons | only players carry a dose; only player breaks let radiation out | **narrowed**: only the block entity's last NBT on removal is missing | solved: hook `pre_remove_side_effects` |

## Check against the Horizon source (2026-12-07)

Checked: the Horizon source at `fdc87ae` and at `99bd965` (API 413, 2026-11-08) from the local Cargo checkout (`~/.cargo/git/checkouts/horizon-*`), and the trait this mod is built against: `native/mekanism_native/api/target/debug/build/horizon-client-*/out/mod_api_generated.rs` (hooks) and `mod_api_generated_host.rs` (`Host` methods). A helper counts as usable only if it is in that generated trait; `docs/native-mods.md` also lists helpers that are "not in the trait yet" (for example `explode`, `spawn_mob`, `recipes`).

`99bd965` adds only `native_force_chunk` (API 412) and `native_force_chunk_in` (API 413) over `fdc87ae`. Neither changes a request; they matter for the Anchor Upgrade and the Dimensional Stabilizer.

**Horizon moved to GitLab.** On 2026-12-07 every repository of the `horizon-rust` organisation on GitHub answered 404; the source is now at [gitlab.com/horizon-rust/horizon](https://gitlab.com/horizon-rust/horizon), which also has the pinned commit `fdc87ae`. `native/mekanism_native/api/Cargo.toml`, its `Cargo.lock` and `scripts/Install-Horizon-Tool.ps1` name the GitLab URL since 2026-12-07 (same revision).

## Check against Horizon HEAD (2026-12-07)

Checked: [`8a268c6`](https://gitlab.com/horizon-rust/horizon/-/commit/8a268c679fad8e56e22221e895bdf254aba19bc3) (2026-12-07), shallow clone in `upstream/horizon` (not committed). **Result: every request is covered by Horizon itself; nothing needs to be sent.** What blocks the port is no longer the API, but that this mod is pinned to `fdc87ae`: the mod API was reorganised since then (crates `horizon-mod-api` and `horizon-mod-vocab`, host areas, capabilities), so moving the pin means porting `native/mekanism_native` to the new API.

- **1** solved. `RecipesHost::recipes_of_type` (`crates/horizon-mod-vocab/src/host/recipes.rs`) answers vanilla's types and mods' alike, typed (`Recipe`: ingredients, results, cooking time, experience); the daily test `recipes_of_type_answers_vanilla_types_from_the_live_table` (`native_world_read.rs`) reads `minecraft:smelting` and `minecraft:crafting`. `LevelRef::recipe_for` matches crafting recipes.
- **2** solved. Capabilities (`crates/horizon-mod-vocab/src/item/capability.rs`, NeoForge's `RegisterCapabilitiesEvent`): a mod registers providers for its block entity type, asked with a `BlockSide` (level, position, side), so each block entity answers per side from its own data. Built in `horizon:items` (`ITEMS`), and mods' own keys (`mymod:chemicals`).
- **3** solved. Content `fluid/<id>.json` with `"world": {}` adds the source/flowing block (a copy of water's simulation) and the bucket `<id>_bucket` (`docs/modding/src/how-to/content-mods.md`).
- **5** partly. Checked in Wave 5 (`docs/sessions/w5-entities-paxel.md`): content `entity_type` copies only `snowball`, `cat`, `parrot`, `villager`, `wandering_trader`, `wolf`, `zombie`; native general entity types (`declare_general_entity`) are `Misc` and only in an owned namespace; entity renderers, `register_goals`, `entity_interact`, `finalize_spawn` with `edits` exist. Missing for the Additions: creature templates for creeper, skeleton, stray, bogged, parched, wither skeleton and enderman (baby mobs, spawn eggs). The `fdc87ae` names below (`mob_submit`, `interact_entity`, `Host::summon`) are the old API.
- **7** solved. Hook `pre_remove_side_effects` (`crates/horizon-mod-vocab/src/hooks/pre_remove_side_effects.rs`): `BlockEntity.preRemoveSideEffects` of a mod block entity for any removal on the server, while the block entity and its attachments are still readable.

Requests 4 to 6 were already possible at `fdc87ae` (below).

Per request:
- **1** still missing. `Host::recipes_of_type` returns only `recipes().custom` (`native_hooks.rs:11288-11293`); `custom_type` (`crafting.rs:1332`) keeps out every `minecraft:` type. `native_datapack_sync` (API 120) does not help: the synced recipes go through the same loader (`Recipes::from_sources`, `native_recipes.rs:436-441`), so `minecraft:smelting` lands in `cooking` again, not in `custom`. `recipes` is on the "not in the trait yet" list.
- **2** still missing. Faces are part of `ModContainer` and of the energy declaration per block type; no hook takes a position or block entity for them.
- **3** still missing. `docs/native-mods.md` ("A mod's own fluids in tanks") says so itself: no source or flowing blocks of a mod's fluid, no buckets. Items can hold a mod fluid since API 147 (`native_item_fluid_tank`).
- **4** not needed. In the trait: `use_duration` and `use_animation` (API 90: a mod item is used over time with the bow pose), `on_use_tick` and `release_using` (API 131: "a bow-like item shoots by its charge"), and `Host::summon(dimension, kind, pos, nbt)` (API 59) spawns `minecraft:arrow` with `Motion`, `Owner` and fire in its NBT. The earlier finding ("only `minecraft:bow`") holds only for vanilla's own draw and shot path.
- **5** mostly not needed. In the trait: `register_goals` (own AI per mob), `mob_submit` and `Host::draw_model` (own model), `interact_entity` (right-click on an entity), `Host::attachments(Holder::Entity(id))` (saved data per entity), `Host::summon`, and `biome_modifier` `add_spawns` in content (`docs/mods.md`). The entity itself is still a content `entity_type` on a vanilla template. Whether that is enough for the Robit (inventory menu, follow and pick-up) shows only once it is built. **Wave 6 (`docs/sessions/w6-robit-qio.md`):** the Robit works on the cat template with `entity_tick_post`, `entity_interact`, entity attachments, `summon`, `MobRef::move_to`, a chest menu and an entity renderer. Still missing: general entity types (`declare_general_entity`) at `8a268c6` are not sent to clients, not drawn, not pickable, do not move (`teleport_to` is a no-op in the same level) and have no health, name or capabilities; content living types cannot drop their template's goals or sounds; entity renderers have no host, so per-entity data (the Robit's skin) cannot reach the draw.
- **6** not needed. `Host::summon("minecraft:tnt", pos, {fuse, explosion_power})`: primed TNT reads `explosion_power` from its NBT (`entity_nbt.rs:2509-2547`). `Host::explode` itself is not in the trait yet.
- **7** narrowed. Saved data per entity exists (`Host::attachments(Holder::Entity(id))`). `block_changed` (in the trait) hears every `Level.setBlock` with the old and new state, explosions, pistons and `/setblock` included, but gets only a `LevelHost`, not the block entity's NBT. What remains to ask for: the last NBT of a mod block entity when it is removed for any reason.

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

**Done in Wave 4** ([sessions/w4-vanilla-recipes.md](sessions/w4-vanilla-recipes.md)): the smelter reads `minecraft:smelting` through `recipes_of_type`, the Assemblicator matches its grid with `LevelRef::recipe_for("minecraft:crafting")`; `gen_smelting.py` and the copies are removed. `recipes_of_type` converts the whole table on every call; the tables are therefore read once per `tags_updated` (`ServerDataLoad`), no request needed.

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

**Status after Wave 6 (2026-12-08, `8a268c6`, names checked in the `11cd4438` prebuilt API; [sessions/w6-additions-fold.md](sessions/w6-additions-fold.md)).** `mekanismadditions` is now a namespace of the native package, so its entity types can be declared. Two gaps remain, and these are what to ask for:

- **Client tracking of general entity types** (the design's stage 5, `docs/design/mod-api/general-entity-types.md`). A `declare_general_entity` row ticks, saves and holds attachments on the server, but it is never sent to clients. As a result `register_entity_renderers` draws nothing for it, it cannot be picked, so `attack_entity` and `entity_interact` never fire for it, and projectiles do not hurt it. Typed `/summon` and selectors do not know general types either (`general.rs` `selector_target`). The balloon therefore does not use a general type: like the Robit it is a content living type, here on the parrot template, with the parrot's behaviour switched off per entity (`NoAI`, `NoGravity`, `Silent`) and drawn by an entity renderer. What the parrot leaves: its hit box (0.5 x 0.9, upstream 0.4 x 0.45) and a living entity's hurt path where upstream has a plain `Entity`. Asked, so that such entities need no living template: tracking with a spawn snapshot, renderer handoff, picking (`attack_entity`/`hurt` for general rows), an own hit box per general type, and the client's `/summon` parser.
- **Monster templates for content `entity_type`**: `minecraft:creeper`, `skeleton`, `stray`, `bogged`, `parched`, `wither_skeleton`, `enderman` (with `attributes`, a dimension scale, and `declare_spawn_placement`). Alternatively, a native general type with category `Monster` on a vanilla mob class. This unlocks the seven `mekanismadditions:baby_*` types, their biome spawns (`biome_modifier` `add_spawns`, weight `ceil(adult * 0.05)`, group size `ceil(n * 0.5)`) and the spawn eggs. Upstream's values wait in `native/mekanism_native/src/baby_logic.rs`. No stand-in is built meanwhile (porting manager's decision of 2026-12-08): scaled vanilla mobs would not be upstream's entities.

## 6. Explosion strength

**Problem.** A content block can only take over the `tnt` template: radius 4, fuse 80 ticks ([ADDITIONS.md](ADDITIONS.md)). Whether the host has a call to cause an explosion was not checked.

**Proposal.** Fields `explosion_power` and `fuse_ticks` on the `tnt` template, or a host call `explode(pos, power, fire)`.

**Unlocks.** Obsidian TNT as in Mekanism (radius 12).

## 7. Saved data per entity, and block breaks without a player

**Problem.** Mekanism keeps a radiation dose on every living entity (`MekanismAttachmentTypes.RADIATION`) and lets a block's radioactive chemicals out whenever the block is removed (`TileEntityMekanism.preRemoveSideEffects`). The port keeps doses per player uuid in its own world file ([sessions/m10-radiation.md](sessions/m10-radiation.md)); a mob has no place for mod data that is saved with it. `destroy_block` is a player's break (`BlockEvent.BreakEvent`), so explosions, pistons and `/setblock` remove a waste barrel without its radiation getting out. Whether a block-entity removal hook exists after `fdc87ae` was not checked.

**Proposal.** A saved, mod-owned compound per entity (read and write by entity id, like the block-entity NBT), and a server hook when a mod block entity is removed for any reason, with its last NBT.

**Unlocks.** Radiation sickness for mobs (and the Dosimeter on a mob), radiation from waste barrels and tanks lost to explosions.

## 8. Block hardness for native item rules

**Problem.** The Meka-Tool's energy per block depends on the block's hardness (`ItemMekaTool.getDestroyEnergy`:
half for blocks of hardness 0, as grass or torches). The native mod sees a block id and its state, not its
destroy time ([sessions/w6-modules-meka.md](sessions/w6-modules-meka.md)).

**Proposal.** A host read `block_hardness(state) -> f32` (vanilla `BlockState.getDestroySpeed`), both sides.

**Unlocks.** Upstream's Meka-Tool and vein mining energy for soft blocks.

**Answered.** `HostBlockStates::block_states(host).destroy_speed(state)` reads it (the lasers already used it); the
Meka-Tool, its vein mining and the Blasting Unit use it since the W6 module follow-up.

## 9. Custom worn armour models

**Problem.** The MekaSuit is drawn with OBJ models and a tint from the Color Modulation Unit (`MekaSuitArmor`,
`ColorModulationTint`). Horizon content has equipment assets (flat layer textures) only, no worn OBJ armour model,
and upstream ships no flat MekaSuit layer texture ([sessions/w6-modules-meka.md](sessions/w6-modules-meka.md) §4).

**Proposal.** A client part hook to draw a worn piece from a block/item model id, with a per-stack ARGB tint.

**Unlocks.** The MekaSuit's look and the Color Modulation Unit (refused at the station until then).

## 10. Swim speed attribute

**Problem.** The Hydrostatic Repulsor Unit's `swim_boost` (4 units) adds NeoForge's `neoforge:swim_speed` attribute;
vanilla has no swim speed attribute and Horizon adds none.

**Proposal.** A `neoforge:swim_speed`-style attribute applied to swimming, or a living swim-speed hook like
`living_speed`.

**Unlocks.** The swim boost of the Hydrostatic Repulsor Unit.

## Not a Horizon limit

Listed as blockers elsewhere, but feasible with today's API:

- **Paxel as a shovel**: the native hook `use_item_on` (API 13) exists ([ITEM_HOOKS.md](ITEM_HOOKS.md)); only the native code is missing.
- **Chargepad**: `player_tick` and `set_inventory_slot` exist; what is missing is our own helper that writes item energy (`horizon_energy`) into other players' items ([KNOWN_ISSUES.md](KNOWN_ISSUES.md)).
