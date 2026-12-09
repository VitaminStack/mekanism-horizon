# Session w7-content-parity: parity pin fix, last importable gaps, blocked reasons

Content/scripts only. Branch `claude/w7-content-parity`. Upstream: Mekanism 26.3 commit `ae01d09a275377d697e466d54f9119dc809df32e` (sparse clone at `/tmp/mek`, its own git root). No native code touched (`gen_native_ids.py` not needed: no block/item added).

## Result

Parity (all four mods, 13,069 entries): done 12,486 -> 12,506 (+20), 0 regressions; missing 582 -> **0**; blocked 0 -> 563 (each with a reason, see below). `python scripts/parity.py --check`: 0 regressions. `validate_content.py`: OK.

## Changes

| What | Where |
|---|---|
| `parity.py` no longer records a local repo commit as "Upstream": without `--upstream-commit` it requires the checkout's `git rev-parse --show-toplevel` to equal the checkout path, otherwise exits asking for `--upstream-commit`. `docs/PARITY.md` now says `ae01d09a...` (the three earlier hashes `067d761`, `1002465`, `8f3187d` were commits of this repo). | `scripts/parity.py` |
| Robit entity-type tags are imported: `import_upstream.py` accepted entity types only as `data/<ns>/entity_type/*.json`; content entity types live in `data/<ns>/horizon/entity_type/`. New: `minecraft:entity_type/{can_breathe_under_water, candidate_for_iron_golem_gift, fall_damage_immune, followable_friendly_mobs, freeze_immune_entity_types, ignores_poison_and_regen, illager_friends, immune_to_infested, immune_to_oozing, not_scary_for_pufferfish, powder_snow_walkable_mobs, wither_friends}` and `c:entity_type/radiation_immune`; `mekanism:entity_type/radiation_immune` gains `#c:radiation_immune`. Source: datagen `mekanism/data/{minecraft,c,mekanism}/tags/entity_type`. | `scripts/import_upstream.py` (`keep_value`), `content/mekanism/data/**/tags/entity_type` |
| MekaSuit tags that Wave 6 could not carry before the suit existed: `minecraft:item/trimmable_armor` (4 MekaSuit pieces), `enchantable/{head,chest,leg,foot}_armor` (remove-only), `enchantable/{durability,equippable}` (remove lists). Source: datagen `minecraft/tags/item`. | `content/mekanism/data/minecraft/tags/item` |
| Importer skips mixed-case language codes: upstream has an empty `ry_UA.json` beside `ry_ua.json`; on Windows (case-insensitive) both would collide. | `scripts/import_upstream.py` |
| `BLOCKERS` in `parity.py` extended: every remaining non-done entry is `blocked` with a reason (tags now go through the same check). | `scripts/parity.py` |

The generator chain was run in order (`gen_resources`, `import_upstream`, `import_generator_models`, `gen_tools`, `gen_additions`). `gen_additions.py` re-tints PNGs with a newer Pillow and changes bytes of ~130 coloured plastic textures without visible difference; those were reverted and not committed. Regenerating after the Wave 6 merge also tidied three blank lines in generated tag files.

## Gap table (all 563 blocked entries; every one is a Horizon/native limit, not a missing import)

| Count | Gap | Reason |
|---:|---|---|
| 280 | `gui/sprites/*` textures | GUI screens are drawn by native code; ship when a screen draws them (`Host::gui_sprite`, unused). |
| 45 | `ctm/*` textures | Horizon reads no connected-texture data. |
| 43 | Additions baby mobs: spawn egg items/models, loot, textures, entity tags | Content mobs cannot subclass vanilla mobs (entity packaging, M12). |
| 36 | `block/models/multipart/opaque/*`, `*_glass_colored` | Java render option; generated transmitter models do not use them. |
| 32 | `mekanism/chemical/*`, `upgrade_support/*`, `data_component_type/*`, `speed_up_blacklist` tags | Mekanism registries, not a content type. |
| 27 | `block/transmitter/**`, `wind_generator_blades` models | `neoforge:obj` loader. |
| 19 | Unused upstream templates/textures | No upstream model names them. |
| 14 + 1 + 10 | Renderer-only parts; MekaSuit module renderer model; `entity/armor/*` | Java renderers/particles; nothing native draws them. |
| 13 | Energy cube, fluid tank, seismic vibrator, meka tool models | Custom loaders; replacements under other ids. |
| 9 / 8 / 4 | `block/overlay/*`, `mek_chemical`/`mek_liquid`, `colormap/*` | Java configurator view, no chemical sprites, Java GUI colours. |
| 6 | damage_type tags (`is_fire`, ... of flamethrower, sps, disassembling), `impact_projectiles` | Native deals none of these damage types, spawns no flame entity. |
| 3 + 3 + 2 + 2 | empty `miner_blacklist` etc.; `neoforge:*` tags; energy conversion recipes; game event tags | Nothing reads them; namespace fenced off; no native reader; code registry. |
| 3 + 1 + 1 + 1 | `bin_extract/insert`, `clear_configuration`; sulfuric acid conversion; `mekanism:upgrade` item; `mekanismgenerators:superheating_element` | Special recipe types need native code; no machine; one item per upgrade kind; block is `mekanism:superheating_element`. |

Honest note: "blocked" for GUI sprites/CTM means "not used by anything yet", so the entries can be imported mechanically later (`import_upstream.py` texture set) once a screen draws them.

## Checks run

`validate_content.py` (OK), `parity.py --check` (0 regressions), `parity.py --upstream /tmp/mek --upstream-commit ae01d09...`. Not run: `cargo horizon-mod check` (tool not installed here), native build, game.

## In-game checklist

- Robit: takes no fall damage, is not hurt by iron golem gifts logic/infested/oozing effects (tags only; behaviour depends on the vanilla goal using the tag), not irradiated (`c:radiation_immune`).
- MekaSuit pieces cannot be enchanted with armor-slot enchantments (`enchantable/*_armor` remove) and accept trims.
- World loads without tag errors in the log.
