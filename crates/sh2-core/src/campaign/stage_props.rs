//! Campaign static & flag-gated stage `Model_List` (`Stage_Data::mdl_list`) prop spawning.
//!
//! Verified 1:1 against:
//! - PS2 Prototype `SLUS_202.28`: `ConnectCharaWorkAdminOut` (`0x001cafe0..0x001cb340`,
//!   `Event/chara_admin.c:246-267`), `ConnectCharaWorkAdminIn` (`0x001cb8c0..0x001cb960`,
//!   `Event/chara_admin.c:415-432`), and `CharaDataFileSearch` (`0x00238b60`,
//!   `Event/chara_data_load.c`).
//! - Retail PC `sh2pc.exe`: `item_list` chara-ID-to-`.mdl` table (`0x0088a910`, 195 entries)
//!   and per-stage `Model_List` arrays (e.g., Stage 4 `stg_forest.c` `0x008e7470`:
//!   `0x0300` `c1b.mdl`, `0x0303` `c4b.mdl`, `0x0746` `x_wp_csaw.mdl`, `0x055d` `mal.mdl`).
//!
//! Pure data and deterministic evaluation with zero `wgpu`, `winit`, or audio dependencies
//! (`AGENTS.md` §1).

use crate::campaign::room_name::room_name_for_stage_pos;
use crate::events::stages_act1::act1_stage_descriptor;
use crate::events::stages_act2::act2_stage_model_list;
use crate::events::EventFlags;
use crate::types::ModelListEntry;
use crate::world::outdoor_grid::OutdoorArea;

/// Live campaign `Model_List` (`Stage_Data::mdl_list`) prop descriptor emitted by
/// [`CampaignOrchestrator`](super::CampaignOrchestrator) for `sh2-app` to load and render
/// in the 3D scene (`SLUS_202.28` `ConnectCharaWorkAdminOut` `0x001cafe0` /
/// `ConnectCharaWorkAdminIn` `0x001cb8c0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CampaignStagePropSpawn {
    /// Original Team Silent `chara_kind` ID (e.g. `0x0300` parked car, `0x055d` stacked log pile
    /// `mal.mdl`, `0x0746` NG+ chainsaw `x_wp_csaw.mdl`).
    pub kind: u16,
    /// Per-stage instance sub-ID (`ModelListEntry::id`, distinguishing multiple instances of the
    /// same `.mdl` in one stage such as parked cars `0x0300` IDs `0, 1, 2` in Town East).
    pub instance_id: i16,
    /// Relative `.mdl` path under retail `Silent Hill 2/` root (`sh2pc.exe` `0x0088a910`).
    pub mdl_rel_path: &'static str,
    /// World-space position `[x, y, z]` in PS2 millimeters (`ModelListEntry::pos[0..3]`).
    pub position_mm: [f32; 3],
    /// World-space Euler rotation `[rx, ry, rz]` in radians (`ModelListEntry::rot[0..3]`,
    /// applied via `shRotMatrixZ` -> `shRotMatrixY` -> `shRotMatrixX` in `item_screen_obj.c:187-189`).
    pub rotation_rad: [f32; 3],
}

