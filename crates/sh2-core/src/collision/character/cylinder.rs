//! Character collision cylinder representation matching PS2 `clCharaList` (`clSetCharaHitColumn`).

use glam::Vec3;

use super::{
    CharacterId, CollisionColumn, JAMES_HIT_RADIUS, JAMES_MOVE_RADIUS, MARIA_HIT_RADIUS,
    MARIA_MOVE_RADIUS, PLAYER_HIT_COL_HEIGHT, PLAYER_MOVE_COL_HEIGHT,
    PLAYER_MOVE_COL_Y_BOTTOM_OFFSET,
};

/// Character collision cylinder representation matching PS2 `clCharaList` (`clSetCharaHitColumn`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharacterCylinder {
    pub id: CharacterId,
    /// Character feet position `(x, y, z)` in world mm (`+Y` down).
    pub position: Vec3,
    /// Previous-frame feet position (`chara + 0xe0`) used by `clSetCharaHitColumn` (`0x001325e0`)
    /// to compute `move_vec = position - prev_position` inside `clCollectCharaALL` (`0x00132e20`).
    pub prev_position: Vec3,
    /// Movement collision radius in world mm (James `175.0`, Maria `150.0`).
    pub radius: f32,
    /// Movement collision height in world mm (James `800.0`, `[-50..-850]`).
    pub height: f32,
    /// Vertical bottom offset relative to `position.y` (`-50.0` for James/Maria `move_col`).
    pub y_bottom_offset: f32,
    /// Combat hitbox radius in world mm (`hit_col`, James `150.0`, Maria `125.00001`).
    pub hit_radius: f32,
    /// Combat hitbox height in world mm (`hit_col`, James/Maria `900.0`, `[0..-900]`).
    pub hit_height: f32,
    /// Legacy floating-point mass field (preserved for callers; mapped to discrete `weight`).
    pub mass: f32,
    /// Discrete PS2 collision push weight (`_CL_HITPOLY_COLUMN.weight` at `+0x04`).
    /// Used with `clCollectCharaALL` weight-diff table `[1.0, 0.98, 0.94, 0.90, 0.86]`.
    pub weight: i32,
    /// Character type (`chara + 0x170`; `1` = player, `2` = enemy/NPC, `clMakeWallHitCollectVector` `0x001341a0`).
    pub chara_type: i32,
    /// Post-flag freefall pushback clamp counter (`chara + 0x104` / `sh2pc +0xf0`, `clMakeWallHitCollectVector` `0x001341a0`).
    pub post_flag_timer: i32,
    pub active: bool,
}

impl CharacterCylinder {
    /// Constructs a new character cylinder with authentic default `y_bottom_offset = -50.0`
    /// and `hit_radius = radius`.
    ///
    /// Legacy adapter: maps floating-point `mass` into the discrete PS2 `weight` tier (`1..=4`,
    /// where `<= 1.0` -> `1`, `<= 2.0` -> `2`, `<= 5.0` -> `3`, `> 5.0` -> `4`) for callers that
    /// have not migrated to explicit [`Self::with_weight`].
    pub const fn new(id: CharacterId, position: Vec3, radius: f32, height: f32, mass: f32) -> Self {
        let weight = if mass <= 1.0 {
            1
        } else if mass <= 2.0 {
            2
        } else if mass <= 5.0 {
            3
        } else {
            4
        };
        Self {
            id,
            position,
            prev_position: position,
            radius,
            height,
            y_bottom_offset: PLAYER_MOVE_COL_Y_BOTTOM_OFFSET,
            hit_radius: radius,
            hit_height: height,
            mass,
            weight,
            chara_type: 1,
            post_flag_timer: 0,
            active: true,
        }
    }

    /// Sets the explicit discrete PS2 `_CL_HITPOLY_COLUMN.weight` (`+0x04`) tier used by
    /// `clCollectCharaALL` (`0x00132e20`).
    #[inline]
    pub const fn with_weight(mut self, weight: i32) -> Self {
        self.weight = weight;
        self
    }

    /// Sets the character type (`chara + 0x170`: `1` = player, `2` = enemy/NPC).
    #[inline]
    pub const fn with_chara_type(mut self, chara_type: i32) -> Self {
        self.chara_type = chara_type;
        self
    }

    /// Sets the freefall post-flag timer (`chara + 0x104` / `sh2pc +0xf0`).
    #[inline]
    pub const fn with_post_flag_timer(mut self, post_flag_timer: i32) -> Self {
        self.post_flag_timer = post_flag_timer;
        self
    }

