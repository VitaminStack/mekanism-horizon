# M08: QIO (Drive Array, Drives, Dashboard, Importer, Exporter, Redstone Adapter)

Branch `claude/m08-qio-3c2613`. Values come from Mekanism 26.3 (Java) unless named under "Gaps". Nothing was
tested in game, and the native code was not compiled (see "Not compile-verified").

## Files

| File | Content |
|---|---|
| `native/mekanism_native/api/src/qio.rs` | Horizon-free: drive tiers, `Drive` (count/type limits), `Network` (insert/extract order, totals, list), filters, Exporter choice, Redstone Adapter rule, transit amounts, 48-bit menu encoding. 11 tests in `logic/energy`. |
| `native/mekanism_native/api/src/qios.rs` | Host: the five blocks, network loading/storing, Dashboard window, Importer/Exporter, Redstone Adapter, screens and buttons. |
| `special.rs` | New variant `Block::Qio(Part)`; every hook forwards to `qios`. `button` now takes `&mut dyn Host` (the frequency panel needs it). |
| `frequency.rs` | New frequency kind `Kind::Qio` (save tag `qio`). |
| `entangloporter.rs` | `plain_kind` and `stack_of` are now `pub(super)` (reused). |
| `lib.rs` (additive) | `mod qio; mod qios;`, doc line, placement arm (QIO parts except the Drive Array face all six ways), hook `block_signal`. |
| `logic/energy/src/lib.rs` (additive) | `#[path]` include of `qio.rs`. |
| `scripts/gen_resources.py` (additive) | Block "M08 QIO": four drive items (stack 1), five blocks (barrel template, `facing` + `active`), five menus. |
| `scripts/import_upstream.py` (additive) | Post-processing of `blockstates/qio_*.json`: removes Mekanism's own blockstate types (`mekanism:qio_drive`, `mekanism:special/qio_redstone_adapter`), the adapter's `lit`/`unlit` become `model` (unlit), rotations to 0..270; `items/qio_*.json` lose `mekanism:qio_drive_item` and the `mekanism:color_component` tint (plain model). |
| Content | Generated + imported: blockstates, models, textures, item definitions, recipes, lang (en/de), loot, tags `mineable/pickaxe` and `blocks_motion_no_leaves`. Only QIO files were kept from the importer run. |

## Values (source)

- Drives (`MekanismItems.registerQIODrive`): Base 16,000 items / 128 types, Hyper-Dense 128,000 / 256,
  Time-Dilating 1,048,000 / 1,024, Supermassive 16,000,000,000 / 8,192.
