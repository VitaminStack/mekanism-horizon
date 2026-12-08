//! Radiation (M10), the host side: the world's sources and the players' doses, the Dosimeter and
//! Geiger Counter, the Hazmat Suit's shielding, the Radioactive Waste Barrel and the debug
//! radioactive source. The rules and numbers are in `radiation.rs`; see docs/sessions/m10-radiation.md.
//!
//! State: one process-wide `radiation::World`, loaded from and saved to
//! `<world>/mekanism_horizon/radiation.txt` (`host.world_dir()`), keyed by the world's folder like
//! the frequencies (`teleporters.rs`), and written when the world saves (`world_saved`).
//!
//! Hooks:
//! - `server_tick` (start of a running tick): with a chance of 1 in 20 the sources decay once
//!   (`RadiationManager.onTickPre`), about once a second.
//! - `player_tick`: with a chance of 1 in 20 the player takes the level at their block, less what
//!   the worn Hazmat pieces block, and the dose decays (`PlayerExposure.updateEntityRadiation`);
//!   every tick the dose may hurt and tire them (`RadiationEntity.update`).
//! - `player_died`: the dose goes back to the baseline (Mekanism does not copy it on death).
//! - `destroy_block`: a broken block's radioactive chemicals become a source
//!   (`TileEntityMekanism.preRemoveSideEffects` / `dumpRadiation`).
//! - `use_item`: the Dosimeter and the Geiger Counter.
//!
//! Only players are irradiated: Horizon keeps no data per mob, so mobs' doses are not ported.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use mod_api::{Compound, Direction, EquipmentSlot, Flow, Host, ItemStack, ModFluidTanks, PlayerRef, ServerHost, Tag, Text};

use crate::compat::{self, BlockEntityTickEvent, HostExt, ServerExt};

use crate::radiation::{self as rad, World};
use crate::{chemicals, cube, key, offset, read_energy, tank, tanks, write_int};

const FOLDER: &str = "mekanism_horizon";
const FILE: &str = "radiation.txt";
/// Barrel block-entity NBT besides Horizon's `fluids`: ticks toward the next decay, and whether it
/// pushes its contents into the block below (`active`, toggled by sneak-using a Configurator).
const BARREL_PROCESS: &str = "mekanism_progress";
const BARREL_ACTIVE: &str = "mekanism_active";
/// Mekanism's Configurator, which toggles a barrel's output.
const CONFIGURATOR: &str = "mekanism:configurator";
/// The click sound of toggling a barrel (`SoundEvents.UI_BUTTON_CLICK`).
const CLICK: &str = "minecraft:ui.button.click";
const SOUND_BLOCKS: usize = 4;

/// The blocks of this module, one `Kind::Radiation` in `lib.rs`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Block {
    WasteBarrel,
    DebugSource,
}

pub fn find(block: &str) -> Option<Block> {
    match block {
        rad::WASTE_BARREL => Some(Block::WasteBarrel),
        rad::DEBUG_SOURCE => Some(Block::DebugSource),
        _ => None,
    }
}

struct State {
    dir: Option<PathBuf>,
    world: World,
    rng: u64,
}

impl State {
    fn open(dir: Option<PathBuf>) -> State {
        let text = dir.as_ref().and_then(|d| std::fs::read_to_string(d.join(FOLDER).join(FILE)).ok());
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        State { dir, world: text.map_or_else(World::default, |t| World::load(&t)), rng: seed | 1 }
    }

    /// Write the radiation if it changed (temp file, then rename, as the frequencies).
    fn flush(&mut self) {
        if !self.world.dirty {
            return;
        }
        let Some(dir) = &self.dir else { return };
        let folder = dir.join(FOLDER);
        let tmp = folder.join("radiation.tmp");
        let written = std::fs::create_dir_all(&folder)
            .and_then(|()| std::fs::write(&tmp, self.world.save()))
            .and_then(|()| std::fs::rename(&tmp, folder.join(FILE)));
        if written.is_ok() {
            self.world.dirty = false;
        }
    }

