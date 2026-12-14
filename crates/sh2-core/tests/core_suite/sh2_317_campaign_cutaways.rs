//! Deterministic coroutine & retail-asset tests for all 24 remaining campaign cutaways and
//! 2 remaining `MapOpen` triggers (`SH2-317`, `sh2pc.exe` verified 1:1).

use sh2_core::config::RiddleDifficulty;
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::events::{EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A, PROG_KEY_B};
use sh2_core::inventory::InventoryManager;

struct Harness {
    runner: StageProgramRunner,
    flags: EventFlags,
    puzzle: PuzzleState,
    inv: InventoryManager,
    overlay: CutawayOverlayEngine,
}

impl Harness {
    fn new() -> Self {
        Self {
            runner: StageProgramRunner::new(),
            flags: EventFlags::default(),
            puzzle: PuzzleState::default(),
            inv: InventoryManager::new(),
            overlay: CutawayOverlayEngine::new(),
        }
    }

    fn tick(&mut self, key: u32, riddle: RiddleDifficulty) -> bool {
        self.runner.tick(
            key,
            key,
            1.0 / 60.0,
            &mut self.flags,
            &mut self.puzzle,
            &mut self.inv,
            &mut self.overlay,
            riddle,
        )
    }
}

fn run_simple_cutaway(
    stage: u8,
    prog_no: u8,
    riddle: RiddleDifficulty,
    expected_pre_msg: Option<i32>,
    expected_pic: &str,
    expected_post_msg: Option<i32>,
) -> Harness {
    let mut h = Harness::new();
    h.runner.start(stage, prog_no, 0);
    assert!(h.tick(0, riddle));
    if let Some(pre) = expected_pre_msg {
        assert_eq!(h.runner.active_message_id(), Some(pre));
        assert!(h.tick(PROG_KEY_A, riddle));
    }
    assert_eq!(h.overlay.active_picture(), Some(expected_pic));
    if let Some(post) = expected_post_msg {
        assert!(h.tick(PROG_KEY_A, riddle));
        assert_eq!(h.runner.active_message_id(), Some(post));
        assert_eq!(h.overlay.active_picture(), Some(expected_pic));
    }
    assert!(!h.tick(PROG_KEY_A, riddle));
    assert_eq!(h.overlay.active_picture(), None);
    assert!(!h.runner.is_player_locked());
    h
}

#[test]
fn sh2_317_act1_simple_and_riddle_cutaways() {
    run_simple_cutaway(
        5,
        2,
        RiddleDifficulty::Normal,
        None,
        "out_p_spana",
        Some(32),
    );
    run_simple_cutaway(
        6,
        3,
        RiddleDifficulty::Normal,
        Some(1),
        "apt_p_tourist",
        Some(0),
    );

    // Stage 7 #2: Clock memo (Easy -> clock_memo_2 + flag 75 + msg 9; Normal -> clock_memo + flag 78 + msg 5)
    let h_easy = run_simple_cutaway(
        7,
        2,
        RiddleDifficulty::Easy,
        Some(4),
        "apt_clock_memo_2",
        Some(9),
    );
    assert!(h_easy.flags.get(75) && !h_easy.flags.get(78));
    let h_norm = run_simple_cutaway(
        7,
        2,
        RiddleDifficulty::Normal,
        Some(4),
        "apt_clock_memo",
        Some(5),
    );
    assert!(h_norm.flags.get(78) && !h_norm.flags.get(75));

    // Stage 7 #2 Cancel at msg 4 aborts without cutaway or completion flag
    let mut h = Harness::new();
    h.runner.start(7, 2, 78);
    assert!(h.tick(0, RiddleDifficulty::Normal));
    assert!(!h.tick(PROG_KEY_B, RiddleDifficulty::Normal));
    assert_eq!(h.overlay.active_picture(), None);
    assert!(!h.flags.get(78));

    run_simple_cutaway(
        7,
        16,
        RiddleDifficulty::Normal,
        Some(26),
        "apt_p_endhint",
        Some(27),
    );
    run_simple_cutaway(
        7,
        17,
        RiddleDifficulty::Normal,
        Some(26),
        "apt_p_endhint",
        Some(28),
    );
    run_simple_cutaway(
        7,
        18,
        RiddleDifficulty::Normal,
        Some(26),
        "apt_p_endhint",
        Some(29),
    );
    run_simple_cutaway(
        10,
        7,
        RiddleDifficulty::Normal,
        Some(0),
        "apt_p_family",
        None,
    );

    let h_lm = run_simple_cutaway(
        14,
        21,
        RiddleDifficulty::Normal,
        None,
        "out_p_lostmemory",
        Some(11),
    );
    assert!(h_lm.inv.has_item(74));
}

