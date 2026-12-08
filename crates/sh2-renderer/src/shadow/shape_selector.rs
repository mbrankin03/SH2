//! 1:1 port of `sh2shd/sh2shd_char_jms.c` character shadow shape selectors
//! (`sh2shd_get_shape_no` `0x0018e0e0` + all 9 per-species selectors `0x0018e290..0x0018ee60`)
//! and playable Maria `.kg1` reftag pool builder (`sh2shd_make_reftag_pool_char_p_maria`
//! `0x0018c420`, `SLUS_202.28`).
//!
//! Every bone-to-shape mapping below was verified directly by executing the exact MIPS R5900
//! machine code of `SLUS_202.28` (`0x0018e0e0..0x0018efb4`).

use sh2_assets::formats::kg::KgFile;

/// Maximum DMA reftag pool size in 16-byte qwords checked by `sh2shd_make_reftag_pool_char`
/// (`0x0018c130:202`) and `sh2shd_make_reftag_pool_char_p_maria` (`0x0018c420:388`:
/// `iVar5 >> 4 < 0x1900`).
pub const SH2SHD_CHAR_REFTAG_POOL_MAX_QWORDS: usize = 0x1900;

/// Dispatches `sh2shd_get_shape_no` (`SLUS_202.28` `0x0018e0e0`, `sh2shd/sh2shd_char_jms.c:1197-1235`),
/// mapping `(chara_id, bone_id)` to the `.kg1` shadow shape index for the character species.
///
/// Returns `None` for unsupported `chara_id` (matching `-1` / `0xffffffffffffffff` at `0x0018e0e0:1230`)
/// or unmapped `bone_id`.
#[must_use]
pub const fn sh2shd_get_shape_no(chara_id: u16, bone_id: u16) -> Option<u8> {
    match chara_id {
        0x100..=0x103 => sh2shd_get_shape_no_jms(bone_id),
        0x105 => sh2shd_get_shape_no_p_mar(bone_id),
        0x106 => sh2shd_get_shape_no_mar(bone_id),
        0x200 => sh2shd_get_shape_no_scu(bone_id),
        0x201 => sh2shd_get_shape_no_mkn(bone_id),
        0x205 => sh2shd_get_shape_no_edb(bone_id),
        0x207 | 0x20b => sh2shd_get_shape_no_nse(bone_id),
        0x208 => sh2shd_get_shape_no_red(bone_id),
        0x209 => sh2shd_get_shape_no_oni(bone_id),
        _ => None,
    }
}

/// 1:1 port of `sh2shd_get_shape_no_jms` (`SLUS_202.28` `0x0018e290`, 16 shapes `0..=15`)
/// for James Sunderland (`chara_id` `0x100..=0x103`).
#[must_use]
pub const fn sh2shd_get_shape_no_jms(bone_id: u16) -> Option<u8> {
    match bone_id {
        0x1a => Some(0),
        0x19 => Some(1),
        0x0e => Some(2),
        0x0d => Some(3),
        0x05 => Some(4),
        0x04 => Some(5),
        0x01 => Some(6),
        0x03 => Some(7),
        0x1c => Some(8),
        0x1b => Some(9),
        0x22 => Some(10),
        0x21 => Some(11),
        0x23 => Some(12),
        0x28 => Some(13),
        0x08 => Some(14),
        0x0f => Some(15),
        _ => None,
    }
}

/// 1:1 port of `sh2shd_get_shape_no_mar` (`SLUS_202.28` `0x0018e420`, 17 shapes `0..=16`)
/// for NPC companion Maria (`chara_id == 0x106`).
#[must_use]
pub const fn sh2shd_get_shape_no_mar(bone_id: u16) -> Option<u8> {
    match bone_id {
        0x1e => Some(0),
        0x1b => Some(1),
        0x0f => Some(2),
        0x0a => Some(3),
        0x05 => Some(4),
        0x03 => Some(5),
        0x01 => Some(6),
        0x00 => Some(7),
        0x04 => Some(8),
        0x20 => Some(9),
        0x1d => Some(10),
        0x26 => Some(11),
        0x28 => Some(12),
        0x29 => Some(13),
        0x27 => Some(14),
        0x06 => Some(15),
        0x09 => Some(16),
        _ => None,
    }
}

/// 1:1 port of `sh2shd_get_shape_no_p_mar` (`SLUS_202.28` `0x0018e600`, 17 shapes `0..=16`)
/// for playable Born From a Wish Maria (`chara_id == 0x105`).
#[must_use]
pub const fn sh2shd_get_shape_no_p_mar(bone_id: u16) -> Option<u8> {
    match bone_id {
        0x16 => Some(0),
        0x14 => Some(1),
        0x08 => Some(2),
        0x07 => Some(3),
        0x05 => Some(4),
        0x03 => Some(5),
        0x01 => Some(6),
        0x00 => Some(7),
        0x04 => Some(8),
        0x17 => Some(9),
        0x15 => Some(10),
        0x1d => Some(11),
        0x1c => Some(12),
        0x20 => Some(13),
        0x1e => Some(14),
        0x06 => Some(15),
        0x09 => Some(16),
        _ => None,
    }
}

