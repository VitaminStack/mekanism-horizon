//! The host side of the Chargepad (M08, Wave 5): its energy buffer and its tick, which charges
//! the items of the players standing on it (`TileEntityChargepad.onUpdateServer`). Values and the
//! box test are Horizon-free in `chargepad.rs`.
//!
//! Charging goes through Horizon's item energy capability (`ITEM_ENERGY` at an
//! `ItemPlace::PlayerSlot`), so it reaches Mekanism's items (`compat::CustomDataEnergy`) and any
//! other mod's item that answers that capability. One item per player per tick (the first that
//! takes energy, main inventory, then armour, then the off hand), at most `PER_ENTITY` each.
//!
//! Robits on the pad are charged too (`robits::charge_on_pad`, Wave 6), after the players.
//!
//! Not ported: Curios slots, the redstone particles and the
//! `ACTIVE_LIGHT` light level (the block has no `active` state).

use mod_api::{HostTransaction, ItemPlace, ModEnergyBuffer, ServerHost};

use crate::chargepad::{self, CAPACITY, PER_ENTITY};
use crate::compat::{BlockEntityTickEvent, ServerExt};
use crate::{read_energy, write_int, ENERGY, SOUND_BLOCKS};

/// Whether it charged on its last tick (`getActive`), for the click sounds.
pub(super) const ACTIVE: &str = "mekanism_active";

/// `MachineEnergyContainer.input`: takes energy (upstream: back and bottom only; Horizon's faces
/// are per block type, so every side) and gives none.
pub(super) fn energy_buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: CAPACITY,
        max_insert: CAPACITY,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    }
}

/// Up to `budget` into the first item of the player's inventory that takes energy; what went in.
fn charge_player(host: &mut dyn ServerHost, player: u128, budget: u32) -> u32 {
    for slot in chargepad::player_slots() {
        let place = ItemPlace::PlayerSlot { player, slot };
        let Some(cap) = place.capability(host, &mod_api::ITEM_ENERGY) else { continue };
        let went = host.transaction(|h, tx| Ok::<u32, ()>(cap.insert(h, tx, budget))).unwrap_or(0);
        if went > 0 {
            return went;
        }
    }
    0
}

pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent) {
    let pos = event.pos;
    let mut stored = read_energy(&event.entity.nbt, ENERGY).clamp(0, CAPACITY);
    let mut active = false;
    if stored > 0 {
        let dimension = host.dimension().to_owned();
        for p in host.server_players() {
            if stored <= 0 {
                break;
            }
            if p.dimension != dimension || p.game_mode == 3 || p.health <= 0.0 || !chargepad::on_pad(pos, p.position) {
                continue;
            }
            let given = charge_player(host, p.uuid, PER_ENTITY.min(stored) as u32) as i32;
            if given > 0 {
                stored -= given.min(stored);
                active = true;
            }
        }
    }
    // `CHARGE_PREDICATE`: Robits too (`robits.rs`).
    if stored > 0 && super::robits::charge_on_pad(host, pos, &mut stored) {
        active = true;
    }
    write_int(&mut event.entity.nbt, ENERGY, stored);
    let was = read_energy(&event.entity.nbt, ACTIVE) != 0;
    if was != active {
        write_int(&mut event.entity.nbt, ACTIVE, active as i32);
        // `setActive`: the stone pressure plate's click, on 0.8 and off 0.7, volume 0.3.
        let (sound, pitch) = if active {
            ("minecraft:block.stone_pressure_plate.click_on", 0.8)
        } else {
            ("minecraft:block.stone_pressure_plate.click_off", 0.7)
        };
        let at = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.1, pos[2] as f64 + 0.5];
        host.play_sound(sound, at, SOUND_BLOCKS, 0.3, pitch);
    }
}
