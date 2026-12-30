use super::*;
use sh2_core::config::VideoOptions;
use sh2_core::fog::{
    BLUE_CREEK_FLASHLIGHT_FOG_NEAR_MM, BLUE_CREEK_ORIGINAL_FOG_NEAR_MM, R_APT_W_RM_208_209_ID,
    R_EDI_BOSS_CORRIDOR_ID, R_EDI_BOSS_RM_1_ID, R_EDI_BOSS_RM_2_ID,
};
use sh2_renderer::fog::FogUniforms;
use sh2_ui::menu::TestRoomKind;

#[test]
fn blue_creek_209_updates_fog_near_and_depth_coeffs_per_frame() {
    let room_id = resolve_ps2_room_id("ap28", TestRoomKind::ObservationDeck);
    assert_eq!(room_id, R_APT_W_RM_208_209_ID);

    let base = FogUniforms::default();
    let video = VideoOptions::default();

    let main_scenario = sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven;
    let (off_fog, off_eval) = evaluate_effective_room_fog(
        &base,
        "ap28",
        room_id,
        0.0,
        -500.0,
        false,
        false,
        main_scenario,
        &video,
        true,
    );
    let (on_fog, _on_eval) = evaluate_effective_room_fog(
        &base,
        "ap28",
        room_id,
        0.0,
        -500.0,
        true,
        false,
        main_scenario,
        &video,
        true,
    );
    let (vanilla_on_fog, _vanilla_eval) = evaluate_effective_room_fog(
        &base,
        "ap28",
        room_id,
        0.0,
        -500.0,
        true,
        false,
        main_scenario,
        &video,
        false,
    );

    assert!(!off_eval.outdoor_layers_enabled);
    assert_eq!(off_fog.layer2_params[3], 0.0);
    assert_eq!(off_fog.fog_near, BLUE_CREEK_ORIGINAL_FOG_NEAR_MM);
    assert_eq!(on_fog.fog_near, BLUE_CREEK_FLASHLIGHT_FOG_NEAR_MM);
    assert_eq!(vanilla_on_fog.fog_near, BLUE_CREEK_ORIGINAL_FOG_NEAR_MM);
    assert_ne!(off_fog.depth_fog_params, on_fog.depth_fog_params);
}

