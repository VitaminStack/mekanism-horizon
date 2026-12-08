# Session w6-modules-meka: module system, Modification Station, Meka-Tool, MekaSuit

Wave 6, TODO M11 (MekaSuit, Meka-Tool, Modification Station, modules) and the two Generators modules of M10.
Branch `claude/w6-modules-meka-281afe`, Horizon pin `11cd4438`. State: **built, compiles (`cargo check`,
0 errors), the rules are unit-tested in `logic/energy` (20 tests in `module::tests`), not tested in game**.
Follow-up (same branch, after merging `test/wave6-acceptance`): the module effects of §3b; every module type now
has its effect, is refused at the station with its reason (Color Modulation), or misses one part named in §4
(the Hydrostatic Repulsor's swim boost).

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

## 3b. Module effects (follow-up)

Numbers in `module.rs` (tests `suit_numbers_match_upstream`, `jetpack_fuel_follows_the_mode`, `blasting_planes`,
`farming_transforms`, `color_modulation_is_refused`); the worn effects in the new `suit.rs`, called from the armour
slots' `inventory_tick` in `modules.rs`, which writes each piece's energy and paste change in one slot write.
Creative and spectator players use no energy (`useAllEnergy` with a player not in playing mode).

| Module | Effect here | Values (upstream source) |
|---|---|---|
| Vision Enhancement | hidden night vision (220 ticks, given again below 201) while on and powered; only night vision of at most 220 ticks this suit gave is taken away | 500 FE/t (`mekaSuitEnergyUsageVisionEnhancement`; `ClientTickHandler`: 220 ticks) |
| Nutritional Injection | helmet paste tank; fills the food bar in survival/adventure | 50 mB + 20,000 FE per point, saturation 0.8 (`nutritionalPasteMBPerFood`, `mekaSuitEnergyUsageNutritionalInjection`, `nutritionalPasteSaturation`); tank 128,000 mB (`mekaSuitNutritionalMaxStorage`) |
| Electrolytic Breathing | under water at eye level (2^n a tick) or in rain (half): air, and 2 mB hydrogen per unit into the chest's jetpack (Jetpack, Armored Jetpack, MekaSuit with Jetpack Unit) and, with `breathing.held`, the held hydrogen item | 2 x hydrogen's 2 FE/mB = 4 FE per unit (`chemical_attribute_fuel`, `ModuleElectrolyticBreathingUnit`) |
| Inhalation Purification | effects of the chosen kinds (default harmful) run 9 ticks faster; magic damage (`minecraft:magic`, `indirect_magic`) absorbed | 40,000 FE per effect a tick (`mekaSuitEnergyUsagePotionTick`); magic ratio 1 at 1,000 FE a point (`mekaSuitMagicDamageRatio`, `mekaSuitEnergyUsageMagicReduce`) |
| Solar Recharging | charges while the sun is seen from eye + 0.2 (the Solar Generator's sun check, climate table and sky darkening) | 500 x peak x brightness x units FE/t (`mekaSuitSolarRechargingRate`) |
| Jetpack | the Jetpack's code (`worn.rs`): modes normal/hover/vector/disabled from `jetpack_mode`, thrust 0.15 per mB burnt, `ceil(mult)` mB a tick (`jetpack_mult`, `jetpack_mult.hover`); fall damage ends after a push; hydrogen drawn by clicking a hydrogen tank with the body armour | 24,000 mB per unit (`mekaSuitJetpackMaxStorage`); excess vented when a unit comes out |
| Charge Distribution | up to 10,000 FE/t from the body armour into the held items, then the main inventory (`ITEM_ENERGY`); the worn MekaSuit pieces' energy evened out | `mekaSuitInventoryChargeRate` |
| Gravitational Modulating | `may_fly` while the unit holds 1,000 FE (survival/adventure); 1,000 FE/t while flying; left Control while flying pushes forward by the speed boost for 4 x 1,000 FE/t | `mekaSuitEnergyUsageGravitationalModulation`, `BOOST_ENERGY_MULTIPLIER`, `SprintBoost` 0/0.05/0.1/0.25/0.5 |
| Dosimeter, Geiger | the dose and the level where the player stands on the action bar, once a second | `ModuleDosimeterUnit`, `ModuleGeigerUnit` (HUD elements upstream) |
| Locomotive Boosting | while sprinting (not gliding) the client pushes forward by the boost, a fifth in the air and in water; the server takes the energy | `clampToInt(100 x boost / 0.1)` FE/t (`mekaSuitEnergyUsageSprintBoost`) |
| Geothermal Generator | charges in lava (counts as lava over the whole legs) or burning (at least 200 degrees); takes a share of fire damage for no energy | units x 10 x (1300 - 300) x height / leg height (`mekaSuitGeothermalChargingRate`, lava 1300 K); 0.8 x n/8 (`mekaSuitHeatDamageReductionRatio`) |
| Magnetic Attraction | items without pick-up delay within 4 + range of the player's box fly to the player | range 0/1/3/5/10, `ceil(250 x range)` FE per item (`mekaSuitEnergyUsageItemAttraction`), motion `(min(diff, 1) - player motion) x 0.2` |
| Hydraulic Propulsion jump | a jump with left Control held adds the boost upward (its square root while Locomotive Boosting runs) | 0/0.5/1/3/5, `ceil(1000 x boost / 0.1)` FE (`mekaSuitBaseJumpEnergyUsage`) |
| Laser Dissipation | a laser beam hitting a wearer loses the summed dissipation and lets the refraction share through without damage | helmet 0.15/0.2, body 0.3/0.4, pants 0.1875/0.25, boots 0.1125/0.15 (`ItemMekaSuitArmor`) |
| Blasting | breaks the plane around the mined block on the looked-at side (up/down: square; sides: one below to 2r - 1 above); blocks of hardness above 0, each at its destroy energy; not while sneaking | radius 0 to 4 (`IBlastingItem.findPositions`) |
| Farming | strips logs/wood/stems/hyphae, makes dirt paths, tills farmland in a square (axe: the plane facing the side), keeps the log axis | diameter 1/3/5/7, 10 FE a block (`mekaToolEnergyUsageAxe/Shovel/Hoe`), order axe, shovel, hoe (`TOOL_FUNCTIONS`) |
| Shearing | right click on a shearable mob shears it (`mob_shear`: sheep, mooshroom, snow golem, bogged, copper golem) | 10 FE (`mekaToolEnergyUsageShearEntity`) |

The client owns a player's motion in Horizon (`entity_set_velocity` refuses players), so the Locomotive Boosting push,
the Gravitational Modulating boost and the boosted jump are pushed by the client (`suit::State::client_tick`, reading
its own worn stacks and abilities, both sides); the client tells the server of a boosted jump and of the flight boost
on `mekanism:suit_use`, the server pays for sprinting itself.

The Meka-Tool now reads block hardness (`HostBlockStates::destroy_speed`): blocks of hardness 0 cost half the destroy
energy, as upstream; HORIZON_REQUESTS §8 is answered.

### Review fixes

- **Security:** `break_block` (`lib.rs`) checks `may_break` (security, and private storage only by its owner) before
  the Atomic Disassembler's and the Meka-Tool's area breaks run; the Disassembler's vein (`items.rs`) and the
  Meka-Tool's vein and blasting loops (`modules::destroy_block`) check it again for every extra block, so a locked or
  private block is never broken by a neighbour's vein or plane.
- **Damage absorption:** `living_incoming_damage` runs once per hit on the server. The energy owed by a piece now
  adds up per tick, and each hit first takes off what earlier hits of the same tick already owe, so two hits in one
  tick are both paid and never spend the same FE twice. The pending hit cost is taken out of its mutex before the slot
  is rewritten, so the lock is never held across a host call.
- **Energy Unit removed:** the stored energy is cut to the new capacity, as upstream
  (`ModuleEnergyUnit.onRemoved` calls `ContainerType.ENERGY.clampContents`).
- **Tooltip:** `modules::tooltip` returns early for the Meka-Tool, the MekaSuit and module items; `NATIVE.tooltip` has
  no line for any of them, so no energy or gear line is lost.

## 4. Gaps

Refused at the station (the module item's tooltip gives the reason, `module::unavailable`):

- **Color Modulation**, for two reasons: (1) the colour is for the worn MekaSuit, and this port has no worn look
  (upstream draws OBJ armour models, `MekaSuitArmor`; Horizon content has flat equipment layers only, no OBJ armour,
  HORIZON_REQUESTS §9; a dyeable flat layer would need a texture upstream does not ship); (2) this port's station has
  no colour input (not a Horizon limit). The item icon tint alone could use vanilla's `minecraft:dye` tint with
  `minecraft:dyed_color` once a colour can be set.

Works only in part:

- Hydrostatic Repulsor's `swim_boost` (4 units): Horizon has no swim speed attribute (NeoForge's `SWIM_SPEED`),
  HORIZON_REQUESTS §10; the water movement part works.
- Shearing: mobs only; shearing blocks (`SHEARS_TRIM`, `SHEARS_DIG`) and dispensers do not use the unit.
- Farming: vanilla's transforms only (no copper scraping or waxing, no campfire dousing, no data-pack
  `neoforge:block_transformer` entries).
- Blasting: the vein of a blasted block is not followed (upstream vein-mines from every blasted block); the side is
  the look's strongest axis, not a ray to the block face.
- Gravitational Modulating: the flight is a game ability, saved with the player, while this mod's list of grants is
  not; so a survival or adventure player who may fly without a powered unit loses the flight (also flight another mod
  gave). No game event (`GRAVITY_MODULATE`) is sent. A player who logs out flying may fall on login: the player tick
  can run before the body armour's first tick and take the flight back.
- Electrolytic Breathing: water is the block at eye level being `minecraft:water` (no waterlogged blocks, no fluid
  height); hydrogen goes only into this mod's hydrogen items.
- Geothermal Generator: Horizon tells "in lava", not the lava's height; other hot fluids do not count.
- Inhalation Purification: Horizon cannot shorten an effect, so it is removed and given again 9 ticks shorter
  (an absorption effect's hearts start over); the `mekanism:speed_up_blacklist` tag is not read.
- Dosimeter, Geiger: action bar line instead of a HUD element; no decay timer.
- Boost key: left Control (Mekanism's default), not rebindable; sprint is usually the same key.

Deviations from upstream:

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
- `native/mekanism_native/src/modules.rs` (new): stack data, station, Meka-Tool, MekaSuit hooks; module tanks,
  Blasting, Farming, Shearing, laser shielding.
- `native/mekanism_native/src/suit.rs` (new, follow-up): the MekaSuit's worn module effects, client pushes,
  `mekanism:suit_use` channel.
- Follow-up also touched: `worn.rs` (Jetpack Unit, thrust byte), `gear.rs` (`jet_motion_at`), `items.rs` (tank
  fills, Farming click), `lasers.rs` (dissipation), `radiations.rs` (`suit_readout`), `lib.rs` (hooks).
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
12. Color Modulation Unit: the station refuses it; the module's tooltip says why.
13. Helmet: Vision Enhancement on (sneak + use is the Meka-Tool's only; switch it at the station): night vision
    without icon, ends when switched off or the helmet comes off; energy drops 500 FE/t.
14. Helmet with Nutritional Injection: click a tank of nutritional paste, tooltip shows paste; hungry in survival:
    the food bar fills, paste and energy drop.
15. Helmet with Electrolytic Breathing under water: air stays full; the jetpack in the chest slot gains hydrogen.
16. Inhalation Purification: poison runs out about ten times faster; magic damage (Instant Damage potion) is taken
    by the suit for energy.
17. Solar Recharging in the sun at noon: the helmet charges; at night or under a roof not. Geothermal: stand in lava
    or burn, the pants charge; fire damage lower.
18. Body armour with Jetpack Unit: click a hydrogen tank to fill; fly in normal/hover/vector (station config), thrust
    rises with the multiplier; removing the unit vents the excess.
19. Charge Distribution: an empty Meka-Tool in hand charges from the body armour; worn pieces even out.
20. Gravitational Modulating in survival: double-jump flight; energy drops while flying; left Control speeds up; take
    the body armour off or run it empty: flight ends. Relog: no flight left without the unit.
21. Dosimeter/Geiger: action bar line once a second near a radiation source.
22. Locomotive Boosting: sprinting is faster, energy drops only while sprinting. Hydraulic Propulsion: jump with left
    Control: higher jump, energy drops.
23. Magnetic Attraction: dropped items within range fly to the player.
24. A laser at a full suit with Laser Dissipation: much less damage.
25. Meka-Tool: Blasting (3 x 3 and more, sides from one below), Farming (till/path/strip area, logs keep their
    axis), Shearing a sheep (wool drops, 10 FE); grass and torches cost half the destroy energy.
26. Review fixes: a vein or blasting area (Meka-Tool and Disassembler) next to another player's locked block or
    private storage leaves that block; clicking it breaks nothing. Two hits in one tick (two mobs, or an arrow and a
    melee hit) on a powered MekaSuit: both absorbed, the energy drops by both costs.