/// Maps a Team Silent `Model_List` `chara_kind` ID to its retail PC `.mdl` relative path.
///
/// Extracted 1:1 from `sh2pc.exe` `item_list` (`0x0088a910..0x0088b540`, 195 entries,
/// `CharaDataFileSearch` `SLUS_202.28` `0x00238b60`).
#[must_use]
pub const fn stage_prop_mdl_rel_path(chara_kind: u16) -> Option<&'static str> {
    match chara_kind {
        0x0300 => Some("data/chr/item/c1b.mdl"),
        0x0301 => Some("data/chr/item/c2b.mdl"),
        0x0302 => Some("data/chr/item/c3b.mdl"),
        0x0303 => Some("data/chr/item/c4b.mdl"),
        0x0304 => Some("data/chr/item/c5b.mdl"),
        0x0305 => Some("data/chr/item/c6b.mdl"),
        0x0306 => Some("data/chr/item/c7b.mdl"),
        0x0307 => Some("data/chr/item/c8b.mdl"),
        0x0308 => Some("data/chr/item/c9b.mdl"),
        0x0309 => Some("data/chr/item/cab.mdl"),
        0x030a => Some("data/chr/item/cbb.mdl"),
        0x030b => Some("data/chr/item/ccb.mdl"),
        0x030c => Some("data/chr/item/tlr.mdl"),
        0x030d => Some("data/chr/item/dhb.mdl"),
        0x030e => Some("data/chr/item/dhv.mdl"),
        0x030f => Some("data/chr/item/ura2.mdl"),
        0x0310 => Some("data/chr/item/ura0.mdl"),
        0x0311 => Some("data/chr/item/ura1.mdl"),
        0x0312 => Some("data/chr/item/kab.mdl"),
        0x0313 => Some("data/chr/item/ura3.mdl"),
        0x0405 => Some("data/chr/item/i_bear.mdl"),
        0x0409 => Some("data/chr/item/b_tel.mdl"),
        0x040a => Some("data/chr/item/b_d00.mdl"),
        0x040b => Some("data/chr/item/b_rei.mdl"),
        0x040c => Some("data/chr/item/b_doo.mdl"),
        0x0410 => Some("data/chr/item/b_d03.mdl"),
        0x0411 => Some("data/chr/item/b_pia.mdl"),
        0x0412 => Some("data/chr/item/b_d02.mdl"),
        0x0414 => Some("data/chr/item/b_ami.mdl"),
        0x0415 => Some("data/chr/item/pxx.mdl"),
        0x0419 => Some("data/chr/item/b_d01.mdl"),
        0x041a => Some("data/chr/item/i_mdrug.mdl"),
        0x041c => Some("data/chr/item/b_rop.mdl"),
        0x0421 => Some("data/chr/item/b_nik.mdl"),
        0x0422 => Some("data/chr/item/b_clo.mdl"),
        0x0426 => Some("data/chr/item/b_do4.mdl"),
        0x0427 => Some("data/chr/item/b_tan.mdl"),
        0x0428 => Some("data/chr/item/d09.mdl"),
        0x0429 => Some("data/chr/item/b_d06.mdl"),
        0x042b => Some("data/chr/item/dm2.mdl"),
        0x042c => Some("data/chr/item/b_dor.mdl"),
        0x042e => Some("data/chr/item/b_piz.mdl"),
        0x042f => Some("data/chr/item/b_bol.mdl"),
        0x0431 => Some("data/chr/item/b_d08.mdl"),
        0x0434 => Some("data/chr/item/i_headphone.mdl"),
        0x0437 => Some("data/chr/item/b_sti.mdl"),
        0x0438 => Some("data/chr/item/b_d10.mdl"),
        0x043a => Some("data/chr/item/b_ori.mdl"),
        0x043b => Some("data/chr2/item/b_d1x.mdl"),
        0x043d => Some("data/chr2/item/b_d8x.mdl"),
        0x0506 => Some("data/chr/item/gom.mdl"),
        0x050c => Some("data/chr/item/nat.mdl"),
        0x050e => Some("data/chr/item/tvc.mdl"),
        0x0514 => Some("data/chr/item/box.mdl"),
        0x0516 => Some("data/chr/item/mne.mdl"),
        0x0517 => Some("data/chr/item/lsi.mdl"),
        0x0518 => Some("data/chr/item/hed.mdl"),
        0x0519 => Some("data/chr/item/evk.mdl"),
        0x051a => Some("data/chr/item/tom.mdl"),
        0x051c => Some("data/chr/item/nak.mdl"),
        0x051f => Some("data/chr/item/cda.mdl"),
        0x0520 => Some("data/chr/item/cdb.mdl"),
        0x0521 => Some("data/chr/item/cua.mdl"),
        0x0522 => Some("data/chr/item/cub.mdl"),
        0x0523 => Some("data/chr/item/fan.mdl"),
        0x0524 => Some("data/chr/item/org.mdl"),
        0x0525 => Some("data/chr/item/b_dha.mdl"),
        0x0526 => Some("data/chr/item/box_01.mdl"),
        0x0527 => Some("data/chr/item/box_02.mdl"),
        0x0528 => Some("data/chr/item/inu.mdl"),
        0x052b => Some("data/chr/item/baf.mdl"),
        0x052c => Some("data/chr/item/neo.mdl"),
        0x052d => Some("data/chr/item/nef.mdl"),
        0x052e => Some("data/chr/item/nep.mdl"),
        0x0530 => Some("data/chr/item/b_ell.mdl"),
        0x0532 => Some("data/chr/item/3sk.mdl"),
        0x0534 => Some("data/chr/item/xag.mdl"),
        0x053c => Some("data/chr/item/s01.mdl"),
        0x053d => Some("data/chr/item/s02.mdl"),
        0x053e => Some("data/chr/item/s03.mdl"),
        0x053f => Some("data/chr/item/s04.mdl"),
        0x0540 => Some("data/chr/item/s05.mdl"),
        0x0541 => Some("data/chr/item/s06.mdl"),
        0x0542 => Some("data/chr/item/s07.mdl"),
        0x0543 => Some("data/chr/item/s08.mdl"),
        0x0544 => Some("data/chr/item/s09.mdl"),
        0x0545 => Some("data/chr/item/s0a.mdl"),
        0x0546 => Some("data/chr/item/s0b.mdl"),
        0x0547 => Some("data/chr/item/s0c.mdl"),
        0x0548 => Some("data/chr/item/s0d.mdl"),
        0x0549 => Some("data/chr/item/s0e.mdl"),
        0x054a => Some("data/chr/item/s0f.mdl"),
        0x054b => Some("data/chr/item/s0g.mdl"),
        0x054c => Some("data/chr/item/s0h.mdl"),
        0x054d => Some("data/chr/item/s0i.mdl"),
        0x054e => Some("data/chr/item/s0j.mdl"),
        0x054f => Some("data/chr/item/s0k.mdl"),
        0x0550 => Some("data/chr/item/s0l.mdl"),
        0x0551 => Some("data/chr/item/s0m.mdl"),
        0x0552 => Some("data/chr/item/s0n.mdl"),
        0x0553 => Some("data/chr/item/s0o.mdl"),
        0x0554 => Some("data/chr/item/s0p.mdl"),
        0x0556 => Some("data/chr/item/evj.mdl"),
        0x0557 => Some("data/chr/item/noa.mdl"),
        0x0558 => Some("data/chr/item/nor.mdl"),
        0x055a => Some("data/chr/item/kum.mdl"),
        0x055b => Some("data/chr/item/dlg.mdl"),
        0x055c => Some("data/chr/item/piz.mdl"),
        0x055d => Some("data/chr/item/mal.mdl"),
        0x055e => Some("data/chr/item/hou.mdl"),
        0x055f => Some("data/chr/item/hin.mdl"),
        0x0561 => Some("data/chr/item/bab.mdl"),
        0x0565 => Some("data/chr2/item/enx.mdl"),
        0x0566 => Some("data/chr2/item/s0x.mdl"),
        0x0567 => Some("data/chr2/item/s1x.mdl"),
        0x0568 => Some("data/chr2/item/w1x.mdl"),
        0x0569 => Some("data/chr2/item/w2x_notex.mdl"),
        0x056a => Some("data/chr2/item/w3x_notex.mdl"),
        0x056b => Some("data/chr2/item/w4x_notex.mdl"),
        0x056c => Some("data/chr2/item/w5x_notex.mdl"),
        0x056d => Some("data/chr2/item/w6x_notex.mdl"),
        0x056e => Some("data/chr2/item/w7x.mdl"),
        0x056f => Some("data/chr2/item/w8x.mdl"),
        0x0570 => Some("data/chr2/item/w9x.mdl"),
        0x0571 => Some("data/chr2/item/u0x.mdl"),
        0x0572 => Some("data/chr2/item/b_d2x.mdl"),
        0x0702 => Some("data/chr/item/x_handgun.mdl"),
        0x0705 => Some("data/chr/item/x_jlight.mdl"),
        0x0707 => Some("data/chr/item/x_keypurple.mdl"),
        0x0709 => Some("data/chr/item/x_needle.mdl"),
        0x070a => Some("data/chr/item/x_keyelevator.mdl"),
        0x070d => Some("data/chr/item/x_waxdoll.mdl"),
        0x070e => Some("data/chr/item/x_video.mdl"),
        0x070f => Some("data/chr/item/x_thinner.mdl"),
        0x0710 => Some("data/chr/item/x_spanner.mdl"),
        0x0711 => Some("data/chr/item/x_ringlead.mdl"),
        0x0712 => Some("data/chr/item/x_ringcopper.mdl"),
        0x0713 => Some("data/chr/item/x_redrelig.mdl"),
        0x0714 => Some("data/chr/item/x_plier.mdl"),
        0x0717 => Some("data/chr/item/x_oil.mdl"),
        0x0718 => Some("data/chr/item/x_snow.mdl"),
        0x0719 => Some("data/chr/item/x_mermaid.mdl"),
        0x071a => Some("data/chr/item/x_cinderella.mdl"),
        0x071b => Some("data/chr/item/x_keyhos.mdl"),
        0x071c => Some("data/chr/item/x_coinprisoner.mdl"),
        0x071d => Some("data/chr/item/x_coinsnake.mdl"),
        0x071e => Some("data/chr/item/x_cup.mdl"),
        0x071f => Some("data/chr/item/x_coinelder.mdl"),
        0x0720 => Some("data/chr/item/x_canopen.mdl"),
        0x0721 => Some("data/chr/item/x_lostmemory.mdl"),
        0x0722 => Some("data/chr/item/x_keygate.mdl"),
        0x0727 => Some("data/chr/item/x_bear.mdl"),
        0x0728 => Some("data/chr/item/x_keyrapis.mdl"),
        0x0729 => Some("data/chr/item/x_keyroof.mdl"),
        0x072a => Some("data/chr/item/x_keybase.mdl"),
        0x072b => Some("data/chr/item/x_battery.mdl"),
        0x072c => Some("data/chr/item/x_keyemerg.mdl"),
        0x072d => Some("data/chr/item/x_juice.mdl"),
        0x072e => Some("data/chr/item/x_keyclock.mdl"),
        0x072f => Some("data/chr/item/x_key202.mdl"),
        0x0730 => Some("data/chr/item/x_keynorth.mdl"),
        0x0731 => Some("data/chr/item/x_keylyne.mdl"),
        0x0732 => Some("data/chr/item/x_keycourt.mdl"),
        0x0734 => Some("data/chr/item/x_lightbulb.mdl"),
        0x0735 => Some("data/chr/item/x_keybar.mdl"),
        0x0736 => Some("data/chr/item/x_keyfish.mdl"),
        0x0737 => Some("data/chr/item/x_plate_pig.mdl"),
        0x0738 => Some("data/chr/item/x_plate_kick.mdl"),
        0x0739 => Some("data/chr/item/x_plate_female.mdl"),
        0x073a => Some("data/chr/item/x_horse.mdl"),
        0x073b => Some("data/chr/item/x_wp_riflgun.mdl"),
        0x073c => Some("data/chr/item/x_lighter.mdl"),
        0x073d => Some("data/chr/item/x_key312.mdl"),
        0x073e => Some("data/chr/item/x_keyemploy.mdl"),
        0x073f => Some("data/chr/item/x_keyspiral.mdl"),
        0x0740 => Some("data/chr/item/x_eggrust.mdl"),
        0x0741 => Some("data/chr/item/x_eggred.mdl"),
        0x0742 => Some("data/chr/item/x_keyfalse.mdl"),
        0x0743 => Some("data/chr/item/x_wp_shotgun.mdl"),
        0x0744 => Some("data/chr/item/x_wp_sp.mdl"),
        0x0745 => Some("data/chr/item/x_wp_pipe.mdl"),
        0x0746 => Some("data/chr/item/x_wp_csaw.mdl"),
        0x0747 => Some("data/chr/item/x_key3f.mdl"),
        0x0748 => Some("data/chr2/item/x_birthday.mdl"),
        0x074a => Some("data/chr2/item/x_chinanife.mdl"),
        0x074b => Some("data/chr2/item/x_cosmos.mdl"),
        0x074c => Some("data/chr2/item/x_houban_black.mdl"),
        0x074d => Some("data/chr2/item/x_houban_red.mdl"),
        0x074e => Some("data/chr2/item/x_houban_white.mdl"),
        0x074f => Some("data/chr2/item/x_keyacacia.mdl"),
        0x0750 => Some("data/chr2/item/x_mach.mdl"),
        0x0752 => Some("data/chr2/item/x_present.mdl"),
        0x0753 => Some("data/chr2/item/x_sekihi_white.mdl"),
        0x0754 => Some("data/chr2/item/x_sekihi_black.mdl"),
        0x0755 => Some("data/chr2/item/x_sekihi_red.mdl"),
        _ => None,
    }
}

