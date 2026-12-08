//! Resistive Heater and Fuelwood Heater (Mekanism core, Wave 6): the parts that need no Horizon
//! types, so their tests run in `logic/energy`. Hooks are in `heaters.rs`.
//!
//! Values from Mekanism 26.3:
//! - `TileEntityResistiveHeater`: heat capacity 100, inverse conduction 5, inverse insulation 10,
//!   `BASE_USAGE` 100 FE/t; `onUpdateServer` takes `getEnergyPerTick` (or what is left) and turns it
//!   into heat at `general.resistiveHeaterEfficiency` (`GeneralConfig`, default 0.6).
//! - `ResistiveHeaterEnergyContainer.updateEnergyUsage`: the buffer is `AttributeEnergy.STORAGE_MULTIPLIER`
//!   (4) times the usage. `GuiResistiveHeater` takes at most 7 digits (`setMaxLength(7)`).
//! - `TileEntityFuelwoodHeater`: the same heat capacitor; `onUpdateServer` burns a furnace fuel
//!   (`FuelInventorySlot.burn`) and adds `general.heatPerFuelTick` (400) per burnt tick,
//!   `general.fuelwoodTickMultiplier` (1) ticks per tick.
//!
//! Both heaters keep their heat in `mekanism_heat` (the Heat Generator's and the conductors' key), as
//! Kelvin times capacity, and trade it like a Heat Generator (`transmitter::Cell`).

use crate::transmitter::Cell;

pub const RESISTIVE: &str = "mekanism:resistive_heater";
pub const FUELWOOD: &str = "mekanism:fuelwood_heater";

/// `HEAT_CAPACITY`, `INVERSE_CONDUCTION_COEFFICIENT`, `INVERSE_INSULATION_COEFFICIENT` (both heaters).
pub const HEAT_CAPACITY: f64 = 100.0;
pub const INVERSE_CONDUCTION: f64 = 5.0;
pub const INVERSE_INSULATION: f64 = 10.0;

/// `TileEntityResistiveHeater.BASE_USAGE`.
pub const BASE_USAGE: i32 = 100;
/// `AttributeEnergy.STORAGE_MULTIPLIER`.
pub const STORAGE_MULTIPLIER: i32 = 4;
/// `GuiResistiveHeater`'s usage field: 7 digits.
pub const MAX_USAGE: i32 = 9_999_999;
/// Horizon's buffer is one size per block type: the largest a usage can make it.
pub const MAX_CAPACITY: i32 = STORAGE_MULTIPLIER * MAX_USAGE;
/// `general.resistiveHeaterEfficiency`.
pub const EFFICIENCY: f64 = 0.6;
/// `general.heatPerFuelTick`.
pub const HEAT_PER_FUEL_TICK: f64 = 400.0;
/// `general.fuelwoodTickMultiplier`.
pub const FUELWOOD_TICK_MULTIPLIER: i32 = 1;

/// `MekanismSounds.RESISTIVE_HEATER` (`tile.machine.resistive_heater`): its clip is 2.01 s long.
pub const RESISTIVE_SOUND: &str = "mekanism:tile.machine.resistive_heater";
pub const RESISTIVE_SOUND_TICKS: i32 = 40;

/// Whether `block` is one of the two heaters.
pub fn is_heater(block: &str) -> bool {
    block == RESISTIVE || block == FUELWOOD
}

/// A heater's heat capacitor seen from a neighbour (`BasicHeatCapacitor.create(100, 5, 10)`).
pub fn cell(heat: f64) -> Cell {
    Cell { heat, capacity: HEAT_CAPACITY, inverse_conduction: INVERSE_CONDUCTION, inverse_insulation: INVERSE_INSULATION }
}

/// A new heater is at the ambient temperature.
pub fn initial_heat(ambient: f64) -> f64 {
    HEAT_CAPACITY * ambient
}

/// `ResistiveHeaterEnergyContainer.updateEnergyUsage`: the usage a GUI or computer asks for, within
/// the field's 7 digits; never negative (`Math.max(0, ...)` in `GuiResistiveHeater`).
pub fn clamp_usage(usage: i64) -> i32 {
    usage.clamp(0, MAX_USAGE as i64) as i32
}

/// The buffer for `usage` FE/t: 4 ticks of it.
pub fn capacity(usage: i32) -> i32 {
    STORAGE_MULTIPLIER * clamp_usage(usage as i64)
}

/// One Resistive Heater tick (`onUpdateServer`): with `enabled` (redstone control; upstream
/// `canFunction`), take `usage` FE (or what is stored) and add it times the efficiency as heat.
/// Returns the FE used this tick (`clientEnergyUsed`).
pub fn resistive_tick(energy: &mut i32, usage: i32, heat: &mut f64, enabled: bool) -> i32 {
    if !enabled {
        return 0;
    }
    let used = usage.max(0).min((*energy).max(0));
    if used > 0 {
        *energy -= used;
        *heat += used as f64 * EFFICIENCY;
    }
    used
}