/// 1:1 port of `sh2shd_get_shape_no_scu` (`SLUS_202.28` `0x0018e7e0`, 16 shapes `0..=15`)
/// for Lying Figure (`chara_id == 0x200`).
#[must_use]
pub const fn sh2shd_get_shape_no_scu(bone_id: u16) -> Option<u8> {
    match bone_id {
        0x14 => Some(0),
        0x15 => Some(1),
        0x0c => Some(2),
        0x0d => Some(3),
        0x09 => Some(4),
        0x0a => Some(5),
        0x06 => Some(6),
        0x07 => Some(7),
        0x00 => Some(8),
        0x18 => Some(9),
        0x19 => Some(10),
        0x02 => Some(11),
        0x16 => Some(12),
        0x17 => Some(13),
        0x08 => Some(14),
        0x0b => Some(15),
        _ => None,
    }
}

/// 1:1 port of `sh2shd_get_shape_no_mkn` (`SLUS_202.28` `0x0018e960`, 13 shapes `0..=12`)
/// for Mannequin (`chara_id == 0x201`).
#[must_use]
pub const fn sh2shd_get_shape_no_mkn(bone_id: u16) -> Option<u8> {
    match bone_id {
        0x0e => Some(0),
        0x0d => Some(1),
        0x0c => Some(2),
        0x0a => Some(3),
        0x04 => Some(4),
        0x03 => Some(5),
        0x00 => Some(6),
        0x01 => Some(7),
        0x02 => Some(8),
        0x07 => Some(9),
        0x05 => Some(10),
        0x0b => Some(11),
        0x09 => Some(12),
        _ => None,
    }
}

/// 1:1 port of `sh2shd_get_shape_no_nse` (`SLUS_202.28` `0x0018ea30`, 17 shapes `0..=16`)
/// for Bubble Head Nurse (`chara_id == 0x207 | 0x20b`).
#[must_use]
pub const fn sh2shd_get_shape_no_nse(bone_id: u16) -> Option<u8> {
    match bone_id {
        0x0d => Some(0),
        0x0c => Some(1),
        0x08 => Some(2),
        0x06 => Some(3),
        0x05 => Some(4),
        0x04 => Some(5),
        0x01 => Some(6),
        0x00 => Some(7),
        0x02 => Some(8),
        0x18 => Some(9),
        0x17 => Some(10),
        0x14 => Some(11),
        0x13 => Some(12),
        0x10 => Some(13),
        0x0f => Some(14),
        0x07 => Some(15),
        0x09 => Some(16),
        _ => None,
    }
}

/// 1:1 port of `sh2shd_get_shape_no_red` (`SLUS_202.28` `0x0018eb30`, 16 shapes `0..=15`)
/// for Red Pyramid Thing (`chara_id == 0x208`).
#[must_use]
pub const fn sh2shd_get_shape_no_red(bone_id: u16) -> Option<u8> {
    match bone_id {
        0x0c => Some(0),
        0x0d => Some(1),
        0x07 => Some(2),
        0x06 => Some(3),
        0x04 => Some(4),
        0x03 => Some(5),
        0x00 => Some(6),
        0x02 => Some(7),
        0x24 => Some(8),
        0x1d => Some(9),
        0x1c => Some(10),
        0x17 => Some(11),
        0x15 => Some(12),
        0x10 => Some(13),
        0x0f => Some(14),
        0x0e => Some(15),
        _ => None,
    }
}

/// 1:1 port of `sh2shd_get_shape_no_oni` (`SLUS_202.28` `0x0018ecc0`, 17 shapes `0..=16`)
/// for Abstract Daddy / Doorman (`chara_id == 0x209`).
#[must_use]
pub const fn sh2shd_get_shape_no_oni(bone_id: u16) -> Option<u8> {
    match bone_id {
        0x0c => Some(0),
        0x0d => Some(1),
        0x07 => Some(2),
        0x06 => Some(3),
        0x04 => Some(4),
        0x03 => Some(5),
        0x00 => Some(6),
        0x02 => Some(7),
        0x24 => Some(8),
        0x19 => Some(9),
        0x18 => Some(10),
        0x15 => Some(11),
        0x14 => Some(12),
        0x10 => Some(13),
        0x0f => Some(14),
        0x05 => Some(15),
        0x0e => Some(16),
        _ => None,
    }
}

/// 1:1 port of `sh2shd_get_shape_no_edb` (`SLUS_202.28` `0x0018ee60`, 14 shapes `0..=13`)
/// for Eddie Dombrowski boss (`chara_id == 0x205`).
#[must_use]
pub const fn sh2shd_get_shape_no_edb(bone_id: u16) -> Option<u8> {
    match bone_id {
        0x0f => Some(0),
        0x0e => Some(1),
        0x04 => Some(2),
        0x03 => Some(3),
        0x00 => Some(4),
        0x05 => Some(5),
        0x16 => Some(6),
        0x11 => Some(7),
        0x1c => Some(8),
        0x1b => Some(9),
        0x1f => Some(10),
        0x1e => Some(11),
        0x06 => Some(12),
        0x0d => Some(13),
        _ => None,
    }
}

