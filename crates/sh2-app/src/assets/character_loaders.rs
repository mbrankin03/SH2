//! Standalone `.anm` and Model Viewer character/entry asset loaders split from `character.rs`.

use std::path::PathBuf;

use sh2_assets::formats::anm::{parse_anm, AnimationFile};
#[cfg(feature = "dev-tools")]
use sh2_core::config::WorldTextureQuality;
#[cfg(feature = "dev-tools")]
use sh2_debug::ModelViewerEntry;
#[cfg(feature = "dev-tools")]
use sh2_renderer::RenderContext;

#[cfg(feature = "dev-tools")]
use super::character::{load_character_asset, CharacterAsset};

/// Loads a standalone `.anm` animation file compatible with a model skeleton.
pub(crate) fn load_anm_file(
    rel_path: &str,
    bone_count: usize,
    parents: &[u8],
) -> Option<AnimationFile> {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let base_roots = [
        resolver.game_root.to_string_lossy().to_string(),
        "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2".to_string(),
    ];
    for base in &base_roots {
        let p = PathBuf::from(base).join(rel_path);
        if let Ok(bytes) = std::fs::read(&p) {
            if !bytes.is_empty() {
                match parse_anm(&bytes, bone_count, parents) {
                    Ok(anm) => {
                        tracing::info!(
                            "Loaded stage animation {}: {} frames",
                            rel_path,
                            anm.frames.len()
                        );
                        return Some(anm);
                    }
                    Err(e) => {
                        tracing::warn!("Failed to parse stage animation {}: {:?}", rel_path, e);
                    }
                }
            }
        }
    }
    None
}

/// Loads a specific [`ModelViewerEntry`] and its selected `.anm` track index from disk at `quality`.
#[cfg(feature = "dev-tools")]
pub(crate) fn load_viewer_entry_asset(
    ctx: &RenderContext,
    entry: &'static ModelViewerEntry,
    anm_index: usize,
    quality: WorldTextureQuality,
) -> Option<CharacterAsset> {
    let anm_slice: Vec<&str> = if entry.anm_paths.is_empty() {
        Vec::new()
    } else {
        let idx = anm_index % entry.anm_paths.len();
        let mut list = vec![entry.anm_paths[idx]];
        for &p in entry.anm_paths {
            if p != entry.anm_paths[idx] {
                list.push(p);
            }
        }
        list
    };
    load_character_asset(
        ctx,
        entry.display_name,
        entry.mdl_paths,
        &anm_slice,
        quality,
    )
}

#[cfg(test)]
mod tests {
    use sh2_core::FootIkRigSpec;

    use super::super::character::{select_foot_ik, select_secondary_physics};

    #[test]
    fn select_secondary_physics_only_assigns_james_and_maria() {
        let id = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let step_6 = |sim: &mut sh2_core::SecondaryBonePhysics| {
            for k in 0..6 {
                sim.step(
                    1.0 / 60.0,
                    glam::Vec3::new(0.0, 0.0, k as f32 * 50.0),
                    k as f32 * 0.2,
                );
            }
        };

        let mut jms_pose = vec![id; 40];
        let mut jms = select_secondary_physics("James Sunderland", "data/chr/jms/hll_jms.mdl");
        step_6(&mut jms);
        jms.apply_to_locals(&mut jms_pose);
        assert_ne!(jms_pose[11], id, "James coat tail must animate");
        assert_eq!(jms_pose[27], id, "James arm bone 27 must not move");

        let mut mar_pose = vec![id; 40];
        let mut mar = select_secondary_physics("Companion", "data/chr/mar/lll_mar.mdl");
        step_6(&mut mar);
        mar.apply_to_locals(&mut mar_pose);
        assert_ne!(mar_pose[13], id, "Maria skirt bone 13 must animate");

        let mut enemy_pose = vec![id; 40];
        let orig = enemy_pose.clone();
        let mut enemy = select_secondary_physics("Pyramid Head (red)", "data/chr/red/red.mdl");
        step_6(&mut enemy);
        enemy.apply_to_locals(&mut enemy_pose);
        assert_eq!(
            enemy_pose, orig,
            "Non-James/non-Maria models must receive empty SecondaryBonePhysics::new()"
        );
    }

    #[test]
    fn select_foot_ik_only_assigns_james_and_maria() {
        let jms_by_name = select_foot_ik("James Sunderland", "data/chr/jms/hll_jms.mdl");
        assert!(jms_by_name.is_configured());
        assert_eq!(jms_by_name.rig, Some(FootIkRigSpec::JAMES));

        let jms_by_model = select_foot_ik("Player", "data/chr/jms/hhh_jms.mdl");
        assert!(jms_by_model.is_configured());
        assert_eq!(jms_by_model.rig, Some(FootIkRigSpec::JAMES));

        let mar_by_name = select_foot_ik("Maria", "data/chr/mar/hhh_mar.mdl");
        assert!(mar_by_name.is_configured());
        assert_eq!(mar_by_name.rig, Some(FootIkRigSpec::MARIA));

        let mar_by_model = select_foot_ik("Companion", "data/chr/mar/lll_mar.mdl");
        assert!(mar_by_model.is_configured());
        assert_eq!(mar_by_model.rig, Some(FootIkRigSpec::MARIA));

        for (name, model) in [
            ("Angela Orosco", "data/chr/ang/hhh_ang.mdl"),
            ("Eddie Dombrowski", "data/chr/edi/hhh_edi.mdl"),
            ("Laura", "data/chr/lau/hhh_lau.mdl"),
            ("Mary", "data/chr/mry/hhh_mry.mdl"),
            ("Pyramid Head (red)", "data/chr/red/red.mdl"),
            ("Bubble Head Nurse", "data/chr/nse/nse.mdl"),
        ] {
            let solver = select_foot_ik(name, model);
            assert!(
                !solver.is_configured(),
                "Non-James/non-Maria model '{name}' ({model}) must receive empty FootIkSolver::new()"
            );
            assert!(solver.rig.is_none());
        }
    }
}
