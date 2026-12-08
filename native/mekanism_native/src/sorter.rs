//! The Logistical Sorter (M07/M08, Wave 5): filters, settings, the choice of what to send, the
//! screen layout and the menu data. Horizon-free, so its tests run in `logic/energy`; the host
//! side is `sorters.rs`.
//!
//! Upstream (Mekanism 26.3): `TileEntityLogisticalSorter` (every 10 ticks, `delayTicks`; first
//! after 3; inactive again at 6 ticks left; filters in order, the first that sends wins; then
//! auto-eject of unfiltered items), `SorterFilter` (`allowDefault`, `sizeMode`, `min`, `max`,
//! `color`, `mapInventory`), `SorterItemStackFilter` (`fuzzyMode`), `SorterTagFilter`,
//! `SorterModIDFilter`, `TransitRequest.definedItem` (slots from the last to the first, per item
//! type up to `max`, types under `min` dropped), `TransporterUtils.increment/decrement` (colours,
//! with "none" between the last and the first), `EnumColor`. 26.3 has no material filter
//! (`FilterType` lists item stack, tag and mod id only for the sorter).
//!
//! Text entry: Horizon's mod screens have none, so a filter's text comes from the item on the
//! cursor: its id (item filter), one of its tags (tag filter, cycled by clicks) or its namespace
//! (mod id filter). The text is sent to the screen packed two characters a data slot.

pub const BLOCK: &str = "mekanism:logistical_sorter";
pub const MENU: &str = BLOCK;

/// `MekanismUtils.TICKS_PER_HALF_SECOND`: ticks between two sends.
pub const DELAY: u8 = 10;
/// `delaySupplier = () -> 3`: the first send after placing or loading.
pub const FIRST_DELAY: u8 = 3;
/// `delayTicks == 6`: the sorter turns inactive four ticks after a send.
pub const INACTIVE_AT: u8 = 6;
/// `Item.ABSOLUTE_MAX_STACK_SIZE`: the most one unfiltered or plain filtered send asks for.
pub const ABSOLUTE_MAX: u32 = 99;
/// `SorterFilter.MAX_LENGTH`: the longest filter text.
pub const MAX_TEXT: usize = 48;
/// Filters one sorter keeps (upstream has no limit; the menu data must be fixed).
pub const MAX_FILTERS: usize = 16;
/// Filter rows on the screen.
pub const VISIBLE: usize = 4;

/// `EnumColor` in ordinal order: serialized name, display name, RGB.
pub const COLORS: [(&str, &str, u32); 18] = [
    ("black", "Black", 0x404040),
    ("dark_blue", "Blue", 0x366BD0),
    ("dark_green", "Green", 0x59C15F),
    ("dark_aqua", "Cyan", 0x00F3D0),
    ("dark_red", "Dark Red", 0xC9071F),
    ("purple", "Purple", 0xA460D9),
    ("orange", "Orange", 0xFFA160),
    ("gray", "Light Gray", 0xCFCFCF),
    ("dark_gray", "Gray", 0x7A7A7A),
    ("indigo", "Light Blue", 0x559EFF),
    ("bright_green", "Lime", 0x75FF89),
    ("aqua", "Aqua", 0x30FFF9),
    ("red", "Red", 0xFF383C),
    ("pink", "Magenta", 0xD55ECB),
    ("yellow", "Yellow", 0xFFDD4F),
    ("white", "White", 0xFFFFFF),
    ("brown", "Brown", 0xA17649),
    ("bright_pink", "Pink", 0xFFBCC4),
];

/// `TransporterUtils.increment`: none, then the first colour; after the last, none again.
pub fn next_color(c: Option<u8>) -> Option<u8> {
    match c {
        None => Some(0),
        Some(i) if i as usize + 1 >= COLORS.len() => None,
        Some(i) => Some(i + 1),
    }
}

