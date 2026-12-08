# Session w3-pin-move: Horizon pin `fdc87ae` -> `8a268c6`, native code on the new mod API

TODO M00, last item. API migration only: no new features. Game ids, NBT keys and the save format are
unchanged. State: **ported, compiles at `8a268c6` (`cargo check`), not tested in game**. It needs a
Nightly of `8a268c6` in the launcher.

## 1. Package layout (why one native package)

At `8a268c6` a block entity's save id is the id of a **declared block entity type**, and a type may only
be declared in a namespace the declaring mod owns (`horizon-mod-vocab/src/parts/owned_namespaces.rs`). Two
mods may not own one namespace (`horizon-mod-package/src/content.rs`, `clash`). Saved worlds hold
`mekanism:<block>` and `mekanismgenerators:<block>` block entities, so the native code must live in a package
that owns both namespaces. A separate native mod (`mekanism_native:*`) would lose every machine's contents in
existing worlds.

Decision (user, option A):

- **One native + content package `mekanism`.** Its manifest is `content/mekanism/horizon-mod.toml`, with
  `namespaces = ["mekanismgenerators"]` and `[native] game/horizon/mixins`. This manifest is the only pin.
- **`mekanismgenerators` joins the package** as a namespace. It no longer has a manifest of its own.
  - The alternative, a second native package for the generators, would need its own crate to declare
    the `mekanismgenerators:*` types. That means splitting or duplicating the shared code (energy,
    tanks, recipes, multiblocks).
  - With `namespaces`, one crate keeps all ids, and the sources stay per namespace (`content/<ns>`), so the
    generator scripts are unchanged.
- **`mekanismtools` and `mekanismadditions` stay content mods.** They do not clash.
- **Sources stay split; a script assembles them.**
  - `scripts/package_layout.py` holds every path (`NATIVE`, `PACKAGE_OUT`, `CONTENT_MODS`, ...).
  - `scripts/assemble_mekanism.py` merges `content/mekanism`, the `assets/` and `data/` of
    `content/mekanismgenerators`, and `native/mekanism_native/{Cargo.toml,src}` into `target/package/mekanism`.
    Tag files are merged by `values`; any other duplicate must be byte-equal.
- **The crate moved** from `native/mekanism_native/api/src` to `native/mekanism_native/src`.
  - It depends on `horizon-mod-api = { path = ".horizon/sdk/api/crates/horizon-mod-api" }`, the only
    form the launcher accepts.
  - `horizon-mixin.toml` and `api/Cargo.lock` are gone (the old format, which the 8a268c6 launcher skips).
  - `logic/energy` includes the Horizon-free modules from the new path.
- **Build:**
  - `scripts/Build-Native.ps1` assembles, then runs
    `horizon-launcher native-build target/package/mekanism --instance horizon --trust-native-code`.
    The launcher installs the package into `horizon-native-mods/`.
  - `scripts/Build-Content.ps1` builds only the content-only mods. It removes the old `mekanism.hmod`
    and `mekanismgenerators.hmod` from `horizon-mods/`, which would clash.
  - `--server-output DIR --version TAG` exists at 8a268c6 (`launcher/src/cli.rs`) and takes the same
    assembled folder.
- **Block list for registration:**
  - `scripts/gen_native_ids.py` writes `src/content_ids.rs`: every block and item of the package.
    `Hooks::register` declares from it before any world is open.
  - `validate_content.py` fails when that file is stale.

### Local type check (no launcher)

The launcher stages the SDK at `.horizon/sdk/api`. To check locally, use a Horizon checkout of `8a268c6`
in `upstream/horizon` (not committed):

- Make a junction `native/mekanism_native/.horizon/sdk/api` -> `upstream/horizon`.
- Copy `upstream/horizon/Cargo.lock` to `native/mekanism_native/Cargo.lock` (ignored).
- Run `cargo check` with the launcher's Rust: `%APPDATA%\horizon-launcher\rust\1.99.1-x86_64-pc-windows-gnu\bin`.
  Use `CARGO_TARGET_DIR=target/native-check`.

