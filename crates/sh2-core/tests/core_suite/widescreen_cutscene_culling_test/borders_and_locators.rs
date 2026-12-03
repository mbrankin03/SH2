use super::*;

#[test]
fn test_disable_cutscene_borders_auto_and_set_black_pillarboxes_21x9_32x9() {
    // 1. DisableCutsceneBorders = Auto hides top/bottom letterbox bars on 16:9, 21:9, and 32:9
    let bars_21_9 = CutsceneBorderBars::evaluate(
        3440.0,
        1440.0,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
        CutsceneBorderMode::Auto,
    );
    assert_eq!(bars_21_9.letterbox_f0_f1, (0.5, 0.5));
    assert!(!bars_21_9.letterbox_bars[0].is_non_empty());
    assert!(!bars_21_9.pillarbox_bars[0].is_non_empty());

    // In Pillarbox4x3 mode on 21:9 (3440x1440), left/right black pillarboxes are emitted
    let bars_pillar = CutsceneBorderBars::evaluate(
        3440.0,
        1440.0,
        CutsceneWidescreenMode::Pillarbox4x3,
        CutsceneBorderMode::Auto,
    );
    assert!(bars_pillar.pillarbox_bars[0].is_non_empty());
    assert!(bars_pillar.pillarbox_bars[1].is_non_empty());
    assert!((bars_pillar.pillarbox_bars[0].width() - 760.0).abs() < 1.0);

    // 2. SetBlackPillarBoxes (`PillarboxViewportLayout`) on 32:9 (5120x1440) for 16:9 and 4:3 2D media
    let layout_32_9 = PillarboxViewportLayout::for_aspect(5120.0, 1440.0, STANDARD_16X9_ASPECT);
    // 16:9 canvas on 5120x1440 is 2560px wide -> [1280.0 .. 3840.0]
    assert!((layout_32_9.canvas_left - 1280.0).abs() < 1e-3);
    assert!((layout_32_9.canvas_right - 3840.0).abs() < 1e-3);

    // Quad crossing the left pillarbox boundary (x: 1000..1560, u: 0.0..1.0) is clipped to 1280..1560 with u0 = 0.5
    let clipped = layout_32_9
        .clip_axis_aligned_quad(1000.0, 200.0, 1560.0, 400.0, 0.0, 0.0, 1.0, 1.0)
        .expect("partially visible quad");
    assert!((clipped.0 - 1280.0).abs() < 1e-3);
    assert!((clipped.4 - 0.5).abs() < 1e-3);

    // Quad completely inside the left pillarbox (x: 200..800) is discarded
    assert!(layout_32_9
        .clip_axis_aligned_quad(200.0, 200.0, 800.0, 400.0, 0.0, 0.0, 1.0, 1.0)
        .is_none());

    // Green player map marker inside active canvas is preserved; marker panned into pillarbox is culled
    let marker_in = [(2500.0, 700.0), (2510.0, 715.0), (2490.0, 715.0)];
    assert!(layout_32_9.clip_map_marker_triangle(marker_in).is_some());
    let marker_out = [(600.0, 700.0), (610.0, 715.0), (590.0, 715.0)];
    assert!(layout_32_9.clip_map_marker_triangle(marker_out).is_none());

    // OverlaySpriteQuad protruding past -256..256 is clipped to the active canvas
    let over_quad = OverlaySpriteQuad {
        sheet_name: "out/p_incar_map",
        vertices: [
            (-300.0, -100.0, 0.0, 0.0),
            (100.0, -100.0, 1.0, 0.0),
            (100.0, 100.0, 1.0, 1.0),
            (-300.0, 100.0, 0.0, 1.0),
        ],
        alpha: 1.0,
    };
    let clipped_tris = layout_32_9
        .map_and_clip_overlay_quad(&over_quad)
        .expect("protruding overlay quad clipped");
    for &(vx, _vy, u, _v) in &clipped_tris {
        assert!(vx >= layout_32_9.canvas_left - 1e-3 && vx <= layout_32_9.canvas_right + 1e-3);
        assert!((0.0..=1.0).contains(&u));
    }
}