/// `TransporterUtils.decrement`.
pub fn previous_color(c: Option<u8>) -> Option<u8> {
    match c {
        None => Some(COLORS.len() as u8 - 1),
        Some(0) => None,
        Some(i) => Some(i - 1),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `SorterItemStackFilter`: an item id.
    Item,
    /// `SorterTagFilter`: an item tag.
    Tag,
    /// `SorterModIDFilter`: a namespace.
    Mod,
}

impl Kind {
    fn code(self) -> i32 {
        match self {
            Kind::Item => 1,
            Kind::Tag => 2,
            Kind::Mod => 3,
        }
    }
    fn of_code(c: i32) -> Option<Kind> {
        match c {
            1 => Some(Kind::Item),
            2 => Some(Kind::Tag),
            3 => Some(Kind::Mod),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Kind::Item => "Item",
            Kind::Tag => "Tag",
            Kind::Mod => "Mod",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    pub kind: Kind,
    pub text: String,
    /// `BaseFilter.enabled`.
    pub enabled: bool,
    /// `allowDefault`: matching items may still be auto-ejected.
    pub allow_default: bool,
    /// `sizeMode`: send only `min..=max` of a type at a time.
    pub size_mode: bool,
    /// `fuzzyMode` (item filters): ignore the item's components.
    pub fuzzy: bool,
    pub min: u32,
    pub max: u32,
    /// The colour the sent stack gets (none: the sorter's default colour).
    pub color: Option<u8>,
}

impl Filter {
    /// A new filter as upstream's screens start one: enabled, everything else off, no size.
    pub fn new(kind: Kind, text: &str) -> Filter {
        Filter {
            kind,
            text: clean(text),
            enabled: true,
            allow_default: false,
            size_mode: false,
            fuzzy: false,
            min: 0,
            max: 0,
            color: None,
        }
    }

    fn flags(&self) -> i32 {
        self.enabled as i32 | (self.allow_default as i32) << 1 | (self.size_mode as i32) << 2 | (self.fuzzy as i32) << 3
    }

    /// `mapInventory`: how many of a type one send asks for, and the least it sends.
    pub fn amounts(&self, single_item: bool) -> (u32, u32) {
        if self.size_mode && !single_item {
            (self.min, self.max)
        } else {
            (1, if single_item { 1 } else { ABSOLUTE_MAX })
        }
    }
}

/// Filter text: the characters an id or tag may hold, at most `MAX_TEXT`.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':'))
        .take(MAX_TEXT)
        .collect()
}

/// The sorter's own switches (`writeSustainedData`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Settings {
    pub auto_eject: bool,
    pub round_robin: bool,
    pub single_item: bool,
    /// The default colour (`color`).
    pub color: Option<u8>,
}

impl Settings {
    /// One saved int: eject 1, round robin 2, single item 4, colour + 1 from bit 8.
    pub fn to_bits(self) -> i32 {
        self.auto_eject as i32 | (self.round_robin as i32) << 1 | (self.single_item as i32) << 2 | self.color.map_or(0, |c| i32::from(c) + 1) << 8
    }
    pub fn from_bits(b: i32) -> Settings {
        Settings {
            auto_eject: b & 1 != 0,
            round_robin: b & 2 != 0,
            single_item: b & 4 != 0,
            color: u8::try_from((b >> 8) - 1).ok().filter(|c| (*c as usize) < COLORS.len()),
        }
    }
}

// ---- Saving: one string, `kind,text,flags,min,max,color` per filter, joined by `;` ----

pub fn save(filters: &[Filter]) -> String {
    filters
        .iter()
        .map(|f| {
            let color = f.color.map_or(-1, i32::from);
            format!("{},{},{},{},{},{}", f.kind.code(), f.text, f.flags(), f.min, f.max, color)
        })
        .collect::<Vec<_>>()
        .join(";")
}

pub fn load(text: &str) -> Vec<Filter> {
    text.split(';')
        .filter_map(|entry| {
            let p: Vec<&str> = entry.split(',').collect();
            let [kind, body, flags, min, max, color] = p.as_slice() else { return None };
            let flags: i32 = flags.parse().ok()?;
            let color: i32 = color.parse().ok()?;
            Some(Filter {
                kind: Kind::of_code(kind.parse().ok()?)?,
                text: clean(body),
                enabled: flags & 1 != 0,
                allow_default: flags & 2 != 0,
                size_mode: flags & 4 != 0,
                fuzzy: flags & 8 != 0,
                min: min.parse::<u32>().ok()?.min(ABSOLUTE_MAX),
                max: max.parse::<u32>().ok()?.min(ABSOLUTE_MAX),
                color: u8::try_from(color).ok().filter(|c| (*c as usize) < COLORS.len()),
            })
        })
        .filter(|f| !f.text.is_empty())
        .take(MAX_FILTERS)
        .collect()
}

// ---- What to send ----

/// One slot of the inventory behind: its index, item id and count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub index: usize,
    pub item: String,
    pub count: u32,
}