    /// xorshift64: a uniform draw in [0, 1).
    fn roll(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 11) as f64 / (1u64 << 53) as f64
    }

    /// True once in `n` draws.
    fn one_in(&mut self, n: u32) -> bool {
        self.roll() < 1.0 / n as f64
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Runs `f` on the radiation of the world the host serves. `f` must not call the host.
fn with<R>(host: &dyn ServerHost, f: impl FnOnce(&mut State) -> R) -> R {
    let dir = host.world_dir();
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.as_ref().is_none_or(|s| s.dir != dir) {
        if let Some(old) = guard.as_mut() {
            old.flush();
        }
        *guard = Some(State::open(dir));
    }
    f(guard.as_mut().expect("opened above"))
}

/// The world saved its chunks: write the radiation of that world now.
pub fn save(host: &mut dyn ServerHost) {
    let dir = host.world_dir();
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(state) = guard.as_mut().filter(|s| s.dir == dir) {
        state.flush();
    }
}

/// The start of a running server tick: the radiation of blocks removed since the last tick becomes
/// sources (`removed`), and sources decay about once a second.
pub fn server_tick(host: &mut dyn ServerHost) {
    REMOVING.lock().unwrap_or_else(|e| e.into_inner()).clear();
    let dumps = std::mem::take(&mut *DUMPS.lock().unwrap_or_else(|e| e.into_inner()));
    if host.world_dir().is_none() {
        return;
    }
    with(host, |s| {
        for (dimension, pos, total) in dumps {
            s.world.radiate(&dimension, pos, total);
        }
        if !s.world.sources.is_empty() && s.one_in(rad::TICKS_PER_SECOND as u32) {
            s.world.decay_sources();
        }
    });
}

fn block_of(position: [f64; 3]) -> [i32; 3] {
    position.map(|v| v.floor() as i32)
}

/// What the acting player wears that blocks radiation (`RadiationUtil.getRadiationResistance`).
fn worn_shielding(host: &dyn Host, uuid: u128) -> f64 {
    [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet]
        .into_iter()
        .filter_map(|slot| host.player_equipment(uuid, slot))
        .map(|stack| rad::shielding(&compat::item_id(host, &stack)) + crate::modules::radiation_shielding(&stack))
        .sum()
}

/// The ticking player as the old acting-player snapshot (`compat`'s private `snapshot_player`,
/// reduced to the fields used here).
fn snapshot(host: &dyn Host, p: PlayerRef) -> compat::ServerPlayer {
    let e = p.entity();
    compat::ServerPlayer {
        uuid: p.uuid(),
        dimension: p.dimension(host).map(|d| d.to_string()).unwrap_or_default(),
        position: e.position(host).unwrap_or([0.0; 3]),
        game_mode: p.game_mode(host).map_or(0, |m| m as i32),
        health: host.living(e).and_then(|l| l.health(host)).unwrap_or(0.0),
        entity_id: e.id(),
        ..Default::default()
    }
}

/// Once a tick for every player (`player_tick_post`, server side, for `player`): exposure, decay
/// and the dose's effects.
pub fn player_tick(host: &mut dyn ServerHost, player: PlayerRef) {
    let p = snapshot(&*host, player);
    // `MekanismUtils.isPlayingMode`: survival and adventure.
    let playing = matches!(p.game_mode, 0 | 2) && p.health > 0.0;
    let at = block_of(p.position);
    let shielding = worn_shielding(host, p.uuid);
    let effect = with(host, |s| {
        if s.one_in(rad::TICKS_PER_SECOND as u32) {
            let (level, _) = s.world.level_at(&p.dimension, at);
            if playing {
                s.world.expose(p.uuid, level, shielding);
            } else {
                let dose = s.world.dose(p.uuid);
                s.world.set_dose(p.uuid, dose * rad::TARGET_DECAY);
            }
        }
        if !playing {
            return None;
        }
        let dose = s.world.dose(p.uuid);
        let chance = s.roll();
        let hurt = s.roll() < 0.5;
        rad::effect(dose, chance, hurt)
    });
    let Some((strength, hurt)) = effect else { return };
    if hurt && !host.hurt_entity(&p.dimension, p.entity_id as u32, strength, rad::DAMAGE_TYPE, None) {
        // Should the damage type be missing, hurt as magic: armour does not block either.
        host.hurt_entity(&p.dimension, p.entity_id as u32, strength, "minecraft:magic", None);
    }
    // `FoodData.addExhaustion`: at most 40.
    if let Some((food, saturation, exhaustion)) = host.player_food(p.uuid) {
        host.set_player_status(p.uuid, None, Some((food, saturation, (exhaustion + strength).min(40.0))), None);
    }
}

/// Death resets the dose to the baseline.
pub fn player_died(host: &mut dyn ServerHost, uuid: u128) {
    with(host, |s| s.world.set_dose(uuid, rad::BASELINE));
}

/// The old `Text::colored`: a literal in the 0xRRGGBB colour.
fn colored(s: impl Into<String>, color: u32) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(format!("#{:06X}", color & 0xFF_FFFF));
    Text::literal(s).with_style(style)
}

