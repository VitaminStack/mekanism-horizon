//! Laser, Laser Amplifier and Laser Tractor Beam (M10). Host-free rules and values only, so
//! their tests run in `logic/energy`; the Horizon glue is `lasers.rs`
//! (`docs/sessions/w5-fusion-lasers.md`).
//!
//! Ported from Mekanism 26.3 (`src/main/java/mekanism/common/`):
//! - `tile/laser/TileEntityBasicLaser.java`: firing (energy taken per tick, beam scale, entity
//!   damage `energy / energyPerDamage`, fire ticks, digging progress against
//!   `hardness x energyPerHardness`, receptors that take the energy instead of being dug);
//! - `tile/laser/TileEntityLaser.java`: fires `usage.laser` per tick;
//! - `tile/laser/TileEntityLaserAmplifier.java`: fires its whole buffer clamped to the min/max
//!   thresholds every `delay + 1` ticks while its redstone control allows it, redstone output modes;
//! - `tile/laser/TileEntityLaserTractorBeam.java`: keeps drops and hit items in 27 slots;
//! - `config/GeneralConfig.java:218-225` (`laser.range` 64, `energyPerHardness` 100,000,
//!   `energyPerDamage` 2,500), `config/UsageConfig.java:93` (`laser` 20 FE/t),
//!   `config/StorageConfig.java:20-23` (amplifier and tractor beam 5,000,000 FE),
//!   `block/attribute/AttributeEnergy.java:15` (a machine's buffer is 4 x its usage);
//! - `util/MekanismUtils.java:480` `redstoneLevelFromContents`.

use crate::upgrade::Redstone;

pub const LASER: &str = "mekanism:laser";
pub const AMPLIFIER: &str = "mekanism:laser_amplifier";
pub const TRACTOR_BEAM: &str = "mekanism:laser_tractor_beam";

/// `UsageConfig.laser`: what the Laser fires per tick (FE).
pub const USAGE: i32 = 20;
/// `AttributeEnergy.STORAGE_MULTIPLIER` x usage: the Laser's buffer.
pub const LASER_CAPACITY: i32 = 4 * USAGE;
/// `StorageConfig.laserAmplifier`.
pub const AMPLIFIER_CAPACITY: i32 = 5_000_000;
/// `StorageConfig.laserTractorBeam`.
pub const TRACTOR_CAPACITY: i32 = 5_000_000;
/// `GeneralConfig.laserRange` (blocks).
pub const RANGE: f64 = 64.0;
/// `GeneralConfig.laserEnergyPerHardness`: energy that digs one point of hardness.
pub const ENERGY_PER_HARDNESS: f64 = 100_000.0;
/// `GeneralConfig.laserEnergyPerDamage`: energy per point of damage.
pub const ENERGY_PER_DAMAGE: f64 = 2_500.0;
/// The Laser Tractor Beam's slots (9 x 3 `OutputInventorySlot`s).
pub const TRACTOR_SLOTS: u32 = 27;
/// The damage type the beam hurts with (`MekanismDamageTypes.LASER`).
pub const DAMAGE_TYPE: &str = "mekanism:laser";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Laser,
    Amplifier,
    TractorBeam,
}

pub fn find(block: &str) -> Option<Kind> {
    match block {
        LASER => Some(Kind::Laser),
        AMPLIFIER => Some(Kind::Amplifier),
        TRACTOR_BEAM => Some(Kind::TractorBeam),
        _ => None,
    }
}

impl Kind {
    pub fn capacity(self) -> i32 {
        match self {
            Kind::Laser => LASER_CAPACITY,
            Kind::Amplifier => AMPLIFIER_CAPACITY,
            Kind::TractorBeam => TRACTOR_CAPACITY,
        }
    }

    /// Whether a laser beam hitting this block gives it the energy (`ILaserReceptor`,
    /// `canLasersDig` false) instead of digging it.
    pub fn is_receptor(self) -> bool {
        self != Kind::Laser
    }

    /// Whether cables and cubes may fill it: only the plain Laser (`BasicEnergyContainer.notExternal`
    /// on the receptors, which take laser energy only).
    pub fn takes_external_energy(self) -> bool {
        self == Kind::Laser
    }
}

