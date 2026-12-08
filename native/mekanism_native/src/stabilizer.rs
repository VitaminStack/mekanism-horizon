//! The Dimensional Stabilizer (Mekanism core, Wave 6): the 5 x 5 chunk grid, its energy and the
//! chunks it holds, without Horizon types, so the tests run in `logic/energy`. Hooks are in
//! `stabilizers.rs`.
//!
//! Values from Mekanism 26.3:
//! - `TileEntityDimensionalStabilizer`: `MAX_LOAD_RADIUS` 2 (a 5 x 5 grid, the stabilizer's chunk in
//!   the middle and always on); the usage is `usage.dimensionalStabilizer` (`UsageConfig`, 15 FE/t)
//!   times the chunks on; it runs only while it can take the whole usage (`extract == energyPerTick`).
//!   `toggleChunkLoadingAt`, `adjustChunkLoadingRadius` (the middle button), the saved grid
//!   `STABILIZER_CHUNKS_TO_LOAD` (one byte per cell, `x * 5 + z`).
//! - `AttributeEnergy`: the buffer is 4 times the base usage (60 FE). Upstream's only upgrade for it is
//!   the Energy Upgrade (`upgrade_support/dimensional_stabilizer`), which is not installable here.
//! - `TileComponentChunkLoader` (`forceNaturalSpawning` true for the stabilizer): while active it holds
//!   each chunk of the grid with a ticket of the controller `mekanism:chunk_loader`, owned by its block.
//! - `GuiDimensionalStabilizer`: the grid buttons at (63 + 10 x, 19 + 10 z), 10 x 10.

pub const BLOCK: &str = "mekanism:dimensional_stabilizer";

pub const MAX_LOAD_RADIUS: i32 = 2;
pub const DIAMETER: usize = (2 * MAX_LOAD_RADIUS + 1) as usize;
pub const CELLS: usize = DIAMETER * DIAMETER;
const CENTER: usize = MAX_LOAD_RADIUS as usize;

/// `usage.dimensionalStabilizer`, per chunk.
pub const USAGE_PER_CHUNK: i32 = 15;
/// `AttributeEnergy.STORAGE_MULTIPLIER` times the base usage.
pub const CAPACITY: i32 = 4 * USAGE_PER_CHUNK;

/// Which chunks to hold: `[x][z]`, offsets -2..=2 shifted to 0..=4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid(pub [[bool; DIAMETER]; DIAMETER]);

impl Default for Grid {
    /// A new stabilizer holds its own chunk only.
    fn default() -> Grid {
        let mut g = [[false; DIAMETER]; DIAMETER];
        g[CENTER][CENTER] = true;
        Grid(g)
    }
}

impl Grid {
    /// The saved grid (`STABILIZER_CHUNKS_TO_LOAD`: a byte per cell, 1 on); the middle is on whatever it says.
    pub fn from_bytes(bytes: &[u8]) -> Grid {
        let mut g = Grid::default();
        for x in 0..DIAMETER {
            for z in 0..DIAMETER {
                g.set(x, z, bytes.get(x * DIAMETER + z).copied() == Some(1));
            }
        }
        g
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        (0..CELLS).map(|i| self.0[i / DIAMETER][i % DIAMETER] as u8).collect()
    }

    pub fn at(&self, x: usize, z: usize) -> bool {
        self.0.get(x).and_then(|r| r.get(z)).copied().unwrap_or(false)
    }

    /// `setChunkLoadingAt`: whether it changed. The middle never changes.
    pub fn set(&mut self, x: usize, z: usize, load: bool) -> bool {
        if (x == CENTER && z == CENTER) || x >= DIAMETER || z >= DIAMETER || self.0[x][z] == load {
            return false;
        }
        self.0[x][z] = load;
        true
    }

    /// `toggleChunkLoadingAt`.
    pub fn toggle(&mut self, x: usize, z: usize) -> bool {
        let now = self.at(x, z);
        self.set(x, z, !now)
    }

    /// The cells of the ring at `radius` (1 or 2).
    fn ring(radius: i32) -> impl Iterator<Item = (usize, usize)> {
        (-radius..=radius).flat_map(move |x| {
            (-radius..=radius)
                .filter(move |z| x.abs() == radius || z.abs() == radius)
                .map(move |z| ((x + MAX_LOAD_RADIUS) as usize, (z + MAX_LOAD_RADIUS) as usize))
        })
    }

    /// `adjustChunkLoadingRadius`: the ring at `radius` (1 or 2) on or off (upstream skips the inner
    /// cells). Whether any changed.
    pub fn set_radius(&mut self, radius: i32, load: bool) -> bool {
        if !(1..=MAX_LOAD_RADIUS).contains(&radius) {
            return false;
        }
        let mut changed = false;
        for (x, z) in Grid::ring(radius) {
            changed |= self.set(x, z, load);
        }
        changed
    }

