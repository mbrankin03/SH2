//! `SH2-415` / `SH2-429` `cc74..cc77` retail pier geometry parity check.
//!
//! `SH2-429` removed the synthetic `SH2-415` opaque abyss floor quad (`Y = +2750.0 mm`) after live
//! retail `sh2pc.exe` verification at `cc75` confirmed no solid floor quad exists below the grate.

use sh2_assets::formats::map::{parse_map, BatchGroup};
use sh2_assets::AssetPathResolver;
use sh2_renderer::{GpuMap, RenderContext, RendererConfig};

#[test]
fn sh2_429_cc74_to_cc77_match_retail_opaque_batch_count_without_synthetic_floor() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cc/cc77.map").exists() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 320,
        height: 180,
        enable_hdr: true,
        enable_fog: true,
        enable_post: false,
    }) else {
        return;
    };

    for stem in ["cc74", "cc75", "cc76", "cc77"] {
        let rel = format!("bg/cc/{stem}.map");
        let bytes = std::fs::read(resolver.data_dir.join(&rel)).expect("read cc map");
        let map = parse_map(&bytes, &rel).expect("parse cc map");
        let expected_opaque = map
            .batches
            .iter()
            .filter(|b| {
                !b.indices.is_empty() && !b.positions.is_empty() && b.group == BatchGroup::Opaque
            })
            .count();
        let gpu_map = GpuMap::from_map(&ctx.device, &map);
        assert_eq!(
            gpu_map.batches_for_group(BatchGroup::Opaque).len(),
            expected_opaque,
            "{stem} must contain exact retail opaque batch count with zero synthetic abyss quad"
        );
    }
}
