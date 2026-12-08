# Wave 5: nuclear chain, SPS and Antiprotonic Nucleosynthesizer (M10)

Branch `claude/w5-nuclear-chain-7de83d`. Built and type-checked (`cargo check`, 0 errors) against the local Horizon
source (`upstream/horizon`, GitLab `8a268c6`); the package pin is Nightly `11cd4438`. **Not tested in game.**

Content was imported from upstream Mekanism at the parity pin `ae01d09` (the shared checkout's HEAD is newer,
`5ec01ae1`, so `ae01d09` was extracted with `git archive` into `target/upstream-ae01d09` for the import; importing
from the newer HEAD changes unrelated lang texts and Generators models). Even from `ae01d09` the importer rewrites
the `mekanismgenerators` Advanced Solar and Wind Generator models and item definitions (normally fixed by
`import_generator_models.py`); those four files were restored with `git checkout`, so they are unchanged here.

## Files

| File | What |
|---|---|
| `scripts/gen_resources.py` | items `pellet_antimatter`, `pellet_plutonium`, `pellet_polonium`, `reprocessed_fissile_fragment` (rare); blocks `sps_casing`, `sps_port` (shell blocks with `formed`, the port also `active`, menus of 12 data slots), `supercharged_coil` (6-way `facing`, no block entity); `antiprotonic_nucleosynthesizer` in `CHEMICAL_MENUS` |
| `scripts/import_upstream.py` | `mekanism:nucleosynthesizing` in `MACHINE_RECIPES`; sound `tile.machine.antiprotonic_nucleosynthesizer` |
| content (generated) | block/item JSONs, menus, loot, models, textures, `c:pellets/{antimatter,plutonium,polonium}` tags, recipes listed below, `mekanism:structures/sps` tag members, the nucleosynthesizer sound |
| `native/.../recipe.rs` | `Nucleosynthesis` (`item_input`, `chemical_input`, `output`, `duration`, `per_tick_usage`) and its table |
| `native/.../machine.rs` | `Op::Nucleosynthesize`, the Nucleosynthesizer's table entry, `recipe_duration`, `supports` (upgrade kinds per machine) |
| `native/.../process.rs` | `nucleosynthesize` tick, tank filter, progress display; upgrades a machine does not support stay in the slot |
| `native/.../sps.rs` | new, Horizon-free (tests in `logic/energy`): shape validator, process, screen data |
| `native/.../spss.rs` | new: master NBT, port ticks (polonium in, antimatter out, coil energy), coil facing, screen, port mode button |
| `native/.../multiblock.rs`, `multiblocks.rs`, `lib.rs` | `Type::Sps` and its arms (one line each, after Fission); `mod sps; mod spss;`; the SPS Port in `acceptor` (cubes, cables and generators push energy into it) |
| `native/.../dictionary_tags.rs` | regenerated (`gen_dictionary_tags.py`): the new tags and members |
| `logic/energy/src/lib.rs` | includes `sps.rs` |

## The chain (all recipes upstream's, imported unchanged)

| Step | Machine | Recipe file | Values |
|---|---|---|---|
| Nuclear waste to plutonium | Isotopic Centrifuge | `processing/lategame/plutonium.json` (was already in) | 10 mB waste -> 1 mB plutonium |
| Nuclear waste to polonium | Solar Neutron Activator | `processing/lategame/polonium.json` (was already in) | 10 mB waste -> 1 mB polonium |
| Plutonium Pellet | Pressurized Reaction Chamber | `processing/lategame/plutonium_pellet/from_reaction.json` | fluorite dust + 1000 mB water + 1000 mB plutonium, 100 ticks -> pellet + 1000 mB spent nuclear waste |
| Polonium Pellet | Pressurized Reaction Chamber | `processing/lategame/polonium_pellet/from_reaction.json` | same with polonium |
| Reprocessed Fissile Fragment | Chemical Injection Chamber | `processing/uranium/reprocessing/from_plutonium.json` | `#c:pellets/plutonium` + 1 mB/t hydrogen chloride -> 4 fragments |
| Fissile fuel from fragments | Chemical Oxidizer | `processing/uranium/reprocessing/to_fuel.json` | 1 fragment -> 2000 mB fissile fuel |
| Polonium to antimatter | SPS | (multiblock, below) | 1000 mB polonium + 1,000,000,000 FE -> 1 mB antimatter |
| Antimatter Pellet | Chemical Crystallizer | `processing/lategame/antimatter_pellet/from_gas.json` | 1000 mB antimatter -> pellet |
| Antimatter from a pellet | Chemical Oxidizer | `processing/lategame/antimatter/from_pellet.json` (was already in) | pellet -> 1000 mB antimatter |
| Nucleosynthesizing | Antiprotonic Nucleosynthesizer | `nucleosynthesizing/*.json` (23) | e.g. coal + 4 mB antimatter, 1000 ticks -> diamond |

