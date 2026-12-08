# Session w6-modules-meka: module system, Modification Station, Meka-Tool, MekaSuit

Wave 6, TODO M11 (MekaSuit, Meka-Tool, Modification Station, modules) and the two Generators modules of M10.
Branch `claude/w6-modules-meka-281afe`, Horizon pin `11cd4438`. State: **built, compiles (`cargo check`,
0 errors), the rules are unit-tested in `logic/energy` (15 tests in `module::tests`), not tested in game**.

Upstream sources (Mekanism 26.3, `upstream/mekanism-26.3` at `5ec01ae1`; assets and datagen from
`upstream/mek-ae01d09`):

- `common/registries/MekanismModules.java`, `generators/.../GeneratorsModules.java`: ids, max counts, exclusive
  flags, `handlesModeChange`, `modeChangeDisabledByDefault`, `noDisable`, `disabledByDefault`, configs and their
  bounds (`addInstalledCountConfig`, `ModuleEnumConfig.createBounded`).
- `common/integration/datamaps/MekanismDataMapsProvider.gatherSupportedUnits`, `GeneratorsDataMapsProvider`: which
  item takes which module.
- `common/content/gear/ModuleContainer.java` (`canInstall`, `addModule`, `removeModule`,
  `disableOtherExclusives`), `api/gear/ModuleData.ExclusiveFlag`.
- `common/content/gear/shared/ModuleEnergyUnit.java`, `common/config/GearConfig.java` (Meka-Tool, MekaSuit),
  `common/config/UsageConfig.modificationStation`, `common/config/MekanismStartupConfig` (MekaSuit armour).
- `common/item/gear/ItemMekaTool.java` (`getDestroySpeed`, `mineBlock`, `getDestroyEnergy`, `adjustAttributes`,
  `use`), `common/content/gear/mekatool/*` (unit classes, `ModuleVeinMiningUnit.findPositions`).
- `common/item/gear/ItemMekaSuitArmor.java` (`absorbDamage`, `getAbsorption`, `getShieldingByArmor`),
  `common/content/gear/mekasuit/*`.
- `common/tile/TileEntityModificationStation.java` (`BASE_TICKS_REQUIRED`, `onUpdateServer`, `removeModule`),
  `common/registries/MekanismBlockTypes.MODIFICATION_STATION` (bounding blocks), `MekanismUtils.getRight`.

## 1. Content

`scripts/gen_resources.py` (section "W6 modules") declares:

| Id | What | Values (source) |
|---|---|---|
| `mekanism:module_base` | plain item | `MekanismItems.MODULE_BASE` |
| `mekanism:module` | one item for every module type | `MekanismItems.MODULE`; type in `custom_data.mekanism_module` |
| `mekanism:meka_tool` | stick template, stack 1, epic, fire resistant | attack 4, speed -2.4, base mining speed 4 (`GearConfig` `mekaToolBaseDamage`, `mekaToolAttackSpeed`, `mekaToolBaseEfficiency`); drops for every pickaxe/axe/shovel/hoe block (upstream: every block but the empty `#mekanism:incorrect_for_meka_tool`) |
| `mekanism:mekasuit_{helmet,bodyarmor,pants,boots}` | stick template with `equippable`, stack 1, epic, fire resistant | armour 3/8/6/3, toughness 3, knockback resistance 0.1 (`MekanismStartupConfig` defaults = netherite) |
| `mekanism:modification_station` | iron template, 3.5 / 16, `facing` N/S/E/W, three bounding blocks | menu: 3 slots, 22 data slots (`module::STATION_DATA`) |

The module type is a data component upstream (`mekanism:module_type`). Horizon content has no mod data
components, so the type sits in `custom_data.mekanism_module`; a `custom_model_data` string (the type's path)
picks the texture (`items/module.json` selects on it, fallback `generic_unit`), and `item_name` the type's name
(`module.<ns>.<path>`). `scripts/import_upstream.py` rewrites the 33 module recipes so; the Modification Station
writes the same components on a module it takes out (`modules::module_stack`, rarity from `module::rarity`, which
is the recipes' `minecraft:rarity`). The brief named the items `mekanism:module_*`: upstream and the parity list
have only `mekanism:module`, so that is the id here.

Recipes (all upstream, unchanged but for the module result): `module_base`, every module, `meka_tool`,
`mekasuit_*`, `modification_station`, Generators' `solar_recharging_unit` and `geothermal_generator_unit`.

Models: module textures of both namespaces, `module_base`, the MekaSuit's flat item models (upstream's
`mekanism:color_modulation_unit` tint dropped), the station's block model. The Meka-Tool's upstream model is an OBJ
(`neoforge:obj`): it shows the Atomic Disassembler's model. The MekaSuit has no worn look (upstream draws OBJ
models, there is no equipment texture).

