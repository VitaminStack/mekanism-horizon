# Session w4-bow-tnt-hooks: Electric Bow shot, Obsidian TNT, removal hook

Wave 4, on the Horizon `8a268c6` mod API (`docs/sessions/w3-pin-move.md`). Three small items: the Electric
Bow shoots (M11), Obsidian TNT has Mekanism's fuse and radius (M12 Additions), and radioactive contents
are let out on every block removal (M10). State: **built, compiles at `8a268c6` (`cargo check`, 0 errors),
not tested in game.**

## Files

| File | What |
|---|---|
| `native/mekanism_native/src/gear.rs` | `bow_power` (draw curve), bow constants, unit test `bow_draw_power` |
| `native/mekanism_native/src/worn.rs` | `use_duration`/`use_animation` for the bow, `release_using` (the shot), `arrow_nbt`; the dead `arrow_loose`/`entity_shoot_bow` handlers removed |
| `native/mekanism_native/src/obsidian_tnt.rs` | new: Obsidian TNT through `block_changed`, `tnt_primed`, `entity_join_level` |
| `native/mekanism_native/src/radiations.rs` | `dumped_by` (host-free, was `broken`), `removing`/`removed` queue, sources added in `server_tick` |
| `native/mekanism_native/src/items.rs`, `teleporters.rs` | only the `TODO(pin-move)` notes on the edit queues, with what was checked (section 3) |
| `native/mekanism_native/src/lib.rs` | `break_block` also records the removal's dimension (fallback); wiring: `mod obsidian_tnt`, `ItemPart::release_using`, `BlockEntityPart::pre_remove_side_effects`, `Hooks::{block_changed, tnt_primed, entity_join_level}`, one line each in `use_animation` and `server_tick`; `arrow_loose`/`entity_shoot_bow` removed |

## 1. Electric Bow (M11)

Upstream: `src/main/java/mekanism/common/item/gear/ItemElectricBow.java` (`releaseUsing`, `getEnchantmentLevel`),
vanilla `BowItem` (`getUseDuration`, `getPowerForTime`, `releaseUsing`, `shootProjectile`).

- Horizon draws and shoots only the literal `minecraft:bow` (`horizon-client/src/game/items/item_use.rs`
  `use_duration`/`item_use_state`, `using_item.rs` `release_used_item`). `arrow_loose` and `entity_shoot_bow`
  never fire for a mod item, so the old Wave 1 handlers were dead and are gone.
- `use_duration` 72000 (`BOW_USE_TICKS`), `use_animation` `Bow`. A mod item with a duration above 0 is used
  over time on right click (`use_duration` hook doc).
