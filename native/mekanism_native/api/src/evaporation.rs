//! Thermal Evaporation Plant (M09): Thermal Evaporation Block, Valve and
//! Controller. The parts that need no Horizon types, so their tests run in
//! `logic/energy`; the hooks are in `evaporations.rs`, the structure rules
//! (4 x 4 footprint, height 3..=18, open top, one controller) in `multiblock.rs`.
//!
//! Values from Mekanism 26.3:
//! - `GeneralConfig` (`thermal_evaporation`): heat dissipation 0.02, solar
//!   multiplier 0.2, temperature multiplier 0.4, heat capacity 100 per layer,
//!   64,000 mB input per tank (`fluidPerTank`), 10,000 mB output tank;
//! - `EvaporationMultiblockData`: `MAX_HEIGHT` 18, `MAX_MULTIPLIER_TEMP` 3,000 K,
//!   input capacity `(volume / 4) * fluidPerTank` with the volume of the whole
//!   bounding box, the environment step (`simulateEnvironment`), the temperature
//!   multiplier and the operation timing (`createNewCachedRecipe`);
//! - recipes `evaporating/brine.json` (10 mB water -> 1 mB brine) and
//!   `evaporating/lithium.json` (10 mB brine -> 1 mB liquid lithium);
//! - `HeatAPI.AMBIENT_TEMP` 300 K for the multiplier's baseline.
//!
//! The heat is kept as a temperature: both terms of `simulateEnvironment` are
//! multiplied by the heat capacity, so in Kelvin it cancels out. Contents are
//! i64 amounts in the controller (like `dynamic_tank::Stored`).
//!
//! Not ported: the four item slots (bucket fill/drain), redstone output,
//! computer methods, experience, recipe errors in the GUI, the environment loss
//! readout.

use crate::chemicals;
use crate::dynamic_tank::{Stored, encode_long, read_long};
use crate::multiblock::{Def, Type};

pub const BLOCK: &str = "mekanism:thermal_evaporation_block";
pub const VALVE: &str = "mekanism:thermal_evaporation_valve";
pub const CONTROLLER: &str = "mekanism:thermal_evaporation_controller";

pub const DEF: Def = Def {
    ty: Type::Evaporation,
    rules: crate::multiblock::EVAPORATION,
    frames: &[BLOCK],
    plain: &[],
    valves: &[VALVE],
    controllers: &[CONTROLLER],
    interior: &[],
};

/// `EvaporationMultiblockData.MAX_HEIGHT`.
pub const MAX_HEIGHT: i32 = 18;
/// `EvaporationMultiblockData.MAX_MULTIPLIER_TEMP`.
pub const MAX_MULTIPLIER_TEMP: f64 = 3_000.0;
/// `HeatAPI.AMBIENT_TEMP`: the multiplier's baseline, whatever the biome.
pub const AMBIENT_TEMP: f64 = 300.0;
/// `evaporationHeatDissipation`.
pub const HEAT_DISSIPATION: f64 = 0.02;
/// `evaporationSolarMultiplier`: Kelvin per tick per Advanced Solar Generator that sees the sun.
pub const SOLAR_MULTIPLIER: f64 = 0.2;
/// `evaporationTempMultiplier`.
pub const TEMP_MULTIPLIER: f64 = 0.4;
/// `evaporationHeatCapacity`, per layer of height.
pub const HEAT_CAPACITY: f64 = 100.0;
/// `evaporationFluidPerTank` (64 buckets).
pub const FLUID_PER_TANK: i64 = 64_000;
/// `evaporationOutputTankCapacity` (10 buckets).
pub const OUTPUT_CAPACITY: i64 = 10_000;
/// mB of input per operation; each operation makes 1 mB.
pub const INPUT_PER_OPERATION: i64 = 10;
/// A valve's input-side Horizon tank: what pipes put in between ticks.
pub const BUFFER: i32 = crate::dynamic_tank::BUFFER;
/// A valve's output-side Horizon tank, kept small so the 10 B output tank (and its
/// gauge) keeps the product instead of moving it all into the valves.
pub const OUTPUT_BUFFER: i32 = 1_000;
/// Inverse conduction of the plant's heat capacitor (`VariableHeatCapacitor` default).
pub const INVERSE_CONDUCTION: f64 = 1.0;

/// Input capacity for a structure of `volume` blocks (its whole bounding box).
pub fn input_capacity(volume: i64) -> i64 {
    (volume / 4).saturating_mul(FLUID_PER_TANK)
}

