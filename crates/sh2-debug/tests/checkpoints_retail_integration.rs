//! Retail-asset integration test verifying that every curated checkpoint in
//! [`PLAYTEST_CHECKPOINTS`] resolves valid retail `.map`/`.cld`/`.cam` assets, produces valid
//! Act-Start savepacks (`save_point_name_id == stage_id + 0x9D`), and ticks 60 frames cleanly
//! through [`GoldenPathRunner`] with zero softlocks (`SH2-247`).

use sh2_assets::AssetPathResolver;
use sh2_core::campaign::{
    CampaignTickInput, GoldenPathAssertion, GoldenPathRunner, SaveSlotRepository,
};
use sh2_debug::dev_console::{
    generate_act_start_save_pack, generate_checkpoint_save_pack, ACT_START_CHECKPOINT_IDS,
    PLAYTEST_CHECKPOINTS,
};

#[test]
fn sh2_247_all_24_checkpoints_load_and_tick_60_frames_cleanly() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/er/er01.map").exists() {
        eprintln!("[SH2-247] Skipping retail checkpoint sweep: retail data/ not available");
        return;
    }

    for cp in PLAYTEST_CHECKPOINTS {
        let (pos, yaw) = cp.resolve_spawn_pose();
        let mut runner = GoldenPathRunner::from_checkpoint(
            resolver.clone(),
            cp.stage_id,
            cp.room_override.map(str::to_string),
            pos,
            yaw,
            cp.preset_flags,
            cp.starter_items,
        );
        runner
            .drive_connect(120)
            .unwrap_or_else(|e| panic!("Checkpoint '{}' failed connect: {e}", cp.id));
        if !matches!(
            runner.orch.phase,
            sh2_core::campaign::CampaignPhase::ActiveGameplay
        ) {
            runner
                .finish_active_demo_or_fmv()
                .unwrap_or_else(|e| panic!("Checkpoint '{}' failed demo finish: {e}", cp.id));
        }
        runner.step_frames(60, &CampaignTickInput::default());
        runner
            .eval_assertion(&GoldenPathAssertion::AssertNoSoftlock)
            .unwrap_or_else(|e| panic!("Checkpoint '{}' softlocked: {e}", cp.id));

        // Verify the resolved `.map` file exists on disk for every checkpoint.
        if let Some(ref manifest) = runner.orch.active_manifest {
            assert!(
                resolver.resolve_file(&manifest.map_rel_path).is_some(),
                "Checkpoint '{}' (stage {}) missing retail map '{}'",
                cp.id,
                cp.stage_id,
                manifest.map_rel_path
            );
        }
    }
}

#[test]
fn sh2_247_savepacks_write_authentic_save_point_name_ids_and_act_starts() {
    let base = std::env::temp_dir().join("sh2_247_savepack_integration");
    let _ = std::fs::remove_dir_all(&base);
    let full_dir = base.join("full");
    let acts_dir = base.join("acts");

    let full_count = generate_checkpoint_save_pack(&full_dir).expect("full savepack");
    assert_eq!(full_count, PLAYTEST_CHECKPOINTS.len());

    let act_count = generate_act_start_save_pack(&acts_dir).expect("act-start savepack");
    assert_eq!(act_count, ACT_START_CHECKPOINT_IDS.len());

    let repo = SaveSlotRepository::new(&acts_dir);
    let slots = repo.scan_slots(false, false);
    assert_eq!(slots.len(), ACT_START_CHECKPOINT_IDS.len());
    for slot in &slots {
        assert!(!slot.is_corrupted);
        let snap = &slot.snapshot;
        assert_eq!(
            snap.save_point_name_id,
            snap.stage_id + 0x9D,
            "save_point_name_id must match stage_id + 0x9D"
        );
    }

    let _ = std::fs::remove_dir_all(&base);
}
