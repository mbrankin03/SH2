//! Binary version fingerprinting and dynamic `.text` signature resolution for `sh2pc.exe`.
//!
//! Every signature and offset below is verified against `sh2pc.exe` v1.0 (`SH2V_10`, MD5
//! `37caa31bdb473d9019be2491bd8dc914`), `Silent-Hill-2-Enhancements/Patches/Common.cpp`,
//! `Patches/FogAdjustments.cpp`, and `docs/decomp/sh2pc/`.

use serde::{Deserialize, Serialize};

use crate::md5::digest_hex;
use crate::pe::PeImage;
use crate::{BridgeError, Result};

/// Known retail PC `sh2pc.exe` binary MD5 for North America v1.0 (`SH2V_10`).
pub const SH2PC_V10_MD5: &str = "37caa31bdb473d9019be2491bd8dc914";

/// `SubCharacter` pool slot count in `sh2pc.exe` (`FUN_00538050`, `iVar3 = 0x1f`, 32 slots).
pub const SUBCHAR_POOL_SLOTS: usize = 32;

/// `SubCharacter` slot stride in `sh2pc.exe` (MSVC 4-byte packing: `0xB3 * 4 = 0x2CC` bytes).
pub const SUBCHAR_STRIDE: u32 = 0x2CC;

/// Offset of `SubCharacter.index` (`i32`) inside a `sh2pc.exe` slot (`FUN_00538050`).
pub const SUBCHAR_OFF_INDEX: u32 = 0x000;
/// Offset of `SubCharacter.status` (`u32`) inside a `sh2pc.exe` slot (`FUN_005349c0`).
pub const SUBCHAR_OFF_STATUS: u32 = 0x004;
/// Offset of `SubCharacter.kind` (`i16`) inside a `sh2pc.exe` slot (`FUN_005380a0`).
pub const SUBCHAR_OFF_KIND: u32 = 0x010;
/// Offset of `SubCharacter.pos` (`[f32; 4]`, PS2 mm) inside a `sh2pc.exe` slot (`FUN_00533e50`).
pub const SUBCHAR_OFF_POS: u32 = 0x01C;
/// Offset of `SubCharacter.rot` (`[f32; 4]`, radians; yaw = `+0x030`) (`sh2pc_00530000.c`).
pub const SUBCHAR_OFF_ROT: u32 = 0x02C;
/// Offset of `SubCharacter.battle.damage` (`f32`) (`FUN_00535480`).
pub const SUBCHAR_OFF_DAMAGE: u32 = 0x11C;
/// Offset of `SubCharacter.battle.hp` (`f32`) (`FUN_00535480`).
pub const SUBCHAR_OFF_HP: u32 = 0x13C;
/// Offset of `SubCharacter.next` (`SubCharacter*`) (`FUN_00538050`, `puVar1[0x65]`).
pub const SUBCHAR_OFF_NEXT: u32 = 0x194;

/// `se_3d_channel_data` slot count in `sh2pc.exe` (`FUN_00515d60` `SeCallReset`: 8 slots).
pub const SE_3D_SLOTS: usize = 8;
/// `se_3d_channel_data` slot stride in `sh2pc.exe` (`FUN_00515d60`: `0x20` bytes).
pub const SE_3D_STRIDE: u32 = 0x20;
/// `se_2d_manage_data` slot count in `sh2pc.exe` (`FUN_00515d60`: 4 slots).
pub const SE_2D_SLOTS: usize = 4;
/// `se_2d_manage_data` slot stride in `sh2pc.exe` (`FUN_00515d60`: `0x28` bytes).
pub const SE_2D_STRIDE: u32 = 0x28;

/// Byte length of `GameFlagBitfield` (`ev_flag`) (`0x01F7A9E0..0x01F7ADE0` = `0x400` bytes = 8192 bits).
pub const GAME_FLAG_BYTES: usize = 0x400;

/// Detected `sh2pc.exe` retail binary version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameVersion {
    /// North America v1.0 (`SH2V_10`).
    V10,
    /// North America v1.1 (`SH2V_11`).
    V11,
    /// European Director's Cut (`SH2V_DC`).
    Dc,
    /// Unrecognized binary digest (signatures still resolved dynamically).
    Unknown,
}

