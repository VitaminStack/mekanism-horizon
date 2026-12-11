# Session w9-sideconfig-2: upstream default layouts, side config on the item, card and strict input

Branch `claude/w9-sideconfig-2` (from `main` after PR #42). TODO M05/M07.
State: **built; `cargo check`, `cargo test --lib` (536) and the `logic/energy` tests pass; `validate_content.py` OK; not tested in game.** No menu data changed, so no generator run was needed.

## Files

| File | Change |
|---|---|
| `sideconfig.rs` | `Light`/`Spec`/`light` (upstream's `LightConfigInfo` layouts), `upstream(block, transmission)` (the `AttachedSideConfig` of 26 machine blocks), `adapt`, `default_config`. 3 tests. |
| `sideconfigs.rs` | `write_defaults`: writes the default of every transmission that has no saved config. |
| `lib.rs` | `place_block`: new machines get the defaults before the item's kept data is restored. |
| `persist.rs` | `mekanism_kept` also carries `mekanism_config_*` and `mekanism_strict_input`; 1 test. |
| `card.rs`, `cards.rs` | The card copies `mekanism_strict_input`; a paste clears the route cache. |
| `special_recipes.rs` | `CLEARABLE` gets `mekanism_strict_input`. |

## Upstream sources (Mekanism 26.3, `ae01d09`)

- `component/component/AttachedSideConfig.java`: the per-block configs (`ELECTRIC_MACHINE`, `EXTRA_MACHINE`, `ADVANCED_MACHINE[_INPUT_ONLY]`, `CRYSTALLIZER`, `DISSOLUTION`, `CHEMICAL_INFUSING`, `PIGMENT_MIXER`, `CHEMICAL_OUT_MACHINE`, `PAINTING`, `WASHER`, `SEPARATOR`, `CENTRIFUGE`, `SNA`, `LIQUIFIER`, `REACTION`, `ROTARY`) and `LightConfigInfo` (`MACHINE`: all input, right output, back energy; `EXTRA_MACHINE`: + bottom extra; `INPUT_ONLY`; `OUT_*`; `TWO_OUTPUT[_ITEM]`; `TWO_INPUT_*`; `without(.., TOP)`), with the eject flags.
- `registries/MekanismBlocks.java`: which block item carries which config (`MekanismDataComponents.SIDE_CONFIG`).

## What differs

- **Adaptation.** This port has one `Input` and one `Output` per transmission, so upstream's `Input1/2` map to `Input` and `Output1/2` to `Output`; `Extra` falls back to `Input` on a machine without a second slot; the item `Energy` side (the energy slot) has no equivalent and becomes `None`. `every_default_only_uses_supported_data_types` checks no default uses an unsupported type or ejects with no output side.
- Blocks upstream lists no layout for (and transmissions it omits) start with `legacy`, the Wave 4 behaviour.
- **A newly placed machine's items now go out on the right side, not the bottom** (and the other sides take input), as upstream; this is a visible change for new machines, old placed ones keep their config.
- A dropped machine keeps its configs only when it had saved ones; otherwise the next placement starts from the default.

## Factories (added after review)

- `sideconfig::factory_layout/factory_slots_of/factory_cycle/factory_legacy/factory_default`: a factory's `Input` reaches its input slots, `Output` its outputs and secondary outputs, `InputOutput` both, `Extra` the shared slot (the Combiner's extra input or the tank fill slot), energy is input only. Upstream sets this up in `TileEntityFactory` (`setupItemIOExtraConfig`/`setupItemIOConfig` over input, output and extra slots, an input-only energy config); the default is the base machine's `AttachedSideConfig` (`MekanismBlocks` gives each factory its machine's), adapted to those types. 2 tests (all 32 defaults only use supported types).
- Host: `sideconfigs::factory_items` (the same side gate as machines, generalised in `gated_items`), the energy gate, `takes_energy`, the Configurator's Configurate Items/Energy on factories, defaults on placement and kept on the item (the same NBT keys, no new byte layout). A factory without a saved config keeps its hopper faces (`factories::container`), so factories placed earlier behave as before.
- Not done for factories: the I/O panel on their screens (so no per-side buttons, no auto-eject toggle and no strict input colours), config for their chemical tank.

## Not done

- **Generators** still have static sides and their own ejection; they need the config component on those block entities.
- The energy slot as an item side type (needs a `can_place_item` rule for the energy slot, which today lives only in the menu rules) and real `_1`/`_2` data types (they would change `layout`, the panel and the saved ordinals' meaning for every machine).
- The item tooltip shows no side config.

## In-game checklist

1. Place an Enrichment Chamber: the I/O panel shows input on all sides except output right, energy input everywhere; a hopper above it fills the input, a hopper to its right (as seen from the front) takes the output.
2. Place a Chemical Infuser, an Electrolytic Separator, a Rotary Condensentrator: the panels match the table above; separator output tanks eject left and right.
3. Change a side, break the machine, place the item again: the side config, eject flags and strict input are back.
4. The Clear Configuration crafting recipe on such an item removes them.
5. Place an Elite Crushing Factory: the Configurator in Configurate Items mode shows the default (output right, input elsewhere); sneak + click cycles a side through the supported types; a hopper on that side follows (a side set to none takes and gives nothing). Energy mode: a side set to none takes no energy from cables. Place a factory from an older save: it keeps the old hopper faces until configured.
6. Configuration Card: sneak-use on a machine with strict input and colours, use on another of the same kind: strict input and colours are copied; from a machine without them they are cleared.