fn exposure_line(label: &str, value: String, color: u32) -> Text {
    colored(format!("{label}: "), 0xAAAAAA).append(colored(value, color))
}

/// Dosimeter (`ItemDosimeter.use`): the user's dose; Geiger Counter (`ItemGeigerCounter.use`): the
/// level where they stand. Sneaking passes, as upstream.
pub fn use_item(host: &mut dyn ServerHost, stack: &ItemStack) -> Flow {
    let item_id = compat::item_id(&*host, stack);
    let item = item_id.as_str();
    if item != rad::DOSIMETER && item != rad::GEIGER_COUNTER {
        return Flow::Continue;
    }
    if host.sneaking() {
        return Flow::Continue;
    }
    let Some(p) = host.acting_player() else { return Flow::Cancel };
    let at = block_of(p.position);
    let lines = with(host, |s| {
        let mut lines = Vec::new();
        if item == rad::DOSIMETER {
            let dose = s.world.dose(p.uuid);
            let color = rad::severity_color(dose);
            lines.push(exposure_line("Radiation Exposure", rad::display(dose, "Sv"), color));
            if dose > rad::MIN_MAGNITUDE {
                let t = rad::hours_minutes(rad::decay_ticks(dose, rad::TARGET_DECAY));
                lines.push(exposure_line("Time to Decay", t, color));
            }
        } else {
            let (level, max) = s.world.level_at(&p.dimension, at);
            let color = rad::severity_color(level);
            lines.push(exposure_line("Radiation Exposure", rad::display(level, "Sv/h"), color));
            if level > rad::BASELINE {
                let t = rad::hours_minutes(rad::decay_ticks(max, rad::SOURCE_DECAY));
                lines.push(exposure_line("Time to Decay", t, color));
            }
        }
        lines
    });
    for line in lines {
        host.tell(p.uuid, line);
    }
    Flow::Cancel
}

/// The MekaSuit's Dosimeter Unit (the player's dose) and Geiger Unit (the level where they stand)
/// as one action bar line, in the same units and colours as the hand-held readers.
pub fn suit_readout(host: &mut dyn ServerHost, p: &compat::ServerPlayer, dose: bool, geiger: bool) -> Option<Text> {
    let at = block_of(p.position);
    let (d, level) = with(host, |s| (s.world.dose(p.uuid), s.world.level_at(&p.dimension, at).0));
    let mut line: Option<Text> = None;
    let mut add = |part: Text| {
        line = Some(match line.take() {
            Some(l) => l.append(colored("  ", 0xAAAAAA)).append(part),
            None => part,
        });
    };
    if dose {
        add(exposure_line("Dose", rad::display(d, "Sv"), rad::severity_color(d)));
    }
    if geiger {
        add(exposure_line("Radiation", rad::display(level, "Sv/h"), rad::severity_color(level)));
    }
    line
}

/// Every chemical tank of a block entity's `fluids` list (Horizon's layout, see `tanks::read_fluid`).
fn all_fluids(nbt: &Compound) -> Vec<(String, i32)> {
    let Some(Tag::List(list)) = nbt.get(&key(nbt, "fluids")) else { return Vec::new() };
    list.iter()
        .filter_map(|t| match t {
            Tag::Compound(tank) => {
                let fluid = match tank.get(&key(tank, "Fluid")) {
                    Some(Tag::String(s)) => s.to_string_lossy(),
                    _ => return None,
                };
                Some((fluid, read_energy(tank, "Amount")))
            }
            _ => None,
        })
        .collect()
}

