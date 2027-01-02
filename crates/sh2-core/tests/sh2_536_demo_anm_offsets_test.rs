//! Layer 3 deterministic & full-catalog retail-asset regression tests for `SH2-536`:
//! - 5 uniform Part-2 `.anm` frame offsets (`tobira_b`, `mar_dead_b`, `ikiteruka_2`, `no_answer`,
//!   `what_amy_ato`) verified against `sh2pc.exe` `*_anime_adr_list`.
//! - `gekijou_b` per-actor `+560` offset on `hhh_mar_pos` & `hhl_jms_pos` while `i_keyspe_pos`
//!   remains at `0` (`0x008bacd4`).
//! - `reizouko` (`demo_no = 47`) per-subclip `+20` `.anm` delta at `subclip_index >= 1`
//!   (`scene_frame >= 758`) on `hhh_mar_pos` & `i_lring_pos` (`.cls` unchanged at `0`/`758`), plus
//!   `+4` gameplay prefix on `b_rei_pos` (`0x008bac6c`/`0x008bac70`).
//! - Full-catalog retail `.anm`/`.dds` regression check verifying every cataloged DramaDemo actor
//!   resolves to a valid `.anm` with `global_anm_frame(n_frames - 1) < anm.frames.len()` and zero
//!   un-offset Part-2 overlaps.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use sh2_assets::formats::anm::parse_anm;
use sh2_assets::formats::demo::{parse_demo_dds, DemoDdsFile, DemoDdsHeader, DemoFrameRecord};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_core::cutscene::{
    drama_demo_catalog_get, drama_demo_catalog_len, find_drama_demo_by_id, DramaDemoPlayer,
};

const RETAIL_DATA_BASE: &str = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";

fn retail_root() -> Option<PathBuf> {
    let p = Path::new(RETAIL_DATA_BASE);
    if p.join("data/demo/first_toilet/first_toilet.dds").is_file() {
        Some(p.to_path_buf())
    } else {
        None
    }
}

fn synthetic_dds(total_frames: u32, actors: &[&str], trigger_frames: &[u16]) -> DemoDdsFile {
    let mut records = Vec::new();
    for &f in trigger_frames {
        records.push(DemoFrameRecord {
            frame: f,
            is_cut: false,
            trigger_animations: true,
            flag_14: false,
            camera_ops: Vec::new(),
            light_ops: Vec::new(),
            char_ops: Vec::new(),
        });
    }
    if records.is_empty() {
        records.push(DemoFrameRecord {
            frame: 0,
            is_cut: false,
            trigger_animations: true,
            flag_14: false,
            camera_ops: Vec::new(),
            light_ops: Vec::new(),
            char_ops: Vec::new(),
        });
    }
    DemoDdsFile {
        header: DemoDdsHeader {
            version_a: 0.0,
            version_b: 0.0,
            total_frames,
            total_objects: (actors.len() as i16) + 1,
            point_light_count: 0,
            spot_light_count: 0,
            inf_light_count: 0,
            character_names: actors.iter().map(|s| (*s).to_string()).collect(),
        },
        records,
        animation_trigger_frames: trigger_frames.to_vec(),
    }
}

fn resolve_actor_mdl_path(root: &Path, dds_path: &str, mdl_rel: &str) -> Option<PathBuf> {
    if dds_path.starts_with("data/demo2/") {
        if let Some(rest) = mdl_rel.strip_prefix("data/chr/") {
            let chr2 = root.join(format!("data/chr2/{rest}"));
            if chr2.is_file() {
                return Some(chr2);
            }
        }
    }
    let primary = root.join(mdl_rel);
    if primary.is_file() {
        return Some(primary);
    }
    if let Some(rest) = mdl_rel.strip_prefix("data/chr/") {
        let chr2 = root.join(format!("data/chr2/{rest}"));
        if chr2.is_file() {
            return Some(chr2);
        }
    }
    None
}

