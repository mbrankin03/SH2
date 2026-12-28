//! Town West (`cc*`) real-time 300s sunset transition (`sh2pc.exe` `0x00594fa0`, `0x005952e0`,
//! `0x005912d0`) and `cc*` cutscene fog controllers (`0x00594400`, `0x00594580`).

use super::{
    DynamicDirectionalLightOverride, StageDrawHookState, StageFogOverride, StagePreDrawInput,
    StagePreDrawOutput,
};

/// Flag `150` (`0x1f7a9f0 & 0x400000`, Rosewater Park sequence complete; `sh2pc.exe` `0x00595392`).
pub const FLAG_TOWN_WEST_ROSEWATER_DONE: u32 = 150;

/// Flag `152` (`0x1f7a9f3 & 0x01`, Town West sunset ramp active; `sh2pc.exe` `0x0059533c`).
pub const FLAG_TOWN_WEST_SUNSET_START: u32 = 152;

/// Flag `162` (`0x1f7a9f4 & 0x04`, Town West sunset forced complete; `sh2pc.exe` `0x00595322`).
pub const FLAG_TOWN_WEST_SUNSET_COMPLETE: u32 = 162;

/// Total duration of the Town West real-time sunset ramp in seconds (`sh2pc.exe` `0x0069f3fc = 300.0`).
pub const TOWN_WEST_SUNSET_DURATION_SECS: f32 = 300.0;

/// Reciprocal of [`TOWN_WEST_SUNSET_DURATION_SECS`] (`sh2pc.exe` `0x006a7918 = 0.0033333334`).
const INV_SUNSET_DURATION: f32 = 1.0 / TOWN_WEST_SUNSET_DURATION_SECS;

/// Town West sunset fixed fog bounds (`sh2pc.exe` `0x008de4ec..0x008de4f8`):
/// `fog_far = 5525.0`, `fog_near = 1675.0`, `fog_max = 23.0`, `fog_min = 240.0`, `clip_far = 7500.0`.
pub const TOWN_WEST_SUNSET_FOG_FAR_MM: f32 = 5_525.0;
/// Town West sunset fixed fog near (`sh2pc.exe` `0x008de4f0 = 1675.0`).
pub const TOWN_WEST_SUNSET_FOG_NEAR_MM: f32 = 1_675.0;
/// Town West sunset fixed PS2 GS `fog_max` (`sh2pc.exe` `0x008de4f4 = 23.0`).
pub const TOWN_WEST_SUNSET_FOG_MAX_GS: f32 = 23.0;
/// Town West sunset fixed PS2 GS `fog_min` (`sh2pc.exe` `0x008de4f8 = 240.0`).
pub const TOWN_WEST_SUNSET_FOG_MIN_GS: f32 = 240.0;
/// Town West sunset fixed far clip plane (`sh2pc.exe` `0x00594fa0` `0x45ea6000 = 7500.0`).
pub const TOWN_WEST_SUNSET_CLIP_FAR_MM: f32 = 7_500.0;

/// Town West sunset ambient endpoint at `t = 0` (`sh2pc.exe` `0x008de5ac..0x008de5b4`).
const SUNSET_AMBIENT_START: [f32; 3] = [0.60, 0.55, 0.50];
/// Town West sunset ambient endpoint at `t = 1` (`sh2pc.exe` `0x006c86c0 = 0.65`).
const SUNSET_AMBIENT_END: [f32; 3] = [0.65, 0.65, 0.65];

/// Town West sunset directional light 1 start direction at `t = 0` (`sh2pc.exe` `0x008de51c..24`).
pub const TOWN_WEST_DIR_START: [f32; 3] = [0.2509, 0.239, 0.938966];
/// Town West sunset directional light 1 end direction at `t = 1` (`sh2pc.exe` `0x008de4fc..04`).
pub const TOWN_WEST_DIR_END: [f32; 3] = [-0.738, 0.559, 0.37618];

