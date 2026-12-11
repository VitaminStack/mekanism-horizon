# Session w10-sideconfig-3: factory I/O panel, Tier Installer keeps side config, generator finding

Branch `claude/w10-sideconfig-3` (from `main` after Wave 9). TODO M05/M07.
State: **built; `cargo check`, `cargo test --lib` (543) and `validate_content.py` pass; not tested in game.** The menu JSONs were bumped by the same rule as the generator (`scripts/gen_resources.py`: factory `data_slots` + 11); the full generator chain was not rerun, the 36 factory JSONs are what it now writes.

## Files

| File | Change |
|---|---|
| `sideconfigs.rs` | The panel functions take the entry index (`click_at`, `draw_at`, `tooltip_for`, machine wrappers unchanged); `factory_menu_data`, `factory_button`, `eject_factory_items`. |
| `sideconfig.rs` | `factory_adapt` (a config as a factory takes it over); 1 test. |
| `factory.rs`, `factories.rs` | `Factory::data_side_config`/`data_slots`, the tick appends the side config entries; `upgraded` copies item/energy config (adapted) and strict input. 1 menu-file test. |
| `lib.rs`, `transporters.rs` | Draw, click, tooltip, button and the eject on factories; strict input also for factories. |
| `scripts/gen_resources.py`, 36 `*_factory.json` menus | `data_slots` + 11. |

## Upstream sources (Mekanism 26.3, `ae01d09`)

- `TileEntityFactory` side config, ejector (`TileComponentEjector.outputItems`) and `GuiSideConfiguration` (the panel); `ItemTierInstaller` / `TileEntityMekanism.parseUpgradeData` (the config component moves to the new block).
- **Generators:** `generators/.../TileEntityGenerator.java`: `getEnergySides()` fixed sides, `EnergyUtils.emit` in `onUpdateServer`, with a TODO "maybe make some generators have a side config/ejector component". There is no side config or auto-eject for generators upstream, so none was built; the port's fixed output sides already match this.

## What differs / not done

- Factory panel: same layout as the machines' (Item and Energy rows; a factory has no fluid or chemical config here); eject applies to items only.
- **Energy slot as an item side type: not done.** Machines would need the energy slot in the container's `inputs` and a hopper rule that takes energy items only; the data-pack energy conversions (redstone dust) are not known where `can_place_item` runs (no host), and it is unclear whether that hook also governs player clicks, so a wrong rule could block placing dust by hand. Factories have no energy slot.
- Real `_1`/`_2` types: not done (they change the layout, the panel and the meaning of saved ordinals for every machine).
- The factory's chemical tank still has no side config.

## In-game checklist

1. Open any factory: the "I/O" tab shows Item and Energy rows and the "Input" row; change a side, the hopper behaviour follows; reopen, restart: kept.
2. Item eject on: a factory with a chest to its Output side fills the chest every half second; off: nothing is ejected.
3. Strict input on with colours: a coloured transporter only delivers matching colours.
4. Place a machine with a custom side config, right-click it with a Tier Installer: the factory has the same sides (types it lacks became none or input).
5. Break and place a factory: the config, eject and strict input are kept.
