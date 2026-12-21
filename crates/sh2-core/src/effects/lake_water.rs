//! Stage 38 Toluca Lake water surface simulation (`HH_Class_Water_80`, `SH2-394`).
//!
//! Ported 1:1 from:
//! - `SLUS_202.28` `Effect2/hh_class_water_80.c`:
//!   - `Grid_Work_Initialize` (`0x00296100`)
//!   - `Object_Initialize` (`0x00296130`)
//!   - `Object_Draw` (`0x002961c0`, `PRIM = 0x02c`: `IIP=1, TME=0, FGE=1, ABE=0`)
//!   - `HH_Class_Prefix_Water_80` (`0x00296aa0`), `HH_Class_Suffix_Water_80` (`0x00296b10`)
//!   - `HH_Class_Water_80` (`0x00296b90`, `0x00370910[39]` -> room `0x0E` `R_TOWN_LAKE`)
//! - Retail PC cross-check `sh2pc.exe`:
//!   - `FUN_004d4a70` (`0x004d4a70`, `Object_Draw`, 34 strips × 68 tris = 35×35 grid)
//!   - `FUN_004d56a0` (`0x004d56a0`, `HH_Class_Water_80`, `_Area_Info_List` `0x00893b90`,
//!     `_wave_element_list` `0x00893c08`, `Ambient_Color` `0x00893d04`, `Light_Base` `0x00893d24`,
//!     `delta_y` `0x00893d34`, `delta_y_demo` `0x00893d40`)
//! - `SLUS_202.28` `Effect2/hh_class_water_common.c`:
//!   - `Wave_Calculator` (`0x00268020`), `WaveArea_Calculator` (`0x00268130`),
//!     `WaveElement_Addition` (`0x002686e0`), `WaveElement_Time_Count` (`0x00268a00`)
//!
//! Prototype (`SLUS_202.28`) vs. Retail PC (`sh2pc.exe`) drift notes:
//! - Grid dimensions drifted from `45 × 45` @ `300.0` mm (`13_500 × 13_500` mm, offset `-6_750.0` mm)
//!   in `SLUS_202.28` (`0x0037d550`) to `35 × 35` @ `400.0` mm (`14_000 × 14_000` mm, offset `-7_000.0` mm)
//!   in retail `sh2pc.exe` (`0x00893b90`, `FUN_004d56a0:1678-1680`). We use the retail `35 × 35` grid.
//! - Wave spawn interval drifted from `30.0` s (`0x0037d790`) to `20.0` s (`_DAT_00963744`), initial
//!   timer from `8.0` s (`0x41000000`) to `20.0` s (`0x41a00000`, `FUN_004d56a0:1527`), and ambient
//!   color from `[16, 16, 16, 70]` (`0x0037d710`) to `[24, 24, 24, 70]` (`0x00893d04`).
//! - Player Z culling threshold drifted from `-7_500.0` mm (`0x00296b90:376`) to `-12_100.0` mm
//!   (`sh2pc.exe` `0x004d56a0:1555`); SH2:EE `WaterEnhancement.cpp:42,745` patches it to `-8_000.0` mm
//!   (`LAKE_WATER_CULL_DIST_Z_MM`) when `WaterEnhancedRender` is enabled.
//! - Retail `sh2pc.exe` (`FUN_004d56a0:1611-1666`) snaps the water grid origin in `400.0` mm increments
//!   following the player and shifts active wave grid origins `(gx, gz)` accordingly so waves stay
//!   anchored in world space as the boat moves across Toluca Lake.

use super::forest_water::{
    ForestWaveElement, FOREST_WATER_DEG_TO_RAD, FOREST_WATER_LIGHT_DIR, FOREST_WATER_MAX_WAVES,
};
use super::indoor_water::{LAKE_WATER_CULL_DIST_Z_MM, ROOM_TOWN_LAKE};
use super::FxRng;

/// Retail `sh2pc.exe` Toluca Lake grid vertex count along X (`0x23 = 35`, `0x00893bb0`).
pub const LAKE_WATER_GRID_NX: usize = 35;

/// Retail `sh2pc.exe` Toluca Lake grid vertex count along Z (`0x23 = 35`, `0x00893bb4`).
pub const LAKE_WATER_GRID_NZ: usize = 35;