/// Town West sunset directional light 1 start color at `t = 0` (`sh2pc.exe` `0x008de52c..34`).
pub const TOWN_WEST_COLOR_START: [f32; 3] = [0.45, 0.45, 0.40];
/// Town West sunset directional light 1 end color at `t = 1` (`sh2pc.exe` `0x008de50c..14`).
pub const TOWN_WEST_COLOR_END: [f32; 3] = [0.80, 0.40, 0.35];

/// Town West sunset 3D fog particle start RGBA (`sh2pc.exe` `0x00594fa0:529-532`, `128.0` unity).
const SUNSET_PARTICLE_START: [f32; 4] = [128.0, 128.0, 128.0, 128.0];
/// Town West sunset 3D fog particle end RGBA (`sh2pc.exe` `0x008de58c..98`).
const SUNSET_PARTICLE_END: [f32; 4] = [133.0, 117.0, 101.0, 154.0];

/// Town West sunset `FOGCOL` / `clearcolor` start RGB (`sh2pc.exe` `0x006bcda0 = 125.0 = 0x7d`).
const SUNSET_FOGCOL_START: f32 = 125.0;
/// Town West sunset `FOGCOL` / `clearcolor` end RGB (`sh2pc.exe` `0x008de59c..a4`).
const SUNSET_FOGCOL_END: [f32; 3] = [89.6, 76.8, 64.0];

/// Rosewater Park Z-corridor X bounds (`sh2pc.exe` `0x0073c584 = 21000.0`, `0x0073c580 = 25000.0`).
const ROSEWATER_X_MIN_MM: f32 = 21_000.0;
const ROSEWATER_X_MAX_MM: f32 = 25_000.0;
/// Rosewater Park Z-corridor Z bounds (`sh2pc.exe` `0x006a6de4 = 40000.0`, `0x0073c57c = 45500.0`).
const ROSEWATER_Z_MIN_MM: f32 = 40_000.0;
const ROSEWATER_Z_MAX_MM: f32 = 45_500.0;
/// Rosewater Park Z-corridor reciprocal Z span (`sh2pc.exe` `0x0073c578 = 1.0 / 5500.0`).
const ROSEWATER_INV_Z_SPAN: f32 = 1.0 / (ROSEWATER_Z_MAX_MM - ROSEWATER_Z_MIN_MM);
/// Rosewater Park Z-corridor far endpoint `fog_near` (`sh2pc.exe` `0x006bb36c = 3500.0`).
const ROSEWATER_FOG_NEAR_END_MM: f32 = 3_500.0;
/// Rosewater Park Z-corridor far endpoint `fog_far` (`sh2pc.exe` `0x006c870c = 6000.0`).
const ROSEWATER_FOG_FAR_END_MM: f32 = 6_000.0;

/// Evaluated outputs of `sh2pc.exe` `FUN_00594fa0(elapsed_secs)` (`0x00594fa0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TownWestSunsetOutput {
    /// Normalized sunset progress `t` in `[0.0, 1.0]`.
    pub t: f32,
    /// Interpolated room ambient RGB (`DAT_00942a50..58`).
    pub ambient_rgb: [f32; 3],
    /// Normalized directional light 1 direction (`FUN_0047b210` slot `1`).
    pub dir_light_1_dir: [f32; 3],
    /// Interpolated directional light 1 color (`FUN_0047b210` slot `1`).
    pub dir_light_1_color: [f32; 3],
    /// Interpolated `FOGCOL` and `clearcolor` RGB (`0x46` -> `[89, 76, 64]`).
    pub fog_and_clear_rgb: [u8; 3],
    /// Interpolated `fogSetColor` (`0x00487510`) 3D particle tint RGB normalized (`byte / 128.0`).
    pub particle_color_rgb: [f32; 3],
}

