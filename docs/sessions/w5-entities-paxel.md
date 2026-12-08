# Session w5-entities-paxel: Paxel shovel, Tools tooltip and mob gear, Walkie-Talkie; entity blockers

Wave 5, on the Horizon mod API checked locally against `8a268c6` (`upstream/horizon`); the pin is the Nightly
`11cd4438`, whose SDK ships only compiled metadata. Every hook, event, phase and host method the new code
calls was also found by name in that SDK's `libmod_vocab.rmeta` (`use_item_on_block`, `ItemAfterBlock`,
`right_click_item`, `item_tooltip`, `finalize_spawn`, `UnspawnedMobEdits`, `set_equipment`, `hurt_and_break`,
`set_hand_item`, `max_damage`, `is_secondary_use_active`, `special_multiplier`, `level_random`); signatures
were only checked against `8a268c6`.
State: **built, compiles (`cargo check`, 0 errors), not tested in game.**

All native code sits in the `mekanism` package and listens only to **global** hooks, keyed by item or entity
type id, as Obsidian TNT does (`docs/sessions/w4-bow-tnt-hooks.md`). It attaches no part, requests no
`item_key` for a foreign item (a requested registry key is resolved at load and an unknown one is a
registration refusal, which stops the load: `horizon-mod-runtime/src/registry_keys.rs` `request`,
`horizon-mod-api/src/parts/items.rs` `item_key`) and owns no
`mekanismtools` or `mekanismadditions` namespace. Without those content mods nothing matches.

## Files

| File | What |
|---|---|
| `native/mekanism_native/src/mektools.rs` | new: Paxel shovel action (`use_item_on_block`), "HP" tooltip (`item_tooltip`), spawn equipment glue (`finalize_spawn`) |
| `native/mekanism_native/src/mob_gear.rs` | new, Horizon-free: `MobEquipmentHelper` rolls and defaults, unit tests (run in `logic/energy`) |
| `native/mekanism_native/src/walkie.rs` | new: Walkie-Talkie on/off and channel (`right_click_item`), tooltip (`item_tooltip`) |
| `native/mekanism_native/src/lib.rs` | `mod` lines; hooks `use_item_on_block`, `right_click_item`, `item_tooltip`, `finalize_spawn` (one call each) |
| `logic/energy/src/lib.rs` | includes `mob_gear.rs` for its tests |
| `scripts/gen_additions.py` | adds the `walkie_talkie` item (declaration, models, textures, recipe, item definition) |
| `content/mekanismadditions/...` | regenerated: `horizon/item/walkie_talkie.json`, `items/walkie_talkie.json`, `models/item/walkie_talkie*.json`, `textures/item/walkie_talkie*.png`, `recipe/walkie_talkie.json` |

## 1. Paxel as a shovel (Tools)

Upstream: `src/tools/java/mekanism/tools/common/registries/ToolsItems.java` `PaxelItem.useOn`: the axe's
`BLOCK_TRANSFORMER` first; if that does not consume the click, `BlockTransformers.SHOVEL`. Vanilla 26.3's
`data/minecraft/block_transformer/shovel.json` (read from the 26.3 client jar): a block in
`#minecraft:turns_into_dirt_path` with a `#minecraft:air` block above becomes `minecraft:dirt_path`; the bottom
face is disallowed; `item_damage_per_use` 1; sound `minecraft:item.shovel.flatten`.

- Hook `use_item_on_block`, phase `ItemAfterBlock` (`Item.useOn`, after the block passed; Horizon applies
  adventure mode's `can_place_on` gate before this phase, `horizon-client/src/game/items/use_hand.rs`), on the
  server only, for an item `mekanismtools:*_paxel`; it answers `SuccessServer` (the server swings the hand).
  Server only like this package's other click hooks: whether a client-side cancel still reaches the server
  was not settled from the source. Writes: `set_block` to the dirt path's default state (neighbours and
  clients told), the sound at the block centre (blocks source, volume 1, pitch 1), `hurt_and_break(1)` on
  the used hand, skipped for creative players (checked in our code: Horizon's `hurt_and_break` does not say
  whether it skips them).