## 2. API mapping (old -> new)

| Old (fdc87ae, `horizon_client::mod_api`) | New (8a268c6, `mod_api` = `horizon-mod-api`) | Where |
|---|---|---|
| `pub fn hooks()` + `impl Hooks` | `#[mod_api::horizon_mod] impl Hooks for MekanismMod`. State is in `static NATIVE`, because parts are separate objects. | lib.rs |
| `block_entity` returns `(id, nbt)` | `r.block_entity_type(block).blocks(&[block])`, **one type per block, type id = block id** (keeps saved ids valid), plus `r.block_entity_part(MekBlock { kind, block })` | lib.rs `register` |
| `block_entity_container` / `_energy` / `_fluids` | `r.block_container` / `r.block_energy` / `r.block_fluids`: static declarations, same structs | lib.rs `container`, `energy_buffer`, `fluid_tanks` |
| `block_entity_accepts_fluid` | `FLUIDS` provider registered `before_game` that filters the default tank handler | `fluid_filter.rs`, lib.rs `accepts_fluid` |
| `block_entity_tick(&mut ModBlockEntity)` | `BlockEntityPart::block_entity_tick` (`ModBlockEntityView`). The glue keeps the old shape: lib.rs copies into `compat::ModBlockEntity`, writes back only on change, otherwise replies `Unchanged`. | lib.rs `with_entity` |
| `screen`, `screen_draw(HudBatch)`, `screen_click`, `screen_tooltip`, `menu_button` | `BlockEntityPart` methods. `HudBatch` -> `&mut dyn DrawContext` (`compat::ScreenDrawEvent.batch`). `menu_button` gets `context.{pos,id,player}` and `carried`. | lib.rs `MekBlock` |
| `block_entity_submit(BlockEntityDraw)` | `BlockEntityPart::block_entity_submit(&mut dyn BlockEntityDrawContext)`: `draw.model(ModelRef, argb)`, `draw.item`, `draw.text`, `draw.fluid_box` | generators.rs, tanks.rs, bins.rs |
| `block_entity_update_tag`, `block_entity_render_bounding_box` | same, as `BlockEntityPart` methods | lib.rs |
| `container_accepts(host, face)` -> Flow | `BlockEntityPart::can_place_item` -> `Option<bool>`: no host and no face, input slots only | lib.rs, bins.rs, special.rs, oredicts.rs, qios.rs |
| `state_for_placement` (keyed by item) | `BlockPart::state_for_placement` (keyed by block), `BlockStateId` -> `BlockState` | lib.rs |
| `block_signal` | `BlockPart::block_signal` | lib.rs |
| `tooltip`, `use_item`, `inventory_tick`, `item_bar`, `use_duration`, `use_animation`, `on_use_tick`, `place_block` (global) | `ItemPart` `MekItem` attached to every item of the package; `place_block` -> `on_block_placed_by` | lib.rs |
| `item_energy_buffer` | `r.item_capability(&ITEM_ENERGY, ..)` with `compat::CustomDataEnergy` over `custom_data.horizon_energy` (no game code reads that key any more) | lib.rs, compat.rs |
| `menu_slot_rules` (global) | `MenuPart` `MachineMenu` per machine menu, `container == Main` only | lib.rs |
| `right_click_block` (server) | `Hooks::right_click_block(HostSide)`: server side only. Cancel sets `cancellation_result = Fail` (old cancel: no use, no swing). | lib.rs |
| `destroy_block` | `Hooks::break_block` | lib.rs |
| `player_tick` (acting player) | `Hooks::player_tick_post(HostSide)`: server side, `PlayerRef` passed on | lib.rs, teleporters/worn/radiations |
| `living_incoming_damage_v2(host)` | `Hooks::living_incoming_damage(&mut dyn LevelRandomHost)`. The Disassembler's energy drain is queued and applied at the next `server_tick`. | items.rs |
| `can_eat` (sets a bool) | returns `Option<bool>` | items.rs |
| `living_fall`, `living_breathe`, `standalone_models` | get a context parameter more | lib.rs |
| `register_commands(NativeCommand)`, `perform_command` | `Command { usage, level, denied }`, `registered_player_command(PlayerRef, raw)` | securities.rs |
| `net_from_client`/`net_from_server`, `net_send_*` | payload channels declared in `worn::register` | worn.rs |
| `KeyCode` + `is_key_down` | `ClientHost::is_key_down("key.keyboard.space")` | worn.rs |
| `Host` (one trait) | `Host` / `ServerHost` / `ClientHost` and handles. Old call shapes are in `compat.rs` (`HostExt`, `ServerExt`, `ClientExt`). | compat.rs |
| `ItemStack { item, count, extra }` | private fields: `item() -> ItemKey`, `count()`, `components()`; `compat::item_id`, `stack_of`, `custom_data` | all glue |
| `ModFluidTanks { .. }` literal | `#[non_exhaustive]`: `compat::fluid_tanks(..)` | glue |
| `NativeScreen` | `mod_api::Screen` (`..Default::default()`) | glue |
| `Text::translate_with_fallback` | `compat::translate_with_fallback` | lib.rs |

