# Session w5-logistics: Logistical Sorter, Configuration Card, Network Reader, Chargepad

Wave 5, TODO M07 (Configuration Card and Network Reader, Logistical Sorter) and M08 (Chargepad). Branch
`claude/w5-logistics-db6650`, Horizon pin `11cd4438` (Nightly 2026-12-06). State: **built, compiles
(`cargo check`, 0 errors), pure parts unit-tested in `logic/energy`, not tested in game**.

Upstream sources (Mekanism 26.3, read in `upstream/mekanism-26.3` at `5ec01ae1`):

- `common/tile/TileEntityLogisticalSorter.java` (`onUpdateServer`, `delayTicks`, `strictFinder`, `onPlace`,
  `rrTarget`), `common/content/filter/*`, `common/content/transporter/SorterFilter.java`
  (`allowDefault`, `sizeMode`, `min`, `max`, `color`, `mapInventory`), `SorterItemStackFilter` (`fuzzyMode`),
  `SorterTagFilter`, `SorterModIDFilter`, `TransitRequest.definedItem`, `TransporterUtils.increment/decrement`,
  `api/text/EnumColor.java`, `common/util/MekanismUtils.TICKS_PER_HALF_SECOND`.
- `common/item/ItemConfigurationCard.java` (`useOn`, `use`), `TileEntityMekanism.writeConfigurationData`,
  `TileEntityConfigurableMachine`, `TileEntityFactory.isConfigurationDataCompatible`,
  `MekanismUtils.isSameTypeFactory`.
- `common/item/ItemNetworkReader.java`, `common/lib/transmitter/DynamicNetwork` and the per-type networks'
  `getTextComponent`/`getStoredInfo`/`getNeededInfo`.
- `common/tile/TileEntityChargepad.java`, `common/config/UsageConfig.chargePad` (1,024),
  `AttributeEnergy.STORAGE_MULTIPLIER` (4), `common/block/BlockShapes.CHARGEPAD`.

## 1. Content

