//! Typed snapshot poller reading verified `sh2pc.exe` structs from any `MemoryReader`.

use crate::process::MemoryReader;
use crate::schema::{
    RetailActorSnapshot, RetailAudioSnapshot, RetailCameraSnapshot, RetailEffect2Instance,
    RetailFogSnapshot, RetailFrameSnapshot, RetailInputSnapshot, RetailSe2dChannel,
    RetailSe3dChannel,
};
use crate::signatures::{
    effect2_class_name, ResolvedAddresses, ANIME_TABLE_OFF_ID, ANIME_TABLE_OFF_START_FRAME,
    EFFECT2_CLASS_COUNT, EFFECT2_GROUP_OFF_INITIALIZED, EFFECT2_INSTANCE_MAX,
    EFFECT2_INSTANCE_STRIDE, EFFECT2_INST_OFF_CLASS_ID, EFFECT2_INST_OFF_HANDLE,
    EFFECT2_INST_OFF_NEXT, EFFECT2_INST_OFF_POS, EFFECT2_INST_OFF_TIMER, GAME_FLAG_BYTES,
    ITEM_FLAG_BYTES, SE_2D_SLOTS, SE_2D_STRIDE, SE_3D_SLOTS, SE_3D_STRIDE,
    SUBCHAR_OFF_ANIM_FRAME_Q12, SUBCHAR_OFF_ANIM_KEYFRAME_A, SUBCHAR_OFF_ANIM_PREV_TABLE_PTR,
    SUBCHAR_OFF_ANIM_TABLE_PTR, SUBCHAR_OFF_ANIM_TRANSITION_STATE, SUBCHAR_OFF_DAMAGE,
    SUBCHAR_OFF_HP, SUBCHAR_OFF_INDEX, SUBCHAR_OFF_KIND, SUBCHAR_OFF_NEXT, SUBCHAR_OFF_POS,
    SUBCHAR_OFF_ROT, SUBCHAR_OFF_STATUS, SUBCHAR_POOL_SLOTS, SUBCHAR_STRIDE,
};
use crate::Result;

/// Reads live `RetailFrameSnapshot`s using dynamically resolved `sh2pc.exe` addresses.
pub struct RetailPoller {
    addrs: ResolvedAddresses,
}

impl RetailPoller {
    /// Construct a new poller bound to `addrs`.
    pub fn new(addrs: ResolvedAddresses) -> Self {
        Self { addrs }
    }

    /// Borrow the resolved global addresses.
    pub fn addrs(&self) -> &ResolvedAddresses {
        &self.addrs
    }

