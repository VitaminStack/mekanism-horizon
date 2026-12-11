//! Machine upgrades, the energy slot and redstone control (M05/M07), Horizon-free.
//!
//! Upstream: `mekanism.common.util.UpgradeUtils` (the formulas), `mekanism.api.upgrade.Upgrade` /
//! `MekanismDatapackRegistries` (the maximum of each kind), `TileEntityMekanism` (muffling volume,
//! redstone control) and `IRedstoneControl.RedstoneControl`. Upstream 26.3 has one `mekanism:upgrade` item
//! with a data component; here each kind is its own item (`mekanism:upgrade_speed`...), since Horizon items
//! carry no such typed component.

/// `general.maxUpgradeMultiplier` (`GeneralConfig`), the default.
pub const MULTIPLIER: f64 = 10.0;

/// Upgrade kinds whose effect is implemented (Anchor and Filter on the Digital Miner and Electric Pump, `miners.rs`, `pumps.rs`). The others exist as items only (see `ITEM_ONLY`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upgrade {
    Speed,
    Energy,
    Muffling,
    Chemical,
    /// Chunk loading (`UpgradeIds.ANCHOR`, max 1): the Digital Miner. Not stored in a machine's `Installed`.
    Anchor,
    /// Heavy water from the Electric Pump (`UpgradeIds.FILTER`, max 1). Not stored in a machine's `Installed`.
    Filter,
    /// Gives the Digital Miner's replace target for free when it is cobblestone or stone (`UpgradeIds.STONE_GENERATOR`, max 1).
    StoneGenerator,
}

/// Every kind with an item here.
pub const ALL: [Upgrade; 7] = [
    Upgrade::Speed,
    Upgrade::Energy,
    Upgrade::Muffling,
    Upgrade::Chemical,
    Upgrade::Anchor,
    Upgrade::Filter,
    Upgrade::StoneGenerator,
];

/// The kinds the Digital Miner takes (`upgrade_support/digital_miner`, without stone generator and XP
/// containment, which need the replace targets and recipe XP that are not ported), by their position
/// in the miner's saved counts.
pub const MINER_KINDS: [Upgrade; 4] = [Upgrade::Speed, Upgrade::Energy, Upgrade::Anchor, Upgrade::StoneGenerator];
/// The Electric Pump (`upgrade_support/electric_pump`: simple machine + filter).
pub const PUMP_KINDS: [Upgrade; 3] = [Upgrade::Speed, Upgrade::Energy, Upgrade::Filter];
/// The Fluidic Plenisher (`SIMPLE_MACHINE_UPGRADES`).
pub const PLENISHER_KINDS: [Upgrade; 2] = [Upgrade::Speed, Upgrade::Energy];

/// NBT names of the saved count of each kind (the machines' four first, `process.rs` `UPGRADE_KEYS`).
pub const KEYS: [&str; 7] = [
    "mekanism_upgrade_speed",
    "mekanism_upgrade_energy",
    "mekanism_upgrade_muffling",
    "mekanism_upgrade_chemical",
    "mekanism_upgrade_anchor",
    "mekanism_upgrade_filter",
    "mekanism_upgrade_stone_generator",
];

/// All kinds in the order the machines store them.
pub const KINDS: [Upgrade; 4] = [Upgrade::Speed, Upgrade::Energy, Upgrade::Muffling, Upgrade::Chemical];

/// Items for the upstream upgrades whose effect needs systems that do not exist here (anchor, filter and
/// stone generator belong to the Digital Miner / Electric Pump, which have no upgrade slots here; XP
/// containment: no machine here produces XP). A machine does not take them.
pub const ITEM_ONLY: [&str; 1] = ["xp_containment"];