/// Computes the clamped elapsed sunset seconds matching `sh2pc.exe` `0x005952f5..0x00595357`
/// (`0x005912d8..0x00591338`).
#[must_use]
pub fn evaluate_town_west_sunset_t(
    play_time_secs: f32,
    sunset_start_secs: f32,
    flag_sunset_started: bool,
    flag_sunset_complete: bool,
) -> f32 {
    let elapsed = if sunset_start_secs <= 0.0001 {
        0.0
    } else if flag_sunset_complete {
        TOWN_WEST_SUNSET_DURATION_SECS
    } else {
        let dt = (play_time_secs - sunset_start_secs).max(0.0);
        if dt >= TOWN_WEST_SUNSET_DURATION_SECS {
            TOWN_WEST_SUNSET_DURATION_SECS
        } else if flag_sunset_started {
            dt
        } else {
            0.0
        }
    };
    (elapsed * INV_SUNSET_DURATION).clamp(0.0, 1.0)
}

/// Evaluates `sh2pc.exe` `FUN_00594fa0(elapsed_secs)` (`0x00594fa0`, `sh2pc_00590000.c:487-548`)
/// for `elapsed_secs` in `0.0..=300.0`.
#[must_use]
pub fn evaluate_town_west_sunset(elapsed_secs: f32) -> TownWestSunsetOutput {
    let t = (elapsed_secs.clamp(0.0, TOWN_WEST_SUNSET_DURATION_SECS)) * INV_SUNSET_DURATION;
    let t_minus_1 = t - 1.0;

    // `0x00594fa0:509-513`: `0.65 - (start - 0.65) * (t - 1.0)`
    let ambient_rgb = [
        SUNSET_AMBIENT_END[0] - (SUNSET_AMBIENT_START[0] - SUNSET_AMBIENT_END[0]) * t_minus_1,
        SUNSET_AMBIENT_END[1] - (SUNSET_AMBIENT_START[1] - SUNSET_AMBIENT_END[1]) * t_minus_1,
        SUNSET_AMBIENT_END[2] - (SUNSET_AMBIENT_START[2] - SUNSET_AMBIENT_END[2]) * t_minus_1,
    ];

    let dir_light_1_color = [
        (TOWN_WEST_COLOR_END[0] - TOWN_WEST_COLOR_START[0]) * t + TOWN_WEST_COLOR_START[0],
        (TOWN_WEST_COLOR_END[1] - TOWN_WEST_COLOR_START[1]) * t + TOWN_WEST_COLOR_START[1],
        (TOWN_WEST_COLOR_END[2] - TOWN_WEST_COLOR_START[2]) * t + TOWN_WEST_COLOR_START[2],
    ];

    let raw_dir = [
        (TOWN_WEST_DIR_END[0] - TOWN_WEST_DIR_START[0]) * t + TOWN_WEST_DIR_START[0],
        (TOWN_WEST_DIR_END[1] - TOWN_WEST_DIR_START[1]) * t + TOWN_WEST_DIR_START[1],
        (TOWN_WEST_DIR_END[2] - TOWN_WEST_DIR_START[2]) * t + TOWN_WEST_DIR_START[2],
    ];
    let len_sq = raw_dir[0] * raw_dir[0] + raw_dir[1] * raw_dir[1] + raw_dir[2] * raw_dir[2];
    let inv_len = if len_sq > 1e-12 {
        len_sq.sqrt().recip()
    } else {
        1.0
    };
    let dir_light_1_dir = [
        raw_dir[0] * inv_len,
        raw_dir[1] * inv_len,
        raw_dir[2] * inv_len,
    ];

    // `0x00594fa0:529-537`: `fogSetColor` 3D fog particle tint (`byte / 128.0`)
    let pr = ((SUNSET_PARTICLE_END[0] - SUNSET_PARTICLE_START[0]) * t + SUNSET_PARTICLE_START[0])
        as i32 as u8;
    let pg = ((SUNSET_PARTICLE_END[1] - SUNSET_PARTICLE_START[1]) * t + SUNSET_PARTICLE_START[1])
        as i32 as u8;
    let pb = ((SUNSET_PARTICLE_END[2] - SUNSET_PARTICLE_START[2]) * t + SUNSET_PARTICLE_START[2])
        as i32 as u8;
    let particle_color_rgb = [
        f32::from(pr) / 128.0,
        f32::from(pg) / 128.0,
        f32::from(pb) / 128.0,
    ];

    // `0x00595226..0x005952d0`: `FOGCOL` & `clearcolor` RGB (`0x46` -> `[89.6, 76.8, 64.0]`)
    let fr = ((SUNSET_FOGCOL_END[0] - SUNSET_FOGCOL_START) * t + SUNSET_FOGCOL_START) as i32 as u8;
    let fg = ((SUNSET_FOGCOL_END[1] - SUNSET_FOGCOL_START) * t + SUNSET_FOGCOL_START) as i32 as u8;
    let fb = ((SUNSET_FOGCOL_END[2] - SUNSET_FOGCOL_START) * t + SUNSET_FOGCOL_START) as i32 as u8;

    TownWestSunsetOutput {
        t,
        ambient_rgb,
        dir_light_1_dir,
        dir_light_1_color,
        fog_and_clear_rgb: [fr, fg, fb],
        particle_color_rgb,
    }
}