Crafting recipes that resolve now: `sps_casing`, `sps_port`, `antiprotonic_nucleosynthesizer`, and, through the new
`#c:pellets/*` tags, the Fusion Reactor Frame (`mekanismgenerators:reactor/frame`), the QIO drives Hyper-Dense,
Time-Dilating and Supermassive (already shipped, not craftable before).

## SPS (`SPSValidator`, `SPSMultiblockData`, `TileEntitySPSPort`)

- Shape: exactly 7 x 7 x 7. Each face follows `ALLOWED_GRID`: the 0 cells (cut corners) take anything (also an
  unloaded chunk), 1 cells must be SPS Casing, 2 cells casing or SPS Port. Inside: air or Supercharged Coils; every
  coil must sit right behind a port (`postcheck`), else "a coil is not connected to a port". Casings on cut corners
  are not part of the structure and form nothing themselves. The master is the lowest casing on a frame cell.
- Values (`GeneralConfig` "sps", `StorageConfig`): `inputPerAntimatter` 1000 mB polonium per mB antimatter, input
  tank 2 x 1000 = 2000 mB, `outputTankCapacity` 1000 mB, `energyPerInput` 1,000,000 FE per mB polonium,
  `spsPort` energy 1,000,000,000 FE per port.
- Process (`SPSMultiblockData.tick`/`process`), in `sps::Sps::tick`: the energy the coils delivered pays for
  polonium (fractions carried in `progress`); every 1000 mB processed adds 1 mB antimatter; nothing is processed if
  the antimatter would not fit; a tick that could finish the output stops there.
