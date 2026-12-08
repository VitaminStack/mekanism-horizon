//! Mekanism Tools (M12): the Paxel's shovel action and the "HP" durability tooltip.
//!
//! `mekanismtools` is a content-only mod. As with Obsidian TNT (`obsidian_tnt.rs`), this package
//! only listens to global hooks (`use_item_on_block`, `item_tooltip`) and names the items by id, so
//! it attaches no part, requests no item key and owns no `mekanismtools` namespace. Without that
//! mod no item matches and nothing changes.
//!
//! Upstream: `src/tools/java/mekanism/tools/common/registries/ToolsItems.java` (`PaxelItem.useOn`:
//! the axe's `BLOCK_TRANSFORMER` first, then `BlockTransformers.SHOVEL`), `ToolsDataComponents`
//! (`DISPLAY_HP` on every tool, armour piece, shield and paxel: `ToolsLang.HP` with
//! `getMaxDamage() - getDamageValue()` for a damageable stack, `displayDurabilityTooltips` on by
//! default). The shovel transform is vanilla 26.3's `data/minecraft/block_transformer/shovel.json`:
//! a block in `#minecraft:turns_into_dirt_path` with `#minecraft:air` above becomes
//! `minecraft:dirt_path`, not from the bottom face, 1 item damage, sound `item.shovel.flatten`.

use mod_api::{ClientHost, EquipmentSlot, Hand, Host, InteractionResult, ItemStack, ItemTooltipEvent, ServerHost, Text, UseItemOnBlockEvent, UsePhase};

use crate::compat::{self, HostExt, ServerExt};

const NAMESPACE: &str = "mekanismtools:";
const PATH_TAG: &str = "minecraft:turns_into_dirt_path";
const AIR_TAG: &str = "minecraft:air";
const DIRT_PATH: &str = "minecraft:dirt_path";
const FLATTEN_SOUND: &str = "minecraft:item.shovel.flatten";
/// `SoundSource.BLOCKS` as the old ordinal `compat::ServerExt::play_sound` takes.
const BLOCKS: usize = 4;
/// `BlockTransformData.item_damage_per_use` of the shovel transform.
const DAMAGE: i32 = 1;
/// `tooltip.mekanismtools.hp`, as in the mod's `en_us.json`.
const HP_KEY: &str = "tooltip.mekanismtools.hp";

fn is_paxel(id: &str) -> bool {
    id.strip_prefix(NAMESPACE).is_some_and(|p| p.ends_with("_paxel"))
}

/// The shovel transform applies at `pos` clicked on `face`: not the bottom face, a path block with
/// air above. No block is both an axe and a shovel target, so the axe's own `block_transformer`
/// (the item's component) never competes for the same click.
fn flattens(host: &dyn Host, pos: [i32; 3], face: [i32; 3]) -> bool {
    if face == [0, -1, 0] {
        return false;
    }
    let above = [pos[0], pos[1] + 1, pos[2]];
    host.block_name_in_tag(&host.block(pos), PATH_TAG) == Ok(true)
        && host.block_name_in_tag(&host.block(above), AIR_TAG) == Ok(true)
}

/// `use_item_on_block` in the `ItemAfterBlock` phase (`Item.useOn`, after the block passed; Horizon
/// applies adventure mode's `can_place_on` gate before it): a Mekanism Tools paxel on a path block
/// makes a dirt path. Server only, answering `SuccessServer` (the server swings the hand), as the
/// other click hooks of this package do: a client-side cancel is not known to reach the server.
pub fn use_item_on_block(host: mod_api::HostSide, event: &mut UseItemOnBlockEvent<'_>) -> bool {
    let mod_api::HostSide::Server(host) = host else { return false };
    if !matches!(event.phase, UsePhase::ItemAfterBlock) {
        return false;
    }
    let click = event.click;
    let Some(stack) = click.stack else { return false };
    let (pos, face) = (click.pos, click.hit.face);
    if !is_paxel(&compat::item_id(&*host, stack)) || !flattens(&*host, pos, face) {
        return false;
    }
    flatten(host, click.dimension.key().id().to_string(), pos, click.player, click.hand);
    *event.cancellation_result = InteractionResult::SuccessServer;
    true
}