/// The radiation a block entity of this mod lets out when it is removed (`dumpRadiation`): its
/// radioactive chemicals. Creative tanks keep theirs (`shouldDumpRadiation`); shared frequency
/// and multiblock contents are not the removed block's. A player's break uses it to drop the
/// block without them.
pub fn dumped_by(id: &str, nbt: &Compound, shared: bool) -> f64 {
    if shared || tank::tier_of(id).is_some_and(|t| t.creative) {
        return 0.0;
    }
    all_fluids(nbt).iter().filter_map(|(f, a)| rad::dumped(Some(f), *a)).sum()
}

/// Where a block of this mod was just replaced by another block, with its dimension: Horizon
/// tells `block_changed` first, then `pre_remove_side_effects` (which names no dimension) for the
/// same write. Emptied at the start of each server tick.
static REMOVING: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());
/// Radiation let out by removed blocks: `(dimension, pos, total)`. The removal hook may not change
/// the world and has no `ServerHost`, so the sources are added at the next server tick.
static DUMPS: Mutex<Vec<(String, [i32; 3], f64)>> = Mutex::new(Vec::new());

/// `block_changed`: the block of this mod at `pos` in `dimension` is being replaced.
pub fn removing(dimension: &str, pos: [i32; 3]) {
    REMOVING.lock().unwrap_or_else(|e| e.into_inner()).push((dimension.to_owned(), pos));
}

/// `pre_remove_side_effects` (`TileEntityMekanism.preRemoveSideEffects`): any removal on the
/// server, a player's break, an explosion or a command alike, lets the radioactive contents out
/// as a source at `pos`, from the next server tick on.
///
/// The dimension comes from `removing`: in Horizon `8a268c6` every `Level.setBlock` (a player's break,
/// an explosion via `level_set`, fire, `/setblock`, our own writes) runs `Sim::set_block` ->
/// `chunk_set_block_state`, which tells `block_changed` (`horizon-world/src/level/update.rs:421`,
/// `LevelAccess::observe_block_changed` -> `horizon-client/.../blocks/level_access.rs:53`) before it
/// removes the block entity (`update.rs:447` -> `remove_entity` -> this hook, `spill.rs:914`). The only
/// removal without `block_changed` is a piston dropping a block entity it carried
/// (`pistons.rs:190` `land_carried`); a piston carries a block entity only where a part allows it
/// (`piston_carries_block_entity`), which this mod never does. The hook names no dimension and its
/// `LevelRandomHost` reaches none, so without a record nothing is let out.
pub fn removed(pos: [i32; 3], id: &str, nbt: &Compound, shared: bool) {
    let total = dumped_by(id, nbt, shared);
    let mut removing = REMOVING.lock().unwrap_or_else(|e| e.into_inner());
    let Some(at) = removing.iter().rposition(|(_, p)| *p == pos) else { return };
    let (dimension, _) = removing.remove(at);
    drop(removing);
    if total > 0.0 {
        DUMPS.lock().unwrap_or_else(|e| e.into_inner()).push((dimension, pos, total));
    }
}

/// The barrel's one tank, on its top and bottom only (`RelativeSide.TOP`, `BOTTOM`).
/// Radiation released at `pos` (`IRadiationManager.radiate(GlobalPos, magnitude)`): a fission reactor's
/// meltdown or its overflowing waste (`fissions.rs`).
pub fn radiate(host: &mut dyn ServerHost, pos: [i32; 3], magnitude: f64) {
    let dimension = host.dimension().to_owned();
    with(host, |s| s.world.radiate(&dimension, pos, magnitude));
}

/// `RadiationManager.radiate(LivingEntity, magnitude)` for every player in survival or adventure
/// inside the box `min..max` of this dimension: the dose grows by `magnitude`, less what the worn
/// Hazmat pieces block (a fission reactor's hot zone, `fissions.rs`).
pub fn irradiate_players_in(host: &mut dyn ServerHost, min: [f64; 3], max: [f64; 3], magnitude: f64) {
    let dimension = host.dimension().to_owned();
    for p in host.server_players() {
        let inside = (0..3).all(|a| p.position[a] >= min[a] && p.position[a] <= max[a]);
        if p.dimension != dimension || !inside || !(p.game_mode == 0 || p.game_mode == 2) {
            continue;
        }
        let taken = magnitude * (1.0 - worn_shielding(&*host, p.uuid).min(1.0));
        with(host, |s| {
            let dose = s.world.dose(p.uuid);
            s.world.set_dose(p.uuid, dose + taken);
        });
    }
}