/// `TileEntityBasicLaser.getEnergyScale`: the beam's width, 0.1..0.6 blocks for the usual amounts.
pub fn energy_scale(energy: i32) -> f32 {
    (energy as f32 / USAGE as f32 / 10.0).min(0.6)
}

/// The box the beam sweeps (`getLaserBox`): from the firing face to `to`, widened across the beam
/// by half the scale.
pub fn beam_box(from: [f64; 3], to: [f64; 3], axis: usize, scale: f32) -> ([f64; 3], [f64; 3]) {
    let half = scale as f64 / 2.0;
    let mut lo = [0.0; 3];
    let mut hi = [0.0; 3];
    for a in 0..3 {
        let grow = if a == axis { 0.0 } else { half };
        lo[a] = from[a].min(to[a]) - grow;
        hi[a] = from[a].max(to[a]) + grow;
    }
    (lo, hi)
}

/// Damage the remaining beam energy does to an entity (`remainingEnergy / energyPerDamage`).
pub fn damage(energy: i32) -> f32 {
    (energy.max(0) as f64 / ENERGY_PER_DAMAGE) as f32
}

/// Ticks a hit entity burns (`igniteForTicks(clampToInt(value))`).
pub fn fire_ticks(energy: i32) -> i32 {
    (energy.max(0) as f64 / ENERGY_PER_DAMAGE).min(i32::MAX as f64) as i32
}

/// Energy a dealt damage used up (`clampToInt(energyPerDamage * damage)`), never more than there was.
pub fn energy_for_damage(damage: f32, energy: i32) -> i32 {
    ((ENERGY_PER_DAMAGE * damage.max(0.0) as f64).min(i32::MAX as f64) as i32).min(energy.max(0))
}

/// One tick of digging the block the beam ends on: the progress grows by the remaining energy; at
/// `hardness x energyPerHardness` the block breaks and the progress starts over. A negative hardness
/// (bedrock) is never dug. Returns the new progress and whether the block breaks now.
pub fn dig(progress: i64, energy: i32, hardness: f32) -> (i64, bool) {
    if hardness < 0.0 || energy <= 0 {
        return (progress, false);
    }
    let progress = progress.saturating_add(energy as i64);
    if progress as f64 >= hardness as f64 * ENERGY_PER_HARDNESS {
        (0, true)
    } else {
        (progress, false)
    }
}

/// `TileEntityLaserAmplifier.RedstoneOutput`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Output {
    #[default]
    Off,
    /// 15 while the beam hits an entity.
    EntityDetection,
    /// The stored energy as a signal of 0..15.
    EnergyContents,
}

impl Output {
    pub fn from_index(i: i32) -> Output {
        match i {
            1 => Output::EntityDetection,
            2 => Output::EnergyContents,
            _ => Output::Off,
        }
    }

    pub fn index(self) -> i32 {
        self as i32
    }

    pub fn next(self) -> Output {
        Output::from_index((self.index() + 1) % 3)
    }

    pub fn label(self) -> &'static str {
        match self {
            Output::Off => "Off",
            Output::EntityDetection => "Entity Detection",
            Output::EnergyContents => "Energy Contents",
        }
    }
}

/// `MekanismUtils.redstoneLevelFromContents` (`Mth.lerpDiscrete`): 0 when empty, else 1..15.
pub fn redstone_from_contents(amount: i64, capacity: i64) -> i32 {
    if capacity <= 0 || amount <= 0 {
        return 0;
    }
    let fraction = (amount as f64 / capacity as f64) as f32;
    (1 + (fraction * 14.0).floor() as i32).min(15)
}

/// The Laser Amplifier's settings and counter (`TileEntityLaserAmplifier`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Amplifier {
    pub min: i32,
    pub max: i32,
    /// Ticks to wait between shots (0: every tick).
    pub delay: i32,
    pub ticks: i32,
    pub output: Output,
    pub redstone: Redstone,
}

impl Default for Amplifier {
    fn default() -> Self {
        Amplifier { min: 0, max: AMPLIFIER_CAPACITY, delay: 0, ticks: 0, output: Output::Off, redstone: Redstone::Disabled }
    }
}