fn flatten(host: &mut dyn ServerHost, dimension: String, pos: [i32; 3], player: u128, hand: Hand) {
    let Some(state) = host.default_state(DIRT_PATH) else { return };
    if !host.set_block(&dimension, pos, state, 1) {
        return;
    }
    host.play_sound(FLATTEN_SOUND, [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5], BLOCKS, 1.0, 1.0);
    // `ItemStack.hurtAndBreak`: no damage in creative (`hasInfiniteMaterials`); at 0 it breaks.
    // Checked here: Horizon's `hurt_and_break` does not say whether it skips creative players.
    let slot = match hand {
        Hand::Main => EquipmentSlot::MainHand,
        Hand::Off => EquipmentSlot::OffHand,
    };
    let Some(p) = host.player(player) else { return };
    if p.game_mode(&*host).is_some_and(|m| m as i32 == 1) {
        return;
    }
    if let Some(living) = host.living(p.entity()) {
        living.hurt_and_break(host, slot, DAMAGE);
    }
}

/// `DISPLAY_HP`: "HP: <left>" on a damageable Mekanism Tools item.
pub fn item_tooltip(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    let stack: &ItemStack = event.stack;
    if !compat::item_id(host, stack).starts_with(NAMESPACE) {
        return;
    }
    let Some(max) = host.max_damage(stack.item()).filter(|&m| m > 0) else { return };
    let left = max.saturating_sub(stack.damage());
    event.lines.push((Text::translate(HP_KEY, vec![Text::literal(left.to_string())]), 0xFF_FFFFFF));
}

/// `MobEquipmentHelper.onLivingSpecialSpawn` (NeoForge's `FinalizeSpawnEvent`, before the mob's own
/// `finalizeSpawn`, as here): Mekanism Tools armour on zombies, skeletons and piglins, weapons on
/// zombies (`mob_gear.rs`). Items the game does not know (no `mekanismtools`) are skipped.
pub fn finalize_spawn(host: &dyn Host, event: &mut mod_api::FinalizeSpawnEvent<'_>) {
    let Some(kind) = crate::mob_gear::kind(event.kind) else { return };
    let hard = event.difficulty.base >= 3;
    // The level random's current state (a copy, not drawn: the hook must stay a pure function of the
    // tick) makes the rolls differ between ticks; the position, between mobs of one tick.
    let level_state = host.level(event.dimension).and_then(|l| l.random(host)).map_or(0, |r| r.state());
    let seed = crate::mob_gear::seed(&[
        &level_state.to_le_bytes(),
        event.dimension.as_bytes(),
        event.kind.as_bytes(),
        &event.pos[0].to_le_bytes(),
        &event.pos[1].to_le_bytes(),
        &event.pos[2].to_le_bytes(),
    ]);
    let gear = crate::mob_gear::roll(kind, hard, event.difficulty.special_multiplier(), crate::mob_gear::rolls(seed));
    for (slot, item) in gear {
        let slot = match slot {
            crate::mob_gear::Slot::MainHand => EquipmentSlot::MainHand,
            crate::mob_gear::Slot::Feet => EquipmentSlot::Feet,
            crate::mob_gear::Slot::Legs => EquipmentSlot::Legs,
            crate::mob_gear::Slot::Chest => EquipmentSlot::Chest,
            crate::mob_gear::Slot::Head => EquipmentSlot::Head,
        };
        if !matches!(event.mob.equipment(host, slot), Ok(None)) {
            continue;
        }
        if let Some(stack) = compat::stack_of(host, &item, 1) {
            let _ = event.edits.set_equipment(event.mob, slot, Some(stack));
        }
    }
}
