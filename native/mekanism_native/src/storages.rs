//! The host side of the Personal Chest and Personal Barrel (M08): the 9 x 6
//! container, the owner kept in the block-entity NBT, and the checks that keep
//! other players out. Rules and values are Horizon-free in `storage.rs`.
//!
//! Horizon has no per-player security: the owner is the placer's UUID
//! (`mekanism_owner`) and the checks run in `right_click_block` and
//! `destroy_block`. The container reaches no side, so hoppers cannot see it.

use mod_api::{ItemStack, ModContainer, ServerHost, Tag};

use crate::compat::ServerExt;

use crate::storage;
use crate::key;

use crate::securities::{OWNER, OWNER_NAME};

pub(super) fn container() -> ModContainer {
    ModContainer {
        slots: storage::SLOTS,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        menu: Some(storage::MENU.to_owned()),
    }
}

/// The placer becomes the owner.
pub(super) fn place(host: &mut dyn ServerHost, pos: [i32; 3], _stack: &ItemStack) {
    let Some(player) = host.acting_player() else { return };
    host.change_mod_block_entity(pos, &mut |m| {
        if !storage::is_storage(&m.id) {
            return;
        }
        let (id, name) = (key(&m.nbt, OWNER), key(&m.nbt, OWNER_NAME));
        m.nbt.insert(id, Tag::String(storage::uuid_to_hex(player.uuid).as_str().into()));
        m.nbt.insert(name, Tag::String(player.name.as_str().into()));
    });
}

/// Whether the acting player may use the block at `pos`; tells them when not. Private
/// unless the owner's Security Desk says otherwise (`securities.rs`).
pub(super) fn allowed(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    crate::securities::allowed(host, pos)
}
