//! Coupled multi-character & `.cld` wall separation solver for [`CombatArena`].
//!
//! Reuses the exact 5-iteration PS2 solver [`cl_collect_chara_all`] (`SLUS_202.28` `0x00132e20`
//! / `sh2pc.exe` `0x00526280`) with stack-allocated `[CharaCollectEntry; 32]`, interleaving
//! [`CollisionWorld::check_bg_to_chara`] before and after every character-to-character pass so
//! heavy bosses (e.g. `AbstractDaddy` in `ps97`) can never push James out of `.cld` room walls.

use super::*;
use crate::ai::EnemyActor;
use crate::collision::character::{
    CollisionColumn, PLAYER_MOVE_COL_Y_BOTTOM_OFFSET, PLAYER_MOVE_COL_Y_TOP_OFFSET,
};
use crate::collision::solver::{
    cl_collect_chara_all, sh_atan2, CharaCollectEntry, WallCollectContext, CL_NO_MOVE_ANGLE,
};

/// Stack buffer cap matching PS2 `clCharaList[32]` (`SLUS_202.28` `0x00132e20`).
const MAX_SEPARATION_ENTRIES: usize = 32;

/// Authentic PS2 discrete collision push weight (`_CL_HITPOLY_COLUMN.weight` at `+0x04`)
/// for James Sunderland (`SLUS_202.28` `Chacter/m3_play.c:4887, 5581`: `_DAT_003c81a4 = 2`).
const JAMES_COLLISION_WEIGHT: i32 = 2;

/// Authentic PS2 discrete collision push weight for Maria companion
/// (`SLUS_202.28` `Chacter/m3_maria.c:157`: `_DAT_011b6d84 = 2`).
const MARIA_COLLISION_WEIGHT: i32 = 2;

/// Authentic PS2 discrete collision push weight for `ps193` hanging meat carcasses
/// (`SLUS_202.28` `Enemy/en_edb.c:2346` `enNIKInitData` `0x0014dd40`: `work+6 = 4`).
const NIK_MEAT_COLLISION_WEIGHT: i32 = 4;

/// Returns the authentic `SLUS_202.28` `en_*InitData` (`work+6`) collision weight tier (`1..=4`)
/// for `enemy`:
/// - `Creeper`: `1` (`en_tyu.c:101`)
/// - `LyingFigure`: `2` (`en_scu.c:100`), `Mannequin`: `2` (`en_mkn.c:93`),
///   `Nurse`: `2` (`en_nse.c:67`), `MaryBoss`: `2` (`en_bos.c:50`)
/// - `PyramidHead`: `3` (`en_red.c:68`), `Eddie`: `3` (`en_edb.c:102`),
///   `Mandarin`: `3` (`en_arm.c:54`), `FleshLips`: `3` (`en_ike.c:65`)
/// - `TwinPyramidHead`: `4` (`en_oni.c:1160`)
/// - `AbstractDaddy`: `4` for Labyrinth East boss (`en_pap.c:89`), `3` for regular (`en_pap.c:107`)
#[inline]
pub(crate) fn enemy_collision_weight(enemy: &EnemyActor) -> i32 {
    match &enemy.controller {
        ActiveEnemy::Creeper(_) => 1,
        ActiveEnemy::LyingFigure(_)
        | ActiveEnemy::Mannequin(_)
        | ActiveEnemy::Nurse(_)
        | ActiveEnemy::MaryBoss(_) => 2,
        ActiveEnemy::PyramidHead(_) | ActiveEnemy::Eddie(_) | ActiveEnemy::Mandarin(_) => 3,
        ActiveEnemy::FleshLips(_) => 3,
        ActiveEnemy::TwinPyramidHead(_) => 4,
        ActiveEnemy::AbstractDaddy(e) => {
            if e.is_boss {
                4
            } else {
                3
            }
        }
        ActiveEnemy::RoomInsect(_) => 1,
    }
}