- The axe action stays the item's content `block_transformer` component. No block is both an axe and a
  shovel target, so the order does not matter: the hook only takes clicks the axe could not.

Gaps: no `BLOCK_CHANGE` game event, no use statistic (Horizon exposes neither here); the client does not
predict the path, so it appears after the server's answer. Unverified: that the game keeps the
`hurt_and_break` write after the cancelled use (it changes the stack in the hand while the click runs). Horizon has no host call
for a `block_transformer` registry entry, so the shovel rule is coded from the vanilla file; a data pack that
changes `shovel.json` is not followed.

## 2. "HP" durability tooltip (Tools)

Upstream: `ToolsDataComponents.DISPLAY_HP` on every Mekanism Tools tool, paxel, shield and armour piece
(`ToolsItems.setCommonProperties`); appender: `ToolsLang.HP` ("HP: %1$s") with
`getMaxDamage() - getDamageValue()` when the stack is damageable and `displayDurabilityTooltips` (client config,
default true) is on.

- Global `item_tooltip`: any `mekanismtools:*` item whose item has `max_damage` > 0 gets
  `tooltip.mekanismtools.hp` with the remaining durability (white).

Gaps: the line is appended at the end of the tooltip (upstream: before the unbreakable line); a stack-specific
`max_damage` override or `unbreakable` component is not read (Horizon's `max_damage` is the item's default).

## 3. Mob spawn equipment (Tools)

Upstream: `src/tools/java/mekanism/tools/common/MobEquipmentHelper.java` on NeoForge's `FinalizeSpawnEvent`;
defaults from `config/ToolsConfig.java`: armour chance 0.1 x the special multiplier; weapon chance 0.01
(0.05 on hard); per material weapon allowed, sharp weapon weight 0.33, sword chance 0.5 (else spear; not sharp:
shovel), each piece chance 1, stop after a piece 0.25 (0.1 hard). Material uniform over Refined Glowstone,
Lapis Lazuli, Refined Obsidian, Steel, Bronze, Osmium; piglins always Refined Glowstone. Zombies (not drowned,
not zombified piglins) get armour and weapons, skeletons (not wither skeletons) and piglins armour only.