#[test]
fn sh2_317_stage14_town_west_map_and_statue_box_cutaways() {
    let mut h = Harness::new();
    let n = RiddleDifficulty::Normal;

    // Stage 14 #2: Town West map (`out_p_outmapw` + MapOpen(3) + SE 0x2b17 + msg 110 + flags 1530/1536)
    h.runner.start(14, 2, 0);
    assert!(h.tick(0, n));
    assert_eq!(h.runner.active_message_id(), Some(95));
    assert!(h.tick(PROG_KEY_A, n));
    assert_eq!(h.overlay.active_picture(), Some("out_p_outmapw"));
    assert!(h.tick(PROG_KEY_A, n));
    assert_eq!(h.runner.take_open_map_id(), Some(3));
    assert!(h.runner.sound_effects().contains(&0x2b17));
    assert!(h.tick(0, n));
    assert_eq!(h.runner.active_message_id(), Some(110));
    assert!(!h.tick(PROG_KEY_A, n));
    assert!(h.flags.get(1530) && h.flags.get(1536));

    // Stage 14 #17: Statue box with Wrench (58) -> Old Bronze Key (40)
    h.inv.item_get_now(58);
    h.runner.start(14, 17, 0);
    assert!(h.tick(0, n));
    assert_eq!(h.overlay.active_picture(), Some("out_statuebox"));
    assert_eq!(h.runner.active_message_id(), Some(73));
    assert!(h.tick(PROG_KEY_A, n));
    assert_eq!(h.overlay.active_picture(), Some("out_statuekey"));
    assert!(h.inv.has_item(40));
    assert_eq!(h.runner.active_message_id(), Some(74));
    assert!(!h.tick(PROG_KEY_A, n));
    assert_eq!(h.overlay.active_picture(), None);

    // Stage 14 #18: Flag-branched statue inspect
    run_simple_cutaway(14, 18, n, None, "out_statuebox", Some(3));
    h.flags.set(257, true);
    h.runner.start(14, 18, 0);
    assert!(h.tick(0, n));
    assert_eq!(h.overlay.active_picture(), Some("out_statuekey"));
    assert!(h.tick(PROG_KEY_A, n));
    assert_eq!(h.runner.active_message_id(), Some(94));
    assert!(!h.tick(PROG_KEY_A, n));
}

#[test]
fn sh2_317_hospital_cutaways_and_stage23_map_open() {
    let mut h = Harness::new();
    let n = RiddleDifficulty::Normal;

    // Stage 18 #2: Doctor's memo with key (`hsp_p_doctormemo` + item 35)
    h.runner.start(18, 2, 0);
    assert!(h.tick(0, n));
    assert_eq!(h.runner.active_message_id(), Some(4));
    assert!(h.tick(PROG_KEY_A, n));
    assert_eq!(h.overlay.active_picture(), Some("hsp_p_doctormemo"));
    assert!(h.tick(PROG_KEY_A, n));
    assert_eq!(h.runner.active_message_id(), Some(5));
    assert!(h.tick(PROG_KEY_A, n));
    assert!(h.inv.has_item(35));
    assert!(!h.tick(PROG_KEY_A, n));

    run_simple_cutaway(18, 3, n, None, "hsp_p_doctormemo", Some(5));
    run_simple_cutaway(18, 6, n, Some(3), "hsp_p_patient", Some(2));

    // Stage 21 #5: Roof diary (`msg 0` -> `hsp_p_diary` -> `msg 1` -> `msg 2`)
    h.runner.start(21, 5, 0);
    assert!(h.tick(0, n));
    assert_eq!(h.runner.active_message_id(), Some(0));
    assert!(h.tick(PROG_KEY_A, n));
    assert_eq!(h.overlay.active_picture(), Some("hsp_p_diary"));
    assert!(h.tick(PROG_KEY_A, n));
    assert_eq!(h.runner.active_message_id(), Some(1));
    assert!(h.tick(PROG_KEY_A, n));
    assert_eq!(h.runner.active_message_id(), Some(2));
    assert!(!h.tick(PROG_KEY_A, n));

    // Stage 22 #5: UFO garden 4-slide sequence
    h.runner.start(22, 5, 0);
    for slide in [
        "ufo_ufoniwa01",
        "ufo_ufoniwa02",
        "ufo_ufoniwa03",
        "ufo_ufoniwa04",
    ] {
        assert!(h.tick(PROG_KEY_A, n));
        assert_eq!(h.overlay.active_picture(), Some(slide));
    }
    assert!(!h.tick(PROG_KEY_A, n));

    // Stage 23 #3: Lobby Historical Society leaflet & key (`MapOpen(2)` + SE 0x2b17 + item 39)
    h.runner.start(23, 3, 0);
    assert!(h.tick(0, n));
    assert_eq!(h.overlay.active_picture(), Some("hsp_p_musiuminfo"));
    assert!(h.tick(PROG_KEY_A, n));
    assert_eq!(h.runner.active_message_id(), Some(4));
    assert!(h.tick(PROG_KEY_A, n));
    assert_eq!(h.runner.take_open_map_id(), Some(2));
    assert!(h.runner.sound_effects().contains(&0x2b17));
    assert!(h.tick(0, n));
    assert_eq!(h.runner.active_message_id(), Some(3));
    assert!(h.tick(PROG_KEY_A, n));
    assert!(h.inv.has_item(39));
    assert_eq!(h.overlay.active_picture(), Some("hsp_p_musiuminfo"));
    assert_eq!(h.runner.active_message_id(), Some(2));
    assert!(!h.tick(PROG_KEY_A, n));
}