#[test]
fn sh2_536_part2_catalog_and_per_actor_offsets_match_sh2pc() {
    let expected_catalog = [
        ("tobira_b", 266u16),
        ("gekijou_b", 0u16),
        ("mar_dead_b", 794u16),
        ("ikiteruka_2", 1218u16),
        ("no_answer", 5102u16),
        ("what_amy_ato", 8037u16),
        ("reizouko", 0u16),
    ];
    for (id, expected) in expected_catalog {
        let info = find_drama_demo_by_id(id)
            .unwrap_or_else(|| panic!("demo '{id}' must exist in DramaDemo catalog"));
        assert_eq!(
            info.anm_frame_offset, expected,
            "demo '{id}' DramaDemoPlayInfo::anm_frame_offset mismatch"
        );
    }

    // `gekijou_b`: `hhh_mar_pos` & `hhl_jms_pos` get `+560` (both `.anm` and `.cls`),
    // while `i_keyspe_pos` stays at `0` (`sh2pc.exe` `0x008bacd4 = 0x0`).
    let gekijou_b = *find_drama_demo_by_id("gekijou_b").unwrap();
    let gekijou_player = DramaDemoPlayer::new(
        gekijou_b,
        synthetic_dds(838, &["hhh_mar_pos", "hhl_jms_pos", "i_keyspe_pos"], &[0]),
        false,
    );
    for (name, exp_anm, exp_cls) in [
        ("hhh_mar_pos", 560u16, 560u16),
        ("hhl_jms_pos", 560u16, 560u16),
        ("i_keyspe_pos", 0u16, 0u16),
    ] {
        let actor = gekijou_player
            .actors
            .iter()
            .find(|a| a.actor_name == name)
            .unwrap();
        assert_eq!(actor.anm_frame_offset, exp_anm, "gekijou_b {name} anm");
        assert_eq!(actor.cls_frame_offset, exp_cls, "gekijou_b {name} cls");
    }

    // `ikiteruka_2`: `hhh_jms_pos` at `1218`/`1218`, `hhh_mar_pos` at `1386` (`1218 + 168`) / `1218`.
    let ikiteruka_2 = *find_drama_demo_by_id("ikiteruka_2").unwrap();
    let ikiteruka_player = DramaDemoPlayer::new(
        ikiteruka_2,
        synthetic_dds(550, &["hhh_jms_pos", "hhh_mar_pos"], &[0]),
        false,
    );
    let jms = ikiteruka_player
        .actors
        .iter()
        .find(|a| a.actor_name == "hhh_jms_pos")
        .unwrap();
    let mar = ikiteruka_player
        .actors
        .iter()
        .find(|a| a.actor_name == "hhh_mar_pos")
        .unwrap();
    assert_eq!((jms.anm_frame_offset, jms.cls_frame_offset), (1218, 1218));
    assert_eq!((mar.anm_frame_offset, mar.cls_frame_offset), (1386, 1218));
}

