use super::{
    dds_f16_to_f32, DemoCameraOp, DemoCharOp, DemoDdsFile, DemoDdsHeader, DemoFrameRecord,
    DemoLightOp, DEMO_DDS_MAGIC,
};
use crate::error::AssetError;
use crate::formats::binary::{read_f32, read_i16, read_u16, read_u32};

/// Parses a Silent Hill 2 `.dds` cutscene script from raw bytes (`Event/demoview.c`).
pub fn parse_demo_dds(data: &[u8]) -> Result<DemoDdsFile, AssetError> {
    if data.len() < 25 {
        return Err(AssetError::BufferUnderflow {
            required: 25,
            available: data.len(),
        });
    }
    if data[0..3] != DEMO_DDS_MAGIC[0..3] {
        return Err(AssetError::InvalidMagic {
            expected: &DEMO_DDS_MAGIC,
            found: data[0..4].to_vec(),
        });
    }

    let version_a = read_f32(data, 0x04)?;
    let version_b = read_f32(data, 0x08)?;
    let _reserved = read_u32(data, 0x0C)?;
    let total_frames = read_i16(data, 0x10)?.max(0) as u32;
    let total_objects = read_i16(data, 0x12)?;
    let point_light_count = data[0x14];
    let spot_light_count = data[0x15];
    let inf_light_count = data[0x16];
    let n_chars = data[0x18] as usize;

    let mut p = 0x19usize;
    let names_end = p.saturating_add(n_chars * 16);
    if names_end > data.len() {
        return Err(AssetError::BufferUnderflow {
            required: names_end,
            available: data.len(),
        });
    }

    let mut character_names = Vec::with_capacity(n_chars);
    for _ in 0..n_chars {
        let raw_slice = &data[p..p + 16];
        let len = raw_slice
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(raw_slice.len());
        let name = String::from_utf8_lossy(&raw_slice[..len]).into_owned();
        character_names.push(name);
        p += 16;
    }

    let header = DemoDdsHeader {
        version_a,
        version_b,
        total_frames,
        total_objects,
        point_light_count,
        spot_light_count,
        inf_light_count,
        character_names,
    };

    let total_lights = header.total_lights();
    let mut records = Vec::new();
    let mut animation_trigger_frames = Vec::new();

    while p + 2 <= data.len() {
        let frame = read_u16(data, p)?;
        if frame == 0xFFFF {
            break;
        }
        if p + 3 > data.len() {
            return Err(AssetError::BufferUnderflow {
                required: p + 3,
                available: data.len(),
            });
        }
        let mut obj = data[p + 2];
        p += 3;

        let mut is_cut = false;
        let mut trigger_animations = false;
        let mut flag_14 = false;
        let mut camera_ops = Vec::new();
        let mut light_ops = Vec::new();
        let mut char_ops = Vec::new();

        while obj != 0xFF {
            if obj == 0 {
                loop {
                    if p >= data.len() {
                        return Err(AssetError::BufferUnderflow {
                            required: p + 1,
                            available: data.len(),
                        });
                    }
                    let key = data[p];
                    p += 1;
                    if key == 0x0B || !(0x0C..=0x14).contains(&key) {
                        break;
                    }
                    match key {
                        0x10 => is_cut = true,
                        0x11 => {
                            trigger_animations = true;
                            animation_trigger_frames.push(frame);
                        }
                        0x14 => flag_14 = true,
                        _ => {}
                    }
                }
            } else if obj == 1 {
                loop {
                    if p >= data.len() {
                        return Err(AssetError::BufferUnderflow {
                            required: p + 1,
                            available: data.len(),
                        });
                    }
                    let c = data[p];
                    p += 1;
                    match c {
                        3 => {
                            let values = read_vec3(data, &mut p, is_cut)?;
                            camera_ops.push(DemoCameraOp::Position {
                                values,
                                is_raw: is_cut,
                            });
                        }
                        4 => {
                            let values = read_vec3(data, &mut p, is_cut)?;
                            camera_ops.push(DemoCameraOp::Interest {
                                values,
                                is_raw: is_cut,
                            });
                        }
                        5 => {
                            let r = read_vec3_f16(data, &mut p)?;
                            camera_ops.push(DemoCameraOp::Rotation(r));
                        }
                        6 => {
                            let roll = dds_f16_to_f32(read_u16(data, p)?);
                            p += 2;
                            camera_ops.push(DemoCameraOp::Roll(roll));
                        }
                        7 => {
                            let plane = read_f32(data, p)?;
                            p += 4;
                            camera_ops.push(DemoCameraOp::Plane(plane));
                        }
                        _ => break,
                    }
                }
            } else if (obj as usize) >= 2 && (obj as usize) < 2 + total_lights {
                let light_idx = (obj as usize) - 2;
                loop {
                    if p >= data.len() {
                        return Err(AssetError::BufferUnderflow {
                            required: p + 1,
                            available: data.len(),
                        });
                    }
                    let c = data[p];
                    p += 1;
                    match c {
                        1 => light_ops.push((light_idx, DemoLightOp::Visible(true))),
                        2 => light_ops.push((light_idx, DemoLightOp::Visible(false))),
                        3 => {
                            let values = read_vec3(data, &mut p, is_cut)?;
                            light_ops.push((
                                light_idx,
                                DemoLightOp::Position {
                                    values,
                                    is_raw: is_cut,
                                },
                            ));
                        }
                        4 => {
                            let values = read_vec3(data, &mut p, is_cut)?;
                            light_ops.push((
                                light_idx,
                                DemoLightOp::Interest {
                                    values,
                                    is_raw: is_cut,
                                },
                            ));
                        }
                        5 => {
                            let r = read_vec3_f16(data, &mut p)?;
                            light_ops.push((light_idx, DemoLightOp::Rotation(r)));
                        }
                        8 => {
                            let col = read_vec3_f16(data, &mut p)?;
                            light_ops.push((light_idx, DemoLightOp::Color(col)));
                        }
                        9 => {
                            let d0 = dds_f16_to_f32(read_u16(data, p)?);
                            let d1 = dds_f16_to_f32(read_u16(data, p + 2)?);
                            p += 4;
                            light_ops.push((light_idx, DemoLightOp::Decay([d0, d1])));
                        }
                        10 => {
                            let c0 = dds_f16_to_f32(read_u16(data, p)?);
                            let c1 = dds_f16_to_f32(read_u16(data, p + 2)?);
                            p += 4;
                            light_ops.push((light_idx, DemoLightOp::Cone([c0, c1])));
                        }
                        _ => break,
                    }
                }
            } else if (obj as usize) >= 2 + total_lights
                && (obj as usize) < 2 + total_lights + n_chars
            {
                let char_idx = (obj as usize) - 2 - total_lights;
                loop {
                    if p >= data.len() {
                        return Err(AssetError::BufferUnderflow {
                            required: p + 1,
                            available: data.len(),
                        });
                    }
                    let c = data[p];
                    p += 1;
                    match c {
                        1 => char_ops.push((char_idx, DemoCharOp::Visible(true))),
                        2 => char_ops.push((char_idx, DemoCharOp::Visible(false))),
                        3 => {
                            let values = read_vec3(data, &mut p, is_cut)?;
                            char_ops.push((
                                char_idx,
                                DemoCharOp::Position {
                                    values,
                                    is_raw: is_cut,
                                },
                            ));
                        }
                        _ => break,
                    }
                }
            } else {
                return Err(AssetError::InvalidData(format!(
                    "Invalid .dds object code {obj:#x} at offset {p:#x}"
                )));
            }

            if p >= data.len() {
                return Err(AssetError::BufferUnderflow {
                    required: p + 1,
                    available: data.len(),
                });
            }
            obj = data[p];
            p += 1;
        }

        records.push(DemoFrameRecord {
            frame,
            is_cut,
            trigger_animations,
            flag_14,
            camera_ops,
            light_ops,
            char_ops,
        });
    }

    Ok(DemoDdsFile {
        header,
        records,
        animation_trigger_frames,
    })
}

#[inline]
fn read_vec3_f16(data: &[u8], p: &mut usize) -> Result<[f32; 3], AssetError> {
    if *p + 6 > data.len() {
        return Err(AssetError::BufferUnderflow {
            required: *p + 6,
            available: data.len(),
        });
    }
    let x = dds_f16_to_f32(read_u16(data, *p)?);
    let y = dds_f16_to_f32(read_u16(data, *p + 2)?);
    let z = dds_f16_to_f32(read_u16(data, *p + 4)?);
    *p += 6;
    Ok([x, y, z])
}

#[inline]
fn read_vec3(data: &[u8], p: &mut usize, is_raw: bool) -> Result<[f32; 3], AssetError> {
    if is_raw {
        if *p + 12 > data.len() {
            return Err(AssetError::BufferUnderflow {
                required: *p + 12,
                available: data.len(),
            });
        }
        let x = read_f32(data, *p)?;
        let y = read_f32(data, *p + 4)?;
        let z = read_f32(data, *p + 8)?;
        *p += 12;
        Ok([x, y, z])
    } else {
        read_vec3_f16(data, p)
    }
}
