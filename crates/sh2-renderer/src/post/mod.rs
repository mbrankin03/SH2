//! Post-processing compute passes: optional ACES tonemapping (`native-upgrade`), authentic PS2
//! 8-level brightness LUT (`0x001757b0`), 128×128 LCG 4×4 tiled noise (`0x00177c50`/`0x00177f30`),
//! `Swap_GlowSoft` bloom (`0x00178d60`), `Swap_Soft` N×N DoF (`0x001785e0`), `Filter_Retain`
//! feedback/pause freeze (`0x00179b10`), and Black/White/Red screen fades (`0x00179d60`/`0x0017a2e0`).

pub mod clear_color;
pub mod f16;
pub mod gtao;
pub mod hdr;
pub mod hdr_wizard_scenes;
pub mod ps2_filters;
pub mod smaa;

pub use gtao::{
    ContactGtaoPipeline, ContactGtaoUniforms, DEFAULT_GTAO_FADE_END_MM, DEFAULT_GTAO_FADE_START_MM,
    DEFAULT_GTAO_NORMAL_BIAS, DEFAULT_GTAO_POWER, DEFAULT_GTAO_RADIUS_MM, DEFAULT_GTAO_STRENGTH,
};

pub use clear_color::{
    pack_gs_clearcolor_rgbaq, ps2_clear_rgba_to_wgpu, resolve_ps2_room_clear_rgba,
    PS2_DEFAULT_DAY_CLEAR_RGBA, PS2_DEFAULT_NIGHT_CLEAR_RGBA,
};

pub use f16::{f16_bits_to_f32, f32_to_f16_bits};
pub use hdr::{
    evaluate_hdr_scrgb_luminance, nits_to_scrgb, scrgb_to_nits, HdrBindGroupInputs,
    HdrOutputPipeline, HdrOutputResources, HdrOutputTargetInputs, HdrOutputUniforms,
    HDR_FLAG_PREV_FRAME_VALID, SCRGB_REFERENCE_WHITE_NITS,
};
pub use hdr_wizard_scenes::{
    render_hdr_wizard_scenes, RenderedWizardScenes, WIZARD_SCENE_H, WIZARD_SCENE_W,
};
pub use ps2_filters::{
    compute_swap_soft_9pass_kernel_7x7, compute_swap_tap_offsets_12_4,
    decode_ps2_noise_clut_128x128, ps2_brightness_byte, ps2_brightness_scale,
    ps2_filter_blur_alpha_for_dt, sample_ps2_noise_tiled_4x4, FilterDarkBlurParams,
    FilterRetainState, Ps2FadeKind, Ps2NoiseGenerator, SwapGlowSoftParams, SwapSoftParams,
    SwapSoftTestMode, GS_FILTER_RETAIN_ALPHA_1, PS2_BRIGHTNESS_LUT_U8, PS2_BRIGHTNESS_NEUTRAL_U8,
    PS2_FILTER_BLUR_EN_ALPHA_U8, PS2_FILTER_CMD_PAUSE_RETAIN, PS2_NOISE_BLEND_FIX,
    PS2_NOISE_CLUT_RGB, PS2_NOISE_LCG_INC, PS2_NOISE_LCG_MUL, PS2_NOISE_TEX_SIZE,
    PS2_NOISE_TILE_GRID, PS2_NOISE_VERTEX_RGB, RR91_GLOW_SOFT_PARAMS,
};
pub use smaa::{compute_smaa_trapezoid_area, SmaaPipeline, SmaaQuality, SmaaUniforms};

/// Bitflag in [`PostUniforms::flags`]: enables modern ACES filmic tonemapping (`native-upgrade`).
/// When cleared (strict 1:1 Vanilla PS2 mode), ACES is bypassed and HDR values clamp directly
/// after PS2 brightness LUT scaling (`sh2gfw_Set_Brightness` `0x001757b0`).
pub const POST_FLAG_ACES_TONEMAP: u32 = 1 << 0;

/// Bitflag in [`PostUniforms::flags`]: uses the 128×128 LCG 4×4 tiled PS2 noise pattern
/// (`sh2gfw_test_MakeNoise` `0x00177c50`, `sh2gfw_SendDraw_Noise` `0x00177f30`).
pub const POST_FLAG_PS2_LCG_NOISE: u32 = 1 << 1;

