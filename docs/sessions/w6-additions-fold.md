# Session w6-additions-fold: Mekanism Additions in the native package, balloons; baby mobs still blocked

Wave 6, 08.12.2026. User decision of 08.12.2026: fold `mekanismadditions` into the native package `mekanism`,
the same way `mekanismgenerators` was folded in (`docs/sessions/w3-pin-move.md` section 1). It is needed because an entity
type's id must be in a namespace the declaring package owns (`horizon-mod-vocab/src/parts/owned_namespaces.rs`),
and no two mods may own one namespace (`horizon-mod-package/src/content.rs` `clash`).

State: **built, compiles (`cargo check` against `upstream/horizon` `8a268c6`, 0 errors), not tested in game.**
The first balloon (a native general entity type) was rejected by the porting manager: invisible and unhittable
balloons are not a working feature. The balloon was rebuilt as a content living type on the parrot template, the way
the Robit is built (`docs/sessions/w6-robit-qio.md`); section 2. API names of the first build were found by name in
the pin's prebuilt `%APPDATA%\horizon-launcher\native\prebuilt\11cd4438...-x86_64-pc-windows-gnu\api\deps\*.rmeta`;
the rebuild uses the calls the Robit uses (`summon`, synced `AttachmentType`, `entity_tick_post`,
`register_entity_renderers`, `living_incoming_damage`) plus `attack_entity`, `entity_by_uuid` and
`PlayerRef::abilities`/`set_velocity`, checked against `8a268c6` only.

## 1. Packaging

| File | Change |
|---|---|
| `content/mekanism/horizon-mod.toml` | `namespaces = ["mekanismgenerators", "mekanismadditions"]`, description |
| `content/mekanismadditions/horizon-mod.toml` | **deleted**: the namespace has no manifest of its own. Content files stay where they are |
| `scripts/package_layout.py` | `PACKAGE_NAMESPACES` gains `mekanismadditions`; `CONTENT_MODS = ['mekanismtools']` |
| `scripts/assemble_mekanism.py` | docstring (the code already merges every namespace of `PACKAGE_NAMESPACES`) |
| `scripts/validate_content.py` | Additions checked as a package namespace (no manifest; the loop over `PACKAGE_NAMESPACES[1:]` asserts that) |
| `scripts/gen_additions.py` | no longer writes a manifest (it deletes a stale one); adds balloons (section 2) |
| `scripts/gen_native_ids.py` (run) | `content_ids.rs` now lists the 271 Additions blocks and 290 items. `Hooks::register` keeps only blocks `kind()` knows, and every item gets the inert `MekItem` part |
| `scripts/Build-Content.ps1` | builds only `mekanismtools`; also deletes an old `mekanismadditions.hmod` from `horizon-mods/` |
| `.github/workflows/ci.yml` | new step `python scripts/assemble_mekanism.py`: fails on two different files at one path |
| `AGENTS-WINDOWS.md`, `docs/INSTALL.md`, `docs/ADDITIONS.md`, `CHANGELOG.md` header, `docs/KNOWN_ISSUES.md`, `walkie.rs`, `obsidian_tnt.rs` | "content-only mod" text updated |

`python scripts/assemble_mekanism.py` output (`target/package/mekanism`) has `assets/mekanismadditions`,
`data/mekanismadditions` (271 block declarations, 19 item declarations, recipes, loot), and the Additions'
`minecraft`/`c` tags merged into the package's tags. `parity.py` maps by namespace folder
(`content/mekanismadditions`), unchanged, and still finds every Additions entry.

### Migration for players

