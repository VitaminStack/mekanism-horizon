//! QIO (M08), the parts that need no Horizon types, so their tests run in `logic/energy`.
//! The host side is `qios.rs`.
//!
//! Mekanism 26.3 (`content/qio/QIOFrequency`, `QIODriveData`, `MekanismItems.registerQIODrive`,
//! `tile/qio/*`): a QIO network is a frequency (the `frequency.rs` registry, kind `Qio`). Its
//! storage is the drives in the Drive Arrays bound to it; each drive holds at most `count` items
//! of at most `types` different kinds. Dashboards, Importers, Exporters and Redstone Adapters on
//! the same frequency put items in and take them out.
//!
//! The drives' contents live only in the drive stacks (as Mekanism's `DRIVE_CONTENTS`
//! component), so a drive taken out of its array keeps its items. `Network` is a view over the
//! drives the host found this tick; the host writes back every drive that changed.
//!
//! Item types are plain item ids: a stack with components (enchantments, contents) is refused.

use std::collections::BTreeMap;

/// A QIO drive: `MekanismItems.registerQIODrive(name, tier, count, types)`.
#[derive(Debug, PartialEq, Eq)]
pub struct DriveTier {
    pub item: &'static str,
    pub count: u64,
    pub types: usize,
}

pub const DRIVES: [DriveTier; 4] = [
    DriveTier { item: "mekanism:qio_drive_base", count: 16_000, types: 128 },
    DriveTier { item: "mekanism:qio_drive_hyper_dense", count: 128_000, types: 256 },
    DriveTier { item: "mekanism:qio_drive_time_dilating", count: 1_048_000, types: 1_024 },
    DriveTier { item: "mekanism:qio_drive_supermassive", count: 16_000_000_000, types: 8_192 },
];

pub fn drive_tier(item: &str) -> Option<&'static DriveTier> {
    DRIVES.iter().find(|d| d.item == item)
}

/// `TileEntityQIODriveArray.DRIVE_SLOTS`.
pub const DRIVE_SLOTS: usize = 12;

/// `TileEntityQIOImporter`/`Exporter.MAX_DELAY`: one transfer every half second.
pub const TRANSFER_DELAY: i64 = 10;

/// `TileEntityQIOFilterHandler`: items and types per transfer, `base + base * speed / 2`
/// rounded (64 to 320 items, 1 to 5 types for 0 to 8 Speed Upgrades).
pub fn transit(speed_upgrades: u32) -> (u32, u32) {
    let effect = |base: u32| ((base as f32) + (base * speed_upgrades) as f32 / 2.0).round() as u32;
    (effect(64), effect(1))
}

/// One drive's contents (`QIODriveData`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    pub tier: &'static DriveTier,
    items: BTreeMap<String, u64>,
}

impl Drive {
    pub fn new(tier: &'static DriveTier) -> Drive {
        Drive { tier, items: BTreeMap::new() }
    }

    /// A drive loaded from its saved pairs. Like `addTypeFromSaved`, empty entries are dropped;
    /// saved data is trusted as Mekanism trusts it (not clamped to the capacity).
    pub fn load(tier: &'static DriveTier, pairs: impl IntoIterator<Item = (String, u64)>) -> Drive {
        let items = pairs.into_iter().filter(|(id, n)| !id.is_empty() && *n > 0).collect();
        Drive { tier, items }
    }

    /// What the drive holds, for saving.
    pub fn pairs(&self) -> impl Iterator<Item = (&str, u64)> {
        self.items.iter().map(|(id, n)| (id.as_str(), *n))
    }

    pub fn count(&self) -> u64 {
        self.items.values().sum()
    }

    pub fn types(&self) -> usize {
        self.items.len()
    }

    pub fn stored(&self, id: &str) -> u64 {
        self.items.get(id).copied().unwrap_or(0)
    }

