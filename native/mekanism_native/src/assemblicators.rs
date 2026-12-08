//! The host side of the Formulaic Assemblicator and the Crafting Formula (M05/M11): tick, buttons,
//! container, screen, and the formula on the item. Layout and rules without the game are in
//! `assemblicator.rs`. Port of `TileEntityFormulaicAssemblicator`, `RecipeFormula`,
//! `FormulaComponent` and `ItemCraftingFormula` (Mekanism 26.3).
//!
//! The crafting grid matches through the game's own crafting recipes (`LevelRef::recipe_for`,
//! `minecraft:crafting`, data packs included), so every mod's recipe works as upstream.
//!
//! Saved state: the items, `energy`, `mekanism_progress` (operating ticks), `mekanism_fa_auto` and
//! `mekanism_fa_stock`. What upstream keeps in fields that are not saved (the matched recipe, "may
//! try to move", "needs organizing") is kept in memory per block (`MEMORY`) and rebuilt when lost.
//!
//! The formula lives on the Crafting Formula's `minecraft:custom_data`: `mekanism_formula`, the
//! nine grid cells as item NBT (`ItemStack::to_nbt`, count 1; an empty compound for an empty cell),
//! and `mekanism_formula_invalid` (byte) once the recipe no longer exists. Its item model picks the
//! encoded or invalid look from `minecraft:custom_model_data` strings (`encoded`, `invalid`).
//!
//! Not ported (docs/sessions/w4-vanilla-recipes.md): upgrades, redstone control and pulse mode, side
//! config and auto-eject, the ghost items of the formula in the grid, locking the grid slots in auto
//! mode, flushing the matched recipe on `/reload` before the grid changes.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mod_api::{
    ClientHost, Compound, Host, Identifier, ItemStack, MenuPart, MenuSlotRulesEvent, ModContainer, ModEnergyBuffer,
    RecipeInput, ServerHost, Tag, Text,
};

use crate::assemblicator::{self as asm, Button};
use crate::compat::{self, BlockEntityTickEvent, ContainerAcceptsEvent, HostExt, MenuButtonEvent, NativeScreen, ScreenDrawEvent};
use crate::{ENERGY, ITEM_ENERGY, PROGRESS, gauge, item_buffer, key, read_energy, shrink, upgrade, write_int};

const AUTO: &str = "mekanism_fa_auto";
const STOCK: &str = "mekanism_fa_stock";
/// A number that names this block entity, so its in-memory state (`MEMORY`) is never taken over by a
/// new Assemblicator built at the same position.
const TOKEN: &str = "mekanism_fa_token";
/// Item custom data of an encoded Crafting Formula (see the module doc).
const FORMULA: &str = "mekanism_formula";
const INVALID: &str = "mekanism_formula_invalid";
const MODEL_DATA: &str = "minecraft:custom_model_data";

// ---- the formula on the item -------------------------------------------------------------------

/// The nine stored cells of a Crafting Formula and whether it is marked invalid; None for a blank
/// formula (`FormulaComponent.isEmpty`) or any other item.
fn stored(stack: &ItemStack) -> Option<(Vec<Compound>, bool)> {
    let data = compat::custom_data(stack)?;
    let Some(Tag::List(cells)) = data.get(&key(&data, FORMULA)) else { return None };
    let cells: Vec<Compound> = cells
        .iter()
        .map(|t| match t {
            Tag::Compound(c) => c.clone(),
            _ => Compound::new(),
        })
        .collect();
    if cells.len() != 9 || cells.iter().all(Compound::is_empty) {
        return None;
    }
    let invalid = matches!(data.get(&key(&data, INVALID)), Some(Tag::Byte(b)) if *b != 0);
    Some((cells, invalid))
}