#[test]
fn test_hei_lau_smooth_widescreen_entry_and_catalog_onscreen_actors_preserved() {
    // 1. Verify `sankaku1` (`demo_no == 14`) uses Wood Side Apt Room 307 (`bg/ap/ap18.map`)
    let sankaku_info = find_drama_demo_by_id("sankaku1").expect("sankaku1 in catalog");
    assert_eq!(sankaku_info.stage_map_path, "bg/ap/ap18.map");
    assert_eq!(sankaku_info.stage_name, "ap18");

    let base = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";
    let hei_path = format!("{base}/data/demo/hei_lau/hei_lau_a.dds");
    if !std::path::Path::new(&hei_path).exists() {
        return;
    }

    // 2. Verify `sankaku1` second mannequin (`mkn_2_pos`) has 2576-frame subclip offset in `mkn.anm`
    let sankaku_dds =
        parse_demo_dds(&std::fs::read(format!("{base}/{}", sankaku_info.dds_path)).unwrap())
            .unwrap();
    let sankaku_player = DramaDemoPlayer::new(*sankaku_info, sankaku_dds, false);
    let mkn1 = sankaku_player
        .actors
        .iter()
        .find(|a| a.actor_name == "mkn_1_pos")
        .unwrap();
    let mkn2 = sankaku_player
        .actors
        .iter()
        .find(|a| a.actor_name == "mkn_2_pos")
        .unwrap();
    assert_eq!(mkn1.anm_frame_offset, 0);
    assert_eq!(mkn2.anm_frame_offset, 2576);

    // 3. Verify `hei_lau` (`demo_no == 20`) smooth widescreen entry walk for James (`hhl_jms_pos`)
    let hei_info = find_drama_demo_by_id("hei_lau").expect("hei_lau in catalog");
    let hei_dds = parse_demo_dds(&std::fs::read(&hei_path).unwrap()).unwrap();
    let mut hei_player = DramaDemoPlayer::new_with_widescreen(
        *hei_info,
        hei_dds,
        ULTRAWIDE_21X9_ASPECT,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    );

    // Before frame 172.0, James is parked off-screen left and hidden, while Laura on the wall is visible
    hei_player.seek_to_frame(100.0, false);
    assert!(!hei_player.actors[0].visible);
    assert!(hei_player.actors[0].culled_offscreen_4x3);
    assert!(hei_player.actors[1].visible);

    // During frames 172.0..240.0, James is visible and walking smoothly from Z = 45620.3 to Z = 46492.07
    hei_player.seek_to_frame(172.0, false);
    assert!(hei_player.actors[0].visible);
    assert!((hei_player.actors[0].position.z - 45_620.31).abs() < 1.0);

    hei_player.seek_to_frame(206.0, false);
    assert!(hei_player.actors[0].visible);
    assert!((hei_player.actors[0].position.z - 46_056.19).abs() < 1.0);
    let walk_f = hei_player.actors[0].global_anm_frame(206.0);
    assert!(
        (240.0..=257.0).contains(&walk_f),
        "Pre-roll walk frame {walk_f} must oscillate within [240..257]"
    );

    // C^0 position and animation pose continuity across the 239.9 -> 240.0 hand-off
    hei_player.seek_to_frame(239.9, false);
    let pos_239_9 = hei_player.actors[0].position;
    let anm_239_9 = hei_player.actors[0].global_anm_frame(239.9);
    hei_player.seek_to_frame(240.0, false);
    let pos_240_0 = hei_player.actors[0].position;
    let anm_240_0 = hei_player.actors[0].global_anm_frame(240.0);
    assert!((pos_240_0 - pos_239_9).length() < 2.0);
    assert!((anm_240_0 - anm_239_9).abs() < 0.2);

    // 4. Verify on-screen main characters are never falsely culled in close-up / over-the-shoulder shots
    for (id, frame) in [
        ("gero_edi", 300.0),
        ("knife_agl", 200.0),
        ("bp_edi_1", 100.0),
        ("mar_saikai", 500.0),
        ("papa_agl_a", 50.0),
        ("papa_agl_a", 350.0),
        ("killer_edi", 400.0),
        ("radio_gero", 200.0),
        ("haka_agl", 2300.0),
    ] {
        let info = find_drama_demo_by_id(id).unwrap();
        let dds =
            parse_demo_dds(&std::fs::read(format!("{base}/{}", info.dds_path)).unwrap()).unwrap();
        let mut player = DramaDemoPlayer::new_with_widescreen(
            *info,
            dds,
            ULTRAWIDE_21X9_ASPECT,
            CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
        );
        player.seek_to_frame(frame, false);
        for actor in &player.actors {
            if actor.script_visible
                && !actor.actor_name.starts_with("i_")
                && !actor.actor_name.starts_with("b_")
                && !actor.actor_name.starts_with("pap_")
            {
                assert!(
                    actor.visible && !actor.culled_offscreen_4x3,
                    "On-screen actor {} in {id} at frame {frame} must not be culled (pos={:?}, eye={:?}, interest={:?})",
                    actor.actor_name,
                    actor.position,
                    player.camera.eye,
                    player.camera.interest,
                );
            }
        }
    }

    // 5. Verify genuinely parked off-screen actors (e.g. Laura in `bp_edi_2` & `vtr`, Boss Mary in `mry_yarinaoshi_a`) ARE culled
    for (id, frame, parked_offscreen_actor) in [
        ("bp_edi_2", 200.0, "lau_pos"),
        ("vtr_s", 100.0, "lau_pos"),
        ("piano_lau", 10.0, "hhh_jms_pos"),
        ("mry_yarinaoshi_a", 100.0, "bos_pos"),
    ] {
        let info = find_drama_demo_by_id(id).unwrap();
        let dds =
            parse_demo_dds(&std::fs::read(format!("{base}/{}", info.dds_path)).unwrap()).unwrap();
        let mut player = DramaDemoPlayer::new_with_widescreen(
            *info,
            dds,
            ULTRAWIDE_21X9_ASPECT,
            CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
        );
        player.seek_to_frame(frame, false);
        let actor = player
            .actors
            .iter()
            .find(|a| a.actor_name == parked_offscreen_actor)
            .unwrap();
        assert!(
            actor.culled_offscreen_4x3 && !actor.visible,
            "Parked off-screen actor {parked_offscreen_actor} in {id} at frame {frame} must be culled"
        );
    }

    let _ = Vec3::ZERO;
}