/// Bitflag in [`PostUniforms::flags`]: enables `sh2pc.exe` (`0x00477d30` / `0x0047c680` /
/// `0x00478070`) + SH2:EE `PS2NoiseFilter.cpp` (`BrightnessControl = 7.4`, `FilterByteEDX = 0x1d7`)
/// finer `128px`-tiled noise filter instead of strict `SLUS_202.28` `448p` `3.5`-tile GS grain.
pub const POST_FLAG_SH2EE_NOISE: u32 = 1 << 3;

/// Bitflag in [`PostUniforms::flags`]: activates PS2 `sh2gfw_Filter_Retain` (`0x00179b10`,
/// `sh2gfw_Set_PauseRetain` `0x0017ae90`, `ALPHA_1 = 0x8000000062`) previous-frame freeze.
pub const POST_FLAG_FILTER_RETAIN: u32 = 1 << 4;

/// Bitflag in [`PostUniforms::flags`]: when combined with [`POST_FLAG_SH2EE_NOISE`], samples the
/// SH2:EE warm `0xde99` film grain (`1/7.4` attenuation) in resolution-independent virtual PS2
/// `448p` texel coordinates with a soft 5-tap bilinear kernel (`native-upgrade`, `SH2-86`).
pub const POST_FLAG_VIRTUAL_PS2_GRAIN: u32 = 1 << 5;

/// Bitflag in [`PostUniforms::flags`]: gates temporal motion blur (`motion_blur_strength`) by
/// PS2 `sh2gfw_Filter_Dark_Blur` (`SLUS_202.28` `0x00177680`, `TEST_1 = (aref << 4) | 0x38007`,
/// `ATST = 3 LEQUAL`) using `photo_params[1]` as the normalized darkness threshold (`aref / 255.0`).
pub const POST_FLAG_DARK_BLUR: u32 = 1 << 6;

/// Uniform buffer payload passed to the post-processing compute shader (`SH2-105`, `SH2-136`, `SH2-89`).
///
/// Layout is 96 bytes (`6 * vec4<f32>`, 16-byte aligned for WGSL uniform buffers).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PostUniforms {
    /// Advancing simulation / frame time in seconds (used as noise seed).
    pub time: f32,
    /// Film grain noise intensity in percentage `[0.0, 1.0]` (derived from options `grain_intensity`).
    pub grain_intensity: f32,
    /// Scene exposure / PS2 brightness LUT multiplier (`ps2_brightness_scale(level)`).
    pub exposure: f32,
    /// Frame counter to guarantee animated pseudo-randomness across frames.
    pub frame_count: u32,
    /// PS2 `Kari_hisyakai` / `Swap_Soft` screen-space DoF tap offset in pixels `(dx, dy)`.
    pub dof_tap_offset_px: [f32; 2],
    /// Normalized PS2 DoF / `Swap_Soft` blend weight `[0.0, 1.0]`.
    pub dof_strength: f32,
    /// Normalized PS2 `enSetBlur` motion blur strength `[0.0, 1.0]`.
    pub motion_blur_strength: f32,
    /// Feature bitflags ([`POST_FLAG_ACES_TONEMAP`], [`POST_FLAG_PS2_LCG_NOISE`]).
    pub flags: u32,
    /// PS2 `Swap_GlowSoft` (`0x00178d60`) normalized luminance threshold (`aref / 255.0`).
    pub glow_threshold: f32,
    /// PS2 `Swap_GlowSoft` (`0x00178d60`) normalized additive bloom strength (`blend_alpha / 128.0`).
    pub glow_strength: f32,
    /// PS2 `Swap_Soft` / `Swap_GlowSoft` kernel tap radius in pixels (`step_param * 0.25`).
    pub glow_step_px: f32,
    /// PS2 Black/White/Red fade overlay (`[r, g, b, alpha]` from [`Ps2FadeKind::evaluate_rgba`]).
    pub fade_rgba: [f32; 4],
    /// Dual-plane DoF (`EffectMode = 8`, `sh2pc.exe` `0x005a1f30` / `SLUS_202.28` `0x001785e0`)
    /// parameters: `[focus_dist_mm, near_strength, far_strength, step_ps2_px]`.
    pub dof_focus_params: [f32; 4],
    /// Photo Mode post-processing parameters (`SH2-89`, `native-upgrade`):
    /// `[vignette_strength (0.0..=1.0), 0.0, 0.0, 0.0]`. All zeroes in Vanilla PS2 mode (exact no-op).
    pub photo_params: [f32; 4],
}

