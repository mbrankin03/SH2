//! Integration and unit tests for `SH2-77`:
//! - Aspect-aware cutscene FOV (`4:3`, `16:9`, `20:9`, `21:9`, `32:9`) across [`CutsceneWidescreenMode`] variants.
//! - Smart off-screen `4:3` parked actor frustum culling at `16:9`, `21:9`, and `32:9`.
//! - Scene-specific widescreen/ultrawide fixes:
//!   - `ClosetCutsceneFix` (`sankaku1` / `wp_closet`, `demo_no == 14`, `CS_APT_RPT_CLOSET`)
//!   - `PistonRoomFix` (`papa_agl` / `ug_angela`, `demo_no == 68`, `CS_PS_ANGELA_BOSS_FINISH`)
//!   - `FixFinalBossRoom` (`R_FINAL_BOSS_RM == 0xBB` / `ru73`)
//!   - `ObservationDeckFogFix` (`ob01` / `tenbou`, `demo_no == 2`) & `MeetingMariaCutsceneFog` (`deai`, `demo_no == 22`)
//! - `DisableCutsceneBorders = Auto` & `SetBlackPillarBoxes` 2D/map clipping on `21:9` and `32:9`.

use glam::Vec3;
use sh2_assets::formats::demo::{
    parse_demo_dds, DemoCameraOp, DemoCharOp, DemoDdsFile, DemoDdsHeader, DemoFrameRecord,
    DemoKeyframeState,
};
use sh2_core::{
    compute_widescreen_vertical_fov_radians, evaluate_meeting_maria_fog_counters,
    find_drama_demo_by_id, observation_deck_border_alpha_factor, observation_deck_fog_bounds_x,
    observation_deck_wrap_particle_x, ClosetCutsceneFixState, CutsceneBorderBars,
    CutsceneBorderMode, CutsceneWidescreenMode, DramaDemoPlayInfo, DramaDemoPlayer,
    FinalBossRoomFixState, OverlaySpriteQuad, PillarboxViewportLayout, PistonRoomFixState,
    AUTHORED_4X3_ASPECT, CLOSET_BLURRED_BARS_FIXED_DESPAWN_FRAME, CLOSET_BLURRED_BARS_HIDE_CAM_X,
    CLOSET_DISABLE_FLASHLIGHT_CAM_X, CLOSET_MANNEQUIN_FIXED_DESPAWN_FRAME,
    CS_APT_RPT_CLOSET_DEMO_NO, CS_PS_ANGELA_BOSS_FINISH_DEMO_NO, CS_TOWN_WEST_MARIA_MEET_DEMO_NO,
    FINAL_BOSS_EXTENDED_DRAW_DISTANCE, FINAL_BOSS_LOWERED_SPAWN_Y, PISTON_DOORWAY_PROP_OFFSET,
    PISTON_ROOM_DOOR_OPEN_CAM_X, R_FINAL_BOSS_RM_ID, STANDARD_16X9_ASPECT,
    SUPER_ULTRAWIDE_32X9_ASPECT, ULTRAWIDE_21X9_ASPECT,
};

mod borders_and_locators;
mod fov_and_room_fixes;
