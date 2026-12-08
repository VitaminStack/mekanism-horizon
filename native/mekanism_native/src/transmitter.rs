//! Mechanical Pipes, Pressurized Tubes, Thermodynamic Conductors (M06) and
//! Universal Cables (M03): the parts that need no Horizon types, so their tests
//! run in `logic/energy`.
//! Hooks are in `transmitters.rs`.
//!
//! Values from Mekanism 26.3: `PipeTier`, `TubeTier` (capacity, transfer rate
//! per tick), `ConductorTier` (inverse conduction 5, heat capacity 1, inverse
//! insulation 10 / 400 / 8,000 / 100,000), `CableTier` (cable capacity 8,000 /
//! 128,000 / 1,024,000 / 8,192,000), `ITileHeatHandler` (`simulateAdjacent`,
//! `simulateEnvironment`) and `HeatAPI`.
//!
//! Cables, pipes and tubes form networks (`network.rs`, host side in `transmitters.rs`): the
//! network's buffer is the sum of the shares saved in each transmitter (a cable's Horizon energy
//! buffer, a pipe's or tube's Horizon tank), its capacity the sum of the tiers' capacities. `rate`
//! is upstream's pull amount per tick (`PipeTier`/`TubeTier.getPipePullAmount`/`getTubePullAmount`).
//!
//! Conductors keep heat in their own NBT and trade it with neighbouring conductors and Heat
//! Generators the way Mekanism's heat network does: `HeatNetwork` has no shared buffer either, it
//! only runs each conductor's `simulate`.
//!
//! Not ported: the network's redstone mode, upgrading a placed transmitter, fluid leaks.

use crate::generator;
use crate::tank::Family;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Pipe,
    Tube,
    Conductor,
    Cable,
}

#[derive(Clone, Copy, Debug)]
pub struct Tier {
    pub block: &'static str,
    pub kind: Kind,
    /// mB a pipe or tube holds, or the energy a cable holds (0 for a conductor).
    pub capacity: i32,
    /// mB a pipe or tube pulls per tick through a Pull side (upstream's pull amount); a cable's is
    /// its capacity, though it pulls whatever fits (0 for a conductor).
    pub rate: i32,
    /// A conductor's `getInverseConductionInsulation`.
    pub insulation: f64,
}

const B: i32 = 1_000;
const fn buffer(block: &'static str, kind: Kind, capacity: i32, rate: i32) -> Tier {
    Tier { block, kind, capacity, rate, insulation: 0.0 }
}
const fn conductor(block: &'static str, insulation: f64) -> Tier {
    Tier { block, kind: Kind::Conductor, capacity: 0, rate: 0, insulation }
}

const fn cable(block: &'static str, capacity: i32) -> Tier {
    Tier { block, kind: Kind::Cable, capacity, rate: capacity, insulation: 0.0 }
}

pub const TRANSMITTERS: [Tier; 16] = [
    buffer("mekanism:basic_mechanical_pipe", Kind::Pipe, 2 * B, B / 4),
    buffer("mekanism:advanced_mechanical_pipe", Kind::Pipe, 8 * B, B),
    buffer("mekanism:elite_mechanical_pipe", Kind::Pipe, 32 * B, 8 * B),
    buffer("mekanism:ultimate_mechanical_pipe", Kind::Pipe, 128 * B, 32 * B),
    buffer("mekanism:basic_pressurized_tube", Kind::Tube, 4 * B, 750),
    buffer("mekanism:advanced_pressurized_tube", Kind::Tube, 16 * B, 2 * B),
    buffer("mekanism:elite_pressurized_tube", Kind::Tube, 256 * B, 64 * B),
    buffer("mekanism:ultimate_pressurized_tube", Kind::Tube, 1_024 * B, 256 * B),
    conductor("mekanism:basic_thermodynamic_conductor", 10.0),
    conductor("mekanism:advanced_thermodynamic_conductor", 400.0),
    conductor("mekanism:elite_thermodynamic_conductor", 8_000.0),
    conductor("mekanism:ultimate_thermodynamic_conductor", 100_000.0),
    cable("mekanism:basic_universal_cable", 8_000),
    cable("mekanism:advanced_universal_cable", 128_000),
    cable("mekanism:elite_universal_cable", 1_024_000),
    cable("mekanism:ultimate_universal_cable", 8_192_000),
];

pub fn tier_of(block: &str) -> Option<&'static Tier> {
    TRANSMITTERS.iter().find(|t| t.block == block)
}

impl Tier {
    /// What the buffer holds: pipes fluids, tubes chemicals.
    pub fn family(&self) -> Option<Family> {
        match self.kind {
            Kind::Pipe => Some(Family::Fluid),
            Kind::Tube => Some(Family::Chemical),
            Kind::Conductor | Kind::Cable => None,
        }
    }

