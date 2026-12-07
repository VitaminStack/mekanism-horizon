//! Radiation (M10), the Horizon-free part: Mekanism's `RadiationManager`, `RadiationLevelData`,
//! `RadiationSource`, `RadiationEntity`, `RadiationScale`, `RadiationUtil`, the Hazmat Suit's
//! shielding and the Radioactive Waste Barrel's decay. The host side is `radiations.rs`.
//!
//! Units as upstream: a source's magnitude and the level at a place are Sv/h, an entity's dose is
//! Sv. Random draws are passed in, so the rules are testable; the host draws them.
//!
//! Values: Mekanism 26.3 `GeneralConfig` (radiation section) and the constants of
//! `RadiationManager`; radioactivity from the data map `chemical_attribute_radioactivity.json`.

use std::collections::BTreeMap;

/// `RadiationManager.BASELINE`: 100 nSv/h, the level everywhere and the lowest dose.
pub const BASELINE: f64 = 0.000_000_100;
/// `RadiationManager.MIN_MAGNITUDE`: 10 uSv/h, a source below this is gone.
pub const MIN_MAGNITUDE: f64 = 0.000_010;
/// `radiation.sourceDecayRate` and `targetDecayRate`: factor per decay (about once a second).
pub const SOURCE_DECAY: f64 = 0.9995;
pub const TARGET_DECAY: f64 = 0.9995;
/// `radiation.negativeEffectsMinSeverity`.
pub const MIN_SEVERITY: f64 = 0.1;
/// `radiation.chunkCheckRadius` 5: a source reaches 5 chunks (80 blocks) around itself.
pub const RANGE: i32 = 5 * 16;
/// `radiation.wasteBarrelCapacity` (512 buckets), `wasteBarrelProcessTicks`, `wasteBarrelDecayAmount`.
pub const BARREL_CAPACITY: i32 = 512_000;
pub const BARREL_PROCESS_TICKS: i32 = 20;
pub const BARREL_DECAY_AMOUNT: i32 = 1;
/// Ticks per second, for decay times.
pub const TICKS_PER_SECOND: u64 = 20;

/// `MekanismDamageTypes.RADIATION` (bypasses armour, effects and enchantments by its tags).
pub const DAMAGE_TYPE: &str = "mekanism:radiation";

pub const WASTE_BARREL: &str = "mekanism:radioactive_waste_barrel";
pub const DOSIMETER: &str = "mekanism:dosimeter";
pub const GEIGER_COUNTER: &str = "mekanism:geiger_counter";
pub const HAZMAT_MASK: &str = "mekanism:hazmat_mask";
pub const HAZMAT_GOWN: &str = "mekanism:hazmat_gown";
pub const HAZMAT_PANTS: &str = "mekanism:hazmat_pants";
pub const HAZMAT_BOOTS: &str = "mekanism:hazmat_boots";
/// Not in Mekanism: pushes nuclear waste into neighbouring tanks, so radiation can be tested
/// before anything here makes a radioactive chemical (the fission reactor is not ported).
pub const DEBUG_SOURCE: &str = "mekanism:debug_radioactive_source";
pub const DEBUG_CHEMICAL: &str = "nuclear_waste";

/// Radioactivity in Sv/h per mB of a fluid id (`mekanism:chemical/<id>`), from Mekanism's data
/// map `chemical_attribute_radioactivity`; None for anything not radioactive.
pub fn radioactivity(fluid: &str) -> Option<f64> {
    match fluid.strip_prefix("mekanism:chemical/")? {
        "nuclear_waste" | "spent_nuclear_waste" => Some(0.01),
        "plutonium" => Some(0.02),
        "polonium" => Some(0.05),
        _ => None,
    }
}

/// The radiation a broken container lets out: radioactivity x amount (`dumpRadiation`).
pub fn dumped(fluid: Option<&str>, amount: i32) -> Option<f64> {
    let r = radioactivity(fluid?)?;
    (amount > 0).then(|| r * amount as f64)
}

