//! Act 1B (`Stages 14..=27`) in-engine 3D cutscene catalog (`SH2-249`).
//! Extracted 1:1 from retail PC `sh2pc.exe` `DramaDemoPlayInfo` structs (`0x008d4c28..0x008de2ac`)
//! and file-list `.dds` references (`0x00587be0..0x005952e0`): Stages 14, 16, 18, 20–24, 26–27.

use super::catalog::{CutsceneSequenceStep, DramaDemoPlayInfo};

/// Chained Flesh Lips transition (`go_to_ura_a` `demo_no = 42` -> `go_to_ura_b` `demo_no = 43`,
/// `sh2pc.exe` `0x0058b740` / `0x0058b8b0`).
pub const SEQ_GO_TO_URA: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 42 },
    CutsceneSequenceStep::InEngineDemo { demo_no: 43 },
];

/// Chained Hospital Basement Corridor elevator escape (`mar_dead_a` `demo_no = 48` ->
/// `mar_dead_b` `demo_no = 49`, `sh2pc.exe` `0x00587db7` / `0x00587df3`).
pub const SEQ_MAR_DEAD: &[CutsceneSequenceStep] = &[
    CutsceneSequenceStep::InEngineDemo { demo_no: 48 },
    CutsceneSequenceStep::InEngineDemo { demo_no: 49 },
];