/// Total vertices in the retail Toluca Lake heightfield (`35 * 35 = 1225 = 0x4c9`).
pub const LAKE_WATER_VERTEX_COUNT: usize = LAKE_WATER_GRID_NX * LAKE_WATER_GRID_NZ;

/// Retail `sh2pc.exe` Toluca Lake grid cell spacing in PS2 mm (`0x00893bac`, `FUN_004d4a70:1362`).
pub const LAKE_WATER_GRID_SPACING_MM: f32 = 400.0;

/// Retail `sh2pc.exe` Toluca Lake half-extent centering offset in PS2 mm (`FUN_004d56a0:1678-1680`).
pub const LAKE_WATER_HALF_EXTENT_MM: f32 = 7_000.0;

/// Base water plane Y before `delta_y` in PS2 Y-down mm (`HH_Class_Water_80` `0x00296b90:422`,
/// `sh2pc.exe` `FUN_004d56a0:1667`).
pub const LAKE_WATER_BASE_Y_MM: f32 = 3_500.0;

/// Gameplay water Y delta in PS2 mm (`delta_y$204` `0x0037d7a0`, `sh2pc.exe` `0x00893d34` = `50.0`).
pub const LAKE_WATER_DELTA_Y_MM: f32 = 50.0;

/// Cutscene/demo water Y delta in PS2 mm (`delta_y_demo$203` `0x0037d798`, `sh2pc.exe` `0x00893d40` = `100.0`).
pub const LAKE_WATER_DELTA_Y_DEMO_MM: f32 = 100.0;

/// Fixed cutscene/demo lake center `(x, z)` in PS2 mm when `DAT_01f7aa0c & 0x8000000` is set
/// (`sh2pc.exe` `0x00893d3c`, `0x00893d38`, `FUN_004d56a0:1673-1676`).
pub const LAKE_WATER_DEMO_CENTER_XZ_MM: [f32; 2] = [-8_520.0, -20_800.0];

/// Retail `sh2pc.exe` vanilla player Z cull threshold in PS2 mm (`FUN_004d56a0:1555`).
/// Water is hidden when `player_z_mm > -12_100.0` in vanilla PC mode.
pub const LAKE_WATER_VANILLA_CULL_Z_MM: f32 = -12_100.0;

/// Negated directional light vector (`HH_Class_Water_80` `0x002961c0:117-126`, `sh2pc.exe`
/// `FUN_004d4a70:1307-1317`): identical to `FOREST_WATER_LIGHT_DIR`.
pub const LAKE_WATER_LIGHT_DIR: [f32; 3] = FOREST_WATER_LIGHT_DIR;

/// Diffuse light base multiplier RGB (`Light_Base` `SLUS_202.28` `0x0037d700`, `sh2pc.exe` `0x00893d24`).
pub const LAKE_WATER_LIGHT_BASE_RGB: [f32; 3] = [16.0, 16.0, 16.0];

/// Diffuse light alpha contribution (`SLUS_202.28` `0x0037d70c`, `sh2pc.exe` `0x00893d30`).
pub const LAKE_WATER_LIGHT_ALPHA: f32 = 0.0;

/// Retail `sh2pc.exe` ambient vertex color RGBA in PS2 `0..255` / `0..128` units (`0x00893d04`;
/// drifted from `[16.0, 16.0, 16.0, 70.0]` in `SLUS_202.28` `0x0037d710`).
pub const LAKE_WATER_AMBIENT_RGBA: [f32; 4] = [24.0, 24.0, 24.0, 70.0];

/// Retail `sh2pc.exe` wave spawn interval in seconds (`_DAT_00963744`, `FUN_004d56a0:1560`).
pub const LAKE_WATER_WAVE_INTERVAL_S: f32 = 20.0;

/// Retail `sh2pc.exe` `_wave_element_list` (`0x00893c08`, 3 presets): `(distance_mm, lost_time_s, amplitude_mm, omega_deg_s, velocity_mm_s)`.
pub const LAKE_WATER_WAVE_PRESETS: [(f32, f32, f32, f32, f32); 3] = [
    (28_800.0, 60.0, 20.0, 200.0, 800.0),
    (28_800.0, 60.0, 12.0, 400.0, 1_800.0),
    (28_800.0, 60.0, 22.0, 300.0, 1_000.0),
];

