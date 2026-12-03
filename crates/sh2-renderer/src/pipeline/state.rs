use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct CameraUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub inv_proj: [[f32; 4]; 4],
    /// Camera eye position `(x, y, z)` and debug shading mode in `w` (`0.0` = Textured, `1.0` = Clay, `2.0` = Normals, `3.0` = Studio 3-Point).
    pub cam_pos: [f32; 4],
    /// Inverse view-projection matrix for world-space ray reconstruction in volumetric compute passes (`SH2-32`).
    pub inv_view_proj: [[f32; 4]; 4],
    /// Optional world-space mirror clip plane `(nx, ny, nz, d)` (`dot(n, p) + d < 0 => discard`).
    /// All zeros disables clipping.
    pub clip_plane: [f32; 4],
}

impl Default for CameraUniforms {
    fn default() -> Self {
        let id = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        Self {
            view_proj: id,
            inv_proj: id,
            cam_pos: [0.0, 0.0, 0.0, 1.0],
            inv_view_proj: id,
            clip_plane: [0.0; 4],
        }
    }
}

/// Authentic PS2/PC quantized 8-bit alpha-test cutoff (`alpha > 0` in `[0..=255]`):
/// - `SLUS_202.28` `shGs_InitDefaultRegsEnv` (`0x001909e0`) & `InitEnv1` (`0x002a9780`):
///   `TEST_1 = 0x5000d` (`ATE = 1`, `ATST = 6 [GREATER]`, `AREF = 0`, `AFAIL = 0 [KEEP]`).
/// - `sh2pc.exe` `FUN_005b4cc0` (`0x005b4cc0`, Opaque/Transparent `.map` pass) and
///   `0x005b1694` (`sh2pc_005a0000.c:7565-7569`, Decal pass):
///   `D3DRS_ALPHATESTENABLE = 1`, `D3DRS_ALPHAFUNC = 5 (D3DCMP_GREATER)`, `D3DRS_ALPHAREF = 0`.
pub const MAP_ALPHA_TEST_THRESHOLD: f32 = 0.5 / 255.0;

/// Verified hardware render-state contract for a `.map` [`sh2_assets::formats::map::BatchGroup`].
///
/// Derived 1:1 from `sh2pc.exe`:
/// - `D3DRS_CULLMODE (0x16) = 2 (D3DCULL_CW)` -> CCW front-face with hardware backface culling
///   across `Opaque`, `Transparent` (`FUN_005b4cc0` `0x005b4cc0`), and `Decal`
///   (`sh2pc_005a0000.c:7534,7547`).
/// - `D3DRS_ALPHATESTENABLE = 1`, `D3DCMP_GREATER`, `D3DRS_ALPHAREF = 0` across all three groups
///   (`FUN_005b4cc0` `0x005b4cc0` & `SLUS_202.28` `shGs_InitDefaultRegsEnv` `0x001909e0`).
/// - `MapMaterial.mode` (`FUN_005b2d40` `0x005b2d40` / `DAT_008f0338`) selects lighting/specular
///   shader mode only and never overrides `D3DRS_CULLMODE` or `D3DRS_ALPHATESTENABLE`.
/// - `D3DRS_ZBIAS (0x2f)`: `FUN_005b4cc0` (`0x005b4cc0`) sets `D3DRS_ZBIAS = 1` (baseline) for
///   both `Opaque` (`iVar2 == 0`) and `Transparent` (`iVar2 == 1`); `LAB_005b1694` (`0x005b1694`,
///   `sh2pc_005a0000.c:7567-7568`) sets `D3DRS_ZBIAS = (&DAT_006bce50)[DAT_00a333c4 * 4]` (`2` or
///   `4` from table `0x006bce48`) for `Decal`. D3D8 `D3DRS_ZBIAS` is a pure integer constant depth
///   offset with zero slope scale (`slope_scale: 0.0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapBatchRenderState {
    /// Hardware primitive cull mode (`Some(Face::Back)` = `D3DCULL_CW` with `FrontFace::Ccw`).
    pub cull_mode: Option<wgpu::Face>,
    /// Front-face winding (`FrontFace::Ccw`, matching `D3DCULL_CW` in `sh2pc.exe`).
    pub front_face: wgpu::FrontFace,
    /// Whether depth writes are enabled (`true` across `Opaque`, `Decal`, and `Transparent`:
    /// `SLUS_202.28` `shGs_InitDefaultRegsEnv` `0x001909e0` `ZBUF_1 = 0x3a0001c0` `ZMSK = 0`;
    /// `sh2pc.exe` `FUN_005b4cc0` `0x005b4cc0` & `0x005b1694` `D3DRS_ZWRITEENABLE (0x0e) = 1`).
    pub depth_write_enabled: bool,
    /// Whether alpha blending is enabled (`false` for `Opaque`, `true` for `Decal`/`Transparent`).
    pub alpha_blending: bool,
    /// Quantized alpha-test discard threshold (`MAP_ALPHA_TEST_THRESHOLD` = `0.5 / 255.0`).
    pub alpha_test_threshold: f32,
    /// Hardware depth bias matching `sh2pc.exe` `D3DRS_ZBIAS (0x2f)` (`FUN_005b4cc0` / `LAB_005b1694`).
    pub depth_bias: wgpu::DepthBiasState,
}