impl Default for PostUniforms {
    fn default() -> Self {
        Self {
            time: 0.0,
            // Strict 1:1 PS2 grain weight (`sh2gfw_SendDraw_Noise` `0x00177f30`,
            // `GFW/sh2gfw_2d_filters.c:658-666`, `ALPHA_1 = (param_2 << 32) | 0x21` with
            // `param_2 = DAT_002adb52 = 0x60` -> `1 - 96/128 = 32/128`): unattenuated `1.0` default.
            grain_intensity: 1.0,
            exposure: 1.0,
            frame_count: 0,
            dof_tap_offset_px: [1.0 / 3.0, 2.0 / 3.0],
            dof_strength: 0.0,
            motion_blur_strength: 0.0,
            flags: POST_FLAG_PS2_LCG_NOISE,
            glow_threshold: 0.0,
            glow_strength: 0.0,
            glow_step_px: 0.0,
            fade_rgba: [0.0, 0.0, 0.0, 0.0],
            dof_focus_params: [0.0, 0.0, 0.0, 0.0],
            photo_params: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

/// GPU-side uniform buffer payload for [`PostProcessPipeline`] (`512` bytes, 16-byte aligned).
///
/// Extends [`PostUniforms`] (`96` bytes) with the precomputed 9-pass `SLUS_202.28`
/// `sh2gfw_Swap_Soft` (`0x001785e0`) `7×7` impulse-response kernels (`49` floats packed into
/// `13 * vec4<f32>` = `208` bytes each for the near and far focus planes). Computing the kernels
/// once per frame on the CPU avoids redundant per-workgroup GPU loops and ensures clean HLSL/FXC
/// compilation on Windows DX12 as well as Vulkan/Android backends (`SH2-193`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct PostUniformsGpu {
    pub base: PostUniforms,
    pub dof_kernel_near: [[f32; 4]; 13],
    pub dof_kernel_far: [[f32; 4]; 13],
}

impl PostUniformsGpu {
    /// Packs a 49-element `7×7` kernel into `13` `vec4<f32>` lanes (3 trailing padding lanes = `0.0`).
    #[inline]
    fn pack_kernel_7x7(k: &[f32; 49]) -> [[f32; 4]; 13] {
        let mut out = [[0.0f32; 4]; 13];
        for (i, &w) in k.iter().enumerate() {
            out[i / 4][i % 4] = w;
        }
        out
    }

    /// Builds the GPU payload from [`PostUniforms`], precomputing the exact 9-pass
    /// `sh2gfw_Swap_Soft` (`0x001785e0`) kernels whenever dual-plane DoF is active.
    #[must_use]
    pub fn from_uniforms(uniforms: &PostUniforms) -> Self {
        let (dof_kernel_near, dof_kernel_far) = if uniforms.dof_focus_params[0] > 0.001 {
            (
                Self::pack_kernel_7x7(&compute_swap_soft_9pass_kernel_7x7(
                    uniforms.dof_focus_params[1],
                )),
                Self::pack_kernel_7x7(&compute_swap_soft_9pass_kernel_7x7(
                    uniforms.dof_focus_params[2],
                )),
            )
        } else {
            ([[0.0; 4]; 13], [[0.0; 4]; 13])
        };
        Self {
            base: *uniforms,
            dof_kernel_near,
            dof_kernel_far,
        }
    }
}

/// Authentic PS2 film-grain refresh cadence in Hz (`draw_main` 30 Hz loop in
/// `SLUS_202.28` `sh2gfw_drawloop_main.c` `0x0019feb0`). Decoupling noise updates to 30 Hz
/// prevents temporal washout and redundant GPU texture uploads at 120/240/unlimited FPS.
pub const PS2_NOISE_CADENCE_HZ: f32 = 30.0;

pub struct PostProcessPipeline {
    pub pipeline: wgpu::ComputePipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    /// `128x128` `R8Unorm` GPU texture holding the bit-exact PS2 LCG noise frame
    /// (`SLUS_202.28` `sh2gfw_test_MakeNoise` `0x00177c50`).
    pub ps2_noise_texture: wgpu::Texture,
    /// Texture view for [`Self::ps2_noise_texture`].
    pub ps2_noise_view: wgpu::TextureView,
    /// Repeat bilinear sampler for screen-space noise tiling
    /// (`SLUS_202.28` `sh2gfw_SendDraw_Noise` `0x00177f30`, `TEX1_1 = 0x60`).
    pub ps2_noise_sampler: wgpu::Sampler,
    /// Stateful CPU LCG generator (`DAT_002adaf0`) and reusable `128x128` upload scratch buffer
    /// stepped on the 30 Hz PS2 cadence without per-frame heap allocations (`SH2-182`).
    ps2_noise_state: std::sync::Mutex<(
        Ps2NoiseGenerator,
        Box<[u8; PS2_NOISE_TEX_SIZE * PS2_NOISE_TEX_SIZE]>,
    )>,
    /// Last 30 Hz tick index (`floor(time * 30.0)`) uploaded to [`Self::ps2_noise_texture`],
    /// or `u64::MAX` before the first timed step.
    ps2_noise_last_tick: std::sync::atomic::AtomicU64,
}

impl PostProcessPipeline {
    /// Post-processing compute shader (`Swap_Soft`, `Swap_GlowSoft`, `Filter_Blur`,
    /// optional ACES tonemapping, PS2 LCG film grain, and `Fade2`/`Fade3`).
    pub const WGSL_SHADER: &'static str = include_str!("shader.wgsl");

    /// Creates the post-processing compute pipeline and uploads the initial `128x128`
    /// `R8Unorm` PS2 LCG noise texture (`sh2gfw_test_MakeNoise` `0x00177c50`).
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Post Process Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_SHADER.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Post Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // Previous-frame LDR feedback texture for `sh2gfw_Filter_Retain` (`0x00179b10`,
                // `ALPHA_1 = 0x8000000062`) and `sh2gfw_Filter_Blur` (`0x00177440`, `ALPHA_1 = 0x44`).
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Post Process Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Post Process Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache,
        });

