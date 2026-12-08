# M10 Radiation: radiation system, Radioactive Waste Barrel, Dosimeter, Geiger Counter, Hazmat Suit

Branch `claude/m10-radiation-524a95`. Status: the rules are checked by unit tests (`cargo test --manifest-path logic/energy/Cargo.toml`), the content is validated (`python scripts/validate_content.py`), parity has no regressions (`python scripts/parity.py --check`). **Untested in game.** The host code (`radiations.rs`, the lines in `lib.rs`) was written against the hook and host signatures generated from the pinned Horizon source (`fdc87ae`, `native-hooks.json` and `horizon-mod-api-gen`); see "Compile check" below for what was compiled.

TODO.md is not ticked: M10 "Radiation system, Radioactive Waste Barrel, Dosimeter, Hazmat" and M11 "Hazmat Suit", "Geiger Counter, Dosimeter" wait for the in-game test.

## Files

| File | What |
|---|---|
| `native/mekanism_native/api/src/radiation.rs` | Horizon-free rules and values, with tests (included by `logic/energy/src/lib.rs`) |
| `native/mekanism_native/api/src/radiations.rs` | Host side: world state and its file, player exposure and effects, items, barrel, break dump, debug source |
| `native/mekanism_native/api/src/lib.rs` | Additive only: `mod radiation; mod radiations;`, `Kind::Radiation`, one arm per hook, `server_tick` and `player_died` |
| `scripts/gen_resources.py` | Block "radiation (M10)": items, barrel, damage type and its tags, debug source |
| `scripts/import_upstream.py` | Block "M10": the `mekanism:hazmat` equipment asset and its textures, lang keys `RADIATION_LANG` |
| `content/mekanism/...` | Generated: item/block definitions, models, textures, recipes (7, all from upstream), names, tags |

## Values and sources (Mekanism 26.3)

| What | Value | Source |
|---|---|---|
| Baseline level and lowest dose | 100 nSv/h | `RadiationManager.BASELINE` |
| A source is gone below | 10 uSv/h | `RadiationManager.MIN_MAGNITUDE` |
| Source and dose decay | x 0.9995 per decay, about once a second (1 in 20 per tick) | `GeneralConfig` `sourceDecayRate`, `targetDecayRate`; `RadiationManager.onTickPre`, `PlayerExposure` |
| Reach of a source | 5 chunks (80 blocks) | `GeneralConfig.chunkCheckRadius` |
| Level at a block | baseline + sum of magnitude / max(1, distance²) | `RadiationLevelData`, `RadiationUtil.computeExposure` |
| Dose per exposure step | level / 3600 x (1 - min(1, shielding)), once a second on average | `PlayerExposure.updateEntityRadiation`, `RadiationManager.radiate(entity)` |
| Effects | severity = log scale 10 uSv to 100 Sv; felt when severity > 0.1 + r x 0.9; strength max(1, ln(1 + dose)); hurt on a coin flip; food exhaustion = strength | `RadiationEntity.update`, `RadiationScale.getScaledDoseSeverity`, `negativeEffectsMinSeverity` 0.1 |
| Death | dose back to the baseline | `MekanismAttachmentTypes.RADIATION` (no copy on death) |
| Radioactivity per mB | nuclear waste and spent nuclear waste 0.01, plutonium 0.02, polonium 0.05 Sv/h | data map `chemical_attribute_radioactivity.json` |
| Breaking a block with radioactive chemicals | a source of radioactivity x mB at the block; the drop loses them; creative tanks keep theirs | `TileEntityMekanism.preRemoveSideEffects`, `ChemicalContainerType`, `TileEntityChemicalTank.shouldDumpRadiation` |
| Hazmat shielding | mask 0.25, gown 0.4, pants 0.2, boots 0.15 (all four: 1.0) | `ItemHazmatSuitArmor.getShieldingByArmor` |
| Waste barrel | 512,000 mB, radioactive chemicals only, top and bottom, -1 mB every 20 ticks except plutonium and polonium; active: pushes into the block below | `GeneralConfig` `wasteBarrel*`, `StackedWasteBarrel`, tag `waste_barrel_decay_blacklist`, `TileEntityRadioactiveWasteBarrel` |
| Scale and colours | NONE < 10 uSv/h < LOW < 1 mSv/h < MEDIUM < 100 mSv/h < ELEVATED < 10 Sv/h < HIGH < 100 Sv/h < EXTREME | `RadiationScale`, `EnumColor` |
| Readouts | "Radiation Exposure: 100.000 nSv/h", "Time to Decay: 1h 5m" | `ItemDosimeter`, `ItemGeigerCounter`, `UnitDisplayUtils`, `TextUtils.getHoursMinutes` |
| Damage type | `mekanism:radiation`, bypasses armour, effects and enchantments | datagen `damage_type/radiation.json` and tags |

## How it works here

- **World state**: sources per dimension and the players' doses in `<world>/mekanism_horizon/radiation.txt`, written when the world saves (as the frequencies, `teleporters.rs`). A crash loses the changes since the last save.
- **Sources decay** in `server_tick` (start of a running tick), **players** in `player_tick`. Creative and spectator players get no dose, but theirs decays.
- **Dosimeter** (right click): your dose. **Geiger Counter** (right click): the level where you stand. Both pass while sneaking, as upstream.
- **Waste barrel**: no menu. Sneak + right click: what it holds. Sneak + right click with the Configurator: output on/off (the block below gets everything it takes, through its top). Pipes/tubes fill it from top or bottom.
- **Debug Radioactive Source** (`mekanism:debug_radioactive_source`, not in Mekanism): pushes 1000 mB nuclear waste per tick into neighbouring tanks, because nothing here makes a radioactive chemical yet (no fission reactor).