    /// `QIODriveData.add`: what fit.
    pub fn add(&mut self, id: &str, amount: u64) -> u64 {
        let count = self.count();
        if count >= self.tier.count {
            return 0;
        }
        if !self.items.contains_key(id) && self.types() >= self.tier.types {
            return 0;
        }
        let add = amount.min(self.tier.count - count);
        if add > 0 {
            *self.items.entry(id.to_owned()).or_insert(0) += add;
        }
        add
    }

    /// `QIODriveData.remove`: what was there.
    pub fn remove(&mut self, id: &str, amount: u64) -> u64 {
        let Some(have) = self.items.get_mut(id) else { return 0 };
        let take = amount.min(*have);
        *have -= take;
        if *have == 0 {
            self.items.remove(id);
        }
        take
    }
}

/// The drives of one frequency, in the order the host found them (array by array, slot by slot).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Network {
    pub drives: Vec<Drive>,
}

impl Network {
    pub fn count(&self) -> u64 {
        self.drives.iter().map(Drive::count).sum()
    }

    pub fn capacity(&self) -> u64 {
        self.drives.iter().map(|d| d.tier.count).sum()
    }

    /// Distinct item types over all drives (`itemDataMap.size()`).
    pub fn types(&self) -> usize {
        self.list().len()
    }

    pub fn type_capacity(&self) -> usize {
        self.drives.iter().map(|d| d.tier.types).sum()
    }

    pub fn stored(&self, id: &str) -> u64 {
        self.drives.iter().map(|d| d.stored(id)).sum()
    }

    /// Every stored type and its total, most first, then by id (the Dashboard's order).
    pub fn list(&self) -> Vec<(String, u64)> {
        let mut totals: BTreeMap<&str, u64> = BTreeMap::new();
        for d in &self.drives {
            for (id, n) in d.pairs() {
                *totals.entry(id).or_insert(0) += n;
            }
        }
        let mut list: Vec<(String, u64)> = totals.into_iter().map(|(id, n)| (id.to_owned(), n)).collect();
        list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        list
    }

    /// `QIOFrequency.massInsert`: refused when the network is full or has no room for another
    /// type; else the drives that already hold the type first, then any drive, in order.
    pub fn insert(&mut self, id: &str, amount: u64) -> u64 {
        if amount == 0 || self.count() >= self.capacity() {
            return 0;
        }
        let known = self.stored(id) > 0;
        if !known && self.types() >= self.type_capacity() {
            return 0;
        }
        let mut added = 0;
        for d in self.drives.iter_mut().filter(|d| d.stored(id) > 0) {
            added += d.add(id, amount - added);
            if added == amount {
                return added;
            }
        }
        for d in &mut self.drives {
            added += d.add(id, amount - added);
            if added == amount {
                break;
            }
        }
        added
    }

    /// `QIOFrequency.massExtract`: from the drives that hold the type, in order.
    pub fn extract(&mut self, id: &str, amount: u64) -> u64 {
        let mut removed = 0;
        for d in &mut self.drives {
            if removed == amount {
                break;
            }
            removed += d.remove(id, amount - removed);
        }
        removed
    }
}

/// Whether an Importer takes, or a filtered Exporter sends, item `id`: with filters only those;
/// without, only when the block's "without filter" switch is on
/// (Importer default on, Exporter default off: `DEFAULT_IMPORT/EXPORT_WITHOUT_FILTER`).
pub fn passes(filters: &[String], without_filter: bool, id: &str) -> bool {
    if filters.is_empty() { without_filter } else { filters.iter().any(|f| f == id) }
}

/// What an Exporter sends next: the first type (filters in order, else the stored list) that the
/// network holds, and how many (at most `max_count` and one stack).
pub fn export_next(network: &Network, filters: &[String], without_filter: bool, max_count: u64, stack: impl Fn(&str) -> u64) -> Option<(String, u64)> {
    let candidates: Vec<String> = if filters.is_empty() {
        if !without_filter {
            return None;
        }
        network.list().into_iter().map(|(id, _)| id).collect()
    } else {
        filters.to_vec()
    };
    candidates.into_iter().find_map(|id| {
        let n = network.stored(&id).min(max_count).min(stack(&id));
        (n > 0).then_some((id, n))
    })
}

