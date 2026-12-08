# Session w4-sided-io: side configuration, auto-eject and Configurator modes

Wave 4, TODO M05 (machine framework: sided I/O, auto-eject) and M07 (Configurator). Base: branch
`claude/w3-pin-move-1f5c62` (Horizon `8a268c6`). State: **built, compiles (`cargo check`), not tested
in game**. It needs a Nightly of `8a268c6` in the launcher.

Upstream sources (Mekanism 26.3, read in `upstream/mekanism-26.3`; that checkout is at `5ec01ae1`, newer
than the parity pin `ae01d09`; `git diff ae01d09 5ec01ae1` shows no change in `tile/component/config`,
`TileComponentConfig`, `TileComponentEjector` or `ItemConfigurator`):

- `common/tile/component/TileComponentConfig.java`: one `ConfigInfo` per `TransmissionType`, `setupItemIOConfig`,
  `setupItemIOExtraConfig`, `setupIOConfig`, `setupInputConfig`, `setupOutputConfig`, `isCapabilityDisabled`,
  saved per transmission as `{eject, config: int[6]}`.
- `common/tile/component/config/ConfigInfo.java`, `DataType.java` (ordinals NONE 0, INPUT 1, INPUT_1 2,
  INPUT_2 3, OUTPUT 4, OUTPUT_1 5, OUTPUT_2 6, INPUT_OUTPUT 7, ENERGY 8, EXTRA 9; `canOutput`; colors).
- `common/tile/component/TileComponentEjector.java`: `tickServer`, `eject` (tanks, energy), `outputItems`
  (every `TICKS_PER_HALF_SECOND` = 10 ticks), `getSidesForData`.
- `common/item/ItemConfigurator.java`: `useOn` by `ConfiguratorMode` (CONFIGURATE_ITEMS 0, _FLUIDS 1,
  _CHEMICALS 2, _ENERGY 3, _HEAT 4, EMPTY 5, ROTATE 6, WRENCH 7), messages `CONFIGURATOR_VIEW_MODE`,
  `CONFIGURATOR_TOGGLE_MODE`, `CONFIGURE_STATE`.
- `common/tile/base/TileEntityMekanism.java` `tryWrenchDismantle`, `common/util/WorldUtils.java` `dismantleBlock`.
- `api/RelativeSide.java`, `common/lib/transmitter/TransmissionType.java`, `common/tile/TileEntityEnergyCube.java`.

## 1. How it works

Files: `native/mekanism_native/src/sideconfig.rs` (Horizon-free, tested in `logic/energy`),
`sideconfigs.rs` (Horizon glue), `fluid_filter.rs` (side gate), small hooks in `lib.rs` and `process.rs`,
`machine.rs` (`data_side_config`), `scripts/gen_resources.py` (menu data).

- **Capabilities per side.** `sideconfigs::register` adds, per machine, an `ITEMS` and an `ENERGY` provider,
  and per Energy Cube an `ENERGY` provider, all `before_game`. Asked through a side, a provider reads the
  block entity's config, asks the same capability again with **no side** (its own provider answers none
  there, so the game answers with every slot, the whole tanks, the whole buffer) and narrows that handler:
  only the slots/tanks the side's data type reaches, inserts only where the data type takes, extracts only
  where it gives (`DataType::can_input`, `can_output`). The container's own rules (`inputs`, `outputs`,
  `can_place_item`) still apply on top; the game checks `outputs` only for a lookup through a side, so the
  item provider itself gives only from the container's output slots.
- **Fluids and chemicals** share Horizon's `FLUIDS` capability. Its `before_game` provider is
  `fluid_filter` (the old accepts filter); it now takes a `Gate` (`sideconfigs::fluid_gate`) that gives the
  tanks a side reaches by the fluid and chemical data types. Which tanks are fluid tanks:
  `sideconfig::fluid_tank` (Separator, Washer and Reaction Chamber tank 0, Rotary tank 1, Liquifier's paste);
  all others are chemical tanks.
- **A side set to none** answers a handler that holds and takes nothing. A provider answering none would
  fall through to the block's static sides.
- **No saved config = old behaviour.** A machine without `mekanism_config_<t>` gets no gate for `t`: the
  lookup falls through to the static sides of the block type, exactly as before. `sideconfig::legacy` is
  that old behaviour written as a config (items: top input, bottom outputs, the four others the second
  input or the input; tanks and energy: every side; output tanks eject, items do not). The screen shows it,
  and the first change (Configurator or screen) starts from it, so a machine never changes behaviour by
  being looked at.
- **Kept lookups.** Every config change calls `LevelRef::invalidate_capabilities` at the block, so pipes'
  `BlockCapabilityCache`s ask again.
- **Mekanism's own energy pushes** (cube eject, generators, cables: `lib.rs` `give`) write the neighbour's
  NBT directly, not through capabilities. `give` now also asks `sideconfigs::takes_energy`: a machine with a
  saved energy config takes energy only through input sides.
- **Ejector.**
  - Tanks: `process::eject_output` ejects each output tank only through `sideconfigs::eject_dirs`: the sides
    whose data type gives out and reaches that tank, while that transmission's eject flag is on (no saved
    config: every side, as before; same order, 1,024 mB/t as before).
  - Items: `sideconfigs::eject_items` pushes the output slots (`Machine::outputs`) into the neighbours on the
    OUTPUT and INPUT_OUTPUT sides every 10 ticks while the item eject flag is on. The countdown is kept in
    memory, not in NBT (an NBT write resyncs the entity). Off without a saved item config (machines never
    ejected items).
  - Energy: the Energy Cube keeps ejecting through its output sides every tick (unchanged).
