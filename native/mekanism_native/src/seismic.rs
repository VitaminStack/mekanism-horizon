//! Seismic Vibrator and Seismic Reader (M08), the parts that need no Horizon types, so
//! their tests run in `logic/energy`. The host side is `seismics.rs`.
//!
//! Mekanism 26.3 (`TileEntitySeismicVibrator`, `ItemSeismicReader`, `GuiSeismicReader`,
//! `WorldUtils.isChunkVibrated`, `UsageConfig`, `AttributeEnergy`): the vibrator uses
//! 5 FE per tick and stores 4 ticks of it (20 FE). It is active in a tick only when it
//! could take the whole 5 FE. While any vibrator is active, a Seismic Reader used in the
//! same chunk (same dimension) shows the column of blocks from the player's feet down to the
//! bottom of the world, with how often each block occurs in it.
//!
//! Differences: the reader's column is printed in chat (Horizon has no item screen): runs of
//! equal blocks from the top down, then the counts. Which vibrators are active is kept as a
//! time stamp per vibrator that its tick renews, not a set that unloading removes from.

use std::collections::BTreeMap;

pub const BLOCK: &str = "mekanism:seismic_vibrator";
pub const READER: &str = "mekanism:seismic_reader";

/// `UsageConfig.seismicVibrator`.
pub const USAGE: i32 = 5;
/// `AttributeEnergy.STORAGE_MULTIPLIER` (4) times the usage.
pub const CAPACITY: i32 = 4 * USAGE;

/// Menu data: stored energy, active (0/1).
pub const DATA_ENERGY: usize = 0;
pub const DATA_ACTIVE: usize = 1;
pub const DATA_LEN: usize = 2;
pub const MENU_SLOTS: usize = 1;

/// A vibrator counts as active this long after its last active tick (a few ticks of slack
/// for a busy server; an unloaded or broken one stops counting soon after).
pub const ACTIVE_MS: u64 = 1_000;

/// One tick: takes `USAGE` from `energy` if it is all there. Returns (energy left, active).
pub fn run(energy: i32) -> (i32, bool) {
    if energy >= USAGE {
        (energy - USAGE, true)
    } else {
        (energy, false)
    }
}

/// The chunk coordinate of a block coordinate (`SectionPos.blockToSectionCoord`).
pub fn chunk(block: i32) -> i32 {
    block.div_euclid(16)
}

/// The block a player stands in (`Entity.blockPosition`): each axis floored.
pub fn block_pos(position: [f64; 3]) -> [i32; 3] {
    position.map(|v| v.floor() as i32)
}

/// Active vibrators: (dimension, position) to the time of their last active tick.
#[derive(Default)]
pub struct Vibrators {
    active: BTreeMap<(String, [i32; 3]), u64>,
}

impl Vibrators {
    /// A vibrator's tick: renewed while active, removed when not.
    pub fn set(&mut self, dimension: &str, pos: [i32; 3], active: bool, now_ms: u64) {
        let k = (dimension.to_owned(), pos);
        if active {
            self.active.insert(k, now_ms);
        } else {
            self.active.remove(&k);
        }
    }

    /// Whether an active vibrator stands in chunk `(cx, cz)` of `dimension`.
    pub fn vibrated(&mut self, dimension: &str, (cx, cz): (i32, i32), now_ms: u64) -> bool {
        self.active.retain(|_, t| now_ms.saturating_sub(*t) <= ACTIVE_MS);
        self.active
            .keys()
            .any(|(d, p)| d == dimension && chunk(p[0]) == cx && chunk(p[2]) == cz)
    }
}

/// At most this many run lines in chat (a world 384 blocks deep with many ore pockets).
pub const MAX_RUNS: usize = 48;

