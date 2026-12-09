# Wave 7: Chemical upgrade, machine items keep their contents, shift-click (branch `claude/w7-upgrades-persist`)

Built, `cargo check` and `cargo test --lib` run locally on Linux against the pinned SDK (Horizon `11cd4438`, cloned to `/tmp/horizon`, symlinked as `native/mekanism_native/.horizon/sdk/api`, not committed): 485 tests pass. **Not tested in game.**

## Files
- `native/mekanism_native/src/upgrade.rs`: `Upgrade::Chemical` (index 3, max 8), `Installed` = 4 entries, `gas_per_tick_mean`, `base_usage`, `constant_use`, `inverse_poisson` (+ tests).
- `process.rs`: per-tick chemical multiplier (`chemical_multiplier`), `mekanism_upgrade_chemical` and `mekanism_used_so_far` NBT, upgrade buttons only for supported kinds.
- `machine.rs`: `supports(Chemical)`, `advanced()`, `DATA_EXTRA` 5, 17 px button stride (4 buttons fit the 176 px screen).
- `persist.rs` (new) + `lib.rs` (`break_block`, `loot_drops`, `place_block`, `tooltip`): items keep and restore state.
- `lib.rs` `MachineMenu`: slot rules for shift-click.
- `scripts/gen_resources.py`: machine menus get 5 (was 4) extra data entries; the menu JSONs are regenerated.

## Values (upstream Mekanism 26.3, commit ae01d09)
- Upgrade maxima: `MekanismDatapackRegistries` / `data/mekanism/mekanism/upgrade/*.json`: chemical 8, anchor 1, filter 1, stone_generator 1, xp_containment 1.
- Who takes chemical: `AttributeUpgradeSupport.DEFAULT_ADVANCED_MACHINE_UPGRADES` (tag `upgrade_support/default_advanced_machine` = default machine + chemical): Purification Chamber, Chemical Injection Chamber, Chemical Dissolution Chamber (`MekanismBlockTypes`).
- Formulas: `UpgradeUtils.getGasPerTickMeanMultiplier` (`10^(2*speed/8 - chemical/8)`), `getBaseUsage` (`round(def * 10^((speed - chemical)/8))`, `def` without chemical support), `ChemicalUsageMultiplier.constantUse` (`api/recipes/cache/ItemStackConstantChemicalToObjectCachedRecipe.java`), `StatUtils.inversePoisson`.
- Advanced machines use `inversePoisson(mean)` per tick (`randomizedConsumption` default true: `UsageConfig`, `TileEntityPurificationChamber`, `...InjectionChamber`, `...DissolutionChamber`); the other per-tick users (Osmium Compressor, Metallurgic Infuser) use `constantUse` with `baseTotalUsage = base ticks`, so a speed upgrade no longer lowers the total chemical per operation (before this the per-tick use was fixed at the recipe amount, i.e. less chemical per operation with speed). `usedSoFar` is `mekanism_used_so_far`.
- Not modelled: the config switch (`randomizedConsumption` is treated as true).

## Machine items keep their contents
Kept NBT entries (`persist.rs`, in `mekanism_kept` of the item's custom data): `energy`, chemical buffer (`mekanism_infuse`, `_type`), `fluids`, redstone mode, Rotary mode, `mekanism_used_so_far`, all four upgrade counters. Written back on placement; tooltip shows energy and upgrades. Works for machines and factories (`Kind::Machine | Kind::Factory`). Items in slots are dropped by the game as before.

## Shift-click
Horizon routes a shift-click in a mod menu over the slots' `may_place` (ChestMenu style); the mod API at the pin has no quick-move hook. The machine's own slots now refuse upgrade items and energy items (Tablet, cubes, charged gear), so shift-click reaches the energy slot and the upgrade input (on machines with tank item slots also chemical tanks/buckets, which belong to B's tail slots); the upgrade input only takes kinds the machine supports.

## Gaps
- Anchor, Filter, Stone Generator: upstream only for the Digital Miner (anchor, stone generator, xp), the anchor-only blocks (`upgrade_support/anchor_only`, e.g. Teleporter) and Electric Pump (filter, heavy water). Neither has upgrade slots here (`miner.rs`, `pump.rs`), so they stay items. Not started: needs menu slots, data layout and block-entity NBT per block.
- XP containment: upstream 26.3 (`upgrade_support/default_machine` = simple + muffling + xp_containment; `TileEntityRecipeMachine` pops recipe XP) lets every recipe machine take it, but recipe experience is not modelled here, so it has no effect.
- Factories have no upgrades at all here (`factories.rs` ignores them); a machine turned into a factory with a Tier Installer gets its installed upgrades back as dropped items (`factories.rs` `install`).
- Only player breaks snapshot the contents (`break_block`); explosions and other removals drop the bare item and lose upgrades/energy.
- The item tooltip shows energy and upgrades, not the stored chemical/fluid.
- Hoppers still do not reach the energy/upgrade slots (`ModContainer.faces`).
- Side config is not on the item (separate item in KNOWN_ISSUES).
- A recipe whose per-tick chemical exceeds the buffer (speed 8 mean 100 against a 210 mB buffer, Poisson up to 300) can stall a tick, as upstream.

## In-game checklist
1. Purification Chamber: insert Chemical upgrades (up to 8), the Chemical button `C<n>` shows the count; click takes one out. A Crusher shows no Chemical button and refuses the item.
2. Compare oxygen use per operation with 0 and 8 chemical upgrades (8: ten times less at the same speed).
3. Break a machine with upgrades, energy and oxygen: the item tooltip lists them; placed again they are back (also a factory).
4. Shift-click an Energy Tablet and an upgrade from the inventory into a machine: they land in the energy and upgrade slots, not in the input.
5. Speed x8 Osmium Compressor still finishes operations and uses the same total chemical per operation.