impl Upgrade {
    /// The item's id (`mekanism:upgrade_<name>`).
    pub fn name(self) -> &'static str {
        match self {
            Upgrade::Speed => "speed",
            Upgrade::Energy => "energy",
            Upgrade::Muffling => "muffling",
            Upgrade::Chemical => "chemical",
            Upgrade::Anchor => "anchor",
            Upgrade::Filter => "filter",
            Upgrade::StoneGenerator => "stone_generator",
        }
    }

    /// `Upgrade.max()` from `MekanismDatapackRegistries` (26.3): speed, energy and chemical 8, muffling 1
    /// (`Upgrade.create` without a maximum is 1).
    pub fn max(self) -> u32 {
        match self {
            Upgrade::Speed | Upgrade::Energy | Upgrade::Chemical => 8,
            Upgrade::Muffling | Upgrade::Anchor | Upgrade::Filter | Upgrade::StoneGenerator => 1,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Upgrade::Speed => "Speed",
            Upgrade::Energy => "Energy",
            Upgrade::Muffling => "Muffling",
            Upgrade::Chemical => "Chemical",
            Upgrade::Anchor => "Anchor",
            Upgrade::Filter => "Filter",
            Upgrade::StoneGenerator => "Stone Generator",
        }
    }

    pub fn item(self) -> &'static str {
        match self {
            Upgrade::Speed => "mekanism:upgrade_speed",
            Upgrade::Energy => "mekanism:upgrade_energy",
            Upgrade::Muffling => "mekanism:upgrade_muffling",
            Upgrade::Chemical => "mekanism:upgrade_chemical",
            Upgrade::Anchor => "mekanism:upgrade_anchor",
            Upgrade::Filter => "mekanism:upgrade_filter",
            Upgrade::StoneGenerator => "mekanism:upgrade_stone_generator",
        }
    }

    pub fn from_index(i: usize) -> Upgrade {
        KINDS[i]
    }

    pub fn from_item(item: &str) -> Option<Upgrade> {
        KINDS.into_iter().find(|u| u.item() == item)
    }

    /// The kind `item` is among `kinds`.
    pub fn from_item_in(kinds: &[Upgrade], item: &str) -> Option<Upgrade> {
        kinds.iter().copied().find(|u| u.item() == item)
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Installed upgrades of one machine, by `Upgrade::index`.
pub type Installed = [u32; 4];

/// `UpgradeUtils.fractionUpgrades`: installed over the maximum.
fn fraction(installed: u32, kind: Upgrade) -> f64 {
    installed as f64 / kind.max() as f64
}

/// `UpgradeUtils.getTicks`: the operating ticks with `speed` upgrades; never below 1.
pub fn ticks(def: u32, speed: u32) -> u32 {
    let d = def as f64 * MULTIPLIER.powf(-fraction(speed, Upgrade::Speed));
    // `MathUtils.clampToInt` truncates.
    (d.min(i32::MAX as f64) as u32).max(1)
}

/// `UpgradeUtils.getEnergyPerTick`: `ceil(def * 10^(2 * speed/8 - energy/8))`.
pub fn energy_per_tick(def: u64, speed: u32, energy: u32) -> u64 {
    let exp = 2.0 * fraction(speed, Upgrade::Speed) - fraction(energy, Upgrade::Energy);
    (def as f64 * MULTIPLIER.powf(exp)).ceil() as u64
}

/// `UpgradeUtils.getGasPerTickMeanMultiplier` of a machine that takes chemical upgrades:
/// `10^(2 * speed/8 - chemical/8)`. One that does not (`chemical` 0 then) has `10^(speed/8)`.
pub fn gas_per_tick_mean(speed: u32, chemical: u32, supports_chemical: bool) -> f64 {
    if supports_chemical {
        MULTIPLIER.powf(2.0 * fraction(speed, Upgrade::Speed) - fraction(chemical, Upgrade::Chemical))
    } else {
        MULTIPLIER.powf(fraction(speed, Upgrade::Speed))
    }
}

/// `UpgradeUtils.getBaseUsage`: the chemical a whole operation takes, from the default ticks:
/// `round(def * 10^((speed - chemical)/8))` with chemical upgrades, else `def`.
pub fn base_usage(def: u32, speed: u32, chemical: u32, supports_chemical: bool) -> u32 {
    if !supports_chemical {
        return def;
    }
    let exp = fraction(speed, Upgrade::Speed) - fraction(chemical, Upgrade::Chemical);
    (def as f64 * MULTIPLIER.powf(exp)).round().min(i32::MAX as f64) as u32
}

/// `ChemicalUsageMultiplier.constantUse`: this tick's multiplier, spreading `base_total` over the
/// operation's `ticks_required`; `used` so far, `operating` ticks done.
pub fn constant_use(base_total: u32, used: u32, ticks_required: u32, operating: u32) -> u32 {
    let remaining_base = base_total as i64 - used as i64;
    let remaining_ticks = ticks_required as i64 - operating as i64;
    if remaining_base < remaining_ticks {
        0
    } else if remaining_base == remaining_ticks || remaining_ticks <= 0 {
        1
    } else {
        (remaining_base as f64 / remaining_ticks as f64) as u32
    }
}

/// `StatUtils.inversePoisson(mean)` with `r01` the uniform random number in `[0, 1)` (injected so it
/// is testable): the randomised per-tick chemical of the Purification and Injection Chambers and the
/// Dissolution Chamber (`general randomizedConsumption`, default on).
pub fn inverse_poisson(mean: f64, r01: f64) -> u32 {
    // `StatUtils.STIRLING_COEFF`.
    const STIRLING_COEFF: f64 = 0.398_942_280_401_432_7;
    let r = r01 * mean.exp();
    let mut m = 0u32;
    let mut p = 1.0f64;
    let stirling = mean * std::f64::consts::E;
    let bound = 3.0 * mean.ceil();
    while p < r && (m as f64) < bound {
        m += 1;
        p += STIRLING_COEFF / (m as f64).sqrt() * (stirling / m as f64).powf(m as f64);
    }
    m
}

/// `UpgradeUtils.getMaxEnergy`: `def * 10^(energy/8)`, truncated.
pub fn max_energy(def: u64, energy: u32) -> u64 {
    (def as f64 * MULTIPLIER.powf(fraction(energy, Upgrade::Energy))) as u64
}

/// `TileEntityMekanism.getSoundVolume`: the looped sound's volume, `1 - muffling / max`.
pub fn volume(muffling: u32) -> f32 {
    1.0 - muffling.min(Upgrade::Muffling.max()) as f32 / Upgrade::Muffling.max() as f32
}

/// How many of `kind` can still be installed, given the stack's size.
pub fn room(installed: &Installed, kind: Upgrade) -> u32 {
    kind.max().saturating_sub(installed.get(kind.index()).copied().unwrap_or(0))
}

/// `RedstoneControl` (`IRedstoneControl`): the order is the button's cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Redstone {
    Disabled,
    High,
    Low,
    Pulse,
}

