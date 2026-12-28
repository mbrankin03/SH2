//! Unit tests verifying `--qa-tour` playlists, catalogs, navigation, and CLI parsing (`SH2-379`).

use std::collections::HashSet;
use std::str::FromStr;

use sh2_core::cutscene::find_drama_demo_by_id;
use sh2_core::inventory::CATALOG_ITEM_COUNT;
use sh2_core::room_loader::stage_room_descriptor;

use super::{QaTourPlaylistKind, QaTourSession, ALL_QA_TOUR_PLAYLISTS};

#[test]
fn all_playlists_are_non_empty_with_valid_stages_cutscenes_items_and_poses() {
    for &kind in ALL_QA_TOUR_PLAYLISTS {
        let stops = kind.stops();
        assert!(!stops.is_empty(), "Playlist {:?} must not be empty", kind);

        let mut seen_ids = HashSet::new();
        for stop in stops {
            assert!(
                seen_ids.insert(stop.id),
                "Duplicate stop ID '{}' in playlist {:?}",
                stop.id,
                kind
            );
            assert!(
                !stop.title.is_empty() && !stop.what_to_check.is_empty(),
                "Stop '{}' in {:?} must have non-empty title and checklist",
                stop.id,
                kind
            );
            assert!(
                (1..=58).contains(&stop.stage_id),
                "Stop '{}' has out-of-range stage_id {}",
                stop.id,
                stop.stage_id
            );
            assert!(
                stage_room_descriptor(stop.stage_id).is_some(),
                "Stop '{}' stage_id {} missing from stage_room_descriptor",
                stop.id,
                stop.stage_id
            );
            let (pos, yaw) = stop.resolve_spawn_pose();
            assert!(
                pos.iter().all(|v| v.is_finite()) && yaw.is_finite(),
                "Stop '{}' resolved non-finite pose: {pos:?} yaw={yaw}",
                stop.id
            );
            if let Some(cs_id) = stop.cutscene_id {
                assert!(
                    find_drama_demo_by_id(cs_id).is_some(),
                    "Stop '{}' cutscene_id '{}' missing from sh2-core DramaDemo catalog",
                    stop.id,
                    cs_id
                );
            }
            for &(item_id, qty) in stop.pre_grant_items {
                assert!(
                    (1..=CATALOG_ITEM_COUNT as u8).contains(&item_id) && qty > 0,
                    "Stop '{}' has invalid pre_grant_item ({item_id}, {qty})",
                    stop.id
                );
            }
            if let Some(weapon_id) = stop.weapon_equip {
                assert!(
                    (1..=CATALOG_ITEM_COUNT as u8).contains(&weapon_id),
                    "Stop '{}' has invalid weapon_equip ID {weapon_id}",
                    stop.id
                );
            }
        }
    }
}

#[test]
fn cutscenes_playlist_drops_into_gameplay_and_bosses_cover_all_encounters() {
    for stop in QaTourPlaylistKind::Cutscenes.stops() {
        assert!(
            stop.cutscene_id.is_some(),
            "Cutscenes stop '{}' must specify a cutscene_id",
            stop.id
        );
        assert!(
            stop.drop_into_gameplay_after_cutscene,
            "Cutscenes stop '{}' must drop into gameplay after cutscene",
            stop.id
        );
    }

    let boss_ids: Vec<&str> = QaTourPlaylistKind::Bosses
        .stops()
        .iter()
        .map(|s| s.id)
        .collect();
    for expected in [
        "boss-ph-stairwell",
        "boss-flesh-lips",
        "boss-abstract-daddy",
        "boss-eddie-1",
        "boss-eddie-2",
        "boss-twin-ph",
        "boss-mary-maria",
    ] {
        assert!(
            boss_ids.contains(&expected),
            "Bosses playlist missing expected boss stop '{expected}'"
        );
    }
}

