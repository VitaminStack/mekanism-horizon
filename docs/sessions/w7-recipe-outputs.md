# Wave 7, package B: recipe outputs and tank item slots

Branch `claude/w7-recipe-outputs`. Upstream: Mekanism branch 26.3, commit `ae01d09a275377d697e466d54f9119dc809df32e`.
Status: built, `cargo check` passes at the Horizon pin `11cd4438` (Linux, see below), host-free rules unit-tested, **not tested in game**.

## 1. Recipe outputs: what was found

The task listed "item outputs with a chemical secondary output" and "fluid outputs (Electrolytic Separator, ...)" as missing. Checked against
upstream (`MekanismRecipeType.java`, `src/datagen/generated/mekanism/data/mekanism/recipe/*`, `tile/machine/*`):

- Electrolytic Separator (`ElectrolysisRecipe`): fluid in, **two chemicals** out. Already built (`recipe::Separation`, `machine::convert`).
- Fluid outputs exist only for Rotary (`recipe::Rotation`, built), Nutritional Liquifier (paste as a tank id through `Recipe::chemical_output`, built)
  and the Thermal Evaporation Plant (own multiblock, `evaporation.rs`). The Electric Pump is not a recipe machine.
- Item + chemical outputs exist only in `PressurizedReactionRecipe` (`recipe::Reaction`, built).

So no code change was needed in `recipe.rs`; the stale gap lines in `docs/KNOWN_ISSUES.md` and the TODO note are corrected.

## 2./3. Tank item slots (new)

Upstream slots: `TileEntityChemicalOxidizer` (drain slot), `TileEntityChemicalInfuser` (fill left, fill right, drain centre),
`TileEntityChemicalWasher` (`FluidInventorySlot.fill`, `OutputInventorySlot` for the empty bucket, slurry drain), `ChemicalInventorySlot`,
`FluidInventorySlot`, `ResourceHandlerSlot.fillContainerFromSlot`/`drainContainerIntoSlot` (everything that fits moves in one go, no rate limit).

Files:
- `native/mekanism_native/src/itemslots.rs` (new, no Horizon types): `Role` (ChemicalFill, ChemicalDrain, FluidFill, Output), `Slot`, `container(item)`,
  `fill_from_item`, `drain_into_item`, `empty_bucket`; 7 unit tests.
- `machine.rs`: `Machine::tail` (slots after the energy/upgrade slots, so no saved slot moves), `tail_start`, `extra_slots`; tables for 7 machines.
- `process.rs`: `tank_slots` (once per tick, before the recipe step) and the screen slots.
- `scripts/gen_resources.py` `TAIL_SLOTS`: the menu `slots` of the 7 machines grow (regenerated JSONs); `logic/energy/src/lib.rs` includes `itemslots.rs`.

Chemical items (existing `mekanism_fluid`/`mekanism_amount` custom data): Chemical Tanks (`tank::tier_of`, Creative gives without losing and takes nothing),
Jetpack/Armored Jetpack/Flamethrower (24,000 mB, hydrogen only), Scuba Tank (24,000 mB, oxygen only) (`gear.rs`, `GearConfig`), Gauge Dropper (16,000 mB).
Fluid items: every filled bucket of `chemicals::bucket_fluid`; a bucket is all or nothing (1,000 mB) and leaves `minecraft:bucket` in the output slot.

| Machine | Slots (tank) |
|---|---|
| Chemical Oxidizer | drain (output tank) |
| Chemical Infuser | fill left, fill right, drain centre |
| Chemical Washer | bucket (water), empty bucket, slurry drain |
| Electrolytic Separator | bucket (input; the empty bucket replaces a single bucket in place, as upstream), drain left, drain right |
| Dissolution Chamber | fill acid, drain slurry |
| Crystallizer | fill |
| Isotopic Centrifuge | fill, drain |

A fill slot only moves a chemical the machine's tank accepts (`process::accepts`: a recipe uses it) and only into an empty or same-chemical tank.

Player input is restricted by `can_place_item` (`Machine::tail_accepts`, `itemslots::accepts`): chemical containers into chemical slots, filled buckets into the bucket slot, nothing into the Washer's empty-bucket slot, which is take-only (`results` of the menu, checked by `menu_files_match_the_table`). Package A's drop carry-over and shift-click must use `Machine::tail_start`/`extra_slots`/`all_slots`, not `slots() + EXTRA_SLOTS`.

Deviation: Mekanism's Separator slots (26,35 / 59,52 / 101,52) lie over this screen's gauges, so the stand-in positions stay. A bucket stack larger than one is not emptied in the Separator (the empty bucket would have no place).
Recipe-pair check: Infuser fills go through `process::accepts` (any chemical some infusing recipe uses); a chemical whose partner is not in the other tank is still taken, so the pair check stays open.

## Gaps
- Not tested in game; no in-game screenshot of the layout. Slot positions are in free spots of the 176 x 166 screen, not Mekanism's (its screens are taller or use side panels); the Infuser's right fill slot sits right of the centre gauge. No slot tooltips.
- Hoppers, side config and shift-click do not reach the tail slots; they take any item by hand (only the listed items do something).
- Missing slots: Rotary Condensentrator (mode-dependent), Pressurized Reaction Chamber, Pigment Extractor/Mixer/Painting Machine (no pigment items), Nutritional Liquifier, Solar Neutron Activator, Nucleosynthesizer.
- No recipe-pair check for Infuser fills (any chemical some infusing recipe uses is taken, as before for pipes).
- Upgrade/slot order of existing machines is unchanged (tail slots are appended), but menus have more slots, so a world made before this change shows them empty.
- Package A also edits `machine.rs` (`Machine` struct, constructors): expect a trivial merge at the new `tail` field and `all_slots`.

## Local check (Linux)
`git clone https://gitlab.com/horizon-rust/horizon /tmp/horizon`, `git checkout 11cd4438f756aa5ed1fb90802dfde0cf7a9e38be`; in `native/mekanism_native`:
`ln -s /tmp/horizon .horizon/sdk/api` (mkdir -p `.horizon/sdk`), copy its `Cargo.lock`, `CARGO_TARGET_DIR=/tmp/native-check cargo check` (rustc 1.97). Passed, only older warnings. `cargo test` in `logic/energy`: 489 passed.

## In-game checklist
1. Give a Chemical Tank item filled with hydrogen (`/give` with the item's custom data), put it in the Infuser's left slot: the left gauge fills to the item's amount and the item empties; chlorine right: hydrogen chloride appears in the centre.
2. Fill the Infuser centre output with HCl; an empty Chemical Tank in the drain slot takes it; a Jetpack takes only hydrogen.
3. Oxidizer: make sulfur dioxide from sulfur, empty Basic Chemical Tank in the drain slot fills.
4. Washer: a water bucket in its first slot adds 1,000 mB and leaves an empty bucket in the second slot; with the tank full, nothing happens and the bucket stays. Right click with a bucket still works.
5. Electrolytic Separator: water bucket slot, then output chemicals drain into tanks/jetpack/scuba tank.
6. Creative Chemical Tank in a fill slot keeps its content.
7. Existing machines: energy, upgrades and items still in place after loading an old world.
