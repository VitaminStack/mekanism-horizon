//! Standalone energy logic for tests. Not yet connected to Horizon block entities.
//!
//! `cube` is the native mod's own side-config and transfer module, included by
//! path so its tests run here without building Horizon.

#[path = "../../../native/mekanism_native/src/cube.rs"]
pub mod cube;

/// The Metallurgic Infuser's Horizon-free part (buffer, operation, menu data).
#[path = "../../../native/mekanism_native/src/infuser.rs"]
pub mod infuser;

/// Item slots that fill or drain machine tanks (Wave 7).
#[path = "../../../native/mekanism_native/src/itemslots.rs"]
pub mod itemslots;
/// The electric machines' table and operation.
#[path = "../../../native/mekanism_native/src/machine.rs"]
pub mod machine;

/// Upgrades, the energy slot and redstone control (M05/M07).
#[path = "../../../native/mekanism_native/src/upgrade.rs"]
pub mod upgrade;
/// Factories: tier and type tables, slot layout, shared energy, upgrades.
#[path = "../../../native/mekanism_native/src/factory.rs"]
pub mod factory;

/// The Chargepad's values and box (Wave 5).
#[path = "../../../native/mekanism_native/src/chargepad.rs"]
pub mod chargepad;

/// The Robit's values, energy and smelting (Wave 6).
#[path = "../../../native/mekanism_native/src/robit.rs"]
pub mod robit;

#[path = "../../../native/mekanism_native/src/sorter.rs"]
pub mod sorter;

#[path = "../../../native/mekanism_native/src/card.rs"]
pub mod card;

/// What takes energy from a neighbouring Mekanism block, and how much.
#[path = "../../../native/mekanism_native/src/energy.rs"]
pub mod energy;

/// Heat and Solar Generator logic (M04).
#[path = "../../../native/mekanism_native/src/generator.rs"]
pub mod generator;

/// Fluids, chemicals and the tanks (M06).
#[path = "../../../native/mekanism_native/src/chemicals.rs"]
pub mod chemicals;
#[path = "../../../native/mekanism_native/src/tank.rs"]
pub mod tank;
/// Electric Pump and Fluidic Plenisher rules (M06).
#[path = "../../../native/mekanism_native/src/pump.rs"]
pub mod pump;

/// Mechanical Pipes, Pressurized Tubes and Thermodynamic Conductors (M06).
#[path = "../../../native/mekanism_native/src/transmitter.rs"]
pub mod transmitter;

/// Transmitter networks of cables, pipes and tubes (Wave 5).
#[path = "../../../native/mekanism_native/src/network.rs"]
pub mod network;

/// Logistical, Restrictive and Diversion Transporters (M08).
#[path = "../../../native/mekanism_native/src/transporter.rs"]
pub mod transporter;

/// Canteen, Gauge Dropper and Atomic Disassembler rules (M11).
#[path = "../../../native/mekanism_native/src/gear.rs"]
pub mod gear;
/// Module system: Meka-Tool and MekaSuit modules (W6).
#[path = "../../../native/mekanism_native/src/module.rs"]
pub mod module;
/// Bins (M08).
#[path = "../../../native/mekanism_native/src/bin.rs"]
pub mod bin;
#[path = "../../../native/mekanism_native/src/special_recipes.rs"]
pub mod special_recipes;

/// Oredictionificator rules and its generated tag table (M08).
#[path = "../../../native/mekanism_native/src/oredict_tags.rs"]
pub mod oredict_tags;
#[path = "../../../native/mekanism_native/src/oredict.rs"]
pub mod oredict;

/// Formulaic Assemblicator layout, buttons and stock control map (M05/M11).
#[path = "../../../native/mekanism_native/src/assemblicator.rs"]
pub mod assemblicator;

/// Digital Miner rules (M08).
#[path = "../../../native/mekanism_native/src/miner.rs"]
pub mod miner;
/// Seismic Vibrator and Seismic Reader (M08).
#[path = "../../../native/mekanism_native/src/seismic.rs"]
pub mod seismic;
/// Security: owners, modes, trusted lists, Security Desk (M08).
#[path = "../../../native/mekanism_native/src/security.rs"]
pub mod security;

