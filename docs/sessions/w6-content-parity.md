# Session w6-content-parity: content-only parity gaps

Content only. Branch `claude/w6-content-parity-cf78be`. Upstream: the parity pin (`upstream/mek-ae01d09`, recorded as `8f3187d5` in `docs/PARITY.md`), plus `upstream/mekanism-26.3` (Java sources, read only) and `upstream/horizon` at `8a268c6` for what Horizon reads. The package's own pin (`11cd443`) is not in that checkout; the Horizon behaviour cited below is read at `8a268c6`.

Native code: only `native/mekanism_native/src/content_ids.rs` (output of `scripts/gen_native_ids.py`, one new item).

## Result

Parity, all four mods: done 12,124 -> 12,161 of 13,069 (+37), 0 regressions; missing 944 -> 907, 1 partial (`mekanism:entity_type/radiation_immune`, Robit).

| Category | mekanism missing before -> after |
|---|---:|
| items | 17 -> 16 |
| recipes | 64 -> 52 |
| tags | 73 -> 72 |
| models | 73 -> 71 |
| textures | 568 -> 552 |

`mekanismgenerators` tags 9 -> 5 missing; `mekanismadditions` tags 12 -> 11 missing.

## What was imported (bucket a)

All by the generators, nothing by hand. Run order unchanged: `gen_resources.py`, `import_upstream.py <checkout>`, `import_generator_models.py <checkout>`, `gen_tools.py <checkout>`, `gen_additions.py <checkout>`, then `gen_native_ids.py`. Running the unchanged `gen_resources.py`, `import_upstream.py` and `import_generator_models.py` first gave no content diff (line endings only); `gen_tools.py` and `gen_additions.py` were not run unchanged first, but their only diffs after the change are the four Tools equipment files and the Additions `mineable/axe` tag.

| Entries | Change | Upstream source |
|---|---|---|
| `mekanism:dirty_netherite_scrap` (item, item definition, model, texture) and recipes `processing/netherite/ancient_debris_to_dirty_scrap` (Crusher, 1 `#c:ores/netherite_scrap` -> 3) and `dirty_scrap_to_scrap` (Enrichment Chamber, 1 -> 1 netherite scrap) | `gen_resources.py` registers the item (template `minecraft:netherite_scrap`, `minecraft:damage_resistant` `#minecraft:is_fire`); the importer brings the rest because the id is now known. Lang keys were already imported. | `MekanismItems.DIRTY_NETHERITE_SCRAP` (`Properties::fireResistant`); datagen recipes |
| 8 recipes `upgrade/<kind>` | The upgrade recipes keep upstream's ids (were `upgrade_<kind>`); the result stays the port's per-kind item `mekanism:upgrade_<kind>`. The old 8 files are deleted. | `recipe/upgrade/*.json` |
| model `item/upgrade` | Upstream's template (`item/generated`, `layer0` = `#upgrade`) is shipped; each `item/upgrade_<kind>` model now has it as parent and sets `upgrade` to `mekanism:item/upgrade/<kind>`. | `models/item/upgrade.json` |
| 15 textures `palettes/trim/*` | Armor trims: the 12 `trim_material` files (`data/mekanism/trim_material/*.json`), their palettes, and `minecraft:provides_trim_material` on the 12 items (`ingot_{osmium,tin,lead,uranium,bronze,steel,refined_obsidian,refined_glowstone}`, `fluorite_gem`, `pellet_{antimatter,plutonium,polonium}`) in `gen_resources.py` (`TRIM_MATERIALS`). The items were already in `minecraft:trim_materials`. `gen_tools.py` no longer drops the Tools armors' `trim_overrides` (the `_lighter` palettes are now shipped). | `MekanismTrimMaterials`, `PrimaryResource`/`MiscResource`/`MekanismItems` `trimMaterial(...)`; datagen `trim_material`; `mekanismtools` equipment |
| tag `minecraft:item/trimmable_armor` | The importer keeps NeoForge's `remove` lists (ids that exist here): the four Hazmat Suit pieces leave the tag, as upstream (they are in `minecraft:*_armor`, which vanilla's tag includes). Horizon's mod tag loader reads `remove` (`mod_content/load_conditions.rs`). The MekaSuit entries are dropped until it exists. | datagen `minecraft/tags/item/trimmable_armor.json` |
| tag `minecraft:block/mineable/axe` (Additions) | Same for `gen_additions.py`: the 18 plastic fence gates leave `mineable/axe`. | datagen `mekanismadditions/.../mineable/axe.json` |
| tags `mekanism:block/structures`, `structures/common` and the item pair (generators) | The importer now also reads the generators' `data/mekanism/tags` (they add their turbine/reactor structure tags and Reactor Glass). `assemble_mekanism.py` merges the two parts' `values` and, new, `remove`. | `datagen/generated/mekanismgenerators/data/mekanism/tags` |
| recipes `evaporating/brine`, `evaporating/lithium` | Shipped as upstream's. Not read: `evaporation.rs` hardcodes the same two recipes; a data pack change has no effect. | datagen |

