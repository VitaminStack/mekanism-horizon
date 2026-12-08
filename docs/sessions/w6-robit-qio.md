# Session w6-robit-qio: Robit and Portable QIO Dashboard

Wave 6, TODO M08 (Robit) and M11 (Portable QIO Dashboard). Branch `claude/w6-robit-qio-259e6a`, Horizon pin
`11cd4438`, checked locally against `8a268c6` (`upstream/horizon`). State: **built, compiles (`cargo check`,
0 errors), pure parts unit-tested in `logic/energy` (`robit.rs`), not tested in game.** Every hook, event and
host method the new code calls was also found by name in the pin's SDK metadata (`libmod_vocab.rmeta`,
`libhorizon_mod_runtime.rmeta`); signatures were only checked against `8a268c6`.

Upstream sources (Mekanism 26.3, `upstream/mekanism-26.3`; assets and recipes from `upstream/mek-ae01d09`):

- `common/entity/EntityRobit.java` (`MAX_ENERGY`, `DISTANCE_MULTIPLIER`, `ticksRequired`, `tick`, `baseTick`,
  `collectItems`, `goHome`, `isOnChargepad`, `mobInteract`, `getItemVariant`, `drop`, `actuallyHurt`,
  `onDamageTaken`, `createNewCachedRecipe`), `common/entity/ai/RobitAIPickup.java`, `RobitAIFollow.java`.
- `common/item/ItemRobit.java` (`useOn`, stacks to 1, rarity rare), `common/tile/TileEntityChargepad.java`
  (`CHARGE_PREDICATE`: players and Robits), `common/config/UsageConfig.java` (`energizedSmelter` 5,
  `chargePad` 1,024).
- `common/item/ItemPortableQIODashboard.java` (stacks to 1, rarity rare), `PortableQIODashboardContainer`.
- Skins: `data/mekanism/mekanism/robit_skin/*.json` (13 skins), textures `textures/entity/robit/*`.

## 1. Content

`scripts/gen_resources.py`:
- `mekanism:portable_qio_dashboard` (stack 1, rare). Its window is a mod chest menu, so no menu type.
- `mekanism:robit` (stack 1, rare), the entity type `data/mekanism/horizon/entity_type/robit.json`
  (template `minecraft:cat`, `max_health` 1.0, `movement_speed` 0.3, as `EntityRobit.createAttributes`), and a
  plain item model `models/item/robit.json` over upstream's `mekanism:robit/robit` with the base skin texture
  (upstream draws the item with the special model type `mekanism:robit`).

`scripts/import_upstream.py`:
- `mekanism:robit` in `ITEM_SKIP` (its item definition is the special model type).
- The Robit's two models (`robit/robit`, `robit/robit_allay`, plus `item/robit_transforms`), every skin texture
  (`textures/entity/robit/*.png`, 64 files) and `item/robit_particle`; `entity/robit` joins the block atlas
  (`assets/minecraft/atlases/blocks.json`; upstream has its own atlas `mekanism:entity/robit`).
- The Portable Dashboard's item definition becomes a plain model (upstream tints the LED with
  `mekanism:color_component`) and its model's NeoForge sprite object (`neoforge_data.light_emission`) a plain
  sprite; the LED texture is copied.
- Two loop variables in `main()` shadowed the `png()` and `model()` helpers; the new block uses other names and
  runs before the QIO loops that reuse `model`.
- Recipes now import: `robit`, `portable_qio_dashboard` and `digital_miner` (it needs the Robit).

## 2. Portable QIO Dashboard (`qio_portable.rs`)

Upstream opens the Dashboard screen of the item's QIO frequency. In Horizon a content menu opened without a
block gets no menu data and no `menu_button`, so the block Dashboard's screen cannot be reused. The item opens a
mod chest menu (`open_menu`, 6 rows) instead; the menu moves nothing itself, every click reaches
`menu_clicked`.

