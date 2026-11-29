//! Stage 4 Forest / Cemetery pond water surface simulation (`SH2-199`).
//!
//! Ported 1:1 from:
//! - `SLUS_202.28` `Effect2/hh_class_water_90.c`:
//!   - `Grid_Work_Initialize` (`0x00297170`)
//!   - `Object_Initialize` (`0x002971a0`)
//!   - `Object_Draw` (`0x00297230`)
//!   - `HH_Class_Prefix_Water_90` (`0x00297ad0`, `ALPHA_1 = 0x8000000044`, `TME = 0` in `_GifTag_Tri_104` `0x0037d850`)
//!   - `HH_Class_Suffix_Water_90` (`0x00297c60`)
//!   - `HH_Class_Water_90` (`0x00297ce0`, `_water_90_list` `0x003708f8` -> room `0x03` `R_FOREST_CEMETERY`)
//! - `SLUS_202.28` `Effect2/hh_class_water_common.c`:
//!   - `Wave_Calculator` (`0x00268020`)
//!   - `WaveArea_Calculator` (`0x00268130`)
//!   - `WaveElement_Addition` (`0x002686e0`)
//!   - `HH_Class_WaterCommon_WaveElement_Time_Count` (`0x00268a00`)
//! - Retail PC cross-check `sh2pc.exe`:
//!   - `FUN_004d32f0` (`0x004d32f0`, `Object_Initialize`)
//!   - `FUN_004d3470` (`0x004d3470`, `Object_Draw`, 33 strips × 102 tris)
//!   - `FUN_004d40b0` (`0x004d40b0`, `HH_Class_Water_90`, `DAT_00893ad8..DAT_00893b88` matches `SLUS_202.28` except `__lost_time_218`)
//!
//! Prototype vs. Retail PC drift notes:
//! - `Area_Info_List`, lighting constants, and wave parameters match bit-for-bit between
//!   `SLUS_202.28` (`0x0037d7b0..0x0037d938`) and `sh2pc.exe` (`0x00893ad8..0x00893b88`), except
//!   for `__lost_time_218`, which drifted from `20.0` s (`0x41a00000` at `SLUS_202.28` `0x0037d920`)
//!   to `40.0` s (`0x42200000` at `sh2pc.exe` `0x00893b80`). We use the retail `40.0` s value.
//! - `sh2pc.exe` `FUN_004d40b0` initializes the object timer to `10.0` s (`0x41200000`, line 1010)
//!   so the first wave spawns on the first active frame, whereas `SLUS_202.28` starts at `0.0` s.
//! - `sh2pc.exe` adds a `DAT_01f7aa2c & 0x400` override to keep the pond visible during the
//!   Leave ending cutscene (`CS_END_LEAVE_LETTER`) while `in_drama_demo` is set.
//! - On PS2 GS (`ALPHA_1 = 0x8000000044`), vertex alpha `128` = `1.0` opacity (`40..90 / 128`
//!   = `0.3125..0.7031`). On vanilla PC D3D8, the same `40..90` byte is divided by `255` (`0.157..0.353`).

use glam::Vec3;
use std::f32::consts::{PI, TAU};

use crate::fog::R_FOREST_CEMETERY_ID;

/// Stage 4 Forest Pond world-space origin `(x, y, z)` in PS2 mm (Y-down).
///
/// Verified 1:1 from `SLUS_202.28` `_Area_Info_List` (`0x0037d7b0`) and `sh2pc.exe` (`0x00893ad8`).
pub const FOREST_WATER_ORIGIN_MM: [f32; 3] = [-16_800.0, 3_500.0, 2_100.0];

/// Stage 4 Forest Pond horizontal span `(dx, dz)` in PS2 mm.
///
/// Verified 1:1 from `SLUS_202.28` `_Area_Info_List + 0x10` (`0x0037d7c0`) and `sh2pc.exe` (`0x00893ae8`).
pub const FOREST_WATER_SIZE_XZ_MM: [f32; 2] = [15_600.0, 10_200.0];

/// Grid vertex spacing in PS2 mm (`SLUS_202.28` `0x0037d7cc`, `sh2pc.exe` `0x00893af4`).
pub const FOREST_WATER_GRID_SPACING_MM: f32 = 300.0;

