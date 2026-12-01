//! Stage 5 (`stg_town_east.c`, Silent Hill Town East) Vachss Road tunnel first-encounter
//! (`saisho_c` / `saisho_d` / `saisho`) constants and `ev_prog[5..=7]` helpers.
//!
//! Disassembled 1:1 from retail `sh2pc.exe` (`0x0059d850`, `0x0059da00`, `0x0059db70`,
//! `Event_List` `0x008e3ee8`, `Enemy_List` `0x008e6298`) and verified against PS2 prototype
//! `SLUS_202.28` (`en_scu.c` `enSCUInitData` `0x001603b0`, `enSCUCtrlDamage` `0x00162bf0`,
//! `Event/chara_admin.c` `CharaAdminEnemyEntryCondition` `0x001cc8b0`).

use super::stage_programs::ProgTickOut;
use super::{CameraOverrideCommand, EventFlags, ProgContext, PROG_KEY_B};
use crate::campaign::{ScriptedEnemyDespawn, ScriptedEnemySpawn};
use crate::types::EventCamSetData;

/// `DramaDemo` number `42` (`0x2a`, `machi.dds`, `sh2pc.exe` `0x008e6b58` / `0x007dc538` ->
/// `0x0065c8a8` `"data/demo/machi/machi.dds"`, `ev_prog[3]` `0x0059d320`): Town East `cb05`
/// blood-trail / Lying Figure silhouette sighting cutscene.
pub const STG5_BLOOD_TRAIL_DEMO_NO: u32 = 42;

/// Event flag `39` (`0x27`, `Event_List[2]` `0x008e3f08`): set when Stage 5 `ev_prog[3]`
/// (`0x0059d320`, Town East `cb05` blood-trail sighting) finishes.
pub const STG5_FLAG_BLOOD_TRAIL_SEEN: usize = 39;

/// Scripted camera eye `[x, y, z]` in PS2 mm for Stage 5 `ev_prog[3]` (`sh2pc.exe` `0x008e6b24`,
/// passed to `vcSetEventCamParamRefView` `0x0051d280` at `0x0059d3bc`).
pub const STG5_BLOOD_TRAIL_CAM_EYE: [f32; 3] = [1350.0, -1480.0, -40_540.0];

/// Scripted camera watch target `[x, y, z]` in PS2 mm for Stage 5 `ev_prog[3]` (`sh2pc.exe`
/// `0x008e6b34`, bit-exact `0x44d56c79, 0xc47c26d8, 0xc71b35bd`).
pub const STG5_BLOOD_TRAIL_CAM_WATCH: [f32; 3] = [
    f32::from_bits(0x44d5_6c79),
    f32::from_bits(0xc47c_26d8),
    f32::from_bits(0xc71b_35bd),
];

/// Scripted camera roll angle in radians (`0x3ea35ce2` = `0.319068 rad`, `sh2pc.exe` `0x008e6b54`).
pub const STG5_BLOOD_TRAIL_CAM_ROLL: f32 = f32::from_bits(0x3ea3_5ce2);

/// Initial James position `[x, y, z]` in PS2 mm at `ev_prog[3]` step `0x00` (`sh2pc.exe`
/// `0x008e6b80`, `CharaSetPos` `0x005396c0` at `0x0059d37b`).
pub const STG5_BLOOD_TRAIL_START_PLAYER_POS: [f32; 3] = [
    f32::from_bits(0x45ac_6a19),
    0.0,
    f32::from_bits(0xc717_0f83),
];

/// Initial James yaw in radians (`-PI/2`, `0xbfc90fdb`, `sh2pc.exe` `0x0059d370`).
pub const STG5_BLOOD_TRAIL_START_PLAYER_YAW: f32 = -std::f32::consts::FRAC_PI_2;

/// `PlayerEventMove` target `[x, y, z]` in PS2 mm at `ev_prog[3]` step `0x1b` (`sh2pc.exe`
/// `0x008e6b90`, passed to `0x0053b3c0` at `0x0059d3ce`).
pub const STG5_BLOOD_TRAIL_WALK_TARGET_POS: [f32; 3] = [
    f32::from_bits(0x4544_829c),
    0.0,
    f32::from_bits(0xc717_2f05),
];