/// The item id a stored cell names.
fn cell_id(cell: &Compound) -> Option<String> {
    match cell.get(&"id".into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn is_formula(host: &dyn Host, stack: &ItemStack) -> bool {
    compat::item_id(host, stack) == asm::FORMULA_ITEM
}

/// Write the formula data (`cells` None clears it, as a sneaking use does) and the model's look.
/// A cleared formula keeps no empty compound or removal marker, so it stacks with a new one.
fn write_formula(stack: &mut ItemStack, cells: Option<Vec<Compound>>, invalid: bool) {
    let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    let mut data = match patch.remove(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(d)) => d,
        _ => Compound::new(),
    };
    data.remove(&key(&data, FORMULA));
    data.remove(&key(&data, INVALID));
    patch.remove(&MODEL_DATA.into());
    if let Some(cells) = cells {
        data.insert(key(&data, FORMULA), Tag::List(cells.into_iter().map(Tag::Compound).collect()));
        if invalid {
            data.insert(key(&data, INVALID), Tag::Byte(1));
        }
        let mut model = Compound::new();
        let look = if invalid { "invalid" } else { "encoded" };
        model.insert("strings".into(), Tag::List(vec![Tag::String(look.into())]));
        patch.insert(MODEL_DATA.into(), Tag::Compound(model));
    }
    if !data.is_empty() {
        patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    }
    let _ = stack.set_components(patch);
}

/// `ItemCraftingFormula.use` while sneaking: forget the formula.
pub(super) fn clear_formula(stack: &mut ItemStack) {
    write_formula(stack, None, false);
}

/// The formula's state and ingredients (`ItemCraftingFormula.getName`, `FormulaComponent.addToTooltip`).
pub(super) fn tooltip(stack: &ItemStack) -> Vec<(Text, u32)> {
    let Some((cells, invalid)) = stored(stack) else { return Vec::new() };
    let mut lines = vec![if invalid {
        (Text::literal("Invalid"), 0xFF_AA0000)
    } else {
        (Text::literal("Encoded"), 0xFF_00AA00)
    }];
    let mut counts: Vec<(String, u32)> = Vec::new();
    for id in cells.iter().filter_map(cell_id) {
        match counts.iter_mut().find(|(have, _)| *have == id) {
            Some((_, n)) => *n += 1,
            None => counts.push((id, 1)),
        }
    }
    lines.push((Text::literal("Ingredients:"), 0xFF_AAAAAA));
    lines.extend(counts.into_iter().map(|(id, n)| (Text::literal(format!(" - {id} ({n})")), 0xFF_AAAAAA)));
    lines
}

// ---- matching through the game's crafting recipes ----------------------------------------------

fn one(stack: &ItemStack) -> ItemStack {
    let mut s = stack.clone();
    let _ = s.set_count(1);
    s
}

/// What the 3 x 3 grid crafts: the recipe id, output and per-slot remainders (`getRemainingItems`).
/// Err when the game could not answer (no level); `Ok(None)` when nothing matches.
fn craft(host: &dyn Host, grid: &[Option<ItemStack>]) -> Result<Option<(String, ItemStack, Vec<Option<ItemStack>>)>, ()> {
    if grid.iter().all(Option::is_none) {
        return Ok(None);
    }
    let level = host.level(host.dimension()).ok_or(())?;
    let kind = Identifier::parse("minecraft:crafting").map_err(|_| ())?;
    let slots = grid.iter().map(|s| s.as_ref().map(one)).collect();
    let found = level.recipe_for(host, &kind, &RecipeInput::Crafting { width: 3, height: 3, slots }).map_err(|_| ())?;
    Ok(found.filter(|m| m.output.count() > 0).map(|m| (m.recipe.to_string(), m.output, m.remainders)))
}

/// A valid formula (`RecipeFormula` with a recipe): its cells and the recipe they make.
#[derive(Clone, PartialEq)]
struct Formula {
    cells: Vec<Option<ItemStack>>,
    recipe: String,
}

/// What the grid makes now (`recalculateRecipe`).
#[derive(Clone, Default, PartialEq)]
struct Eval {
    output: Option<ItemStack>,
    remainders: Vec<Option<ItemStack>>,
    is_recipe: bool,
}

/// Upstream's unsaved fields, per block.
struct Memory {
    /// The stored cells the formula was loaded from.
    cells: Option<Vec<Compound>>,
    formula: Option<Formula>,
    /// The grid and formula recipe `eval` is for.
    evaluated: Option<(Vec<Option<ItemStack>>, Option<String>)>,
    eval: Eval,
    can_try_move: bool,
    needs_organize: bool,
    /// The stock slots as last left; a change (a hopper, a player) re-arms moving and organizing,
    /// as upstream's `inputSlotChanged` listener.
    stock: Option<Vec<Option<ItemStack>>>,
    /// The block entity it belongs to (`TOKEN`).
    token: i64,
    /// When it was last put back; unused entries expire (`put_memory`).
    used: Instant,
}

impl Memory {
    /// As after loading: organize and try to move once (`needsOrganize`, `canTryToMove`).
    fn new() -> Self {
        Memory {
            cells: None,
            formula: None,
            evaluated: None,
            eval: Eval::default(),
            can_try_move: true,
            needs_organize: true,
            stock: None,
            token: 0,
            used: Instant::now(),
        }
    }
}

/// Upstream's unsaved fields per Assemblicator, by dimension and position. An entry belongs to one
/// block entity (`token`): a new Assemblicator at the same place starts fresh. Entries of blocks that
/// stopped ticking (broken, exploded, chunk unloaded) are dropped once unused for `EXPIRY`; all of it
/// is rebuilt as after loading when it is gone.
struct Memories {
    entries: HashMap<(String, [i32; 3]), Memory>,
    swept: Instant,
}

static MEMORY: Mutex<Option<Memories>> = Mutex::new(None);
const EXPIRY: Duration = Duration::from_secs(60);

fn memories<R>(f: impl FnOnce(&mut Memories) -> R) -> R {
    let mut guard = MEMORY.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(|| Memories { entries: HashMap::new(), swept: Instant::now() }))
}

