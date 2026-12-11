# Wave 9: Digital Miner closer to upstream (branch `claude/w9-digital-miner`)

Built; `cargo check` and `cargo test --lib` (535 tests) run locally against the pinned SDK, `validate_content.py` OK. **Not tested in game.** Upstream: Mekanism 26.3 `ae01d09`.

## Built
- **Replace target** (`TileEntityDigitalMiner.getReplace` / `setReplace`, `MinerFilter.replaceTarget`, `requiresReplacement`): slot 39 holds the block item the mined block is replaced with. Source order as upstream: a stack in the miner's main slots, then the Stone Generator upgrade (cobblestone or stone only), (upstream's third source, an inventory above with auto-pull, is not ported). With "Replace needed" (`requiresReplacement`) a block whose replacement is unavailable stays in the queue and nothing is mined; otherwise it is mined without replacement. Difference: one target for all filters (upstream has one per filter; Horizon filters here are plain item slots).
- **Stone Generator upgrade** (`UpgradeIds.STONE_GENERATOR`, max 1, tag `upgrade_support/digital_miner`): `upgrade::Upgrade::StoneGenerator`, key `mekanism_upgrade_stone_generator`, taken by the Miner only.
- **Mod id filter** (`MinerModIDFilter`): the "By mod" toggle makes the item filter slots match any block of the item's namespace (`miner::filter_matches`). Item filters stay exact-block otherwise (`MinerItemStackFilter`), tag filter as before.
- **Redstone control** (`IRedstoneControl`): button `RS:x` cycles Disabled/High/Low/Pulse, the machines' keys `mekanism_redstone` / `mekanism_powered`; it gates the mining step, not the search.
- **Energy slot** (`EnergyInventorySlot`): slot 38 on the Miner at (148, 20); slot 3 on the Electric Pump and Fluidic Plenisher at (136, 62). Slot rules in `UpgradeMenu` (energy items only; the other slots turn energy items and upgrades away so shift-click reaches it).
- Layout: upgrade buttons are 18 px wide now (four kinds); menu JSON: Miner 40 slots / 17 data entries, pumps 4 slots (`gen_resources.py`, menu JSONs regenerated; the rest of the generator chain does not touch menus and was not run).

## Not built (and why)
- **Hoppers/side access to upgrade slots:** upstream does not expose them either (`TileComponentUpgrade.getSlots` only serves save/load); the Miner's main slots reach hoppers as before. The pumps' fluid item slots (upstream input/output at (28,20)/(28,51)) are not ported (fluid items, see KNOWN_ISSUES "fluid item slots"), so there is no pump output slot to open.
- **Saved search state:** upstream saves the `State`, the mining delay and the running flag (`loadAdditional`: a SEARCHING state is treated as finished so the search starts again on the first tick). Here the running flag is saved and a loaded running miner searches again; the search state and mining delay are not saved (an unverified small difference: the delay restarts at 0). Per the advisor, upstream also keeps `oresToMine` (a BitSet per chunk) with the miner's data; here the queue is rebuilt by the new search instead. Not ported: saving the queue.
- Per-filter replace targets / enable toggles / filter screens, NBT filters, XP containment (no XP here), pull from the inventory above, side configuration, a miner buffer that follows the use.

## In-game checklist
1. Put cobblestone into the replace slot and a Stone Generator upgrade into the upgrade slot: with an inverted miner, mined blocks are replaced with cobblestone; without the upgrade the cobblestone in the main slots is used up, then (with "Replace needed") mining stops, without it mining goes on unreplaced.
2. "By mod": a `minecraft:stone` filter mines granite and dirt too (namespace `minecraft`).
3. RS button: High mines only with redstone power, Low only without, Pulse once per rising edge.
4. An Energy Tablet in the energy slot charges the miner / pump / plenisher; shift-click from the inventory lands there.

## Review notes (advisor)
- The replace slot takes block items only (`UpgradeMenu.replace`, `Host::default_state`).
- The Miner/pump/plenisher energy slots use `heaters::charge`: only items that hold energy charge them; the machines' redstone/redstone-block energy conversion (Wave 8) is not available there.
- `UpgradeMenu` turns energy items away from the slots before the upgrade input, the Miner's 27 main slots included (so a shift-click reaches the energy slot); a player cannot park a charged tablet or cube in the main slots. Unverified whether upstream's main slots allow it.
- Merge order: the sideconfig branch (`w9-sideconfig-2`) first; the Miner/pump hopper faces can move onto its non-machine API later.
