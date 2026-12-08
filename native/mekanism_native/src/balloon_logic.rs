//! Mekanism Additions' balloon, Horizon-free: colours, sizes, spawn positions and the per-tick motion rules.
//!
//! Upstream: `src/additions/java/mekanism/additions/common/entity/EntityBalloon.java` (motion, latching,
//! offsets), `item/ItemBalloon.java` (where a balloon is placed), `registries/AdditionsEntityTypes.java`
//! (`BALLOON`: `MobCategory.MISC`, `sized(0.4F, 0.45F)`), colours from the datagen item definitions
//! `assets/mekanismadditions/items/<color>_balloon.json` (constant tint = `EnumColor.getPackedColor`).
//! The host glue is `balloon.rs`; the tests run in `logic/energy`.

/// The entity type id (`AdditionsEntityTypes.BALLOON`).
pub const ENTITY: &str = "mekanismadditions:balloon";
/// `EntityType.Builder.sized(0.4F, 0.45F)`.
pub const WIDTH: f64 = 0.4;
pub const HEIGHT: f64 = 0.45;
/// `EntityBalloon.OFFSET`: the bounding box sits this far above the position (minus a negative).
pub const OFFSET: f64 = -0.275;
/// `Mth.EPSILON`.
const EPSILON: f64 = 1.0e-5;

/// Every balloon colour: the item id's colour prefix (`EnumColor.getRegistryPrefix`) and its ARGB tint.
pub const COLORS: [(&str, u32); 18] = [
    ("aqua", 0xFF30FFF9),
    ("black", 0xFF404040),
    ("blue", 0xFF366BD0),
    ("brown", 0xFFA17649),
    ("cyan", 0xFF00F3D0),
    ("dark_red", 0xFFC9071F),
    ("gray", 0xFF7A7A7A),
    ("green", 0xFF59C15F),
    ("light_blue", 0xFF559EFF),
    ("light_gray", 0xFFCFCFCF),
    ("lime", 0xFF75FF89),
    ("magenta", 0xFFD55ECB),
    ("orange", 0xFFFFA160),
    ("pink", 0xFFFFBCC4),
    ("purple", 0xFFA460D9),
    ("red", 0xFFFF383C),
    ("white", 0xFFFFFFFF),
    ("yellow", 0xFFFFDD4F),
];
/// `EntityBalloon.DEFAULT_COLOR` (`EnumColor.DARK_BLUE`, registry prefix `blue`).
pub const DEFAULT_COLOR: usize = 2;

/// The colour index of a balloon item id (`mekanismadditions:<color>_balloon`).
pub fn color_of_item(id: &str) -> Option<usize> {
    let color = id.strip_prefix("mekanismadditions:")?.strip_suffix("_balloon")?;
    COLORS.iter().position(|(c, _)| *c == color)
}

/// The item id of colour `index` (`getPickResult`), the default colour for an unknown index.
pub fn item_of_color(index: usize) -> String {
    format!("mekanismadditions:{}_balloon", COLORS.get(index).unwrap_or(&COLORS[DEFAULT_COLOR]).0)
}

/// The ARGB tint of colour `index`.
pub fn tint(index: usize) -> u32 {
    COLORS.get(index).unwrap_or(&COLORS[DEFAULT_COLOR]).1
}

/// What a balloon hangs on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Latch {
    /// Free: it rises.
    None,
    /// `LATCHED_POS`: a block (upstream: the fence or block it was put on); it stays put.
    Block([i32; 3]),
    /// `LATCHED_ENTITY`: a living entity, by UUID (`EntityReference`); it follows that entity.
    Entity(u128),
}

/// `ItemBalloon.use`: a free balloon beside the player's hand. `body_yaw` is `yBodyRot` in degrees.
/// The shift `(right ? -0.4 : 0.4, 0, 0.3)` is turned by `-yBodyRot`, then `create(world, x - 0.5,
/// y - 1.25, z - 0.5)` adds `(0.5, 3, 0.5)`.
pub fn free_spawn(player: [f64; 3], body_yaw: f32, right_hand: bool) -> [f64; 3] {
    let (x, z) = (if right_hand { -0.4 } else { 0.4 }, 0.3);
    // `Vec3.yRot(a)`: x' = x cos a + z sin a, z' = z cos a - x sin a, with a = -yBodyRot in radians.
    let a = -(body_yaw as f64).to_radians();
    let (s, c) = (a.sin(), a.cos());
    let shift = [x * c + z * s, 0.0, z * c - x * s];
    [player[0] + shift[0], player[1] - 1.25 + 3.0, player[2] + shift[2]]
}

/// `EntityBalloon.create(Level, BlockPos, EnumColor)`: centred 1.8 above the block's bottom.
pub fn block_spawn(pos: [i32; 3]) -> [f64; 3] {
    [pos[0] as f64 + 0.5, pos[1] as f64 + 1.8, pos[2] as f64 + 0.5]
}

/// `EntityBalloon.create(LivingEntity, EnumColor)`: 1.7 above the entity's head.
pub fn entity_spawn(entity: [f64; 3], entity_height: f64) -> [f64; 3] {
    [entity[0], entity[1] + entity_height + 1.7, entity[2]]
}

/// `getAddedHeight`: how far above a latched entity's feet the balloon floats.
pub fn added_height(entity_height: f64) -> f64 {
    entity_height + 0.8
}

/// The box `ItemBalloon.interactLivingEntity` searches for a balloon already on the entity.
pub fn latched_search_box(entity: [f64; 3], entity_height: f64) -> [[f64; 3]; 2] {
    [
        [entity[0] - 0.2, entity[1] - 0.5, entity[2] - 0.2],
        [entity[0] + 0.2, entity[1] + entity_height + 4.0, entity[2] + 0.2],
    ]
}

