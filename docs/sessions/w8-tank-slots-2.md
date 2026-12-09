# Wave 8: tank item slots 2, side config, pair check, pipe ingress

Branch `claude/w8-tank-slots-2` (from the merged Wave 7 state). Upstream: Mekanism 26.3 `ae01d09a275377d697e466d54f9119dc809df32e`.
Status: built; `cargo check` and `cargo test --lib` (native crate, 511 tests) and `cargo test` in `logic/energy` pass at the Horizon pin `11cd4438`; `validate_content.py` OK; **not tested in game**.

## 1. More machines with tank item slots
Upstream slot lists (`tile/machine/*`):

| Machine | Tail slots here (tank) | Upstream |
|---|---|---|
| Rotary Condensentrator | chemical slot (0) -> output, output, fluid slot (1) -> output, output | `ChemicalInventorySlot.rotary`, output, `FluidInventorySlot.rotary`, output |
| Nutritional Liquifier | bucket drain (0) -> output, output | `FluidInventorySlot.drain`, output slot |
| Pigment Extractor | drain (0) | `ChemicalInventorySlot.drain` |
| Pigment Mixer | fill left, fill right, drain middle | fill, fill, drain |
| Painting Machine | fill (0) | `ChemicalInventorySlot.fill` |
| Solar Neutron Activator | fill (0), drain (1) | fill, drain (no energy slot, so the tail follows its own slot directly) |
| Pressurized Reaction Chamber | none | none: upstream has only input, output and energy slots (Wave 7's gap list was wrong) |

Files: `itemslots.rs` (roles `FluidDrain`, `ChemicalRotary`, `FluidRotary`; `Slot::out`/`to` = the slot an item moves on to; `fill_bucket`), `machine.rs` (tables, `tail_inputs`/`tail_outputs`/`item_outputs`), `process.rs` (`tank_slots` rewritten: Rotary mode picks fill or drain as `onUpdateServer`; a bucket goes to its output slot or replaces a lone bucket; a Rotary chemical item moves to the output slot when empty (fill) or full (drain); `hand_on`, `bucket_target`), `scripts/gen_resources.py` (`TAIL_SLOTS`, `TAIL_RESULTS`: Output slots are take-only `results`; the Activator's menu gets its two slots too).

Pigment items: pigments live in Chemical Tank items (any chemical), there are no separate pigment items. The Liquifier's filled bucket needs a world fluid with a bucket (`chemicals::fluid_bucket`): Nutritional Paste has one.

## 2. Side config and hoppers
`sideconfig::layout` (item): Input = the machine's input slot + tail fill slots; Output = its outputs + tail drain and output slots. `sideconfigs::machine_items`/`eject_items` and the container's `outputs` use `Machine::item_outputs()`: the machine's outputs and the tank item Output slots only. Drain slots take items in through a side but do not give them (their chemical item would leave half filled; upstream lets it go once full - gap). `process::container` lists fill and drain slots as hopper inputs. `legacy` (no saved config) stays as before: a machine whose only item slots are tank item slots (Infuser, Mixer, Separator, ...) has no legacy item faces. Shift-click: an empty bucket no longer lands in a recipe input of a machine with a bucket slot (`lib.rs` `menu_slot_rules`).

## 3. Infuser/Mixer pair check
`machine::pair_allows`: a chemical from an item may enter one input tank only if some recipe pairs it with what the other tank holds (any partner while it is empty), as `containsRecipe(type, otherTank.resource())`. `process::accepts_filling`. Pipes and tubes (the Horizon fluid path) still use the plain "some recipe uses it" check: `accepts` sees no other tank.

## 4. Pipe fluid ingress
`fluid_filter::Accepts` now gets the block position. `lib.rs accepts_fluid` for pipes and tubes calls `transmitters::network_refuses` -> `Networks::refuses(pos, fluid)`: the network of that member holds another fluid. Not checked (answer: allowed) when the registry is held by a network tick (`with_networks` only tries the lock, so no deadlock) or the pipe is in no network yet. Coordinate: worker C owns transporters only; `network.rs`/`transmitters.rs` pipes are otherwise untouched.

## Gaps
- No in-game test; slot positions are stand-ins (Rotary right slots at x 152 overlap the energy gauge edge).
- No `_1`/`_2` data types (the Infuser's left/right fills are both Input).
- Hoppers do not take a full chemical item out of a drain slot.
- Liquifier output slot for the food's container is not ported.
- The Washer's wrong-slurry blockage (`accepts` does not know the other tank) is unchanged; the position is now available for it.

## In-game checklist
1. Rotary: mode fluid->chemical: a filled bucket of the recipe fluid (`mekanism:hydrogen_bucket`, if the fluid has one in this build; else test with the chemical tank item only) in the fluid slot empties and the empty bucket lands in the output slot; a Basic Chemical Tank in the chemical slot fills with the chemical and moves to the output slot when full. Mode chemical->fluid: a tank with hydrogen empties into the gauge, an empty bucket fills.
2. Liquifier: empty bucket in the slot with 1,000+ mB paste in the tank gives a Nutritional Paste Bucket in the output slot.
3. Mixer: a pigment tank item in the left slot, then a pigment that has no recipe with it in the right slot: it stays in the slot.
4. Painting Machine: a pigment tank item in the fill slot fills the pigment gauge; Extractor drain slot fills a Chemical Tank.
5. Activator: fill and drain slots (outside daylight too).
6. Configurator: set the Washer's item side to Output/Input; a hopper above fills a bucket slot; a hopper below takes the empty bucket only.
7. Two pipe lines (water, lava) joined by an empty pipe: a bucket-dump or other mod pushing lava into the empty pipe of the water network is refused.