pub fn heat_capacity(height: i32) -> f64 {
    HEAT_CAPACITY * height as f64
}

/// `MekanismRecipeType.EVAPORATING`: the output fluid of an input fluid.
pub fn recipe(input: &str) -> Option<&'static str> {
    match input {
        chemicals::WATER => Some("mekanism:brine"),
        "mekanism:brine" => Some("mekanism:lithium"),
        _ => None,
    }
}

/// One `simulateEnvironment` step in Kelvin: the solars heat first, then the
/// plant moves towards the biome's temperature by `0.02 * sqrt(difference)`.
/// Returns the new temperature and the loss to the environment.
pub fn environment(temp: f64, solars: u32, biome: f64) -> (f64, f64) {
    let t = temp + solars as f64 * SOLAR_MULTIPLIER;
    let difference = (t - biome).abs();
    if difference < 0.001 {
        return (biome, 0.0);
    }
    let step = HEAT_DISSIPATION * difference.sqrt();
    if t > biome { (t - step, step) } else { (t + step, 0.0) }
}

/// `tempMultiplier`: how many operations a tick may do (fractions spread over ticks).
pub fn multiplier(temp: f64, height: i32) -> f64 {
    (temp.min(MAX_MULTIPLIER_TEMP) - AMBIENT_TEMP) * TEMP_MULTIPLIER * (height as f64 / MAX_HEIGHT as f64)
}

/// Ticks per operation: below one operation per tick, one every `ceil(1 / m)` ticks.
pub fn required_ticks(m: f64) -> i32 {
    if m > 0.0 && m < 1.0 { (1.0 / m).ceil() as i32 } else { 1 }
}

/// Operations per finished cycle (`setBaselineMaxOperations`).
pub fn max_operations(m: f64) -> i64 {
    if m > 0.0 && m < 1.0 { 1 } else { m.max(0.0) as i64 }
}

/// `lastGain`: the mB per tick shown while running.
pub fn gain(m: f64) -> f64 {
    if m > 0.0 && m < 1.0 { 1.0 / (1.0 / m).ceil() } else { m.max(0.0) }
}

/// One recipe tick (`CachedRecipe.process`): with at least one possible
/// operation the progress counts up, and once it reaches the required ticks
/// the operations happen and the progress starts over. Without one the
/// progress stays. Returns whether the plant is running.
pub fn process(input: &mut Stored, output: &mut Stored, m: f64, progress: &mut i32) -> bool {
    let Some(made) = input.fluid.as_deref().and_then(recipe) else { return false };
    if output.amount > 0 && output.fluid.as_deref() != Some(made) {
        return false;
    }
    let operations = max_operations(m).min(input.amount / INPUT_PER_OPERATION).min(OUTPUT_CAPACITY - output.amount);
    if operations <= 0 {
        return false;
    }
    let required = required_ticks(m);
    if *progress >= required - 1 {
        *input = Stored::new(input.fluid.clone(), input.amount - operations * INPUT_PER_OPERATION);
        *output = Stored::new(Some(made.to_owned()), output.amount + operations);
        *progress = 0;
    } else {
        *progress += 1;
    }
    true
}

/// Menu data: input amount (3 entries of 16 bits), input capacity (3), input
/// kind, output amount, output kind, temperature (K), gain in µB per tick (3),
/// height, formed.
pub const DATA_INPUT: usize = 0;
pub const DATA_INPUT_CAPACITY: usize = 3;
pub const DATA_INPUT_KIND: usize = 6;
pub const DATA_OUTPUT: usize = 7;
pub const DATA_OUTPUT_KIND: usize = 8;
pub const DATA_TEMP: usize = 9;
pub const DATA_GAIN: usize = 10;
pub const DATA_HEIGHT: usize = 13;
pub const DATA_FORMED: usize = 14;
pub const DATA_LEN: usize = 15;

fn kind(s: &Stored) -> i32 {
    s.fluid.as_deref().filter(|_| s.amount > 0).and_then(chemicals::index).map_or(0, |i| i as i32 + 1)
}

pub fn menu_data(input: &Stored, capacity: i64, output: &Stored, temp: f64, gain: f64, height: i32) -> [i32; DATA_LEN] {
    let [i0, i1, i2] = encode_long(input.amount);
    let [c0, c1, c2] = encode_long(capacity);
    let [g0, g1, g2] = encode_long((gain * 1_000.0).round() as i64);
    [
        i0,
        i1,
        i2,
        c0,
        c1,
        c2,
        kind(input),
        output.amount.clamp(0, 0xFFFF) as i32,
        kind(output),
        temp.round().clamp(0.0, 65_535.0) as i32,
        g0,
        g1,
        g2,
        height.clamp(0, 0xFFFF),
        1,
    ]
}

