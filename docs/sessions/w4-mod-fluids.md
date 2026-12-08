# Session w4-mod-fluids: Mekanism and Generators fluids as Horizon world fluids

TODO M06 (fluids, buckets) and M12 (Generators chemicals/fluids). Base: branch `claude/w3-pin-move-1f5c62`
(Horizon `8a268c6`). State: **built, compiles (`cargo check`), not tested in game.**

## 1. What a world fluid is at 8a268c6

Horizon has two ways to make a fluid exist in the world (`upstream/horizon`):

- a content file `data/<ns>/horizon/fluid/<path>.json` with a `world` object
  (`horizon-mod-package/src/content.rs`, `FluidFile`, `FluidLook::world_block` / `world_bucket`);
- code: `Registrar::declare_world_fluid(path, WorldFluid)` (`horizon-mod-api/src/parts/fluids.rs`).

Either one registers the source fluid `<ns>:<path>`, the flowing fluid `<ns>:flowing_<path>`, the block
`<ns>:<path>` (template `minecraft:water`, no block item) and, unless `bucket` is false, the item
`<ns>:<path>_bucket` (template `minecraft:water_bucket`, remainder `minecraft:bucket`). The client draws it with
the look's `sprite` and `tint`; `register_fluid_models` adds flowing and overlay sprites.

**Decision: content files, no code declaration.** `scripts/gen_chemicals.py` writes one file per fluid. The
native mod no longer calls `r.declare_fluid` for these ids; it still declares every chemical
(`mekanism:chemical/<id>`) as a tank-only fluid (`lib.rs`, `Hooks::register`).

- **Why not both.** A second declaration of the same id is refused: `declare_world_fluid` checks
  `declared_fluids`, and a content file next to a block or item file of the same id fails with "declared twice"
  (`content.rs`). Refusals stop the package load (`docs/sessions/w3-pin-move.md`, section 3).
- **Why content, not code.** It is data that the scripts already generate (ids, tints, sprites from upstream).
  The block and bucket come from the same file. The importer and `parity.py` can see the fluid without the
  native crate. A code declaration would also need the look file for the sprite.
- **Ids stay.** The world fluid's id is the tank id used since M06 (`mekanism:brine`, ...). Tanks, pipes and
  machines that saved `mekanism:<fluid>` keep their contents: the id now resolves as a world fluid instead of a
  tank-only fluid. Content world fluids are passed to `resolve_fluids` with the vanilla ones
  (`horizon-client/src/game/modding/mods/mod.rs`, `register_world_fluids` -> `fluids.extend(world_fluids)`),
  so `host.fluid_key(id)` keeps working.
- **New ids:** Mekanism Generators' fluids live in their own namespace, as upstream:
  `mekanismgenerators:bioethanol`, `mekanismgenerators:deuterium`, `mekanismgenerators:fusion_fuel`,
  `mekanismgenerators:tritium`. No saved tank held them before. The chemicals `mekanism:chemical/deuterium`,
  `tritium` and `fusion_fuel` are unchanged.

## 2. Ids and upstream sources

| Fluid | Upstream | Sprite (still / flowing) | Tint |
|---|---|---|---|
| 14 liquid chemicals (`hydrogen`, `oxygen`, `chlorine`, `sulfur_dioxide`, `sulfur_trioxide`, `sulfuric_acid`, `hydrogen_chloride`, `hydrofluoric_acid`, `uranium_oxide`, `uranium_hexafluoride`, `ethene`, `sodium`, `superheated_sodium`, `lithium`) | `MekanismFluids.registerLiquidChemical` | `mekanism:mek_liquid/liquid` / `liquid_flow` | the chemical's (`ChemicalConstants`) |
| `brine` | `MekanismFluids.register("brine", tint 0xFFFEEF9C)` | liquid | 0xFFFEEF9C |
| `steam` | `register("steam", texture mek_liquid/steam, steam_flow)` | `mekanism:mek_liquid/steam` / `steam_flow` | none |
| `heavy_water` | `register("heavy_water", texture water_still/water_flow, tint 0xFF0D1455)` | none: Horizon draws water's still, flow and overlay | 0xFF0D1455 |
| `nutritional_paste` | `register("nutritional_paste", ItemNutritionalPasteBucket, tint 0xFFEB6CA3)` | liquid | 0xFFEB6CA3 |
| `mekanismgenerators:bioethanol` | `GeneratorsFluids.register("bioethanol", lightLevel 15, tint 0xFFCEEB3D)` | liquid | 0xFFCEEB3D |
| `mekanismgenerators:deuterium` | `registerLiquidChemical(GeneratorsChemicalConstants.DEUTERIUM)` | liquid | 0xFFFF3232 |
| `mekanismgenerators:fusion_fuel`, `tritium` | `registerLiquidGas(name, tint)` | liquid | 0xFF7E007D, 0xFF64FF70 |

