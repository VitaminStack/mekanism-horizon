# Wave 6: heaters and utility blocks

Session `claude/w6-heaters-utility-113b82`, 08.12.2026. The last missing Mekanism Core blocks except the Modification Station (module system, another session):
`mekanism:resistive_heater`, `mekanism:fuelwood_heater`, `mekanism:industrial_alarm`, `mekanism:dimensional_stabilizer`, `mekanism:cardboard_box`.

Status: built, compiles (local `cargo check` against SDK `8a268c6`, the pin `11cd4438` was only checked by symbol names), logic tests pass. **Not tested in game.**

Upstream: Mekanism 26.3, parity snapshot `upstream/mek-ae01d09`.

## Files

| File | What |
|---|---|
| `native/mekanism_native/src/heater.rs` | Heater values, the resistive and fuelwood tick, menu data layout, usage buttons (no Horizon types, 7 tests in `logic/energy`) |
| `native/mekanism_native/src/heaters.rs` | Heater host glue: containers, energy buffer, ticks, heat exchange with neighbours, screens |
| `native/mekanism_native/src/alarms.rs` | Industrial Alarm: redstone check, `active` property, looping sound |
| `native/mekanism_native/src/stabilizer.rs` | 5 x 5 chunk grid, usage, ticket diff, GUI buttons (8 tests) |
| `native/mekanism_native/src/stabilizers.rs` | Stabilizer host glue: ticket controller `mekanism:chunk_loader`, energy, screen, release on removal |
| `native/mekanism_native/src/cardboard.rs` | Cardboard Box refusal rules (3 tests) |
| `native/mekanism_native/src/cardboards.rs` | Boxing, unboxing, filled-box drop and placement, tooltip |
| `special.rs`, `lib.rs`, `transmitters.rs` | New `special::Block` variants (`Heater`, `Alarm`, `Stabilizer`, `CardboardBox`); hooks `register`, `server_tick`, `server_stopping`, `block_changed`, `right_click_block`, `break_block`, `loot_drops`, `place_block`, tooltip, `state_for_placement`; conductors connect to and trade heat with heaters |
| `logic/energy/src/lib.rs` | `#[path]` includes of `heater.rs`, `stabilizer.rs`, `cardboard.rs` |
| `scripts/gen_resources.py` | Block declarations, menus, shapes (Wave 6 section) |
| `scripts/import_upstream.py` | Sounds `tile.machine.resistive_heater`, `tile.machine.industrial_alarm` |
| generated | blockstates, item definitions, models, textures, sounds, loot tables, recipes, tags (`mekanism:heaters`, `cardboard_blacklist` + box, `mineable/pickaxe`, `blocks_motion_no_leaves`, cat tags, `wall_post_override`), `content_ids.rs`, `scripts/registry.json` |

## Values (upstream source)

### Resistive Heater
- Heat capacity 100, inverse conduction 5, inverse insulation 10: `TileEntityResistiveHeater` (`BasicHeatCapacitor.create`).
- Default usage 100 FE/t: `TileEntityResistiveHeater.BASE_USAGE`. Buffer 4 x usage: `ResistiveHeaterEnergyContainer.updateEnergyUsage`, `AttributeEnergy.STORAGE_MULTIPLIER`. Horizon's buffer has one size per block type, so the buffer is declared at 4 x 9,999,999 FE and the usage limits what is stored (`heater::capacity`).
- Usage limit 7 digits (`GuiResistiveHeater.setMaxLength(7)`), never negative.
- Heat = FE used x 0.6: `general.resistiveHeaterEfficiency` (`GeneralConfig`).
- Sound `tile.machine.resistive_heater` (clip 2.01 s, replayed every 40 ticks while heating); loudness sqrt(used / 100,000): `TileEntityResistiveHeater.getVolume` (`soundScale = clientEnergyUsed / 100_000`).
- Strength 3.5 / 16, pickaxe: `BlockTile` (`strength(3.5F, 16).requiresCorrectToolForDrops()`), both heaters and the stabilizer.

### Fuelwood Heater
- Same heat capacitor (100 / 5 / 10): `TileEntityFuelwoodHeater`.
- Burns any furnace fuel (`FuelInventorySlot`), 400 heat per burnt tick (`general.heatPerFuelTick`), 1 tick per tick (`general.fuelwoodTickMultiplier`). A lava bucket leaves a bucket.
- Burn times come from the shared generator fuel table (`generators::burn_time`).

### Heat exchange
- Both heaters keep their heat in `mekanism_heat` (K x capacity), the key of the Heat Generator and the conductors.
- Thermodynamic Conductors connect to heaters and move heat both ways in their own tick (`transmitters::heat_source`).
- A heater pushes into a formed Thermoelectric Boiler (`boilers::conduct`) and trades both ways with a Heat Generator; between two heaters only the hotter pushes. Heat moves once per pair and tick.
- Ambient loss as `ITileHeatHandler.simulateEnvironment` (insulation 10).

### Industrial Alarm
- Active while `neighbor_signal > 0`: `TileEntityIndustrialAlarm.onPowerChange`.
- Facing = clicked face (`AttributeStateFacing(FACING, SELECTED_FACE)`), six-way, default up; shapes from `BlockShapes.INDUSTRIAL_ALARM`.
- Sound `tile.machine.industrial_alarm` (attenuation 128, upstream `sounds.json`), replayed every 28 ticks (clip 1.42 s).
- Strength 2.0 / 2.4, no tool requirement: `BlockIndustrialAlarm` (`strength(2, 2.4F)`).

