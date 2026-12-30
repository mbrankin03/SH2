//! Deterministic golden-vector and retail-asset parity tests for `SH2-216`:
//! - All 8 James weapon animation tables (`pjames_{hg,sg,rg,sp,ka,pi,na,cs}_anim`),
//!   reverse playback (`Lower` / `Rebound`), and `wp_*.mdl` / `jms_wp*.anm` retail conformance.
//! - Enemy directional hit-reaction, knockdown fall, floor-writhe, downed-hit/stomp-finish,
//!   and death animation sync (`enGetDamageMotion` `0x00145c40`, `enGetDownMotion` `0x00145f00`,
//!   `enGetLieDirection` `0x00146160`) across all species.

use std::time::Duration;

use glam::Vec3;
use sh2_assets::formats::anm::parse_anm;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::anim::CreatureAnimStateKind;
use sh2_core::ai::creatures::{
    en_get_damage_motion_slot, en_get_down_motion_slot, en_get_lie_direction,
    resolve_enemy_reaction_clip, EnemyReactionKind, EnemySpecies,
};
use sh2_core::ai::AiSubsystem;
use sh2_core::animation::{
    james_weapon_anm_rel_path, james_weapon_asset_spec, resolve_player_combat_anim,
    AnimationStateKind, BlendMode, ChainsawClips, CharacterAnimationController, GreatKnifeClips,
    HandgunClips, HuntingRifleClips, HyperSprayClips, JamesBasicClips, ShotgunClips,
    SteelPipeClips, WoodenPlankClips, JAMES_WEAPON_ASSET_SPECS,
};
use sh2_core::combat::{
    CombatMode, WeaponGrip, ATK_CHAINSAW_LIGHT, ATK_CHAINSAW_THRUST, ATK_GREAT_KNIFE_OVERHEAD_1,
    ATK_GREAT_KNIFE_SWING_1, ATK_HANDGUN, ATK_HUNTING_RIFLE, ATK_HYPER_SPRAY_1, ATK_HYPER_SPRAY_2,
    ATK_PIPE_LUNGE, ATK_PIPE_OVERHEAD, ATK_PIPE_SWING, ATK_PLANK_COMBO, ATK_PLANK_HEAVY,
    ATK_PLANK_LIGHT, ATK_SHOTGUN, ATK_STOMPS,
};

