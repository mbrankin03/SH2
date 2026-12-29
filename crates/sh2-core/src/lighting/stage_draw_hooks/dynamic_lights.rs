//! Dynamic per-stage directional lights from retail `sh2pc.exe` `Exec_PreDraw_OVfunc`:
//! - Angela's burning staircase (`ru21`, `0x00575670`) dual Verlet harmonic-oscillator fire lights
//! - Labyrinth (`ps89` `0x005835f0`, `ps93/173/177/181` `0x005817c0`, `ps137` `0x00580760`)
//! - Blue Creek Stairwell (`ap88`, `0x005966c0`)
//! - Town East Daytime (`cb*`, `0x0059eab0`)
//! - Otherworld Hotel 2F (`ru41/45/49/57`, `0x00575db0`)

use super::{
    DynamicDirectionalLightOverride, StageDrawHookState, StagePreDrawInput, StagePreDrawOutput,
    MAP_ID_RU21, MAP_ID_RU73,
};

/// Final Boss rooftop (`ru73`) camera Y threshold in PS2 mm (`sh2pc.exe` `0x0044073d`,
/// `0x006388c0 = -16000.0`). Cameras at `y <= -16000.0` (rooftop arena) use the darker storm
/// ambient (`0x007b1680`); cameras at `y > -16000.0` (stairwell below roof) use `0x007b1640`
/// and directional light 2 (`0x007b15f0`/`0x007b1600`).
pub const RU73_ROOFTOP_LIGHT_Y_THRESHOLD_MM: f32 = -16_000.0;

/// Final Boss rooftop (`ru73`, `cam_y <= -16000.0`) room ambient RGB (`sh2pc.exe` `0x00440755`,
/// `0x007b1680..0x007b1688` -> `DAT_00942a50..58`, vertex shader `c19`).
pub const RU73_ROOFTOP_AMBIENT_RGB: [f32; 3] = [0.55, 0.55, 0.55];

/// Final Boss rooftop (`ru73`, `cam_y <= -16000.0`) base color RGB (`sh2pc.exe` `0x00440759`,
/// `0x007b1650..0x007b1658` -> `DAT_00942a80..88`, vertex shader `c20`).
pub const RU73_ROOFTOP_BASE_COLOR_RGB: [f32; 3] = [22.4, 22.4, 22.4];

/// Final Boss rooftop (`ru73`, `cam_y <= -16000.0`) base ambient RGB (`sh2pc.exe` `0x0044077c`,
/// `0x007b1660..0x007b1668` -> `DAT_00942a70..78`, vertex shader `c21`).
pub const RU73_ROOFTOP_BASE_AMBIENT_RGB: [f32; 3] = [0.8, 0.8, 0.8];

/// Final Boss rooftop (`ru73`, `cam_y <= -16000.0`) vertex ambient RGB (`sh2pc.exe` `0x004407a9`,
/// `0x007b1670..0x007b1678` = `0x3eb6db6e` ≈ `0.35714287 = 1/2.8` -> `DAT_00942a60..68`,
/// vertex shader `c22`).
pub const RU73_ROOFTOP_VERTEX_AMBIENT_RGB: [f32; 3] = [
    f32::from_bits(0x3eb6_db6e),
    f32::from_bits(0x3eb6_db6e),
    f32::from_bits(0x3eb6_db6e),
];

/// Final Boss stairwell below roof (`ru73`, `cam_y > -16000.0`) room ambient RGB (`sh2pc.exe`
/// `0x00440814`, `0x007b1640..0x007b1648` -> `DAT_00942a50..58`, vertex shader `c19`).
pub const RU73_STAIRWELL_AMBIENT_RGB: [f32; 3] = [0.725, 0.725, 0.725];

/// Final Boss stairwell below roof (`ru73`, `cam_y > -16000.0`) base color RGB (`sh2pc.exe`
/// `0x00440818`, `0x007b1610..0x007b1618` -> `DAT_00942a80..88`, vertex shader `c20`).
pub const RU73_STAIRWELL_BASE_COLOR_RGB: [f32; 3] = [11.4, 11.4, 11.4];

/// Final Boss stairwell below roof (`ru73`, `cam_y > -16000.0`) base ambient RGB (`sh2pc.exe`
/// `0x0044083a`, `0x007b1620..0x007b1628` -> `DAT_00942a70..78`, vertex shader `c21`).
pub const RU73_STAIRWELL_BASE_AMBIENT_RGB: [f32; 3] = [2.745, 2.745, 2.745];