/// Evaluates the 1:1 PS2/PC flag visibility predicate for a single [`ModelListEntry`].
///
/// Exact port of `SLUS_202.28` `ConnectCharaWorkAdminOut` (`0x001cb2e8..0x001cb310`,
/// `Event/chara_admin.c:248-252`) and `ConnectCharaWorkAdminIn` (`0x001cb920..0x001cb948`,
/// `Event/chara_admin.c:417-421`):
/// - `flag_0` (hide-when-set): visible only if `flag_0 == 0 || !flags.get(flag_0)`.
/// - `flag_1` (show-when-set): visible only if `flag_1 == 0 || flags.get(flag_1)`.
#[must_use]
pub fn model_list_entry_visible(entry: &ModelListEntry, flags: &EventFlags) -> bool {
    let hide_clear = entry.flag_0 == 0 || !flags.get(entry.flag_0 as usize);
    let show_set = entry.flag_1 == 0 || flags.get(entry.flag_1 as usize);
    hide_clear && show_set
}

/// Returns the static `Stage_Data::mdl_list` slice for any retail stage (`1..=58`, `SH2-246`).
#[must_use]
pub fn stage_model_list(stage_id: u16) -> &'static [ModelListEntry] {
    if stage_id <= 27 {
        match act1_stage_descriptor(stage_id as u8) {
            Some(desc) => desc.model_list,
            None => &[],
        }
    } else {
        act2_stage_model_list(stage_id)
    }
}