#[test]
fn test_sh2_216_all_eight_weapons_resolve_authentic_clips() {
    let cases = [
        (
            WeaponGrip::WoodenPlank,
            WoodenPlankClips::RAISE_R,
            WoodenPlankClips::READY_HOLD_R,
            WoodenPlankClips::LOWER_R,
            CombatMode::Swing,
            Some(ATK_PLANK_LIGHT.id),
            false,
            WoodenPlankClips::LIGHT_SWING_R,
            "data/chr/jms/jms_wpkaku.anm",
        ),
        (
            WeaponGrip::SteelPipe,
            SteelPipeClips::RAISE_R,
            SteelPipeClips::READY_HOLD_R,
            SteelPipeClips::LOWER_R,
            CombatMode::Swing,
            Some(ATK_PIPE_LUNGE.id),
            false,
            SteelPipeClips::LUNGE_R,
            "data/chr/jms/jms_wppipe.anm",
        ),
        (
            WeaponGrip::Handgun,
            HandgunClips::RAISE,
            HandgunClips::READY_HOLD,
            HandgunClips::LOWER,
            CombatMode::Shot,
            Some(ATK_HANDGUN.id),
            false,
            HandgunClips::SHOT,
            "data/chr/jms/jms_wphand.anm",
        ),
        (
            WeaponGrip::Shotgun,
            ShotgunClips::RAISE,
            ShotgunClips::READY_HOLD,
            ShotgunClips::LOWER,
            CombatMode::Shot,
            Some(ATK_SHOTGUN.id),
            false,
            ShotgunClips::SHOT,
            "data/chr/jms/jms_wpshot.anm",
        ),
        (
            WeaponGrip::HuntingRifle,
            HuntingRifleClips::RAISE,
            HuntingRifleClips::READY_HOLD,
            HuntingRifleClips::LOWER,
            CombatMode::Shot,
            Some(ATK_HUNTING_RIFLE.id),
            false,
            HuntingRifleClips::SHOT,
            "data/chr/jms/jms_wprifl.anm",
        ),
        (
            WeaponGrip::GreatKnife,
            GreatKnifeClips::RAISE_R,
            GreatKnifeClips::READY_HOLD_R,
            GreatKnifeClips::LOWER_R,
            CombatMode::Swing,
            Some(ATK_GREAT_KNIFE_SWING_1.id),
            false,
            GreatKnifeClips::SWING_R,
            "data/chr/jms/jms_wpnata.anm",
        ),
        (
            WeaponGrip::Chainsaw,
            ChainsawClips::RAISE_R,
            ChainsawClips::READY_HOLD_R,
            ChainsawClips::LOWER_R,
            CombatMode::Swing,
            Some(ATK_CHAINSAW_LIGHT.id),
            false,
            ChainsawClips::SWING_R,
            "data/chr/jms/jms_wpcsaw.anm",
        ),
        (
            WeaponGrip::HyperSpray,
            HyperSprayClips::RAISE,
            HyperSprayClips::READY_HOLD,
            HyperSprayClips::LOWER,
            CombatMode::Shot,
            Some(ATK_HYPER_SPRAY_1.id),
            false,
            HyperSprayClips::SPRAY_BURST,
            "data/chr/jms/jms_wpsp.anm",
        ),
    ];

    for (weapon, exp_raise, exp_ready, exp_lower, atk_mode, atk_id, is_heavy, exp_atk, exp_anm) in
        cases
    {
        assert_eq!(james_weapon_anm_rel_path(weapon), exp_anm);
        assert!(james_weapon_asset_spec(weapon).is_some());

        let raise = resolve_player_combat_anim(weapon, CombatMode::Raise, None, false, 0)
            .expect("raise cmd");
        assert_eq!(raise.clip, exp_raise);
        assert_eq!(raise.state, AnimationStateKind::Aim);
        assert_eq!(raise.anm_rel_path, exp_anm);

        let ready = resolve_player_combat_anim(weapon, CombatMode::Ready, None, false, 0)
            .expect("ready cmd");
        assert_eq!(ready.clip, exp_ready);

        let lower = resolve_player_combat_anim(weapon, CombatMode::Lower, None, false, 0)
            .expect("lower cmd");
        assert_eq!(lower.clip, exp_lower);
        assert!(
            lower.clip.is_reverse(),
            "{weapon:?} Lower must play in reverse"
        );

        let atk =
            resolve_player_combat_anim(weapon, atk_mode, atk_id, is_heavy, 0).expect("attack cmd");
        assert_eq!(atk.clip, exp_atk);
        assert_eq!(atk.state, AnimationStateKind::Attack);
        assert_eq!(atk.blend_mode, BlendMode::Cut);
    }

    // Verify heavy/combo/sustained/stomp variants
    assert_eq!(
        resolve_player_combat_anim(
            WeaponGrip::WoodenPlank,
            CombatMode::Swing,
            Some(ATK_PLANK_HEAVY.id),
            true,
            0,
        )
        .unwrap()
        .clip,
        WoodenPlankClips::HEAVY_SMASH_R
    );
    assert_eq!(
        resolve_player_combat_anim(
            WeaponGrip::WoodenPlank,
            CombatMode::Swing,
            Some(ATK_PLANK_COMBO.id),
            false,
            1,
        )
        .unwrap()
        .clip,
        WoodenPlankClips::COMBO_SWING_L
    );
    assert_eq!(
        resolve_player_combat_anim(
            WeaponGrip::SteelPipe,
            CombatMode::Swing,
            Some(ATK_PIPE_OVERHEAD.id),
            true,
            0,
        )
        .unwrap()
        .clip,
        SteelPipeClips::OVERHEAD_R
    );
    assert_eq!(
        resolve_player_combat_anim(
            WeaponGrip::GreatKnife,
            CombatMode::Swing,
            Some(ATK_GREAT_KNIFE_OVERHEAD_1.id),
            true,
            0,
        )
        .unwrap()
        .clip,
        GreatKnifeClips::OVERHEAD_R
    );
    assert_eq!(
        resolve_player_combat_anim(
            WeaponGrip::Chainsaw,
            CombatMode::Swing,
            Some(ATK_CHAINSAW_THRUST.id),
            true,
            0,
        )
        .unwrap()
        .clip,
        ChainsawClips::THRUST_R
    );
    assert_eq!(
        resolve_player_combat_anim(
            WeaponGrip::HyperSpray,
            CombatMode::Shot,
            Some(ATK_HYPER_SPRAY_2.id),
            false,
            0,
        )
        .unwrap()
        .clip,
        HyperSprayClips::SPRAY_SUSTAIN
    );
    assert_eq!(
        resolve_player_combat_anim(WeaponGrip::WoodenPlank, CombatMode::Stomp, None, true, 0)
            .unwrap()
            .clip,
        JamesBasicClips::STOMP_DOWNED
    );
    assert_eq!(
        resolve_player_combat_anim(WeaponGrip::WoodenPlank, CombatMode::Stomp, None, false, 0)
            .unwrap()
            .clip,
        JamesBasicClips::KICK_DOWNED
    );
    assert!(
        resolve_player_combat_anim(WeaponGrip::WoodenPlank, CombatMode::Free, None, false, 0)
            .is_none()
    );
}