/// One item type a send offers: how many in all, and from which slots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub item: String,
    pub total: u32,
    pub take: Vec<(usize, u32)>,
}

/// `TransitRequest.definedItem(inventory, min, max, finder)`: slots from the last to the first,
/// each matching type gathered up to `max`, then types with fewer than `min` dropped. In the
/// order each type was first met.
pub fn request(slots: &[Slot], min: u32, max: u32, matches: &mut dyn FnMut(&Slot) -> bool) -> Vec<Offer> {
    let mut out: Vec<Offer> = Vec::new();
    for s in slots.iter().rev() {
        if s.count == 0 || !matches(s) {
            continue;
        }
        let i = match out.iter().position(|o| o.item == s.item) {
            Some(i) => i,
            None => {
                out.push(Offer { item: s.item.clone(), total: 0, take: Vec::new() });
                out.len() - 1
            }
        };
        let o = &mut out[i];
        let n = s.count.min(max.saturating_sub(o.total));
        if n > 0 {
            o.total += n;
            o.take.push((s.index, n));
        }
    }
    out.retain(|o| o.total >= min.max(1));
    out
}

/// `strictFinder`: an unfiltered item, for auto-eject: no enabled filter that keeps its items
/// out of the default (`!allowDefault`) takes it.
pub fn unfiltered(filters: &[Filter], matches: &mut dyn FnMut(&Filter) -> bool) -> bool {
    !filters.iter().any(|f| f.enabled && !f.allow_default && matches(f))
}

/// The namespace of an item id (`minecraft` when it has none).
pub fn namespace(item: &str) -> &str {
    item.split_once(':').map_or("minecraft", |(ns, _)| ns)
}

// ---- Menu data: settings, then `VISIBLE` rows of filters ----

pub const DATA_FLAGS: usize = 0;
pub const DATA_COLOR: usize = 1;
pub const DATA_REDSTONE: usize = 2;
pub const DATA_SCROLL: usize = 3;
pub const DATA_COUNT: usize = 4;
pub const DATA_ROWS: usize = 5;
/// Two characters (7 bits each) a slot: fits the 16-bit slots Horizon syncs.
pub const TEXT_SLOTS: usize = MAX_TEXT / 2;
pub const PER_ROW: usize = 5 + TEXT_SLOTS;
pub const DATA_LEN: usize = DATA_ROWS + VISIBLE * PER_ROW;

pub fn pack(text: &str) -> [i32; TEXT_SLOTS] {
    let b: Vec<i32> = text.bytes().filter(|c| c.is_ascii()).map(i32::from).collect();
    std::array::from_fn(|i| b.get(2 * i).copied().unwrap_or(0) | b.get(2 * i + 1).copied().unwrap_or(0) << 7)
}

pub fn unpack(slots: &[i32]) -> String {
    slots
        .iter()
        .flat_map(|v| [(v & 0x7F) as u8, ((v >> 7) & 0x7F) as u8])
        .take_while(|c| *c != 0)
        .map(char::from)
        .collect()
}

pub fn clamp_scroll(scroll: usize, count: usize) -> usize {
    scroll.min(count.saturating_sub(VISIBLE))
}

pub fn menu_data(s: &Settings, filters: &[Filter], scroll: usize, active: bool, redstone: i32) -> Vec<i32> {
    let mut d = vec![0; DATA_LEN];
    d[DATA_FLAGS] = s.auto_eject as i32 | (s.round_robin as i32) << 1 | (s.single_item as i32) << 2 | (active as i32) << 3;
    d[DATA_COLOR] = s.color.map_or(0, |c| i32::from(c) + 1);
    d[DATA_REDSTONE] = redstone;
    d[DATA_SCROLL] = scroll as i32;
    d[DATA_COUNT] = filters.len() as i32;
    for (row, f) in filters.iter().skip(scroll).take(VISIBLE).enumerate() {
        let at = DATA_ROWS + row * PER_ROW;
        d[at] = f.kind.code();
        d[at + 1] = f.flags();
        d[at + 2] = f.color.map_or(0, |c| i32::from(c) + 1);
        d[at + 3] = f.min as i32;
        d[at + 4] = f.max as i32;
        d[at + 5..at + PER_ROW].copy_from_slice(&pack(&f.text));
    }
    d
}