#[test]
fn woodside_room_205_stop_preserves_authentic_no_flashlight_state() {
    for playlist in [QaTourPlaylistKind::Campaign, QaTourPlaylistKind::WoodSide] {
        let stop = playlist
            .stops()
            .iter()
            .find(|s| s.room_id == Some("ap30"))
            .expect("Room 205 stop must exist");
        assert!(
            !stop.pre_grant_items.iter().any(|&(id, _)| id == 18),
            "Room 205 stop must not pre-grant Flashlight (18)"
        );
        assert!(
            !stop.pre_set_flags.contains(&625),
            "Room 205 stop must not pre-set flashlight pickup flag 625"
        );
    }
}

#[test]
fn woodside_room_202_ap34_stops_land_inside_butterfly_room_bounds() {
    use sh2_core::ai::creatures::insects::ROOM_APART_E2F_BUTTERFLY_ID;
    use sh2_core::campaign::room_name::room_name_for_stage_pos;

    for playlist in [QaTourPlaylistKind::Campaign, QaTourPlaylistKind::WoodSide] {
        let stop = playlist
            .stops()
            .iter()
            .find(|s| s.room_id == Some("ap34"))
            .expect("Room 202 ap34 stop must exist");
        let (pos, _) = stop.resolve_spawn_pose();
        assert_eq!(
            room_name_for_stage_pos(stop.stage_id, pos),
            ROOM_APART_E2F_BUTTERFLY_ID,
            "Room 202 stop '{}' must spawn inside Room 202 (0x16), got pos={pos:?}",
            stop.id
        );
    }
}

#[test]
fn session_navigation_wraps_cleanly_and_formats_labels() {
    let mut session = QaTourSession::new(QaTourPlaylistKind::BlueCreek);
    assert_eq!(session.len(), 3);
    assert!(!session.is_empty());
    assert_eq!(session.current().id, "bc-ap84");
    assert!(session.progress_label().starts_with("[1/3] Blue Creek:"));

    // Wrap backward from index 0 -> last stop.
    let wrapped_prev = session.prev();
    assert_eq!(wrapped_prev.id, "bc-ap108");
    assert_eq!(session.current_index, 2);

    // Wrap forward from last stop -> index 0.
    let wrapped_next = session.next();
    assert_eq!(wrapped_next.id, "bc-ap84");
    assert_eq!(session.current_index, 0);

    // Direct jump valid & out-of-bounds.
    assert_eq!(session.jump(1).map(|s| s.id), Some("bc-ap96"));
    assert_eq!(session.jump(99), None);
    assert_eq!(session.current_index, 1);

    let (header, detail) = session.banner_lines();
    assert!(header.contains("[2/3] Blue Creek:"));
    assert!(header.contains("(PgUp/PgDn)"));
    assert!(detail.starts_with("Check: "));
}

#[test]
fn cli_playlist_parsing_supports_canonical_names_aliases_and_errors() {
    for &kind in ALL_QA_TOUR_PLAYLISTS {
        let parsed = QaTourPlaylistKind::from_str(kind.cli_name()).expect("canonical name");
        assert_eq!(parsed, kind);
        let parsed_upper =
            QaTourPlaylistKind::from_str(&kind.cli_name().to_uppercase()).expect("uppercase");
        assert_eq!(parsed_upper, kind);
    }

    assert_eq!(
        QaTourPlaylistKind::from_str("wood-side"),
        Ok(QaTourPlaylistKind::WoodSide)
    );
    assert_eq!(
        QaTourPlaylistKind::from_str("blue_creek"),
        Ok(QaTourPlaylistKind::BlueCreek)
    );
    assert_eq!(
        QaTourPlaylistKind::from_str("boss"),
        Ok(QaTourPlaylistKind::Bosses)
    );
    assert_eq!(
        QaTourPlaylistKind::from_str("cutscene"),
        Ok(QaTourPlaylistKind::Cutscenes)
    );
    assert!(QaTourPlaylistKind::from_str("not-a-playlist").is_err());

    let list_text = QaTourPlaylistKind::format_playlist_list();
    assert!(list_text.contains("campaign"));
    assert!(list_text.contains("cutscenes"));
    assert!(list_text.contains("bosses"));
}