impl Amplifier {
    /// `updateMinThreshold`: at most the capacity; a minimum above the maximum lifts the maximum.
    pub fn set_min(&mut self, target: i32) {
        self.min = target.clamp(0, AMPLIFIER_CAPACITY);
        if self.min > self.max {
            self.max = self.min;
        }
    }

    /// `updateMaxThreshold`: a maximum below the minimum lowers the minimum.
    pub fn set_max(&mut self, target: i32) {
        self.max = target.clamp(0, AMPLIFIER_CAPACITY);
        if self.max < self.min {
            self.min = self.max;
        }
    }

    pub fn set_delay(&mut self, delay: i32) {
        self.delay = delay.max(0);
    }

    /// `onUpdateServer` (the delay counter) and `toFire`: what one tick fires out of `stored`.
    /// `allowed` is the redstone control's verdict (`canFunction`).
    pub fn tick(&mut self, stored: i32, allowed: bool) -> i32 {
        if self.ticks < self.delay {
            self.ticks += 1;
        } else {
            self.ticks = 0;
        }
        if self.ticks >= self.delay && allowed {
            stored.clamp(self.min, self.max)
        } else {
            0
        }
    }

    /// `getRedstoneLevel`.
    pub fn redstone_level(&self, hit_entity: bool, stored: i32) -> i32 {
        match self.output {
            Output::EnergyContents => redstone_from_contents(stored as i64, AMPLIFIER_CAPACITY as i64),
            Output::EntityDetection if hit_entity => 15,
            _ => 0,
        }
    }
}

/// What a laser fires this tick out of `stored`: the Laser its usage, the Tractor Beam its whole
/// buffer, the Amplifier as `Amplifier::tick` says. A shot happens only when the buffer holds all of it
/// (`fireLaser`: `extract(toFire) == toFire`).
pub fn to_fire(kind: Kind, stored: i32, amplifier: Option<&mut Amplifier>, allowed: bool) -> i32 {
    let want = match (kind, amplifier) {
        (Kind::Laser, _) => USAGE,
        (Kind::TractorBeam, _) => stored,
        (Kind::Amplifier, Some(a)) => a.tick(stored, allowed),
        (Kind::Amplifier, None) => 0,
    };
    if want > 0 && stored >= want { want } else { 0 }
}

// --- Laser Amplifier screen (`GuiLaserAmplifier`): text fields become step buttons ---

pub const DATA_ENERGY: usize = 0;
pub const DATA_MIN: usize = 1;
pub const DATA_MAX: usize = 2;
pub const DATA_DELAY: usize = 3;
pub const DATA_OUTPUT: usize = 4;
pub const DATA_REDSTONE: usize = 5;
pub const DATA_FIRED: usize = 6;
pub const AMPLIFIER_DATA_LEN: usize = 7;
/// The Tractor Beam's screen: energy and the last shot.
pub const TRACTOR_DATA_LEN: usize = 2;

pub fn amplifier_data(a: &Amplifier, stored: i32, fired: i32) -> [i32; AMPLIFIER_DATA_LEN] {
    [stored, a.min, a.max, a.delay, a.output.index(), a.redstone.index(), fired]
}

/// Buttons: threshold steps (x10 up / down for min and max, the delay by one), output and redstone mode.
pub const BUTTON_MIN_DOWN: i32 = 300;
pub const BUTTON_MIN_UP: i32 = 301;
pub const BUTTON_MAX_DOWN: i32 = 302;
pub const BUTTON_MAX_UP: i32 = 303;
pub const BUTTON_DELAY_DOWN: i32 = 304;
pub const BUTTON_DELAY_UP: i32 = 305;
pub const BUTTON_OUTPUT: i32 = 306;
pub const BUTTON_REDSTONE: i32 = 307;