/// Evaluates Town West (`cc*`) cutscene fog overrides (`sh2pc.exe` `FUN_00594400` demo `0x15`,
/// `FUN_00594580` demo `0x16`).
#[must_use]
pub fn evaluate_town_west_cc_cutscene_fog(
    demo_id: u32,
    demo_frame: f32,
    cam_pos_mm: [f32; 3],
    player_pos_mm: [f32; 3],
) -> Option<StageFogOverride> {
    match demo_id {
        // `FUN_00594400` (`0x00594400`, demo `0x15` when `cam_x <= 12000 && player_x <= 12000`)
        0x15 if cam_pos_mm[0] <= 12_000.0 && player_pos_mm[0] <= 12_000.0 => {
            if demo_frame >= 294.0 {
                Some(StageFogOverride {
                    fog_far_mm: Some(15_000.0),
                    fog_near_mm: Some(3_000.0),
                    fog_max_gs: Some(0.0),
                    clip_far_mm: Some(15_000.0),
                    ..Default::default()
                })
            } else {
                Some(StageFogOverride {
                    fog_far_mm: Some(10_000.0),
                    fog_near_mm: Some(3_000.0),
                    fog_max_gs: Some(0.0),
                    clip_far_mm: Some(10_000.0),
                    ..Default::default()
                })
            }
        }
        // `FUN_00594580` (`0x00594580`, demo `0x16`)
        0x16 => {
            let (fog_far, fog_near) = if demo_frame < 968.0 {
                (12_000.0, 2_000.0)
            } else if demo_frame < 1463.0 {
                (10_000.0, 1_250.0)
            } else {
                (15_000.0, 2_000.0)
            };
            Some(StageFogOverride {
                fog_far_mm: Some(fog_far),
                fog_near_mm: Some(fog_near),
                fog_max_gs: Some(0.0),
                clip_far_mm: Some(17_000.0),
                ..Default::default()
            })
        }
        _ => None,
    }
}

