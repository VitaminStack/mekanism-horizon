//! The Supercritical Phase Shifter (M10): its shape, its Supercharged Coils and the polonium to
//! antimatter process, free of Horizon types so the tests run in `logic/energy`. The host side is
//! `spss.rs`, the structure's links `multiblocks.rs`.
//!
//! Ported from Mekanism 26.3 (`content/sps/SPSValidator`, `SPSMultiblockData`, `GeneralConfig` "sps",
//! `StorageConfig.spsPort`):
//! - The SPS is a 7 x 7 x 7 cuboid whose faces follow `ALLOWED_GRID`: 0 is ignored (anything, also air:
//!   the corners are cut off), 1 must be an SPS Casing, 2 a casing or an SPS Port. The inside holds air or
//!   Supercharged Coils, and every coil must sit right behind a port (`postcheck`).
//! - Polonium (input tank, 2 x `inputPerAntimatter`) becomes antimatter (output tank,
//!   `outputTankCapacity`): every mB of polonium processed costs `energyPerInput` FE, and
//!   `inputPerAntimatter` mB make 1 mB of antimatter. The energy arrives through the ports that have a
//!   coil behind them (`TileEntitySPSPort.onUpdateServer`), all of it each tick.

use std::collections::{HashSet, VecDeque};

use super::multiblock::{Cell, Def, Outcome, Pos, Rules, Structure, Type};

pub const CASING: &str = "mekanism:sps_casing";
pub const PORT: &str = "mekanism:sps_port";
pub const COIL: &str = "mekanism:supercharged_coil";

/// The tank ids of what goes in and comes out (`ChemicalIds.POLONIUM`, `ANTIMATTER`).
pub const POLONIUM: &str = "mekanism:chemical/polonium";
pub const ANTIMATTER: &str = "mekanism:chemical/antimatter";

/// `GeneralConfig.spsInputPerAntimatter`: mB of polonium per mB of antimatter.
pub const INPUT_PER_ANTIMATTER: i64 = 1_000;
/// `SPSMultiblockData.getMaxInputGas`: twice the polonium of one mB of antimatter.
pub const INPUT_CAPACITY: i64 = 2 * INPUT_PER_ANTIMATTER;
/// `GeneralConfig.spsOutputTankCapacity`.
pub const OUTPUT_CAPACITY: i64 = 1_000;
/// `GeneralConfig.spsEnergyPerInput`: FE per mB of polonium.
pub const ENERGY_PER_INPUT: i64 = 1_000_000;
/// `StorageConfig.spsPort`: what one port's energy buffer holds (FE).
pub const PORT_ENERGY: i32 = 1_000_000_000;

/// `SPSValidator.BOUNDS`: the only size.
pub const SIZE: i32 = 7;

/// The structure's blocks (shape rules are `validate`'s; `rules` only names the size).
pub const DEF: Def = Def {
    ty: Type::Sps,
    rules: Rules { min: SIZE, max: SIZE, footprint: None, open_top: false, one_controller: false, interior_blocks: true },
    frames: &[CASING],
    plain: &[],
    valves: &[PORT],
    controllers: &[],
    interior: &[COIL],
};

/// `SPSValidator.ALLOWED_GRID` by (horizontal, vertical) coordinate on a face: 0 ignored, 1 frame,
/// 2 frame or port (`StructureRequirement` IGNORED, FRAME, OTHER).
const ALLOWED_GRID: [[u8; 7]; 7] = [
    [0, 0, 1, 1, 1, 0, 0],
    [0, 1, 2, 2, 2, 1, 0],
    [1, 2, 2, 2, 2, 2, 1],
    [1, 2, 2, 2, 2, 2, 1],
    [1, 2, 2, 2, 2, 2, 1],
    [0, 1, 2, 2, 2, 1, 0],
    [0, 0, 1, 1, 1, 0, 0],
];

/// What a face position demands: its two coordinates along the face. The grid is symmetric, so an edge
/// gives the same answer from either face.
fn requirement(rel: Pos) -> u8 {
    let on = |v: i32| v == 0 || v == SIZE - 1;
    let (h, v) = if on(rel[0]) {
        (rel[2], rel[1])
    } else if on(rel[2]) {
        (rel[0], rel[1])
    } else {
        (rel[0], rel[2])
    };
    ALLOWED_GRID[h as usize][v as usize]
}

