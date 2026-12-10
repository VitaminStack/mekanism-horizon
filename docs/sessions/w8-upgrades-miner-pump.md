# Wave 8: upgrades for the Digital Miner, Electric Pump, Fluidic Plenisher and factories (branch `claude/w8-upgrades-miner-pump`)

Built; `cargo check` and `cargo test --lib` (512 tests) run locally on Linux against the pinned SDK (`11cd4438`), `validate_content.py` OK. **Not tested in game.** Upstream: Mekanism 26.3 `ae01d09`.

## What is built
| Block | Kinds (max) | Effect | Upstream source |
|---|---|---|---|
| Digital Miner | Speed 8, Energy 8, Anchor 1 | ticks per mine `getTicks(80)`; use `getEnergyPerTick(40)` then silk/radius/height factors; anchor = chunk tickets of the miner's chunk and the target chunk | `TileEntityDigitalMiner.recalculateUpgrades`, `MinerEnergyContainer.calculateEnergyPerTick`, `TileEntityDigitalMiner.getChunkSet`, tag `upgrade_support/digital_miner` |
| Electric Pump | Speed 8, Energy 8, Filter 1 | ticks `getTicks(19)`, use `getEnergyPerTick(2)`; a water source gives 10 mB heavy water (`heavyWaterAmount` = bucket/100), room check by `estimateIncrementAmount` | `TileEntityElectricPump` (`getOutput`, `suck`, `recalculateUpgrades`), `GeneralConfig.pumpHeavyWaterAmount`, tag `electric_pump` |
| Fluidic Plenisher | Speed 8, Energy 8 | ticks `getTicks(20)`, use | `TileEntityFluidicPlenisher` (`recalculateUpgrades`), `MekanismBlockTypes.FLUIDIC_PLENISHER` `.with(AttributeUpgradeSupport.SIMPLE_MACHINE_UPGRADES)` (tag `upgrade_support/simple_machine` = energy, speed; no datagen tag of its own) |
| Factories (32) | Speed, Energy, Muffling, Chemical on purifying/injecting | as the base machine (`MachineEntry.upgraded`); per-tick chemical per process as on the machines (Poisson on purifying/injecting, constant use on compressing/infusing, `usedSoFar` per process in `mekanism_factory_used`) | `TileEntityFactory`, `TileEntityItemStackChemicalToItemStackFactory`, `Factory` attribute |

Slots and screens: Miner slots 36/37 under the filters (screen 288 -> 308 high), pumps slots 1/2 (slot 0 is the hidden placeholder) at (136, 18/40), factories after the last work slot (screens +22 high). The upgrade buttons `S2 E0 A1` show the count and take one out on click, as on the machines. Shared code: `upgradehost.rs` (install and uninstall, used by `process.rs` too), `lib.rs` `UpgradeMenu` (slot rules: the upgrade slot takes the block's kinds, the other slots refuse upgrade items so a shift-click reaches it).

NBT: the machines' keys (`upgrade::KEYS`, `mekanism_upgrade_anchor`, `mekanism_upgrade_filter`). Menu data: Miner +3 (`DATA_UPGRADES`), pumps +capacity, usage, 3 upgrades, factories +capacity, 4 upgrades (`gen_resources.py` writes the menu JSONs).

Energy: Horizon's buffer is one size per block type. The pump/plenisher/factory buffers are declared with the most any upgrades allow (`pump::max_capacity`, `Factory::max_capacity`) and the tick clamps to the upgraded capacity as the machines do. The Miner keeps its 100,000 FE buffer and clamps its use to it (speed 8 on a silk-touch 32-radius miner would need more; upstream's buffer follows the use).

## Anchor
`stabilizers::sync` (the stabilizer's ticket code) is shared: wanted chunks = the miner's chunk (+ the chunk of the next block to mine while running); released when the upgrade is taken out, and by `block_changed` / `server_tick` when the miner is removed. `allowChunkloading` is taken as true (no config).

## Tier Installer and items
- Machine -> factory: installed upgrades the target supports go into the factory (same base machine: all of them); items in the machine's energy, upgrade and tank slots come back as dropped items (they were destroyed before). Factory -> factory: upgrade slots move to the new factory.
- Persist (`persist.rs`) now also covers the Digital Miner and pumps (all six upgrade keys).
- Non-player removal: `loot_drops` reads the entity if no break snapshot exists. Horizon's explosion code rolls the loot while the block entity is still in the world (`horizon-client/.../entities/explosion.rs`: `native_block_loot` before removal); only the item of that very block takes the data.

## Gaps
- Stone Generator: upstream uses it only for the miner's replace targets (`getReplace`); replace targets are not ported, so the item does nothing. XP Containment: upstream recipe machines and the miner store XP; no recipe experience here.
- Anchor-only blocks (`upgrade_support/anchor_only`, e.g. Teleporter) have no upgrade slot.
- The Miner and pumps have no energy slot (energy via cables only, as before); no sided I/O for the new slots; hoppers do not reach them.
- Miner use clamped to the buffer (above).
- `Upgrade::Anchor/Filter` are not part of a machine's `Installed` array (kept in separate keys only on the Miner and pump).

## In-game checklist
1. Digital Miner: put Speed upgrades in, the Speed count shows and one block is mined every 80 / 10^(n/8) ticks; Energy lowers the use; an Anchor upgrade keeps the miner's chunk loaded when you walk away (and the mined chunk), taking it out releases it.
2. Electric Pump: Filter on water gives heavy water 10 mB per operation; speed shortens the 19-tick interval; the energy bar shows the upgraded capacity.
3. Plenisher: Speed shortens the 20-tick step.
4. Any factory: put Speed/Energy/Muffling in; chemical in a purifying/injecting factory; the sound stops with muffling; progress bars still fill correctly with speed.
5. Tier Installer on a machine with upgrades and items in its upgrade/energy slot: the factory has the upgrades, the slot items drop.
6. Break each block (also by explosion): the item keeps upgrades and energy; place it again.
7. Shift-click an upgrade from the inventory into each of these screens: it lands in the upgrade slot.

- Radioactive contents are not kept on the item (`persist::collect_of`): they leave as a radiation source on removal.