fn name(kind: i32) -> &'static str {
    (kind as usize).checked_sub(1).and_then(chemicals::entry).map_or("Empty", |e| e.0)
}

pub fn input_line(data: &[i32]) -> String {
    let at = |i: usize| data.get(i).copied().unwrap_or(0);
    format!(
        "{}: {} / {}",
        name(at(DATA_INPUT_KIND)),
        crate::dynamic_tank::amount_text(read_long(data, DATA_INPUT)),
        crate::dynamic_tank::amount_text(read_long(data, DATA_INPUT_CAPACITY))
    )
}

pub fn output_line(data: &[i32]) -> String {
    let at = |i: usize| data.get(i).copied().unwrap_or(0);
    format!("{}: {} / {}", name(at(DATA_OUTPUT_KIND)), crate::dynamic_tank::amount_text(at(DATA_OUTPUT) as i64), crate::dynamic_tank::amount_text(OUTPUT_CAPACITY))
}

/// "Production: 0.083 mB/t" from the menu data.
pub fn gain_text(data: &[i32]) -> String {
    format!("Production: {:.3} mB/t", read_long(data, DATA_GAIN) as f64 / 1_000.0)
}

/// Screen layout: the input gauge on the left, the output gauge on the right.
pub const INPUT_GAUGE: [f32; 4] = crate::tank::GAUGE;
pub const OUTPUT_GAUGE: [f32; 4] = [150.0, 18.0, 18.0, 54.0];

