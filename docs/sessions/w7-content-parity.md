# Session w7-content-parity: parity pin fix, last importable gaps, blocked reasons

Content/scripts only. Branch `claude/w7-content-parity`. Upstream: Mekanism 26.3 commit `ae01d09a275377d697e466d54f9119dc809df32e` (sparse clone at `/tmp/mek`, its own git root). No native code touched (`gen_native_ids.py` not needed: no block/item added).

## Result

Parity (all four mods, 13,069 entries): **582 missing -> 33 missing + 526 blocked; only 24 newly done** (done 12,486 -> 12,510; the other 23 of the 582 are blocked, not ported). 0 regressions in `parity.py --check`; `validate_content.py` OK. "Blocked" is used only for real Horizon/host limits (rule: could a native or generator change in this repo make it done without a Horizon change? then it stays `missing`).

## Changes

| What | Where |
|---|---|
| `parity.py` no longer records a local repo commit as "Upstream": without `--upstream-commit` it requires the checkout's `git rev-parse --show-toplevel` to equal the checkout path, otherwise exits asking for `--upstream-commit`. `docs/PARITY.md` now says `ae01d09a...` (the three earlier hashes `067d761`, `1002465`, `8f3187d` were commits of this repo). | `scripts/parity.py` |
| Robit entity-type tags are imported: `import_upstream.py` accepted entity types only as `data/<ns>/entity_type/*.json`; content entity types live in `data/<ns>/horizon/entity_type/`. New: `minecraft:entity_type/{can_breathe_under_water, candidate_for_iron_golem_gift, fall_damage_immune, followable_friendly_mobs, freeze_immune_entity_types, ignores_poison_and_regen, illager_friends, immune_to_infested, immune_to_oozing, not_scary_for_pufferfish, powder_snow_walkable_mobs, wither_friends}` and `c:entity_type/radiation_immune`; `mekanism:entity_type/radiation_immune` gains `#c:radiation_immune`. Source: datagen `mekanism/data/{minecraft,c,mekanism}/tags/entity_type`. | `scripts/import_upstream.py` (`keep_value`), `content/mekanism/data/**/tags/entity_type` |
| MekaSuit tags that Wave 6 could not carry before the suit existed: `minecraft:item/trimmable_armor` (the four MekaSuit pieces now join the Hazmat pieces in its `remove` list: they are not trimmable), `enchantable/{head,chest,leg,foot}_armor` (remove-only), `enchantable/{durability,equippable}` (remove lists). Source: datagen `minecraft/tags/item`. | `content/mekanism/data/minecraft/tags/item` |
| Importer skips mixed-case language codes: upstream has an empty `ry_UA.json` beside `ry_ua.json`; on Windows (case-insensitive) both would collide. | `scripts/import_upstream.py` |
| `BLOCKERS` in `parity.py` extended for real limits only (tags now go through the same check). Empty upstream Mekanism tags `block/{miner_blacklist,incorrect_for_disassembler,incorrect_for_meka_tool}` and `mob_effect/speed_up_blacklist` are shipped empty by the importer (upstream parity, harmless). | `scripts/parity.py` |

The generator chain was run in order (`gen_resources`, `import_upstream`, `import_generator_models`, `gen_tools`, `gen_additions`). `gen_additions.py` re-tints PNGs with a newer Pillow and changes bytes of ~130 coloured plastic textures without visible difference; those were reverted and not committed. Regenerating after the Wave 6 merge also tidied three blank lines in generated tag files.

## Gap table

Blocked (526; real Horizon/host limits):

| Count | Gap | Reason |
|---:|---|---|
| 280 | `gui/sprites/*` textures | GUI screens are drawn by native code; ship when a screen draws them (`Host::gui_sprite`, unused). |
| 45 | `ctm/*` textures | Horizon reads no connected-texture data. |
| 43 | Additions baby mobs: spawn eggs, models, loot, textures, entity tags | Content mobs cannot subclass vanilla mobs (entity packaging, M12). |
| 36 | `block/models/multipart/opaque/*`, `*_glass_colored` | Java render option. |
| 28 | `mekanism/chemical/*`, `upgrade_support/*`, `data_component_type/*` tags | Mekanism registries, not a content type. |
| 27 | `block/transmitter/**`, `wind_generator_blades` models | `neoforge:obj` loader. |
| 14 + 1 + 10 | Renderer-only parts; MekaSuit module renderer model; `entity/armor/*` | Java renderers/particles. |
| 13 | Energy cube, fluid tank, seismic vibrator, meka tool models | Custom loaders; replacements under other ids. |
| 9 / 8 / 4 | `block/overlay/*`, `mek_chemical`/`mek_liquid`, `colormap/*` | Java configurator view, no chemical sprites, GUI colours. |
| 3 + 2 | `neoforge:*` tags; game event tags | Namespace fenced off; code registry. |

Missing (33; native/generator work, not a Horizon limit):

| Entries | What |
|---|---|
| `bin_extract`, `bin_insert`, `clear_configuration` | special crafting recipe types, need native recipe code |
| `energy_conversion/redstone`, `redstone_block` | energy-slot item conversion, native work |
| `chemical_conversion/sulfur_to_sulfuric_acid` | no machine fills a sulfuric acid buffer from items |
| `minecraft:damage_type/{is_fire,is_lightning,is_player_attack,is_projectile,sulfur_cube_with_block_immune_to}`, `entity_type/impact_projectiles` | need the flamethrower/sps/disassembling damage types and the flame entity |
| `mekanism:upgrade` item | upstream: one item + data component; port: one item per kind |
| 19 unused upstream templates/textures (`item/{clump,crystal,dirty_dust,dust,ingot,nugget,shard}(_overlay)`, `block/resource_block`, ...) and models `machine_up_led`, `template/cube_all_led_glow` | no model uses them; could be imported mechanically |
| `mekanismgenerators:superheating_element` | leftover blockstate in generators datagen; block is `mekanism:superheating_element` |

Honest note: "blocked" for GUI sprites/CTM means "not used by anything yet"; they could be imported mechanically once a screen uses them.

## Checks run

`validate_content.py` (OK), `parity.py --check` (0 regressions), `parity.py --upstream /tmp/mek --upstream-commit ae01d09...`. Not run: `cargo horizon-mod check` (tool not installed here), native build, game.

## In-game checklist

- Robit: takes no fall damage, is not affected by infested/oozing (tags only; behaviour depends on the vanilla goal using the tag), not irradiated (`c:radiation_immune`).
- MekaSuit pieces cannot be enchanted with armor-slot enchantments (`enchantable/*_armor` remove) and accept no trims (`trimmable_armor` remove).
- World loads without tag errors in the log.
