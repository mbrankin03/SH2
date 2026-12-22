//! Campaign runtime NPC spawning (`EvRoomInit` `CharaSet` `0x0048f810`) and 1:1 PS2/PC
//! gameplay animation clip descriptors (`pangela_anim` `0x00389240`/`0x006e5a38`,
//! `peddie_anim` `0x0038aa90`, `plaura_anim` `0x0038ae40`, `pmaria_anim` `0x00396ab0`).
//!
//! Pure data and deterministic evaluation with zero `wgpu`, `winit`, or audio dependencies
//! (`AGENTS.md` §1).

use crate::events::stagemdl::{
    FLAG_MARIA_RESTING_ROOM_S3, MARIA_ROOM_S3_ANIM_ID, MARIA_ROOM_S3_POS_MM, MARIA_ROOM_S3_YAW_RAD,
    MODEL_KIND_MARIA_RESTING,
};
use crate::events::{stage4_eval_room_init_angela, EventFlags, STG4_CHARA_ANGELA};

/// Playable-world non-combatant NPC character archetype (`SLUS_202.28` `Chacter/m3_*.c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CampaignNpcKind {
    /// Angela Orosco (`0x0107`, `m3_angela.c:27`, `data/chr/agl/agl.mdl` + `data/chr/agl/p_agl.anm`).
    Angela,
    /// Maria (`0x0105` companion `m3_maria.c:108` / `0x0106` resting `m3_dmaria.c:34`,
    /// `data/chr/mar/hhh_mar.mdl` + `data/chr/mar/p_hhh_mar.anm`).
    Maria,
    /// Eddie Dombrowski (`0x0108`, `m3_eddie.c:24`, `data/chr/edi/hhh_edi.mdl` + `data/chr/edi/p_edi.anm`).
    Eddie,
    /// Laura (`0x0104`, `m3_laura.c:34`, `data/chr/lau/lau.mdl` + `data/chr/lau/p_lau.anm`).
    Laura,
    /// Animated pizza box prop (`0x042e`, `stg_bowling` `EvRoomInit` `0x00591c00`,
    /// `data/chr/item/b_piz.mdl` + `data/demo/bp_edi_2/b_piz.anm`).
    PizzaBox,
}

impl CampaignNpcKind {
    /// Human-readable display label for logs and diagnostics.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Angela => "Angela",
            Self::Maria => "Maria",
            Self::Eddie => "Eddie",
            Self::Laura => "Laura",
            Self::PizzaBox => "PizzaBox",
        }
    }

    /// Relative `.mdl` path under retail `Silent Hill 2/` root (`data/chr/...`).
    #[must_use]
    pub const fn mdl_rel_path(self) -> &'static str {
        match self {
            Self::Angela => "data/chr/agl/agl.mdl",
            Self::Maria => "data/chr/mar/hhh_mar.mdl",
            Self::Eddie => "data/chr/edi/hhh_edi.mdl",
            Self::Laura => "data/chr/lau/lau.mdl",
            Self::PizzaBox => "data/chr/item/b_piz.mdl",
        }
    }

    /// Relative gameplay `.anm` path under retail `Silent Hill 2/` root (`data/chr/.../p_*.anm`).
    #[must_use]
    pub const fn anm_rel_path(self) -> &'static str {
        match self {
            Self::Angela => "data/chr/agl/p_agl.anm",
            Self::Maria => "data/chr/mar/p_hhh_mar.anm",
            Self::Eddie => "data/chr/edi/p_edi.anm",
            Self::Laura => "data/chr/lau/p_lau.anm",
            Self::PizzaBox => "data/chr/item/p_b_piz.anm",
        }
    }

    /// Maps a Team Silent `chara_kind` ID (`SLUS_202.28` `Chacter/m3_*.c` & `sh2pc.exe`
    /// `sh2pc_00540000.c`) to its [`CampaignNpcKind`]:
    /// - `0x0100`: Playable James (`m3_play.c`) -> `None`
    /// - `0x0101`: Playable Maria (`Born From a Wish`, `0x0048f8d0`) -> `None`
    /// - `0x0102` / `0x0103`: Drama James (`m3_djames.c:32,154`) -> `None`
    /// - `0x0104`: Laura (`m3_laura.c:34,66,92`)
    /// - `0x0105`: Maria companion (`m3_maria.c:108`)
    /// - `0x0106`: Drama / Resting Maria (`m3_dmaria.c:34,66,92`)
    /// - `0x0107`: Angela (`m3_angela.c:27,58,85`)
    /// - `0x0108`: Eddie (`m3_eddie.c:24,55,82`)
    /// - `0x0109`: Mary (`m3_mary.c:34,66,92`) -> `None`
    #[must_use]
    pub const fn from_chara_kind(chara_kind: u16) -> Option<Self> {
        match chara_kind {
            0x0104 => Some(Self::Laura),
            0x0105 | 0x0106 => Some(Self::Maria),
            STG4_CHARA_ANGELA => Some(Self::Angela),
            0x0108 => Some(Self::Eddie),
            0x042e => Some(Self::PizzaBox),
            _ => None,
        }
    }
}