const NEIGHBORS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

fn add(p: Pos, d: [i32; 3]) -> Pos {
    [p[0] + d[0], p[1] + d[1], p[2] + d[2]]
}

/// The direction from a port on the wall of `min..=max` into the structure.
pub fn inward(port: Pos, min: Pos, max: Pos) -> Option<[i32; 3]> {
    (0..3).find_map(|a| {
        let mut d = [0; 3];
        if port[a] == min[a] {
            d[a] = 1;
        } else if port[a] == max[a] {
            d[a] = -1;
        } else {
            return None;
        }
        Some(d)
    })
}

/// Validate the SPS `seed` belongs to (`SPSValidator` with `CuboidStructureValidator`): the connected
/// casings and ports span the 7 x 7 x 7 box, every face position fits the grid, the inside is air or coils,
/// and each coil has a port in front of it. Casings at ignored positions are not part of the structure.
pub fn validate(seed: Pos, classify: &mut dyn FnMut(Pos) -> Cell) -> Outcome {
    let mut memo = std::collections::HashMap::new();
    let mut at = |p: Pos| *memo.entry(p).or_insert_with(|| classify(p));
    let shell = |c: Cell| matches!(c, Cell::Frame | Cell::Valve);
    match at(seed) {
        Cell::Unloaded => return Outcome::Unloaded,
        c if shell(c) => {}
        _ => return Outcome::Invalid("not part of a structure"),
    }
    let mut seen: HashSet<Pos> = HashSet::from([seed]);
    let mut queue = VecDeque::from([seed]);
    let (mut lo, mut hi) = (seed, seed);
    while let Some(p) = queue.pop_front() {
        for d in NEIGHBORS {
            let n = add(p, d);
            if seen.contains(&n) {
                continue;
            }
            match at(n) {
                Cell::Unloaded => return Outcome::Unloaded,
                c if shell(c) => {
                    seen.insert(n);
                    for a in 0..3 {
                        lo[a] = lo[a].min(n[a]);
                        hi[a] = hi[a].max(n[a]);
                        if hi[a] - lo[a] + 1 > SIZE {
                            return Outcome::Invalid("too large");
                        }
                    }
                    queue.push_back(n);
                }
                _ => {}
            }
        }
    }
    if (0..3).any(|a| hi[a] - lo[a] + 1 != SIZE) {
        return Outcome::Invalid("must be 7 x 7 x 7");
    }
    // A casing on a cut corner is not part of the structure: it forms nothing (else it would re-form the SPS
    // on every retry, never being linked).
    let seed_rel = [seed[0] - lo[0], seed[1] - lo[1], seed[2] - lo[2]];
    if requirement(seed_rel) == 0 && seed_rel.iter().any(|&v| v == 0 || v == SIZE - 1) {
        return Outcome::Invalid("not part of a structure");
    }
    let mut s = Structure { min: lo, max: hi, shell: Vec::new(), valves: Vec::new(), controllers: Vec::new(), interior: Vec::new() };
    for y in lo[1]..=hi[1] {
        for x in lo[0]..=hi[0] {
            for z in lo[2]..=hi[2] {
                let p = [x, y, z];
                let rel = [x - lo[0], y - lo[1], z - lo[2]];
                let wall = rel.iter().any(|&v| v == 0 || v == SIZE - 1);
                // An ignored (cut off) position takes anything: not even an unloaded chunk matters there.
                if wall && requirement(rel) == 0 {
                    continue;
                }
                let cell = at(p);
                if cell == Cell::Unloaded {
                    return Outcome::Unloaded;
                }
                if !wall {
                    match cell {
                        Cell::Air => {}
                        Cell::Interior => s.interior.push(p),
                        _ => return Outcome::Invalid("inside must be empty or coils"),
                    }
                    continue;
                }
                match (requirement(rel), cell) {
                    (1, Cell::Frame) | (2, Cell::Frame) => s.shell.push(p),
                    (2, Cell::Valve) => {
                        s.shell.push(p);
                        s.valves.push(p);
                    }
                    (1, _) => return Outcome::Invalid("frame must be casing"),
                    _ => return Outcome::Invalid("wall must be casing or port"),
                }
            }
        }
    }
    // `postcheck`: every coil is right behind a port.
    let backed: HashSet<Pos> = s
        .valves
        .iter()
        .filter_map(|&v| inward(v, s.min, s.max).map(|d| add(v, d)))
        .filter(|c| s.interior.contains(c))
        .collect();
    if backed.len() != s.interior.len() {
        return Outcome::Invalid("a coil is not connected to a port");
    }
    Outcome::Formed(s)
}