The detailed tables (every host method and hook, with source lines) were written during the port. They
are not committed; this section is their summary.

## 3. Behaviour risks (check in game)

Forced by the new API. Per-file differences are marked `// pin-move:` in the glue files (section 5); the
shared ones below live in `compat.rs` and `lib.rs` and are listed here only.

- **Block entity writes** (`compat::ServerExt::change_mod_block_entity`).
  - A changed `nbt` goes through `replace_data`, which reloads the entity and **always syncs to
    clients**. The old call did not sync.
  - Menu data slots are restored afterwards with `set_data_slots`.
  - Item-only changes use `set_item_slot` in a transaction, then `set_changed`.
- **Sync and cost of block entity writes.** Every changed `nbt` (an energy push, a progress step) now
  reloads the entity and sends it to clients through `replace_data`. Watch for client lag and for screens
  that flicker near busy machines.
- **Fluid inserts.** `fluid_insert` now returns what went in. compat turns it back into the remainder.
- **Nested `FLUIDS` lookup.** `fluid_filter` asks the game's own `FLUIDS` provider again from inside its
  own provider, guarded by a thread-local flag. If Horizon caches or reorders providers, filtering may be
  skipped (a tank would take any fluid) or the lookup may return nothing (pipes stop).
- **Tank capacity seen by pipes and items.** `compat::fluid_tanks` asks capacity per resource; an empty
  tank is probed with water. A tank that is not an input reports 0 (the old call may have reported its
  size). Readers: `transmitters` push plan (a neighbour with only output tanks may now get no offer, where
  an offer would have been refused anyway; arm connection only checks that tanks exist), `items` (Gauge
  Dropper: room 0 instead of a refused insert, same result), `tanks` (first tank only).
- **Registration refusals stop the load.** Horizon collects every refused registration and
  `install_parts` fails with the list. Checked statically: one menu part per menu id (deduplicated in
  `register`), 85 unique, valid fluid/chemical ids all in `mekanism:`, and the `before_game` `FLUIDS`
  provider sits in a separate table from `block_fluids`. A refusal not found here shows at startup.
- **Unverified `acting_player`.** `on_equip`, `use_item_finish`, `on_use_tick` and the teleporter
  `panel_button` still find the player through `acting_player()`. If Horizon does not set it in those
  hooks, they do nothing.
- **Unverified `source.causing`.** The Atomic Disassembler's energy drain is keyed by
  `LivingIncomingDamageEvent.source.causing`, assumed to be the attacker's entity id.
- **Player and id sources changed (not marked in code).** `securities::button` takes the clicking player
  from the event and `radiations::player_tick` the ticked player, where both used `acting_player()`.
  `oredicts::button` reads item ids through `item_id_hostless`. Section 5.
- **Item energy.** The capability is ours (`CustomDataEnergy`). Charging by other mods or game paths goes
  through it. The old game handler was the same logic; untested.