Flow: Mekanism's fluids use `BaseFlowingFluid` defaults (tick delay 5, drop off 1, slope distance 4, no source
conversion). These are Horizon's `WorldFluid` defaults, so every file has `"world": {}`. The overlay is
`minecraft:block/water_overlay` (`FluidDeferredRegister.OVERLAY`).

## 3. Files

Scripts (run order: `gen_chemicals.py <checkout>`, `gen_resources.py`, `import_upstream.py <checkout>`):

- `scripts/gen_chemicals.py`: parses `MekanismFluids.java` and `GeneratorsFluids.java`. It writes the 22 fluid
  files `content/<ns>/data/<ns>/horizon/fluid/<id>.json` and, in `chemicals_table.rs`, the new tables
  `GENERATOR_FLUIDS` (names, tints) and `WORLD_FLUIDS` (id, flowing sprite). `FLUIDS` and `CHEMICALS` are
  unchanged.
- `scripts/gen_resources.py`: lists each world fluid's block and bucket in `scripts/registry.json` (no block or
  item file).
- `scripts/import_upstream.py`:
  - copies the blockstates, models, bucket item definitions and textures of the new registry ids;
  - resolves a recipe's `#c:<fluid>` through upstream's tag (`#c:deuterium` -> `mekanismgenerators:deuterium`;
    before, every `#c:x` became `mekanism:x`);
  - reads the chemical tags of both namespaces (`#mekanism:deuterium` is in the Generators datagen), so the
    three Generators Rotary recipes resolve;
  - no longer skips the heavy water separation (its `mekanismgenerators:deuterium` output has a tank id);
  - keeps fluid tag members that are world fluids (source and `flowing_`);
  - writes the bucket mask `mekanism:item/mask/bucket_fluid` and points the bucket definitions to it;
  - copies `mek_liquid/{liquid,liquid_flow,steam,steam_flow}` with their `.mcmeta`, and the block atlas source
    `assets/minecraft/atlases/blocks.json` (its `mek_liquid` directory only).
- `scripts/parity.py`: a world fluid file registers its block and bucket. `scripts/validate_content.py`: no block
  or item file for a world fluid's id, the bucket has an item definition, and `WORLD_FLUIDS` lists the fluid.

Content (generated):

- 18 + 4 fluid files.
- 22 blockstates `<id>.json` with block models `block/<id>` (particle only).
- 22 bucket item definitions (`neoforge:fluid_container`, base `minecraft:item/bucket`).
- `textures/item/mask/bucket_fluid.png` and the `mek_liquid` sprites.
- Tags: `c:fluid/<id>` (22, plus `c:gaseous`), `c:item/buckets/<id>` (22), `minecraft:fluid/entity_floatable`,
  `minecraft:block/replaceable` (the fluid blocks).
- Recipes: `mekanismgenerators:rotary/{deuterium,tritium,fusion_fuel}` and
  `mekanismgenerators:separator/heavy_water`.

Native (`native/mekanism_native/src`):

- `chemicals.rs`:
  - `GENERATOR_FLUIDS` are appended after `CHEMICALS` in the index order, so the indices before stay put;
  - `from_recipe` keeps fluid-only ids per namespace (`mekanismgenerators:bioethanol`);
  - `world_fluid`, `bucket_fluid` (filled bucket -> fluid) and `fluid_bucket` (fluid -> filled bucket).
- `lib.rs`:
  - `register` declares only chemicals;
  - new hook `register_fluid_models` gives each world fluid with its own sprite the flowing sprite and water's
    overlay.
- `tanks.rs` `use_bucket`: every world fluid's bucket fills a Fluid Tank, and an empty bucket takes 1,000 mB of
  any fluid that has a bucket (before: water and lava only).
