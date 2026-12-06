//! Thermoelectric Boiler (M09): Boiler Casing, Boiler Valve, Pressure Disperser
//! and Superheating Element. The parts that need no Horizon types, so their
//! tests run in `logic/energy`. Hooks are in `boilers.rs`, the cuboid itself in
//! `multiblock.rs`/`multiblocks.rs`.
//!
//! Ported from Mekanism 26.3:
//! - `BoilerValidator.postcheck`: one full plane of Pressure Dispersers, at least
//!   one Superheating Element, all elements connected and below the plane, no
//!   disconnected air pockets below it; water volume = the flood of air and
//!   shell blocks in the full footprint from the floor up to the plane, steam
//!   volume = footprint x (top - plane);
//! - `BoilerMultiblockData.tick`: environment loss, then boiling, then steam out;
//! - `GeneralConfig` boiler section: 16 B water and 160 B steam per volume block,
//!   water conductivity 0.7, superheating heat transfer 16,000,000 per element;
//! - `HeatUtils`: boil temperature 373.15 K, water enthalpy = `maxEnergyPerSteam`
//!   (10), steam energy efficiency 0.2;
//! - casing heat capacity 50 per shell block, inverse insulation 100,000,
//!   inverse conduction 1.
//!
//! Not ported: the heated coolant path (superheated sodium in, sodium out, and
//! the valve's `OUTPUT_COOLANT` mode): nothing in this port makes superheated
//! sodium yet. Its tanks (256 B per volume block) are left out with it.

use std::collections::{HashSet, VecDeque};

use crate::multiblock::{Def, Pos, Structure, Type};
use crate::transmitter::Cell;

pub const CASING: &str = "mekanism:boiler_casing";
pub const VALVE: &str = "mekanism:boiler_valve";
pub const DISPERSER: &str = "mekanism:pressure_disperser";
pub const ELEMENT: &str = "mekanism:superheating_element";

pub const DEF: Def = Def {
    ty: Type::Boiler,
    rules: crate::multiblock::BOILER,
    frames: &[CASING],
    plain: &[],
    valves: &[VALVE],
    controllers: &[],
    interior: &[DISPERSER, ELEMENT],
};

/// `boilerWaterPerTank`: mB of water per block of water volume.
pub const WATER_PER_VOLUME: i64 = 16_000;
/// `boilerSteamPerTank`: mB of steam per block of steam volume.
pub const STEAM_PER_VOLUME: i64 = 160_000;
/// `HeatUtils.BASE_BOIL_TEMP`: 100 °C in Kelvin.
pub const BOIL_TEMP: f64 = 273.15 + 100.0;
/// `boilerWaterConductivity`.
pub const WATER_CONDUCTIVITY: f64 = 0.7;
/// `superheatingHeatTransfer`: heat one Superheating Element passes per tick at most.
pub const SUPERHEATING_HEAT_TRANSFER: f64 = 16_000_000.0;
/// `HeatUtils.getWaterThermalEnthalpy` (`maxEnergyPerSteam`).
pub const WATER_ENTHALPY: f64 = 10.0;
/// `HeatUtils.getSteamEnergyEfficiency`.
pub const STEAM_EFFICIENCY: f64 = 0.2;
/// `BoilerMultiblockData.CASING_HEAT_CAPACITY`, per shell block.
pub const CASING_HEAT_CAPACITY: f64 = 50.0;
pub const CASING_INVERSE_INSULATION: f64 = 100_000.0;
pub const CASING_INVERSE_CONDUCTION: f64 = 1.0;
/// A valve's two Horizon tanks (water in, steam out): what pipes and tubes move
/// per tick between ticks. The Ultimate Pressurized Tube's rate.
pub const BUFFER: i32 = 256_000;

pub const WATER: &str = crate::chemicals::WATER;
pub const STEAM: &str = "mekanism:chemical/steam";

/// What the postcheck finds: the volumes and the element count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub water_volume: i64,
    pub steam_volume: i64,
    pub elements: u32,
    pub disperser_y: i32,
}

impl Layout {
    pub fn water_capacity(&self) -> i64 {
        self.water_volume * WATER_PER_VOLUME
    }

    pub fn steam_capacity(&self) -> i64 {
        self.steam_volume * STEAM_PER_VOLUME
    }
}

