//! Authentic PS2 Grapple Coupling, Relative Anchoring, and Struggle State Machines.
//!
//! Ground truth decompiled from `prototype_extracted/SLUS_202.28`:
//! - `PlayerCheckHuggedPos` (`0x0021bdc0`): Mathematical coupling matrix transforming creature coordinates
//!   relative to James based on character yaw.
//! - `lower_damage` (`0x0021f700`): Gripping damage-over-time and vector selection table (`0x0034c200`).
//! - `PlayerCheckHuggingAttack` (`0x00110070`): Breakout resistance timer table `hurihodoki_timer[5][5]` (`0x002a8e10`).
//! - `PlayerCheckAnimeLower` Case 17 (`0x0010e4d8`): Selects James struggle animations:
//!   - Torso struggle: `aid 128` (frames `612..=629 @ 15.0fps`)
//!   - Choke struggle: `aid 129` (frames `632..=649 @ 15.0fps`)
//!   - Recoil breakout: `aid 130` (frames `652..=670 @ 15.0fps`)
//!
//! # Pure Data Ingestion Note:
//! This open-source engine does NOT contain, rip, or bundle any proprietary Konami
//! meshes, textures, or audio assets. All animation parameters represent purely
//! skeletal keyframe indices and playback frame rates that direct the runtime animation
//! system to ingest data from user-supplied authentic retail game files.

pub mod anchor;
pub mod session;
pub mod tables;