    /// `GuiDimensionalStabilizer.hasAtRadius`: whether some cell of the ring at `radius` is `state`.
    pub fn has_at_radius(&self, radius: i32, state: bool) -> bool {
        Grid::ring(radius).any(|(x, z)| self.at(x, z) == state)
    }

    /// The middle button, left click: turn on the smallest radius that still has a chunk off.
    pub fn enable_next(&mut self) -> bool {
        (1..=MAX_LOAD_RADIUS).find(|&r| self.has_at_radius(r, false)).is_some_and(|r| self.set_radius(r, true))
    }

    /// The middle button, right click: turn off the largest radius that still has a chunk on.
    pub fn disable_last(&mut self) -> bool {
        (1..=MAX_LOAD_RADIUS).rev().find(|&r| self.has_at_radius(r, true)).is_some_and(|r| self.set_radius(r, false))
    }

    /// `chunksLoaded`.
    pub fn count(&self) -> i32 {
        self.0.iter().flatten().filter(|b| **b).count() as i32
    }

    /// The usage per tick (`BASE_ENERGY_CALCULATOR`: base times chunks).
    pub fn usage(&self) -> i32 {
        USAGE_PER_CHUNK * self.count()
    }

    /// `getChunkSet`: the chunks to hold around the chunk at `chunk`.
    pub fn chunks(&self, chunk: [i32; 2]) -> Vec<[i32; 2]> {
        let mut out = Vec::new();
        for x in 0..DIAMETER {
            for z in 0..DIAMETER {
                if self.0[x][z] {
                    out.push([chunk[0] + x as i32 - MAX_LOAD_RADIUS, chunk[1] + z as i32 - MAX_LOAD_RADIUS]);
                }
            }
        }
        out
    }

    /// The grid as 25 bits (`x * 5 + z`), for the menu.
    pub fn bits(&self) -> u32 {
        (0..CELLS).filter(|&i| self.0[i / DIAMETER][i % DIAMETER]).fold(0, |b, i| b | (1 << i))
    }

    pub fn from_bits(bits: u32) -> Grid {
        let mut g = Grid([[false; DIAMETER]; DIAMETER]);
        for i in 0..CELLS {
            g.0[i / DIAMETER][i % DIAMETER] = bits & (1 << i) != 0;
        }
        g
    }
}

/// The chunk a block is in (`SectionPos.blockToSectionCoord`).
pub fn chunk_of(pos: [i32; 3]) -> [i32; 2] {
    [pos[0].div_euclid(16), pos[2].div_euclid(16)]
}

/// One tick (`onUpdateServer`): it runs only if it can take the whole usage. The energy left and
/// whether it runs.
pub fn run(stored: i32, usage: i32) -> (i32, bool) {
    if usage > 0 && stored >= usage {
        (stored - usage, true)
    } else {
        (stored, false)
    }
}

/// What to change: the chunks to release and those to hold, from the held and the wanted ones.
pub fn diff(held: &[[i32; 2]], wanted: &[[i32; 2]]) -> (Vec<[i32; 2]>, Vec<[i32; 2]>) {
    let release = held.iter().filter(|c| !wanted.contains(c)).copied().collect();
    let hold = wanted.iter().filter(|c| !held.contains(c)).copied().collect();
    (release, hold)
}

// ---- Menu ---------------------------------------------------------------------------------------

/// Menu data: energy, active, the grid's low and high 16 bits.
pub const DATA_ENERGY: usize = 0;
pub const DATA_ACTIVE: usize = 1;
pub const DATA_GRID: usize = 2;
pub const DATA_LEN: usize = 4;

pub fn menu_data(energy: i32, active: bool, grid: &Grid) -> [i32; DATA_LEN] {
    let bits = grid.bits();
    [energy.clamp(0, 0xFFFF), active as i32, (bits & 0xFFFF) as i32, (bits >> 16) as i32]
}

pub fn grid_of(data: &[i32]) -> Grid {
    let lo = data.get(DATA_GRID).copied().unwrap_or(0) as u32 & 0xFFFF;
    let hi = data.get(DATA_GRID + 1).copied().unwrap_or(0) as u32 & 0xFFFF;
    Grid::from_bits(lo | (hi << 16))
}

/// The energy slot (`EnergyInventorySlot.fillOrConvert(.., 143, 35)`).
pub const ENERGY_SLOT: [f32; 2] = [143.0, 35.0];
pub const GRID_X: f32 = 63.0;
pub const GRID_Y: f32 = 19.0;
pub const CELL: f32 = 10.0;
/// Button ids: 0..25 toggle cell `x * 5 + z`; the middle cell's left click turns on the next ring,
/// its right click turns off the last.
pub const ENABLE_RADIUS: i32 = CELLS as i32;
pub const DISABLE_RADIUS: i32 = CELLS as i32 + 1;