- Drive Array: 12 drive slots (`TileEntityQIODriveArray.DRIVE_SLOTS`, 2 rows of 6).
- Insert (`QIOFrequency.massInsert`, `QIOItemTypeData.add`): refused when the network is full or has no room for
  another distinct type (sum of the drives' type limits); first into drives that already hold the type, then into
  any drive in slot order. Per drive (`QIODriveData.add/remove`): count limit and type limit; an emptied type no
  longer counts.
- Extract (`massExtract`): from the drives that hold the type, in order.
- Importer/Exporter: one transfer every 10 ticks (`MAX_DELAY = TICKS_PER_HALF_SECOND`), at most 64 items and 1 type
  per transfer (`TileEntityQIOFilterHandler`: `BASE_TRANSIT_COUNT` 64, types 1; formula
  `base + base * speed / 2` is in `qio::transit`, upgrades are not installed, see Gaps). They work on the block
  behind them (`worldPosition.relative(direction.getOpposite())`). Importer scans slots from last to first.
- Without filters: Importer imports by default, Exporter does not (`DEFAULT_IMPORT_WITHOUT_FILTER` true,
  `DEFAULT_EXPORT_WITHOUT_FILTER` false); a GUI switch toggles it.
- Redstone Adapter (`TileEntityQIORedstoneAdapter`): on when `stored > 0 && stored >= threshold`, flipped by
  "inverted"; signal strength 15.
- Blocks: `BlockTile` strength 3.5 / 16; no energy use.

## Design

- **Network = frequency.** All QIO blocks bind with the frequency panel shared with Teleporter/Entangloporter
  (16 channels, public/private). Drive Arrays report to the registry each tick (`touch`, `ACTIVE_MS` 3 s). The other
  blocks find the network as the active Drive Arrays of their frequency in their own dimension, and check each one's
  block entity (still a Drive Array, still bound to this frequency).
- **Drive stacks are the only copy.** `open` reads the drives of all those arrays; after an operation `store` writes
  back every changed drive into its slot in the same tick (`change_mod_block_entity`). A drive removed from the array
  keeps its contents (`minecraft:custom_data.mekanism_qio`, compound item id -> count as Long), as Mekanism's
  `DRIVE_CONTENTS` component. An empty drive carries no data.
- **Item types are plain ids.** Stacks with components (enchanted, named, filled) are refused by the network
  (they stay in the Dashboard slot / go back to the inventory / wait in the buffer).
- **Dashboard = window.** Horizon's mod screen gets only integer menu data, so a list of items cannot be drawn.
  The Dashboard's 27 slots are a window: each tick it puts what the slots hold back into the network, then fills
  them with the current page (one stack of each type, most first). Taking a stack takes it out of the network;
  putting a stack (or shift-clicking) into the Dashboard stores it. Page buttons `<` `>`. Breaking the Dashboard
  gives the window back first; only what does not fit drops.
- **Importer/Exporter buffer.** Horizon's `extract_item` really removes (no simulate). Each has a hidden-to-hoppers
  buffer slot (shown in the GUI, players cannot put in) for what could neither go into the network nor back into the
  inventory; it is emptied first on the next transfer. Filters: 9 slots, an item placed there names its type (the
  item stays there, it is not a ghost slot).
- **Redstone Adapter.** `block_signal` is a level hook that may not read the world, and `LevelHost` cannot name a
  state's block (it has only `block_state`, `is_client_side`, `state_with_property`). So the tick sets the block's
  `active` property to the output, records emitting adapters' positions in a static set (`EMITTING`, refilled by the
  ticks after loading) and calls `update_signal_neighbors`; `lib.rs` gives 15 when the position is in the set and
  `state_with_property(state, "active", "true") == state`. Weak signal 15 on every side. Horizon reads a conductor's
  own signal too (`Level::signal` = own signal max direct signal into it), so the full barrel-template block works.
  Threshold buttons -64/-1/+1/+64, Invert. Target = the item in its one slot.
