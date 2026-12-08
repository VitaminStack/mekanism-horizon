//! The host side of the Seismic Vibrator and the Seismic Reader (M08): the vibrator's tick,
//! energy buffer and screen, and the reader's column report in chat. Rules and values are
//! Horizon-free in `seismic.rs`.
//!
//! Not ported: the energy slot, the vibrator's piston animation (`RenderSeismicVibrator`),
//! the vibration game event (sculk sensors), the computer methods and the reader's own screen.

use std::sync::Mutex;

use mod_api::{ClientHost, Flow, Host, ModContainer, ModEnergyBuffer, ServerHost, Text};

use crate::compat::{BlockEntityTickEvent, HostExt, NativeScreen, ScreenDrawEvent, ServerExt};

use crate::seismic::{self, Vibrators};
use crate::{generators, read_energy, teleporters, write_int, ENERGY};

static VIBRATORS: Mutex<Option<Vibrators>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Vibrators) -> R) -> R {
    let mut guard = VIBRATORS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Vibrators::default))
}

pub(super) fn container() -> ModContainer {
    ModContainer {
        slots: seismic::MENU_SLOTS,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        menu: Some(seismic::BLOCK.to_owned()),
    }
}

/// Takes energy on every side (upstream: the back only) and gives none.
pub(super) fn energy_buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: seismic::CAPACITY,
        max_insert: seismic::CAPACITY,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    }
}

pub(super) fn screen() -> NativeScreen {
    NativeScreen {
        width: 176.0,
        height: 166.0,
        slots: vec![None],
        inventory_y: 84.0,
        inventory_x: 8.0,
        own_labels: true,
        own_background: false,
        ..Default::default()
    }
}

/// `GuiSeismicVibrator`: "Vibrating" or "Idle" and the energy bar.
pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent) {
    let [x, y] = event.origin;
    let d = |i: usize| event.data.get(i).copied().unwrap_or(0);
    let title = host.screen_title().unwrap_or_else(|| "Seismic Vibrator".to_owned());
    host.text(event.batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    host.fill(event.batch, [x + 16.0, y + 23.0, 112.0, 40.0], 0xFF1E2A1E);
    let (status, color) = if d(seismic::DATA_ACTIVE) != 0 { ("Vibrating", 0x3CFE9A) } else { ("Idle", 0xAAAAAA) };
    host.text(event.batch, status, [x + 20.0, y + 27.0], color, false);
    let energy = d(seismic::DATA_ENERGY);
    host.text(event.batch, &format!("{energy} / {} FE", seismic::CAPACITY), [x + 20.0, y + 39.0], 0x3CFE9A, false);
    host.text(event.batch, &format!("Uses {} FE/t", seismic::USAGE), [x + 20.0, y + 51.0], 0x3CFE9A, false);
    generators::energy_bar(host, event.batch, event.origin, energy, seismic::CAPACITY);
    host.text(event.batch, "Inventory", [x + 8.0, y + 73.0], 0x404040, false);
}

/// `TileEntitySeismicVibrator.onUpdateServer`: active while it can take its whole usage.
pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent) {
    let stored = read_energy(&event.entity.nbt, ENERGY).clamp(0, seismic::CAPACITY);
    let (energy, active) = seismic::run(stored);
    let dimension = host.dimension().to_owned();
    with(|v| v.set(&dimension, event.pos, active, teleporters::now_ms()));
    let e = &mut *event.entity;
    write_int(&mut e.nbt, ENERGY, energy);
    let data = vec![energy, i32::from(active)];
    if e.data != data {
        e.data = data;
    }
}

/// A broken vibrator stops counting at once.
pub(super) fn broken(host: &dyn Host, pos: [i32; 3]) {
    let dimension = host.dimension().to_owned();
    with(|v| v.set(&dimension, pos, false, 0));
}

/// `ItemSeismicReader.use`: the column below the player, if a vibrator works in their chunk.
pub(super) fn use_reader(host: &mut dyn ServerHost) -> Flow {
    let Some(player) = host.acting_player() else { return Flow::Continue };
    let feet = seismic::block_pos(player.position);
    let chunk = (seismic::chunk(feet[0]), seismic::chunk(feet[2]));
    let now = teleporters::now_ms();
    let dimension = host.dimension().to_owned();
    if !with(|v| v.vibrated(&dimension, chunk, now)) {
        host.tell(player.uuid, Text::literal("No vibrations detected"));
        return Flow::Cancel;
    }
    let (min_y, _) = host.world_height();
    let column: Vec<String> = (min_y..=feet[1]).rev().map(|y| host.block([feet[0], y, feet[2]]).to_string()).collect();
    for line in seismic::report(feet[1], &column) {
        host.tell(player.uuid, Text::literal(line));
    }
    Flow::Cancel
}