/// The Fuelwood Heater's fire: `burn` ticks left of a fuel that lasted `max_burn`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fire {
    pub burn: i32,
    pub max_burn: i32,
}

/// One Fuelwood Heater tick (`onUpdateServer`): an out fire takes the next fuel (`fuel` returns its
/// burn time, 0 for none, and uses up one item), then burns `fuelwoodTickMultiplier` ticks and
/// adds `heatPerFuelTick` per burnt tick. Whether it burns (`setActive(burnTime > 0)`, before the burn).
pub fn fuelwood_tick(fire: &mut Fire, heat: &mut f64, fuel: impl FnOnce() -> i32) -> bool {
    if fire.burn <= 0 {
        fire.max_burn = fuel().max(0);
        fire.burn = fire.max_burn;
    }
    let active = fire.burn > 0;
    if active {
        let ticks = fire.burn.min(FUELWOOD_TICK_MULTIPLIER);
        fire.burn -= ticks;
        *heat += HEAT_PER_FUEL_TICK * ticks as f64;
    }
    active
}

// ---- Menu data (16-bit data slots: wide values in two) ---------------------------------------

/// Resistive Heater: energy (2), usage (2), used this tick (2), temperature K, transfer and
/// environment loss in milli-Kelvin, active.
pub const R_DATA_ENERGY: usize = 0;
pub const R_DATA_USAGE: usize = 2;
pub const R_DATA_USED: usize = 4;
pub const R_DATA_TEMP: usize = 6;
pub const R_DATA_TRANSFER: usize = 7;
/// Then whether it heats (slot 9).
pub const R_DATA_LOSS: usize = 8;
pub const R_DATA_LEN: usize = 10;

/// Fuelwood Heater: burn ticks left (2), the fuel's burn time (2), temperature K, transfer and
/// environment loss in milli-Kelvin.
pub const F_DATA_BURN: usize = 0;
pub const F_DATA_MAX_BURN: usize = 2;
pub const F_DATA_TEMP: usize = 4;
pub const F_DATA_TRANSFER: usize = 5;
pub const F_DATA_LOSS: usize = 6;
pub const F_DATA_LEN: usize = 7;

/// The low and high 16 bits.
pub fn split(value: i32) -> [i32; 2] {
    [value & 0xFFFF, (value >> 16) & 0xFFFF]
}

pub fn joined(data: &[i32], at: usize) -> i32 {
    let lo = data.get(at).copied().unwrap_or(0) as u32 & 0xFFFF;
    let hi = data.get(at + 1).copied().unwrap_or(0) as u32 & 0xFFFF;
    ((hi << 16) | lo) as i32
}

fn short(value: f64) -> i32 {
    value.round().clamp(0.0, 65_535.0) as i32
}

/// What the heat tab shows: the temperature, what went to neighbours and what went to the air.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeatView {
    pub temperature: f64,
    pub transfer: f64,
    pub environment: f64,
}

pub fn resistive_data(energy: i32, usage: i32, used: i32, view: HeatView, active: bool) -> [i32; R_DATA_LEN] {
    let [e0, e1] = split(energy);
    let [u0, u1] = split(usage);
    let [d0, d1] = split(used);
    [
        e0,
        e1,
        u0,
        u1,
        d0,
        d1,
        short(view.temperature),
        short(view.transfer * 1_000.0),
        short(view.environment * 1_000.0),
        active as i32,
    ]
}

pub fn fuelwood_data(fire: Fire, view: HeatView) -> [i32; F_DATA_LEN] {
    let [b0, b1] = split(fire.burn);
    let [m0, m1] = split(fire.max_burn);
    [b0, b1, m0, m1, short(view.temperature), short(view.transfer * 1_000.0), short(view.environment * 1_000.0)]
}

// ---- Screens ----------------------------------------------------------------------------------

/// `GuiResistiveHeater`: the inner screen (48, 23, 80 x 42) and the energy slot (15, 35).
pub const SCREEN: [f32; 4] = [48.0, 23.0, 80.0, 42.0];
pub const ENERGY_SLOT: [f32; 2] = [15.0, 35.0];
/// `GuiFuelwoodHeater`: the fuel slot (15, 29) and the flame (144, 31).
pub const FUEL_SLOT: [f32; 2] = [15.0, 29.0];
pub const FLAME: [f32; 4] = [144.0, 31.0, 14.0, 14.0];
/// The usage buttons in place of upstream's text field (50, 51, 76 x 12): -1000, -100, +100, +1000.
pub const USAGE_STEPS: [i32; 4] = [-1_000, -100, 100, 1_000];
pub const BUTTON_Y: f32 = 52.0;
pub const BUTTON_W: f32 = 18.0;
pub const BUTTON_H: f32 = 11.0;

pub fn button_x(i: usize) -> f32 {
    50.0 + i as f32 * (BUTTON_W + 1.5)
}

