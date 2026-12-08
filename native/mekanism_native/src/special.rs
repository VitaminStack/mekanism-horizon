//! The special machines of M08, one `Kind::Special(Block)` in `lib.rs`: this module finds
//! the block and hands each hook to the block's own module (`oredicts.rs`, `miners.rs`,
//! `seismics.rs`, `securities.rs`; Wave 6: `heaters.rs`, `alarms.rs`, `stabilizers.rs`, `cardboards.rs`),
//! so `lib.rs` stays one arm per hook. It also keeps the
//! two-high blocks' bounding block (Seismic Vibrator, Security Desk: `AttributeHasBounding.ABOVE_ONLY`).

use mod_api::{ClientHost, Flow, Host, ModContainer, ModEnergyBuffer, ServerHost};

use crate::compat::{
    BlockEntityTickEvent, ContainerAcceptsEvent, HostExt, MenuButtonEvent, NativeScreen, ScreenDrawEvent, ServerExt,
};

use crate::{alarms, assemblicator, assemblicators, cardboards, chargepad, chargepads, generator, generators, heater, heaters, laser, lasers, miner, miners, oredicts, qios, securities, security, seismic, seismics, sorter, sorters, stabilizer, stabilizers};

use crate::{module, modules, assemblicator, assemblicators, chargepad, chargepads, generator, generators, laser, lasers, miner, miners, oredicts, qios, securities, security, seismic, seismics, sorter, sorters};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Block {
    Oredictionificator,
    DigitalMiner,
    /// A QIO block (`qios.rs`).
    Qio(qios::Part),
    SeismicVibrator,
    SecurityDesk,
    /// The Formulaic Assemblicator (`assemblicators.rs`).
    Assemblicator,
    /// A Laser, Laser Amplifier or Laser Tractor Beam (`lasers.rs`).
    Laser(laser::Kind),
    /// The Chargepad (`chargepads.rs`): no menu, no container.
    Chargepad,
    /// The Logistical Sorter (`sorters.rs`).
    Sorter,
    /// The Resistive or the Fuelwood Heater (`heaters.rs`, Wave 6), by block id.
    Heater(&'static str),
    /// The Industrial Alarm (`alarms.rs`): no menu, no container.
    Alarm,
    /// The Dimensional Stabilizer (`stabilizers.rs`).
    Stabilizer,
    /// The Cardboard Box (`cardboards.rs`): no menu, no container.
    CardboardBox,

    /// The Modification Station (`modules.rs`, W6).
    ModificationStation,
}

pub const OREDICTIONIFICATOR: &str = "mekanism:oredictionificator";

pub fn find(block: &str) -> Option<Block> {
    match block {
        OREDICTIONIFICATOR => Some(Block::Oredictionificator),
        miner::BLOCK => Some(Block::DigitalMiner),
        seismic::BLOCK => Some(Block::SeismicVibrator),
        security::DESK => Some(Block::SecurityDesk),
        assemblicator::BLOCK => Some(Block::Assemblicator),
        chargepad::BLOCK => Some(Block::Chargepad),
        sorter::BLOCK => Some(Block::Sorter),
        heater::RESISTIVE => Some(Block::Heater(heater::RESISTIVE)),
        heater::FUELWOOD => Some(Block::Heater(heater::FUELWOOD)),
        alarms::BLOCK => Some(Block::Alarm),
        stabilizer::BLOCK => Some(Block::Stabilizer),
        cardboards::BLOCK => Some(Block::CardboardBox),

        module::STATION => Some(Block::ModificationStation),
        _ => qios::find(block).map(Block::Qio).or_else(|| laser::find(block).map(Block::Laser)),
    }
}

pub fn container(b: Block) -> Option<ModContainer> {
    Some(match b {
        Block::Oredictionificator => oredicts::container(),
        Block::DigitalMiner => miners::container(),
        Block::Qio(p) => qios::container(p),
        Block::SeismicVibrator => seismics::container(),
        Block::SecurityDesk => securities::container(),
        Block::Assemblicator => assemblicators::container(),
        Block::Laser(k) => lasers::container(k),
        Block::Chargepad | Block::Alarm | Block::CardboardBox => return None,
        Block::Sorter => sorters::container(),
        Block::Heater(h) => heaters::container(h),
        Block::Stabilizer => stabilizers::container(),

        Block::ModificationStation => modules::container(),
    })
}

/// The miner, the vibrator and the Assemblicator hold energy (the Oredictionificator, QIO and the desk use none).
pub fn energy_buffer(b: Block) -> Option<ModEnergyBuffer> {
    match b {
        Block::Oredictionificator | Block::SecurityDesk | Block::Sorter => None,
        Block::DigitalMiner => Some(miners::energy_buffer()),
        Block::Qio(_) => None,
        Block::SeismicVibrator => Some(seismics::energy_buffer()),
        Block::Assemblicator => Some(assemblicators::energy_buffer()),
        Block::Laser(k) => Some(lasers::energy_buffer(k)),
        Block::Chargepad => Some(chargepads::energy_buffer()),
        Block::Heater(h) => (h == heater::RESISTIVE).then(heaters::energy_buffer),
        Block::Stabilizer => Some(stabilizers::energy_buffer()),
        Block::Alarm | Block::CardboardBox => None,

        Block::ModificationStation => Some(modules::energy_buffer()),
    }
}

pub fn screen(b: Block) -> NativeScreen {
    match b {
        Block::Oredictionificator => oredicts::screen(),
        Block::DigitalMiner => miners::screen(),
        Block::Qio(p) => qios::screen(p),
        Block::SeismicVibrator => seismics::screen(),
        Block::SecurityDesk => securities::screen(),
        Block::Assemblicator => assemblicators::screen(),
        Block::Laser(k) => lasers::screen(k),
        // Never opened: the Chargepad, the alarm and the box have no menu.
        Block::Chargepad | Block::Alarm | Block::CardboardBox => NativeScreen::default(),
        Block::Sorter => sorters::screen(),
        Block::Heater(h) => heaters::screen(h),
        Block::Stabilizer => stabilizers::screen(),

        Block::ModificationStation => modules::screen(),
    }
}

pub fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent, b: Block) {
    match b {
        Block::Oredictionificator => oredicts::draw(host, event),
        Block::DigitalMiner => miners::draw(host, event),
        Block::Qio(p) => qios::draw(host, event, p),
        Block::SeismicVibrator => seismics::draw(host, event),
        Block::SecurityDesk => securities::draw(host, event),
        Block::Assemblicator => assemblicators::draw(host, event),
        Block::Laser(k) => lasers::draw(host, event, k),
        Block::Chargepad | Block::Alarm | Block::CardboardBox => {}
        Block::Sorter => sorters::draw(host, event),
        Block::Heater(h) => heaters::draw(host, event, h),
        Block::Stabilizer => stabilizers::draw(host, event),

        Block::ModificationStation => modules::draw(host, event),
    }
}

