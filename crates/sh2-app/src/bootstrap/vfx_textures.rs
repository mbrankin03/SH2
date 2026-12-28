//! Startup retail `.tbn2` texture uploads for Fire, Water Ripples, Water Splashes,
//! Impact Sparks, and Toluca Lake Boatmask (`SH2-283`).
//!
//! All paths verified against `SLUS_202.28` `_TextureInfomeation_Table` (`0x00371420`)
//! and `sh2pc.exe` (`0x00690bb4..0x0069320c`):
//! - `FxTextureSlot::Fire` <- `pic/effect/fire01.tbn2` (`_TextureInfomeation_Table[0x03]`),
//!   fallback `pic/effect/fire00.tbn2`
//! - `FxTextureSlot::Smoke` (`GUN_FX_TEXTURE_SLOT`) <- already bound to `pic/effect/playable0.tbn2`
//!   (`_TextureInfomeation_Table[0x00]`), shared cleanly by GunFire/GunSmoke (`ef_stage.c`) and
//!   `ef_smoke.c` with zero slot collision
//! - `FxTextureSlot::Water` <- `pic/effect/water40.tbn2` (`_TextureInfomeation_Table[0x10]`),
//!   fallback `pic/effect/water00.tbn2` (`_TextureInfomeation_Table[0x0c]`)
//! - `FxTextureSlot::Splash` <- `pic/effect/sprash.tbn2` (`sh2pc.exe` `0x00692e9c`)
//! - `FxTextureSlot::Spark` <- `pic/effect/spark.tbn2` (`sh2pc.exe` `0x00692eb8`)
//! - `BoatMaskPipeline` <- `pic/effect/boatmask.tbn2` (`_TextureInfomeation_Table[0x14]`)

use sh2_assets::formats::TextureLoader;
use sh2_core::effects::{
    BOATMASK_TEXTURE_FALLBACK_PATH, BOATMASK_TEXTURE_PATH, LIGHTHOUSE_BEACON_TEXTURE_FALLBACK_PATH,
    LIGHTHOUSE_BEACON_TEXTURE_PATH, SQUASHED_CREEPER_TEX_FALLBACK_PATH, SQUASHED_CREEPER_TEX_PATH,
};
use sh2_renderer::effects::{
    FxTextureSlot, FIRE_FX_ATLAS_FALLBACK_PATH, FIRE_FX_ATLAS_PATH, SPARK_FX_ATLAS_PATH,
    WATER_POOL_FX_ATLAS_FALLBACK_PATH, WATER_POOL_FX_ATLAS_PATH, WATER_SPLASH_FX_ATLAS_PATH,
};
use sh2_renderer::RenderContext;

fn load_first_available(
    tex_loader: &TextureLoader,
    paths: &[&str],
    prefer_sh2ee: bool,
    apply_4k: bool,
) -> Option<sh2_assets::formats::DecodedTexture> {
    for path in paths {
        if let Ok(tex) = tex_loader.load_texture_for_quality(path, prefer_sh2ee, apply_4k) {
            return Some(tex);
        }
    }
    None
}

/// Uploads retail `.tbn2` effect sheets (`fire01`/`fire00`, `water40`/`water00`, `sprash`,
/// `spark`, and `boatmask`) to `render_ctx` without colliding with `GUN_FX_TEXTURE_SLOT`
/// (`FxTextureSlot::Smoke` = `playable0.tbn2`).
pub(super) fn upload_vfx_sheets_and_boatmask(
    render_ctx: &mut RenderContext,
    tex_loader: &TextureLoader,
    prefer_sh2ee: bool,
    apply_4k: bool,
) {
    let fx_slots: [(FxTextureSlot, &str, &[&str]); 5] = [
        (
            FxTextureSlot::Fire,
            "Fire",
            &[
                FIRE_FX_ATLAS_PATH,
                FIRE_FX_ATLAS_FALLBACK_PATH,
                "etc/effect/fire01.tbn2",
                "etc/effect/fire00.tbn2",
            ],
        ),
        (
            FxTextureSlot::Water,
            "WaterPool",
            &[
                WATER_POOL_FX_ATLAS_PATH,
                WATER_POOL_FX_ATLAS_FALLBACK_PATH,
                "etc/effect/water40.tbn2",
                "etc/effect/water00.tbn2",
            ],
        ),
        (
            FxTextureSlot::Splash,
            "WaterSplash",
            &[WATER_SPLASH_FX_ATLAS_PATH, "etc/effect/sprash.tbn2"],
        ),
        (
            FxTextureSlot::Spark,
            "ImpactSpark",
            &[SPARK_FX_ATLAS_PATH, "etc/effect/spark.tbn2"],
        ),
        (
            FxTextureSlot::SquashedCreeper,
            "SquashedCreeper",
            &[
                SQUASHED_CREEPER_TEX_PATH,
                SQUASHED_CREEPER_TEX_FALLBACK_PATH,
            ],
        ),
    ];

    for (slot, label, paths) in fx_slots {
        if let Some(tex) = load_first_available(tex_loader, paths, prefer_sh2ee, apply_4k) {
            render_ctx.upload_billboard_fx_texture(
                slot,
                &tex.rgba,
                tex.width as u32,
                tex.height as u32,
            );
            tracing::info!(
                "Uploaded {} ({}x{}) to Billboard FX {:?} slot.",
                paths[0],
                tex.width,
                tex.height,
                label
            );
        }
    }

    if let Some(mask) = load_first_available(
        tex_loader,
        &[BOATMASK_TEXTURE_PATH, BOATMASK_TEXTURE_FALLBACK_PATH],
        prefer_sh2ee,
        apply_4k,
    ) {
        render_ctx.upload_boatmask_texture(&mask.rgba, mask.width as u32, mask.height as u32);
        tracing::info!(
            "Uploaded boatmask.tbn2 ({}x{}) to BoatMaskPipeline.",
            mask.width,
            mask.height
        );
    }

    if let Some(flare) = load_first_available(
        tex_loader,
        &[
            LIGHTHOUSE_BEACON_TEXTURE_PATH,
            LIGHTHOUSE_BEACON_TEXTURE_FALLBACK_PATH,
        ],
        prefer_sh2ee,
        apply_4k,
    ) {
        render_ctx.upload_lighthouse_beacon_texture(
            &flare.rgba,
            flare.width as u32,
            flare.height as u32,
        );
        tracing::info!(
            "Uploaded flear.tbn2 ({}x{}) to Toluca Lake Lighthouse Beacon.",
            flare.width,
            flare.height
        );
    }
}