/// Whether the waste barrel lets this chemical decay: not the tag
/// `mekanism:waste_barrel_decay_blacklist` (plutonium, polonium).
pub fn decays_in_barrel(fluid: &str) -> bool {
    radioactivity(fluid).is_some()
        && !matches!(fluid, "mekanism:chemical/plutonium" | "mekanism:chemical/polonium")
}

/// `ItemHazmatSuitArmor.getShieldingByArmor`: the share of radiation a worn piece blocks.
pub fn shielding(item: &str) -> f64 {
    match item {
        HAZMAT_MASK => 0.25,
        HAZMAT_GOWN => 0.4,
        HAZMAT_PANTS => 0.2,
        HAZMAT_BOOTS => 0.15,
        _ => 0.0,
    }
}

/// `RadiationScale`, by dose rate (Sv/h).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    None,
    Low,
    Medium,
    Elevated,
    High,
    Extreme,
}

impl Scale {
    pub fn of(magnitude: f64) -> Scale {
        if magnitude < 0.00001 {
            Scale::None
        } else if magnitude < 0.001 {
            Scale::Low
        } else if magnitude < 0.1 {
            Scale::Medium
        } else if magnitude < 10.0 {
            Scale::Elevated
        } else if magnitude < 100.0 {
            Scale::High
        } else {
            Scale::Extreme
        }
    }
}

/// `RadiationScale.getSeverityColor` as RGB (`EnumColor`), for Sv and Sv/h.
pub fn severity_color(magnitude: f64) -> u32 {
    if magnitude <= BASELINE {
        0x75FF89 // bright green
    } else if magnitude < 0.00001 {
        0xCFCFCF // gray
    } else if magnitude < 0.001 {
        0xFFDD4F // yellow
    } else if magnitude < 0.1 {
        0xFFA160 // orange
    } else if magnitude < 10.0 {
        0xFF383C // red
    } else {
        0xC9071F // dark red
    }
}

/// `RadiationScale.getScaledDoseSeverity`: 0 to 1 on a log scale from 10 uSv to 100 Sv.
pub fn dose_severity(dose: f64) -> f64 {
    if dose < MIN_MAGNITUDE {
        return 0.0;
    }
    let base = MIN_MAGNITUDE.log10();
    ((dose.log10() - base) / (100f64.log10() - base)).clamp(0.0, 1.0)
}

/// What a dose does in one tick (`RadiationEntity.update`). `chance_roll` is a uniform draw in
/// [0, 1), `hurt_roll` a coin flip. Returns the strength (damage and food exhaustion) when the dose
/// is felt, and whether it also hurts.
pub fn effect(dose: f64, chance_roll: f64, hurt_roll: bool) -> Option<(f32, bool)> {
    let severity = dose_severity(dose);
    if severity <= BASELINE {
        return None;
    }
    let chance = MIN_SEVERITY + chance_roll * (1.0 - MIN_SEVERITY);
    if severity <= chance {
        return None;
    }
    let strength = (dose.ln_1p() as f32).max(1.0);
    Some((strength, hurt_roll))
}

/// `RadiationUtil.computeExposure`: a source's level at a block, falling off with the square of
/// the distance (at least 1).
pub fn exposure(source: [i32; 3], magnitude: f64, at: [i32; 3]) -> f64 {
    let d: i64 = (0..3).map(|i| ((at[i] - source[i]) as i64).pow(2)).sum();
    magnitude / (d.max(1) as f64)
}

/// The dose a player gets in one exposure step (`PlayerExposure.updateEntityRadiation`, once a
/// second on average): an hour's level / 3600, less the share the worn shielding blocks.
pub fn dose_step(level: f64, shielding: f64) -> f64 {
    if level <= BASELINE {
        return 0.0;
    }
    level / 3_600.0 * (1.0 - shielding.min(1.0))
}

/// `RadiationEntity.set`: a dose never drops below the baseline.
pub fn clamp_dose(dose: f64) -> f64 {
    dose.max(BASELINE)
}