fn take_memory(at: &(String, [i32; 3]), token: i64) -> Memory {
    let found = memories(|m| m.entries.remove(at)).filter(|m| m.token == token);
    found.unwrap_or_else(|| Memory { token, ..Memory::new() })
}

fn put_memory(at: (String, [i32; 3]), mut m: Memory, items: &[Option<ItemStack>]) {
    m.stock = Some(items[asm::INPUTS].to_vec());
    m.used = Instant::now();
    memories(|all| {
        all.entries.insert(at, m);
        if all.swept.elapsed() >= EXPIRY {
            all.entries.retain(|_, e| e.used.elapsed() < EXPIRY);
            all.swept = Instant::now();
        }
    });
}

/// This block entity's `TOKEN`, made the first time it is needed (a write the caller saves).
fn token(nbt: &Compound) -> i64 {
    static NEXT: AtomicI64 = AtomicI64::new(0);
    match nbt.get(&key(nbt, TOKEN)) {
        Some(Tag::Long(t)) if *t != 0 => *t,
        _ => {
            if NEXT.load(Ordering::Relaxed) == 0 {
                let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_nanos() as i64) | 1;
                let _ = NEXT.compare_exchange(0, seed, Ordering::Relaxed, Ordering::Relaxed);
            }
            NEXT.fetch_add(2, Ordering::Relaxed)
        }
    }
}

fn write_token(nbt: &mut Compound, token: i64) {
    let k = key(nbt, TOKEN);
    if nbt.get(&k) != Some(&Tag::Long(token)) {
        nbt.insert(k, Tag::Long(token));
    }
}

/// One tick's or one button's work on a copy of the block entity's items.
struct Run<'a> {
    host: &'a dyn Host,
    items: Vec<Option<ItemStack>>,
    mem: Memory,
    auto: bool,
    stock: bool,
}