/// Final Boss stairwell below roof (`ru73`, `cam_y > -16000.0`) vertex ambient RGB (`sh2pc.exe`
/// `0x00440867`, `0x007b1630..0x007b1638` -> `DAT_00942a60..68`, vertex shader `c22`).
pub const RU73_STAIRWELL_VERTEX_AMBIENT_RGB: [f32; 3] = [0.05, 0.05, 0.05];

/// Final Boss stairwell below roof (`ru73`, `cam_y > -16000.0`) directional light 0/1 direction
/// (`sh2pc.exe` `0x004408c4`/`0x004408e6`, `0x007b15e0`).
pub const RU73_STAIRWELL_DIR_LIGHT_01_DIR: [f32; 3] = [1.0, 0.0, 0.0];

/// Final Boss stairwell below roof (`ru73`, `cam_y > -16000.0`) directional light 0/1 zeroed RGB
/// (`sh2pc.exe` `0x004408bf`/`0x004408e1`, zero-initialized `.bss` at `0x009329d8`).
pub const RU73_STAIRWELL_DIR_LIGHT_01_COLOR: [f32; 3] = [0.0, 0.0, 0.0];

/// Final Boss stairwell below roof (`ru73`, `cam_y > -16000.0`) directional light 2 direction
/// (`sh2pc.exe` `0x004408f7`, `0x007b15f0`).
pub const RU73_STAIRWELL_DIR_LIGHT_2_DIR: [f32; 3] = [0.017_77, 0.999_9, 0.023];

/// Final Boss stairwell below roof (`ru73`, `cam_y > -16000.0`) directional light 2 linear RGB
/// (`sh2pc.exe` `0x004408f2`, `0x007b1600`).
pub const RU73_STAIRWELL_DIR_LIGHT_2_COLOR: [f32; 3] = [1.7, 1.7, 1.7];

/// Verlet `dt^2` step scalar for `ru21` fire lights (`sh2pc.exe` `0x0070ae40 = 0x3a11a1f5`).
pub const RU21_VERLET_DT2: f32 = f32::from_bits(0x3a11_a1f5);

/// `ru21` fire light 1 equilibrium direction (`sh2pc.exe` `0x008c6ee0`).
const RU21_EQ_1: [f32; 3] = [-0.8, 0.2, 0.25];
/// `ru21` fire light 2 equilibrium direction (`sh2pc.exe` `0x008c6ef0`).
const RU21_EQ_2: [f32; 3] = [0.8, -0.1, 0.3];
/// `ru21` fire light 1 initial position (`sh2pc.exe` `0x008c6f00`).
const RU21_INIT_1: [f32; 3] = [-0.6, 0.35, -0.1];
/// `ru21` fire light 2 initial position (`sh2pc.exe` `0x008c6f10`).
const RU21_INIT_2: [f32; 3] = [0.55, 0.4, -0.05];
/// `ru21` fire light 1 spring stiffness per axis (`sh2pc.exe` `0x008c6f40`).
const RU21_K_1: [f32; 3] = [70.0, 40.5, 70.0];
/// `ru21` fire light 2 spring stiffness per axis (`sh2pc.exe` `0x008c6f50`).
const RU21_K_2: [f32; 3] = [85.0, 90.0, 40.0];

/// `ru21` fire directional light 1 RGB color (`sh2pc.exe` `0x008c6f60`, slot `1`).
pub const RU21_FIRE_LIGHT_1_COLOR: [f32; 3] = [0.6, 0.4, 0.3];
/// `ru21` fire directional light 2 RGB color (`sh2pc.exe` `0x008c6f70`, slot `2`).
pub const RU21_FIRE_LIGHT_2_COLOR: [f32; 3] = [0.5, 0.3, 0.1];

/// Labyrinth camera-tracking directional light RGB (`sh2pc.exe` `0x008d11b8`, `0x008d0590`, `0x008cee60`).
pub const LABYRINTH_TRACK_LIGHT_COLOR: [f32; 3] = [0.6, 0.6, 0.6];
/// Blue Creek Stairwell `ap88` camera-tracking directional light RGB (`sh2pc.exe` `0x008df118`).
pub const STAIRWELL_TRACK_LIGHT_COLOR: [f32; 3] = [0.3, 0.3, 0.3];

/// Blue Creek Stairwell `ap88` Pyramid Head fight / siren dynamic directional light direction
/// (`sh2pc.exe` `0x0059643f`, `0x008df350`, positive slot `+2`).
pub const STAIRWELL_PH_SIREN_LIGHT_DIR: [f32; 3] = [0.3, 0.9055, 0.3];

