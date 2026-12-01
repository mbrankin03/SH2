//! Flooded Lakeview Hotel Basement (`HH_Class_Water_10..15`), SH2:EE `WaterEnhancement.cpp`
//! room profiles, `HotelWater.cpp` flashlight-off overrides, and depth-buffer shoreline math (`SH2-104`).
//!
//! All constants, room bounding rectangles, UV scroll speeds, and specular equations are ported
//! 1:1 from:
//! - `SLUS_202.28` `Effect2/hh_class_water_10.c` (`0x0025efb0..0x0025fa00`, `_Area_Info_List` `0x0036f510`)
//! - `SLUS_202.28` `Effect2/hh_class_water_11.c` (`0x00260080..0x00260b60`, `_Area_Info_List` `0x0036f6a0`)
//! - `SLUS_202.28` `Effect2/hh_class_water_12.c` (`0x00261540..0x00262050`, `_Area_Info_List` `0x0036f860`)
//! - `SLUS_202.28` `Effect2/hh_class_water_13.c` (`0x00262a30..0x00263510`, `_Area_Info_List` `0x0036fa20`)
//! - `SLUS_202.28` `Effect2/hh_class_water_14.c` (`0x00263c80..0x00264760`, `_Area_Info_List` `0x0036fbf0`)
//! - `SLUS_202.28` `Effect2/hh_class_water_15.c` (`0x00265020..0x00265b00`, `_Area_Info_List` `0x0036fe10`)
//! - `Silent-Hill-2-Enhancements/Patches/WaterEnhancement.cpp` (`GetWaterConstantsByRoom`, `GetBaseUVOffset`)
//! - `Silent-Hill-2-Enhancements/Patches/HotelWater.cpp` (`RunHotelWater`)
//! - `Silent-Hill-2-Enhancements/Common/Settings.h` (`water_spec_*`, `water_uv_scroll_*`)

use glam::Vec3;

/// `Patches/Patches.h:161` — Forest / Cemetery Pond (`er05.map`, `HH_Class_Water_90`).
pub const ROOM_FOREST_CEMETERY: u32 = 0x03;
/// `Patches/Patches.h:162` — Town East along entrance road (forest stream).
pub const ROOM_TOWN_EAST: u32 = 0x04;
/// `Patches/Patches.h:172` — Toluca Lake (`ob01.map`, `HH_Class_Water_00`).
pub const ROOM_TOWN_LAKE: u32 = 0x0E;
/// `Patches/Patches.h:191` — Blue Creek Apartments Stairway (Pyramid Head boss fight).
pub const ROOM_APT_W_STAIRCASE_N: u32 = 0x21;
/// `Patches/Patches.h:256` — Historical Society / Strange Area 2B.
pub const ROOM_STRANGE_AREA_2_B: u32 = 0x63;
/// `Patches/Patches.h:279` — Labyrinth Bottom H.
pub const ROOM_LAB_BOTTOM_H: u32 = 0x7A;
/// `Patches/Patches.h:281` — Labyrinth Bottom G.
pub const ROOM_LAB_BOTTOM_G: u32 = 0x7C;
/// `Patches/Patches.h:283` — Labyrinth Bottom F.
pub const ROOM_LAB_BOTTOM_F: u32 = 0x7E;
/// `Patches/Patches.h:285` — Labyrinth Bottom E.
pub const ROOM_LAB_BOTTOM_E: u32 = 0x80;
/// `Patches/Patches.h:287` — Labyrinth Bottom C.
pub const ROOM_LAB_BOTTOM_C: u32 = 0x82;
/// `Patches/Patches.h:290` — Labyrinth Bottom I.
pub const ROOM_LAB_BOTTOM_I: u32 = 0x85;
/// `Patches/Patches.h:327` — Alternate Lakeview Hotel Employee Stairs (`HH_Class_Water_14`).
pub const ROOM_HTL_ALT_EMPLOYEE_STAIRS: u32 = 0xAB;
/// `Patches/Patches.h:338` — Alternate Lakeview Hotel Bar (`HH_Class_Water_11`).
pub const ROOM_HTL_ALT_BAR: u32 = 0xB6;
/// `Patches/Patches.h:339` — Alternate Lakeview Hotel Bar Kitchen (`HH_Class_Water_12`).
pub const ROOM_HTL_ALT_BAR_KITCHEN: u32 = 0xB7;
/// `Patches/Patches.h:340` — Alternate Lakeview Hotel Elevator (`HH_Class_Water_13`).
pub const ROOM_HTL_ALT_ELEVATOR: u32 = 0xB8;
/// `Patches/Patches.h:341` — Alternate Lakeview Hotel Employee Hallway BF (`HH_Class_Water_15`).
pub const ROOM_HTL_ALT_EMPLOYEE_HALL_BF: u32 = 0xB9;
/// `Patches/Patches.h:343` — Final Boss Room metal staircase (`HH_Class_Water_10`).
pub const ROOM_FINAL_BOSS_RM: u32 = 0xBB;

/// `Patches/Patches.h:139` — Leave ending letter cutscene in cemetery.
pub const CS_END_LEAVE_LETTER: u32 = 0x5A;
/// `Patches/Patches.h:146` — Rebirth ending epilogue on Toluca Lake.
pub const CS_END_REBIRTH_EPILOGUE: u32 = 0x61;

