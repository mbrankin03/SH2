//! Unit & retail-asset tests for [`super::load_character_kg1`] (`SH2-438`).

use std::path::{Path, PathBuf};

use super::load_character_kg1;

fn find_retail_game_root() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("data/chr/jms/hhh_jms.kg1").is_file())
}

#[test]
fn load_character_kg1_resolves_zero_byte_retail_character_lods() {
    let Some(root) = find_retail_game_root() else {
        eprintln!("Skipping SH2-438 retail .kg1 loader test: retail assets not present");
        return;
    };

    // Verify James's 0-byte LOD `.kg1`s (`hhl_jms`, `hll_jms`, `lll_jms*`) fall back to `hhh_jms.kg1`.
    let hhh_jms = load_character_kg1(&root, "data/chr/jms/hhh_jms.mdl")
        .expect("hhh_jms.mdl must load non-empty hhh_jms.kg1");
    assert!(!hhh_jms.parts.is_empty());

    for jms_mdl in [
        "data/chr/jms/hhl_jms.mdl",
        "data/chr/jms/hll_jms.mdl",
        "data/chr/jms/lll_jms.mdl",
        "data/chr/jms/lll_jms_hand.mdl",
        "data/chr/jms/lll_jms_kaku.mdl",
        "data/chr/jms/lll_jms_normal.mdl",
        "data/chr/jms/lll_jms_n.mdl",
        "sh2e/chr/jms/hll_jms.mdl",
    ] {
        let resolved = load_character_kg1(&root, jms_mdl)
            .unwrap_or_else(|| panic!("{jms_mdl} must resolve to canonical hhh_jms.kg1"));
        assert_eq!(
            resolved.parts.len(),
            hhh_jms.parts.len(),
            "{jms_mdl} must match hhh_jms.kg1 part count"
        );
    }

    // Companion Maria (`lll_mar.mdl`, 0-byte `lll_mar.kg1`) & BFaW `lxx_mar.mdl` -> `hhh_mar.kg1`
    // with `sh2shd_remap_p_maria_bone_id` (`0x0018c420`) remapping all bone IDs into `< 36`.
    let hhh_mar = load_character_kg1(&root, "data/chr/mar/hhh_mar.mdl")
        .expect("hhh_mar.mdl must load non-empty hhh_mar.kg1");
    for mar_mdl in ["data/chr/mar/lll_mar.mdl", "data/chr2/mar/lxx_mar.mdl"] {
        let mdl_bytes = std::fs::read(root.join(mar_mdl)).expect("read Maria LOD .mdl");
        let mdl = sh2_assets::formats::mdls::parse_mdl(&mdl_bytes).expect("parse Maria LOD .mdl");
        assert_eq!(mdl.bone_count, 36, "{mar_mdl} must be a 36-bone Maria rig");
        let resolved = load_character_kg1(&root, mar_mdl)
            .unwrap_or_else(|| panic!("{mar_mdl} must resolve to canonical hhh_mar.kg1"));
        assert_eq!(resolved.parts.len(), hhh_mar.parts.len());
        for part in &resolved.parts {
            assert!(
                (part.bone_or_object_id as usize) < mdl.bone_count,
                "{mar_mdl} remapped bone ID {} out of range for bone_count={}",
                part.bone_or_object_id,
                mdl.bone_count
            );
        }
    }

    // Eddie `lll_edi.mdl` (no `lll_edi.kg1` on disk) -> `hhh_edi.kg1`.
    let hhh_edi = load_character_kg1(&root, "data/chr/edi/hhh_edi.mdl")
        .expect("hhh_edi.mdl must load non-empty hhh_edi.kg1");
    let lll_edi = load_character_kg1(&root, "data/chr/edi/lll_edi.mdl")
        .expect("lll_edi.mdl must resolve to hhh_edi.kg1");
    assert_eq!(lll_edi.parts.len(), hhh_edi.parts.len());

    // Mirror reflection models (`r*.mdl`) & intentionally shadowless 0-byte assets -> `None`.
    for shadowless_mdl in [
        "data/chr/jms/rhhh_jms.mdl",
        "data/chr/jms/rhll_jms.mdl",
        "data/chr/mar/rlll_mar.mdl",
        "data/chr/boat/boat.mdl",
        "data/chr/bos/bos.mdl",
        "data/chr/tyu/tyu.mdl",
        "data/chr/item/c1b.mdl",
    ] {
        assert!(
            load_character_kg1(Path::new(&root), shadowless_mdl).is_none(),
            "{shadowless_mdl} must not load a shadow mesh"
        );
    }
}