- **Configurator** (`sideconfigs::use_on`, from `right_click_block`, server):
  - *Configurate (Items/Fluids/Chemicals/Energy)*: right click shows the clicked side's data type in the
    action bar; sneak + right click sets the next supported one. Machines: all four. Energy Cube: Energy
    only, cycling none/input/output of `mekanism_sides` and updating the port block states.
  - *Empty*: everything in a machine's or factory's slots drops out of the clicked face.
  - *Rotate*: as before (the clicked face becomes the front); sneaking turns the front to the opposite face.
  - *Wrench*: sneak + right click breaks the block as the player with the drops going into the inventory
    (`PlayerRef::destroy_block(pos, true)`), through the normal break hooks (security, kept contents of
    cubes, tanks and bins). Without sneaking the block opens as usual.
  - Mode change: sneak + use in the air (upstream: sneak + scroll or the radial menu, which Horizon has no
    API for). Action bar `Configurator State: <mode>`; the tooltip shows `State: <mode>`.
- **Screen.** Every machine screen has an `I/O` tab at the top right (152, 3). It switches the screen to a
  panel with one row per transmission the machine has: the six sides (front, back, left, right, top,
  bottom; left click next type, right click previous) and the eject toggle (`On`/`Off`). Tooltips name the
  side and type. The switch is client-side and shared by all machine screens.

## 2. NBT keys and data

| Where | Key | Value |
|---|---|---|
| Machine block entity | `mekanism_config_items`, `mekanism_config_fluids`, `mekanism_config_chemicals`, `mekanism_config_energy` | Byte array: 6 data type ordinals by relative side in `cube`'s order (front, back, left, right, top, bottom), then 1 byte eject flag. Absent: old behaviour. |
| Energy Cube block entity and item | `mekanism_sides` (unchanged) | Its energy config (6 bytes `cube::Mode`), now enforced for other mods through `ENERGY`. |
| Configurator item | `minecraft:custom_data.mekanism_mode` | Byte: upstream `ConfiguratorMode` ordinal. Absent: Rotate. |
| Machine menu data | last 8 entries (`machine::data_side_config`) | 2 per transmission (items, fluids, chemicals, energy): sides 0-2 as 4-bit fields; sides 3-5, eject (bit 12), present (bit 13). |

Upstream saves `componentConfig.<items|fluids|chemicals|energy>.{eject, config}` with `RelativeSide` order
front, left, right, back, top, bottom. The keys here are new and flat, like the other `mekanism_*` keys of
the port; the side order is the cube's.

Menu JSONs: every machine menu (`content/mekanism/data/mekanism/horizon/menu/<machine>.json`) has 8 more
`data_slots` (`gen_resources.py`, checked by `machine.rs` `menu_files_match_the_table`).

## 3. Data types per machine (`sideconfig::layout`)