/// `WaterEnhancement.cpp:41` (`kWorldScale = 1.0f / 3000.0f`): world mm -> exterior water UV scale.
pub const WATER_WORLD_SCALE: f32 = 1.0 / 3000.0;

/// `WaterEnhancement.cpp:42` (`kLakeWaterCullDistZ = -8000.0f`): extended lake cull distance.
pub const LAKE_WATER_CULL_DIST_Z_MM: f32 = -8000.0;

/// `WaterEnhancement.cpp:545`: DuDv scroll timer frequency (`inGameTimerMs * 0.00005`).
pub const WATER_DUDV_TIME_FREQ_PER_MS: f64 = 0.00005;

/// Approved native depth-buffer shoreline fade distance in mm for exterior pond/lake/stream surfaces.
pub const WATER_SHORELINE_DEPTH_EXTERIOR_MM: f32 = 400.0;

/// Approved native depth-buffer shoreline fade distance in mm for shallow indoor/Hotel basement water.
pub const WATER_SHORELINE_DEPTH_INDOOR_MM: f32 = 150.0;

/// `SLUS_202.28` `hh_class_water_11..15.c` `cos_beta_min$66` (`0x0036f730`, `0x0036f8f0`,
/// `0x0036fab0`, `0x0036fc80`, `0x003700d8`): cosine cutoff `cos(7.5 deg) ≈ 0.991444` for indoor
/// water ripple specular highlight.
pub const INDOOR_WATER_COS_BETA_MIN: f32 = 0.991_444;

/// `Common/Settings.h:221` — `water_spec_mult_apt_staircase`.
pub const WATER_SPEC_MULT_APT_STAIRCASE: f32 = 0.035;
/// `Common/Settings.h:222` — `water_spec_mult_cemetery`.
pub const WATER_SPEC_MULT_CEMETERY: f32 = 0.1;
/// `WaterEnhancement.cpp:439` — `CS_END_LEAVE_LETTER` override for cemetery caustics multiplier.
pub const WATER_SPEC_MULT_CEMETERY_LEAVE: f32 = 0.05;
/// `Common/Settings.h:223` — `water_spec_mult_hotel`.
pub const WATER_SPEC_MULT_HOTEL: f32 = 0.05;
/// `Common/Settings.h:224` — `water_spec_mult_labyrinth`.
pub const WATER_SPEC_MULT_LABYRINTH: f32 = 0.017;
/// `Common/Settings.h:225` — `water_spec_mult_lake`.
pub const WATER_SPEC_MULT_LAKE: f32 = 0.07;
/// `Common/Settings.h:226` — `water_spec_mult_strange_area`.
pub const WATER_SPEC_MULT_STRANGE_AREA: f32 = 0.017;
/// `Common/Settings.h:227` — `water_spec_mult_town_east`.
pub const WATER_SPEC_MULT_TOWN_EAST: f32 = 0.07;

/// `Common/Settings.h:228` — `water_spec_uv_mult_cemetery`.
pub const WATER_SPEC_UV_MULT_CEMETERY: f32 = 0.85;
/// `Common/Settings.h:229` — `water_spec_uv_mult_hotel`.
pub const WATER_SPEC_UV_MULT_HOTEL: f32 = 0.45;
/// `Common/Settings.h:230` — `water_spec_uv_mult_lake`.
pub const WATER_SPEC_UV_MULT_LAKE: f32 = 1.0;
/// `Common/Settings.h:231` — `water_spec_uv_mult_town_east`.
pub const WATER_SPEC_UV_MULT_TOWN_EAST: f32 = 1.0;

/// `Common/Settings.h:232` — `water_uv_scroll_u_speed_cemetery`.
pub const WATER_UV_SCROLL_U_CEMETERY: f64 = -0.01;
/// `Common/Settings.h:235` — `water_uv_scroll_v_speed_cemetery`.
pub const WATER_UV_SCROLL_V_CEMETERY: f64 = 0.03;
/// `Common/Settings.h:233` — `water_uv_scroll_u_speed_lake`.
pub const WATER_UV_SCROLL_U_LAKE: f64 = -0.04;
/// `Common/Settings.h:236` — `water_uv_scroll_v_speed_lake`.
pub const WATER_UV_SCROLL_V_LAKE: f64 = 0.02;
/// `Common/Settings.h:234` — `water_uv_scroll_u_speed_lake_rebirth`.
pub const WATER_UV_SCROLL_U_LAKE_REBIRTH: f64 = -0.03;
/// `Common/Settings.h:237` — `water_uv_scroll_v_speed_lake_rebirth`.
pub const WATER_UV_SCROLL_V_LAKE_REBIRTH: f64 = 0.03;

/// Per-room DuDv refraction, caustics, and shoreline profile (`WaterEnhancement.cpp:427-491`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterRoomProfile {
    /// Room ID (`Patches/Patches.h`).
    pub room_id: u32,
    /// `dudvScale` (`WATER_DUDV_SCALE_PS_CB_SLOT = c4`): `0.005` exterior, `0.01` indoor.
    pub dudv_scale: f32,
    /// `dudvSpecScale` (`WATER_DUDV_SPEC_SCALE_PS_CB_SLOT = c5`): `0.04` default, `0.009` Hotel.
    pub dudv_spec_scale: f32,
    /// `specMult` (`WATER_SPEC_MULT_PS_CB_SLOT = c6`): additive caustics intensity multiplier.
    pub spec_mult: f32,
    /// `specUvMult` (`WATER_UVMUL_VS_CB_SLOT = c91`): caustics UV tiling multiplier.
    pub spec_uv_mult: f32,
    /// Native depth-buffer shoreline alpha fade depth in PS2 world mm (`400.0` exterior / `150.0` indoor).
    pub shoreline_depth_mm: f32,
    /// `true` for exterior pond/lake/stream rooms (`R_FOREST_CEMETERY`, `R_TOWN_LAKE`, `R_TOWN_EAST`).
    pub is_exterior: bool,
}

