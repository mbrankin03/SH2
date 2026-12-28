//! Layer 4 offscreen visual proof & diagnostic suite for `SH2-423`:
//! - `ap84` (`knife_agl`, frames `1602.5` and `2273.5`)
//! - `ps189` (`killer_edi`, frames `251.2` and `556.9`)
//! - `cc07` (`deai`, frame `1331.9`)
//! - `ps85` (`ikiteruka_1`, frame `328.4`)
//! - `ap30` (Room 205 mannequin dress spotlight, pre-flashlight pickup)
//!
//! Run with `SH2_PREVIEW_OUT=<dir> SH2_423_TAG=before|after`.

mod ap30_case;
mod cutscene_case;
mod single_hit;

use glam::Mat4;
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::AssetPathResolver;
use sh2_core::collision::CollisionWorld;
use sh2_renderer::{RenderContext, RendererConfig};

use cutscene_case::render_cutscene_case;

pub(super) fn build_world_bones(
    world_row: &[[f32; 4]; 4],
    pose: &[[[f32; 4]; 4]],
) -> Vec<[[f32; 4]; 4]> {
    let world_col = Mat4::from_cols_array_2d(world_row).transpose();
    pose.iter()
        .map(|l| (world_col * Mat4::from_cols_array_2d(l).transpose()).to_cols_array_2d())
        .collect()
}

pub(super) fn load_collision(area: &str, room: &str) -> CollisionWorld {
    let resolver = AssetPathResolver::resolve();
    let path = resolver
        .game_root
        .join(format!("data/bg/{area}/{room}.cld"));
    if let Ok(bytes) = std::fs::read(&path) {
        if let Ok(cld) = parse_cld(&bytes) {
            return CollisionWorld::from_cld(&cld);
        }
    }
    CollisionWorld::new()
}

pub(super) fn load_kg2(area: &str, room: &str) -> Option<sh2_assets::formats::kg::KgFile> {
    let resolver = AssetPathResolver::resolve();
    let path = resolver
        .game_root
        .join(format!("data/bg/{area}/{room}.kg2"));
    let bytes = std::fs::read(&path).ok()?;
    sh2_assets::formats::kg::parse_kg2(&bytes)
        .ok()
        .filter(|k| !k.parts.is_empty())
}

#[test]
fn test_sh2_423_shadows_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap84.map").exists()
        || !resolver.data_dir.join("bg/ps/ps189.map").exists()
        || !resolver.data_dir.join("bg/ps/ps85.map").exists()
    {
        eprintln!("[SH2-423] Skipping visual proof: retail maps not available");
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-423] Skipping headless GPU test (no adapter)");
        return;
    };
    let tag = std::env::var("SH2_423_TAG").unwrap_or_else(|_| "run".to_string());
    for enhanced in [false, true] {
        render_cutscene_case(
            &ctx,
            "knife_agl",
            "ap",
            "ap84",
            "AP",
            84,
            1602.5,
            &tag,
            "ap84_f1602",
            enhanced,
        );
        render_cutscene_case(
            &ctx,
            "knife_agl",
            "ap",
            "ap84",
            "AP",
            84,
            2273.5,
            &tag,
            "ap84_f2273",
            enhanced,
        );
        render_cutscene_case(
            &ctx,
            "killer_edi",
            "ps",
            "ps189",
            "PS",
            189,
            251.2,
            &tag,
            "ps189_f251",
            enhanced,
        );
        render_cutscene_case(
            &ctx,
            "killer_edi",
            "ps",
            "ps189",
            "PS",
            189,
            556.9,
            &tag,
            "ps189_f556",
            enhanced,
        );
        render_cutscene_case(
            &ctx,
            "deai",
            "cc",
            "cc07",
            "CC",
            7,
            1331.9,
            &tag,
            "cc07_f1331",
            enhanced,
        );
        render_cutscene_case(
            &ctx,
            "ikiteruka_1",
            "ps",
            "ps85",
            "PS",
            85,
            328.4,
            &tag,
            "ps85_f328",
            enhanced,
        );
        ap30_case::render_ap30_case(&ctx, &tag, enhanced);
    }
}