/// 1:1 Team Silent `shAnimeInfo` clip descriptor for a gameplay NPC animation (`p_*.anm`).
///
/// PS2 `shAnimeInfo` stores `(anim_id, frame_count, speed_q12, start_frame, end_frame, loop_flag)`
/// where `speed_q12 = 2048` (`0x0800`) is `0.5` frames per 30 Hz animation tick (`15.0` fps) and
/// `speed_q12 = 4096` (`0x1000`) is `1.0` frame per 30 Hz tick (`30.0` fps).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NpcAnimClip {
    /// First inclusive frame index in the NPC's `p_*.anm` track.
    pub start_frame: u16,
    /// Last inclusive frame index in the NPC's `p_*.anm` track.
    pub end_frame: u16,
    /// Playback speed in frames per second (`30.0 * speed_q12 / 4096.0`).
    pub fps: f32,
    /// Whether the clip loops continuously (`loop_flag != 0`).
    pub looping: bool,
}

impl NpcAnimClip {
    /// Evaluates the `(frame_a, frame_b, frac)` interpolation tuple at `elapsed_secs` within
    /// `start_frame..=end_frame`, clamped to `total_anm_frames`.
    #[must_use]
    pub fn sample_at(&self, elapsed_secs: f32, total_anm_frames: usize) -> (usize, usize, f32) {
        if total_anm_frames == 0 {
            return (0, 0, 0.0);
        }
        let max_idx = total_anm_frames - 1;
        let start = (usize::from(self.start_frame)).min(max_idx);
        let end = (usize::from(self.end_frame)).min(max_idx).max(start);
        let span = end - start + 1;
        if span <= 1 || self.fps <= 0.0 {
            return (start, start, 0.0);
        }
        let raw = elapsed_secs.max(0.0) * self.fps;
        if self.looping {
            let wrapped = raw.rem_euclid(span as f32);
            let idx = (wrapped.floor() as usize) % span;
            let next = (idx + 1) % span;
            (start + idx, start + next, wrapped.fract())
        } else {
            let max_local = (span - 1) as f32;
            let clamped = raw.min(max_local);
            let idx = clamped.floor() as usize;
            let next = (idx + 1).min(span - 1);
            (start + idx, start + next, clamped.fract())
        }
    }
}

