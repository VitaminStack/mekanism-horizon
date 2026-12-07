# W3 HDPE chain, plastic and Glow Panels

Branch `claude/w3-hdpe-plastic-04f347` (Wave 3). Content only, generated through the scripts; no native code. Status: `python scripts/validate_content.py`, `cargo test --manifest-path logic/energy/Cargo.toml` and `python scripts/parity.py --check` pass (0 regressions, 75 entries newly done); `cargo horizon-mod build` and `cargo horizon-mod check` pass for `content/mekanism` and `content/mekanismadditions`. **Untested in game.** `docs/parity.json`/`docs/PARITY.md` are not regenerated on this branch (the manager does it after the merge).

## Files

| File | What |
|---|---|
| `scripts/gen_resources.py` | `item()` takes a `rarity` (default `common`, as before); HDPE items `hdpe_pellet`, `hdpe_rod`, `hdpe_sheet`, `hdpe_stick` (uncommon); `hdpe_elytra` |
| `scripts/import_upstream.py` | Block next to the Hazmat one: the `mekanism:hdpe_elytra` equipment asset and its `wings` texture |
| `scripts/gen_additions.py` | Comment only (HDPE sheets are no longer missing) |
| `content/mekanism/...` | Generated: item definitions, models, textures, names, recipes, tags `c:rods/plastic`, `minecraft:enchantable/durability`, `minecraft:enchantable/equippable` |
| `content/mekanismadditions/...` | Generated: 48 recipes (plastic, transparent plastic, Glow Panels) |

Pipeline run: `gen_resources.py`, `import_upstream.py`, `import_generator_models.py`, `import_energy_cube.py`, `gen_additions.py`, `gen_smelting.py` against the upstream checkout `5ec01ae`; `gen_tools.py` and `gen_chemicals.py` were run too and change nothing. Before the change the same run reproduced the committed content exactly (only CRLF stat noise).

## Items and values (Mekanism 26.3)

| Item | Here | Source |
|---|---|---|
| `mekanism:hdpe_pellet` | existed; rarity common -> uncommon | `MekanismItems.HDPE_PELLET` (`Rarity.UNCOMMON`) |
| `mekanism:hdpe_rod` | new, uncommon, stack 64 | `MekanismItems.HDPE_ROD` |
| `mekanism:hdpe_sheet` | new, uncommon, stack 64 | `MekanismItems.HDPE_SHEET` |
| `mekanism:hdpe_stick` ("PlaStick") | new, uncommon, stack 64, in `#c:rods/plastic` | `MekanismItems.HDPE_STICK`, `data/c/tags/item/rods/plastic.json` |
| `mekanism:hdpe_elytra` | new: template `minecraft:elytra`, `minecraft:glider` (set explicitly, as upstream), stack 1, epic, `max_damage` 648, `equippable` chest with `equip_sound` `item.armor.equip_elytra`, `asset_id` `mekanism:hdpe_elytra`, `damage_on_hurt` false, `repairable` `mekanism:hdpe_sheet`; in `#minecraft:enchantable/durability` and `/equippable` | `MekanismItems.HDPE_REINFORCED_ELYTRA`, `assets/mekanism/equipment/hdpe_elytra.json`, upstream item tags |

The elytra is a plain item: Horizon reads `minecraft:glider` and the `equippable` slot from the item's components (`item_sync::can_glide_using`), wears the glider down while flying and draws the wings from the chest item's equipment asset (`perspective.rs` `wings_geometry`). No native code is involved. The item definition switches to `hdpe_elytra_broken` through `minecraft:broken`, as upstream.

## Recipes (all copied unchanged from upstream)

Upstream paths below `src/datagen/generated/`.

