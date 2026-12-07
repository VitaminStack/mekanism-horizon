//! The host side of security (M08): the owner in a block entity's NBT, the owners' records
//! (mode and trusted list) in the world folder, the access check for right-clicks and
//! breaking, the Security Desk's screen and the `/mekanism_security` command. Rules are
//! Horizon-free in `security.rs`.
//!
//! - Owner: the placer's UUID and name, `mekanism_owner` / `mekanism_owner_name` (the keys the
//!   Personal Chest already used), written when a block with security is placed.
//! - Records: `<world_dir>/mekanism_horizon/security.txt`, written at once on every change.
//! - Not ported: item security (the desk's lock/unlock slots), the override toggle, the
//!   per-block security tab, closing open menus of players who lose access, automation checks.

use std::path::PathBuf;
use std::sync::Mutex;

use mod_api::{ClientHost, Command, Compound, DrawContext, Flow, Host, ModContainer, PlayerRef, ServerHost, Tag, Text};

use crate::compat::{BlockEntityTickEvent, HostExt, MenuButtonEvent, NativeScreen, ScreenDrawEvent, ServerExt};

use crate::security::{self, Mode, Registry};
use crate::{generator, generators, key, special, storage, teleporters};

pub(super) const OWNER: &str = "mekanism_owner";
pub(super) const OWNER_NAME: &str = "mekanism_owner_name";

const FOLDER: &str = "mekanism_horizon";
const FILE: &str = "security.txt";
const COMMAND: &str = "mekanism_security";

struct State {
    dir: Option<PathBuf>,
    registry: Registry,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Runs `f` on the records of the world the host serves; writes them if `f` says they changed.
fn with<R>(host: &dyn ServerHost, f: impl FnOnce(&mut Registry) -> (R, bool)) -> R {
    let dir = host.world_dir();
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.as_ref().is_none_or(|s| s.dir != dir) {
        let text = dir.as_ref().and_then(|d| std::fs::read_to_string(d.join(FOLDER).join(FILE)).ok());
        *guard = Some(State { dir: dir.clone(), registry: text.map_or_else(Registry::default, |t| Registry::load(&t)) });
    }
    let state = guard.as_mut().expect("opened above");
    let (out, changed) = f(&mut state.registry);
    if changed {
        if let Some(dir) = &state.dir {
            let folder = dir.join(FOLDER);
            let tmp = folder.join("security.tmp");
            let _ = std::fs::create_dir_all(&folder)
                .and_then(|()| std::fs::write(&tmp, state.registry.save()))
                .and_then(|()| std::fs::rename(&tmp, folder.join(FILE)));
        }
    }
    out
}

fn record(host: &dyn ServerHost, owner: u128) -> Option<security::Record> {
    with(host, |r| (r.get(owner).cloned(), false))
}

pub(super) fn owner(nbt: &Compound) -> Option<(u128, String)> {
    let Some(Tag::String(id)) = nbt.get(&key(nbt, OWNER)) else { return None };
    let id = storage::uuid_from_hex(&id.to_string_lossy())?;
    let name = match nbt.get(&key(nbt, OWNER_NAME)) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    };
    Some((id, name))
}

/// The placer becomes the owner of the block entity at `pos` (if it has none yet).
pub(super) fn stamp(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let Some(player) = host.acting_player() else { return };
    host.change_mod_block_entity(pos, &mut |m| {
        if owner(&m.nbt).is_some() {
            return;
        }
        let (id, name) = (key(&m.nbt, OWNER), key(&m.nbt, OWNER_NAME));
        m.nbt.insert(id, Tag::String(storage::uuid_to_hex(player.uuid).as_str().into()));
        m.nbt.insert(name, Tag::String(player.name.as_str().into()));
    });
}