impl Redstone {
    pub fn from_index(i: i32) -> Redstone {
        match i {
            1 => Redstone::High,
            2 => Redstone::Low,
            3 => Redstone::Pulse,
            _ => Redstone::Disabled,
        }
    }

    pub fn index(self) -> i32 {
        self as i32
    }

    /// `IIncrementalEnum.getNext`: the mode after a click.
    pub fn next(self) -> Redstone {
        Redstone::from_index((self.index() + 1) % 4)
    }

    pub fn label(self) -> &'static str {
        match self {
            Redstone::Disabled => "Disabled",
            Redstone::High => "High",
            Redstone::Low => "Low",
            Redstone::Pulse => "Pulse",
        }
    }

    /// `TileEntityMekanism.isRedstoneActivated`; `last` is whether it was powered the tick before.
    pub fn active(self, powered: bool, last: bool) -> bool {
        match self {
            Redstone::Disabled => true,
            Redstone::High => powered,
            Redstone::Low => !powered,
            Redstone::Pulse => powered && !last,
        }
    }
}

/// The energy slot (`EnergyInventorySlot.fillOrConvert`): what one tick moves from the item into the machine,
/// at most the item's charge rate, what it holds and what the machine has room for.
pub fn charge(machine: i32, capacity: i32, item: i32, rate: i32) -> i32 {
    rate.min(item).min(capacity - machine).max(0)
}

