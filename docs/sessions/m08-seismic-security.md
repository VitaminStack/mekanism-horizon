# M08 – Seismic Vibrator and Security Desk (session doc, Wave 2)

Branch `claude/m08-seismic-security-ad4be3`. Upstream reference: Mekanism 26.3 (`src/main/java/mekanism/...`).
Mekanism is MIT-licensed; the notice is kept.

**Important:** the native build was not possible in this session. Only the Horizon-free modules were compiled and
tested (`cargo test --manifest-path logic/energy/Cargo.toml`). All host modules are **not compile-verified**.
The `Hooks` signatures of `register_commands` / `perform_command` were taken from a generated `mod_api_generated.rs`
of an earlier local launcher build (same hooks as `native_hooks.rs` at rev `fdc87ae`).

Robit: not started (needs entity AI).

## Files

| File | Content |
|---|---|
| `native/.../api/src/seismic.rs` | Horizon-free: values, energy use, active-vibrator registry, chunk math, reader report (+ tests) |
| `native/.../api/src/seismics.rs` | Host: vibrator tick, buffer, screen; reader `use_item` |
| `native/.../api/src/security.rs` | Horizon-free: modes, access rule, owner records + save format, desk buttons (+ tests) |
| `native/.../api/src/securities.rs` | Host: owner stamp, access check, record file, desk screen/buttons, `/mekanism_security` |
| `native/.../api/src/special.rs` | Two new `Block` variants; two-high bounding block (place/break/main lookup) |
| `native/.../api/src/lib.rs` | Additive: modules, `secured()`, generic access check in `right_click_block`/`destroy_block`, owner stamp in `place_block`, reader in `use_item`, command hooks |
| `native/.../api/src/energy.rs` | Vibrator in `acceptor` (cubes and cables feed it) |
| `native/.../api/src/factories.rs` | Tier Installer keeps `mekanism_owner` / `mekanism_owner_name` |
| `native/.../api/src/storage.rs`, `storages.rs` | Personal storage check now goes through `securities::allowed` (`may_use` replaced by `security::may_access`) |
| `logic/energy/src/lib.rs` | `#[path]` for `seismic`, `security` |
| `scripts/gen_resources.py` | Blocks `seismic_vibrator`, `security_desk`, item `seismic_reader`, menus, vibrator item definition |
| `scripts/import_upstream.py` | `ITEM_SKIP` += vibrator (upstream item model is a `neoforge:composite`) |
| `content/mekanism/...` | Generated: blockstates, models, textures, lang, tags, loot, recipes, menus |

## Values and sources

