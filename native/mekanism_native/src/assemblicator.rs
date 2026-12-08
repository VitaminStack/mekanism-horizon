//! The Formulaic Assemblicator's rules that need no game (M05/M11): slot layout, menu data,
//! buttons and the stock control map (`TileEntityFormulaicAssemblicator`, Mekanism 26.3). The
//! host side, which matches the crafting grid through the game's recipes, is `assemblicators.rs`.

/// The block and its menu (`data/mekanism/horizon/menu/formulaic_assemblicator.json`).
pub const BLOCK: &str = "mekanism:formulaic_assemblicator";
pub const MENU: &str = "mekanism:formulaic_assemblicator";
/// `MekanismItems.CRAFTING_FORMULA`.
pub const FORMULA_ITEM: &str = "mekanism:crafting_formula";

/// `BASE_TICKS_REQUIRED`: 2 seconds per craft in auto mode.
pub const TICKS: i32 = 40;
/// `UsageConfig.formulaicAssemblicator`: 5 FE per tick while crafting.
pub const USAGE: i32 = 5;
/// `AttributeEnergy`: no storage config, so `STORAGE_MULTIPLIER` (4) x usage.
pub const CAPACITY: i32 = 4 * USAGE;

/// Slots in upstream's order: the formula, 18 stock (input) slots, the 3 x 3 grid, 6 outputs, energy.
pub const SLOT_FORMULA: usize = 0;
pub const INPUTS: std::ops::Range<usize> = 1..19;
pub const GRID: std::ops::Range<usize> = 19..28;
pub const OUTPUTS: std::ops::Range<usize> = 28..34;
pub const SLOT_ENERGY: usize = 34;
pub const SLOTS: usize = 35;

/// The screen: upstream's 176 x 230 (`DEFAULT_IMAGE_HEIGHT + 64`), the player inventory below.
pub const WIDTH: f32 = 176.0;
pub const HEIGHT: f32 = 230.0;
pub const INVENTORY_X: f32 = 8.0;
pub const INVENTORY_Y: f32 = 148.0;

/// Slot positions by index (`getInitialInventory`).
pub fn slot_positions() -> Vec<Option<[f32; 2]>> {
    let mut at = vec![Some([6.0, 26.0])];
    at.extend((0..18).map(|i| Some([8.0 + (i % 9) as f32 * 18.0, 98.0 + (i / 9) as f32 * 18.0])));
    at.extend((0..9).map(|i| Some([26.0 + (i % 3) as f32 * 18.0, 17.0 + (i / 3) as f32 * 18.0])));
    at.extend((0..6).map(|i| Some([116.0 + (i % 2) as f32 * 18.0, 17.0 + (i / 2) as f32 * 18.0])));
    at.push(Some([152.0, 76.0]));
    at
}

/// Menu data: energy, operating ticks, then the flags below.
pub const DATA_ENERGY: usize = 0;
pub const DATA_PROGRESS: usize = 1;
pub const DATA_FLAGS: usize = 2;
pub const DATA_LEN: usize = 3;

pub const FLAG_AUTO: i32 = 1;
pub const FLAG_STOCK: i32 = 2;
/// The grid makes something (`hasRecipe`).
pub const FLAG_RECIPE: i32 = 4;
/// The formula slot holds a valid encoded formula (`hasValidFormula`).
pub const FLAG_FORMULA: i32 = 8;
/// The formula slot holds a blank Crafting Formula (the encode button's condition).
pub const FLAG_BLANK: i32 = 16;
/// Energy was used this tick (`usedEnergy`).
pub const FLAG_USED: i32 = 32;

/// The GUI buttons (`GuiInteraction`), by menu button id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Encode,
    StockControl,
    /// Fill the grid from stock with a formula, empty it into stock without one.
    FillEmpty,
    CraftSingle,
    CraftAll,
    AutoMode,
}

pub const BUTTONS: [Button; 6] =
    [Button::Encode, Button::StockControl, Button::FillEmpty, Button::CraftSingle, Button::CraftAll, Button::AutoMode];

impl Button {
    pub fn id(self) -> i32 {
        BUTTONS.iter().position(|b| *b == self).unwrap_or(0) as i32
    }

    pub fn of(id: i32) -> Option<Button> {
        usize::try_from(id).ok().and_then(|i| BUTTONS.get(i)).copied()
    }

    /// Where upstream's GUI puts it: x, y, width, height.
    pub fn rect(self) -> [f32; 4] {
        match self {
            Button::Encode => [7.0, 45.0, 14.0, 14.0],
            Button::StockControl => [26.0, 75.0, 16.0, 16.0],
            Button::FillEmpty => [44.0, 75.0, 16.0, 16.0],
            Button::CraftSingle => [71.0, 75.0, 16.0, 16.0],
            Button::CraftAll => [89.0, 75.0, 16.0, 16.0],
            Button::AutoMode => [107.0, 75.0, 16.0, 16.0],
        }
    }

    /// Whether the button does anything with these flags (upstream's `setCheckActive`).
    pub fn active(self, flags: i32) -> bool {
        let has = |f: i32| flags & f != 0;
        match self {
            Button::Encode => !has(FLAG_AUTO) && has(FLAG_RECIPE) && !has(FLAG_FORMULA) && has(FLAG_BLANK),
            Button::StockControl | Button::AutoMode => has(FLAG_FORMULA),
            Button::FillEmpty => !has(FLAG_AUTO),
            Button::CraftSingle | Button::CraftAll => !has(FLAG_AUTO) && has(FLAG_RECIPE),
        }
    }

