//! Headless `wgpu` 6-frame enemy motion-strip renderer for `--enemy-sweep` (`SH2-382`).

use std::sync::Arc;

use sh2_assets::formats::anm::{compute_skin_matrices_with_inv, evaluate_pose, AnimationFile};
use sh2_assets::formats::enemy_rig::EnemyModelKey;
use sh2_assets::formats::mdls::ModelFile;
use sh2_core::ai::creatures::anim::{
    AbstractDaddyAnimClips, CreeperAnimClips, FleshLipsAnimClips, LyingFigureAnimClips,
    MandarinAnimClips, MannequinAnimClips, MaryBossAnimClips, NurseAnimClips, PyramidHeadAnimClips,
};
use sh2_core::ai::npcs::EddieBossAnimClips;
use sh2_core::animation::AnimationClip;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::skeletal::{dilate_transparent_border_rgb, GpuSkeletalMesh};
use sh2_renderer::RenderContext;

/// Specification for one enemy animation clip to render and audit.
#[derive(Debug, Clone, Copy)]
pub struct EnemyClipSpec {
    /// Short filename-safe label (`"walk"`, `"acid_spray"`, `"recovery"`, etc.).
    pub label: &'static str,
    /// Verified `.anm` frame range and playback cadence.
    pub clip: AnimationClip,
    /// Whether this clip is a locomotion clip subject to gliding detection.
    pub is_locomotion: bool,
    /// Expected root displacement per frame in PS2 world mm (`0.0` for non-locomotion clips).
    pub root_motion_mm_per_frame: f32,
}

/// Human-readable display name for each canonical `Enemy_List` species (`0x200..=0x20b`).
#[must_use]
pub const fn enemy_display_name(key: EnemyModelKey) -> &'static str {
    match key {
        EnemyModelKey::Scu => "Lying Figure",
        EnemyModelKey::Mkn => "Mannequin",
        EnemyModelKey::Tyu => "Creeper",
        EnemyModelKey::Ike => "Flesh Lips",
        EnemyModelKey::Pap => "Abstract Daddy",
        EnemyModelKey::Edi => "Eddie Boss",
        EnemyModelKey::Bos => "Mary Final Boss",
        EnemyModelKey::Nse => "Bubble Head Nurse",
        EnemyModelKey::Red => "Pyramid Head (Great Knife)",
        EnemyModelKey::Oni => "Pyramid Head (Great Spear)",
        EnemyModelKey::Arm => "Mandarin",
        EnemyModelKey::Xoo => "Bubble Head Nurse (Variant)",
    }
}