/// Blue Creek Stairwell `ap88` Pyramid Head fight / siren dynamic directional light RGB color
/// (`sh2pc.exe` `0x0059643f`, `0x008df360`, positive slot `+2`).
pub const STAIRWELL_PH_SIREN_LIGHT_COLOR: [f32; 3] = [2.2, 2.2, 2.4];

/// Town East (`cb*`) Daytime directional light 1 direction (`sh2pc.exe` `0x008e6e18`).
pub const TOWN_EAST_DAY_LIGHT_DIR: [f32; 3] = [-0.948391, 0.1168, 0.2948];
/// Town East (`cb*`) Daytime directional light 1 RGB color (`sh2pc.exe` `0x008e6e28`).
pub const TOWN_EAST_DAY_LIGHT_COLOR: [f32; 3] = [0.45, 0.45, 0.40];

/// Otherworld Hotel 2F (`ru41`/`ru45`/`ru49`/`ru57`) directional light 2 direction (`sh2pc.exe` `0x008c7aa4`).
pub const HOTEL2F_DYNAMIC_LIGHT_DIR: [f32; 3] = [0.1, 0.9, 0.1];
/// Otherworld Hotel 2F (`ru41`/`ru45`/`ru49`/`ru57`) directional light 2 RGB color (`sh2pc.exe` `0x008c7a94`).
pub const HOTEL2F_DYNAMIC_LIGHT_COLOR: [f32; 3] = [0.4, 0.4, 0.4];

/// Camera-tracking angular step numerator (`sh2pc.exe` `0x0069e7e8 = 0.1`).
const TRACK_STEP_NUM: f32 = 0.1;
/// Camera-tracking denominator bias (`sh2pc.exe` `0x006315bc = 2.0`).
const TRACK_DOT_BIAS: f32 = 2.0;
/// Camera-tracking minimum step deadzone (`sh2pc.exe` `0x006c10ac = 0.0333`).
const TRACK_STEP_DEADZONE: f32 = 0.0333;

/// Dual 2nd-order Verlet harmonic oscillator driving Angela's burning staircase (`ru21`)
/// flickering directional fire lights (`sh2pc.exe` `0x00575670`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ru21FireLightState {
    cur1: [f32; 3],
    prev1: [f32; 3],
    cur2: [f32; 3],
    prev2: [f32; 3],
}

impl Default for Ru21FireLightState {
    fn default() -> Self {
        Self::new()
    }
}

impl Ru21FireLightState {
    /// Initializes both oscillators to exact retail `sh2pc.exe` `.data` values (`0x008c6f00..38`).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            cur1: RU21_INIT_1,
            prev1: RU21_INIT_1,
            cur2: RU21_INIT_2,
            prev2: RU21_INIT_2,
        }
    }

    /// Advances both Verlet oscillators by one 30 Hz PS2 draw tick (`sh2pc.exe` `0x00575670`),
    /// returning normalized `(dir_light_1, dir_light_2)`.
    pub fn step(&mut self) -> ([f32; 3], [f32; 3]) {
        let mut next1 = [0.0f32; 3];
        let mut next2 = [0.0f32; 3];
        for i in 0..3 {
            next1[i] = 2.0 * self.cur1[i]
                - self.prev1[i]
                - (self.cur1[i] - RU21_EQ_1[i]) * RU21_K_1[i] * RU21_VERLET_DT2;
            next2[i] = 2.0 * self.cur2[i]
                - self.prev2[i]
                - (self.cur2[i] - RU21_EQ_2[i]) * RU21_K_2[i] * RU21_VERLET_DT2;
        }
        self.prev1 = self.cur1;
        self.cur1 = next1;
        self.prev2 = self.cur2;
        self.cur2 = next2;
        (normalize_or_unit(self.cur1), normalize_or_unit(self.cur2))
    }

    /// Returns the current normalized `(dir_light_1, dir_light_2)` without advancing state.
    #[must_use]
    pub fn directions(&self) -> ([f32; 3], [f32; 3]) {
        (normalize_or_unit(self.cur1), normalize_or_unit(self.cur2))
    }
}

/// Smooth camera-tracking directional light used by Labyrinth (`0x005835f0`, `0x005817c0`,
/// `0x00580760`) and Blue Creek Stairwell `ap88` (`0x005966c0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraTrackDirLightState {
    dir: [f32; 3],
    /// When `true` (Labyrinth), adds `+1.0` to Y before normalizing (`0x008d11d4 = 1.0`).
    /// When `false` (`ap88` Stairwell), normalizes directly (`0x00596835..5f`).
    add_downward_y_bias: bool,
}