const NEIGHBORS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// `FormationProtocol.explore`: how many positions `ok` accepts that connect to `start`.
fn explore(start: Pos, ok: &dyn Fn(Pos) -> bool) -> i64 {
    if !ok(start) {
        return 0;
    }
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        for d in NEIGHBORS {
            let n = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            if !seen.contains(&n) && ok(n) {
                seen.insert(n);
                queue.push_back(n);
            }
        }
    }
    seen.len() as i64
}

/// `BoilerValidator.postcheck` on a cuboid `multiblock::validate` accepted with
/// the boiler's rules: every position inside the bounds is then a shell block,
/// air, or one of `s.interior`, whose block ids `block_at` gives.
pub fn layout(s: &Structure, block_at: &dyn Fn(Pos) -> String) -> Result<Layout, &'static str> {
    let mut dispersers: Vec<Pos> = Vec::new();
    let mut elements: Vec<Pos> = Vec::new();
    for &p in &s.interior {
        match block_at(p).as_str() {
            DISPERSER => dispersers.push(p),
            ELEMENT => elements.push(p),
            _ => {}
        }
    }
    let Some(&first) = dispersers.first() else { return Err("no pressure disperser layer") };
    if elements.is_empty() {
        return Err("invalid superheating element arrangement");
    }
    let dy = first[1];
    // The whole inner plane at the first disperser's height must be dispersers, and there may be no others.
    let plane: HashSet<Pos> = dispersers.iter().copied().filter(|p| p[1] == dy).collect();
    let mut on_plane = 0;
    for x in s.min[0] + 1..s.max[0] {
        for z in s.min[2] + 1..s.max[2] {
            if !plane.contains(&[x, dy, z]) {
                return Err("missing pressure disperser");
            }
            on_plane += 1;
        }
    }
    if dispersers.len() > on_plane {
        return Err("extra pressure disperser");
    }
    // Every element below the plane and connected to the first one.
    let element_set: HashSet<Pos> = elements.iter().copied().collect();
    let connected = explore(elements[0], &|p| p[1] < dy && element_set.contains(&p));
    if elements.len() as i64 > connected {
        return Err("invalid superheating element arrangement");
    }
    // Water: air and shell blocks (not elements) from the floor up to below the plane.
    let water = |p: Pos| {
        p[1] >= s.min[1] && p[1] < dy && (0..3).all(|a| p[a] >= s.min[a] && p[a] <= s.max[a]) && !element_set.contains(&p)
    };
    let (mut total, mut seed) = (0i64, None);
    for x in s.min[0]..=s.max[0] {
        for y in s.min[1] + 1..dy {
            for z in s.min[2]..=s.max[2] {
                if water([x, y, z]) {
                    total += 1;
                    seed = Some([x, y, z]);
                }
            }
        }
    }
    let water_volume = seed.map_or(0, |p| explore(p, &water));
    if total > water_volume {
        return Err("disconnected air pockets");
    }
    let size = s.size();
    let steam_volume = (size[0] * size[2]) as i64 * (s.max[1] - dy) as i64;
    Ok(Layout { water_volume, steam_volume, elements: elements.len() as u32, disperser_y: dy })
}

/// The boiler's heat capacity (`onCreated`: 50 per shell block).
pub fn heat_capacity(shell_blocks: usize) -> f64 {
    CASING_HEAT_CAPACITY * shell_blocks as f64
}

/// `BasicHeatCapacitor.updateHeatAndCapacity`: a new capacity keeps the heat
/// and adds (or removes) the ambient temperature's worth of the difference.
pub fn resize_heat(heat: f64, old_capacity: f64, new_capacity: f64, ambient: f64) -> f64 {
    (heat + (new_capacity - old_capacity) * ambient).max(0.0)
}

/// `getBoilCapacity`: the most the elements can boil per tick (mB).
pub fn boil_capacity(elements: u32) -> i64 {
    (SUPERHEATING_HEAT_TRANSFER * elements as f64 / WATER_ENTHALPY * STEAM_EFFICIENCY) as i64
}

/// The boiler's shared state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Boiler {
    pub heat: f64,
    pub heat_capacity: f64,
    pub water: i64,
    pub steam: i64,
}

impl Boiler {
    pub fn temperature(&self) -> f64 {
        if self.heat_capacity > 0.0 { self.heat / self.heat_capacity } else { 0.0 }
    }

    /// The boiler as a heat store its neighbours conduct to (`simulateAdjacent`).
    pub fn cell(&self) -> Cell {
        Cell {
            heat: self.heat,
            capacity: self.heat_capacity,
            inverse_conduction: CASING_INVERSE_CONDUCTION,
            inverse_insulation: CASING_INVERSE_INSULATION,
        }
    }