/// The structure's contents and progress (`SPSMultiblockData`'s tanks, `inputProcessed`, `progress`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sps {
    /// Polonium, mB.
    pub input: i64,
    /// Antimatter, mB.
    pub output: i64,
    /// Polonium processed toward the next mB of antimatter.
    pub input_processed: i64,
    /// The fraction of one mB of polonium paid for but not processed yet.
    pub progress: f64,
}

impl Sps {
    /// `canOperate`: polonium in, room for antimatter.
    pub fn can_operate(&self) -> bool {
        self.input > 0 && self.output < OUTPUT_CAPACITY
    }

    /// `process`: take up to `operations` mB of polonium; whole `INPUT_PER_ANTIMATTER`s become antimatter.
    /// Nothing happens when the antimatter would not fit. Returns the polonium taken.
    fn process(&mut self, operations: i64) -> i64 {
        if operations <= 0 || self.input <= 0 {
            return 0;
        }
        let taken = operations.min(self.input);
        let mut total = self.input_processed + taken;
        if total >= INPUT_PER_ANTIMATTER {
            let add = total / INPUT_PER_ANTIMATTER;
            if self.output + add > OUTPUT_CAPACITY {
                return 0;
            }
            self.output += add;
            total %= INPUT_PER_ANTIMATTER;
        }
        self.input -= taken;
        self.input_processed = total;
        taken
    }

    /// One tick of the structure with `received` FE from its coils (`SPSMultiblockData.tick`). Returns the
    /// polonium processed this tick (fractional while progress builds up), for the process rate.
    pub fn tick(&mut self, received: i64) -> f64 {
        if !self.can_operate() || received <= 0 {
            return 0.0;
        }
        let needed = (INPUT_PER_ANTIMATTER - self.input_processed) + INPUT_PER_ANTIMATTER * (OUTPUT_CAPACITY - self.output - 1);
        let processable = received as f64 / ENERGY_PER_INPUT as f64;
        if processable + self.progress >= needed as f64 {
            let done = self.process(needed) as f64;
            self.progress = 0.0;
            done
        } else {
            let mut processed = processable;
            self.progress += processable;
            // `MathUtils.clampToInt`: the whole mB paid for.
            let whole = self.progress.min(i32::MAX as f64) as i64;
            let actual = self.process(whole);
            if actual < whole {
                let dif = (whole - actual) as f64;
                self.progress -= dif;
                processed -= dif;
            }
            self.progress %= 1.0;
            processed
        }
    }

    /// `getScaledProgress`: how far the next mB of antimatter is, 0..1.
    pub fn scaled_progress(&self) -> f64 {
        (self.input_processed as f64 + self.progress) / INPUT_PER_ANTIMATTER as f64
    }
}

/// `getProcessRate`: mB of antimatter per tick, from the polonium processed.
pub fn process_rate(processed: f64) -> f64 {
    (processed / INPUT_PER_ANTIMATTER as f64 * 1_000.0).round() / 1_000.0
}

/// Menu data of an SPS screen (`DATA_LEN` entries).
pub const DATA_INPUT: usize = 0;
pub const DATA_INPUT_CAPACITY: usize = 1;
pub const DATA_OUTPUT: usize = 2;
pub const DATA_OUTPUT_CAPACITY: usize = 3;
/// Progress toward the next mB of antimatter, in thousandths.
pub const DATA_PROGRESS: usize = 4;
/// Antimatter per tick, in thousandths of a mB.
pub const DATA_RATE: usize = 5;
/// FE the coils delivered last tick (capped to i32).
pub const DATA_ENERGY: usize = 6;
pub const DATA_COILS: usize = 7;
/// The port's mode: 0 input, 1 output, -1 not a port.
pub const DATA_PORT_MODE: usize = 8;
pub const DATA_FORMED: usize = 9;
/// The port's own stored energy (FE).
pub const DATA_PORT_ENERGY: usize = 10;
pub const DATA_ACTIVE: usize = 11;
pub const DATA_LEN: usize = 12;