/// Post-cutscene James position `[x, y, z]` in PS2 mm (`sh2pc.exe` `0x008e6ba0`, `CharaSetPos`
/// `0x005396c0` at `0x0059d5dc` and `0x0059d6ac`).
pub const STG5_BLOOD_TRAIL_POST_PLAYER_POS: [f32; 3] = [2125.0, 0.0, -37_000.0];

/// Post-cutscene James yaw in radians (`0.0`, `sh2pc.exe` `0x0059d5d5` / `0x0059d6a5`).
pub const STG5_BLOOD_TRAIL_POST_PLAYER_YAW: f32 = 0.0;

/// Stage 5 `stage_town_east_msg_e.mes` index `28` (`0x1c`, `sh2pc.exe` `0x0059d47a`):
/// *"Are these marks... blood?!"*
pub const STG5_MSG_BLOOD_MARKS: i32 = 0x1c;

/// Stage 5 `stage_town_east_msg_e.mes` index `29` (`0x1d`, `sh2pc.exe` `0x0059d655`):
/// *"That shadow just now..."*
pub const STG5_MSG_THAT_SHADOW: i32 = 0x1d;

/// Duration before clearing `msg[28]` (`2.2 s`, `sh2pc.exe` `0x00749bbc` at `0x0059d446`).
pub const STG5_BLOOD_MSG_CLEAR_SECS: f32 = 2.2;

/// Duration before transitioning from `msg[28]` beat into `machi.dds` (`2.3 s`, `sh2pc.exe`
/// `0x00749bb8` at `0x0059d498`).
pub const STG5_BLOOD_MSG_HOLD_SECS: f32 = 2.3;

/// Duration before clearing `msg[29]` (`1.8 s`, `sh2pc.exe` `0x006e29f8` at `0x0059d621`).
pub const STG5_SHADOW_MSG_CLEAR_SECS: f32 = 1.8;

/// Duration before finishing `ev_prog[3]` after `msg[29]` (`2.0 s`, `sh2pc.exe` `0x006315bc` at
/// `0x0059d673`).
pub const STG5_SHADOW_MSG_HOLD_SECS: f32 = 2.0;

/// Transient Lying Figure creature kind (`0x0200` `scu`) spawned at `ev_prog[3]` step `0x1e`
/// (`sh2pc.exe` `0x0059d4b8`: `push 0x200` -> `CharaWorkCreate` `0x0048f810` / `SLUS_202.28`
/// `Event/chara_admin.c` `0x001cc350`) and despawned at step `0x0d` (`sh2pc.exe` `0x0059d695`:
/// `push 0x200` -> `shCharacter_Manage_Delete` `0x0053a700` / `SLUS_202.28`
/// `Chacter/sh2_character_manage.c` `0x001c6610`).
pub const STG5_BLOOD_TRAIL_SCU_KIND: i16 = 0x0200;

/// Transient Lying Figure per-stage instance ID (`0`, `sh2pc.exe` `0x0059d4b7` & `0x0059d694`:
/// `push esi` where `esi = 0` from `xor esi, esi` at `0x0059d324`).
pub const STG5_BLOOD_TRAIL_SCU_ID: i16 = 0;

/// Transient Lying Figure `sub_type` (`0x11` = `17`, `sh2pc.exe` `0x0059d4ab`: `push 0x11`;
/// `SLUS_202.28` `Enemy/en_scu.c` `enSCUInitData` `0x001603b0` `case 0x11`:
/// `*(work + 5) = 0x21`, `*(work + 2) = 4` `enSCUCtrlEvent` passive silhouette).
pub const STG5_BLOOD_TRAIL_SCU_SUBTYPE: i16 = 0x11;

/// Transient Lying Figure spawn position `[x, y, z]` in PS2 mm at `ev_prog[3]` step `0x1e`
/// (`sh2pc.exe` `0x008e6bb0`: `0x4504d000, 0x00000000, 0xc6fc5800` = `[2125.0, 0.0, -32300.0]`,
/// pushed at `0x0059d4b2`).
pub const STG5_BLOOD_TRAIL_SCU_POS: [f32; 3] = [2125.0, 0.0, -32_300.0];

