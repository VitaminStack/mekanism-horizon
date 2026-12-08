# Wave 5: Fusion Reactor and lasers (M10, M12)

Status: built, compiles (local `cargo check` against the `8a268c6` SDK: 0 errors), host-free logic tested in
`logic/energy` (22 new tests), **not tested in game**.

## Files

| File | What |
| --- | --- |
| `native/mekanism_native/src/fusion.rs` | Host-free: structure check, plasma/case model, tanks, logic modes, screen data and buttons, tests. Included by `logic/energy`. |
| `native/mekanism_native/src/fusions.rs` | Horizon glue: controller NBT, Hohlraum slot, ports, logic adapter, Laser Focus Matrix, screens. |
| `native/mekanism_native/src/laser.rs` | Host-free: buffers, firing rules, damage, digging, amplifier thresholds/delay/redstone, screen data, tests. Included by `logic/energy`. |
| `native/mekanism_native/src/lasers.rs` | Horizon glue: beam (`level.clip`), entities (`entities_in`), digging (`destroy_block`), receptors, amplifier signal, tractor beam inventory, screens. |
| `multiblock.rs` | `Type::Fusion`. |
| `multiblocks.rs` | Fusion arms; `validate` uses `fusion::validate`; `screen` gets the block id; the controller's `active` follows formed. |
| `special.rs` | `Block::Laser(laser::Kind)`. |
| `lib.rs` | modules, `block_signal` (fusion logic adapter, amplifier level), six-way placement for lasers, Hohlraum-only controller slot, creative ignition click, block id to the multiblock screen. |
| `energy.rs` | The Laser accepts energy from Mekanism blocks (`give`). |
| `items.rs` | `chemical_fill` takes a capacity; a Hohlraum right-clicked on a tank with D-T fuel fills (10 mB). |
| `scripts/gen_resources.py` | Fusion frame and Laser Focus Matrix as barrel-template members with `formed` and a menu; `laser`, `laser_amplifier`, `laser_tractor_beam`; damage type `mekanism:laser`. |
| `scripts/import_generator_extras.py` | Fusion controller, port, logic adapter as shells (33 data slots); logic adapter gets `active`; the controller's slot is not a result slot. |
| `logic/energy/src/lib.rs` | includes `fusion.rs`, `laser.rs`. |

Content regenerated with `gen_resources.py`, `import_upstream.py upstream/mek-ae01d09`, `import_generator_extras.py`,
`gen_native_ids.py`. Imported: laser blockstates, models, textures, recipes (`mek_data` turned into `crafting_shaped`),
upstream damage type tags for `mekanism:laser`. Unrelated churn from the importer (fluid blockstates/models, wind and
advanced solar generator item models) was reverted.

## Values (upstream Mekanism 26.3, pinned `ae01d09`)

Lasers (`TileEntityBasicLaser`, `TileEntityLaser`, `TileEntityLaserAmplifier`, `TileEntityLaserTractorBeam`,
`GeneralConfig` 218-225, `UsageConfig` 93, `StorageConfig` 20-23):
- Laser: 20 FE/t (`usage.laser`), buffer 80 FE (4 x usage); fires only with a whole shot in the buffer.
- Amplifier and Tractor Beam: buffer 5,000,000 FE, filled only by lasers (`notExternal`).
- Range 64; beam from 0.501 in front of the block; `ClipContext.Block.OUTLINE`, no fluids.
- Beam box widened by `min(energy / 20 / 10, 0.6) / 2` across the beam; entities sorted by distance.
- Damage `energy / 2,500`, set on fire for the same number of ticks unless fire immune; the energy a hit used is
  `2,500 x damage`; damage type `mekanism:laser` (exhaustion 0.1).
- Digging: progress += remaining energy; breaks at `hardness x 100,000`; hardness < 0 is never dug; progress resets on
  a new target or when not firing.
- Receptors take all remaining energy: amplifier, tractor beam (stored up to capacity), Laser Focus Matrix.
- Amplifier: min/max thresholds (fires its buffer clamped to them), delay (one shot every `delay + 1` ticks), redstone
  control (Disabled/High/Low/Pulse), output Off/Entity Detection (15 while an entity is in the beam)/Energy Contents
  (`redstoneLevelFromContents`).
- Tractor beam: fires its whole buffer; 27 output slots; drops of dug blocks and hit item entities go in; what does
  not fit drops two blocks in front of it.

Fusion Reactor (`FusionReactorValidator`, `FusionReactorMultiblockData`, `FusionReactorCache`,
`TileEntityFusionReactorLogicAdapter`, `TileEntityLaserFocusMatrix`, `GeneratorsConfig` 82-87 and 195-212,
`HeatUtils`):
- Burn temperature 1e8 K; plasma heat capacity 100; case heat capacity 1; plasma-case conductivity 0.2.
- Energy per D-T fuel 1e7; thermocouple efficiency 0.05; casing thermal conductivity 0.1; water heating ratio 0.3.
- Tanks: deuterium, tritium, D-T fuel 1,000 mB each; energy 1e9 FE; water 1,000,000 and steam 100,000,000 per unit
  of injection rate. Injection rate 2 by default, 0..98, kept even.
- Hohlraum: holds 10 mB of D-T fuel; a full one in the controller's slot ignites a plasma at or above 1e8 K and is
  used up.
- Laser energy heats the plasma by `energy / 100`, ten times that while not burning. A creative player's right click
  on the Laser Focus Matrix sets the plasma to 1e9 K.
- Steam efficiency 0.2, water enthalpy (`HeatUtils.getWaterThermalEnthalpy`); passive energy = 5 % of the heat the
  casing gives to the air.