/// Resolves the exact 1:1 `shAnimeInfo` clip for `(kind, anim_id)` from `SLUS_202.28` / `sh2pc.exe`:
/// - Angela (`0x0107`): `pangela_anim` (`SLUS_202.28` `0x00389240`, `sh2pc.exe` `0x006e5a38`,
///   dispatched by `shCharacterHumanAGLAnimeSetP` `0x001037e0` / `0x00540b70`):
///   - `0x0f3d` (`3901`): frames `0..=63`, `speed_q12 = 2048` (`15.0` fps), looping
///   - `0x0f3e` (`3902`): frames `64..=155`, `speed_q12 = 2048` (`15.0` fps), looping
///   - `0x0f3f` (`3903`): frames `0..=68`, `speed_q12 = 2048` (`15.0` fps), looping
///   - `0x0f40` (`3904`): frames `0..=73`, `speed_q12 = 128` (`0.9375` fps), looping
///   - `0x0f41` (`3905`): frames `74..=164`, `speed_q12 = 128` (`0.9375` fps), one-shot
/// - Eddie (`peddie_anim` `SLUS_202.28` `0x0038aa90`): `4801` (`0..=71`, `3.75` fps), `4802` (`0..=70`, `3.75` fps), `4803` (`0..=1`, `15.0` fps)
/// - Laura (`plaura_anim` `SLUS_202.28` `0x0038ae40`): `2901` (`0..=72`, `15.0` fps), `2902` (`0..=90`, `15.0` fps)
#[must_use]
pub const fn npc_anim_clip_for_id(kind: CampaignNpcKind, anim_id: u16) -> NpcAnimClip {
    const fn fps_from_q12(speed_q12: u16) -> f32 {
        30.0 * (speed_q12 as f32) / 4096.0
    }
    match (kind, anim_id) {
        (CampaignNpcKind::Angela, 0x0f3d) => NpcAnimClip {
            start_frame: 0,
            end_frame: 63,
            fps: fps_from_q12(2048),
            looping: true,
        },
        (CampaignNpcKind::Angela, 0x0f3e) => NpcAnimClip {
            start_frame: 64,
            end_frame: 155,
            fps: fps_from_q12(2048),
            looping: true,
        },
        (CampaignNpcKind::Angela, 0x0f3f) => NpcAnimClip {
            start_frame: 0,
            end_frame: 68,
            fps: fps_from_q12(2048),
            looping: true,
        },
        (CampaignNpcKind::Angela, 0x0f40) => NpcAnimClip {
            start_frame: 0,
            end_frame: 73,
            fps: fps_from_q12(128),
            looping: true,
        },
        (CampaignNpcKind::Angela, 0x0f41) => NpcAnimClip {
            start_frame: 74,
            end_frame: 164,
            fps: fps_from_q12(128),
            looping: false,
        },
        (CampaignNpcKind::Eddie, 4801) => NpcAnimClip {
            start_frame: 0,
            end_frame: 71,
            fps: fps_from_q12(512),
            looping: true,
        },
        (CampaignNpcKind::Eddie, 4802) => NpcAnimClip {
            start_frame: 0,
            end_frame: 70,
            fps: fps_from_q12(512),
            looping: true,
        },
        (CampaignNpcKind::Eddie, 4803) => NpcAnimClip {
            start_frame: 0,
            end_frame: 1,
            fps: fps_from_q12(2048),
            looping: true,
        },
        (CampaignNpcKind::Laura, 2901) => NpcAnimClip {
            start_frame: 0,
            end_frame: 72,
            fps: fps_from_q12(2048),
            looping: true,
        },
        (CampaignNpcKind::Laura, 2902) => NpcAnimClip {
            start_frame: 0,
            end_frame: 90,
            fps: fps_from_q12(2048),
            looping: true,
        },
        // `sh2pc.exe` `FUN_005410a0` (`0x005410a0`) / `SLUS_202.28` `shCharacterHumanDMARAnimeSetP`
        // (`0x00104d40`), `p_hhh_mar_anim[1]` @ `0x006e754c`:
        // `(0x0d49, 72, 2048, 0, 71, 1)` -> frames `0..=71`, `speed_q12 = 2048` (`15.0` fps), looping.
        (CampaignNpcKind::Maria, 0x0d49) => NpcAnimClip {
            start_frame: 0,
            end_frame: 71,
            fps: fps_from_q12(2048),
            looping: true,
        },
        // `sh2pc.exe` `FUN_0053bc50` (`0x0053bc50`) `shAnimeInfo` @ `0x006db06c`:
        // `(10285, 71, 512, 0, 70, 1)` -> frames `0..=70`, `speed_q12 = 512` (`3.75` fps), looping.
        (CampaignNpcKind::PizzaBox, 0x282d) => NpcAnimClip {
            start_frame: 0,
            end_frame: 70,
            fps: fps_from_q12(512),
            looping: true,
        },
        _ => NpcAnimClip {
            start_frame: 0,
            end_frame: 0,
            fps: fps_from_q12(2048),
            looping: true,
        },
    }
}

/// Live campaign NPC spawn descriptor emitted by [`CampaignOrchestrator`](super::CampaignOrchestrator)
/// for `sh2-app` to load and skin in the 3D scene (`EvRoomInit` `CharaSet` `0x0048f810`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CampaignNpcSpawn {
    /// High-level NPC archetype (Angela, Maria, Eddie, Laura).
    pub kind: CampaignNpcKind,
    /// Original Team Silent `chara_kind` ID (e.g. `0x0107` for Angela).
    pub chara_kind: u16,
    /// Stage-specific `.anm` relative path loaded into the character's animation slot by
    /// `EvRoomInit` (`shCharacterGetAnimeAdrForPlay` `SLUS_202.28` `0x0011d640` / `sh2pc.exe`
    /// `0x00537c40` returns the same per-stage animation buffer `*(chara + 700)` as drama tracks,
    /// e.g. Stage 4 `0x008e77d4` -> `0x007b4228` `"data/demo/haka_agl/agl.anm"`).
    pub anm_rel_path: &'static str,
    /// Active gameplay animation ID (e.g. `0x0f3d` before `haka_agl`, `0x0f3e` after `haka_agl`).
    pub anim_id: u16,
    /// Exact 1:1 `shAnimeInfo` clip parameters for `anim_id`.
    pub anim_clip: NpcAnimClip,
    /// World-space position `[x, y, z]` in PS2 millimeters.
    pub position_mm: [f32; 3],
    /// Facing yaw in radians (PS2 right-handed Y-down convention).
    pub yaw_rad: f32,
}