    /// Poll a complete `RetailFrameSnapshot` from `mem`.
    pub fn poll_snapshot<M: MemoryReader>(
        &self,
        mem: &M,
        frame_idx: u64,
        elapsed_ms: u64,
    ) -> Result<RetailFrameSnapshot> {
        let a = &self.addrs;
        let stage_id = mem.read_u8(a.stage_id)?;
        let room_id = mem.read_u32(a.room_id)?;
        // Low byte of `u32` `DAT_00932178` (snapshot wire schema stores `u8`).
        let event_index = mem.read_u8(a.event_index)?;
        let chapter_id = mem.read_u8(a.chapter_id)?;
        let transition_state = mem.read_u32(a.transition_state)?;
        let action_difficulty = mem.read_i8(a.action_difficulty)?;
        let riddle_difficulty = mem.read_i8(a.riddle_difficulty)?;
        let cutscene_id = mem.read_u32(a.cutscene_id)?;
        let cutscene_pos = mem.read_f32(a.cutscene_pos)?;
        let cutscene_timer = mem.read_f32(a.cutscene_timer)?;
        let flashlight_on = mem.read_u8(a.flashlight_switch)? != 0;
        let inventory_status = mem.read_u8(a.inventory_status)?;
        let player_is_dying = mem.read_u8(a.player_is_dying)?;
        let player_analog_x = mem.read_u8(a.player_analog_x)?;

        let player_va = mem.read_u32(a.player_ptr)?;
        let player = if self.is_valid_subchar_va(player_va) {
            Some(read_subchar(mem, player_va)?)
        } else {
            None
        };

        let actors = self.read_active_actors(mem)?;
        let camera = RetailCameraSnapshot {
            eye_mm: mem.read_f32_array::<3>(a.camera_eye_xyz)?,
            target_mm: mem.read_f32_array::<3>(a.camera_target_xyz)?,
            angles_xy_rad: mem.read_f32_array::<2>(a.camera_angles_xy)?,
            fov: mem.read_f32(a.camera_fov)?,
        };
        // Exact offsets relative to `fog_speed` (`0x01F7A68C`, `FUN_00488f40` / `FUN_00487510` /
        // `FUN_00487550` in `sh2pc.exe`):
        // `-0x14` area, `-0x0C` size, `+0x04` y_fix, `+0x08` part_num, `+0x12` alpha,
        // `+0x16` subdiv, `+0x1C` flags, `+0x20` fogSetColor ARGB.
        let fs = a.fog_speed;
        let fog = RetailFogSnapshot {
            near: mem.read_f32(a.fog_near)?,
            far: mem.read_f32(a.fog_far)?,
            active_rgb: mem.read_u32(a.new_env_fog_rgb)?,
            base_rgb: mem.read_u32(a.original_env_fog_rgb)?,
            speed: mem.read_f32(fs)?,
            particle_color_argb: mem.read_u32(fs.wrapping_add(0x20)).unwrap_or(0),
            env_part_num: mem.read_i16(fs.wrapping_add(0x08)).unwrap_or(0),
            env_area_mm: mem.read_f32(fs.wrapping_sub(0x14)).unwrap_or(0.0),
            env_size_mm: mem.read_f32(fs.wrapping_sub(0x0C)).unwrap_or(0.0),
            env_y_fix_mm: mem.read_f32(fs.wrapping_add(0x04)).unwrap_or(0.0),
            env_alpha_u8: (mem.read_u16(fs.wrapping_add(0x12)).unwrap_or(0) & 0xFF) as u8,
            env_subdiv: mem.read_u8(fs.wrapping_add(0x16)).unwrap_or(0),
            env_flags: mem.read_u16(fs.wrapping_add(0x1C)).unwrap_or(0),
        };
        let audio = self.poll_audio_only(mem)?;
        let input = self.poll_input_block(mem);
        let effect2 = self.poll_effect2(mem).unwrap_or_default();

        Ok(RetailFrameSnapshot {
            frame_idx,
            elapsed_ms,
            stage_id,
            room_id,
            event_index,
            chapter_id,
            transition_state,
            action_difficulty,
            riddle_difficulty,
            cutscene_id,
            cutscene_pos,
            cutscene_timer,
            flashlight_on,
            inventory_status,
            player_is_dying,
            player_analog_x,
            player,
            actors,
            camera,
            fog,
            audio,
            input,
            effect2,
        })
    }

    /// Poll the 32-byte processed player input block (`FUN_0052e4c0` `0x0052e4c0`,
    /// `0x01FB7F0C..0x01FB7F2B` = `PlayerAnalogX - 0x0C`).
    pub fn poll_input_block<M: MemoryReader>(&self, mem: &M) -> Option<RetailInputSnapshot> {
        let base = self.addrs.player_analog_x.wrapping_sub(0x0C);
        let mut raw = [0u8; 0x20];
        mem.read_bytes(base, &mut raw).ok()?;
        Some(RetailInputSnapshot {
            action_pressed: raw[0x00] != 0,
            run_held: raw[0x01] != 0,
            action_held: raw[0x02] != 0,
            aim_held: raw[0x06] != 0,
            search_view_held: raw[0x07] != 0,
            stick_x: raw[0x0C] as i8,
            stick_y: raw[0x0D] as i8,
            rstick_x: raw[0x0E] as i8,
            rstick_y: raw[0x0F] as i8,
            dpad_up: raw[0x10] != 0,
            dpad_down: raw[0x11] != 0,
            dpad_left: raw[0x12] != 0,
            dpad_right: raw[0x13] != 0,
            strafe_left: raw[0x1A] != 0,
            strafe_right: raw[0x1B] != 0,
        })
    }

    /// Poll only the small 2D/3D SFX tables + `BgmNow` (suitable for 120 Hz event logging in the Trainer UI).
    pub fn poll_audio_only<M: MemoryReader>(&self, mem: &M) -> Result<RetailAudioSnapshot> {
        let bgm_id = mem.read_i32(self.addrs.bgm_current_id).unwrap_or(0);
        let se_3d_active_count = mem.read_i32(self.addrs.se_3d_channel_number)?;
        let mut se_3d_channels = Vec::new();
        for slot in 0..SE_3D_SLOTS {
            let base = self
                .addrs
                .se_3d_channel_data
                .wrapping_add((slot as u32) * SE_3D_STRIDE);
            let se_id = mem.read_i32(base)?;
            if se_id != 0 {
                let pos_mm = mem.read_f32_array::<3>(base.wrapping_add(0x0C))?;
                let volume_param = mem.read_f32(base.wrapping_add(0x1C))?;
                se_3d_channels.push(RetailSe3dChannel {
                    slot: slot as u8,
                    se_id,
                    pos_mm,
                    volume_param,
                });
            }
        }

        let mut se_2d_channels = Vec::new();
        for slot in 0..SE_2D_SLOTS {
            let base = self
                .addrs
                .se_2d_manage_data
                .wrapping_add((slot as u32) * SE_2D_STRIDE);
            let se_id = mem.read_i32(base)?;
            if se_id != 0 {
                let timer_param = mem.read_f32(base.wrapping_add(0x20))?;
                se_2d_channels.push(RetailSe2dChannel {
                    slot: slot as u8,
                    se_id,
                    timer_param,
                });
            }
        }

        Ok(RetailAudioSnapshot {
            bgm_id,
            se_3d_active_count,
            se_3d_channels,
            se_2d_channels,
        })
    }