/// Transient Lying Figure spawn yaw in radians (`0.0`, `sh2pc.exe` `0x0059d4c3..0x0059d4e2`:
/// stack-allocated rotation vec4 zeroed to `[0.0, 0.0, 0.0, 0.0]`).
pub const STG5_BLOOD_TRAIL_SCU_YAW: f32 = 0.0;

/// Builds the 1:1 `EventCamSetData` for `ev_prog[3]` (`sh2pc.exe` `0x0059d3a8..0x0059d3bc`).
#[must_use]
pub const fn stg5_blood_trail_camera_data() -> EventCamSetData {
    EventCamSetData {
        flag: 1, // `mode = 1` (`ScriptTransitionKind::WarpCut` at `0x0059d3ad`)
        pad: [0; 3],
        cam_pos: [
            STG5_BLOOD_TRAIL_CAM_EYE[0],
            STG5_BLOOD_TRAIL_CAM_EYE[1],
            STG5_BLOOD_TRAIL_CAM_EYE[2],
            0.0,
        ],
        cam_watch: [
            STG5_BLOOD_TRAIL_CAM_WATCH[0],
            STG5_BLOOD_TRAIL_CAM_WATCH[1],
            STG5_BLOOD_TRAIL_CAM_WATCH[2],
            0.0,
        ],
        fov: 0.0, // Default PS2 projection (`448.0`)
        roll: STG5_BLOOD_TRAIL_CAM_ROLL,
        reserve: [0.0; 2],
    }
}