## 2. Module rules (`native/mekanism_native/src/module.rs`, Horizon-free)

- `MODULES`: all 33 types (31 Mekanism, 2 Generators) with max count, exclusive flags, mode change, configs.
  Configs: `bool`, bounded enums (selectable values = installed count + n, as `createBounded`), colour.
- `Modules::install` (`canInstall` + `addModule`): only on a supporting item, clamped to the max; an enabled
  module switches off the other enabled modules that share an exclusive flag (Silk Touch / Fortune: `OVERRIDE_DROPS`;
  Jetpack / Gravitational Modulating: `OVERRIDE_JUMP`; Farming / Shearing / Teleportation: interact flags) and takes
  the mode-change key from the others.
- `remove` drops the entry at 0 and clamps enum values to the new bound; `set_enabled` keeps `noDisable` modules
  (Energy Unit, Color Modulation) on; `set_mode_change` gives the key to one module only.
- Energy (`ModuleEnergyUnit`): capacity 16,000,000 x 2^units, charge rate 100,000 x 2^units FE/t. Horizon energy is
  an `i32`: 8 units (4,096,000,000 FE upstream) stop at 2,147,483,647.
- Meka-Tool: efficiency by Excavation mode (0/4/16/32/64/128, default normal 16; base 4 without the unit); destroy
  energy 10 x efficiency (100 x with Silk Touch); attack bonus 0/4/8/16/24/32 (default med 8) for 2,000 x bonus / 4 FE
  a hit, scaled down by the energy left; vein mining BFS over 26 neighbours with distances, at most 1 + 128 blocks,
  ores always, other blocks while distance < range (0/2/4/6/8, extended mode only), cost
  `ceil(destroy x 0.5 x distance^(1.5 ore, 2 else))`; teleport cost `ceil(1000 x d^2 / 10)`, reach 100.
- MekaSuit: absorption share per piece 0.15/0.4/0.3/0.15 at 100,000 FE per absorbed point, less with less energy
  (`absorbDamage`); module attributes: Motorized Servo `sneaking_speed` min(1, 0.15 n), Gyroscopic Stabilization
  `submerged_mining_speed` +1, Hydrostatic Repulsor `water_movement_efficiency` min(1, n/3), Soul Surfer
  `movement_efficiency` min(1, n/3), Hydraulic Propulsion step assist `step_height` 0/0.5/1/1.5/2.
- Modification Station: 10 FE/t, buffer 40 FE, 10 ticks per install (`BASE_TICKS_REQUIRED`), installs as many of the
  stack as fit.

## 3. Hooks (`native/mekanism_native/src/modules.rs`)

- Item energy: `compat::CustomDataEnergy::with_rule` reads capacity and rate from the stack's modules, so chargers
  (Chargepad, cubes through `ITEM_ENERGY`) see the right capacity. Bar and tooltip (energy, installed modules).