/// Returns the 1:1 `sh2pc.exe` / `SLUS_202.28` hardware render state for `group`.
#[must_use]
pub const fn map_batch_render_state(
    group: sh2_assets::formats::map::BatchGroup,
) -> MapBatchRenderState {
    use sh2_assets::formats::map::BatchGroup;
    match group {
        BatchGroup::Opaque => MapBatchRenderState {
            cull_mode: Some(wgpu::Face::Back),
            front_face: wgpu::FrontFace::Ccw,
            depth_write_enabled: true,
            alpha_blending: false,
            alpha_test_threshold: MAP_ALPHA_TEST_THRESHOLD,
            // 1:1 `sh2pc.exe` `FUN_005b4cc0` (`0x005b4cc0`): `D3DRS_ZBIAS (0x2f) = 1` (baseline).
            depth_bias: wgpu::DepthBiasState {
                constant: 0,
                slope_scale: 0.0,
                clamp: 0.0,
            },
        },
        BatchGroup::Decal => MapBatchRenderState {
            cull_mode: Some(wgpu::Face::Back),
            front_face: wgpu::FrontFace::Ccw,
            // 1:1 `sh2pc.exe` `0x005b1694` (`sh2pc_005a0000.c:7536,7549,7558,7570`):
            // `D3DRS_ZWRITEENABLE (0x0e) = 1` with `D3DCMP_LESSEQUAL (0x17 = 4)` so foreground
            // decals (e.g. `ob01` power lines at `Z = -4884 mm`) write their true depth and never
            // inherit far-vista fog (`Z = 10,500 mm`) from the skybox behind them.
            depth_write_enabled: true,
            alpha_blending: true,
            alpha_test_threshold: MAP_ALPHA_TEST_THRESHOLD,
            // 1:1 `sh2pc.exe` `LAB_005b1694` (`0x005b1694`, `sh2pc_005a0000.c:7567-7568`):
            // `D3DRS_ZBIAS (0x2f) = (&DAT_006bce50)[idx * 4]` (`2` or `4`, table `0x006bce48`).
            // D3D8 `D3DRS_ZBIAS` is a pure constant integer offset with zero slope scale; a
            // non-zero `slope_scale` pulls recessed drop-shadow decals in front of raised floor
            // props (e.g. `ca25.map` tunnel newspapers) at grazing camera angles (`SH2-208`).
            // Under Reverse-Z (`Depth32Float`, `near=1.0 -> far=0.0`, `GreaterEqual`), positive
            // ULP bias pulls fragments toward the camera; `constant: 32` clears coplanar `f32`
            // wall/poster ULP jitter in `ca23`/`ca25` while staying orders of magnitude smaller
            // than the `5 mm` `ca25` newspaper-to-shadow gap (>2,800 ULPs at 5.5–11 m, `SH2-234`).
            depth_bias: wgpu::DepthBiasState {
                constant: 32,
                slope_scale: 0.0,
                clamp: 0.0,
            },
        },
        BatchGroup::Transparent => MapBatchRenderState {
            cull_mode: Some(wgpu::Face::Back),
            front_face: wgpu::FrontFace::Ccw,
            // 1:1 `sh2pc.exe` `FUN_005b4cc0` (`0x005b4cc0`, `sh2pc_005b0000.c:2325-2391`):
            // `D3DRS_ZWRITEENABLE (0x0e) = 1` with `D3DCMP_LESSEQUAL (0x17 = 4)` stays enabled
            // across BOTH `iVar2 == 0` (`Opaque`) and `iVar2 == 1` (`Transparent`) `.map` passes
            // (paired with `SLUS_202.28` `shGs_InitDefaultRegsEnv` `0x001909e0` `ZBUF_1 = 0x3a0001c0`
            // `ZMSK = 0` + `TEST_1 = 0x5000d` `ATST = GREATER, AREF = 0`). Outdoor road-edge
            // transition / curb-seam floor strips (e.g. `cb57.map` `mat[2] tid=2792`, `cb52.map`
            // `mat[5] tid=2768`) live exclusively in `BatchGroup::Transparent` with no opaque
            // floor beneath them; writing depth prevents post-geometry fog from seeing far-plane
            // `depth == 1.0` and painting flat-gray fog holes over the floor (`SH2-209`).
            depth_write_enabled: true,
            alpha_blending: true,
            alpha_test_threshold: MAP_ALPHA_TEST_THRESHOLD,
            // Pure constant half-step (`+16` Reverse-Z `Depth32Float` ULPs, zero slope scale) keeps
            // coplanar `BatchGroup::Transparent` corridor overlays (e.g. `ca25.map` `batch[5] tid=2476`)
            // ahead of `Opaque` walls (`0`) while preserving `Decal` (`+32`) priority on top and keeping
            // `5 mm` `ca25` raised newspapers cleanly ahead (`SH2-223`, `SH2-234`).
            depth_bias: wgpu::DepthBiasState {
                constant: 16,
                slope_scale: 0.0,
                clamp: 0.0,
            },
        },
    }
}