    /// Read the full `GameFlagBitfield` (`ev_flag`, 1024 bytes = 8192 bits, `0x01F7A9E0`).
    pub fn poll_game_flags<M: MemoryReader>(&self, mem: &M) -> Result<[u8; GAME_FLAG_BYTES]> {
        let mut buf = [0u8; GAME_FLAG_BYTES];
        mem.read_bytes(self.addrs.game_flag_bitfield, &mut buf)?;
        Ok(buf)
    }

    /// Read the `ItemFlagBitfield` (32 bytes = 256 bits, `0x01F7A7E0`).
    pub fn poll_item_flags<M: MemoryReader>(&self, mem: &M) -> Result<[u8; ITEM_FLAG_BYTES]> {
        let mut buf = [0u8; ITEM_FLAG_BYTES];
        mem.read_bytes(self.addrs.item_flag_bitfield, &mut buf)?;
        Ok(buf)
    }

    /// Poll all active `Effect2` (`hh_class_manager`, `FUN_004cabb0`) instances across all 57
    /// classes by walking `effect2_hierarchy_heads[0..0x39]`.
    pub fn poll_effect2<M: MemoryReader>(&self, mem: &M) -> Result<Vec<RetailEffect2Instance>> {
        let init_va = self
            .addrs
            .effect2_object_group_info
            .wrapping_add(EFFECT2_GROUP_OFF_INITIALIZED);
        if mem.read_u32(init_va)? == 0 {
            return Ok(Vec::new());
        }

        let pool_base = self.addrs.effect2_instance_table;
        let pool_end =
            pool_base.saturating_add((EFFECT2_INSTANCE_MAX as u32) * EFFECT2_INSTANCE_STRIDE);

        let mut head_bytes = [0u8; EFFECT2_CLASS_COUNT * 4];
        mem.read_bytes(self.addrs.effect2_hierarchy_heads, &mut head_bytes)?;

        let mut visited = [false; EFFECT2_INSTANCE_MAX];
        let mut out = Vec::new();
        for class_idx in 0..EFFECT2_CLASS_COUNT {
            let mut cursor = u32::from_le_bytes([
                head_bytes[class_idx * 4],
                head_bytes[class_idx * 4 + 1],
                head_bytes[class_idx * 4 + 2],
                head_bytes[class_idx * 4 + 3],
            ]);
            while cursor >= pool_base
                && cursor < pool_end
                && (cursor - pool_base).is_multiple_of(EFFECT2_INSTANCE_STRIDE)
            {
                let slot = ((cursor - pool_base) / EFFECT2_INSTANCE_STRIDE) as usize;
                if visited[slot] {
                    break;
                }
                visited[slot] = true;

                let class_id = mem.read_u32(cursor.wrapping_add(EFFECT2_INST_OFF_CLASS_ID))?;
                let handle = mem.read_u32(cursor.wrapping_add(EFFECT2_INST_OFF_HANDLE))?;
                let pos_mm = mem.read_f32_array::<3>(cursor.wrapping_add(EFFECT2_INST_OFF_POS))?;
                let timer_s = mem.read_f32(cursor.wrapping_add(EFFECT2_INST_OFF_TIMER))?;
                let next = mem.read_u32(cursor.wrapping_add(EFFECT2_INST_OFF_NEXT))?;

                let class_name = if class_id < 48 {
                    effect2_class_name(class_id).to_string()
                } else {
                    format!("Class_{class_id:02}")
                };
                out.push(RetailEffect2Instance {
                    class_id,
                    class_name,
                    handle,
                    pos_mm,
                    timer_s,
                });
                cursor = next;
            }
        }
        Ok(out)
    }

    /// Return the current active player `SubCharacter` virtual address if valid.
    pub fn read_player_va<M: MemoryReader>(&self, mem: &M) -> Result<Option<u32>> {
        let va = mem.read_u32(self.addrs.player_ptr)?;
        Ok(self.is_valid_subchar_va(va).then_some(va))
    }

