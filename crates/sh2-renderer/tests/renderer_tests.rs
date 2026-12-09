//! Consolidated integration test harness for `sh2-renderer`.
//! Consolidating submodules into a single test binary avoids redundant
//! per-file compilation and linking overhead across CI and local runs.

mod renderer_suite {
    mod cutscene_first_toilet_dof_test;
    mod cutscene_first_toilet_lighting_test;
    mod er01_restroom_parity_test;
    mod first_person_body_view_test;
    pub mod harness;
    mod ob01_observation_deck_parity_test;
    mod render_tests;
    mod sh2_100_fx_test;
    mod sh2_101_mirror_test;
    mod sh2_102_insects_and_gtao_test;
    mod sh2_103_flashlight_reflection_test;
    mod sh2_104_water_enhancement_test;
    mod sh2_106_glb_render_test;
    mod sh2_119_rain_glass_flare_test;
    mod sh2_11_clustered_lighting_test;
    mod sh2_120_maria_hair_test;
    mod sh2_121_ob01_map_materials_test;
    mod sh2_122_map_curb_culling_test;
    mod sh2_135_lighting_specular_fog_test;
    mod sh2_136_shadows_post_test;
    mod sh2_149_ob01_tree_border_test;
    mod sh2_153_forest_trail_fog_parity_test;
    mod sh2_159_map_geo_visibility_test;
    mod sh2_161_ob01_tree_artifacts_test;
    mod sh2_183_forest_outdoor_streaming_test;
    mod sh2_186_forest_visual_parity_test;
    mod sh2_190_forest_trail_particle_fog_test;
    mod sh2_192_angela_hair_parity_test;
    mod sh2_194_depth_fog_clamp_far_clip_test;
    mod sh2_196_graveyard_haka_agl_tiles_test;
    mod sh2_197_angela_hair_parity_test;
    mod sh2_206_skeletal_hair_parity_test;
    mod sh2_208_ca25_newspaper_depth_bias_test;
    mod sh2_209_town_east_floor_hole_test;
    mod sh2_223_playtest_parity_test;
    mod sh2_229_fog_and_zfighting_test;
    mod sh2_234_ca25_ca12_parity_test;
    mod sh2_238_indoor_fog_parity_test;
    mod sh2_243_cb54_blood_and_ap22_door_test;
    mod sh2_248_apartments_visual_proof;
    mod sh2_249_act1b_visual_proof_test;
    mod sh2_250_act2a_visual_proof_test;
    mod sh2_251_act2b_visual_proof_test;
    mod sh2_252_bfw_visual_proof_test;
    mod sh2_257_playtest_rendering_fixes_test;
    mod sh2_259_visual_proof_test;
    mod sh2_268_gun_fx_and_shadow_parity_test;
    mod sh2_270_ob01_grate_seam_test;
    mod sh2_275_james_hair_lens_flare_test;
    mod sh2_283_vfx_and_boatmask_test;
    mod sh2_284_lighting_parity_test;
    mod sh2_284_visual_proof_test;
    mod sh2_295_lazy_targets_test;
    mod sh2_32_volumetric_fog_test;
    mod sh2_33_darkness_modulation_test;
    mod sh2_35_enemy_models_test;
    mod sh2_78_world_streaming_test;
    mod sh2_79_blood_effects_test;
    mod sh2_80_lake_water_test;
    mod sh2_81_shadows_lighting_test;
    mod sh2_86_post_smaa_grain_trails_test;
    mod sh2_97_hdr_scrgb_oled_test;
    mod sh2_98_dust_and_fog_test;
}
