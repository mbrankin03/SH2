//! Safe, guarded retail memory write operations and `reports/.../telemetry.json` importer
//! (`SH2-402`, Phase 3 of `docs/10_RETAIL_PARITY_BRIDGE_AND_DEBUG_SPEC.md`).
//!
//! Every write function accepts a [`MemoryWriter`] which enforces [`crate::BridgeError::WriteModeDisarmed`]
//! unless explicitly armed by the user.

use std::path::Path;

use serde::Deserialize;

use crate::process::{MemoryReader, MemoryWriter};
use crate::signatures::{
    ResolvedAddresses, GAME_FLAG_BYTES, ITEM_FLAG_BYTES, SUBCHAR_OFF_DAMAGE, SUBCHAR_OFF_HP,
    SUBCHAR_OFF_POS, SUBCHAR_OFF_ROT,
};
use crate::{BridgeError, Result};

/// Subset of fields imported from a `reports/<date>/<id>/telemetry.json` playtest bundle.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PlaytestReportImport {
    /// Human-readable report ID.
    #[serde(default)]
    pub report_id: String,
    /// Active stage ID (`1..=58`), if recorded.
    #[serde(default)]
    pub stage_id: Option<u8>,
    /// Canonical room code (e.g., `"er01"`, `"ob01"`, `"wp01"`), if recorded.
    #[serde(default)]
    pub room_id: Option<String>,
    /// Player world position in PS2 millimeters `[X, Y, Z]`.
    #[serde(default)]
    pub player_pos_mm: [f32; 3],
    /// Player facing yaw in degrees (`BugReportTelemetry::player_yaw_deg`).
    #[serde(default)]
    pub player_yaw_deg: Option<f32>,
    /// Player facing yaw in radians (optional override).
    #[serde(default)]
    pub player_yaw_rad: Option<f32>,
    /// Optional camera eye in PS2 millimeters.
    #[serde(default)]
    pub camera_eye_mm: Option<[f32; 3]>,
    /// Optional camera look-at target in PS2 millimeters.
    #[serde(default)]
    pub camera_target_mm: Option<[f32; 3]>,
    /// Optional tester note.
    #[serde(default)]
    pub note: String,
}

impl PlaytestReportImport {
    /// Resolve player facing yaw in radians from `player_yaw_rad` or `player_yaw_deg`.
    #[must_use]
    pub fn resolved_yaw_rad(&self) -> f32 {
        self.player_yaw_rad
            .or_else(|| self.player_yaw_deg.map(f32::to_radians))
            .unwrap_or(0.0)
    }
}

/// Parse a `reports/<date>/<id>/telemetry.json` file for 1-click retail warp/teleport sync.
pub fn import_playtest_telemetry_json(path: &Path) -> Result<PlaytestReportImport> {
    let text = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&text)?)
}

/// Teleport the active player `SubCharacter` in place to `(pos_mm, yaw_rad)`.
pub fn teleport_player<W: MemoryWriter>(
    writer: &W,
    player_va: u32,
    pos_mm: [f32; 3],
    yaw_rad: f32,
) -> Result<()> {
    writer.write_f32_array(player_va.wrapping_add(SUBCHAR_OFF_POS), pos_mm)?;
    writer.write_f32(player_va.wrapping_add(SUBCHAR_OFF_ROT + 4), yaw_rad)?;
    Ok(())
}

/// Top-level `GameMain` (`sh2pc.exe` `FUN_00402d00` `0x00402d00` `DAT_00932174` at
/// `event_index - 4`; PS2 `GameMain` `0x0020a860` `_DAT_010f0884`) state for the opening attract
/// FMV (`FUN_0043e590` -> `FUN_0043dd10(1)` blocking Bink loop while `DAT_00932178 == 0`).
pub const GAME_MODE_OPENING_MOVIE: u32 = 0x0c;

/// Returns `true` when `sh2pc.exe` `event_index` (`DAT_00932178`, `0x00932178`) is in an
/// in-game FMV init/playback state inside `FUN_00401fc0` (`0x00401fc0`, PS2 `PlayableMain`
/// `0x0020b3c0`):
/// - `0x0e`: FMV wait-ready (`FUN_0043dbd0`, PS2 `MovieWaitReady` `case 0xd`), which advances
///   directly to `0x0f`.
/// - `0x0f`: Bink FMV playback (`FUN_0043e5e0` -> `FUN_0043dd10(0)`, PS2 `MovieMain`
///   `case 0xe`), which runs the blocking Bink loop and resets `DAT_00932178 = 4` on exit.
///   (`FUN_004a3040` at `0x004a3040` can also write `0x0f` directly.)
///
/// Warping mid-FMV corrupts the transition state machine and can crash `sh2pc.exe`.
#[must_use]
pub const fn is_fmv_playback_event_index(event_index: u32) -> bool {
    matches!(event_index, 0x0e | 0x0f)
}

