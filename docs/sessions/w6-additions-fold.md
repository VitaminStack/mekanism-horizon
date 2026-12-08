# Session w6-additions-fold: Mekanism Additions in the native package, balloons; baby mobs still blocked

Wave 6, 08.12.2026. User decision of 08.12.2026: fold `mekanismadditions` into the native package `mekanism`,
the same way `mekanismgenerators` was folded in (`docs/sessions/w3-pin-move.md` section 1). It is needed because an entity
type's id must be in a namespace the declaring package owns (`horizon-mod-vocab/src/parts/owned_namespaces.rs`),
and no two mods may own one namespace (`horizon-mod-package/src/content.rs` `clash`).

State: **built, compiles (`cargo check` against `upstream/horizon` `8a268c6`, 0 errors), not tested in game.**
The API names used (`declare_general_entity`, `general_entity_tick`, `entity_part`, `AttachmentType`,
`entity_is_valid`, `send_particles`, `entities_in`, `particle_key`, `summon`) were also found by name in the pin's
prebuilt `%APPDATA%\horizon-launcher\native\prebuilt\11cd4438...-x86_64-pc-windows-gnu\api\deps\*.rmeta`. Their
signatures were only checked against `8a268c6`.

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
  tags. Upstream's `damage_type/balloon_invulnerable` tag is left out because nothing could read it.

### Native code

Native code: `balloon.rs` (host glue) and `balloon_logic.rs` (Horizon-free; tests in `logic/energy`).