- Global `finalize_spawn` (server, read-only host, before the mob's own `finalizeSpawn` as upstream):
  `edits.set_equipment` into empty slots only (`setStackIfEmpty`). Types: `minecraft:zombie`, `husk`,
  `zombie_villager`; `skeleton`, `stray`, `bogged`, `parched`; `piglin`.
- Rolls are drawn in upstream's order (`mob_gear::roll`) from a splitmix64 stream seeded by a copy of the
  level random's state (`LevelRef::random`, read, not drawn), dimension, type and spawn position: Horizon
  requires listeners of this hook to be pure functions of their inputs (they run on replayed ticks), so the
  level random may not be advanced. The level state changes every tick, the position between mobs of one
  tick. The chances match; the stream is not vanilla's.

Gaps: no enchanting of the gear (`weaponEnchantmentChance` 0.25, `armorEnchantmentChance` 0.5): Horizon has
no `EnchantmentHelper.enchantItemFromProvider`. Mod mob types of these classes (a content type on the zombie
template) are not recognised. Vanilla's own equipment roll runs after and can replace the zombie's weapon, as
upstream.

## 4. Shield texture (Tools): not built

Upstream draws the shield with its own special model type `mekanismtools:shield` (vanilla's `ShieldModel`
with the material's entity texture). Horizon's special model renderers (`horizon-mod-vocab/src/client/
special_model_renderers.rs`, `register_special_model_renderer`) draw only **resource (JSON) models**, posed and
tinted; there is no way to draw an entity model layer. A port would need the shield geometry rebuilt as a
JSON model (two boxes with the entity texture's box UVs), the entity textures placed in an item atlas, and the
vanilla shield's special transform. That cannot be checked without the game, so it is left open; the shield
keeps the vanilla model (values are correct).

## 5. Walkie-Talkie (Additions)

Upstream: `src/additions/java/mekanism/additions/common/item/ItemWalkieTalkie.java` (`WalkieData(channel,
running)`, default channel 1, off; sneak + use toggles running; `changeMode` moves the channel by the mode
key/scroll shift while running, `floorMod(channel + shift - 1, 8) + 1`, and says "Channel changed to: N";
stacks to 1), tooltip (`OnOff.of(running, true)`: on green, off red; "Channel: N" dark aqua; "Voice server
disabled." dark red while `AdditionsConfig.voiceServerEnabled` is off, the default), recipe
`walkie_talkie.json` (osmium, steel, basic circuit).

- Content: `mekanismadditions:walkie_talkie` (template `minecraft:iron_ingot`, stack 1), upstream models and
  textures, recipe, item definition. The definition selects `walkie_talkie_ch<N>` by the
  `minecraft:custom_model_data` string `ch<N>` instead of upstream's `mekanismadditions:walkie_data` component
  (Horizon content cannot declare a data component).
- Native (`walkie.rs`), global `right_click_item` on the server: sneaking toggles running; not sneaking on a
  running walkie: next channel (1..8, wrapping) and the action bar "Channel changed to: N"; not sneaking on an
  off walkie: passes. The stack is rewritten in the used hand (`LivingRef::set_hand_item`) with
  `custom_data.walkie_channel` / `walkie_running` and the model string; the click answers `Success`.
- Tooltip lines from `item_tooltip`.

Differences and gaps:
- **No radio.** Upstream's radio is a TCP voice server (`common/voice/VoiceServerManager.java`,
  `VoiceConnection.java`, `client/voice/*`): microphone audio between players holding a running walkie on the
  same channel, port 36123. It is **off by default** upstream. There is no chat routing upstream. Horizon gives
  mods no microphone input, no audio stream playback and no sockets, so nothing is sent; the tooltip always
  shows "Voice server disabled.", which is upstream's default state.
- Channel change: Horizon has no Mekanism mode key or sneak-scroll; a plain right click on a running walkie
  changes the channel (upstream passes that click).
- The click answers `SuccessServer` (the server swings the hand; upstream's `SUCCESS`).
- Unverified: that a hand write inside `right_click_item` (`LivingRef::set_hand_item`) is not overwritten by
  the game after the cancelled use (Wave 4 left the teleporter's hand edits queued for this reason,
  `docs/sessions/w4-bow-tnt-hooks.md` section 3); the client does not predict the click (the server's answer
  wins).

## 6. Baby mobs and spawn eggs (Additions): blocked

Upstream: `common/entity/baby/EntityBaby*.java`, `BabyType` (Bogged, Creeper, Enderman, Parched, Skeleton,
Stray, Wither Skeleton), `registries/AdditionsEntityTypes.java` (own entity types `mekanismadditions:baby_*`,
half-size dimensions, speed -50 %, health -50 %, attack -75 %, xp x 2.5, half creeper blast),
`world/modifier/BabyEntitySpawnBiomeModifier.java` (spawns as a share of the adult's monster spawns, per biome,
with spawn costs) plus structure modifiers, spawn eggs per type.

Why it cannot be built cleanly at `8a268c6`/`11cd4438`:
- A content `entity_type` copies one of `ENTITY_TEMPLATES` (`horizon-mod-package/src/content.rs`):
  `snowball`, `cat`, `parrot`, `villager`, `wandering_trader`, `wolf`, `zombie`. No creeper, skeleton,
  stray, bogged, parched, wither skeleton or enderman: the type `mekanismadditions:baby_creeper` cannot be a
  creeper (AI, explosion, model, sounds, drops).
- A native type (`GeneralTypesRegistrar::declare_general_entity`, `horizon-mod-vocab/src/parts/
  entity_types.rs`) has category `Misc` only (no natural spawning, no mob class or AI) and must be in a
  namespace the declaring package owns; the `mekanism` package does not own `mekanismadditions`
  (Obsidian TNT packaging).
- So `biome_modifier` `add_spawns` (supported, `docs/modding/src/how-to/content-mods.md`) has no baby type to
  name, and spawn eggs have nothing to spawn.
- A stand-in (vanilla mobs scaled with `minecraft:scale` 0.5 and tagged) would not be the upstream entity: no
  `/summon mekanismadditions:baby_*`, different save id, changed vanilla spawns. Not built.

Unblocks it: creature templates for `minecraft:creeper`, `skeleton`, `stray`, `bogged`, `parched`,
`wither_skeleton`, `enderman` in content `entity_type` (with `attributes`), and a dimension/scale field.

## 7. Balloons (Additions): blocked

Upstream: `common/entity/EntityBalloon.java` (`MobCategory.MISC`, 0.4 x 0.45, colour, latched to an entity or
a block (fence), rises, pops on hit with particles and sound, `pop_pop` advancement), `client/render/entity/
BalloonRenderer.java`, 16 colour items `<color>_balloon`, recipes.

Why not built: a balloon is a non-living entity of its own. Content `entity_type` has no such template
(`snowball` is a thrown item). A native general entity type would fit (`Misc`, `general_entity_tick`,
attachments, an `EntityRenderer`), but only as `mekanism:balloon`, since the package does not own
`mekanismadditions`; that would write a non-upstream entity id into saved worlds. Moving `mekanismadditions`
into the native package (as `mekanismgenerators` was, `docs/sessions/w3-pin-move.md` section 1) would allow
`mekanismadditions:balloon`; that is a packaging decision, not taken here. The balloon items and recipes stay
out (50 skipped recipes in `gen_additions.py`).

## Checks

- `cargo check` (local type check against `upstream/horizon` `8a268c6`, launcher Rust 1.99.1,
  `CARGO_TARGET_DIR=target/native-check` in the worktree): 0 errors, no warnings in the new files.
- `python scripts/validate_content.py`: OK.
- `cargo test --manifest-path logic/energy/Cargo.toml`: 373 passed (incl. 5 `mob_gear` tests).
- `python scripts/parity.py --check`: 0 regressions, 21 newly done (the Walkie-Talkie item and its assets). Parity files not regenerated (the manager regenerates after the merge).

## In-game checklist

Needs the `mekanism` package plus the content mods `mekanismtools` and `mekanismadditions`.

1. `/give @s mekanismtools:iron_paxel`; right click grass, dirt, podzol, coarse dirt, mycelium, rooted dirt
   from the top or a side: dirt path, shovel sound, 1 durability gone. Under a block (no air above) or from
   below: nothing. On a log: stripped (axe), not a path. In creative: no damage.
2. Same paxel: hover in the inventory: "HP: 500" (iron paxel: 2 x 250). Damage it: the number drops.
   `/give @s mekanismtools:steel_helmet`: an "HP" line too. A vanilla iron pickaxe: no line.
3. Hard difficulty, many zombies (`/summon minecraft:zombie` repeatedly, a few ticks apart, or a dark area at
   night): about 10 % of the time with Mekanism armour from boots upward (special multiplier 1 needs an
   effective difficulty above 4; at a low regional difficulty the chance drops to 0); rarely a Mekanism
   sword, spear or shovel. Two summons in the same tick at the same spot get the same roll. Piglins only Refined Glowstone armour. Wither
   skeletons and drowned never. Without `mekanismtools`: no change.
4. `/give @s mekanismadditions:walkie_talkie`: tooltip "off" (red), "Channel: 1", "Voice server disabled.".
   Sneak + right click: model shows channel 1, tooltip "on". Right click: action bar "Channel changed to: 2",
   model channel 2. Eight clicks wrap back to 2. Sneak + right click: off, plain model. In the off hand: the
   same. Craft it (osmium ingot, two steel ingots, steel ingot, basic circuit as upstream's pattern).
5. Not built (expect nothing): `/summon mekanismadditions:baby_creeper` fails; no balloons; no spawn eggs.
