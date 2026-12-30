//! Runtime PS2 `.kg1` character & `.kg2` static room/outdoor stencil & drop-shadow pass dispatch
//! (`sh2shd_shadow_env.c` + `sh2shd_shadow_model.c`, `SH2-268`, `SH2-397`).
//!
//! Keeps `sh2-app` thin by delegating all PS2 room/cutscene shadow environment queries,
//! suppression worklists, self-shadow light calculations, and `.kg1`/`.kg2` extrusion/flattening
//! to `sh2_renderer::shadow`.

mod casters;
mod cutscene_casters;
mod kg2_cache;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod weapon_stencil_tests;

use glam::Vec3;
use sh2_assets::formats::kg::KgFile;
use sh2_core::config::ShadowQualityMode;
use sh2_core::lighting::DrawEnvData;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::shadow::{
    build_bg_kg2_shadow_volumes_with_flags, check_bg_light_exist, check_draw_order_at_frame,
    resolve_shadow_filter_override, sh2gfw_use_stencil_shadow, sh2shd_drop_shadow_light_dir,
    sh2shd_get_demo_drop_shadow_env_at_frame, sh2shd_get_drop_shadow_env,
    sh2shd_get_shadow_env_bg_with_flags, BgShadowBuildInput, BgShadowBuildResult,
    CharacterShadowBuildResult, ShadowEnvEntry, ShadowOffWork, ShadowVolumeScratch,
    ShadowVolumeVertex, DEFAULT_ENV_BG, MAX_BG_KG2_MAPS,
};

use smallvec::SmallVec;

use crate::state::AppState;

use super::super::super::room_code::StackRoomCode;
use casters::{
    append_character_caster_with_parent, append_secondary_character_shadows,
    build_world_bone_matrices_col_major, CasterFrameParams, InheritedJmsShadow,
};
use kg2_cache::Kg2RoomCache;

/// Reusable per-frame CPU state & scratch buffers for PS2 `.kg1`/`.kg2` shadow-pass dispatch
/// (`SH2-268`, `SH2-397`).
pub(crate) struct RuntimeShadowPassState {
    pub shadow_off: ShadowOffWork,
    pub scratch: ShadowVolumeScratch,
    pub bone_matrices_scratch: Vec<[[f32; 4]; 4]>,
    pub stencil_verts_scratch: Vec<ShadowVolumeVertex>,
    pub drop_verts_scratch: Vec<ShadowVolumeVertex>,
    /// Lazy cache of parsed static room & outdoor `.kg2` shadow models (`SH2-397`).
    pub kg2_cache: Kg2RoomCache,
    /// Reusable stack-resident list of active `.kg2` room/tile codes for the current frame (`SH2-506`).
    pub active_kg2_codes_scratch: SmallVec<[StackRoomCode; MAX_BG_KG2_MAPS]>,
    /// Most recently evaluated `sh2shd_get_shadow_env_bg` (`0x0027e310`) entry for the active room.
    pub last_bg_env: ShadowEnvEntry,
    /// Most recently evaluated [`BgShadowBuildResult`] for static `.kg2` shadows (`SH2-397`).
    pub last_bg_result: Option<BgShadowBuildResult>,
    /// Most recently evaluated [`CharacterShadowBuildResult`] for the active player character.
    pub last_character_result: Option<CharacterShadowBuildResult>,
    /// Total `.kg1` character casters extruded during the most recent frame (`SH2-397`).
    pub last_char_caster_count: usize,
}

impl Default for RuntimeShadowPassState {
    fn default() -> Self {
        Self {
            shadow_off: ShadowOffWork::default(),
            scratch: ShadowVolumeScratch::default(),
            bone_matrices_scratch: Vec::with_capacity(64),
            stencil_verts_scratch: Vec::with_capacity(4096),
            drop_verts_scratch: Vec::with_capacity(2048),
            kg2_cache: Kg2RoomCache::default(),
            active_kg2_codes_scratch: SmallVec::new(),
            last_bg_env: DEFAULT_ENV_BG,
            last_bg_result: None,
            last_character_result: None,
            last_char_caster_count: 0,
        }
    }
}