/// Deterministic `HH_Class_Water_80` (`0x00296b90` / `sh2pc.exe` `FUN_004d56a0`) Toluca Lake
/// `35 × 35` radial-wave heightfield simulation.
#[derive(Debug, Clone)]
pub struct TolucaLakeWaterSim {
    /// Active wave slots (`0x14 = 20` entries, `FUN_004d56a0:1600`).
    waves: [ForestWaveElement; FOREST_WATER_MAX_WAVES],
    /// Output vertex Y displacements in PS2 mm (`35 * 35 = 1225`).
    heights_mm: Vec<f32>,
    /// Elapsed simulation timer in seconds (starts at `20.0` per `FUN_004d56a0:1527`).
    elapsed_s: f32,
    /// Timer snapshot of the last wave burst spawn (`param_1[0x67a]`).
    last_spawn_s: f32,
    /// Last 400mm-snapped player `(x, z)` anchor (`DAT_0096374c`, `DAT_00963754`).
    anchor_xz_mm: [f32; 2],
    /// Whether `anchor_xz_mm` has been initialized from the player's first position.
    anchor_initialized: bool,
    /// Deterministic PRNG for edge wave spawning (`FUN_00448210` / `rand()`).
    rng: FxRng,
}

impl Default for TolucaLakeWaterSim {
    fn default() -> Self {
        Self::new()
    }
}

impl TolucaLakeWaterSim {
    /// Creates a fresh `HH_Class_Water_80` simulation initialized with `elapsed_s = 20.0`
    /// (`sh2pc.exe` `FUN_004d56a0:1527`) so the first wave burst spawns immediately on activation.
    #[must_use]
    pub fn new() -> Self {
        Self {
            waves: [ForestWaveElement::default(); FOREST_WATER_MAX_WAVES],
            heights_mm: vec![0.0; LAKE_WATER_VERTEX_COUNT],
            elapsed_s: LAKE_WATER_WAVE_INTERVAL_S,
            last_spawn_s: 0.0,
            anchor_xz_mm: [0.0, 0.0],
            anchor_initialized: false,
            rng: FxRng::new(0x0080_380E),
        }
    }

    /// Evaluates exact `HH_Class_Water_80` visibility (`sh2pc.exe` `FUN_004d56a0:1555`,
    /// `WaterEnhancement.cpp:42,745`):
    /// visible in `ROOM_TOWN_LAKE` (`0x0E`) when `player_z_mm <= cull_z`, where `cull_z` is
    /// `-12_100.0` mm in vanilla mode and `-8_000.0` mm (`LAKE_WATER_CULL_DIST_Z_MM`) when SH2:EE
    /// water enhancement is active.
    #[must_use]
    pub fn is_visible(room_id: u32, player_z_mm: f32, water_enhanced_render: bool) -> bool {
        if room_id != ROOM_TOWN_LAKE {
            return false;
        }
        let cull_z = if water_enhanced_render {
            LAKE_WATER_CULL_DIST_Z_MM
        } else {
            LAKE_WATER_VANILLA_CULL_Z_MM
        };
        player_z_mm <= cull_z
    }

    /// Returns the current world-space grid origin `(origin_x, origin_y, origin_z)` in PS2 mm.
    #[must_use]
    pub fn grid_origin_mm(&self, in_drama_demo: bool) -> [f32; 3] {
        let y = LAKE_WATER_BASE_Y_MM
            + if in_drama_demo {
                LAKE_WATER_DELTA_Y_DEMO_MM
            } else {
                LAKE_WATER_DELTA_Y_MM
            };
        [
            self.anchor_xz_mm[0] - LAKE_WATER_HALF_EXTENT_MM,
            y,
            self.anchor_xz_mm[1] - LAKE_WATER_HALF_EXTENT_MM,
        ]
    }

    /// Returns the `35 × 35 = 1225` wave vertical displacement slice in PS2 mm.
    #[must_use]
    pub fn heights_mm(&self) -> &[f32] {
        &self.heights_mm
    }