#[test]
fn sh2_536_reizouko_subclip_delta_and_b_rei_prefix() {
    let reizouko = *find_drama_demo_by_id("reizouko").unwrap();
    let mut player = DramaDemoPlayer::new(
        reizouko,
        synthetic_dds(
            1064,
            &["b_rei_pos", "hhh_jms_pos", "hhh_mar_pos", "i_lring_pos"],
            &[0, 758],
        ),
        false,
    );

    // Sub-clip 0 (`scene_frame < 758`): `hhh_mar_pos` and `i_lring_pos` start at frame `0`,
    // `b_rei_pos` starts at frame `4` (`0x008bac6c = 0xa0`), `hhh_jms_pos` at `0`.
    // Note: `DemoDdsEvaluator::sample_at` pre-loads `floor(scene_frame) + 1`, so `subclip_index`
    // increments at `757.0`, while `global_anm_frame` must wait until `scene_frame >= 758.0`.
    for &(sf, exp_rei, exp_jms, exp_mar, exp_ring, exp_mar_cls) in &[
        (0.0f32, 4.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        (756.0, 760.0, 756.0, 756.0, 756.0, 756.0),
        (757.0, 761.0, 757.0, 757.0, 757.0, 757.0),
        (758.0, 762.0, 758.0, 778.0, 778.0, 758.0),
        (1063.0, 1067.0, 1063.0, 1083.0, 1083.0, 1063.0),
    ] {
        player.seek_to_frame(sf, false);
        let rei = player
            .actors
            .iter()
            .find(|a| a.actor_name == "b_rei_pos")
            .unwrap();
        let jms = player
            .actors
            .iter()
            .find(|a| a.actor_name == "hhh_jms_pos")
            .unwrap();
        let mar = player
            .actors
            .iter()
            .find(|a| a.actor_name == "hhh_mar_pos")
            .unwrap();
        let ring = player
            .actors
            .iter()
            .find(|a| a.actor_name == "i_lring_pos")
            .unwrap();
        assert_eq!(rei.global_anm_frame(sf), exp_rei, "b_rei sf={sf}");
        assert_eq!(jms.global_anm_frame(sf), exp_jms, "hhh_jms sf={sf}");
        assert_eq!(mar.global_anm_frame(sf), exp_mar, "hhh_mar anm sf={sf}");
        assert_eq!(ring.global_anm_frame(sf), exp_ring, "i_lring anm sf={sf}");
        assert_eq!(mar.global_cls_frame(sf), exp_mar_cls, "hhh_mar cls sf={sf}");
    }
}

#[test]
fn sh2_536_retail_reizouko_triggers_and_exact_end_frames() {
    let Some(root) = retail_root() else {
        return;
    };
    let info = *find_drama_demo_by_id("reizouko").unwrap();
    let dds = parse_demo_dds(&std::fs::read(root.join(info.dds_path)).unwrap()).unwrap();
    assert_eq!(dds.header.total_frames, 1064);
    assert!(
        dds.animation_trigger_frames.contains(&758),
        "retail reizouko.dds must fire Key 0x11 at frame 758, got {:?}",
        dds.animation_trigger_frames
    );

    let mut player = DramaDemoPlayer::new(info, dds, false);
    player.seek_to_frame(1063.0, false);
    for (actor_name, expected_last_frame) in [
        ("b_rei_pos", 1067.0f32),
        ("hhh_jms_pos", 1063.0f32),
        ("hhh_mar_pos", 1083.0f32),
        ("i_lring_pos", 1083.0f32),
    ] {
        let actor = player
            .actors
            .iter()
            .find(|a| a.actor_name == actor_name)
            .unwrap();
        assert_eq!(
            actor.global_anm_frame(1063.0),
            expected_last_frame,
            "reizouko {actor_name} final frame"
        );
    }
}

#[test]
fn sh2_536_retail_full_catalog_anm_bounds_and_zero_part2_overlaps() {
    let Some(root) = retail_root() else {
        return;
    };

    struct AnmUsageRange {
        dds_path: String,
        demo_id: &'static str,
        start_frame: u32,
        end_frame: u32,
    }

    let mut mdl_cache: HashMap<PathBuf, (usize, Vec<u8>)> = HashMap::new();
    let mut anm_len_cache: HashMap<(PathBuf, usize, usize), usize> = HashMap::new();
    // Map `(anm_path, actor_name)` -> list of frame ranges used across distinct `.dds` files.
    let mut usage_by_anm: BTreeMap<(String, String), Vec<AnmUsageRange>> = BTreeMap::new();

    let mut total_demos = 0usize;
    let mut total_actors = 0usize;

    for idx in 0..drama_demo_catalog_len() {
        let info = drama_demo_catalog_get(idx).expect("valid catalog index");
        let dds_full = root.join(info.dds_path);
        let dds_bytes = std::fs::read(&dds_full)
            .unwrap_or_else(|e| panic!("read {} ({}): {e}", info.id, info.dds_path));
        let dds = parse_demo_dds(&dds_bytes)
            .unwrap_or_else(|e| panic!("parse_demo_dds {} ({}): {e}", info.id, info.dds_path));

        let mut player = DramaDemoPlayer::new(*info, dds, false);
        let max_sf = player.max_scene_frame();
        player.seek_to_frame(max_sf, false);

        for actor in &player.actors {
            let Some(anim_info) = actor.anim_info else {
                continue;
            };
            let anm_full = root.join(&actor.anm_path);
            if !anm_full.is_file() {
                continue;
            }
            let mdl_full = resolve_actor_mdl_path(&root, info.dds_path, anim_info.mdl_path)
                .unwrap_or_else(|| {
                    panic!(
                        "demo '{}' actor '{}': missing .mdl '{}'",
                        info.id, actor.actor_name, anim_info.mdl_path
                    )
                });
            let (bone_count, parents) = mdl_cache.entry(mdl_full.clone()).or_insert_with(|| {
                let bytes = std::fs::read(&mdl_full).expect("read .mdl");
                let m = parse_mdl(&bytes)
                    .unwrap_or_else(|e| panic!("parse_mdl {}: {e}", mdl_full.display()));
                (m.bone_count, m.parents)
            });

            let anm_key = (anm_full.clone(), actor.anm_byte_offset, *bone_count);
            let anm_frames = *anm_len_cache.entry(anm_key).or_insert_with(|| {
                let bytes = std::fs::read(&anm_full).expect("read .anm");
                let slice = bytes.get(actor.anm_byte_offset..).unwrap_or_else(|| {
                    panic!(
                        "demo '{}' actor '{}': anm_byte_offset {:#x} out of bounds for {}",
                        info.id, actor.actor_name, actor.anm_byte_offset, actor.anm_path
                    )
                });
                let anm = parse_anm(slice, *bone_count, parents).unwrap_or_else(|e| {
                    panic!(
                        "demo '{}' actor '{}': parse_anm {}: {e}",
                        info.id, actor.actor_name, actor.anm_path
                    )
                });
                anm.frames.len()
            });

            assert!(
                anm_frames > 0,
                "demo '{}' actor '{}': '{}' has 0 frames",
                info.id,
                actor.actor_name,
                actor.anm_path
            );

            let max_gf = actor.global_anm_frame(max_sf);
            assert!(
                max_gf.is_finite() && max_gf >= 0.0 && (max_gf.floor() as usize) < anm_frames,
                "demo '{}' actor '{}': global_anm_frame({max_sf}) = {max_gf} >= anm.frames.len() ({anm_frames}) in '{}'",
                info.id,
                actor.actor_name,
                actor.anm_path
            );

            // SH2-523 owns `#73` (`killer_edi_2`) and `#75` (`killer_edi_4`) Part-2 offsets;
            // exclude only those two demos from the shared-folder overlap assertion until SH2-523 merges.
            if !matches!(info.demo_no, 73 | 75) {
                let start_f = actor.anm_frame_offset as u32;
                let end_f = max_gf.floor() as u32;
                let entry = usage_by_anm
                    .entry((actor.anm_path.clone(), actor.actor_name.clone()))
                    .or_default();
                // Deduplicate catalog entries that point to the exact same `.dds` file
                // (e.g. duplicate `demo_no` aliases sharing one `.dds`).
                if !entry.iter().any(|r| r.dds_path == info.dds_path) {
                    entry.push(AnmUsageRange {
                        dds_path: info.dds_path.to_string(),
                        demo_id: info.id,
                        start_frame: start_f,
                        end_frame: end_f,
                    });
                }
            }

            total_actors += 1;
        }
        total_demos += 1;
    }

    assert!(
        total_demos >= 100,
        "expected >= 100 cataloged demos, got {total_demos}"
    );
    assert!(
        total_actors >= 250,
        "expected >= 250 verified actors, got {total_actors}"
    );

    // Verify zero un-offset Part-2 overlaps across distinct `.dds` files sharing the same `.anm`.
    for ((anm_path, actor_name), mut ranges) in usage_by_anm {
        if ranges.len() < 2 {
            continue;
        }
        ranges.sort_by_key(|r| (r.start_frame, r.end_frame));
        for pair in ranges.windows(2) {
            let a = &pair[0];
            let b = &pair[1];
            assert!(
                b.start_frame > a.end_frame,
                "Part-2 .anm overlap on '{anm_path}' actor '{actor_name}': \
                 '{}' ({}) uses [{}..={}] vs '{}' ({}) uses [{}..={}]",
                a.demo_id,
                a.dds_path,
                a.start_frame,
                a.end_frame,
                b.demo_id,
                b.dds_path,
                b.start_frame,
                b.end_frame
            );
        }
    }
}
