use super::*;

#[test]
fn test_all_stages_resolve_to_exact_chizu_select_map_ids() {
    let flags = EventFlags::new();
    // Verify every stage ID 0..=58 against CHZ_CRT_BLOCK + ChizuSelect (sh2pc.exe 0x0049ac70).
    let expected: [(u16, u8); 59] = [
        (0, 0),
        (1, 12),
        (2, 1),
        (3, 1),
        (4, 1),
        (5, 2),
        (6, 4),
        (7, 5),
        (8, 6),
        (9, 6),
        (10, 7),
        (11, 8),
        (12, 4),
        (13, 4),
        (14, 3),
        (15, 3),
        (16, 3),
        (17, 3),
        (18, 12),
        (19, 13),
        (20, 13),
        (21, 13),
        (22, 14),
        (23, 14),
        (24, 15),
        (25, 15),
        (26, 14),
        (27, 0),
        (28, 3),
        (29, 0),
        (30, 0),
        (31, 16),
        (32, 16),
        (33, 16),
        (34, 18),
        (35, 18),
        (36, 18),
        (37, 0),
        (38, 3),
        (39, 20),
        (40, 21),
        (41, 22),
        (42, 23),
        (43, 24),
        (44, 25),
        (45, 26),
        (46, 27),
        (47, 0),
        (48, 0),
        (49, 0),
        (50, 0),
        (51, 0),
        (52, 0),
        (53, 3),
        (54, 3),
        (55, 36),
        (56, 36),
        (57, 0),
        (58, 7),
    ];
    for (stage_id, expected_map) in expected {
        let room = stage_to_default_room_id(stage_id, false);
        let resolved = chizu_select(room, [0.0, 0.0, 0.0], &flags);
        assert_eq!(
            resolved, expected_map,
            "stage {stage_id} -> room 0x{room:02x} resolved to map {resolved}, expected {expected_map}"
        );
    }

    // Verify Maria scenario stages 53..=58 with is_maria = true
    for (stage_id, expected_map) in [(53, 3), (54, 3), (55, 36), (56, 36), (57, 0), (58, 7)] {
        let room = stage_to_default_room_id(stage_id, true);
        let resolved = chizu_select(room, [0.0, 0.0, 0.0], &flags);
        assert_eq!(
            resolved, expected_map,
            "Maria stage {stage_id} -> room 0x{room:02x} resolved to map {resolved}, expected {expected_map}"
        );
    }

    // Verify Hotel Employee map upgrade (flag 31) across Normal (39..=42) & Otherworld (43..=46)
    let mut hotel_emp_flags = EventFlags::new();
    hotel_emp_flags.set(31, true);
    for (stage_id, expected_map) in [
        (39, 28),
        (40, 29),
        (41, 30),
        (42, 31),
        (43, 32),
        (44, 33),
        (45, 34),
        (46, 35),
    ] {
        let room = stage_to_default_room_id(stage_id, false);
        let resolved = chizu_select(room, [0.0, 0.0, 0.0], &hotel_emp_flags);
        assert_eq!(
            resolved, expected_map,
            "Hotel Employee stage {stage_id} -> room 0x{room:02x} resolved to map {resolved}, expected {expected_map}"
        );
    }
}