- `tanks.rs` `use_bucket_on_tanks`, `lib.rs` `right_click_block`: a bucket on a machine with fluid tanks, the
  pump or plenisher, or a multiblock block with tanks (Dynamic Valve, Boiler Valve).
  - A filled bucket goes whole into a tank that takes its fluid. The block's own rules decide through
    `fluid_filter`: a machine takes its recipes' fluids (water into the Washer or Separator, brine into the
    Separator, heavy water into the Separator).
  - An empty bucket takes 1,000 mB of a fluid that has a bucket (the Rotary's liquid deuterium, the Liquifier's
    paste, the pump's tank).
  - The clicked face is tried first, then the others. Without a use the click goes on and the screen opens.
  - Order (review fix): the held bucket is taken first (exactly one, else nothing happens), then the fluid
    moves; a bucket that finds no tank goes back to the player. The result (empty or filled bucket) goes
    into the inventory or, when it is full, drops on top of the block (`give_or_drop`, also used by the
    Fluid Tank's `use_bucket`). Before, the fluid moved first and a failed take duplicated it.
  - Upstream does this through the machines' fluid item slots (not ported). A click works only on the Fluid Tank
    (`BlockFluidTank`) and the Dynamic Tank (`TileEntityDynamicTank`).
- `compat.rs` (`ServerExt`): `fluid_insert_exact` and `fluid_extract_exact` move exactly one bucket in one
  transaction, or nothing.
- `pump.rs` / `pumps.rs`:
  - `Liquid::World(u8)` (place in `WORLD_FLUIDS`);
  - the pump follows and removes world fluid sources (they are never infinite);
  - the plenisher places them.
  - `mekanism_pump_type` keeps 1 (water) and 2 (lava) and saves a world fluid as 3 + its place.
- `recipe.rs` / `process.rs`: the separator reads `energy_multiplier`. The heavy water recipe costs 2 x 4 FE per
  operation (`TileEntityElectrolyticSeparator.recipeEnergyMultiplier`).

## 4. Gaps

- **Buckets on machines by click, not by slot.** Upstream's fluid item slots are not ported. The click is a
  replacement and does more than upstream: upstream machines take no bucket click. Gas-only machines and
  generators take none. The Dynamic Tank takes a bucket only on its valves (the blocks with tanks here), not on
  its casing as upstream.
- **Heavy water by the pump's filter upgrade:** not ported. The pump has no upgrade slot (its container is one
  hidden slot); adding one needs a menu and screen change.
- **Fluid properties Horizon cannot express:**
  - light level: bioethanol glows (15) upstream, the liquid chemicals have their constants' light level;
  - density, temperature, viscosity (movement in the fluid, steam rising);
  - `flip_gas` on the bucket model, which Horizon reads but does not apply.
- **Nutritional Paste Bucket** is a plain bucket: upstream's `ItemNutritionalPasteBucket` can be drunk.
- **Bucket mask:** Horizon ships no `neoforge:item/mask/bucket_fluid`, and a mod may not add files in that
  namespace. The package has its own mask: the opening of vanilla's bucket (rows 2-5). The look may differ a
  little from NeoForge's.
- **Tank contents** of the world fluids are still drawn as water in the fluid's gauge colour (`tanks.rs`
  `draw_contents`), not with their own sprite.
- **Bio Generator** keeps its bioethanol in its own NBT counter: no bucket or pipe fills it (unchanged).
- **Fusion Reactor** does not exist yet, so deuterium, tritium and D-T fuel are only made and stored (Rotary,
  Separator, Neutron Activator, Chemical Infuser, tanks); nothing burns them.
- **Three upstream references.** The local checkout is `5ec01ae1`, `docs/PARITY.md` names `0089338`, and the
  brief names `ae01d09`. Running the importer changed unrelated files:
  - lang tooltips, from the newer checkout;
  - the Wind and Advanced Solar Generator item definitions and models, which commit `10b0778` fixed by hand
    after the importer (the importer overwrites that fix);
  - the extra models (QIO, Digital Miner, shafts), which differed only in formatting.
  These changes were reverted, and only the fluid files were kept. Parity files are not regenerated in this
  branch.

## 5. In-game checklist (Nightly `nightly-2026-12-06-11cd443`; bundled in `docs/INGAME_CHECKLIST_WAVE3-5.md` §3)

1. Start: the launcher log shows the package loaded with no "declared twice" or registration refusal. Creative
   search finds `mekanism:brine_bucket` and `mekanismgenerators:deuterium_bucket`.
2. `/give @s mekanism:brine_bucket`: the bucket shows the brine colour in its opening. Place it: a brine source
   with the liquid texture in brine's tint; it flows 7 blocks as water does; an empty bucket takes it back.
3. `mekanism:steam_bucket`: steam texture. `mekanism:heavy_water_bucket`: water's texture in dark blue.
4. An old world (back it up first) with a Fluid Tank of brine from before: same amount; the tank accepts a brine
   bucket and fills an empty bucket with brine.
5. Electric Pump over a pool of placed brine: it pumps brine into a tank above, and the sources disappear.
6. Fluidic Plenisher filled with lithium from a tank above: it places lithium sources below.
7. Electrolytic Separator: right click with a heavy water bucket fills it (the bucket comes back empty). It makes
   deuterium (left) and oxygen (right) at 8 FE per operation. A lava bucket is refused, and the screen opens.
8. Rotary Condensentrator: deuterium chemical to liquid deuterium and back; the same for tritium and D-T fuel. An
   empty bucket on it takes 1,000 mB of liquid deuterium (`mekanismgenerators:deuterium_bucket`).
9. Chemical Washer: a water bucket fills its water tank. Electric Pump: an empty bucket takes from its tank.
10. A Chemical Tank ignores a fluid bucket (the click places the fluid in the world instead).
11. Full inventory: empty a brine bucket into the Separator; the empty bucket drops on top of the machine.
12. LAN: a second player sees placed fluids and bucket colours.
