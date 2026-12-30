//! In-Engine Real-Time 3D Cutscene Player (`Event/demoview.c`, `Chacter_Draw/clani.c`) (`SH2-63`).
//!
//! Modularized into:
//! - `anim_info`: 84-entry `DramaDemo_AnimInfo` table (`0x2ba080` PS2 / `0x88ed20` PC), light distance decay ramp (`0x50cff0`), and per-demo FOV scales.
//! - `catalog`: Curated `DRAMA_DEMO_CATALOG`, `DramaDemoPlayInfo`, `SubtitleWindow` (`adr_msg_time`), and `CutsceneSequenceStep`.
//! - `player`: Stateful `DramaDemoPlayer`, `CutsceneCameraSnapshot`, and `CutsceneActorRuntime`.

mod anim_info;
mod atmosphere;
mod catalog;
mod catalog_act1b;
mod catalog_act2a;
mod catalog_act2b;
mod catalog_bfw;
mod culling;
mod dog_room;
mod piston_kinematics;
mod player;
mod special_fx;
mod stage_fixes;
mod widescreen;

pub use anim_info::{
    demo_fov_scale_for_demo_no, demo_light_decay_bounds, demo_skip_last_fov_scale_for_demo_no,
    derive_demo_actor_anm_and_cls_paths, find_drama_demo_anim_info, DramaDemoAnimInfo,
    DEMO_LIGHT_DECAY_RAMP, DRAMA_DEMO_ANIM_INFO,
};
pub use atmosphere::{
    draw_env_time_of_day_scale, resolve_cutscene_room_id, AtmosphereEvalInput,
    AtmosphereGradingEvaluation, ScreenTransitionState, TreeLightingMode,
    CLOSET_DARKENED_AMBIENT_SCALE, CS_APT_RPT_FIGHT_DEMO_NO, CS_END_LEAVE_LETTER_DEMO_NO,
    CS_END_MARIA_LETTER_DEMO_NO, DRAW_ENV_TIME_OF_DAY_LUT, HOTEL_ROOM_312_SUNSET_TINT_RGB,
    MARIA_ENDING_HORIZON_FOG_RGB, R_HTL_RM_312_ID, R_LAB_BOTTOM_D_ID, R_LAB_TOP_H_ID,
    TIME_OF_DAY_APARTMENT_DAY, TIME_OF_DAY_CLOSET_DARKENED,
};
pub use catalog::{
    drama_demo_catalog_get, drama_demo_catalog_len, drama_demo_catalog_position_by_id,
    drama_demo_catalog_position_for_stage, find_drama_demo_by_id, find_drama_demo_by_no,
    find_drama_demo_for_stage, sequence_chain_for_demo_no, sequence_chain_for_stage_demo,
    CutsceneSequenceStep, DramaDemoPlayInfo, SubtitleWindow, DRAMA_DEMO_CATALOG,
    SUBTITLES_BP_EDI_1, SUBTITLES_BP_EDI_2, SUBTITLES_DEAI, SUBTITLES_DEAI_C, SUBTITLES_FIRE_AGL,
    SUBTITLES_FIRST_BATTLE, SUBTITLES_FIRST_TOILET, SUBTITLES_FUKATSU_A, SUBTITLES_GEKIJOU_A,
    SUBTITLES_GERO_EDI, SUBTITLES_HAKA_AGL, SUBTITLES_HAKA_AGL_H, SUBTITLES_HAKA_AGL_I,
    SUBTITLES_HEI_LAU, SUBTITLES_KAGIKERI, SUBTITLES_KAO, SUBTITLES_KILLER_EDI,
    SUBTITLES_KNIFE_AGL, SUBTITLES_MAR_DEAI_FULL, SUBTITLES_MAR_SAIKAI, SUBTITLES_MRY_YARINAOSHI_A,
    SUBTITLES_PAPA_AGL, SUBTITLES_PIANO_LAU, SUBTITLES_PIANO_LAU_E, SUBTITLES_RADIO_GERO,
    SUBTITLES_SANKAKU1, SUBTITLES_TENBOU, SUBTITLES_TOMATTA, SUBTITLES_VTR,
};
pub use catalog_act1b::{DRAMA_DEMO_CATALOG_ACT1B, SEQ_GO_TO_URA, SEQ_MAR_DEAD};
pub use catalog_act2a::ACT2A_DRAMA_DEMO_CATALOG;
pub use catalog_act2b::ACT2B_DRAMA_DEMO_CATALOG;
pub use catalog_bfw::{
    BFW_DRAMA_DEMO_CATALOG, SEQ_BFW_NAGERU_ENDING, SUBTITLES_BFW_GEKI, SUBTITLES_BFW_HENJEE,
    SUBTITLES_BFW_INAI, SUBTITLES_BFW_NAGERU, SUBTITLES_BFW_NO_ANSWER, SUBTITLES_BFW_WHAT_AMY,
    SUBTITLES_BFW_WHAT_AMY_ATO,
};
pub use culling::{
    camera_basis_vectors, is_actor_despawned_to_origin, is_sphere_inside_4x3_frustum,
    should_cull_parked_offscreen_actor, ActorBoundingSphere, ShotActorVisibility,
    DEFAULT_BOSS_BOUNDING_RADIUS, DEFAULT_HUMANOID_BOUNDING_RADIUS, DEFAULT_ITEM_BOUNDING_RADIUS,
    DEFAULT_PROP_BOUNDING_RADIUS, PARKED_ACTOR_VELOCITY_EPSILON,
};
pub use dog_room::{
    DogRoomLeversRenderCmd, DogRoomLeversState, DOG_CUTSCENE_TIMER_HZ, DOG_MODEL_OFFSET_TABLE,
    DOG_ROOM_PRELOAD_EVENT_INDEX, LEVERS_MODEL_OFFSET_TABLE, R_END_DOG_RM_ID, STAGE_END_DOG_ID,
};
pub use piston_kinematics::{
    is_piston_room_active, ClosetDoorReplacementState, CLOSET_BONUS_AUDIO_TRIGGER_FRAME,
    CLOSET_BONUS_AUDIO_WAV_PATH, CLOSET_DOOR_HIDE_END_FRAME, CLOSET_DOOR_HIDE_START_FRAME,
    CLOSET_DOOR_WORLD_MATRIX, DOORWAY_PISTON_INDEX, MODEL_KIND_CLOSET_DOOR,
};
pub use player::{
    CutsceneActorRuntime, CutsceneCameraSnapshot, DemoDeltaFrameHook, DemoVoiceBufferState,
    DramaDemoPlayer, DramaDemoStep,
};
pub use special_fx::{
    evaluate_eddie_boss_death_blur, evaluate_mary_boss_blur_factor, MotionBlurRampWindow,
    SpecialFxEvalInput, SpecialFxEvaluation, ANGELA_ABSTRACT_DADDY_BLUR_RAMPS,
    CS_HSP_BOSS_FINISH_DEMO_NO, CS_INTRO_BATHROOM_DEMO_NO, CS_PS_ANGELA_BOSS_START_DEMO_NO,
    CS_PS_MARIA_MEET_DEMO_NO, CS_TUNNEL_RADIO_DEMO_NO, EDDIE_BOSS_DEATH_TIMER_CHECK,
    EDDIE_BOSS_DEATH_TIMER_SCALE, FLESH_LIPS_CUTSCENE_MOTION_BLUR_FACTOR,
    FLESH_LIPS_DEATH_MOTION_BLUR_FACTOR, MARIA_JAIL_CELL_BLUR_FACTORS, MARY_BOSS_BLUR_SCALE,
    PS2_MOTION_BLUR_SCALE, SPECIAL_FX_REFERENCE_HEIGHT, TOILET_DOF_CLIP_FAR_MM,
    TOILET_DOF_CLIP_NEAR_MM, TOILET_DOF_FOCUS_DIST_MM, TOILET_DOF_FOCUS_Z_NDC,
    TOILET_DOF_STEP_PARAM, TOILET_DOF_STEP_PS2_PX,
};
pub use stage_fixes::{
    closet_cutscene_exit_camera_fov, closet_spawn_override, compute_demo_handgun_muzzle_ray,
    evaluate_eddie_laura_cutscene, evaluate_hei_lau_widescreen_entry,
    evaluate_maria_cutscene_replacement, evaluate_meeting_maria_fog_counters,
    observation_deck_border_alpha_factor, observation_deck_fog_bounds_x,
    observation_deck_wrap_particle_x, resolve_closet_post_cutscene_spawn, ClosetCutsceneFixState,
    ClosetGunshotTracker, EddieLauraCutsceneState, FinalBossRoomFixState,
    HeiLauWidescreenEntryState, MariaCutsceneReplacementState, PistonRoomFixState,
    APT_307_CLOSET_SPAWN_POS_X, APT_307_CLOSET_SPAWN_POS_Z_SH2EE,
    APT_307_CLOSET_SPAWN_POS_Z_VANILLA, APT_307_CLOSET_SPAWN_ROT_X_SH2EE,
    APT_307_CLOSET_SPAWN_YAW_VANILLA, CLOSET_BLURRED_BARS_FIXED_DESPAWN_FRAME,
    CLOSET_BLURRED_BARS_HIDE_CAM_X, CLOSET_BLURRED_BARS_ORIG_DESPAWN_FRAME,
    CLOSET_DISABLE_FLASHLIGHT_CAM_X, CLOSET_DISABLE_SHADOW_CAM_X, CLOSET_EXIT_CAMERA_FOV_SH2EE,
    CLOSET_HANDGUN_MUZZLE_LOCAL_ORIGIN, CLOSET_HANDGUN_MUZZLE_LOCAL_TIP,
    CLOSET_HANDGUN_SHOT_FRAMES, CLOSET_MANNEQUIN_FIXED_DESPAWN_FRAME,
    CLOSET_MANNEQUIN_ORIG_DESPAWN_FRAME, CS_APT_RPT_CLOSET_DEMO_NO, CS_BOWL_LAURA_EDDIE_ID,
    CS_HTL_ALT_RPT_BOSS_INTRO_ID, CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO, CS_OUT_LAURA_ON_WALL_DEMO_NO,
    CS_PS_ANGELA_BOSS_FINISH_DEMO_NO, CS_TOWN_WEST_MARIA_MEET_DEMO_NO,
    EDDIE_LAURA_CUTSCENE_FADE_START_FRAME, EDDIE_LAURA_SECOND_HALF_OFFSET_FRAMES,
    FINAL_BOSS_EXTENDED_DRAW_DISTANCE, FINAL_BOSS_JAMES_ELEVATION_THRESHOLD_Y,
    FINAL_BOSS_LOWERED_SPAWN_Y, HEI_LAU_JAMES_AUTHORED_WALK_START_FRAME,
    HEI_LAU_JAMES_PREROLL_START_FRAME, HEI_LAU_JAMES_WALK_VELOCITY_PER_FRAME,
    MEETING_MARIA_FOG_COUNTER_ONE_FIXED, MEETING_MARIA_FOG_COUNTER_ONE_ORIG,
    MEETING_MARIA_FOG_COUNTER_TWO_FIXED, MEETING_MARIA_FOG_COUNTER_TWO_ORIG,
    OBSERVATION_DECK_FOG_BORDER_WIDTH, OBSERVATION_DECK_FOG_PARTICLE_MAX,
    OBSERVATION_DECK_ORIG_MAX_POS_X, OBSERVATION_DECK_ULTRAWIDE_MAX_POS_X,
    PISTON_DOORWAY_PROP_OFFSET, PISTON_ROOM_DOOR_OPEN_CAM_X, R_APT_E_RM_307_ID, R_FINAL_BOSS_RM_ID,
    R_HTL_ALT_RPT_BOSS_RM_ID,
};
pub use widescreen::{
    authored_4x3_fov_radians, compute_widescreen_scr_z, compute_widescreen_vertical_fov_radians,
    CutsceneBorderMode, CutsceneWidescreenMode, AUTHORED_4X3_ASPECT, SH2EE_16X9_SCR_Z_ZOOM,
    STANDARD_16X9_ASPECT, SUPER_ULTRAWIDE_32X9_ASPECT, ULTRAWIDE_21X9_ASPECT,
};

