//! Binary `.anm` keyframe stream parser and IEEE 754 half-precision float decoder.

use super::{AnimationFile, AnimationFrame, AnimationTrackType, BoneTransform};
use crate::error::AssetError;
use crate::formats::binary::{read_f32, read_i16, read_u16, read_u32};

/// Checks whether `p` sits on a 2-byte `0x0000` 4-byte alignment pad at a frame boundary
/// (either at EOF or between concatenated sub-clips in a multi-clip `d*_anime_adr_list` drama `.anm`).
///
/// In PS2 `SLUS_202.28` (`dangela_anime_adr_list`, `deddie_anime_adr_list`, `dlaura_anime_adr_list`,
/// `dmary_anime_adr_list`, and prop/weapon `d*_anime_adr_list`), concatenated cutscene sub-clips are
/// 4-byte aligned so MIPS `lw` can read the initial block header. Every sub-clip begins at frame 0
/// with all `min(bone_count, 8)` bones in its first block initialized with translation+rotation
/// (`t & 7 == 2`, e.g. `0x22222222`/`0xaaaaaaaa` for $\ge 8$ bones, `0x0aaaaaaa` for 7-bone `i_letter`,
/// `0x00000aaa` for 3-bone `b_d1x`, or `0x00000002`/`0x0000000a` for 1-bone props).
#[inline]
fn is_interclip_or_eof_alignment_pad(data: &[u8], p: usize, bone_count: usize) -> bool {
    if p + 2 > data.len() || data[p] != 0 || data[p + 1] != 0 {
        return false;
    }
    if p + 2 == data.len() {
        return true;
    }
    if p + 6 > data.len() {
        return false;
    }
    if bone_count >= 8 {
        (data[p + 2] != 0 || data[p + 3] != 0)
            && data[p + 2] == data[p + 4]
            && data[p + 3] == data[p + 5]
    } else {
        let next_hdr = u32::from_le_bytes([data[p + 2], data[p + 3], data[p + 4], data[p + 5]]);
        let first_blk_bones = bone_count.min(8);
        let mut expected_mask = 0u32;
        for j in 0..first_blk_bones {
            expected_mask |= 2u32 << (4 * j);
        }
        (next_hdr & 0x7777_7777) == expected_mask
    }
}

/// Tests if the animation byte stream can be validly and completely decoded with the given bone
/// count stride, returning `Some(exact_frame_count)` for preallocation (`SH2-297`).
fn is_valid_anm_stride(data: &[u8], bone_count: usize, parents: &[u8]) -> Option<usize> {
    if bone_count == 0 {
        return None;
    }
    let per_frame = (bone_count + 7) & !7;
    let mut p = 0usize;
    let mut block = 0usize;

    while p < data.len() {
        if (block * 8).is_multiple_of(per_frame)
            && is_interclip_or_eof_alignment_pad(data, p, bone_count)
        {
            p += 2;
            if p == data.len() {
                break;
            }
        }
        if p + 4 > data.len() {
            return None;
        }
        let header = read_u32(data, p).ok()?;
        p += 4;

        for j in 0..8 {
            let t = ((header >> (4 * j)) & 7) as u8;
            let bone_idx = ((block * 8) % per_frame) + j;
            let is_root = if bone_idx < parents.len() {
                parents[bone_idx] == 255
            } else {
                false
            };

            let need = match t {
                0 => 0,
                1 => 6,
                2 => {
                    if is_root {
                        18
                    } else {
                        12
                    }
                }
                3 => 16,
                4 | 5 => {
                    if is_root {
                        28
                    } else {
                        22
                    }
                }
                6 => {
                    if is_root {
                        40
                    } else {
                        28
                    }
                }
                _ => return None,
            };

            if p + need > data.len() {
                return None;
            }
            p += need;
        }
        block += 1;
    }

    let valid_end = p == data.len() || (p + 2 == data.len() && data[p] == 0 && data[p + 1] == 0);
    if valid_end && (block * 8).is_multiple_of(per_frame) {
        Some((block * 8) / per_frame)
    } else {
        None
    }
}