/// Complete set of dynamically resolved `sh2pc.exe` global virtual addresses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedAddresses {
    /// Detected retail binary version.
    pub version: GameVersion,
    /// Lowercase hex MD5 digest of `sh2pc.exe`.
    pub binary_md5: String,

    // --- Stage / Room / Cutscene / Flags ---
    /// `u8` active 1-based retail stage ID (`1..=58`, `stg_overlay.c` `FUN_00495130`, v1.0 `0x01DBBF80`).
    pub stage_id: u32,
    /// `u32` active room ID (`Common.cpp:GetRoomIDPointer`, v1.0 `0x01FB7DAC`).
    pub room_id: u32,
    /// `u8` active stage/event index (`Common.cpp:GetEventIndexPointer`, v1.0 `0x00932178`).
    pub event_index: u32,
    /// `u32` fade/transition state (`Common.cpp:GetTransitionStatePointer`, v1.0 `0x01F7D490`).
    pub transition_state: u32,
    /// `u8` active campaign chapter (`Common.cpp:GetChapterIDPointer`, v1.0 `0x01DBC00C`).
    pub chapter_id: u32,
    /// `i8` action difficulty (`Common.cpp:GetActionDifficultyPointer`, v1.0 `0x01DBBFF4`).
    pub action_difficulty: u32,
    /// `i8` riddle difficulty (`Common.cpp:GetRiddleDifficultyPointer`, v1.0 `0x01DBBFF5`).
    pub riddle_difficulty: u32,
    /// `u32` active cutscene ID (`Common.cpp:GetCutsceneIDPointer`, v1.0 `0x01F7A7C4`).
    pub cutscene_id: u32,
    /// `f32` cutscene playback position (`Common.cpp:GetCutscenePosPointer`, v1.0 `0x0094E064`).
    pub cutscene_pos: u32,
    /// `f32` cutscene timer (`Common.cpp:GetCutsceneTimerPointer`, v1.0 `0x01F7A7B8`).
    pub cutscene_timer: u32,
    /// `u8` flashlight switch (`Common.cpp:GetFlashlightSwitchPointer`, v1.0 `0x01F7A806`).
    pub flashlight_switch: u32,
    /// `u8` inventory screen state (`Common.cpp:GetInventoryStatusPointer`, v1.0 `0x009423C0`).
    pub inventory_status: u32,
    /// `u32[]` acquired item bitfield (`Common.cpp:GetFlashLightAcquiredPointer`, v1.0 `0x01F7A7E0`).
    pub item_flag_bitfield: u32,
    /// `u32[256]` story/event flag bitfield (`item_flag_bitfield + 0x200`, v1.0 `0x01F7A9E0`).
    pub game_flag_bitfield: u32,
    /// `u32[]` enemy dead flag bitfield (`game_flag_bitfield + 0x400`, v1.0 `0x01F7ADE0`).
    pub enemy_dead_flag_bitfield: u32,

    // --- Player & SubCharacter Pool ---
    /// `SubCharacter[32]` pool base (`Common.cpp:GetJamesPosXPointer`, v1.0 `0x01FB1000`).
    pub subchar_pool_base: u32,
    /// `SubCharacter*` free-list head (`subchar_pool_base + 0x5980`, v1.0 `0x01FB6980`).
    pub subchar_free_head: u32,
    /// `SubCharacter*` active-list head (`subchar_pool_base + 0x5984`, v1.0 `0x01FB6984`).
    pub subchar_active_head: u32,
    /// `u8` active actor count (`subchar_pool_base + 0x598C`, v1.0 `0x01FB698C`).
    pub subchar_active_count: u32,
    /// `SubCharacter*` active player pointer (`FUN_00533e50`, v1.0 `0x01FB7C80`).
    pub player_ptr: u32,
    /// `u8` dying/dead state (`Common.cpp:GetPlayerIsDyingPointer`, v1.0 `0x01FB8117`).
    pub player_is_dying: u32,
    /// `u8` processed analog X input (`Common.cpp:GetAnalogXPointer`, v1.0 `0x01FB7F18`).
    pub player_analog_x: u32,

    // --- Camera (`vcWork`) ---
    /// `f32` active camera FOV (`Common.cpp:GetCameraFOVPointer`, v1.0 `0x01F80FC0`).
    pub camera_fov: u32,
    /// `[f32; 3]` live `vcWork.cam_pos` eye (`cam_pos_y - 4`, v1.0 `0x01F8123C`).
    pub camera_eye_xyz: u32,
    /// `[f32; 3]` live `vcWork.watch_pos` target (`cam_pos_y + 0x38`, v1.0 `0x01F81278`).
    pub camera_target_xyz: u32,
    /// `[f32; 2]` live `vcWork.cam_mv_ang_x` (pitch) and `cam_mv_ang_y` (yaw) (`FUN_00519aa0`,
    /// `cam_pos_y + 0x50`, v1.0 `0x01F81290` = pitch, `0x01F81294` = yaw).
    pub camera_angles_xy: u32,

    // --- Fog ---
    /// `f32` depth-fog near plane (`FogAdjustments.cpp`, v1.0 `0x00942C34`).
    pub fog_near: u32,
    /// `f32` depth-fog far plane (`fog_near - 4`, v1.0 `0x00942C30`).
    pub fog_far: u32,
    /// `u32` active environment fog RGB (`FogAdjustments.cpp`, v1.0 `0x00942C20`).
    pub new_env_fog_rgb: u32,
    /// `u32` base environment fog RGB (`FogAdjustments.cpp`, v1.0 `0x01F7D634`).
    pub original_env_fog_rgb: u32,
    /// `f32` fog animation speed (`FogAdjustments.cpp`, v1.0 `0x01F7A68C`).
    pub fog_speed: u32,

    // --- Audio (SFX) ---
    /// `se_3d_channel_data[8]` (stride `0x20`, `FUN_00515d60` `SeCallReset`, v1.0 `0x01D7E9B8`).
    pub se_3d_channel_data: u32,
    /// `se_2d_manage_data[4]` (stride `0x28`, `FUN_00515d60` `SeCallReset`, v1.0 `0x01D7EBD8`).
    pub se_2d_manage_data: u32,
    /// `i32` `_se_3d_channel_max` (`FUN_00515d60`, v1.0 `0x01F80BA0`).
    pub se_3d_channel_max: u32,
    /// `i32` `_se_3d_channel_number` (`FUN_00515d60`, v1.0 `0x01D7EABC`).
    pub se_3d_channel_number: u32,
}