    /// Whether `other` (a block id) is a transmitter this one joins up with:
    /// the same kind of any tier.
    pub fn joins(&self, other: &str) -> bool {
        tier_of(other).is_some_and(|o| o.kind == self.kind)
    }
}

/// One heat store: a conductor, or a Heat Generator seen from its neighbour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub heat: f64,
    pub capacity: f64,
    pub inverse_conduction: f64,
    pub inverse_insulation: f64,
}

const EPSILON: f64 = 1e-6;

impl Cell {
    /// A conductor (`BASIC_HEAT_CAPACITY` 1, inverse conduction 5); a new one
    /// is at the ambient temperature.
    pub fn conductor(t: &Tier, heat: Option<f64>, ambient: f64) -> Cell {
        Cell {
            heat: heat.unwrap_or(ambient),
            capacity: 1.0,
            inverse_conduction: 5.0,
            inverse_insulation: t.insulation,
        }
    }

    /// A Heat Generator's capacitor (`generator.rs` values).
    pub fn generator(heat: f64) -> Cell {
        Cell {
            heat,
            capacity: generator::HEAT_CAPACITY,
            inverse_conduction: generator::INVERSE_CONDUCTION,
            inverse_insulation: generator::INVERSE_INSULATION,
        }
    }

    pub fn temperature(&self) -> f64 {
        self.heat / self.capacity
    }

    fn handle_heat(&mut self, transfer: f64) {
        if transfer.abs() > EPSILON {
            self.heat = (self.heat + transfer).max(0.0);
        }
    }

    /// `simulateEnvironment`: loss to the air through each of the six sides.
    /// Returns the Kelvin lost (only while hotter than the air).
    pub fn environment(&mut self, ambient: f64) -> f64 {
        let mut lost = 0.0;
        for _ in 0..6 {
            let inverse = generator::AIR_INVERSE_COEFFICIENT + self.inverse_insulation + self.inverse_conduction;
            let t = (self.temperature() - ambient) / inverse;
            self.handle_heat(-t * self.capacity);
            if t > 0.0 {
                lost += t;
            }
        }
        lost
    }