/// Returns `true` if `(stage_id, kind)` is dynamically animated and emitted by
/// [`crate::events::stagemdl::StageModelManager`] so static `Model_List` spawning skips it
/// and never double-renders the prop (`SH2-395`).
#[must_use]
pub const fn is_dynamically_driven_stage_model(stage_id: u16, kind: u16) -> bool {
    matches!(
        (stage_id, kind),
        // Stage 13 (`apart_stair_out`): Old Man Coin (`0x071f`, SH2:EE `OldManCoinFix`, Flag 95 & 118)
        (13, 0x071f)
        // Stage 34 (`labyrinth_w`): Rotating Cube (`0x0522`), Fan (`0x0523`), Elevator Gate (`0x0530`)
        | (34, 0x0522 | 0x0523 | 0x0530)
        // Stage 35 (`labyrinth_e`): Abstract Daddy 24-bone wall pistons (`0x051f`)
        | (35, 0x051f)
        // Stage 36 (`labyrinth_n`): 6 Hanging Noose Ropes (`0x041c`) & Prisoner Cage (`0x043a`)
        | (36, 0x041c | 0x043a)
        // Stage 37 (`eddie_boss`, `ps193`): 11 Hanging Meat Carcasses (`0x0421`, `b_nik.mdl` + `b_nik.anm`)
        | (37, 0x0421)
        // Stage 40 (`hotel_1f_f`): Lobby Music Box (`0x0524`) & 3F Corridor Key (`0x0747`)
        | (40, 0x0524 | 0x0747)
        // Stage 41 (`hotel_2f_f`): Employee Elevator (`0x0556`)
        | (41, 0x0556)
        // Stage 43 (`hotel_bf_b`): Otherworld Hotel Elevator (`0x0519`)
        | (43, 0x0519)
        // Stage 55 (`wish_1f`): BFW Baldwin Mansion Door (`0x0572`) & Statue swap (`0x0566`/`0x0567`)
        | (55, 0x0572 | 0x0566 | 0x0567)
    )
}

