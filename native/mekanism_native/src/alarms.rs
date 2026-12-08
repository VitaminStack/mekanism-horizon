//! The Industrial Alarm (Mekanism core, Wave 6): `TileEntityIndustrialAlarm` is active while a
//! redstone signal powers it (`onPowerChange`: `setActive(isPowered())`), and an active alarm loops
//! `MekanismSounds.INDUSTRIAL_ALARM` (`BlockTypeTile.withSound`). It faces the clicked face
//! (`AttributeStateFacing(BlockStateProperties.FACING, FacePlacementType.SELECTED_FACE)`, in
//! `lib.rs` `state_for_placement`). No menu, no energy, no security (`MekanismBlockTypes.INDUSTRIAL_ALARM`).
//!
//! Here the server replays the clip while active, for the players near it, as the machines'
//! loops do (`MekanismNative::hum`). The sound event's own `attenuation_distance` (128, from
//! upstream's `sounds.json`) sets how far it carries.
//!
//! Not ported: the 3-tick deactivation delay (`delaySupplier`: it turns off at once here), the
//! rotating light (`RenderIndustrialAlarm`) and the computer methods.

use mod_api::{Direction, ServerHost};

use crate::compat::{BlockEntityTickEvent, HostExt, ServerExt};
use crate::cube;

pub const BLOCK: &str = "mekanism:industrial_alarm";
/// `tile.machine.industrial_alarm`: its clip is 1.42 s long.
pub const SOUND: &str = "mekanism:tile.machine.industrial_alarm";
pub const SOUND_TICKS: i32 = 28;

/// The `facing` value for a click on `face` (`SELECTED_FACE`: the alarm points out of that face).
pub fn facing_name(face: Direction) -> &'static str {
    Direction::ALL.iter().position(|d| *d == face).map_or("up", |i| cube::DIR_NAMES[i])
}

pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent) {
    let pos = event.pos;
    let dimension = host.dimension().to_owned();
    let active = host.neighbor_signal(&dimension, pos) > 0;
    let want = if active { "true" } else { "false" };
    if host.block_property(pos, "active").as_deref() != Some(want) {
        host.set_block_property_at(pos, "active", want);
    }
    crate::NATIVE.hum(host, pos, SOUND, SOUND_TICKS, active);
}