/// The block whose security covers `pos`: the main block of a bounding block, else `pos`.
fn main_pos(host: &dyn Host, pos: [i32; 3]) -> [i32; 3] {
    if host.block(pos) != generator::BOUNDING {
        return pos;
    }
    special::bounding_main(host, pos)
        .or_else(|| generators::bounding_main(host, pos).map(|(_, m)| m))
        .unwrap_or(pos)
}

/// Whether the acting player may use or break the block at `pos`; tells them when not.
/// Blocks without an owner (and calls without a player) are always allowed.
pub(super) fn allowed(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    let main = main_pos(host, pos);
    let Some(entity) = host.mod_block_entity(main) else { return true };
    let Some((owner, name)) = owner(&entity.nbt) else { return true };
    let Some(player) = host.acting_player() else { return true };
    let default = if storage::is_storage(&entity.id) { Mode::Private } else { Mode::Public };
    let rec = record(host, owner);
    if security::may_access(Some(owner), default, rec.as_ref(), player.uuid, player.permission) {
        return true;
    }
    let mode = rec.map_or(default, |r| r.mode);
    host.action_bar(player.uuid, Text::literal(format!("Owned by {name} ({})", mode.name().to_lowercase())));
    false
}

// --- the Security Desk ---

/// Only the desk's owner (or an operator) opens it, as `GuiSecurityDesk` only lets the owner edit.
pub(super) fn may_open_desk(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    let Some(entity) = host.mod_block_entity(pos) else { return true };
    let Some((owner, name)) = owner(&entity.nbt) else { return true };
    let Some(player) = host.acting_player() else { return true };
    if player.uuid == owner || player.permission >= 2 {
        return true;
    }
    host.action_bar(player.uuid, Text::literal(format!("This Security Desk belongs to {name}.")));
    false
}

pub(super) fn container() -> ModContainer {
    ModContainer {
        slots: security::MENU_SLOTS,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        menu: Some(security::DESK.to_owned()),
    }
}

pub(super) fn screen() -> NativeScreen {
    NativeScreen {
        width: 176.0,
        height: 176.0,
        slots: vec![None],
        inventory_y: 94.0,
        inventory_x: 8.0,
        own_labels: true,
        own_background: false,
        ..Default::default()
    }
}

/// The menu data: the owner's mode and how many players they trust.
pub(super) fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent) {
    let rec = owner(&event.entity.nbt).and_then(|(o, _)| record(host, o)).unwrap_or_default();
    let data = vec![rec.mode.code(), rec.trusted.len().min(i32::MAX as usize) as i32];
    if event.entity.data != data {
        event.entity.data = data;
    }
}

pub(super) fn click(at: [f32; 2]) -> Option<i32> {
    security::button_at(at)
}

/// A press on the server: the mode buttons set the owner's mode, List tells the trusted players.
/// Checked again here: only the owner or an operator.
pub(super) fn button(host: &mut dyn ServerHost, event: &mut MenuButtonEvent) {
    let Some((owner, _)) = owner(&event.entity.nbt) else { return };
    // The clicking player comes with the event now (it was the acting player).
    let Some(player) = host.player(event.player).map(|p| teleporters::snapshot(&*host, p)) else { return };
    if player.uuid != owner && player.permission < 2 {
        return;
    }
    if let Some(mode) = Mode::from_code(event.id) {
        with(host, |r| ((), r.set_mode(owner, mode)));
        host.action_bar(player.uuid, Text::literal(format!("Security mode: {}", mode.name())));
    } else if event.id == security::BUTTON_LIST {
        list(host, player.uuid, owner);
    }
}

fn list(host: &mut dyn ServerHost, to: u128, owner: u128) {
    let rec = record(host, owner).unwrap_or_default();
    host.tell(to, Text::literal(format!("Security: {}, {} trusted", rec.mode.name(), rec.trusted.len())));
    for (_, name) in rec.trusted {
        host.tell(to, Text::literal(format!("  {name}")));
    }
}

