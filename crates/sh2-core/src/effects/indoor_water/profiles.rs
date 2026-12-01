//! SH2:EE `WaterEnhancement.cpp` room profiles, `GetBaseUVOffset`, and `HotelWater.cpp`
//! flashlight-off overrides (`SH2-104`).
//!
//! All constants, room IDs, UV scroll speeds, and override tables are ported 1:1 from:
//! - `Silent-Hill-2-Enhancements/Patches/WaterEnhancement.cpp` (`GetWaterConstantsByRoom`, `GetBaseUVOffset`)
//! - `Silent-Hill-2-Enhancements/Patches/HotelWater.cpp` (`RunHotelWater`)
//! - `Silent-Hill-2-Enhancements/Common/Settings.h` (`water_spec_*`, `water_uv_scroll_*`)
//! - `Silent-Hill-2-Enhancements/Patches/Patches.h` (`R_*`, `CS_*`)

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
        // `HotelWater.cpp:194-216` — Alternate Hotel Bar, Elevator, Final Boss
        ROOM_HTL_ALT_BAR | ROOM_HTL_ALT_ELEVATOR | ROOM_FINAL_BOSS_RM => Some(HotelWaterOverride {
            ambient_off_rgb: Some([100.0, 100.0, 100.0]),
            ambient_off_alpha: Some(255.0),
            specular_rgb: None,
            z_uv_stretch: 1.0,
        }),
        // `HotelWater.cpp:131-135, 200` — Hallway After Alternate Hotel Kitchen
        ROOM_HTL_ALT_EMPLOYEE_HALL_BF => Some(HotelWaterOverride {
            ambient_off_rgb: Some([100.0, 100.0, 100.0]),
            ambient_off_alpha: Some(255.0),
            specular_rgb: None,
            z_uv_stretch: if water_enhanced_render { 1.0 } else { 1.75 },
        }),
        _ => None,
    }
}
