//! Eddie Meat Locker Boss & Toluca Lake (`Stages 37..=38`) `ev_prog` table and bespoke boss
//! lifecycle coroutine handlers (`sh2pc.exe` `0x0057db50..0x0057f2b0`).

use crate::campaign::{ScriptedEnemyDespawn, ScriptedEnemySpawn};

use super::super::super::{EventFlags, ProgContext};
use super::super::{ProgTickOut, StaticItemGetSpec, StaticProgSpec};

/// Stage 37 `#1` (`sh2pc.exe` `0x0057eda1..0x0057edb4`, `0x008cd190` / `0x008cd1a4`):
/// James post-`demo 72` (`killer_edi`) Room 1 boss pose.
pub const EDDIE_R1_POST_INTRO_JAMES_POSE: ([f32; 3], f32) =
    ([100_032.55, 0.0, -101_094.85], 0.209_439);

/// Stage 37 `#1` (`sh2pc.exe` `0x0057edb9..0x0057edcc`, `0x008cd1b0` / `0x008cd1c4`):
/// Eddie Room 1 (`0x205`, `id = 0x0e`, `sub_type = 0`) spawn pose.
pub const EDDIE_R1_SPAWN_POS_MM: [f32; 3] = [99_969.0, 0.0, -99_538.1];
/// Stage 37 `#1` (`sh2pc.exe` `0x008cd1c4`, `rot + 0x04`): Eddie Room 1 initial yaw in radians.
pub const EDDIE_R1_SPAWN_YAW_RAD: f32 = 1.675_514_7;

/// Stage 37 `#3` (`sh2pc.exe` `0x0057efdc..0x0057f02b`, `0x008cd388` / `0x008cd390` / `0x008cd39c`):
/// James post-`demo 74` (`killer_edi_3`) Room 2 boss pose.
pub const EDDIE_R2_POST_INTRO_JAMES_POSE: ([f32; 3], f32) =
    ([139_880.95, 0.0, -102_912.5], 0.075_9);

/// Stage 37 `#3` (`sh2pc.exe` `0x0057f008..0x0057f035`, `0x008cd3a8` / `0x008cd3bc`):
/// Eddie Room 2 (`0x205`, `id = 0x0e`, `sub_type = 6`) spawn pose.
pub const EDDIE_R2_SPAWN_POS_MM: [f32; 3] = [140_025.45, 0.0, -101_195.55];
/// Stage 37 `#3` (`sh2pc.exe` `0x008cd3bc`, `rot + 0x04`): Eddie Room 2 initial yaw in radians.
pub const EDDIE_R2_SPAWN_YAW_RAD: f32 = 2.741_561;