pub(super) fn draw(host: &dyn ClientHost, event: &mut ScreenDrawEvent) {
    let [x, y] = event.origin;
    let d = |i: usize| event.data.get(i).copied().unwrap_or(0);
    let batch: &mut dyn DrawContext = &mut *event.batch;
    let title = host.screen_title().unwrap_or_else(|| "Security Desk".to_owned());
    host.text(batch, &title, [x + 8.0, y + 6.0], 0x404040, false);
    host.text(batch, "Security mode for all your blocks:", [x + 8.0, y + 19.0], 0x404040, false);
    let current = Mode::from_code(d(security::DATA_MODE)).unwrap_or(Mode::Public);
    let mut button = |rect: [f32; 4], label: &str, color: u32| {
        let [bx, by, w, h] = rect;
        host.fill(batch, [x + bx, y + by, w, h], 0xFF262A2F);
        host.fill(batch, [x + bx + 1.0, y + by + 1.0, w - 2.0, h - 2.0], color);
        host.text(batch, label, [x + bx + 4.0, y + by + 4.0], 0xFFFFFF, true);
    };
    for (m, rect) in Mode::ALL.into_iter().zip(security::MODE_RECTS) {
        let color = match (m == current, m) {
            (false, _) => 0xFF6B7075,
            (true, Mode::Public) => 0xFF278447,
            (true, Mode::Private) => 0xFFAF4141,
            (true, Mode::Trusted) => 0xFF4B3CA8,
        };
        button(rect, m.name(), color);
    }
    button(security::LIST_RECT, "List trusted", 0xFF3C6EA8);
    host.text(batch, &format!("Trusted: {}", d(security::DATA_TRUSTED)), [x + 96.0, y + 56.0], 0x404040, false);
    host.text(batch, "/mekanism_security trust <name>", [x + 8.0, y + 72.0], 0x555555, false);
    host.text(batch, "Inventory", [x + 8.0, y + 84.0], 0x404040, false);
}

// --- `/mekanism_security`: the desk's trusted list (Horizon's mod screens have no text entry) ---

pub(super) fn register_commands(commands: &mut Vec<Command>) {
    commands.push(Command::new(&format!("{COMMAND} trust <player:player>")));
    commands.push(Command::new(&format!("{COMMAND} untrust <player:word>")));
    commands.push(Command::new(&format!("{COMMAND} list")));
}

/// Runs `/mekanism_security ...` for the player who typed it, on their own record. `raw` is the
/// line without its slash, before parsing (`registered_player_command`).
pub(super) fn perform_command(host: &mut dyn ServerHost, player: PlayerRef, raw: &str) -> Flow {
    let player = player.uuid();
    let mut words = raw.split_whitespace();
    if words.next() != Some(COMMAND) {
        return Flow::Continue;
    }
    let (sub, arg) = (words.next(), words.next());
    let reply = match (sub, arg) {
        (Some("trust"), Some(name)) => {
            let target = host.server_players().into_iter().find(|p| p.name.eq_ignore_ascii_case(name));
            match target {
                None => format!("{name} is not online"),
                Some(t) if t.uuid == player => "You always have access to your own blocks".to_owned(),
                Some(t) => {
                    let added = with(host, |r| {
                        let a = r.trust(player, t.uuid, &t.name);
                        (a, a)
                    });
                    if added { format!("{} is now trusted", t.name) } else { format!("{} is already trusted", t.name) }
                }
            }
        }
        (Some("untrust"), Some(name)) => match with(host, |r| {
            let removed = r.untrust(player, name);
            (removed, removed.is_some())
        }) {
            Some(_) => format!("{name} is no longer trusted"),
            None => format!("{name} is not on your trusted list"),
        },
        (Some("list"), _) => {
            list(host, player, player);
            return Flow::Cancel;
        }
        _ => format!("Usage: /{COMMAND} trust <player> | untrust <player> | list"),
    };
    host.tell(player, Text::literal(reply));
    Flow::Cancel
}