/// Returns the exact SH2:EE [`WaterRoomProfile`] for any of the 14 water rooms in
/// `WaterEnhancement.cpp:427-491` (`GetWaterConstantsByRoom`).
#[must_use]
pub fn water_room_profile(room_id: u32, cutscene_id: u32) -> Option<WaterRoomProfile> {
    let default_dudv_scale = 0.01;
    let default_dudv_spec_scale = 0.04;
    let default_spec_uv_mult = 2.0;

    match room_id {
        ROOM_FOREST_CEMETERY => Some(WaterRoomProfile {
            room_id,
            dudv_scale: 0.005,
            dudv_spec_scale: default_dudv_spec_scale,
            spec_mult: if cutscene_id == CS_END_LEAVE_LETTER {
                WATER_SPEC_MULT_CEMETERY_LEAVE
            } else {
                WATER_SPEC_MULT_CEMETERY
            },
            spec_uv_mult: WATER_SPEC_UV_MULT_CEMETERY,
            shoreline_depth_mm: WATER_SHORELINE_DEPTH_EXTERIOR_MM,
            is_exterior: true,
        }),
        ROOM_TOWN_LAKE => Some(WaterRoomProfile {
            room_id,
            dudv_scale: 0.005,
            dudv_spec_scale: default_dudv_spec_scale,
            spec_mult: WATER_SPEC_MULT_LAKE,
            spec_uv_mult: WATER_SPEC_UV_MULT_LAKE,
            shoreline_depth_mm: WATER_SHORELINE_DEPTH_EXTERIOR_MM,
            is_exterior: true,
        }),
        ROOM_TOWN_EAST => Some(WaterRoomProfile {
            room_id,
            dudv_scale: 0.005,
            dudv_spec_scale: default_dudv_spec_scale,
            spec_mult: WATER_SPEC_MULT_TOWN_EAST,
            spec_uv_mult: WATER_SPEC_UV_MULT_TOWN_EAST,
            shoreline_depth_mm: WATER_SHORELINE_DEPTH_EXTERIOR_MM,
            is_exterior: true,
        }),
        ROOM_APT_W_STAIRCASE_N => Some(WaterRoomProfile {
            room_id,
            dudv_scale: default_dudv_scale,
            dudv_spec_scale: default_dudv_spec_scale,
            spec_mult: WATER_SPEC_MULT_APT_STAIRCASE,
            spec_uv_mult: default_spec_uv_mult,
            shoreline_depth_mm: WATER_SHORELINE_DEPTH_INDOOR_MM,
            is_exterior: false,
        }),
        ROOM_STRANGE_AREA_2_B => Some(WaterRoomProfile {
            room_id,
            dudv_scale: default_dudv_scale,
            dudv_spec_scale: default_dudv_spec_scale,
            spec_mult: WATER_SPEC_MULT_STRANGE_AREA,
            spec_uv_mult: default_spec_uv_mult,
            shoreline_depth_mm: WATER_SHORELINE_DEPTH_INDOOR_MM,
            is_exterior: false,
        }),
        ROOM_LAB_BOTTOM_C | ROOM_LAB_BOTTOM_E | ROOM_LAB_BOTTOM_F | ROOM_LAB_BOTTOM_G
        | ROOM_LAB_BOTTOM_H | ROOM_LAB_BOTTOM_I => Some(WaterRoomProfile {
            room_id,
            dudv_scale: default_dudv_scale,
            dudv_spec_scale: default_dudv_spec_scale,
            spec_mult: WATER_SPEC_MULT_LABYRINTH,
            spec_uv_mult: default_spec_uv_mult,
            shoreline_depth_mm: WATER_SHORELINE_DEPTH_INDOOR_MM,
            is_exterior: false,
        }),
        ROOM_HTL_ALT_EMPLOYEE_STAIRS
        | ROOM_HTL_ALT_BAR
        | ROOM_HTL_ALT_BAR_KITCHEN
        | ROOM_HTL_ALT_ELEVATOR
        | ROOM_HTL_ALT_EMPLOYEE_HALL_BF
        | ROOM_FINAL_BOSS_RM => Some(WaterRoomProfile {
            room_id,
            dudv_scale: default_dudv_scale,
            dudv_spec_scale: WATER_SPEC_UV_MULT_HOTEL * 0.02,
            spec_mult: WATER_SPEC_MULT_HOTEL,
            spec_uv_mult: WATER_SPEC_UV_MULT_HOTEL,
            shoreline_depth_mm: WATER_SHORELINE_DEPTH_INDOOR_MM,
            is_exterior: false,
        }),
        _ => None,
    }
}

/// Computes `GetFracPart(f) = f - floor(f)` (`WaterEnhancement.cpp:345-347`).
#[inline]
#[must_use]
pub fn frac_part(f: f64) -> f64 {
    f - f.floor()
}