/// Returns `true` when `enemy` participates in grounded standing character-to-character cylinder
/// separation.
///
/// Excludes dead, lying/downed (note: `enSetHitColumn` `flag & 0x20` at `en_common.c:2295-2300` is
/// the symmetric `[pos.y - radius, pos.y + radius]` column branch, not set by lying/downed
/// enemies), hovering `MaryBoss` (`'\v'`, `en_bos.c:51` `0x402`, `+400.0` inside `!(flag & 0x40)`
/// at `en_common.c:2253-2256`), ceiling/under-grate `flag & 0x40` actors (`FleshLips` `en_ike.c:67`
/// `0x42`, no `+400.0` offset at `en_common.c:2287-2290`; `Mandarin` `'\n'`, `en_arm.c:57` `0x8442`,
/// `+500.0` at `en_common.c:2283-2286`), `Creeper`, and `RoomInsect`. Under-grate `Mandarin` actors
/// are separated separately in [`CombatArena::resolve_mandarin_separations`].
#[inline]
fn participates_in_chara_separation(enemy: &EnemyActor) -> bool {
    !(enemy.is_dead()
        || enemy.is_downed()
        || matches!(
            enemy.controller,
            ActiveEnemy::LyingFigure(ref e) if e.state == ScuState::WaitCar
        )
        || matches!(
            enemy.species(),
            EnemySpecies::Creeper
                | EnemySpecies::FleshLips
                | EnemySpecies::Mandarin
                | EnemySpecies::MaryBoss
                | EnemySpecies::RoomInsect
        ))
}

/// Build the grounded standing character-separation cylinder for `enemy`:
/// - `y_bottom`: `ep.y + PLAYER_MOVE_COL_Y_BOTTOM_OFFSET` (`-50.0` mm step clearance, matching
///   James/Maria `move_col` in `PlayerSetColumn_SetTarget` `SLUS_202.28` `0x00107d40` / `sh2pc.exe`
///   `0x0052f110`, rather than `enSetHitColumn`'s weapon-hit `ep.y`).
/// - `y_top`: `ep.y - sz.height` with no `800.0` floor, matching `enSetHitColumn` (`SLUS_202.28`
///   `0x001440c0`, `Enemy/en_common.c:2257-2259` / `sh2pc.exe` `FUN_004a9680` `0x004a9680`,
///   `sh2pc_004a0000.c:7170-7176`).
#[inline]
pub(crate) fn enemy_separation_column(enemy: &EnemyActor) -> CollisionColumn {
    let ep = enemy.position();
    let sz = enemy.size();
    CollisionColumn::new(
        ep.x,
        ep.y + PLAYER_MOVE_COL_Y_BOTTOM_OFFSET,
        ep.z,
        ep.y - sz.height,
        sz.radius,
        enemy_collision_weight(enemy),
    )
}

#[derive(Clone, Copy)]
enum EntryTarget {
    Player,
    Maria,
    Enemy(usize),
    StaticMeat,
}

impl CombatArena {
    /// Resolve mutual character-to-enemy and enemy-to-enemy cylinder collision separations
    /// without `.cld` wall re-projection (legacy headless helper).
    pub fn resolve_character_separations(&mut self) {
        self.resolve_character_separations_with_collision(None);
    }

    /// Resolve single-enemy-vs-player separation (used by isolated arena mode), clamping against
    /// optional `.cld` walls via [`cl_collect_chara_all`].
    pub(super) fn resolve_single_enemy_player_separation(
        &mut self,
        idx: usize,
        collision: Option<&CollisionWorld>,
    ) {
        if self.player.mode == CombatMode::Held {
            return;
        }
        let Some(enemy) = self.ai.enemies.get(idx) else {
            return;
        };
        if !participates_in_chara_separation(enemy) {
            return;
        }
        let mut entries = [CharaCollectEntry::EMPTY; 2];
        let p = self.player_position;
        entries[0] = CharaCollectEntry {
            // `PlayerSetColumn_SetTarget` (`SLUS_202.28` `0x00107d40` / `sh2pc.exe` `0x0052f110`):
            // `move_col` spans `[pos.y - 50.0 .. pos.y - 850.0]`, radius `enGetPlayerSize`
            // (`0x00142c80` -> `move_col.radius`: `175.0` James, `150.0` Maria).
            col: CollisionColumn::new(
                p.x,
                p.y + PLAYER_MOVE_COL_Y_BOTTOM_OFFSET,
                p.z,
                p.y + PLAYER_MOVE_COL_Y_TOP_OFFSET,
                self.ai.player_radius_mm,
                JAMES_COLLISION_WEIGHT,
            ),
            move_vec: Vec3::ZERO,
            push_vec: Vec3::ZERO,
            prev_pos: p,
            chara_type: 1,
            post_flag_timer: self.player_post_flag_timer,
        };
        let ep = enemy.position();
        entries[1] = CharaCollectEntry {
            col: enemy_separation_column(enemy),
            move_vec: Vec3::ZERO,
            push_vec: Vec3::ZERO,
            prev_pos: ep,
            chara_type: 2,
            post_flag_timer: enemy.post_flag_timer,
        };
        run_coupled_solver(
            &mut entries,
            &[EntryTarget::Player, EntryTarget::Enemy(idx)],
            collision,
        );
        self.player_position.x = entries[0].col.center_x;
        self.player_position.z = entries[0].col.center_z;
        self.player_post_flag_timer = entries[0].post_flag_timer;
        self.ai.enemies[idx].set_position(Vec3::new(
            entries[1].col.center_x,
            ep.y,
            entries[1].col.center_z,
        ));
        self.ai.enemies[idx].post_flag_timer = entries[1].post_flag_timer;
    }