/// Advances Stage 5 (`stg_town_east.c`) `ev_prog[3]` (`sh2pc.exe` `0x0059d320`, `Event_List[2]`
/// `flag 39`): Town East `cb05` blood-trail & Lying Figure silhouette sighting cutscene.
///
/// Mirrors `0x0059d320` jump table `0x0059d6d8`:
/// - Step `0x00` (`0x59d355`): lock player, `CharaSetPos` to `0x8e6b80` (`-PI/2`), lock scripted
///   camera (`0x51d280`), start `PlayerEventMove` to `0x8e6b90`, fall into step `0x1b`.
/// - Step `0x1b` (`0x59d3a3`): wait for `PlayerEventMoveIsEnd` (`0x53b6d0`) -> step `0x1e`
///   (or skip -> step `0x0d`).
/// - Step `0x1e` (`0x59d430`): show `msg[28]` (*"Are these marks... blood?!"*), clear at `2.2s`,
///   at `2.3s` launch `machi.dds` (`demo_no = 42` / `0x2a`, `0x8e6b58`) and advance to step `0x1f`.
/// - Step `0x1f` (`0x59d5cf`) -> Step `0x20` (`0x59d60b`): snap James to `0x8e6ba0` (`yaw 0.0`),
///   `vcReturnPreAutoCamWork(1)` (`0x51d520`), show `msg[29]` (*"That shadow just now..."*),
///   clear at `1.8s`, finish at `2.0s` -> step `0x0d`.
/// - Step `0x0d` (`0x59d694`): snap James to `0x8e6ba0`, `vcReturnPreAutoCamWork(1)`, unlock
///   player, and return finished (sets `flag 39`).
pub(crate) fn tick_stage5_blood_trail_prog(
    p: &mut ProgContext,
    down: u32,
    dt: f32,
    event_move_finished: bool,
    out: &mut ProgTickOut,
) {
    let skip_pressed = (down & PROG_KEY_B) != 0;
    let finish_step_0d = |p: &mut ProgContext, out: &mut ProgTickOut| {
        // `sh2pc.exe` `0x0059d694..0x0059d69b`: `FUN_0053a700(0, 0x200, 0)`
        // (`SLUS_202.28` `shCharacter_Manage_Delete` `0x001c6610`).
        out.scripted_enemy_despawns.push(ScriptedEnemyDespawn {
            kind: STG5_BLOOD_TRAIL_SCU_KIND,
            id: STG5_BLOOD_TRAIL_SCU_ID,
        });
        out.active_message_id = None;
        out.player_teleport = Some((
            STG5_BLOOD_TRAIL_POST_PLAYER_POS,
            STG5_BLOOD_TRAIL_POST_PLAYER_YAW,
        ));
        out.camera_override = Some(CameraOverrideCommand::Release);
        p.locked = false;
        p.step = 0x0d;
        out.finished = true;
    };

    match p.step {
        // Step `0x00` (`0x0059d355`) falling through into Step `0x1b` (`0x0059d3a3`).
        0x00 => {
            p.locked = true;
            p.timer = 0.0;
            p.sub = 0;
            out.player_teleport = Some((
                STG5_BLOOD_TRAIL_START_PLAYER_POS,
                STG5_BLOOD_TRAIL_START_PLAYER_YAW,
            ));
            out.camera_override = Some(CameraOverrideCommand::Lock(stg5_blood_trail_camera_data()));
            out.event_move_target = Some(STG5_BLOOD_TRAIL_WALK_TARGET_POS);
            p.step = 0x1b;
            out.finished = false;
        }
        // Step `0x1b` (`0x0059d3a3`): James walks to the blood trail under the scripted camera.
        0x1b => {
            p.locked = true;
            if skip_pressed {
                finish_step_0d(p, out);
            } else if event_move_finished {
                p.timer = 0.0;
                p.sub = 0;
                p.step = 0x1e;
                out.finished = false;
            } else {
                out.finished = false;
            }
        }
        // Step `0x1e` (`0x0059d430`): *"Are these marks... blood?!"* (`msg 28`) then `machi.dds`.
        0x1e => {
            p.locked = true;
            if skip_pressed {
                finish_step_0d(p, out);
                return;
            }
            p.timer += dt;
            if p.timer > STG5_BLOOD_MSG_CLEAR_SECS {
                out.active_message_id = None;
            } else if p.timer > 0.0 && p.sub == 0 {
                out.active_message_id = Some(STG5_MSG_BLOOD_MARKS);
                p.sub = 1;
            }
            if p.timer >= STG5_BLOOD_MSG_HOLD_SECS {
                // `sh2pc.exe` `0x0059d4ab..0x0059d4e3`: `FUN_0048f810(0x200, 0, 0x8e6bb0, &zero_rot, 0x11)`
                // (`SLUS_202.28` `CharaWorkCreate` `0x001cc350`, `enSCUInitData` `case 0x11` `0x001603b0`).
                out.scripted_enemy_spawns.push(ScriptedEnemySpawn {
                    kind: STG5_BLOOD_TRAIL_SCU_KIND,
                    id: STG5_BLOOD_TRAIL_SCU_ID,
                    position_mm: STG5_BLOOD_TRAIL_SCU_POS,
                    yaw_rad: STG5_BLOOD_TRAIL_SCU_YAW,
                    sub_type: STG5_BLOOD_TRAIL_SCU_SUBTYPE,
                });
                out.active_message_id = None;
                out.camera_override = Some(CameraOverrideCommand::Release);
                out.requested_demo = Some(STG5_BLOOD_TRAIL_DEMO_NO);
                out.requested_demo_id = Some("machi");
                out.requested_demo_post_pose = Some((
                    STG5_BLOOD_TRAIL_POST_PLAYER_POS,
                    STG5_BLOOD_TRAIL_POST_PLAYER_YAW,
                ));
                p.timer = 0.0;
                p.sub = 0;
                p.step = 0x1f;
            }
            out.finished = false;
        }
        // Step `0x1f` (`0x0059d5cf`) -> Step `0x20` (`0x0059d60b`): post-`machi.dds` camera restore
        // and *"That shadow just now..."* (`msg 29`).
        0x1f => {
            p.locked = true;
            p.timer = 0.0;
            p.sub = 0;
            out.player_teleport = Some((
                STG5_BLOOD_TRAIL_POST_PLAYER_POS,
                STG5_BLOOD_TRAIL_POST_PLAYER_YAW,
            ));
            out.camera_override = Some(CameraOverrideCommand::Release);
            p.step = 0x20;
            // Fall through into Step `0x20` (`0x0059d60b`) on the same frame.
            p.timer += dt;
            if p.timer > 0.0 {
                out.active_message_id = Some(STG5_MSG_THAT_SHADOW);
                p.sub = 1;
            }
            out.finished = false;
        }
        0x20 => {
            p.locked = true;
            if skip_pressed {
                finish_step_0d(p, out);
                return;
            }
            p.timer += dt;
            if p.timer > STG5_SHADOW_MSG_CLEAR_SECS {
                out.active_message_id = None;
            } else if p.timer > 0.0 && p.sub == 0 {
                out.active_message_id = Some(STG5_MSG_THAT_SHADOW);
                p.sub = 1;
            }
            if p.timer >= STG5_SHADOW_MSG_HOLD_SECS {
                finish_step_0d(p, out);
            } else {
                out.finished = false;
            }
        }
        _ => {
            finish_step_0d(p, out);
        }
    }
}