| Value | Source |
|---|---|
| Vibrator usage 5 FE/t | `UsageConfig.seismicVibrator` |
| Vibrator storage 20 FE (4 × usage) | `AttributeEnergy.STORAGE_MULTIPLIER` (no `StorageConfig` entry) |
| Active only if the full 5 FE could be taken in the tick | `TileEntitySeismicVibrator.onUpdateServer` |
| Bounding block one above (`ABOVE_ONLY`), vibrator and desk | `MekanismBlockTypes` |
| Reader works if an active vibrator is in the player's chunk and dimension | `WorldUtils.isChunkVibrated` |
| Reader column: player's block down to world bottom, block counts ("Abundancy") | `GuiSeismicReader` |
| Security: owner always; public everyone; private nobody else; trusted only listed players | `SecurityUtils.canAccessObject` |
| No access: no use, no break | `BlockMekanism.getDestroyProgress` |
| New security frequency: public, nobody trusted; owner cannot trust themself, no duplicates | `SecurityFrequency` |
| Default per-block mode public; personal storage private | `TileComponentSecurity`, `TileEntityPersonalStorage` |
| Blocks with security: machines, factories, generators, pumps, energy cubes, fluid/chemical tanks, teleporter, entangloporter, special blocks, personal storage; bins without | `Machine.java:26`, `Generator.java:15`, `MekanismBlockTypes.createBin` (`.without(AttributeSecurity)`) |
| Transmitters, multiblock shells without security | not checked against upstream |
| Hardness 3.5 / resistance 16 | `BlockTile.defaultProperties` (desk's `AttributeCustomResistance(-1)` not ported) |

## Differences and gaps (Horizon)

- **Reader output in chat**, not a screen (Horizon has no item screens). Runs of equal blocks from the top
  (max 48 lines), then counts. Fluids are listed by their block id.
- **Active vibrators** are time stamps renewed by the tick (1 s), not a set the unload removes from.
- **Vibrator energy** on every side (upstream back only; Horizon energy faces are per block type). No energy slot,
  no piston animation, no `SEISMIC_VIBRATION` game event, no computer methods. Screen: status + energy only.
- **Desk mode = mode of all the owner's blocks.** No per-block security tab exists here, so the desk mode replaces
  it (like upstream's override, but it can also open a private block). The override toggle is not ported.
- **Trusted list by command:** `/mekanism_security trust <player>` (online players), `untrust <name>`, `list`.
  Horizon's mod screens have no text entry. The desk shows mode buttons, the trusted count and a "List trusted" button.
- **Desk opens only for its owner (or operators).** The top half (bounding block) opens no screen.
- **Operators (level 2+) bypass security**, as the Personal Chest already did. Upstream `opsBypassRestrictions` = false.
- **Not ported:** item security (lock/unlock slots), kicking players out of open menus when access is lost,
  automation checks, Security Desk recipe (needs `network_reader`, not ported: use `/give`).
- **Owners only on blocks placed after this change.** Old blocks have no owner and stay open to everyone.
  The owner is not kept on the item: a broken and re-placed block belongs to the new placer. A Tier Installer
  keeps the owner (`factories::upgraded`).
- **Hook signatures not verified at `fdc87ae`:** `register_commands` / `perform_command` come from a generated
  file of an older local build. If the merged native build fails, check these two first.
- Records file: `<world_dir>/mekanism_horizon/security.txt`, written on every change.

## Checks run

- `cargo test --manifest-path logic/energy/Cargo.toml`: 276 passed (new: 6 seismic, 5 security incl. menu files).
- `python scripts/validate_content.py`: OK (7214 JSON files).
- `python scripts/parity.py --check`: 0 regressions, 21 newly done (`docs/parity.json` not regenerated, to avoid merge conflicts).
- `Build-Content.ps1`: not run (no `scripts/horizon-game-dir.txt` in the worktree).

## Merge note

`scripts/registry.json`, lang files and tags are generated. After merging the Wave 2 branches, run
`python scripts/gen_resources.py` and `python -I scripts/import_upstream.py <upstream>` again, then
`python -I scripts/import_generator_models.py <upstream>` (the importer overwrites the generator models).

## In-game checklist

Seismic Vibrator / Reader:
1. Place the vibrator: the top bounding block appears; against a ceiling it drops as an item. Breaking the
   top or the bottom removes both; survival drops one vibrator, creative none.
2. Feed it from a cube or cable: screen shows "Vibrating", energy ≤ 20 FE; without energy "Idle".
3. Seismic Reader in the same chunk while it runs: chat shows the column from your feet down and the counts.
   In another chunk or with the vibrator off: "No vibrations detected".
4. Reload the world / unload the chunk: the reader stops working until the vibrator ticks again.

Security Desk (denial and Trusted need a second, **non-op** player, e.g. a LAN guest; a single-player owner with
cheats is level 4 and bypasses everything):
1. Place the desk (two high). Only the owner opens it; the guest gets "This Security Desk belongs to ...".
2. Owner places a machine. Mode Public: the guest opens and breaks it. Mode Private: right-click and break are refused.
3. Mode Trusted + `/mekanism_security trust <guest>`: the guest may use it; `untrust` removes access.
4. Personal Chest: private by default; desk mode Public opens it to the guest.
5. Restart the world: mode and trusted list stay (`security.txt`).