/// `TileEntityQIORedstoneAdapter`: on when the stored amount reaches the threshold (and is not
/// zero), flipped by `inverted`.
pub fn emits(stored: u64, threshold: u64, inverted: bool) -> bool {
    (stored > 0 && stored >= threshold) != inverted
}

/// The Dashboard's pages of `per_page` types.
pub fn pages(types: usize, per_page: usize) -> usize {
    types.div_ceil(per_page).max(1)
}

/// Menu data are 16-bit values: an amount up to 2^48 in three entries, low first.
pub fn encode48(v: u64) -> [i32; 3] {
    let v = v.min((1 << 48) - 1);
    [(v & 0xFFFF) as i32, ((v >> 16) & 0xFFFF) as i32, ((v >> 32) & 0xFFFF) as i32]
}

pub fn decode48(d: &[i32]) -> u64 {
    (0..3).map(|i| (d.get(i).copied().unwrap_or(0) as u64 & 0xFFFF) << (16 * i)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Drive {
        Drive::new(&DRIVES[0])
    }

    #[test]
    fn drive_tiers_are_mekanisms() {
        assert_eq!(drive_tier("mekanism:qio_drive_base").map(|d| (d.count, d.types)), Some((16_000, 128)));
        assert_eq!(drive_tier("mekanism:qio_drive_hyper_dense").map(|d| (d.count, d.types)), Some((128_000, 256)));
        assert_eq!(drive_tier("mekanism:qio_drive_time_dilating").map(|d| (d.count, d.types)), Some((1_048_000, 1_024)));
        assert_eq!(drive_tier("mekanism:qio_drive_supermassive").map(|d| (d.count, d.types)), Some((16_000_000_000, 8_192)));
        assert!(drive_tier("minecraft:stone").is_none());
    }

    #[test]
    fn a_drive_keeps_its_count_and_type_limits() {
        let mut d = base();
        assert_eq!(d.add("a", 15_990), 15_990);
        assert_eq!(d.add("b", 100), 10, "only up to 16,000 items");
        assert_eq!(d.add("c", 1), 0, "full");
        assert_eq!(d.remove("a", 20_000), 15_990);
        assert_eq!(d.stored("a"), 0);
        assert_eq!(d.types(), 1, "an emptied type no longer counts");

        let mut d = base();
        for i in 0..128 {
            assert_eq!(d.add(&format!("t{i}"), 1), 1);
        }
        assert_eq!(d.add("new", 1), 0, "128 types");
        assert_eq!(d.add("t5", 3), 3, "a known type still fits");
    }

    #[test]
    fn insert_prefers_drives_that_hold_the_type_then_slot_order() {
        let mut first = base();
        first.add("x", 10);
        let mut second = base();
        second.add("stone", 5);
        let mut n = Network { drives: vec![first, second] };
        assert_eq!(n.insert("stone", 7), 7);
        assert_eq!(n.drives[1].stored("stone"), 12, "the drive that holds stone");
        assert_eq!(n.drives[0].stored("stone"), 0);
        assert_eq!(n.insert("dirt", 3), 3);
        assert_eq!(n.drives[0].stored("dirt"), 3, "a new type goes to the first drive");
        // Overflow spills into the next drive.
        assert_eq!(n.insert("dirt", 40_000), 32_000 - 25);
        assert_eq!(n.count(), n.capacity());
        assert_eq!(n.insert("dirt", 1), 0, "full");
    }

    #[test]
    fn insert_and_extract_conserve_items() {
        let mut n = Network { drives: vec![base(), Drive::new(&DRIVES[1]), base()] };
        let mut outside: u64 = 1_000_000;
        let ids = ["a", "b", "c", "d"];
        for step in 0..400u64 {
            let id = ids[(step % 4) as usize];
            let amount = (step * 7919) % 5_000;
            if step % 3 == 0 {
                let got = n.extract(id, amount);
                outside += got;
            } else {
                let put = n.insert(id, amount.min(outside));
                outside -= put;
            }
            assert_eq!(n.count() + outside, 1_000_000, "step {step}");
            assert!(n.drives.iter().all(|d| d.count() <= d.tier.count && d.types() <= d.tier.types));
        }
    }

    #[test]
    fn the_network_type_limit_counts_distinct_types() {
        let mut n = Network { drives: vec![base(), base()] };
        for i in 0..256 {
            assert_eq!(n.insert(&format!("t{i}"), 1), 1);
        }
        assert_eq!(n.types(), 256);
        assert_eq!(n.insert("new", 1), 0);
        assert_eq!(n.extract("t0", 1), 1);
        assert_eq!(n.insert("new", 1), 1, "an emptied type frees its place");
    }

    #[test]
    fn saved_pairs_round_trip() {
        let mut d = Drive::new(&DRIVES[3]);
        d.add("minecraft:stone", 9_000_000_000);
        d.add("minecraft:dirt", 3);
        let saved: Vec<(String, u64)> = d.pairs().map(|(i, n)| (i.to_owned(), n)).collect();
        let loaded = Drive::load(&DRIVES[3], saved.into_iter().chain([("minecraft:air".to_owned(), 0), (String::new(), 4)]));
        assert_eq!(loaded, d);
    }

    #[test]
    fn list_is_most_first() {
        let mut n = Network { drives: vec![base(), base()] };
        n.insert("b", 5);
        n.insert("a", 5);
        n.drives[1].add("c", 9);
        n.drives[1].add("a", 1);
        assert_eq!(n.list(), vec![("c".to_owned(), 9), ("a".to_owned(), 6), ("b".to_owned(), 5)]);
    }

    #[test]
    fn filters_and_exports() {
        let f = vec!["minecraft:stone".to_owned()];
        assert!(passes(&[], true, "x"));
        assert!(!passes(&[], false, "x"));
        assert!(passes(&f, false, "minecraft:stone"));
        assert!(!passes(&f, true, "x"));

        let mut n = Network { drives: vec![base()] };
        n.insert("minecraft:stone", 100);
        n.insert("minecraft:egg", 40);
        let stack = |id: &str| if id == "minecraft:egg" { 16 } else { 64 };
        assert_eq!(export_next(&n, &[], false, 64, stack), None, "no filter, no export by default");
        assert_eq!(export_next(&n, &[], true, 64, stack), Some(("minecraft:stone".to_owned(), 64)));
        let eggs = vec!["minecraft:dirt".to_owned(), "minecraft:egg".to_owned()];
        assert_eq!(export_next(&n, &eggs, false, 64, stack), Some(("minecraft:egg".to_owned(), 16)), "one stack");
    }

    #[test]
    fn transit_grows_with_speed_upgrades() {
        assert_eq!(transit(0), (64, 1));
        assert_eq!(transit(1), (96, 2));
        assert_eq!(transit(8), (320, 5));
    }

    #[test]
    fn redstone_adapter_rule() {
        assert!(!emits(0, 0, false), "nothing stored is off even at threshold 0");
        assert!(emits(0, 0, true));
        assert!(emits(5, 5, false));
        assert!(!emits(4, 5, false));
        assert!(emits(4, 5, true));
    }

    #[test]
    fn menu_amounts_round_trip() {
        for v in [0, 1, 65_535, 65_536, 16_000_000_000 * 12, (1 << 48) - 1] {
            assert_eq!(decode48(&encode48(v)), v);
        }
        assert_eq!(pages(0, 27), 1);
        assert_eq!(pages(28, 27), 2);
    }
}
