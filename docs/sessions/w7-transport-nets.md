# Session w7-transport-nets: conductors on the network framework, transporter colours, stack merging

Branch `claude/w7-transport-nets`. TODO M06 (Thermodynamic Conductors), M08 (Logistical Transporters, route finding).
State: **built, `cargo check` passes, host-free tests pass, not tested in game.**

Checks run (Linux, no launcher):
- `cargo check` in `native/mekanism_native` with `.horizon/sdk/api` -> a checkout of Horizon `11cd4438` (the pin in `content/mekanism/horizon-mod.toml`), `CARGO_TARGET_DIR` outside the repo: 0 errors (only the existing dead-code warnings).
- `cargo test` in `logic/energy`: 494 passed (12 new: 6 transporter, 4 conductor, 2 network).
- `python scripts/validate_content.py`: OK. No block or item was added, so no `gen_native_ids.py`, no parity change.

## Files

| File | Change |
|---|---|
| `network.rs` | `Networks::heat_tick` (a heat network over the shared membership: formation, merge, split, chunk events), `HeatStats`, one round per network per server tick. 2 tests. |
| `transmitter.rs` | Host-free `Conductor`, `Round`, `simulate` (= `HeatNetwork.onUpdate`). 4 tests. |
| `transmitters.rs` | `conductor_tick`, `heat_round` (reads the members' heat, runs `simulate`, writes back; Heat Generator, heaters and Boiler as external sinks), `heat_stats`, `fluid_gate` (Push/None sides). The old per-conductor `heat_tick` is gone. |
| `readers.rs` | Network Reader: the heat network's flow line (`network.mekanism.heat_flow[.efficiency]`). |
| `transporter.rs` | `Link::color`, `Transit::color`, `colors_join`, `lets_pass`, colour parameter of `route`/`destinations`, `mergeable`, `merged_count`, colour byte helpers. 6 tests. |
| `transporters.rs` | Transporter colour (`mekanism_color`), stack colours (`mekanism_transit_color`), stack merging in `receive`, arms hidden between different colours, `configure` (Configurator), colour shown on a plain right click. |
| `sorters.rs`, `sideconfigs.rs`, `lib.rs` | Sorter sends with its colour; Configurator hands transporters to `transporters::configure`; pipes' and tubes' `fluid_gate` registered. |

## Values and upstream sources (Mekanism 26.3, commit `ae01d09`)

- `content/network/HeatNetwork.java`: `onUpdate` simulates every conductor in one transaction, sums `adjacentTransfer` (`heatTransferred`) and `environmentTransfer` (`heatLost`), then the mean temperature. `simulate` does the same in member order; later members see what earlier ones passed on.
- `capabilities/heat/ITileHeatHandler.java` (`simulateAdjacent`, `simulateEnvironment`): unchanged maths in `transmitter::Cell` (Wave 1); `countsAsAdjacent` of `ThermodynamicConductor`: conductor-to-conductor heat is not counted.
- `tier/ConductorTier.java`: inverse conduction 5, heat capacity 1 (`HeatAPI.DEFAULT_HEAT_CAPACITY`), inverse insulation 10 / 400 / 8,000 / 100,000 (already in `transmitter.rs`, asserted by `tier_values_match_mekanism`).
- `content/network/transmitter/LogisticalTransporter.java`: `color` (nullable `EnumColor`), `onConfigure` = `TransporterUtils.increment` (none, then each colour, then none; `sorter::next_color`), `onRightClick` names the colour; saved as `color`.
- `LogisticalTransporterBase.isValidTransmitterBasic`: two transporters join when either has no colour or both the same (`colors_join`). `TransporterStack.canTravelTo`/`TransporterPathfinder.checkPath`: a transporter with a colour only lets a stack of that colour through (`lets_pass`). `createInsertStack(..., getColor())`: a stack put in or pulled takes the transporter's colour; the Logistical Sorter inserts with its filter's colour else its default (`LogisticalTransporterBase.insert(... color ...)`).
- 18 colours: `sorter::COLORS` (`EnumColor`), from Wave 5.

## What differs inside

- **Heat rounds without a server-side network tick.** Horizon has no network object ticking, so the first conductor of a network to tick in a server tick runs the round for the members that ticked in this or the last server tick. Heat stays in each conductor's own saved data (`mekanism_heat`, same key as before), so the registry holds only topology and statistics; dropping it loses nothing. A conductor in a loaded chunk that does not tick sits out of rounds (a write next to a leaving chunk could be lost), as the energy networks do for spills.
- **Stack merging** is not an upstream rule (upstream sends each stack separately). It is done where a stack arrives in a transporter: onto a stack that is stackable with it and goes the same way (`mergeable`: entry side, origin, refusing inventory, round-robin target, colour) if the whole stack fits into one stack of the item's maximum. The merged stack keeps the older one's progress; no stack is split, so no item moves between stacks.
- **Colour for the intake slot and pulls:** the transporter's colour, as `createInsertStack`.

## Notes on mapping

- Sorter colour: a filter's match leaves with `filter.color` as it is (none: colourless); only auto-eject uses the default colour (`TileEntityLogisticalSorter` lines 138 and 147).
- `fluid_gate` returns (tank 0, fills = side mode Normal/Pull, drains = false). Drain false matches the container's existing `outputs: []` and upstream (no extraction from transmitters); nothing new is blocked.
- Only Logistical Transporters carry a colour: `DiversionTransporter` and `RestrictiveTransporter` extend `LogisticalTransporterBase`, whose `getColor` is null. So a Restrictive one has no plain-click action, a Diversion one cycles its diversion control, neither can be coloured.

## Gaps

- **No `InventoryNetwork` for transporters.** Each transporter is still a block entity; routing is Dijkstra over its neighbours (512 blocks) each time a stack has dwelt in a block. No path cache, no path prediction, no network-wide registry. Decision: a registry would only cache what the search computes, and the per-block saved items are what keeps reloads lossless; Horizon has no hook to save a registry.
- Machine "strict input" colours (`TileComponentEjector.getInputColor`, `TransporterUtils.canInsert`): not ported, so a coloured stack is delivered to any inventory the route reaches.
- The Configurator uses the clicked face for the side (as for other transmitters); it cannot pick an arm hidden behind a chest by look, only a sneaking empty-hand click does (`picked_side`).
- **Empty pipe takes another fluid (Wave 5 gap): not fixed.** `fluid_filter`'s `accepts` callback has no position, so a pipe cannot compare the fluid pushed in with its network's. Needs a change in `fluid_filter.rs` (fluid code, outside this package).
- Push/None fix covers pipes and tubes through Horizon's fluid capability; the energy path of cables was already handled in `give`.
- Conductor arms to a Heat Generator, heaters and Boiler are drawn when the registry marks the conductor (formation, a change next to it, chunk load).
- The conductor model's temperature tint is not ported (as before).
- Network Reader: no throughput for pipes/tubes/cables (as before); the heat flow line shows only after the network ran a round.

## In-game checklist

1. Place 4 conductors in a line, Heat Generator with lava at one end: the far end warms, Network Reader on any conductor shows buffer, temperature and a flow line with an efficiency percentage. Break the middle one: two networks, the far part cools; replace it: one again.
2. Configurator (Configurate mode) on a conductor face with sneak: heat stops through that side (None).
3. Boiler and heater next to a conductor still exchange heat; restart the world: temperatures stay.
4. Logistical Transporter: Configurator, plain click: action bar "Color: ..." cycling through the colours and back to None; sneak click still cycles the side connection; plain empty-hand click names the colour.
5. Two transporters of different colours side by side: no arm between them; a colourless one joins both.
6. Chest -> coloured line -> chest: items flow only when the pulling transporter (or sorter) has the same colour as the line; a colourless sorter cannot send through a coloured line, a sorter with the colour can.
7. A Logistical Sorter with a filter colour sends into a line of that colour only.
8. Feed many identical stacks (hopper into the intake) into a full line: stacks merge, counts stay right; save and reload mid-flow: no item lost or duplicated, colours kept.
9. Pipe with a Push or None side next to a modded tank: the tank cannot push into that side.
