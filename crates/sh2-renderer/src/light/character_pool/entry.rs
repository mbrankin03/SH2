use glam::Vec3;

use super::super::uniforms::compute_ps2_falloff_params;

/// Fixed character light pool capacity (`LightPointer` @ `0x001260b0`, `param_1 < 0xc`).
pub const CHARACTER_LIGHT_SLOT_COUNT: usize = 12;

/// Maximum number of active point/spot extra lights selected per character (`UpdateExtras` @ `0x00127360`,
/// `if (5 < __nmemb) __nmemb = 6`).
pub const CHARACTER_EXTRA_LIGHT_LIMIT: usize = 6;

/// PS2 luminance weights used by `UpdateIntensity` (`0x00126120`) and `UpdateReflections` (`0x00126f90`),
/// extracted from `SLUS_202.28` `0x002a9540`.
pub const PS2_LUMA_WEIGHTS: [f32; 3] = [0.3, 0.6, 0.1];

/// NHM column 3 UV translation bias vector from `SLUS_202.28` `0x002a9550`, copied into
/// `0x419d10` / `0x419d50` (column 3) by `UpdateReflections` (`0x00126f90`).
pub const PS2_NHM_UV_BIAS_COL: [f32; 4] = [0.5, 0.5, 0.0, 1.0];

/// Maximum number of VU parallel light matrices populated by `UpdateParallels` (`0x00126d30`).
///
/// Matrix 0 holds up to 3 parallel lights (`iVar6 == 3 && iVar5 == 0`), Matrix 1 holds up to 4
/// (`iVar6 == 4`), for a total of up to 7 parallel lights across 2 matrices.
pub const CHARACTER_PARALLEL_MATRIX_LIMIT: usize = 2;

/// Spot spread offset scale in `sh_Kari_LightSetSpot` (`0x001265f0`: `__s[0x23] = -*param_5 * 0.8`).
pub const KARI_SPOT_SPREAD_BIAS_SCALE: f32 = 0.8;

/// Default character bounding radius in PS2 mm passed by `Model3UpdateLightEnv` (`SLUS_202.28`
/// `0x00128e00`) to `LightUpdateInfoByPos` (`0x00127640`): `radius$946` at `0x002a9700`
/// (`0x44480000` = `800.0f` mm).
pub const MODEL3_LIGHT_ENV_RADIUS_MM: f32 = 800.0;

/// Nighttime reflection highlight dimming factor (`0x3e4ccccd = 0.2f`) applied by `UpdateExtras`
/// (`SLUS_202.28` `Chacter_Draw/light_n.c` `0x00127360` lines 681-689) when no extra point/spot
/// lights influence a character during non-cutscene night gameplay (`sh2gfw_Get_NightOrDay() != 0
/// && DramaDemoNumber() == 0`).
pub const UPDATE_EXTRAS_NIGHT_REFLECTION_SCALE: f32 = 0.2;

/// Minimum fake-light attenuation threshold (`1e-5f`) below which `UpdateFake_DirandColor`
/// (`SLUS_202.28` `Chacter_Draw/sh2gfw_model_light.c` `0x0012f450` line 171) deactivates a fake light.
pub const FAKE_LIGHT_MIN_ATTENUATION: f32 = 1e-5;

/// Light entry type discriminant (`*light_ptr` in `Chacter_Draw/light_n.c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u32)]
pub enum CharacterLightType {
    /// Inactive slot (`LightDelete` `0x00126210`).
    #[default]
    None = 0,
    /// Infinite parallel light (`LightSetParallel` `0x00126290`).
    Parallel = 1,
    /// Omnidirectional point light (`LightSetPoint` `0x00126320`).
    Point = 2,
    /// Directional spotlight (`sh_Kari_LightSetSpot` `0x001265f0`).
    Spot = 3,
    /// Specular reflection highlight (`LightSetReflection` `0x00126740`).
    Reflection = 4,
}

/// Fake-light sub-kind (`*(u16*)(light + 0x16)` in `LightSetFakePoint` / `LightSetFakeSpot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u16)]
pub enum FakeLightKind {
    #[default]
    Real = 0,
    FakePoint = 1,
    FakeSpot = 2,
}

