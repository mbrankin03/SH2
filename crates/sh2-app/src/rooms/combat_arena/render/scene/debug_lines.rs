//! Combat hitbox debug wireframe lines (`F2` `debug_collision_overlay`) extracted from `scene.rs`
//! to keep every file well below the 600 LOC ceiling (`AGENTS.md` §2).

#[cfg(feature = "dev-tools")]
use crate::state::AppState;

/// Appends real-time 3D combat debug hitboxes (`F2` `debug_collision_overlay`, matching
/// `SLPM_123.45` `clDbgDrawCharaColiPoly` `0x00143000` & `clDbgDrawHitPolygon` `0x00143440`):
/// exact enemy `CombatHitbox` cylinders, James's live weapon bone ray + reach preview, and
/// decaying player hit/miss & enemy attack segments.
#[cfg(feature = "dev-tools")]
pub(super) fn append_combat_hitbox_debug_lines(
    state: &AppState,
    debug_lines: &mut Vec<sh2_debug::DebugLineVertex>,
) {
    use sh2_core::combat::{
        james_weapon_end_ray, CombatDebugSegmentKind, WeaponGrip, ATK_CHAINSAW_LIGHT,
        ATK_GREAT_KNIFE_SWING_1, ATK_MARIA_CLEAVER_LIGHT, ATK_PIPE_SWING, ATK_PLANK_LIGHT,
    };

    const STANDING_COLOR: [f32; 4] = [1.0, 0.2, 0.8, 1.0]; // Magenta
    const DOWNED_COLOR: [f32; 4] = [1.0, 0.7, 0.1, 1.0]; // Amber
    const WEAPON_BONE_COLOR: [f32; 4] = [0.0, 0.95, 1.0, 1.0]; // Cyan
    const WEAPON_REACH_COLOR: [f32; 4] = [1.0, 1.0, 0.1, 1.0]; // Yellow
    const PLAYER_HIT_COLOR: [f32; 4] = [0.1, 1.0, 0.2, 1.0]; // Bright Green
    const PLAYER_MISS_COLOR: [f32; 4] = [1.0, 0.35, 0.05, 1.0]; // Bright Orange-Red
    const ENEMY_ATTACK_COLOR: [f32; 4] = [1.0, 0.05, 0.05, 1.0]; // Bright Red

    // 1. Exact enemy `CombatHitbox` cylinders (all living/downed in Campaign; active enemy in Arena).
    let enemies = &state.combat_arena.ai.enemies;
    if !enemies.is_empty() {
        let draw_enemy = |e: &sh2_core::ai::EnemyActor,
                          out: &mut Vec<sh2_debug::DebugLineVertex>| {
            if e.is_dead() {
                return;
            }
            let hb = e.hitbox();
            let color = if hb.is_downed {
                DOWNED_COLOR
            } else {
                STANDING_COLOR
            };
            sh2_debug::build_hitbox_cylinder_debug_lines(
                hb.center_x,
                hb.center_z,
                hb.top_y,
                hb.bottom_y,
                hb.radius,
                16,
                color,
                out,
            );
        };
        if state.active_map_source == crate::state::ActiveMapSource::Campaign {
            for e in enemies {
                draw_enemy(e, debug_lines);
            }
        } else {
            let active_idx = state.combat_enemy_idx % enemies.len();
            draw_enemy(&enemies[active_idx], debug_lines);
        }
    }

    // 2. Live weapon bone ray (`bone0 -> bone1` Cyan) + reach preview (`curr_base -> curr_tip` Yellow).
    let pose = &state.combat_arena.player_bone_pose;
    if let (Some(b0), Some(b1)) = (pose.weapon_bone0_pos, pose.weapon_bone1_pos) {
        sh2_debug::build_debug_segment_lines(b0.into(), b1.into(), WEAPON_BONE_COLOR, debug_lines);
        let weapon = state.combat_arena.player.weapon;
        if weapon.is_firearm() {
            let aim_dir = state.combat_arena.aim_dir_override.unwrap_or_else(|| {
                glam::Vec3::new(
                    state.combat_arena.player_yaw.sin(),
                    0.0,
                    state.combat_arena.player_yaw.cos(),
                )
            });
            let (origin, dir) = james_weapon_end_ray(
                weapon,
                pose,
                state.combat_arena.player_position,
                aim_dir,
                state.combat_arena.aim_dir_override.is_some(),
            );
            let preview_len = state
                .combat_arena
                .player
                .active_attack
                .map_or(1500.0, |a| a.max_range.min(3000.0));
            sh2_debug::build_debug_segment_lines(
                origin.into(),
                (origin + dir * preview_len).into(),
                WEAPON_REACH_COLOR,
                debug_lines,
            );
        } else {
            let dir = (b1 - b0).normalize_or_zero();
            if dir.length_squared() > 1e-6 {
                let (min_r, max_r) = state
                    .combat_arena
                    .player
                    .active_attack
                    .map(|a| (a.min_range, a.max_range))
                    .unwrap_or_else(|| match weapon {
                        WeaponGrip::WoodenPlank => {
                            (ATK_PLANK_LIGHT.min_range, ATK_PLANK_LIGHT.max_range)
                        }
                        WeaponGrip::SteelPipe => {
                            (ATK_PIPE_SWING.min_range, ATK_PIPE_SWING.max_range)
                        }
                        WeaponGrip::Chainsaw => {
                            (ATK_CHAINSAW_LIGHT.min_range, ATK_CHAINSAW_LIGHT.max_range)
                        }
                        WeaponGrip::GreatKnife => (
                            ATK_GREAT_KNIFE_SWING_1.min_range,
                            ATK_GREAT_KNIFE_SWING_1.max_range,
                        ),
                        WeaponGrip::MariaChineseCleaver => (
                            ATK_MARIA_CLEAVER_LIGHT.min_range,
                            ATK_MARIA_CLEAVER_LIGHT.max_range,
                        ),
                        _ => (0.0, (b1 - b0).length()),
                    });
                let curr_base = b0 + dir * min_r;
                let curr_tip = b0 + dir * max_r;
                sh2_debug::build_debug_segment_lines(
                    curr_base.into(),
                    curr_tip.into(),
                    WEAPON_REACH_COLOR,
                    debug_lines,
                );
            }
        }
    }

    // 3. Active decaying combat hit/miss/enemy attack segments.
    for seg in &state.combat_arena.debug_hit_segments {
        let color = match seg.kind {
            CombatDebugSegmentKind::PlayerHit => PLAYER_HIT_COLOR,
            CombatDebugSegmentKind::PlayerMiss => PLAYER_MISS_COLOR,
            CombatDebugSegmentKind::EnemyAttack => ENEMY_ATTACK_COLOR,
        };
        sh2_debug::build_debug_segment_lines(seg.start.into(), seg.end.into(), color, debug_lines);
    }
}