/// Personal Chest and Personal Barrel (M08).
#[path = "../../../native/mekanism_native/src/storage.rs"]
pub mod storage;

/// General multiblock structure validation (M09).
#[path = "../../../native/mekanism_native/src/multiblock.rs"]
pub mod multiblock;
/// Dynamic Tank, Dynamic Valve and Structural Glass (M09).
#[path = "../../../native/mekanism_native/src/dynamic_tank.rs"]
pub mod dynamic_tank;
/// Induction Matrix (M09).
#[path = "../../../native/mekanism_native/src/induction.rs"]
pub mod induction;
/// Thermal Evaporation Plant (M09).
#[path = "../../../native/mekanism_native/src/evaporation.rs"]
pub mod evaporation;
/// Thermoelectric Boiler (M09).
#[path = "../../../native/mekanism_native/src/boiler.rs"]
pub mod boiler;
/// Industrial Turbine simulation logic (M09), not wired to Horizon yet.
#[path = "../../../native/mekanism_native/src/turbine.rs"]
pub mod turbine;
/// Fission Reactor simulation logic (M10), not wired to Horizon yet.
#[path = "../../../native/mekanism_native/src/fission.rs"]
pub mod fission;
// Fusion Reactor and lasers (Wave 5): structure check, plasma model, laser rules.
#[path = "../../../native/mekanism_native/src/fusion.rs"]
pub mod fusion;
#[path = "../../../native/mekanism_native/src/laser.rs"]
pub mod laser;
/// Supercritical Phase Shifter shape and polonium to antimatter process (M10, Wave 5).
#[path = "../../../native/mekanism_native/src/sps.rs"]
pub mod sps;
/// Frequency registry and shared buffers (M08).
#[path = "../../../native/mekanism_native/src/frequency.rs"]
pub mod frequency;
/// Teleporter cost, frame and status rules (M08).
#[path = "../../../native/mekanism_native/src/teleporter.rs"]
pub mod teleporter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnergyStorage {
    stored: u64,
    capacity: u64,
}

impl EnergyStorage {
    pub fn new(capacity: u64) -> Self {
        Self { stored: 0, capacity }
    }

    /// Create from a saved amount (invalid/old larger values are clamped).
    pub fn from_saved(capacity: u64, stored: u64) -> Self {
        Self { stored: stored.min(capacity), capacity }
    }

    pub fn stored(&self) -> u64 { self.stored }
    pub fn capacity(&self) -> u64 { self.capacity }

    /// Returns the amount actually accepted, without overflow.
    pub fn receive(&mut self, amount: u64) -> u64 {
        let accepted = amount.min(self.capacity - self.stored);
        self.stored += accepted;
        accepted
    }

    /// Returns the amount actually extracted.
    pub fn extract(&mut self, amount: u64) -> u64 {
        let extracted = amount.min(self.stored);
        self.stored -= extracted;
        extracted
    }

    pub fn set_capacity(&mut self, capacity: u64) {
        self.capacity = capacity;
        self.stored = self.stored.min(capacity);
    }
}

// Horizon's block capability works with i32 energy; match the Java defaults.
pub const BASIC_CUBE_CAPACITY: u64 = 4_000_000;
pub const BASIC_CUBE_TRANSFER_PER_CALL: u64 = 4_000;

/// Test-only reference model. The native Horizon hook manages live NBT itself.
pub struct BasicEnergyCube {
    energy: EnergyStorage,
}

impl Default for BasicEnergyCube {
    fn default() -> Self { Self::new() }
}

impl BasicEnergyCube {
    pub fn new() -> Self {
        Self { energy: EnergyStorage::new(BASIC_CUBE_CAPACITY) }
    }

    pub fn from_saved(stored: u64) -> Self {
        Self { energy: EnergyStorage::from_saved(BASIC_CUBE_CAPACITY, stored) }
    }