- `release_using` (server side only, `entity == None` = the player whose hand acts, found with
  `acting_player()`):
  - charge = 72000 - `time_left`; power = `BowItem.getPowerForTime` (`(f^2 + 2f) / 3`, f = ticks / 20, max 1);
    below 0.1 nothing happens.
  - survival/adventure: needs `bow_cost` energy left (120 FE, 1200 FE in fire mode, from `MekanismConfig.gear`
    as already in `gear.rs`), minus what earlier shots still owe, and takes one `minecraft:arrow`
    (`take_items`: main hand first). Creative: no energy, no arrow (`MekanismUtils.isPlayingMode`).
  - summons `minecraft:arrow` at eye height - 0.1 with `Motion` = look x power x 3, `Rotation`, `Owner`,
    `pickup` 1 (2 in creative), `crit` at full power, `damage` 2.0. NBT keys from Horizon's
    `entity_nbt.rs` (`arrow_from_nbt`). Fire mode: `Fire` = 2000 ticks (Flame's `ignite` 100 s; upstream
    counts the mode as Flame level 1).
  - plays `minecraft:entity.arrow.shoot` (players source, pitch at the middle of vanilla's random range).
  - sets `used` (the item's use cooldown, as vanilla's return).
  - If `summon` fails the arrow is given back and nothing is paid.
- Energy is booked in `bow_cost` and paid at the held slot's next `inventory_tick` (`worn.rs` `held`): the
  stack in `release_using` is read-only.
  The booking (and the Flamethrower's fuel booking) is removed only when the selected slot holds the item
  that booked it and the write lands; switching the hotbar slot after a shot keeps it owed (review fix).

Gaps:
- Only plain arrows: no spectral or tipped arrows, no arrow in the off hand first (vanilla's order).
- No bow enchantments: Power, Punch, Infinity, Multishot, Piercing (Horizon applies them only on its own
  bow path). Flame is ignored; fire mode is the only fire.
- No random spread (inaccuracy 1), the shooter's motion is not added (`shootFromRotation`).
- Without arrows the bow still draws (vanilla refuses to start the use); nothing is shot.
- Sneak + right-click (fire mode toggle) answers on the server; the client may show a short draw.
- Unverified: that `acting_player()` is the releasing player inside `release_using`; that `Owner` keeps the
  arrow (spawned inside the shooter's box) from hitting the shooter; that `Fire` is read on a summoned arrow.

## 2. Obsidian TNT (M12 Additions)

Upstream: `src/additions/java/mekanism/additions/common/block/BlockObsidianTNT.java`,
`entity/EntityObsidianTNT.java` (`setData`), `config/AdditionsConfig.java` (`obsidianTNTDelay` 5 s = 100 ticks,
`obsidianTNTBlastRadius` 12).

Where the native part lives: in the `mekanism` package, through **global** hooks only. It names the block by
its id (`mekanismadditions:obsidian_tnt`), attaches no part to it and declares nothing, so the package does not
need to own the `mekanismadditions` namespace (which would clash with the content mod). `mekanismadditions`
stays content-only; without it the code never matches.

How: the block keeps the `minecraft:tnt` template, so Horizon primes it as vanilla TNT. The primed TNT is
changed as it joins the level, with `/data merge entity` semantics (`horizon-client/.../commands/data.rs`
reads `fuse`, `explosion_power`, `block_state` into the live TNT): `fuse` 100, `explosion_power` 12.0,
`block_state` `{Name: "mekanismadditions:obsidian_tnt"}`.

Which TNT is ours (Horizon source, `horizon-client/src/game/entities/tnt.rs`):
- `block_changed`: the block is replaced (fire, redstone, a blast, after a flint and steel) -> waiting, cause
  "blast".
- `tnt_primed`: it is lit; the block is still there (flint and steel, dispenser) or was just taken out
  (fire, redstone) -> cause "lit". Not asked for a blast.
- `entity_join_level`: a fresh `minecraft:tnt` within the block column (from 0.5 below the block's bottom to
  below the next block's bottom) takes the waiting entry. Entries wait 2 server ticks.
- Not `tnt_primed` + cancel + `summon`: a refused prime puts back **vanilla** TNT where fire or redstone
  already took the block (`prime_tnt_event_checked`).

Gaps:
- Set off by a blast it keeps Horizon's short fuse (10 to 29 ticks); upstream draws it from 100 (12 to 36).
- No lava particles (`EntityObsidianTNT.tick`), no own entity type or pick result.
- Unverified: that a template TNT block goes through these paths and that the join position is the block's
  bottom centre.

## 3. Block entity removal (M10) and `TODO(pin-move)` items

Upstream: `TileEntityMekanism.preRemoveSideEffects` -> `IRadiationManager.dumpRadiation` (unless
`shouldDumpRadiation` is false: creative tanks).

- `BlockEntityPart::pre_remove_side_effects` runs for any removal on the server (player, explosion,
  `/setblock`, our own `destroy_block`). Its host is a `LevelRandomHost`: no `ServerHost`, no world file, no
  dimension, and it may not change the world.
- Dimension: Horizon calls `block_changed` (with dimension and position) right before it removes the block
  entity in the same write (`horizon-world/src/level/update.rs` `chunk_set_block_state`). `block_changed`
  records `(dimension, pos)` for blocks whose id starts with `mekanism` and whose block changes;
  `pre_remove_side_effects` takes it. Order checked in the source (review): `Sim::set_block` -> `chunk_set_block_state` tells
  `block_changed` (`update.rs:421`) before `remove_block_entity` (`update.rs:447` -> `spill.rs:914`, this hook)
  for a player's break, an explosion (`level_set`), fire and `/setblock`. Only a piston dropping a carried
  block entity (`pistons.rs:190`) skips `block_changed`; pistons carry a block entity only where a part
  allows it, which this mod never does. The hook gets no dimension, so it cannot stand alone. A player's break also records it in `break_block`, in case
  `block_changed` does not.
- The total (`radiations::dumped_by`, as before) is queued and added as a source at the next server tick
  start. The player-break path (`break_block`) no longer radiates itself; it only empties the drop when
  `dumped_by` is above 0 (no double source).
- Other removal side effects stay player-break only (no `TODO(pin-move)` named them; each needs a
  `ServerHost` and writes the world): teleporter/entangloporter frequency forget, generator/special bounding
  blocks, multiblock break, bin contents memory, hum stop.

Edit queues (`TODO(pin-move)` in `items.rs` and `teleporters.rs`): **not changed, not safe yet.** Checked in
Horizon: `ItemPlace::PlayerHand::edit` runs with the player's state in place (`native_as_player`,
`native_item_places.rs` `game_edit`), and `use_item` writes no stale hand back (`use_item_hand.rs`). But:
- `edit_held` always means the main hand. An off-hand use (Portable Teleporter in the off hand, a sword in the
  main hand) would rewrite the main-hand stack at once; the teleporter's `edit_data` rebuilds it from SNBT with
  only `custom_data` (enchantments and damage lost). The queue touches the hand only while it holds an item of
  this package.
- `edit_held` is also reached from `right_click_block`, `living_entity_use_item_finish` (Canteen) and
  `break_block` (Disassembler), where vanilla writes the hand after the item's code; not checked in Horizon.
A direct write needs the used hand (`UseItemEvent.hand`) and those paths checked. The `TODO(pin-move)` notes
say so.

## Checks

- `cargo check` (local type check against `upstream/horizon` `8a268c6`, launcher Rust 1.99.1): 0 errors.
- `python scripts/validate_content.py`: OK.
- `cargo test --manifest-path logic/energy/Cargo.toml`: 348 passed (incl. `gear::tests::bow_draw_power`).
- `python scripts/parity.py --check`: 0 regressions. Parity files not regenerated (no content change).

## In-game checklist

1. Electric Bow, survival, charged, arrows in the inventory: right click draws with the bow pose; release
   after ~1 s shoots an arrow (critical particles at full draw), one arrow and 120 FE are gone. A short tap
   (2 ticks) shoots nothing.
2. Without arrows: no shot, no energy used. Below 120 FE: no shot, the arrow stays.
3. Sneak + right click: "fire mode on"; the next arrow burns and sets the target on fire; 1200 FE per shot.
4. Creative: shoots without arrows or energy; the arrow cannot be picked up.
5. Pick up a survival arrow after it lands.
6. Obsidian TNT (with `mekanismadditions`): flint and steel -> 5 s fuse, crater clearly larger than vanilla
   TNT (radius 12); the primed block looks like obsidian TNT. Redstone and fire: same. Next to exploding
   TNT: chain with a short fuse and radius 12.
7. Vanilla TNT next to it still has fuse 4 s and radius 4.
8. Radiation: fill a tank with nuclear waste (debug source), blow it up with TNT -> Geiger Counter shows
   radiation at its place. `/setblock <tank> air` the same. Breaking it by hand: radiation once (not double),
   the dropped tank is empty.