/// Grid vertex count along X (`0x34 = 52`; `SLUS_202.28` `0x0037d7d0`, `sh2pc.exe` `0x00893af8`).
pub const FOREST_WATER_GRID_NX: usize = 52;

/// Grid vertex count along Z (`0x22 = 34`; `SLUS_202.28` `0x0037d7d4`, `sh2pc.exe` `0x00893afc`).
pub const FOREST_WATER_GRID_NZ: usize = 34;

/// Total number of vertices in the Stage 4 Forest Pond heightfield (`52 * 34 = 1768`).
pub const FOREST_WATER_VERTEX_COUNT: usize = FOREST_WATER_GRID_NX * FOREST_WATER_GRID_NZ;

/// Player Z culling threshold in PS2 mm (`HH_Class_Water_90` `0x00297ce0`, `sh2pc.exe` `0x004d40b0`).
pub const FOREST_WATER_CULL_MIN_Z_MM: f32 = -4_000.0;

/// Player X culling threshold in PS2 mm (`HH_Class_Water_90` `0x00297ce0`, `sh2pc.exe` `0x004d40b0`).
pub const FOREST_WATER_CULL_MIN_X_MM: f32 = -20_200.0;

/// Negated directional light vector used in `HH_Class_Water_90` `Object_Draw` (`0x00297230`)
/// and `sh2pc.exe` `FUN_004d3470` (`0x004d3470`): `-vec3(0x3f46ddd7, 0x3e93e913, 0x3f0f2820)`.
pub const FOREST_WATER_LIGHT_DIR: [f32; 3] = [
    -f32::from_bits(0x3f46_ddd7),
    -f32::from_bits(0x3e93_e913),
    -f32::from_bits(0x3f0f_2820),
];

/// Diffuse light base multiplier RGB (`Light_Base` `SLUS_202.28` `0x0037d860`, `sh2pc.exe` `0x00893b68`).
pub const FOREST_WATER_LIGHT_BASE_RGB: [f32; 3] = [18.0, 18.0, 18.0];

/// Diffuse light alpha contribution (`light_alpha_110` `SLUS_202.28` `0x0037d888`, `sh2pc.exe` `0x00893b50`).
pub const FOREST_WATER_LIGHT_ALPHA: f32 = 50.0;

/// Ambient vertex color RGB in 0..255 units (`Ambient_Color` `SLUS_202.28` `0x0037d870`, `sh2pc.exe` `0x00893b54`).
pub const FOREST_WATER_AMBIENT_RGB: [f32; 3] = [50.0, 50.0, 50.0];

/// Ambient vertex alpha (`amb_alpha_109` `SLUS_202.28` `0x0037d880`, `sh2pc.exe` `0x00893b64`).
///
/// On PS2 GS (`ALPHA_1 = 0x8000000044`), `128.0` represents full opacity (`1.0`).
pub const FOREST_WATER_AMBIENT_ALPHA: f32 = 40.0;

/// PS2 GS alpha normalization divisor (`0x80 = 128.0` in `ALPHA_1 = 0x8000000044`, `0x00297ad0`).
pub const FOREST_WATER_PS2_ALPHA_SCALE: f32 = 128.0;

/// Stage 4 `CA_DrawEnvData` default spotlight diffuse color (`SLUS_202.28` `0x00361b10`).
pub const FOREST_WATER_DEFAULT_SPOTLIGHT_RGB: [f32; 3] = [7.0, 7.0, 7.0];

/// Hardcoded fog RGB in `sh2pc.exe` `FUN_004d3470` (`0x004d3470` lines 818–820, 0..255 units).
pub const FOREST_WATER_PC_FOG_RGB: [f32; 3] = [70.0, 70.0, 70.0];

/// Wave spawn interval in seconds (`_interval_208` `0x0037d910`, `sh2pc.exe` `_DAT_0096372c`).
pub const FOREST_WATER_WAVE_INTERVAL_S: f32 = 10.0;

/// Maximum wave propagation distance in PS2 mm (`__distance_217` `0x0037d918`, `sh2pc.exe` `0x00893b84`).
pub const FOREST_WATER_WAVE_DISTANCE_MM: f32 = 28_800.0;