#[test]
fn sh2_317_act2_prison_labyrinth_lake_and_hotel_cutaways() {
    let n = RiddleDifficulty::Normal;
    run_simple_cutaway(31, 7, n, Some(1), "dls_p_magazin", Some(2));
    run_simple_cutaway(31, 8, n, None, "dls_p_pull_off", Some(0));
    run_simple_cutaway(35, 5, n, Some(1), "dls_p_newspaper", Some(0));

    for (riddle, pic, msg, flag) in [
        (RiddleDifficulty::Easy, "dls_p_hanging_easy", 9, 361),
        (RiddleDifficulty::Normal, "dls_p_hanging_normal", 10, 362),
        (RiddleDifficulty::Hard, "dls_p_hanging_hard", 11, 363),
        (RiddleDifficulty::Extra, "dls_p_hanging_extra", 12, 612),
    ] {
        let h = run_simple_cutaway(36, 3, riddle, None, pic, Some(msg));
        assert!(h.flags.get(flag), "flag {flag} must be set for {riddle:?}");
    }

    let mut h = Harness::new();
    h.runner.start(38, 5, 0);
    for slide in [
        "ufo_ufomizu01",
        "ufo_ufomizu02",
        "ufo_ufomizu03",
        "ufo_ufomizu04",
    ] {
        assert!(h.tick(PROG_KEY_A, n));
        assert_eq!(h.overlay.active_picture(), Some(slide));
    }
    assert!(!h.tick(PROG_KEY_A, n));

    let h_cc = run_simple_cutaway(45, 2, n, None, "htl_p_redreling", Some(1));
    assert!(h_cc.inv.has_item(75));
}

#[test]
fn sh2_317_all_34_campaign_cutaway_textures_decode_from_retail_disk() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.has_ps2_pic_pack() {
        return;
    }
    let loader = sh2_assets::TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let all_pics = [
        "out_p_spana",
        "apt_p_tourist",
        "apt_clock_memo",
        "apt_clock_memo_2",
        "apt_p_endhint",
        "apt_p_family",
        "out_p_outmapw",
        "out_statuebox",
        "out_statuekey",
        "out_statuekey2",
        "out_p_lostmemory",
        "hsp_p_doctormemo",
        "hsp_p_doctormemo_key",
        "hsp_p_patient",
        "hsp_p_diary",
        "ufo_ufoniwa01",
        "ufo_ufoniwa02",
        "ufo_ufoniwa03",
        "ufo_ufoniwa04",
        "hsp_p_musiuminfo",
        "hsp_p_museuminfo_key",
        "dls_p_magazin",
        "dls_p_pull_off",
        "dls_p_newspaper",
        "dls_p_hanging_easy",
        "dls_p_hanging_normal",
        "dls_p_hanging_hard",
        "dls_p_hanging_extra",
        "dls_p_hanging_2",
        "ufo_ufomizu01",
        "ufo_ufomizu02",
        "ufo_ufomizu03",
        "ufo_ufomizu04",
        "htl_p_redreling",
    ];
    for pic in all_pics {
        let tex = loader
            .load_cutaway_texture(pic, false)
            .unwrap_or_else(|e| panic!("retail cutaway {pic} must decode: {e}"));
        assert!(
            tex.texture.width >= 64 && tex.texture.height >= 64,
            "{pic} ({}x{})",
            tex.texture.width,
            tex.texture.height
        );
        assert!(tex.texture.rgba.iter().any(|&b| b != 0), "{pic} non-empty");
    }
}