#[test]
fn final_boss_arena_updates_fog_uniforms_above_camera_y_threshold() {
    let room_id = resolve_ps2_room_id("ru73", TestRoomKind::ObservationDeck);
    let base = FogUniforms::default();
    let video = VideoOptions::default();

    let main_scenario = sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven;
    let (lower_fog, lower_eval) = evaluate_effective_room_fog(
        &base,
        "ru73",
        room_id,
        0.0,
        -12000.0,
        true,
        false,
        main_scenario,
        &video,
        true,
    );
    let (upper_fog, upper_eval) = evaluate_effective_room_fog(
        &base,
        "ru73",
        room_id,
        0.0,
        -16000.0,
        true,
        false,
        main_scenario,
        &video,
        true,
    );

    assert!(!lower_eval.final_boss_upper_override);
    assert!(upper_eval.final_boss_upper_override);
    // `FUN_0050e530` (`0x0050e530:9170-9175`) + SH2:EE `FinalAreaBoss1ASM` (`FogAdjustments.cpp:76-95`):
    // lower stairwell uses pitch-black fog (`[0, 0, 0]`) while upper rooftop uses `RU[15]` `0x64` storm-grey.
    assert_eq!(lower_fog.fog_color, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(
        upper_fog.fog_color,
        [100.0 / 255.0, 100.0 / 255.0, 100.0 / 255.0, 1.0]
    );
    assert!(upper_fog.fog_far > lower_fog.fog_far);
    assert_ne!(lower_fog.density, upper_fog.density);
    assert_ne!(lower_fog.depth_fog_params, upper_fog.depth_fog_params);
}

#[test]
fn eddie_meat_locker_rooms_resolve_and_reach_fog_blow_system() {
    let mut blow = sh2_renderer::fog::FogBlowSystem::new();
    for (stage_code, expected_id) in [
        ("ps185", R_EDI_BOSS_CORRIDOR_ID),
        ("ps189", R_EDI_BOSS_RM_1_ID),
        ("ps193", R_EDI_BOSS_RM_2_ID),
    ] {
        let room_id = resolve_ps2_room_id(stage_code, TestRoomKind::ObservationDeck);
        assert_eq!(room_id, expected_id);
        let (fog, eval) = evaluate_effective_room_fog(
            &FogUniforms::default(),
            stage_code,
            room_id,
            0.0,
            -500.0,
            true,
            false,
            sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven,
            &VideoOptions::default(),
            true,
        );
        // `SH2-392`: `ps185`/`ps189`/`ps193` are `FOG_ROOM` (`0x001a0760`) and run BOTH
        // `psGB.fcl` 3D cold-storage mist particles AND `FogBlowSystem` steam vents.
        assert!(eval.outdoor_layers_enabled);
        assert!(fog.density > 0.0);
        blow.set_room(room_id);
        assert_eq!(blow.active_room_id, expected_id);
    }
}

#[test]
fn sh2_238_indoor_rooms_never_inherit_observation_deck_grey_fog_or_fcl() {
    // Regression for SH2-238 (N11 ap22, N14/N15 ap50, and whole-game indoor rooms):
    // even when `active_test_room` is still `TestRoomKind::ObservationDeck` and `base_fog`
    // holds stale outdoor grey fog (`19000..33000 mm`), indoor campaign rooms must resolve to
    // pitch-black darkness with `outdoor_layers_enabled == false`, `particle_count == 0`, and
    // zero `obGB.fcl` fallback.
    let stale_outdoor_base = FogUniforms {
        fog_color: [0.2745, 0.2745, 0.2745, 1.0],
        fog_near: 19_000.0,
        fog_far: 33_000.0,
        layer2_params: [0.055, 1.4, 100.0, 1.0],
        ..FogUniforms::default()
    };
    let video = VideoOptions::default();

    for indoor_room in [
        "ap22", "ap50", "ap01", "ap30", "hp01", "hp50", "ps01", "ps70", "rr01", "bw01", "th01",
        "ma01",
    ] {
        let room_id = resolve_ps2_room_id(indoor_room, TestRoomKind::ObservationDeck);
        assert_ne!(
            room_id, R_OBSV_DECK_ID,
            "{indoor_room} must never fall back to R_OBSV_DECK_ID"
        );
        let (fog, eval) = evaluate_effective_room_fog(
            &stale_outdoor_base,
            indoor_room,
            room_id,
            0.0,
            -800.0,
            false,
            false,
            sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven,
            &video,
            true,
        );
        assert!(
            !eval.outdoor_layers_enabled,
            "{indoor_room} must disable 2D/3D outdoor fog layers"
        );
        assert_eq!(
            fog.layer2_params[3], 0.0,
            "{indoor_room} GPU outdoor_layers_enabled uniform must be 0.0"
        );
        assert_eq!(
            eval.particle_count, 0,
            "{indoor_room} must have zero outdoor fog particles"
        );
        if indoor_room == "ma01" {
            // Retail `MA_DrawEnvData[0]` (`0x00800d40`): `+0x9c = 0.1172`, `+0x1a0 = 128` -> `[15, 15, 15]`
            let expected = [15.0 / 255.0, 15.0 / 255.0, 15.0 / 255.0, 1.0];
            assert_eq!(fog.fog_color, expected);
        } else {
            assert_eq!(
                fog.fog_color,
                [0.0, 0.0, 0.0, 1.0],
                "{indoor_room} must fade to pitch-black darkness, not grey"
            );
        }
        if let Some(room_no) = indoor_room
            .strip_prefix("ap")
            .and_then(|s| s.parse::<u16>().ok())
        {
            let env = sh2_core::lighting::lookup_draw_env("AP", room_no).expect("AP DrawEnvData");
            let (expected_far, expected_near, _, _) = env.effective_fog_bounds(true);
            assert_eq!(fog.fog_near, expected_near);
            assert_eq!(fog.fog_far, expected_far);
        }
    }

    // Standalone empty-room ObservationDeck test room still falls back to `R_OBSV_DECK_ID`.
    assert_eq!(
        resolve_ps2_room_id("", TestRoomKind::ObservationDeck),
        R_OBSV_DECK_ID
    );
    // Non-fcl indoor room must NOT load `obGB.fcl`.
    let mut cache = super::StageFclCache::default();
    assert!(
        load_or_get_stage_fcl(&mut cache, "ap50", [0.0; 3], TestRoomKind::ObservationDeck)
            .is_none()
    );
    assert!(
        load_or_get_stage_fcl(&mut cache, "ap22", [0.0; 3], TestRoomKind::ObservationDeck)
            .is_none()
    );
}

#[test]
fn sh2_407_active_cutscene_stage_name_overrides_current_room_for_fog_and_postfx() {
    // During `knife_agl`, `DramaDemoPlayInfo::stage_name` is `"ap84"` (`AP_DrawEnvData[10]`
    // `0x007f7fd0`: `shadow_darkness=0`, `fog = 8000..12000` mm, `+0x9c = 1/128`,
    // `+0x1a0 = (128,128,128,128)` -> `FOGCOL = [1, 1, 1]`) even if `ScenarioState::current_room`
    // is `"ap92"` (`AP_DrawEnvData[17]` wildcard: `shadow_darkness=1`, `3000..7500` mm, `[0, 0, 0]`).
    let effective = resolve_active_atmosphere_room_code("ap92", Some("ap84"));
    assert_eq!(effective, "ap84");
    assert_eq!(resolve_active_atmosphere_room_code("ap92", None), "ap92");
    assert_eq!(
        resolve_active_atmosphere_room_code("ap92", Some("  ")),
        "ap92"
    );

    let video = VideoOptions::default();
    let main_scenario = sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven;
    let (ap84_fog, _) = evaluate_effective_room_fog(
        &FogUniforms::default(),
        effective,
        resolve_ps2_room_id(effective, TestRoomKind::ObservationDeck),
        0.0,
        -557.0,
        false,
        false,
        main_scenario,
        &video,
        true,
    );
    let (ap92_fog, _) = evaluate_effective_room_fog(
        &FogUniforms::default(),
        "ap92",
        resolve_ps2_room_id("ap92", TestRoomKind::ObservationDeck),
        0.0,
        -557.0,
        false,
        false,
        main_scenario,
        &video,
        true,
    );
    assert_eq!(ap84_fog.fog_near, 8000.0);
    assert_eq!(ap84_fog.fog_far, 12_000.0);
    assert_eq!(
        ap84_fog.fog_color,
        [1.0 / 255.0, 1.0 / 255.0, 1.0 / 255.0, 1.0]
    );
    assert_eq!(ap92_fog.fog_near, 3000.0);
    assert_eq!(ap92_fog.fog_far, 7500.0);
    assert_eq!(ap92_fog.fog_color, [0.0, 0.0, 0.0, 1.0]);
}

#[test]
fn sh2_506_stage_fcl_cache_hits_avoid_repeated_disk_reads_across_stage_boundaries() {
    use std::sync::Arc;

    // Minimal valid retail `.fcl` binary (`parse_fcl`: 12-byte `FclHeader` with zero records).
    let minimal_fcl = [0u8; 12];

    let tmp_dir =
        std::env::temp_dir().join(format!("sh2_506_fcl_cache_test_{}", std::process::id()));
    let ob_path = tmp_dir.join("data/bg/ob/obGB.fcl");
    let cb_path = tmp_dir.join("data/bg/cb/cbGB.fcl");
    std::fs::create_dir_all(ob_path.parent().expect("ob parent")).expect("create ob dir");
    std::fs::create_dir_all(cb_path.parent().expect("cb parent")).expect("create cb dir");
    std::fs::write(&ob_path, minimal_fcl).expect("write obGB.fcl");
    std::fs::write(&cb_path, minimal_fcl).expect("write cbGB.fcl");

    let mut cache = super::StageFclCache::with_game_root(tmp_dir.clone());
    assert_eq!(cache.disk_read_count(), 0);

    // 1. First lookup for `ob01` misses cache and reads disk once.
    let first_ob = cache
        .get_or_load_arc("ob01", [0.0; 3], TestRoomKind::ObservationDeck)
        .expect("obGB.fcl should parse");
    assert_eq!(cache.disk_read_count(), 1);

    // Remove the file on disk to guarantee subsequent lookups cannot touch the filesystem.
    std::fs::remove_file(&ob_path).expect("remove obGB.fcl");

    // 2. Second lookup for `ob01` hits cache with zero disk reads and identical Arc pointer.
    let second_ob = cache
        .get_or_load_arc("ob01", [0.0; 3], TestRoomKind::ObservationDeck)
        .expect("obGB.fcl should stay cached");
    assert_eq!(cache.disk_read_count(), 1);
    assert!(Arc::ptr_eq(&first_ob, &second_ob));

    // 3. Crossing to `cb54` loads `cbGB.fcl` once (`disk_read_count == 2`).
    let first_cb = cache
        .get_or_load_arc("cb54", [0.0; 3], TestRoomKind::ObservationDeck)
        .expect("cbGB.fcl should parse");
    assert_eq!(cache.disk_read_count(), 2);

    // 4. Crossing back to `ob01` hits the retained cache without re-reading disk.
    let third_ob = cache
        .get_or_load_arc("ob01", [0.0; 3], TestRoomKind::ObservationDeck)
        .expect("obGB.fcl should remain cached across stage transition");
    assert_eq!(cache.disk_read_count(), 2);
    assert!(Arc::ptr_eq(&first_ob, &third_ob));
    assert!(!Arc::ptr_eq(&first_ob, &first_cb));

    // 5. Missing `.fcl` probe (`ps189` -> `data/bg/ps/psGB.fcl`, absent in tmp_dir) is negatively
    // cached so repeated frames do not re-probe the filesystem.
    assert!(cache
        .get_or_load_arc("ps189", [0.0; 3], TestRoomKind::ObservationDeck)
        .is_none());
    assert_eq!(cache.disk_read_count(), 3);
    assert!(cache
        .get_or_load_arc("ps189", [0.0; 3], TestRoomKind::ObservationDeck)
        .is_none());
    assert_eq!(cache.disk_read_count(), 3);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
