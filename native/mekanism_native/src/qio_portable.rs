//! The Portable QIO Dashboard (Wave 6): the QIO Dashboard's window on a frequency, opened from an item.
//!
//! Upstream (`ItemPortableQIODashboard`, `PortableQIODashboardContainer`, Mekanism 26.3): using the item
//! opens the Dashboard screen of the QIO frequency the item is bound to (`QIO_FREQUENCY` component),
//! stacks to 1, rarity rare.
//!
//! Horizon: a content menu opened without a block gets no menu data and no `menu_button`, so the
//! block Dashboard's screen (page buttons, totals) cannot be reused. The item opens a mod chest menu
//! instead (`open_menu`, six rows), which moves nothing by itself: every click reaches `menu_clicked`.
//! - Rows 1 to 5: one page of the network, one stack of each type, most first (as the block
//!   Dashboard's window, `qios.rs`). The shown count is capped at the item's stack size; the stored
//!   amount is in the stack's lore. A left click takes a stack (up to the stack size), a right click one
//!   item, both into the player's inventory; what does not fit stays stored.
//! - Row 6: previous page, the totals, next page.
//! - A click on the player's inventory below stores that slot's stack (items with components are
//!   refused, as by the block Dashboard).
//! - Sneak + use steps through the frequencies (public 1 to 16, then private 1 to 16), as the
//!   Portable Teleporter does; the binding is in the item's custom data (`mekanism_channel`,
//!   `mekanism_public`).
//! Nothing is kept in the item, so nothing is lost when it is dropped or destroyed.

use std::collections::BTreeMap;
use std::sync::Mutex;

use mod_api::{Compound, HostSide, HostTransaction, InteractionResult, ItemPlace, ItemResource, ItemStack, MenuReplace, ServerHost, Tag, Text};

use crate::compat::{self, HostExt, ServerExt};
use crate::entangloporter::plain_kind;
use crate::frequency::{self as freq, Choice, Identity, Kind as FKind};
use crate::qio;
use super::qios;
use super::teleporters as tp;

pub const ITEM: &str = "mekanism:portable_qio_dashboard";

const ROWS: u8 = 6;
/// The menu's own slots (6 x 9); the player's 36 follow.
const SIZE: usize = 54;
/// The network's part: rows 1 to 5.
const VIEW: usize = 45;
const PREV: usize = 45;
const INFO: usize = 49;
const NEXT: usize = 53;
/// Refresh what an open dashboard shows this often (ticks), for changes made elsewhere.
const REFRESH_TICKS: i64 = 20;

/// One open dashboard: its window, the frequency, where the player is and what each shown slot holds.
struct Session {
    window: i32,
    id: Identity,
    dimension: String,
    page: usize,
    shown: Vec<String>,
}

static OPEN: Mutex<BTreeMap<u128, Session>> = Mutex::new(BTreeMap::new());
/// Dashboards to open at the next server tick: a menu is not opened while the clicking player's
/// state is swapped in for the use hook (`open_menu`: "none of these runs while a player's state is
/// swapped in").
static PENDING: Mutex<Vec<(u128, Identity, String)>> = Mutex::new(Vec::new());

/// The lock is never held across a host call: `menu_closed` may run inside one.
fn sessions() -> std::sync::MutexGuard<'static, BTreeMap<u128, Session>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

fn take(uuid: u128) -> Option<Session> {
    sessions().remove(&uuid)
}

fn put(uuid: u128, s: Session) {
    sessions().insert(uuid, s);
}

/// `stack` with a component patch applied (lore, custom name); unchanged if the game refuses it.
fn patched(mut stack: ItemStack, patch: Compound) -> ItemStack {
    let _ = stack.apply_components(&patch);
    stack
}

fn named(host: &dyn mod_api::Host, item: &str, name: &str, lore: &[String]) -> Option<ItemStack> {
    let stack = compat::stack_of(host, item, 1)?;
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_name".into(), Tag::String(name.into()));
    if !lore.is_empty() {
        patch.insert("minecraft:lore".into(), Tag::List(lore.iter().map(|l| Tag::String(l.as_str().into())).collect()));
    }
    Some(patched(stack, patch))
}