/// The free balloon's tick (`tick`, last branch): the motion it moves by this tick, and the one it
/// keeps for the next. `y = min(y * 1.02, 0.2)`, move; then `x, z *= 0.98` (`* 0.7` more on the ground)
/// and `y` set to 0 by `multiply(0.98, 0, 0.98)`, so `y` is 0.04 again (`if (motion.y() == 0)`).
/// `blocked_y` says the move was stopped vertically (the motion's `y` after `move` is 0).
pub fn free_motion(motion: [f64; 3], on_ground: bool) -> ([f64; 3], [f64; 3]) {
    let moved = [motion[0], (motion[1] * 1.02).min(0.2), motion[2]];
    let ground = if on_ground { 0.7 } else { 1.0 };
    let kept = [moved[0] * 0.98 * ground, 0.04, moved[2] * 0.98 * ground];
    (moved, kept)
}

/// `getTargetElevation`'s result for the first non-air block below the entity whose collision top is
/// `top` blocks above its own bottom `y` (`posi.getY() + stateOffset + 1`).
pub fn target_elevation(block_y: i32, collision_top: f64) -> f64 {
    block_y as f64 + collision_top + 1.0
}

/// The latched entity's new vertical motion (`tick`, latched-entity branch, not flying): pushed up
/// below the target (`max(0.04, y * 1.015)`), down above it (`min(-0.04, y * 1.015)`), else 0.
pub fn lift(entity_y: f64, motion_y: f64, target: f64) -> f64 {
    if entity_y - EPSILON < target {
        (0.04f64).max(motion_y * 1.015)
    } else if entity_y - 0.1 > target {
        (-0.04f64).min(motion_y * 1.015)
    } else {
        0.0
    }
}

/// The balloon's bounding box at `pos` (`makeBoundingBox`, raised by `-OFFSET`).
pub fn bounding_box(pos: [f64; 3]) -> [[f64; 3]; 2] {
    let h = WIDTH / 2.0;
    [[pos[0] - h, pos[1] - OFFSET, pos[2] - h], [pos[0] + h, pos[1] + HEIGHT - OFFSET, pos[2] + h]]
}

/// The pop particles' offsets (`pop`: ten `DustParticleOptions(color, 1)` at the box centre plus
/// `0.6 * random - 0.3` per axis), from thirty uniform `[0, 1)` draws.
pub fn pop_offsets(rolls: &[f32; 30]) -> [[f64; 3]; 10] {
    let mut out = [[0.0; 3]; 10];
    for (i, o) in out.iter_mut().enumerate() {
        for (a, v) in o.iter_mut().enumerate() {
            *v = 0.6 * rolls[i * 3 + a] as f64 - 0.3;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_match_items() {
        assert_eq!(color_of_item("mekanismadditions:red_balloon"), Some(15));
        assert_eq!(color_of_item("mekanismadditions:light_gray_balloon"), Some(9));
        assert_eq!(color_of_item("mekanismadditions:red_plastic"), None);
        assert_eq!(item_of_color(DEFAULT_COLOR), "mekanismadditions:blue_balloon");
        assert_eq!(tint(DEFAULT_COLOR), 0xFF366BD0);
        assert_eq!(item_of_color(99), "mekanismadditions:blue_balloon");
    }

    #[test]
    fn spawn_positions() {
        // Facing south (yaw 0): the right hand's shift is (-0.4, 0, 0.3).
        let p = free_spawn([10.0, 64.0, 10.0], 0.0, true);
        assert!((p[0] - 9.6).abs() < 1e-9 && (p[1] - 65.75).abs() < 1e-9 && (p[2] - 10.3).abs() < 1e-9);
        // Facing west (yaw 90): (x, z) = (-0.4, 0.3) turned by -90 degrees.
        let p = free_spawn([0.0, 0.0, 0.0], 90.0, true);
        assert!((p[0] + 0.3).abs() < 1e-9 && (p[2] + 0.4).abs() < 1e-9, "{p:?}");
        assert_eq!(block_spawn([1, 2, 3]), [1.5, 3.8, 3.5]);
        assert_eq!(entity_spawn([0.0, 0.0, 0.0], 1.8), [0.0, 3.5, 0.0]);
    }

    #[test]
    fn free_balloon_rises_slowly() {
        let (moved, kept) = free_motion([0.0, 0.04, 0.0], false);
        assert!((moved[1] - 0.0408).abs() < 1e-12);
        assert_eq!(kept[1], 0.04);
        let (moved, _) = free_motion([0.0, 1.0, 0.0], false);
        assert_eq!(moved[1], 0.2);
        let (_, kept) = free_motion([1.0, 0.04, 1.0], true);
        assert!((kept[0] - 0.98 * 0.7).abs() < 1e-12);
    }

    #[test]
    fn lift_moves_toward_target() {
        assert_eq!(lift(60.0, 0.0, 65.0), 0.04);
        assert_eq!(lift(60.0, 0.1, 65.0), 0.1 * 1.015);
        assert_eq!(lift(70.0, 0.0, 65.0), -0.04);
        assert_eq!(lift(65.05, -0.2, 65.0), 0.0);
        assert_eq!(target_elevation(63, 1.0), 65.0);
    }

    #[test]
    fn box_is_raised_by_offset() {
        let b = bounding_box([0.0, 0.0, 0.0]);
        assert!((b[0][1] - 0.275).abs() < 1e-12 && (b[1][1] - 0.725).abs() < 1e-12);
        let o = pop_offsets(&[0.5; 30]);
        assert!(o.iter().flatten().all(|v| v.abs() < 1e-6));
    }
}