    /// Whether the elements glow (`hotMap`).
    pub fn hot(&self) -> bool {
        self.temperature() >= BOIL_TEMP - 0.01
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tick {
    /// Kelvin lost to the air.
    pub environment_loss: f64,
    pub boil_rate: i64,
    pub max_boil: i64,
}

/// One `BoilerMultiblockData.tick` (without the coolant and the output).
pub fn tick(b: &mut Boiler, layout: &Layout, ambient: f64) -> Tick {
    let mut out = Tick::default();
    if b.heat_capacity <= 0.0 {
        return out;
    }
    // `simulateEnvironment`: once, through the casing's insulation.
    let inverse = crate::generator::AIR_INVERSE_COEFFICIENT + CASING_INVERSE_INSULATION + CASING_INVERSE_CONDUCTION;
    let t = (b.temperature() - ambient) / inverse;
    b.heat = (b.heat - t * b.heat_capacity).max(0.0);
    out.environment_loss = t.max(0.0);
    let temp = b.temperature();
    if temp >= BOIL_TEMP && b.water > 0 {
        let available = ((temp - BOIL_TEMP) * b.heat_capacity * WATER_CONDUCTIVITY)
            .min(SUPERHEATING_HEAT_TRANSFER * layout.elements as f64);
        out.max_boil = (STEAM_EFFICIENCY * available / WATER_ENTHALPY).floor() as i64;
        let room = (layout.steam_capacity() - b.steam).max(0);
        let boiled = out.max_boil.min(room).min(b.water).max(0);
        if boiled > 0 {
            b.water -= boiled;
            b.steam += boiled;
            b.heat = (b.heat - boiled as f64 * WATER_ENTHALPY / STEAM_EFFICIENCY).max(0.0);
        }
        out.boil_rate = boiled;
    }
    out
}

/// One valve tick between its buffers and the boiler: its water always goes in
/// (so switching modes never strands it), and in output mode it refills its
/// steam buffer, else its steam goes back.
pub fn valve_exchange(water_buffer: &mut i64, steam_buffer: &mut i64, b: &mut Boiler, layout: &Layout, output: bool) {
    let moved = (*water_buffer).min(layout.water_capacity() - b.water).max(0);
    b.water += moved;
    *water_buffer -= moved;
    if output {
        let moved = b.steam.min(BUFFER as i64 - *steam_buffer).max(0);
        b.steam -= moved;
        *steam_buffer += moved;
    } else {
        let moved = (*steam_buffer).min(layout.steam_capacity() - b.steam).max(0);
        b.steam += moved;
        *steam_buffer -= moved;
    }
}

/// Menu data, 16 bits per entry: water (3), water capacity (3), steam (3),
/// steam capacity (3), temperature in K (3), boil rate (3), max boil (3),
/// elements, valve mode, formed.
pub const DATA_WATER: usize = 0;
pub const DATA_WATER_CAPACITY: usize = 3;
pub const DATA_STEAM: usize = 6;
pub const DATA_STEAM_CAPACITY: usize = 9;
pub const DATA_TEMPERATURE: usize = 12;
pub const DATA_BOIL: usize = 15;
pub const DATA_MAX_BOIL: usize = 18;
pub const DATA_ELEMENTS: usize = 21;
pub const DATA_MODE: usize = 22;
pub const DATA_FORMED: usize = 23;
pub const DATA_LEN: usize = 24;

pub struct Menu {
    pub boiler: Boiler,
    pub layout: Layout,
    pub boil_rate: i64,
    pub max_boil: i64,
    pub output: bool,
    pub formed: bool,
}

pub fn menu_data(m: &Menu) -> [i32; DATA_LEN] {
    use crate::dynamic_tank::encode_long as e;
    let mut d = [0; DATA_LEN];
    let longs = [
        (DATA_WATER, m.boiler.water),
        (DATA_WATER_CAPACITY, m.layout.water_capacity()),
        (DATA_STEAM, m.boiler.steam),
        (DATA_STEAM_CAPACITY, m.layout.steam_capacity()),
        (DATA_TEMPERATURE, m.boiler.temperature().round() as i64),
        (DATA_BOIL, m.boil_rate),
        (DATA_MAX_BOIL, m.max_boil),
    ];
    for (at, v) in longs {
        d[at..at + 3].copy_from_slice(&e(v));
    }
    d[DATA_ELEMENTS] = m.layout.elements.min(0xFFFF) as i32;
    d[DATA_MODE] = m.output as i32;
    d[DATA_FORMED] = m.formed as i32;
    d
}

/// The valve's mode button: below the five text lines, above the inventory (`tank::INVENTORY_Y` 84).
pub const BUTTON_MODE: i32 = 220;
pub const MODE_BUTTON: [f32; 4] = [8.0, 67.0, 160.0, 14.0];

pub fn mode_name(output: bool) -> &'static str {
    if output { "Output Steam" } else { "Input" }
}

/// The screen's text lines from the menu data.
pub fn lines(data: &[i32]) -> Vec<String> {
    let l = |at| crate::dynamic_tank::read_long(data, at);
    let amount = crate::dynamic_tank::amount_text;
    let elements = data.get(DATA_ELEMENTS).copied().unwrap_or(0).max(0) as u32;
    vec![
        format!("Water: {} / {}", amount(l(DATA_WATER)), amount(l(DATA_WATER_CAPACITY))),
        format!("Steam: {} / {}", amount(l(DATA_STEAM)), amount(l(DATA_STEAM_CAPACITY))),
        format!("Temp: {} K  Heaters: {elements}", l(DATA_TEMPERATURE)),
        format!("Boil: {} mB/t  Max: {}", l(DATA_BOIL), l(DATA_MAX_BOIL)),
        format!("Boil Capacity: {} mB/t", crate::cube::si(boil_capacity(elements))),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::multiblock::{validate, Cell as C, Outcome};
    use std::collections::HashMap;

    /// A boiler shell `min..=max` with dispersers filling the inner plane at `dy`
    /// and elements at `elements`; everything else inside is air.
    fn world(min: Pos, max: Pos, dy: i32, elements: &[Pos]) -> HashMap<Pos, &'static str> {
        let mut w = HashMap::new();
        for x in min[0]..=max[0] {
            for y in min[1]..=max[1] {
                for z in min[2]..=max[2] {
                    let shell = x == min[0] || x == max[0] || y == min[1] || y == max[1] || z == min[2] || z == max[2];
                    let id = if shell {
                        CASING
                    } else if y == dy {
                        DISPERSER
                    } else {
                        "minecraft:air"
                    };
                    w.insert([x, y, z], id);
                }
            }
        }
        for &e in elements {
            w.insert(e, ELEMENT);
        }
        w
    }

    fn check(w: &HashMap<Pos, &'static str>, seed: Pos) -> Result<Layout, &'static str> {
        let s = match validate(seed, &DEF.rules, &mut |p| DEF.classify(w.get(&p).copied().unwrap_or("minecraft:air"))) {
            Outcome::Formed(s) => s,
            other => panic!("cuboid not formed: {other:?}"),
        };
        layout(&s, &|p| w.get(&p).copied().unwrap_or("minecraft:air").to_owned())
    }

    #[test]
    fn smallest_boiler() {
        // 3x4x3: element at y 1, disperser at y 2.
        let w = world([0, 0, 0], [2, 3, 2], 2, &[[1, 1, 1]]);
        let l = check(&w, [0, 0, 0]).unwrap();
        assert_eq!(l, Layout { water_volume: 17, steam_volume: 9, elements: 1, disperser_y: 2 });
        assert_eq!(l.water_capacity(), 17 * 16_000);
        assert_eq!(l.steam_capacity(), 9 * 160_000);
        let s = match validate([0, 0, 0], &DEF.rules, &mut |p| DEF.classify(w.get(&p).copied().unwrap_or("minecraft:air"))) {
            Outcome::Formed(s) => s,
            _ => unreachable!(),
        };
        assert_eq!(s.shell.len(), 34);
        assert_eq!(heat_capacity(s.shell.len()), 1_700.0);
    }

    #[test]
    fn bigger_boiler_volumes() {
        // 5x7x5, plane at y 4: water from the floor to y 3 (4 layers of 25) minus 2 elements.
        let w = world([0, 0, 0], [4, 6, 4], 4, &[[2, 1, 2], [2, 2, 2]]);
        let l = check(&w, [4, 6, 4]).unwrap();
        assert_eq!(l.water_volume, 4 * 25 - 2);
        assert_eq!(l.steam_volume, 25 * 2);
        assert_eq!(l.elements, 2);
    }

    #[test]
    fn postcheck_failures() {
        let mut w = world([0, 0, 0], [4, 6, 4], 4, &[[2, 1, 2]]);
        w.insert([1, 4, 1], "minecraft:air");
        assert_eq!(check(&w, [0, 0, 0]), Err("missing pressure disperser"));

        let mut w = world([0, 0, 0], [4, 6, 4], 4, &[[2, 1, 2]]);
        w.insert([2, 2, 2], DISPERSER);
        assert_eq!(check(&w, [0, 0, 0]), Err("missing pressure disperser"), "lowest disperser decides the plane");

        let mut w = world([0, 0, 0], [4, 6, 4], 4, &[[2, 1, 2]]);
        w.insert([2, 5, 2], DISPERSER);
        assert_eq!(check(&w, [0, 0, 0]), Err("extra pressure disperser"));

        let w = world([0, 0, 0], [4, 6, 4], 0, &[[2, 1, 2]]);
        assert_eq!(check(&w, [0, 0, 0]), Err("no pressure disperser layer"));

        let w = world([0, 0, 0], [4, 6, 4], 4, &[]);
        assert_eq!(check(&w, [0, 0, 0]), Err("invalid superheating element arrangement"));

        // Two elements that do not touch.
        let w = world([0, 0, 0], [4, 6, 4], 4, &[[1, 1, 1], [3, 1, 3]]);
        assert_eq!(check(&w, [0, 0, 0]), Err("invalid superheating element arrangement"));

        // An element above the plane.
        let w = world([0, 0, 0], [4, 6, 4], 4, &[[2, 5, 2]]);
        assert_eq!(check(&w, [0, 0, 0]), Err("invalid superheating element arrangement"));
    }

    /// Upstream counts the air from the layer above the floor but floods from the floor up, so a
    /// small enclosed pocket still forms (its block counts as water volume only if reached).
    #[test]
    fn air_pockets_compare_like_upstream() {
        // 5x6x5, plane at y 4; elements fill y 1..=3 except a single air block at (2,2,2).
        let mut elements = Vec::new();
        for x in 1..=3 {
            for y in 1..=3 {
                for z in 1..=3 {
                    if [x, y, z] != [2, 2, 2] {
                        elements.push([x, y, z]);
                    }
                }
            }
        }
        let w = world([0, 0, 0], [4, 5, 4], 4, &elements);
        assert_eq!(check(&w, [0, 0, 0]).map(|l| l.water_volume), Ok(5 * 5 * 4 - 27));
        // A pocket bigger than the floor fails: 7x18x7, a 5x5 tube of elements around 3x3 air, 14 high.
        let mut elements = Vec::new();
        for x in 1..=5 {
            for y in 1..=15 {
                for z in 1..=5 {
                    let inner = (2..=4).contains(&x) && (2..=4).contains(&z) && (2..=15).contains(&y);
                    if !inner {
                        elements.push([x, y, z]);
                    }
                }
            }
        }
        // Close the tube's top with a layer of elements at y 15 so the air is sealed.
        for x in 2..=4 {
            for z in 2..=4 {
                elements.push([x, 15, z]);
            }
        }
        let w = world([0, 0, 0], [6, 17, 6], 16, &elements);
        assert_eq!(check(&w, [0, 0, 0]), Err("disconnected air pockets"));
    }

    #[test]
    fn boil_capacity_per_element() {
        assert_eq!(boil_capacity(1), 320_000);
        assert_eq!(boil_capacity(10), 3_200_000);
    }

    #[test]
    fn resize_keeps_temperature_for_ambient_heat() {
        let ambient = 300.0;
        let heat = resize_heat(1_700.0 * ambient, 1_700.0, 3_400.0, ambient);
        assert_eq!(heat / 3_400.0, ambient);
        assert_eq!(resize_heat(10.0, 100.0, 0.0, 300.0), 0.0);
    }

    fn layout_1() -> Layout {
        Layout { water_volume: 17, steam_volume: 9, elements: 1, disperser_y: 2 }
    }

    #[test]
    fn cold_boiler_does_not_boil_and_cools_to_ambient() {
        let mut b = Boiler { heat: 1_700.0 * 350.0, heat_capacity: 1_700.0, water: 1_000, steam: 0 };
        let t = tick(&mut b, &layout_1(), 300.0);
        assert_eq!((t.boil_rate, t.max_boil), (0, 0));
        assert!(t.environment_loss > 0.0 && b.temperature() < 350.0);
        let lost = 50.0 / 110_001.0;
        assert!((t.environment_loss - lost).abs() < 1e-12);
    }

    #[test]
    fn hot_boiler_boils_and_pays_heat() {
        // 400 K: available = 26.85 * 1700 * 0.7 = 31,951.5 heat, max boil floor(0.2 * that / 10) = 639.
        let mut b = Boiler { heat: 1_700.0 * 400.0, heat_capacity: 1_700.0, water: 100_000, steam: 0 };
        let before = b.heat;
        let t = tick(&mut b, &layout_1(), 300.0);
        assert_eq!(t.max_boil, 639);
        assert_eq!(t.boil_rate, 639);
        assert_eq!((b.water, b.steam), (100_000 - 639, 639));
        let env = (400.0 - 300.0) / 110_001.0 * 1_700.0;
        assert!((before - env - 639.0 * 50.0 - b.heat).abs() < 1e-6);
    }

    #[test]
    fn boiling_is_capped_by_elements_water_and_steam_room() {
        // Very hot: the single element's 16,000,000 heat caps it at 320,000 mB/t.
        let mut b = Boiler { heat: 1_700.0 * 1e6, heat_capacity: 1_700.0, water: i64::MAX / 4, steam: 0 };
        let big = Layout { water_volume: 1_000_000, steam_volume: 1_000_000, elements: 1, disperser_y: 0 };
        assert_eq!(tick(&mut b, &big, 300.0).boil_rate, 320_000);
        let mut b = Boiler { heat: 1_700.0 * 1e6, heat_capacity: 1_700.0, water: 7, steam: 0 };
        assert_eq!(tick(&mut b, &big, 300.0).boil_rate, 7, "only the water there is");
        let mut b = Boiler { heat: 1_700.0 * 1e6, heat_capacity: 1_700.0, water: 1_000_000, steam: 9 * 160_000 - 5 };
        assert_eq!(tick(&mut b, &layout_1(), 300.0).boil_rate, 5, "only the steam room there is");
    }

    #[test]
    fn valve_moves_water_in_and_steam_out() {
        let l = layout_1();
        let mut b = Boiler { heat: 0.0, heat_capacity: 1_700.0, water: l.water_capacity() - 100, steam: 1_000 };
        let (mut w, mut s) = (500i64, 0i64);
        valve_exchange(&mut w, &mut s, &mut b, &l, true);
        assert_eq!((w, b.water), (400, l.water_capacity()), "water only up to capacity");
        assert_eq!((s, b.steam), (1_000, 0));
        valve_exchange(&mut w, &mut s, &mut b, &l, false);
        assert_eq!((s, b.steam), (0, 1_000), "input mode hands steam back");
    }

    #[test]
    fn conductor_heats_the_boiler() {
        let b = Boiler { heat: 1_700.0 * 300.0, heat_capacity: 1_700.0, water: 0, steam: 0 };
        let mut boiler = b.cell();
        let mut hot = Cell { heat: 1_000.0, capacity: 1.0, inverse_conduction: 5.0, inverse_insulation: 0.0 };
        assert!(hot.conduct_into(&mut boiler) > 0.0);
        assert!(boiler.heat > b.heat);
    }

    #[test]
    fn menu_data_round_trips() {
        let m = Menu {
            boiler: Boiler { heat: 1_700.0 * 400.0, heat_capacity: 1_700.0, water: 123_456, steam: 9_999_999_999 },
            layout: layout_1(),
            boil_rate: 639,
            max_boil: 640,
            output: true,
            formed: true,
        };
        let d = menu_data(&m);
        assert!(d.iter().all(|v| (0..=0xFFFF).contains(v)));
        let l = |at| crate::dynamic_tank::read_long(&d, at);
        assert_eq!((l(DATA_WATER), l(DATA_STEAM), l(DATA_TEMPERATURE)), (123_456, 9_999_999_999, 400));
        assert_eq!((l(DATA_BOIL), l(DATA_MAX_BOIL)), (639, 640));
        assert_eq!((d[DATA_ELEMENTS], d[DATA_MODE], d[DATA_FORMED]), (1, 1, 1));
        assert_eq!(lines(&d)[4], "Boil Capacity: 320.00 k mB/t");
    }

    #[test]
    fn def_classifies_blocks() {
        assert_eq!(DEF.classify(CASING), C::Frame);
        assert_eq!(DEF.classify(VALVE), C::Valve);
        assert_eq!(DEF.classify(DISPERSER), C::Interior);
        assert_eq!(DEF.classify(ELEMENT), C::Interior);
        assert!(DEF.is_member(CASING) && DEF.is_member(VALVE) && !DEF.is_member(ELEMENT));
    }
}