/// The usage button under `at` (screen-relative), as its index.
pub fn usage_button_at(at: [f32; 2]) -> Option<i32> {
    (0..USAGE_STEPS.len())
        .find(|&i| {
            let x = button_x(i);
            at[0] >= x && at[0] < x + BUTTON_W && at[1] >= BUTTON_Y && at[1] < BUTTON_Y + BUTTON_H
        })
        .map(|i| i as i32)
}

/// The usage after the button `id`.
pub fn usage_after(usage: i32, id: i32) -> i32 {
    let step = usize::try_from(id).ok().and_then(|i| USAGE_STEPS.get(i)).copied().unwrap_or(0);
    clamp_usage(usage as i64 + step as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_upstream() {
        let c = cell(0.0);
        assert_eq!((c.capacity, c.inverse_conduction, c.inverse_insulation), (100.0, 5.0, 10.0));
        assert_eq!(capacity(BASE_USAGE), 400);
        assert_eq!(EFFICIENCY, 0.6);
        assert_eq!(HEAT_PER_FUEL_TICK, 400.0);
        assert!(MAX_CAPACITY < i32::MAX);
    }

    #[test]
    fn resistive_turns_energy_into_heat_at_sixty_percent() {
        let mut energy = 400;
        let mut heat = 0.0;
        assert_eq!(resistive_tick(&mut energy, 100, &mut heat, true), 100);
        assert_eq!(energy, 300);
        assert!((heat - 60.0).abs() < 1e-9);
        // Less stored than the usage: it takes what there is.
        let mut low = 30;
        assert_eq!(resistive_tick(&mut low, 100, &mut heat, true), 30);
        assert_eq!(low, 0);
        // Redstone off: nothing.
        let mut e = 400;
        let mut h = 0.0;
        assert_eq!(resistive_tick(&mut e, 100, &mut h, false), 0);
        assert_eq!((e, h), (400, 0.0));
    }

    #[test]
    fn usage_stays_within_the_field() {
        assert_eq!(clamp_usage(-5), 0);
        assert_eq!(clamp_usage(12_345_678), MAX_USAGE);
        assert_eq!(usage_after(100, 0), 0);
        assert_eq!(usage_after(100, 3), 1_100);
        assert_eq!(usage_after(MAX_USAGE, 3), MAX_USAGE);
        assert_eq!(usage_after(100, 9), 100);
    }

    #[test]
    fn fuelwood_burns_one_fuel_tick_per_tick() {
        let mut fire = Fire::default();
        let mut heat = 0.0;
        let mut taken = 0;
        assert!(fuelwood_tick(&mut fire, &mut heat, || {
            taken += 1;
            300
        }));
        assert_eq!(fire, Fire { burn: 299, max_burn: 300 });
        assert_eq!(heat, 400.0);
        // A burning fire takes no new fuel.
        assert!(fuelwood_tick(&mut fire, &mut heat, || panic!("no fuel while burning")));
        assert_eq!(taken, 1);
        // No fuel: out, no heat.
        let mut out = Fire::default();
        let mut h = 0.0;
        assert!(!fuelwood_tick(&mut out, &mut h, || 0));
        assert_eq!(h, 0.0);
    }

    #[test]
    fn a_hot_heater_warms_a_cold_one() {
        let mut hot = cell(HEAT_CAPACITY * 600.0);
        let mut cold = cell(HEAT_CAPACITY * 300.0);
        let moved = hot.conduct_into(&mut cold);
        assert!(moved > 0.0);
        assert!((hot.heat + cold.heat - HEAT_CAPACITY * 900.0).abs() < 1e-6);
        // Back the other way nothing moves (only the warmer side pushes).
        assert_eq!(cold.conduct_into(&mut hot), 0.0);
    }

    #[test]
    fn menu_data_fits_sixteen_bit_slots() {
        let view = HeatView { temperature: 1_234.4, transfer: 0.5, environment: 70.0 };
        let r = resistive_data(39_999_996, MAX_USAGE, 100, view, true);
        assert!(r.iter().all(|v| (0..=0xFFFF).contains(v)));
        assert_eq!(joined(&r, R_DATA_ENERGY), 39_999_996);
        assert_eq!(joined(&r, R_DATA_USAGE), MAX_USAGE);
        assert_eq!((r[R_DATA_TEMP], r[R_DATA_TRANSFER], r[R_DATA_LOSS]), (1_234, 500, 65_535));
        let f = fuelwood_data(Fire { burn: 70_000, max_burn: 80_000 }, view);
        assert!(f.iter().all(|v| (0..=0xFFFF).contains(v)));
        assert_eq!(joined(&f, F_DATA_BURN), 70_000);
    }

    #[test]
    fn usage_buttons_are_hit() {
        assert_eq!(usage_button_at([button_x(2) + 1.0, BUTTON_Y + 1.0]), Some(2));
        assert_eq!(usage_button_at([10.0, 10.0]), None);
    }
}
