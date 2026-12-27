//! Layer 4 headless GPU visual & motion proof for `SH2-416` (gated behind `SH2_416_PROOF_DIR`):
//! 1. `hp37` Flesh Lips grapple (`GRAB` `230..=244` -> `LOOP` `245..=268` -> grounded `RELEASE`
//!    `299..=328` via `PlayerSetHeight` `0x00107aa0`, zero 250 mm teleport).
//! 2. `ps97` Abstract Daddy corner-push containment via 5-iteration `cl_collect_chara_all` with
//!    interleaved `ps97.cld` wall re-projection (0 wall breaches).
//! 3. `ps193` Eddie Phase 2 meat-slab pathing (`ray_nearest_eddie_meat_hit_inflated`, `r_eff=400mm`)
//!    steering around `NIK_MEAT_POSITIONS_MM` in `Search` state.
//! 4. `ru73` Mary Final Boss hover driven by exact ANSI-LCG `sh_sway1f(-250.0, 0.1)` with 30 Hz-
//!    invariant SDE scaling (smooth `[-17750, -17250]` mm envelope).

mod harness;
mod scenes;

use sh2_assets::AssetPathResolver;
use sh2_renderer::{RenderContext, RendererConfig};

use harness::proof_out_dir;
use scenes::{render_hp37_proof, render_ps193_proof, render_ps97_proof, render_ru73_proof};

#[test]
fn sh2_416_gpu_visual_proof_all_four_boss_fixes() {
    let Some(out_dir) = proof_out_dir() else {
        return;
    };
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 384,
        height: 384,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };
    let resolver = AssetPathResolver::resolve();
    render_hp37_proof(&ctx, &resolver, &out_dir);
    render_ps97_proof(&ctx, &resolver, &out_dir);
    render_ps193_proof(&ctx, &resolver, &out_dir);
    render_ru73_proof(&ctx, &resolver, &out_dir);
}