- Ports: tank 0 takes polonium (2000 mB), tank 1 stays empty for pipes. Input mode (`active=false`) empties tank 0
  into the SPS each tick; output mode (`active=true`, upstream's `sps_port_output` model) pushes antimatter into
  neighbouring blocks. A port with a coil behind it hands all its stored energy to the SPS each tick while the SPS
  can work (polonium in, room for antimatter).
- When the SPS forms, each coil's `facing` points from its port into the SPS.
- Screen (casing and port, 12 data entries, `sps::DATA_*`): polonium, antimatter, progress, process rate (mB/t),
  coil input (FE/t), coils, status; the port also its stored energy and the mode button (upstream: sneak right click).
- NBT on the master: `mekanism_mb_sps_input`, `_output`, `_processed`, `_progress`, `_received`, `_last_received`,
  `_last_processed`, `_coils`. A dissolved master keeps tanks and progress as a cache; a re-formed SPS adds the caches
  up to the tank sizes.

## Antiprotonic Nucleosynthesizer (`TileEntityAntiprotonicNucleosynthesizer`)

- Machine framework, `Op::Nucleosynthesize`: item input slot 0, output slot 1, antimatter tank 0 (`MAX_GAS` 10,000 mB,
  takes the chemicals its recipes use), energy slot, upgrade slots, redstone control, side config, sound.
- `UsageConfig.antiprotonicNucleosynthesizer` 15 FE/t, storage 60 FE (4 x usage); each recipe's `duration`
  (200 to 1250 ticks), `BASE_TICKS_REQUIRED` 400 when none runs. The chemical is used once at the end
  (`per_tick_usage` false in all 23 upstream recipes; true would take it every tick).
- Upgrades (`upgrade_support/nucleosynthesizer`): muffling only (XP containment is an item-only upgrade here); speed
  and energy upgrades stay in the upgrade slot.

## Gaps

- Supercharged Coil recipe (`supercharged_coil.json`) needs `mekanism:laser`, which the fusion/lasers session
  registers. After merging both, re-run `python -I scripts/import_upstream.py <ae01d09 checkout>` to import it.
- Portable QIO Dashboard: still not ported. It did not only lack polonium pellets: it needs the QIO dashboard
  window on an item (`docs/sessions/m08-qio.md`).
- SPS not ported: the kill zone (entities inside take `lastReceivedEnergy / 1000` damage), the lightning
  experiment and its advancement, the coil laser beams and orbit particles (`RenderSPS`), the `tile.machine.sps`
  sound, the comparator output, computer methods. No radiation release from the SPS's polonium when it is broken
  (the fission reactor does this for its waste).
- SPS ports take energy and polonium in either mode (Horizon's energy faces and fluid filter are per block type).
  The port mode is a screen button, not a sneak right click.
- SPS and coil block items have no `Rarity.EPIC`; the pellets' coloured names (`EnumColor`) are not ported.
- A coil placed into a finished shell forms the SPS on the members' next retry (up to 200 ticks), not at once.
  A coil added to an SPS that is already formed keeps its placed `facing` (up) until the SPS forms again.
- Nucleosynthesizer: no gas-item slot (`ChemicalInventorySlot`, filling the tank from a chemical tank item); the
  screen is the 176-wide machine screen, not upstream's wider one; no process-rate readout.

## In-game checklist

```
/give @s mekanism:pellet_polonium 64
/give @s mekanism:pellet_plutonium 16
/give @s mekanism:pellet_antimatter 4
/give @s mekanism:reprocessed_fissile_fragment 4
/give @s mekanism:sps_casing 128
/give @s mekanism:sps_port 4
/give @s mekanism:supercharged_coil 2
/give @s mekanism:antiprotonic_nucleosynthesizer
/give @s mekanism:creative_energy_cube
/give @s mekanism:debug_radioactive_source
```

1. Recipe book / crafting: SPS Casing (HDPE sheets + pellets), SPS Port, Antiprotonic Nucleosynthesizer, Fusion
   Reactor Frame, Hyper-Dense/Time-Dilating/Supermassive QIO drives can be crafted.
2. Chain: debug radioactive source -> Isotopic Centrifuge (plutonium) and Solar Neutron Activator (polonium) ->
   Pressurized Reaction Chamber with fluorite dust and water -> pellets and spent nuclear waste.
3. Plutonium pellet in the Chemical Injection Chamber with salt (hydrogen chloride) -> 4 fragments; fragment in the
   Chemical Oxidizer -> 2000 mB fissile fuel.
4. SPS: build 7 x 7 x 7 (corners cut as in Mekanism), two ports on faces, a coil inside behind each. The casing
   screen says formed; the coils turn toward their ports. Remove a port: the screen says not formed; a coil not
   behind a port keeps it from forming.
5. Polonium into an input port (Pressurized Tube), creative energy cube on the port with the coil: progress rises,
   1 mB antimatter per 1000 mB polonium (1e9 FE); switch the other port to output (screen button, model changes)
   and pipe antimatter into a chemical tank. A port without a coil keeps its energy.
6. Break and rebuild the SPS: tanks and progress survive; save and reload.
7. Antimatter into the Chemical Crystallizer (1000 mB -> pellet); pellet into the Oxidizer -> 1000 mB antimatter.
8. Nucleosynthesizer: antimatter by tube, coal in slot 0: diamond after 1000 ticks at 15 FE/t, 4 mB used at the
   end. Speed/energy upgrades are refused (stay in the slot), muffling works.