- Items: INPUT (the input slot), OUTPUT (output and secondary output), INPUT_OUTPUT (both), EXTRA (the slot
  that fills the chemical buffer, or the Combiner's second input). Machines without item slots have no item
  config.
- Fluids, chemicals: INPUT (input tanks of that kind), OUTPUT (output tanks), INPUT_OUTPUT (both).
- Energy: INPUT (every machine but the Solar Neutron Activator).

## 4. Gaps

- **Blocks not covered yet:** factories (32 + 4 smelting), generators (Heat, Solar, Bio, Wind, Gas-Burning,
  Advanced Solar), Fluid and Chemical Tanks, Bins, Electric Pump and Fluidic Plenisher, Digital Miner and the
  other M08 blocks, Quantum Entangloporter, Teleporter, multiblock ports (Induction, Boiler, Dynamic Tank,
  Evaporation), transmitters' pull/push/off modes. They keep their static sides. The Configurator's
  Configurate mode answers only on machines and Energy Cubes; Empty only on machines and factories.
- **Not ported data types:** the energy slot (`DataType.ENERGY` for items; the slot is not in the
  container's `inputs`), INPUT_1/INPUT_2/OUTPUT_1/OUTPUT_2 (the Separator's left/right outputs, the Infuser's
  left/right inputs share one data type), heat (`CONFIGURATE_HEAT` is skipped).
- **Energy Cube:** no INPUT_OUTPUT side type and no item config (charge/discharge slots are not ported); its
  eject cannot be switched off (it always ejected).
- **Upstream defaults for new blocks:** a newly placed machine behaves as before (the legacy config), not with
  upstream's default layout (e.g. front/back/sides) and not with ejecting off.
- **Side config is not kept on the dropped item** of a machine (upstream `AttachedSideConfig`); the cube
  keeps `mekanism_sides` as before.
- **Hidden tanks/slots stay visible in reach:** a side set to none answers an empty handler, so a pipe may
  still connect to it (Horizon has no "no capability" answer for a `before_game` provider other than falling
  through).
- **Screen:** the panel is drawn over the machine's slots; item slots still render and take clicks under it.
  The `I/O` tab can overlap long screen titles. The view switch is one client-side flag for all screens.
- **Configurator:** the in-air use a client sends right after a click on a block is ignored for 250 ms
  (one remembered click time per player), so a sneak + click on a block does not change the mode. Wrench in creative mode drops nothing (creative
  breaks have no drops); upstream also refuses dismantling radioactive blocks (not checked here).
- Item eject countdown is per position in memory (not saved). It goes when another block replaces the
  machine (`block_changed`) or its level unloads (`level_unload`). Empty mode takes the slots only once the
  level is known and puts back every stack that did not spawn.

## 5. In-game checklist (Nightly `nightly-2026-12-06-11cd443`; bundled in `docs/INGAME_CHECKLIST_WAVE3-5.md` §2)

Build with `scripts/Build-Native.ps1 -TrustNativeCode` (assembles the package; menu JSONs changed).

1. **Old world** (back it up): machines next to pipes, hoppers and cubes work exactly as before (hopper into
   the top fills the input, from the side fills the second slot, a hopper under it takes outputs; chemical
   machines eject outputs into tubes on every side; cables power machines on every side).
2. **Screen tab:** open an Enrichment Chamber, click `I/O`: rows Item and Enrg appear with the old layout
   (top `I`, bottom `O`, the others `I`; energy `I` everywhere, eject Off). Click `I/O` again: the normal
   screen is back. A Chemical Infuser shows rows Chem (all `IO`, eject On) and Enrg.
3. **Items:** set the Enrichment Chamber's top to `-`: a hopper above stops filling it. Set a side to `O`,
   turn eject On: outputs go into a chest on that side every half second; with eject Off they stay.
   Set the bottom to `-`: a hopper below takes nothing.
4. **Tanks:** on a Chemical Oxidizer set one side to `-` and eject On: a Pressurized Tube on that side gets
   nothing, tubes on `O` sides still get the sulfur dioxide. Eject Off: nothing is pushed.
   Electrolytic Separator: Fluids `I` on one side only; a Mechanical Pipe on another side cannot fill it.
5. **Energy:** set a machine's energy side to `-`: an Energy Cube's output into that side stops; other sides
   still charge it. A cube side set to none/input refuses another mod's drain (if one is available).
6. **Configurator:** a Configurator from an old world rotates (default mode Rotate). Sneak + use in the air
   cycles: Configurate (Items) ... (Energy), Empty, Rotate, Wrench (action bar). Tooltip shows the state.
   - Configurate (Items): right click on a side shows `Current Items behavior: Input`; sneak + right click
     changes it; the screen tab shows the change.
   - Configurate (Energy) on an Energy Cube cycles the side (none/input/output) and the port model follows.
   - Empty: a machine's input, output, energy and upgrade slots drop out of the clicked face.
   - Rotate + sneak: the front turns away from the clicked face.
   - Wrench + sneak: the machine goes into the inventory; an Energy Cube keeps its energy; a Fluid Tank its
     contents. Without sneaking the screen opens.
7. **Restart:** the configs and eject flags survive; a pipe connected before the restart follows the config.
8. **Multiplayer (LAN):** a second player sees the same panel state after a change (menu data).