    /// Returns the count of currently active wave elements.
    #[must_use]
    pub fn active_wave_count(&self) -> usize {
        self.waves.iter().filter(|w| w.active).count()
    }

    /// Advances the `HH_Class_Water_80` simulation by `dt_s` seconds, updating the 400mm-snapped
    /// player anchor, spawning edge waves every `20.0` s, and evaluating all 1225 grid heights.
    pub fn step(&mut self, dt_s: f32, player_xz_mm: [f32; 2], in_drama_demo: bool) {
        if !self.anchor_initialized {
            self.anchor_xz_mm = player_xz_mm;
            self.anchor_initialized = true;
        }

        // `sh2pc.exe` `FUN_004d56a0:1562-1605`: spawn 3 edge waves every 20.0 s.
        if self.elapsed_s - self.last_spawn_s > LAKE_WATER_WAVE_INTERVAL_S {
            self.spawn_edge_wave_burst();
            self.last_spawn_s = self.elapsed_s;
        }

        // `sh2pc.exe` `FUN_004d56a0:1607-1669`: snap grid anchor in 400mm increments and shift
        // wave origins so waves remain world-locked as James rows across the lake.
        if in_drama_demo {
            self.anchor_xz_mm = player_xz_mm;
        } else {
            let dx = self.anchor_xz_mm[0] - player_xz_mm[0];
            let shift_x = if dx.abs() < LAKE_WATER_GRID_SPACING_MM {
                0
            } else if dx <= 0.0 {
                -1
            } else {
                1
            };
            let dz = self.anchor_xz_mm[1] - player_xz_mm[1];
            let shift_z = if dz.abs() < LAKE_WATER_GRID_SPACING_MM {
                0
            } else if dz <= 0.0 {
                -1
            } else {
                1
            };
            if shift_x != 0 {
                self.anchor_xz_mm[0] = player_xz_mm[0];
                self.shift_wave_origins(shift_x, 0);
            }
            if shift_z != 0 {
                self.anchor_xz_mm[1] = player_xz_mm[1];
                self.shift_wave_origins(0, shift_z);
            }
        }

        // Evaluate `WaveArea_Calculator` (`0x00268130`) across the 35×35 grid.
        self.heights_mm.fill(0.0);
        let pitch_sq = LAKE_WATER_GRID_SPACING_MM * LAKE_WATER_GRID_SPACING_MM;
        for wave in &self.waves {
            if !wave.active {
                continue;
            }
            let remaining = (1.0 - wave.time_s / wave.lost_time_s).max(0.0);
            let max_reach = wave.distance_mm * remaining;
            let wave_front = wave.velocity_mm_s * wave.time_s;
            let bound = max_reach.min(wave_front);
            if bound <= 1e-4 {
                continue;
            }
            for gz in 0..LAKE_WATER_GRID_NZ {
                let dz_g = wave.origin_gz - gz as i32;
                let dz_sq = pitch_sq * (dz_g * dz_g) as f32;
                let row_base = gz * LAKE_WATER_GRID_NX;
                for gx in 0..LAKE_WATER_GRID_NX {
                    let dx_g = wave.origin_gx - gx as i32;
                    let dist = (dz_sq + pitch_sq * (dx_g * dx_g) as f32).sqrt();
                    if dist <= bound {
                        let atten = 1.0 - dist / bound;
                        self.heights_mm[row_base + gx] += wave.eval_wave(dist, atten);
                    }
                }
            }
        }

        // Advance wave ages (`HH_Class_WaterCommon_WaveElement_Time_Count` `0x00268a00`).
        for wave in &mut self.waves {
            if wave.active {
                wave.time_s += dt_s;
                if wave.time_s > wave.lost_time_s {
                    wave.active = false;
                }
            }
        }
        self.elapsed_s += dt_s;
    }

    fn shift_wave_origins(&mut self, shift_x: i32, shift_z: i32) {
        let nx = LAKE_WATER_GRID_NX as i32;
        let nz = LAKE_WATER_GRID_NZ as i32;
        for wave in &mut self.waves {
            if !wave.active {
                continue;
            }
            let new_x = wave.origin_gx + shift_x;
            let new_z = wave.origin_gz + shift_z;
            if new_x < 0 || new_x >= nx || new_z < 0 || new_z >= nz {
                wave.active = false;
            } else {
                wave.origin_gx = new_x;
                wave.origin_gz = new_z;
            }
        }
    }

