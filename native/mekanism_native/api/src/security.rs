//! Security (M08): owners, the three security modes, the trusted lists and the
//! Security Desk's menu. No Horizon types, so the tests run in `logic/energy`; the
//! host side is `securities.rs`.
//!
//! Mekanism 26.3 (`SecurityUtils.canAccessObject`, `SecurityFrequency`, `SecurityMode`,
//! `TileEntitySecurityDesk`, `GuiSecurityDesk`): a block with security remembers the
//! player who placed it. The owner may always use it. Anyone else may use it when its
//! mode is public, never when it is private, and when it is trusted only if the owner put
//! them on their trusted list. Each owner has one security frequency (mode, override flag
//! and trusted list), edited at their Security Desk.
//!
//! Differences (Horizon has no per-block security tab and no text entry in mod screens):
//! - The owner's desk mode is the mode of every block they own. Without a desk record, a
//!   block keeps its own default: private for the Personal Chest and Barrel, public for
//!   everything else (Mekanism's `TileComponentSecurity` default). So the desk acts like
//!   upstream's override, but it can also open a block up; the override toggle is not ported.
//! - Trusted players are added by command (`/mekanism_security trust <player>`), online
//!   players only; upstream resolves any name through the profile cache.
//! - Operators (permission level 2 and up) may always use a block, as the Personal Chest
//!   already allowed. Upstream's `opsBypassRestrictions` defaults to false.

use std::collections::BTreeMap;

pub const DESK: &str = "mekanism:security_desk";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Public,
    Private,
    Trusted,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Public, Mode::Private, Mode::Trusted];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Public => "Public",
            Mode::Private => "Private",
            Mode::Trusted => "Trusted",
        }
    }

    pub fn code(self) -> i32 {
        match self {
            Mode::Public => 0,
            Mode::Private => 1,
            Mode::Trusted => 2,
        }
    }

    pub fn from_code(code: i32) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.code() == code)
    }
}

/// One owner's security frequency: their mode and trusted players (UUID, last known name).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub mode: Mode,
    pub trusted: Vec<(u128, String)>,
}

impl Record {
    /// Mekanism's new `SecurityFrequency` is public with nobody trusted.
    pub fn new() -> Record {
        Record { mode: Mode::Public, trusted: Vec::new() }
    }

    pub fn is_trusted(&self, player: u128) -> bool {
        self.trusted.iter().any(|(id, _)| *id == player)
    }
}

impl Default for Record {
    fn default() -> Self {
        Record::new()
    }
}

/// Whether `player` (with operator `permission`) may use a block owned by `owner` whose own
/// default mode is `default`, given the owner's desk `record`. Unowned blocks are free to all.
pub fn may_access(owner: Option<u128>, default: Mode, record: Option<&Record>, player: u128, permission: u8) -> bool {
    let Some(owner) = owner else { return true };
    if owner == player || permission >= 2 {
        return true;
    }
    match record.map_or(default, |r| r.mode) {
        Mode::Public => true,
        Mode::Private => false,
        Mode::Trusted => record.is_some_and(|r| r.is_trusted(player)),
    }
}

/// Every owner's record, kept by the host in the world folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Registry {
    pub records: BTreeMap<u128, Record>,
}

impl Registry {
    pub fn get(&self, owner: u128) -> Option<&Record> {
        self.records.get(&owner)
    }

    /// Sets the owner's mode, creating their record. Whether it changed.
    pub fn set_mode(&mut self, owner: u128, mode: Mode) -> bool {
        let r = self.records.entry(owner).or_default();
        let changed = r.mode != mode;
        r.mode = mode;
        changed
    }

    /// Adds `player` to the owner's trusted list (`SecurityFrequency.addTrusted`: not the
    /// owner, not twice). Whether it was added.
    pub fn trust(&mut self, owner: u128, player: u128, name: &str) -> bool {
        if player == owner {
            return false;
        }
        let r = self.records.entry(owner).or_default();
        if r.is_trusted(player) {
            return false;
        }
        r.trusted.push((player, name.to_owned()));
        true
    }

    /// Removes the trusted player named `name` (case ignored, as player names are). The removed UUID.
    pub fn untrust(&mut self, owner: u128, name: &str) -> Option<u128> {
        let r = self.records.get_mut(&owner)?;
        let i = r.trusted.iter().position(|(_, n)| n.eq_ignore_ascii_case(name))?;
        Some(r.trusted.remove(i).0)
    }

    /// One line per owner: `owner<TAB>mode<TAB>uuid=name<TAB>...` (UUIDs as 32 hex digits).
    pub fn save(&self) -> String {
        let mut out = String::new();
        for (owner, r) in &self.records {
            out.push_str(&format!("{owner:032x}\t{}", r.mode.code()));
            for (id, name) in &r.trusted {
                out.push_str(&format!("\t{id:032x}={name}"));
            }
            out.push('\n');
        }
        out
    }

    /// Reads what `save` wrote; broken lines and entries are skipped.
    pub fn load(text: &str) -> Registry {
        let mut records = BTreeMap::new();
        for line in text.lines() {
            let mut parts = line.split('\t');
            let (Some(owner), Some(mode)) = (parts.next(), parts.next()) else { continue };
            let Some(owner) = hex(owner) else { continue };
            let Some(mode) = mode.parse().ok().and_then(Mode::from_code) else { continue };
            let trusted = parts
                .filter_map(|p| {
                    let (id, name) = p.split_once('=')?;
                    Some((hex(id)?, name.to_owned()))
                })
                .collect();
            records.insert(owner, Record { mode, trusted });
        }
        Registry { records }
    }
}