| Recipe | Upstream file |
|---|---|
| HDPE Sheet: Enrichment Chamber, 3 `hdpe_pellet` -> 1 sheet (input `count` 3 is honoured: `recipe.rs` `sized`, `process.rs` and `factories.rs` check and shrink by `r.count`) | `mekanism/data/mekanism/recipe/enriching/hdpe_sheet.json` |
| HDPE Rod: 2x2 `hdpe_pellet` | `mekanism/data/mekanism/recipe/hdpe_rod.json` |
| PlaStick: 2 `hdpe_rod` stacked | `mekanism/data/mekanism/recipe/hdpe_stick.json` |
| HDPE-Reinforced Elytra: `AHA`/`HPH`/`H H`, A `#mekanism:alloys/atomic`, H `hdpe_sheet`, P elytra | `mekanism/data/mekanism/recipe/hdpe_elytra.json` |
| Pigment Mixer: `ACA`/`#X#`/`ACA`, `hdpe_rod`, reinforced alloy, elite circuit, steel casing | `mekanism/data/mekanism/recipe/pigment_mixer.json` |
| Solar Neutron Activator: `A#A`/`CXC`/`III`, `hdpe_sheet`, reinforced alloy, elite circuit, steel casing, bronze ingots | `mekanism/data/mekanism/recipe/solar_neutron_activator.json` |
| Plastic (16 colours): `hdpe_sheet` x4 around a dye -> 4 | `mekanismadditions/data/mekanismadditions/recipe/plastic/block/<colour>.json` |
| Transparent Plastic (16): `hdpe_sheet` x8 around a dye -> 8 | `mekanismadditions/data/mekanismadditions/recipe/plastic/transparent/<colour>.json` |
| Glow Panel (16): `PHP`/`HDH`/`GHG`, glass panes, `hdpe_sheet`, dye, glowstone dust -> 2 | `mekanismadditions/data/mekanismadditions/recipe/glow_panel/<colour>.json` |

The pellet itself was already made by the Pressurized Reaction Chamber (`reaction/substrate/ethene_oxygen.json`: substrate + 50 mB ethene + 10 mB oxygen).

## Gaps

- Upstream recipes with HDPE that stay skipped because their output is not registered: MekaSuit parts, Meka-Tool, Modification Station, `module_base` and all module units (no module system), `sps_casing` (SPS, also needs polonium/plutonium pellets). `module_base` could be registered and crafted, but every use of it is a module, so it would be an item without a function.
- `native/mekanism_native/api/src/dictionary_tags.rs` (Dictionary tag list, written by `scripts/gen_dictionary_tags.py`) does not list `c:rods/plastic` yet. Regenerating it also picks up unrelated drift (`mekanism:factories/smelting`, `factory_supported/smelting`) and it is native code, so it is left for a follow-up regeneration after the merge.
- The Additions balloon and walkie-talkie recipes stay skipped (entities/networking not built).
- Aqua and dark red plastic have no recipe upstream either (no dye tag), as before.
- Elytra: whether Horizon draws a mod equipment asset's `wings` layer and shows the `minecraft:broken` model is read from the Horizon source, not seen in game.

## In-game checklist

1. Survival path: substrate + ethene + oxygen in the Pressurized Reaction Chamber -> `hdpe_pellet`.
2. 3 pellets in the Enrichment Chamber -> 1 HDPE Sheet.
3. Crafting: 4 sheets + black dye -> 4 Black Plastic; 8 sheets + dye -> 8 Transparent Plastic; panes, sheets, dye, glowstone dust -> 2 Glow Panels (light 15).
4. 2x2 pellets -> HDPE Rod; 2 rods -> PlaStick. Pigment Mixer recipe shows in the recipe book and crafts.
5. Solar Neutron Activator crafts with a sheet.
6. HDPE-Reinforced Elytra: craft, wear in the chest slot, glide like an elytra (fireworks boost), wings use the HDPE texture, durability 648 drops while gliding, at 1 left it stops gliding and shows the broken model, repair with an HDPE Sheet in the anvil, Unbreaking/Mending can be applied.
7. Names and rarity colours (uncommon yellow, elytra epic purple) in the tooltip.