/// `DramaDemo` number `6` (`saisho_c.dds`, `sh2pc.exe` `0x008e6bf0` / `ev_prog[5]` `0x0059d850`):
/// James crawls under the Vachss Rd shutter, finds the Radio & Wooden Plank, and spots the first Lying Figure.
pub const STG5_FIRST_BATTLE_DEMO_NO: u32 = 6;

/// `DramaDemo` number `7` (`saisho_d.dds`, `sh2pc.exe` `0x008e6c5c` / `ev_prog[6]` `0x0059da00`):
/// Post-battle Radio examination cutscene triggered automatically once `flag(41)` is set.
pub const STG5_FIRST_BATTLE_AFTER_DEMO_NO: u32 = 7;

/// `DramaDemo` number `8` (`saisho.dds`, `sh2pc.exe` `0x008e6cc0` / `ev_prog[7]` `0x0059db70`):
/// James climbs back out from under the Vachss Rd tunnel shutter after defeating the first Lying Figure.
pub const STG5_FIRST_BATTLE_EXIT_DEMO_NO: u32 = 8;

/// Event flag `40` (`0x28`, `0x01f7a9e4` bit 8): `Event_List[21]` completion flag set after
/// `ev_prog[5]` (`saisho_c.dds`, `demo_no = 6`).
pub const STG5_FLAG_FIRST_BATTLE_STARTED: usize = 40;

/// Event flag `41` (`0x29`, `0x01f7a9e4 |= 0x200` / `SLUS_202.28` `_DAT_01126434 |= 0x200`):
/// Set by `enSCUCtrlDamage` (`0x00162bf0`) when the first Vachss Rd Lying Figure (`sub_type = 0x10`)
/// is defeated; gates `Event_List[22]` (`ev_prog[6]` `saisho_d.dds`).
pub const STG5_FLAG_FIRST_SCU_DEFEATED: usize = 41;

/// Event flag `42` (`0x2a`, `0x01f7a9e4` bit 10): `Event_List[22]` completion flag set after
/// `ev_prog[6]` (`saisho_d.dds`, `demo_no = 7`); clears `Event_List[24]` (*"It's dangerous to turn
/// my back on this monster."*) and unlocks `Event_List[18]` (`ev_prog[7]`).
pub const STG5_FLAG_FIRST_BATTLE_AFTER_DONE: usize = 42;

/// Event flag `43` (`0x2b`, `0x01f7a9e4` bit 11): `Event_List[18]` completion flag set after
/// `ev_prog[7]` (`saisho.dds`, `demo_no = 8`); unlocks bidirectional tunnel shutter warps
/// (`Event_List[19..=20]`) and daytime Town East `Enemy_List` spawns (`condition & 0xffc0 == 0x0040`).
pub const STG5_FLAG_TUNNEL_EXIT_DONE: usize = 43;

/// Event flag `518` (`0x01f7aa20 |= 0x40` at `sh2pc.exe` `0x0059d94d`, cleared `& ~0x40` at
/// `0x0059db16`): active first-encounter combat state flag between `ev_prog[5]` and `ev_prog[6]`.
pub const STG5_FLAG_FIRST_BATTLE_ACTIVE: usize = 518;