#[test]
fn test_sh2_216_reverse_clip_playback_steps_end_to_start() {
    let mut ctrl = CharacterAnimationController::default();
    let lower = WoodenPlankClips::LOWER_R; // 734..=745 @ -26.28 fps
    assert!(lower.is_reverse());
    assert!(lower.duration_seconds() > 0.4);

    ctrl.force_transition_to_with_mode(AnimationStateKind::Aim, lower, BlendMode::Cut);
    let (f0_start, _, _) = ctrl.evaluate_sample_cursor();
    assert_eq!(
        f0_start, lower.end_frame,
        "reverse clip must start at end_frame"
    );

    ctrl.update(Duration::from_secs_f32(lower.duration_seconds() * 0.5));
    let (f0_mid, _, _) = ctrl.evaluate_sample_cursor();
    assert!(
        f0_mid > lower.start_frame && f0_mid < lower.end_frame,
        "mid-point frame {f0_mid} must be strictly between {} and {}",
        lower.start_frame,
        lower.end_frame
    );

    ctrl.update(Duration::from_secs_f32(lower.duration_seconds()));
    let (f0_end, f1_end, _) = ctrl.evaluate_sample_cursor();
    assert_eq!(f0_end, lower.start_frame);
    assert_eq!(f1_end, lower.start_frame);
}