impl CameraTrackDirLightState {
    /// Initializes direction to `[1.0, 0.0, 0.0]` (`sh2pc.exe` `0x008d11f8 = 1.0`).
    #[must_use]
    pub const fn new(add_downward_y_bias: bool) -> Self {
        Self {
            dir: [1.0, 0.0, 0.0],
            add_downward_y_bias,
        }
    }

    /// Advances one 30 Hz step toward `cam_forward` (`FUN_0047d8e0`), matching `0x00583675..0x00583768`.
    pub fn step(&mut self, cam_forward: [f32; 3]) -> [f32; 3] {
        let target = normalize_or_unit(cam_forward);
        let prev = self.dir;
        // `axis = normalize(cross(target, prev))`
        let axis = normalize_or_zero(cross(target, prev));
        // `tangent = cross(prev, axis)`
        let tangent = cross(prev, axis);
        let dot = prev[0] * target[0] + prev[1] * target[1] + prev[2] * target[2];
        let raw_step = TRACK_STEP_NUM / (dot + TRACK_DOT_BIAS);
        let step = if raw_step <= TRACK_STEP_DEADZONE {
            0.0
        } else {
            raw_step
        };
        let y_bias = if self.add_downward_y_bias { 1.0 } else { 0.0 };
        let next = [
            prev[0] + tangent[0] * step,
            prev[1] + tangent[1] * step + y_bias,
            prev[2] + tangent[2] * step,
        ];
        self.dir = normalize_or_unit(next);
        self.dir
    }

    /// Seeds the tracked direction directly (used on frame 0 before 30 Hz stepping).
    pub fn seed(&mut self, cam_forward: [f32; 3]) {
        self.dir = normalize_or_unit(cam_forward);
    }

    /// Returns the current tracked directional light vector.
    #[must_use]
    pub const fn direction(&self) -> [f32; 3] {
        self.dir
    }
}

/// Applies Labyrinth (`0x005835f0`, `0x005817c0`, `0x00580760`) dynamic directional light `PreDraw`.
pub(super) fn apply_labyrinth_predraw(
    state: &mut StageDrawHookState,
    input: &StagePreDrawInput,
    out: &mut StagePreDrawOutput,
) {
    let tracked = match input.packed_map_id {
        // `0x005835f0`: `ps89` (`0x000b_0059`)
        0x000b_0059 => Some(&mut state.lab_ps89),
        // `0x005817c0`: `ps93` (`0x5d`), `ps173` (`0xad`), `ps177` (`0xb1`), `ps181` (`0xb5`) (gameplay only)
        0x000b_005d | 0x000b_00ad | 0x000b_00b1 | 0x000b_00b5 if input.demo_id == 0 => {
            Some(&mut state.lab_main)
        }
        // `0x00580760`: `ps137` (`0x000b_0089`)
        0x000b_0089 => Some(&mut state.lab_ps137),
        _ => None,
    };
    if let Some(tracker) = tracked {
        for _ in 0..input.ticks_30hz {
            tracker.step(input.cam_forward);
        }
        // `sh2pc.exe` `0x00583776` (`ps89`), `0x00581969` (`ps93/173/177/181`), `0x005808e6` (`ps137`):
        // passes signed slot `-2` (`0xfffffffe`) to `FUN_0047b210`, setting `DemoLightWork[2] = -1`
        // (character-only via `sh2gfw_Get_ParallelDemoLight` `0x0017d580`; BG `Get_DemoOrPresetLight`
        // `0x0017e1e0` / `FUN_0047af10` `< 1` guard keeps preset BG light).
        out.dir_lights[2] = Some(DynamicDirectionalLightOverride {
            slot: 2,
            direction: tracker.direction(),
            color: LABYRINTH_TRACK_LIGHT_COLOR,
            character_only: true,
        });
    }
}