/// Native keyframe rate of Silent Hill 2 `.dds`, `.anm`, and `.cls` cutscene data (30.0 FPS).
pub const CUTSCENE_NATIVE_FPS: f32 = 30.0;

/// Base stream number offset for `data/sound/adx/voice/voice.afs` (`stream_no = 60000 + afs_index` in 0-based AFS indexing).
pub const VOICE_AFS_STREAM_BASE: i32 = 60000;

/// Empty open right-hand skeletal pose index (`PlayerCheckModelParts` `SLUS_202.28` `0x001098d0`).
pub const JAMES_EMPTY_RIGHT_HAND_POSE: u8 = 3;

/// Empty open left-hand skeletal pose index (`PlayerCheckModelParts` `SLUS_202.28` `0x001098d0`,
/// retail PC `sh2pc.exe` `FUN_0052fa50` `0x0052fa50:8517`, `0x0e` = `14`).
pub const JAMES_EMPTY_LEFT_HAND_POSE: u8 = 0x0e;

/// Returns `true` when James's equipped right-hand weapon mesh should be hidden during an active
/// `.dds` cutscene (`CutsceneUnequip`, `Patches/RemoveWeaponFromCutscene.cpp`) (`SH2-83`).
///
/// In strict 1:1 Vanilla PS2 mode (`enable_cutscene_unequip == false`), the equipped weapon remains
/// visible in James's right hand during `.dds` cutscenes.
#[must_use]
pub const fn should_unequip_weapon_in_cutscene(
    enable_cutscene_unequip: bool,
    is_dds_cutscene_active: bool,
) -> bool {
    enable_cutscene_unequip && is_dds_cutscene_active
}

