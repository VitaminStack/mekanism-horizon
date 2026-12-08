//! Walkie-Talkie of Mekanism: Additions (M12): on/off, channel and tooltip.
//!
//! `mekanismadditions` is a content-only mod; its `walkie_talkie` item is a plain item. As with
//! Obsidian TNT (`obsidian_tnt.rs`) this package only listens to global hooks (`right_click_item`,
//! `item_tooltip`) and names the item by id: no part, no item key, no `mekanismadditions`
//! namespace. Without that mod nothing matches.
//!
//! Upstream: `src/additions/java/mekanism/additions/common/item/ItemWalkieTalkie.java`
//! (`WalkieData(channel 1..8, running)`, default channel 1, off; sneak + use toggles `running`;
//! `changeMode` moves the channel by the scroll/mode-key shift while running, wrapping 1..8, and
//! says "Channel changed to: N"; tooltip: on/off (coloured), "Channel: N", and "Voice server
//! disabled." while `AdditionsConfig.voiceServerEnabled` is off, its default).
//!
//! Upstream's radio itself is a TCP voice server (`common/voice`, `client/voice`: microphone audio
//! between players holding a running walkie on the same channel). It is off by default upstream and
//! has no counterpart here: Horizon gives mods no microphone input, no audio stream playback and no
//! raw sockets. So the tooltip always shows the default "Voice server disabled." line.
//!
//! Differences: Horizon has no Mekanism mode key or sneak-scroll, so a plain right click (not
//! sneaking) on a running walkie moves to the next channel; upstream passes that click. The data
//! lives in `minecraft:custom_data` (`walkie_channel`, `walkie_running`) instead of the
//! `mekanismadditions:walkie_data` component, and the item model's channel textures are chosen by
//! `minecraft:custom_model_data` strings (`ch1`..`ch8`, set while running).

use mod_api::{ClientHost, Compound, Hand, HostSide, InteractionResult, ItemStack, ItemTooltipEvent, RightClickItemEvent, ServerHost, Tag, Text};

use crate::compat::{self, ServerExt};

pub const ITEM: &str = "mekanismadditions:walkie_talkie";
/// `ItemWalkieTalkie.MAX_CHANNEL` (9, exclusive: channels 1..8).
const MAX_CHANNEL: i32 = 9;
const CHANNEL: &str = "walkie_channel";
const RUNNING: &str = "walkie_running";

const GREEN: u32 = 0xFF_55FF55;
const RED: u32 = 0xFF_FF5555;
const DARK_AQUA: u32 = 0xFF_00AAAA;
const DARK_RED: u32 = 0xFF_AA0000;

/// `(channel, running)` of a walkie stack; `WalkieData.DEFAULT` is channel 1, off.
fn data(stack: &ItemStack) -> (i32, bool) {
    let Some(c) = compat::custom_data(stack) else { return (1, false) };
    let channel = match c.get(&CHANNEL.into()) {
        Some(Tag::Int(n)) if (1..MAX_CHANNEL).contains(n) => *n,
        _ => 1,
    };
    let running = matches!(c.get(&RUNNING.into()), Some(Tag::Byte(b)) if *b != 0);
    (channel, running)
}

/// `Math.floorMod(channel + shift - 1, MAX_CHANNEL - 1) + 1`.
pub fn shifted(channel: i32, shift: i32) -> i32 {
    (channel + shift - 1).rem_euclid(MAX_CHANNEL - 1) + 1
}

fn with_data(stack: &ItemStack, channel: i32, running: bool) -> ItemStack {
    let mut out = stack.clone();
    let mut c = compat::custom_data(stack).unwrap_or_else(Compound::new);
    c.insert(CHANNEL.into(), Tag::Int(channel));
    c.insert(RUNNING.into(), Tag::Byte(i8::from(running)));
    compat::set_custom_data(&mut out, c);
    // The item model's `select` on `custom_model_data` strings: `ch<N>` while running.
    let strings = if running { vec![Tag::String(format!("ch{channel}").as_str().into())] } else { Vec::new() };
    let mut cmd = Compound::new();
    cmd.insert("strings".into(), Tag::List(strings));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_model_data".into(), Tag::Compound(cmd));
    let _ = out.apply_components(&patch);
    out
}

/// `right_click_item`: sneak toggles the radio; a plain click on a running one changes the channel.
/// Returns whether the click was ours (then the event is cancelled with `SuccessServer`).
pub fn right_click_item(host: HostSide, event: &mut RightClickItemEvent<'_>) -> bool {
    let click = event.click;
    let HostSide::Server(host) = host else {
        // The client cannot see whether the server will take the click; the server's answer wins.
        return false;
    };
    if compat::item_id(&*host, click.stack) != ITEM {
        return false;
    }
    let Some(player) = host.player(click.player) else { return false };
    let sneaking = player.is_secondary_use_active(&*host).unwrap_or(false);
    let (channel, running) = data(click.stack);
    let (stack, message) = if sneaking {
        (with_data(click.stack, channel, !running), None)
    } else if running {
        let next = shifted(channel, 1);
        (with_data(click.stack, next, true), Some(next))
    } else {
        return false;
    };
    if !set_hand(host, click.player, click.hand, stack) {
        return false;
    }
    if let Some(n) = message {
        host.action_bar(
            click.player,
            Text::translate("walkie.mekanismadditions.channel.change", vec![Text::literal(n.to_string())]),
        );
    }
    // `SuccessServer`: the server swings the hand (upstream's `SUCCESS` swings it).
    *event.cancellation_result = InteractionResult::SuccessServer;
    true
}

fn set_hand(host: &mut dyn ServerHost, player: u128, hand: Hand, stack: ItemStack) -> bool {
    let Some(living) = host.player(player).and_then(|p| host.living(p.entity())) else { return false };
    living.set_hand_item(host, hand, Some(stack)).unwrap_or(false)
}

/// The walkie's tooltip lines (`WalkieData.addToTooltip`).
pub fn item_tooltip(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    if compat::item_id(host, event.stack) != ITEM {
        return;
    }
    let (channel, running) = data(event.stack);
    let (key, color) = if running { ("boolean.mekanism.on", GREEN) } else { ("boolean.mekanism.off", RED) };
    event.lines.push((Text::translate(key, Vec::new()), color));
    event.lines.push((
        Text::translate("walkie.mekanismadditions.channel", vec![Text::literal(channel.to_string())]),
        DARK_AQUA,
    ));
    event.lines.push((Text::translate("walkie.mekanismadditions.disabled", Vec::new()), DARK_RED));
}