impl Run<'_> {
    fn grid(&self) -> Vec<Option<ItemStack>> {
        self.items[asm::GRID].to_vec()
    }

    /// `checkFormula`: load the formula in the formula slot, or mark it invalid when its recipe is gone.
    fn check_formula(&mut self, progress: &mut i32) {
        let host = self.host;
        let slot = self.items[asm::SLOT_FORMULA].clone().filter(|s| is_formula(host, s));
        let Some((cells, false)) = slot.as_ref().and_then(stored) else {
            self.mem.formula = None;
            self.mem.cells = None;
            return;
        };
        if self.mem.formula.is_some() && self.mem.cells.as_ref() == Some(&cells) {
            return;
        }
        let stacks: Option<Vec<Option<ItemStack>>> = cells
            .iter()
            .map(|c| if c.is_empty() { Some(None) } else { ItemStack::from_nbt(host, c).map(Some) })
            .collect();
        let found = match &stacks {
            Some(stacks) => craft(host, stacks),
            None => Ok(None),
        };
        match found {
            Ok(Some((recipe, ..))) => {
                let new = Formula { cells: stacks.unwrap_or_default(), recipe };
                // A different formula restarts the operation; none to one keeps the saved progress.
                if self.mem.formula.as_ref().is_some_and(|old| *old != new) {
                    *progress = 0;
                }
                self.mem.formula = Some(new);
                self.mem.cells = Some(cells);
            }
            Ok(None) => {
                // `loadFormula`: the recipe is gone (or an item unknown): mark the item invalid.
                let mut s = slot.expect("a stored formula is in the slot");
                write_formula(&mut s, Some(cells), true);
                self.items[asm::SLOT_FORMULA] = Some(s);
                self.mem.formula = None;
                self.mem.cells = None;
            }
            // The game could not answer this tick: leave the item, try again.
            Err(()) => self.mem.formula = None,
        }
    }

    /// `recalculateRecipe`, only when the grid or the formula changed.
    fn evaluate(&mut self) {
        let grid = self.grid();
        let recipe = self.mem.formula.as_ref().map(|f| f.recipe.clone());
        let key = (grid, recipe);
        if self.mem.evaluated.as_ref() == Some(&key) {
            return;
        }
        // A failed lookup (no level) is not remembered: the next call asks again.
        let Ok(matched) = craft(self.host, &key.0) else {
            self.mem.eval = Eval::default();
            self.mem.evaluated = None;
            return;
        };
        let eval = match (&key.1, matched) {
            (Some(want), Some((id, output, remainders))) if *want == id => Eval { output: Some(output), remainders, is_recipe: true },
            (None, Some((_, output, remainders))) => Eval { output: Some(output), remainders, is_recipe: true },
            _ => Eval::default(),
        };
        if eval != self.mem.eval {
            self.mem.needs_organize = true;
            self.mem.can_try_move = true;
        }
        self.mem.eval = eval;
        self.mem.evaluated = Some(key);
    }

    /// `RecipeFormula.isIngredientInPos`.
    fn in_pos(&self, stack: Option<&ItemStack>, i: usize) -> bool {
        let Some(f) = &self.mem.formula else { return false };
        match (stack, &f.cells[i]) {
            (None, want) => want.is_none(),
            (Some(_), None) => false,
            (Some(s), Some(want)) if s.is_stackable_with(want) => true,
            (Some(s), Some(_)) => {
                let mut dummy = f.cells.clone();
                dummy[i] = Some(one(s));
                matches!(craft(self.host, &dummy), Ok(Some((id, ..))) if id == f.recipe)
            }
        }
    }

    /// `RecipeFormula.isValidIngredient`; anything without a formula.
    fn valid_ingredient(&self, stack: &ItemStack) -> bool {
        let Some(f) = &self.mem.formula else { return true };
        if f.cells.iter().flatten().any(|c| c.is_stackable_with(stack)) {
            return true;
        }
        (0..9).filter(|&i| f.cells[i].is_some()).any(|i| {
            let mut dummy = f.cells.clone();
            dummy[i] = Some(one(stack));
            matches!(craft(self.host, &dummy), Ok(Some((id, ..))) if id == f.recipe)
        })
    }

    /// Which stock slots take `stack` (the input slots' predicate): with stock control a managed
    /// slot takes only its kind.
    fn input_slots_for(&self, stack: &ItemStack) -> Vec<usize> {
        let Some(f) = &self.mem.formula else { return asm::INPUTS.collect() };
        if !self.valid_ingredient(stack) {
            return Vec::new();
        }
        let map = if self.stock { asm::stock_map(&f.cells, |a, b| a.is_stackable_with(b)) } else { vec![None; asm::INPUTS.len()] };
        asm::INPUTS.filter(|k| map[k - asm::INPUTS.start].as_ref().is_none_or(|t| t.is_stackable_with(stack))).collect()
    }

    /// `moveItemsToGrid`.
    fn move_to_grid(&mut self) -> bool {
        if !self.mem.can_try_move {
            return false;
        }
        let mut ok = true;
        for i in 0..9 {
            let here = self.items[asm::GRID.start + i].clone();
            if !self.in_pos(here.as_ref(), i) && !self.try_move(i) {
                ok = false;
            }
        }
        if !ok {
            self.mem.can_try_move = false;
        }
        ok
    }

    /// `tryMoveToGrid`: the wrong stack back to stock, then one fitting item from stock.
    fn try_move(&mut self, i: usize) -> bool {
        let g = asm::GRID.start + i;
        if let Some(s) = self.items[g].clone() {
            let slots = self.input_slots_for(&s);
            if !put(self.host, &mut self.items, &slots, &s) {
                return false;
            }
            self.items[g] = None;
        }
        let mut checked: Vec<(ItemStack, bool)> = Vec::new();
        for k in asm::INPUTS {
            let Some(s) = self.items[k].clone() else { continue };
            let fits = match checked.iter().find(|(c, _)| c.is_stackable_with(&s)) {
                Some((_, fits)) => *fits,
                None => {
                    let fits = self.in_pos(Some(&s), i);
                    checked.push((one(&s), fits));
                    fits
                }
            };
            if fits {
                self.items[k] = shrink(&s, 1);
                self.items[g] = Some(one(&s));
                return true;
            }
        }
        false
    }

    /// `moveItemsToInput`: grid stacks into stock (all of them with `force`, else the misplaced ones).
    fn move_to_inputs(&mut self, force: bool) {
        for i in 0..9 {
            let g = asm::GRID.start + i;
            let Some(s) = self.items[g].clone() else { continue };
            if force || (self.mem.formula.is_some() && !self.in_pos(Some(&s), i)) {
                let slots = self.input_slots_for(&s);
                if put(self.host, &mut self.items, &slots, &s) {
                    self.items[g] = None;
                }
            }
        }
    }

    /// `doSingleCraft`: the output and every remainder into the output slots, one of each grid
    /// stack used; nothing changes unless all of it fits.
    fn single_craft(&mut self) -> bool {
        self.evaluate();
        let Some(output) = self.mem.eval.output.clone().filter(|_| self.mem.eval.is_recipe) else { return false };
        let mut items = self.items.clone();
        let outs: Vec<usize> = asm::OUTPUTS.collect();
        if !put(self.host, &mut items, &outs, &output) {
            return false;
        }
        for rest in self.mem.eval.remainders.iter().flatten() {
            if !put(self.host, &mut items, &outs, rest) {
                return false;
            }
        }
        for g in asm::GRID {
            if let Some(s) = items[g].clone() {
                items[g] = shrink(&s, 1);
            }
        }
        self.items = items;
        if self.mem.formula.is_some() {
            self.move_to_grid();
        }
        self.evaluate();
        true
    }

    /// `craftSingle`.
    fn craft_single(&mut self) -> bool {
        self.evaluate();
        let mut can = true;
        if self.mem.formula.is_some() && !self.mem.eval.is_recipe {
            can = self.move_to_grid();
        }
        can && self.single_craft()
    }

    /// `organizeStock`: managed slots first with their kind, the rest wherever there is room.
    fn organize(&mut self) {
        let Some(f) = &self.mem.formula else { return };
        let map = asm::stock_map(&f.cells, |a, b| a.is_stackable_with(b));
        let mut stored: Vec<(ItemStack, u32)> = Vec::new();
        for k in asm::INPUTS {
            if let Some(s) = &self.items[k] {
                match stored.iter_mut().find(|(c, _)| c.is_stackable_with(s)) {
                    Some((_, n)) => *n += s.count(),
                    None => stored.push((one(s), s.count())),
                }
            }
        }
        let max = |s: &ItemStack| self.host.max_stack_size(s.item()).unwrap_or(64).max(1);
        let with = |s: &ItemStack, n: u32| {
            let mut c = s.clone();
            c.set_count(n).ok().map(|_| c)
        };
        let mut out: Vec<Option<ItemStack>> = vec![None; asm::INPUTS.len()];
        let mut empty: VecDeque<usize> = VecDeque::new();
        for (i, kind) in map.iter().enumerate() {
            let Some(kind) = kind else {
                empty.push_front(i);
                continue;
            };
            match stored.iter_mut().find(|(c, n)| *n > 0 && c.is_stackable_with(kind)) {
                Some((c, n)) => {
                    let take = max(c).min(*n);
                    out[i] = with(c, take);
                    *n -= take;
                }
                None => empty.push_back(i),
            }
        }
        for (c, mut n) in stored {
            while n > 0 {
                let Some(i) = empty.pop_front() else { return }; // does not fit: leave it as it was
                let take = max(&c).min(n);
                out[i] = with(&c, take);
                n -= take;
            }
        }
        for (i, s) in out.into_iter().enumerate() {
            self.items[asm::INPUTS.start + i] = s;
        }
    }

    fn flags(&self, used: bool) -> i32 {
        let blank = self.items[asm::SLOT_FORMULA].as_ref().is_some_and(|s| is_formula(self.host, s) && stored(s).is_none());
        [
            (self.auto, asm::FLAG_AUTO),
            (self.stock, asm::FLAG_STOCK),
            (self.mem.eval.is_recipe, asm::FLAG_RECIPE),
            (self.mem.formula.is_some(), asm::FLAG_FORMULA),
            (blank, asm::FLAG_BLANK),
            (used, asm::FLAG_USED),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |f, (_, bit)| f | bit)
    }
}