## Gap table (what stays non-done, textures/tags/models/recipes)

Counted over the regenerated `docs/parity.json` with an ordered classifier (every entry in exactly one row; 847 = all non-done entries of these four categories over the four mods).

| Gap | Count | Bucket | Reason |
|---|---:|---|---|
| Modules, MekaSuit, Meka-Tool, Modification Station: `*_unit` recipes, `item/module/*`, `entity/armor/*`, MekaSuit/Meka-Tool items and models, `module_containers`, `mekasuit_hud_renderer`, `gaze_disguise_equipment`, `enchantable/*` (remove-only), `incorrect_for_meka_tool`, `speed_up_blacklist` (mekanism models 11, recipes 38, tags 17, textures 54; generators models 1, recipes 2) | 123 | (b) | w6-modules-meka |
| Robit: textures, models, entity-type tags, `robit` and `digital_miner` recipes (mekanism models 3, recipes 2, tags 14, textures 65) | 84 | (b) | w6-robit-qio. `digital_miner` needs `mekanism:robit`; it imports on the next chain run after that merge. |
| Portable QIO Dashboard (mekanism models 1, recipes 1, textures 2) | 4 | (b) | w6-robit-qio |
| Heaters, Industrial Alarm, Dimensional Stabilizer, Cardboard Box, `heaters` and `cats_can_*` tags (mekanism models 11, recipes 5, tags 5, textures 30) | 51 | (b) | w6-heaters-utility |
| GUI sprites `gui/sprites/*` (mekanism textures) | 280 | (c) | GUI screens are drawn by native code; ship them when a screen draws them (`Host::gui_sprite`). |
| CTM textures `ctm/*` | 45 | (c) | Horizon reads no connected-texture data. |
| Opaque and coloured-glass transmitter textures (`multipart/opaque/*`, `*_glass_colored`) | 36 | (c) | Java render option (opaque transmitters, transporter colour); the generated transmitter models do not use them. |
| Transmitter and wind blade models (`block/transmitter/**`, `mekanismgenerators:block/wind_generator_blades`; mekanism 26, generators 1) | 27 | (c) | `neoforge:obj` loader; `gen_resources.py` writes the transmitters' own models. |
| Custom-loader models: `block/energy_cube/<tier>`, `item/<tier>_fluid_tank`, `item/seismic_vibrator` | 11 | (c) | `mekanism:energy_cube`, fluid tank and `neoforge:composite` loaders; plain replacements live under other ids. |
| Renderer-only parts: `block/energy_core` (model, texture), `block/transporter_box` (model, texture), `transmitter_contents`, `chemical/dummy`, `item/item_proxy`, `block/colored_cube`, `particle/laser`, `block/teleporter_portal` | 10 | (c) | Drawn by Java renderers or particles upstream; nothing native draws them here. |
| Unused upstream templates and textures: `item/{clump,crystal,dirty_dust,dust,ingot,nugget,shard}(_overlay)`, `block/resource_block`, `smelting_factory_top_plain`, `thermal_evaporation_valve_backup`, `ultimate_induction_provider_glow`, models `machine_up_led`, `template/cube_all_led_glow` (models 2, textures 15) | 17 | (c) | No upstream model names them (the resource templates are tinted in Java for third-party resources). |
| Side-config overlays `block/overlay/*` | 9 | (c) | Drawn by Java in the configurator view; no native draw. |
| `mek_chemical/*`, `mek_liquid/energy`, `mek_liquid/heat` | 8 | (c) | Chemicals are tank-only (no chemical sprites drawn); energy/heat are GUI gauge sprites. |
| `colormap/*` | 4 | (c) | Java GUI colour config. |
| `bin_extract`, `bin_insert`, `clear_configuration` recipes | 3 | (c) | Mekanism special crafting types; need native recipe code. |
| `energy_conversion/redstone`, `redstone_block` | 2 | (c) | No native reader (energy slots take no items). |
| `chemical_conversion/sulfur_to_sulfuric_acid` | 1 | (c) | No machine here fills a sulfuric acid buffer from items (the importer ships only conversions into existing buffers). |
| `mekanism:mekanism/chemical/*`, `mekanism/upgrade/upgrade_support/*` tags (mekanism 23, generators 4) | 27 | (c) | Mekanism's own registries, not a content type. |
| `data_component_type/config/clearable` (mekanism 1, generators 1) | 2 | (c) | Data components are not a content type. |
| `neoforge:*` tags | 3 | (c) | Namespace fenced off (only `mekanism`, `minecraft`, `c`). |
| `game_event/vibrations`, `warden_can_listen` | 2 | (c) | Mekanism's game events are a code registry. |
| Damage-type tags of `flamethrower`, `sps`, `disassembling`; `entity_type/impact_projectiles` (`mekanism:flame`) | 6 | (c) | Native deals none of these damage types and spawns no flame entity (the flamethrower hurts with `minecraft:on_fire`). |
| `miner_blacklist`, `incorrect_for_disassembler` (empty upstream) | 2 | (c) | Nothing here reads them (`miner.rs` has no blacklist; the disassembler's tool rules are not tag-based). An empty file would count as done without effect. |
| Additions balloons and baby mobs: recipes, models, textures, entity/item/damage-type tags (models 11, recipes 50, tags 11, textures 18) | 90 | (c) | Blocked by entity packaging (Wave 5); `mekanismadditions:damage_type/*` is also outside the allowed tag namespaces. |
| **Total left** | **847** | | (b) 262, (c) 585 |
| Imported this session (above; 36 here plus the `items` entry `mekanism:dirty_netherite_scrap`) | 36 | (a) | |
| **Non-done at start (these four categories)** | **883** | | |

Items outside these categories: `mekanism:upgrade` stays missing, (c). Upstream has one item whose kind is a data component (`mekanism:upgrade_type`), drawn by the custom item model type `mekanism:component_item`. The port has one item per kind (`upgrade_<kind>`); only the base model and the recipe ids are shared now.

## Gaps and notes

- Checks: `validate_content.py`, `parity.py --check` (0 regressions), `cargo test` in `logic/energy`, `cargo horizon-mod build` + `check` in `content/mekanismtools` and `content/mekanismadditions` pass; `assemble_mekanism.py` run: the package's `mekanism:structures` holds both parts' values and `trimmable_armor` keeps its `remove`. The `mekanism` package itself is not built here (native build, `Build-Native.ps1` not run).
- Read in Horizon `8a268c6`: item declarations accept any vanilla template (`check_item`), `minecraft:provides_trim_material` as a string id (`component_codec.rs`), and texture references resolve through parents (`resolve.rs`), so `#upgrade` reaches `layer0`.
- `docs/PARITY.md` records upstream `8f3187d5`; that object is a commit of this repository, not of Mekanism (the header was like that before this session; kept so the header does not move).

- `native/mekanism_native/src/dictionary_tags.rs` is not regenerated: `gen_dictionary_tags.py` would add `minecraft:trimmable_armor` to `ITEM_TAGS` (407 -> 408). Left out because this session may change only `gen_native_ids.py` output in `native/`. The Dictionary does not list that tag until a session with native scope reruns it.
- Netherite dust and the other netherite items here have no fire resistance; only the new scrap item has (as upstream's `Properties::fireResistant`). Not checked for the others.
- Trim icons on items: upstream ships no `paletted_permutations` for its materials in `atlases/items.json`; worn trims use Horizon's runtime palette swap (`trims.rs`). How a trimmed armor item's icon looks is not checked.
- Horizon's `remove` handling is read in `mod_content/load_conditions.rs` at `8a268c6` (tag layers). Whether it also removes an entry that comes in through a nested tag (fence gates via `#minecraft:fence_gates`) is not checked.

## In-game checklist

1. Crusher: ancient debris -> 3 Dirty Netherite Scrap; Enrichment Chamber: 1 Dirty Netherite Scrap -> 1 Netherite Scrap. The scrap item has its texture and name and does not burn in lava.
2. Upgrades: all eight upgrade items still show their own textures (now through `item/upgrade`); the eight recipes still craft them.
3. Smithing table: a trim template + iron chestplate + osmium ingot gives an osmium-trimmed chestplate; the worn trim has Mekanism's osmium palette. Same with a Mekanism Tools bronze chestplate + bronze ingot (lighter palette).
4. Smithing table: the Hazmat Gown takes no trim.
5. Mekanism Additions: a plastic fence gate mines with a pickaxe at normal speed and an axe gives no speed bonus.
6. Log: no load errors for `trim_material`, `minecraft:trimmable_armor`, `minecraft:mineable/axe`, `mekanism:structures` or the `evaporating` recipes.