/// Evaluates all visible `Stage_Data::mdl_list` props for `(stage_id, flags, current_room_name)`
/// across all 58 retail stages (`1..=58`) into `out` (`SH2-246`).
///
/// Matches `SLUS_202.28` `ConnectCharaWorkAdminOut` (`0x001cafe0`) & `ConnectCharaWorkAdminIn`
/// (`0x001cb8c0:415-432`):
/// - Filters each entry by [`model_list_entry_visible`] (`flag_0` hide / `flag_1` show).
/// - For indoor stages (`OutdoorArea::from_stage_id(stage_id).is_none()`), when
///   `current_room_name` is `Some(room_id)` with `room_id != 0`, enforces
///   `RoomName(entry.pos[0], entry.pos[2]) == room_id` (`ConnectCharaWorkAdminIn` `0x001cb8c0:422`).
/// - Resolves each entry's retail `.mdl` path via [`stage_prop_mdl_rel_path`] (`sh2pc.exe` `0x0088a910`).
pub fn evaluate_stage_model_props_for_room_into(
    stage_id: u16,
    flags: &EventFlags,
    current_room_name: Option<u16>,
    out: &mut Vec<CampaignStagePropSpawn>,
) {
    out.clear();
    let entries = stage_model_list(stage_id);
    let indoor_room_filter = if OutdoorArea::from_stage_id(stage_id).is_none() {
        current_room_name.filter(|&r| r != 0)
    } else {
        None
    };

    for (idx, entry) in entries.iter().enumerate() {
        let kind = entry.kind as u16;
        if kind == 0
            || is_dynamically_driven_stage_model(stage_id, kind)
            || !model_list_entry_visible(entry, flags)
        {
            continue;
        }
        let pos = [entry.pos[0], entry.pos[1], entry.pos[2]];
        if let Some(target_room) = indoor_room_filter {
            if room_name_for_stage_pos(stage_id, pos) != target_room {
                continue;
            }
        }
        let Some(mdl_rel_path) = stage_prop_mdl_rel_path(kind) else {
            continue;
        };
        // `ModelListEntry` splits the 16-bit `id` field into `(room: u8, state: i8)`; combine
        // with table index fallback if duplicate `(kind, id)` entries exist.
        let raw_id = i16::from_le_bytes([entry.room, entry.state as u8]);
        let instance_id = if raw_id != 0 { raw_id } else { idx as i16 };
        out.push(CampaignStagePropSpawn {
            kind,
            instance_id,
            mdl_rel_path,
            position_mm: pos,
            rotation_rad: [entry.rot[0], entry.rot[1], entry.rot[2]],
        });
    }

    // Scripted `ev_prog` boss-room door props spawned via `CharaSetEx` (`sh2pc.exe` `0x0048f890`)
    // rather than static `Stage_Data::mdl_list` (`SH2-388`):
    // - Stage 22 (`stg_hospital_1fw_b`, `hp37` Room `0x30`) `ev_prog[2]` (`0x0058b5ef..0x0058b604`):
    //   spawns `0x0419` (`data/chr/item/b_d01.mdl`) at `0x008d7330` `[-140000.0, -487.5, -21600.0]`
    //   with rot `0x008d7340` `[0.0, 0.0, 0.0]` while Flesh Lips boss is active (`flag(521) && !flag(213)`).
    // - Stage 37 (`stg_eddie_boss`): `ACT2_EDDIE_BOSS_MODEL_LIST` gates `0x0429` (`b_d06.mdl`)
    //   and `0x0438` (`b_d10.mdl`) on `flag(376)` / `flag(378)`, which must stay clear until Eddie
    //   defeat so `STAGE_EDDIE_BOSS_EV[1]` / `[3]` fire (`SH2-451`). Retail `ev_prog[1]`
    //   (`0x0057edd4`, pos `0x008cd1d0`, rot `0x008cd1e0`) and `ev_prog[3]` (`0x0057f03a`, pos
    //   `0x008cd3c8`, rot `0x008cd3d8`) spawn both connecting doors directly without those flags.
    let push_scripted_door = |out: &mut Vec<CampaignStagePropSpawn>,
                              kind: u16,
                              door_pos: [f32; 3],
                              door_rot: [f32; 3]| {
        let room_matches = indoor_room_filter
            .is_none_or(|target_room| room_name_for_stage_pos(stage_id, door_pos) == target_room);
        if room_matches {
            if let Some(mdl_rel_path) = stage_prop_mdl_rel_path(kind) {
                out.push(CampaignStagePropSpawn {
                    kind,
                    instance_id: 0,
                    mdl_rel_path,
                    position_mm: door_pos,
                    rotation_rad: door_rot,
                });
            }
        }
    };
    if stage_id == 22 && flags.get(521) && !flags.get(213) {
        push_scripted_door(
            out,
            0x0419,
            [-140_000.0f32, -487.5, -21_600.0],
            [0.0, 0.0, 0.0],
        );
    } else if stage_id == 37 {
        // Exact retail f32 rotation stored at `sh2pc.exe` `0x008cd1e0` & `0x008cd3d8`
        // (`-3.141592025756836`), matching `ACT2_EDDIE_BOSS_MODEL_LIST`.
        #[allow(clippy::approx_constant)]
        const EDDIE_DOOR_ROT_RAD: [f32; 3] = [-3.141_592, 0.0, -3.141_592];
        if flags.get(375) && !flags.get(376) {
            push_scripted_door(
                out,
                0x0429,
                [100_225.0f32, 0.0, -98_560.0],
                EDDIE_DOOR_ROT_RAD,
            );
        }
        if flags.get(377) && !flags.get(378) {
            push_scripted_door(
                out,
                0x0438,
                [140_225.0f32, 0.0, -104_235.0],
                EDDIE_DOOR_ROT_RAD,
            );
        }
    }
}