    /// Resolve mutual character-to-character and `ps193` hanging-meat cylinder separations via the
    /// 5-iteration PS2 solver [`cl_collect_chara_all`] (`SLUS_202.28` `0x00132e20`) interleaved with
    /// [`CollisionWorld::check_bg_to_chara`] so wall-pinned actors never leave the room.
    pub fn resolve_character_separations_with_collision(
        &mut self,
        collision: Option<&CollisionWorld>,
    ) {
        let mut entries = [CharaCollectEntry::EMPTY; MAX_SEPARATION_ENTRIES];
        let mut targets = [EntryTarget::StaticMeat; MAX_SEPARATION_ENTRIES];
        let mut count = 0usize;

        let include_player = self.player.mode != CombatMode::Held;
        if include_player {
            let p = self.player_position;
            entries[count] = CharaCollectEntry {
                // `PlayerSetColumn_SetTarget` (`SLUS_202.28` `0x00107d40` / `sh2pc.exe` `0x0052f110`):
                // `move_col` spans `[pos.y - 50.0 .. pos.y - 850.0]`, radius `enGetPlayerSize`
                // (`0x00142c80` -> `move_col.radius`: `175.0` James, `150.0` Maria).
                col: CollisionColumn::new(
                    p.x,
                    p.y + PLAYER_MOVE_COL_Y_BOTTOM_OFFSET,
                    p.z,
                    p.y + PLAYER_MOVE_COL_Y_TOP_OFFSET,
                    self.ai.player_radius_mm,
                    JAMES_COLLISION_WEIGHT,
                ),
                move_vec: Vec3::ZERO,
                push_vec: Vec3::ZERO,
                prev_pos: p,
                chara_type: 1,
                post_flag_timer: self.player_post_flag_timer,
            };
            targets[count] = EntryTarget::Player;
            count += 1;
        }

        let include_maria = self.ai.maria.is_present && !self.ai.maria.is_dead();
        if include_maria && count < MAX_SEPARATION_ENTRIES {
            let mp = self.ai.maria.position;
            if include_player {
                let dx = mp.x - self.player_position.x;
                let dz = mp.z - self.player_position.z;
                let min_dist = self.ai.player_radius_mm + crate::ai::maria::MARIA_COL_RADIUS_MM;
                if dx * dx + dz * dz < min_dist * min_dist {
                    self.ai.maria.bumped_this_tick = true;
                }
            }
            entries[count] = CharaCollectEntry {
                // Companion Maria `move_col` (`SLUS_202.28` `Chacter/m3_maria.c:154-163`:
                // `_DAT_011b6dac = 150.0`, weight `2`, vertical span `[pos.y - 50 .. pos.y - 850]`
                // matching `sh2pc.exe` `0x0052f110`).
                col: CollisionColumn::new(
                    mp.x,
                    mp.y + PLAYER_MOVE_COL_Y_BOTTOM_OFFSET,
                    mp.z,
                    mp.y + PLAYER_MOVE_COL_Y_TOP_OFFSET,
                    crate::ai::maria::MARIA_COL_RADIUS_MM,
                    MARIA_COLLISION_WEIGHT,
                ),
                move_vec: Vec3::ZERO,
                push_vec: Vec3::ZERO,
                prev_pos: mp,
                chara_type: 2,
                post_flag_timer: self.ai.maria.post_flag_timer,
            };
            targets[count] = EntryTarget::Maria;
            count += 1;
        }

        for (idx, enemy) in self.ai.enemies.iter().enumerate() {
            if count >= MAX_SEPARATION_ENTRIES {
                break;
            }
            if !participates_in_chara_separation(enemy) {
                continue;
            }
            let ep = enemy.position();
            entries[count] = CharaCollectEntry {
                col: enemy_separation_column(enemy),
                move_vec: Vec3::ZERO,
                push_vec: Vec3::ZERO,
                prev_pos: ep,
                chara_type: 2,
                post_flag_timer: enemy.post_flag_timer,
            };
            targets[count] = EntryTarget::Enemy(idx);
            count += 1;
        }

        // `enNIKInitData` (`SLUS_202.28` `0x0014dd40` / `nik_pos_data` `0x002a9d80`):
        // 11 static hanging meat columns (`r = 200 mm`, `weight = 4`) in `ps193`.
        let meats = crate::ai::creatures::eddie::eddie_meat_obstacles_for_pos(self.player_position);
        for &meat in meats {
            if count >= MAX_SEPARATION_ENTRIES {
                break;
            }
            entries[count] = CharaCollectEntry {
                col: CollisionColumn::new(
                    meat.x,
                    0.0,
                    meat.z,
                    -crate::ai::creatures::eddie::NIK_MEAT_HEIGHT_MM,
                    crate::ai::creatures::eddie::NIK_MEAT_RADIUS_MM,
                    NIK_MEAT_COLLISION_WEIGHT,
                ),
                move_vec: Vec3::ZERO,
                push_vec: Vec3::ZERO,
                prev_pos: Vec3::new(meat.x, 0.0, meat.z),
                chara_type: 2,
                post_flag_timer: 0,
            };
            targets[count] = EntryTarget::StaticMeat;
            count += 1;
        }

        run_coupled_solver(&mut entries[..count], &targets[..count], collision);

        for (slot, target) in entries[..count].iter().zip(targets[..count].iter()) {
            match *target {
                EntryTarget::Player => {
                    self.player_position.x = slot.col.center_x;
                    self.player_position.z = slot.col.center_z;
                    self.player_post_flag_timer = slot.post_flag_timer;
                }
                EntryTarget::Maria => {
                    self.ai.maria.position.x = slot.col.center_x;
                    self.ai.maria.position.z = slot.col.center_z;
                    self.ai.maria.post_flag_timer = slot.post_flag_timer;
                }
                EntryTarget::Enemy(idx) => {
                    let cur_y = self.ai.enemies[idx].position().y;
                    self.ai.enemies[idx].set_position(Vec3::new(
                        slot.col.center_x,
                        cur_y,
                        slot.col.center_z,
                    ));
                    self.ai.enemies[idx].post_flag_timer = slot.post_flag_timer;
                }
                EntryTarget::StaticMeat => {}
            }
        }

        self.resolve_mandarin_separations(collision);
    }