## Gaps (nothing faked)

1. **Mobs have no dose** and the Dosimeter only reads yourself (Mekanism also reads a clicked mob). Horizon keeps no mod data per mob; [HORIZON_REQUESTS.md](../HORIZON_REQUESTS.md) #7.
2. ~~**Only player breaks let radiation out**~~: since Wave 4 the release runs in `pre_remove_side_effects` for any removal (explosions, `/setblock`, player breaks), see `docs/sessions/w4-bow-tnt-hooks.md`. Pistons are untested (vanilla does not push block entities).
3. **Pipe and tube networks** dump nothing when their contents are lost (`ChemicalNetwork` dump). A broken block dumps what its own NBT `fluids` list holds; whether a tube keeps its share there is unverified.
4. **No HUD overlay, Geiger clicking sound, radiation particles or Geiger item model by level.** All feasible later (sounds `item.geiger_*` via `play_sound`, model states via `item_model_property`; the models `geiger_counter_0` to `_5` are imported), not built. Upstream's Geiger item definition selects by `mekanism:client_radiation`, unknown to Horizon, so `gen_resources.py` writes a plain one.
5. **Reach is a square** of 80 blocks in x and z, all heights; upstream indexes sources by chunk cuboids. Same result within the reach, small difference at its corners.
6. **Waste barrel**: no stacking overflow into the barrel above (`StackedWasteBarrel`), no comparator output, no custom shape, no anti tick-accelerator guard; the `active` light state is not shown. Its drop is the empty barrel (radioactive contents are let out when it breaks, as upstream).
7. **No `/mekanism radiation` command, no advancements, no MekaSuit units** (Geiger, Dosimeter, radiation shielding), no Curios slots, no radiation config.
8. **Hazmat Suit**: equippable with upstream's `mekanism:hazmat` equipment asset; whether Horizon draws content equipment assets on the player is untested. No enchantability.
9. **Damage**: hurt with `mekanism:radiation` (content damage type with upstream's tags); if Horizon refuses that type, `minecraft:magic` is tried instead. Untested which one lands.
10. **Isotopic Centrifuge / Reaction Chamber pellet recipes** (plutonium, polonium pellets) are still missing; they need the pellet items, not part of this session.
11. **Rarity** is common, not uncommon (`gen_resources.item` writes common for every item). The 0.5 s use cooldown is set (`minecraft:use_cooldown`).
12. `dictionary_tags.rs` was not regenerated (to avoid conflicts with parallel sessions); after merging, run `python scripts/gen_dictionary_tags.py` so the Dictionary lists the new `head_armor`/`chest_armor`/`leg_armor`/`foot_armor` tags.

## Compile check

`cargo check --offline` of `native/mekanism_native/api` stops in Horizon's own `horizon-client-render` (`wgpu::hal::dx12::disk_cache` not found: the launcher builds against its patched wgpu), before this crate. So `radiations.rs` and the `lib.rs` lines are **not compiled**. Their hook signatures (`server_tick`, `player_died`, `ServerTickPhase`) and host calls (`hurt_entity`, `player_equipment`, `player_food`, `set_player_status`, `tell`, `action_bar`, `play_sound`, `fluid_insert`, `change_mod_block_entity`, `world_dir`) were read from the files `horizon-mod-api-gen` generates for `fdc87ae` (generated into the session scratchpad, not committed). New to this repo and untested: `server_tick`, `player_died`, `Text::colored`/`append`, `hurt_entity` with a content damage type.

## In-game checklist

**Warning:** a broken tank with 1000 mB nuclear waste is a 10 Sv/h source. It halves about every 23 minutes and takes hours to fall below 10 uSv/h, and it reaches 80 blocks. Test steps 3 and 9 in a separate world or far from other test rigs. There is no clear command: to reset, close the game and delete `<world>/mekanism_horizon/radiation.txt`.


1. Recipes at the crafting table (official `cargo horizon-mod build` and `check` of `content/mekanism` pass; load in game untested): Dosimeter, Geiger Counter, four Hazmat pieces, Radioactive Waste Barrel. Names and textures.
2. Place a Basic Chemical Tank next to the Debug Radioactive Source: it fills with Nuclear Waste.
3. Break that tank (survival): Geiger Counter right click next to it shows a high level (red); the dropped tank is empty.
4. Stand near it without Hazmat: Dosimeter shows the dose rising; after a while damage ("killed by radiation poisoning" on death) and hunger. Die: the Dosimeter shows 100.000 nSv again.
5. Wear all four Hazmat pieces: the dose stops rising (only decays). Do the pieces show on the player?
6. Creative mode: no dose, no damage.
7. Waste barrel: a tube from a tank with waste fills it from the top or bottom, not the sides. Hydrogen is refused. Sneak + right click shows "Nuclear Waste: N mB (x%)", N drops by 1 a second. Plutonium does not drop (if available).
8. Sneak + right click with the Configurator: "Output: on", the barrel empties into a tank below. Again: off.
9. Break the barrel with waste: radiation at its place, the dropped barrel is empty.
10. Save, quit, reload: sources and the dose are still there (`<world>/mekanism_horizon/radiation.txt`). Wait about 23 minutes: a source halves.