/// Put all of `stack` into `slots` (onto the same kind first, then empty slots), or change nothing.
fn put(host: &dyn Host, items: &mut [Option<ItemStack>], slots: &[usize], stack: &ItemStack) -> bool {
    let max = host.max_stack_size(stack.item()).unwrap_or(64).max(1);
    let mut copy = items.to_vec();
    let mut left = stack.count();
    for pass in 0..2 {
        for &i in slots {
            if left == 0 {
                break;
            }
            match &copy[i] {
                Some(have) if pass == 0 && have.is_stackable_with(stack) && have.count() < max => {
                    let n = (max - have.count()).min(left);
                    let mut more = have.clone();
                    if more.set_count(have.count() + n).is_ok() {
                        copy[i] = Some(more);
                        left -= n;
                    }
                }
                None if pass == 1 => {
                    let n = max.min(left);
                    let mut s = stack.clone();
                    if s.set_count(n).is_ok() {
                        copy[i] = Some(s);
                        left -= n;
                    }
                }
                _ => {}
            }
        }
    }
    if left > 0 {
        return false;
    }
    items.clone_from_slice(&copy);
    true
}

/// The energy slot: an Energy Tablet or cube charges the machine at its rate.
fn charge(host: &dyn Host, items: &mut [Option<ItemStack>], energy: &mut i32) {
    let Some(stack) = items[asm::SLOT_ENERGY].as_mut() else { return };
    let Some((_, rate)) = item_buffer(&compat::item_id(host, stack)) else { return };
    let held = compat::custom_data(stack).map_or(0, |d| read_energy(&d, ITEM_ENERGY)).max(0);
    let moved = upgrade::charge(*energy, asm::CAPACITY, held, rate);
    if moved > 0 {
        *energy += moved;
        let mut d = compat::custom_data(stack).unwrap_or_default();
        d.insert(key(&d, ITEM_ENERGY), Tag::Int(held - moved));
        compat::set_custom_data(stack, d);
    }
}

