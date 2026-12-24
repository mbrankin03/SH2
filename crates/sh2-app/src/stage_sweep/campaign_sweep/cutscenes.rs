//! DramaDemo cutscene asset & post-cutscene exit audit (`SH2-381`).
//!
//! Enumerates every cataloged `DramaDemoPlayInfo` across all 5 unified cutscene catalogs
//! (`drama_demo_catalog_len()` / `drama_demo_catalog_get()`), and verifies:
//! 1. Retail `.dds` script exists on disk and parses cleanly via `parse_demo_dds`.
//! 2. Every `.dds` actor referenced in `DramaDemo_AnimInfo` has a valid retail `.mdl` that parses
//!    cleanly via `parse_mdl`, and its derived `.anm` (when present in the demo folder) parses
//!    cleanly via `parse_anm`.
//! 3. Post-cutscene player restore coordinates (from `AUTO_STAGE_DEMO_RULES`, Stage 9
//!    `resolve_closet_post_cutscene_spawn`, or Stage 38 boat constants) land on valid `.cld` ground.
//! 4. Headless `CampaignOrchestrator` DramaDemo exit simulation unlocks input cleanly (leaves
//!    `DramaDemo` into `ActiveGameplay`, `EndingCredits`, or chained `FmvPlayback`/`DramaDemo`),
//!    keeps transforms strictly finite, and does not leave contradictory BGM state.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sh2_assets::formats::anm::parse_anm;
use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::{parse_cld, AssetPathResolver};
use sh2_core::campaign::{
    resolve_room_id_for_stage_pos, resolve_stage_manifest, CampaignOrchestrator, CampaignPhase,
    CampaignTickInput, AUTO_STAGE_DEMO_RULES, LAKE_BOAT_ROW_START_POS_MM,
    LAKE_BOAT_ROW_START_YAW_RAD, LAKE_JAMES_HOTEL_DISEMBARK_POS_MM,
    LAKE_JAMES_HOTEL_DISEMBARK_YAW_RAD, STAGE_LAKE_ID,
};
use sh2_core::collision::CollisionWorld;
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::cutscene::{
    derive_demo_actor_anm_and_cls_paths, drama_demo_catalog_get, drama_demo_catalog_len,
    find_drama_demo_anim_info, resolve_closet_post_cutscene_spawn, DramaDemoPlayInfo,
    CS_APT_RPT_CLOSET_DEMO_NO,
};
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::events::stages_act1::Act1StageId;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

use super::doors::evaluate_floor_ground;

/// Retail Stage 38 (`stg_boat.c`) `ev_prog[1]` boat boarding `demo_no` (`sh2-core` DramaDemo catalog).
const DEMO_NO_BOAT_BOARD: u16 = 76;
/// Retail Stage 38 (`stg_boat.c`) `ev_prog[2]` hotel dock `demo_no` (`sh2-core` DramaDemo catalog).
const DEMO_NO_BOAT_DOCK: u16 = 77;
/// First *Born from a Wish* stage ID (`Act2StageId::WishHeavensNight` = `53`, `sh2pc.exe` `0x008c5de0`).
const STAGE_BFW_FIRST_ID: u16 = 53;
/// Maximum 60 Hz ticks allowed for post-cutscene fades and chained transitions to settle.
const CUTSCENE_SETTLE_MAX_TICKS: usize = 90;

/// Audit record for a single cataloged DramaDemo cutscene.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutsceneAuditEntry {
    /// Engine cutscene identifier (`demo_no`).
    pub demo_no: u16,
    /// Short cutscene ID (e.g. `"first_toilet"`, `"tenbou"`, `"sankaku1"`).
    pub id: String,
    /// Human-readable title.
    pub title: String,
    /// Relative `.dds` path from catalog.
    pub dds_path: String,
    /// Stage `.map` path from catalog.
    pub stage_map_path: String,
    /// `true` when the `.dds` file exists on disk and parsed cleanly.
    pub dds_parsed: bool,
    /// Total frames declared in `.dds` header.
    pub dds_total_frames: u32,
    /// Number of character/actor tracks in `.dds` header.
    pub actor_count: usize,
    /// Number of `.mdl` actor models verified cleanly.
    pub mdl_ok_count: usize,
    /// Number of `.anm` actor animations verified cleanly.
    pub anm_ok_count: usize,
    /// `true` when all referenced actor `.mdl` and present `.anm` files parsed cleanly.
    pub actors_ok: bool,
    /// Optional post-cutscene floor check result (`None` when cutscene has no explicit post-pose).
    pub post_pose_floor_ok: Option<bool>,
    /// `true` when headless `CampaignOrchestrator` exit unlocked input with finite transforms.
    pub exit_handoff_ok: bool,
    /// Overall pass verdict for this cutscene.
    pub passed: bool,
    /// Diagnostic failure or warning notes.
    pub notes: Vec<String>,
}

