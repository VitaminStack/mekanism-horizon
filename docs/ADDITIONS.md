# Mekanism: Additions (M12)

Namespace `mekanismadditions`, sources in `content/mekanismadditions`. Since Wave 6 it ships inside the native package `mekanism` (like `mekanismgenerators`; [sessions/w6-additions-fold.md](sessions/w6-additions-fold.md)); it is no mod of its own any more. Every block is a vanilla template (`template`) plus `properties`; Obsidian TNT, the Walkie-Talkie and the balloons have native code in `native/mekanism_native`.

Generated with `python -I scripts/gen_additions.py <Mekanism-26.3-checkout>` (a sparse clone of `src/additions`, `src/datagen/generated/mekanismadditions`, `src/api/java/mekanism/api/text` and `LICENSE` is enough; Pillow is needed). Models, blockstates, item definitions, loot tables, recipes, tags and names come from the checkout. License: MIT, see `content/mekanismadditions/LICENSE-MEKANISM`.

## Scope (271 blocks)

18 colors (vanilla colors plus `aqua` and `dark_red`), 15 variants each: Plastic, Slick, Glow, Reinforced, Road, Transparent, Stairs, Slabs, Fences, Fence Gates, Glow Stairs/Slabs, Transparent Stairs/Slabs and Glow Panel; plus Obsidian TNT.

| Variant | Template | Values |
|---|---|---|
| Plastic, Road | `stone` | hardness 5, resistance 6 |
| Slick | `stone` | `friction` 0.98 |
| Glow, Glow Stairs/Slabs | `stone`, `stone_stairs`, `stone_slab` | light 10 |
| Reinforced | `stone` | hardness 50, resistance 1200 |
| Transparent (+ Stairs/Slabs) | `glass`, `stone_stairs`, `stone_slab` | `occludes: false` |
| Fence / Gate | `nether_brick_fence` / `oak_fence_gate` | hardness 5, resistance 6 |
| Glow Panel | `small_amethyst_bud` | light 15, own `shapes` per `facing` from `BlockShapes.GLOW_PANEL` |
| Obsidian TNT | `tnt` | hardness 0 |

All: stone sound, map color as `EnumColor`, no tool required.

Colors: Upstream tints the gray textures at runtime (block/item color providers). Horizon content has no color provider. So the generator pre-colors each texture per color (`textures/block/<color>/`) and creates separate models per color (`models/block/<color>/`); the shared `colored/*` models are copied without `tintindex`. On the Glow Panel, only the center plate is colored, as in the original.

## Recipes

Taken over: Plastic base blocks and Glow Panels (with `mekanism:hdpe_sheet`, Wave 3), Slabs, Stairs, Fences, Gates, Roads, Reinforced, Glow, Transparent (shaped/shapeless) and the Slick recipes of the Enrichment Chamber, as far as all Mekanism ingredients are registered. Not included:

- Recoloring (`neoforge:difference` ingredient) and Painting Machine recipes (`mekanism:painting`, M06).
- Pigment extraction. (The Walkie-Talkie recipe is in since Wave 5, the balloon recipes since Wave 6.)

## Differences from the original (Horizon limits, nothing faked)

| Original | Here | Reason |
|---|---|---|
| Obsidian TNT: own entity, radius 12, configurable fuse time | radius 12, fuse 100 ticks since Wave 4 (not tested in game), set by the `mekanism` package on the primed `minecraft:tnt`; a blast-lit one keeps vanilla's short fuse; no own entity type | `docs/sessions/w4-bow-tnt-hooks.md` |
| Plastic Road: speed boost (`stepOn`) | normal block | `stepOn` is code; there is no content property for speed |
| Glow/Transparent: `emissiveRendering`, CTM textures, hides covered inner faces of the same color (`skipRendering`) | light through `light`; no CTM, no face skipping | Render code/mod not available |
| Transparent: `isValidSpawn`/`isSuffocating`/`isViewBlocking` off, beacon color | glass template (spawn and beacon like glass) | Cannot be loaded as a property |
| Fence/Slab/Obsidian TNT: extended fluid logging (lava, water) | water as in vanilla | `IStateExtendedFluidLoggable` is code |
| Glow Panel: own block class, placement rules | template `small_amethyst_bud` (6 directions, waterloggable, drops without support) | Behavior similar to the original, minimum size of the support face not identical |
| Configuration (TNT radius/fuse time, baby mobs, spawn rates) | missing | Horizon content has no config |
| Advancements, recipe book entries | missing | Data type not loaded |