    pub fn stored(&self) -> u64 { self.energy.stored() }
    pub fn capacity(&self) -> u64 { self.energy.capacity() }

    pub fn insert(&mut self, offered: u64) -> u64 {
        self.energy.receive(offered.min(BASIC_CUBE_TRANSFER_PER_CALL))
    }

    pub fn extract(&mut self, requested: u64) -> u64 {
        self.energy.extract(requested.min(BASIC_CUBE_TRANSFER_PER_CALL))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_up_to_capacity() {
        let mut e = EnergyStorage::new(100);
        assert_eq!(e.receive(60), 60);
        assert_eq!(e.receive(70), 40);
        assert_eq!(e.stored(), 100);
    }

    #[test]
    fn cannot_extract_more_than_stored() {
        let mut e = EnergyStorage::new(100);
        assert_eq!(e.receive(30), 30);
        assert_eq!(e.extract(50), 30);
        assert_eq!(e.stored(), 0);
    }

    #[test]
    fn capacity_decrease_clamps_storage() {
        let mut e = EnergyStorage::new(200);
        e.receive(150);
        e.set_capacity(75);
        assert_eq!(e.stored(), 75);
        assert_eq!(e.capacity(), 75);
    }

    #[test]
    fn handles_maximum_values_without_overflow() {
        let mut e = EnergyStorage::new(u64::MAX);
        assert_eq!(e.receive(u64::MAX), u64::MAX);
        assert_eq!(e.receive(1), 0);
        assert_eq!(e.extract(u64::MAX), u64::MAX);
    }
    #[test]
    fn basic_cube_uses_mekanism_default_limits() {
        let mut cube = BasicEnergyCube::new();
        assert_eq!(cube.capacity(), 4_000_000);
        assert_eq!(cube.insert(100_000), 4_000);
        assert_eq!(cube.stored(), 4_000);
        assert_eq!(cube.extract(100_000), 4_000);
        assert_eq!(cube.stored(), 0);
    }

    #[test]
    fn basic_cube_restores_saved_energy() {
        let cube = BasicEnergyCube::from_saved(3_250_000);
        assert_eq!(cube.stored(), 3_250_000);
        let mut reloaded = BasicEnergyCube::from_saved(cube.stored());
        assert_eq!(reloaded.extract(9_000), 4_000);
    }

    #[test]
    fn basic_cube_clamps_corrupt_saved_amount() {
        let cube = BasicEnergyCube::from_saved(u64::MAX);
        assert_eq!(cube.stored(), BASIC_CUBE_CAPACITY);
    }

}

/// Radiation: sources, doses, Hazmat shielding, Radioactive Waste Barrel (M10).
#[path = "../../../native/mekanism_native/src/radiation.rs"]
pub mod radiation;
/// QIO drives, network and rules (M08).
#[path = "../../../native/mekanism_native/src/qio.rs"]
pub mod qio;
/// Side configuration and Configurator modes (Wave 4, sided I/O).
#[path = "../../../native/mekanism_native/src/sideconfig.rs"]
pub mod sideconfig;

/// Mekanism Tools' spawn equipment rolls (M12, `MobEquipmentHelper`).
#[path = "../../../native/mekanism_native/src/mob_gear.rs"]
pub mod mob_gear;
#[path = "../../../native/mekanism_native/src/balloon_logic.rs"]
pub mod balloon_logic;
#[path = "../../../native/mekanism_native/src/baby_logic.rs"]
pub mod baby_logic;


/// Resistive and Fuelwood Heater rules and values (Wave 6).
#[path = "../../../native/mekanism_native/src/heater.rs"]
pub mod heater;
/// Dimensional Stabilizer grid, usage and tickets diff (Wave 6).
#[path = "../../../native/mekanism_native/src/stabilizer.rs"]
pub mod stabilizer;
/// Cardboard Box refusals (Wave 6).
#[path = "../../../native/mekanism_native/src/cardboard.rs"]
pub mod cardboard;