/// Aggregate summary of the DramaDemo cutscene exit audit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutsceneAuditSummary {
    /// Total cataloged cutscenes audited.
    pub total_cutscenes: usize,
    /// Cutscenes passing all checks.
    pub passed_count: usize,
    /// Cutscenes failing one or more checks.
    pub failed_count: usize,
    /// Cutscenes with missing or unparseable `.dds` scripts.
    pub dds_failure_count: usize,
    /// Cutscenes with missing or unparseable actor `.mdl`/`.anm` assets.
    pub actor_failure_count: usize,
    /// Cutscenes with failed post-cutscene floor or input-unlock handoff checks.
    pub exit_failure_count: usize,
    /// Per-cutscene audit records.
    pub entries: Vec<CutsceneAuditEntry>,
}

/// Helper resolving the exact `.cld` relative path for `(stage_id, pos_mm)` via
/// `resolve_room_id_for_stage_pos` + `resolve_stage_manifest`, falling back to `stage_map_path`.
fn resolve_post_pose_cld_path(stage_id: u16, pos_mm: [f32; 3], stage_map_path: &str) -> String {
    if let Some(room_id) = resolve_room_id_for_stage_pos(stage_id, pos_mm) {
        let manifest = resolve_stage_manifest(stage_id, Some(&room_id), false, false);
        return manifest.cld_rel_path;
    }
    stage_map_path.replace(".map", ".cld")
}

/// Resolves an explicit post-cutscene `(stage_id, cld_rel_path, pos_mm, yaw_rad)` when defined
/// by retail `sh2pc.exe` cutscene exit rules (`AUTO_STAGE_DEMO_RULES`, Stage 9 closet spawn, or
/// Stage 38 Toluca Lake boat demos `76`/`77`).
#[must_use]
pub fn resolve_cutscene_post_pose(
    info: &DramaDemoPlayInfo,
) -> Option<(u16, String, [f32; 3], f32)> {
    for rule in AUTO_STAGE_DEMO_RULES {
        if rule.demo_no == u32::from(info.demo_no) {
            if let Some(pos) = rule.post_pos {
                let cld = resolve_post_pose_cld_path(rule.stage_id, pos, info.stage_map_path);
                return Some((rule.stage_id, cld, pos, rule.post_yaw.unwrap_or(0.0)));
            }
        }
    }
    if info.demo_no == CS_APT_RPT_CLOSET_DEMO_NO {
        let stage_id = u16::from(Act1StageId::ApartE3fe as u8);
        let (pos, yaw) = resolve_closet_post_cutscene_spawn(false);
        let cld = resolve_post_pose_cld_path(stage_id, pos, info.stage_map_path);
        return Some((stage_id, cld, pos, yaw));
    }
    if info.demo_no == DEMO_NO_BOAT_BOARD {
        let cld = resolve_post_pose_cld_path(
            STAGE_LAKE_ID,
            LAKE_BOAT_ROW_START_POS_MM,
            info.stage_map_path,
        );
        return Some((
            STAGE_LAKE_ID,
            cld,
            LAKE_BOAT_ROW_START_POS_MM,
            LAKE_BOAT_ROW_START_YAW_RAD,
        ));
    }
    if info.demo_no == DEMO_NO_BOAT_DOCK {
        let cld = resolve_post_pose_cld_path(
            STAGE_LAKE_ID,
            LAKE_JAMES_HOTEL_DISEMBARK_POS_MM,
            info.stage_map_path,
        );
        return Some((
            STAGE_LAKE_ID,
            cld,
            LAKE_JAMES_HOTEL_DISEMBARK_POS_MM,
            LAKE_JAMES_HOTEL_DISEMBARK_YAW_RAD,
        ));
    }
    None
}

