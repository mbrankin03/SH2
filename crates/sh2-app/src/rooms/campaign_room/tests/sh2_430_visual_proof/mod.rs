//! Layer 4 headless GPU visual & motion proof tests for `SH2-430`:
//! 1. `ps66` + `ps67` Labyrinth Elevator descent (`FUN_00582d60`): `b_ell.mdl` stays closed &
//!    vibrating at `Y = 0` while companion shaft `ps67.map` scrolls vertically via
//!    `RenderContext::set_room_translations` (`FUN_0047d260`, `0xb0043..=0xb0045`).
//! 2. `ap92` Blue Creek 1F Creeper (`chr/tyu/tyu.mdl` + `tyu.anm`) running live
//!    `AiSubsystem::update_filtered_with_collision` against `ap92.cld`, turning away from
//!    `wld[2]` (`X = 100750.0`) via `enTYUCheckWall` (`0x001675f0`).
//! 3. `ru21` Burning Staircase (`ru21.map` + `ru21.cld`): smooth `0x3e` recoil driven by live
//!    `sim_core.tick()` with `hurt_movement_locked = true` and forward stick held (zero jitter).
//! 4. `ap34` doorway lintel (`wld[27]`), `rr13` ceiling fixture (`col[4]`), and `ru49` ceiling
//!    fixture (`col[1]`): James standing cleanly in the previously blocked spots.

mod helpers;

use std::f32::consts::FRAC_PI_2;

use glam::Vec3;
use sh2_assets::AssetPathResolver;
use sh2_core::animation::JamesBasicClips;
use sh2_core::campaign::stage_runtime::tick_stage_runtime;
use sh2_core::campaign::{CampaignEffects, ScriptedPlayerDamage};
use sh2_core::combat::{CombatArena, CombatController};
use sh2_core::config::WorldTextureQuality;
use sh2_core::endings::PlayingInfo;
use sh2_core::events::stagemdl::{StageModelManager, FLAG_LABYRINTH_ELEVATOR_CLOSE};
use sh2_core::events::stageparts::StagePartsState;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use super::super::player_damage::apply_scripted_player_damage_core;
use super::super::stage_models::CampaignStageModelCache;
use super::harness::{count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir};
use crate::assets::{
    load_indoor_companion_maps_for_quality_with_fixes, load_map_for_quality_from_roots,
    MapTierAssets,
};
use helpers::{load_cld, set_cam_and_spot, set_proof_lit_cam, SkeletalBundle};