pub fn tooltip(data: &[i32], at: [f32; 2]) -> Vec<String> {
    if crate::machine::inside(INPUT_GAUGE, at) {
        vec![input_line(data)]
    } else if crate::machine::inside(OUTPUT_GAUGE, at) {
        vec![output_line(data)]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(f: &str, n: i64) -> Stored {
        Stored::new(Some(f.to_owned()), n)
    }

    #[test]
    fn capacities_follow_the_height() {
        // 4 x 4 footprint: volume 16 per layer, a quarter of it in tanks of 64 buckets.
        assert_eq!(input_capacity(16 * 3), 3 * 4 * 64_000);
        assert_eq!(input_capacity(16 * 18), 4_608_000);
        assert_eq!(heat_capacity(18), 1_800.0);
    }

    #[test]
    fn recipes() {
        assert_eq!(recipe("minecraft:water"), Some("mekanism:brine"));
        assert_eq!(recipe("mekanism:brine"), Some("mekanism:lithium"));
        assert_eq!(recipe("mekanism:lithium"), None);
        assert_eq!(recipe("minecraft:lava"), None);
    }

    #[test]
    fn environment_cools_and_warms_towards_the_biome() {
        let (t, loss) = environment(400.0, 0, 300.0);
        assert!((t - (400.0 - 0.02 * 10.0)).abs() < 1e-9);
        assert!((loss - 0.2).abs() < 1e-9);
        let (t, loss) = environment(200.0, 0, 300.0);
        assert!((t - 200.2).abs() < 1e-9);
        assert_eq!(loss, 0.0);
        assert_eq!(environment(300.0005, 0, 300.0), (300.0, 0.0), "snaps to the biome");
    }

    #[test]
    fn four_solars_settle_at_1600_kelvin_above_the_biome() {
        let mut t = 300.0;
        for _ in 0..2_000_000 {
            t = environment(t, 4, 300.0).0;
        }
        // 4 * 0.2 = 0.02 * sqrt(d)  =>  d = 1600 (measured after the solar step).
        assert!((t + 0.8 - 1_900.0).abs() < 0.5, "{t}");
    }

    #[test]
    fn multiplier_and_timing() {
        assert_eq!(multiplier(300.0, 18), 0.0);
        assert!((multiplier(3_000.0, 18) - 1_080.0).abs() < 1e-9);
        assert!((multiplier(9_999.0, 18) - 1_080.0).abs() < 1e-9, "capped at 3000 K");
        assert!((multiplier(400.0, 9) - 20.0).abs() < 1e-9);
        let m = multiplier(310.0, 18); // 4.0
        assert_eq!((required_ticks(m), max_operations(m)), (1, 4));
        let m = multiplier(301.0, 9); // 0.2
        assert_eq!((required_ticks(m), max_operations(m)), (5, 1));
        assert!((gain(m) - 0.2).abs() < 1e-9);
        assert!((gain(0.3) - 0.25).abs() < 1e-9, "1 / ceil(1 / 0.3)");
        assert_eq!((required_ticks(-5.0), max_operations(-5.0), gain(-5.0)), (1, 0, 0.0));
    }

    #[test]
    fn processing_water_to_brine() {
        let (mut input, mut output, mut progress) = (s("minecraft:water", 1_000), Stored::default(), 0);
        assert!(process(&mut input, &mut output, 4.0, &mut progress));
        assert_eq!((input.amount, output.clone()), (960, s("mekanism:brine", 4)));
        // Slow plant: one operation every 5 ticks.
        let (mut input, mut output, mut progress) = (s("minecraft:water", 1_000), Stored::default(), 0);
        for _ in 0..4 {
            assert!(process(&mut input, &mut output, 0.2, &mut progress));
        }
        assert_eq!((input.amount, output.amount, progress), (1_000, 0, 4));
        assert!(process(&mut input, &mut output, 0.2, &mut progress));
        assert_eq!((input.amount, output.amount, progress), (990, 1, 0));
    }

    #[test]
    fn processing_stops_without_heat_input_or_room() {
        let (mut input, mut output, mut progress) = (s("minecraft:water", 1_000), Stored::default(), 0);
        assert!(!process(&mut input, &mut output, 0.0, &mut progress), "cold");
        let mut few = s("minecraft:water", 9);
        assert!(!process(&mut few, &mut output, 4.0, &mut progress), "under 10 mB");
        let mut full = s("mekanism:brine", OUTPUT_CAPACITY - 2);
        assert!(process(&mut input, &mut full, 50.0, &mut progress));
        assert_eq!((input.amount, full.amount), (980, OUTPUT_CAPACITY), "capped by the output room");
        assert!(!process(&mut input, &mut full, 50.0, &mut progress), "output full");
        let mut lithium = s("mekanism:lithium", 5);
        assert!(!process(&mut input, &mut lithium, 4.0, &mut progress), "other output fluid");
        let mut lava = s("minecraft:lava", 1_000);
        assert!(!process(&mut lava, &mut Stored::default(), 4.0, &mut progress), "no recipe");
    }

    #[test]
    fn progress_stays_while_stalled() {
        let (mut input, mut output, mut progress) = (s("minecraft:water", 1_000), Stored::default(), 3);
        assert!(!process(&mut input, &mut output, 0.0, &mut progress));
        assert_eq!(progress, 3);
    }

    #[test]
    fn menu_data_round_trips() {
        let d = menu_data(&s("mekanism:brine", 4_608_000), input_capacity(16 * 18), &s("mekanism:lithium", 10_000), 1_899.6, 0.25, 18);
        assert!(d.iter().all(|v| (0..=0xFFFF).contains(v)));
        assert_eq!(read_long(&d, DATA_INPUT), 4_608_000);
        assert_eq!(read_long(&d, DATA_INPUT_CAPACITY), 4_608_000);
        assert_eq!((d[DATA_OUTPUT], d[DATA_TEMP], d[DATA_HEIGHT], d[DATA_FORMED]), (10_000, 1_900, 18, 1));
        assert_eq!(read_long(&d, DATA_GAIN), 250);
        assert_eq!(gain_text(&d), "Production: 0.250 mB/t");
        assert!(input_line(&d).starts_with("Brine: "));
        assert!(output_line(&d).starts_with("Liquid Lithium: "));
        let big = menu_data(&Stored::default(), 0, &Stored::default(), 1e9, 1_080.0, 3);
        assert_eq!((big[DATA_TEMP], read_long(&big, DATA_GAIN), big[DATA_INPUT_KIND]), (65_535, 1_080_000, 0));
    }

    #[test]
    fn def_classifies_blocks() {
        use crate::multiblock::Cell;
        assert_eq!(DEF.classify(BLOCK), Cell::Frame);
        assert_eq!(DEF.classify(VALVE), Cell::Valve);
        assert_eq!(DEF.classify(CONTROLLER), Cell::Controller);
        assert_eq!(DEF.classify("mekanism:dynamic_tank"), Cell::Foreign);
        assert!(DEF.is_member(BLOCK) && DEF.is_member(VALVE) && DEF.is_member(CONTROLLER));
    }
}