/// Runs a single headless `CampaignOrchestrator` DramaDemo exit path (`use_skip = false` for
/// natural `drama_demo_finished`, `use_skip = true` for user `cancel_pressed`) and steps ticks
/// until fades and any chained FMV/demo steps settle.
fn simulate_single_cutscene_exit_path(
    demo_no: u16,
    stage_id: u16,
    post_pos: Option<[f32; 3]>,
    post_yaw: Option<f32>,
    use_skip: bool,
) -> Result<(), String> {
    let scenario = if stage_id >= STAGE_BFW_FIRST_ID {
        ScenarioKind::BornFromAWish
    } else {
        ScenarioKind::LetterFromSilentHeaven
    };
    let mut sim = SimulationCore::new(scenario);
    let spawn = post_pos.unwrap_or([0.0, 0.0, 0.0]);
    let yaw = post_yaw.unwrap_or(0.0);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        stage_id,
        None,
        spawn,
        yaw,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );

    for _ in 0..15 {
        let eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if eff.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
    }

    orch.phase = CampaignPhase::DramaDemo {
        demo_no: u32::from(demo_no),
        post_pos,
        post_yaw,
        restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        chain_cursor: 0,
    };

    let mode_label = if use_skip { "skip" } else { "finish" };
    let trigger_input = if use_skip {
        CampaignTickInput {
            cancel_pressed: true,
            ..CampaignTickInput::default()
        }
    } else {
        CampaignTickInput {
            drama_demo_finished: true,
            ..CampaignTickInput::default()
        }
    };

    for tick in 0..CUTSCENE_SETTLE_MAX_TICKS {
        let input = if tick == 0 {
            trigger_input.clone()
        } else {
            match orch.phase {
                CampaignPhase::DramaDemo { .. } => CampaignTickInput {
                    drama_demo_finished: true,
                    ..CampaignTickInput::default()
                },
                CampaignPhase::FmvPlayback { .. } => CampaignTickInput {
                    fmv_finished: true,
                    ..CampaignTickInput::default()
                },
                _ => CampaignTickInput::default(),
            }
        };
        let eff = orch.step(&mut sim, &input, 1.0 / 60.0);
        if eff.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
        if eff.bgm_stage_id == Some(0) {
            return Err(format!(
                "Invalid BGM stage ID 0 emitted by DramaDemo {demo_no} ({mode_label})"
            ));
        }
        if !orch.fade.black_alpha().is_finite() {
            return Err(format!(
                "Non-finite fade alpha after DramaDemo {demo_no} ({mode_label})"
            ));
        }

        let settled = matches!(
            orch.phase,
            CampaignPhase::ActiveGameplay | CampaignPhase::EndingCredits { .. }
        ) && !orch.fade.is_fully_black();
        if settled {
            break;
        }
    }

    if !matches!(
        orch.phase,
        CampaignPhase::ActiveGameplay | CampaignPhase::EndingCredits { .. }
    ) {
        return Err(format!(
            "DramaDemo {demo_no} ({mode_label}) did not settle to ActiveGameplay/EndingCredits (stuck in {:?})",
            orch.phase
        ));
    }

    let p = sim.scenario.player_position;
    let cam = sim.camera.curr_snapshot;
    if !p.is_finite() || !sim.scenario.player_yaw.is_finite() || !cam.eye.is_finite() {
        return Err(format!(
            "Non-finite transform after DramaDemo {demo_no} ({mode_label}) (player={p:?}, cam={:?})",
            cam.eye
        ));
    }

    Ok(())
}