/// Retail inventory item ID for Wooden Plank (`0x0d` = `13`, `FUN_0049e7a0(0x0d)` at `sh2pc.exe`
/// `0x0059d89a`; auto-equipped via `mov byte ptr [0x01f7a809], 0x0d` at `0x0059d8c2`).
pub const STG5_ITEM_WOODEN_PLANK: u8 = 0x0d;

/// Retail inventory item ID for Pocket Radio (`0x13` = `19`, `FUN_0049e7a0(0x13)` at `sh2pc.exe`
/// `0x0059d8a1`).
pub const STG5_ITEM_RADIO: u8 = 0x13;

/// Post-`saisho_c` (`demo_no = 6`) player position `[x, y, z]` in PS2 mm (`sh2pc.exe` `0x008e6c18`,
/// passed to `CharaSetPos` `0x005396c0` at `0x0059d8e8`).
pub const STG5_FIRST_BATTLE_POST_PLAYER_POS: [f32; 3] = [47_408.53, 0.0, 49_275.652];

/// Post-`saisho_c` (`demo_no = 6`) player yaw in radians (`sh2pc.exe` `0x01d83b20` BSS zero,
/// read at `0x0059d8d6`, facing `+Z` down the tunnel toward the Lying Figure).
pub const STG5_FIRST_BATTLE_POST_PLAYER_YAW: f32 = 0.0;

/// Retail `kind` ID (`0x0200` Lying Figure `scu`) spawned by `ev_prog[5]` (`sh2pc.exe` `0x0059d92f`).
pub const STG5_FIRST_SCU_KIND: i16 = 0x0200;

/// Retail per-stage enemy instance ID (`4`) for the Vachss Rd tunnel Lying Figure (`sh2pc.exe` `0x0059d92d`).
pub const STG5_FIRST_SCU_ID: i16 = 4;

/// Retail `sub_type` (`0x10` = `16`, `sh2pc.exe` `0x0059d91f`) for the hostile First Lying Figure
/// (`SLUS_202.28` `enSCUInit` `en_scu.c:156`: `*(work + 5) = 0x20`, `0.8x` HP/Endurance).
pub const STG5_FIRST_SCU_SUBTYPE: i16 = 0x10;

/// Retail `sub_type` (`0x0f` = `15`, `ACT1_TOWN_EAST_ENEMY_LIST[0]`) for the pre-cutscene
/// non-hostile tunnel Lying Figure (`SLUS_202.28` `enSCUInit` `en_scu.c:150`: `enSCUCtrlEvent`).
pub const STG5_PRE_DEMO_SCU_SUBTYPE: i16 = 0x0f;

/// World position `[x, y, z]` in PS2 mm for the hostile First Lying Figure spawned at the end of
/// `ev_prog[5]` (`sh2pc.exe` `0x008e6c28`, passed to `FUN_0048f890` at `0x0059d939`).
pub const STG5_FIRST_SCU_SPAWN_POS: [f32; 3] = [47_239.11, 0.0, 51_215.223];

/// World yaw in radians (`-2.7488914`, `sh2pc.exe` `0x008e6c38 + 4`) for the hostile First Lying Figure.
pub const STG5_FIRST_SCU_SPAWN_YAW: f32 = -2.748_891_4;

/// Post-`saisho_d` (`demo_no = 7`) player position `[x, y, z]` in PS2 mm (`sh2pc.exe` `0x008e6c84`,
/// passed to `CharaSetPos` `0x005396c0` at `0x0059da83`).
pub const STG5_FIRST_BATTLE_AFTER_POST_PLAYER_POS: [f32; 3] = [47_207.766, 0.0, 50_547.0];

/// Post-`saisho_d` (`demo_no = 7`) player yaw in radians (`sh2pc.exe` `0x01d83b24` BSS zero,
/// read at `0x0059da6b`).
pub const STG5_FIRST_BATTLE_AFTER_POST_PLAYER_YAW: f32 = 0.0;

