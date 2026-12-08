# Session w6-ingame-checklist: bundled in-game checklist for Waves 3 to 5

Docs only (08.12.2026, `main` at `b9da416`). No code, no build, nothing run in game.

## Files

- New: `docs/INGAME_CHECKLIST_WAVE3-5.md`. Two game sessions; pin smoke test first, then groups by setup (energy/networks, machines/sided I/O, fluids/buckets, multiblocks and nuclear chain, logistics, gear, Tools/Additions, destructive checks, one restart sweep per session, optional LAN). Each check has commands, expected values from the session docs, a TODO key; ★ marks the checks that confirm a TODO item. Ends with superseded WAVE3 steps, TEST_MATRIX part 2 row links, TODO key table and a report-back format.
- Pointers: `docs/INGAME_CHECKLIST_WAVE3.md` (header note), `docs/TEST_MATRIX.md` (intro), `TODO.md` (M00 pin note, both M13 test-matrix notes), `CHANGELOG.md`.
- Stale statements fixed in session docs: checklist headers of `w3-pin-move.md` §6, `w4-mod-fluids.md` §5, `w4-sided-io.md` §5 named Nightly `8a268c6` (no installable build; the pin is `11cd4438`); `w5-networks.md` said the Network Reader is missing; `w4-turbine-fission.md` hot-zone step said to leave a gap in the roof (that unforms the reactor).

## Sources

`TODO.md` notes "built, not tested in game", the checklists of `docs/sessions/w3-*.md`, `w4-*.md`, `w5-*.md`, `docs/INGAME_CHECKLIST_WAVE3.md`, `docs/KNOWN_ISSUES.md`, `CHANGELOG.md` (Entangloporter fix `e121476`). Ids checked against `scripts/registry.json` and the item files of `content/mekanismtools`, `content/mekanismadditions`. Chemical ids from `chemicals_table.rs`, `fission.rs`, `fusion.rs`, `sps.rs`; turbine valve accepts only `mekanism:chemical/steam` (`turbines.rs`).

## Gaps (unverified in the checklist, marked there)

- `/data merge` form for tank contents (`{fluids:[{Fluid:...,Amount:...}]}`) is derived from `tanks.rs`, never logged.
- `/fill ... hollow` never tried in Horizon; full frame/casing shells for Fusion and SPS rely on the ignored cells taking any block (session doc, `sps.rs`).
- Creative cube `[facing=...]` by `/setblock` unverified (as in WAVE3).
- Turbine steam capacity and max flow, fission coolant capacity are derived from the formulas in `w3-turbine-fission-logic.md`.
- Whether mixed cable tiers join one network is not stated in `w5-networks.md` (E3 asks the tester to note it).
- Not fixed (not session docs): `docs/KNOWN_ISSUES.md` still names pin `8a268c6`, lists Hazmat/Geiger/Dosimeter as not registered and says the Reader has no shared networks; `CHANGELOG.md` base line names `8a268c6`; TEST_MATRIX has no rows for Wave 3 to 5 block entities and still shows sided I/O and the Assemblicator as blocked.

## In-game checklist

The document itself; nothing to tick here.