/// Computes the DuDv UV scroll addition `frac(in_game_timer_ms * 0.00005)` (`WaterEnhancement.cpp:545`).
#[inline]
#[must_use]
pub fn water_dudv_uv_addition(in_game_timer_ms: i64) -> f32 {
    frac_part((in_game_timer_ms as f64) * WATER_DUDV_TIME_FREQ_PER_MS) as f32
}

/// Computes the exact exterior water base UV offset (`WaterEnhancement.cpp:503-524` `GetBaseUVOffset`).
///
/// For `R_TOWN_LAKE` outside `CS_END_REBIRTH_EPILOGUE`, adds `world_origin_xz * kWorldScale`
/// (`transform.m[3][0] / 3000.0`, `transform.m[3][2] / 3000.0`).
#[must_use]
pub fn water_base_uv_offset(
    room_id: u32,
    cutscene_id: u32,
    in_game_timer_ms: i64,
    world_origin_xz: [f32; 2],
) -> [f32; 2] {
    if room_id != ROOM_FOREST_CEMETERY && room_id != ROOM_TOWN_LAKE {
        return [0.0, 0.0];
    }

    let (speed_u, speed_v) = if room_id == ROOM_FOREST_CEMETERY {
        (WATER_UV_SCROLL_U_CEMETERY, WATER_UV_SCROLL_V_CEMETERY)
    } else if cutscene_id == CS_END_REBIRTH_EPILOGUE {
        (
            WATER_UV_SCROLL_U_LAKE_REBIRTH,
            WATER_UV_SCROLL_V_LAKE_REBIRTH,
        )
    } else {
        (WATER_UV_SCROLL_U_LAKE, WATER_UV_SCROLL_V_LAKE)
    };

    let t = (in_game_timer_ms as f64) * WATER_DUDV_TIME_FREQ_PER_MS;
    let mut u = (frac_part(t * speed_u) * 20.0) as f32;
    let mut v = (frac_part(t * speed_v) * 20.0) as f32;

    if room_id == ROOM_TOWN_LAKE && cutscene_id != CS_END_REBIRTH_EPILOGUE {
        u += world_origin_xz[0] * WATER_WORLD_SCALE;
        v += world_origin_xz[1] * WATER_WORLD_SCALE;
    }

    [u, v]
}

/// SH2:EE `HotelWater.cpp` flashlight-off water color, opacity, specular, and UV overrides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HotelWaterOverride {
    /// Flashlight-off water vertex RGB in PS2 `0..255` (or `300.0` boosted) units, if overridden.
    pub ambient_off_rgb: Option<[f32; 3]>,
    /// Flashlight-off water vertex alpha in PS2 `0..255` units, if overridden.
    pub ambient_off_alpha: Option<f32>,
    /// Ripple specular RGB in PS2 `0..255` units, if overridden.
    pub specular_rgb: Option<[f32; 3]>,
    /// Z UV stretch factor (`1.75` for Employee Hall BF when `!WaterEnhancedRender`, else `1.0`).
    pub z_uv_stretch: f32,
}

/// Returns the exact SH2:EE `HotelWater.cpp` (`RunHotelWater`, lines 131–216) override for `room_id`.
#[must_use]
pub fn hotel_water_override(
    room_id: u32,
    water_enhanced_render: bool,
) -> Option<HotelWaterOverride> {
    match room_id {
        // `HotelWater.cpp:138-145` — Alternate Hotel Kitchen Water
        ROOM_HTL_ALT_BAR_KITCHEN => Some(HotelWaterOverride {
            ambient_off_rgb: Some([150.0, 150.0, 150.0]),
            ambient_off_alpha: None,
            specular_rgb: Some([255.0, 255.0, 255.0]),
            z_uv_stretch: 1.0,
        }),
        // `HotelWater.cpp:148-155` — Staircase After Angela Fire Cutscene Water
        ROOM_HTL_ALT_EMPLOYEE_STAIRS => Some(HotelWaterOverride {
            ambient_off_rgb: Some([300.0, 300.0, 300.0]),
            ambient_off_alpha: None,
            specular_rgb: Some([64.0, 64.0, 64.0]),
            z_uv_stretch: 1.0,
        }),
        // `HotelWater.cpp:158-159` — Blue Creek Apartments Stairway (Pyramid Head Boss Fight)
        ROOM_APT_W_STAIRCASE_N => Some(HotelWaterOverride {
            ambient_off_rgb: None,
            ambient_off_alpha: Some(128.0),
            specular_rgb: None,
            z_uv_stretch: 1.0,
        }),
        // `HotelWater.cpp:166-191` — Strange Area 2 and Labyrinth
        ROOM_STRANGE_AREA_2_B
        | ROOM_LAB_BOTTOM_H
        | ROOM_LAB_BOTTOM_G
        | ROOM_LAB_BOTTOM_F
        | ROOM_LAB_BOTTOM_E
        | ROOM_LAB_BOTTOM_C
        | ROOM_LAB_BOTTOM_I => Some(HotelWaterOverride {
            ambient_off_rgb: Some([19.0, 19.0, 19.0]),
            ambient_off_alpha: Some(128.0),
            specular_rgb: None,
            z_uv_stretch: 1.0,
        }),
        // `HotelWater.cpp:194-216` + `131-135` — Alternate Hotel Bar, Elevator, Employee Hall BF, Final Boss
        ROOM_HTL_ALT_BAR | ROOM_HTL_ALT_ELEVATOR | ROOM_FINAL_BOSS_RM => Some(HotelWaterOverride {
            ambient_off_rgb: Some([100.0, 100.0, 100.0]),
            ambient_off_alpha: Some(255.0),
            specular_rgb: None,
            z_uv_stretch: 1.0,
        }),
        ROOM_HTL_ALT_EMPLOYEE_HALL_BF => Some(HotelWaterOverride {
            ambient_off_rgb: Some([100.0, 100.0, 100.0]),
            ambient_off_alpha: Some(255.0),
            specular_rgb: None,
            z_uv_stretch: if water_enhanced_render { 1.0 } else { 1.75 },
        }),
        _ => None,
    }
}