/// `RadiationUtil.getDecayTime`: about how many ticks until `magnitude` decays below the minimum.
pub fn decay_ticks(magnitude: f64, rate: f64) -> u64 {
    let mut m = magnitude;
    let mut ticks = 0;
    while m > MIN_MAGNITUDE && ticks < 1_000_000_000 {
        m *= rate;
        ticks += TICKS_PER_SECOND;
    }
    ticks
}

/// `TextUtils.getHoursMinutes` at 20 ticks a second: "1h 5m" or "5m".
pub fn hours_minutes(ticks: u64) -> String {
    let minutes = ticks.div_ceil(60 * TICKS_PER_SECOND);
    if minutes >= 60 { format!("{}h {}m", minutes / 60, minutes % 60) } else { format!("{minutes}m") }
}

/// `UnitDisplayUtils.getRadiationDisplay(value, unit, 3)`: SI prefix, three decimals cut off
/// (not rounded, as `roundDecimals`), e.g. "100.000 nSv/h".
pub fn display(value: f64, unit: &str) -> String {
    if value == 0.0 {
        return format!("0 {unit}");
    }
    const PREFIXES: [(&str, f64); 14] = [
        ("f", 1e-15), ("p", 1e-12), ("n", 1e-9), ("µ", 1e-6), ("m", 1e-3), ("", 1.0), ("k", 1e3),
        ("M", 1e6), ("G", 1e9), ("T", 1e12), ("P", 1e15), ("E", 1e18), ("Z", 1e21), ("Y", 1e24),
    ];
    let abs = value.abs();
    let i = PREFIXES.iter().rposition(|&(_, v)| abs >= v).unwrap_or(0);
    let (prefix, scale) = PREFIXES[i];
    // A tiny epsilon so 100 nSv/h (0.0000001 / 1e-9 = 99.99999...) shows as 100.
    let cut = ((abs / scale) * 1000.0 + 1e-6).trunc() / 1000.0;
    let sign = if value < 0.0 { "-" } else { "" };
    format!("{sign}{cut:.3} {prefix}{unit}")
}

/// Where a source sits: dimension and block.
pub type Place = (String, [i32; 3]);

/// All radiation of a world (`RadiationLevelData` per dimension and the entities' `RADIATION`
/// attachment), as saved in the world folder.
#[derive(Default, Debug, PartialEq)]
pub struct World {
    pub sources: BTreeMap<Place, f64>,
    /// Dose (Sv) of each player above the baseline, by uuid.
    pub doses: BTreeMap<u128, f64>,
    pub dirty: bool,
}

impl World {
    /// `RadiationLevelData.radiate`: a new source, or more for the one at that block.
    pub fn radiate(&mut self, dimension: &str, pos: [i32; 3], magnitude: f64) {
        if !(magnitude > 0.0) || !magnitude.is_finite() {
            return;
        }
        *self.sources.entry((dimension.to_owned(), pos)).or_insert(0.0) += magnitude;
        self.dirty = true;
    }

    /// The level at a block and the strongest source that reaches it
    /// (`getRadiationLevelAndMaxMagnitude`); sources reach `RANGE` blocks in x and z.
    pub fn level_at(&self, dimension: &str, at: [i32; 3]) -> (f64, f64) {
        let mut level = BASELINE;
        let mut max = BASELINE;
        for ((dim, pos), &m) in &self.sources {
            if dim != dimension || (pos[0] - at[0]).abs() > RANGE || (pos[2] - at[2]).abs() > RANGE {
                continue;
            }
            level += exposure(*pos, m, at);
            max = max.max(m);
        }
        (level, max)
    }

    /// One decay of all sources (`RadiationSource.decay`); those below the minimum are removed.
    pub fn decay_sources(&mut self) {
        if self.sources.is_empty() {
            return;
        }
        self.sources.retain(|_, m| {
            *m *= SOURCE_DECAY;
            *m >= MIN_MAGNITUDE
        });
        self.dirty = true;
    }