`scripts/gen_resources.py` (Wave 5 logistics section) declares `mekanism:logistical_sorter` (barrel
template, `facing` in six directions, `active`, menu with 1 hidden slot and 121 data slots) and
`mekanism:chargepad` (`facing` north/south/east/west, shape and collision from upstream's box list),
plus the items `mekanism:configuration_card` and `mekanism:network_reader` (stack 1, uncommon). The
importer brings their blockstates, models, textures, recipes, loot and tags; `items/configuration_card.json`
selects the encoded model on `custom_model_data` string 0 = `encoded`. The Security Desk recipe now imports
too (it needed the Network Reader).

## 2. Logistical Sorter (`sorter.rs`, `sorters.rs`)

- **Tick.** A delay in the block entity (`mekanism_sorter_delay`, ticks + 1; Wave 5 review fix: it was a
  global per-position map that was never cleared, grew without bound and handed a new sorter at an old
  position the old countdown): first send 3 ticks after placing, then every 10 ticks; the
  `active` state goes off at 6 ticks left. When the redstone mode (`mekanism_redstone`: ignored, high, low,
  pulse) refuses, the delay waits at 0 as upstream.
- **Home and front.** Home is the block behind (`pos - facing`), read through the item capability on the
  side facing the sorter; a transporter there is no home (upstream's transporters offer no item handler). Front is `pos + facing`. A newly placed sorter with no inventory behind turns away
  from the first neighbour with an item capability (`onPlace`). Placement uses the look pitch (it can face
  up or down).
- **Send.** Each enabled filter in order builds a request (`TransitRequest.definedItem`: slots from the
  last, per item type up to `max`, types under `min` dropped; one item with single item mode; up to 99
  otherwise). Then auto-eject sends an item no strict filter (`!allowDefault`) takes. The first offer the
  front accepts wins. A Logistical Transporter in front gets up to one stack in a free transit slot
  (`transporters::send`, the sorter as origin, entering by the side facing the sorter); any other front
  gets an `insert_any`, at least `min` must go in. Only slots holding exactly the same resource (components
  included) are taken together.
- **Round robin.** `transporter::destinations` lists every inventory the stack can reach, cheapest first;
  `next_round_robin` picks the one after the last (`mekanism_sorter_rr`). The stack's `Transit::target`
  (saved per slot as `mekanism_transit_target`, apart from `mekanism_transit`) makes routing aim there
  while it can be reached; if it cannot, the target is dropped and normal routing applies.
- **NBT.** `mekanism_sorter_filters`: `kind,text,flags,min,max,color` per filter joined by `;` (kind 1 item,
  2 tag, 3 mod; flags enabled 1, allow default 2, size 4, fuzzy 8; colour -1 = none). `mekanism_sorter`:
  int bits eject 1, round robin 2, single item 4, default colour + 1 from bit 8. `mekanism_sorter_scroll`,
  `mekanism_redstone`, `mekanism_powered`.
- **Screen (210 x 260).** Four filter rows with label (kind and text), On, colour (left next, right
  previous), D (allow default), S (size mode; starts at 1..64), min and max (left +1, right -1), F (fuzzy,
  item filters), up, down, delete; scroll buttons; +Item, +Tag, +Mod (from the item on the cursor: its id,
  its first tag, its namespace), redstone mode, auto-eject, round robin, single item, default colour.
  A click on a row's label with an item on the cursor replaces the text (tag rows: the next tag of that
  item). Menu data: 5 settings ints, then per row kind, flags, colour, min, max and 24 slots of text
  (two 7-bit characters each, so it fits Horizon's 16-bit data slots).
- **Colours.** `EnumColor` order and RGB from 26.3 (18 colours, none between last and first).

## 3. Configuration Card (`card.rs`, `cards.rs`)

- Sneak + right click on a machine, factory, Energy Cube, Logistical Sorter, Oredictionificator or Digital
  Miner copies the keys in `card::KEYS` that the block has (side config and eject
  `mekanism_config_items|fluids|chemicals|energy`, `mekanism_redstone`, cube `mekanism_sides`, sorter
  filters and settings, Oredictionificator filters, miner radius, Y range, flags and tag) into the card's
  custom data (`mekanism_card_name` = block id, `mekanism_card_data`) and sets the encoded model. Action bar
  `configuration_card.mekanism.got`.
- Right click pastes when the block is the same or a machine/factory of the same type
  (`isSameTypeFactory`): the card's keys are written, whitelisted keys the card lacks are removed (an exact
  copy), capabilities are invalidated, a cube's ports are redrawn. `configuration_card.mekanism.set`; an
  incompatible block gets `configuration_card.mekanism.unequal` in red. A card without data lets the block
  open as usual.
- Sneak + right click in the air clears the card (`configuration_card.mekanism.cleared`); the in-air use
  the client sends right after a block click is ignored for 250 ms, as for the Configurator.
- Tooltip `configuration_card.mekanism.has_data` with the stored block's name.

## 4. Network Reader (`readers.rs`)

Right click on a Universal Cable, Mechanical Pipe, Pressurized Tube, Thermodynamic Conductor or
Logistical Transporter prints upstream's lines: the border with the network type, transmitters, acceptors,
stored (energy, fluid with amount, chemical, heat as mean temperature above ambient) and capacity. The
network is read by `read_network` (the one narrow hook point): the connected run of transmitters of the
same kind along their arm block states, at most 4,096 blocks, summed per block, because the port has no
shared network objects yet (`transmitter.rs` is rewritten in a parallel session; when it has networks,
only `read_network` changes). On a Heat Generator: its temperature. On another block: the networks
connected to it and their sides (`displayConnectedNetworks`).

## 5. Chargepad (`chargepad.rs`, `chargepads.rs`)

Buffer 4,096 FE (4 x 1,024), takes energy from every side. Each tick, every player in the dimension who
is not a spectator, is alive and whose box (0.6 x 1.8) overlaps the pad's box (block footprint, 0.4 high)
gets up to 1,024 FE into the first item that takes energy (main inventory, armour, off hand) through
`ItemPlace::PlayerSlot` and `ITEM_ENERGY`, so Mekanism's items and other mods' energy items both charge.
`mekanism_active` changes play the stone pressure plate's click (on 0.8, off 0.7, volume 0.3).

## 6. Gaps

- Sorter: colours are stored but do nothing (transporters carry no colour); no material filter (26.3's
  sorter has none); no wildcards (no text entry); item filters compare ids only (fuzzy and exact alike);
  min/max move by one per click; at most 16 filters; items a transporter cannot deliver do not go back to
  the sorter; no sound; no transporter arm toward the sorter; settings are not kept on the item when
  broken.
- Card: no frequencies, QIO filters or upgrades; a paste onto a running Digital Miner does not restart
  its scan. A machine-to-factory paste is allowed as upstream, but the port's factories read neither side
  config nor redstone mode yet, so those keys do nothing there.
- Reader: no throughput or needed amount; numbers are summed per block buffer, not a shared network.
- Chargepad: energy on all sides (upstream back and bottom), no Robits, no Curios, no active light or
  particles.

## 7. In-game checklist

1. Craft each of the four (recipes imported); the Security Desk recipe now appears too.
2. Sorter: chest behind, transporter line in front to two chests. With auto-eject on, items go out every
   half second; the sorter shows its active model while sending.
3. +Item with an iron ingot on the cursor: only iron goes out; a second filter (+Mod `minecraft`) and the
   up/down buttons change which wins. Tag: +Tag with an ingot, click the label to cycle its tags.
4. Size mode 4..8 with 3 items in the chest: nothing goes; with 10: 8 go.
5. Round robin with two destination chests: alternating stacks.
6. Redstone mode High: no sends without a signal.
7. Sorter in front of a plain chest (no transporter): items are inserted.
8. Save and reload the world: filters, settings and items in transit stay.
9. Card: sneak-click a configured crusher, click another crusher (same side config and redstone mode),
   click an elite crushing factory (accepted, "Injected"), click an enrichment chamber (red "Unequal"),
   sneak-use in air (cleared, plain model).
10. Card on sorters: filters copied.
11. Reader on a cable line with an Energy Cube at the end; on a pipe with water; on the cube (connected
    sides).
12. Chargepad: stand on it with a discharged Atomic Disassembler or Energy Tablet; it charges, click
    sounds on start and stop; jump off and it stops.