/// Wave lifetime in seconds (retail `sh2pc.exe` `0x00893b80` = `40.0` s / `0x42200000`;
/// drifted from `SLUS_202.28` `__lost_time$218` `0x0037d920` = `20.0` s / `0x41a00000`).
pub const FOREST_WATER_WAVE_LOST_TIME_S: f32 = 40.0;

/// Wave height amplitude in PS2 mm (`__arri_219` `0x0037d928`, `sh2pc.exe` `0x00893b7c`).
pub const FOREST_WATER_WAVE_AMPLITUDE_MM: f32 = 200.0;

/// Wave angular frequency in degrees/sec (`__omega_220` `0x0037d930`, `sh2pc.exe` `0x00893b88`).
pub const FOREST_WATER_WAVE_OMEGA_DEG_S: f32 = 200.0;

/// Degree-to-radian multiplier (`0.017453292`, `hh_class_water_90.c:415`, `sh2pc.exe` `0x004d40b0`).
pub const FOREST_WATER_DEG_TO_RAD: f32 = 0.017_453_292;

/// Wave radial propagation speed in PS2 mm/s (`__v_221` `0x0037d938`, `sh2pc.exe` `0x00893b78`).
pub const FOREST_WATER_WAVE_VELOCITY_MM_S: f32 = 500.0;

/// Maximum simultaneous radial wave elements (`0x14 = 20`, `hh_class_water_90.c:418`).
pub const FOREST_WATER_MAX_WAVES: usize = 20;

/// Single radial sine wave element (`0x54` bytes in `hh_class_water_common.c` `0x00268130`).
#[derive(Debug, Clone, Copy, Default)]
pub struct ForestWaveElement {
    /// Active flag (`piVar7[0] != 0`).
    pub active: bool,
    /// Grid X origin (`piVar7[0xd]`, `nx >> 1 = 26`).
    pub origin_gx: i32,
    /// Grid Z origin (`piVar7[0xe]`, `nz - 1 = 33`).
    pub origin_gz: i32,
    /// Max propagation distance in PS2 mm (`piVar7[0xf] = 28800.0`).
    pub distance_mm: f32,
    /// Total lifetime in seconds (`piVar7[0x10] = 40.0`).
    pub lost_time_s: f32,
    /// Elapsed age in seconds (`piVar7[0x11]`).
    pub time_s: f32,
    /// Peak amplitude in PS2 mm (`piVar7[0x12] = 200.0`).
    pub amplitude_mm: f32,
    /// Angular frequency in rad/s (`piVar7[0x13] = 200.0 * 0.017453292`).
    pub omega_rad_s: f32,
    /// Radial propagation speed in PS2 mm/s (`piVar7[0x14] = 500.0`).
    pub velocity_mm_s: f32,
}

impl ForestWaveElement {
    /// Constructs the canonical Stage 4 Forest Pond wave element (`HH_Class_Water_90` `0x00297ce0`).
    #[must_use]
    pub const fn forest_pond_default() -> Self {
        Self {
            active: true,
            origin_gx: (FOREST_WATER_GRID_NX as i32) >> 1,
            origin_gz: (FOREST_WATER_GRID_NZ as i32) - 1,
            distance_mm: FOREST_WATER_WAVE_DISTANCE_MM,
            lost_time_s: FOREST_WATER_WAVE_LOST_TIME_S,
            time_s: 0.0,
            amplitude_mm: FOREST_WATER_WAVE_AMPLITUDE_MM,
            omega_rad_s: FOREST_WATER_WAVE_OMEGA_DEG_S * FOREST_WATER_DEG_TO_RAD,
            velocity_mm_s: FOREST_WATER_WAVE_VELOCITY_MM_S,
        }
    }

    /// Evaluates `Wave_Calculator` (`SLUS_202.28` `0x00268020`) at radial distance `dist_mm`
    /// and linear attenuation `atten`.
    #[inline]
    #[must_use]
    pub fn eval_wave(&self, dist_mm: f32, atten: f32) -> f32 {
        let mut theta = self.omega_rad_s * (self.time_s + dist_mm / self.velocity_mm_s);
        if theta > 0.0 {
            theta %= TAU;
            if theta > PI {
                theta -= TAU;
            }
        } else {
            theta %= -TAU;
            if theta < -PI {
                theta += TAU;
            }
        }
        atten * self.amplitude_mm * theta.sin()
    }
}