const SEARCH_WINDOW: u32 = 0x2000;

/// Resolve all verified global VAs dynamically from `pe`'s `.text` section.
pub fn resolve_addresses(pe: &PeImage) -> Result<ResolvedAddresses> {
    let binary_md5 = digest_hex(pe.bytes());
    let version = if binary_md5 == SH2PC_V10_MD5 {
        GameVersion::V10
    } else {
        GameVersion::Unknown
    };

    // StageID (`stg_overlay.c` `FUN_00495130` @ `0x00495130`: `0F B6 05 <ptr> E8 84 FD FF FF A3`)
    let stage_id = resolve_ptr(
        pe,
        "StageID",
        &[0x0049_5137, 0x0049_53D7, 0x0049_55E7],
        &[0xE8, 0x84, 0xFD, 0xFF, 0xFF, 0xA3],
        -0x04,
    )?;

    // RoomID (`Common.cpp:GetRoomIDPointer`: 0x0052A4A0 + 0xD7, prefix 83 3D)
    let room_id = resolve_ptr_with_prefix(
        pe,
        "RoomID",
        &[0x0052_A4A0, 0x0052_A7D0, 0x0052_A0F0],
        &[0x83, 0xF8, 0x04, 0x0F, 0x87, 0xCE, 0x00, 0x00, 0x00],
        0xD7,
        &[0x83, 0x3D],
    )?;

    // EventIndex (`Common.cpp:GetEventIndexPointer`)
    let event_index = resolve_ptr(
        pe,
        "EventIndex",
        &[0x0043_F28A, 0x0043_F44A],
        &[0x5E, 0xB8, 0x01, 0x00, 0x00, 0x00, 0x5B, 0xC3, 0x8B, 0xFF],
        -0x35,
    )?;

    // TransitionState (`Common.cpp:GetTransitionStatePointer`)
    let transition_state = resolve_ptr(
        pe,
        "TransitionState",
        &[0x0048_E87B, 0x0048_EB1B, 0x0048_ED2B],
        &[
            0x83, 0xF8, 0x19, 0x7E, 0x72, 0x83, 0xF8, 0x1A, 0x75, 0x05, 0xBF, 0x01, 0x00, 0x00,
            0x00, 0x39, 0x1D,
        ],
        0x2A,
    )?;

    // ChapterID (`Common.cpp:GetChapterIDPointer`)
    let chapter_id = resolve_ptr(
        pe,
        "ChapterID",
        &[0x0044_6A5F, 0x0044_6BFF],
        &[0x00, 0x83, 0xC4, 0x04, 0xC3, 0x6A, 0x04, 0xE8],
        -0x0D,
    )?;

    // ActionDifficulty & RiddleDifficulty (`Common.cpp:Get{Action,Riddle}DifficultyPointer`)
    let action_difficulty = resolve_ptr(
        pe,
        "ActionDifficulty",
        &[0x0055_768D, 0x0055_79BD, 0x0055_72DD],
        &[0x83, 0xC4, 0x18, 0x83, 0xF8, 0x1C, 0x74, 0x25],
        0x0A,
    )?;
    let riddle_difficulty = resolve_ptr(
        pe,
        "RiddleDifficulty",
        &[0x0046_BF90, 0x0046_C230, 0x0046_C440],
        &[0xEB, 0x27, 0x66, 0x3D, 0x32, 0x00, 0x75, 0x11],
        0x0A,
    )?;

    // CutsceneID / Pos / Timer (`Common.cpp`)
    let cutscene_id = resolve_ptr_with_prefix(
        pe,
        "CutsceneID",
        &[0x004A_0293, 0x004A_0543, 0x0049_FE03],
        &[
            0x8B, 0x56, 0x08, 0x89, 0x10, 0x5F, 0x5E, 0x5D, 0x83, 0xC4, 0x50, 0xC3,
        ],
        0x1D,
        &[0xA1],
    )?;
    let cutscene_pos = resolve_ptr(
        pe,
        "CutscenePos",
        &[0x004A_04DB, 0x004A_078B, 0x004A_004B],
        &[
            0x40, 0x88, 0x54, 0x24, 0x0B, 0x88, 0x4C, 0x24, 0x0A, 0x8B, 0x4C, 0x24, 0x08, 0x8B,
            0xD1, 0x89, 0x0D,
        ],
        0x11,
    )?;
    let cutscene_timer = resolve_ptr(
        pe,
        "CutsceneTimer",
        &[0x005A_CD68, 0x005A_D618, 0x005A_CF38],
        &[
            0x89, 0x44, 0x24, 0x00, 0x8B, 0x44, 0x24, 0x4C, 0x56, 0x8B, 0x74, 0x24, 0x4C, 0x83,
            0xC0, 0xF7,
        ],
        -0x04,
    )?;

    // FlashlightSwitch / InventoryStatus / ItemFlagBitfield (`Common.cpp`)
    let flashlight_switch = resolve_ptr(
        pe,
        "FlashlightSwitch",
        &[0x0043_ED25, 0x0043_EEE5],
        &[0x83, 0xF8, 0x33, 0x53, 0x56, 0x0F, 0x87],
        0x29,
    )?;
    let inventory_status = resolve_ptr(
        pe,
        "InventoryStatus",
        &[0x0047_6065, 0x0047_6305, 0x0047_6515],
        &[
            0x83, 0xF8, 0x03, 0x74, 0x08, 0x83, 0xF8, 0x01, 0x74, 0x03, 0x33, 0xC0, 0xC3, 0xB8,
            0x01, 0x00, 0x00, 0x00, 0xC3,
        ],
        -0x04,
    )?;
    let item_flag_bitfield = resolve_ptr(
        pe,
        "ItemFlagBitfield",
        &[0x0045_507D, 0x0045_52DD],
        &[0x8D, 0x50, 0x1C, 0x8B, 0x0A, 0x89, 0x0D],
        0x56,
    )?;
    let game_flag_bitfield = item_flag_bitfield.wrapping_add(0x200);
    let enemy_dead_flag_bitfield = game_flag_bitfield.wrapping_add(0x400);

    // SubCharacter pool (`Common.cpp:GetJamesPosXPointer`, `FUN_00538050`)
    let subchar_pool_base = resolve_ptr(
        pe,
        "SubCharPoolBase",
        &[0x0053_8070, 0x0053_83A0, 0x0053_7CC0],
        &[
            0x4A, 0x8D, 0x88, 0xCC, 0x02, 0x00, 0x00, 0x89, 0x88, 0x94, 0x01, 0x00, 0x00, 0x8B,
            0xC1, 0x75, 0xEF, 0x33, 0xC9, 0x89, 0x88, 0x94, 0x01, 0x00, 0x00, 0xB8,
        ],
        -0x10,
    )?;
    let subchar_free_head = subchar_pool_base.wrapping_add(0x5980);
    let subchar_active_head = subchar_pool_base.wrapping_add(0x5984);
    let subchar_active_count = subchar_pool_base.wrapping_add(0x598C);

    // PlayerWork.player (`FUN_00533e50`: `A1 <ptr> 83 C0 1C C3`; pattern starts at +5 = 0x00533E55)
    let player_ptr = resolve_ptr(
        pe,
        "PlayerWork.player",
        &[0x0053_3E55, 0x0053_4185, 0x0053_3AA5],
        &[0x83, 0xC0, 0x1C, 0xC3, 0x90, 0x90, 0x90],
        -0x04,
    )?;
    let player_is_dying = resolve_ptr(
        pe,
        "PlayerIsDying",
        &[0x0053_5948, 0x0053_5C78, 0x0053_5598],
        &[0xEB, 0x03, 0xF6, 0xC4, 0x41, 0x7A, 0x07, 0xC6, 0x05],
        0x09,
    )?;
    let player_analog_x = resolve_ptr(
        pe,
        "PlayerAnalogX",
        &[0x0054_EFDF, 0x0054_F30F, 0x0054_EC2F],
        &[
            0x83, 0xC4, 0x10, 0xDF, 0xE0, 0xF6, 0xC4, 0x05, 0x0F, 0x8A, 0x96,
        ],
        0x26,
    )?;

    // Camera (`Common.cpp:GetCameraFOVPointer`, `GetInGameCameraPosYPointer`, `FUN_00519aa0`)
    let camera_fov = resolve_ptr(
        pe,
        "CameraFOV",
        &[0x0048_978E, 0x0048_9A2E, 0x0048_9C3E],
        &[0x8D, 0x7C, 0x24, 0x3C, 0x50, 0xF3, 0xA5, 0xE8],
        0x0E,
    )?;
    let camera_pos_y = resolve_ptr(
        pe,
        "InGameCameraPosY",
        &[0x0051_55ED, 0x0051_591D, 0x0051_523D],
        &[
            0x8B, 0x08, 0x8B, 0x50, 0x04, 0x8B, 0x40, 0x08, 0x89, 0x44, 0x24, 0x0C, 0xA1,
        ],
        0x17,
    )?;
    let camera_eye_xyz = camera_pos_y.wrapping_sub(4);
    let camera_target_xyz = camera_pos_y.wrapping_add(0x38);
    let camera_angles_xy = camera_pos_y.wrapping_add(0x50);

    // Fog (`FogAdjustments.cpp`)
    let fog_near = resolve_ptr(
        pe,
        "FogNear",
        &[0x0047_9E71, 0x0047_A111, 0x0047_A321],
        &[
            0x8B, 0xF8, 0x81, 0xE7, 0xFF, 0x00, 0x00, 0x00, 0xC1, 0xE7, 0x10, 0x25, 0x00, 0xFF,
            0x00, 0xFF, 0x0B, 0xF7, 0x0B, 0xF0, 0x56,
        ],
        -0x1E,
    )?;
    let fog_far = fog_near.wrapping_sub(4);
    let new_env_fog_rgb = resolve_ptr(
        pe,
        "NewEnvFogRGB",
        &[0x0047_98ED, 0x0047_9B8D, 0x0047_9D9D],
        &[0x90, 0x90, 0x90, 0x8B, 0x44, 0x24, 0x04, 0x8B, 0x0D],
        0x09,
    )?;
    let original_env_fog_rgb = resolve_ptr(
        pe,
        "OriginalEnvFogRGB",
        &[0x0050_221D, 0x0050_254D, 0x0050_1E6D],
        &[0x90, 0x90, 0x90, 0x81, 0xEC, 0xB4, 0x02, 0x00, 0x00, 0xA1],
        0x0A,
    )?;
    let fog_speed = resolve_ptr(
        pe,
        "FogSpeed",
        &[0x0048_683D, 0x0048_6ADD, 0x0048_6CED],
        &[
            0xD9, 0x5C, 0x24, 0x5C, 0xD9, 0xC9, 0xD8, 0x44, 0x24, 0x60, 0xD9, 0x5C, 0x24, 0x60,
            0xDB, 0x44, 0x24, 0x44, 0xD8, 0x3D,
        ],
        0x14,
    )?;

    // Audio (`FUN_00515d60` `SeCallReset`)
    let se_reset_sig = [
        0xEB, 0x09, 0x8D, 0xA4, 0x24, 0x00, 0x00, 0x00, 0x00, 0x8B, 0xFF, 0xC7, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x83, 0xC0, 0x28, 0x3D,
    ];
    let se_reset_va = find_by_hints(
        pe,
        "SeCallReset",
        &[0x0051_5D65, 0x0051_6095, 0x0051_59B5],
        &se_reset_sig,
    )?;
    let se_2d_manage_data = read_u32_at_delta(pe, "se_2d_manage_data", se_reset_va, -0x04)?;
    let se_3d_channel_max = read_u32_at_delta(pe, "se_3d_channel_max", se_reset_va, 0x1D)?;
    let se_3d_channel_number = read_u32_at_delta(pe, "se_3d_channel_number", se_reset_va, 0x27)?;
    let se_3d_channel_data = read_u32_at_delta(pe, "se_3d_channel_data", se_reset_va, 0x30)?;

    Ok(ResolvedAddresses {
        version,
        binary_md5,
        stage_id,
        room_id,
        event_index,
        transition_state,
        chapter_id,
        action_difficulty,
        riddle_difficulty,
        cutscene_id,
        cutscene_pos,
        cutscene_timer,
        flashlight_switch,
        inventory_status,
        item_flag_bitfield,
        game_flag_bitfield,
        enemy_dead_flag_bitfield,
        subchar_pool_base,
        subchar_free_head,
        subchar_active_head,
        subchar_active_count,
        player_ptr,
        player_is_dying,
        player_analog_x,
        camera_fov,
        camera_eye_xyz,
        camera_target_xyz,
        camera_angles_xy,
        fog_near,
        fog_far,
        new_env_fog_rgb,
        original_env_fog_rgb,
        fog_speed,
        se_3d_channel_data,
        se_2d_manage_data,
        se_3d_channel_max,
        se_3d_channel_number,
    })
}

