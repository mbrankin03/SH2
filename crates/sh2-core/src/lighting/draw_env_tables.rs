//! Verbatim PS2 `DrawEnvData` stage lighting tables extracted directly from `SLUS_202.28`
//! (`GFW/sh2_DrawEnvData.c`, `sizeof(DrawEnvData) == 0x1f0` = 496 bytes, 97 entries across 14 stages).
//! Point lights: 5 slots of 48 bytes (`0x30`) each at `+0xb0, +0xe0, +0x110, +0x140, +0x170`.
//!
//! Stored as a compact little-endian binary blob (`crates/sh2-core/data/draw_env_tables.bin`,
//! 356 bytes per record, 34,532 bytes total) loaded via `include_bytes!()` and decoded once into a
//! [`LazyLock`] slice with zero `unsafe` code.

use std::sync::LazyLock;

use super::draw_env::{
    DrawEnvBgSpotlight, DrawEnvData, DrawEnvDirectionalLight, DrawEnvPointLight,
};

/// Stage table entry binding a 2-letter PS2 stage code to its `SLUS_202.28` `DrawEnvData` slice.
#[derive(Debug, Clone, Copy)]
pub struct StageDrawEnvTable {
    /// 2-letter PS2 stage code (e.g. `"OB"`, `"ER"`, `"AP"`, `"HP"`, `"PS"`, `"RR"`).
    pub stage_code: &'static str,
    /// Original `SLUS_202.28` symbol virtual address.
    pub elf_vaddr: u32,
    /// Verbatim room environment entries for this stage.
    pub entries: &'static [DrawEnvData],
}

/// Byte size of one packed little-endian `DrawEnvData` record in [`DRAW_ENV_TABLES_BIN`]
/// (356-byte base record + 64-byte verbatim `SLUS_202.28` BG spotlight block at `+0xb0 + pt * 0x30`).
const DRAW_ENV_RECORD_BYTES: usize = 420;

/// Total number of `DrawEnvData` records across all 14 stages in `SLUS_202.28`.
const DRAW_ENV_TOTAL_RECORDS: usize = 97;

/// Packed little-endian `DrawEnvData` binary blob extracted 1:1 from `SLUS_202.28`.
const DRAW_ENV_TABLES_BIN: &[u8] = include_bytes!("../../data/draw_env_tables.bin");

const _: () = assert!(DRAW_ENV_TABLES_BIN.len() == DRAW_ENV_TOTAL_RECORDS * DRAW_ENV_RECORD_BYTES);

/// Stage metadata table: `(stage_code, elf_vaddr, record_start, record_len)` matching
/// `SLUS_202.28` `GFW/sh2_DrawEnvData.c`.
const STAGE_DRAW_ENV_META: [(&str, u32, usize, usize); 14] = [
    ("AP", 0x0036_41d0, 0, 18),  // `AP_DrawEnvData`
    ("BW", 0x0036_3820, 18, 2),  // `BW_DrawEnvData`
    ("CA", 0x0036_1b10, 20, 2),  // `CA_DrawEnvData`
    ("CB", 0x0036_1ef0, 22, 2),  // `CB_DrawEnvData`
    ("CC", 0x0036_22d0, 24, 5),  // `CC_DrawEnvData`
    ("CD", 0x0036_2c80, 29, 1),  // `CD_DrawEnvData`
    ("ER", 0x0036_3060, 30, 4),  // `ER_DrawEnvData`
    ("HP", 0x0036_64b0, 34, 6),  // `HP_DrawEnvData`
    ("OB", 0x0036_2e70, 40, 1),  // `OB_DrawEnvData`
    ("PS", 0x0036_7050, 41, 19), // `PS_DrawEnvData`
    ("QP", 0x0036_d510, 60, 1),  // `QP_DrawEnvData`
    ("RR", 0x0036_9520, 61, 21), // `RR_DrawEnvData`
    ("RU", 0x0036_bdd0, 82, 12), // `RU_DrawEnvData`
    ("TH", 0x0036_3c00, 94, 3),  // `TH_DrawEnvData`
];