- Use: opens the window of the bound frequency (next server tick: no menu opens while the player's state is
  swapped in). No frequency of that name: action bar "No public/private QIO frequency N exists".
- Sneak + use: next frequency (public 1 to 16, then private 1 to 16), as the Portable Teleporter; kept in the
  item's custom data (`mekanism_channel`, `mekanism_public`).
- Rows 1 to 5: one page of the network, one stack per type, most first; shown count capped at the stack size,
  stored amount in the lore. Left click takes a stack, right click one item, into the player's inventory.
- Row 6: previous page, totals (items/capacity, types, page, frequency), next page.
- A click on the player's inventory below stores that stack (items with components refused, as at the block
  Dashboard). The window refreshes every second.
- `qios.rs` gained `open_in(id, dimension)`/`store` by dimension (`compat::mod_block_entity_in`,
  `change_mod_block_entity_in`).

## 3. Robit (`robit.rs`, `robits.rs`)

**Why a cat.** Horizon `8a268c6`'s general entity types (`declare_general_entity`) are not sent to clients, not
drawn, not pickable, have no physics (`teleport_to` does nothing in the same level), no health, no name and no
capabilities: no Robit can be built on them (request 5 below). The Robit is a content living type on the cat
template: a tamed cat follows its owner, teleports to them beyond 12 blocks, never attacks and sits when told.

| Part | Upstream | Here |
|---|---|---|
| Placing | `ItemRobit.useOn` on a Chargepad that is not active | same; summoned next server tick at the pad, owner = user (`Owner` NBT, so tame), item's energy, slots and name; item used up except in creative |
| Home check | every 20 ticks: home loaded and no Chargepad, drop item and go | same (staggered by entity id); a summoned Robit without state is discarded, as `homeLocation == null` |
| Energy | 100,000 (`MAX_ENERGY`) | same, in the attachment `mekanism:robit` |
| Travel | `ceil(1.5 * sqrt(moved^2))` while following, owner > 2 blocks | same, moved distance from the last tick's position |
| Damage | `1000 * damage` energy, health reset except `/kill` | hit cancelled, energy taken next tick; `minecraft:generic_kill` passes |
| Out of energy | off a Chargepad: `goHome` (teleport, follow off) | same (other dimension: `teleport_to_level`) |
| Chargepad | charged like players, up to 1,024 a tick | `chargepads.rs` after the players, `robits::charge_on_pad` |
| Follow | own goal (4/2 blocks, teleport at 144) | the cat's: `Sitting` false while following (`FollowOwnerGoal` 10/5, teleport beyond 12) |
| Pick-up | items in the box grown by 1.5; walk to items within 10 | same box, one entity a tick, pick-up sound; every 10 ticks `move_to` the nearest item |
| Inventory | 27 slots + energy slot | 27 slots + smelting input/output in `mekanism:robit_items` (`ITEM_STACKS` codec); no energy slot |
| Smelting | furnace recipes, 100 ticks at 5/tick | same (`recipe::Recipes::processing(SMELTING)`, `robit::smelt_tick`) |
| Window | tabbed screens (main, inventory, smelting, crafting, repair) | one chest menu, 4 rows: rows 1-3 inventory; row 4 follow, drop pick-up, go home, energy, smelting in, progress, out |
| Pick up | sneak + Configurator: drop item variant | same; item keeps energy (`horizon_energy`), slots (`mekanism_robit_items`), name (`mekanism_robit_name`), skin (`mekanism_robit_skin`) |
| Name | name tag, item `ROBIT_NAME` | vanilla name tag (left to vanilla); name kept through item and back |
| Drawing | `RenderRobit` with the skin's texture | entity renderer drawing `mekanism:item/robit` (base skin) turned by `body_rot` |

Window clicks: robit slot left click takes the stack, right click half; a player slot left click (or shift)
stores the stack into the inventory, right click into the smelting input. Follow, pick-up and "Go home"
toggle/act. The window refreshes every 10 ticks.