- **`active` property** on the other four blocks = bound to an existing frequency (upstream's online/offline model).

## Gaps compared to upstream

- **Portable QIO Dashboard: not ported** (no item registered). It would need the window logic on an item stack
  without a block entity; not cheap. Parity stays missing.
- **No search, no scrolling list, no sort options, no item counts above 64 per type in the Dashboard** (only menu
  integers reach the client: Horizon API gap). Totals (items, types) are shown as numbers.
- **No crafting grid** (Dashboard's three crafting windows): Horizon gives a native mod no vanilla crafting.
- **Frequency names**: only the 16 numbered channels (no text input), no colours, no Security.
- **Filters**: only exact item filters by example stack; no tag, mod-ID or wildcard filters, no fuzzy mode, no
  filter sorting, no round-robin export.
- **No Speed Upgrades** on Importer/Exporter (always 64 items / 1 type per half second). The formula exists in
  `qio::transit`.
- **Items with components** are not stored at all (upstream stores any `ItemResource`).
- **Dashboard window** removes up to one stack per shown type from the drives while a Dashboard is loaded: the
  Redstone Adapter and the totals do not count items sitting in a Dashboard window (error up to 64 per type and
  Dashboard).
- **Network reach**: same dimension and loaded chunks only (`mod_block_entity` takes no dimension); a Drive Array is
  seen up to ~3 s after it is broken or unloaded (it is checked before use, so nothing is duplicated).
- **Redstone Adapter** emits on every side (upstream: one side), weak signal only; its model shows the unlit model
  when on (the lit model is built at runtime upstream). No `is_signal_source` (its level host gets only a state, which
  cannot be told apart from other blocks): redstone dust is powered by it but does not bend toward it.
- Dashboard and Redstone Adapter re-read every drive of the network each tick (cost grows with drives x types).
- After world load or a pause over 3 s, a block that ticks before its arrays sees an empty network for a tick; an
  inverted adapter may pulse once.
- Item models: the Drive Array item shows no drives, no frequency colour tint.
- **Placement**: Dashboard/Importer/Exporter/Adapter face the player's look (as the cubes), not the clicked face
  (`FacePlacementType.SELECTED_FACE`). Placing an Importer against a chest while looking at it puts its back on the chest.
- No hopper/transporter access into QIO blocks (the container exposes no faces).
- **Recipes**: Drive Array, Dashboard, Importer, Exporter, Redstone Adapter and the Base drive resolve. Hyper-Dense,
  Time-Dilating and Supermassive need `#c:pellets/plutonium`, `#c:pellets/polonium`, `#c:pellets/antimatter`,
  which are not in the content yet (creative only for now).
- No drive status LEDs, no comparator output.
- Horizon API requests (for `docs/HORIZON_REQUESTS.md`): menu data with strings/item ids or a client-side
  item list for mod screens; a text field in mod screens; simulated `extract_item`; listing another container's slots.

## Not compile-verified

`cargo check --offline` of the native crate fails inside Horizon itself
(`horizon-client-render/src/gfx.rs:1870: cannot find disk_cache in dx12`, needs the launcher's build), so
`qios.rs`, the `special.rs`/`lib.rs` changes and the hook signatures were never compiled. The failed check still generated the mod API
(`api/target/debug/build/horizon-client-*/out/mod_api_generated*.rs`); checked against it:
`block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent)` (fields `pos: BlockPos` with `x/y/z`,
`state`, `direct`, `signal: i32`), `update_signal_neighbors(&mut self, &str, [i32; 3]) -> bool`,
`extract_item(dim, pos, Direction, usize, u32)`, `insert_item`, `mod_block_entity` (owned), `change_mod_block_entity`
(`&mut dyn FnMut(&mut ModBlockEntity)`), `block_property`/`set_block_property`, `item_from_snbt`, `max_stack_size`,
`LevelHost::state_with_property`. Type/borrow errors elsewhere in `qios.rs` remain possible.

Risk to watch: if `item_from_snbt` refuses a drive's SNBT, `store` skips that drive while the moved stacks already
left or entered the window (items vanish or duplicate). Checklist step 9 covers it.

Checked instead: `cargo test --manifest-path logic/energy/Cargo.toml` (277 tests, 11 new for QIO),
`python scripts/validate_content.py` (OK), `python scripts/parity.py --check` (0 regressions, 66 newly done;
`docs/parity.json` not regenerated).

## In-game checklist

1. Content loads; QIO Drive Array, Dashboard, Importer, Exporter, Redstone Adapter and four drives in creative.
   Models show (offline model before binding).
2. Drive Array: open, panel channel 1, Set. Block switches to its online model. Put a Base drive in: GUI shows
   `Items: 0 / 16k`, `Types: 0 / 128`. Other items cannot be put in.
3. Dashboard on channel 1: put 64 cobblestone into a Dashboard slot: it stays shown, Drive Array shows 64 items.
   Take it out again: count drops. Put 3 different items: 3 stacks shown, most first. More than 27 types: page `>`.
4. Take the drive out of the array, put it back (or into a second array): items still there. Break the array: the
   drive drops with its contents.
5. Importer behind a chest (look at the chest while placing), channel 1: chest empties at 64 items per half second.
   With an item in a filter slot only that item is imported.
6. Exporter on another chest: without filter nothing happens; switch "Without filter: On" or put a filter item:
   items arrive in the chest. A full chest: nothing lost.
7. Redstone Adapter on channel 1, cobblestone in its slot, threshold 64: a lamp next to it lights at >= 64 stored,
   goes off below; Invert flips it. Redstone dust connects to it.
8. Save and reload: drives, filters, threshold, bindings stay. A second player does not see private channels.
9. Put a few hundred different item types on one drive (creative), take the drive out and back in: counts unchanged.
