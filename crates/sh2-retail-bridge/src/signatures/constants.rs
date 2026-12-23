//! Verified `sh2pc.exe` struct offsets, table dimensions, and `SLUS_202.28` `Effect2` class names.
//!
//! Every constant in this module is verified directly against `sh2pc.exe` v1.0 (`SH2V_10`, MD5
//! `37caa31bdb473d9019be2491bd8dc914`), `docs/decomp/sh2pc/`, and `SLUS_202.28`.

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

/// Offset of base-layer Q12 fixed-point animation frame (`u32`, `0x220 + 0x18`) (`FUN_00539480`).
pub const SUBCHAR_OFF_ANIM_FRAME_Q12: u32 = 0x238;
/// Offset of base-layer current absolute `.anm` keyframe A (`u16`, `0x220 + 0x2C`) (`FUN_00539360`).
pub const SUBCHAR_OFF_ANIM_KEYFRAME_A: u32 = 0x24C;
/// Offset of base-layer next absolute `.anm` keyframe B (`u16`, `0x220 + 0x2E`) (`FUN_00539360`).
pub const SUBCHAR_OFF_ANIM_KEYFRAME_B: u32 = 0x24E;
/// Offset of base-layer animation blend/transition byte (`u8`, `0x220 + 0x31`; `0x0A` = transitioning)
/// (`FUN_00539360`).
pub const SUBCHAR_OFF_ANIM_TRANSITION_STATE: u32 = 0x251;
/// Offset of base-layer previous `shAnimeTable*` (`u32`, `0x220 + 0x34`) (`FUN_00539360`).
pub const SUBCHAR_OFF_ANIM_PREV_TABLE_PTR: u32 = 0x254;
/// Offset of base-layer active `shAnimeTable*` (`u32`, `0x220 + 0x38` = `600`) (`FUN_005394f0`).
pub const SUBCHAR_OFF_ANIM_TABLE_PTR: u32 = 0x258;

/// Offset of `anim_id` (`i16`) inside an `shAnimeTable` entry (`sh2pc_00530000.c:649`).
pub const ANIME_TABLE_OFF_ID: u32 = 0x00;
/// Offset of `start_frame` (`u16`) inside an `shAnimeTable` entry (`FUN_00539360`).
pub const ANIME_TABLE_OFF_START_FRAME: u32 = 0x06;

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
/// Byte length of `ItemFlagBitfield` (`0x01F7A7E0`, 256 bits = 32 bytes).
pub const ITEM_FLAG_BYTES: usize = 0x20;

/// `Effect2` (`hh_class_manager`) class count in `sh2pc.exe` (`FUN_004cabb0`: `push 0x39` = 57).
pub const EFFECT2_CLASS_COUNT: usize = 0x39;
/// `Effect2` (`hh_class_manager`) instance pool slot count (`FUN_004cabb0`: `push 0x258` = 600).
pub const EFFECT2_INSTANCE_MAX: usize = 600;
/// `Effect2` (`HH_Object_Instance`) struct stride (`FUN_004cb1d0`: `0x58` bytes = 88 bytes).
pub const EFFECT2_INSTANCE_STRIDE: u32 = 0x58;
/// Offset of `Object_Group_Info.initialized_flag` (`u32`, `FUN_004cab40` / `FUN_004cb2a0`).
pub const EFFECT2_GROUP_OFF_INITIALIZED: u32 = 0x38;

/// Offset of `HH_Object_Instance.class_id` (`u32`, `FUN_004cb0d0`).
pub const EFFECT2_INST_OFF_CLASS_ID: u32 = 0x00;
/// Offset of `HH_Object_Instance.handle` (`u32`, `hh_class_manager.c`).
pub const EFFECT2_INST_OFF_HANDLE: u32 = 0x04;
/// Offset of `HH_Object_Instance.pos` (`[f32; 3]`, world mm; `hh_class_blood_00.c:151`,
/// `hh_class_flame_00.c:203`).
pub const EFFECT2_INST_OFF_POS: u32 = 0x10;
/// Offset of `HH_Object_Instance.data_block_ptr` (`u32`, `FUN_004cb0d0` `piVar9[0x12]`).
pub const EFFECT2_INST_OFF_DATA_BLOCK: u32 = 0x48;
/// Offset of `HH_Object_Instance.timer` (`f32`, seconds; `SLUS_202.28` `InstanceManager:141`).
pub const EFFECT2_INST_OFF_TIMER: u32 = 0x4C;
/// Offset of `HH_Object_Instance.next` (`u32`, linked-list next; `FUN_004cb1d0`).
pub const EFFECT2_INST_OFF_NEXT: u32 = 0x54;

/// Verified `SLUS_202.28` (`0x00370560`) `Effect2` class names (`0..48`).
///
/// Retail `sh2pc.exe` extends this table to `0x39` (57) classes; IDs `48..57` return `"Class_NN"`.
pub fn effect2_class_name(class_id: u32) -> &'static str {
    match class_id {
        0 => "None",
        1 => "Plural_Phenomenon_00",
        2 => "Plural_Phenomenon_01",
        3 => "Blood_Pool_Phenomenon_00",
        4 => "Blood_Pool_Phenomenon_01",
        5 => "Blood_Splash_Phenomenon_00",
        6 => "Blood_Splash_Phenomenon_01",
        7 => "Blood_Splash_Phenomenon_02",
        8 => "Blood_Stick_00",
        9 => "Blood_FootMark_00",
        10 => "Blood_00",
        11 => "Blood_01",
        12 => "Blood_02",
        13 => "Blood_03",
        14 => "Blood_04",
        15 => "Blood_05",
        16 => "Raise_Dust_Phenomenon_00",
        17 => "Dust_00",
        18 => "Water_Splash_Phenomenon_00",
        19 => "Water_20",
        20 => "Glass_Break_Phenomenon_00",
        21 => "GlassPiece_00",
        22 => "Boat_Mask",
        23 => "Water_00",
        24 => "Water_01",
        25 => "Water_02",
        26 => "Water_03",
        27 => "Water_04",
        28 => "Water_06",
        29 => "Water_07",
        30 => "Water_08",
        31 => "Water_09",
        32 => "Water_10",
        33 => "Water_11",
        34 => "Water_12",
        35 => "Water_13",
        36 => "Water_14",
        37 => "Water_15",
        38 => "Water_30",
        39 => "Water_80",
        40 => "Water_90",
        41 => "Water_Pool_00",
        42 => "Fire_Phenomenon_00",
        43 => "Flame_00",
        44 => "Flame_01",
        45 => "Flame_02",
        46 => "Flame_03",
        47 => "Smoke_00",
        _ => "RetailExtraClass",
    }
}