| Upstream | Value / rule | Here |
|---|---|---|
| `BALLOON` builder | `MobCategory.MISC`, `sized(0.4F, 0.45F)` | `declare_general_entity("mekanismadditions:balloon", Misc, 0.4, 0.45, Save, summonable, 5, 3, ...)` (tracking 5 / interval 3 are vanilla's builder defaults) |
| `OFFSET` | box raised by 0.275 | `bounding_box` |
| `DEFAULT_COLOR` | `DARK_BLUE` (prefix `blue`, `0xFF366BD0`) | `DEFAULT_COLOR` |
| colours | item definitions' constant tints | `COLORS` |
| `ItemBalloon.use` | free balloon at player + `(right ? -0.4 : 0.4, 0, 0.3)` turned by `-yBodyRot`, then `+ (0, 1.75, 0)` (`-1.25 + 3`); consume 1 (not in creative); `SUCCESS_SERVER` | `right_click_item` |
| `ItemBalloon.useOn` (sneaking) | fail if a balloon is in `pos..pos+(1,3,1)`; replaceable clicked block uses the one below; block must support its top centre; two replaceable blocks above are removed; balloon at `pos + (0.5, 1.8, 0.5)` latched to `pos` | `use_item_on_block`, phase `ItemAfterBlock`; support = a collision box at the top centre |
| `interactLivingEntity` (sneaking) | no second balloon on one entity (search box `±0.2`, `-0.5 .. height + 4`); balloon at entity + `(0, height + 1.7, 0)` | `entity_interact` |
| `tick`, out of build height | pop | yes |
| `tick`, latched block turned air | unlatched | yes |
| `tick`, latched entity dead or gone | unlatched | yes |
| `tick`, latched to a block | motion 0 | yes |
| `tick`, latched to an entity | balloon at entity + `height + 0.8`; entity's vertical motion: `max(0.04, y * 1.015)` below the target, `min(-0.04, y * 1.015)` 0.1 above it, else 0. The target is the first block with a collision top under the entity + 1, clamped when the balloon collides upward | `follow`, `lift` |
| `tick`, free | `y = min(y * 1.02, 0.2)`, move; then `x, z *= 0.98` (`* 0.7` on ground), `y` back to 0.04: rises about 0.0408 blocks a tick | `free_motion` |
| `pop` | sound `entity.balloon.pop` (1, 1), ten `DustParticleOptions(color, 1)` at the box centre `± 0.3`, `discard` | `pop`: sound source `NEUTRAL` |
| save | `color`, `latched`, `latched_entity` | attachment `mekanismadditions:balloon` with the same keys, plus `motion` |

### Gaps and differences

- **Invisible and unhittable.** At `8a268c6`/`11cd4438` general entity rows are never tracked to clients. Nothing
  draws them; `register_entity_renderers` draws only content thrown and living types. No client can pick them, so
  `attack_entity` / `entity_interact` never fire for them, and projectiles do not hurt them. No entity renderer is
  registered. Upstream draws `item/balloon_latched` / `item/balloon_free` tinted, plus the string.
  - Stand-in: hitting a mob pops the balloons latched to it (`attack_entity`), and the blow still lands.
  - Balloons do not latch to players: a player could never get rid of one. Upstream latches to players, and creative
    flight then keeps the height.
  - A free balloon is gone at the build limit. A block balloon stays until its block is broken; then it rises and
    pops at the limit, as upstream does.
- **`/summon mekanismadditions:balloon` does not work.** Typed `/summon` and selectors do not know general types yet
  (Horizon `general.rs` `selector_target`). The native `summon` host call does work.
- Unverified:
  - `summon` needs a `UUID` int array in the NBT for a general row (inferred from `record_from_compound`). One is
    generated.
  - Whether the attachment written right after `summon` holds inside a transaction. As a fallback the data waits in
    `PENDING` by UUID and is written on the first tick; a restart in between loses it, and the balloon then becomes
    a free blue one.
- `latched_entity` is saved as the network id, not upstream's UUID reference. After a reload the id may not match, and the
  balloon then floats free.
- Movement is a teleport by the motion, without vanilla's `move` collision sliding: a block in the way stops the
  balloon. The target-elevation search only goes 64 blocks deep.
- Main hand = right arm (the main-arm option is not read).
- No dispenser behaviour (`ItemBalloon.DispenserBehavior`), no `pop_pop` advancement trigger, no `ENTITY_PLACE` /
  `ENTITY_DAMAGE` game events, coloured item name not set (`getName`).
- The pop dust uses a hash stream, not the entity random.

## 3. Baby mobs and spawn eggs: still blocked

Owning the namespace does not help. There is still no way to declare a type of a monster's class:
- Content `ENTITY_TEMPLATES` are snowball, cat, parrot, villager, wandering_trader, wolf and zombie.
- General types are `Misc` only, without AI.
- `declare_entity_attributes` / `declare_spawn_placement` apply only to content-defined types.

Declaring `baby_*` as `Misc` rows would write save records without AI, so it is not done.

Rejected stand-in (as in Wave 5): vanilla adults scaled to 0.5 in `finalize_spawn` (`set_attribute_base` of
`minecraft:scale` works per mob), or eggs that spawn them. That is not the upstream entity: other save id, no
`/summon mekanismadditions:baby_*`, changed vanilla spawns. **Question for the manager:** should such a stand-in be built
anyway?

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
- `python scripts/assemble_mekanism.py`: OK, Additions content in `target/package/mekanism`.
- `cargo check` (`target/check-native.sh`, against `8a268c6`): 0 errors, no warnings in the new files.
- `cargo test -q --manifest-path logic/energy/Cargo.toml`: 435 passed (incl. 5 `balloon_logic`, 1 `baby_logic`).
- `python scripts/parity.py --check`: 0 regressions; parity regenerated against `upstream/mek-ae01d09`.

## In-game checklist

Needs the new `mekanism` package. **Remove `mekanismadditions.hmod` first.**

1. Start with the old `mekanismadditions.hmod` still in `horizon-mods/` and enabled: expect the namespace clash
   message. Remove it: the world loads; plastic blocks, Glow Panels, Obsidian TNT and the Walkie-Talkie from before are
   still there.
2. `/give @s mekanismadditions:red_balloon 4`: the red balloon item in the hand, on the ground and in the GUI.
   Craft one: leather, string and red dye give 2. Recolour: any balloon plus a dye.
3. Right click in the air: one balloon is used (not in creative). The balloon is **not visible**. Nothing else is
   expected. After about 30 s, at a low height, or later, it pops at the build limit; you will not hear it there.
4. Sneak + right click the top of a stone block with air above: one balloon is used and the two blocks above stay air.
   Again on the same block: refused (fail). Break the stone block: after a while the balloon pops at the build limit.
5. Sneak + right click a cow (or a zombie) with a balloon: the mob starts to float and hovers about one block above
   the ground beneath it, following its walking. Sneak + right click again: no second balloon.
6. Hit that mob: pop sound and red dust about 1.7 blocks above its head; the mob falls. The mob takes the hit as
   usual.
7. Sneak + right click another player: nothing happens (balloons do not latch to players).
8. Save and reload with a latched mob: the balloon may float free (latch by network id). Note what happens.
9. Not built (expect nothing): `/summon mekanismadditions:balloon`, baby mobs, spawn eggs.