/// Returns `true` when either the top-level `GameMain` mode (`DAT_00932174`) is the opening
/// attract movie (`0x0c`, `FUN_00402d00` `0x00402d00` / PS2 `GameMain` `0x0020a860`) or the
/// `PlayableMain` sub-state (`DAT_00932178`) is FMV wait-ready/playback (`0x0e | 0x0f`,
/// `FUN_00401fc0` `0x00401fc0`).
#[must_use]
pub const fn is_fmv_playback_state(game_mode: u32, event_index: u32) -> bool {
    game_mode == GAME_MODE_OPENING_MOVIE || is_fmv_playback_event_index(event_index)
}

/// Read live `DAT_00932174` (`event_index - 4`) and `DAT_00932178` (`event_index`) and return
/// `Some(reason)` when `sh2pc.exe` is currently in an FMV init/playback state.
///
/// Shared across CLI/RPC (`include_force_hint = true`), GUI trainer, and `warp-capture`
/// (`include_force_hint = false`) so error formatting and state checks never drift.
pub fn check_fmv_playback_guard<R: MemoryReader>(
    reader: &R,
    addrs: &ResolvedAddresses,
    include_force_hint: bool,
) -> Result<Option<String>> {
    let game_mode = reader.read_u32(addrs.event_index.wrapping_sub(4))?;
    let event_index = reader.read_u32(addrs.event_index)?;
    if !is_fmv_playback_state(game_mode, event_index) {
        return Ok(None);
    }
    let state_desc = if game_mode == GAME_MODE_OPENING_MOVIE {
        format!("opening movie game_mode={game_mode:#x}, event_index={event_index:#x}")
    } else {
        format!("event_index={event_index:#x}")
    };
    let suffix = if include_force_hint {
        "; wait for cutscene/FMV to finish or pass --force"
    } else {
        "; wait for cutscene/FMV to finish"
    };
    Ok(Some(format!(
        "refusing warp during FMV playback ({state_desc}){suffix}"
    )))
}

/// First *Born from a Wish* (Maria sub-scenario) stage ID (`53` = `stg_bw_opening`, `54..=58` =
/// Town West Night, Baldwin Mansion 1F/2F/3F, BFaW Ending).
pub const BORN_FROM_A_WISH_FIRST_STAGE_ID: u8 = 53;

/// Guarded wrapper around [`trigger_stage_room_warp`] that checks [`check_fmv_playback_guard`]
/// (`DAT_00932174 == 0x0c` or `DAT_00932178 == 0x0e | 0x0f`) first and returns
/// [`BridgeError::InvalidArgs`] before writing any process memory when `!force`.
#[allow(clippy::too_many_arguments)]
pub fn trigger_stage_room_warp_guarded<R: MemoryReader, W: MemoryWriter>(
    reader: &R,
    writer: &W,
    addrs: &ResolvedAddresses,
    current_stage_id: u8,
    target_stage_id: u8,
    pos_mm: [f32; 3],
    yaw_rad: f32,
    force: bool,
) -> Result<()> {
    if !force {
        if let Some(msg) = check_fmv_playback_guard(reader, addrs, true)? {
            return Err(BridgeError::InvalidArgs(msg));
        }
    }
    trigger_stage_room_warp(
        writer,
        addrs,
        current_stage_id,
        target_stage_id,
        pos_mm,
        yaw_rad,
    )
}