/// Inputs required by [`sync_runtime_shadow_volumes`] for the current frame.
pub(super) struct ShadowPassContext<'a> {
    pub effective_room_code: &'a str,
    pub packed_map_id: Option<u32>,
    pub sh2ee_room_id: u32,
    pub sh2ee_shadow_fixes_enabled: bool,
    pub effective_shadow_mode: ShadowQualityMode,
    pub opacity: f32,
    pub is_dark_room: bool,
    pub draw_env: Option<DrawEnvData>,
    /// `DrawEnvData +0x0E` (`Get_NowRoomShadowDense` `0x00250ec0`): `0` = drop shadow only,
    /// `2` = stencil with BG shadows disabled, non-zero = stencil shadow volumes.
    pub shadow_dense: i16,
    pub has_active_spotlight_cone: bool,
    pub jms_spot_on: bool,
    pub bg_spot_active: bool,
    pub use_pc_drop_bias: bool,
    pub cull_behind_hemisphere_force_draw: bool,
    /// `true` only in modern First-Person `HideHeadOnly` mode (never Classic PS2 rail cameras),
    /// excluding James's `.kg1` caster so no disembodied human after-image floats under the eye.
    pub is_fps_hide_head: bool,
    pub demo_id: u32,
    pub demo_frame: f32,
    pub angela_z_mm: f32,
    pub cam_eye: Vec3,
    pub spot_uniforms: &'a SpotlightUniforms,
}

/// Resolves live PS2 `EventProgressCheck()` (`SLUS_202.28` `0x001aaf00`) from the active campaign
/// orchestrator's `EventFlags` and `Stage_Data::glb_crd` (`SH2-397`).
///
/// Returns `0` when outside Campaign mode (e.g. standalone Test Rooms).
#[must_use]
pub(super) fn resolve_live_event_progress(
    state: &AppState,
    effective_room_code: &str,
    room_id: i16,
    player_pos: Vec3,
) -> i32 {
    let glb_crd = state
        .campaign_orchestrator
        .as_ref()
        .and_then(|orch| orch.active_manifest.as_ref())
        .map(|m| sh2_core::campaign::room_name::stage_glb_crd(m.stage_id))
        .filter(|&g| g != 0)
        .or_else(|| sh2_core::campaign::room_name::room_id_glb_crd(effective_room_code))
        .unwrap_or(0);
    sh2_core::events::event_progress_check(
        glb_crd,
        room_id as u8,
        player_pos.to_array(),
        &state.sim_core.scenario.flags,
    )
}

/// Evaluates `ShadowOffWork`, `sh2shd_get_shadow_env_bg`, `sh2shd_get_drop_shadow_env`, and
/// `build_character_shadow_volumes` for the active primary character, populating `shadow_pass`'s
/// vertex scratch buffers and returning `(drop_enabled, bg_env)`.
#[allow(clippy::too_many_arguments)]
fn evaluate_runtime_shadow_pass(
    shadow_pass: &mut RuntimeShadowPassState,
    kg: Option<&KgFile>,
    chara_id: u16,
    chara_pos_mm: Vec3,
    player_yaw: f32,
    ground_y_mm: f32,
    ground_normal: Vec3,
    bfw_attic_candle_lit: bool,
    params: &CasterFrameParams,
) -> (bool, ShadowEnvEntry, Option<InheritedJmsShadow>) {
    shadow_pass.shadow_off.reset();
    if params.demo_id > 0 {
        shadow_pass.shadow_off.apply_demo_rules(
            params.demo_id as i32,
            params.demo_frame,
            params.angela_z_mm,
        );
    } else {
        shadow_pass.shadow_off.apply_gameplay_rules_full(
            params.stage_id,
            params.room_id,
            params.view_pos_mm,
            chara_pos_mm,
            player_yaw,
        );
    }

    let bg_env = sh2shd_get_shadow_env_bg_with_flags(
        params.stage_id,
        params.room_id,
        params.event_progress,
        params.jms_spot_on,
        chara_pos_mm.z,
        params.view_pos_mm.y,
        bfw_attic_candle_lit,
    );
    shadow_pass.last_bg_env = bg_env;

    let drop_enabled = params.drop_env.enable != 0;

    shadow_pass.stencil_verts_scratch.clear();
    shadow_pass.drop_verts_scratch.clear();
    shadow_pass.last_character_result = None;
    shadow_pass.last_bg_result = None;
    shadow_pass.last_char_caster_count = 0;

    let Some(kg) = kg else {
        return (drop_enabled, bg_env, None);
    };
    if shadow_pass.bone_matrices_scratch.is_empty() {
        return (drop_enabled, bg_env, None);
    }

    let (result, parent_jms) = append_character_caster_with_parent(
        kg,
        &shadow_pass.bone_matrices_scratch,
        chara_id,
        0,
        chara_pos_mm,
        ground_y_mm,
        ground_normal,
        None,
        params,
        &mut shadow_pass.shadow_off,
        &mut shadow_pass.scratch,
        &mut shadow_pass.stencil_verts_scratch,
        &mut shadow_pass.drop_verts_scratch,
    );
    shadow_pass.last_character_result = Some(result);
    shadow_pass.last_char_caster_count = 1;
    (drop_enabled, bg_env, parent_jms)
}