/// Single rectangular water grid area from `SLUS_202.28` `_Area_Info_List` (`0x90`-byte entry).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndoorWaterAreaRect {
    /// World-space minimum corner `(x, y, z)` in PS2 mm (`_Area_Info_List + 0x00`).
    pub origin_mm: [f32; 3],
    /// World-space horizontal extent `(size_x, size_z)` in PS2 mm (`_Area_Info_List + 0x10/+0x18`).
    pub size_xz_mm: [f32; 2],
    /// Grid cell spacing in PS2 mm (`_Area_Info_List + 0x1C`: `100.0` for Hotel, `200.0` for Final Boss).
    pub pitch_mm: f32,
    /// Grid vertex count along X (`_Area_Info_List + 0x20`).
    pub nx: u32,
    /// Grid vertex count along Z (`_Area_Info_List + 0x24`).
    pub nz: u32,
}

/// Complete PS2 `SLUS_202.28` indoor water room specification (`HH_Class_Water_10..15`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndoorWaterRoomSpec {
    /// Room ID (`Patches/Patches.h`).
    pub room_id: u32,
    /// One or more rectangular water sub-grids (`_Area_Info_List`).
    pub areas: &'static [IndoorWaterAreaRect],
    /// `Light_Base` RGB multiplier in PS2 `0..255` units (`[16.0, 16.0, 16.0]`).
    pub light_base_rgb: [f32; 3],
    /// `Amb_Base` RGB multiplier in PS2 `0..255` units (`[64.0, 64.0, 64.0]`).
    pub amb_base_rgb: [f32; 3],
    /// `Ambient_Color2` flashlight-off fallback RGBA (`[19.0, 19.0, 19.0, 255.0]`).
    pub ambient_off_rgba: [f32; 4],
    /// `SpecularRgba` ripple specular tint (`[255.0, 255.0, 255.0, 64.0]`).
    pub specular_rgba: [f32; 4],
    /// `amb_alpha` (`32.0` default; `128.0` for Employee Stairs `Water_14` `0x0036fcf0`).
    pub amb_alpha: f32,
    /// `light_alpha` (`128.0`).
    pub light_alpha: f32,
    /// `(sx, ty)` UV tile scale denominators (`2.5` for Hotel `Water_11..15`, `7.0` for Final Boss `Water_10`).
    pub uv_scale_st: [f32; 2],
    /// `degree` UV scroll angular speed in deg/s (`40.0` for Hotel, `10.0` for Final Boss).
    pub uv_degree: f32,
    /// `base_move` UV scroll amplitude in texels over `512.0` (`8.0` for Hotel, `128.0` for Final Boss).
    pub uv_base_move: f32,
}

/// `SLUS_202.28` `Effect2/hh_class_water_10.c` `_Area_Info_List` (`0x0036f510`) — Final Boss Room (`0xBB`).
pub const WATER_10_AREAS: [IndoorWaterAreaRect; 1] = [IndoorWaterAreaRect {
    origin_mm: [58_000.0, 160.0, 56_000.0],
    size_xz_mm: [4_200.0, 8_200.0],
    pitch_mm: 200.0,
    nx: 21,
    nz: 41,
}];

/// `SLUS_202.28` `Effect2/hh_class_water_11.c` `_Area_Info_List` (`0x0036f6a0`) — Hotel Alt Bar (`0xB6`).
pub const WATER_11_AREAS: [IndoorWaterAreaRect; 1] = [IndoorWaterAreaRect {
    origin_mm: [-21_200.0, -280.0, -22_000.0],
    size_xz_mm: [2_500.0, 3_700.0],
    pitch_mm: 100.0,
    nx: 25,
    nz: 37,
}];

/// `SLUS_202.28` `Effect2/hh_class_water_12.c` `_Area_Info_List` (`0x0036f860`) — Hotel Alt Kitchen (`0xB7`).
pub const WATER_12_AREAS: [IndoorWaterAreaRect; 1] = [IndoorWaterAreaRect {
    origin_mm: [-60_800.0, -310.0, -21_200.0],
    size_xz_mm: [1_700.0, 2_900.0],
    pitch_mm: 100.0,
    nx: 17,
    nz: 29,
}];

/// `SLUS_202.28` `Effect2/hh_class_water_13.c` `_Area_Info_List` (`0x0036fa20`) — Hotel Alt Elevator (`0xB8`).
pub const WATER_13_AREAS: [IndoorWaterAreaRect; 1] = [IndoorWaterAreaRect {
    origin_mm: [-101_200.0, -320.0, -20_600.0],
    size_xz_mm: [2_900.0, 1_300.0],
    pitch_mm: 100.0,
    nx: 29,
    nz: 13,
}];