/// Trigger a clean `sh2pc.exe` stage/room reload via `FUN_004017e0` (`0x004017E0`):
/// 1. Writes target spawn `(X, Y, Z)` to `warp_spawn_pos` (`0x01DB9610`) and `Yaw` to
///    `warp_spawn_yaw` (`0x01DB961C`).
/// 2. Writes `target_stage_id` (`1..=58`) to `StageID` (`0x01DBBF80`) and updates `ChapterID`
///    (`0x01DBC00C`, `CHAPTER_MAIN_SCENARIO = 0` for `1..=52`, `CHAPTER_BORN_FROM_A_WISH = 1`
///    for `53..=58`) so `sh2pc.exe` routes `bg2/` / `chr2/` assets cleanly on BFaW warps.
/// 3. Writes `stage_load_substep` (`0x0093217C`): `0` for cross-stage reload (runs
///    `FUN_00495130` to load `.map`/`.cld`/`.cam`/`.fcl`) or `4` for same-stage room warp
///    (jumps directly to `FUN_005396c0` teleport + room init).
/// 4. Writes `EventIndex` (`0x00932178`) = `1` to initiate the clean state machine transition.
pub fn trigger_stage_room_warp<W: MemoryWriter>(
    writer: &W,
    addrs: &ResolvedAddresses,
    current_stage_id: u8,
    target_stage_id: u8,
    pos_mm: [f32; 3],
    yaw_rad: f32,
) -> Result<()> {
    if !(1..=58).contains(&target_stage_id) {
        return Err(BridgeError::InvalidArgs(format!(
            "target_stage_id {target_stage_id} out of valid range 1..=58"
        )));
    }
    let chapter_id = u8::from(target_stage_id >= BORN_FROM_A_WISH_FIRST_STAGE_ID);
    writer.write_f32_array(addrs.warp_spawn_pos, pos_mm)?;
    writer.write_f32(addrs.warp_spawn_yaw, yaw_rad)?;
    writer.write_u8(addrs.stage_id, target_stage_id)?;
    writer.write_u8(addrs.chapter_id, chapter_id)?;
    let substep: u32 = if current_stage_id == target_stage_id {
        4
    } else {
        0
    };
    // `sh2pc.exe` `0x00402e58` (`LAB_0040323b`): `DAT_00932174` (`event_index - 4`) must be
    // `0x0D` (In-Game mode) so warping works autonomously even from the Logo/Title Screen.
    writer.write_u32(addrs.event_index.wrapping_sub(4), 0x0d)?;
    writer.write_u32(addrs.stage_load_substep, substep)?;
    writer.write_u32(addrs.event_index.wrapping_add(8), 0)?;
    writer.write_u32(addrs.event_index, 1)?;
    Ok(())
}

/// Set or clear a single bit (`0..8192`) inside `GameFlagBitfield` (`ev_flag`, `0x01F7A9E0`).
pub fn set_game_flag_bit<R: MemoryReader, W: MemoryWriter>(
    reader: &R,
    writer: &W,
    addrs: &ResolvedAddresses,
    bit_index: usize,
    value: bool,
) -> Result<()> {
    set_bit_in_field(
        reader,
        writer,
        addrs.game_flag_bitfield,
        GAME_FLAG_BYTES * 8,
        bit_index,
        value,
    )
}

/// Set or clear a single bit (`0..256`) inside `ItemFlagBitfield` (`0x01F7A7E0`).
pub fn set_item_flag_bit<R: MemoryReader, W: MemoryWriter>(
    reader: &R,
    writer: &W,
    addrs: &ResolvedAddresses,
    bit_index: usize,
    value: bool,
) -> Result<()> {
    set_bit_in_field(
        reader,
        writer,
        addrs.item_flag_bitfield,
        ITEM_FLAG_BYTES * 8,
        bit_index,
        value,
    )
}

fn set_bit_in_field<R: MemoryReader, W: MemoryWriter>(
    reader: &R,
    writer: &W,
    base_va: u32,
    max_bits: usize,
    bit_index: usize,
    value: bool,
) -> Result<()> {
    if bit_index >= max_bits {
        return Err(BridgeError::InvalidArgs(format!(
            "flag bit {bit_index} out of range 0..{max_bits}"
        )));
    }
    let byte_off = (bit_index / 8) as u32;
    let mask = 1u8 << (bit_index % 8);
    let va = base_va.wrapping_add(byte_off);
    let mut byte = reader.read_u8(va)?;
    if value {
        byte |= mask;
    } else {
        byte &= !mask;
    }
    writer.write_u8(va, byte)
}

/// Toggle `FlashlightSwitch` (`0x01F7A806`).
pub fn set_flashlight<W: MemoryWriter>(
    writer: &W,
    addrs: &ResolvedAddresses,
    on: bool,
) -> Result<()> {
    writer.write_u8(addrs.flashlight_switch, u8::from(on))
}

/// Write a `SubCharacter`'s current HP (`+0x13C`) and optionally clear pending damage (`+0x11C`).
pub fn set_actor_hp<W: MemoryWriter>(
    writer: &W,
    actor_va: u32,
    hp: f32,
    clear_pending_damage: bool,
) -> Result<()> {
    writer.write_f32(actor_va.wrapping_add(SUBCHAR_OFF_HP), hp)?;
    if clear_pending_damage {
        writer.write_f32(actor_va.wrapping_add(SUBCHAR_OFF_DAMAGE), 0.0)?;
    }
    Ok(())
}