/// Applies Town West (`cc*`) `PreDraw` (`0x005952e0`) into `out`.
///
/// Mirrors `sh2pc.exe` persistent global state (`FUN_0047c760`..`FUN_0047c790`, `DAT_00942a50`,
/// `DAT_00942c50`): when the player enters the Rosewater Park X-band (`21000..=25000`) outside
/// the Z-corridor (`40000..=45500`, e.g. `cc68` at `X = 24750, Z = -60267`), `sh2pc.exe` leaves
/// the last applied fog/ambient/clear color intact instead of resetting to defaults (`SH2-412`).
pub(super) fn apply_town_west_predraw(
    state: &mut StageDrawHookState,
    input: &StagePreDrawInput,
    out: &mut StagePreDrawOutput,
) {
    if input.demo_id == 0 {
        // Rosewater Park Z-corridor (`0x00595364..0x00595432`)
        let in_rosewater_x = input.player_pos_mm[0] >= ROSEWATER_X_MIN_MM
            && input.player_pos_mm[0] <= ROSEWATER_X_MAX_MM;
        if in_rosewater_x && !input.flag_town_west_rosewater_done {
            if input.player_pos_mm[2] >= ROSEWATER_Z_MIN_MM
                && input.player_pos_mm[2] <= ROSEWATER_Z_MAX_MM
            {
                let zt = (input.player_pos_mm[2] - ROSEWATER_Z_MIN_MM) * ROSEWATER_INV_Z_SPAN;
                let fog_near = TOWN_WEST_SUNSET_FOG_NEAR_MM
                    + (ROSEWATER_FOG_NEAR_END_MM - TOWN_WEST_SUNSET_FOG_NEAR_MM) * zt;
                let fog_far = TOWN_WEST_SUNSET_FOG_FAR_MM
                    + (ROSEWATER_FOG_FAR_END_MM - TOWN_WEST_SUNSET_FOG_FAR_MM) * zt;
                let mut fog = state.town_west_last_fog.unwrap_or_default();
                fog.fog_far_mm = Some(fog_far);
                fog.fog_near_mm = Some(fog_near);
                state.town_west_last_fog = Some(fog);
                out.fog_override = Some(fog);
            } else {
                out.fog_override = state.town_west_last_fog;
            }
            out.ambient_override = state.town_west_last_ambient;
            out.clear_color_rgb_override = state.town_west_last_clear_rgb;
            out.dir_lights[1] = Some(DynamicDirectionalLightOverride {
                slot: 1,
                direction: TOWN_WEST_DIR_START,
                color: TOWN_WEST_COLOR_START,
                character_only: false,
            });
            return;
        }

        // Nighttime Town West (`Flag 251`): skip sunset ramp (`0x00595433`)
        if input.is_night {
            return;
        }

        let t = evaluate_town_west_sunset_t(
            input.play_time_secs,
            state.town_west_sunset_start_secs,
            input.flag_town_west_sunset_started,
            input.flag_town_west_sunset_complete,
        );
        let sunset = evaluate_town_west_sunset(t * TOWN_WEST_SUNSET_DURATION_SECS);
        let fog = StageFogOverride {
            fog_far_mm: Some(TOWN_WEST_SUNSET_FOG_FAR_MM),
            fog_near_mm: Some(TOWN_WEST_SUNSET_FOG_NEAR_MM),
            fog_max_gs: Some(TOWN_WEST_SUNSET_FOG_MAX_GS),
            fog_min_gs: Some(TOWN_WEST_SUNSET_FOG_MIN_GS),
            clip_far_mm: Some(TOWN_WEST_SUNSET_CLIP_FAR_MM),
            fog_color_rgb: Some(sunset.fog_and_clear_rgb),
            particle_color_rgb: Some(sunset.particle_color_rgb),
        };
        state.town_west_last_fog = Some(fog);
        state.town_west_last_ambient = Some(sunset.ambient_rgb);
        state.town_west_last_clear_rgb = Some(sunset.fog_and_clear_rgb);
        out.ambient_override = Some(sunset.ambient_rgb);
        out.dir_lights[1] = Some(DynamicDirectionalLightOverride {
            slot: 1,
            direction: sunset.dir_light_1_dir,
            color: sunset.dir_light_1_color,
            character_only: false,
        });
        out.clear_color_rgb_override = Some(sunset.fog_and_clear_rgb);
        out.fog_override = Some(fog);
    } else if let Some(cc_fog) = evaluate_town_west_cc_cutscene_fog(
        input.demo_id,
        input.demo_frame,
        input.cam_pos_mm,
        input.player_pos_mm,
    ) {
        out.fog_override = Some(cc_fog);
        out.dir_lights[1] = Some(DynamicDirectionalLightOverride {
            slot: 1,
            direction: TOWN_WEST_DIR_START,
            color: TOWN_WEST_COLOR_START,
            character_only: false,
        });
    }
}