/// `SLUS_202.28` `Effect2/hh_class_water_14.c` `_Area_Info_List` (`0x0036fbf0`) — Hotel Alt Employee Stairs (`0xAB`).
pub const WATER_14_AREAS: [IndoorWaterAreaRect; 1] = [IndoorWaterAreaRect {
    origin_mm: [-18_800.0, -360.0, -57_200.0],
    size_xz_mm: [4_200.0, 1_500.0],
    pitch_mm: 100.0,
    nx: 42,
    nz: 15,
}];

/// `SLUS_202.28` `Effect2/hh_class_water_15.c` `_Area_Info_List` (`0x0036fe10`) — Hotel Alt Employee Hall BF (`0xB9`, 4 rects).
pub const WATER_15_AREAS: [IndoorWaterAreaRect; 4] = [
    IndoorWaterAreaRect {
        origin_mm: [-63_200.0, -350.0, -64_800.0],
        size_xz_mm: [2_900.0, 900.0],
        pitch_mm: 100.0,
        nx: 29,
        nz: 9,
    },
    IndoorWaterAreaRect {
        origin_mm: [-60_400.0, -350.0, -64_800.0],
        size_xz_mm: [900.0, 5_300.0],
        pitch_mm: 100.0,
        nx: 9,
        nz: 53,
    },
    IndoorWaterAreaRect {
        origin_mm: [-62_400.0, -350.0, -62_800.0],
        size_xz_mm: [2_100.0, 1_300.0],
        pitch_mm: 100.0,
        nx: 21,
        nz: 13,
    },
    IndoorWaterAreaRect {
        origin_mm: [-59_600.0, -350.0, -63_600.0],
        size_xz_mm: [1_700.0, 800.0],
        pitch_mm: 100.0,
        nx: 17,
        nz: 8,
    },
];

/// Complete room spec for `HH_Class_Water_10` (`0x0025fa00`, `R_FINAL_BOSS_RM` `0xBB`).
pub const WATER_10_FINAL_BOSS: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_FINAL_BOSS_RM,
    areas: &WATER_10_AREAS,
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [7.0, 7.0],
    uv_degree: 10.0,
    uv_base_move: 128.0,
};

/// Complete room spec for `HH_Class_Water_11` (`0x00260b60`, `R_HTL_ALT_BAR` `0xB6`).
pub const WATER_11_HOTEL_BAR: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_BAR,
    areas: &WATER_11_AREAS,
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_base_move: 8.0,
};

/// Complete room spec for `HH_Class_Water_12` (`0x00262050`, `R_HTL_ALT_BAR_KITCHEN` `0xB7`).
pub const WATER_12_HOTEL_KITCHEN: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_BAR_KITCHEN,
    areas: &WATER_12_AREAS,
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_base_move: 8.0,
};

/// Complete room spec for `HH_Class_Water_13` (`0x00263510`, `R_HTL_ALT_ELEVATOR` `0xB8`).
pub const WATER_13_HOTEL_ELEVATOR: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_ELEVATOR,
    areas: &WATER_13_AREAS,
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_base_move: 8.0,
};

/// Complete room spec for `HH_Class_Water_14` (`0x00264760`, `R_HTL_ALT_EMPLOYEE_STAIRS` `0xAB`).
pub const WATER_14_HOTEL_STAIRS: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_EMPLOYEE_STAIRS,
    areas: &WATER_14_AREAS,
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    amb_alpha: 128.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_base_move: 8.0,
};

/// Complete room spec for `HH_Class_Water_15` (`0x00265b00`, `R_HTL_ALT_EMPLOYEE_HALL_BF` `0xB9`).
pub const WATER_15_HOTEL_HALL_BF: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_EMPLOYEE_HALL_BF,
    areas: &WATER_15_AREAS,
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_base_move: 8.0,
};

/// Looks up the exact PS2 `HH_Class_Water_10..15` room specification for `room_id`.
#[must_use]
pub const fn indoor_water_spec_for_room(room_id: u32) -> Option<&'static IndoorWaterRoomSpec> {
    match room_id {
        ROOM_FINAL_BOSS_RM => Some(&WATER_10_FINAL_BOSS),
        ROOM_HTL_ALT_BAR => Some(&WATER_11_HOTEL_BAR),
        ROOM_HTL_ALT_BAR_KITCHEN => Some(&WATER_12_HOTEL_KITCHEN),
        ROOM_HTL_ALT_ELEVATOR => Some(&WATER_13_HOTEL_ELEVATOR),
        ROOM_HTL_ALT_EMPLOYEE_STAIRS => Some(&WATER_14_HOTEL_STAIRS),
        ROOM_HTL_ALT_EMPLOYEE_HALL_BF => Some(&WATER_15_HOTEL_HALL_BF),
        _ => None,
    }
}

