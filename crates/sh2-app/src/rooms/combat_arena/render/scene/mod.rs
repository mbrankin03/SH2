//! 3D scene draw submission: skeletal meshes, planar mirror reflections, active GPU map selection,
//! and optional collision wireframe overlay.

#[cfg(feature = "dev-tools")]
mod debug_lines;

#[cfg(feature = "dev-tools")]
use debug_lines::append_combat_hitbox_debug_lines;

use super::visibility::sync_map_geo_visibility_overrides;
use crate::state::AppState;
use sh2_ui::menu::TestRoomKind;
use smallvec::SmallVec;

pub(super) fn submit_scene_draw(state: &mut AppState, is_in_game: bool, player_pos: glam::Vec3) {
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
    let (mirror_room_id, is_ob01, room_id) = {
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
        let is_ob01 = active_room_name.eq_ignore_ascii_case("ob01");
        let room_id =
            sh2_renderer::GpuMap::parse_base_room_id_from_map_name(active_room_name) as u8;
        (mirror_id, is_ob01, room_id)
    };
    sync_map_geo_visibility_overrides(state, is_ob01, room_id, cutscene_active, player_pos);

    let mut frame_encoder = state.frame_encoder.take();

    {
        // Collect skeletal draw items (player, companion Maria, Toluca Lake boat, active enemies, and
        // live campaign NPCs/props/pickups; or multi-actor cutscene cast) on stack-backed SmallVecs
        // to eliminate per-frame heap allocations (`SH2-296`).
        let mut gameplay_draw: SmallVec<[sh2_renderer::SkeletalDrawItem<'_>; 64]> = SmallVec::new();
        let mut cutscene_draw: SmallVec<[sh2_renderer::SkeletalDrawItem<'_>; 32]> = SmallVec::new();
        let skinned_enemies = &state.skinned_enemies_scratch[..state.skinned_enemies_count];

        if cutscene_active {
            let skip_native_closet_door = state.sh2ee_b_doo_glb.is_some()
                && state.configured_sh2ee_world_fixes()
                && state
                    .drama_demo_session
                    .as_ref()
                    .is_some_and(|s| s.player.closet_door.render_replacement_door);
            if let Some(ref session) = state.drama_demo_session {
                for (actor, asset_opt) in session
                    .player
                    .actors
                    .iter()
                    .zip(session.actor_assets.iter())
                {
                    if !actor.visible {
                        continue;
                    }
                    if skip_native_closet_door
                        && actor
                            .anim_info
                            .is_some_and(|info| info.mdl_path.ends_with("b_doo.mdl"))
                    {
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
                if state.active_map_source == crate::state::ActiveMapSource::Campaign {
                    // Keep static `Model_List` stage props (e.g. `piz.mdl` `0x055c` at
                    // `ACT1_BOWLING_MODEL_LIST[0]` `sh2pc.exe` `0x008daaf0` during `DramaDemo #26`
                    // `bp_edi_2`) visible unless that `chara_kind` is already animated by `.dds`.
                    state.campaign_stage_props.collect_draw_items_excluding(
                        &mut cutscene_draw,
                        |kind| {
                            session
                                .player
                                .actors
                                .iter()
                                .any(|a| a.anim_info.is_some_and(|info| info.kind_id == kind))
                        },
                    );
                }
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

            // Submit live Maria companion (`0x0105`, `lll_mar.mdl`) when accompanying James (`flag(15)`).
            if !state.active_maria && state.combat_arena.ai.maria.is_present {
                if let Some(ref mar) = state.companion_maria {
                    if !mar.skin_scratch.is_empty() {
                        gameplay_draw.push((
                            &mar.gpu_mesh,
                            mar.skin_scratch.as_slice(),
                            Some(mar.texture_bind_groups.as_slice()),
                        ));
                    }
                }
            }

            // Submit Stage 38 Toluca Lake rowboat (`0x010b`, `boat.mdl`) when active.
            if state.campaign_boat_render.is_some() {
                if let Some(ref boat) = state.campaign_boat_asset {
                    if !boat.skin_scratch.is_empty() {
                        gameplay_draw.push((
                            &boat.gpu_mesh,
                            boat.skin_scratch.as_slice(),
                            Some(boat.texture_bind_groups.as_slice()),
                        ));
                    }
                }
            }

            // Submit the active player's equipped hand-bone weapon `.mdl` (`wp_*.mdl` attached to bone
            // `0x23` = `35`) for both James (`chr/wp/`) and Maria (`chr2/wp/wp_colt.mdl`, `wp_chinanife.mdl`).
            if let Some(wp) = state.james_weapon_asset(state.combat_arena.player.weapon) {
                if !wp.skin_scratch.is_empty() {
                    gameplay_draw.push((
                        &wp.gpu_mesh,
                        wp.skin_scratch.as_slice(),
                        Some(wp.texture_bind_groups.as_slice()),
                    ));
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
                    .campaign_stage_models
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

        let (active_gpu_map, active_map_tex_bgs, active_companion_maps) = state
            .drama_demo_session
            .as_ref()
            .filter(|s| s.player.locks_gameplay_input() || campaign_in_demo)
            .and_then(|s| {
                s.stage_gpu_map
                    .as_deref()
                    .zip(s.stage_texture_bind_groups.as_ref())
                    .map(|(m, bgs)| (m, bgs, s.companion_stage_maps.as_slice()))
            })
            .unwrap_or((
                state.gpu_map.as_ref(),
                &state.map_texture_bind_groups,
                state.companion_gpu_maps.as_slice(),
            ));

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
            |block_no| state.outdoor_tile_pool.get_tile(block_no).is_some(),
        );
        let mut outdoor_draw_items: SmallVec<[sh2_renderer::MapDrawItem<'_>; 32]> = SmallVec::new();
        let mut indoor_draw_items: SmallVec<[sh2_renderer::MapDrawItem<'_>; 8]> = SmallVec::new();
        if !use_outdoor_pool {
            indoor_draw_items.push(sh2_renderer::MapDrawItem::new(
                active_gpu_map,
                Some(active_map_tex_bgs),
            ));
            for (comp_map, comp_bgs) in active_companion_maps {
                let bgs = if comp_bgs.is_empty() {
                    active_map_tex_bgs
                } else {
                    comp_bgs
                };
                indoor_draw_items
                    .push(sh2_renderer::MapDrawItem::new(comp_map.as_ref(), Some(bgs)));
            }
        }
        let scene_maps: &[sh2_renderer::MapDrawItem<'_>] = if use_outdoor_pool {
            outdoor_draw_items.extend(state.outdoor_tile_pool.draw_items_iter());
            &outdoor_draw_items
        } else {
            &indoor_draw_items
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
    }

    state.frame_encoder = frame_encoder;
    crate::rooms::sh2ee_glb_hooks::render_room_glb_replacements(state, 1.0 / 60.0);
}

/// Returns `true` when the active 3D scene should render all resident tiles from
/// [`sh2_renderer::GpuOutdoorTilePool`] instead of a single fallback `.map`.
///
/// During an active `DramaDemo` cutscene, the outdoor tile pool is selected only when the active
/// area prefix matches `cutscene_stage_name` **and** the cutscene's target tile block
/// (`GpuMap::parse_base_room_id_from_map_name`) is actually resident in the pool; otherwise we
/// fall back to `session.stage_gpu_map` (e.g. `cb54.map`, `ca11.map`, `cc07.map`) so outdoor
/// cutscenes never render into an empty fog void when a distant tile (e.g. `cb64`) is resident
/// (`SH2-411`).
fn should_use_outdoor_tile_pool(
    cutscene_active: bool,
    cutscene_stage_name: Option<&str>,
    active_map_source: crate::state::ActiveMapSource,
    pool_active_area: Option<sh2_core::world::OutdoorArea>,
    pool_resident_count: usize,
    is_block_resident: impl FnOnce(u16) -> bool,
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
            if stage_name.len() < prefix.len()
                || !stage_name[..prefix.len()].eq_ignore_ascii_case(prefix)
            {
                return false;
            }
            let block_no = sh2_renderer::GpuMap::parse_base_room_id_from_map_name(stage_name);
            block_no != 0 && is_block_resident(block_no)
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
        assert!(should_use_outdoor_tile_pool(
            true,
            Some("ca11"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Ca),
            4,
            |b| b == 11,
        ));
        assert!(should_use_outdoor_tile_pool(
            true,
            Some("cb54"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Cb),
            4,
            |b| b == 54,
        ));
        assert!(!should_use_outdoor_tile_pool(
            true,
            Some("er01"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Ca),
            4,
            |_| true,
        ));
        assert!(!should_use_outdoor_tile_pool(
            true,
            Some("ca11"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Cb),
            4,
            |_| true,
        ));
        assert!(!should_use_outdoor_tile_pool(
            true,
            Some("ca11"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Ca),
            0,
            |_| true,
        ));
        assert!(!should_use_outdoor_tile_pool(
            true,
            Some("ca11"),
            ActiveMapSource::TestRoom(sh2_ui::menu::TestRoomKind::CombatArena),
            Some(OutdoorArea::Ca),
            4,
            |_| true,
        ));
        assert!(should_use_outdoor_tile_pool(
            false,
            None,
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Ca),
            4,
            |_| false,
        ));
    }

    #[test]
    fn sh2_411_outdoor_tile_pool_disabled_when_cutscene_block_not_resident() {
        // Reproduces `note_20261226_143553`: only `cb64` is resident in `OutdoorArea::Cb` while
        // `first_battle` (`saisho.dds`) plays on `cb54` — must return `false` so `session.stage_gpu_map`
        // (`cb54.map`) renders instead of an empty grey fog void.
        assert!(!should_use_outdoor_tile_pool(
            true,
            Some("cb54"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Cb),
            1,
            |b| b == 64,
        ));
        // Once `cb54` IS resident in the pool, multi-tile pool rendering stays enabled.
        assert!(should_use_outdoor_tile_pool(
            true,
            Some("cb54"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Cb),
            2,
            |b| b == 54 || b == 55,
        ));
        // Same residency guard for Forest Trail (`ca04` resident vs `ca11` graveyard cutscene)
        // and Town West (`cc76` resident vs `cc07` Rosewater Park cutscene).
        assert!(!should_use_outdoor_tile_pool(
            true,
            Some("ca11"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Ca),
            1,
            |b| b == 4,
        ));
        assert!(!should_use_outdoor_tile_pool(
            true,
            Some("cc07"),
            ActiveMapSource::Campaign,
            Some(OutdoorArea::Cc),
            1,
            |b| b == 76,
        ));
    }
}