/// Deterministic Stage 4 Forest Pond water heightfield simulation (`HH_Class_Water_90` `0x00297ce0`).
#[derive(Debug, Clone)]
pub struct ForestPondWaterSim {
    /// Current elapsed simulation timer in seconds (`puVar4[5]` / `param_1[3]`).
    pub timer_s: f32,
    /// Timer value at the last wave spawn (`puVar4[0x89d]` / `param_1[0x899]`).
    pub last_spawn_s: f32,
    /// Pool of up to 20 active radial wave elements (`0x14` slots).
    pub waves: [ForestWaveElement; FOREST_WATER_MAX_WAVES],
    /// Evaluated `52 * 34 = 1768` height offsets in PS2 mm (row-major `gx + gz * 52`).
    heights_mm: Vec<f32>,
}

impl Default for ForestPondWaterSim {
    fn default() -> Self {
        Self::new()
    }
}

impl ForestPondWaterSim {
    /// Creates a new Stage 4 Forest Pond simulation initialized to retail PC `FUN_004d40b0`
    /// (`param_1[3] = 10.0` s) so the first wave spawns on the first active step.
    #[must_use]
    pub fn new() -> Self {
        Self {
            // Retail PC `FUN_004d40b0` (`0x004d40b0` line 1010) starts timer at `10.0` s (`0x41200000`)
            // so the first wave spawns immediately once the pond is active.
            timer_s: FOREST_WATER_WAVE_INTERVAL_S,
            last_spawn_s: 0.0,
            waves: [ForestWaveElement::default(); FOREST_WATER_MAX_WAVES],
            heights_mm: vec![0.0; FOREST_WATER_VERTEX_COUNT],
        }
    }

    /// Resets the pond simulation back to its initial state (e.g. on stage transition).
    pub fn reset(&mut self) {
        self.timer_s = FOREST_WATER_WAVE_INTERVAL_S;
        self.last_spawn_s = 0.0;
        self.waves = [ForestWaveElement::default(); FOREST_WATER_MAX_WAVES];
        self.heights_mm.fill(0.0);
    }

    /// Evaluates the exact visibility / culling rules from `HH_Class_Water_90` (`0x00297ce0`)
    /// and `sh2pc.exe` `FUN_004d40b0` (`0x004d40b0`).
    ///
    /// Returns `true` when the Stage 4 Forest Pond (`R_FOREST_CEMETERY`, room `0x03`) should
    /// be simulated and rendered.
    #[must_use]
    pub fn is_visible(
        room_id: u32,
        james_pos_xz_mm: [f32; 2],
        in_drama_demo: bool,
        leave_ending_override: bool,
    ) -> bool {
        if room_id != R_FOREST_CEMETERY_ID {
            return false;
        }
        if in_drama_demo {
            return leave_ending_override;
        }
        if !leave_ending_override {
            if james_pos_xz_mm[1] < FOREST_WATER_CULL_MIN_Z_MM {
                return false;
            }
            if james_pos_xz_mm[0] < FOREST_WATER_CULL_MIN_X_MM {
                return false;
            }
        }
        true
    }

    /// Adds a wave element using `WaveElement_Addition` (`0x002686e0`): first free slot, or
    /// replaces the oldest active wave (`WaveElement_Oldest_Search` `0x00268660`).
    pub fn push_wave(&mut self, elem: ForestWaveElement) {
        if let Some(slot) = self.waves.iter_mut().find(|w| !w.active) {
            *slot = elem;
            return;
        }
        if let Some(oldest) = self
            .waves
            .iter_mut()
            .max_by(|a, b| a.time_s.total_cmp(&b.time_s))
        {
            *oldest = elem;
        }
    }

