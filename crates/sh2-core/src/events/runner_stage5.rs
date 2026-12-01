//! Stage 5 (`stg_town_east.c`, Silent Hill Town East) Vachss Road tunnel first-encounter
//! (`saisho_c` / `saisho_d` / `saisho`) constants and `ev_prog[5..=7]` helpers.
//!
//! Disassembled 1:1 from retail `sh2pc.exe` (`0x0059d850`, `0x0059da00`, `0x0059db70`,
//! `Event_List` `0x008e3ee8`, `Enemy_List` `0x008e6298`) and verified against PS2 prototype
//! `SLUS_202.28` (`en_scu.c` `enSCUInitData` `0x001603b0`, `enSCUCtrlDamage` `0x00162bf0`,
//! `Event/chara_admin.c` `CharaAdminEnemyEntryCondition` `0x001cc8b0`).

use super::stage_programs::ProgTickOut;
use super::{EventFlags, ProgContext};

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