    /// Separate alive under-grate `Mandarin` actors (`r = 300 mm`, `600 mm` min center spacing,
    /// `weight = 3`, `enARMInitData` `SLUS_202.28` `0x002396b0` + `enSetHitColumn` `0x001440c0`:
    /// `y in [pos.y + 500, pos.y + 1000]`) against each other and `.cld` trench walls without
    /// interacting with James, Maria, or grounded enemies above the grating.
    fn resolve_mandarin_separations(&mut self, collision: Option<&CollisionWorld>) {
        let mut entries = [CharaCollectEntry::EMPTY; MAX_SEPARATION_ENTRIES];
        let mut targets = [EntryTarget::StaticMeat; MAX_SEPARATION_ENTRIES];
        let mut count = 0usize;

        for (idx, enemy) in self.ai.enemies.iter().enumerate() {
            if count >= MAX_SEPARATION_ENTRIES {
                break;
            }
            if enemy.is_dead() || enemy.species() != EnemySpecies::Mandarin {
                continue;
            }
            let ep = enemy.position();
            let sz = enemy.size();
            entries[count] = CharaCollectEntry {
                col: CollisionColumn::new(
                    ep.x,
                    ep.y + crate::ai::MANDARIN_COL_Y_BOTTOM_OFFSET_MM,
                    ep.z,
                    ep.y + crate::ai::MANDARIN_COL_Y_TOP_OFFSET_MM,
                    sz.radius,
                    enemy_collision_weight(enemy),
                ),
                move_vec: Vec3::ZERO,
                push_vec: Vec3::ZERO,
                prev_pos: ep,
                chara_type: 2,
                post_flag_timer: enemy.post_flag_timer,
            };
            targets[count] = EntryTarget::Enemy(idx);
            count += 1;
        }

        if count == 0 || (count < 2 && collision.is_none()) {
            return;
        }

        run_coupled_solver(&mut entries[..count], &targets[..count], collision);

        for (slot, target) in entries[..count].iter().zip(targets[..count].iter()) {
            if let EntryTarget::Enemy(idx) = *target {
                let cur_y = self.ai.enemies[idx].position().y;
                self.ai.enemies[idx].set_position(Vec3::new(
                    slot.col.center_x,
                    cur_y,
                    slot.col.center_z,
                ));
                self.ai.enemies[idx].post_flag_timer = slot.post_flag_timer;
            }
        }
    }
}

