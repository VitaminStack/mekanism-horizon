//! Mekanism Tools' spawn equipment for mobs (`MobEquipmentHelper.onLivingSpecialSpawn`), Horizon-free.
//!
//! Upstream: `src/tools/java/mekanism/tools/common/MobEquipmentHelper.java`, defaults from
//! `config/ToolsConfig.java` (`armorSpawnChance.general` 0.1, `weapon` 0.01, `weaponHard` 0.05; per
//! material `canSpawnWeapon` true, `sharpWeaponWeight` 0.33, `swordChance` 0.5, every piece chance 1,
//! `multiplePieceChance` 0.25, `multiplePieceChanceHard` 0.1). The rolls are drawn in upstream's order
//! from `rolls`; the caller supplies them. Enchanting (`weaponEnchantmentChance`,
//! `armorEnchantmentChance`) is not ported: Horizon has no `EnchantmentHelper.enchantItemFromProvider`.

/// `armorSpawnChance`.
pub const ARMOR_CHANCE: f32 = 0.1;
/// `weaponSpawnChance` / `weaponSpawnChanceHard`.
pub const WEAPON_CHANCE: f32 = 0.01;
pub const WEAPON_CHANCE_HARD: f32 = 0.05;
const SHARP_WEAPON_WEIGHT: f32 = 0.33;
const SWORD_CHANCE: f32 = 0.5;
const PIECE_CHANCE: f32 = 1.0;
const MULTIPLE_PIECE_CHANCE: f32 = 0.25;
const MULTIPLE_PIECE_CHANCE_HARD: f32 = 0.1;

/// `getGearType(int)`: index 0 is Refined Glowstone, the only one a piglin gets.
pub const MATERIALS: [&str; 6] = ["refined_glowstone", "lapis_lazuli", "refined_obsidian", "steel", "bronze", "osmium"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `Zombie` but not `Drowned` or `ZombifiedPiglin`: armour and weapons.
    Zombie,
    /// `AbstractSkeleton` but not `WitherSkeleton`: armour only.
    Skeleton,
    /// `Piglin`: armour only, always Refined Glowstone.
    Piglin,
}

/// The vanilla 26.3 types of each class (mod types are not known here).
pub fn kind(entity_type: &str) -> Option<Kind> {
    Some(match entity_type {
        "minecraft:zombie" | "minecraft:husk" | "minecraft:zombie_villager" => Kind::Zombie,
        "minecraft:skeleton" | "minecraft:stray" | "minecraft:bogged" | "minecraft:parched" => Kind::Skeleton,
        "minecraft:piglin" => Kind::Piglin,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    MainHand,
    Feet,
    Legs,
    Chest,
    Head,
}

/// What to put where: `(slot, "mekanismtools:<item>")`, each only if the slot is empty
/// (`setStackIfEmpty`).
pub fn roll(kind: Kind, hard: bool, special_multiplier: f32, mut next: impl FnMut() -> f32) -> Vec<(Slot, String)> {
    let mut out = Vec::new();
    let mut material = None;
    let gear_type = |next: &mut dyn FnMut() -> f32| -> &'static str {
        if kind == Kind::Piglin { MATERIALS[0] } else { MATERIALS[((next() * 6.0) as usize).min(5)] }
    };
    if next() < ARMOR_CHANCE * special_multiplier {
        let m = gear_type(&mut next);
        material = Some(m);
        let stop = if hard { MULTIPLE_PIECE_CHANCE_HARD } else { MULTIPLE_PIECE_CHANCE };
        for (slot, piece) in [(Slot::Feet, "boots"), (Slot::Legs, "leggings"), (Slot::Chest, "chestplate"), (Slot::Head, "helmet")] {
            if next() < PIECE_CHANCE {
                out.push((slot, format!("mekanismtools:{m}_{piece}")));
                if slot != Slot::Head && next() < stop {
                    break;
                }
            }
        }
    }
    if kind == Kind::Zombie && next() < if hard { WEAPON_CHANCE_HARD } else { WEAPON_CHANCE } {
        let m = material.unwrap_or_else(|| gear_type(&mut next));
        let weapon = if next() < SHARP_WEAPON_WEIGHT {
            if next() < SWORD_CHANCE { "sword" } else { "spear" }
        } else {
            "shovel"
        };
        out.push((Slot::MainHand, format!("mekanismtools:{m}_{weapon}")));
    }
    out
}

/// A splitmix64 stream seeded by the spawn's inputs and a copy of the level random's state: the
/// hook's listeners must be pure functions of their inputs (they run on replayed ticks), so the
/// level's random is read, never drawn.
pub fn rolls(seed: u64) -> impl FnMut() -> f32 {
    let mut state = seed;
    move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// FNV-1a over the spawn's inputs.
pub fn seed(parts: &[&[u8]]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for p in parts {
        for b in *p {
            h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seq(v: &[f32]) -> impl FnMut() -> f32 + '_ {
        let mut i = 0;
        move || {
            i += 1;
            v.get(i - 1).copied().unwrap_or(0.99)
        }
    }

    #[test]
    fn no_roll_no_gear() {
        assert!(roll(Kind::Zombie, false, 1.0, seq(&[0.5, 0.5])).is_empty());
    }

    #[test]
    fn armour_stops_after_boots_on_stop_roll() {
        // armour 0.05 < 0.1, type 0.6 -> index 3 steel, boots piece 0.0, stop 0.1 < 0.25.
        let got = roll(Kind::Skeleton, false, 1.0, seq(&[0.05, 0.6, 0.0, 0.1]));
        assert_eq!(got, vec![(Slot::Feet, "mekanismtools:steel_boots".to_string())]);
    }

    #[test]
    fn full_set_and_weapon_share_material() {
        // armour, type 0.2 -> lapis, then 4 pieces each followed by a failed stop roll (not after the helmet),
        // weapon 0.001 < 0.01, sharp 0.1, sword 0.9 -> spear.
        let got = roll(Kind::Zombie, false, 1.0, seq(&[0.0, 0.2, 0.0, 0.9, 0.0, 0.9, 0.0, 0.9, 0.0, 0.001, 0.1, 0.9]));
        assert_eq!(got.len(), 5);
        assert_eq!(got[3], (Slot::Head, "mekanismtools:lapis_lazuli_helmet".to_string()));
        assert_eq!(got[4], (Slot::MainHand, "mekanismtools:lapis_lazuli_spear".to_string()));
    }

    #[test]
    fn piglin_is_glowstone_and_unarmed() {
        let got = roll(Kind::Piglin, true, 1.0, seq(&[0.0, 0.0, 0.0]));
        assert_eq!(got[0].1, "mekanismtools:refined_glowstone_boots");
        assert!(got.iter().all(|(s, _)| *s != Slot::MainHand));
    }

    #[test]
    fn rolls_are_in_unit_range() {
        let mut r = rolls(seed(&[b"minecraft:zombie", &1.5f64.to_le_bytes()]));
        for _ in 0..1000 {
            let v = r();
            assert!((0.0..1.0).contains(&v));
        }
    }
}