    fn spawn_edge_wave_burst(&mut self) {
        let skip_edge = self.rng.next_u32() & 3;
        let nx = LAKE_WATER_GRID_NX as i32;
        let nz = LAKE_WATER_GRID_NZ as i32;
        let edge_origins = [
            ((self.rng.next_u32() as i32) % nx, nz - 1),
            (nx - 1, (self.rng.next_u32() as i32) % nz),
            ((self.rng.next_u32() as i32) % nx, 0),
            (0, (self.rng.next_u32() as i32) % nz),
        ];
        for (edge_idx, &(ox, oz)) in edge_origins.iter().enumerate() {
            if edge_idx as u32 == skip_edge {
                continue;
            }
            let preset_idx = (self.rng.next_u32() as usize) % LAKE_WATER_WAVE_PRESETS.len();
            let (distance_mm, lost_time_s, amplitude_mm, omega_deg_s, velocity_mm_s) =
                LAKE_WATER_WAVE_PRESETS[preset_idx];
            let elem = ForestWaveElement {
                active: true,
                origin_gx: ox,
                origin_gz: oz,
                distance_mm,
                lost_time_s,
                time_s: 0.0,
                amplitude_mm,
                omega_rad_s: omega_deg_s * FOREST_WATER_DEG_TO_RAD,
                velocity_mm_s,
            };
            self.add_wave(elem);
        }
    }

    fn add_wave(&mut self, elem: ForestWaveElement) {
        if let Some(slot) = self.waves.iter_mut().find(|w| !w.active) {
            *slot = elem;
            return;
        }
        // `WaveElement_Oldest_Search` (`0x00268660`): replace the oldest active wave.
        if let Some(oldest) = self
            .waves
            .iter_mut()
            .max_by(|a, b| a.time_s.total_cmp(&b.time_s))
        {
            *oldest = elem;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_toluca_lake_water_visibility_and_cull_thresholds() {
        assert!(!TolucaLakeWaterSim::is_visible(0x03, -20_000.0, false));
        assert!(TolucaLakeWaterSim::is_visible(
            ROOM_TOWN_LAKE,
            -12_100.0,
            false
        ));
        assert!(!TolucaLakeWaterSim::is_visible(
            ROOM_TOWN_LAKE,
            -12_099.0,
            false
        ));
        // SH2:EE `kLakeWaterCullDistZ = -8000.0` extends visibility closer to the dock.
        assert!(TolucaLakeWaterSim::is_visible(
            ROOM_TOWN_LAKE,
            -8_000.0,
            true
        ));
        assert!(!TolucaLakeWaterSim::is_visible(
            ROOM_TOWN_LAKE,
            -7_999.0,
            true
        ));
    }

    #[test]
    fn golden_toluca_lake_water_spawns_waves_and_moves_grid_with_player() {
        let mut sim = TolucaLakeWaterSim::new();
        assert_eq!(sim.heights_mm().len(), LAKE_WATER_VERTEX_COUNT);

        // First step advances `elapsed_s` past `20.0`, second step triggers the 3-edge wave burst
        // (`sh2pc.exe` `FUN_004d56a0:1562`: `20.0 < elapsed_s - last_spawn_s`).
        sim.step(1.0 / 30.0, [-10_000.0, -30_000.0], false);
        sim.step(1.0 / 30.0, [-10_000.0, -30_000.0], false);
        assert_eq!(sim.active_wave_count(), 3);
        let origin = sim.grid_origin_mm(false);
        assert_eq!(origin, [-17_000.0, 3_550.0, -37_000.0]);
        assert_eq!(sim.grid_origin_mm(true)[1], 3_600.0);

        // After advancing 1 second, waves propagate into the grid producing non-zero heights.
        for _ in 0..30 {
            sim.step(1.0 / 30.0, [-10_000.0, -30_000.0], false);
        }
        assert!(
            sim.heights_mm().iter().any(|&h| h.abs() > 0.5),
            "Toluca Lake waves should displace grid vertices after 1s"
        );
    }
}