/// Evaluates all visible `Stage_Data::mdl_list` props for `(stage_id, flags)` without room
/// filtering into `out`.
pub fn evaluate_stage_model_props_into(
    stage_id: u16,
    flags: &EventFlags,
    out: &mut Vec<CampaignStagePropSpawn>,
) {
    evaluate_stage_model_props_for_room_into(stage_id, flags, None, out);
}

/// Convenience wrapper returning a `Vec<CampaignStagePropSpawn>` for `(stage_id, flags)`.
#[must_use]
pub fn evaluate_stage_model_props(
    stage_id: u16,
    flags: &EventFlags,
) -> Vec<CampaignStagePropSpawn> {
    let mut out = Vec::new();
    evaluate_stage_model_props_into(stage_id, flags, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::stages_act1::act1_stage_descriptor;
    use crate::events::{STG4_FLAG_CHAINSAW_TAKEN, STG4_FLAG_LEAVE_ENDING_DONE, STG4_FLAG_NG_PLUS};

    #[test]
    fn stage4_forest_props_first_playthrough_vs_ng_plus_match_sh2pc_0x8e7470() {
        let mut flags = EventFlags::new();

        // First playthrough (`!flag(12)`): only the two parked cars (`0x0300` `c1b.mdl`,
        // `0x0303` `c4b.mdl`) spawn; NG+ chainsaw (`0x0746`) and stacked log pile (`0x055d`
        // `mal.mdl`) require `flag(12)` (`sh2pc.exe` `0x008e7470` + `0x0059fd09`).
        let first_play = evaluate_stage_model_props(4, &flags);
        assert_eq!(first_play.len(), 2);
        assert_eq!(first_play[0].kind, 0x0300);
        assert_eq!(first_play[0].mdl_rel_path, "data/chr/item/c1b.mdl");
        assert_eq!(first_play[1].kind, 0x0303);
        assert_eq!(first_play[1].mdl_rel_path, "data/chr/item/c4b.mdl");

        // NG+ (`flag(12)` set): both cars + chainsaw (`0x0746` `x_wp_csaw.mdl`) + stacked log
        // pile (`0x055d` `mal.mdl` at `[-60819.81, 0.0, 0.0]`) spawn.
        flags.set(STG4_FLAG_NG_PLUS, true);
        let ng_plus = evaluate_stage_model_props(4, &flags);
        assert_eq!(ng_plus.len(), 4);
        assert_eq!(ng_plus[2].kind, 0x0746);
        assert_eq!(ng_plus[2].mdl_rel_path, "data/chr/item/x_wp_csaw.mdl");
        assert_eq!(ng_plus[3].kind, 0x055d);
        assert_eq!(ng_plus[3].mdl_rel_path, "data/chr/item/mal.mdl");
        assert!((ng_plus[3].position_mm[0] - (-60819.81)).abs() < 1e-2);
        assert_eq!(ng_plus[3].position_mm[1], 0.0);
        assert_eq!(ng_plus[3].position_mm[2], 0.0);

        // After picking up chainsaw (`flag(38)` set): chainsaw hides, log pile remains.
        flags.set(STG4_FLAG_CHAINSAW_TAKEN, true);
        let after_pickup = evaluate_stage_model_props(4, &flags);
        assert_eq!(after_pickup.len(), 3);
        assert!(after_pickup.iter().all(|p| p.kind != 0x0746));
        assert!(after_pickup.iter().any(|p| p.kind == 0x055d));

        // Leave Ending (`flag(513)` set): log pile (`flag_0 = 513`) hides.
        flags.set(STG4_FLAG_LEAVE_ENDING_DONE, true);
        let leave_end = evaluate_stage_model_props(4, &flags);
        assert_eq!(leave_end.len(), 2);
        assert!(leave_end.iter().all(|p| p.kind != 0x055d));
    }

    #[test]
    fn every_act1_model_list_kind_resolves_in_sh2pc_0x88a910_table() {
        for stage_id in 1..=27u8 {
            let Some(desc) = act1_stage_descriptor(stage_id) else {
                continue;
            };
            for entry in desc.model_list {
                let kind = entry.kind as u16;
                if kind == 0 {
                    continue;
                }
                assert!(
                    stage_prop_mdl_rel_path(kind).is_some(),
                    "Stage {stage_id} Model_List kind {kind:#06x} missing from sh2pc.exe 0x0088a910 table"
                );
            }
        }
    }

    #[test]
    fn sh2_451_stage37_eddie_doors_visible_before_defeat_flags_without_duplicates() {
        #[allow(clippy::approx_constant)]
        const EXPECTED_ROT: [f32; 3] = [-3.141_592, 0.0, -3.141_592];
        let mut flags = EventFlags::new();
        flags.set(375, true);
        let p1 = evaluate_stage_model_props(37, &flags);
        let p1_doors: Vec<_> = p1.iter().filter(|p| p.kind == 0x0429).collect();
        assert_eq!(p1_doors.len(), 1);
        assert_eq!(p1_doors[0].mdl_rel_path, "data/chr/item/b_d06.mdl");
        assert_eq!(p1_doors[0].position_mm, [100_225.0, 0.0, -98_560.0]);
        assert_eq!(p1_doors[0].rotation_rad, EXPECTED_ROT);

        flags.set(376, true);
        flags.set(377, true);
        let p2 = evaluate_stage_model_props(37, &flags);
        assert_eq!(p2.iter().filter(|p| p.kind == 0x0429).count(), 1);
        let p2_doors: Vec<_> = p2.iter().filter(|p| p.kind == 0x0438).collect();
        assert_eq!(p2_doors.len(), 1);
        assert_eq!(p2_doors[0].mdl_rel_path, "data/chr/item/b_d10.mdl");
        assert_eq!(p2_doors[0].position_mm, [140_225.0, 0.0, -104_235.0]);
        assert_eq!(p2_doors[0].rotation_rad, EXPECTED_ROT);

        flags.set(378, true);
        let after = evaluate_stage_model_props(37, &flags);
        assert_eq!(after.iter().filter(|p| p.kind == 0x0438).count(), 1);
    }
}