fn start<'a>(host: &'a dyn Host, pos: [i32; 3], items: &[Option<ItemStack>], nbt: &Compound) -> ((String, [i32; 3]), Run<'a>) {
    let at = (host.dimension().to_owned(), pos);
    let mut items = items.to_vec();
    items.resize(asm::SLOTS, None);
    let mut mem = take_memory(&at, token(nbt));
    if mem.stock.as_deref() != Some(&items[asm::INPUTS]) {
        mem.can_try_move = true;
        mem.needs_organize = true;
    }
    let run = Run { host, items, mem, auto: read_energy(nbt, AUTO) != 0, stock: read_energy(nbt, STOCK) != 0 };
    (at, run)
}

/// `onUpdateServer` (without redstone and pulse control).
pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent) {
    let h: &dyn Host = &*host;
    let e = &*event.entity;
    let (at, mut run) = start(h, event.pos, &e.items, &e.nbt);
    let mut energy = read_energy(&e.nbt, ENERGY).clamp(0, asm::CAPACITY);
    charge(h, &mut run.items, &mut energy);
    let mut progress = read_energy(&e.nbt, PROGRESS).clamp(0, asm::TICKS);
    run.check_formula(&mut progress);
    run.evaluate();
    if run.mem.formula.is_some() && run.stock && run.mem.needs_organize {
        run.organize();
        run.mem.needs_organize = false;
    }
    if run.auto && run.mem.formula.is_none() {
        run.auto = false;
        progress = 0;
    }
    let mut used = false;
    if run.auto {
        run.evaluate();
        let can = run.mem.eval.is_recipe || run.move_to_grid();
        if can {
            run.evaluate();
            if progress >= asm::TICKS {
                if run.single_craft() {
                    progress = 0;
                }
            } else if energy >= asm::USAGE {
                energy -= asm::USAGE;
                progress += 1;
                used = true;
            }
        } else {
            progress = 0;
        }
    } else {
        progress = 0;
    }
    run.evaluate();
    let data = vec![energy, progress, run.flags(used)];
    let e = &mut *event.entity;
    if e.items != run.items {
        e.items = run.items.clone();
    }
    write_int(&mut e.nbt, ENERGY, energy);
    write_int(&mut e.nbt, PROGRESS, progress);
    write_int(&mut e.nbt, AUTO, run.auto as i32);
    write_int(&mut e.nbt, STOCK, run.stock as i32);
    write_token(&mut e.nbt, run.mem.token);
    if e.data != data {
        e.data = data;
    }
    put_memory(at, run.mem, &run.items);
}