#[inline]
fn read_u16_le(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

#[inline]
fn read_u32_le(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

#[inline]
fn read_f32_le(bytes: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

#[inline]
fn read_vec3_le(bytes: &[u8], offset: usize) -> [f32; 3] {
    [
        read_f32_le(bytes, offset),
        read_f32_le(bytes, offset + 4),
        read_f32_le(bytes, offset + 8),
    ]
}

/// Decodes one 420-byte packed little-endian `DrawEnvData` record.
fn decode_draw_env_record(chunk: &[u8; DRAW_ENV_RECORD_BYTES]) -> DrawEnvData {
    let room_no = read_u16_le(chunk, 0);
    let stage_id = read_u16_le(chunk, 2);
    let flags = read_u32_le(chunk, 4);
    // Packed offset 8 stores `SLUS_202.28` `+0x07` (`point_light_count`);
    // packed offset 9 stores `SLUS_202.28` `+0x09` (`shadow_darkness`);
    // packed offset 10 stores `SLUS_202.28` `+0x08` (`bg_spot_mode`: `0x00`/`0x01`/`0xff`).
    let point_light_count = chunk[8];
    let shadow_darkness = chunk[9];
    let bg_spot_mode = chunk[10];
    let clear_color_rgb = [chunk[10], chunk[11], chunk[12]];
    // bytes 13..16 are reserved zero alignment padding

    let directional_lights = std::array::from_fn(|i| {
        let base = 16 + i * 24;
        DrawEnvDirectionalLight {
            direction: read_vec3_le(chunk, base),
            color: read_vec3_le(chunk, base + 12),
        }
    });

    // offset 88..140: flashlight + clip + fog (13 f32 = 52 bytes)
    let flashlight_color = read_vec3_le(chunk, 88);
    let flashlight_inner_dist = read_f32_le(chunk, 100);
    let flashlight_start_dist = read_f32_le(chunk, 104);
    let flashlight_range = read_f32_le(chunk, 108);
    let flashlight_outer_rad = read_f32_le(chunk, 112);
    let clip_near = read_f32_le(chunk, 116);
    let clip_far = read_f32_le(chunk, 120);
    let fog_near = read_f32_le(chunk, 124);
    let fog_far = read_f32_le(chunk, 128);
    let fog_max = read_f32_le(chunk, 132);
    let fog_min = read_f32_le(chunk, 136);

    // offset 140..300: 5 point lights (5 * 32 = 160 bytes)
    let point_lights = std::array::from_fn(|i| {
        let base = 140 + i * 32;
        DrawEnvPointLight {
            color: read_vec3_le(chunk, base),
            near_dist: read_f32_le(chunk, base + 12),
            far_dist: read_f32_le(chunk, base + 16),
            position: read_vec3_le(chunk, base + 20),
        }
    });

    // offset 300..356: ambient + base + vertex (14 f32 = 56 bytes)
    let ambient = read_vec3_le(chunk, 300);
    let ambient_scale = read_f32_le(chunk, 312);
    let base_ambient = read_vec3_le(chunk, 316);
    let base_color = read_vec3_le(chunk, 328);
    let vertex_ambient = read_vec3_le(chunk, 340);
    let vertex_ambient_w = read_f32_le(chunk, 352);

    // offset 356..420: verbatim 64-byte `SLUS_202.28` BG spotlight (`+0xb0 + point_light_count * 0x30`)
    // when `(bg_spot_mode == 0x00 && point_light_count == 0)` or `bg_spot_mode == 0x01`.
    let bg_spotlight = if (bg_spot_mode == 0x00 && point_light_count == 0) || bg_spot_mode == 0x01 {
        let color = read_vec3_le(chunk, 356);
        let inner_dist = read_f32_le(chunk, 368);
        let cos_outer = read_f32_le(chunk, 372);
        let near_dist = read_f32_le(chunk, 380);
        let far_dist = read_f32_le(chunk, 384);
        let position = read_vec3_le(chunk, 388);
        let raw_dir = read_vec3_le(chunk, 404);
        // `SetupDrawEnvData` (`0x00251370:326-328`) normalizes direction when `bg_spot_mode == 1`.
        let len =
            (raw_dir[0] * raw_dir[0] + raw_dir[1] * raw_dir[1] + raw_dir[2] * raw_dir[2]).sqrt();
        let direction = if len > 1e-4 {
            [raw_dir[0] / len, raw_dir[1] / len, raw_dir[2] / len]
        } else {
            raw_dir
        };
        if far_dist > 1.0
            && (color[0].abs() > 1e-4 || color[1].abs() > 1e-4 || color[2].abs() > 1e-4)
        {
            Some(DrawEnvBgSpotlight {
                color,
                inner_dist,
                cos_outer,
                near_dist,
                far_dist,
                position,
                direction,
            })
        } else {
            None
        }
    } else {
        None
    };

    DrawEnvData {
        room_no,
        stage_id,
        flags,
        point_light_count,
        bg_spot_mode,
        shadow_darkness,
        clear_color_rgb,
        directional_lights,
        flashlight_color,
        flashlight_inner_dist,
        flashlight_start_dist,
        flashlight_range,
        flashlight_outer_rad,
        clip_near,
        clip_far,
        fog_near,
        fog_far,
        fog_max,
        fog_min,
        point_lights,
        bg_spotlight,
        ambient,
        ambient_scale,
        base_ambient,
        base_color,
        vertex_ambient,
        vertex_ambient_w,
    }
}

/// Flat decoded storage for all 97 `SLUS_202.28` `DrawEnvData` entries.
static ALL_DRAW_ENV_RECORDS: LazyLock<Box<[DrawEnvData]>> = LazyLock::new(|| {
    let (chunks, rem) = DRAW_ENV_TABLES_BIN.as_chunks::<DRAW_ENV_RECORD_BYTES>();
    assert!(
        rem.is_empty() && chunks.len() == DRAW_ENV_TOTAL_RECORDS,
        "draw_env_tables.bin byte length mismatch"
    );
    chunks
        .iter()
        .map(decode_draw_env_record)
        .collect::<Vec<_>>()
        .into_boxed_slice()
});

/// Master registry of all 14 PS2 stage `DrawEnvData` tables from `SLUS_202.28`.
pub static ALL_STAGE_DRAW_ENV_TABLES: LazyLock<[StageDrawEnvTable; 14]> = LazyLock::new(|| {
    let all: &'static [DrawEnvData] = &ALL_DRAW_ENV_RECORDS;
    STAGE_DRAW_ENV_META.map(|(stage_code, elf_vaddr, start, len)| StageDrawEnvTable {
        stage_code,
        elf_vaddr,
        entries: &all[start..start + len],
    })
});

/// Returns the `DrawEnvData` slice for a 2-letter PS2 stage code (case-insensitive), if present.
#[must_use]
pub fn stage_draw_env_data(stage_code: &str) -> Option<&'static [DrawEnvData]> {
    ALL_STAGE_DRAW_ENV_TABLES
        .iter()
        .find(|t| t.stage_code.eq_ignore_ascii_case(stage_code))
        .map(|t| t.entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_draw_env_base_record(e: &DrawEnvData) -> [u8; 356] {
        let mut out = Vec::with_capacity(356);
        out.extend_from_slice(&e.room_no.to_le_bytes());
        out.extend_from_slice(&e.stage_id.to_le_bytes());
        out.extend_from_slice(&e.flags.to_le_bytes());
        out.push(e.point_light_count);
        out.push(e.shadow_darkness);
        out.extend_from_slice(&e.clear_color_rgb);
        out.extend_from_slice(&[0u8; 3]);
        for d in &e.directional_lights {
            for f in d.direction {
                out.extend_from_slice(&f.to_le_bytes());
            }
            for f in d.color {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        for f in e.flashlight_color {
            out.extend_from_slice(&f.to_le_bytes());
        }
        for f in [
            e.flashlight_inner_dist,
            e.flashlight_start_dist,
            e.flashlight_range,
            e.flashlight_outer_rad,
            e.clip_near,
            e.clip_far,
            e.fog_near,
            e.fog_far,
            e.fog_max,
            e.fog_min,
        ] {
            out.extend_from_slice(&f.to_le_bytes());
        }
        for p in &e.point_lights {
            for f in p.color {
                out.extend_from_slice(&f.to_le_bytes());
            }
            out.extend_from_slice(&p.near_dist.to_le_bytes());
            out.extend_from_slice(&p.far_dist.to_le_bytes());
            for f in p.position {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        for f in e.ambient {
            out.extend_from_slice(&f.to_le_bytes());
        }
        out.extend_from_slice(&e.ambient_scale.to_le_bytes());
        for f in e.base_ambient {
            out.extend_from_slice(&f.to_le_bytes());
        }
        for f in e.base_color {
            out.extend_from_slice(&f.to_le_bytes());
        }
        for f in e.vertex_ambient {
            out.extend_from_slice(&f.to_le_bytes());
        }
        out.extend_from_slice(&e.vertex_ambient_w.to_le_bytes());
        out.try_into().expect("356-byte record")
    }

    #[test]
    fn draw_env_tables_counts_and_stage_lengths_match_slus_202_28() {
        assert_eq!(ALL_STAGE_DRAW_ENV_TABLES.len(), 14);
        let expected: [(&str, u32, usize); 14] = [
            ("AP", 0x0036_41d0, 18),
            ("BW", 0x0036_3820, 2),
            ("CA", 0x0036_1b10, 2),
            ("CB", 0x0036_1ef0, 2),
            ("CC", 0x0036_22d0, 5),
            ("CD", 0x0036_2c80, 1),
            ("ER", 0x0036_3060, 4),
            ("HP", 0x0036_64b0, 6),
            ("OB", 0x0036_2e70, 1),
            ("PS", 0x0036_7050, 19),
            ("QP", 0x0036_d510, 1),
            ("RR", 0x0036_9520, 21),
            ("RU", 0x0036_bdd0, 12),
            ("TH", 0x0036_3c00, 3),
        ];

        let mut total = 0usize;
        for (table, (code, vaddr, len)) in ALL_STAGE_DRAW_ENV_TABLES.iter().zip(expected) {
            assert_eq!(table.stage_code, code);
            assert_eq!(table.elf_vaddr, vaddr);
            assert_eq!(table.entries.len(), len);
            assert_eq!(stage_draw_env_data(code).map(<[_]>::len), Some(len));
            total += table.entries.len();
        }
        assert_eq!(total, DRAW_ENV_TOTAL_RECORDS);
    }

    #[test]
    fn draw_env_tables_boundary_entries_and_fnv1a_parity() {
        // First stage & entry: AP[0]
        let ap0 = &stage_draw_env_data("AP").expect("AP")[0];
        assert_eq!(ap0.room_no, 18);
        assert_eq!(ap0.stage_id, 9);
        assert_eq!(ap0.point_light_count, 1);
        assert_eq!(ap0.shadow_darkness, 1);
        assert_eq!(ap0.clear_color_rgb, [255, 255, 255]);
        assert_eq!(ap0.point_lights[0].position, [-21900.0, -3250.0, -97850.0]);
        assert_eq!(ap0.ambient, [0.15, 0.15, 0.15]);
        assert_eq!(ap0.ambient_scale, 31.5);
        assert_eq!(ap0.vertex_ambient_w, 127.0);

        // Middle stage: OB[0]
        let ob0 = &stage_draw_env_data("OB").expect("OB")[0];
        assert_eq!(ob0.room_no, 0xFFFF);
        assert_eq!(ob0.stage_id, 0xFFFF);
        assert_eq!(ob0.shadow_darkness, 0);
        assert_eq!(ob0.ambient, [0.9, 0.9, 0.9]);
        assert_eq!(ob0.clip_far, 34000.0);
        assert_eq!(ob0.fog_far, 33000.0);

        // Last stage & entry: TH[2]
        let th = stage_draw_env_data("TH").expect("TH");
        let th_last = &th[th.len() - 1];
        assert_eq!(th_last.room_no, 0xFFFF);
        assert_eq!(th_last.stage_id, 0xFFFF);
        assert_eq!(th_last.shadow_darkness, 1);
        assert_eq!(th_last.ambient, [0.15, 0.15, 0.15]);
        assert_eq!(th_last.vertex_ambient_w, 127.0);

        // Bit-for-bit FNV-1a-64 checksum across all 97 decoded base records matching original Rust table
        let mut h: u64 = 0xCBF2_9CE4_8422_2325;
        for table in ALL_STAGE_DRAW_ENV_TABLES.iter() {
            for entry in table.entries {
                for b in encode_draw_env_base_record(entry) {
                    h ^= u64::from(b);
                    h = h.wrapping_mul(0x0000_0100_0000_01B3);
                }
            }
        }
        assert_eq!(h, 0x9D3C_FB2B_61AA_F679);

        // Room 205 (`AP[3]`, `ap30`, `SLUS_202.28` `0x003641d0 + 3 * 0x1f0`) BG spotlight parity.
        let ap30 = &stage_draw_env_data("AP").expect("AP")[3];
        assert_eq!(ap30.room_no, 30);
        assert_eq!(ap30.point_light_count, 0);
        assert_eq!(ap30.bg_spot_mode, 0x00);
        let spot = ap30.bg_spotlight.expect("ap30 BG spotlight");
        assert_eq!(spot.color, [7.0, 7.0, 7.0]);
        assert_eq!(spot.inner_dist, 1500.0);
        assert!((spot.cos_outer - 0.642).abs() < 1e-4);
        assert_eq!(spot.near_dist, 1500.0);
        assert_eq!(spot.far_dist, 5000.0);
        assert_eq!(spot.position, [-20_000.0, -720.0, 20_000.0]);
        assert!((spot.direction[1] - 0.1788).abs() < 1e-3);
        assert!((spot.direction[2] - 0.9839).abs() < 1e-3);

        // Permanent BG spotlights in `ru05` (`0xd0005`) and `ru09` (`0xd0009`).
        let ru = stage_draw_env_data("RU").expect("RU");
        assert_eq!(ru[0].room_no, 5);
        assert_eq!(ru[0].bg_spot_mode, 0x00);
        assert!(ru[0].bg_spotlight.is_some());
        assert_eq!(ru[1].room_no, 9);
        assert_eq!(ru[1].bg_spot_mode, 0x00);
        assert!(ru[1].bg_spotlight.is_some());
    }
}