Values in `robit.rs` (unit tests: travel rounding, damage cost, follow threshold, smelting 100 x 5, reach box,
charging).

### Gaps
- **Crafting and repair windows**: not ported (no crafting-grid menu without a block).
- **Skins**: stored and kept through the item, but only the base skin is drawn (the renderer has no host to read
  an entity's skin); no skin selection screen; no holiday skins; the Allay skin model is imported but unused.
- **Energy slot**, **security modes** (any player may open it), the `MekanismTeleportEvent.Robit` event.
- Cat behaviour that stays: meows and purrs (cat sounds), may lie on beds and chests, brings morning gifts,
  creepers and phantoms avoid it; not fire immune (lava and fire only cost energy). Size 0.6 x 0.7 (upstream
  0.6 x 0.65). Follow distances are the cat's. A sitting (not following) Robit does not walk to items.
- Travel cost is the distance moved, without upstream's navigation check: the cat's teleport to its owner is charged as travel.
- Values: the 26.3 checkout's (`MAX_ENERGY` 100,000); `ae01d09` reads `robitMaxEnergy` from config.
- Unverified: whether entity attachments with a codec save with the entity (first use of `AttachmentType` in
  this mod); the state is also kept in memory until the first tick sees it stored.

### Review fixes (Wave 6 review, after merging `test/wave6-acceptance`)
- A Robit is discarded only after its item entity spawned (`drop_item` reports it): home-missing check and
  sneak + Configurator. An attachment read error (state or slots) aborts the tick, the pick-up or the window
  click instead of acting on defaults.
- Death: upstream `EntityRobit` has no death loot and spills no inventory (no loot table, no `dropEquipment`
  override), so `/kill` loses its contents there too; nothing is spilled here either. The in-memory entries
  (`LAST`, `INIT`, live set) are cleared in `entity_leave_level` and `server_stopping`.
- `entity_tick_listened` answers true only while a Robit is in a loaded level (live set from
  `entity_join_level`/`entity_leave_level`), so other entities' ticks are not asked for otherwise.
- Smelting copies the candidate recipes (ingredient, count, output) out of `NATIVE.recipes` and drops the lock
  before the host's ingredient tests.

## 4. Horizon notes

- HORIZON_REQUESTS request 5: general entities are unusable at `8a268c6` (see above); the Robit is built on a
  content living type. Missing for a full port: a general entity that is synced, drawn, pickable and moves; a
  way to remove template goals by kind for content types; host access in entity renderers (per-entity skin).

## 5. In-game checklist

1. Craft the Robit and the Portable QIO Dashboard (recipes appear in the recipe book).
2. Robit item on an idle Chargepad: a Robit appears on the pad, the item is used up (not in creative). On a
   charging pad nothing happens.
3. Right click the Robit: window opens with 4 rows. Toggle Follow: it stands up and follows; walk away 20 blocks:
   it teleports; energy drops while it walks. Toggle again: it sits.
4. Drop pickup on, Follow on, throw cobblestone near it: it walks over and collects (pick-up sound); items show
   in rows 1-3.
5. Right click raw iron from your inventory in the window: it goes to the smelting input; after 5 s an iron
   ingot is in the output; energy drops by 500.
6. Hit it: no damage, energy drops 1,000 per point. `/kill @e[type=mekanism:robit]` kills it.
7. Drain its energy away from the pad: it teleports home and sits; on the pad it charges (energy rises up to
   1,024 a tick).
8. Break the home Chargepad: within a second the Robit drops as an item. Place that item on a pad again:
   energy, inventory and name are back.
9. Sneak + Configurator on a Robit: it drops as an item with its contents.
10. Name tag on it: name shows, survives pick-up and placing.
11. Save, quit, reload: Robit still there with inventory and energy.
12. Robit looks like the Robit model (not a cat), facing its walking direction.
13. Portable QIO Dashboard: QIO Drive Array with a drive on public frequency 1; use the dashboard: window shows
    the items, take/store work, pages switch; sneak + use changes frequency (action bar).