- **Right click.** It runs on the server only (as before). The client may now predict the block's own
  use where the server cancels (a bin, a bucket on a tank); the server's answer wins.
- **`can_place_item`** has no host and no face:
  - the Oredictionificator checks hopper input against the generated tag table, not live tags;
  - items are identified by `mod_api::__private::item_key_id`, a hidden export (TODO(pin-move)).
- **Item hooks.** They fire only for the package's own items now. The old hooks were global, but the logic
  only acted on Mekanism items.
- **Disassembler bonus damage.** Applied as before; its energy drain lands up to one tick later.
- Further per-file differences: section 5.

## 4. Follow-ups now unblocked (`TODO(pin-move)`)

Not done here (API migration only). Where a workaround exists in the code it is marked
`// TODO(pin-move):` (bins, compat, items, recipe, teleporters). The first four items have no workaround
in the code yet; they are features the old API lacked.

- Sided I/O and auto-eject per block entity (capabilities per `BlockSide`), replacing the per-type energy
  faces.
- Vanilla recipes for the Formulaic Assemblicator; Configurator modes.
- Mekanism fluid buckets and fluid blocks (mod fluids).
- Block entity removal hook (`pre_remove_side_effects`) for radiation on explosions and pistons.
- A host-free `ItemKey` -> id, or a host in `can_place_item`.
- `can_fill`/`can_drain` per tank face, and an XP progress setter (compat notes).

## 5. Porting notes per file

Groups as ported (glue files; `pin-move:` and `TODO(pin-move)` are marked in the code).

### A (process, factories, recipe, oredicts)
- pin-move: oredicts::accepts (hopper input) checks the generated oredict_tags table via item_id_hostless; datapack-added tag members refused at the hopper (tick still converts them). None id -> refused.
- oredicts::button (no host) reads input id via item_id_hostless.
- TODO(pin-move): recipe.rs Table::refresh keys cache on slice address/len; recipes_of_type now returns Arc<[Recipe]>, Arc::ptr_eq would be safer after /reload.
- process charge_from_slot edits custom data via compat (no items::edit_data).
- Ingredient::test now needs a host (factories::matches takes &dyn Host).
### C (multiblocks, boilers, dynamic_tanks, evaporations, inductions, pumps, radiations)
- radiations::player_tick snapshots the given PlayerRef (old: acting_player, early return if none).
- pumps: level.game_rule -> Result<Option<..>>; Err falls back to default as None did.
- Text::colored gone: private helper colored(s, rgb) via TextStyle color "#RRGGBB" (radiations.rs).
- private snapshot(host, PlayerRef) in radiations.rs; compat::snapshot_player could be made public.
### F (fluid_filter)
- Wraps the game's own FLUIDS handler (nested lookup with thread-local reentrancy guard); is_valid = game AND accepts; insert 0 if refused.
- insert_any overridden: same-fluid tanks first, then others (old native_fluid_insert order; new default fills by index).
- capacity not filtered (display may show room in a refusing tank).
- If another mod adds a before_game FLUIDS provider for these blocks, that one gets wrapped instead.
- CHEMICALS: not registered fluids -> FluidIdentity::Unresolved only after chunk-load interning; compat fluid_* use fluid_key -> chemicals cannot move through FLUIDS.
### B (generators, tanks, bins, storages, transmitters, transporters)
- pin-move: generators draw_model resolves the model via render_assets() per draw (keep() limits it to once per change); tint 0xFFFFFFFF.
- pin-move: bins close: if an id has no item key the window stays empty and the count stays in NBT.
- TODO(pin-move): bins plain_stack uses hidden mod_api::__private::item_key(id) inside change_mod_block_entity closures.
- bins::accepts: item_id_hostless + bin::storable(damage, components) as before.
### E (items, worn)
- pin-move: gear.damage: bonus via container.set_new_damage; Disassembler drain queued per attacker (source.causing) and applied via server_tick -> next inventory_tick (up to a tick later).
- pin-move: gear.can_eat: no player in the hook, "hungry" from vanilla_can_eat (full creative player starts drinking, gets nothing).
- pin-move: flamethrower flame particle is client-only now: client arm draws it for the local player (old: only the world-running game drew it).
- TODO(pin-move): edit_held via ItemPlace::PlayerHand.edit may work inside use hooks (queue via inventory_tick unneeded).
- payloads mekanism:jet_thrust (to server), mekanism:jet_state (to client), version "1".
- inventory_tick only for attached items: swapping a jetpack for a vanilla chestplate no longer sends state 255; client state expires after 3 s.
- player slot writes via ItemPlace::PlayerSlot.edit (no re-equip sound); flamethrower uses entities_near.
- Unverified: acting_player during on_equip/use_finish/on_use_tick; source.causing = attacker entity id.
### D (special, qios, miners, securities, seismics, teleporters, entangloporter)
- pin-move: teleporters player_tick skips players with health <= 0 (player_tick_post also fires on the death screen).
- pin-move: teleporters inventory_tick only for package items: a queued Portable Teleporter edit waits while another mod's item is held.
- pin-move: entangloporter stack_of(count 0) -> None (callers treated it as nothing).
- TODO(pin-move): teleporters PENDING edit queue unneeded (ItemPlace::PlayerHand / PlayerRef::set_inventory_slot).
- panel_button and edit_held still use acting_player() (menu_button runs as guest: likely set; unverified).
- teleporters with/save take &dyn ServerHost (world_dir server-only).
- securities::button: the clicking player comes from MenuButtonEvent.player (old: acting_player).