    /// Return the `SubCharacter` pool virtual address for a given slot index (`0..32`).
    pub fn subchar_slot_va(&self, slot: i32) -> Option<u32> {
        if (0..SUBCHAR_POOL_SLOTS as i32).contains(&slot) {
            Some(
                self.addrs
                    .subchar_pool_base
                    .wrapping_add((slot as u32) * SUBCHAR_STRIDE),
            )
        } else {
            None
        }
    }

    fn is_valid_subchar_va(&self, va: u32) -> bool {
        let base = self.addrs.subchar_pool_base;
        let end = base.saturating_add((SUBCHAR_POOL_SLOTS as u32) * SUBCHAR_STRIDE);
        va >= base && va < end && (va - base).is_multiple_of(SUBCHAR_STRIDE)
    }

    fn read_active_actors<M: MemoryReader>(&self, mem: &M) -> Result<Vec<RetailActorSnapshot>> {
        let mut actors = Vec::new();
        let mut cursor = mem.read_u32(self.addrs.subchar_active_head)?;
        let mut visited = [false; SUBCHAR_POOL_SLOTS];

        while self.is_valid_subchar_va(cursor) {
            let slot = ((cursor - self.addrs.subchar_pool_base) / SUBCHAR_STRIDE) as usize;
            if visited[slot] {
                break;
            }
            visited[slot] = true;
            actors.push(read_subchar(mem, cursor)?);
            cursor = mem.read_u32(cursor.wrapping_add(SUBCHAR_OFF_NEXT))?;
        }
        Ok(actors)
    }
}

fn read_subchar<M: MemoryReader>(mem: &M, base_va: u32) -> Result<RetailActorSnapshot> {
    let index = mem.read_i32(base_va.wrapping_add(SUBCHAR_OFF_INDEX))?;
    let status = mem.read_u32(base_va.wrapping_add(SUBCHAR_OFF_STATUS))?;
    let kind = mem.read_i16(base_va.wrapping_add(SUBCHAR_OFF_KIND))?;
    let pos_mm = mem.read_f32_array::<3>(base_va.wrapping_add(SUBCHAR_OFF_POS))?;
    let yaw_rad = mem.read_f32(base_va.wrapping_add(SUBCHAR_OFF_ROT + 4))?;
    let pending_damage = mem.read_f32(base_va.wrapping_add(SUBCHAR_OFF_DAMAGE))?;
    let hp = mem.read_f32(base_va.wrapping_add(SUBCHAR_OFF_HP))?;

    let (anim_clip_id, anim_frame_abs, anim_frame_rel) = read_subchar_anim(mem, base_va);

    Ok(RetailActorSnapshot {
        index,
        status,
        kind,
        pos_mm,
        yaw_rad,
        hp,
        pending_damage,
        anim_clip_id,
        anim_frame_abs,
        anim_frame_rel,
    })
}

/// Read base-layer skeletal animation clip ID and absolute/relative `.anm` frame from
/// `SubCharacter + 0x220` (`FUN_00539360`, `FUN_00539480`, `FUN_005394f0`).
fn read_subchar_anim<M: MemoryReader>(mem: &M, base_va: u32) -> (i16, f32, f32) {
    let frame_q12 = mem
        .read_u32(base_va.wrapping_add(SUBCHAR_OFF_ANIM_FRAME_Q12))
        .unwrap_or(0);
    let keyframe_a = mem
        .read_u16(base_va.wrapping_add(SUBCHAR_OFF_ANIM_KEYFRAME_A))
        .unwrap_or(0);
    let trans_state = mem
        .read_u8(base_va.wrapping_add(SUBCHAR_OFF_ANIM_TRANSITION_STATE))
        .unwrap_or(0);
    let table_ptr_off = if trans_state == 0x0A {
        SUBCHAR_OFF_ANIM_PREV_TABLE_PTR
    } else {
        SUBCHAR_OFF_ANIM_TABLE_PTR
    };
    let table_ptr = mem
        .read_u32(base_va.wrapping_add(table_ptr_off))
        .unwrap_or(0);

    let frac = (frame_q12 & 0x0FFF) as f32 / 4096.0;
    let abs_frame = f32::from(keyframe_a) + frac;

    if table_ptr < 0x0040_0000 {
        return (0, abs_frame, 0.0);
    }
    let clip_id = mem
        .read_i16(table_ptr.wrapping_add(ANIME_TABLE_OFF_ID))
        .unwrap_or(0);
    let start_frame = mem
        .read_u16(table_ptr.wrapping_add(ANIME_TABLE_OFF_START_FRAME))
        .unwrap_or(0);
    let rel_frame = (f32::from(keyframe_a) - f32::from(start_frame)).max(0.0) + frac;
    (clip_id, abs_frame, rel_frame)
}