/// Muffling is a machine-side matter only when it has a sound, and anything is only installed in
/// the machines of `machine::MACHINES` (all of which support speed, energy and muffling upstream).
/// What an upgrade slot may take: an upgrade item of a kind with room.
pub fn accepts(installed: &Installed, item: &str) -> bool {
    Upgrade::from_item(item).is_some_and(|u| room(installed, u) > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maximums_match_upstream() {
        assert_eq!((Upgrade::Speed.max(), Upgrade::Energy.max(), Upgrade::Muffling.max(), Upgrade::Chemical.max()), (8, 8, 1, 8));
    }

    #[test]
    fn ticks_follow_the_exponent() {
        assert_eq!(ticks(200, 0), 200);
        // 200 / 10^(1/8) = 149.98, truncated like MathUtils.clampToInt
        assert_eq!(ticks(200, 1), 149);
        // 200 / 10 at the maximum
        assert_eq!(ticks(200, 8), 20);
        assert_eq!(ticks(5, 8), 1, "never below one tick");
    }

    #[test]
    fn energy_use_is_squared_by_speed_and_eased_by_energy() {
        assert_eq!(energy_per_tick(50, 0, 0), 50);
        // speed maxed: 50 * 10^2
        assert_eq!(energy_per_tick(50, 8, 0), 5000);
        // energy maxed: 50 / 10
        assert_eq!(energy_per_tick(50, 0, 8), 5);
        // both maxed: 50 * 10^(2-1), the energy upgrade only takes the edge off.
        assert_eq!(energy_per_tick(50, 8, 8), 500);
        // ceil: 50 / 10^(1/8) = 37.5
        assert_eq!(energy_per_tick(50, 0, 1), 38);
    }

    #[test]
    fn chemical_upgrades_ease_the_gas_use() {
        // 10^(2*8/8 - 0) = 100, eased by chemical: 10^(2 - 1) = 10, none at all: 1.
        assert_eq!(gas_per_tick_mean(8, 0, true), 100.0);
        assert!((gas_per_tick_mean(8, 8, true) - 10.0).abs() < 1e-9);
        assert_eq!(gas_per_tick_mean(0, 0, true), 1.0);
        // A machine without chemical upgrades: 10^(speed/8).
        assert!((gas_per_tick_mean(8, 0, false) - 10.0).abs() < 1e-9);
        assert_eq!(base_usage(200, 8, 0, true), 2000);
        assert_eq!(base_usage(200, 0, 8, true), 20);
        assert_eq!(base_usage(200, 8, 8, true), 200);
        assert_eq!(base_usage(200, 8, 0, false), 200, "no chemical support: the operation's total stays");
    }

    #[test]
    fn constant_use_spreads_the_total_over_the_ticks() {
        // 200 total over 200 ticks: 1 each.
        assert_eq!(constant_use(200, 0, 200, 0), 1);
        // Speed 8 on a machine without chemical upgrades: still 200 in all, over 20 ticks: 10 each.
        assert_eq!(constant_use(200, 0, 20, 0), 10);
        assert_eq!(constant_use(200, 100, 20, 10), 10);
        // Used more than needed (an upgrade removed): nothing this tick.
        assert_eq!(constant_use(20, 100, 20, 10), 0);
        // Exactly one per remaining tick.
        assert_eq!(constant_use(10, 0, 10, 0), 1);
    }

    #[test]
    fn inverse_poisson_is_bounded_and_grows_with_the_roll() {
        assert_eq!(inverse_poisson(1.0, 0.0), 0);
        let low = inverse_poisson(10.0, 0.1);
        let high = inverse_poisson(10.0, 0.999);
        assert!(low <= high);
        assert!(high <= 30, "at most 3 * ceil(mean)");
        assert!(inverse_poisson(100.0, 0.9999) <= 300);
    }

    #[test]
    fn capacity_grows_with_energy_upgrades() {
        assert_eq!(max_energy(20_000, 0), 20_000);
        assert_eq!(max_energy(20_000, 8), 200_000);
    }

    #[test]
    fn muffling_lowers_the_volume() {
        assert_eq!(volume(0), 1.0);
        // One muffling upgrade is the maximum, and silences the machine (`getSoundVolume`).
        assert_eq!(volume(1), 0.0);
        assert_eq!(volume(9), 0.0);
    }

    #[test]
    fn upgrade_slot_takes_only_upgrades_with_room() {
        let mut installed: Installed = [0; 4];
        assert!(accepts(&installed, "mekanism:upgrade_speed"));
        assert!(accepts(&installed, "mekanism:upgrade_chemical"));
        assert!(!accepts(&installed, "mekanism:upgrade_anchor"));
        assert!(!accepts(&installed, "minecraft:stone"));
        installed[Upgrade::Muffling.index()] = 1;
        assert!(!accepts(&installed, "mekanism:upgrade_muffling"));
        assert_eq!(room(&installed, Upgrade::Speed), 8);
    }

    #[test]
    fn energy_slot_moves_at_most_rate_charge_and_room() {
        assert_eq!(charge(0, 100, 1_000, 40), 40, "rate caps it");
        assert_eq!(charge(0, 100, 10, 40), 10, "the item's charge caps it");
        assert_eq!(charge(90, 100, 1_000, 40), 10, "the machine's room caps it");
        assert_eq!(charge(100, 100, 1_000, 40), 0);
        assert_eq!(charge(150, 100, 1_000, 40), 0, "over capacity takes nothing");
    }

    #[test]
    fn redstone_modes() {
        assert!(Redstone::Disabled.active(false, false) && Redstone::Disabled.active(true, true));
        assert!(Redstone::High.active(true, true) && !Redstone::High.active(false, false));
        assert!(Redstone::Low.active(false, false) && !Redstone::Low.active(true, false));
        // Pulse: only on the tick the signal rises.
        assert!(Redstone::Pulse.active(true, false));
        assert!(!Redstone::Pulse.active(true, true));
        assert!(!Redstone::Pulse.active(false, false));
    }

    #[test]
    fn redstone_button_cycles_through_all_modes() {
        let mut m = Redstone::Disabled;
        let mut seen = vec![];
        for _ in 0..4 {
            seen.push(m);
            m = m.next();
        }
        assert_eq!(seen, [Redstone::Disabled, Redstone::High, Redstone::Low, Redstone::Pulse]);
        assert_eq!(m, Redstone::Disabled);
        assert_eq!(Redstone::from_index(99), Redstone::Disabled);
    }
}