pub fn fluids(b: Block) -> Option<ModFluidTanks> {
    (b == Block::WasteBarrel).then(|| {
        compat::fluid_tanks(
            vec![rad::BARREL_CAPACITY],
            std::array::from_fn(|d| if d == cube::UP || d == cube::DOWN { vec![0] } else { Vec::new() }),
            vec![0],
            vec![0],
        )
    })
}

/// The barrel takes only radioactive chemicals (`StackedWasteBarrel`'s attribute validator).
pub fn accepts(b: Block, fluid: &str) -> bool {
    b == Block::WasteBarrel && rad::radioactivity(fluid).is_some()
}

fn read_int(nbt: &Compound, name: &'static str) -> i32 {
    read_energy(nbt, name)
}

pub fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, b: Block) {
    match b {
        Block::DebugSource => {
            let id = chemicals::chemical(rad::DEBUG_CHEMICAL);
            for dir in 0..6 {
                host.fluid_insert(offset(event.pos, dir), Direction::ALL[cube::opposite(dir)], &id, 1_000);
            }
        }
        Block::WasteBarrel => barrel_tick(host, event),
    }
}

/// `TileEntityRadioactiveWasteBarrel.onUpdateServer`: decay, then, when active, push everything
/// the block below takes into it through its top.
fn barrel_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent) {
    let (fluid, amount) = tanks::read_fluid(&event.entity.nbt);
    let process = read_int(&event.entity.nbt, BARREL_PROCESS);
    let (mut amount, process) = rad::barrel_tick(fluid.as_deref(), amount, process);
    let active = read_int(&event.entity.nbt, BARREL_ACTIVE) != 0;
    if let Some(id) = fluid.as_deref().filter(|_| active && amount > 0) {
        let left = host.fluid_insert(offset(event.pos, cube::DOWN), Direction::ALL[cube::UP], id, amount);
        amount = left.clamp(0, amount);
    }
    let e = &mut **event.entity; // one DerefMut to the fields
    tanks::write_fluid(&mut e.nbt, fluid.as_deref(), amount);
    if read_int(&e.nbt, BARREL_PROCESS) != process {
        write_int(&mut e.nbt, BARREL_PROCESS, process);
    }
}

/// Sneak + right click on a barrel: with a Configurator its output turns on or off
/// (`onSneakRightClick`), with an empty hand it tells what it holds (`BlockRadioactiveWasteBarrel`).
/// Anything else held is the item's (placing a block against the barrel). Returns whether the
/// click was the barrel's.
pub fn right_click(host: &mut dyn ServerHost, pos: [i32; 3], b: Block) -> bool {
    if b != Block::WasteBarrel || !host.sneaking() {
        return false;
    }
    let held = host.held().map(|(item, _, _)| item);
    let holds_configurator = held.as_deref() == Some(CONFIGURATOR);
    if held.is_some() && !holds_configurator {
        return false;
    }
    let Some(p) = host.acting_player() else { return true };
    let Some(entity) = host.mod_block_entity(pos) else { return true };
    if holds_configurator {
        let on = read_int(&entity.nbt, BARREL_ACTIVE) == 0;
        host.change_mod_block_entity(pos, &mut |m| write_int(&mut m.nbt, BARREL_ACTIVE, on as i32));
        let at = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
        host.play_sound(CLICK, at, SOUND_BLOCKS, 0.3, 1.0);
        host.action_bar(p.uuid, Text::literal(if on { "Output: on" } else { "Output: off" }));
        return true;
    }
    let (fluid, amount) = tanks::read_fluid(&entity.nbt);
    let line = match fluid.as_deref() {
        Some(f) if amount > 0 => colored(
            format!(
                "{}: {amount} mB ({:.2}%)",
                chemicals::name(f),
                amount as f64 * 100.0 / rad::BARREL_CAPACITY as f64
            ),
            0xFFA160,
        ),
        _ => colored("No chemical", 0xAAAAAA),
    };
    host.tell(p.uuid, line);
    true
}