/// Resolves James's active right-hand skeletal pose index (`3..=13`) accounting for
/// `CutsceneUnequip` (`Patches/RemoveWeaponFromCutscene.cpp`) and `PlayerCheckModelParts`
/// (`SLUS_202.28` `0x001098d0`) (`SH2-83`).
#[must_use]
pub const fn effective_right_hand_pose(
    weapon: crate::combat::WeaponGrip,
    enable_cutscene_unequip: bool,
    is_dds_cutscene_active: bool,
) -> u8 {
    if should_unequip_weapon_in_cutscene(enable_cutscene_unequip, is_dds_cutscene_active) {
        JAMES_EMPTY_RIGHT_HAND_POSE
    } else {
        weapon.right_hand_pose_index()
    }
}

/// Resolves James's active left-hand skeletal pose index (`14..=20` / `0x0e..=0x14`) accounting
/// for `CutsceneUnequip` (`Patches/RemoveWeaponFromCutscene.cpp`) and `PlayerCheckModelParts`
/// (`SLUS_202.28` `0x001098d0`, `sh2pc.exe` `FUN_0052fa50` `0x0052fa50:8433-8519`) (`SH2-391`).
#[must_use]
pub const fn effective_left_hand_pose(
    weapon: crate::combat::WeaponGrip,
    hand_state: crate::combat::PlayerHandPoseState,
    enable_cutscene_unequip: bool,
    is_dds_cutscene_active: bool,
) -> u8 {
    if should_unequip_weapon_in_cutscene(enable_cutscene_unequip, is_dds_cutscene_active) {
        JAMES_EMPTY_LEFT_HAND_POSE
    } else {
        weapon.left_hand_pose_index(hand_state)
    }
}