/// The menu's items for `page` of `n` (empty when there is no network) and the ids shown in rows 1 to 5.
fn view(host: &dyn mod_api::Host, n: Option<&qios::Net>, page: usize, title: &str) -> (Vec<Option<ItemStack>>, Vec<String>, usize) {
    let list = n.map(|n| n.net.list()).unwrap_or_default();
    let pages = qio::pages(list.len(), VIEW);
    let page = page.min(pages - 1);
    let mut items: Vec<Option<ItemStack>> = vec![None; SIZE];
    let mut shown = Vec::new();
    for (slot, (id, amount)) in list.iter().skip(page * VIEW).take(VIEW).enumerate() {
        let max = host.max_stack(id).unwrap_or(64);
        let count = u32::try_from(*amount).unwrap_or(u32::MAX).clamp(1, max.max(1));
        let Some(stack) = compat::stack_of(host, id, count) else { continue };
        let mut patch = Compound::new();
        patch.insert("minecraft:lore".into(), Tag::List(vec![Tag::String(format!("Stored: {amount}").as_str().into())]));
        items[slot] = Some(patched(stack, patch));
        while shown.len() < slot {
            shown.push(String::new());
        }
        shown.push(id.clone());
    }
    let filler = "minecraft:gray_stained_glass_pane";
    for slot in VIEW..SIZE {
        items[slot] = named(host, filler, " ", &[]);
    }
    items[PREV] = named(host, "minecraft:arrow", "Previous page", &[]);
    items[NEXT] = named(host, "minecraft:arrow", "Next page", &[]);
    let (count, capacity, types, type_capacity) =
        n.map_or((0, 0, 0, 0), |n| (n.net.count(), n.net.capacity(), n.net.types(), n.net.type_capacity()));
    let lore = [
        format!("Items: {} / {}", crate::cube::si(count as i64), crate::cube::si(capacity as i64)),
        format!("Types: {types} / {type_capacity}"),
        format!("Page {} / {pages}", page + 1),
        title.to_owned(),
    ];
    items[INFO] = named(host, "mekanism:qio_drive_base", "QIO Network", &lore);
    (items, shown, page)
}

fn title(id: &Identity) -> String {
    let channel = freq::channel_of(&id.name).unwrap_or(1);
    format!("Frequency: {} channel {channel}", tp::mode_name(id.public))
}

/// The stack with the frequency `next` in its custom data.
fn with_choice(stack: &ItemStack, next: Choice) -> ItemStack {
    let mut out = stack.clone();
    let mut data = compat::custom_data(stack).unwrap_or_else(Compound::new);
    data.insert(tp::ITEM_CHANNEL.into(), Tag::Int(i32::from(next.channel)));
    data.insert(tp::ITEM_PUBLIC.into(), Tag::Int(i32::from(next.public)));
    compat::set_custom_data(&mut out, data);
    out
}

/// Using the item: sneaking steps the frequency, else the dashboard opens. Server side only.
pub fn right_click_item(host: HostSide, event: &mut mod_api::RightClickItemEvent<'_>) -> bool {
    let click = event.click;
    let HostSide::Server(host) = host else { return false };
    if compat::item_id(&*host, click.stack) != ITEM {
        return false;
    }
    let Some(player) = host.player(click.player) else { return false };
    let choice = tp::item_choice(click.stack);
    if player.is_secondary_use_active(&*host).unwrap_or(false) {
        let next = if choice.channel >= freq::CHANNELS {
            Choice { channel: 1, public: !choice.public }
        } else {
            Choice { channel: choice.channel + 1, ..choice }
        };
        let stack = with_choice(click.stack, next);
        let set = host.living(player.entity()).is_some_and(|l| l.set_hand_item(host, click.hand, Some(stack)).unwrap_or(false));
        if set {
            let text = format!("Portable QIO Dashboard: {} channel {}", tp::mode_name(next.public), next.channel);
            host.action_bar(click.player, Text::literal(text));
        }
        *event.cancellation_result = InteractionResult::SuccessServer;
        return true;
    }
    let id = choice.identity(FKind::Qio, click.player);
    let Some(dimension) = player.dimension(&*host).map(|d| d.to_string()) else { return false };
    if qios::open_in(host, &id, &dimension).is_none() {
        let text = format!("No {} QIO frequency {} exists: set it on a QIO Drive Array", tp::mode_name(choice.public), choice.channel);
        host.action_bar(click.player, Text::literal(text));
    } else {
        PENDING.lock().unwrap_or_else(|e| e.into_inner()).push((click.player, id, dimension));
    }
    *event.cancellation_result = InteractionResult::SuccessServer;
    true
}

/// Opens the queued dashboards.
fn open_pending(host: &mut dyn ServerHost) {
    let pending = std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()));
    for (uuid, id, dimension) in pending {
        let n = qios::open_in(host, &id, &dimension);
        let (items, shown, page) = view(&*host, n.as_ref(), 0, &title(&id));
        let name = Text::translate("item.mekanism.portable_qio_dashboard", Vec::new());
        match host.open_menu(uuid, ROWS, name, items, MenuReplace::CloseFirst) {
            Ok(Some(window)) => put(uuid, Session { window, id, dimension, page, shown }),
            _ => {
                host.action_bar(uuid, Text::literal("The Portable QIO Dashboard could not open its window".to_owned()));
            }
        }
    }
}

