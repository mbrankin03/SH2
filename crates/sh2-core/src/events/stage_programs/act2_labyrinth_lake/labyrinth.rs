//! Labyrinth West, East & North (`Stages 34..=36`) `ev_prog` table and bespoke coroutine handlers
//! (`sh2pc.exe` `0x0057f560..0x00582810`).

use crate::campaign::{ScriptedEnemyDespawn, ScriptedEnemySpawn};
use crate::config::RiddleDifficulty;
use crate::events::stages_act2::{
    apply_key_of_persecuted, apply_labyrinth_wire_cutter, FLAG_HANGMAN_HANDCUFFS_UNLOCKED,
    FLAG_LABYRINTH_SPARK_DEACTIVATED, FLAG_LABYRINTH_WIRE_CUT, SE_FALSE_CHARGE_KEY_UNLOCK,
};
use crate::inventory::InventoryManager;

use super::super::super::{EventFlags, ProgContext, PuzzleState};
use super::super::{
    puzzles_act2, PickupAnimContext, ProgTickOut, StaticItemGetSpec, StaticProgSpec,
};

/// Stage 35 `#3` (`sh2pc.exe` `0x00580dab..0x00580df1`): James post-`demo 67` (`papa_agl_a`) pose
/// (`0x469ccff3`, `0.0`, `0x47688900`, yaw `0x3f145c79`).
pub const ABSTRACT_DADDY_POST_INTRO_JAMES_POSE: ([f32; 3], f32) =
    ([20_071.975, 0.0, 59_529.0], 0.579_536);

/// Stage 35 `#3` (`sh2pc.exe` `0x00580e21..0x00580e3a`): Abstract Daddy (`0x204`, `id = 0x0d`,
/// `sub_type = 6` active boss) spawn pose (`0x008d0378`, yaw `-PI/4` at `0x008d038c`, `rot + 0x04`).
pub const ABSTRACT_DADDY_SPAWN_POS_MM: [f32; 3] = [20_191.404, 0.0, 61_010.0];
/// Stage 35 `#3` (`sh2pc.exe` `0x008d038c`, `rot + 0x04`): Abstract Daddy initial facing yaw (`-PI/4`).
pub const ABSTRACT_DADDY_SPAWN_YAW_RAD: f32 = -std::f32::consts::FRAC_PI_4;

/// Stage 35 `#4` (`sh2pc.exe` `0x00580f1f..0x00580f2a`): James post-`demo 68` (`papa_agl`) pose
/// (`0x008d0508`, yaw `0xbff70c28`).
pub const ABSTRACT_DADDY_POST_OUTRO_JAMES_POSE: ([f32; 3], f32) =
    ([20_007.475, 0.0, 60_215.0], -1.930_058_5);