/// A filter row as the screen reads it back from the menu data.
pub fn row_of(data: &[i32], row: usize) -> Option<Filter> {
    let at = DATA_ROWS + row * PER_ROW;
    let get = |i: usize| data.get(at + i).copied().unwrap_or(0);
    let kind = Kind::of_code(get(0))?;
    let flags = get(1);
    Some(Filter {
        kind,
        text: unpack(data.get(at + 5..at + PER_ROW)?),
        enabled: flags & 1 != 0,
        allow_default: flags & 2 != 0,
        size_mode: flags & 4 != 0,
        fuzzy: flags & 8 != 0,
        min: get(3).max(0) as u32,
        max: get(4).max(0) as u32,
        color: u8::try_from(get(2) - 1).ok(),
    })
}

pub fn settings_of(data: &[i32]) -> (Settings, bool) {
    let flags = data.get(DATA_FLAGS).copied().unwrap_or(0);
    let color = data.get(DATA_COLOR).copied().unwrap_or(0);
    (
        Settings {
            auto_eject: flags & 1 != 0,
            round_robin: flags & 2 != 0,
            single_item: flags & 4 != 0,
            color: u8::try_from(color - 1).ok(),
        },
        flags & 8 != 0,
    )
}

// ---- Screen: layout and buttons ----