The ids stay the same (`mekanismadditions:<color>_plastic`, `obsidian_tnt`, `walkie_talkie`, ...). Placed blocks and items in
existing worlds keep working once the new `mekanism` package is installed. You must remove the old content mod
`mekanismadditions.hmod` from `<game folder>\horizon-mods\` (`Build-Content.ps1` does it) and its
`mod.mekanismadditions:true` line. With both installed Horizon refuses:
"mods mekanism and mekanismadditions both use the namespace mekanismadditions; turn one of them off". Back up the
world first. Written in `docs/INSTALL.md`.

## 2. Balloons

Upstream sources (commit of `upstream/mek-ae01d09`):
- `additions/.../entity/EntityBalloon.java`
- `item/ItemBalloon.java`
- `registries/AdditionsEntityTypes.java` (`BALLOON`)
- `registries/AdditionsItems.java` (`BALLOONS`, one per `EnumColor`)
- `client/render/entity/BalloonRenderer.java`
- `client/model/AdditionsModelCache.java`

### Content (`gen_additions.py`)

- 18 items `mekanismadditions:<color>_balloon` (aqua, black, blue, brown, cyan, dark_red, gray, green, light_blue,
  light_gray, lime, magenta, orange, pink, purple, red, white, yellow). Each uses template `minecraft:iron_ingot` and
  stacks to 64.
- Item definitions are copied verbatim: a constant tint per colour, and `balloon_gui` / `balloon_fixed` / `balloon_latched`
  by display context.
- Models `item/balloon_{fixed,free,gui,latched}.json`, textures `entity/balloon.png` and `entity/balloon_string.png`.
- Sound `sounds.json` (`entity.balloon.pop`) and `sounds/pop.ogg`.
- 50 recipes now import, because their items are registered:
  - 16 dye recipes: leather + string + dye, gives 2.
  - 16 recolour recipes: NeoForge `difference` ingredient, as for plastic.
  - 18 Painting Machine recipes.
- Tags: `mekanismadditions:balloons`, and the balloons added to the `c:dyed/*` and `c:dyeable/simple/redyeable` item
  tags. `damage_type/balloon_invulnerable` is written by hand in `gen_additions.py`: `#neoforge:is_magic` optional
  (`required: false`, no NeoForge tags here) plus its vanilla members `magic` and `indirect_magic`. `balloon.rs` does not
  read it; it checks the same members.
- The entity type `data/mekanismadditions/horizon/entity_type/balloon.json`: template `minecraft:parrot`,
  `shadow_radius` 0 (upstream's renderer has none), `minecraft:max_health` 1.
- The balloon textures join the block atlas: `import_upstream.py` adds `mekanismadditions:entity/balloon` and
  `balloon_string` as `single` sources to `content/mekanism/assets/minecraft/atlases/blocks.json` (upstream:
  `mekanismadditions`' own `assets/minecraft/atlases/blocks.json`; the package may hold only one file at that path).
  Without them the balloon item and entity models had no texture.

### Native code

Native code: `balloon.rs` (host glue) and `balloon_logic.rs` (Horizon-free; tests in `logic/energy`), wired in
`lib.rs` next to the Robit's hooks.

**Why a parrot.** At `8a268c6` native general entity rows (`declare_general_entity`) are never tracked to clients: not
drawn, not pickable, so `attack_entity`/`entity_interact` never fire for them. The Robit hit the same wall and is a
content living type on the cat template; the balloon does the same on the parrot (small, flies, never hostile; the other
templates are snowball, cat, villager, wandering_trader, wolf, zombie). The parrot's behaviour is switched off per entity
by the summon data: `NoAI` (no goals: no wandering, flying, sitting, following, perching), `NoGravity` (the tick moves
it), `Silent` (no parrot sounds or mob imitations), `PersistenceRequired`. `entity_interact` refuses every click on a
balloon (`Fail`): no taming with seeds, no lead, no name tag, no feeding cookies.

| Upstream | Value / rule | Here |
|---|---|---|
| `BALLOON` builder | `MobCategory.MISC`, `sized(0.4F, 0.45F)` | content type on `minecraft:parrot` (box 0.5 x 0.9), `max_health` 1, no shadow |
| `OFFSET` | box raised by 0.275 | `bounding_box` (used for collision checks and the pop centre) |
| `DEFAULT_COLOR` | `DARK_BLUE` (prefix `blue`, `0xFF366BD0`) | `DEFAULT_COLOR` |
| colours | item definitions' constant tints | `COLORS` |
| `ItemBalloon.use` | free balloon at player + `(right ? -0.4 : 0.4, 0, 0.3)` turned by `-yBodyRot`, then `+ (0, 1.75, 0)` (`-1.25 + 3`); consume 1 (not in creative); `SUCCESS_SERVER` | `right_click_item`; summoned next server tick (`SPAWNS`, as the Robit: nothing is summoned while the player's state is swapped in); a failed summon drops the item back |
| `ItemBalloon.useOn` (sneaking) | fail if a balloon is in `pos..pos+(1,3,1)`; replaceable clicked block uses the one below; block must support its top centre; two replaceable blocks above are removed; balloon at `pos + (0.5, 1.8, 0.5)` latched to `pos` | `use_item_on_block`, phase `ItemAfterBlock`; support = a collision box at the top centre; the two blocks are cleared only after the deferred `summon` succeeds (a failed one leaves them and drops the item back); they are not checked again in that tick |
| `interactLivingEntity` (sneaking) | any living entity, players too; no second balloon on one entity (search box `±0.2`, `-0.5 .. height + 4`); balloon at entity + `(0, height + 1.7, 0)` | `entity_interact` |
| `tick`, out of build height | pop | yes |
| `tick`, latched block turned air | unlatched | yes |
| `tick`, latched entity dead or gone | unlatched | yes (`entity_by_uuid`) |
| `tick`, latched to a block | motion 0 | yes |
| `tick`, latched to an entity | balloon at entity + `height + 0.8`; entity's vertical motion: `max(0.04, y * 1.015)` below the target, `min(-0.04, y * 1.015)` 0.1 above it, else 0, not for a flying player. The target is the first block with a collision top under the entity + 1, clamped when the balloon collides upward | `follow`, `lift`; a player's motion through `PlayerRef::set_velocity` (sent to their client), skipped while `abilities.flying` |
| `tick`, free | `y = min(y * 1.02, 0.2)`, move; then `x, z *= 0.98` (`* 0.7` on ground), `y` back to 0.04: rises about 0.0408 blocks a tick | `free_motion`, moved by `teleport_to` |
| `skipAttackInteraction` | a player's hit pops it, no damage | `attack_entity` (kind = balloon): attack cancelled, pop at the next server tick (the hook runs with the attacker's state swapped in, as `as_guest_at` does; the Robit defers its work the same way) |
| `hurtServer` | any damage pops it, except `balloon_invulnerable` (fall, stalagmite, magic, indirect magic, drown, fly into wall) | `living_incoming_damage`: damage cancelled, pop queued for the server tick (the hook has no host); `/kill` (`generic_kill`) goes through |
| `pop` | sound `entity.balloon.pop` (1, 1), ten `DustParticleOptions(color, 1)` at the box centre `± 0.3`, `discard` | `pop`: sound played on the level (source `NEUTRAL`, so `Silent` does not mute it), no drop |
| save + spawn data | `color`, `latched`, `latched_entity` (UUID) | attachment `mekanismadditions:balloon`, same keys, `latched_entity` as a UUID int array; `sync: true`, so the client knows colour and latch |
| `BalloonRenderer` | `item/balloon_latched` (latched to anything) or `item/balloon_free`, `translate(-0.5, -1, -0.5)`, tint = colour | `Renderer` (`register_entity_renderers`): same models and shift, `draw.model(model, tint)`; models resolved in `model_baking_completed`, also listed in `standalone_models` |

The renderer has no host, so it records the ids it draws; `client_tick` reads their synced attachment and stores
(colour, latched) for the next frames.

### Gaps and differences

- **Hit box** is the parrot's 0.5 x 0.9 at the position, not 0.4 x 0.45 raised by 0.275. The model is drawn as upstream
  draws it from the position, so the box and the drawn balloon may not line up exactly. To check in game.
- **Parrot left-overs.** Checked in the source, not in game: the host `summon` loads its NBT as `/summon` does
  (`game/modding/native_entities.rs`), `mob_from_nbt` reads `NoAI`, `NoGravity` and `Silent` for every mob
  (`entity_nbt.rs`), the mob tick skips the AI step for `no_ai` (`mobs/ai.rs`) and gravity for `no_gravity`
  (`mobs/living.rs`); `teleport_to` is `/tp` within the level (`native_entity_moves.rs`). Not checked: whether a
  parrot's dancing to a jukebox or shoulder-riding still happens. The parrot's own model is replaced by the balloon
  renderer (as the Robit replaces the cat).
- **Death with `/kill`** goes through. A content type rolls its own table `mekanismadditions:entities/balloon`
  (`mobs/drops.rs` `death_loot_table`), which does not exist, so nothing drops.
- A free balloon's motion is kept in memory, not saved: after a reload it restarts at 0.04 up (where it settles anyway).
- A new balloon is drawn in the default colour for one frame or two, until the client tick has read its synced data.
- The latched balloon is drawn at the balloon entity's position; upstream adds the latched entity's interpolated offset
  (`latchedAdjustment`), so here it may lag a tick behind a fast mob. No string to the entity is drawn (upstream's
  model has the string in it, as here).
- **`/summon mekanismadditions:balloon`** should work, as for any content type (not checked); it gives a balloon in
  the default colour that rises free, with the parrot's AI on unless `{NoAI:1b,NoGravity:1b,Silent:1b}` is given.
- Movement is a teleport by the motion, without vanilla's `move` collision sliding: a block in the way stops the
  balloon. The target-elevation search only goes 64 blocks deep.
- Main hand = right arm (the main-arm option is not read).
- No dispenser behaviour (`ItemBalloon.DispenserBehavior`), no `pop_pop` advancement trigger, no `ENTITY_PLACE` /
  `ENTITY_DAMAGE` game events, coloured item name not set (`getName`).
- The pop dust uses a hash stream, not the entity random.

## 3. Baby mobs and spawn eggs: still blocked, no stand-in

Owning the namespace does not help. There is still no way to declare a type of a monster's class:
- Content `ENTITY_TEMPLATES` are snowball, cat, parrot, villager, wandering_trader, wolf and zombie.
- General types are `Misc` only, without AI.
- `declare_entity_attributes` / `declare_spawn_placement` apply only to content-defined types.

Declaring `baby_*` as `Misc` rows would write save records without AI, so it is not done.

Rejected stand-in (as in Wave 5): vanilla adults scaled to 0.5 in `finalize_spawn` (`set_attribute_base` of
`minecraft:scale` works per mob), or eggs that spawn them. That is not the upstream entity: other save id, no
`/summon mekanismadditions:baby_*`, changed vanilla spawns. **Porting manager's answer (2026-12-08): no stand-in;**
the babies stay unregistered.

The upstream values are kept, unregistered, in `native/mekanism_native/src/baby_logic.rs`, with tests:
- Types and adults; armour for bogged, parched, skeleton and stray.
- Dimensions: width x 0.817, height x 0.5 (creeper 0.6, enderman 0.625).
- Modifiers: speed -50 % base, health -50 % total, attack -75 % total.
- XP x 2.5; creeper blast x 0.5 unless charged; arrow damage x 0.25.
- Spawn entry from each adult entry: weight `ceil(w * 0.05)`, group `ceil(n * 0.5)` (`ScaledIntProvider`).
  Spawn cost x 1.

The baby textures, spawn egg items and entity-type tags stay unimported. `docs/HORIZON_REQUESTS.md` request 5 says
what to ask for.

## Checks

- `python scripts/validate_content.py`: OK.
- `python scripts/assemble_mekanism.py`: OK after the rebuild (one `assets/minecraft/atlases/blocks.json`, the balloon
  entity type in `target/package/mekanism`).
- `cargo check` (`target/check-native.sh`, against `8a268c6`): 0 errors, no warnings in the balloon files.
- `cargo test -q --manifest-path logic/energy/Cargo.toml`: 474 passed (incl. 5 `balloon_logic`, 1 `baby_logic`).
- `python scripts/parity.py --check`: 0 regressions; parity regenerated against `upstream/mek-ae01d09`.

## In-game checklist

Needs the new `mekanism` package. **Remove `mekanismadditions.hmod` first.**

1. Start with the old `mekanismadditions.hmod` still in `horizon-mods/` and enabled: expect the namespace clash
   message. Remove it: the world loads; plastic blocks, Glow Panels, Obsidian TNT and the Walkie-Talkie from before are
   still there.
2. `/give @s mekanismadditions:red_balloon 4`: the red balloon item (with texture, not purple-black) in the hand, on the
   ground and in the GUI. Craft one: leather, string and red dye give 2. Recolour: any balloon plus a dye.
3. Right click in the air: one balloon is used (not in creative). A red balloon appears beside the hand and rises
   slowly (about 0.8 blocks a second), with no parrot model, sound, flapping or wandering. Note the hit box (F3+B)
   against the drawn balloon.
4. Punch it: pop sound, red dust, it is gone, nothing drops. Shoot one with an arrow: it pops too. Let one rise to the
   build limit: it pops there.
5. Sneak + right click the top of a stone block with air above: one balloon is used, the two blocks above stay air,
   the balloon hangs still above the block (latched model). Again on the same block: refused. Break the stone block:
   the balloon rises free.
6. Sneak + right click a cow (or a zombie) with a balloon: a balloon appears above it; the mob starts to float and
   hovers about one block above the ground beneath it, following its walking. Sneak + right click again: no second
   balloon. Hit the balloon: it pops and the mob falls.
7. Sneak + right click another player (or ask one to do it to you): the player floats as the mob did; in creative
   flight the balloon follows without lifting.
8. Right click a balloon with seeds, a lead or a name tag: nothing happens.
9. Save and reload with a block balloon and a mob balloon: both keep their colour and latch.
10. Not built (expect nothing): baby mobs, spawn eggs.