    /// One side of `simulateAdjacent`: heat flows from `self` into `sink` when
    /// `self` is warmer, towards the temperature the calorimetry gives.
    /// Returns the Kelvin moved.
    pub fn conduct_into(&mut self, sink: &mut Cell) -> f64 {
        let (temp, sink_temp) = (self.temperature(), sink.temperature());
        if temp <= sink_temp {
            return 0.0;
        }
        let final_temp = (temp * self.capacity + sink_temp * sink.capacity) / (self.capacity + sink.capacity);
        let moved = (temp - final_temp) / (sink.inverse_conduction + self.inverse_conduction);
        self.handle_heat(-moved * self.capacity);
        sink.handle_heat(moved * self.capacity);
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier_values_match_mekanism() {
        let pipe = |b: &str| tier_of(b).map(|t| (t.capacity, t.rate)).unwrap();
        assert_eq!(pipe("mekanism:basic_mechanical_pipe"), (2_000, 250));
        assert_eq!(pipe("mekanism:advanced_mechanical_pipe"), (8_000, 1_000));
        assert_eq!(pipe("mekanism:elite_mechanical_pipe"), (32_000, 8_000));
        assert_eq!(pipe("mekanism:ultimate_mechanical_pipe"), (128_000, 32_000));
        assert_eq!(pipe("mekanism:basic_pressurized_tube"), (4_000, 750));
        assert_eq!(pipe("mekanism:advanced_pressurized_tube"), (16_000, 2_000));
        assert_eq!(pipe("mekanism:elite_pressurized_tube"), (256_000, 64_000));
        assert_eq!(pipe("mekanism:ultimate_pressurized_tube"), (1_024_000, 256_000));
        let insulation: Vec<f64> = TRANSMITTERS.iter().filter(|t| t.kind == Kind::Conductor).map(|t| t.insulation).collect();
        assert_eq!(insulation, [10.0, 400.0, 8_000.0, 100_000.0]);
        let cables: Vec<(&str, i32, i32)> = TRANSMITTERS
            .iter()
            .filter(|t| t.kind == Kind::Cable)
            .map(|t| (t.block, t.capacity, t.rate))
            .collect();
        assert_eq!(
            cables,
            [
                ("mekanism:basic_universal_cable", 8_000, 8_000),
                ("mekanism:advanced_universal_cable", 128_000, 128_000),
                ("mekanism:elite_universal_cable", 1_024_000, 1_024_000),
                ("mekanism:ultimate_universal_cable", 8_192_000, 8_192_000),
            ]
        );
    }


    #[test]
    fn cables_join_only_cables_and_hold_no_fluid() {
        let cable = tier_of("mekanism:basic_universal_cable").unwrap();
        assert_eq!(cable.family(), None);
        assert!(cable.joins("mekanism:ultimate_universal_cable"));
        assert!(!cable.joins("mekanism:basic_mechanical_pipe"));
        assert!(!cable.joins("mekanism:basic_energy_cube"));
    }







    #[test]
    fn families_and_joining() {
        let pipe = tier_of("mekanism:basic_mechanical_pipe").unwrap();
        let tube = tier_of("mekanism:elite_pressurized_tube").unwrap();
        assert_eq!(pipe.family(), Some(Family::Fluid));
        assert_eq!(tube.family(), Some(Family::Chemical));
        assert_eq!(tier_of("mekanism:ultimate_thermodynamic_conductor").unwrap().family(), None);
        assert!(pipe.joins("mekanism:ultimate_mechanical_pipe"));
        assert!(!pipe.joins("mekanism:basic_pressurized_tube"));
        assert!(!pipe.joins("mekanism:basic_fluid_tank"));
    }





    #[test]
    fn conductor_starts_at_ambient_and_stays_there() {
        let t = tier_of("mekanism:basic_thermodynamic_conductor").unwrap();
        let mut c = Cell::conductor(t, None, 300.0);
        assert_eq!(c.temperature(), 300.0);
        assert_eq!(c.environment(300.0), 0.0);
        assert_eq!(c.temperature(), 300.0);
    }

    #[test]
    fn environment_loss_follows_insulation() {
        let hot = |name: &str| {
            let t = tier_of(name).unwrap();
            let mut c = Cell::conductor(t, Some(400.0), 300.0);
            let lost = c.environment(300.0);
            (c.temperature(), lost)
        };
        let (basic_t, basic_lost) = hot("mekanism:basic_thermodynamic_conductor");
        let (ultimate_t, ultimate_lost) = hot("mekanism:ultimate_thermodynamic_conductor");
        // Basic: six sides of (100 K) / (10000 + 10 + 5) each, from the shrinking temperature.
        assert!(basic_t < 400.0 && basic_t > 399.0);
        assert!(basic_lost > 0.059 && basic_lost < 0.06);
        // Ultimate (100,000 insulation) loses a tenth as much.
        assert!(ultimate_t > basic_t);
        assert!(ultimate_lost < basic_lost / 9.0);
    }

    #[test]
    fn heat_flows_hot_to_cold_by_calorimetry_and_conserves_heat() {
        let t = tier_of("mekanism:basic_thermodynamic_conductor").unwrap();
        let mut hot = Cell::conductor(t, Some(600.0), 300.0);
        let mut cold = Cell::conductor(t, Some(300.0), 300.0);
        let total = hot.heat + cold.heat;
        // Equal capacities: final 450 K, moved (600 - 450) / (5 + 5) = 15 K.
        assert_eq!(hot.conduct_into(&mut cold), 15.0);
        assert_eq!((hot.heat, cold.heat), (585.0, 315.0));
        assert_eq!(hot.heat + cold.heat, total);
        // The colder one never pushes back.
        assert_eq!(cold.conduct_into(&mut hot), 0.0);
    }

    #[test]
    fn conductors_settle_on_one_temperature() {
        let t = tier_of("mekanism:basic_thermodynamic_conductor").unwrap();
        let mut line = [Cell::conductor(t, Some(900.0), 300.0), Cell::conductor(t, Some(300.0), 300.0),
                        Cell::conductor(t, Some(300.0), 300.0)];
        for _ in 0..200 {
            for i in 0..2 {
                let (a, b) = line.split_at_mut(i + 1);
                a[i].conduct_into(&mut b[0]);
                let (a, b) = line.split_at_mut(i + 1);
                b[0].conduct_into(&mut a[i]);
            }
        }
        let temps: Vec<f64> = line.iter().map(Cell::temperature).collect();
        assert!(temps.iter().all(|t| (t - 500.0).abs() < 1.0), "{temps:?}");
    }

    #[test]
    fn a_generator_warms_a_conductor() {
        let t = tier_of("mekanism:basic_thermodynamic_conductor").unwrap();
        let mut generator = Cell::generator(10.0 * 500.0);
        let mut conductor = Cell::conductor(t, None, 300.0);
        let moved = generator.conduct_into(&mut conductor);
        assert!(moved > 0.0);
        assert!(conductor.temperature() > 300.0);
        assert!(generator.temperature() < 500.0);
    }
}