#[test]
fn test_sh2_216_enemy_damage_down_stomp_death_reaction_sync() {
    // 1. Verify exact `enGetDamageMotion` (0x00145c40), `enGetDownMotion` (0x00145f00),
    //    and `enGetLieDirection` (0x00146160) golden vectors.
    assert_eq!(en_get_damage_motion_slot(ATK_HANDGUN.id, 0.0), 0x05);
    assert_eq!(en_get_damage_motion_slot(ATK_SHOTGUN.id, 0.0), 0x07);
    assert_eq!(
        en_get_damage_motion_slot(ATK_SHOTGUN.id, std::f32::consts::PI),
        0x06
    );
    assert_eq!(en_get_damage_motion_slot(ATK_PLANK_LIGHT.id, -0.5), 0x08);
    assert_eq!(en_get_damage_motion_slot(ATK_PLANK_LIGHT.id, 0.5), 0x09);
    assert_eq!(en_get_damage_motion_slot(ATK_PLANK_HEAVY.id, 0.0), 0x0a);
    assert_eq!(
        en_get_down_motion_slot(ATK_SHOTGUN.id, std::f32::consts::PI),
        0x0f
    );
    assert_eq!(en_get_lie_direction(0x0f), 1); // face-up
    assert_eq!(en_get_lie_direction(0x0e), 0); // face-down

    // 2. Verify live EnemyActor hit -> flinch restart -> knockdown fall -> floor writhe -> stomp death
    //    across both embedded-anim (SCU, MKN, NSE) and fallback-anim (PAP, IKE, ARM, BOS) species!
    let mut ai = AiSubsystem::default();
    ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        1,
        Vec3::new(0.0, 0.0, 1500.0),
        0.0,
    );
    ai.spawn_enemy(EnemySpecies::Nurse, 3, Vec3::new(0.0, 0.0, 1500.0), 0.0);
    ai.spawn_enemy(
        EnemySpecies::AbstractDaddy,
        5,
        Vec3::new(0.0, 0.0, 1500.0),
        0.0,
    );

    // Standing plank light hit on LyingFigure -> directional flinch slot 0x09 (frames 204..=224)
    let scu = &mut ai.enemies[0];
    scu.receive_hit(&ATK_PLANK_LIGHT, [1.0, 0.0]);
    assert_eq!(scu.anim().state(), CreatureAnimStateKind::Flinch);
    assert_eq!(scu.anim().current_clip().start_frame, 204);
    assert_eq!(scu.anim().current_clip().end_frame, 224);

    // Advance past Mode 4 hold (`8/60s`) + playhead, then hit again -> must restart clip_time to 0.0 (enSCUAnimeReset)
    scu.anim_mut().update(
        sh2_core::animation::MODE4_POSE_BLEND_DURATION_SECS + 0.2,
        0.0,
    );
    assert!(scu.anim().clip_time() > 0.1);
    scu.receive_hit(&ATK_PLANK_LIGHT, [1.0, 0.0]);
    assert_eq!(scu.anim().clip_time(), 0.0);

    // Knockdown via heavy Endurance break -> plays knockdown fall, then promotes to looping floor-writhe
    scu.stats_mut().endurance = 1.0;
    scu.receive_hit(&ATK_SHOTGUN, [0.0, -1.0]); // back hit -> slot 0x0f -> lie_dir = 1 (face-up)
    assert!(scu.is_downed());
    assert_eq!(scu.lie_dir, 1);
    assert_eq!(scu.anim().state(), CreatureAnimStateKind::Knockdown);
    assert_eq!(scu.anim().current_clip().start_frame, 338); // slot 0x0f (5016: 338..=352)
    assert!(!scu.anim().current_clip().looping);

    // Advance past knockdown fall -> tick_fallback_anim promotes to looping floor-writhe (slot 0x19: 660..=674)
    scu.anim_mut().update(1.0, 0.0);
    scu.tick_fallback_anim(1.0 / 60.0);
    assert!(scu.anim().current_clip().looping);
    assert_eq!(scu.anim().current_clip().start_frame, 660);
    assert_eq!(scu.anim().current_clip().end_frame, 674);

    // Stomp finish while downed -> instant death + static dead pose (slot 0x1b: 351..=351)
    scu.receive_hit(&ATK_STOMPS[0], [0.0, 1.0]);
    assert!(scu.is_dead());
    assert_eq!(scu.anim().current_clip().start_frame, 351);
    assert_eq!(scu.anim().current_clip().end_frame, 351);

    // Verify Nurse authentic knockdown clip (frames 347..=367, NOT legacy wrong 210..=310!)
    let nse = &mut ai.enemies[1];
    nse.stats_mut().endurance = 1.0;
    nse.receive_hit(&ATK_HANDGUN, [0.0, 1.0]);
    assert!(nse.is_downed());
    assert_eq!(nse.anim().current_clip().start_frame, 347);
    assert_eq!(nse.anim().current_clip().end_frame, 367);

    // Verify AbstractDaddy (fallback_anim species) actually transitions clip on Flinch + Knockdown + Death!
    let pap = &mut ai.enemies[2];
    pap.receive_hit(&ATK_PIPE_SWING, [-1.0, 0.0]);
    assert_eq!(pap.anim().state(), CreatureAnimStateKind::Flinch);
    assert_eq!(pap.anim().current_clip().start_frame, 185); // slot 0x08 (5709: 185..=202)
    pap.stats_mut().health = 10.0;
    pap.receive_hit(&ATK_SHOTGUN, [0.0, 1.0]);
    assert!(pap.is_dead());
    assert_eq!(pap.anim().state(), CreatureAnimStateKind::Knockdown);
    assert_eq!(pap.anim().current_clip().start_frame, 344); // slot 0x10 (5716: 344..=364)

    // 3. Verify exact `_AnimeInfo` speed = 2048 (30.0 fps) for boss/creature stand/recovery clips
    //    (`ike_anim` 5601 @ 0x0038aac0, `arm_anim` 5251 @ 0x00399080, `bos_anim` 5801 @ 0x00396d20,
    //    `red_anim` 5310 @ 0x0038c5f0, `oni_anim` 5401 @ 0x00396ea0).
    let speed_cases = [
        (EnemySpecies::FleshLips, EnemyReactionKind::Recovery, 0, 22),
        (EnemySpecies::Mandarin, EnemyReactionKind::Recovery, 0, 48),
        (EnemySpecies::MaryBoss, EnemyReactionKind::Recovery, 0, 58),
        (
            EnemySpecies::PyramidHead,
            EnemyReactionKind::Recovery,
            306,
            323,
        ),
        (
            EnemySpecies::TwinPyramidHead,
            EnemyReactionKind::Recovery,
            0,
            17,
        ),
    ];
    for (species, kind, exp_start, exp_end) in speed_cases {
        let (clip, _) = resolve_enemy_reaction_clip(species, kind, ATK_HANDGUN.id, 0.0, 0);
        assert_eq!(clip.start_frame, exp_start, "{species:?} start_frame");
        assert_eq!(clip.end_frame, exp_end, "{species:?} end_frame");
        assert!(
            (clip.fps - 30.0).abs() < 1e-4,
            "{species:?} {kind:?} expected 30.0 fps (PS2 speed 2048), got {}",
            clip.fps
        );
    }
}