- Logic adapter: Disabled, Ready (plasma at ignition temperature), Capacity (plasma at its maximum), Depleted (no
  fuel and not enough deuterium/tritium for one injection), plus the active-cooling assumption.

## Structure

Fixed 5 x 5 x 5. On every face the grid
```
. . F . .
. F C F .
F C C C F
. F C F .
. . F . .
```
F = Fusion Reactor Frame, C = any reactor casing (frame, Reactor Glass, Port, Logic Adapter, Laser Focus Matrix),
. = ignored (any block). The controller stands in the middle of the top face and nowhere else. The 3 x 3 x 3 inside
is air. The controller is the master and holds the reactor state (`mekanism_mb_fusion_*`).

## Ports, logic adapter, screens

- Port: five tanks: deuterium (0), tritium (1), D-T fuel (2), water (3) in, an empty output tank (4) for pipes. Block
  state `active` false = input (tanks empty into the reactor each tick), true = output (steam is pushed into the
  blocks beside it, energy refills the port's 10 MFE buffer and is offered to Mekanism blocks beside it). The screen's
  "Port" button flips it (upstream: Configurator).
- Logic adapter: mode and cooling buttons; emits 15 on every side while its mode is met (block state `active`).
- Screens (every member): status, plasma and case temperature, ignition temperatures, energy, production, fuel tanks,
  water and steam, Hohlraum; injection rate buttons -10/-2/+2/+10. The controller shows its Hohlraum slot.
- Laser Amplifier screen: energy, min/max (x10 and /10 buttons, as the text field's digits), delay (+/-), firing,
  output mode and redstone control buttons. Tractor Beam screen: its 27 slots.

## Gaps / own choices

- The beam is not drawn (no `LaserParticleData`); `active` shows the laser fires.
- A dug block breaks with a netherite pickaxe as the tool; upstream uses a fully charged Atomic Disassembler. TNT is
  broken, not lit. Shields do not block the beam; invulnerable entities are not checked (a failed hurt uses no energy).
- Horizon energy faces are per block type: the Laser takes energy on every side; the port's energy buffer can be
  pulled by cables in input mode too (it is only refilled in output mode).
- The port's mode is a screen button, not a Configurator click.
- Merging two reactor caches takes the higher casing heat (upstream keeps one heat capacitor per cache).
- The Hohlraum is filled by right click on a tank holding D-T fuel (upstream: a chemical tank's item slot), 10 mB at
  once; no fill-rate limit (`hohlraumFillRate` 1 mB/t is unused).
- No GUI graphs or heat/fuel tabs: text lines. No computer methods.
- The Fusion Reactor Frame recipe needs `#c:pellets/polonium` (parallel session, M07).
- Laser ignition is as hard as upstream's values make it: before burning the plasma gains `energy / 10` K per FE,
  so 1e8 K needs about 1e9 FE in a short time (it loses 0.2 % of its excess per tick), i.e. many full amplifiers
  (5 MFE each) firing at once. Values checked against `StorageConfig`, `UsageConfig` and
  `FusionReactorMultiblockData.addTemperatureFromEnergyInput`; in practice the creative click is the test path.
- The direct `mod_api` calls in `lasers.rs` (`level.clip`, `entities_in`, `item_entity`, `discard`, `fire_immune`,
  `set_remaining_fire_ticks`, `HostBlockStates::destroy_speed`, `level.pop_resource`) and `ScreenEvent.block` in
  `lib.rs` were checked against the `8a268c6` SDK only, not the pinned Nightly `11cd443`.

## Review fix (Wave 5 review)

The Laser Amplifier's signal table (`lasers.rs` `SIGNALS`) and the fusion logic adapters' emit set (`fusions.rs`
`EMITTING`) were keyed by position only and cleared only on a player's break. Now both are keyed by dimension and
position, and `lib.rs` `block_changed` drops the entry whenever the block at that place changes (break, explosion,
`/setblock`, replacement). Before, an amplifier at P in the Overworld made an active block at P in the Nether emit,
and a blown-up amplifier or adapter left a stale entry. (`fissions.rs` `EMITTING` has the same pattern; not changed
here.)

## In-game checklist

1. Craft or give `mekanism:laser`, `laser_amplifier`, `laser_tractor_beam`; place facing each of the six ways. A
   right click on a Laser opens nothing (no screen upstream either).
2. Power a Laser with cables: `active` while firing; it digs stone in ~7,500 ticks (150,000 FE at 20 FE/t); bedrock
   never; a mob in the beam takes damage and burns.
3. Laser into an amplifier: the amplifier fills; set min/max/delay on its screen; redstone control High stops it
   without a signal; output Entity Detection gives 15 while a mob stands in its beam, Energy Contents follows the
   buffer.
4. Amplifier into a tractor beam aimed at a block: drops land in the tractor beam's slots; dropped items in the beam
   are taken; a hopper below pulls them out.
5. Build the 5 x 5 x 5 reactor (frames on the grid, controller top middle, ports/adapter/glass/matrix on casing
   places): all members show `formed`, the controller lights up (`active`).
6. Fill a Hohlraum on a tank with D-T fuel (10 mB), put it into the controller's slot; only a Hohlraum fits.
7. Fill ports with deuterium and tritium (pipes); rate buttons change the injection rate (even).
8. Heat with lasers into the Laser Focus Matrix (or creative right click): at 1e8 K the Hohlraum is used up and the
   reactor burns; energy rises; a port in output mode feeds a cube.
9. Pipe water into a port: steam comes out of an output-mode port.
10. Logic adapter: Ready/Capacity/Depleted give redstone at the right times; breaking it or the reactor stops it.
11. Save, reload: plasma, tanks, rate, amplifier settings and tractor beam contents stay.
12. Break a frame: the reactor dissolves; rebuild: the state comes back.