/// Single `0xa0`-byte light slot in `light_work` (`LightPointer` `0x001260b0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharacterLightEntry {
    pub kind: CharacterLightType,
    pub fake_kind: FakeLightKind,
    /// `abs(signed_intensity)` (`+0x04`, `UpdateIntensity` `0x00126120`).
    pub abs_intensity: f32,
    /// `abs_intensity * atten` (`+0x08`, `CalcInfluence` `0x001269b0`).
    pub influence: f32,
    /// `dot(color, [0.3, 0.6, 0.1])` (`+0x0c`, `UpdateIntensity` `0x00126120`).
    pub signed_intensity: f32,
    /// `signed_intensity * atten` (`+0x10`, `CalcInfluence` `0x001269b0`).
    pub signed_influence: f32,
    /// Evaluated scalar attenuation (`+0x18`, `CalcInfluence` `0x001269b0`).
    pub atten_factor: f32,
    /// World-space position in PS2 mm (`+0x20`).
    pub world_pos: Vec3,
    /// Unit world-space direction (`+0x40`).
    pub world_dir: Vec3,
    /// Linear RGB color (`+0x60`).
    pub color: Vec3,
    /// Unattenuated base RGB color for `FakePoint`/`FakeSpot` lights (`*(Vec4*)puVar4[7]` in
    /// `UpdateFake_DirandColor` `0x0012f450`, `sh2gfw_model_light.c:156-166`).
    pub fake_base_color: Vec3,
    /// Spotlight axis direction for `FakeSpot` lights (`puVar1 + 0xc` in `UpdateFake_DirandColor`
    /// `0x0012f450`, `sh2gfw_model_light.c:144`).
    pub fake_spot_dir: Vec3,
    /// Falloff near/far distances in PS2 mm (`+0x70`, `+0x74`).
    pub falloff_near_mm: f32,
    pub falloff_far_mm: f32,
    /// Spread inner/outer cosines (`+0x78`, `+0x7c`).
    pub spread_inner: f32,
    pub spread_outer: f32,
    /// Linear distance falloff `[fa, fb]` (`+0x80`, `+0x84`).
    pub linear_fa: f32,
    pub linear_fb: f32,
    /// Angular spread `[sa, sb]` (`+0x88`, `+0x8c`).
    pub spread_sa: f32,
    pub spread_sb: f32,
    /// Hyperbolic distance falloff `[h_fa, h_fb]` (`+0x90`, `+0x94`).
    pub hyper_fa: f32,
    pub hyper_fb: f32,
}

impl Default for CharacterLightEntry {
    fn default() -> Self {
        Self {
            kind: CharacterLightType::None,
            fake_kind: FakeLightKind::Real,
            abs_intensity: 0.0,
            influence: 0.0,
            signed_intensity: 0.0,
            signed_influence: 0.0,
            atten_factor: 0.0,
            world_pos: Vec3::ZERO,
            world_dir: Vec3::Z, // 0x2a94d0 = [0, 0, 1, 0]
            color: Vec3::ZERO,
            fake_base_color: Vec3::ZERO,
            fake_spot_dir: Vec3::Z,
            falloff_near_mm: 0.0,
            falloff_far_mm: 0.0,
            spread_inner: 1.0,
            spread_outer: -1.0,
            linear_fa: 0.0,
            linear_fb: 1.0,
            spread_sa: 1.0,
            spread_sb: 0.0,
            hyper_fa: 0.0,
            hyper_fb: 1.0,
        }
    }
}

impl CharacterLightEntry {
    /// Updates intensity from color (`UpdateIntensity` `0x00126120`).
    pub fn update_intensity(&mut self) {
        let luma = self.color.x * PS2_LUMA_WEIGHTS[0]
            + self.color.y * PS2_LUMA_WEIGHTS[1]
            + self.color.z * PS2_LUMA_WEIGHTS[2];
        self.signed_intensity = luma;
        self.abs_intensity = luma.abs();
    }

    /// Updates linear and hyperbolic distance falloff (`UpdateFParam` `0x00126170`).
    pub fn update_f_param(&mut self) {
        let [l_fa, l_fb, h_fa, h_fb] =
            compute_ps2_falloff_params(self.falloff_near_mm, self.falloff_far_mm);
        self.linear_fa = l_fa;
        self.linear_fb = l_fb;
        self.hyper_fa = h_fa;
        self.hyper_fb = h_fb;
    }

    /// Updates angular cone spread coefficients (`UpdateSParam` `0x001261d0`).
    pub fn update_s_param(&mut self) {
        let denom = self.spread_inner - self.spread_outer;
        if denom.abs() < 1e-6 {
            self.spread_sa = 0.0;
            self.spread_sb = 1.0;
        } else {
            self.spread_sa = 1.0 / denom;
            self.spread_sb = -(self.spread_sa * self.spread_outer);
        }
    }

    /// Evaluates `CalcInfluence` (`0x001269b0`) for a character centered at `char_pos` with bounding `radius_mm`.
    pub fn calc_influence(&mut self, radius_mm: f32, char_pos: Vec3) {
        match self.kind {
            CharacterLightType::Point | CharacterLightType::Spot => {
                let delta = char_pos - self.world_pos;
                let dist = delta.length();
                let dist_atten =
                    (self.linear_fb + self.linear_fa * (dist - radius_mm)).clamp(0.0, 1.0);
                let mut total_atten = dist_atten;

                if self.kind == CharacterLightType::Spot {
                    let dir = delta.normalize_or_zero();
                    let cos_a = dir.dot(self.world_dir);
                    let ang = (self.spread_sb + self.spread_sa * cos_a).clamp(0.0, 1.0);
                    total_atten *= ang;
                }
                self.atten_factor = total_atten;
                self.influence = self.abs_intensity * dist_atten;
                self.signed_influence = self.signed_intensity * dist_atten;
            }
            CharacterLightType::Parallel => {
                self.atten_factor = self.color.y * 0.2;
                self.influence = self.abs_intensity;
                self.signed_influence = self.signed_intensity;
            }
            CharacterLightType::Reflection => {
                self.influence = self.abs_intensity;
                self.signed_influence = self.signed_intensity;
            }
            CharacterLightType::None => {
                self.influence = 0.0;
                self.signed_influence = 0.0;
            }
        }
    }
}
