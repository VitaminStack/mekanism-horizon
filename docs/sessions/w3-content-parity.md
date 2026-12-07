# Session w3-content-parity: lang, tags, models, textures of `mekanism`

Content only, no Rust. Branch `claude/w3-content-parity-25776b`. Upstream: Mekanism `ae01d09` (the parity pin), exported with `git archive` into a scratch folder; `import_upstream.py` and `parity.py` both ran against that export. `docs/parity.json`/`docs/PARITY.md` are deliberately not committed (the lead session regenerates them after the merge).

## Why the import skipped them

| Category | Cause in `scripts/import_upstream.py` | Change |
|---|---|---|
| lang | Only `item.*`/`block.*` keys of registered ids, sound subtitles and the radiation lines, and only `en_us`/`de_de`. | Every upstream language file (81 per mod: 76 hand-written, 5 generated English variants; generated wins), every key, merged over ours. Keys only this port has (debug blocks, Energy Cube screen, upgrade items) stay. Upgrade item names are built for every language that has its own `%1$s` format (`gui.mekanism.upgrade`); the others fall back to English. |
| tags | Only `tags/block` and `tags/item`. | Also `entity_type`, `damage_type`, `fluid`, `game_event`, `mob_effect` (`TAG_KINDS`). A Mekanism member of those types is kept only if its data file exists here (`data/<ns>/<type>/<path>.json`, e.g. `damage_type/radiation`). A `#c:` reference in those types must be shipped here, or it is dropped. |
| textures | A composite model's children were followed for their `parent`, not their own `textures`. | Children's textures are collected: `smelting_factory_front_active`, which the active Smelting Factory models name, was not shipped (not checked in game how Horizon draws the gap). |
| models | Only models a blockstate or item definition of a registered id names. | `EXTRA_MODELS`: plain models of registered blocks that upstream selects in Java (QIO drive slots, lit Redstone Adapter, Pigment Mixer and Seismic Vibrator shafts, Digital Miner holiday screens, Thermal Evaporation block 4). Nothing selects them yet; the native mod may use them. |
| loot | All 15 belong to unregistered blocks. | None. |

Run order is unchanged: `gen_resources.py`, `import_upstream.py <checkout>`, `import_generator_models.py <checkout>`, then the others. Running the unchanged `gen_resources.py`, `import_upstream.py`, `import_generator_models.py` against `ae01d09` first gave no content diff, so the new files come only from these changes.

## Parity of `mekanism` (missing, before -> after, against `ae01d09`)

| Category | before | after |
|---|---:|---:|
| lang | 3046 | 0 |
| tags | 132 | 120 (+1 partial) |
| models | 126 | 116 |
| textures | 615 | 609 |
| loot | 15 | 15 |
| all `mekanism` | 4134 (49% done) | 1060 + 1 partial (87% done) |

Total over the four mods: done 8691 -> 11774 of 13069, no regressions. `mekanismgenerators`: lang 3 -> 0 missing; tags 26 -> 21 missing, but the five `minecraft:damage_type/*` counted as done there are the `mekanism` mod's radiation tags (parity merges tag ids over the mods); the generators' own damage types do not exist here.

## What stays missing and why

- **Textures (609):**
  - 280 `gui/sprites/*`: not imported. At the pinned Horizon `fdc87ae` the HUD atlas does stitch content mods' `textures/gui` (`hud.rs`), but I found no call a native mod can draw a GUI sprite with, and `native/mekanism_native` draws no screen. Horizon `8a268c6` adds `Host::gui_sprite`; import them when a screen uses them, at the latest with the Horizon bump (M00). Not verified at the pin beyond this.
  - 45 `ctm/*`: Horizon reads no CTM.
  - 64 `entity/robit/*`, 33 `item/module/*`, 10 `entity/armor/*` and the MekaSuit/Meka-Tool items: entities, modules and armor not ported.
  - 61 `block/models/*`: textures of OBJ models (transmitter `opaque` variants, lasers, chargepad, SPS, ...) that are not ported or are drawn by our own models.
  - 15 `palettes/trim/*`, 4 `colormap/*`, 9 `block/overlay/*`, 12 `mek_chemical`/`mek_liquid`: nothing reads them here (no trims, no Java GUI colour config, no side-config overlay or chemical rendering).
  - The rest: unregistered blocks and items (Fuelwood/Resistive Heater, Cardboard Box, Dimensional Stabilizer, SPS, HDPE items, pellets, ...) and textures no upstream model uses (`smelting_factory_top_plain`, `thermal_evaporation_valve_backup`, `ultimate_induction_provider_glow`, `resource_block`, `teleporter_portal`).
- **Models (116):**
  - Unregistered blocks and items, including the 18 fluid blocks.
  - Custom loaders: `neoforge:obj` transmitters, MekaSuit and Meka-Tool, the `seismic_vibrator` item composite, and the `mekanism:energy_cube` base under the five `energy_cube/<tier>` models (`import_energy_cube.py` writes plain ones instead).
  - Robit, `chemical/dummy`, `item/upgrade` (one item per kind here).
  - Upstream's fluid tank item models (our item definitions use `block/fluid_tank`).
- **Tags (120 + 1 partial):**
  - Fluid and bucket tags: no Mekanism fluids at the Horizon pin.
  - Mekanism registries (`mekanism/chemical/*`, `upgrade_support/*`) and `data_component_type`.
  - `neoforge:*`: the namespace is fenced off.
  - Entity and damage-type tags whose only members are the Robit or Mekanism damage types not shipped here.
  - Item and block tags of unregistered items/blocks: MekaSuit enchantable/trimmable, module containers, pellets, plastic rod, heaters, miner blacklist.
  - `mekanism:entity_type/radiation_immune` is partial: `#c:radiation_immune` holds only the Robit.
- **Loot (15):** unregistered blocks (lasers, SPS, heaters, Chargepad, ...). No block is registered without behaviour.
- **Recipes, items, blocks:** not in this session's scope.

## Other effects

- Radiation damage now is also in `minecraft:bypasses_shield`, `bypasses_resistance`, `bypasses_wolf_armor`, `no_knockback` and `panic_environmental_causes`, as upstream. The four damage-type tags from `gen_resources.py` gained `"replace": false` (the default).
- New language files: `content/mekanism/assets/mekanism/lang/*.json` (81 files, 5.5 MB) and `content/mekanismgenerators/assets/mekanismgenerators/lang/*.json` (81 files, 1 MB). The generators mod changes too because the names section loops over both mods. Translations are Mekanism's (MIT, `LICENSE-MEKANISM`). Keys of content not ported yet are unused text.
- Checks: `python scripts/validate_content.py`, `python scripts/parity.py --check` (0 regressions), `cargo test --manifest-path logic/energy/Cargo.toml`, `cargo horizon-mod build` + `check` in `content/mekanism` and `content/mekanismgenerators` all pass. The new entity and damage-type tags pass Horizon's namespace fence; that they load at the pin is not checked (checklist item 5).

## In-game checklist

1. English: item names, tooltips and the Energy Cube screen text unchanged; upgrade items still named "Speed Upgrade" etc.
2. Switch the language to German, French and Chinese (Simplified): Mekanism items and blocks show translated names; untranslated keys fall back to English, not the raw key.
3. A running Smelting Factory shows its lit front, not a missing texture.
4. Radiation: standing near a radioactive source with a shield raised still hurts; no knockback from radiation damage.
5. Log: no tag load errors for `c:entity_type/*`, `mekanism:entity_type/*`, `mekanism:damage_type/*`, `minecraft:damage_type/*`.