/// Evaluates `SLUS_202.28` `hh_class_water_11..15.c` `Specular_Calculator` (`0x00260080`,
/// `0x00261540`, `0x00262a30`, `0x00263c80`, `0x00265020`).
///
/// Reflects `light_dir` across `normal` using `|dot(L, N)| * 2 * N - L`, takes `|dot(R, V)|`,
/// and linearly ramps from `0.0` at `cos_beta_min = 0.991444` to `1.0` at `1.0`.
#[must_use]
pub fn indoor_water_specular(view_dir: Vec3, light_dir: Vec3, normal: Vec3) -> f32 {
    let n_dot_l = light_dir.dot(normal).abs();
    let reflected = (normal * (2.0 * n_dot_l) - light_dir).normalize_or_zero();
    let cos_v = reflected.dot(view_dir).abs();
    if cos_v < INDOOR_WATER_COS_BETA_MIN {
        0.0
    } else {
        (1.0 - (1.0 - cos_v) / (1.0 - INDOOR_WATER_COS_BETA_MIN)).clamp(0.0, 1.0)
    }
}

/// Evaluates the native depth-buffer shoreline alpha fade factor (`SH2-104`):
/// `smoothstep(0.0, shoreline_depth_mm, scene_linear_z - water_linear_z)`.
#[must_use]
pub fn shoreline_alpha_factor(
    scene_linear_z: f32,
    water_linear_z: f32,
    shoreline_depth_mm: f32,
) -> f32 {
    if shoreline_depth_mm <= 0.0 {
        return 1.0;
    }
    let depth_diff = scene_linear_z - water_linear_z;
    let t = (depth_diff / shoreline_depth_mm).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_all_14_water_room_profiles_match_water_enhancement_cpp() {
        let rooms = [
            (ROOM_FOREST_CEMETERY, 0.005, 0.04, 0.1, 0.85, 400.0, true),
            (ROOM_TOWN_LAKE, 0.005, 0.04, 0.07, 1.0, 400.0, true),
            (ROOM_TOWN_EAST, 0.005, 0.04, 0.07, 1.0, 400.0, true),
            (ROOM_APT_W_STAIRCASE_N, 0.01, 0.04, 0.035, 2.0, 150.0, false),
            (ROOM_STRANGE_AREA_2_B, 0.01, 0.04, 0.017, 2.0, 150.0, false),
            (ROOM_LAB_BOTTOM_C, 0.01, 0.04, 0.017, 2.0, 150.0, false),
            (ROOM_LAB_BOTTOM_E, 0.01, 0.04, 0.017, 2.0, 150.0, false),
            (ROOM_LAB_BOTTOM_F, 0.01, 0.04, 0.017, 2.0, 150.0, false),
            (ROOM_LAB_BOTTOM_G, 0.01, 0.04, 0.017, 2.0, 150.0, false),
            (ROOM_LAB_BOTTOM_H, 0.01, 0.04, 0.017, 2.0, 150.0, false),
            (ROOM_LAB_BOTTOM_I, 0.01, 0.04, 0.017, 2.0, 150.0, false),
            (
                ROOM_HTL_ALT_EMPLOYEE_STAIRS,
                0.01,
                0.009,
                0.05,
                0.45,
                150.0,
                false,
            ),
            (ROOM_HTL_ALT_BAR, 0.01, 0.009, 0.05, 0.45, 150.0, false),
            (
                ROOM_HTL_ALT_BAR_KITCHEN,
                0.01,
                0.009,
                0.05,
                0.45,
                150.0,
                false,
            ),
            (ROOM_HTL_ALT_ELEVATOR, 0.01, 0.009, 0.05, 0.45, 150.0, false),
            (
                ROOM_HTL_ALT_EMPLOYEE_HALL_BF,
                0.01,
                0.009,
                0.05,
                0.45,
                150.0,
                false,
            ),
            (ROOM_FINAL_BOSS_RM, 0.01, 0.009, 0.05, 0.45, 150.0, false),
        ];

        for (room_id, dudv, dudv_spec, spec, spec_uv, shore, is_ext) in rooms {
            let p = water_room_profile(room_id, 0).expect("room must have profile");
            assert!((p.dudv_scale - dudv).abs() < 1e-6, "room {room_id:#x}");
            assert!(
                (p.dudv_spec_scale - dudv_spec).abs() < 1e-6,
                "room {room_id:#x}"
            );
            assert!((p.spec_mult - spec).abs() < 1e-6, "room {room_id:#x}");
            assert!((p.spec_uv_mult - spec_uv).abs() < 1e-6, "room {room_id:#x}");
            assert!(
                (p.shoreline_depth_mm - shore).abs() < 1e-6,
                "room {room_id:#x}"
            );
            assert_eq!(p.is_exterior, is_ext, "room {room_id:#x}");
        }

        // Leave ending cemetery cutscene override (`WaterEnhancement.cpp:439`)
        let leave = water_room_profile(ROOM_FOREST_CEMETERY, CS_END_LEAVE_LETTER).unwrap();
        assert!((leave.spec_mult - 0.05).abs() < 1e-6);

        // Non-water room returns None
        assert!(water_room_profile(0x01, 0).is_none());
    }

    #[test]
    fn golden_get_base_uv_offset_and_dudv_scroll() {
        // At t = 10_000 ms -> t_scaled = 0.5
        // Cemetery: frac(0.5 * -0.01) * 20 = frac(-0.005) * 20 = 0.995 * 20 = 19.9
        //           frac(0.5 * 0.03) * 20 = 0.015 * 20 = 0.3
        let cem = water_base_uv_offset(ROOM_FOREST_CEMETERY, 0, 10_000, [9999.0, 9999.0]);
        assert!((cem[0] - 19.9).abs() < 1e-4, "cem.u={}", cem[0]);
        assert!((cem[1] - 0.3).abs() < 1e-4, "cem.v={}", cem[1]);

        // Lake (gameplay): adds world_origin_xz * (1/3000)
        // t_scaled = 0.5 -> frac(-0.02)*20 = 19.6, frac(0.01)*20 = 0.2
        // + (3000/3000, -6000/3000) = (+1.0, -2.0) -> (20.6, -1.8)
        let lake = water_base_uv_offset(ROOM_TOWN_LAKE, 0, 10_000, [3000.0, -6000.0]);
        assert!((lake[0] - 20.6).abs() < 1e-4, "lake.u={}", lake[0]);
        assert!((lake[1] - -1.8).abs() < 1e-4, "lake.v={}", lake[1]);

        // Lake (Rebirth epilogue): ignores world_origin_xz, uses rebirth speeds (-0.03, 0.03)
        let rebirth = water_base_uv_offset(
            ROOM_TOWN_LAKE,
            CS_END_REBIRTH_EPILOGUE,
            10_000,
            [3000.0, -6000.0],
        );
        assert!((rebirth[0] - 19.7).abs() < 1e-4, "rebirth.u={}", rebirth[0]);
        assert!((rebirth[1] - 0.3).abs() < 1e-4, "rebirth.v={}", rebirth[1]);

        // Indoor room returns [0, 0]
        assert_eq!(
            water_base_uv_offset(ROOM_HTL_ALT_BAR, 0, 10_000, [1000.0, 1000.0]),
            [0.0, 0.0]
        );

        // DuDv UV addition: frac(10_000 * 0.00005) = 0.5
        assert!((water_dudv_uv_addition(10_000) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn golden_hotel_water_cpp_overrides() {
        let kitchen = hotel_water_override(ROOM_HTL_ALT_BAR_KITCHEN, true).unwrap();
        assert_eq!(kitchen.ambient_off_rgb, Some([150.0, 150.0, 150.0]));
        assert_eq!(kitchen.specular_rgb, Some([255.0, 255.0, 255.0]));

        let stairs = hotel_water_override(ROOM_HTL_ALT_EMPLOYEE_STAIRS, true).unwrap();
        assert_eq!(stairs.ambient_off_rgb, Some([300.0, 300.0, 300.0]));
        assert_eq!(stairs.specular_rgb, Some([64.0, 64.0, 64.0]));

        let apt = hotel_water_override(ROOM_APT_W_STAIRCASE_N, true).unwrap();
        assert_eq!(apt.ambient_off_alpha, Some(128.0));

        let hall_vanilla = hotel_water_override(ROOM_HTL_ALT_EMPLOYEE_HALL_BF, false).unwrap();
        assert_eq!(hall_vanilla.ambient_off_rgb, Some([100.0, 100.0, 100.0]));
        assert_eq!(hall_vanilla.ambient_off_alpha, Some(255.0));
        assert!((hall_vanilla.z_uv_stretch - 1.75).abs() < 1e-6);

        let hall_ee = hotel_water_override(ROOM_HTL_ALT_EMPLOYEE_HALL_BF, true).unwrap();
        assert!((hall_ee.z_uv_stretch - 1.0).abs() < 1e-6);
    }

    #[test]
    fn golden_hh_class_water_10_to_15_area_info_and_specular() {
        assert_eq!(
            indoor_water_spec_for_room(ROOM_HTL_ALT_BAR)
                .unwrap()
                .areas
                .len(),
            1
        );
        assert_eq!(
            indoor_water_spec_for_room(ROOM_HTL_ALT_EMPLOYEE_HALL_BF)
                .unwrap()
                .areas
                .len(),
            4
        );
        assert_eq!(
            indoor_water_spec_for_room(ROOM_HTL_ALT_EMPLOYEE_STAIRS)
                .unwrap()
                .amb_alpha,
            128.0
        );
        assert_eq!(
            indoor_water_spec_for_room(ROOM_FINAL_BOSS_RM)
                .unwrap()
                .areas[0]
                .pitch_mm,
            200.0
        );

        // Specular_Calculator (`0x00260080`): exact reflection -> 1.0; grazing -> 0.0
        let n = Vec3::new(0.0, -1.0, 0.0);
        let l = Vec3::new(0.0, -1.0, 0.0);
        let v_hit = Vec3::new(0.0, -1.0, 0.0);
        assert!((indoor_water_specular(v_hit, l, n) - 1.0).abs() < 1e-5);
        let v_miss = Vec3::new(1.0, 0.0, 0.0);
        assert_eq!(indoor_water_specular(v_miss, l, n), 0.0);
    }

    #[test]
    fn golden_shoreline_alpha_smoothstep_boundaries() {
        assert_eq!(shoreline_alpha_factor(1000.0, 1000.0, 400.0), 0.0);
        assert_eq!(shoreline_alpha_factor(900.0, 1000.0, 400.0), 0.0);
        assert!((shoreline_alpha_factor(1200.0, 1000.0, 400.0) - 0.5).abs() < 1e-6);
        assert_eq!(shoreline_alpha_factor(1400.0, 1000.0, 400.0), 1.0);
        assert_eq!(shoreline_alpha_factor(2000.0, 1000.0, 400.0), 1.0);
        assert!((shoreline_alpha_factor(1075.0, 1000.0, 150.0) - 0.5).abs() < 1e-6);
    }
}
