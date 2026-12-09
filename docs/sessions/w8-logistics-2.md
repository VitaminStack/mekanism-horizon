# Session w8-logistics-2: transporter path cache, strict input colours, bin findings

Branch `claude/w8-logistics-2` (from `ccr-68279614-srx1tu`, the merged Wave 7 state). TODO M08.
State: **built; `cargo check`, `cargo test --lib` (510) and the `logic/energy` tests pass; not tested in game.**

## Files

| File | Change |
|---|---|
| `transporter.rs` | `PathCache` (keyed by start, link, entry side, origin, refusing inventory, round-robin target and stack colour), `route_cached`, `Link::volatile` (Diversion), `Graph::takes` (strict input), `advance` takes the cache. 4 tests. |
| `transporters.rs` | Per-dimension caches, `topology_changed`, `block_changed`; the tick takes its dimension's cache and puts it back unless the topology changed meanwhile; `World::takes` reads the machine's strict input. |
| `sideconfig.rs` | `Strict` (flag + six colours, NBT `mekanism_strict_input`, menu packing in 15-bit entries), `STRICT_LEN` 3 (`DATA_LEN` 11), the strict row's button ids and hit test, panel 70 high. 3 tests. |
| `sideconfigs.rs` | Menu data, click, draw (an "Input" row under the transmissions), tooltip and button for strict input. |
| `lib.rs` | `topology_changed` on level unload, chunk load/unload and `block_changed` when the block was replaced. |
| `scripts/gen_resources.py`, `content/mekanism/data/mekanism/horizon/menu/*.json` | `data_slots` + 3 for the 24 machine menus with a side config panel (`machine::tests::menu_files_match_the_table` checks it). |
| `bin.rs`, `docs/KNOWN_ISSUES.md` | Findings below. |

## Upstream sources (Mekanism 26.3, `ae01d09`)

- `util/TransporterUtils.canInsert` and `content/network/InventoryNetwork` (lines 83-84): with `ejector.hasStrictInput()`, an inventory side whose `getInputColor` is set and differs from the stack's colour refuses it. `network/to_server/configuration_update/PacketInputColor` (left = `TransporterUtils.increment`, right = `decrement`) and `PacketGuiInteract` (strict toggle): the clicks of the panel row.
- `content/transporter/PathfinderCache` / `TransporterPathfinder.getPath`: a cached path is reused while `checkPath` holds, and the cache is cleared when the network changes.
- `registries/MekanismBlockTypes.createBin`: `.without(AttributeParticleFX, AttributeSecurity, AttributeRedstone)`, no `withSideConfig`.

## What differs

- **Cache scope.** There is no `InventoryNetwork` object: each transporter is still its own block entity, so there is no per-network invalidation. One global generation counter clears every cache on any topology event of the world; a cache is rebuilt as stacks route again. Only the topology answer is cached (the search does not look at fullness; a full chest is handled by `refused`), so a cached route does not go stale through item flow. Diversion Transporters follow redstone and are never cached; the Network Reader and the Sorter's round-robin list (`destinations`) do not use the cache.
- **The cache is cold often:** chunk loads and unloads clear it (they carry no dimension), so while a player moves through new chunks it is cleared nearly every tick; it pays off in loaded, quiet areas. A machine turned by the Configurator also clears it (its strict input follows its facing); a facing change by other means (placing against a face) happens at placement, which replaces the block.
- **Merge note:** `data_slots` +3 in 24 menu JSONs and `sideconfig::DATA_LEN` 11: whoever merges with other waves that regenerate menus must rerun `gen_resources.py` and `cargo test --lib menu_files`.
- **Strict input is set on the I/O panel only**, for machines with a side config (not factories, not the Energy Cube); the Configuration Card does not copy it. The row shows on every machine panel that has at least one transmission row.
- Menu data grew by 3 entries per machine with a panel; the data is not saved, but the machine menu JSONs changed (`data_slots`).

## Bins (item 3), honest result

- Side configuration and redstone control: upstream's bin has neither, so the old note was wrong. Docs corrected, nothing to build.
- Items with components (enchantments, names): **not done.** The bin keeps an item id and a count; its clicks and drops use host calls by item id (`take_items`, `give_items`, the held `plain` flag, `item_from_snbt` for the drop). Horizon has `ItemStack::to_nbt/from_nbt` (needs a host) and a stack with components can sit in a slot, but a whole-stack bin needs a prototype slot, stack-based take/give and a drop that carries it, which the host calls the bin uses do not give. Left refused, as before.

## In-game checklist

1. Chest -> Logistical Transporter line (about 20 blocks) -> chest: items flow as before; break the end chest: items stop going there at once (cache cleared); place another: items reach it.
2. Change a transporter's side (sneak + Configurator) or colour: the route follows at once.
3. Open an Enrichment Chamber's I/O panel: a fifth row "Input": left click on a side button cycles its colour, right click goes back, the right-hand button toggles strict input (On/Off). Reopen the screen and restart: the state is kept.
4. Strict input on, colour red on the side facing a transporter: a red sorter or pulling transporter delivers into it, a colourless or blue one does not; a side with no colour takes any.
5. A Diversion Transporter on the route with a lever: the route switches with redstone.
6. Save and reload with items in transit: nothing lost or doubled (the cache is not saved).