/// Evaluates SH2:EE room- and cutscene-level shadow suppression fixes (`Room312Shadow.cpp:32-53`,
/// `AtticShadowFixes.cpp:73-83`, and `DisableShadowCutscene.cpp:44-46`) gated on
/// `sh2ee_shadow_fixes_enabled` so strict 1:1 Vanilla PS2 mode is never affected (`SH2-284`,
/// `SH2-285`).
#[must_use]
pub(super) fn should_suppress_sh2ee_room_shadow(
    effective_room_code: &str,
    sh2ee_room_id: u32,
    demo_id: u32,
    cam_eye_x: f32,
    cam_eye_y: f32,
    sh2ee_shadow_fixes_enabled: bool,
) -> bool {
    if !sh2ee_shadow_fixes_enabled {
        return false;
    }
    if demo_id > 0 && sh2_core::lighting::should_disable_cutscene_shadows(demo_id, cam_eye_x) {
        return true;
    }
    if sh2_core::lighting::should_suppress_room312_balcony_shadow(
        effective_room_code,
        sh2ee_room_id,
    ) {
        return true;
    }
    sh2_core::lighting::bfaw_attic_shadow_cutoff_y_gated(
        sh2ee_room_id,
        cam_eye_y,
        sh2ee_shadow_fixes_enabled,
    ) < 0.0
}

/// Collects active room / outdoor `.kg2` codes (up to [`MAX_BG_KG2_MAPS`] = 4) for the current
/// frame, preferring resident outdoor tiles when the outdoor tile pool is active.
fn collect_active_kg2_codes(state: &mut AppState, effective_room_code: &str) {
    let codes = &mut state.shadow_pass.active_kg2_codes_scratch;
    codes.clear();
    if state.active_map_source == crate::state::ActiveMapSource::Campaign {
        if let Some(area) = state.outdoor_tile_pool.active_area() {
            let prefix = area.prefix();
            for block_no in state.outdoor_tile_pool.resident_block_nos() {
                if codes.len() >= MAX_BG_KG2_MAPS {
                    break;
                }
                codes.push(StackRoomCode::from_outdoor_block(prefix, block_no));
            }
        }
    }
    if codes.is_empty() && !effective_room_code.is_empty() {
        codes.push(StackRoomCode::from_str_ascii_lowercase(effective_room_code));
    }
}