fn hex(s: &str) -> Option<u128> {
    (s.len() == 32).then(|| u128::from_str_radix(s, 16).ok()).flatten()
}

// --- the Security Desk's menu ---

/// Menu data: the owner's mode, the number of trusted players.
pub const DATA_MODE: usize = 0;
pub const DATA_TRUSTED: usize = 1;
pub const DATA_LEN: usize = 2;
pub const MENU_SLOTS: usize = 1;

/// Buttons 0..=2 set the mode (`Mode::code`), 3 lists the trusted players in chat.
pub const BUTTON_LIST: i32 = 3;
/// `[x, y, w, h]` of the mode buttons and the list button, on a 176 x 166 screen.
pub const MODE_RECTS: [[f32; 4]; 3] = [[8.0, 30.0, 52.0, 16.0], [62.0, 30.0, 52.0, 16.0], [116.0, 30.0, 52.0, 16.0]];
pub const LIST_RECT: [f32; 4] = [8.0, 52.0, 80.0, 16.0];

fn inside(at: [f32; 2], [x, y, w, h]: [f32; 4]) -> bool {
    at[0] >= x && at[0] < x + w && at[1] >= y && at[1] < y + h
}

pub fn button_at(at: [f32; 2]) -> Option<i32> {
    if let Some(i) = MODE_RECTS.iter().position(|r| inside(at, *r)) {
        return Some(i as i32);
    }
    inside(at, LIST_RECT).then_some(BUTTON_LIST)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: u128 = 1;
    const FRIEND: u128 = 2;
    const STRANGER: u128 = 3;

    #[test]
    fn access_follows_the_mode() {
        let mut reg = Registry::default();
        // No owner: everyone. Owner: always. Operators: always.
        assert!(may_access(None, Mode::Private, None, STRANGER, 0));
        assert!(may_access(Some(OWNER), Mode::Private, None, OWNER, 0));
        assert!(may_access(Some(OWNER), Mode::Private, None, STRANGER, 2));
        // Without a record the block's own default holds.
        assert!(may_access(Some(OWNER), Mode::Public, None, STRANGER, 0));
        assert!(!may_access(Some(OWNER), Mode::Private, None, STRANGER, 0));
        // Trusted default without a record: nobody is trusted.
        assert!(!may_access(Some(OWNER), Mode::Trusted, None, FRIEND, 0));

        reg.set_mode(OWNER, Mode::Private);
        assert!(!may_access(Some(OWNER), Mode::Public, reg.get(OWNER), STRANGER, 0), "the desk closes a public block");
        reg.set_mode(OWNER, Mode::Public);
        assert!(may_access(Some(OWNER), Mode::Private, reg.get(OWNER), STRANGER, 0), "and opens a private one");

        reg.set_mode(OWNER, Mode::Trusted);
        assert!(reg.trust(OWNER, FRIEND, "Friend"));
        assert!(may_access(Some(OWNER), Mode::Public, reg.get(OWNER), FRIEND, 0));
        assert!(!may_access(Some(OWNER), Mode::Public, reg.get(OWNER), STRANGER, 0));
        assert!(!may_access(Some(OWNER), Mode::Public, reg.get(OWNER), STRANGER, 1), "level 1 is no operator");
    }

    #[test]
    fn trusted_list_rules() {
        let mut reg = Registry::default();
        assert!(!reg.trust(OWNER, OWNER, "Me"), "the owner is not trusted by themself");
        assert!(reg.trust(OWNER, FRIEND, "Friend"));
        assert!(!reg.trust(OWNER, FRIEND, "Friend"), "not twice");
        assert_eq!(reg.untrust(OWNER, "nobody"), None);
        assert_eq!(reg.untrust(OWNER, "fRiEnD"), Some(FRIEND));
        assert!(reg.get(OWNER).unwrap().trusted.is_empty());
        assert_eq!(reg.untrust(STRANGER, "x"), None, "no record");
    }

    #[test]
    fn registry_round_trips() {
        let mut reg = Registry::default();
        reg.set_mode(OWNER, Mode::Trusted);
        reg.trust(OWNER, FRIEND, "Friend");
        reg.trust(OWNER, u128::MAX, "Max");
        reg.set_mode(STRANGER, Mode::Private);
        let text = reg.save();
        assert_eq!(Registry::load(&text), reg);
        let broken = format!("{text}garbage\nzz\t1\n{:032x}\t9\n", 5u128);
        assert_eq!(Registry::load(&broken), reg, "broken lines are skipped");
    }

    #[test]
    fn modes_and_buttons() {
        for m in Mode::ALL {
            assert_eq!(Mode::from_code(m.code()), Some(m));
        }
        assert_eq!(Mode::from_code(3), None);
        assert_eq!(button_at([10.0, 32.0]), Some(0));
        assert_eq!(button_at([70.0, 40.0]), Some(1));
        assert_eq!(button_at([120.0, 45.0]), Some(2));
        assert_eq!(button_at([20.0, 60.0]), Some(BUTTON_LIST));
        assert_eq!(button_at([5.0, 5.0]), None);
    }

    #[test]
    fn menu_file_matches() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../content/mekanism/data/mekanism/horizon/menu/security_desk.json");
        let Ok(text) = std::fs::read_to_string(&path) else { return }; // the native crate has no content folder
        let number = |name: &str| -> usize {
            let at = text.find(&format!("\"{name}\": ")).unwrap() + name.len() + 4;
            text[at..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap()
        };
        assert_eq!(number("slots"), MENU_SLOTS);
        assert_eq!(number("data_slots"), DATA_LEN);
    }
}