/// Post-`saisho` (`demo_no = 8`) player position `[x, y, z]` in PS2 mm (`sh2pc.exe` `0x008e6d24`,
/// passed to `CharaSetPos` `0x005396c0` at `0x0059dbcb`).
pub const STG5_FIRST_BATTLE_EXIT_POST_PLAYER_POS: [f32; 3] = [47_273.445, 0.0, 48_630.1];

/// Post-`saisho` (`demo_no = 8`) player yaw in radians (`3.1415927` = `PI`, `sh2pc.exe` `0x008e6d34`,
/// read at `0x0059dbb9`).
pub const STG5_FIRST_BATTLE_EXIT_POST_PLAYER_YAW: f32 = std::f32::consts::PI;

/// Advances Stage 5 (`stg_town_east.c`) Vachss Rd tunnel `ev_prog[5..=7]` (`0x0059d850`,
/// `0x0059da00`, `0x0059db70`).
///
/// Returns `true` if `p.prog_no` was handled (`5..=7`), `false` otherwise.
pub(crate) fn tick_stage5_tunnel_prog(
    p: &mut ProgContext,
    flags: &mut EventFlags,
    out: &mut ProgTickOut,
) -> bool {
    match p.prog_no {
        // `ev_prog[5]` (`sh2pc.exe` `0x0059d850`): Vachss Rd tunnel first encounter (`saisho_c.dds`,
        // `demo_no = 6`). Post-demo rewards (Wooden Plank `0x0d`, Radio `0x13`, auto-equip Plank,
        // `flag(518)`, and hostile Lying Figure `id=4, sub_type=0x10`) are applied on demo exit/skip
        // in `cutscene_handoff::apply_post_demo_stage_effects` (`0x0059d86e..0x0059d962`).
        5 => {
            p.locked = true;
            out.requested_demo = Some(STG5_FIRST_BATTLE_DEMO_NO);
            out.requested_demo_id = Some("first_battle");
            out.requested_demo_post_pose = Some((
                STG5_FIRST_BATTLE_POST_PLAYER_POS,
                STG5_FIRST_BATTLE_POST_PLAYER_YAW,
            ));
            p.locked = false;
            out.finished = true;
            true
        }
        // `ev_prog[6]` (`sh2pc.exe` `0x0059da00`): Post-battle Radio cutscene (`saisho_d.dds`,
        // `demo_no = 7`). Clears `flag(518)` (`0x0059db16`), ensures `flag(41)` (`0x0059db1c`),
        // and sets completion `flag(42)` (`Event_List[22]`) to lift the tunnel exit barrier.
        6 => {
            p.locked = true;
            flags.set(STG5_FLAG_FIRST_BATTLE_ACTIVE, false);
            flags.set(STG5_FLAG_FIRST_SCU_DEFEATED, true);
            out.requested_demo = Some(STG5_FIRST_BATTLE_AFTER_DEMO_NO);
            out.requested_demo_id = Some("first_battle_after");
            out.requested_demo_post_pose = Some((
                STG5_FIRST_BATTLE_AFTER_POST_PLAYER_POS,
                STG5_FIRST_BATTLE_AFTER_POST_PLAYER_YAW,
            ));
            p.locked = false;
            out.finished = true;
            true
        }
        // `ev_prog[7]` (`sh2pc.exe` `0x0059db70`): Tunnel exit cutscene (`saisho.dds`, `demo_no = 8`).
        // Warps James outside the shutter to `(47273.45, 0.0, 48630.10)`, yaw `PI` (`0x008e6d24`,
        // `0x008e6d34`) and sets completion `flag(43)` (`Event_List[18]`).
        7 => {
            p.locked = true;
            out.requested_demo = Some(STG5_FIRST_BATTLE_EXIT_DEMO_NO);
            out.requested_demo_id = Some("first_battle_exit");
            out.requested_demo_post_pose = Some((
                STG5_FIRST_BATTLE_EXIT_POST_PLAYER_POS,
                STG5_FIRST_BATTLE_EXIT_POST_PLAYER_YAW,
            ));
            p.locked = false;
            out.finished = true;
            true
        }
        _ => false,
    }
}