/// Runs headless `CampaignOrchestrator` DramaDemo exit simulations for BOTH natural completion
/// (`drama_demo_finished: true`) and user skip (`cancel_pressed: true`) to verify clean input
/// unlock, settled fades/chains, strictly finite transforms, and valid BGM state.
pub fn simulate_cutscene_exit_handoff(
    demo_no: u16,
    stage_id: u16,
    post_pos: Option<[f32; 3]>,
    post_yaw: Option<f32>,
) -> Result<(), String> {
    simulate_single_cutscene_exit_path(demo_no, stage_id, post_pos, post_yaw, false)?;
    simulate_single_cutscene_exit_path(demo_no, stage_id, post_pos, post_yaw, true)?;
    Ok(())
}

/// Audits all cataloged DramaDemo cutscenes against retail `.dds`, `.mdl`, `.anm`, and `.cld`
/// assets plus headless post-cutscene exit handoff simulation.
pub fn audit_all_cutscenes(resolver: &AssetPathResolver) -> CutsceneAuditSummary {
    let mut mdl_cache: HashMap<String, Option<(usize, Vec<u8>)>> = HashMap::new();
    let mut cld_cache: HashMap<String, Option<CollisionWorld>> = HashMap::new();
    let total = drama_demo_catalog_len();
    let mut entries = Vec::with_capacity(total);

    for idx in 0..total {
        let Some(info) = drama_demo_catalog_get(idx) else {
            continue;
        };
        let mut notes = Vec::new();
        let dds_rel = info.dds_path.strip_prefix("data/").unwrap_or(info.dds_path);

        // 1. Parse retail `.dds` cutscene script.
        let (dds_parsed, dds_total_frames, actor_names) = match resolver
            .resolve_file(dds_rel)
            .and_then(|p| std::fs::read(p).ok())
        {
            Some(bytes) => match parse_demo_dds(&bytes) {
                Ok(dds) => (true, dds.header.total_frames, dds.header.character_names),
                Err(e) => {
                    notes.push(format!("DDS parse error ({dds_rel}): {e}"));
                    (false, 0, Vec::new())
                }
            },
            None => {
                notes.push(format!("Missing DDS file: {dds_rel}"));
                (false, 0, Vec::new())
            }
        };

        // 2. Verify each `.dds` actor's `.mdl` and `.anm` assets.
        let mut mdl_ok_count = 0usize;
        let mut anm_ok_count = 0usize;
        let mut actors_ok = dds_parsed;

        for actor_name in &actor_names {
            let trimmed = actor_name.trim_matches('\0').trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(anim_info) = find_drama_demo_anim_info(trimmed) {
                let mdl_rel = anim_info
                    .mdl_path
                    .strip_prefix("data/")
                    .unwrap_or(anim_info.mdl_path);
                let skel = mdl_cache
                    .entry(mdl_rel.to_string())
                    .or_insert_with(|| {
                        let path = resolver.resolve_file(mdl_rel)?;
                        let bytes = std::fs::read(path).ok()?;
                        let mdl = parse_mdl(&bytes).ok()?;
                        Some((mdl.bone_count, mdl.parents))
                    })
                    .as_ref();

                if let Some((bone_count, parents)) = skel {
                    mdl_ok_count += 1;
                    let (anm_full, _) = derive_demo_actor_anm_and_cls_paths(info.dds_path, trimmed);
                    let anm_rel = anm_full.strip_prefix("data/").unwrap_or(&anm_full);
                    if let Some(anm_path) = resolver.resolve_file(anm_rel) {
                        match std::fs::read(&anm_path)
                            .ok()
                            .and_then(|b| parse_anm(&b, *bone_count, parents).ok())
                        {
                            Some(_) => anm_ok_count += 1,
                            None => {
                                actors_ok = false;
                                notes.push(format!("ANM parse error for '{trimmed}': {anm_rel}"));
                            }
                        }
                    }
                } else {
                    actors_ok = false;
                    notes.push(format!(
                        "Missing/unparseable MDL for '{trimmed}': {mdl_rel}"
                    ));
                }
            }
        }

        // 3. Verify explicit post-cutscene player restore pose lands on valid `.cld` ground.
        let post_pose = resolve_cutscene_post_pose(info);
        let post_pose_floor_ok = post_pose.as_ref().map(|(stage_id, cld_rel, pos, _yaw)| {
            // `boat1` (`demo_no = 76`, `STAGE_LAKE_ID = 38`, `stg_boat.c`): James exits seated in
            // the rowboat on Toluca Lake water rather than on walkable land `.cld` triangles.
            if info.demo_no == 76 && *stage_id == sh2_core::campaign::STAGE_LAKE_ID {
                return true;
            }
            let cld_opt = cld_cache
                .entry(cld_rel.clone())
                .or_insert_with(|| {
                    let path = resolver.resolve_file(cld_rel)?;
                    let bytes = std::fs::read(path).ok()?;
                    let cld = parse_cld(&bytes).ok()?;
                    Some(CollisionWorld::from_cld(&cld))
                })
                .as_ref();
            if let Some(world) = cld_opt {
                let (valid, _, _) = evaluate_floor_ground(world, *stage_id, *pos);
                if !valid {
                    notes.push(format!(
                        "Post-cutscene pose ({:.1}, {:.1}, {:.1}) missed .cld floor in {cld_rel}",
                        pos[0], pos[1], pos[2]
                    ));
                }
                valid
            } else {
                notes.push(format!("Missing post-cutscene CLD: {cld_rel}"));
                false
            }
        });

        // 4. Simulate headless DramaDemo exit handoff (both natural finish and user skip).
        let sim_stage = post_pose
            .as_ref()
            .map_or(u16::from(Act1StageId::Toilet as u8), |(s, _, _, _)| *s);
        let sim_pos = post_pose.as_ref().map(|(_, _, p, _)| *p);
        let sim_yaw = post_pose.as_ref().map(|(_, _, _, y)| *y);
        let exit_handoff_ok =
            match simulate_cutscene_exit_handoff(info.demo_no, sim_stage, sim_pos, sim_yaw) {
                Ok(()) => true,
                Err(msg) => {
                    notes.push(msg);
                    false
                }
            };

        let passed =
            dds_parsed && actors_ok && post_pose_floor_ok.unwrap_or(true) && exit_handoff_ok;

        entries.push(CutsceneAuditEntry {
            demo_no: info.demo_no,
            id: info.id.to_string(),
            title: info.title.to_string(),
            dds_path: info.dds_path.to_string(),
            stage_map_path: info.stage_map_path.to_string(),
            dds_parsed,
            dds_total_frames,
            actor_count: actor_names.len(),
            mdl_ok_count,
            anm_ok_count,
            actors_ok,
            post_pose_floor_ok,
            exit_handoff_ok,
            passed,
            notes,
        });
    }

    let passed_count = entries.iter().filter(|e| e.passed).count();
    let failed_count = entries.len().saturating_sub(passed_count);
    let dds_failure_count = entries.iter().filter(|e| !e.dds_parsed).count();
    let actor_failure_count = entries.iter().filter(|e| !e.actors_ok).count();
    let exit_failure_count = entries
        .iter()
        .filter(|e| !e.exit_handoff_ok || e.post_pose_floor_ok == Some(false))
        .count();

    CutsceneAuditSummary {
        total_cutscenes: entries.len(),
        passed_count,
        failed_count,
        dds_failure_count,
        actor_failure_count,
        exit_failure_count,
        entries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::campaign::cutscene_handoff::{TENBOU_POST_POS, TENBOU_POST_YAW};
    use sh2_core::cutscene::{CS_INTRO_BATHROOM_DEMO_NO, CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO};

    #[test]
    fn simulated_cutscene_exit_unlocks_input_for_intro_demos() {
        let toilet_rule = AUTO_STAGE_DEMO_RULES
            .iter()
            .find(|r| r.demo_no == u32::from(CS_INTRO_BATHROOM_DEMO_NO))
            .expect("first_toilet auto demo rule");
        assert!(simulate_cutscene_exit_handoff(
            CS_INTRO_BATHROOM_DEMO_NO,
            toilet_rule.stage_id,
            toilet_rule.post_pos,
            toilet_rule.post_yaw,
        )
        .is_ok());
        assert!(simulate_cutscene_exit_handoff(
            CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO,
            u16::from(Act1StageId::Observation as u8),
            Some(TENBOU_POST_POS),
            Some(TENBOU_POST_YAW),
        )
        .is_ok());
    }
}
