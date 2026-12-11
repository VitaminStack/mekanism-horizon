//! The host side of the Configuration Card (M07, Wave 5): sneak + use on a block copies its
//! configuration onto the card, use pastes it onto a compatible block, sneak + use in the air
//! clears the card (`ItemConfigurationCard`). What is copied and which blocks match is in
//! `card.rs`.
//!
//! The card keeps the source block's id (`mekanism_card_name`) and a compound of the copied block
//! entity keys (`mekanism_card_data`) in its custom data, and `custom_model_data` `"encoded"` for
//! the encoded model. Blocks that take a card: machines, factories, Energy Cubes, the Logistical
//! Sorter, the Oredictionificator and the Digital Miner.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use mod_api::{Compound, Flow, Hand, ItemStack, ServerHost, Tag, Text};

use crate::card::{self, DATA, DATA_NAME, KEYS};
use crate::compat::{self, HostExt, ServerExt};
use crate::{items, key, kind, read_sides, sideconfigs, special, update_ports, Kind};

const MODEL_DATA: &str = "minecraft:custom_model_data";
/// The in-air use a client sends right after a click on a block is not one of its own (as
/// `sideconfigs.rs`): a sneak-click that copies must not clear the card again.
const CLICK_SPAN: Duration = Duration::from_millis(250);
static CLICKED: LazyLock<Mutex<HashMap<u128, Instant>>> = LazyLock::new(Default::default);

fn held_card(host: &mut dyn ServerHost) -> Option<ItemStack> {
    let player = host.players().acting_player()?;
    let stack = host.living(player.entity())?.hand_item(&*host, Hand::Main)?;
    (compat::item_id(&*host, &stack) == card::ITEM).then_some(stack)
}

/// The stored block id and data of a card, if it holds any.
fn stored(stack: &ItemStack) -> Option<(String, Compound)> {
    let data = compat::custom_data(stack)?;
    let Some(Tag::String(name)) = data.get(&key(&data, DATA_NAME)) else { return None };
    let config = match data.get(&key(&data, DATA)) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    Some((name.to_string_lossy(), config))
}

/// Writes (or with `None` clears) the card's data and its model look.
fn write(stack: &mut ItemStack, data: Option<(String, Compound)>) {
    items::edit_data(stack, |d| {
        d.remove(&key(d, DATA_NAME));
        d.remove(&key(d, DATA));
        if let Some((name, config)) = &data {
            d.insert(key(d, DATA_NAME), Tag::String(name.as_str().into()));
            if !config.is_empty() {
                d.insert(key(d, DATA), Tag::Compound(config.clone()));
            }
        }
    });
    let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    patch.remove(&MODEL_DATA.into());
    if data.is_some() {
        let mut model = Compound::new();
        model.insert("strings".into(), Tag::List(vec![Tag::String("encoded".into())]));
        patch.insert(MODEL_DATA.into(), Tag::Compound(model));
    }
    let _ = stack.set_components(patch);
}

/// Whether a card works on `block` (`Capabilities.CONFIG_CARD`).
fn takes_card(block: &str) -> bool {
    matches!(
        kind(block),
        Some(Kind::Machine(_) | Kind::Factory(_) | Kind::Cube { .. })
            | Some(Kind::Special(special::Block::Sorter | special::Block::Oredictionificator | special::Block::DigitalMiner))
    )
}

fn name(block: &str) -> Text {
    let (k, fallback) = card::name_key(block);
    colored(compat::translate_with_fallback(&k, &fallback, &[]), "blue")
}

fn colored(text: Text, color: &str) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(color.to_owned());
    text.with_style(style)
}

/// `ItemConfigurationCard.useOn` on the server. Cancel when it acted (the block's own use, its
/// screen, does not run).
pub fn use_on(host: &mut dyn ServerHost, gear: &items::State, pos: [i32; 3]) -> Flow {
    let Some(stack) = held_card(host) else { return Flow::Continue };
    let block = host.block(pos);
    if !takes_card(&block) {
        return Flow::Continue;
    }
    let Some(player) = host.acting_player() else { return Flow::Continue };
    {
        let mut clicked = CLICKED.lock().unwrap();
        clicked.retain(|_, t| t.elapsed() < CLICK_SPAN);
        clicked.insert(player.uuid, Instant::now());
    }
    if host.sneaking() {
        let Some(entity) = host.mod_block_entity(pos) else { return Flow::Continue };
        let mut config = Compound::new();
        for k in KEYS {
            if let Some(v) = entity.nbt.get(&key(&entity.nbt, k)) {
                config.insert(key(&config, k), v.clone());
            }
        }
        let data = Some((block.clone(), config));
        gear.edit_held(host, move |s| write(s, data));
        let line = compat::translate_with_fallback("configuration_card.mekanism.got", "Retrieved configuration data from %1$s", &[name(&block)]);
        host.action_bar(player.uuid, line);
        return Flow::Cancel;
    }
    let Some((source, config)) = stored(&stack) else { return Flow::Continue };
    if !card::compatible(&source, &block) {
        let line = compat::translate_with_fallback("configuration_card.mekanism.unequal", "Unequal configuration data formats.", &[]);
        host.action_bar(player.uuid, colored(line, "red"));
        return Flow::Cancel;
    }
    crate::transporters::topology_changed();
    host.change_mod_block_entity(pos, &mut |e| {
        for k in KEYS {
            let at = key(&e.nbt, k);
            match config.get(&key(&config, k)) {
                Some(v) => {
                    if e.nbt.get(&at) != Some(v) {
                        e.nbt.insert(at, v.clone());
                    }
                }
                None => {
                    e.nbt.remove(&at);
                }
            }
        }
    });
    // `configurationDataSet`: sides answer anew, the cube shows its ports.
    sideconfigs::invalidate(host, pos);
    if matches!(kind(&block), Some(Kind::Cube { .. })) {
        if let Some(sides) = host.mod_block_entity(pos).and_then(|e| read_sides(&e.nbt)) {
            update_ports(host, pos, &sides);
        }
    }
    let line = compat::translate_with_fallback("configuration_card.mekanism.set", "Injected configuration data of type %1$s", &[name(&source)]);
    host.action_bar(player.uuid, line);
    Flow::Cancel
}

/// `ItemConfigurationCard.use`: sneaking clears the card.
pub fn use_item(host: &mut dyn ServerHost, gear: &items::State) -> Flow {
    let player = host.acting_player();
    let on_block = player
        .as_ref()
        .and_then(|p| CLICKED.lock().unwrap().remove(&p.uuid))
        .is_some_and(|t| t.elapsed() < CLICK_SPAN);
    if on_block {
        return Flow::Cancel;
    }
    if !host.sneaking() {
        return Flow::Continue;
    }
    gear.edit_held(host, |s| write(s, None));
    if let Some(player) = player {
        let line = compat::translate_with_fallback("configuration_card.mekanism.cleared", "Cleared Configuration Card", &[]);
        host.action_bar(player.uuid, line);
    }
    Flow::Cancel
}

/// `ItemConfigurationCard.appendHoverText`: the stored block.
pub fn tooltip(stack: &ItemStack) -> Option<Text> {
    let (source, _) = stored(stack)?;
    let (k, fallback) = card::name_key(&source);
    let block = compat::translate_with_fallback(&k, &fallback, &[]);
    Some(compat::translate_with_fallback("configuration_card.mekanism.has_data", "Data: %1$s", &[block]))
}