/// Applies Otherworld Hotel (`ru21` `0x00575670` & 2F `ru41/45/49/57` `0x00575db0`) `PreDraw`.
pub(super) fn apply_otherworld_hotel_predraw(
    state: &mut StageDrawHookState,
    input: &StagePreDrawInput,
    out: &mut StagePreDrawOutput,
) {
    if input.packed_map_id == MAP_ID_RU21 {
        for _ in 0..input.ticks_30hz {
            state.ru21_fire.step();
        }
        let (d1, d2) = state.ru21_fire.directions();
        out.dir_lights[1] = Some(DynamicDirectionalLightOverride {
            slot: 1,
            direction: d1,
            color: RU21_FIRE_LIGHT_1_COLOR,
            character_only: false,
        });
        out.dir_lights[2] = Some(DynamicDirectionalLightOverride {
            slot: 2,
            direction: d2,
            color: RU21_FIRE_LIGHT_2_COLOR,
            character_only: false,
        });
        return;
    }

    // `0x00440660..0x00440905`: Lakeview Hotel Final Boss Rooftop (`ru73`, `0x000d_0049`).
    // Guarded by `!flag(510)` (`0x01f7aa1c & 0x40000000` at `0x0044071b`).
    // Writes all four 16-byte `DrawEnvData` shader constant blocks (`FUN_0047b990:9114-9131` ->
    // `DAT_00942a50..8c`: `c19` ambient, `c20` base_color, `c21` base_ambient, `c22` vertex_ambient):
    // - Rooftop (`cam_y <= -16000.0`, `0x00440755`): `env->byte[7] = 1`, `c19 = 0x007b1680` (`0.55`),
    //   `c20 = 0x007b1650` (`22.4`), `c21 = 0x007b1660` (`0.8`), `c22 = 0x007b1670` (`0.35714287`).
    // - Stairwell (`cam_y > -16000.0`, `0x00440814`): `env->byte[7] = 0`, `c19 = 0x007b1640` (`0.725`),
    //   `c20 = 0x007b1610` (`11.4`), `c21 = 0x007b1620` (`2.745`), `c22 = 0x007b1630` (`0.05`),
    //   dir lights 0/1 zeroed via `0x007b15e0` / `.bss 0x009329d8`, dir light 2 set via `0x007b15f0` / `0x007b1600`.
    if input.packed_map_id == MAP_ID_RU73 {
        if !input.flag_ru73_lighting_suppressed {
            if input.cam_pos_mm[1] <= RU73_ROOFTOP_LIGHT_Y_THRESHOLD_MM {
                out.point_light_count_override = Some(1);
                out.ambient_override = Some(RU73_ROOFTOP_AMBIENT_RGB);
                out.base_color_override = Some(RU73_ROOFTOP_BASE_COLOR_RGB);
                out.base_ambient_override = Some(RU73_ROOFTOP_BASE_AMBIENT_RGB);
                out.vertex_ambient_override = Some(RU73_ROOFTOP_VERTEX_AMBIENT_RGB);
            } else {
                out.point_light_count_override = Some(0);
                out.ambient_override = Some(RU73_STAIRWELL_AMBIENT_RGB);
                out.base_color_override = Some(RU73_STAIRWELL_BASE_COLOR_RGB);
                out.base_ambient_override = Some(RU73_STAIRWELL_BASE_AMBIENT_RGB);
                out.vertex_ambient_override = Some(RU73_STAIRWELL_VERTEX_AMBIENT_RGB);
                out.dir_lights[0] = Some(DynamicDirectionalLightOverride {
                    slot: 0,
                    direction: RU73_STAIRWELL_DIR_LIGHT_01_DIR,
                    color: RU73_STAIRWELL_DIR_LIGHT_01_COLOR,
                    character_only: false,
                });
                out.dir_lights[1] = Some(DynamicDirectionalLightOverride {
                    slot: 1,
                    direction: RU73_STAIRWELL_DIR_LIGHT_01_DIR,
                    color: RU73_STAIRWELL_DIR_LIGHT_01_COLOR,
                    character_only: false,
                });
                out.dir_lights[2] = Some(DynamicDirectionalLightOverride {
                    slot: 2,
                    direction: RU73_STAIRWELL_DIR_LIGHT_2_DIR,
                    color: RU73_STAIRWELL_DIR_LIGHT_2_COLOR,
                    character_only: false,
                });
            }
        }
        return;
    }

    // `0x00575db0`: Otherworld Hotel 2F (`ru41` `0x29`, `ru45` `0x2d`, `ru49` `0x31`, `ru57` `0x39`)
    if input.demo_id == 0
        && matches!(
            input.packed_map_id,
            0x000d_0029 | 0x000d_002d | 0x000d_0031 | 0x000d_0039
        )
    {
        out.dir_lights[2] = Some(DynamicDirectionalLightOverride {
            slot: 2,
            direction: HOTEL2F_DYNAMIC_LIGHT_DIR,
            color: HOTEL2F_DYNAMIC_LIGHT_COLOR,
            character_only: false,
        });
    }
}

#[inline]
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn normalize_or_unit(v: [f32; 3]) -> [f32; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len_sq > 1e-12 {
        let inv = len_sq.sqrt().recip();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        [1.0, 0.0, 0.0]
    }
}

#[inline]
fn normalize_or_zero(v: [f32; 3]) -> [f32; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len_sq > 1e-12 {
        let inv = len_sq.sqrt().recip();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        [0.0, 0.0, 0.0]
    }
}