/// Evaluates the PS2 `sh2shd` shadow environment & suppression rules for the current frame and
/// uploads active `.kg1` (player + enemies + NPCs) & `.kg2` (static room/outdoor) stencil and
/// drop shadow vertices into `RenderContext` (`SH2-268`, `SH2-397`).
pub(super) fn sync_runtime_shadow_volumes(state: &mut AppState, ctx: ShadowPassContext<'_>) {
    let packed = ctx
        .packed_map_id
        .or_else(|| sh2_core::fog::packed_map_id_from_stage_code(ctx.effective_room_code))
        .unwrap_or(0);
    let stage_id = ((packed >> 16) & 0xFFFF) as i16;
    let room_id = (packed & 0xFFFF) as i16;
    let player_pos = state.sim_core.scenario.player_position;
    let event_progress =
        resolve_live_event_progress(state, ctx.effective_room_code, room_id, player_pos);
    // Event Flag `710` (`DAT_01f7aa38 & 0x40`, `sh2pc.exe` `FUN_005abed0:5501-5504`):
    // Born From a Wish Baldwin Mansion attic (`stage 0x10, room 0x45`) candlestick lit.
    let bfw_attic_candle_lit = state.sim_core.scenario.flags.get(710);

    if ctx.effective_shadow_mode == ShadowQualityMode::NativePcss {
        // Native PCSS renders directional shadows directly from the spotlight depth map; still
        // keep `shadow_off` & `last_bg_env` current while clearing classic stencil/drop buffers.
        state.shadow_pass.shadow_off.reset();
        if ctx.demo_id > 0 {
            state.shadow_pass.shadow_off.apply_demo_rules(
                ctx.demo_id as i32,
                ctx.demo_frame,
                ctx.angela_z_mm,
            );
        } else {
            state.shadow_pass.shadow_off.apply_gameplay_rules(
                stage_id,
                room_id,
                ctx.cam_eye,
                player_pos.z,
            );
        }
        state.shadow_pass.last_bg_env = sh2shd_get_shadow_env_bg_with_flags(
            stage_id,
            room_id,
            event_progress,
            ctx.jms_spot_on,
            player_pos.z,
            ctx.cam_eye.y,
            bfw_attic_candle_lit,
        );
        state.shadow_pass.last_bg_result = None;
        state.shadow_pass.last_character_result = None;
        state.shadow_pass.last_char_caster_count = 0;
        state
            .render_ctx
            .update_shadow_volumes(&[], &[], ctx.opacity);
        return;
    }

    let player_yaw = state.sim_core.scenario.player_yaw;
    // Retail PC `Check_DrawOrder` (`FUN_004764c0`): 4 gameplay maps + 5 frame-gated cutscenes.
    state
        .render_ctx
        .set_shadow_draw_order(check_draw_order_at_frame(
            packed,
            ctx.demo_id,
            ctx.demo_frame,
            room_id as u32,
        ));
    let (ground_y_mm, ground_normal) = state
        .sim_core
        .collision
        .sample_floor_surface(player_pos.x, player_pos.z, player_pos.y, 300.0, 2000.0)
        .map_or((player_pos.y, Vec3::NEG_Y), |s| (s.height_y, s.normal));

    // During cutscenes (`demo_id > 0`), drama actors (including cutscene James) are extruded by
    // `append_secondary_character_shadows`. In modern First-Person `HideHeadOnly` mode (never
    // active in Classic PS2 / `Ps2Authentic` rail cameras), exclude James's `.kg1` caster so no
    // disembodied human after-image floats under the FPS eye (`SH2-406`, `ps193`).
    let (kg_opt, has_pose) = if ctx.demo_id > 0 || ctx.is_fps_hide_head {
        state.shadow_pass.bone_matrices_scratch.clear();
        (None, false)
    } else {
        let active_char = if state.active_maria {
            state.maria.as_ref().or(state.character.as_ref())
        } else {
            state.character.as_ref().or(state.maria.as_ref())
        };
        match active_char {
            Some(c) if c.kg1.is_some() && !c.pose_scratch.is_empty() => {
                build_world_bone_matrices_col_major(
                    player_pos,
                    player_yaw,
                    &c.pose_scratch,
                    &mut state.shadow_pass.bone_matrices_scratch,
                );
                (c.kg1.as_ref(), true)
            }
            _ => {
                state.shadow_pass.bone_matrices_scratch.clear();
                (None, false)
            }
        }
    };

    let chara_id: u16 = if state.active_maria {
        0x105
    } else if ctx.demo_id > 0 {
        0x103
    } else {
        0x100
    };
    let light_pos_mm = Vec3::new(
        ctx.spot_uniforms.position[0],
        ctx.spot_uniforms.position[1],
        ctx.spot_uniforms.position[2],
    );
    // `SLUS_202.28` `sh2shd_renew_drop_shadow_man` (`0x001a4eb0` lines 1508–1535):
    // drop shadows always project from constant `_1871` (`0x002b96c0` = `(1000, -10000, 1000)`,
    // or `(2000, -10000, 2000)` in `demo_id == 3 | 4`), never `spot_uniforms.direction_inner`.
    let drop_light_dir = sh2shd_drop_shadow_light_dir(ctx.demo_id);
    let bg_light_dir = Vec3::new(
        ctx.spot_uniforms.direction_inner[0],
        ctx.spot_uniforms.direction_inner[1],
        ctx.spot_uniforms.direction_inner[2],
    )
    .normalize_or(Vec3::Y);

    // `SLUS_202.28` `sh2gfw_ShadowControl_Main` (`0x00176ac0`) + `Get_NowRoomShadowDense`
    // (`0x00250ec0`, `DrawEnvData +0x0E`):
    // - Daytime / lit rooms (`!is_dark_room`) or `shadow_dense == 0` (`ps189`/`ps193`) ->
    //   `drop_shadow_main` ONLY (never stencil volumes / `.kg2`).
    // - Dark rooms with `shadow_dense != 0` -> `shadow_main` (stencil shadow volumes) ONLY.
    let use_stencil_shadow = sh2gfw_use_stencil_shadow(ctx.is_dark_room, ctx.shadow_dense);

    let drop_env = if ctx.demo_id > 0 {
        sh2shd_get_demo_drop_shadow_env_at_frame(ctx.demo_id as i32, ctx.demo_frame)
    } else {
        sh2shd_get_drop_shadow_env(stage_id, room_id, player_pos.x, player_pos.z)
    };
    state
        .render_ctx
        .set_drop_shadow_blur_enabled(drop_env.blur_or_mode != 0);

    let caster_params = CasterFrameParams {
        stage_id,
        room_id,
        demo_id: ctx.demo_id,
        demo_frame: ctx.demo_frame,
        angela_z_mm: ctx.angela_z_mm,
        event_progress,
        is_dark_room: ctx.is_dark_room,
        use_stencil_shadow,
        draw_env: ctx.draw_env,
        jms_spot_on: ctx.jms_spot_on,
        has_active_spotlight_cone: ctx.has_active_spotlight_cone,
        bg_spot_active: ctx.bg_spot_active,
        view_pos_mm: ctx.cam_eye,
        light_pos_mm,
        spot_light_dir: bg_light_dir,
        spot_outer_cos: ctx.spot_uniforms.color_outer[3],
        use_pc_drop_bias: ctx.use_pc_drop_bias,
        cull_behind_hemisphere_force_draw: ctx.cull_behind_hemisphere_force_draw,
        drop_light_dir,
        drop_env,
    };

    let (drop_enabled, _bg_env, parent_jms) = evaluate_runtime_shadow_pass(
        &mut state.shadow_pass,
        if has_pose { kg_opt } else { None },
        chara_id,
        player_pos,
        player_yaw,
        ground_y_mm,
        ground_normal,
        bfw_attic_candle_lit,
        &caster_params,
    );

    // Extrude secondary `.kg1` casters (held weapon `0x800..=0x80a`, companion Maria, active
    // enemies, campaign NPCs, or drama cutscene cast; `sh2shd_add_char` `0x001a20b0`, `SH2-397`, `SH2-444`).
    let total_casters = append_secondary_character_shadows(
        state,
        &caster_params,
        state.shadow_pass.last_char_caster_count,
        parent_jms,
    );
    state.shadow_pass.last_char_caster_count = total_casters;

    // `sh2gfw_ShadowControl_Main` (`0x00176ac0:29-39`) / `FUN_005a81a0:2704`: in dark rooms
    // without a BG light, suppress `.kg2` BG stencil shadows when flashlight is off,
    // `LightSpotOnOffCheck()` (`has_active_spotlight_cone`) is false, or `shadow_dense == 2`.
    if use_stencil_shadow
        && (!ctx.jms_spot_on || !ctx.has_active_spotlight_cone || ctx.shadow_dense == 2)
        && check_bg_light_exist(stage_id, room_id) == 9
    {
        state.shadow_pass.shadow_off.bg_shadow_off();
    }

    // Extrude static room & outdoor `.kg2` stencil shadow volumes (`sh2shd_add_map` `0x001a2990`,
    // `make_bg_reftag_pool_and_kick_packet_for_{spot,parallel}` `0x001a4270`/`0x001a4670`, `SH2-397`).
    if use_stencil_shadow {
        collect_active_kg2_codes(state, ctx.effective_room_code);
        let sp = &mut state.shadow_pass;
        sp.kg2_cache.ensure_loaded(&sp.active_kg2_codes_scratch);
        let mut kg2_refs: SmallVec<[&KgFile; MAX_BG_KG2_MAPS]> = SmallVec::new();
        for code in &sp.active_kg2_codes_scratch {
            if kg2_refs.len() >= MAX_BG_KG2_MAPS {
                break;
            }
            if let Some(kg2) = sp.kg2_cache.get(code) {
                kg2_refs.push(kg2);
            }
        }
        if !kg2_refs.is_empty() {
            let bg_res = build_bg_kg2_shadow_volumes_with_flags(
                &BgShadowBuildInput {
                    kg2_maps: &kg2_refs,
                    stage_id,
                    room_id,
                    drama_demo_number: ctx.demo_id,
                    demo_frame: ctx.demo_frame,
                    event_progress,
                    jms_spot_on: ctx.jms_spot_on,
                    is_spotlight: ctx.has_active_spotlight_cone,
                    jms_x_mm: player_pos.x,
                    jms_z_mm: player_pos.z,
                    jms_yaw: player_yaw,
                    view_pos_mm: ctx.cam_eye,
                    light_pos_mm,
                    light_dir: bg_light_dir,
                    spot_outer_cos: ctx.spot_uniforms.color_outer[3],
                },
                bfw_attic_candle_lit,
                &sp.shadow_off,
                &mut sp.scratch,
                &mut sp.stencil_verts_scratch,
            );
            sp.last_bg_env = bg_res.bg_env;
            sp.last_bg_result = Some(bg_res);
        }
    }

    // Retail PC `DAT_01dbbda2` dynamic shadow filter override (`sh2pc.exe` `FUN_005a69f0:2124-2130`
    // -> `FUN_00445630(0, 0)` / `FUN_00445630(1, 0)`): overrides `ShadowCompositeMode` in `ps21`,
    // `demo 0x54` (`frame >= 1670.0`), and FL-OFF `rr25`/`rr71`/`ru53` (`SH2-444`).
    if let Some(filter_override) = resolve_shadow_filter_override(
        stage_id,
        room_id,
        ctx.demo_id,
        ctx.demo_frame,
        ctx.jms_spot_on,
    ) {
        state.render_ctx.set_shadow_composite_mode(filter_override);
    }

    let suppress_sh2ee = should_suppress_sh2ee_room_shadow(
        ctx.effective_room_code,
        ctx.sh2ee_room_id,
        ctx.demo_id,
        ctx.cam_eye.x,
        ctx.cam_eye.y,
        ctx.sh2ee_shadow_fixes_enabled,
    );
    let stencil_slice: &[ShadowVolumeVertex] = if use_stencil_shadow && !suppress_sh2ee {
        &state.shadow_pass.stencil_verts_scratch
    } else {
        &[]
    };
    let drop_slice: &[ShadowVolumeVertex] =
        if !use_stencil_shadow && drop_enabled && !suppress_sh2ee {
            &state.shadow_pass.drop_verts_scratch
        } else {
            &[]
        };
    // When using drop shadows (`!use_stencil_shadow`), `DropShadowEnv` per-vertex alpha
    // (`FUN_004445c0` `0x004445c0`) is already baked into `ShadowVolumeVertex::alpha`, so
    // `drop_composite.wgsl` multiplies by `1.0` rather than room stencil opacity (`SH2-440`).
    let upload_opacity = if use_stencil_shadow { ctx.opacity } else { 1.0 };
    state
        .render_ctx
        .update_shadow_volumes(stencil_slice, drop_slice, upload_opacity);
}