/// Stage 4 Toluca Graveyard Angela `.anm` path (`sh2pc.exe` `EvRoomInit` `0x0059fb60`,
/// file list `0x008e77d4` entry `[7]` -> `0x007b4228` -> `0x00699ee8`).
///
/// Frames `0..=63` are `0x0f3d` (pre-`haka_agl` idle) and frames `64..=155` are `0x0f3e`
/// (post-`haka_agl` gravestone idle), followed at byte offset `148512` (`frame 156`,
/// `dangela_anime_adr_list[9]` `0x008bb8e8`) by the `haka_agl` drama cutscene tracks.
pub const STG4_ANGELA_ANM_REL_PATH: &str = "data/demo/haka_agl/agl.anm";

/// Stage 15 (`stg_bowling`, Room `0x0b` `bw01`) post-`bp_edi_1` seated Eddie & pizza box constants
/// verified 1:1 from `sh2pc.exe` `EvRoomInit` (`0x00591c00..0x00591cf5`), `ev_prog[2]`
/// (`0x005918e1..0x0059194e`), and `CharaLoadList` `0x008dae88`:
/// - Condition: `flags.get(159)` (`0x01f7a9f0` bit 31) && `!flags.get(251)` (`0x01f7a9fc` bit 27).
/// - Eddie (`0x0108`, `hhh_edi.mdl`, `data/demo/bp_edi_2/hhh_edi.anm`): pos `0x008dac24`, yaw `PI` (`0x40490fdb`), anim `0x12c2` (`4802`).
/// - Pizza box (`0x042e`, `b_piz.mdl`, `data/demo/bp_edi_2/b_piz.anm`): pos `0x008dac64`, yaw `PI`, anim `0x282d` (`10285`).
pub const STG15_FLAG_BP_EDI_1_SEEN: usize = 159;
/// Flag cleared while Eddie remains seated in `bw01` (`sh2pc.exe` `0x00591c1e`, `0x01f7a9fc` bit 27).
pub const STG15_FLAG_BP_EDI_2_DONE: usize = 251;
/// Stage 15 Eddie animation path (`sh2pc.exe` `0x008dae88` -> `0x007b9098`).
pub const STG15_EDDIE_ANM_REL_PATH: &str = "data/demo/bp_edi_2/hhh_edi.anm";
/// Stage 15 `b_piz` animation path (`sh2pc.exe` `0x008dae88` -> `0x007b9068`).
pub const STG15_B_PIZ_ANM_REL_PATH: &str = "data/demo/bp_edi_2/b_piz.anm";
/// Stage 15 seated Eddie position in PS2 world mm (`sh2pc.exe` `0x008dac24`).
pub const STG15_EDDIE_POS_MM: [f32; 3] = [15_148.01, 167.173_52, 17_269.37];
/// Stage 15 seated `b_piz` position in PS2 world mm (`sh2pc.exe` `0x008dac64`).
pub const STG15_B_PIZ_POS_MM: [f32; 3] = [15_094.127, -441.493_84, 17_609.965];
/// Stage 15 seated Eddie & `b_piz` yaw (`sh2pc.exe` `0x0059190e` / `0x00591c94`, `0x40490fdb`).
pub const STG15_EDDIE_YAW_RAD: f32 = std::f32::consts::PI;
/// Stage 15 seated Eddie animation ID (`sh2pc.exe` `0x0059191e` / `0x00591cb8`).
pub const STG15_EDDIE_ANIM_ID: u16 = 0x12c2;
/// Stage 15 seated `b_piz` animation ID (`sh2pc.exe` `0x00591943` / `0x00591cef`).
pub const STG15_B_PIZ_ANIM_ID: u16 = 0x282d;