#[test]
fn every_qa_tour_stop_room_id_matches_spawn_pose_room() {
    let mut mismatches = Vec::new();
    for &kind in ALL_QA_TOUR_PLAYLISTS {
        for stop in kind.stops() {
            let (pos, _yaw) = stop.resolve_spawn_pose();
            if let Some(resolved) =
                sh2_core::campaign::resolve_room_id_for_stage_pos(stop.stage_id, pos)
            {
                if let Some(override_room) = stop.room_id {
                    if override_room != resolved {
                        mismatches.push(format!(
                            "{}/{} (stg {}): room_id={:?} != resolved={:?} at pos={:?}",
                            kind.cli_name(),
                            stop.id,
                            stop.stage_id,
                            override_room,
                            resolved,
                            pos
                        ));
                    }
                }
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "QA Tour stops with room_id mismatching spawn pose:\n{}",
        mismatches.join("\n")
    );
}

#[test]
fn sh2_413_hp178_otherworld_stops_spawn_in_hp178_with_post_flesh_lips_flags() {
    use crate::dev_console::checkpoints::act_flags::FLAG_MARIA_ACCOMPANYING;
    use sh2_core::campaign::resolve_room_id_for_stage_pos;

    for (playlist, stop_id) in [
        (QaTourPlaylistKind::Campaign, "camp-hp178"),
        (QaTourPlaylistKind::Hospital, "hp-hp178"),
    ] {
        let stop = playlist
            .stops()
            .iter()
            .find(|s| s.id == stop_id)
            .expect("hp178 stop must exist");
        assert_eq!(stop.stage_id, 22);
        assert_eq!(stop.room_id, Some("hp178"));
        let (pos, yaw) = stop.resolve_spawn_pose();
        assert_eq!(pos, [-104_927.5, 0.0, -260_200.0]);
        assert!((yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        for f in 207..=214 {
            assert!(
                stop.pre_set_flags.contains(&f),
                "{stop_id} must set post-Flesh-Lips flag {f}"
            );
        }
        assert!(
            !stop.pre_set_flags.contains(&FLAG_MARIA_ACCOMPANYING),
            "{stop_id} must omit FLAG_MARIA_ACCOMPANYING (flag 15)"
        );

        // Verify room lookup & spawn point sit cleanly on retail `hp178.cld` when retail assets exist.
        let cld_path = sh2_assets::AssetPathResolver::resolve()
            .data_dir
            .join("bg/hp/hp178.cld");
        if cld_path.exists() {
            assert_eq!(
                resolve_room_id_for_stage_pos(stop.stage_id, pos).as_deref(),
                Some("hp178")
            );
            let bytes = std::fs::read(&cld_path).expect("read hp178.cld");
            let cld = sh2_assets::formats::cld::parse_cld(&bytes).expect("parse hp178.cld");
            let world = sh2_core::collision::CollisionWorld::from_cld(&cld);
            let floor_y = world
                .sample_floor_height(pos[0], pos[2], pos[1], 500.0, 500.0)
                .expect("hp178 spawn must sit above a valid hp178.cld floor triangle");
            assert!(floor_y.abs() < 50.0, "expected y ~ 0.0, got {floor_y}");
        }
    }
}

#[test]
fn boss_tour_catalog_parity_guards() {
    use crate::dev_console::checkpoints::act_flags::FLAG_MARIA_ACCOMPANYING;
    let stops = QaTourPlaylistKind::Bosses.stops();

    let flesh_lips = stops.iter().find(|s| s.id == "boss-flesh-lips").unwrap();
    assert!(
        !flesh_lips.pre_set_flags.contains(&FLAG_MARIA_ACCOMPANYING),
        "Maria must not accompany James in hp37 Flesh Lips boss fight"
    );

    let go_to_ura = QaTourPlaylistKind::Cutscenes
        .stops()
        .iter()
        .find(|s| s.id == "cs-go-to-ura")
        .expect("cs-go-to-ura stop must exist");
    assert!(
        !go_to_ura.pre_set_flags.contains(&FLAG_MARIA_ACCOMPANYING),
        "Maria must not accompany James in hp37 go_to_ura_a cutscene (SH2-427)"
    );

    let daddy = stops
        .iter()
        .find(|s| s.id == "boss-abstract-daddy")
        .unwrap();
    assert_eq!(daddy.scripted_boss_spawns.len(), 1);
    assert_eq!(
        daddy.scripted_boss_spawns[0].sub_type, 6,
        "Abstract Daddy boss must use active boss sub_type=6, not 0x0d event actor"
    );

    let twin_ph = stops.iter().find(|s| s.id == "boss-twin-ph").unwrap();
    assert_eq!(twin_ph.room_id, Some("ru25"));
    assert_eq!(twin_ph.scripted_boss_spawns.len(), 2);
    assert!(twin_ph
        .scripted_boss_spawns
        .iter()
        .all(|sp| sp.kind == 0x0209 && sp.sub_type == 6));

    let mary = stops.iter().find(|s| s.id == "boss-mary-maria").unwrap();
    let (mary_pos, _) = mary.resolve_spawn_pose();
    assert!(
        mary_pos[1] <= -15_000.0,
        "Mary Final Boss James pose must spawn on ru73 rooftop, got y={}",
        mary_pos[1]
    );
}

#[test]
fn cutscenes_tour_stops_match_demo_room_start_chain_at_zero_and_spawn_in_room() {
    use sh2_core::campaign::room_name::room_name_for_stage_pos;
    use sh2_core::cutscene::{sequence_chain_for_stage_demo, CutsceneSequenceStep};

    let stops = QaTourPlaylistKind::Cutscenes.stops();
    assert_eq!(
        stops.len(),
        20,
        "Cutscenes QA Tour must contain all 20 stops"
    );

    for stop in stops {
        let cs_id = stop
            .cutscene_id
            .unwrap_or_else(|| panic!("Cutscenes stop '{}' missing cutscene_id", stop.id));
        let info = find_drama_demo_by_id(cs_id).unwrap_or_else(|| {
            panic!(
                "Cutscenes stop '{}' cutscene_id '{}' missing from DramaDemo catalog",
                stop.id, cs_id
            )
        });

        // 1. Explicit `room_id` must match `DramaDemoPlayInfo::stage_name` 1:1.
        assert_eq!(
            stop.room_id,
            Some(info.stage_name),
            "Cutscenes stop '{}' room_id {:?} must equal DramaDemoPlayInfo::stage_name '{}'",
            stop.id,
            stop.room_id,
            info.stage_name
        );

        // 2. Any chained cutscene must start at index 0 of its `sequence_chain`.
        let chain = sequence_chain_for_stage_demo(stop.stage_id, info.demo_no);
        if let Some(first_step) = chain.first() {
            assert_eq!(
                *first_step,
                CutsceneSequenceStep::InEngineDemo {
                    demo_no: info.demo_no,
                },
                "Cutscenes stop '{}' ('{}', demo_no={}) must start at index 0 of sequence_chain",
                stop.id,
                cs_id,
                info.demo_no
            );
        }

        // 3. Spawn pose must land inside a valid room cell (`RoomName != 0`) and resolve to the
        //    matching `DramaDemoPlayInfo::stage_name` room (outdoor grid tables always run, and
        //    indoor `.cld` floor checks run whenever retail assets are present).
        let (pos, _) = stop.resolve_spawn_pose();
        assert_ne!(
            room_name_for_stage_pos(stop.stage_id, pos),
            0,
            "Cutscenes stop '{}' spawn pose {pos:?} resolved to invalid PS2 RoomName 0",
            stop.id
        );
        if let Some(resolved) =
            sh2_core::campaign::resolve_room_id_for_stage_pos(stop.stage_id, pos)
        {
            assert_eq!(
                resolved, info.stage_name,
                "Cutscenes stop '{}' spawn pose {pos:?} resolved to '{}' instead of '{}'",
                stop.id, resolved, info.stage_name
            );
        }
    }
}