#[test]
fn test_sh2_216_retail_weapon_anm_mdl_and_enemy_reaction_bounds() {
    let resolver = AssetPathResolver::resolve();
    let jms_mdl_path = resolver.game_root.join("data/chr/jms/lll_jms.mdl");
    if !jms_mdl_path.exists() {
        eprintln!("Skipping retail asset conformance test (retail assets not present)");
        return;
    }
    let jms_mdl = parse_mdl(&std::fs::read(&jms_mdl_path).expect("read lll_jms.mdl"))
        .expect("parse lll_jms.mdl");

    // 1. Verify all 8 James weapon .anm (1024 frames) and wp_*.mdl (2 bones) files on disk.
    for spec in &JAMES_WEAPON_ASSET_SPECS {
        let anm_path = resolver.game_root.join(spec.james_anm_rel_path);
        let anm_bytes = std::fs::read(&anm_path)
            .unwrap_or_else(|e| panic!("missing {}: {e}", anm_path.display()));
        let anm = parse_anm(&anm_bytes, jms_mdl.bone_count, &jms_mdl.parents)
            .unwrap_or_else(|e| panic!("parse {}: {e:?}", spec.james_anm_rel_path));
        assert_eq!(
            anm.frames.len(),
            1024,
            "{} must have 1024 frames",
            spec.james_anm_rel_path
        );

        for mode in [
            CombatMode::Raise,
            CombatMode::Ready,
            CombatMode::Lower,
            CombatMode::Swing,
            CombatMode::Rebound,
            CombatMode::Recover,
            CombatMode::Shot,
            CombatMode::Reload,
            CombatMode::Stomp,
        ] {
            if let Some(cmd) = resolve_player_combat_anim(spec.weapon, mode, None, true, 0) {
                assert!(
                    (cmd.clip.end_frame as usize) < anm.frames.len(),
                    "{:?} {:?} clip {}..={} out of bounds for {} ({} frames)",
                    spec.weapon,
                    mode,
                    cmd.clip.start_frame,
                    cmd.clip.end_frame,
                    spec.james_anm_rel_path,
                    anm.frames.len()
                );
            }
        }

        let wp_mdl_path = resolver.game_root.join(spec.weapon_mdl_rel_path);
        let wp_mdl = parse_mdl(
            &std::fs::read(&wp_mdl_path)
                .unwrap_or_else(|e| panic!("missing {}: {e}", wp_mdl_path.display())),
        )
        .unwrap_or_else(|e| panic!("parse {}: {e:?}", spec.weapon_mdl_rel_path));
        assert_eq!(
            wp_mdl.bone_count, 2,
            "{} must have 2 bones",
            spec.weapon_mdl_rel_path
        );
        assert_eq!(wp_mdl.parents, vec![255, 0]);
        assert!(!wp_mdl.primitives.is_empty());
    }

    // 2. Verify enemy reaction clips fit within every retail enemy .anm file on disk.
    let enemy_files = [
        (
            EnemySpecies::LyingFigure,
            "data/chr/scu/scu.mdl",
            "data/chr/scu/scu.anm",
        ),
        (
            EnemySpecies::Mannequin,
            "data/chr/mkn/mkn.mdl",
            "data/chr/mkn/mkn.anm",
        ),
        (
            EnemySpecies::Nurse,
            "data/chr/nse/nse.mdl",
            "data/chr/nse/nse.anm",
        ),
        (
            EnemySpecies::AbstractDaddy,
            "data/chr/pap/pap.mdl",
            "data/chr/pap/pap.anm",
        ),
        (
            EnemySpecies::FleshLips,
            "data/chr/ike/ike.mdl",
            "data/chr/ike/ike.anm",
        ),
        (
            EnemySpecies::Mandarin,
            "data/chr/arm/arm.mdl",
            "data/chr/arm/arm.anm",
        ),
        (
            EnemySpecies::MaryBoss,
            "data/chr/bos/bos.mdl",
            "data/chr/bos/bos.anm",
        ),
        (
            EnemySpecies::PyramidHead,
            "data/chr/red/red.mdl",
            "data/chr/red/red.anm",
        ),
    ];
    for (species, mdl_rel, anm_rel) in enemy_files {
        let mdl =
            parse_mdl(&std::fs::read(resolver.game_root.join(mdl_rel)).expect("read enemy mdl"))
                .expect("parse enemy mdl");
        let anm = parse_anm(
            &std::fs::read(resolver.game_root.join(anm_rel)).expect("read enemy anm"),
            mdl.bone_count,
            &mdl.parents,
        )
        .expect("parse enemy anm");
        for kind in [
            EnemyReactionKind::Flinch,
            EnemyReactionKind::KnockdownFall,
            EnemyReactionKind::FloorWrithe,
            EnemyReactionKind::DownedHit,
            EnemyReactionKind::Recovery,
            EnemyReactionKind::Death,
        ] {
            for atk_id in [
                ATK_HANDGUN.id,
                ATK_SHOTGUN.id,
                ATK_PLANK_LIGHT.id,
                ATK_PLANK_HEAVY.id,
                ATK_STOMPS[0].id,
            ] {
                for angle in [-1.0_f32, 0.0, 1.0, std::f32::consts::PI] {
                    let (clip, _) = resolve_enemy_reaction_clip(species, kind, atk_id, angle, 0);
                    assert!(
                        (clip.end_frame as usize) < anm.frames.len(),
                        "{species:?} {kind:?} atk={atk_id} clip {}..={} exceeds {anm_rel} ({} frames)",
                        clip.start_frame,
                        clip.end_frame,
                        anm.frames.len()
                    );
                }
            }
        }
    }
}