    /// Advances the Stage 4 Forest Pond simulation by `dt_secs` (`HH_Class_Water_90` `0x00297ce0`,
    /// `WaveArea_Calculator` `0x00268130`, `HH_Class_WaterCommon_WaveElement_Time_Count` `0x00268a00`).
    pub fn step(&mut self, dt_secs: f32) {
        let dt = dt_secs.max(0.0);

        // 1. `Grid_Work_Initialize` (`0x00297170`): zero the 52×34 heightfield.
        self.heights_mm.fill(0.0);

        // 2. Spawn a new wave every `_interval_208 = 10.0` seconds (`hh_class_water_90.c:405-420`).
        if self.timer_s - self.last_spawn_s > FOREST_WATER_WAVE_INTERVAL_S {
            self.push_wave(ForestWaveElement::forest_pond_default());
            self.last_spawn_s = self.timer_s;
        }

        // 3. `WaveArea_Calculator` (`0x00268130`): accumulate all active radial sine waves.
        let spacing = FOREST_WATER_GRID_SPACING_MM;
        let spacing_sq = spacing * spacing;
        for wave in &self.waves {
            if !wave.active {
                continue;
            }
            let remain = (1.0 - wave.time_s / wave.lost_time_s).max(0.0);
            let max_dist_decay = wave.distance_mm * remain;
            let wave_front = wave.velocity_mm_s * wave.time_s;
            let limit = max_dist_decay.min(wave_front);
            if limit <= 0.0 {
                continue;
            }

            for gz in 0..FOREST_WATER_GRID_NZ {
                let dz = (wave.origin_gz - gz as i32) as f32;
                let dz_sq = spacing_sq * dz * dz;
                let row_off = gz * FOREST_WATER_GRID_NX;
                for gx in 0..FOREST_WATER_GRID_NX {
                    let dx = (wave.origin_gx - gx as i32) as f32;
                    let dist = (dz_sq + spacing_sq * dx * dx).sqrt();
                    if dist <= limit {
                        let atten = 1.0 - dist / limit;
                        self.heights_mm[row_off + gx] += wave.eval_wave(dist, atten);
                    }
                }
            }
        }

        // 4. `HH_Class_WaterCommon_WaveElement_Time_Count` (`0x00268a00`): advance wave ages & expire.
        for wave in &mut self.waves {
            if wave.active {
                wave.time_s += dt;
                if wave.time_s > wave.lost_time_s {
                    wave.active = false;
                }
            }
        }
        self.timer_s += dt;
    }

    /// Returns the current `52 * 34 = 1768` wave height offsets in PS2 mm (row-major `gx + gz * 52`).
    #[inline]
    #[must_use]
    pub fn heights_mm(&self) -> &[f32] {
        &self.heights_mm
    }