/// The GUI buttons (`GuiInteraction`); each does nothing where upstream's button is inactive.
pub(super) fn button(host: &mut dyn ServerHost, event: &mut MenuButtonEvent) {
    let Some(b) = Button::of(event.id) else { return };
    let h: &dyn Host = &*host;
    let e = &*event.entity;
    let (at, mut run) = start(h, event.pos, &e.items, &e.nbt);
    let mut progress = read_energy(&e.nbt, PROGRESS).clamp(0, asm::TICKS);
    run.check_formula(&mut progress);
    run.evaluate();
    if b.active(run.flags(false)) {
        match b {
            // `encodeFormula`: the grid, one of each, onto a blank formula.
            Button::Encode => {
                if let Some(mut s) = run.items[asm::SLOT_FORMULA].clone() {
                    let grid = run.grid();
                    let cells: Option<Vec<Compound>> =
                        grid.iter().map(|c| c.as_ref().map_or(Some(Compound::new()), |c| one(c).to_nbt(h))).collect();
                    if let (Ok(Some(_)), Some(cells)) = (craft(h, &grid), cells) {
                        write_formula(&mut s, Some(cells), false);
                        run.items[asm::SLOT_FORMULA] = Some(s);
                        run.check_formula(&mut progress);
                    }
                }
            }
            Button::StockControl => {
                run.stock = !run.stock;
                if run.stock {
                    run.organize();
                }
                run.mem.needs_organize = false;
            }
            Button::FillEmpty if run.mem.formula.is_some() => {
                run.mem.can_try_move = true;
                run.move_to_grid();
            }
            Button::FillEmpty => run.move_to_inputs(true),
            Button::CraftSingle => {
                run.craft_single();
            }
            // `craftAll`, bounded: no grid holds more crafts than its stacks.
            Button::CraftAll => {
                let mut n = 0;
                while n < 64 * 9 && run.craft_single() {
                    n += 1;
                }
            }
            // `nextMode`.
            Button::AutoMode if run.auto => {
                run.auto = false;
                progress = 0;
            }
            Button::AutoMode => {
                run.move_to_inputs(false);
                run.auto = true;
            }
        }
        run.evaluate();
    }
    let e = &mut *event.entity;
    if e.items != run.items {
        e.items = run.items.clone();
    }
    write_int(&mut e.nbt, PROGRESS, progress);
    write_int(&mut e.nbt, AUTO, run.auto as i32);
    write_int(&mut e.nbt, STOCK, run.stock as i32);
    write_token(&mut e.nbt, run.mem.token);
    let mut data = e.data.clone();
    data.resize(asm::DATA_LEN, 0);
    data[asm::DATA_PROGRESS] = progress;
    data[asm::DATA_FLAGS] = run.flags(false);
    e.data = data;
    put_memory(at, run.mem, &run.items);
}

/// Hoppers fill the stock slots and take from the outputs; the bottom takes outputs only.
pub(super) fn container() -> ModContainer {
    let inputs: Vec<usize> = asm::INPUTS.collect();
    ModContainer {
        slots: asm::SLOTS,
        faces: [asm::OUTPUTS.collect(), inputs.clone(), inputs.clone(), inputs.clone(), inputs.clone(), inputs.clone()],
        inputs,
        outputs: asm::OUTPUTS.collect(),
        menu: Some(asm::MENU.to_owned()),
    }
}

/// `MachineEnergyContainer.input`: takes energy from every side.
pub(super) fn energy_buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: asm::CAPACITY,
        max_insert: asm::CAPACITY,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    }
}