/// Parses raw `.anm` bytes into an [`AnimationFile`] given the target model's bone hierarchy.
///
/// # Arguments
/// - `data`: Raw byte slice of the `.anm` file.
/// - `bone_count`: Skeleton bone count from the matching [`.mdl` / `.mdls`](crate::formats::mdls::ModelFile).
/// - `parents`: Skeleton parent array used to identify root bones (`parents[i] == 255`).
///
/// If `bone_count` is 71 (cutscene model `hhh_jms.mdl`) whose first 41 bones `0..41` are identical
/// to the 41-bone gameplay skeleton (`hll_jms.mdl`), and the animation data represents a 41-bone
/// standard gameplay track (e.g. `jms_basic1.anm` with stride 48), the parser automatically
/// detects the 41-bone track stride and parses the animation frames accordingly. Unspecified finger
/// bones (`41..71`) automatically follow their wrist parents via forward kinematics in `evaluate_pose`.
pub fn parse_anm(
    data: &[u8],
    bone_count: usize,
    parents: &[u8],
) -> Result<AnimationFile, AssetError> {
    if bone_count == 0 {
        return Ok(AnimationFile {
            bone_count: 0,
            frames: Vec::new(),
            keyframe_spans: Vec::new(),
        });
    }

    if let Some(frame_count) = is_valid_anm_stride(data, bone_count, parents) {
        return parse_anm_with_stride(data, bone_count, parents, Some(frame_count));
    }

    // Special case: 71-bone high-LOD James (`hhh_jms.mdl`) shares the exact same first 41 bones
    // (`0..41`) as 41-bone gameplay James (`hll_jms.mdl`), with finger bones appended at `41..71`.
    if bone_count == 71 {
        if let Some(frame_count) = is_valid_anm_stride(data, 41, parents) {
            return parse_anm_with_stride(data, 41, parents, Some(frame_count));
        }
    }

    // Audit note (`SH2-287`): On PS2/PC (`SLUS_202.28` `shExec` `0x001002c0`), every `.anm`
    // frame has a fixed `(bone_count + 7) & !7` nibble stride tied to its target skeleton.
    // This bounded fallback (`bone_count <= 48`, excluding interleaved 64/73-bone cutscene rigs)
    // supports synthetic test streams and cross-LOD gameplay tracks whose exact stride differed.
    if bone_count <= 48 {
        for &candidate in &[41usize, 36, 35, 32, 40, 48, 24, 16, 8] {
            if candidate != bone_count {
                if let Some(frame_count) = is_valid_anm_stride(data, candidate, parents) {
                    return parse_anm_with_stride(data, candidate, parents, Some(frame_count));
                }
            }
        }
    }

    if data.is_empty() {
        return Ok(AnimationFile {
            bone_count,
            frames: Vec::new(),
            keyframe_spans: Vec::new(),
        });
    }

    // If this is a real multi-KB retail `.anm` stream that failed stride validation for `bone_count`,
    // return an error rather than force-decoding with a misaligned stride (which would interpret
    // rotation nibbles as root translations and skew vertices wildly).
    if data.len() > 256 {
        return Err(AssetError::InvalidData(format!(
            "Animation byte stream ({} bytes) is incompatible with skeleton bone_count={}",
            data.len(),
            bone_count
        )));
    }

    parse_anm_with_stride(data, bone_count, parents, None)
}