/// Evaluates all live campaign NPC spawns for `(stage_id, flags)` into `out` (`EvRoomInit`
/// `0x0048f810` + post-cutscene `CharaSetPos` updates such as `stg_forest.c` `0x0059fb60` /
/// `0x005a07c6`).
pub fn evaluate_stage_room_npcs_into(
    stage_id: u16,
    flags: &EventFlags,
    out: &mut Vec<CampaignNpcSpawn>,
) {
    out.clear();
    if stage_id == 4 {
        // Stage 4 (`stg_forest.c` `EvRoomInit` `0x0059fb60..0x0059fc68` & post-`haka_agl`
        // `ev_prog[2]` `0x005a07c6..0x005a07ea`): Angela Orosco (`0x0107`) in Toluca Graveyard.
        if let Some(agl) = stage4_eval_room_init_angela(flags) {
            out.push(CampaignNpcSpawn {
                kind: CampaignNpcKind::Angela,
                chara_kind: agl.chara_kind,
                anm_rel_path: STG4_ANGELA_ANM_REL_PATH,
                anim_id: agl.anim_id,
                anim_clip: npc_anim_clip_for_id(CampaignNpcKind::Angela, agl.anim_id),
                position_mm: agl.position_mm,
                yaw_rad: agl.yaw_rad,
            });
        }
    } else if stage_id == 15
        && flags.get(STG15_FLAG_BP_EDI_1_SEEN)
        && !flags.get(STG15_FLAG_BP_EDI_2_DONE)
    {
        // Stage 15 (`stg_bowling`, Room `0x0b` `bw01`, `sh2pc.exe` `EvRoomInit` `0x00591c00..0x00591cf5`
        // & `ev_prog[2]` `0x005918e1..0x0059194e`): seated Eddie (`0x0108`) + pizza box (`0x042e`).
        out.push(CampaignNpcSpawn {
            kind: CampaignNpcKind::Eddie,
            chara_kind: 0x0108,
            anm_rel_path: STG15_EDDIE_ANM_REL_PATH,
            anim_id: STG15_EDDIE_ANIM_ID,
            anim_clip: npc_anim_clip_for_id(CampaignNpcKind::Eddie, STG15_EDDIE_ANIM_ID),
            position_mm: STG15_EDDIE_POS_MM,
            yaw_rad: STG15_EDDIE_YAW_RAD,
        });
        out.push(CampaignNpcSpawn {
            kind: CampaignNpcKind::PizzaBox,
            chara_kind: 0x042e,
            anm_rel_path: STG15_B_PIZ_ANM_REL_PATH,
            anim_id: STG15_B_PIZ_ANIM_ID,
            anim_clip: npc_anim_clip_for_id(CampaignNpcKind::PizzaBox, STG15_B_PIZ_ANIM_ID),
            position_mm: STG15_B_PIZ_POS_MM,
            yaw_rad: STG15_EDDIE_YAW_RAD,
        });
    } else if stage_id == 20 && flags.get(FLAG_MARIA_RESTING_ROOM_S3) {
        // Stage 20 (`stg_hospital_3f_f.c`, `sh2pc.exe` `0x0058ee0f`, `0x008d8bbc`): Maria resting
        // on bed in Brookhaven Hospital Room S3 (`0x0106`, `flag(186)`, `anim_id = 0x0d49`,
        // `data/demo/mar_hagureru/hhh_mar.anm`).
        out.push(CampaignNpcSpawn {
            kind: CampaignNpcKind::Maria,
            chara_kind: MODEL_KIND_MARIA_RESTING,
            anm_rel_path: "data/demo/mar_hagureru/hhh_mar.anm",
            anim_id: MARIA_ROOM_S3_ANIM_ID,
            anim_clip: npc_anim_clip_for_id(CampaignNpcKind::Maria, MARIA_ROOM_S3_ANIM_ID),
            position_mm: MARIA_ROOM_S3_POS_MM,
            yaw_rad: MARIA_ROOM_S3_YAW_RAD,
        });
    }
}