/// A hopper's insert into a stock slot. `can_place_item` has no host, so it is checked against the
/// formula's stored item ids (and the stock control map): an item that fits the recipe only through a
/// tag is refused here, though the tick and players may still put it in.
pub(super) fn accepts(event: &ContainerAcceptsEvent<'_>) -> bool {
    if !asm::INPUTS.contains(&event.slot) {
        return true;
    }
    let formula = event.entity.items.get(asm::SLOT_FORMULA).and_then(|s| s.as_ref());
    let Some(formula) = formula.filter(|s| compat::item_id_hostless(s) == Some(asm::FORMULA_ITEM)) else { return true };
    let Some((cells, invalid)) = stored(formula) else { return true };
    if invalid {
        // An invalid formula counts as none (`checkFormula`).
        return true;
    }
    let Some(id) = compat::item_id_hostless(event.stack) else { return false };
    let ids: Vec<Option<String>> = cells.iter().map(cell_id).collect();
    if read_energy(&event.entity.nbt, STOCK) != 0 {
        let map = asm::stock_map(&ids, |a, b| a == b);
        if let Some(kind) = &map[event.slot - asm::INPUTS.start] {
            return kind == id;
        }
    }
    ids.iter().flatten().any(|c| c == id)
}

pub(super) fn screen() -> NativeScreen {
    NativeScreen {
        width: asm::WIDTH,
        height: asm::HEIGHT,
        slots: asm::slot_positions(),
        inventory_y: asm::INVENTORY_Y,
        inventory_x: asm::INVENTORY_X,
        own_labels: true,
        own_background: false,
        ..Default::default()
    }
}

pub(super) fn click(at: [f32; 2]) -> Option<i32> {
    asm::button_at(at).map(Button::id)
}

/// Title, energy gauge, progress arrow, recipe mark and the six buttons.
pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent) {
    let [x, y] = event.origin;
    let d = |i: usize| event.data.get(i).copied().unwrap_or(0);
    let flags = d(asm::DATA_FLAGS);
    let at = |[rx, ry, w, h]: [f32; 4]| [x + rx, y + ry, w, h];
    let title = host.screen_title().unwrap_or_else(|| "Formulaic Assemblicator".to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    gauge(host, event.batch, at(asm::ENERGY_GAUGE), d(asm::DATA_ENERGY) as f32 / asm::CAPACITY as f32, 0xFF50C878);
    let [px, py, pw, ph] = at(asm::PROGRESS_BAR);
    host.fill(event.batch, [px, py, pw, ph], 0xFF242A2F);
    let done = d(asm::DATA_PROGRESS) as f32 / asm::TICKS as f32;
    if done > 0.0 {
        host.fill(event.batch, [px + 1.0, py + 1.0, (pw - 2.0) * done.min(1.0), ph - 2.0], 0xFF3FA9F5);
    }
    let [mx, my, mw, mh] = at(asm::RECIPE_MARK);
    host.fill(event.batch, [mx, my, mw, mh], 0xFF262A2F);
    let ok = flags & asm::FLAG_RECIPE != 0;
    host.fill(event.batch, [mx + 1.0, my + 1.0, mw - 2.0, mh - 2.0], if ok { 0xFF278447 } else { 0xFFAF4141 });
    host.text(event.batch, if ok { "ok" } else { "x" }, [mx + 4.0, my + 5.0], 0xFFFFFF, true);
    for b in asm::BUTTONS {
        let [bx, by, bw, bh] = at(b.rect());
        let color = if !b.active(flags) { 0xFF6B7075 } else { 0xFF4A6FA5 };
        host.fill(event.batch, [bx, by, bw, bh], 0xFF262A2F);
        host.fill(event.batch, [bx + 1.0, by + 1.0, bw - 2.0, bh - 2.0], color);
        host.text(event.batch, b.label(flags).0, [bx + 4.0, by + (bh - 8.0) / 2.0], 0xFFFFFF, true);
    }
    host.text(event.batch, "Inventory", [x + asm::INVENTORY_X, y + asm::INVENTORY_Y - 10.0], 0x404040, false);
}

/// Players' clicks: the formula slot takes Crafting Formulas, the energy slot energy items.
pub(super) struct Menu;

#[mod_api::horizon_part]
impl MenuPart for Menu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main {
            return;
        }
        let item = compat::item_id(host, event.stack);
        if event.slot == asm::SLOT_FORMULA {
            event.may_place = event.may_place && item == asm::FORMULA_ITEM;
        } else if event.slot == asm::SLOT_ENERGY {
            event.may_place = event.may_place && item_buffer(&item).is_some();
        }
    }
}