#[test]
fn test_maria_and_eddie_softimage_locator_visibility_and_model_anm_cls_evaluation() {
    let base = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";
    let deai_e_path = format!("{base}/data/demo/mar_deai/mar_deai_e.dds");
    if !std::path::Path::new(&deai_e_path).exists() {
        return;
    }

    // 1. In `SLUS_202.28` (`DdsPlay` at `0x1b2348`) and `sh2pc.exe` (`0x4a1ca3`), `DdsPlayCharacter`
    // sub_key `c == 2` (`DemoCharOp::Visible(false)`) only records whether the `*_pos` null locator
    // was hidden in the Softimage 3D viewport when exported (`0x11337d0` PS2 / `0x94dfe4` PC is never
    // read by `DdsPlay`). Verify Maria (`hhh_mar_pos`) and James (`hhh_jms_pos`) are both visible
    // throughout `deai_c` (`mar_deai_c.dds`), `deai` (`mar_deai_e.dds`, including frame 78),
    // `mar_deai_full` (`mar_deai.dds`), and `mar_saikai` (`mar_saikai.dds`).
    for (id, frames) in [
        (
            "deai_c",
            &[0.0f32, 78.0, 200.0, 500.0, 730.0, 966.0, 1500.0][..],
        ),
        (
            "deai",
            &[0.0f32, 78.0, 200.0, 500.0, 730.0, 966.0, 1500.0][..],
        ),
        ("mar_saikai", &[100.0f32, 500.0, 1000.0][..]),
    ] {
        let info = find_drama_demo_by_id(id).expect("Maria cutscene in catalog");
        let dds =
            parse_demo_dds(&std::fs::read(format!("{base}/{}", info.dds_path)).unwrap()).unwrap();
        let mut player = DramaDemoPlayer::new_with_widescreen(
            *info,
            dds,
            STANDARD_16X9_ASPECT,
            CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
        );
        for &frame in frames {
            player.seek_to_frame(frame, false);
            let jms = player
                .actors
                .iter()
                .find(|a| a.actor_name == "hhh_jms_pos")
                .expect("hhh_jms_pos in Maria cutscene");
            let mar = player
                .actors
                .iter()
                .find(|a| a.actor_name == "hhh_mar_pos")
                .expect("hhh_mar_pos in Maria cutscene");
            assert!(
                jms.script_visible && jms.visible,
                "James must be visible in {id} at frame {frame}"
            );
            assert!(
                mar.script_visible && mar.visible && !mar.culled_offscreen_4x3,
                "Maria (hhh_mar_pos) must be visible in {id} at frame {frame} (pos={:?}, eye={:?}, interest={:?})",
                mar.position,
                player.camera.eye,
                player.camera.interest,
            );
        }
    }

    // 2. Verify Eddie (`hhh_edi_pos`) and his pizza box (`b_piz_pos`) are visible in `bp_edi_1` and `bp_edi_2`
    for (id, frame) in [("bp_edi_1", 200.0f32), ("bp_edi_2", 100.0f32)] {
        let info = find_drama_demo_by_id(id).unwrap();
        let dds =
            parse_demo_dds(&std::fs::read(format!("{base}/{}", info.dds_path)).unwrap()).unwrap();
        let mut player = DramaDemoPlayer::new_with_widescreen(
            *info,
            dds,
            STANDARD_16X9_ASPECT,
            CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
        );
        player.seek_to_frame(frame, false);
        for actor_name in ["hhh_edi_pos", "b_piz_pos"] {
            let actor = player
                .actors
                .iter()
                .find(|a| a.actor_name == actor_name)
                .unwrap();
            assert!(
                actor.script_visible && actor.visible,
                "{actor_name} must be visible in {id} at frame {frame}"
            );
        }
    }

    // 3. Verify unplaced handheld items parked at raw (0.0, 0.0, 0.0) in Softimage stay hidden
    let sankaku_info = find_drama_demo_by_id("sankaku1").unwrap();
    let sankaku_dds =
        parse_demo_dds(&std::fs::read(format!("{base}/{}", sankaku_info.dds_path)).unwrap())
            .unwrap();
    let mut sankaku_player = DramaDemoPlayer::new(*sankaku_info, sankaku_dds, false);
    sankaku_player.seek_to_frame(100.0, false);
    for unplaced_item in ["i_handgun_pos", "i_magazine_pos"] {
        let item = sankaku_player
            .actors
            .iter()
            .find(|a| a.actor_name == unplaced_item)
            .unwrap();
        assert!(
            !item.script_visible && !item.visible,
            "Unplaced item {unplaced_item} at raw (0,0,0) in sankaku1 must remain hidden"
        );
    }

    // 4. Verify Maria's 3D model (`data/chr/mar/hhh_mar.mdl`), cutscene skeletal animation
    // (`data/demo/mar_deai/hhh_mar.anm`), and facial morph clusters (`data/demo/mar_deai/hhh_mar.cls`)
    // load, match bone count, and evaluate cleanly at Frame 78 of `deai` (`mar_deai_e`).
    let mar_mdl_bytes =
        std::fs::read(format!("{base}/data/chr/mar/hhh_mar.mdl")).expect("read hhh_mar.mdl");
    let mar_mdl = sh2_assets::formats::parse_mdl(&mar_mdl_bytes).expect("parse hhh_mar.mdl");
    let mar_anm_bytes = std::fs::read(format!("{base}/data/demo/mar_deai/hhh_mar.anm"))
        .expect("read mar_deai/hhh_mar.anm");
    let mar_anm =
        sh2_assets::formats::parse_anm(&mar_anm_bytes, mar_mdl.bone_count, &mar_mdl.parents)
            .expect("parse mar_deai/hhh_mar.anm");
    let mar_cls_bytes = std::fs::read(format!("{base}/data/demo/mar_deai/hhh_mar.cls"))
        .expect("read mar_deai/hhh_mar.cls");
    let mar_cls =
        sh2_assets::formats::parse_cls(&mar_cls_bytes).expect("parse mar_deai/hhh_mar.cls");

    let deai_info = find_drama_demo_by_id("deai").unwrap();
    let deai_dds = parse_demo_dds(&std::fs::read(&deai_e_path).unwrap()).unwrap();
    let mut deai_player = DramaDemoPlayer::new(*deai_info, deai_dds, false);
    deai_player.seek_to_frame(78.0, false);
    let mar_actor = deai_player
        .actors
        .iter()
        .find(|a| a.actor_name == "hhh_mar_pos")
        .unwrap();
    assert_eq!(mar_actor.anm_frame_offset, 1546 + 15);
    assert_eq!(mar_actor.cls_frame_offset, 1546);
    let (f0, f1, frac) = mar_anm.sample_span_at(mar_actor.global_anm_frame(78.0));
    assert!(f0 < mar_anm.frames.len() && f1 < mar_anm.frames.len());
    assert!((0.0..=1.0).contains(&frac));

    let mut weights = Vec::new();
    mar_cls.evaluate_global_frame_into(mar_actor.global_cls_frame(78.0), false, &mut weights);
    assert!(!weights.is_empty());
}