/// Binary-verified `sh2pc.exe` `ev_prog` descriptors for Stages `34..=36` (`stg_labyrinth_w`,
/// `stg_labyrinth_e`, `stg_labyrinth_n`).
pub const LABYRINTH_SPECS: &[StaticProgSpec] = &[
    // Stage 34 (`stg_labyrinth_w` `0x008d1470`)
    StaticProgSpec {
        stage: 34,
        prog_no: 1,
        va: 0x00581af0,
        demo_no: Some(62),
        ..StaticProgSpec::BASE
    },
    // Stage 34 `#2` (`0x00581c40`): EvSubItemGet(0x0f = 15, 38) — Great Knife
    StaticProgSpec {
        stage: 34,
        prog_no: 2,
        va: 0x00581c40,
        msg_id: Some(38),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 15,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    // Stage 34 `#3` (`0x00581c50`): EvProgControlCube (Rotating Face Cube)
    StaticProgSpec {
        stage: 34,
        prog_no: 3,
        va: 0x00581c50,
        se_ids: &[0x4970, 0x4971, 0x4972],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 34 `#4` (`0x00582580`, `demo 63` `ikiteruka_1.dds`): Maria Behind Bars
    StaticProgSpec {
        stage: 34,
        prog_no: 4,
        va: 0x00582580,
        demo_no: Some(63),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 34,
        prog_no: 5,
        va: 0x005827f0,
        ..StaticProgSpec::BASE
    },
    // Stage 34 `#6` (`0x00582800`): EvSubItemGet(0x41 = 65, 37) — Wire Cutter
    StaticProgSpec {
        stage: 34,
        prog_no: 6,
        va: 0x00582800,
        msg_id: Some(37),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 65,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    // Stage 34 `#7` (`0x00582810`, `demo 65` `harigane.dds`): Cut wire fence -> flags 330, 332
    StaticProgSpec {
        stage: 34,
        prog_no: 7,
        va: 0x00582810,
        demo_no: Some(65),
        flags_set: &[330, 332],
        ..StaticProgSpec::BASE
    },
    // Stage 35 (`stg_labyrinth_e` `0x008d0230`)
    StaticProgSpec {
        stage: 35,
        prog_no: 1,
        va: 0x00580a20,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 35,
        prog_no: 2,
        va: 0x00580a30,
        demo_no: Some(66),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 35 `#3` (`0x00580c60`, `demo 67` `papa_agl_a.dds`): Angela TV + Abstract Daddy spawn
    StaticProgSpec {
        stage: 35,
        prog_no: 3,
        va: 0x00580c60,
        demo_no: Some(67),
        se_ids: &[0xeac7],
        ..StaticProgSpec::BASE
    },
    // Stage 35 `#4` (`0x00580ec0`, `demo 68` `papa_agl.dds`): Post-Abstract Daddy Angela cutscene
    StaticProgSpec {
        stage: 35,
        prog_no: 4,
        va: 0x00580ec0,
        demo_no: Some(68),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 35,
        prog_no: 5,
        va: 0x00581090,
        msg_id: Some(1),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 36 (`stg_labyrinth_n` `0x008cf2d8`)
    StaticProgSpec {
        stage: 36,
        prog_no: 1,
        va: 0x0057f560,
        msg_id: Some(8),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 36,
        prog_no: 2,
        va: 0x0057f780,
        demo_no: Some(69),
        msg_id: Some(13),
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 36,
        prog_no: 3,
        va: 0x0057fab0,
        msg_id: Some(9),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 36,
        prog_no: 4,
        va: 0x0057fb50,
        msg_id: Some(14),
        locks_player: true,
        cutaway_pic: Some("dls_p_hanging_2"),
        ..StaticProgSpec::BASE
    },
    // Stage 36 `#5` (`0x0057fb60`): EvSubItemGet(0x2a = 42, 28) — Key of "Persecuted"
    StaticProgSpec {
        stage: 36,
        prog_no: 5,
        va: 0x0057fb60,
        msg_id: Some(28),
        locks_player: true,
        item_get: Some(StaticItemGetSpec {
            item_id: 42,
            and_anim: true,
        }),
        ..StaticProgSpec::BASE
    },
    StaticProgSpec {
        stage: 36,
        prog_no: 6,
        va: 0x0057fb70,
        msg_id: Some(17),
        locks_player: true,
        cutaway_pic: Some("dls_p_manacles_on"),
        ..StaticProgSpec::BASE
    },
    // Stage 36 `#7` (`0x0057fb80`, `demo 70` `kaiten.dds`): Unlock valve handcuffs with Key of Persecuted
    StaticProgSpec {
        stage: 36,
        prog_no: 7,
        va: 0x0057fb80,
        demo_no: Some(70),
        se_ids: &[SE_FALSE_CHARGE_KEY_UNLOCK],
        flags_set: &[367],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
    // Stage 36 `#8` (`0x0057fff0`, `demo 71` `mar_2dead.dds`): Maria dead in cell
    StaticProgSpec {
        stage: 36,
        prog_no: 8,
        va: 0x0057fff0,
        demo_no: Some(71),
        ..StaticProgSpec::BASE
    },
    // Stage 36 `#9` (`0x00580160`): Grave jump -> `flag 372`
    StaticProgSpec {
        stage: 36,
        prog_no: 9,
        va: 0x00580160,
        msg_id: Some(37),
        flags_set: &[372],
        locks_player: true,
        ..StaticProgSpec::BASE
    },
];

/// Bespoke interactive & boss-lifecycle handlers for Stages `34..=36` (`stg_labyrinth_w`,
/// `stg_labyrinth_e`, `stg_labyrinth_n`).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inventory: &mut InventoryManager,
    riddle: RiddleDifficulty,
    pickup_anim_ctx: PickupAnimContext,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 34 `#3`: Labyrinth Rotating Face Cube (`sh2pc.exe` `0x00581c50`)
        (34, 3) => {
            puzzles_act2::tick_labyrinth_cube(p, down, flags, pickup_anim_ctx, out);
            true
        }
        // Stage 34 `#7`: Wire Cutter gate (`sh2pc.exe` `0x00582810`, `demo 65` `harigane.dds`)
        (34, 7) => {
            if !p.with_pre_consumed_item(inventory, |inv| apply_labyrinth_wire_cutter(flags, inv)) {
                flags.set(FLAG_LABYRINTH_WIRE_CUT, true);
                flags.set(FLAG_LABYRINTH_SPARK_DEACTIVATED, true);
            }
            out.requested_demo = Some(65);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 35 `#3`: Angela TV + Abstract Daddy scripted boss spawn (`sh2pc.exe` `0x00580c60`,
        // `0x00580e21`: `FUN_0048f890(0x204, 0x0d, 0, 0x8d0378, 0x8d0388, 6)` -> `id = 0x0d`,
        // `sub_type = 6` active boss; clears `DAT_0079b830 = 0` at `0x00580c7f`).
        (35, 3) => {
            out.sound_effects.push(0xeac7);
            out.requested_demo = Some(67);
            out.requested_demo_post_pose = Some(ABSTRACT_DADDY_POST_INTRO_JAMES_POSE);
            out.scripted_enemy_spawns.push(ScriptedEnemySpawn {
                kind: 0x0204,
                id: 0x0d,
                position_mm: ABSTRACT_DADDY_SPAWN_POS_MM,
                yaw_rad: ABSTRACT_DADDY_SPAWN_YAW_RAD,
                sub_type: 6,
            });
            out.set_can_quicksave = Some(false);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 35 `#4`: Post-Abstract Daddy Angela cutscene + boss despawn (`sh2pc.exe` `0x00580ec0`,
        // `0x00580f47`: replaces `0x204` `id = 0x0d` with corpse `sub_type = 0x0d`; restores `DAT_0079b830 = 1`).
        (35, 4) => {
            out.scripted_enemy_despawns.push(ScriptedEnemyDespawn {
                kind: 0x0204,
                id: 0x0d,
            });
            out.requested_demo = Some(68);
            out.requested_demo_post_pose = Some(ABSTRACT_DADDY_POST_OUTRO_JAMES_POSE);
            out.set_can_quicksave = Some(true);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 36 `#1..#3`: Labyrinth 6 Hanged Men (`0x0057f560`, `0x0057f780`, `0x0057fab0`)
        (36, 1..=3) => {
            puzzles_act2::tick_labyrinth_hangman(p, down, flags, puzzle, riddle, out);
            true
        }
        // Stage 36 `#7`: Key of "Persecuted" handcuffs (`sh2pc.exe` `0x0057fb80`, `demo 70` `kaiten.dds`)
        (36, 7) => {
            let se = p
                .with_pre_consumed_item(inventory, |inv| apply_key_of_persecuted(flags, inv))
                .unwrap_or_else(|| {
                    flags.set(FLAG_HANGMAN_HANDCUFFS_UNLOCKED, true);
                    SE_FALSE_CHARGE_KEY_UNLOCK
                });
            out.sound_effects.push(se);
            out.requested_demo = Some(70);
            p.locked = false;
            out.finished = true;
            true
        }
        _ => false,
    }
}
