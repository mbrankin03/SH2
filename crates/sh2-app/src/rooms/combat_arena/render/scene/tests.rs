//! Unit tests for `rooms/combat_arena/render/scene` (`SH2-196`, `SH2-411`, `SH2-474`).

use super::{
    should_collect_stage_model_in_cutscene, should_skip_native_closet_door,
    should_use_outdoor_tile_pool,
};
use crate::state::ActiveMapSource;
use sh2_core::events::stagemdl::MODEL_KIND_ABSTRACT_DADDY_PISTONS;
use sh2_core::world::OutdoorArea;
use sh2_core::{CS_APT_RPT_CLOSET_DEMO_NO, MODEL_KIND_CLOSET_DOOR};

#[test]
fn sh2_196_outdoor_tile_pool_stays_enabled_during_matching_campaign_drama_demo() {
    assert!(should_use_outdoor_tile_pool(
        true,
        Some("ca11"),
        ActiveMapSource::Campaign,
        Some(OutdoorArea::Ca),
        4,
        |b| b == 11,
    ));
    assert!(should_use_outdoor_tile_pool(
        true,
        Some("cb54"),
        ActiveMapSource::Campaign,
        Some(OutdoorArea::Cb),
        4,
        |b| b == 54,
    ));
    assert!(!should_use_outdoor_tile_pool(
        true,
        Some("er01"),
        ActiveMapSource::Campaign,
        Some(OutdoorArea::Ca),
        4,
        |_| true,
    ));
    assert!(!should_use_outdoor_tile_pool(
        true,
        Some("ca11"),
        ActiveMapSource::Campaign,
        Some(OutdoorArea::Cb),
        4,
        |_| true,
    ));
    assert!(!should_use_outdoor_tile_pool(
        true,
        Some("ca11"),
        ActiveMapSource::Campaign,
        Some(OutdoorArea::Ca),
        0,
        |_| true,
    ));
    assert!(!should_use_outdoor_tile_pool(
        true,
        Some("ca11"),
        ActiveMapSource::TestRoom(sh2_ui::menu::TestRoomKind::CombatArena),
        Some(OutdoorArea::Ca),
        4,
        |_| true,
    ));
    assert!(should_use_outdoor_tile_pool(
        false,
        None,
        ActiveMapSource::Campaign,
        Some(OutdoorArea::Ca),
        4,
        |_| false,
    ));
}

#[test]
fn sh2_411_outdoor_tile_pool_disabled_when_cutscene_block_not_resident() {
    assert!(!should_use_outdoor_tile_pool(
        true,
        Some("cb54"),
        ActiveMapSource::Campaign,
        Some(OutdoorArea::Cb),
        1,
        |b| b == 64,
    ));
    assert!(should_use_outdoor_tile_pool(
        true,
        Some("cb54"),
        ActiveMapSource::Campaign,
        Some(OutdoorArea::Cb),
        2,
        |b| b == 54 || b == 55,
    ));
    assert!(!should_use_outdoor_tile_pool(
        true,
        Some("ca11"),
        ActiveMapSource::Campaign,
        Some(OutdoorArea::Ca),
        1,
        |b| b == 4,
    ));
    assert!(!should_use_outdoor_tile_pool(
        true,
        Some("cc07"),
        ActiveMapSource::Campaign,
        Some(OutdoorArea::Cc),
        1,
        |b| b == 76,
    ));
}

#[test]
fn sh2_474_skip_native_closet_door_checks_all_gates_and_kind_id_or_case_insensitive_path() {
    assert!(should_skip_native_closet_door(
        true,
        true,
        CS_APT_RPT_CLOSET_DEMO_NO,
        true,
        Some(MODEL_KIND_CLOSET_DOOR),
        None,
    ));
    assert!(should_skip_native_closet_door(
        true,
        true,
        CS_APT_RPT_CLOSET_DEMO_NO,
        true,
        None,
        Some("DATA/CHR/ITEM/B_DOO.MDL"),
    ));
    assert!(should_skip_native_closet_door(
        true,
        true,
        CS_APT_RPT_CLOSET_DEMO_NO,
        true,
        None,
        Some(r"data\chr\item\b_doo.mdl"),
    ));
    assert!(!should_skip_native_closet_door(
        true,
        true,
        CS_APT_RPT_CLOSET_DEMO_NO,
        true,
        None,
        Some("data/chr/item/not_b_doo.mdl"),
    ));
    assert!(!should_skip_native_closet_door(
        false,
        true,
        CS_APT_RPT_CLOSET_DEMO_NO,
        true,
        Some(MODEL_KIND_CLOSET_DOOR),
        Some("data/chr/item/b_doo.mdl"),
    ));
    assert!(!should_skip_native_closet_door(
        true,
        false,
        CS_APT_RPT_CLOSET_DEMO_NO,
        true,
        Some(MODEL_KIND_CLOSET_DOOR),
        Some("data/chr/item/b_doo.mdl"),
    ));
    assert!(!should_skip_native_closet_door(
        true,
        true,
        19,
        true,
        Some(MODEL_KIND_CLOSET_DOOR),
        Some("data/chr/item/b_doo.mdl"),
    ));
    assert!(!should_skip_native_closet_door(
        true,
        true,
        CS_APT_RPT_CLOSET_DEMO_NO,
        false,
        Some(MODEL_KIND_CLOSET_DOOR),
        Some("data/chr/item/b_doo.mdl"),
    ));
}

#[test]
fn sh2_474_stage35_cda_pistons_collect_in_cutscene_without_duplicating_other_models() {
    assert!(should_collect_stage_model_in_cutscene(
        MODEL_KIND_ABSTRACT_DADDY_PISTONS,
        false
    ));
    assert!(!should_collect_stage_model_in_cutscene(
        MODEL_KIND_ABSTRACT_DADDY_PISTONS,
        true
    ));
    assert!(!should_collect_stage_model_in_cutscene(0x0530, false));
    assert!(!should_collect_stage_model_in_cutscene(0x0106, false));
}