pub const BUTTONS: [(i32, [f32; 4], &str); 8] = [
    (BUTTON_MIN_DOWN, [110.0, 20.0, 14.0, 12.0], "/"),
    (BUTTON_MIN_UP, [126.0, 20.0, 14.0, 12.0], "x"),
    (BUTTON_MAX_DOWN, [110.0, 34.0, 14.0, 12.0], "/"),
    (BUTTON_MAX_UP, [126.0, 34.0, 14.0, 12.0], "x"),
    (BUTTON_DELAY_DOWN, [110.0, 48.0, 14.0, 12.0], "-"),
    (BUTTON_DELAY_UP, [126.0, 48.0, 14.0, 12.0], "+"),
    (BUTTON_OUTPUT, [8.0, 64.0, 100.0, 12.0], "Output"),
    (BUTTON_REDSTONE, [110.0, 64.0, 58.0, 12.0], "Redstone"),
];

/// A threshold step: a factor of 10 (from 0, up goes to 1), as the text field's digits.
pub fn step_threshold(value: i32, up: bool) -> i32 {
    if up {
        if value <= 0 { 1 } else { value.saturating_mul(10).min(AMPLIFIER_CAPACITY) }
    } else {
        value / 10
    }
}

/// Apply a screen button to the amplifier's settings.
pub fn amplifier_button(a: &mut Amplifier, id: i32) {
    match id {
        BUTTON_MIN_DOWN => a.set_min(step_threshold(a.min, false)),
        BUTTON_MIN_UP => a.set_min(step_threshold(a.min, true)),
        BUTTON_MAX_DOWN => a.set_max(step_threshold(a.max, false)),
        BUTTON_MAX_UP => a.set_max(step_threshold(a.max, true)),
        BUTTON_DELAY_DOWN => a.set_delay(a.delay - 1),
        BUTTON_DELAY_UP => a.set_delay(a.delay.saturating_add(1)),
        BUTTON_OUTPUT => a.output = a.output.next(),
        BUTTON_REDSTONE => a.redstone = a.redstone.next(),
        _ => {}
    }
}