/// Convenience wrapper returning a `Vec<CampaignNpcSpawn>` for `(stage_id, flags)`.
#[must_use]
pub fn evaluate_stage_room_npcs(stage_id: u16, flags: &EventFlags) -> Vec<CampaignNpcSpawn> {
    let mut out = Vec::new();
    evaluate_stage_room_npcs_into(stage_id, flags, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{
        STG4_ANGELA_ANIM_AFTER_DEMO, STG4_ANGELA_ANIM_BEFORE_DEMO, STG4_ANGELA_POS_AFTER_DEMO,
        STG4_ANGELA_POS_BEFORE_DEMO, STG4_ANGELA_YAW, STG4_FLAG_ANGELA_MET,
        STG4_FLAG_LEAVE_ENDING_REQ,
    };

    #[test]
    fn stage4_angela_npc_spawns_before_and_after_haka_agl_and_hides_on_leave_ending() {
        let mut flags = EventFlags::new();

        // Before `haka_agl` (`flag(36) == false`): Angela at BEFORE_DEMO with `0x0f3d` (`0..=63`)
        // from Stage 4's `EvRoomInit` (`0x008e77d4`) `data/demo/haka_agl/agl.anm`.
        let before = evaluate_stage_room_npcs(4, &flags);
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].kind, CampaignNpcKind::Angela);
        assert_eq!(before[0].chara_kind, STG4_CHARA_ANGELA);
        assert_eq!(before[0].anm_rel_path, STG4_ANGELA_ANM_REL_PATH);
        assert_eq!(before[0].anim_id, STG4_ANGELA_ANIM_BEFORE_DEMO);
        assert_eq!(before[0].position_mm, STG4_ANGELA_POS_BEFORE_DEMO);
        assert_eq!(before[0].yaw_rad, STG4_ANGELA_YAW);
        assert_eq!(before[0].anim_clip.start_frame, 0);
        assert_eq!(before[0].anim_clip.end_frame, 63);
        assert!((before[0].anim_clip.fps - 15.0).abs() < 1e-5);
        assert!(before[0].anim_clip.looping);

        // After `haka_agl` (`flag(36) == true`): Angela at AFTER_DEMO with `0x0f3e` (`64..=155`).
        flags.set(STG4_FLAG_ANGELA_MET, true);
        let after = evaluate_stage_room_npcs(4, &flags);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].anm_rel_path, STG4_ANGELA_ANM_REL_PATH);
        assert_eq!(after[0].anim_id, STG4_ANGELA_ANIM_AFTER_DEMO);
        assert_eq!(after[0].position_mm, STG4_ANGELA_POS_AFTER_DEMO);
        assert_eq!(after[0].anim_clip.start_frame, 64);
        assert_eq!(after[0].anim_clip.end_frame, 155);

        // Leave Ending (`flag(512) == true`): no Angela spawned.
        flags.set(STG4_FLAG_LEAVE_ENDING_REQ, true);
        assert!(evaluate_stage_room_npcs(4, &flags).is_empty());
    }

    #[test]
    fn npc_anim_clip_sample_wraps_within_pangela_frame_bounds() {
        let clip = npc_anim_clip_for_id(CampaignNpcKind::Angela, STG4_ANGELA_ANIM_AFTER_DEMO);
        assert_eq!(clip.sample_at(0.0, 200), (64, 65, 0.0));
        // 92 frames @ 15 fps -> wraps cleanly back to frame 64.
        let (fa, fb, frac) = clip.sample_at(92.0 / 15.0, 200);
        assert_eq!(fa, 64);
        assert_eq!(fb, 65);
        assert!(frac < 1e-4);
    }

    #[test]
    fn from_chara_kind_matches_slus_and_sh2pc_ids_0x0100_to_0x0109() {
        assert_eq!(CampaignNpcKind::from_chara_kind(0x0100), None); // Playable James
        assert_eq!(CampaignNpcKind::from_chara_kind(0x0101), None); // Playable Maria (BFW)
        assert_eq!(CampaignNpcKind::from_chara_kind(0x0102), None); // Drama James
        assert_eq!(CampaignNpcKind::from_chara_kind(0x0103), None); // Drama James
        assert_eq!(
            CampaignNpcKind::from_chara_kind(0x0104),
            Some(CampaignNpcKind::Laura)
        );
        assert_eq!(
            CampaignNpcKind::from_chara_kind(0x0105),
            Some(CampaignNpcKind::Maria)
        );
        assert_eq!(
            CampaignNpcKind::from_chara_kind(0x0106),
            Some(CampaignNpcKind::Maria)
        );
        assert_eq!(
            CampaignNpcKind::from_chara_kind(0x0107),
            Some(CampaignNpcKind::Angela)
        );
        assert_eq!(
            CampaignNpcKind::from_chara_kind(0x0108),
            Some(CampaignNpcKind::Eddie)
        );
        assert_eq!(CampaignNpcKind::from_chara_kind(0x0109), None); // Mary
    }
}
