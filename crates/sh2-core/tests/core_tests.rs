//! Consolidated integration test harness for `sh2-core`.
//! Consolidating submodules into a single test binary avoids redundant
//! per-file compilation and linking overhead across CI and local runs.

mod core_suite {
    mod act2a_golden_path_test;
    mod combat_phase1_parity_test;
    mod combat_phase2_enemy_parity_test;
    mod creature_anim_sync_test;
    mod deterministic_replay_parity_test;
    mod event_engine_shapes_test;
    mod event_exec_pipeline_test;
    mod sh2_105_cutscene_fx_grading_test;
    mod sh2_106_bug_and_dog_room_test;
    mod sh2_112_all_transitions_audit_test;
    mod sh2_112_campaign_loop_test;
    mod sh2_113_stages_1_24_test;
    mod sh2_114_retail_parity_test;
    mod sh2_114_stages_25_58_test;
    mod sh2_115_boss_ai_parity_test;
    mod sh2_117_world_bgobj_test;
    mod sh2_118_endings_ngplus_test;
    mod sh2_118_retail_parity_test;
    mod sh2_127_event_sub_parity;
    mod sh2_128_combat_parity;
    mod sh2_129_ai_combat_parity;
    mod sh2_131_collision_parity;
    mod sh2_158_ob01_events_parity_test;
    mod sh2_159_ob01_vertical_slice_test;
    mod sh2_15_inventory_events_puzzles;
    mod sh2_165_event_parity_test;
    mod sh2_170_simulation_parity;
    mod sh2_171_combat_ai_parity;
    mod sh2_173_campaign_and_stage_programs_test;
    mod sh2_178_perf_phase2_test;
    mod sh2_185_forest_stage_parity_test;
    mod sh2_186_forest_vertical_slice_test;
    mod sh2_189_progression_block_turnaround_test;
    mod sh2_195_fmv_wiring_test;
    mod sh2_212_cutscene_camera_priority_test;
    mod sh2_214_stage5_vachss_tunnel_test;
    mod sh2_216_weapon_enemy_anim_parity_test;
    mod sh2_220_stage5_progression_and_acid_spit_test;
    mod sh2_235_creeper_and_pickup_anim_test;
    mod sh2_239_240_brightness_difficulty_parity_test;
    mod sh2_245_static_prog_spec;
    mod sh2_246_stage_audit_test;
    mod sh2_247_stage_runtime_golden_path_test;
    mod sh2_249_act1b_golden_path;
    mod sh2_251_act2b_hotel_endings;
    mod sh2_252_bfw_golden_path;
    mod sh2_258_apartments_playtest_fixes;
    mod sh2_281_combat_ai_audit_d3;
    mod sh2_292_soak_bot;
    mod sh2_303_apartments_events;
    mod sh2_304_grandfather_clock_parity;
    mod sh2_305_cutaway_and_door_parity;
    mod sh2_310_cutscene_and_stagger_parity;
    mod sh2_316_apartment_vfx_parity;
    mod sh2_317_campaign_cutaways;
    mod sh2_317_save_fade_and_cutaways;
    mod sh2_327_replay_harness;
    mod sh2_74_ending_tracker_test;
    mod sh2_83_combat_cutscene_head_tracking;
    mod sh2_91_fullscreen_images_parity;
    mod stage_horror_triggers_test;
    mod widescreen_cutscene_culling_test;
}