pub use anchor::{compute_creature_grapple_transform, compute_grapple_coupling, GrappleAnchor};
pub use session::{GrapplePhase, GrappleSession};
pub use tables::{
    get_grapple_spec, get_grapple_spec_for_attack, BestiaryId, GrappleFacingMode, GrappleSpec,
    PS2_HUGGING_POS, PS2_HURIHODOKI_TIMER, SPEC_ABSTRACT_DADDY, SPEC_FLESH_LIPS, SPEC_MARY_BOSS,
    SPEC_MARY_MOTH_SWARM, SPEC_PYRAMID_HEAD,
};

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn test_ps2_hugging_pos_constants() {
        // Verify exact extracted values from SLUS_202.28 @ 0x0034c200
        assert!((PS2_HUGGING_POS[0][0] - 52.1332).abs() < 1e-4);
        assert!((PS2_HUGGING_POS[0][1] - 1550.9032).abs() < 1e-4);
        assert!((PS2_HUGGING_POS[0][2] - 36.4947).abs() < 1e-4);

        assert!((PS2_HUGGING_POS[1][0] - 43.5385).abs() < 1e-4);
        assert!((PS2_HUGGING_POS[1][2] - 353.9123).abs() < 1e-4);
    }

    #[test]
    fn test_ps2_hurihodoki_timer_difficulty_scaling() {
        // Normal difficulty (row index 2)
        assert_eq!(SPEC_PYRAMID_HEAD.breakout_duration(2), 0.70);
        assert_eq!(SPEC_FLESH_LIPS.breakout_duration(2), 0.80);
        assert_eq!(SPEC_ABSTRACT_DADDY.breakout_duration(2), 1.00);
        assert_eq!(SPEC_MARY_BOSS.breakout_duration(2), 1.30);

        // Hard difficulty (row index 3)
        assert_eq!(SPEC_PYRAMID_HEAD.breakout_duration(3), 1.40);
        assert_eq!(SPEC_FLESH_LIPS.breakout_duration(3), 1.60);
        assert_eq!(SPEC_ABSTRACT_DADDY.breakout_duration(3), 2.00);
        assert_eq!(SPEC_MARY_BOSS.breakout_duration(3), 2.60);
    }

    #[test]
    fn test_grapple_anchor_world_transformation() {
        let ph_anchor = GrappleAnchor::for_species(BestiaryId::PyramidHead);
        let player_pos = Vec3::ZERO;
        let player_yaw = 0.0; // Facing +Z

        let anchor = ph_anchor.compute_world_anchor(player_pos, player_yaw);
        // Facing +Z means forward = (0, 0, 1), right = (1, 0, 0)
        assert!((anchor.z - 353.9123).abs() < 1e-3);
        assert!((anchor.x - 43.5385).abs() < 1e-3);

        let mary_anchor = GrappleAnchor::for_species(BestiaryId::MaryBoss);
        let m_world = mary_anchor.compute_world_anchor(player_pos, player_yaw);
        assert!((mary_anchor.vertical_offset - (-1496.4872)).abs() < 1e-3);
        assert!(m_world.x.abs() < 1e-3);
        assert!(m_world.z.abs() < 1e-3);
    }

    #[test]
    fn test_ps2_grapple_struggle_clips_parity() {
        // Authentic PS2 stage-specific choke and struggle overlay mappings:
        // Flesh Lips overhead ceiling choke maps to jms_stg_hospital_1fw_b.anm (245..=268 @ 30.0fps, aid=20039)
        let ike_spec = get_grapple_spec(BestiaryId::FleshLips).unwrap();
        assert_eq!(ike_spec.james_struggle_clip.start_frame, 245);
        assert_eq!(ike_spec.james_struggle_clip.end_frame, 268);
        assert_eq!(ike_spec.james_struggle_clip.fps, 30.0);
        assert!(ike_spec.james_struggle_clip.looping);
        assert_eq!(
            ike_spec.james_anm_overlay,
            Some("data/chr/jms/jms_stg_hospital_1fw_b.anm")
        );

        // Mary Boss tentacle choke maps to jms_stg_end_recovery.anm (218..=241 @ 30.0fps, aid=20054)
        let mary_spec = get_grapple_spec(BestiaryId::MaryBoss).unwrap();
        assert_eq!(mary_spec.james_struggle_clip.start_frame, 218);
        assert_eq!(mary_spec.james_struggle_clip.end_frame, 241);
        assert_eq!(
            mary_spec.james_anm_overlay,
            Some("data/chr/jms/jms_stg_end_recovery.anm")
        );

        // Pyramid Head staircase air choke lift maps to jms_stg_apart_stair.anm (455..=478 @ 30.0fps, aid=20030)
        let red_spec = get_grapple_spec(BestiaryId::PyramidHead).unwrap();
        assert_eq!(red_spec.james_struggle_clip.start_frame, 455);
        assert_eq!(red_spec.james_struggle_clip.end_frame, 478);
        assert_eq!(
            red_spec.james_anm_overlay,
            Some("data/chr/jms/jms_stg_apart_stair.anm")
        );

        // Abstract Daddy front smother hold maps to jms_stg_labyrinth_e.anm (313..=336 @ 30.0fps, aid=20043)
        let daddy_spec = get_grapple_spec(BestiaryId::AbstractDaddy).unwrap();
        assert_eq!(daddy_spec.james_struggle_clip.start_frame, 313);
        assert_eq!(daddy_spec.james_struggle_clip.end_frame, 336);
        assert_eq!(
            daddy_spec.james_anm_overlay,
            Some("data/chr/jms/jms_stg_labyrinth_e.anm")
        );

        // Flesh Lips breakout release is aid=20041 (299..=328 @ 15.0fps; sh2pc.exe 0x008d6c9c)
        assert_eq!(ike_spec.james_breakout_clip.start_frame, 299);
        assert_eq!(ike_spec.james_breakout_clip.end_frame, 328);
        assert_eq!(ike_spec.james_grab_clip.start_frame, 230);
        assert_eq!(ike_spec.james_grab_clip.end_frame, 244);

        // Pyramid Head breakout release is aid=20032 (509..=538 @ 15.0fps; sh2pc.exe 0x008debf0)
        assert_eq!(red_spec.james_breakout_clip.start_frame, 509);
        assert_eq!(red_spec.james_breakout_clip.end_frame, 538);

        // Abstract Daddy front grab=1536 (22.5fps), death=512 (7.5fps)
        assert!((daddy_spec.james_grab_clip.fps - 22.5).abs() < 1e-4);
        assert!(
            (crate::animation::JamesStageClips::ABSTRACT_DADDY_FRONT_DEATH.fps - 7.5).abs() < 1e-4
        );

        // Mary Tentacle death=512 (7.5fps) & Moth Swarm uses 20050/20052/20051
        assert!(
            (crate::animation::JamesStageClips::MARY_TENTACLE_CHOKE_DEATH.fps - 7.5).abs() < 1e-4
        );
        assert_eq!(SPEC_MARY_MOTH_SWARM.james_grab_clip.start_frame, 140);
        assert_eq!(SPEC_MARY_MOTH_SWARM.james_struggle_clip.start_frame, 170);
        assert_eq!(SPEC_MARY_MOTH_SWARM.james_breakout_clip.start_frame, 147);
    }
}