    /// Sets the previous-frame position (`chara + 0xe0`) for `move_vec` integration.
    #[inline]
    pub const fn with_prev_position(mut self, prev_position: Vec3) -> Self {
        self.prev_position = prev_position;
        self
    }

    /// Constructs James's authentic dual-cylinder registration (`175mm / 800mm` move, `150mm / 900mm` hit).
    pub const fn james(id: CharacterId, position: Vec3) -> Self {
        Self {
            id,
            position,
            prev_position: position,
            radius: JAMES_MOVE_RADIUS,
            height: PLAYER_MOVE_COL_HEIGHT,
            y_bottom_offset: PLAYER_MOVE_COL_Y_BOTTOM_OFFSET,
            hit_radius: JAMES_HIT_RADIUS,
            hit_height: PLAYER_HIT_COL_HEIGHT,
            mass: 1.0,
            weight: 1,
            chara_type: 1,
            post_flag_timer: 0,
            active: true,
        }
    }

    /// Constructs playable Maria's authentic dual-cylinder registration (`150mm / 800mm` move, `125mm / 900mm` hit).
    pub const fn maria(id: CharacterId, position: Vec3) -> Self {
        Self {
            id,
            position,
            prev_position: position,
            radius: MARIA_MOVE_RADIUS,
            height: PLAYER_MOVE_COL_HEIGHT,
            y_bottom_offset: PLAYER_MOVE_COL_Y_BOTTOM_OFFSET,
            hit_radius: MARIA_HIT_RADIUS,
            hit_height: PLAYER_HIT_COL_HEIGHT,
            mass: 1.0,
            weight: 1,
            chara_type: 1,
            post_flag_timer: 0,
            active: true,
        }
    }

    /// Returns the active movement [`CollisionColumn`] (`move_col`).
    #[inline]
    pub fn move_column(&self) -> CollisionColumn {
        let y_bottom = self.position.y + self.y_bottom_offset;
        let y_top = y_bottom - self.height;
        CollisionColumn {
            center_x: self.position.x,
            y_bottom,
            center_z: self.position.z,
            y_top,
            radius: self.radius,
            weight: self.weight,
            active: self.active && self.radius > 0.0,
        }
    }

    /// Returns the active combat hitbox [`CollisionColumn`] (`hit_col`).
    #[inline]
    pub fn hit_column(&self) -> CollisionColumn {
        CollisionColumn {
            center_x: self.position.x,
            y_bottom: self.position.y,
            center_z: self.position.z,
            y_top: self.position.y - self.hit_height,
            radius: self.hit_radius,
            weight: self.weight,
            active: self.active && self.hit_radius > 0.0,
        }
    }

    /// Check if two cylinders overlap along the vertical axis (world `+Y` pointing downward).
    #[inline]
    pub fn overlaps_vertical(&self, other: &Self) -> bool {
        let a = self.move_column();
        let b = other.move_column();
        a.y_bottom >= b.y_top && b.y_bottom >= a.y_top
    }

    /// Resolve mutual 2D circle-circle separation using `clCheckSubColumnToColumn` (`0x00131f90`).
    ///
    /// Returns `(delta_a, delta_b)` movement adjustments.
    pub fn resolve_separation(&self, other: &Self) -> (Vec3, Vec3) {
        if !self.active || !other.active || !self.overlaps_vertical(other) {
            return (Vec3::ZERO, Vec3::ZERO);
        }

        let dx = other.position.x - self.position.x;
        let dz = other.position.z - self.position.z;
        let dist_sq = dx * dx + dz * dz;
        let min_dist = self.radius + other.radius;

        if dist_sq >= min_dist * min_dist {
            return (Vec3::ZERO, Vec3::ZERO);
        }
        if dist_sq < 1e-6 {
            let half_pen = min_dist * 0.5;
            return (
                Vec3::new(-half_pen, 0.0, 0.0),
                Vec3::new(half_pen, 0.0, 0.0),
            );
        }

        let dist = dist_sq.sqrt();
        let penetration = (min_dist - dist) + 1.0;
        let nx = dx / dist;
        let nz = dz / dist;

        let total_mass = self.mass + other.mass;
        let weight_a = if total_mass > 0.0 {
            other.mass / total_mass
        } else {
            0.5
        };
        let weight_b = if total_mass > 0.0 {
            self.mass / total_mass
        } else {
            0.5
        };

        let delta_a = Vec3::new(
            -nx * penetration * weight_a,
            0.0,
            -nz * penetration * weight_a,
        );
        let delta_b = Vec3::new(
            nx * penetration * weight_b,
            0.0,
            nz * penetration * weight_b,
        );

        (delta_a, delta_b)
    }
}