/// The port screen's mode button.
pub const MODE_RECT: [f32; 4] = [8.0, 112.0, 100.0, 14.0];
pub const BUTTON_PORT_MODE: i32 = 1;

/// Lines of the SPS screen from its menu data.
pub fn lines(data: &[i32]) -> Vec<String> {
    let int = |at: usize| data.get(at).copied().unwrap_or(0);
    let mut out = vec![
        format!("Polonium: {} / {} mB", int(DATA_INPUT), int(DATA_INPUT_CAPACITY)),
        format!("Antimatter: {} / {} mB", int(DATA_OUTPUT), int(DATA_OUTPUT_CAPACITY)),
        format!("Progress: {:.1}%", int(DATA_PROGRESS) as f64 / 10.0),
        format!("Process rate: {:.3} mB/t", int(DATA_RATE) as f64 / 1_000.0),
        format!("Coil input: {} FE/t", int(DATA_ENERGY)),
        format!("Coils: {}", int(DATA_COILS)),
        if int(DATA_ACTIVE) != 0 { "Status: active".to_owned() } else { "Status: idle".to_owned() },
    ];
    if int(DATA_PORT_MODE) >= 0 {
        out.push(format!("Port energy: {} FE", int(DATA_PORT_ENERGY)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A valid SPS at `min`: casings on the grid's 1s and 2s, air inside, ports at `ports` (positions
    /// relative to `min`) and coils behind them.
    fn sps(min: Pos, ports: &[Pos], coils: bool) -> HashMap<Pos, Cell> {
        let mut w = HashMap::new();
        for x in 0..SIZE {
            for y in 0..SIZE {
                for z in 0..SIZE {
                    let rel = [x, y, z];
                    let wall = rel.iter().any(|&v| v == 0 || v == SIZE - 1);
                    let cell = if !wall || requirement(rel) == 0 { Cell::Air } else { Cell::Frame };
                    w.insert(add(min, rel), cell);
                }
            }
        }
        let max = add(min, [SIZE - 1; 3]);
        for &p in ports {
            let p = add(min, p);
            w.insert(p, Cell::Valve);
            if coils {
                w.insert(add(p, inward(p, min, max).unwrap()), Cell::Interior);
            }
        }
        w
    }

    fn run(w: &HashMap<Pos, Cell>, seed: Pos) -> Outcome {
        validate(seed, &mut |p| w.get(&p).copied().unwrap_or(Cell::Air))
    }

    #[test]
    fn grid_corners_are_cut() {
        assert_eq!(requirement([0, 0, 0]), 0, "corner ignored");
        assert_eq!(requirement([0, 0, 2]), 1, "edge middle is frame");
        assert_eq!(requirement([0, 3, 3]), 2, "face centre takes a port");
        assert_eq!(requirement([1, 0, 1]), 1);
        assert_eq!(requirement([3, 6, 1]), 2);
    }

    #[test]
    fn forms_with_ports_and_coils() {
        let min = [10, 64, -20];
        let w = sps(min, &[[0, 3, 3], [3, 6, 3]], true);
        let Outcome::Formed(s) = run(&w, add(min, [0, 0, 2])) else { panic!("{:?}", run(&w, min)) };
        assert_eq!(s.size(), [7, 7, 7]);
        assert_eq!(s.valves.len(), 2);
        assert_eq!(s.interior, vec![add(min, [1, 3, 3]), add(min, [3, 5, 3])], "the coils, in scan order");
        assert_eq!(s.master(|_| true), Some(add(min, [0, 0, 2])), "the master is a casing on a frame position");
        // The same structure from any member.
        assert_eq!(run(&w, add(min, [3, 6, 3])), Outcome::Formed(s));
    }

    #[test]
    fn casings_on_cut_corners_are_ignored() {
        let min = [0, 0, 0];
        let mut w = sps(min, &[], false);
        w.insert([0, 0, 0], Cell::Frame);
        w.insert([6, 6, 6], Cell::Foreign);
        let Outcome::Formed(s) = run(&w, [0, 0, 2]) else { panic!() };
        assert!(!s.shell.contains(&[0, 0, 0]));
        assert_eq!(s.master(|_| true), Some([0, 0, 2]));
        // One touching the shell forms nothing itself.
        w.insert([0, 0, 1], Cell::Frame);
        assert_eq!(run(&w, [0, 0, 1]), Outcome::Invalid("not part of a structure"));
        assert!(matches!(run(&w, [0, 0, 2]), Outcome::Formed(_)));
    }

    #[test]
    fn broken_shapes_are_refused() {
        let mut w = sps([0, 0, 0], &[], false);
        w.insert([0, 0, 3], Cell::Valve);
        assert_eq!(run(&w, [0, 0, 2]), Outcome::Invalid("frame must be casing"), "no port on a frame position");
        let mut w = sps([0, 0, 0], &[], false);
        w.insert([0, 3, 3], Cell::Air);
        assert_eq!(run(&w, [0, 0, 2]), Outcome::Invalid("wall must be casing or port"));
        let mut w = sps([0, 0, 0], &[], false);
        w.insert([3, 3, 3], Cell::Foreign);
        assert_eq!(run(&w, [0, 0, 2]), Outcome::Invalid("inside must be empty or coils"));
        let mut w = sps([0, 0, 0], &[[0, 3, 3]], true);
        w.insert([3, 3, 3], Cell::Interior);
        assert_eq!(run(&w, [0, 0, 2]), Outcome::Invalid("a coil is not connected to a port"));
        let mut w = sps([0, 0, 0], &[], false);
        w.insert([0, 3, 7], Cell::Frame);
        assert_eq!(run(&w, [0, 0, 2]), Outcome::Invalid("too large"));
        let mut w = sps([0, 0, 0], &[], false);
        w.insert([6, 6, 6], Cell::Unloaded);
        assert!(matches!(run(&w, [0, 0, 2]), Outcome::Formed(_)), "an ignored corner is never read as broken");
        w.insert([0, 3, 3], Cell::Unloaded);
        assert_eq!(run(&w, [0, 0, 2]), Outcome::Unloaded);
    }

    #[test]
    fn inward_points_into_the_box() {
        assert_eq!(inward([0, 3, 3], [0, 0, 0], [6, 6, 6]), Some([1, 0, 0]));
        assert_eq!(inward([3, 6, 3], [0, 0, 0], [6, 6, 6]), Some([0, -1, 0]));
        assert_eq!(inward([3, 3, 3], [0, 0, 0], [6, 6, 6]), None);
    }

    #[test]
    fn one_mb_of_antimatter_costs_a_billion_fe() {
        let mut s = Sps { input: INPUT_CAPACITY, ..Default::default() };
        // 2.5 mB of polonium paid: 2 processed, half carried over.
        let done = s.tick(2_500_000);
        assert_eq!((s.input, s.input_processed, s.output), (1_998, 2, 0));
        assert!((done - 2.5).abs() < 1e-9 && (s.progress - 0.5).abs() < 1e-9);
        // 998 more mB of polonium make the first mB of antimatter.
        for _ in 0..998 {
            s.tick(1_000_000);
        }
        assert_eq!((s.input, s.input_processed, s.output), (1_000, 0, 1));
        assert!((s.scaled_progress() - 0.0005).abs() < 1e-9);
        assert_eq!(process_rate(1_000.0), 1.0);
    }

    #[test]
    fn a_full_output_or_no_energy_stops_it() {
        let mut s = Sps { input: 500, output: OUTPUT_CAPACITY, ..Default::default() };
        assert!(!s.can_operate());
        assert_eq!(s.tick(1_000_000_000), 0.0);
        let mut s = Sps { input: 500, ..Default::default() };
        assert_eq!(s.tick(0), 0.0);
        assert_eq!(s.input, 500);
    }

    #[test]
    fn a_big_tick_stops_at_the_full_output() {
        // Room for 1 mB: at most the polonium for it is processed, the rest of the energy is lost.
        let mut s = Sps { input: INPUT_CAPACITY, output: OUTPUT_CAPACITY - 1, input_processed: 400, progress: 0.25 };
        let done = s.tick(i64::from(i32::MAX) * 10);
        assert_eq!(done, 600.0);
        assert_eq!((s.input, s.output, s.input_processed, s.progress), (1_400, OUTPUT_CAPACITY, 0, 0.0));
    }

    #[test]
    fn polonium_runs_out() {
        let mut s = Sps { input: 3, ..Default::default() };
        let done = s.tick(10_000_000);
        assert_eq!((s.input, s.input_processed), (0, 3));
        assert!((done - 3.0).abs() < 1e-9, "only what was there counts");
        assert!(s.progress < 1.0);
        assert!(!s.can_operate());
    }
}