    /// The label drawn on it and its tooltip (`MekanismLang`).
    pub fn label(self, flags: i32) -> (&'static str, &'static str) {
        let on = |f: i32| flags & f != 0;
        match self {
            Button::Encode => ("E", "Encode Formula"),
            Button::StockControl if on(FLAG_STOCK) => ("S", "Stock Control: On"),
            Button::StockControl => ("s", "Stock Control: Off"),
            Button::FillEmpty if on(FLAG_FORMULA) => ("F", "Fill Grid"),
            Button::FillEmpty => ("V", "Empty Grid"),
            Button::CraftSingle => ("1", "Craft Single Item"),
            Button::CraftAll => ("*", "Craft Available Items"),
            Button::AutoMode if on(FLAG_AUTO) => ("A", "Auto-Mode: On"),
            Button::AutoMode => ("a", "Auto-Mode: Off"),
        }
    }
}

/// The button under `at` (screen-relative), if any.
pub fn button_at(at: [f32; 2]) -> Option<Button> {
    BUTTONS.into_iter().find(|b| inside(b.rect(), at))
}

pub fn inside([x, y, w, h]: [f32; 4], [px, py]: [f32; 2]) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

/// The progress arrow (`GuiProgress` TALL_RIGHT at 86, 43) and the recipe check slot (88, 22).
pub const PROGRESS_BAR: [f32; 4] = [86.0, 43.0, 20.0, 15.0];
pub const RECIPE_MARK: [f32; 4] = [88.0, 22.0, 18.0, 18.0];
/// `GuiVerticalPowerBar` at 159, 15.
pub const ENERGY_GAUGE: [f32; 4] = [159.0, 15.0, 6.0, 54.0];

/// The screen's tooltips: a button's name, the energy gauge's amount, the recipe mark.
pub fn tooltip(data: &[i32], at: [f32; 2]) -> Vec<String> {
    let d = |i: usize| data.get(i).copied().unwrap_or(0);
    let flags = d(DATA_FLAGS);
    if let Some(b) = button_at(at) {
        return vec![b.label(flags).1.to_owned()];
    }
    if inside(ENERGY_GAUGE, at) {
        return vec![format!("Energy: {} / {} FE", d(DATA_ENERGY), CAPACITY)];
    }
    if inside(RECIPE_MARK, at) {
        return vec![if flags & FLAG_RECIPE != 0 { "Valid recipe" } else { "No recipe" }.to_owned()];
    }
    if inside(PROGRESS_BAR, at) {
        return vec![format!("{} / {} ticks", d(DATA_PROGRESS), TICKS)];
    }
    Vec::new()
}

/// `buildStockControlMap`: each kind of item the formula takes, in grid order of first appearance,
/// gets two stock slots for every grid slot it fills; the rest stay unmanaged (`None`). `same` says
/// whether two formula entries are one kind of item (id and components).
pub fn stock_map<T: Clone>(formula: &[Option<T>], same: impl Fn(&T, &T) -> bool) -> Vec<Option<T>> {
    let mut kinds: Vec<(T, usize)> = Vec::new();
    for item in formula.iter().flatten() {
        match kinds.iter_mut().find(|(k, _)| same(k, item)) {
            Some((_, n)) => *n += 1,
            None => kinds.push((item.clone(), 1)),
        }
    }
    let mut map: Vec<Option<T>> = kinds.into_iter().flat_map(|(k, n)| std::iter::repeat_n(Some(k), 2 * n)).collect();
    map.resize(INPUTS.len(), None);
    map.truncate(INPUTS.len());
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_match_the_layout() {
        assert_eq!(slot_positions().len(), SLOTS);
        assert_eq!(OUTPUTS.end, SLOT_ENERGY);
        assert_eq!(slot_positions()[GRID.start], Some([26.0, 17.0]));
        assert_eq!(slot_positions()[INPUTS.end - 1], Some([152.0, 116.0]));
    }

    #[test]
    fn stock_map_gives_two_slots_per_grid_slot_in_first_seen_order() {
        let f = [Some("plank"), Some("plank"), None, Some("stick"), None, None, None, None, None];
        let map = stock_map(&f, |a, b| a == b);
        let want: Vec<Option<&str>> =
            [Some("plank"); 4].into_iter().chain([Some("stick"); 2]).chain([None; 12]).collect();
        assert_eq!(map, want);
        let full = [Some("a"); 9];
        assert_eq!(stock_map(&full, |a, b| a == b), vec![Some("a"); 18]);
    }

    #[test]
    fn buttons_round_trip_and_follow_upstream_activity() {
        for b in BUTTONS {
            assert_eq!(Button::of(b.id()), Some(b));
            let [x, y, ..] = b.rect();
            assert_eq!(button_at([x + 1.0, y + 1.0]), Some(b));
        }
        assert!(Button::Encode.active(FLAG_RECIPE | FLAG_BLANK));
        assert!(!Button::Encode.active(FLAG_RECIPE | FLAG_BLANK | FLAG_AUTO));
        assert!(!Button::CraftSingle.active(FLAG_AUTO | FLAG_RECIPE));
        assert!(Button::AutoMode.active(FLAG_FORMULA));
        assert!(!Button::AutoMode.active(FLAG_RECIPE));
    }
}