fn run_coupled_solver(
    entries: &mut [CharaCollectEntry],
    targets: &[EntryTarget],
    collision: Option<&CollisionWorld>,
) {
    let base_ptr = entries.as_ptr() as usize;
    let stride = std::mem::size_of::<CharaCollectEntry>();
    cl_collect_chara_all(entries, |entry| {
        let Some(world) = collision else {
            return Vec3::ZERO;
        };
        let slot_idx =
            ((entry as *const CharaCollectEntry as usize).saturating_sub(base_ptr)) / stride;
        if matches!(targets.get(slot_idx), Some(EntryTarget::StaticMeat)) {
            return Vec3::ZERO;
        }
        let move_angle = if entry.move_vec.x == 0.0 && entry.move_vec.z == 0.0 {
            CL_NO_MOVE_ANGLE
        } else {
            sh_atan2(entry.move_vec.x, entry.move_vec.z)
        };
        let mut ctx = WallCollectContext {
            move_angle,
            cur_pos: Vec3::new(entry.col.center_x, entry.prev_pos.y, entry.col.center_z),
            prev_pos: entry.prev_pos,
            chara_type: entry.chara_type,
            post_flag_timer: entry.post_flag_timer,
            fps: 60.0,
        };
        let push = world.check_bg_to_chara(&entry.col, &mut ctx);
        entry.post_flag_timer = ctx.post_flag_timer;
        push
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::creatures::creeper::CreeperController;
    use crate::ai::creatures::lying_figure::LyingFigureController;
    use crate::ai::sensory::DifficultyLevel;

    #[test]
    fn golden_en_set_hit_column_exact_height_no_800mm_floor() {
        let ep = Vec3::new(100.0, 200.0, 300.0);

        // Creeper (`enTYUInitData` 0x00165000): height = 150 mm (no 800 mm inflation).
        let tyu = EnemyActor::new(ActiveEnemy::Creeper(
            CreeperController::new_with_difficulty(1, ep, 0.0, DifficultyLevel::Normal),
        ));
        let tyu_col = enemy_separation_column(&tyu);
        assert_eq!(tyu_col.y_top, ep.y - 150.0);
        assert_eq!(tyu_col.y_bottom, ep.y - 50.0);
        assert_eq!(tyu_col.radius, 100.0);

        // Downed Lying Figure (`en_scu.c` 0x001603b0): height = 200 mm (no 800 mm inflation).
        let mut scu_ctrl = LyingFigureController::new(2, ep, 0.0, DifficultyLevel::Normal);
        scu_ctrl.state = ScuState::Down;
        let scu = EnemyActor::new(ActiveEnemy::LyingFigure(scu_ctrl));
        let scu_col = enemy_separation_column(&scu);
        assert_eq!(scu_col.y_top, ep.y - 200.0);
        assert_eq!(scu_col.y_bottom, ep.y - 50.0);
        assert_eq!(scu_col.radius, 250.0);

        // Vertical separation: an actor whose bottom is at `ep.y - 300.0` clears the Creeper
        // (`y_top = ep.y - 150.0`) and downed Lying Figure (`y_top = ep.y - 200.0`) without pushing.
        let mut entries = [
            CharaCollectEntry {
                col: CollisionColumn::new(ep.x, ep.y - 300.0, ep.z, ep.y - 1100.0, 175.0, 2),
                move_vec: Vec3::ZERO,
                push_vec: Vec3::ZERO,
                prev_pos: Vec3::new(ep.x, ep.y - 250.0, ep.z),
                chara_type: 1,
                post_flag_timer: 0,
            },
            CharaCollectEntry {
                col: scu_col,
                move_vec: Vec3::ZERO,
                push_vec: Vec3::ZERO,
                prev_pos: ep,
                chara_type: 2,
                post_flag_timer: 0,
            },
        ];
        run_coupled_solver(
            &mut entries,
            &[EntryTarget::Player, EntryTarget::Enemy(0)],
            None,
        );
        assert_eq!(entries[0].col.center_x, ep.x);
        assert_eq!(entries[0].col.center_z, ep.z);
        assert_eq!(entries[1].col.center_x, ep.x);
        assert_eq!(entries[1].col.center_z, ep.z);
    }
}
