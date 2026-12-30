use sh2_app::stage_sweep::{
    enumerate_retail_sweep_catalog, AnomalyFlag, CatalogFilter, HeadlessRoomHarness,
    SweepThresholds, VisualSweepMode,
};
use sh2_assets::AssetPathResolver;

#[test]
fn headless_gpu_three_representative_rooms_both_modes() {
    let require_retail = std::env::var("SH2_REQUIRE_RETAIL").as_deref() == Ok("1");
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/er/er01.map").exists() {
        if require_retail {
            panic!(
                "SH2_REQUIRE_RETAIL=1 but retail assets missing under {}",
                resolver.data_dir.display()
            );
        }
        return;
    }

    let Some(mut harness) = HeadlessRoomHarness::new(resolver.clone()) else {
        if require_retail {
            panic!("SH2_REQUIRE_RETAIL=1 but no headless wgpu GPU adapter available");
        }
        return;
    };

    let targets = enumerate_retail_sweep_catalog(
        &resolver,
        &CatalogFilter {
            include_rooms: vec!["er01".into(), "ob01".into(), "ap22".into()],
            max_rooms: None,
        },
    );
    assert_eq!(
        targets.len(),
        3,
        "Expected er01, ob01, and ap22 in filtered retail catalog"
    );

    let thresholds = SweepThresholds::default();
    let (entries, frames_rendered) = harness.sweep_targets(
        &targets,
        &[VisualSweepMode::VanillaPs2, VisualSweepMode::Enhanced],
        8,
        &thresholds,
        None,
        None,
        false,
    );
    assert_eq!(entries.len(), 6);
    assert_eq!(frames_rendered, 48);

    for e in &entries {
        assert!(
            e.spatial.matrices_finite,
            "Non-finite matrix in {} ({:?})",
            e.room_id, e.mode
        );
        assert!(
            !e.anomalies.contains(&AnomalyFlag::PitchBlack),
            "Unexpected pitch-black frame in {} ({:?}): p95={:.1}",
            e.room_id,
            e.mode,
            e.luminance.p95
        );
        assert!(
            !e.anomalies.contains(&AnomalyFlag::VoidClearColor),
            "Unexpected void frame in {} ({:?}): void={:.1}%",
            e.room_id,
            e.mode,
            e.luminance.clear_void_ratio * 100.0
        );
        assert!(
            e.passed,
            "Expected {} ({:?}) to pass visual sweep, got anomalies={:?} (max_osc={:.2})",
            e.room_id, e.mode, e.anomalies, e.max_tile_oscillation
        );
    }
}