        let ps2_noise_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("PS2 LCG 128x128 Film Grain Noise Texture (0x00177c50)"),
            size: wgpu::Extent3d {
                width: PS2_NOISE_TEX_SIZE as u32,
                height: PS2_NOISE_TEX_SIZE as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let ps2_noise_view = ps2_noise_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let ps2_noise_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("PS2 LCG Noise 4x4 Repeat Sampler (0x00177f30)"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let mut gen = Ps2NoiseGenerator::new(0);
        let mut scratch = Box::new([0u8; PS2_NOISE_TEX_SIZE * PS2_NOISE_TEX_SIZE]);
        gen.generate_128x128_clut_into(&mut scratch);
        let this = Self {
            pipeline,
            bind_group_layout,
            ps2_noise_texture,
            ps2_noise_view,
            ps2_noise_sampler,
            ps2_noise_state: std::sync::Mutex::new((gen, scratch)),
            ps2_noise_last_tick: std::sync::atomic::AtomicU64::new(u64::MAX),
        };
        if let Ok(guard) = this.ps2_noise_state.lock() {
            this.upload_ps2_noise_bytes(queue, guard.1.as_slice());
        }
        this
    }

    /// Uploads a raw `128x128` (`16,384`-byte) `R8Unorm` noise texture to the GPU
    /// (`sh2gfw_test_MakeNoise` `0x00177c50`). Returns `false` if `bytes.len() != 16_384`.
    pub fn upload_ps2_noise_bytes(&self, queue: &wgpu::Queue, bytes: &[u8]) -> bool {
        if bytes.len() != PS2_NOISE_TEX_SIZE * PS2_NOISE_TEX_SIZE {
            return false;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.ps2_noise_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(PS2_NOISE_TEX_SIZE as u32),
                rows_per_image: Some(PS2_NOISE_TEX_SIZE as u32),
            },
            wgpu::Extent3d {
                width: PS2_NOISE_TEX_SIZE as u32,
                height: PS2_NOISE_TEX_SIZE as u32,
                depth_or_array_layers: 1,
            },
        );
        true
    }

    /// Advances the internal [`Ps2NoiseGenerator`] by one `128x128` frame (`0x00177c50`),
    /// decodes through `noise_clut` (`0x002ab5c0`) into the reusable scratch buffer, uploads it
    /// to [`Self::ps2_noise_texture`], and returns the updated LCG seed.
    pub fn step_ps2_noise(&self, queue: &wgpu::Queue) -> u32 {
        let mut guard = match self.ps2_noise_state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let (ref mut gen, ref mut scratch) = *guard;
        gen.generate_128x128_clut_into(scratch);
        let seed = gen.seed;
        self.upload_ps2_noise_bytes(queue, scratch.as_slice());
        seed
    }