pub const WIDTH: f32 = 210.0;
pub const HEIGHT: f32 = 260.0;
pub const INVENTORY_X: f32 = 25.0;
pub const INVENTORY_Y: f32 = 176.0;
pub const ROW_X: f32 = 8.0;
pub const ROW_Y: f32 = 18.0;
pub const ROW_STEP: f32 = 26.0;
pub const ROW_W: f32 = 184.0;
pub const ROW_H: f32 = 24.0;
/// Per-row buttons on the row's second line: (x offset, width), by `RowButton` order.
pub const ROW_BUTTONS: [(f32, f32); 10] = [
    (2.0, 18.0),   // On
    (22.0, 10.0),  // colour
    (34.0, 12.0),  // allow default
    (48.0, 12.0),  // size mode
    (62.0, 16.0),  // min
    (80.0, 16.0),  // max
    (98.0, 14.0),  // fuzzy
    (138.0, 10.0), // up
    (150.0, 10.0), // down
    (168.0, 12.0), // delete
];
pub const SCROLL_UP: [f32; 4] = [195.0, 18.0, 9.0, 12.0];
pub const SCROLL_DOWN: [f32; 4] = [195.0, 112.0, 9.0, 12.0];
/// Bottom controls: (rect, global action).
pub const CONTROLS: [([f32; 4], Global); 8] = [
    ([8.0, 126.0, 40.0, 11.0], Global::NewItem),
    ([50.0, 126.0, 40.0, 11.0], Global::NewTag),
    ([92.0, 126.0, 40.0, 11.0], Global::NewMod),
    ([134.0, 126.0, 68.0, 11.0], Global::Redstone),
    ([8.0, 139.0, 56.0, 11.0], Global::AutoEject),
    ([66.0, 139.0, 40.0, 11.0], Global::RoundRobin),
    ([108.0, 139.0, 44.0, 11.0], Global::SingleItem),
    ([154.0, 139.0, 48.0, 11.0], Global::Color),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Global {
    NewItem,
    NewTag,
    NewMod,
    Redstone,
    AutoEject,
    RoundRobin,
    SingleItem,
    /// Left: next colour, right: previous.
    Color,
    ScrollUp,
    ScrollDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowButton {
    /// The label: takes the item on the cursor (item: its id; mod: its namespace; tag: its next tag).
    Label,
    Enabled,
    Color,
    AllowDefault,
    SizeMode,
    Min,
    Max,
    Fuzzy,
    Up,
    Down,
    Delete,
}

const ROW_BUTTON_ORDER: [RowButton; 10] = [
    RowButton::Enabled,
    RowButton::Color,
    RowButton::AllowDefault,
    RowButton::SizeMode,
    RowButton::Min,
    RowButton::Max,
    RowButton::Fuzzy,
    RowButton::Up,
    RowButton::Down,
    RowButton::Delete,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Global(Global, bool),
    /// Visible row, button, right click.
    Row(usize, RowButton, bool),
}

/// Button ids: globals 1..=20 (+100 for a right click), rows 1000 + row * 100 + button * 2 + right.
pub fn id_of(a: Action) -> i32 {
    match a {
        Action::Global(g, right) => {
            let i = [
                Global::NewItem,
                Global::NewTag,
                Global::NewMod,
                Global::Redstone,
                Global::AutoEject,
                Global::RoundRobin,
                Global::SingleItem,
                Global::Color,
                Global::ScrollUp,
                Global::ScrollDown,
            ]
            .iter()
            .position(|x| *x == g)
            .unwrap_or(0) as i32;
            1 + i + if right { 100 } else { 0 }
        }
        Action::Row(row, b, right) => {
            let k = std::iter::once(RowButton::Label).chain(ROW_BUTTON_ORDER).position(|x| x == b).unwrap_or(0) as i32;
            1000 + row as i32 * 100 + k * 2 + right as i32
        }
    }
}

pub fn action_of(id: i32) -> Option<Action> {
    const GLOBALS: [Global; 10] = [
        Global::NewItem,
        Global::NewTag,
        Global::NewMod,
        Global::Redstone,
        Global::AutoEject,
        Global::RoundRobin,
        Global::SingleItem,
        Global::Color,
        Global::ScrollUp,
        Global::ScrollDown,
    ];
    if (1..=10).contains(&id) {
        return Some(Action::Global(GLOBALS[(id - 1) as usize], false));
    }
    if (101..=110).contains(&id) {
        return Some(Action::Global(GLOBALS[(id - 101) as usize], true));
    }
    let r = id - 1000;
    if r < 0 || r >= VISIBLE as i32 * 100 {
        return None;
    }
    let (row, rest) = ((r / 100) as usize, r % 100);
    let b = std::iter::once(RowButton::Label).chain(ROW_BUTTON_ORDER).nth((rest / 2) as usize)?;
    Some(Action::Row(row, b, rest % 2 == 1))
}

fn inside([x, y, w, h]: [f32; 4], [px, py]: [f32; 2]) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

pub fn row_rect(row: usize) -> [f32; 4] {
    [ROW_X, ROW_Y + row as f32 * ROW_STEP, ROW_W, ROW_H]
}

/// A row button's rectangle (screen coordinates).
pub fn row_button_rect(row: usize, b: RowButton) -> [f32; 4] {
    let [x, y, w, _] = row_rect(row);
    match ROW_BUTTON_ORDER.iter().position(|o| *o == b) {
        Some(i) => [x + ROW_BUTTONS[i].0, y + 13.0, ROW_BUTTONS[i].1, 10.0],
        None => [x, y, w, 12.0],
    }
}

pub fn button_at(at: [f32; 2], right: bool) -> Option<i32> {
    for (rect, g) in CONTROLS {
        if inside(rect, at) {
            return Some(id_of(Action::Global(g, right)));
        }
    }
    if inside(SCROLL_UP, at) {
        return Some(id_of(Action::Global(Global::ScrollUp, false)));
    }
    if inside(SCROLL_DOWN, at) {
        return Some(id_of(Action::Global(Global::ScrollDown, false)));
    }
    for row in 0..VISIBLE {
        if !inside(row_rect(row), at) {
            continue;
        }
        for b in std::iter::once(RowButton::Label).chain(ROW_BUTTON_ORDER) {
            if inside(row_button_rect(row, b), at) {
                return Some(id_of(Action::Row(row, b, right)));
            }
        }
    }
    None
}

/// Carries out a button that needs nothing from the world. `text` is the filter text the item
/// on the cursor gives for a `New*` or `Label` action (the host works it out). Whether anything
/// changed.
pub fn apply(filters: &mut Vec<Filter>, s: &mut Settings, scroll: &mut usize, action: Action, text: Option<&str>) -> bool {
    let changed = match action {
        Action::Global(g, right) => match g {
            Global::NewItem | Global::NewTag | Global::NewMod => {
                let kind = match g {
                    Global::NewItem => Kind::Item,
                    Global::NewTag => Kind::Tag,
                    _ => Kind::Mod,
                };
                match text.map(clean).filter(|t| !t.is_empty()) {
                    Some(t) if filters.len() < MAX_FILTERS => {
                        filters.push(Filter::new(kind, &t));
                        *scroll = filters.len().saturating_sub(VISIBLE);
                        true
                    }
                    _ => false,
                }
            }
            Global::AutoEject => {
                s.auto_eject = !s.auto_eject;
                true
            }
            Global::RoundRobin => {
                s.round_robin = !s.round_robin;
                true
            }
            Global::SingleItem => {
                s.single_item = !s.single_item;
                true
            }
            Global::Color => {
                s.color = if right { previous_color(s.color) } else { next_color(s.color) };
                true
            }
            Global::ScrollUp => {
                let old = *scroll;
                *scroll = scroll.saturating_sub(1);
                old != *scroll
            }
            Global::ScrollDown => {
                let old = *scroll;
                *scroll = clamp_scroll(*scroll + 1, filters.len());
                old != *scroll
            }
            // The redstone mode lives with the machines' (`sorters.rs`).
            Global::Redstone => false,
        },
        Action::Row(row, b, right) => {
            let i = *scroll + row;
            if i >= filters.len() {
                return false;
            }
            match b {
                RowButton::Label => match text.map(clean).filter(|t| !t.is_empty()) {
                    Some(t) if t != filters[i].text => {
                        filters[i].text = t;
                        true
                    }
                    _ => false,
                },
                RowButton::Enabled => {
                    filters[i].enabled = !filters[i].enabled;
                    true
                }
                RowButton::Color => {
                    let c = filters[i].color;
                    filters[i].color = if right { previous_color(c) } else { next_color(c) };
                    true
                }
                RowButton::AllowDefault => {
                    filters[i].allow_default = !filters[i].allow_default;
                    true
                }
                RowButton::SizeMode => {
                    let f = &mut filters[i];
                    f.size_mode = !f.size_mode;
                    // Upstream refuses to save a size filter without a valid min/max: start at 1..64.
                    if f.size_mode && f.max == 0 {
                        f.min = 1;
                        f.max = 64;
                    }
                    true
                }
                RowButton::Min | RowButton::Max => {
                    let f = &mut filters[i];
                    let (min, max) = (f.min as i32, f.max as i32);
                    let step = if right { -1 } else { 1 };
                    // `setMinMax`: 0 <= min <= max <= ABSOLUTE_MAX.
                    if b == RowButton::Min {
                        f.min = (min + step).clamp(0, max) as u32;
                    } else {
                        f.max = (max + step).clamp(min, ABSOLUTE_MAX as i32) as u32;
                    }
                    (f.min as i32, f.max as i32) != (min, max)
                }
                RowButton::Fuzzy => {
                    if filters[i].kind != Kind::Item {
                        return false;
                    }
                    filters[i].fuzzy = !filters[i].fuzzy;
                    true
                }
                RowButton::Up => {
                    if i == 0 {
                        return false;
                    }
                    filters.swap(i, i - 1);
                    true
                }
                RowButton::Down => {
                    if i + 1 >= filters.len() {
                        return false;
                    }
                    filters.swap(i, i + 1);
                    true
                }
                RowButton::Delete => {
                    filters.remove(i);
                    *scroll = clamp_scroll(*scroll, filters.len());
                    true
                }
            }
        }
    };
    *scroll = clamp_scroll(*scroll, filters.len());
    changed
}

/// The tag a tag filter's label click picks: the one after `current` among the cursor item's
/// tags (wrapping), or the first.
pub fn next_tag<'a>(tags: &[&'a str], current: Option<&str>) -> Option<&'a str> {
    let i = current.and_then(|c| tags.iter().position(|t| *t == c)).map_or(0, |i| (i + 1) % tags.len().max(1));
    tags.get(i).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(index: usize, item: &str, count: u32) -> Slot {
        Slot { index, item: item.to_owned(), count }
    }

    #[test]
    fn filters_save_and_load() {
        let mut a = Filter::new(Kind::Item, "minecraft:iron_ingot");
        a.size_mode = true;
        a.min = 4;
        a.max = 16;
        a.color = Some(17);
        let mut b = Filter::new(Kind::Tag, "c:ingots/iron");
        b.enabled = false;
        b.allow_default = true;
        let c = Filter::new(Kind::Mod, "mekanism");
        let all = vec![a, b, c];
        assert_eq!(load(&save(&all)), all);
        assert!(load("9,x,1,0,0,-1;1,,1,0,0,-1;garbage").is_empty());
        assert_eq!(Filter::new(Kind::Item, "a,b;c").text, "abc", "separators never get into a text");
    }

    #[test]
    fn settings_round_trip() {
        let s = Settings { auto_eject: true, round_robin: false, single_item: true, color: Some(3) };
        assert_eq!(Settings::from_bits(s.to_bits()), s);
        assert_eq!(Settings::from_bits(0), Settings::default());
    }

    #[test]
    fn colours_cycle_through_none() {
        assert_eq!(next_color(None), Some(0));
        assert_eq!(next_color(Some(17)), None);
        assert_eq!(previous_color(None), Some(17));
        assert_eq!(previous_color(Some(0)), None);
        assert_eq!(COLORS.len(), 18);
    }

    #[test]
    fn requests_gather_from_the_last_slot_and_drop_small_types() {
        let slots = vec![slot(0, "a", 10), slot(1, "b", 3), slot(2, "a", 60), slot(3, "c", 5)];
        // Everything, at most 64 of a type, from the back.
        let all = request(&slots, 1, 64, &mut |_| true);
        assert_eq!(all[0], Offer { item: "c".into(), total: 5, take: vec![(3, 5)] });
        assert_eq!(all[1], Offer { item: "a".into(), total: 64, take: vec![(2, 60), (0, 4)] });
        assert_eq!(all[2].item, "b");
        // Size mode 4..8: "b" (3) is too few.
        let sized = request(&slots, 4, 8, &mut |_| true);
        assert_eq!(sized.iter().map(|o| (o.item.as_str(), o.total)).collect::<Vec<_>>(), vec![("c", 5), ("a", 8)]);
        // A matcher picks types; single item mode asks for one.
        let one = request(&slots, 1, 1, &mut |s| s.item == "a");
        assert_eq!(one, vec![Offer { item: "a".into(), total: 1, take: vec![(2, 1)] }]);
    }

    #[test]
    fn amounts_follow_size_and_single_item() {
        let mut f = Filter::new(Kind::Item, "x");
        assert_eq!(f.amounts(false), (1, ABSOLUTE_MAX));
        assert_eq!(f.amounts(true), (1, 1));
        f.size_mode = true;
        f.min = 4;
        f.max = 16;
        assert_eq!(f.amounts(false), (4, 16));
        assert_eq!(f.amounts(true), (1, 1), "single item overrides size mode");
    }

    #[test]
    fn auto_eject_skips_what_a_strict_filter_takes() {
        let mut keep = Filter::new(Kind::Item, "a");
        let all = |f: &Filter, item: &str| f.text == item;
        assert!(!unfiltered(&[keep.clone()], &mut |f| all(f, "a")));
        assert!(unfiltered(&[keep.clone()], &mut |f| all(f, "b")));
        keep.allow_default = true;
        assert!(unfiltered(&[keep.clone()], &mut |f| all(f, "a")), "allow default lets it through");
        keep.allow_default = false;
        keep.enabled = false;
        assert!(unfiltered(&[keep], &mut |f| all(f, "a")), "a disabled filter takes nothing");
    }

    #[test]
    fn namespaces() {
        assert_eq!(namespace("mekanism:ingot_osmium"), "mekanism");
        assert_eq!(namespace("stone"), "minecraft");
    }

    #[test]
    fn text_packs_two_chars_a_slot_in_16_bits() {
        let t = "mekanismgenerators:advanced_solar_generator_xx";
        let p = pack(t);
        assert!(p.iter().all(|v| (0..=0x3FFF).contains(v)));
        assert_eq!(unpack(&p), t);
        assert_eq!(unpack(&pack("")), "");
    }

    #[test]
    fn menu_data_shows_the_scrolled_rows() {
        let filters: Vec<Filter> = (0..6).map(|i| Filter::new(Kind::Mod, &format!("mod{i}"))).collect();
        let s = Settings { auto_eject: true, round_robin: true, single_item: false, color: Some(2) };
        let d = menu_data(&s, &filters, 2, true, 1);
        assert_eq!(d.len(), DATA_LEN);
        assert_eq!(DATA_LEN, 121, "the menu file's data_slots");
        assert_eq!(settings_of(&d), (s, true));
        assert_eq!(d[DATA_COUNT], 6);
        assert_eq!(row_of(&d, 0).unwrap().text, "mod2");
        assert_eq!(row_of(&d, 3).unwrap().text, "mod5");
        assert!(row_of(&menu_data(&s, &filters[..1], 0, false, 0), 1).is_none());
    }

    #[test]
    fn button_ids_round_trip_and_hit_the_layout() {
        for g in [Global::NewItem, Global::Color, Global::ScrollDown] {
            for right in [false, true] {
                assert_eq!(action_of(id_of(Action::Global(g, right))), Some(Action::Global(g, right)));
            }
        }
        for row in 0..VISIBLE {
            for b in std::iter::once(RowButton::Label).chain(ROW_BUTTON_ORDER) {
                let a = Action::Row(row, b, true);
                assert_eq!(action_of(id_of(a)), Some(a));
                let [x, y, w, h] = row_button_rect(row, b);
                assert_eq!(button_at([x + w / 2.0, y + h / 2.0], true), Some(id_of(a)));
            }
        }
        assert_eq!(button_at([10.0, 130.0], false), Some(id_of(Action::Global(Global::NewItem, false))));
        assert_eq!(action_of(0), None);
        assert_eq!(action_of(99_999), None);
    }

    #[test]
    fn apply_edits_filters() {
        let mut f = Vec::new();
        let mut s = Settings::default();
        let mut scroll = 0;
        assert!(!apply(&mut f, &mut s, &mut scroll, Action::Global(Global::NewItem, false), None), "nothing on the cursor");
        assert!(apply(&mut f, &mut s, &mut scroll, Action::Global(Global::NewItem, false), Some("minecraft:stone")));
        assert!(apply(&mut f, &mut s, &mut scroll, Action::Global(Global::NewMod, false), Some("mekanism")));
        assert_eq!(f[1].kind, Kind::Mod);
        assert!(apply(&mut f, &mut s, &mut scroll, Action::Row(0, RowButton::SizeMode, false), None));
        assert_eq!((f[0].min, f[0].max), (1, 64));
        assert!(apply(&mut f, &mut s, &mut scroll, Action::Row(0, RowButton::Min, true), None));
        assert_eq!(f[0].min, 0);
        assert!(!apply(&mut f, &mut s, &mut scroll, Action::Row(0, RowButton::Min, true), None), "min stays at 0");
        assert!(!apply(&mut f, &mut s, &mut scroll, Action::Row(1, RowButton::Fuzzy, false), None), "fuzzy is for items");
        assert!(apply(&mut f, &mut s, &mut scroll, Action::Row(1, RowButton::Up, false), None));
        assert_eq!(f[0].kind, Kind::Mod);
        assert!(apply(&mut f, &mut s, &mut scroll, Action::Row(0, RowButton::Delete, false), None));
        assert_eq!(f.len(), 1);
        assert!(!apply(&mut f, &mut s, &mut scroll, Action::Row(3, RowButton::Enabled, false), None), "no such row");
        assert!(apply(&mut f, &mut s, &mut scroll, Action::Global(Global::Color, true), None));
        assert_eq!(s.color, Some(17));
    }

    #[test]
    fn tags_cycle_on_label_clicks() {
        let tags = ["c:ingots", "c:ingots/iron", "minecraft:beacon_payment_items"];
        assert_eq!(next_tag(&tags, None), Some("c:ingots"));
        assert_eq!(next_tag(&tags, Some("c:ingots")), Some("c:ingots/iron"));
        assert_eq!(next_tag(&tags, Some("minecraft:beacon_payment_items")), Some("c:ingots"));
        assert_eq!(next_tag(&tags, Some("other")), Some("c:ingots"));
        assert_eq!(next_tag(&[], None), None);
    }
}