- Modification Station (`special.rs` arm): energy from all sides and from its energy slot; install after 10 ticks; a
  list of up to 10 module types with switch, up to three config values (click cycles), mode-key mark and remove (the
  module goes to the player's inventory, dropped on the station when full). Bounding blocks above, right
  (counter-clockwise of `facing`) and right-above; no room: the station drops.
- Meka-Tool: `player_break_speed` (speed x efficiency / 4, slower short of energy), `item_attribute_modifier`
  (attack damage with the Attack Amplification Unit), `get_enchantment_level` (Silk Touch 1, Fortune = count),
  `break_block` (energy, vein mining; sneaking mines one block), hit energy booked in `living_incoming_damage` and
  paid at the next `inventory_tick`, `use_item`: sneak + use = mode-change key (cycles the module that has the key,
  action bar), use = Teleportation Unit.
- MekaSuit: damage absorption from a per-piece snapshot (booked energy paid at the piece's next tick), module
  attributes, Frost Walker through the enchantment hook, Radiation Shielding Unit in `radiations::worn_shielding`,
  Elytra Unit adds `minecraft:glider` to the body armour while on.

## 4. Gaps

Modules that install, show and configure, but do nothing yet: Color Modulation (no tint, no worn model), Laser
Dissipation (lasers do not ask), Farming, Shearing, Blasting, Electrolytic Breathing, Inhalation Purification,
Vision Enhancement, Nutritional Injection, Dosimeter, Geiger, Jetpack, Charge Distribution, Gravitational Modulating,
Locomotive Boosting, Magnetic Attraction, Hydrostatic Repulsor's swim boost, Hydraulic Propulsion's jump boost,
Solar Recharging, Geothermal Generator. Not checked whether Horizon has the calls for all of them (effects, item
entity search, flight); the Jetpack Unit could reuse `worn.rs` once its chest code takes a fuel tank on any item.

Deviations from upstream:

- Block hardness is not known to the native mod: every block costs the full destroy energy (upstream halves it for
  blocks of hardness 0), `docs/HORIZON_REQUESTS.md` §8.
- Mode-change key: sneak + use in the air, Meka-Tool only (upstream: a key binding for every module container). No
  Module Tweaker screen (configs are set at the station).
- Teleport: a stepped ray (0.25 blocks; water and lava pass), lands on top of the block at y + 1 (upstream y + 1.5),
  enderman sound; the fall distance is not reset.
- Suit absorption: every damage type but `UNABSORBED` (void, kill, border, starve, drown, in wall, cramming,
  radiation) at ratio 1 (upstream: the `mekanism:mekasuit_absorption` data map and the `bypasses_armor` tag).
  Elytra flight costs no energy.
- The station takes energy on all sides (upstream: the back), its bounding blocks open no screen (as the miner's),
  the screen is a plain list, not upstream's GUI.
- No worn model for the MekaSuit; the Meka-Tool shows the Disassembler model.

## 5. Files

- `native/mekanism_native/src/module.rs` (new): rules, station tick, menu packing (16-bit slots), tests.
- `native/mekanism_native/src/modules.rs` (new): stack data, station, Meka-Tool, MekaSuit hooks.
- `native/mekanism_native/src/{lib,special,compat,items,radiations}.rs`: registration and dispatch;
  `CustomDataEnergy::with_rule`; `items::State::clicked_block`.
- `logic/energy/src/lib.rs`: includes `module.rs`.
- `scripts/gen_resources.py`, `scripts/import_upstream.py`: content above, module recipe rewrite, module textures,
  MekaSuit models.
- Follow-up seen, not fixed: `import_upstream.py` from `mek-ae01d09` rewrites the committed
  `mekanismgenerators` models of the Advanced Solar and Wind Generator (reverted by hand here).

## 6. In-game checklist

1. Craft Module Base and an Energy Unit; the module shows its texture, name "Energy Unit", uncommon colour.
2. Place the Modification Station facing each way: three bounding blocks (above, right, right-above); no room = drops.
   Break a bounding block: the station drops once, no ghost blocks.
3. Power the station, put a Meka-Tool right, Energy Units left: one install per half second, list shows "x n".
4. Remove one: it lands in the inventory and **stacks with a crafted module** (same `item_name`/rarity components).
5. Meka-Tool charges on a Chargepad up to 16 M FE (x 2 per Energy Unit; 8 units show 2.1 G).
6. Mining speed with Excavation Escalation (cycle with sneak + use, action bar); client and server agree (no
   block snapping back); empty tool mines slowly.
7. Attack damage rises with Attack Amplification; each hit takes energy.
8. Silk Touch / Fortune: install both, only the newer is on; drops follow. Vein mining on ore (vein) and, in extended
   mode, on stone within range.
9. Teleportation Unit: use teleports onto the looked-at block for energy; not when clicking a chest or the station.
10. MekaSuit: armour bar 20, toughness; a hit costs energy and takes less health; empty suit does not absorb.
11. Motorized Servo (sneak speed), Hydraulic Propulsion step assist (walk up 1 block), Frost Walker on boots
    (water freezes), Radiation Shielding lowers the dose, Elytra Unit glides and the stack is not rewritten every tick.