    /// Steps and uploads the PS2 LCG noise texture only when `time_secs` crosses a new
    /// 30 Hz PS2 frame boundary ([`PS2_NOISE_CADENCE_HZ`]), returning `Some(new_seed)` when
    /// stepped or `None` when the current 30 Hz frame is already uploaded.
    ///
    /// Keeps film grain crisp and framerate-independent at 120/240/unlimited Hz.
    pub fn step_ps2_noise_at_time(&self, queue: &wgpu::Queue, time_secs: f32) -> Option<u32> {
        let tick = if time_secs.is_finite() && time_secs > 0.0 {
            (time_secs * PS2_NOISE_CADENCE_HZ).floor() as u64
        } else {
            0
        };
        let prev = self
            .ps2_noise_last_tick
            .swap(tick, std::sync::atomic::Ordering::Relaxed);
        if prev == tick {
            return None;
        }
        Some(self.step_ps2_noise(queue))
    }
}

/// `native-upgrade` (`math-derived`) Khronos PBR Neutral linear-light highlight shoulder knee
/// (`startCompression = 0.8 - 0.04 = 0.76`, Khronos Group 2024 glTF 2.0 specification; `~0.886`
/// display sRGB = `226/255`; disabled in strict Vanilla PS2 mode).
///
/// Below this knee, [`evaluate_aces_tonemap_srgb`] and `post/shader.wgsl` `aces_tonemap` act as an
/// exact 1:1 identity (zero shadow toe crush and zero midtone shift for PS2-authored dark horror
/// rooms and fog, `SH2-435`). Above this knee, a C1-continuous per-channel hyperbolic shoulder
/// (`1.0 - (headroom * headroom) / (excess + headroom)`) smoothly rolls off `Rgba16Float` HDR specular/flashlight
/// peaks (`> 1.0`) without hard clipping or `Inf/Inf` NaN (`native-upgrade`, `math-derived`).
pub const TONEMAP_SHOULDER_KNEE: f32 = 0.76;

/// CPU reference implementation of the IEC 61966-2-1 linear-light highlight-preserving tonemapping
/// curve in `post/shader.wgsl` (`POST_FLAG_ACES_TONEMAP`, `native-upgrade`, `SH2-431`, `SH2-435`).
///
/// Accepts display-space (sRGB-encoded) scene RGB (`[0.0, 1.0]` = PS2 `0..255`, `> 1.0` = HDR
/// highlight headroom), decodes sRGB -> linear with C1 continuation above `1.0`, applies a
/// C1-continuous hyperbolic shoulder above [`TONEMAP_SHOULDER_KNEE`] (`0.76` linear, exact 1:1
/// identity in shadows and midtones), and re-encodes linear -> display sRGB.
#[must_use]
pub fn evaluate_aces_tonemap_srgb(rgb: [f32; 3]) -> [f32; 3] {
    let srgb_to_lin = |c: f32| -> f32 {
        if c <= 0.0 {
            0.0
        } else if c <= 0.04045 {
            c / 12.92
        } else if c <= 1.0 {
            ((c + 0.055) / 1.055).powf(2.4)
        } else {
            1.0 + (c - 1.0) * (2.4 / 1.055)
        }
    };
    let lin_to_srgb = |c: f32| -> f32 {
        let clamped = c.clamp(0.0, 1.0);
        if clamped <= 0.0031308 {
            clamped * 12.92
        } else {
            1.055 * clamped.powf(1.0 / 2.4) - 0.055
        }
    };
    let headroom = 1.0 - TONEMAP_SHOULDER_KNEE;
    rgb.map(|ch| {
        let lin = srgb_to_lin(ch.max(0.0));
        let mapped = if lin <= TONEMAP_SHOULDER_KNEE {
            lin
        } else {
            let excess = lin - TONEMAP_SHOULDER_KNEE;
            1.0 - (headroom * headroom) / (excess + headroom)
        };
        lin_to_srgb(mapped)
    })
}

#[cfg(test)]
mod hdr_post_fx_test;
#[cfg(test)]
mod tests;