pub fn click(b: Block, at: [f32; 2], right: bool) -> Option<i32> {
    match b {
        Block::Oredictionificator => oredicts::click(at, right),
        Block::DigitalMiner => miners::click(at),
        Block::Qio(p) => qios::click(p, at),
        Block::SeismicVibrator => None,
        Block::SecurityDesk => securities::click(at),
        Block::Assemblicator => assemblicators::click(at),
        Block::Laser(k) => lasers::click(k, at),
        Block::Chargepad | Block::Alarm | Block::CardboardBox => None,
        Block::Sorter => sorters::click(at, right),
        Block::Heater(h) => heaters::click(h, at),
        Block::Stabilizer => stabilizers::click(at, right),

        Block::ModificationStation => modules::click(at),
    }
}

pub fn button(host: &mut dyn ServerHost, event: &mut MenuButtonEvent, b: Block) {
    match b {
        Block::Oredictionificator => oredicts::button(event),
        Block::DigitalMiner => miners::button(host, event),
        Block::Qio(p) => qios::button(host, event, p),
        Block::SeismicVibrator => {}
        Block::SecurityDesk => securities::button(host, event),
        Block::Assemblicator => assemblicators::button(host, event),
        Block::Laser(k) => lasers::button(event, k),
        Block::Chargepad | Block::Alarm | Block::CardboardBox => {}
        Block::Sorter => sorters::button(host, event),
        Block::Heater(h) => heaters::button(event, h),
        Block::Stabilizer => stabilizers::button(host, event),

        Block::ModificationStation => modules::button(host, event),
    }
}

pub fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent, b: Block) {
    match b {
        Block::Oredictionificator => oredicts::tick(host, event),
        Block::DigitalMiner => miners::tick(host, event),
        Block::Qio(p) => qios::tick(host, event, p),
        Block::SeismicVibrator => seismics::tick(host, event),
        Block::SecurityDesk => securities::tick(host, event),
        Block::Assemblicator => assemblicators::tick(host, event),
        Block::Laser(k) => lasers::tick(host, event, k),
        Block::Chargepad => chargepads::tick(host, event),
        Block::Sorter => sorters::tick(host, event),
        Block::Heater(h) => heaters::tick(host, event, h),
        Block::Alarm => alarms::tick(host, event),
        Block::Stabilizer => stabilizers::tick(host, event),
        Block::CardboardBox => {}

        Block::ModificationStation => modules::tick(host, event),
    }
}