/// Overwrite live `vcWork` camera eye (`0x01F8123C`), target (`0x01F81278`), and FOV (`0x01F80FC0`).
pub fn write_camera_pose<W: MemoryWriter>(
    writer: &W,
    addrs: &ResolvedAddresses,
    eye_mm: [f32; 3],
    target_mm: [f32; 3],
    fov: f32,
) -> Result<()> {
    writer.write_f32_array(addrs.camera_eye_xyz, eye_mm)?;
    writer.write_f32_array(addrs.camera_target_xyz, target_mm)?;
    writer.write_f32(addrs.camera_fov, fov)?;
    Ok(())
}

/// Read a single bit from a raw byte slice (`bit_index` in LSB-first order).
#[must_use]
pub fn get_bit(bytes: &[u8], bit_index: usize) -> bool {
    let byte_idx = bit_index / 8;
    let bit_mask = 1u8 << (bit_index % 8);
    bytes.get(byte_idx).is_some_and(|b| (*b & bit_mask) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::MockMemory;
    use crate::signatures::GameVersion;

    fn dummy_addrs() -> ResolvedAddresses {
        ResolvedAddresses {
            version: GameVersion::V10,
            binary_md5: String::new(),
            stage_id: 0x01DB_BF80,
            room_id: 0x01FB_7DAC,
            event_index: 0x0093_2178,
            stage_load_substep: 0x0093_217C,
            warp_spawn_pos: 0x01DB_9610,
            warp_spawn_yaw: 0x01DB_961C,
            transition_state: 0x01F7_D490,
            chapter_id: 0x01DB_C00C,
            action_difficulty: 0x01DB_BFF4,
            riddle_difficulty: 0x01DB_BFF5,
            cutscene_id: 0x01F7_A7C4,
            cutscene_pos: 0x0094_E064,
            cutscene_timer: 0x01F7_A7B8,
            flashlight_switch: 0x01F7_A806,
            inventory_status: 0x0094_23C0,
            item_flag_bitfield: 0x01F7_A7E0,
            game_flag_bitfield: 0x01F7_A9E0,
            enemy_dead_flag_bitfield: 0x01F7_ADE0,
            subchar_pool_base: 0x01FB_1000,
            subchar_free_head: 0x01FB_6980,
            subchar_active_head: 0x01FB_6984,
            subchar_active_count: 0x01FB_698C,
            player_ptr: 0x01FB_7C80,
            player_is_dying: 0x01FB_8117,
            player_analog_x: 0x01FB_7F18,
            camera_fov: 0x01F8_0FC0,
            camera_eye_xyz: 0x01F8_123C,
            camera_target_xyz: 0x01F8_1278,
            camera_angles_xy: 0x01F8_1290,
            fog_near: 0x0094_2C34,
            fog_far: 0x0094_2C30,
            new_env_fog_rgb: 0x0094_2C20,
            original_env_fog_rgb: 0x01F7_D634,
            fog_speed: 0x01F7_A68C,
            se_3d_channel_data: 0x01D7_E9B8,
            se_2d_manage_data: 0x01D7_EBD8,
            se_3d_channel_max: 0x01F8_0BA0,
            se_3d_channel_number: 0x01D7_EABC,
            bgm_current_id: 0x01F8_0BC0,
            effect2_object_group_info: 0x0096_35B0,
            effect2_hierarchy_heads: 0x0096_34C8,
            effect2_instance_table: 0x0095_62F8,
        }
    }

    #[test]
    fn disarmed_writer_rejects_all_mutations() {
        let mem = MockMemory::default();
        let addrs = dummy_addrs();
        let err = trigger_stage_room_warp(&mem, &addrs, 1, 3, [10.0, 0.0, 20.0], 1.5)
            .expect_err("must reject when disarmed");
        assert!(matches!(err, BridgeError::WriteModeDisarmed));
    }

    #[test]
    fn armed_warp_sets_substep_0_cross_stage_and_4_same_stage() {
        let mut mem = MockMemory::default();
        mem.set_armed(true);
        let addrs = dummy_addrs();

        trigger_stage_room_warp(&mem, &addrs, 1, 3, [100.0, -50.0, 200.0], 0.75).unwrap();
        assert_eq!(mem.read_u8(addrs.stage_id).unwrap(), 3);
        assert_eq!(mem.read_u8(addrs.chapter_id).unwrap(), 0);
        assert_eq!(mem.read_u32(addrs.stage_load_substep).unwrap(), 0);
        assert_eq!(mem.read_u32(addrs.event_index).unwrap(), 1);
        assert_eq!(
            mem.read_f32_array::<3>(addrs.warp_spawn_pos).unwrap(),
            [100.0, -50.0, 200.0]
        );
        assert!((mem.read_f32(addrs.warp_spawn_yaw).unwrap() - 0.75).abs() < 1e-6);

        trigger_stage_room_warp(&mem, &addrs, 3, 3, [10.0, 0.0, 20.0], 0.0).unwrap();
        assert_eq!(mem.read_u32(addrs.stage_load_substep).unwrap(), 4);

        // Born from a Wish stages (`53..=58`) must write `chapter_id = 1`.
        trigger_stage_room_warp(&mem, &addrs, 3, 55, [-18800.0, 0.0, 20866.0], 3.92).unwrap();
        assert_eq!(mem.read_u8(addrs.stage_id).unwrap(), 55);
        assert_eq!(mem.read_u8(addrs.chapter_id).unwrap(), 1);
        assert_eq!(mem.read_u32(addrs.stage_load_substep).unwrap(), 0);
    }

    #[test]
    fn fmv_state_classifier_and_guarded_warp() {
        assert!(!is_fmv_playback_event_index(0x04));
        assert!(!is_fmv_playback_event_index(0x0d));
        assert!(is_fmv_playback_event_index(0x0e));
        assert!(is_fmv_playback_event_index(0x0f));
        assert!(!is_fmv_playback_event_index(0x10));
        assert!(!is_fmv_playback_event_index(0x10e));
        assert!(is_fmv_playback_state(GAME_MODE_OPENING_MOVIE, 0));
        assert!(!is_fmv_playback_state(0x07, 0));

        let addrs = dummy_addrs();
        for (mode, ev) in [(0x0du32, 0x0eu32), (0x0d, 0x0f), (0x0c, 0x00)] {
            let mut mem = MockMemory::default();
            mem.set_armed(true);
            mem.insert(
                addrs.event_index.wrapping_sub(4),
                mode.to_le_bytes().to_vec(),
            );
            mem.insert(addrs.event_index, ev.to_le_bytes().to_vec());
            let err = trigger_stage_room_warp_guarded(
                &mem,
                &mem,
                &addrs,
                1,
                3,
                [10.0, 0.0, 20.0],
                0.5,
                false,
            )
            .expect_err("guarded warp must refuse mid-FMV without force");
            assert!(matches!(err, BridgeError::InvalidArgs(ref m) if m.contains("FMV")));
            assert_eq!(
                mem.read_u32(addrs.event_index.wrapping_sub(4)).unwrap(),
                mode
            );
            assert_eq!(mem.read_u32(addrs.event_index).unwrap(), ev);
            assert!(mem.read_u8(addrs.stage_id).is_err());

            trigger_stage_room_warp_guarded(&mem, &mem, &addrs, 1, 3, [10.0, 0.0, 20.0], 0.5, true)
                .expect("force must bypass FMV guard");
            assert_eq!(mem.read_u8(addrs.stage_id).unwrap(), 3);
            assert_eq!(
                mem.read_u32(addrs.event_index.wrapping_sub(4)).unwrap(),
                0x0d
            );
            assert_eq!(mem.read_u32(addrs.event_index).unwrap(), 1);
        }

        // Title screen (0x07) and upper-byte event_index (0x10e) must not be blocked.
        for (mode, ev) in [(0x07u32, 0x00u32), (0x0d, 0x10e)] {
            let mut mem = MockMemory::default();
            mem.set_armed(true);
            mem.insert(
                addrs.event_index.wrapping_sub(4),
                mode.to_le_bytes().to_vec(),
            );
            mem.insert(addrs.event_index, ev.to_le_bytes().to_vec());
            assert_eq!(check_fmv_playback_guard(&mem, &addrs, false).unwrap(), None);
        }
    }

    #[test]
    fn game_flag_bit_toggle_roundtrip() {
        let mut mem = MockMemory::default();
        mem.insert(0x01F7_A9E0, vec![0u8; GAME_FLAG_BYTES]);
        mem.set_armed(true);
        let addrs = dummy_addrs();

        set_game_flag_bit(&mem, &mem, &addrs, 37, true).unwrap();
        assert_eq!(mem.read_u8(0x01F7_A9E0 + 4).unwrap(), 1 << 5);
        set_game_flag_bit(&mem, &mem, &addrs, 37, false).unwrap();
        assert_eq!(mem.read_u8(0x01F7_A9E0 + 4).unwrap(), 0);
    }
}
