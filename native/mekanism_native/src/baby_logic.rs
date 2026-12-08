//! Mekanism Additions' baby mobs, Horizon-free: the upstream values, kept ready for when Horizon can
//! declare a mob type of a vanilla monster's class. **Not registered**: no entity type, spawn or egg
//! uses this yet (docs/sessions/w6-additions-fold.md, docs/HORIZON_REQUESTS.md request 5).
//!
//! Upstream: `src/additions/java/mekanism/additions/common/entity/baby/BabyType.java` (types, armour),
//! `registries/AdditionsEntityTypes.java` (`baby(...)` dimensions, `setupBabyModifiers`),
//! `entity/baby/EntityBaby*.java` (`xpReward * 2.5`, the creeper's half blast),
//! `config/AdditionsConfig.java` (`SpawnConfig` defaults) and
//! `world/modifier/BabyEntitySpawnBiomeModifier.java` (spawns as a share of the adult's).

/// A baby type: its id path, the adult's id, whether it may spawn with armour (`BabyType.hasArmor`),
/// and the height scale of `baby(factory, parent, heightScale, eyeHeightScale)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Baby {
    pub id: &'static str,
    pub parent: &'static str,
    pub has_armor: bool,
    pub height_scale: f64,
    pub eye_height_scale: f64,
}

/// `BabyType.VALUES`, in upstream's order.
pub const BABIES: [Baby; 7] = [
    Baby { id: "baby_bogged", parent: "minecraft:bogged", has_armor: true, height_scale: 0.5, eye_height_scale: 0.815 },
    Baby { id: "baby_creeper", parent: "minecraft:creeper", has_armor: false, height_scale: 0.6, eye_height_scale: 0.9 },
    Baby { id: "baby_enderman", parent: "minecraft:enderman", has_armor: false, height_scale: 0.625, eye_height_scale: 0.88 },
    Baby { id: "baby_parched", parent: "minecraft:parched", has_armor: true, height_scale: 0.5, eye_height_scale: 0.815 },
    Baby { id: "baby_skeleton", parent: "minecraft:skeleton", has_armor: true, height_scale: 0.5, eye_height_scale: 0.815 },
    Baby { id: "baby_stray", parent: "minecraft:stray", has_armor: true, height_scale: 0.5, eye_height_scale: 0.815 },
    Baby { id: "baby_wither_skeleton", parent: "minecraft:wither_skeleton", has_armor: false, height_scale: 0.5, eye_height_scale: 0.815 },
];

/// `baby(...)`: `widthScale = 0.817F`.
pub const WIDTH_SCALE: f64 = 0.817;
/// `BABY_SPEED_NERF_MODIFIER` (`ADD_MULTIPLIED_BASE`), `BABY_HEALTH_NERF_MODIFIER` and
/// `BABY_ATTACK_NERF_MODIFIER` (`ADD_MULTIPLIED_TOTAL`).
pub const SPEED_MODIFIER: f64 = -0.5;
pub const HEALTH_MODIFIER: f64 = -0.5;
pub const ATTACK_MODIFIER: f64 = -0.75;
/// `xpReward = (int) (xpReward * 2.5)`.
pub fn xp_reward(adult: i32) -> i32 {
    (adult as f64 * 2.5) as i32
}
/// `EntityBabyCreeper.explodeCreeper`: half the blast radius unless charged.
pub fn creeper_blast(radius: f32, powered: bool) -> f32 {
    radius * if powered { 1.0 } else { 0.5 }
}
/// `AdditionsConfig.babyArrowDamageMultiplier` default.
pub const ARROW_DAMAGE_MULTIPLIER: f64 = 0.25;
/// `SpawnConfig` defaults: `weightPercentage` 0.05, `sizePercentage` 0.5, `spawnCostPerEntityPercentage` 1,
/// `maxSpawnCostPercentage` 1, `shouldSpawn` true.
pub const WEIGHT_PERCENTAGE: f64 = 0.05;
pub const SIZE_PERCENTAGE: f64 = 0.5;
pub const SPAWN_COST_PERCENTAGE: f64 = 1.0;
pub const MAX_SPAWN_COST_PERCENTAGE: f64 = 1.0;

/// The baby's box from the adult's (`parent.getDimensions().scale(widthScale, heightScale)`).
pub fn dimensions(baby: &Baby, adult: [f64; 2]) -> [f64; 2] {
    [adult[0] * WIDTH_SCALE, adult[1] * baby.height_scale]
}

/// `SpawnConfig.getSpawner`: the baby's spawn entry from one of the adult's monster entries
/// (weight, min count, max count): `ceil(weight * 0.05)`, the group size scaled by 0.5
/// (`world/ScaledIntProvider.scaleValue`: `Mth.ceil(value * scale)`, 0 for a scale of 0).
pub fn spawner(weight: i32, min: i32, max: i32) -> (i32, i32, i32) {
    let w = (weight as f64 * WEIGHT_PERCENTAGE).ceil() as i32;
    let scale = |v: i32| (v as f64 * SIZE_PERCENTAGE).ceil() as i32;
    (w, scale(min), scale(max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!(BABIES.len(), 7);
        assert!(BABIES.iter().all(|b| b.id == format!("baby_{}", b.parent.trim_start_matches("minecraft:"))));
        let d = dimensions(&BABIES[4], [0.6, 1.99]);
        assert!((d[0] - 0.4902).abs() < 1e-9 && (d[1] - 0.995).abs() < 1e-9);
        assert_eq!(xp_reward(5), 12);
        assert_eq!(creeper_blast(3.0, false), 1.5);
        assert_eq!(spawner(100, 4, 4), (5, 2, 2));
        assert_eq!(spawner(1, 1, 3), (1, 1, 2));
    }
}