pub fn accepts(event: &ContainerAcceptsEvent<'_>, b: Block) -> Flow {
    match b {
        Block::Oredictionificator => oredicts::accepts(event),
        Block::DigitalMiner | Block::SeismicVibrator | Block::SecurityDesk | Block::Chargepad | Block::Laser(_) => Flow::Continue,
        Block::Alarm | Block::CardboardBox => Flow::Continue,
        Block::Heater(h) => if heaters::accepts(event, h) { Flow::Continue } else { Flow::Cancel },
        Block::Stabilizer => if stabilizers::accepts(event) { Flow::Continue } else { Flow::Cancel },
        // The hidden slot takes nothing (a shift-click would hide a stack in it).
        Block::Sorter => Flow::Cancel,
        Block::Qio(p) => qios::accepts(event, p),
        Block::Assemblicator => if assemblicators::accepts(event) { Flow::Continue } else { Flow::Cancel },
        Block::ModificationStation => modules::accepts(event),
    }
}

/// A placed multiblock main block gets its bounding blocks.
pub fn place_block(host: &mut dyn ServerHost, item: &str, pos: [i32; 3]) -> bool {
    if is_tall(item) {
        place_tall(host, pos);
        return true;
    }
    if item == sorter::BLOCK {
        sorters::place(host, pos);
        return true;
    }
    if item == module::STATION {
        modules::place(host, pos);
        return true;
    }
    if item != miner::BLOCK {
        return false;
    }
    miners::place(host, pos);
    true
}

/// Breaking a multiblock's main or bounding block; whether it was one of M08's.
pub fn destroy_block(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    qios::destroy(host, pos);
    lasers::forget(host.dimension(), pos);
    miners::destroy(host, pos) || destroy_tall(host, pos) || modules::destroy(host, pos)
}

/// A bounding block of a miner, vibrator, desk or Modification Station has no screen of its own (the generators'
/// bounding blocks do): Horizon has no call to open another block's menu.
pub fn is_miner_bounding(host: &dyn Host, pos: [i32; 3]) -> bool {
    bounding_main(host, pos).is_some()
}

/// The main block of an M08/W6 bounding block at `pos` (miner, vibrator, desk, Modification Station).
pub fn bounding_main(host: &dyn Host, pos: [i32; 3]) -> Option<[i32; 3]> {
    miners::main_of(host, pos).or_else(|| tall_main(host, pos)).or_else(|| modules::main_of(host, pos))
}

/// Only its owner (or an operator) opens a Security Desk.
pub fn may_open(host: &mut dyn ServerHost, pos: [i32; 3], b: Block) -> bool {
    b != Block::SecurityDesk || securities::may_open_desk(host, pos)
}

// --- two-high blocks: one bounding block on top (`AttributeHasBounding.ABOVE_ONLY`) ---

fn is_tall(block: &str) -> bool {
    block == seismic::BLOCK || block == security::DESK
}

fn above(pos: [i32; 3]) -> [i32; 3] {
    [pos[0], pos[1] + 1, pos[2]]
}

fn tall_main(host: &dyn Host, pos: [i32; 3]) -> Option<[i32; 3]> {
    let below = [pos[0], pos[1] - 1, pos[2]];
    (host.block(pos) == generator::BOUNDING && host.mod_block_entity(below).is_some_and(|e| is_tall(&e.id)))
        .then_some(below)
}

/// No room above: the block drops as an item, as the miner does.
fn place_tall(host: &mut dyn ServerHost, pos: [i32; 3]) {
    if !generators::is_air(host, above(pos)) {
        host.destroy_block(pos, None, false);
        return;
    }
    generators::set_parts(host, &[above(pos)], generator::BOUNDING, None);
}

/// Breaking the main block takes the top; breaking the top breaks the main block (which
/// drops, except for a player in creative mode).
fn destroy_tall(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    if let Some(main) = tall_main(host, pos) {
        seismics::broken(host, main);
        let creative = host.acting_player().is_some_and(|p| p.game_mode == 1);
        let _ = host.destroy_block(main, None, creative);
        return true;
    }
    if host.mod_block_entity(pos).is_some_and(|e| is_tall(&e.id)) {
        seismics::broken(host, pos);
        generators::set_parts(host, &[above(pos)], "minecraft:air", Some(generator::BOUNDING));
        return true;
    }
    false
}