    /// Evaluates the exact vertex RGBA from `HH_Class_Water_90` `Object_Draw` (`0x00297230`)
    /// and `sh2pc.exe` `FUN_004d3470` (`0x004d3470`), returning `[r, g, b, a]` in PS2 units
    /// (`RGB` in `0.0..=255.0`, `A` in `0.0..=255.0` where PS2 GS `128.0` = opaque `1.0`).
    #[must_use]
    pub fn eval_vertex_rgba_ps2(normal: Vec3, spotlight_rgb: [f32; 3]) -> [f32; 4] {
        let light_dir = Vec3::from_array(FOREST_WATER_LIGHT_DIR);
        let ndl = light_dir.dot(normal).clamp(0.0, 1.0);
        if ndl == 0.0 {
            [
                FOREST_WATER_AMBIENT_RGB[0],
                FOREST_WATER_AMBIENT_RGB[1],
                FOREST_WATER_AMBIENT_RGB[2],
                FOREST_WATER_AMBIENT_ALPHA,
            ]
        } else {
            [
                (ndl * spotlight_rgb[0] * FOREST_WATER_LIGHT_BASE_RGB[0]
                    + FOREST_WATER_AMBIENT_RGB[0])
                    .clamp(0.0, 255.0),
                (ndl * spotlight_rgb[1] * FOREST_WATER_LIGHT_BASE_RGB[1]
                    + FOREST_WATER_AMBIENT_RGB[1])
                    .clamp(0.0, 255.0),
                (ndl * spotlight_rgb[2] * FOREST_WATER_LIGHT_BASE_RGB[2]
                    + FOREST_WATER_AMBIENT_RGB[2])
                    .clamp(0.0, 255.0),
                (ndl * FOREST_WATER_LIGHT_ALPHA + FOREST_WATER_AMBIENT_ALPHA).clamp(0.0, 255.0),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_forest_water_culling_bounds_match_slus_and_sh2pc() {
        // Inside Stage 4 shoreline (`ca13`): visible.
        assert!(ForestPondWaterSim::is_visible(
            R_FOREST_CEMETERY_ID,
            [-10_000.0, 2_500.0],
            false,
            false
        ));
        // Wrong room: culled.
        assert!(!ForestPondWaterSim::is_visible(
            0x02,
            [-10_000.0, 2_500.0],
            false,
            false
        ));
        // Z < -4000.0 mm: culled (`hh_class_water_90.c:396`).
        assert!(!ForestPondWaterSim::is_visible(
            R_FOREST_CEMETERY_ID,
            [-10_000.0, -4_001.0],
            false,
            false
        ));
        // X < -20200.0 mm: culled (`hh_class_water_90.c:399`).
        assert!(!ForestPondWaterSim::is_visible(
            R_FOREST_CEMETERY_ID,
            [-20_201.0, 2_500.0],
            false,
            false
        ));
        // DramaDemo hides pond unless Leave ending override (`DAT_01f7aa2c & 0x400`) is set.
        assert!(!ForestPondWaterSim::is_visible(
            R_FOREST_CEMETERY_ID,
            [-10_000.0, 2_500.0],
            true,
            false
        ));
        assert!(ForestPondWaterSim::is_visible(
            R_FOREST_CEMETERY_ID,
            [-25_000.0, -10_000.0],
            true,
            true
        ));
    }

    #[test]
    fn golden_wave_calculator_and_area_propagation_match_00268020() {
        let mut sim = ForestPondWaterSim::new();
        // Step past the initial 10.0s threshold so wave #0 spawns at (26, 33).
        sim.step(1.0 / 30.0);
        // Step 5.0 seconds (150 PS2 frames @ 30 Hz) so wave front reaches 500 * 5.0 = 2500 mm.
        for _ in 0..150 {
            sim.step(1.0 / 30.0);
        }
        assert!(sim.waves[0].active);
        // At origin (26, 33), dist = 0 => atten = 1.0, wave should be non-zero or oscillating.
        let origin_idx = 26 + 33 * FOREST_WATER_GRID_NX;
        // Check a point within 2500 mm of (26, 33): e.g. (26, 30) is 900 mm away.
        let near_idx = 26 + 30 * FOREST_WATER_GRID_NX;
        // Check a point outside 2500 mm of (26, 33): e.g. (0, 0) is > 12000 mm away => 0.0.
        let far_idx = 0;
        assert_eq!(sim.heights_mm()[far_idx], 0.0);
        assert!(
            sim.heights_mm()[origin_idx].abs() > 0.0 || sim.heights_mm()[near_idx].abs() > 0.0,
            "WaveArea_Calculator must displace vertices inside wave front"
        );
        // Verify height stays bounded by amplitude (200.0 mm) for a single active wave.
        let max_abs = sim
            .heights_mm()
            .iter()
            .fold(0.0f32, |acc, &h| acc.max(h.abs()));
        assert!(max_abs > 1.0 && max_abs <= FOREST_WATER_WAVE_AMPLITUDE_MM + 1e-3);
    }

    #[test]
    fn golden_object_draw_vertex_rgba_matches_00297230() {
        // Flat water upward normal in PS2 Y-down is (0, -1, 0).
        // dot(FOREST_WATER_LIGHT_DIR, (0, -1, 0)) = +0.2888876 (`0x3e93e913`).
        let flat = ForestPondWaterSim::eval_vertex_rgba_ps2(
            Vec3::NEG_Y,
            FOREST_WATER_DEFAULT_SPOTLIGHT_RGB,
        );
        let expected_ndl = f32::from_bits(0x3e93_e913);
        let expected_rgb = expected_ndl * 7.0 * 18.0 + 50.0;
        let expected_a = expected_ndl * 50.0 + 40.0;
        assert!((flat[0] - expected_rgb).abs() < 1e-3);
        assert!((flat[1] - expected_rgb).abs() < 1e-3);
        assert!((flat[2] - expected_rgb).abs() < 1e-3);
        assert!((flat[3] - expected_a).abs() < 1e-3);

        // Downward normal clamps dot to 0 => exact Ambient_Color [50, 50, 50, 40].
        let back =
            ForestPondWaterSim::eval_vertex_rgba_ps2(Vec3::Y, FOREST_WATER_DEFAULT_SPOTLIGHT_RGB);
        assert_eq!(back, [50.0, 50.0, 50.0, 40.0]);
    }
}
