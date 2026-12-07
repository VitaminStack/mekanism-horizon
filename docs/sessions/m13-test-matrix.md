# M13 test matrices (session w3-test-matrix)

Branch `claude/w3-test-matrix-038574`, based on `main` at `82d7108`. Docs only, no code or content changes.

## Files

| File | Content |
|---|---|
| `docs/TEST_MATRIX.md` | Matrix 1: machines, generators, special machines, multiblocks x recipes/function, energy, fluids, chemicals, GUI, side settings; machine framework table. Matrix 2: block-entity kinds (`Kind` in `lib.rs`) x break, chunk unload, restart, multiplayer. Doc conflicts. Cell counts. |
| `docs/INGAME_CHECKLIST_WAVE3.md` | Bundled checklist of all `built` cells, worlds A (machines) to F (LAN), commands, expected results, `horizon-ctl` tags. |
| `TODO.md` | Notes on the two M13 matrix items (not ticked). |
| `CHANGELOG.md` | Entry "M13 test matrices". |

## Sources and rules

- Cells only from `docs/TESTLOG.md` and `TODO.md` notes. A `[x]` TODO item does not confirm every aspect: a cell is `ok` only if TESTLOG or the TODO note names that block and that aspect (for example GUI only where a GUI row or screenshot is logged).
- Expected results in the checklist from the session docs' in-game lists and the TESTLOG test plans. Steps already accepted on 13.11 and 18.11.2026 are left out.
- Block and item IDs checked against `content/*/assets/*/{items,blockstates}`. The Energy Cube blockstate has no `facing` property, so the checklist places cube and machine by hand (or rotates with the Configurator).
- Counted with a script over the tables: matrix 1 ok 126, built 40, blocked 41, n.a. 78; matrix 2 ok 34, built 178.

## Gaps

- Wave 3 work of parallel sessions (HDPE, turbine/fission, content parity) is not included; add rows after their merge.
- `horizon-ctl` argument syntax is not documented in the repo beyond the subcommands, so the checklist gives chat commands and tags which steps it can run.
- Doc conflicts are listed in `docs/TEST_MATRIX.md`, not fixed (`docs/KNOWN_ISSUES.md` Wave 2 sections, Electric Bow, smelter note in `m07-machine-framework.md`, Induction Port note in `m09-multiblocks.md`).

## In-game checklist

See `docs/INGAME_CHECKLIST_WAVE3.md`. After a run, update the matching cells in `docs/TEST_MATRIX.md` (`built` to `ok DD.MM`) and the counts.