pub fn amplifier_lines(data: &[i32]) -> Vec<String> {
    let d = |i: usize| data.get(i).copied().unwrap_or(0);
    vec![
        format!("Energy: {} / {} FE", d(DATA_ENERGY), AMPLIFIER_CAPACITY),
        format!("Min: {} FE", d(DATA_MIN)),
        format!("Max: {} FE", d(DATA_MAX)),
        format!("Delay: {} t", d(DATA_DELAY)),
        format!("Firing: {} FE", d(DATA_FIRED)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_buffers() {
        assert_eq!(find(LASER), Some(Kind::Laser));
        assert_eq!(find("mekanism:laser_amplifier"), Some(Kind::Amplifier));
        assert_eq!(find("mekanism:laser_tractor_beam"), Some(Kind::TractorBeam));
        assert_eq!(find("mekanism:crusher"), None);
        assert_eq!(Kind::Laser.capacity(), 80);
        assert_eq!(Kind::Amplifier.capacity(), 5_000_000);
        assert!(!Kind::Laser.is_receptor() && Kind::Amplifier.is_receptor() && Kind::TractorBeam.is_receptor());
        assert!(Kind::Laser.takes_external_energy() && !Kind::TractorBeam.takes_external_energy());
    }

    #[test]
    fn laser_fires_its_usage_only_with_a_full_shot() {
        assert_eq!(to_fire(Kind::Laser, 80, None, true), 20);
        assert_eq!(to_fire(Kind::Laser, 19, None, true), 0);
        assert_eq!(to_fire(Kind::TractorBeam, 1234, None, true), 1234);
        assert_eq!(to_fire(Kind::TractorBeam, 0, None, true), 0);
    }

    #[test]
    fn beam_scale_and_damage() {
        assert!((energy_scale(20) - 0.1).abs() < 1e-6);
        assert!((energy_scale(1_000_000) - 0.6).abs() < 1e-6);
        assert!((damage(20) - 0.008).abs() < 1e-6);
        assert!((damage(5_000_000) - 2_000.0).abs() < 1e-3);
        assert_eq!(fire_ticks(20), 0);
        assert_eq!(fire_ticks(25_000), 10);
        assert_eq!(energy_for_damage(4.0, 1_000_000), 10_000);
        assert_eq!(energy_for_damage(4.0, 5_000), 5_000);
    }

    #[test]
    fn beam_box_is_widened_across_the_beam() {
        let (lo, hi) = beam_box([0.5, 1.001, 0.5], [0.5, 10.0, 0.5], 1, 0.2);
        assert!((lo[0] - 0.4).abs() < 1e-6 && (hi[0] - 0.6).abs() < 1e-6);
        assert!((lo[1] - 1.001).abs() < 1e-9 && (hi[1] - 10.0).abs() < 1e-9);
    }

    #[test]
    fn digging_needs_hardness_times_energy_per_hardness() {
        // Stone (1.5) takes 150,000 FE: a Laser (20 FE/t) needs 7,500 ticks.
        let mut p = 0;
        let mut ticks = 0;
        loop {
            ticks += 1;
            let (next, broke) = dig(p, 20, 1.5);
            p = next;
            if broke {
                break;
            }
        }
        assert_eq!(ticks, 7_500);
        assert_eq!(p, 0, "progress starts over");
        assert_eq!(dig(0, 1_000_000, -1.0), (0, false), "bedrock");
        assert_eq!(dig(0, 1, 0.0), (0, true), "instant blocks break at once");
    }

    #[test]
    fn amplifier_thresholds_and_delay() {
        let mut a = Amplifier::default();
        assert_eq!(a.tick(5_000, true), 5_000);
        a.set_min(1_000);
        a.set_max(500);
        assert_eq!((a.min, a.max), (500, 500), "a lower max pulls the min down");
        a.set_min(2_000);
        assert_eq!((a.min, a.max), (2_000, 2_000), "a higher min pushes the max up");
        a.set_max(i32::MAX);
        assert_eq!(a.max, AMPLIFIER_CAPACITY);
        // Below the minimum it fires the minimum, which only happens with that much stored.
        assert_eq!(to_fire(Kind::Amplifier, 1_000, Some(&mut a), true), 0);
        assert_eq!(to_fire(Kind::Amplifier, 3_000, Some(&mut a), true), 3_000);
        assert_eq!(to_fire(Kind::Amplifier, 3_000, Some(&mut a), false), 0, "redstone control");
        let mut b = Amplifier { delay: 2, ..Amplifier::default() };
        let shots: Vec<i32> = (0..6).map(|_| b.tick(100, true)).collect();
        assert_eq!(shots, [0, 100, 0, 0, 100, 0], "one shot every delay + 1 ticks");
    }

    #[test]
    fn amplifier_redstone_output() {
        let mut a = Amplifier::default();
        assert_eq!(a.redstone_level(true, 5_000_000), 0);
        a.output = Output::EntityDetection;
        assert_eq!(a.redstone_level(true, 0), 15);
        assert_eq!(a.redstone_level(false, 0), 0);
        a.output = Output::EnergyContents;
        assert_eq!(a.redstone_level(false, 0), 0);
        assert_eq!(a.redstone_level(false, 1), 1);
        assert_eq!(a.redstone_level(false, AMPLIFIER_CAPACITY), 15);
        assert_eq!(a.redstone_level(false, AMPLIFIER_CAPACITY / 2), 8);
    }

    #[test]
    fn amplifier_buttons() {
        let mut a = Amplifier::default();
        amplifier_button(&mut a, BUTTON_MIN_UP);
        assert_eq!(a.min, 1);
        amplifier_button(&mut a, BUTTON_MIN_UP);
        assert_eq!(a.min, 10);
        amplifier_button(&mut a, BUTTON_MAX_DOWN);
        assert_eq!(a.max, 500_000);
        amplifier_button(&mut a, BUTTON_DELAY_DOWN);
        assert_eq!(a.delay, 0, "never negative");
        amplifier_button(&mut a, BUTTON_DELAY_UP);
        assert_eq!(a.delay, 1);
        amplifier_button(&mut a, BUTTON_OUTPUT);
        assert_eq!(a.output, Output::EntityDetection);
        amplifier_button(&mut a, BUTTON_REDSTONE);
        assert_eq!(a.redstone, Redstone::High);
        assert_eq!(amplifier_data(&a, 7, 3), [7, 10, 500_000, 1, 1, 1, 3]);
    }
}