fn parse_anm_with_stride(
    data: &[u8],
    bone_count: usize,
    parents: &[u8],
    estimated_frames: Option<usize>,
) -> Result<AnimationFile, AssetError> {
    let per_frame = (bone_count + 7) & !7;
    let cap = estimated_frames.unwrap_or(0);
    let mut frames = Vec::with_capacity(cap);
    let mut is_keyframe_flags: Vec<bool> = Vec::with_capacity(cap);
    let mut cur_frame: Vec<Option<BoneTransform>> = vec![None; bone_count];
    let mut cur_frame_has_delta = false;

    let mut p = 0usize;
    let mut block = 0usize;

    while p < data.len() {
        if (block * 8).is_multiple_of(per_frame)
            && is_interclip_or_eof_alignment_pad(data, p, bone_count)
        {
            p += 2;
        }
        if p + 4 > data.len() {
            break;
        }
        let header = read_u32(data, p)?;
        p += 4;

        for j in 0..8 {
            let nibble = ((header >> (4 * j)) & 0xF) as u8;
            let t = nibble & 7;
            let nibble_flag = (nibble & 8) != 0;
            let bone_idx = ((block * 8) % per_frame) + j;
            let is_root = if bone_idx < parents.len() {
                parents[bone_idx] == 255
            } else {
                false
            };

            let prev_next_trans = if bone_idx < bone_count {
                cur_frame[bone_idx]
                    .as_ref()
                    .and_then(|b| b.next_translation.or(b.translation))
            } else {
                None
            };

            let mut rot: Option<[f32; 3]> = None;
            let mut trans: Option<[f32; 3]> = None;
            let mut next_trans: Option<[f32; 3]> = None;
            let mut axis_angle_delta: Option<[f32; 4]> = None;

            match t {
                1 => {
                    // Type 1 (`shExec` 0x001002c0:239-264): 3x i16 Q12 Euler rotations
                    if p + 6 <= data.len() {
                        let rx = read_i16(data, p)? as f32 / 4096.0;
                        let ry = read_i16(data, p + 2)? as f32 / 4096.0;
                        let rz = read_i16(data, p + 4)? as f32 / 4096.0;
                        rot = Some([rx, ry, rz]);
                        p += 6;
                    }
                }
                2 => {
                    // Type 2 (`shExec` 0x001002c0:196-264): Root translation (3x f32) or joint
                    // translation (3x f16 `GetSF`), then 3x i16 Q12 Euler rotation.
                    if is_root {
                        if p + 12 <= data.len() {
                            let tx = read_f32(data, p)?;
                            let ty = read_f32(data, p + 4)?;
                            let tz = read_f32(data, p + 8)?;
                            trans = Some([tx, ty, tz]);
                            next_trans = trans;
                            p += 12;
                        }
                    } else if p + 6 <= data.len() {
                        let tx = f16_to_f32(read_u16(data, p)?);
                        let ty = f16_to_f32(read_u16(data, p + 2)?);
                        let tz = f16_to_f32(read_u16(data, p + 4)?);
                        trans = Some([tx, ty, tz]);
                        next_trans = trans;
                        p += 6;
                    }
                    if p + 6 <= data.len() {
                        let rx = read_i16(data, p)? as f32 / 4096.0;
                        let ry = read_i16(data, p + 2)? as f32 / 4096.0;
                        let rz = read_i16(data, p + 4)? as f32 / 4096.0;
                        rot = Some([rx, ry, rz]);
                        p += 6;
                    }
                }
                3 => {
                    // Type 3 (`shExec` 0x001002c0:265-272, 346-393 / `FUN_0054fdc0` 0x0054fdc0:8565-8668):
                    // Promotes previous `next_trans` to `cur_trans`, then reads 6B Q12 rot + 10B axis-angle.
                    trans = prev_next_trans;
                    next_trans = prev_next_trans;
                    if p + 16 <= data.len() {
                        let rx = read_i16(data, p)? as f32 / 4096.0;
                        let ry = read_i16(data, p + 2)? as f32 / 4096.0;
                        let rz = read_i16(data, p + 4)? as f32 / 4096.0;
                        rot = Some([rx, ry, rz]);
                        let ax = read_i16(data, p + 6)? as f32 / 32768.0;
                        let ay = read_i16(data, p + 8)? as f32 / 32768.0;
                        let az = read_i16(data, p + 10)? as f32 / 32768.0;
                        let ang = read_i16(data, p + 12)? as f32 / 4096.0;
                        axis_angle_delta = Some([ax, ay, az, ang]);
                        p += 16;
                    } else if p + 6 <= data.len() {
                        let rx = read_i16(data, p)? as f32 / 4096.0;
                        let ry = read_i16(data, p + 2)? as f32 / 4096.0;
                        let rz = read_i16(data, p + 4)? as f32 / 4096.0;
                        rot = Some([rx, ry, rz]);
                        p = (p + 16).min(data.len());
                    }
                }
                4 => {
                    // Type 4 (`shExec` 0x001002c0:273-278 -> LAB_001006f0:324-344 / `FUN_0054fdc0` 0x0054fdc0:8573-8578 -> 8628-8652):
                    // Copies previous `next_trans` to `cur_trans`, then reads NEW `next_trans` via `GetSF`:
                    // - Root (`param_2[1] == 0`): 3x f16 at 4-byte stride (`p+0, p+4, p+8`, advancing 12B).
                    // - Non-root: 3x f16 at 2-byte stride (`p+0, p+2, p+4`, advancing 6B).
                    // Followed by 6B Q12 Euler rot + 10B axis-angle delta (`3x i16` Q15 axis + `i16` Q12 angle + 2B pad).
                    if is_root {
                        if p + 12 <= data.len() {
                            let tx = f16_to_f32(read_u16(data, p)?);
                            let ty = f16_to_f32(read_u16(data, p + 4)?);
                            let tz = f16_to_f32(read_u16(data, p + 8)?);
                            next_trans = Some([tx, ty, tz]);
                            p += 12;
                        }
                    } else if p + 6 <= data.len() {
                        let tx = f16_to_f32(read_u16(data, p)?);
                        let ty = f16_to_f32(read_u16(data, p + 2)?);
                        let tz = f16_to_f32(read_u16(data, p + 4)?);
                        next_trans = Some([tx, ty, tz]);
                        p += 6;
                    }
                    trans = prev_next_trans.or(next_trans);
                    if p + 16 <= data.len() {
                        let rx = read_i16(data, p)? as f32 / 4096.0;
                        let ry = read_i16(data, p + 2)? as f32 / 4096.0;
                        let rz = read_i16(data, p + 4)? as f32 / 4096.0;
                        rot = Some([rx, ry, rz]);
                        let ax = read_i16(data, p + 6)? as f32 / 32768.0;
                        let ay = read_i16(data, p + 8)? as f32 / 32768.0;
                        let az = read_i16(data, p + 10)? as f32 / 32768.0;
                        let ang = read_i16(data, p + 12)? as f32 / 4096.0;
                        axis_angle_delta = Some([ax, ay, az, ang]);
                        p += 16;
                    } else if p + 6 <= data.len() {
                        let rx = read_i16(data, p)? as f32 / 4096.0;
                        let ry = read_i16(data, p + 2)? as f32 / 4096.0;
                        let rz = read_i16(data, p + 4)? as f32 / 4096.0;
                        rot = Some([rx, ry, rz]);
                        p = (p + 16).min(data.len());
                    }
                }
                5 => {
                    // Type 5 (`shExec` 0x001002c0:279-304 / `FUN_0054fdc0` 0x0054fdc0:8579-8606):
                    // Reads `cur_trans` and mirrors it into `next_trans`:
                    // - Root (`param_2[1] == 0`): 3x f32 (12B).
                    // - Non-root: 3x f16 `GetSF` (6B).
                    // Followed by 6B Q12 Euler rot + 10B axis-angle delta.
                    if is_root {
                        if p + 12 <= data.len() {
                            let tx = read_f32(data, p)?;
                            let ty = read_f32(data, p + 4)?;
                            let tz = read_f32(data, p + 8)?;
                            trans = Some([tx, ty, tz]);
                            next_trans = trans;
                            p += 12;
                        }
                    } else if p + 6 <= data.len() {
                        let tx = f16_to_f32(read_u16(data, p)?);
                        let ty = f16_to_f32(read_u16(data, p + 2)?);
                        let tz = f16_to_f32(read_u16(data, p + 4)?);
                        trans = Some([tx, ty, tz]);
                        next_trans = trans;
                        p += 6;
                    }
                    if p + 16 <= data.len() {
                        let rx = read_i16(data, p)? as f32 / 4096.0;
                        let ry = read_i16(data, p + 2)? as f32 / 4096.0;
                        let rz = read_i16(data, p + 4)? as f32 / 4096.0;
                        rot = Some([rx, ry, rz]);
                        let ax = read_i16(data, p + 6)? as f32 / 32768.0;
                        let ay = read_i16(data, p + 8)? as f32 / 32768.0;
                        let az = read_i16(data, p + 10)? as f32 / 32768.0;
                        let ang = read_i16(data, p + 12)? as f32 / 4096.0;
                        axis_angle_delta = Some([ax, ay, az, ang]);
                        p += 16;
                    } else if p + 6 <= data.len() {
                        let rx = read_i16(data, p)? as f32 / 4096.0;
                        let ry = read_i16(data, p + 2)? as f32 / 4096.0;
                        let rz = read_i16(data, p + 4)? as f32 / 4096.0;
                        rot = Some([rx, ry, rz]);
                        p = (p + 16).min(data.len());
                    }
                }
                6 => {
                    // Type 6 (`shExec` 0x001002c0:305-344 / `FUN_0054fdc0` 0x0054fdc0:8607-8653):
                    // Dual translation track: reads `cur_trans` (3x f32 if root / 3x f16 if non-root),
                    // then falls through to `LAB_001006f0` to read `next_trans` via `GetSF`
                    // (3x f16 at 4B stride / 12B if root; 3x f16 at 2B stride / 6B if non-root).
                    // Followed by 6B Q12 Euler rot + 10B axis-angle delta.
                    if is_root {
                        if p + 24 <= data.len() {
                            let tx = read_f32(data, p)?;
                            let ty = read_f32(data, p + 4)?;
                            let tz = read_f32(data, p + 8)?;
                            trans = Some([tx, ty, tz]);
                            let ntx = f16_to_f32(read_u16(data, p + 12)?);
                            let nty = f16_to_f32(read_u16(data, p + 16)?);
                            let ntz = f16_to_f32(read_u16(data, p + 20)?);
                            next_trans = Some([ntx, nty, ntz]);
                            p += 24;
                        }
                    } else if p + 12 <= data.len() {
                        let tx = f16_to_f32(read_u16(data, p)?);
                        let ty = f16_to_f32(read_u16(data, p + 2)?);
                        let tz = f16_to_f32(read_u16(data, p + 4)?);
                        trans = Some([tx, ty, tz]);
                        let ntx = f16_to_f32(read_u16(data, p + 6)?);
                        let nty = f16_to_f32(read_u16(data, p + 8)?);
                        let ntz = f16_to_f32(read_u16(data, p + 10)?);
                        next_trans = Some([ntx, nty, ntz]);
                        p += 12;
                    }
                    if p + 16 <= data.len() {
                        let rx = read_i16(data, p)? as f32 / 4096.0;
                        let ry = read_i16(data, p + 2)? as f32 / 4096.0;
                        let rz = read_i16(data, p + 4)? as f32 / 4096.0;
                        rot = Some([rx, ry, rz]);
                        let ax = read_i16(data, p + 6)? as f32 / 32768.0;
                        let ay = read_i16(data, p + 8)? as f32 / 32768.0;
                        let az = read_i16(data, p + 10)? as f32 / 32768.0;
                        let ang = read_i16(data, p + 12)? as f32 / 4096.0;
                        axis_angle_delta = Some([ax, ay, az, ang]);
                        p += 16;
                    } else if p + 6 <= data.len() {
                        let rx = read_i16(data, p)? as f32 / 4096.0;
                        let ry = read_i16(data, p + 2)? as f32 / 4096.0;
                        let rz = read_i16(data, p + 4)? as f32 / 4096.0;
                        rot = Some([rx, ry, rz]);
                        p = (p + 16).min(data.len());
                    }
                }
                _ => {}
            }

            if bone_idx < bone_count && t != 0 {
                cur_frame_has_delta = true;
                let prev_rot = cur_frame[bone_idx].as_ref().and_then(|b| b.rotation);
                let prev_trans = cur_frame[bone_idx].as_ref().and_then(|b| b.translation);
                cur_frame[bone_idx] = Some(BoneTransform {
                    rotation: rot.or(prev_rot),
                    translation: trans.or(prev_trans),
                    next_translation: next_trans.or(prev_next_trans),
                    axis_angle_delta,
                    nibble_flag,
                    track_type: AnimationTrackType::from(t),
                });
            }
        }

        block += 1;
        if (block * 8).is_multiple_of(per_frame) {
            frames.push(AnimationFrame {
                bones: cur_frame.clone(),
            });
            is_keyframe_flags.push(cur_frame_has_delta || is_keyframe_flags.is_empty());
            cur_frame_has_delta = false;
        }
    }

    let n_frames = frames.len();
    let mut keyframe_spans = vec![(0usize, 0usize); n_frames];
    if n_frames > 0 {
        let mut prev_kf = 0usize;
        let mut prev_kfs = vec![0usize; n_frames];
        for (i, &is_kf) in is_keyframe_flags.iter().enumerate() {
            if is_kf {
                prev_kf = i;
            }
            prev_kfs[i] = prev_kf;
        }
        let mut next_kf = n_frames - 1;
        for i in (0..n_frames).rev() {
            let k0 = prev_kfs[i];
            let k1 = if i + 1 < n_frames { next_kf } else { i };
            // Audit note (`SH2-287`): `shCharacterDramaAnimeExecMain` (`0x001018b0`, `anime.c:1024-1033`)
            // skips zero-delta hold frames (`iStack_4 == 0`) until the next keyframe. Capping bridged
            // spans at `<= 6` frames covers 10 Hz (span 3) and 5 Hz (span 6) cutscene tracks while
            // keeping long stationary prop holds frozen rather than drifting across an entire scene.
            if k1 > k0 && (k1 - k0) <= 6 {
                keyframe_spans[i] = (k0, k1);
            } else {
                let adj = (i + 1).min(n_frames - 1);
                keyframe_spans[i] = (i, adj);
            }
            if is_keyframe_flags[i] {
                next_kf = i;
            }
        }
    }

    Ok(AnimationFile {
        bone_count,
        frames,
        keyframe_spans,
    })
}