    pub fn dose(&self, player: u128) -> f64 {
        self.doses.get(&player).copied().unwrap_or(BASELINE)
    }

    /// `RadiationEntity.set`; the baseline is not stored.
    pub fn set_dose(&mut self, player: u128, dose: f64) {
        let dose = clamp_dose(dose);
        let had = self.doses.get(&player).copied();
        if dose > BASELINE {
            self.doses.insert(player, dose);
        } else {
            self.doses.remove(&player);
        }
        if had != self.doses.get(&player).copied() {
            self.dirty = true;
        }
    }

    /// One exposure step of a player (`PlayerExposure.updateEntityRadiation` when its 1-in-20
    /// draw hits): the dose from the level here, then the dose's decay.
    pub fn expose(&mut self, player: u128, level: f64, shielding: f64) {
        let dose = self.dose(player) + dose_step(level, shielding);
        self.set_dose(player, dose * TARGET_DECAY);
    }

    /// The saved form: one `source <dimension> <x> <y> <z> <Sv/h>` or `dose <uuid hex> <Sv>` a line.
    pub fn save(&self) -> String {
        let mut out = String::new();
        for ((dim, p), m) in &self.sources {
            out.push_str(&format!("source {dim} {} {} {} {m:e}\n", p[0], p[1], p[2]));
        }
        for (uuid, d) in &self.doses {
            out.push_str(&format!("dose {uuid:032x} {d:e}\n"));
        }
        out
    }

    /// Reads `save`'s form; lines it does not understand are skipped.
    pub fn load(text: &str) -> World {
        let mut w = World::default();
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            match parts.as_slice() {
                ["source", dim, x, y, z, m] => {
                    let (Ok(x), Ok(y), Ok(z), Ok(m)) = (x.parse(), y.parse(), z.parse(), m.parse::<f64>()) else {
                        continue;
                    };
                    if m.is_finite() && m >= MIN_MAGNITUDE {
                        w.sources.insert(((*dim).to_owned(), [x, y, z]), m);
                    }
                }
                ["dose", uuid, d] => {
                    let (Ok(uuid), Ok(d)) = (u128::from_str_radix(uuid, 16), d.parse::<f64>()) else { continue };
                    if d.is_finite() && d > BASELINE {
                        w.doses.insert(uuid, d);
                    }
                }
                _ => {}
            }
        }
        w
    }
}

