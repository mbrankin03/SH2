//! Typed snapshot poller reading verified `sh2pc.exe` structs from any `MemoryReader`.

use crate::process::MemoryReader;
use crate::schema::{
    RetailActorSnapshot, RetailAudioSnapshot, RetailCameraSnapshot, RetailFogSnapshot,
    RetailFrameSnapshot, RetailSe2dChannel, RetailSe3dChannel,
};
use crate::signatures::{
    ResolvedAddresses, SE_2D_SLOTS, SE_2D_STRIDE, SE_3D_SLOTS, SE_3D_STRIDE, SUBCHAR_OFF_DAMAGE,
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
        let fog = RetailFogSnapshot {
            near: mem.read_f32(a.fog_near)?,
            far: mem.read_f32(a.fog_far)?,
            active_rgb: mem.read_u32(a.new_env_fog_rgb)?,
            base_rgb: mem.read_u32(a.original_env_fog_rgb)?,
            speed: mem.read_f32(a.fog_speed)?,
        };
        let audio = self.read_audio(mem)?;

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
        })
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

    fn read_audio<M: MemoryReader>(&self, mem: &M) -> Result<RetailAudioSnapshot> {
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
            se_3d_active_count,
            se_3d_channels,
            se_2d_channels,
        })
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

    Ok(RetailActorSnapshot {
        index,
        status,
        kind,
        pos_mm,
        yaw_rad,
        hp,
        pending_damage,
    })
}