fn find_by_hints(pe: &PeImage, symbol: &'static str, hints: &[u32], pattern: &[u8]) -> Result<u32> {
    for &hint in hints {
        if let Some(va) = pe.find_unique_near_va(hint, SEARCH_WINDOW, pattern) {
            return Ok(va);
        }
    }
    Err(BridgeError::SignatureNotFound {
        symbol,
        reason: format!("pattern not uniquely matched near hints {:08X?}", hints),
    })
}

fn read_u32_at_delta(pe: &PeImage, symbol: &'static str, base_va: u32, delta: i32) -> Result<u32> {
    let target_va = base_va.wrapping_add(delta as u32);
    pe.read_u32_va(target_va)
        .ok_or_else(|| BridgeError::SignatureNotFound {
            symbol,
            reason: format!("unmapped target VA 0x{target_va:08X}"),
        })
}

fn resolve_ptr(
    pe: &PeImage,
    symbol: &'static str,
    hints: &[u32],
    pattern: &[u8],
    delta: i32,
) -> Result<u32> {
    let va = find_by_hints(pe, symbol, hints, pattern)?;
    read_u32_at_delta(pe, symbol, va, delta)
}

fn resolve_ptr_with_prefix(
    pe: &PeImage,
    symbol: &'static str,
    hints: &[u32],
    pattern: &[u8],
    delta: i32,
    prefix: &[u8],
) -> Result<u32> {
    let va = find_by_hints(pe, symbol, hints, pattern)?;
    let check_va = va.wrapping_add(delta as u32);
    let actual =
        pe.read_bytes_va(check_va, prefix.len())
            .ok_or_else(|| BridgeError::SignatureNotFound {
                symbol,
                reason: format!("unmapped prefix VA 0x{check_va:08X}"),
            })?;
    if actual != prefix {
        return Err(BridgeError::SignatureNotFound {
            symbol,
            reason: format!(
                "prefix mismatch at 0x{check_va:08X}: expected {prefix:02X?}, got {actual:02X?}"
            ),
        });
    }
    read_u32_at_delta(pe, symbol, check_va, prefix.len() as i32)
}