/// One tick of a waste barrel (`TileEntityRadioactiveWasteBarrel.onUpdateServer`): every
/// `BARREL_PROCESS_TICKS` ticks `BARREL_DECAY_AMOUNT` mB of a decaying chemical is gone.
/// Returns the new amount and process counter.
pub fn barrel_tick(fluid: Option<&str>, amount: i32, process: i32) -> (i32, i32) {
    let Some(f) = fluid.filter(|_| amount > 0) else { return (amount, process) };
    if BARREL_DECAY_AMOUNT <= 0 || !decays_in_barrel(f) {
        return (amount, process);
    }
    let process = process + 1;
    if process >= BARREL_PROCESS_TICKS {
        ((amount - BARREL_DECAY_AMOUNT).max(0), 0)
    } else {
        (amount, process)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WASTE: &str = "mekanism:chemical/nuclear_waste";

    #[test]
    fn radioactivity_from_the_data_map() {
        assert_eq!(radioactivity(WASTE), Some(0.01));
        assert_eq!(radioactivity("mekanism:chemical/spent_nuclear_waste"), Some(0.01));
        assert_eq!(radioactivity("mekanism:chemical/plutonium"), Some(0.02));
        assert_eq!(radioactivity("mekanism:chemical/polonium"), Some(0.05));
        assert_eq!(radioactivity("mekanism:chemical/hydrogen"), None);
        assert_eq!(radioactivity("minecraft:water"), None);
        assert_eq!(dumped(Some(WASTE), 1000), Some(10.0));
        assert_eq!(dumped(Some(WASTE), 0), None);
        assert_eq!(dumped(None, 1000), None);
    }

    #[test]
    fn barrel_blacklist() {
        assert!(decays_in_barrel(WASTE));
        assert!(!decays_in_barrel("mekanism:chemical/plutonium"));
        assert!(!decays_in_barrel("mekanism:chemical/polonium"));
        assert!(!decays_in_barrel("mekanism:chemical/hydrogen"));
    }

    #[test]
    fn full_hazmat_blocks_everything() {
        let total: f64 = [HAZMAT_MASK, HAZMAT_GOWN, HAZMAT_PANTS, HAZMAT_BOOTS].iter().map(|i| shielding(i)).sum();
        assert!((total - 1.0).abs() < 1e-12);
        assert_eq!(dose_step(1.0, total), 0.0);
        assert_eq!(dose_step(3600.0, 0.0), 1.0);
        assert!((dose_step(3600.0, 0.4) - 0.6).abs() < 1e-12);
        // Shielding above 1 (other mods) counts as 1.
        assert_eq!(dose_step(3600.0, 1.5), 0.0);
        assert_eq!(dose_step(BASELINE, 0.0), 0.0);
    }

    #[test]
    fn scale_thresholds() {
        assert_eq!(Scale::of(BASELINE), Scale::None);
        assert_eq!(Scale::of(0.00001), Scale::Low);
        assert_eq!(Scale::of(0.001), Scale::Medium);
        assert_eq!(Scale::of(0.1), Scale::Elevated);
        assert_eq!(Scale::of(10.0), Scale::High);
        assert_eq!(Scale::of(100.0), Scale::Extreme);
        assert_eq!(severity_color(BASELINE), 0x75FF89);
        assert_eq!(severity_color(0.000_001), 0xCFCFCF);
        assert_eq!(severity_color(50.0), 0xC9071F);
    }

    #[test]
    fn severity_is_logarithmic() {
        assert_eq!(dose_severity(0.000_001), 0.0);
        assert_eq!(dose_severity(MIN_MAGNITUDE), 0.0);
        assert!((dose_severity(100.0) - 1.0).abs() < 1e-12);
        assert_eq!(dose_severity(1e6), 1.0);
        // 10 uSv to 100 Sv is 7 decades: 1 Sv is 5/7 of the way.
        assert!((dose_severity(1.0) - 5.0 / 7.0).abs() < 1e-12);
    }

    #[test]
    fn effects_gate_and_strength() {
        // Below the minimum nothing happens.
        assert_eq!(effect(0.000_001, 0.0, true), None);
        // 1 Sv (severity 5/7) against the lowest and highest chance.
        assert_eq!(effect(1.0, 0.0, true), Some((1.0, true)));
        assert_eq!(effect(1.0, 0.999, true), None);
        assert_eq!(effect(1.0, 0.0, false), Some((1.0, false)));
        // Strength ln(1 + dose), at least 1.
        let (s, _) = effect(100.0, 0.5, true).unwrap();
        assert!((s - (101f32).ln()).abs() < 1e-5);
    }

    #[test]
    fn exposure_falls_with_distance_squared() {
        assert_eq!(exposure([0, 0, 0], 4.0, [0, 0, 0]), 4.0);
        assert_eq!(exposure([0, 0, 0], 4.0, [1, 0, 0]), 4.0);
        assert_eq!(exposure([0, 0, 0], 4.0, [2, 0, 0]), 1.0);
        assert_eq!(exposure([0, 0, 0], 12.0, [1, 1, 1]), 4.0);
    }

    #[test]
    fn sources_merge_reach_and_decay() {
        let mut w = World::default();
        w.radiate("minecraft:overworld", [0, 64, 0], 10.0);
        w.radiate("minecraft:overworld", [0, 64, 0], 10.0);
        w.radiate("minecraft:overworld", [0, 64, 0], -5.0);
        w.radiate("minecraft:overworld", [0, 64, 0], f64::NAN);
        assert_eq!(w.sources.len(), 1);
        assert_eq!(w.sources[&("minecraft:overworld".into(), [0, 64, 0])], 20.0);
        let (level, max) = w.level_at("minecraft:overworld", [2, 64, 0]);
        assert!((level - (BASELINE + 5.0)).abs() < 1e-12);
        assert_eq!(max, 20.0);
        // Out of reach, other dimension.
        assert_eq!(w.level_at("minecraft:overworld", [RANGE + 1, 64, 0]), (BASELINE, BASELINE));
        assert_eq!(w.level_at("minecraft:the_nether", [0, 64, 0]), (BASELINE, BASELINE));
        w.dirty = false;
        w.decay_sources();
        assert!(w.dirty);
        assert!((w.sources.values().next().unwrap() - 20.0 * SOURCE_DECAY).abs() < 1e-12);
        w.radiate("minecraft:overworld", [5, 5, 5], MIN_MAGNITUDE);
        w.decay_sources();
        assert_eq!(w.sources.len(), 1, "a source decayed below the minimum is removed");
    }

    #[test]
    fn dose_accumulates_decays_and_floors() {
        let mut w = World::default();
        let p = 7u128;
        assert_eq!(w.dose(p), BASELINE);
        w.expose(p, 3600.0, 0.0);
        assert!((w.dose(p) - (BASELINE + 1.0) * TARGET_DECAY).abs() < 1e-12);
        // Shielded completely: only decay.
        let before = w.dose(p);
        w.expose(p, 3600.0, 1.0);
        assert!((w.dose(p) - before * TARGET_DECAY).abs() < 1e-12);
        // Never below the baseline, and the baseline is not stored.
        w.set_dose(p, 0.0);
        assert_eq!(w.dose(p), BASELINE);
        assert!(w.doses.is_empty());
    }

    #[test]
    fn save_and_load_round_trip() {
        let mut w = World::default();
        w.radiate("minecraft:overworld", [-3, 12, 400], 1.25);
        w.radiate("minecraft:the_nether", [1, 2, 3], 0.000_02);
        w.set_dose(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef, 0.5);
        let mut back = World::load(&w.save());
        back.dirty = w.dirty;
        assert_eq!(back, w);
        let junk = World::load("source x 1 2\ndose zz 1\nsource minecraft:overworld 1 2 3 0.000001\nfoo");
        assert!(junk.sources.is_empty() && junk.doses.is_empty());
    }

    #[test]
    fn decay_time_and_display() {
        assert_eq!(decay_ticks(MIN_MAGNITUDE, SOURCE_DECAY), 0);
        // 0.9995^1386 < 0.5: a half-life of about 23 minutes.
        assert_eq!(decay_ticks(2.0 * MIN_MAGNITUDE, SOURCE_DECAY), 1386 * 20);
        assert_eq!(hours_minutes(0), "0m");
        assert_eq!(hours_minutes(1), "1m");
        assert_eq!(hours_minutes(20 * 60 * 65), "1h 5m");
        assert_eq!(display(BASELINE, "Sv/h"), "100.000 nSv/h");
        assert_eq!(display(0.0123456, "Sv"), "12.345 mSv");
        assert_eq!(display(2.0, "Sv"), "2.000 Sv");
        assert_eq!(display(0.0, "Sv"), "0 Sv");
        assert_eq!(display(0.000_002, "Sv/h"), "2.000 µSv/h");
    }

    #[test]
    fn barrel_decays_one_mb_a_second() {
        let mut state = (100, 0);
        for _ in 0..19 {
            state = barrel_tick(Some(WASTE), state.0, state.1);
        }
        assert_eq!(state, (100, 19));
        state = barrel_tick(Some(WASTE), state.0, state.1);
        assert_eq!(state, (99, 0));
        // Plutonium keeps; empty stays.
        assert_eq!(barrel_tick(Some("mekanism:chemical/plutonium"), 100, 19), (100, 19));
        assert_eq!(barrel_tick(None, 0, 3), (0, 3));
        assert_eq!(barrel_tick(Some(WASTE), 1, 19), (0, 0));
    }
}