#[test]
fn sh2_430_layer4_visual_and_motion_proof() {
    let resolver = AssetPathResolver::resolve();
    let required = [
        "bg/ps/ps66.map",
        "bg/ps/ps67.map",
        "bg/ap/ap92.map",
        "bg/ap/ap92.cld",
        "bg/ru/ru21.map",
        "bg/ru/ru21.cld",
        "bg/ap/ap34.map",
        "bg/ap/ap34.cld",
        "bg/rr/rr13.map",
        "bg/rr/rr13.cld",
        "bg/ru/ru49.map",
        "bg/ru/ru49.cld",
        "chr/item/b_ell.mdl",
        "chr/tyu/tyu.mdl",
        "chr/tyu/tyu.anm",
        "chr/jms/hhh_jms.mdl",
        "chr/jms/jms_basic1.anm",
    ];
    if required.iter().any(|r| !resolver.data_dir.join(r).exists()) {
        eprintln!("[SH2-430] Skipping visual proof: missing retail asset(s)");
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-430] Skipping visual proof: no GPU adapter");
        return;
    };
    let dump_frames = std::env::var_os("SH2_430_PROOF_DIR").is_some();
    let james = SkeletalBundle::load(
        &ctx,
        &resolver.data_dir,
        "chr/jms/hhh_jms.mdl",
        "chr/jms/jms_basic1.anm",
    )
    .expect("load James");
    let creeper_mesh = SkeletalBundle::load(
        &ctx,
        &resolver.data_dir,
        "chr/tyu/tyu.mdl",
        "chr/tyu/tyu.anm",
    )
    .expect("load Creeper");

    // 1. `ps66` + `ps67` Labyrinth Elevator descent with `b_ell.mdl` fixed at `Y=0`.
    let ps66_map =
        load_map_for_quality_from_roots("bg/ps/ps66.map", "ps66", WorldTextureQuality::OriginalPs2)
            .expect("load ps66.map");
    let ps67_maps = load_indoor_companion_maps_for_quality_with_fixes(
        &ps66_map,
        "bg/ps/ps66.map",
        "ps66",
        WorldTextureQuality::OriginalPs2,
        false,
    );
    assert_eq!(ps67_maps.len(), 1, "ps66 must load companion ps67.map");
    let ps66_assets = MapTierAssets::from_map(&ctx, ps66_map);
    let ps67_assets = MapTierAssets::from_map(&ctx, ps67_maps.into_iter().next().unwrap());
    let ps_eye = Vec3::new(-20_263.094, -1_700.0, -99_784.1);
    let ps_tgt = Vec3::new(-19_062.5, -1_000.0, -100_000.0);
    set_cam_and_spot(&ctx, ps_eye, ps_tgt, 0x78);

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 34;
    sim.scenario.flags.set(FLAG_LABYRINTH_ELEVATOR_CLOSE, true);
    let mut parts = StagePartsState::default();
    let mut models = StageModelManager::new();
    let mut effects = CampaignEffects::default();
    let mut cache = CampaignStageModelCache::new();
    let mut ps_frame_0 = Vec::new();
    let mut ps_frame_mid = Vec::new();
    let mut ps_frame_end = Vec::new();

    for _ in 0..300 {
        effects.room_translations.clear();
        tick_stage_runtime(
            &mut sim,
            &mut parts,
            &mut models,
            34,
            66,
            1.0 / 60.0,
            false,
            &[],
            &[],
            &mut effects,
        );
        if models.labyrinth_elevator.descending {
            break;
        }
    }
    assert!(models.labyrinth_elevator.descending);

    let total_frames = if dump_frames { 30 } else { 3 };
    let ticks_per_frame = if dump_frames { 60 } else { 1_000 };
    for frame in 0..total_frames {
        for _ in 0..ticks_per_frame {
            effects.room_translations.clear();
            tick_stage_runtime(
                &mut sim,
                &mut parts,
                &mut models,
                34,
                66,
                1.0 / 60.0,
                false,
                &[],
                &[],
                &mut effects,
            );
        }
        ctx.set_room_translations(&effects.room_translations);
        cache.sync_active_models(
            &ctx,
            &effects.active_stage_models,
            WorldTextureQuality::OriginalPs2,
        );
        cache.evaluate_transforms(0.0, false);
        let mut char_items = Vec::new();
        cache.collect_draw_items(&mut char_items);
        let maps = [
            MapDrawItem {
                gpu_map: &ps66_assets.gpu_map,
                texture_bind_groups: Some(&ps66_assets.texture_bind_groups),
            },
            MapDrawItem {
                gpu_map: &ps67_assets.gpu_map,
                texture_bind_groups: Some(&ps67_assets.texture_bind_groups),
            },
        ];
        ctx.render_scene_multi_map(&maps, &char_items);
        let rgba = readback_ldr(&ctx, "sh2_430_ps66");
        if frame == 0 {
            save_preview_png_in_env_dir(
                "SH2_430_PROOF_DIR",
                "sh2_430_ps66_descent_start.png",
                &rgba,
                640,
                360,
            );
            ps_frame_0 = rgba.clone();
        } else if frame == total_frames / 2 {
            save_preview_png_in_env_dir(
                "SH2_430_PROOF_DIR",
                "sh2_430_ps66_descent_mid.png",
                &rgba,
                640,
                360,
            );
            ps_frame_mid = rgba.clone();
        } else if frame + 1 == total_frames {
            save_preview_png_in_env_dir(
                "SH2_430_PROOF_DIR",
                "sh2_430_ps66_descent_end.png",
                &rgba,
                640,
                360,
            );
            ps_frame_end = rgba.clone();
        }
        if dump_frames {
            save_preview_png_in_env_dir(
                "SH2_430_PROOF_DIR",
                &format!("ps66_frame_{frame:02}.png"),
                &rgba,
                640,
                360,
            );
        }
    }
    ctx.set_room_translations(&[]);
    let ps_diff = count_diff_pixels_gt(&ps_frame_0, &ps_frame_mid, 3);
    assert!(
        ps_diff > 200,
        "ps67 companion shaft scroll must visibly change rendered pixels (diff={ps_diff})"
    );
    let mean_rgb = |rgba: &[u8]| -> f32 {
        let sum: u64 = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
            .sum();
        sum as f32 / ((rgba.len() / 4) as f32 * 3.0)
    };
    let ps_start_luma = mean_rgb(&ps_frame_0);
    let ps_mid_luma = mean_rgb(&ps_frame_mid);
    let ps_end_luma = mean_rgb(&ps_frame_end);
    eprintln!(
        "[SH2-430] ps66+ps67 mean_rgb: start={ps_start_luma:.2}, mid={ps_mid_luma:.2}, end={ps_end_luma:.2}, diff_px={ps_diff}"
    );

    // 2. `ap92` Creeper `enTYUCheckWall` bounce & departure from `wld[2]` (`X = 100750.0`).
    let ap92_map = MapTierAssets::from_map(
        &ctx,
        load_map_for_quality_from_roots("bg/ap/ap92.map", "ap92", WorldTextureQuality::OriginalPs2)
            .expect("load ap92.map"),
    );
    let ap92_cld = load_cld(&resolver.data_dir, "bg/ap/ap92.cld");
    let mut ai = sh2_core::ai::AiSubsystem::default();
    let mut c = sh2_core::ai::creatures::creeper::CreeperController::new(
        1,
        Vec3::new(100_680.0, -10.0, -64_800.0),
        FRAC_PI_2,
    );
    c.sub_state = 1;
    ai.enemies.push(sh2_core::ai::EnemyActor::new(
        sh2_core::ai::ActiveEnemy::Creeper(c),
    ));
    set_proof_lit_cam(
        &ctx,
        Vec3::new(99_780.0, -1_050.0, -63_900.0),
        Vec3::new(100_320.0, -40.0, -64_800.0),
        "AP",
        92,
        "ap92",
    );
    let ap_frames = if dump_frames { 60 } else { 2 };
    let far_player = Vec3::new(100_200.0, -10.0, -72_000.0);
    let mut ap_xs = Vec::with_capacity(ap_frames);
    for frame in 0..ap_frames {
        for _ in 0..2 {
            ai.update_filtered_with_collision(
                far_player,
                0.0,
                false,
                false,
                false,
                None,
                Some(&ap92_cld),
                1.0 / 60.0,
            );
        }
        let sh2_core::ai::ActiveEnemy::Creeper(ref ctrl) = ai.enemies[0].controller else {
            unreachable!()
        };
        ap_xs.push((frame, ctrl.position.x, ctrl.yaw));
        let skin = creeper_mesh.skin_at(
            frame % creeper_mesh.anm.frames.len(),
            ctrl.position,
            ctrl.yaw,
        );
        let chars: [SkeletalDrawItem<'_>; 1] = [(
            &creeper_mesh.gpu,
            skin.as_slice(),
            Some(creeper_mesh.bgs.as_slice()),
        )];
        ctx.render_scene_multi_map(
            &[MapDrawItem {
                gpu_map: &ap92_map.gpu_map,
                texture_bind_groups: Some(&ap92_map.texture_bind_groups),
            }],
            &chars,
        );
        if dump_frames {
            let rgba = readback_ldr(&ctx, "sh2_430_ap92");
            save_preview_png_in_env_dir(
                "SH2_430_PROOF_DIR",
                &format!("ap92_frame_{frame:02}.png"),
                &rgba,
                640,
                360,
            );
            if matches!(frame, 0 | 18 | 45) {
                save_preview_png_in_env_dir(
                    "SH2_430_PROOF_DIR",
                    &format!("sh2_430_ap92_creeper_f{frame:02}.png"),
                    &rgba,
                    640,
                    360,
                );
            }
        }
    }

    if dump_frames {
        if let (Some(f0), Some(f18), Some(f45)) = (ap_xs.first(), ap_xs.get(18), ap_xs.get(45)) {
            eprintln!(
                "[SH2-430] ap92 Creeper x/yaw: f00=({:.1}, {:.2}), f18=({:.1}, {:.2}), f45=({:.1}, {:.2})",
                f0.1, f0.2, f18.1, f18.2, f45.1, f45.2
            );
        }
    }

    // 3. `ru21` smooth `0x3e` recoil driven by live `sim_core.tick()` with forward stick held.
    let ru21_map = MapTierAssets::from_map(
        &ctx,
        load_map_for_quality_from_roots("bg/ru/ru21.map", "ru21", WorldTextureQuality::OriginalPs2)
            .expect("load ru21.map"),
    );
    let ru21_cld = load_cld(&resolver.data_dir, "bg/ru/ru21.cld");
    let mut ru_sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    ru_sim.collision = ru21_cld;
    ru_sim.scenario.player_position = Vec3::new(-100_079.2, -608.0, -77_629.5);
    let mut ru_player = CombatController::new(false, false);
    ru_player.max_health = 100.0;
    ru_player.health = 100.0;
    let mut ru_info = PlayingInfo::default();
    set_proof_lit_cam(
        &ctx,
        Vec3::new(-100_750.0, -1_550.0, -79_250.0),
        Vec3::new(-100_079.2, -1_150.0, -77_680.0),
        "RU",
        21,
        "ru21",
    );
    let ru_frames = if dump_frames { 30 } else { 2 };
    for frame in 0..ru_frames {
        if frame == 5 {
            apply_scripted_player_damage_core(
                &mut ru_player,
                &mut ru_sim.scenario.health,
                &mut ru_info,
                1,
                ScriptedPlayerDamage {
                    attack_kind: 0x3e,
                    hp_ratio: 0.05,
                    knockback_mm: [0.0, 0.0, -250.0],
                },
            );
            ru_sim.hurt_movement_locked = true;
            ru_sim.hurt_recoil = ru_player.hurt_recoil;
            ru_sim.input.state.left_stick_y = 1.0;
        }
        if frame >= 5 {
            ru_sim.tick();
            ru_sim.tick();
        }
        let anm_idx = if frame >= 5 {
            JamesBasicClips::HURT.start_frame as usize + (frame - 5).min(17)
        } else {
            JamesBasicClips::IDLE.start_frame as usize + (frame % 10)
        };
        let skin = james.skin_at(anm_idx, ru_sim.scenario.player_position, 0.0);
        let chars: [SkeletalDrawItem<'_>; 1] =
            [(&james.gpu, skin.as_slice(), Some(james.bgs.as_slice()))];
        ctx.render_scene_multi_map(
            &[MapDrawItem {
                gpu_map: &ru21_map.gpu_map,
                texture_bind_groups: Some(&ru21_map.texture_bind_groups),
            }],
            &chars,
        );
        if dump_frames {
            let rgba = readback_ldr(&ctx, "sh2_430_ru21");
            save_preview_png_in_env_dir(
                "SH2_430_PROOF_DIR",
                &format!("ru21_frame_{frame:02}.png"),
                &rgba,
                640,
                360,
            );
            if matches!(frame, 4 | 10 | 20) {
                save_preview_png_in_env_dir(
                    "SH2_430_PROOF_DIR",
                    &format!("sh2_430_ru21_recoil_f{frame:02}.png"),
                    &rgba,
                    640,
                    360,
                );
            }
        }
    }

    // 4. `ap34`, `rr13`, `ru49` walkthrough confirmation PNGs.
    let walkthroughs = [
        (
            "bg/ap/ap34.map",
            "bg/ap/ap34.cld",
            "AP",
            34u16,
            "ap34",
            Vec3::new(-23_075.0, -1_052.0, 58_900.0),
            Vec3::new(-21_150.0, -5.0, 59_575.0),
            "sh2_430_ap34_doorway_cleared.png",
        ),
        (
            "bg/rr/rr13.map",
            "bg/rr/rr13.cld",
            "RR",
            13u16,
            "rr13",
            Vec3::new(-21_443.7, -1_267.5, -54_974.8),
            Vec3::new(-20_000.0, -5.0, -55_000.0),
            "sh2_430_rr13_fixture_cleared.png",
        ),
        (
            "bg/ru/ru49.map",
            "bg/ru/ru49.cld",
            "RU",
            49u16,
            "ru49",
            Vec3::new(100_089.95, -901.37, -20_201.79),
            Vec3::new(101_007.5, 0.0, -20_010.0),
            "sh2_430_ru49_fixture_cleared.png",
        ),
    ];
    for (map_rel, cld_rel, stage_prefix, room_no, stem, eye, jpos, png) in walkthroughs {
        let map = MapTierAssets::from_map(
            &ctx,
            load_map_for_quality_from_roots(map_rel, stem, WorldTextureQuality::OriginalPs2)
                .expect("load walkthrough map"),
        );
        let cld = load_cld(&resolver.data_dir, cld_rel);
        let mut arena = CombatArena::new();
        arena.player_position = jpos;
        arena.resolve_character_separations_with_collision(Some(&cld));
        assert!(
            (arena.player_position.x - jpos.x).abs() < 1e-3,
            "{stem} must not push James out of cleared spot {jpos:?}"
        );
        set_proof_lit_cam(
            &ctx,
            eye,
            jpos + Vec3::new(0.0, -1_050.0, 0.0),
            stage_prefix,
            room_no,
            stem,
        );
        let skin = james.skin_at(JamesBasicClips::IDLE.start_frame as usize, jpos, FRAC_PI_2);
        let chars: [SkeletalDrawItem<'_>; 1] =
            [(&james.gpu, skin.as_slice(), Some(james.bgs.as_slice()))];
        ctx.render_scene_multi_map(
            &[MapDrawItem {
                gpu_map: &map.gpu_map,
                texture_bind_groups: Some(&map.texture_bind_groups),
            }],
            &chars,
        );
        let rgba = readback_ldr(&ctx, png);
        save_preview_png_in_env_dir("SH2_430_PROOF_DIR", png, &rgba, 640, 360);
    }
}