/// Remaps an NPC Maria (`0x106`) `.kg1` part bone ID into the corresponding playable Maria
/// (`0x105`) bone ID, matching the exact 17-entry branch table in
/// `sh2shd_make_reftag_pool_char_p_maria` (`SLUS_202.28` `0x0018c420`,
/// `sh2shd/sh2shd_char_jms.c:257-325`).
#[must_use]
pub const fn sh2shd_remap_p_maria_bone_id(npc_maria_bone_id: u16) -> u16 {
    match npc_maria_bone_id {
        0x1e => 0x16,
        0x0f => 0x08,
        0x05 => 0x05,
        0x1b => 0x14,
        0x0a => 0x07,
        0x03 => 0x03,
        0x27 => 0x1e,
        0x28 => 0x1c,
        0x1d => 0x15,
        0x29 => 0x20,
        0x26 => 0x1d,
        0x20 => 0x17,
        0x01 => 0x01,
        0x00 => 0x00,
        0x04 => 0x04,
        0x06 => 0x06,
        0x09 => 0x09,
        other => other,
    }
}

/// Single remapped playable-Maria `.kg1` part descriptor emitted by
/// [`sh2shd_make_reftag_pool_char_p_maria`] (`SLUS_202.28` `0x0018c420`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PMariaRefTagPart {
    /// Original part index within the `.kg1` file.
    pub part_index: usize,
    /// Original NPC Maria (`0x106`) bone ID stored in the `.kg1` part header.
    pub source_bone_id: u16,
    /// Remapped playable Maria (`0x105`) bone ID written to `work + 0x6c` (`0x0018c420:326`).
    pub remapped_bone_id: u16,
    /// Resolved `sh2shd_get_shape_no_p_mar` shape index (`0..=16`).
    pub shape_no: Option<u8>,
    /// Indices of strips in this part with `strip_type == 5 || strip_type == 6` (`0x0018c420:354`).
    pub active_strip_indices: Vec<usize>,
}

/// Output of [`sh2shd_make_reftag_pool_char_p_maria`] (`SLUS_202.28` `0x0018c420`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PMariaRefTagPool {
    /// Per-part descriptors with remapped playable-Maria bone IDs and active strip indices.
    pub parts: Vec<PMariaRefTagPart>,
    /// Exact PS2 DMA reftag qword count emitted (`0x0018c420`: 3 header + 3 per type 5/6 strip +
    /// 1 MSCNT per strip + 1 RET per part).
    pub qword_count: usize,
    /// `true` if `qword_count < SH2SHD_CHAR_REFTAG_POOL_MAX_QWORDS` (`0x1900`, `0x0018c420:388`).
    pub within_pool_limit: bool,
}

/// 1:1 port of `sh2shd_make_reftag_pool_char_p_maria` (`SLUS_202.28` `0x0018c420`,
/// `sh2shd/sh2shd_char_jms.c:212-395`):
/// remaps NPC Maria (`0x106`) `.kg1` bone IDs to playable Maria (`0x105`) bone IDs, filters
/// closed-volume character strips (`strip_type == 5 || strip_type == 6`), and computes exact
/// DMA reftag qword consumption against `0x1900`.
#[must_use]
pub fn sh2shd_make_reftag_pool_char_p_maria(kg: &KgFile) -> PMariaRefTagPool {
    let mut parts = Vec::with_capacity(kg.parts.len());
    let mut qword_count = 0usize;

    for (part_index, part) in kg.parts.iter().enumerate() {
        let source_bone_id = part.bone_or_object_id;
        let remapped_bone_id = sh2shd_remap_p_maria_bone_id(source_bone_id);
        let shape_no = sh2shd_get_shape_no_p_mar(remapped_bone_id);

        // 3 qwords (`0x0c` u32s) per part header (`0x0018c420:327-340`).
        qword_count += 3;
        let mut active_strip_indices = Vec::new();
        for (strip_idx, strip) in part.strips.iter().enumerate() {
            if strip.strip_type == 5 || strip.strip_type == 6 {
                active_strip_indices.push(strip_idx);
                // 3 qwords (`0x0c` u32s) for type 5/6 strip DMA refs (`0x0018c420:355-367`).
                qword_count += 3;
            }
            // 1 qword (`4` u32s) MSCNT kick per strip (`0x0018c420:369-373`).
            qword_count += 1;
        }
        // 1 qword (`4` u32s) DMA RET terminator per part (`0x0018c420:377-381`).
        qword_count += 1;

        parts.push(PMariaRefTagPart {
            part_index,
            source_bone_id,
            remapped_bone_id,
            shape_no,
            active_strip_indices,
        });
    }

    PMariaRefTagPool {
        parts,
        qword_count,
        within_pool_limit: qword_count < SH2SHD_CHAR_REFTAG_POOL_MAX_QWORDS,
    }
}
