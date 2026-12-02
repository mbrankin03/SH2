//! 3D scene draw submission: skeletal meshes, planar mirror reflections, active GPU map selection,
//! and optional collision wireframe overlay.

use super::skinning::SkinnedEnemyDraw;
use crate::state::AppState;
use sh2_core::events::stages_act1::{
    act1_eval_alltime_and_room, Act1StageId, Act1VanillaFixesConfig,
};
use sh2_ui::menu::TestRoomKind;

/// Fast FNV-1a 64-bit hash over the 2048-byte `EventFlags` bitset (`SH2-182`).
#[inline]
fn event_flags_fingerprint(flags: &sh2_core::EventFlags) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let (chunks, _) = flags.as_bytes().as_chunks::<8>();
    for chunk in chunks {
        h ^= u64::from_le_bytes(*chunk);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Syncs Act 1 `EvRoomInit` / `EvAllTimeFunc` `.map` `geo_id` display-control overrides
/// (`Act1LifecycleSnapshot::door_overrides`, e.g. `stg_ovservation.c` `0x005a1350` hiding
/// group `0x03` in `ob01.map` once `flag(24)` is set) to [`sh2_renderer::RenderContext`].
///
/// Guarded by a dirty key `(cutscene_active, stage, room_id, flags_hash)` so unchanged frames
/// skip cloning `EventFlags`, evaluating lifecycle hooks, and reallocating filter maps (`SH2-182`).
fn sync_map_geo_visibility_overrides(
    state: &mut AppState,
    active_room_name: &str,
    cutscene_active: bool,
    player_pos: glam::Vec3,
) {
    let act1_stage = if cutscene_active {
        None
    } else if state.active_test_room == TestRoomKind::ObservationDeck
        || active_room_name.eq_ignore_ascii_case("ob01")
    {
        Some(Act1StageId::Observation)
    } else {
        Act1StageId::from_raw(state.sim_core.scenario.current_stage as u8)
    };
    let room_id = sh2_renderer::GpuMap::parse_base_room_id_from_map_name(active_room_name) as u8;
    let flags_hash = if act1_stage.is_some() {
        event_flags_fingerprint(&state.sim_core.scenario.flags)
    } else {
        0
    };
    let key = (
        cutscene_active,
        act1_stage.map(|s| s as u8),
        room_id,
        flags_hash,
    );
    if state.last_map_geo_vis_key == Some(key) {
        return;
    }
    state.last_map_geo_vis_key = Some(key);

    let Some(stage) = act1_stage else {
        state.render_ctx.set_map_visibility_filter(None);
        return;
    };

    // Clone flags so render-phase lifecycle evaluation never mutates gameplay progression state.
    let mut flags_snapshot = state.sim_core.scenario.flags.clone();
    let snap = act1_eval_alltime_and_room(
        stage,
        room_id,
        [player_pos.x, player_pos.y, player_pos.z],
        0,
        state.sim_core.scenario.flashlight_on,
        state.sim_core.scenario.flashlight_on,
        Act1VanillaFixesConfig::default(),
        &mut flags_snapshot,
        &state.sim_core.scenario.puzzle_state,
    );
    state
        .render_ctx
        .set_map_geo_overrides(stage as u16, &snap.door_overrides);
}

pub(super) fn submit_scene_draw(
    state: &mut AppState,
    is_in_game: bool,
    player_pos: glam::Vec3,
    skinned_enemies: &[SkinnedEnemyDraw],
) {
    if !is_in_game {
        return;
    }

    let campaign_in_demo = matches!(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        Some(sh2_core::campaign::CampaignPhase::DramaDemo { .. })
    );
    let cutscene_active = state.drama_demo_session.as_ref().is_some_and(|s| {
        (s.player.locks_gameplay_input() || campaign_in_demo)
            && s.actor_assets.iter().any(|a| a.is_some())
    });

    // Update mirror spec & map geo visibility overrides BEFORE borrowing `state` for skeletal draws.
    let (mirror_room_id, room_name_is_ob01) = {
        let active_room_name = state
            .drama_demo_session
            .as_ref()
            .filter(|s| s.player.locks_gameplay_input() || campaign_in_demo)
            .map(|s| s.player.info.stage_name)
            .unwrap_or(state.sim_core.scenario.current_room.as_str());
        let mirror_id = if state.active_test_room == TestRoomKind::RestroomStart
            || active_room_name.eq_ignore_ascii_case("er01")
        {
            Some(0x01)
        } else if active_room_name.eq_ignore_ascii_case("ap84")
            || active_room_name.eq_ignore_ascii_case("ap88")
        {
            Some(0x24)
        } else if active_room_name.eq_ignore_ascii_case("th09") {
            Some(0xd5)
        } else {
            None
        };
        (mirror_id, active_room_name.to_owned())
    };
    sync_map_geo_visibility_overrides(state, &room_name_is_ob01, cutscene_active, player_pos);

    let mut frame_encoder = state.frame_encoder.take();

    // Collect skeletal draw items (player, active enemy, and live campaign NPCs such as Angela
    // `0x0107` in Stage 4 Graveyard `SH2-198`; or multi-actor cutscene cast).
    let mut gameplay_draw: Vec<sh2_renderer::SkeletalDrawItem<'_>> = Vec::new();
    let mut cutscene_draw: Vec<sh2_renderer::SkeletalDrawItem<'_>> = Vec::new();

    if cutscene_active {
        if let Some(ref session) = state.drama_demo_session {
            cutscene_draw.reserve(session.actor_assets.len());
            for (actor, asset_opt) in session
                .player
                .actors
                .iter()
                .zip(session.actor_assets.iter())
            {
                if !actor.visible {
                    continue;
                }
                if let Some(ref asset) = asset_opt {
                    if !asset.skin_scratch.is_empty() {
                        cutscene_draw.push((
                            &asset.gpu_mesh,
                            asset.skin_scratch.as_slice(),
                            Some(asset.texture_bind_groups.as_slice()),
                        ));
                    }
                }
            }
            // Camera-only `.dds` cutscenes with zero `.dds` actors (e.g. Stage 5 `cb05`
            // `machi.dds` `demo_no == 42`, `sh2pc.exe` `0x0059d4b8`: spawns transient Lying Figure
            // `0x0200` `sub_type = 0x11` via `CharaWorkCreate`) render live gameplay enemies under
            // the cutscene camera so the silhouette visibly walks into the fog (`SH2-227`).
            if session.player.actors.is_empty() {
                for skinned in skinned_enemies {
                    if let Some(ea) = state
                        .enemy_asset_for_species(skinned.species, false)
                        .or_else(|| state.enemy_asset(skinned.enemy_id))
                    {
                        if !skinned.skin_matrices.is_empty() {
                            cutscene_draw.push((
                                &ea.gpu_mesh,
                                skinned.skin_matrices.as_slice(),
                                Some(ea.texture_bind_groups.as_slice()),
                            ));
                        }
                    }
                }
            }
        }
    } else {
        gameplay_draw.reserve(
            2 + state.campaign_npcs.active_npcs.len()
                + state.campaign_stage_props.active_props.len()
                + state.campaign_pickups.active_pickups.len(),
        );
        let active_char_ref = if state.active_maria {
            state.maria.as_ref().or(state.character.as_ref())
        } else {
            state.character.as_ref().or(state.maria.as_ref())
        };
        if let Some(c) = active_char_ref {
            if !state.skin_matrices_scratch.is_empty() {
                gameplay_draw.push((
                    &c.gpu_mesh,
                    state.skin_matrices_scratch.as_slice(),
                    Some(c.texture_bind_groups.as_slice()),
                ));
            }
        }

        // Submit James's equipped hand-bone weapon `.mdl` (`wp_*.mdl` attached to bone `0x23` = `35`).
        if !state.active_maria {
            if let Some(wp) = state.james_weapon_asset(state.combat_arena.player.weapon) {
                if !wp.skin_scratch.is_empty() {
                    gameplay_draw.push((
                        &wp.gpu_mesh,
                        wp.skin_scratch.as_slice(),
                        Some(wp.texture_bind_groups.as_slice()),
                    ));
                }
            }
        }

        for skinned in skinned_enemies {
            if let Some(ea) = state
                .enemy_asset_for_species(skinned.species, false)
                .or_else(|| state.enemy_asset(skinned.enemy_id))
            {
                if !skinned.skin_matrices.is_empty() {
                    gameplay_draw.push((
                        &ea.gpu_mesh,
                        skinned.skin_matrices.as_slice(),
                        Some(ea.texture_bind_groups.as_slice()),
                    ));
                }
            }
        }

        if state.active_map_source == crate::state::ActiveMapSource::Campaign {
            state.campaign_npcs.collect_draw_items(&mut gameplay_draw);
            state
                .campaign_stage_props
                .collect_draw_items(&mut gameplay_draw);
            state
                .campaign_pickups
                .collect_draw_items(&mut gameplay_draw);
        }
    }

    let skeletal_draw: &[sh2_renderer::SkeletalDrawItem<'_>] = if cutscene_active {
        &cutscene_draw
    } else {
        &gameplay_draw
    };

    let (active_gpu_map, active_map_tex_bgs) = state
        .drama_demo_session
        .as_ref()
        .filter(|s| s.player.locks_gameplay_input() || campaign_in_demo)
        .and_then(|s| {
            s.stage_gpu_map
                .as_deref()
                .zip(s.stage_texture_bind_groups.as_ref())
        })
        .unwrap_or((state.gpu_map.as_ref(), &state.map_texture_bind_groups));

    let cutscene_stage_name = state
        .drama_demo_session
        .as_ref()
        .filter(|s| s.player.locks_gameplay_input() || campaign_in_demo)
        .map(|s| s.player.info.stage_name);
    let use_outdoor_pool = should_use_outdoor_tile_pool(
        cutscene_active,
        cutscene_stage_name,
        state.active_map_source,
        state.outdoor_tile_pool.active_area(),
        state.outdoor_tile_pool.resident_count(),
    );
    let mut outdoor_draw_items = Vec::new();
    let single_map_item = [sh2_renderer::MapDrawItem::new(
        active_gpu_map,
        Some(active_map_tex_bgs),
    )];
    let scene_maps: &[sh2_renderer::MapDrawItem<'_>] = if use_outdoor_pool {
        state
            .outdoor_tile_pool
            .collect_draw_items(&mut outdoor_draw_items);
        &outdoor_draw_items
    } else {
        &single_map_item
    };

    let planar_mirror_spec = mirror_room_id.and_then(|room_id| {
        sh2_renderer::mirror::PlanarMirrorSpec::for_room_and_gpu_map(room_id, active_gpu_map)
    });
    state.render_ctx.set_planar_mirror(planar_mirror_spec);

    #[cfg(feature = "dev-tools")]
    if state.debug_collision_overlay {
        let floors_iter = state.sim_core.collision.floors.iter().map(|f| f.v);
        let walls_iter = state
            .sim_core
            .collision
            .all_walls()
            .map(|w| (w.start, w.end, w.y_top, w.y_bottom));

        let mut debug_lines = Vec::with_capacity(
            state.sim_core.collision.floors.len() * 6
                + state.sim_core.collision.walls.len() * 8
                + 72,
        );

        sh2_debug::build_collision_debug_lines_iter(
            floors_iter,
            walls_iter,
            [0.0, 1.0, 0.8, 1.0],
            [1.0, 0.2, 0.2, 1.0],
            &mut debug_lines,
        );

        let chara_lines = sh2_debug::build_chara_collision_debug_lines(
            player_pos.into(),
            state.sim_core.collision_config.radius,
            state.sim_core.collision_config.height,
            16,
            [1.0, 0.9, 0.1, 1.0],
        );
        debug_lines.extend(chara_lines);

        if state.active_test_room == TestRoomKind::CombatArena
            || state.active_map_source == crate::state::ActiveMapSource::Campaign
        {
            append_combat_hitbox_debug_lines(state, &mut debug_lines);
        }

        if let Some(ref mut encoder) = frame_encoder {
            state.render_ctx.encode_scene_multi_map_with_debug_lines(
                encoder,
                scene_maps,
                skeletal_draw,
                &debug_lines,
            );
        } else {
            state.render_ctx.render_scene_multi_map_with_debug_lines(
                scene_maps,
                skeletal_draw,
                &debug_lines,
            );
        }
    } else if let Some(ref mut encoder) = frame_encoder {
        state
            .render_ctx
            .encode_scene_multi_map(encoder, scene_maps, skeletal_draw);
    } else {
        state
            .render_ctx
            .render_scene_multi_map(scene_maps, skeletal_draw);
    }

    #[cfg(not(feature = "dev-tools"))]
    {
        let _ = player_pos;
        if let Some(ref mut encoder) = frame_encoder {
            state
                .render_ctx
                .encode_scene_multi_map(encoder, scene_maps, skeletal_draw);
        } else {
            state
                .render_ctx
                .render_scene_multi_map(scene_maps, skeletal_draw);
        }
    }

    state.frame_encoder = frame_encoder;
    crate::rooms::sh2ee_glb_hooks::render_room_glb_replacements(state, 1.0 / 60.0);
}

/// Appends real-time 3D combat debug hitboxes (`F2` `debug_collision_overlay`, matching
/// `SLPM_123.45` `clDbgDrawCharaColiPoly` `0x00143000` & `clDbgDrawHitPolygon` `0x00143440`):
/// exact enemy `CombatHitbox` cylinders, James's live weapon bone ray + reach preview, and
/// decaying player hit/miss & enemy attack segments.
#[cfg(feature = "dev-tools")]
fn append_combat_hitbox_debug_lines(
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

/// Returns `true` when the active 3D scene should render all resident tiles from
/// [`sh2_renderer::GpuOutdoorTilePool`] instead of a single fallback `.map`.
///
/// Matches PS2 `SLUS_202.28` `PlayableMain` (`0x0020b3c0` case `4`) + `draw_main` where
/// outdoor `DramaDemo` cutscenes (e.g. Stage 4 Graveyard `haka_agl` / `haka_agl_h` /
/// `haka_agl_i` at the 4-tile corner `(0, 0)` of `ca10`/`ca11`/`ca13`/`ca14`) render the
/// live multi-tile `LoadBg` outdoor pool rather than a single hardcoded `.map` (`SH2-196`).
fn should_use_outdoor_tile_pool(
    cutscene_active: bool,
    cutscene_stage_name: Option<&str>,
    active_map_source: crate::state::ActiveMapSource,
    pool_active_area: Option<sh2_core::world::OutdoorArea>,
    pool_resident_count: usize,
) -> bool {
    if active_map_source != crate::state::ActiveMapSource::Campaign || pool_resident_count == 0 {
        return false;
    }
    if !cutscene_active {
        return true;
    }
    match (cutscene_stage_name, pool_active_area) {
        (Some(stage_name), Some(area)) => {
            let prefix = area.prefix();
            stage_name.len() >= prefix.len()
                && stage_name[..prefix.len()].eq_ignore_ascii_case(prefix)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::should_use_outdoor_tile_pool;
    use crate::state::ActiveMapSource;
    use sh2_core::world::OutdoorArea;

    #[test]
    fn sh2_196_outdoor_tile_pool_stays_enabled_during_matching_campaign_drama_demo() {
        // Stage 4 Graveyard (`haka_agl` / `haka_agl_h` / `haka_agl_i`, stage_name = "ca11")
        // with `OutdoorArea::Ca` tiles resident must render the full multi-tile pool.
        assert!(should_use_outdoor_tile_pool(
            true,
            Some("ca11"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Ca),
            4,
        ));
        // Stage 5 Town East (`first_battle`, stage_name = "cb54") with `OutdoorArea::Cb` resident.
        assert!(should_use_outdoor_tile_pool(
            true,
            Some("cb54"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Cb),
            4,
        ));
        // Indoor cutscene (`er01` / `ob01`) or mismatched area must NOT use the outdoor pool.
        assert!(!should_use_outdoor_tile_pool(
            true,
            Some("er01"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Ca),
            4,
        ));
        assert!(!should_use_outdoor_tile_pool(
            true,
            Some("ca11"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Cb),
            4,
        ));
        // Empty pool or non-Campaign source must fall back to single map.
        assert!(!should_use_outdoor_tile_pool(
            true,
            Some("ca11"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Ca),
            0,
        ));
        assert!(!should_use_outdoor_tile_pool(
            true,
            Some("ca11"),
            ActiveMapSource::TestRoom(sh2_ui::menu::TestRoomKind::CombatArena),
            Some(OutdoorArea::Ca),
            4,
        ));
        // Normal Campaign outdoor gameplay continues to use the pool.
        assert!(should_use_outdoor_tile_pool(
            false,
            None,
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Ca),
            4,
        ));
    }
}