/// Converts an IEEE 754 half-precision float (`u16`) to standard single-precision `f32`.
fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) & 1) as u32;
    let exp = ((h >> 10) & 0x1F) as u32;
    let mant = (h & 0x3FF) as u32;

    if exp == 0 {
        if mant == 0 {
            f32::from_bits(sign << 31)
        } else {
            // Denormalized half float
            let mut m = mant;
            let mut e = 113;
            while (m & 0x400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x3FF;
            f32::from_bits((sign << 31) | (e << 23) | (m << 13))
        }
    } else if exp == 31 {
        // Infinity or NaN
        f32::from_bits((sign << 31) | (0xFF << 23) | (mant << 13))
    } else {
        // Normalized half float
        f32::from_bits((sign << 31) | ((exp + 112) << 23) | (mant << 13))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_valid_anm_stride_returns_exact_frame_count_and_preallocates_frames() {
        // 8-bone skeleton (1 block per frame): 5 frames of all-zero nibble headers (`t = 0`).
        let parents = [255u8, 0, 1, 2, 3, 4, 5, 6];
        let mut data = Vec::new();
        for _ in 0..5 {
            data.extend_from_slice(&0u32.to_le_bytes());
        }
        assert_eq!(is_valid_anm_stride(&data, 8, &parents), Some(5));
        let anm = parse_anm(&data, 8, &parents).expect("parse synthetic 5-frame anm");
        assert_eq!(anm.frames.len(), 5);
        assert_eq!(anm.frames.capacity(), 5);
        assert_eq!(anm.keyframe_spans.len(), 5);
    }
}