/// Stage 37 `#4` (`sh2pc.exe` `0x0057f144..0x0057f16b`, `0x4808ede3` / `0xc7c41a20` / `0x3f7fd272`):
/// James post-`demo 75` (`killer_edi_4`) Room 2 outro pose.
pub const EDDIE_R2_POST_OUTRO_JAMES_POSE: ([f32; 3], f32) =
    ([140_215.55, 0.0, -100_404.25], 0.999_304_9);

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Stages `37..=38` (`stg_eddie_boss`,
/// `stg_lake`).
pub const EDDIE_LAKE_SPECS: &[StaticProgSpec] = &[
    // Stage 37 (`stg_eddie_boss` `0x008ccff8`)
    StaticProgSpec {
        stage: 37,
        prog_no: 1,
        va: 0x0057ed40,
        demo_no: Some(72),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 37,
        prog_no: 2,
        va: 0x0057ee90,
        demo_no: Some(73),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 37,
        prog_no: 3,
        va: 0x0057ef80,
        demo_no: Some(74),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 37,
        prog_no: 4,
        va: 0x0057f0f0,
        demo_no: Some(75),
        flags_set: &[626],
        ..StaticProgSpec::BASE
    },
    // Stage 38 (`stg_lake` `0x008cc948`): `#1` (`0x0057db50`, `demo 76` `boat1.dds`, `flag 654`,
    // clears `DAT_0079b830 = 0` at `0x0057dbff`).
    StaticProgSpec {
        stage: 38,
        prog_no: 1,
        va: 0x0057db50,
        demo_no: Some(76),
        flags_set: &[654],
        set_can_quicksave: Some(false),
        ..StaticProgSpec::BASE
    },
    // Stage 38 `#2` (`0x0057dc70`, `demo 77` `boat2.dds`): Arrive at Lakeview Hotel dock
    StaticProgSpec {
        stage: 38,
        prog_no: 2,
        va: 0x0057dc70,
        demo_no: Some(77),
        ..StaticProgSpec::BASE
    },
    // Stage 38 `#3` (`0x0057ddb0`): EvSubItemGet(0x43 = 67, 1) — Book: "Crimson Ceremony"
    StaticProgSpec {
        stage: 38,
        prog_no: 3,
        va: 0x0057ddb0,
        msg_id: Some(1),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 67,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    // Stage 38 `#4` (`0x0057ddc0`, `demo 97` `end_rebirth_d.dds`, `ending_bit 0x08` Rebirth)
    StaticProgSpec {
        stage: 38,
        prog_no: 4,
        va: 0x0057ddc0,
        demo_no: Some(97),
        ending_bit: Some(0x08),
        ..StaticProgSpec::BASE
    },
    // Stage 38 `#5` (`0x0057e810`, SE `0xeafa`): Blue Gem / UFO sighting at Lake pier
    StaticProgSpec {
        stage: 38,
        prog_no: 5,
        va: 0x0057e810,
        se_ids: &[0xeafa],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
];

/// Bespoke Eddie Boss (`Stage 37`) scripted spawn/despawn lifecycle handlers (`0x0057ed40..0x0057f0f0`).
/// Stage 38 (`stg_lake`) `#1..#5` are handled cleanly by [`EDDIE_LAKE_SPECS`] + `CampaignBoatTracker`.
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    flags: &mut EventFlags,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 37 `#1` (`0x0057ed40`, `demo 72`): Eddie Room 1 intro + scripted spawn (`0x205`,
        // `0x0057edb9`: `id = 0x0e`, `sub_type = 0`).
        // Retail spawns connecting door `0x0429` (`b_d06.mdl`) directly at `0x0057ede4` WITHOUT
        // setting `flag(376)` — pre-setting `376` would block `STAGE_EDDIE_BOSS_EV[1]` (`!373, 376`)
        // from triggering `prog[2]` when Eddie escapes (`SH2-451`).
        (37, 1) => {
            out.requested_demo = Some(72);
            out.requested_demo_post_pose = Some(EDDIE_R1_POST_INTRO_JAMES_POSE);
            out.scripted_enemy_spawns.push(ScriptedEnemySpawn {
                kind: 0x0205,
                id: 0x0e,
                position_mm: EDDIE_R1_SPAWN_POS_MM,
                yaw_rad: EDDIE_R1_SPAWN_YAW_RAD,
                sub_type: 0,
            });
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 37 `#2` (`0x0057ee90`, `demo 73`): Eddie Room 1 escape + despawn (`0x205`,
        // `0x0057ef2f`: `FUN_0053a700(0, 0x205, 0x0e)`; `0x0057eec3` clears `0` post-demo).
        (37, 2) => {
            out.scripted_enemy_despawns.push(ScriptedEnemyDespawn {
                kind: 0x0205,
                id: 0x0e,
            });
            out.requested_demo = Some(73);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 37 `#3` (`0x0057ef80`, `demo 74`): Eddie Room 2 intro + scripted spawn (`0x205`,
        // `sh2pc 0x0057f008..0x0057f02e`: `id = 0x0e`, `status/sub_type = 6` -> `phase = 1`).
        // Retail spawns connecting door `0x0438` (`b_d10.mdl`) directly at `0x0057f047` WITHOUT
        // setting `flag(378)` — pre-setting `378` would block `STAGE_EDDIE_BOSS_EV[3]` (`!374, 378`)
        // from triggering `prog[4]` when Eddie dies (`SH2-451`).
        (37, 3) => {
            out.requested_demo = Some(74);
            out.requested_demo_post_pose = Some(EDDIE_R2_POST_INTRO_JAMES_POSE);
            out.scripted_enemy_spawns.push(ScriptedEnemySpawn {
                kind: 0x0205,
                id: 0x0e,
                position_mm: EDDIE_R2_SPAWN_POS_MM,
                yaw_rad: EDDIE_R2_SPAWN_YAW_RAD,
                sub_type: 6,
            });
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 37 `#4` (`0x0057f0f0`, `demo 75`): Eddie Room 2 death + despawn (`0x205`,
        // `0x0057f23f`: `FUN_00491300(0x205)` deletes all `0x205`) + `flag 626`
        // (`0x0057f200..0x0057f20d`: `0x01f7aa2c |= 0x40000`).
        (37, 4) => {
            out.scripted_enemy_despawns.push(ScriptedEnemyDespawn {
                kind: 0x0205,
                id: 0x0e,
            });
            flags.set(626, true);
            out.requested_demo = Some(75);
            out.requested_demo_post_pose = Some(EDDIE_R2_POST_OUTRO_JAMES_POSE);
            p.locked = false;
            out.finished = true;
            true
        }
        _ => false,
    }
}