## Walkie-Talkie (Wave 5, built, not tested in game)

`mekanismadditions:walkie_talkie` (template `minecraft:iron_ingot`, stack 1) with upstream's models, textures and recipe. On/off, channel and tooltip come from the `mekanism` package's global hooks (`native/mekanism_native/src/walkie.rs`, `right_click_item`, `item_tooltip`): sneak + use toggles it, use while on moves to the next channel (1..8) with "Channel changed to: N", the tooltip shows on/off, the channel and "Voice server disabled.". The state sits in `custom_data` (`walkie_channel`, `walkie_running`); the item definition picks the channel model by the `custom_model_data` string `ch<N>`.

Upstream's radio is a TCP voice server for microphone audio (`common/voice`, `client/voice`), off by default (`voice_server.enabled = false`); Horizon has no microphone input or audio streaming for mods, so there is no radio, and the tooltip shows upstream's default "disabled" line. No mode key: the channel changes by a plain right click (upstream passes that click). Details: [sessions/w5-entities-paxel.md](sessions/w5-entities-paxel.md).

## Balloons

Since Wave 6 ([sessions/w6-additions-fold.md](sessions/w6-additions-fold.md)): the 18 balloon items with upstream's models, recipes (dye, recolour, painting) and the `mekanismadditions:balloons` tag; the entity type `mekanismadditions:balloon` (`balloon.rs`, `balloon_logic.rs`), a content living type on the parrot template (as the Robit on the cat: Horizon `8a268c6` does not send native general entities to clients). Use: a free balloon rises and pops at the build limit; sneak + use on a block latches it above the block; sneak + use on a mob or player latches it and lifts them (not a player in creative flight). It is drawn with upstream's balloon model in its colour; a hit, or any damage but fall, magic, drowning and flying into a wall, pops it (sound, dust in its colour, no drop). Differences: the parrot's hit box (0.5 x 0.9 instead of 0.4 x 0.45), clicks on the balloon do nothing (no parrot taming or lead).

## Not built: baby mobs, spawn eggs (blocked)

Checked against Horizon `8a268c6` (names confirmed in the `11cd4438` SDK), details in [sessions/w5-entities-paxel.md](sessions/w5-entities-paxel.md) and [sessions/w6-additions-fold.md](sessions/w6-additions-fold.md):

- **Baby mobs** (Bogged, Creeper, Enderman, Parched, Skeleton, Stray, Wither Skeleton): upstream registers own types `mekanismadditions:baby_*` of the adult's class. A content `entity_type` copies only `snowball`, `cat`, `parrot`, `villager`, `wandering_trader`, `wolf` or `zombie` (`horizon-mod-package/src/content.rs`, `ENTITY_TEMPLATES`); a native general type is `Misc` (no natural spawning, no mob AI). The namespace is owned since Wave 6, but that does not help without a monster template. The upstream values are kept in `native/mekanism_native/src/baby_logic.rs` (not registered). So there is no baby type for `biome_modifier` `add_spawns` to name. A stand-in on scaled vanilla mobs would not be the upstream entity (no `/summon mekanismadditions:baby_*`, other save id) and is not built (porting manager's decision of 2026-12-08).
- **Spawn Eggs**: depend on the baby types.

These items stay open in `TODO.md`.