/// The button under `at` (screen-relative).
pub fn button_at(at: [f32; 2], right: bool) -> Option<i32> {
    let x = ((at[0] - GRID_X) / CELL).floor();
    let z = ((at[1] - GRID_Y) / CELL).floor();
    if !(0.0..DIAMETER as f32).contains(&x) || !(0.0..DIAMETER as f32).contains(&z) {
        return None;
    }
    let (x, z) = (x as usize, z as usize);
    if x == CENTER && z == CENTER {
        return Some(if right { DISABLE_RADIUS } else { ENABLE_RADIUS });
    }
    (!right).then_some((x * DIAMETER + z) as i32)
}

/// A button press on the grid. Whether it changed.
pub fn press(grid: &mut Grid, id: i32) -> bool {
    match id {
        ENABLE_RADIUS => grid.enable_next(),
        DISABLE_RADIUS => grid.disable_last(),
        i if (0..CELLS as i32).contains(&i) => grid.toggle(i as usize / DIAMETER, i as usize % DIAMETER),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_upstream() {
        assert_eq!((DIAMETER, USAGE_PER_CHUNK, CAPACITY), (5, 15, 60));
        let g = Grid::default();
        assert_eq!(g.count(), 1);
        assert_eq!(g.usage(), 15);
    }

    #[test]
    fn the_middle_stays_on() {
        let mut g = Grid::default();
        assert!(!g.toggle(2, 2));
        assert!(!g.set(2, 2, false));
        assert!(g.at(2, 2));
        assert!(Grid::from_bytes(&[0; 25]).at(2, 2));
    }

    #[test]
    fn radius_buttons_follow_the_gui() {
        let mut g = Grid::default();
        assert!(g.enable_next());
        assert_eq!(g.count(), 9);
        assert!(g.enable_next());
        assert_eq!(g.count(), 25);
        assert!(!g.enable_next());
        assert_eq!(g.usage(), 375);
        assert!(g.disable_last());
        assert_eq!(g.count(), 9);
        assert!(g.disable_last());
        assert_eq!(g.count(), 1);
        assert!(!g.disable_last());
        // Only the ring itself: the outer ring alone leaves the inner one off, which is filled first.
        assert!(g.set_radius(2, true));
        assert_eq!(g.count(), 17);
        assert!(g.enable_next());
        assert_eq!(g.count(), 25);
    }

    #[test]
    fn bytes_and_bits_round_trip() {
        let mut g = Grid::default();
        g.toggle(0, 4);
        g.toggle(3, 1);
        assert_eq!(Grid::from_bytes(&g.to_bytes()), g);
        assert_eq!(Grid::from_bits(g.bits()), g);
        assert_eq!(grid_of(&menu_data(60, true, &g)), g);
        assert!(menu_data(60, true, &g).iter().all(|v| (0..=0xFFFF).contains(v)));
        // Upstream's layout: x * 5 + z.
        assert_eq!(g.to_bytes()[0 * 5 + 4], 1);
        assert_eq!(g.to_bytes()[3 * 5 + 1], 1);
    }

    #[test]
    fn chunks_around_negative_positions() {
        assert_eq!(chunk_of([-1, 64, 15]), [-1, 0]);
        assert_eq!(chunk_of([16, 0, -17]), [1, -2]);
        let mut g = Grid::default();
        g.toggle(0, 0);
        let mut c = g.chunks([10, -3]);
        c.sort();
        assert_eq!(c, vec![[8, -5], [10, -3]]);
    }

    #[test]
    fn runs_only_on_the_whole_usage() {
        assert_eq!(run(60, 15), (45, true));
        assert_eq!(run(14, 15), (14, false));
        // More than four chunks need more than the 60 FE buffer holds.
        assert_eq!(run(CAPACITY, 75), (CAPACITY, false));
    }

    #[test]
    fn diff_releases_and_holds() {
        let (release, hold) = diff(&[[0, 0], [1, 0]], &[[0, 0], [0, 1]]);
        assert_eq!(release, vec![[1, 0]]);
        assert_eq!(hold, vec![[0, 1]]);
    }

    #[test]
    fn buttons_hit_the_grid() {
        assert_eq!(button_at([GRID_X + 1.0, GRID_Y + 1.0], false), Some(0));
        assert_eq!(button_at([GRID_X + 21.0, GRID_Y + 21.0], false), Some(ENABLE_RADIUS));
        assert_eq!(button_at([GRID_X + 21.0, GRID_Y + 21.0], true), Some(DISABLE_RADIUS));
        assert_eq!(button_at([GRID_X + 41.0, GRID_Y + 1.0], false), Some(4 * 5));
        assert_eq!(button_at([GRID_X - 1.0, GRID_Y], false), None);
        let mut g = Grid::default();
        assert!(press(&mut g, 4 * 5));
        assert!(g.at(4, 0));
        assert!(!press(&mut g, 99));
    }
}