/// Retail PC `sh2pc.exe` `DramaDemoPlayInfo` descriptors for Act 1B (`Stages 14..=27`).
pub const DRAMA_DEMO_CATALOG_ACT1B: &[DramaDemoPlayInfo] = &[
    // Stage 14 #8 (`sh2pc.exe` `0x00592ac0`, info `0x008ddfd8`): Maria post-intro banter.
    DramaDemoPlayInfo {
        demo_no: 23,
        id: "mar_deai_00",
        title: "Rosewater Park: Maria Wrong-Way Banter (mar_deai_00)",
        dds_path: "data/demo/mar_deai_00/mar_deai_00.dds",
        stage_map_path: "bg/cc/cc07.map",
        stage_name: "cc07",
        mes_path: "data/etc/message/stage_town_west_msg_e.mes",
        msg_start: 68,
        subtitle_windows: &[],
        stream_no: 60083,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 14 #10 (`sh2pc.exe` `0x00592c70`, info `0x008de040`): Maria waits outside Bowl-O-Rama.
    DramaDemoPlayInfo {
        demo_no: 24,
        id: "bowl_mae_1",
        title: "Town West: Maria Waits Outside Bowl-O-Rama (bowl_mae_1)",
        dds_path: "data/demo/bp_mar1/bowl_mae_1.dds",
        stage_map_path: "bg/cc/cc04.map",
        stage_name: "cc04",
        mes_path: "data/etc/message/stage_town_west_msg_e.mes",
        msg_start: 62,
        subtitle_windows: &[],
        stream_no: 60139,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 14 #11 (`sh2pc.exe` `0x00592e00`, info `0x008de07c`): Exiting Bowl-O-Rama, chasing Laura.
    DramaDemoPlayInfo {
        demo_no: 27,
        id: "bowl_mae_2",
        title: "Town West: Exiting Bowl-O-Rama After Laura (bowl_mae_2)",
        dds_path: "data/demo/bp_mar2/bowl_mae_2.dds",
        stage_map_path: "bg/cc/cc04.map",
        stage_name: "cc04",
        mes_path: "data/etc/message/stage_town_west_msg_e.mes",
        msg_start: 65,
        subtitle_windows: &[],
        stream_no: 60132,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 14 #12 (`sh2pc.exe` `0x00592f30`, info `0x008de0e4`): Maria urges James toward alley.
    DramaDemoPlayInfo {
        demo_no: 28,
        id: "bp_mar2_00",
        title: "Town West: Maria Points Toward Alley (bp_mar2_00)",
        dds_path: "data/demo/bp_mar2_00/bp_mar2_00.dds",
        stage_map_path: "bg/cc/cc04.map",
        stage_name: "cc04",
        mes_path: "data/etc/message/stage_town_west_msg_e.mes",
        msg_start: 69,
        subtitle_windows: &[],
        stream_no: 60140,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 16 #1 (`sh2pc.exe` `0x00590d40`, info `0x008da70c`): Alleyway locked gate, Maria has key.
    DramaDemoPlayInfo {
        demo_no: 29,
        id: "gekijou_a_alley",
        title: "To Heaven's Night: Locked Alley Gate (gekijou_a)",
        dds_path: "data/demo/gekijou_a/gekijou_a.dds",
        stage_map_path: "bg/th/th01.map",
        stage_name: "th01",
        mes_path: "data/etc/message/stage_to_heaven_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60045,
        stream_start: 26,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 16 #2 (`sh2pc.exe` `0x00590ea0`, info `0x008da76c`): Maria unlocks Heaven's Night backdoor.
    DramaDemoPlayInfo {
        demo_no: 30,
        id: "gekijou_b",
        title: "To Heaven's Night: Maria Unlocks Backdoor (gekijou_b)",
        dds_path: "data/demo/gekijou_a/gekijou_b.dds",
        stage_map_path: "bg/th/th01.map",
        stage_name: "th01",
        mes_path: "data/etc/message/stage_to_heaven_msg_e.mes",
        msg_start: 4,
        subtitle_windows: &[],
        stream_no: 60046,
        stream_start: 6,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 16 #3 (`sh2pc.exe` `0x00590ff0`, info `0x008da7c8`): Entering Heaven's Night.
    DramaDemoPlayInfo {
        demo_no: 31,
        id: "gekijou_c",
        title: "To Heaven's Night: Entering Backdoor (gekijou_c)",
        dds_path: "data/demo/gekijou_c/gekijou_c.dds",
        stage_map_path: "bg/th/th01.map",
        stage_name: "th01",
        mes_path: "data/etc/message/stage_to_heaven_msg_e.mes",
        msg_start: 5,
        subtitle_windows: &[],
        stream_no: 60047,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 14 #19 (`sh2pc.exe` `0x00593630`, info `0x008de1fc`): Laura runs into Brookhaven Hospital.
    DramaDemoPlayInfo {
        demo_no: 32,
        id: "hp_lau",
        title: "Town West: Laura Enters Brookhaven Hospital (hp_lau)",
        dds_path: "data/demo/hp_lau/hp_lau.dds",
        stage_map_path: "bg/cc/cc07.map",
        stage_name: "cc07",
        mes_path: "data/etc/message/stage_town_west_msg_e.mes",
        msg_start: 76,
        subtitle_windows: &[],
        stream_no: 60142,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 20 #1 (`sh2pc.exe` `0x0058d610`, info `0x008d8654`): Maria rests in Room S3.
    DramaDemoPlayInfo {
        demo_no: 34,
        id: "hagureru",
        title: "Brookhaven 3F Room S3: Maria Rests (hagureru)",
        dds_path: "data/demo/mar_hagureru/hagureru.dds",
        stage_map_path: "bg/hp/hp61.map",
        stage_name: "hp61",
        mes_path: "data/etc/message/stage_hospital_3f_f_msg_e.mes",
        msg_start: 21,
        subtitle_windows: &[],
        stream_no: 60089,
        stream_start: 20,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 21 #3 (`sh2pc.exe` `0x0058cad0`, info `0x008d7bd0`): Pyramid Head pushes James off roof.
    DramaDemoPlayInfo {
        demo_no: 35,
        id: "kanaami",
        title: "Brookhaven Roof: Pyramid Head Ambush (kanaami)",
        dds_path: "data/demo/kanaami/kanaami.dds",
        stage_map_path: "bg/hp/hp82.map",
        stage_name: "hp82",
        mes_path: "data/etc/message/stage_hospital_rf_f_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60068,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 20 #14 (`sh2pc.exe` `0x0058ec90`, info `0x008d8b84`): Falling into Special Treatment Room.
    DramaDemoPlayInfo {
        demo_no: 36,
        id: "tenjou",
        title: "Brookhaven 3F: Special Treatment Room Fall (tenjou)",
        dds_path: "data/demo/tenjou/tenjou.dds",
        stage_map_path: "bg/hp/hp71.map",
        stage_name: "hp71",
        mes_path: "data/etc/message/stage_hospital_3f_f_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 0,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 20 #8 (`sh2pc.exe` `0x0058dee0`, info `0x008d8930`): Fishing Elevator Key from Shower Drain.
    DramaDemoPlayInfo {
        demo_no: 37,
        id: "tsuri",
        title: "Brookhaven 3F Shower Drain: Fishing Elevator Key (tsuri)",
        dds_path: "data/demo/tsuri/tsuri.dds",
        stage_map_path: "bg/hp/hp58.map",
        stage_name: "hp58",
        mes_path: "data/etc/message/stage_hospital_3f_f_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60125,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 18 #7 (`sh2pc.exe` `0x005908e0`, info `0x008da0dc`): Trying to leave Brookhaven early.
    DramaDemoPlayInfo {
        demo_no: 38,
        id: "hp_exit",
        title: "Brookhaven 1F Lobby: Maria Stops Early Exit (hp_exit)",
        dds_path: "data/demo/hp_exit/hp_exit.dds",
        stage_map_path: "bg/hp/hp01.map",
        stage_name: "hp01",
        mes_path: "data/etc/message/stage_hospital_1f_f_msg_e.mes",
        msg_start: 11,
        subtitle_windows: &[],
        stream_no: 60141,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 18 #8 (`sh2pc.exe` `0x00590a50`, info `0x008da1b4`): Meeting Laura in Room C2.
    DramaDemoPlayInfo {
        demo_no: 39,
        id: "lau_damasu",
        title: "Brookhaven 1F Room C2: Laura With Teddy Bears (lau_damasu)",
        dds_path: "data/demo/lau_damasu/lau_damasu.dds",
        stage_map_path: "bg/hp/hp09.map",
        stage_name: "hp09",
        mes_path: "data/etc/message/stage_hospital_1f_f_msg_e.mes",
        msg_start: 13,
        subtitle_windows: &[],
        stream_no: 60078,
        stream_start: 12,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 22 #1 (`sh2pc.exe` `0x0058b4a0`, info `0x008d711c`): Laura leads James to Examining Room 3.
    DramaDemoPlayInfo {
        demo_no: 40,
        id: "lau_damasu_1",
        title: "Brookhaven 1F West: Laura's Trap Part 1 (lau_damasu_1)",
        dds_path: "data/demo/lau_damasu_m/lau_damasu_1.dds",
        stage_map_path: "bg/hp/hp101.map",
        stage_name: "hp101",
        mes_path: "data/etc/message/stage_hospital_1fw_b_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60079,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 22 #2 (`sh2pc.exe` `0x0058b580`, info `0x008d723c`): Laura locks James in with Flesh Lips.
    DramaDemoPlayInfo {
        demo_no: 41,
        id: "lau_damasu_2",
        title: "Brookhaven 1F West: Flesh Lips Boss Intro (lau_damasu_2)",
        dds_path: "data/demo/lau_damasu2/lau_damasu_2.dds",
        stage_map_path: "bg/hp/hp101.map",
        stage_name: "hp101",
        mes_path: "data/etc/message/stage_hospital_1fw_b_msg_e.mes",
        msg_start: 10,
        subtitle_windows: &[],
        stream_no: 60080,
        stream_start: 26,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 22 #3 (`sh2pc.exe` `0x0058b740`, info `0x008d7350`): Flesh Lips outro -> Otherworld shift.
    DramaDemoPlayInfo {
        demo_no: 42,
        id: "go_to_ura_a",
        title: "Brookhaven 1F West: Otherworld Shift Part 1 (go_to_ura_a)",
        dds_path: "data/demo/go_to_ura/go_to_ura_a.dds",
        stage_map_path: "bg/hp/hp101.map",
        stage_name: "hp101",
        mes_path: "data/etc/message/stage_hospital_1fw_b_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60051,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: SEQ_GO_TO_URA,
    },
    // Stage 22 #4 (`sh2pc.exe` `0x0058b8b0`, info `0x008d737c`): Waking in Otherworld Hospital Garden.
    DramaDemoPlayInfo {
        demo_no: 43,
        id: "go_to_ura_b",
        title: "Brookhaven 1F West: Otherworld Shift Part 2 (go_to_ura_b)",
        dds_path: "data/demo/go_to_ura/go_to_ura_b.dds",
        stage_map_path: "bg/hp/hp109.map",
        stage_name: "hp109",
        mes_path: "data/etc/message/stage_hospital_1fw_b_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60052,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 26 #2 (`sh2pc.exe` `0x00588220`, info `0x008d55a8`): Pushing B1 Storeroom shelf.
    DramaDemoPlayInfo {
        demo_no: 44,
        id: "kakushi",
        title: "Brookhaven Otherworld B1: Pushing Storeroom Shelf (kakushi)",
        dds_path: "data/demo/kakushi/kakushi.dds",
        stage_map_path: "bg/hp/hp226.map",
        stage_name: "hp226",
        mes_path: "data/etc/message/stage_hospital_bf_b_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60094,
        stream_start: 18,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 26 #5 (`sh2pc.exe` `0x005892b9`, info `0x008d55ec`): Elevator Trick-or-Treat Quiz demo.
    DramaDemoPlayInfo {
        demo_no: 46,
        id: "quiz",
        title: "Brookhaven Otherworld Elevator: Trick-or-Treat Quiz (quiz)",
        dds_path: "data/demo/quizu/quiz.dds",
        stage_map_path: "bg/hp/hp218.map",
        stage_name: "hp218",
        mes_path: "data/etc/message/stage_hospital_bf_b_msg_e.mes",
        msg_start: 74,
        subtitle_windows: &[],
        stream_no: 0,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 24 #1 (`sh2pc.exe` `0x0058a6d0`, info `0x008d65e0`): 2F Day Room Refrigerator with Maria.
    DramaDemoPlayInfo {
        demo_no: 47,
        id: "reizouko",
        title: "Brookhaven Otherworld 2F: Opening Refrigerator With Maria (reizouko)",
        dds_path: "data/demo/reizouko/reizouko.dds",
        stage_map_path: "bg/hp/hp161.map",
        stage_name: "hp161",
        mes_path: "data/etc/message/stage_hospital_2f_b_msg_e.mes",
        msg_start: 6,
        subtitle_windows: &[],
        stream_no: 60109,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 27 #6 (`sh2pc.exe` `0x00587db7`, info `0x008d4c28`): Basement Corridor Elevator Escape Part 1.
    DramaDemoPlayInfo {
        demo_no: 48,
        id: "mar_dead_a",
        title: "Brookhaven Basement Corridor: Elevator Escape Part 1 (mar_dead_a)",
        dds_path: "data/demo/mar_dead/mar_dead_a.dds",
        stage_map_path: "bg/hp/hp230.map",
        stage_name: "hp230",
        mes_path: "data/etc/message/stage_hospital_pass_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60084,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: SEQ_MAR_DEAD,
    },
    // Stage 27 #6 (`sh2pc.exe` `0x00587df3`, info `0x008d4c50`): Basement Corridor Elevator Escape Part 2.
    DramaDemoPlayInfo {
        demo_no: 49,
        id: "mar_dead_b",
        title: "Brookhaven Basement Corridor: Elevator Escape Part 2 (mar_dead_b)",
        dds_path: "data/demo/mar_dead/mar_dead_b.dds",
        stage_map_path: "bg/hp/hp230.map",
        stage_name: "hp230",
        mes_path: "data/etc/message/stage_hospital_pass_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60085,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 23 #1 (`sh2pc.exe` `0x0058ad80`, info `0x008d6b10`): Arriving at 1F East Lobby from Elevator.
    DramaDemoPlayInfo {
        demo_no: 50,
        id: "hp_ele",
        title: "Brookhaven Otherworld 1F East: Elevator Arrival (hp_ele)",
        dds_path: "data/demo/hp_ele/hp_ele.dds",
        stage_map_path: "bg/hp/hp121.map",
        stage_name: "hp121",
        mes_path: "data/etc/message/stage_hospital_1fe_b_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60086,
        stream_start: 75,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 23 (`sh2pc.exe` `0x0058b35a`, info `0x008d6b98`): Exiting Brookhaven Hospital into Night Town.
    DramaDemoPlayInfo {
        demo_no: 51,
        id: "hp_exit_night",
        title: "Brookhaven Otherworld 1F East: Exit to Night Town (exit)",
        dds_path: "data/demo/exit/exit.dds",
        stage_map_path: "bg/hp/hp121.map",
        stage_name: "hp121",
        mes_path: "data/etc/message/stage_hospital_1fe_b_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60006,
        stream_start: 0,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 14 #15 (`sh2pc.exe` `0x00593170`, info `0x008de18c`): Night Town Rosewater Park statue dig.
    DramaDemoPlayInfo {
        demo_no: 52,
        id: "anahori",
        title: "Night Town Rosewater Park: Digging Under Statue (anahori)",
        dds_path: "data/demo/anahori/anahori.dds",
        stage_map_path: "bg/cc/cc07.map",
        stage_name: "cc07",
        mes_path: "data/etc/message/stage_town_west_msg_e.mes",
        msg_start: 0,
        subtitle_windows: &[],
        stream_no: 60058,
        stream_start: 32,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
    // Stage 14 #23 (`sh2pc.exe` `0x005939e0`, info `0x008de2ac`): Maria Ending / Town West demo 92.
    DramaDemoPlayInfo {
        demo_no: 92,
        id: "end_maria_e",
        title: "Town West: Maria Finale Sequence (end_maria_e)",
        dds_path: "data/demo/mar_isho_e/end_maria_e.dds",
        stage_map_path: "bg/cc/cc07.map",
        stage_name: "cc07",
        mes_path: "data/etc/message/stage_town_west_msg_e.mes",
        msg_start: 79,
        subtitle_windows: &[],
        stream_no: 60003,
        stream_start: 20,
        anm_frame_offset: 0,
        offset_x: 0.0,
        offset_z: 0.0,
        sequence_chain: &[],
    },
];

/// Stage-aware lookup handling `demo_no` collisions across acts (specifically `demo_no = 42`:
/// Stage 5 `machi.dds` vs. Stage 22 `go_to_ura_a.dds`).
#[must_use]
pub fn find_act1b_drama_demo_for_stage(
    stage: u16,
    demo_no: u16,
) -> Option<&'static DramaDemoPlayInfo> {
    if stage == 22 && demo_no == 42 {
        return DRAMA_DEMO_CATALOG_ACT1B
            .iter()
            .find(|d| d.id == "go_to_ura_a");
    }
    None
}

/// Total number of entries across [`super::catalog::DRAMA_DEMO_CATALOG`] and
/// [`DRAMA_DEMO_CATALOG_ACT1B`].
#[must_use]
pub const fn drama_demo_catalog_len() -> usize {
    super::catalog::DRAMA_DEMO_CATALOG.len() + DRAMA_DEMO_CATALOG_ACT1B.len()
}

/// Returns the unified catalog entry at `index` (`0..drama_demo_catalog_len()`).
#[must_use]
pub fn drama_demo_catalog_get(index: usize) -> Option<&'static DramaDemoPlayInfo> {
    let base_len = super::catalog::DRAMA_DEMO_CATALOG.len();
    if index < base_len {
        super::catalog::DRAMA_DEMO_CATALOG.get(index)
    } else {
        DRAMA_DEMO_CATALOG_ACT1B.get(index - base_len)
    }
}

/// Returns the unified catalog index matching short `id` (case-insensitive), searching
/// `DRAMA_DEMO_CATALOG` first and then `DRAMA_DEMO_CATALOG_ACT1B`.
#[must_use]
pub fn drama_demo_catalog_position_by_id(id: &str) -> Option<usize> {
    let base = super::catalog::DRAMA_DEMO_CATALOG;
    base.iter()
        .position(|d| d.id.eq_ignore_ascii_case(id))
        .or_else(|| {
            DRAMA_DEMO_CATALOG_ACT1B
                .iter()
                .position(|d| d.id.eq_ignore_ascii_case(id))
                .map(|idx| base.len() + idx)
        })
}

/// Stage-aware unified catalog index lookup resolving cross-act `demo_no` reuse
/// (Stage 22 `demo_no == 42` -> `"go_to_ura_a"` vs. Stage 5 `demo_no == 42` -> `"machi"`).
#[must_use]
pub fn drama_demo_catalog_position_for_stage(stage: u16, demo_no: u16) -> Option<usize> {
    let base = super::catalog::DRAMA_DEMO_CATALOG;
    if stage == 22 && demo_no == 42 {
        return DRAMA_DEMO_CATALOG_ACT1B
            .iter()
            .position(|d| d.id == "go_to_ura_a")
            .map(|idx| base.len() + idx);
    }
    base.iter().position(|d| d.demo_no == demo_no).or_else(|| {
        DRAMA_DEMO_CATALOG_ACT1B
            .iter()
            .position(|d| d.demo_no == demo_no)
            .map(|idx| base.len() + idx)
    })
}

/// Stage-aware hybrid cutscene sequence chain lookup (`SH2-249`).
///
/// Disambiguates `demo_no == 42`: Stage 22 (`stg_hospital_1fw_b`) returns [`SEQ_GO_TO_URA`]
/// (`[42, 43]`), whereas Stage 5 (`stg_town_east` `machi.dds`) returns `&[]`.
#[must_use]
pub fn sequence_chain_for_stage_demo(stage: u16, demo_no: u16) -> &'static [CutsceneSequenceStep] {
    if let Some(info) = find_act1b_drama_demo_for_stage(stage, demo_no) {
        if !info.sequence_chain.is_empty() {
            return info.sequence_chain;
        }
    }
    super::catalog::sequence_chain_for_demo_no(demo_no)
}