/// The reader's chat lines for `column`, the block ids from the top (the player's feet at
/// `top_y`) downwards: equal neighbours as one run `y a..b: id`, then each block's count,
/// most frequent first (`GuiSeismicReader`'s "Abundancy"). Air counts as `minecraft:air`.
pub fn report(top_y: i32, column: &[String]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut runs: Vec<(i32, i32, &str)> = Vec::new();
    for (i, id) in column.iter().enumerate() {
        let y = top_y - i as i32;
        match runs.last_mut() {
            Some((_, low, last)) if *last == id.as_str() => *low = y,
            _ => runs.push((y, y, id.as_str())),
        }
    }
    let bottom = top_y - column.len() as i32 + 1;
    lines.push(format!("Seismic Reader: y {top_y} down to {bottom}"));
    for &(high, low, id) in runs.iter().take(MAX_RUNS) {
        let n = high - low + 1;
        if n == 1 {
            lines.push(format!("  y {high}: {id}"));
        } else {
            lines.push(format!("  y {high}..{low}: {id} x{n}"));
        }
    }
    if runs.len() > MAX_RUNS {
        lines.push(format!("  ... {} more runs", runs.len() - MAX_RUNS));
    }
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for id in column {
        *counts.entry(id.as_str()).or_default() += 1;
    }
    let mut counts: Vec<(&str, usize)> = counts.into_iter().collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    lines.push("Abundancy:".to_owned());
    lines.extend(counts.into_iter().map(|(id, n)| format!("  {id}: {n}")));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn energy_use() {
        assert_eq!(CAPACITY, 20);
        assert_eq!(run(20), (15, true));
        assert_eq!(run(5), (0, true));
        assert_eq!(run(4), (4, false), "needs the whole 5 FE");
        assert_eq!(run(0), (0, false));
    }

    #[test]
    fn chunks_and_negative_coordinates() {
        assert_eq!(chunk(0), 0);
        assert_eq!(chunk(15), 0);
        assert_eq!(chunk(16), 1);
        assert_eq!(chunk(-1), -1);
        assert_eq!(chunk(-16), -1);
        assert_eq!(chunk(-17), -2);
        assert_eq!(block_pos([-0.5, 64.9, 3.2]), [-1, 64, 3]);
        assert_eq!(block_pos([-16.0, -0.1, 15.99]), [-16, -1, 15]);
    }

    #[test]
    fn vibrated_chunks_expire() {
        let mut v = Vibrators::default();
        v.set("minecraft:overworld", [-3, 60, 17], true, 1_000);
        assert!(v.vibrated("minecraft:overworld", (-1, 1), 1_500));
        assert!(!v.vibrated("minecraft:overworld", (0, 1), 1_500), "other chunk");
        assert!(!v.vibrated("minecraft:the_nether", (-1, 1), 1_500), "other dimension");
        assert!(!v.vibrated("minecraft:overworld", (-1, 1), 1_000 + ACTIVE_MS + 1), "no tick renewed it");
        v.set("minecraft:overworld", [-3, 60, 17], true, 5_000);
        v.set("minecraft:overworld", [-3, 60, 17], false, 5_050);
        assert!(!v.vibrated("minecraft:overworld", (-1, 1), 5_100), "turned off");
    }

    #[test]
    fn report_runs_and_counts() {
        let col: Vec<String> = ["minecraft:air", "minecraft:stone", "minecraft:stone", "minecraft:iron_ore", "minecraft:stone"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let lines = report(10, &col);
        assert_eq!(
            lines,
            vec![
                "Seismic Reader: y 10 down to 6",
                "  y 10: minecraft:air",
                "  y 9..8: minecraft:stone x2",
                "  y 7: minecraft:iron_ore",
                "  y 6: minecraft:stone",
                "Abundancy:",
                "  minecraft:stone: 3",
                "  minecraft:air: 1",
                "  minecraft:iron_ore: 1",
            ]
        );
    }

    #[test]
    fn long_reports_are_cut() {
        let col: Vec<String> = (0..200).map(|i| if i % 2 == 0 { "a".to_owned() } else { "b".to_owned() }).collect();
        let lines = report(100, &col);
        assert!(lines.contains(&format!("  ... {} more runs", 200 - MAX_RUNS)));
        assert_eq!(lines.last().unwrap(), "  b: 100");
    }

    #[test]
    fn menu_file_matches() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../content/mekanism/data/mekanism/horizon/menu/seismic_vibrator.json");
        let Ok(text) = std::fs::read_to_string(&path) else { return }; // the native crate has no content folder
        let number = |name: &str| -> usize {
            let at = text.find(&format!("\"{name}\": ")).unwrap() + name.len() + 4;
            text[at..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap()
        };
        assert_eq!(number("slots"), MENU_SLOTS);
        assert_eq!(number("data_slots"), DATA_LEN);
    }
}