/// Returns whether Pyramid Head (`red.mdl`, `0x208`) has his Great Knife (`pose_index == 3`)
/// equipped during an in-engine `.dds` cutscene.
///
/// Verified against `SLUS_202.28` `Chacter/m3_red.c` `shCharacterSetWeaponRED` (`0x0011caf0`,
/// `sh2gfw_Set_JMSequip(param_1, 0, 0, param_2 == 0 ? 0 : 3)`) and all retail `sh2pc.exe` callers
/// of `FUN_0053d780` (`0x0053d780`):
/// - `0x0059909a` (Stage 9 `ev_prog[1]`, `demo_no == 14` `sankaku1` Room 307 Closet Cutscene):
///   calls `FUN_0053d780(red_chara, 0)` -> unarmed (`false`, hides Great Knife `pose_index == 3`).
/// - `0x00596200` (Stage 12 `apart_stair` boss intro): calls `FUN_0053d780(red_chara, 1)` -> armed (`true`).
#[must_use]
pub const fn demo_pyramid_head_has_great_knife(demo_no: u16) -> bool {
    demo_no != CS_APT_RPT_CLOSET_DEMO_NO
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_assets::formats::demo::parse_demo_dds;

    #[test]
    fn test_drama_demo_anim_info_table_integrity() {
        assert_eq!(DRAMA_DEMO_ANIM_INFO.len(), 84);
        let jms = find_drama_demo_anim_info("hhh_jms_pos").expect("hhh_jms_pos must exist");
        assert_eq!(jms.kind_id, 0x0103);
        assert_eq!(jms.model_id, 0);
        assert_eq!(jms.start_aid, 1000);
        assert_eq!(jms.end_aid, 1165);

        let agl = find_drama_demo_anim_info("agl_pos").expect("agl_pos must exist");
        assert_eq!(agl.kind_id, 0x0107);
        assert_eq!(agl.start_aid, 3500);
        assert_eq!(agl.end_aid, 3531);

        let (anm, cls) =
            derive_demo_actor_anm_and_cls_paths("data/demo/haka_agl/haka_agl.dds", "agl_pos");
        assert_eq!(anm, "data/demo/haka_agl/agl.anm");
        assert_eq!(cls.as_deref(), Some("data/demo/haka_agl/agl.cls"));

        let (hei_anm, hei_cls) =
            derive_demo_actor_anm_and_cls_paths("data/demo/hei_lau/hei_lau_a.dds", "hhl_jms_pos");
        assert_eq!(hei_anm, "data/demo/hei_lau/hhl_jms.anm");
        assert_eq!(hei_cls.as_deref(), Some("data/demo/hei_lau/hhl_jms.cls"));
    }

    #[test]
    fn test_light_decay_ramp_and_fov_scales() {
        assert_eq!(demo_light_decay_bounds(800.0), (500.0, 2000.0));
        assert_eq!(demo_light_decay_bounds(1800.0), (1000.0, 3000.0));
        assert_eq!(demo_light_decay_bounds(20000.0), (3000.0, 7500.0));

        // Retail `sh2pc.exe` `FUN_004a13c0` (`DdsPlay`, `.data` `0x0088fa44..0x0088fa4c`).
        assert_eq!(demo_fov_scale_for_demo_no(1).to_bits(), 1.0_f32.to_bits());
        assert_eq!(demo_fov_scale_for_demo_no(7).to_bits(), 0x3f8ccccd);
        assert_eq!(demo_fov_scale_for_demo_no(90).to_bits(), 0x3f68f5c3);
        assert_eq!(demo_fov_scale_for_demo_no(93).to_bits(), 0x3f68f5c3);
        assert_eq!(demo_fov_scale_for_demo_no(100).to_bits(), 0x3fc00000);

        // Retail `sh2pc.exe` `FUN_004a09f0` (`DramaDemoSkipLast`, `.data` `0x0088fa40`).
        assert_eq!(
            demo_skip_last_fov_scale_for_demo_no(7).to_bits(),
            0x3f933333
        );
        assert_eq!(
            demo_skip_last_fov_scale_for_demo_no(1).to_bits(),
            1.0_f32.to_bits()
        );
        assert_eq!(
            demo_skip_last_fov_scale_for_demo_no(90).to_bits(),
            1.0_f32.to_bits()
        );
        assert_eq!(
            demo_skip_last_fov_scale_for_demo_no(93).to_bits(),
            1.0_f32.to_bits()
        );
        assert_eq!(
            demo_skip_last_fov_scale_for_demo_no(100).to_bits(),
            1.0_f32.to_bits()
        );
    }

    #[test]
    fn test_drama_demo_player_with_retail_tenbou_and_haka_agl() {
        let root = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";
        let tenbou_path = format!("{root}/data/demo/tenbou/tenbou.dds");
        if !std::path::Path::new(&tenbou_path).exists() {
            return;
        }

        let info = find_drama_demo_by_id("tenbou").expect("tenbou in catalog");
        assert_eq!(info.voice_afs_index(), Some(118));
        let dds_bytes = std::fs::read(&tenbou_path).expect("read tenbou.dds");
        let dds = parse_demo_dds(&dds_bytes).expect("parse tenbou.dds");

        let mut player = DramaDemoPlayer::new(*info, dds, false);
        assert!(player.locks_gameplay_input());
        assert_eq!(player.actors.len(), 1);
        assert_eq!(player.actors[0].actor_name, "hhh_jms_pos");
        assert!(!player.voice_started);

        // Tick 1 requests `0x80` stream preload; tick 2 advances `scene_frame` to 750.0 while
        // `scene_frame` at entry was 1.0 (< `stream_start` 246, `demoview.c:101`); tick 3 sees
        // `scene_frame >= stream_start` and triggers `0x100` voice playback.
        player.tick(1.0 / 30.0, true);
        assert!(player.voice_preload_requested);
        assert!(!player.voice_started);
        player.tick(749.0 / 30.0, true);
        assert!(!player.voice_started);
        player.tick(1.0 / 30.0, true);
        assert!(player.voice_started);
        assert!(player.pending_voice_trigger);
        assert_eq!(player.active_subtitle_msg_id, Some(7));
        assert!(player.camera.fov_y_radians > 0.1 && player.camera.fov_y_radians < 2.5);
        let view = player.camera.view_matrix();
        assert!(!view.is_nan());

        player.skip();
        assert_eq!(player.step, DramaDemoStep::Finished);
        assert!(!player.locks_gameplay_input());
        assert!(player.pending_voice_stop);
        let (final_pos, final_yaw) = player
            .player_handoff_transform()
            .expect("James handoff transform");
        assert!(final_pos.is_finite());
        assert!((final_yaw - std::f32::consts::PI).abs() < 1e-5);
    }

    #[test]
    fn test_all_drama_demo_catalog_assets_exist_and_parse() {
        let root = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";
        if !std::path::Path::new(&format!("{root}/data/demo/tenbou/tenbou.dds")).exists() {
            return;
        }

        for entry in DRAMA_DEMO_CATALOG {
            let dds_full = format!("{root}/{}", entry.dds_path);
            let dds_bytes = std::fs::read(&dds_full)
                .unwrap_or_else(|e| panic!("Missing .dds for {}: {} ({e})", entry.id, dds_full));
            let dds = parse_demo_dds(&dds_bytes)
                .unwrap_or_else(|e| panic!("Failed to parse {}: {e}", entry.dds_path));
            assert!(dds.header.total_frames > 0, "{} has 0 frames", entry.id);

            let mes_full = format!("{root}/{}", entry.mes_path);
            let mes_bytes = std::fs::read(&mes_full)
                .unwrap_or_else(|e| panic!("Missing .mes for {}: {} ({e})", entry.id, mes_full));
            let mes = sh2_assets::formats::mes::parse_mes(&mes_bytes)
                .unwrap_or_else(|e| panic!("Failed to parse {}: {e}", entry.mes_path));
            assert!(!mes.messages.is_empty(), "{} has empty .mes", entry.id);

            let map_full = format!("{root}/data/{}", entry.stage_map_path);
            assert!(
                std::path::Path::new(&map_full).exists(),
                "Missing stage .map for {}: {}",
                entry.id,
                map_full
            );
        }

        // Verify multi-segment `.anm`/`.cls` frame offsets (`mar_deai_e` = 1546, `papa_agl` = 438,
        // `piano_lau` Laura = 226, `piano_lau_e` James = 1679 & Laura = 1905)
        let deai_e = find_drama_demo_by_id("deai").expect("deai in catalog");
        assert_eq!(deai_e.anm_frame_offset, 1546);

        let papa_b = find_drama_demo_by_id("papa_agl").expect("papa_agl in catalog");
        assert_eq!(papa_b.anm_frame_offset, 438);

        let piano_b = find_drama_demo_by_id("piano_lau").expect("piano_lau in catalog");
        let piano_b_dds =
            parse_demo_dds(&std::fs::read(format!("{root}/{}", piano_b.dds_path)).unwrap())
                .unwrap();
        let piano_b_player = DramaDemoPlayer::new(*piano_b, piano_b_dds, false);
        let jms_b = piano_b_player
            .actors
            .iter()
            .find(|a| a.actor_name == "hhh_jms_pos")
            .unwrap();
        let lau_b = piano_b_player
            .actors
            .iter()
            .find(|a| a.actor_name == "lau_pos")
            .unwrap();
        assert_eq!(jms_b.anm_frame_offset, 0);
        assert_eq!(lau_b.anm_frame_offset, 226);

        let piano_e = find_drama_demo_by_id("piano_lau_e").expect("piano_lau_e in catalog");
        let piano_e_dds =
            parse_demo_dds(&std::fs::read(format!("{root}/{}", piano_e.dds_path)).unwrap())
                .unwrap();
        let piano_e_player = DramaDemoPlayer::new(*piano_e, piano_e_dds, false);
        let jms_e = piano_e_player
            .actors
            .iter()
            .find(|a| a.actor_name == "hhh_jms_pos")
            .unwrap();
        let lau_e = piano_e_player
            .actors
            .iter()
            .find(|a| a.actor_name == "lau_pos")
            .unwrap();
        assert_eq!(jms_e.anm_frame_offset, 1679);
        assert_eq!(lau_e.anm_frame_offset, 1905);
        assert_eq!(lau_e.cls_frame_offset, 1905);

        // Verify NPC `.anm` gameplay base-clip prefix vs `.cls` facial morph offset separation:
        // In `haka_agl`, Angela's `agl.anm` prepends 156 gameplay frames (`4169 - 4013 = 156`),
        // whereas `agl.cls` starts at frame 0 (`4013` frames).
        let haka = find_drama_demo_by_id("haka_agl").expect("haka_agl in catalog");
        let haka_dds =
            parse_demo_dds(&std::fs::read(format!("{root}/{}", haka.dds_path)).unwrap()).unwrap();
        let haka_player = DramaDemoPlayer::new(*haka, haka_dds, false);
        let agl_haka = haka_player
            .actors
            .iter()
            .find(|a| a.actor_name == "agl_pos")
            .unwrap();
        assert_eq!(agl_haka.anm_frame_offset, 156);
        assert_eq!(agl_haka.cls_frame_offset, 0);

        // In `papa_agl` (Part 2, starting after 438-frame `papa_agl_a`), Angela's `agl.anm` has
        // `438 + 69 = 507` offset, while `agl.cls` has `438` offset.
        let papa_dds =
            parse_demo_dds(&std::fs::read(format!("{root}/{}", papa_b.dds_path)).unwrap()).unwrap();
        let papa_player = DramaDemoPlayer::new(*papa_b, papa_dds, false);
        let agl_papa = papa_player
            .actors
            .iter()
            .find(|a| a.actor_name == "agl_pos")
            .unwrap();
        assert_eq!(agl_papa.anm_frame_offset, 507);
        assert_eq!(agl_papa.cls_frame_offset, 438);
    }

    /// Verifies 1:1 `first_toilet` (`demo_no = 1`, `sh2pc.exe` `0x008e7ed0`) voice trigger timing
    /// (`stream_no = 60117` -> `voice.afs[117]`, `stream_start = 246`), subtitle synchronization
    /// (`adr_msg_time` `0x008e7ec8` = `579..786`), and `toilet.bik` -> `first_toilet` handoff (`SH2-188`).
    #[test]
    fn test_sh2_188_first_toilet_voice_trigger_and_subtitle_sync() {
        let info = find_drama_demo_by_id("first_toilet").expect("first_toilet in catalog");
        assert_eq!(info.demo_no, 1);
        assert_eq!(info.stream_no, 60117);
        assert_eq!(info.voice_afs_index(), Some(117));
        assert_eq!(info.stream_start, 246);
        assert_eq!(info.msg_start, 0);
        assert_eq!(info.subtitle_windows, &[SubtitleWindow::new(0, 579, 786)]);

        let fmv = crate::campaign::cutscene_handoff::evaluate_auto_stage_fmv(
            2,
            &crate::events::EventFlags::default(),
            &std::collections::HashSet::new(),
        )
        .expect("Stage 2 must trigger toilet.bik -> first_toilet");
        assert_eq!(fmv.movie_id, "toilet");
        let post_demo = fmv.post_demo.expect("toilet.bik must chain first_toilet");
        assert_eq!(post_demo.demo_no, 1);

        let root = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";
        let dds_path = format!("{root}/{}", info.dds_path);
        if !std::path::Path::new(&dds_path).exists() {
            return;
        }
        let dds_bytes = std::fs::read(&dds_path).expect("read first_toilet.dds");
        let dds = parse_demo_dds(&dds_bytes).expect("parse first_toilet.dds");
        assert_eq!(dds.header.total_frames, 788);

        let mut player = DramaDemoPlayer::new(*info, dds, false);
        // Tick 1 requests `_demo_status |= 0x80` preload; voice must not trigger before frame 246.
        player.tick(1.0 / 30.0, true);
        assert!(player.voice_preload_requested);
        assert!(!player.voice_started);
        assert!(!player.pending_voice_trigger);

        for _ in 0..244 {
            player.tick(1.0 / 30.0, true);
            assert!(!player.voice_started);
        }
        // Frame 246 crosses `stream_start` -> triggers `voice.afs[117]` (`_demo_status |= 0x100`).
        player.tick(1.0 / 30.0, true);
        player.tick(1.0 / 30.0, true);
        assert!(player.voice_started);
        assert!(player.pending_voice_trigger);
        player.pending_voice_trigger = false;

        // Sync to `voice.afs[117]` speech window (`11.1s` into track -> frame `246 + 1 + 333 = 580`).
        player.tick_with_voice_sync(1.0 / 30.0, true, Some(11.1));
        assert_eq!(player.active_subtitle_msg_id, Some(0));

        // After voice finishes (`14.92s` -> frame 694), advance past frame 788 to completion.
        player.tick_with_voice_sync(220.0 / 30.0, true, None);
        assert_eq!(player.step, DramaDemoStep::Finished);
    }
}