/// Returns the curated primary locomotion, attack, and get-up clips for `key`, clamped to
/// `anm_frame_count` so every frame index is guaranteed valid for the loaded `.anm`.
#[must_use]
pub fn enemy_clip_catalog(key: EnemyModelKey, anm_frame_count: usize) -> Vec<EnemyClipSpec> {
    let max_f = anm_frame_count.saturating_sub(1) as u32;
    let clamp = |c: AnimationClip| -> AnimationClip {
        let s = c.start_frame.min(max_f);
        let e = c.end_frame.min(max_f).max(s);
        AnimationClip::new(s, e, c.fps, c.looping)
    };

    match key {
        EnemyModelKey::Scu => vec![
            EnemyClipSpec {
                label: "walk",
                clip: clamp(LyingFigureAnimClips::WALK),
                is_locomotion: true,
                root_motion_mm_per_frame: LyingFigureAnimClips::WALK_ROOT_MOTION_PER_FRAME,
            },
            EnemyClipSpec {
                label: "prone_crawl",
                clip: clamp(LyingFigureAnimClips::PRONE_CRAWL),
                is_locomotion: true,
                root_motion_mm_per_frame: LyingFigureAnimClips::CRAWL_ROOT_MOTION_PER_FRAME,
            },
            EnemyClipSpec {
                label: "acid_spray",
                clip: clamp(LyingFigureAnimClips::ACID_SPRAY),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
            EnemyClipSpec {
                label: "recovery_getup",
                clip: clamp(LyingFigureAnimClips::RECOVERY),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
        ],
        EnemyModelKey::Mkn => vec![
            EnemyClipSpec {
                label: "walk",
                clip: clamp(MannequinAnimClips::WALK),
                is_locomotion: true,
                root_motion_mm_per_frame: MannequinAnimClips::WALK_ROOT_MOTION_PER_FRAME,
            },
            EnemyClipSpec {
                label: "arm_swing",
                clip: clamp(MannequinAnimClips::ARM_SWING),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
            EnemyClipSpec {
                label: "recovery_getup",
                clip: clamp(MannequinAnimClips::RECOVERY),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
        ],
        EnemyModelKey::Nse | EnemyModelKey::Xoo => vec![
            EnemyClipSpec {
                label: "twitch_walk",
                clip: clamp(NurseAnimClips::TWITCH_WALK),
                is_locomotion: true,
                root_motion_mm_per_frame: NurseAnimClips::WALK_ROOT_MOTION_PER_FRAME,
            },
            EnemyClipSpec {
                label: "pipe_swing",
                clip: clamp(NurseAnimClips::PIPE_SWING),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
            EnemyClipSpec {
                label: "recovery_getup",
                clip: clamp(NurseAnimClips::RECOVERY),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
        ],
        EnemyModelKey::Red => vec![
            EnemyClipSpec {
                label: "walk",
                clip: clamp(PyramidHeadAnimClips::WALK),
                is_locomotion: true,
                root_motion_mm_per_frame: PyramidHeadAnimClips::WALK_ROOT_MOTION_PER_FRAME,
            },
            EnemyClipSpec {
                label: "knife_swing",
                clip: clamp(PyramidHeadAnimClips::KNIFE_SWING),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
        ],
        EnemyModelKey::Oni => {
            // Verified 1:1 from `SLUS_202.28` `oni_anim` (`0x00396ea0`):
            // - `[1]` (`aid 5401`, 18 frames, speed `2048` = 30 fps): Idle `0..=17`
            // - `[2]` (`aid 5402`, 46 frames, speed `2048` = 30 fps): Walk `18..=63`
            // - `[3]` (`aid 5403`, 39 frames, speed `2048` = 30 fps): Spear Attack `64..=102`
            // Foot-planted stride uses `enONIGetWalkSpeed` (`0x0022bcd0`, Normal `0x0034c868 = 1.0`)
            // and `CreatureAnimationController::sync_twin_pyramid_head` (`boss_anim_sync.rs:319`).
            const ONI_IDLE: AnimationClip = AnimationClip::from_ps2_speed(0, 17, 2048, true);
            const ONI_WALK: AnimationClip = AnimationClip::from_ps2_speed(18, 63, 2048, true);
            const ONI_SPEAR_ATTACK: AnimationClip =
                AnimationClip::from_ps2_speed(64, 102, 2048, false);
            vec![
                EnemyClipSpec {
                    label: "idle",
                    clip: clamp(ONI_IDLE),
                    is_locomotion: false,
                    root_motion_mm_per_frame: 0.0,
                },
                EnemyClipSpec {
                    label: "walk",
                    clip: clamp(ONI_WALK),
                    is_locomotion: true,
                    root_motion_mm_per_frame: PyramidHeadAnimClips::WALK_ROOT_MOTION_PER_FRAME,
                },
                EnemyClipSpec {
                    label: "spear_attack",
                    clip: clamp(ONI_SPEAR_ATTACK),
                    is_locomotion: false,
                    root_motion_mm_per_frame: 0.0,
                },
            ]
        }
        EnemyModelKey::Pap => vec![
            EnemyClipSpec {
                label: "walk",
                clip: clamp(AbstractDaddyAnimClips::WALK),
                is_locomotion: true,
                root_motion_mm_per_frame: AbstractDaddyAnimClips::WALK_ROOT_MOTION_PER_FRAME,
            },
            EnemyClipSpec {
                label: "lunge_grab",
                clip: clamp(AbstractDaddyAnimClips::LUNGE_GRAB),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
        ],
        EnemyModelKey::Ike => vec![
            EnemyClipSpec {
                label: "glide_advance",
                clip: clamp(FleshLipsAnimClips::GLIDE_ADVANCE),
                is_locomotion: true,
                root_motion_mm_per_frame: FleshLipsAnimClips::SWING_ROOT_MOTION_PER_FRAME,
            },
            EnemyClipSpec {
                label: "grab_descend",
                clip: clamp(FleshLipsAnimClips::GRAB_DESCEND),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
        ],
        EnemyModelKey::Arm => vec![
            EnemyClipSpec {
                label: "crawl",
                clip: clamp(MandarinAnimClips::CRAWL),
                is_locomotion: true,
                root_motion_mm_per_frame: MandarinAnimClips::CRAWL_ROOT_MOTION_PER_FRAME,
            },
            EnemyClipSpec {
                label: "tentacle_strike",
                clip: clamp(MandarinAnimClips::TENTACLE_STRIKE),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
        ],
        EnemyModelKey::Tyu => vec![
            EnemyClipSpec {
                label: "scuttle",
                clip: clamp(CreeperAnimClips::SCUTTLE),
                is_locomotion: true,
                root_motion_mm_per_frame: CreeperAnimClips::SCUTTLE_ROOT_MOTION_PER_FRAME,
            },
            EnemyClipSpec {
                label: "bite",
                clip: clamp(CreeperAnimClips::BITE),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
        ],
        EnemyModelKey::Bos => vec![
            EnemyClipSpec {
                label: "hover_idle",
                clip: clamp(MaryBossAnimClips::HOVER_IDLE),
                is_locomotion: true,
                root_motion_mm_per_frame: MaryBossAnimClips::HOVER_ROOT_MOTION_PER_FRAME,
            },
            EnemyClipSpec {
                label: "lunge_catch",
                clip: clamp(MaryBossAnimClips::LUNGE_CATCH),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
        ],
        EnemyModelKey::Edi => vec![
            EnemyClipSpec {
                label: "walk",
                clip: clamp(EddieBossAnimClips::WALK),
                is_locomotion: true,
                root_motion_mm_per_frame: EddieBossAnimClips::WALK_ROOT_MOTION_PER_FRAME,
            },
            EnemyClipSpec {
                label: "shoot_revolver",
                clip: clamp(EddieBossAnimClips::SHOOT_REVOLVER),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
            EnemyClipSpec {
                label: "melee_punch",
                clip: clamp(EddieBossAnimClips::MELEE_PUNCH),
                is_locomotion: false,
                root_motion_mm_per_frame: 0.0,
            },
        ],
    }
}

/// Uploads embedded retail `.mdl` textures and remaps `gpu_mesh.primitives[*].texture_index`.
pub(crate) fn compile_enemy_gpu_mesh(
    ctx: &RenderContext,
    model: &ModelFile,
) -> (GpuSkeletalMesh, Vec<Arc<wgpu::BindGroup>>) {
    let mut gpu_mesh = ctx.compile_skeletal_mesh(model);
    let mut unique_tex_ids: Vec<u16> = model.primitives.iter().map(|pr| pr.texture_index).collect();
    unique_tex_ids.sort_unstable();
    unique_tex_ids.dedup();

    let mut tex_bgs = Vec::with_capacity(unique_tex_ids.len());
    for &raw_tid in &unique_tex_ids {
        let tidx = raw_tid as u32;
        if let Some(tex) = model.textures.get(&tidx) {
            if let Ok(mut rgba) = tex.to_rgba() {
                dilate_transparent_border_rgb(tex.width as u32, tex.height as u32, &mut rgba, 2);
                tex_bgs.push(ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    None,
                ));
                continue;
            }
        }
        tex_bgs.push(Arc::clone(&ctx.default_texture_bind_group));
    }

    for prim in &mut gpu_mesh.primitives {
        if let Ok(slot) = unique_tex_ids.binary_search(&prim.texture_index) {
            prim.texture_index = slot as u16;
        }
    }
    (gpu_mesh, tex_bgs)
}

/// Configures a consistent studio camera, fog, spotlight, and deterministic zero-grain post pass
/// framing `model` in the headless `RenderContext`.
pub(super) fn configure_enemy_studio_camera(ctx: &RenderContext, model: &ModelFile) {
    let (min_y, max_y) = model
        .vertices
        .positions
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[1]), hi.max(p[1]))
        });
    let center_y = if min_y.is_finite() && max_y.is_finite() {
        0.5 * (min_y + max_y)
    } else {
        -800.0
    };
    let span_y = if min_y.is_finite() && max_y.is_finite() {
        (max_y - min_y).max(400.0)
    } else {
        1600.0
    };
    let dist = span_y * 1.55;
    let eye = glam::Vec3::new(dist * 0.42, center_y - span_y * 0.12, dist);
    let target = glam::Vec3::new(0.0, center_y, 0.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::new(0.0, -1.0, 0.0));
    let aspect = (ctx.config.width as f32) / (ctx.config.height.max(1) as f32);
    let proj =
        sh2_renderer::perspective_rh_reverse_z(42.0_f32.to_radians(), aspect, 10.0, 50_000.0);

    ctx.update_fog(&FogUniforms {
        fog_color: [0.10, 0.11, 0.13, 1.0],
        ..Default::default()
    });
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        motion_blur_strength: 0.0,
        time: 0.0,
        frame_count: 0,
        flags: 0,
        ..Default::default()
    });
    ctx.update_camera_with_mode(proj * view, proj.inverse(), eye, 3.0);
    let dir = (target - eye).normalize_or_zero();
    ctx.update_spotlight(&SpotlightUniforms {
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [dir.x, dir.y, dir.z, 0.85],
        color_outer: [1.65, 1.60, 1.55, 0.65],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        ..Default::default()
    });
}

/// Renders `strip_frames` (default 6) evenly-spaced poses across `clip` and stitches them into
/// a horizontal RGBA8 motion strip `(width * strip_frames, height)`.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_enemy_motion_strip(
    ctx: &RenderContext,
    staging: &wgpu::Buffer,
    model: &ModelFile,
    bind_locals: &[[[f32; 4]; 4]],
    anm: &AnimationFile,
    gpu_mesh: &GpuSkeletalMesh,
    tex_bgs: &[Arc<wgpu::BindGroup>],
    clip: AnimationClip,
    strip_frames: usize,
) -> Result<(u32, u32, Vec<u8>, usize), String> {
    if anm.frames.is_empty() {
        return Err("Animation file contains 0 frames".to_string());
    }
    let w = ctx.config.width;
    let h = ctx.config.height;
    let count = strip_frames.max(1);
    let strip_w = w * (count as u32);
    let mut strip_rgba = vec![0u8; (strip_w * h * 4) as usize];
    let row_bytes = (w * 4) as usize;
    let strip_row_bytes = (strip_w * 4) as usize;
    let last_valid = anm.frames.len() - 1;
    let start = (clip.start_frame as usize).min(last_valid);
    let end = (clip.end_frame as usize).min(last_valid).max(start);

    let mut max_silhouette_px = 0usize;

    for slot in 0..count {
        let t = if count <= 1 {
            0.0
        } else {
            (slot as f32) / ((count - 1) as f32)
        };
        let fi = (start + ((t * (end - start) as f32).round() as usize)).min(last_valid);
        let frame_data = anm
            .frames
            .get(fi)
            .ok_or_else(|| format!("Animation frame index {fi} out of bounds"))?;
        let pose = evaluate_pose(&model.parents, bind_locals, frame_data);
        let skin = compute_skin_matrices_with_inv(&pose, &model.inv_initial_matrices);
        let draws = [(gpu_mesh, skin.as_slice(), Some(tex_bgs))];
        ctx.render_scene(None, None, &draws);

        let frame = readback_ldr_rgba(ctx, staging)?;
        let bg = [frame[0], frame[1], frame[2]];
        let lit = frame
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| {
                px[0].abs_diff(bg[0]) > 8 || px[1].abs_diff(bg[1]) > 8 || px[2].abs_diff(bg[2]) > 8
            })
            .count();
        max_silhouette_px = max_silhouette_px.max(lit);

        let x_off = slot * row_bytes;
        for y in 0..h as usize {
            let src = y * row_bytes;
            let dst = y * strip_row_bytes + x_off;
            strip_rgba[dst..dst + row_bytes].copy_from_slice(&frame[src..src + row_bytes]);
            // Subtle 1px dark divider along the left edge of cells 1..count.
            if slot > 0 {
                strip_rgba[dst] = 48;
                strip_rgba[dst + 1] = 54;
                strip_rgba[dst + 2] = 61;
                strip_rgba[dst + 3] = 255;
            }
        }
    }

    Ok((strip_w, h, strip_rgba, max_silhouette_px))
}

/// Allocates a reusable GPU->CPU readback staging buffer for `ctx.ldr_output_texture`.
pub(crate) fn create_readback_staging(ctx: &RenderContext) -> wgpu::Buffer {
    let padded_bpr = (ctx.config.width * 4).div_ceil(256) * 256;
    ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("EnemySweep Readback Staging"),
        size: u64::from(padded_bpr * ctx.config.height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    })
}

pub(crate) fn readback_ldr_rgba(
    ctx: &RenderContext,
    staging: &wgpu::Buffer,
) -> Result<Vec<u8>, String> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded_bpr = w * 4;
    let padded_bpr = unpadded_bpr.div_ceil(256) * 256;

    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("EnemySweep Readback Encoder"),
        });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    ctx.queue.submit(Some(enc.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    ctx.device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| format!("GPU poll failed during enemy sweep readback: {e}"))?;
    rx.recv()
        .map_err(|e| format!("GPU readback channel closed before map_async completed: {e}"))?
        .map_err(|e| format!("GPU staging buffer map_async failed: {e:?}"))?;

    let mapped = slice.get_mapped_range().map_err(|e| {
        staging.unmap();
        format!("GPU staging buffer get_mapped_range failed: {e}")
    })?;
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h as usize {
        let start = row * (padded_bpr as usize);
        out.extend_from_slice(&mapped[start..start + (unpadded_bpr as usize)]);
    }
    drop(mapped);
    staging.unmap();
    Ok(out)
}