### Shared (lib.rs, compat.rs)
- **Fluids and chemicals.** `Hooks::register` declares every Mekanism fluid and chemical id
  (`chemicals::id_at`) as a tank-only fluid (`r.declare_fluid`). The old game took any id string; 8a268c6
  resolves only declared fluids, so undeclared chemicals would read as empty through `FLUIDS` and could not
  move.
- **`compat::fluid_tanks` capacity.** An empty tank reports its capacity by asking with water: the new
  handler answers capacity per resource, and a mod block's tank capacity does not depend on the fluid.
  Tanks that are not in `inputs` now report capacity 0 (the game's rule).

## 6. In-game smoke checklist (Nightly `nightly-2026-12-06-11cd443`, pin `11cd4438`; bundled in `docs/INGAME_CHECKLIST_WAVE3-5.md` §0)

1. Build with `scripts/Build-Native.ps1 -TrustNativeCode`. Enable `mod.mekanism:true`. Check that `horizon-mods/` holds no `mekanism.hmod` or `mekanismgenerators.hmod`, and that the launcher log shows the package loaded without namespace clash.
2. **Old world from 0.2.0** (back it up first):
   - Energy cubes keep energy and side config.
   - Machines keep items, progress and energy.
   - Fluid and chemical tanks keep their contents.
   - Generators (namespace `mekanismgenerators`) keep fuel and energy.
3. Energy cube: the side buttons cycle, ports show, it ejects into a neighbouring cube. Breaking it drops an item with energy (tooltip). Placing that item restores the energy.
4. Machines: Enrichment Chamber runs, plays its loop sound, and takes energy from a cube. Energy and upgrade slots refuse wrong items, also by shift-click.
5. Tanks: a bucket fills and empties a Fluid Tank. A chemical tank refuses water from a pipe. The fill level renders.
6. Generators: Heat Generator with lava. The Wind Generator renders its blades. The Advanced Solar top renders.
7. Bin: left and right click, the front item renders, and a hopper inserts only the stored item.
8. Energy Tablet charges in a machine's energy slot and shows its bar. Portable Teleporter works.
9. Teleporter between two frames, Quantum Entangloporter, QIO Drive Array and Dashboard.
10. Security Desk, `/mekanism_security list`, and a private block refusing another player.
11. Gear: Jetpack (space key), Free Runners (fall), Atomic Disassembler (damage and energy), Canteen (drink).
12. Radiation: waste barrel, Geiger Counter, dose after a death.
13. Multiplayer (LAN): a second player sees screens, tank levels and wind blades.