### Dimensional Stabilizer
- 5 x 5 grid (`MAX_LOAD_RADIUS` 2), centre always on: `TileEntityDimensionalStabilizer`.
- 15 FE/t per chunk on (`usage.dimensionalStabilizer`); runs only while it can take the whole usage.
- Buffer 60 FE (4 x base usage, `AttributeEnergy`).
- Grid saved as one byte per cell in `x * 5 + z` order (`STABILIZER_CHUNKS_TO_LOAD`), here under `mekanism_stabilizer_chunks`.
- GUI: grid buttons at (63 + 10 x, 19 + 10 z); left click toggles; the centre button: left = enable next ring (`adjustChunkLoadingRadius`, only that ring), right = disable the outermost ring.
- Chunk tickets: Horizon ticket controller `mekanism:chunk_loader` (upstream's controller id), owner `TicketOwner::Block(pos)`, natural spawning on (`forceNaturalSpawning`). Tickets are diffed against `mod_forced_chunks` and released one server tick after the block is removed.

### Cardboard Box
- Refuses: `mekanism:cardboard_blacklist` (includes `#c:relocation_not_supported`, shipped in `content/mekanism/data/c/tags/block/`, trial spawner, vault, the box itself), air, destroy speed -1, radioactive contents, this mod's position-bound blocks (multiblock parts, bounding blocks, multiblock generators, Digital Miner, Seismic Vibrator, Security Desk, QIO blocks, Teleporter, Entangloporter), namespaces in `cardboardModBlacklist` (empty by default). Source: `ItemBlockCardboardBox.onItemUseFirst`.
- Boxing: empty box in hand, not sneaking. Saves the block state string and the whole block entity data (`saveWithoutMetadata`, every `mekanism_*` key and `Items`) under `mekanism_block_data` = `{state, nbt}`. Order: read, remove block entity (nothing spills), set `cardboard_box[storage=true]`, write data, take one box (not in creative).
- Unboxing: sneak with an empty hand (`BlockCardboardBox.useWithoutItem`): sets the state, `replace_data`, drops an empty box.
- Breaking a filled box drops it with the data in custom data; placing it makes a filled box again; tooltip "Block: <id>".
- Strength 0.5 / 0.6, no tool: `BlockCardboardBox` (`strength(0.5F, 0.6F)`).

## Gaps
- Heaters: no redstone control, no muffling upgrade, four usage buttons (-1000, -100, +100, +1000) instead of the text field, no usage/heat kept in the dropped item, no particles, no computer methods. The Fuelwood fuel slot accepts any item (non-fuel just does not burn).
- Resistive Heater uses a full-cube shape.
- Alarm: turns off at once (no 3-tick delay), no rotating light renderer, no `canSurvive` check.
- Stabilizer: no Energy Upgrade (at most 4 chunks run with the 60 FE buffer, as upstream without upgrades), no redstone control, no comparator, no chunk outline visual, grid not kept in the dropped item.
- Cardboard Box: stacks to 64, not 16 (content block items take no stack size); no break/place events for protection mods, no unbox advancement, no `strictUnboxing`.
- Chunk ticket API (`register_ticket_controller`, `set_mod_forced`, `mod_forced_chunks`) checked by symbol names in the pin's `libmod_vocab.rmeta`; signatures checked only at `8a268c6`.

## In-game checklist
1. Resistive Heater: place, power with an Energy Cube, GUI shows energy, usage 100, used 100 FE/t, temperature rises; buttons change usage; hum plays while heating.
2. Resistive Heater + conductor chain + Heat Generator: heat reaches the generator, it produces FE.
3. Resistive Heaters against a formed Thermoelectric Boiler with water: boiler heats and makes steam.
4. Fuelwood Heater: coal burns (flame bar), temperature rises; lava bucket returns a bucket.
5. Save/load: heater temperature, burn time, usage survive a restart.
6. Industrial Alarm: place on wall, floor, ceiling (facing correct); lever on: active model + sound; lever off: stops.
7. Dimensional Stabilizer: power it, GUI grid toggles, radius buttons; leave the area, chunks keep ticking (e.g. a furnace keeps smelting); `/forceload query` style check or entity activity. Break it: chunks unload. Restart: tickets persist and reconcile.
8. Stabilizer without energy: tickets released.
9. Cardboard Box: box a chest with items, box shows storage model; break it, item tooltip shows block; place, sneak-right-click with empty hand: chest with all items, one empty box drops.
10. Cardboard Box on a Mekanism machine with energy and items: all kept. On a spawner, bedrock, multiblock casing, Digital Miner: refused.
11. Creative mode: boxing does not use up the box.

## Review fixes (Wave 6 review, after merging `test/wave6-acceptance`)
- **Data loss on a failed swap** (`cardboards::box_block`): the block entity is removed before the box is set (so a container does not spill). If `set_block` then fails, `restore` puts the original block back (through air when the state is unchanged, so a fresh block entity is made) and gives it the saved data (`replace_data`). If that also fails, `drop_filled` drops a filled box item with the data at the position (the held box is used up for it). The contents are never lost.
- **Stale break memory** (`cardboard::BreakMemory`, Horizon-free, 3 tests): the filled box's data noted in `break_block` lives only until the next server tick (`cardboards::server_tick`). Breaking an empty box forgets the place. A box block entity still present at drop time wins over the memory. A break without a drop (creative, cancelled) can no longer fill a later empty box's drop.
- In-game check: box a full chest in creative and survival, break the filled box in creative, place an empty box at the same spot and break it in survival: it must drop empty.