/// Shows the session's current page again.
fn refresh(host: &mut dyn ServerHost, uuid: u128, s: &mut Session) {
    let n = qios::open_in(host, &s.id, &s.dimension);
    let (items, shown, page) = view(&*host, n.as_ref(), s.page, &title(&s.id));
    s.shown = shown;
    s.page = page;
    let _ = host.menu_set_items(uuid, s.window, items);
}

/// Puts up to `amount` of `one`'s item (with its components) into the player's inventory slots of
/// an open chest menu with `size` slots of its own (matching stacks first, then empty slots, from
/// the hotbar's end as a shift-click does); how many went. Also the Robit's window (`robits.rs`).
pub(super) fn give(host: &mut dyn ServerHost, menu: mod_api::MenuRef, size: usize, one: &ItemStack, amount: u32) -> u32 {
    let res = ItemResource::of(one);
    let slots: Vec<usize> = (size..size + 36).rev().collect();
    let mut left = amount;
    for pass in 0..2 {
        for &slot in &slots {
            if left == 0 {
                break;
            }
            let place = ItemPlace::MenuSlot { menu, slot };
            let here = place.stack(host);
            let fits = match (&here, pass) {
                (Some(s), 0) => s.same_item(one) && s.same_components(one),
                (None, 1) => true,
                _ => false,
            };
            if !fits {
                continue;
            }
            let went = host.transaction(|h, tx| Ok::<u32, ()>(place.insert(h, tx, &res, left))).unwrap_or(0);
            left -= went.min(left);
        }
    }
    amount - left
}

pub fn menu_clicked(host: &mut dyn ServerHost, event: &mut mod_api::MenuClickedEvent) {
    // Click modes (`ClickType` ids): 0 pickup, 1 quick move. Drags, number keys, throws and
    // double-click collects do nothing here.
    if !matches!(event.mode, 0 | 1) {
        return;
    }
    let Some(mut s) = take(event.uuid) else { return };
    if s.window == event.window {
        click(host, event, &mut s);
    }
    put(event.uuid, s);
}

fn click(host: &mut dyn ServerHost, event: &mod_api::MenuClickedEvent, s: &mut Session) {
    let Ok(slot) = usize::try_from(event.slot) else { return };
    let Some(menu) = host.menu(event.uuid, event.window) else { return };
    match slot {
        PREV => s.page = s.page.saturating_sub(1),
        NEXT => s.page += 1,
        _ if slot < VIEW => {
            let Some(id) = s.shown.get(slot).filter(|id| !id.is_empty()).cloned() else { return };
            let Some(mut n) = qios::open_in(host, &s.id, &s.dimension) else { return };
            let max = u64::from(host.max_stack(&id).unwrap_or(64));
            // Button 1 is the right mouse button: one item; else a stack.
            let want = if event.button == 1 && event.mode == 0 { 1 } else { max };
            let got = n.net.extract(&id, want);
            let went = compat::stack_of(&*host, &id, 1).map_or(0, |one| give(host, menu, SIZE, &one, got as u32));
            n.net.insert(&id, got - u64::from(went));
            qios::store(host, &n);
        }
        _ if (SIZE..SIZE + 36).contains(&slot) => {
            let place = ItemPlace::MenuSlot { menu, slot };
            let Some(stack) = place.stack(host) else { return };
            let Some(id) = plain_kind(&*host, &stack) else { return };
            let Some(mut n) = qios::open_in(host, &s.id, &s.dimension) else { return };
            let put = n.net.insert(&id, u64::from(stack.count())) as u32;
            let res = ItemResource::of(&stack);
            let took = host.transaction(|h, tx| Ok::<u32, ()>(place.extract(h, tx, &res, put))).unwrap_or(0);
            // What the slot did not give up goes back out of the network.
            n.net.extract(&id, u64::from(put - took.min(put)));
            qios::store(host, &n);
        }
        _ => return,
    }
    refresh(host, event.uuid, s);
}

pub fn menu_closed(event: &mod_api::MenuClosedEvent) {
    let mut open = sessions();
    if open.get(&event.uuid).is_some_and(|s| s.window == event.window) {
        open.remove(&event.uuid);
    }
}

/// Opens queued dashboards; every second, open ones show what changed elsewhere.
pub fn server_tick(host: &mut dyn ServerHost, game_time: i64) {
    open_pending(host);
    if game_time.rem_euclid(REFRESH_TICKS) != 0 {
        return;
    }
    let uuids: Vec<u128> = sessions().keys().copied().collect();
    for uuid in uuids {
        let Some(mut s) = take(uuid) else { continue };
        if host.menu(uuid, s.window).is_none() {
            continue;
        }
        refresh(host, uuid, &mut s);
        put(uuid, s);
    }
}
