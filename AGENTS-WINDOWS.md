# Coding agent notes for this Windows starter

- The repo root contains the older Linux-validated native mixin template. Do not silently replace it.
- Content source is in `content/mekanism/` (Horizon content API 0.2). Run `cargo horizon-mod build` **there**, never at repository root.
- Run `python scripts/validate_content.py` after every content change, then official `cargo horizon-mod check` when the tool is available.
- `logic/energy/` is an independent Rust library for tests only, not wired to game ticks, block entities or persistence.
- Do not claim machines, pipes or world generation are implemented. Prefer small testable additions.
- Native mod development: use `cargo horizon-mod new ... --template native` and the Horizon launcher on Windows, using current hook contracts.
- Do not copy Mekanism assets/code without preserving applicable licensing and attribution.
- Resource content (M02) is generated, not hand-edited: `python scripts/gen_resources.py`, then `python -I scripts/import_upstream.py <Mekanism 26.3 checkout>` (sparse clone is enough: `src/datagen/generated/mekanism`, `src/main/resources/assets/mekanism/{textures,models,lang,blockstates,items}`, `LICENSE`). Then `python scripts/gen_smelting.py` (furnace recipes as `mekanism:smelting` for the Energized Smelter; add `--vanilla <client jar>` for vanilla's, which stay out of Git). Then `scripts/Build-Content.ps1`.
- Parity list (M13): `python scripts/parity.py --upstream <checkout>` regenerates `docs/parity.json` + `docs/PARITY.md` (checkout also needs `src/{generators,tools,additions}/resources` and `src/datagen/generated`); CI runs `python scripts/parity.py --check` (regression = previously done entry no longer done). Regenerate and commit after porting content.
- Horizon content mods may add tags only in `mekanism`, `minecraft` and `c`. Loot pools use Horizon's `condition` object form; `apply_bonus`/`match_tool` are unsupported.
- Worldgen features use the 26.3 flat format in `data/mekanism/worldgen/feature/` (no `config` wrapper; `state` is a block id string). Biome tags (`tags/worldgen/biome`) must be written by `gen_resources.py`; the importer copies only block/item tags.
- Launcher may keep an old native build selected: `scripts/Build-Native.ps1` (`-Confirmed`, `-CleanupOnly`) sets instance `horizon` to the newest `native-*` and removes older ones. Agent Control: `%APPDATA%\horizon-launcher\versions\<native>\horizon-ctl.exe state|command|setblock|quit`; wait for `player.block_pos` before world commands (earlier ones crash Horizon).

## Porting progress: read before, update after every task

The porting progress is the shared state of all sessions. Use it so no work is done twice and the open items are worked off in order.

- **Before starting:** read the item in `TODO.md` (its note says what is built, what is confirmed, what is blocked), `docs/PARITY.md` for missing IDs/assets, the matching `docs/sessions/*.md`, `docs/KNOWN_ISSUES.md` and the top of `CHANGELOG.md`. Check open branches/PRs (`git branch -a`, `gh pr list`) for the same item. Do not start what is already built or blocked; pick the next open, unblocked item of the lowest milestone/priority instead.
- **After finishing:** add a note to the `TODO.md` item ("built, not tested in game" plus the session doc); tick `[x]` only after an in-game confirmation. Add a `CHANGELOG.md` entry and a `docs/sessions/<name>.md` (files, values with upstream source, gaps, in-game checklist). Regenerate parity with `python scripts/parity.py --upstream <checkout>` against the pinned upstream commit named in `docs/PARITY.md` (a newer checkout mixes upstream changes into the numbers), then `python scripts/sync_readme_progress.py`.
- **Merging parallel sessions:** after the merge, check that every session's notes reached `TODO.md`/`CHANGELOG.md`, then regenerate parity once on the merged branch.
