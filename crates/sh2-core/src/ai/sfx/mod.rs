//! Modular 1:1 PS2/PC enemy spatial SFX subsystem (`enSoundCall` `0x00146cb0`,
//! `enSoundCall3D` `0x00146ce0`, `enSoundStop` `0x00146d10`, `enCheckWater` `0x00141ed0`,
//! `enExecTask` `0x001413f0` 3D priority bit `0x1000`).
//!
//! Covers all 12 retail enemy species without bloating individual creature FSM modules.

mod ambient;
mod footsteps;
mod water;

#[cfg(test)]
mod tests;

pub use ambient::SE_INSECT_BUZZ;
pub use footsteps::SE_RED_KNIFE_CLANG;
pub use water::{en_check_water, en_water_threshold_y_mm, SE_ENEMY_WATER_STEP};

use glam::Vec3;

use crate::ai::active_enemy::ActiveEnemy;
use crate::ai::creatures::insects::InsectState;
use crate::ai::enemy_actor::EnemyActor;

/// Maximum number of nearest active enemies granted the 3D sound priority flag (`0x1000`) per
/// tick (`enExecTask` `SLUS_202.28` `0x001413f0` / `sh2pc.exe` `FUN_004a5b00` `0x004a5b00`:
/// `DAT_01f7ce1c = 2`).
pub const EN_MAX_3D_SOUND_PRIORITY: usize = 2;

/// Dispatch operation for a spatialized [`EnemySfxEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnemySfxKind {
    /// One-shot or start call (`enSoundCall` `0x00146cb0` / `enSoundCall3D` `0x00146ce0`).
    Call,
    /// Live positional update (`SeCallPosChange` `0x001926e0` / `sh2pc.exe` `FUN_005169f0`).
    PosChange,
    /// Stop an active sound ID (`enSoundStop` `0x00146d10` / `sh2pc.exe` `thunk_FUN_00514d70`).
    Stop,
}

/// Spatialized enemy sound event drained per 60 Hz tick and routed through
/// `sh2-audio::SePoolManager` (`call_pos` / `call_pos_change` / `stop`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnemySfxEvent {
    /// Retail `sddata.bin` sound effect ID.
    pub se_id: u32,
    /// World-space emitter position in PS2 mm.
    pub pos_mm: [f32; 3],
    /// Linear base volume (`0.0..=1.0`).
    pub volume: f32,
    /// `true` for `enSoundCall3D` (`flags = 1`, `SE_FLAG_PRIO_1`); `false` for `enSoundCall` (`flags = 0`).
    pub is_3d: bool,
    /// Dispatch kind (`Call`, `PosChange`, or `Stop`).
    pub kind: EnemySfxKind,
}

impl EnemySfxEvent {
    /// Creates an [`EnemySfxKind::Call`] event at `pos_mm`.
    #[inline]
    pub const fn call(se_id: u32, pos_mm: [f32; 3], volume: f32, is_3d: bool) -> Self {
        Self {
            se_id,
            pos_mm,
            volume,
            is_3d,
            kind: EnemySfxKind::Call,
        }
    }

    /// Creates an [`EnemySfxKind::PosChange`] event at `pos_mm`.
    #[inline]
    pub const fn pos_change(se_id: u32, pos_mm: [f32; 3], volume: f32) -> Self {
        Self {
            se_id,
            pos_mm,
            volume,
            is_3d: false,
            kind: EnemySfxKind::PosChange,
        }
    }

    /// Creates an [`EnemySfxKind::Stop`] event for `se_id`.
    #[inline]
    pub const fn stop(se_id: u32) -> Self {
        Self {
            se_id,
            pos_mm: [0.0; 3],
            volume: 0.0,
            is_3d: false,
            kind: EnemySfxKind::Stop,
        }
    }
}

/// Per-enemy persistent sound timing & edge-detection state (mirrors `enLocalWork` sound fields
/// across `en_mkn.c`, `en_tyu.c`, `en_scu.c`, `en_nse.c`, `en_pap.c`, `en_arm.c`, `en_red.c`,
/// `en_oni.c`, `en_ike.c`, `en_edb.c`, `en_bos.c`, and `en_insect.c`).
#[derive(Debug, Clone, Default)]
pub struct EnemySoundState {
    /// Previous tick clip-relative integer frame index (30 Hz `.anm` frame offset).
    pub prev_clip_frame: Option<u32>,
    /// Start frame of the clip observed on the previous tick (detects clip switches).
    pub prev_clip_start: u32,
    /// Previous tick `is_clip_finished()` state (for `enARMAnimeExec` end-of-step trigger).
    pub prev_clip_finished: bool,
    /// Previous tick FSM state discriminant (for one-shot vocal/swing entry triggers).
    pub prev_state_id: Option<u8>,
    /// Frame counter for `en*SoundLife` (`work+0x98`, fires after `>= 300` frames).
    pub life_ticks: i32,
    /// Countdown timer in 60 Hz ticks for `en*SoundSigns` / `enTYUSoundMove` / `enSCUSoundCrawl`.
    pub signs_timer_ticks: f32,
    /// Countdown timer in 60 Hz ticks for Flesh Lips grapple choke vocal (`0x78 = 120`).
    pub choke_timer_ticks: f32,
    /// Last randomly selected variant index (prevents back-to-back repeats).
    pub last_variant: i8,
    /// Mandarin distant footstep divider (`work+0xca` / PC `+0xd2`, fires every 4th step when `>= 5000 mm`).
    pub mandarin_step_skip: u8,
    /// Eddie reload shell-insert sound count (`work+0xbc`, max `6`).
    pub eddie_reload_count: u8,
    /// One-shot latch for Pyramid Head wall/floor clang (`0x3eeb`).
    pub red_clang_fired: bool,
    /// One-shot latch for Eddie death sound sequence (`Stop(0x471b..=0x471e)` + `Call(0x471f)`).
    pub edb_death_sfx_fired: bool,
    /// One-shot latch for Mannequin `Fall` / `Fall2` landing thud (`0x9d23` / `0x9d2e`).
    pub mkn_fall_land_sfx_fired: bool,
    /// Previous tick `Fall`/`Fall2` sub_state for landing edge detection (`1 -> 2`).
    pub mkn_prev_sub_state: u8,
    /// Previous tick `InsectState` for `0x49b2` start / pos_change / stop transitions.
    pub ins_last_state: Option<InsectState>,
    /// True while this insect instance owns an active `0x49b2` buzz loop.
    pub ins_loop_active: bool,
}

/// Assigns the 3D sound priority bit (`0x1000`) to the [`EN_MAX_3D_SOUND_PRIORITY`] (`2`) nearest
/// active non-sleeping enemies to `player_pos` (`enExecTask` `SLUS_202.28` `0x001413f0` /
/// `sh2pc.exe` `DAT_01f7ce1c = 2` at `0x004a5b00`).
///
/// Uses a fixed stack array so the 60 Hz hot path stays strictly zero-allocation.
pub fn assign_3d_sound_priority(enemies: &mut [EnemyActor], player_pos: Vec3) {
    let mut top = [(f32::INFINITY, usize::MAX); EN_MAX_3D_SOUND_PRIORITY];
    let mut count = 0usize;
    for (idx, enemy) in enemies.iter_mut().enumerate() {
        enemy.is_3d_sound_priority = false;
        if enemy.is_sleeping {
            continue;
        }
        let dist_sq = (enemy.position() - player_pos).length_squared();
        if count < EN_MAX_3D_SOUND_PRIORITY {
            top[count] = (dist_sq, idx);
            count += 1;
            let mut j = count - 1;
            while j > 0 && top[j].0 < top[j - 1].0 {
                top.swap(j, j - 1);
                j -= 1;
            }
        } else if dist_sq < top[EN_MAX_3D_SOUND_PRIORITY - 1].0 {
            top[EN_MAX_3D_SOUND_PRIORITY - 1] = (dist_sq, idx);
            let mut j = EN_MAX_3D_SOUND_PRIORITY - 1;
            while j > 0 && top[j].0 < top[j - 1].0 {
                top.swap(j, j - 1);
                j -= 1;
            }
        }
    }
    for &(_, idx) in &top[..count] {
        enemies[idx].is_3d_sound_priority = true;
    }
}

/// Per-enemy 60 Hz SFX evaluation invoked after FSM update, collision resolution, and animation tick.
#[allow(clippy::too_many_arguments)]
pub fn step_enemy_sfx(
    enemy: &mut EnemyActor,
    stage_id: u16,
    player_pos: Vec3,
    special_room_mute: bool,
    is_insect_sound_owner: bool,
    collision: Option<&crate::collision::CollisionWorld>,
    rng_state: &mut u32,
    dt: f32,
    out: &mut Vec<EnemySfxEvent>,
) {
    let pos = enemy.position();
    let dist_to_player = (pos - player_pos).length();
    let is_3d_prio = enemy.is_3d_sound_priority;
    let is_dead = enemy.is_dead();
    let is_grappling = enemy.is_grappling_player;
    let playback_rate = enemy.anim().playback_rate_scale();
    let clip = enemy.anim().current_clip();
    let abs_frame = enemy.anim().current_frame_index();
    let clip_frame = abs_frame.saturating_sub(clip.start_frame);
    let clip_finished = enemy.anim().is_clip_finished();
    let pos_arr = pos.to_array();

    // Drain Mannequin scripted wake SFX (`enMKNCtrlMannequin2` `0x00153e40`: `0x30d9..=0x30dc`).
    if let ActiveEnemy::Mannequin(mkn) = &mut enemy.controller {
        if let Some(wake_se) = mkn.pending_wake_sfx.take() {
            out.push(EnemySfxEvent::call(wake_se, pos_arr, 1.0, false));
        }
    }

    let prev_clip_frame = if enemy.sound.prev_clip_start == clip.start_frame {
        enemy.sound.prev_clip_frame
    } else {
        None
    };
    let prev_clip_finished =
        enemy.sound.prev_clip_start == clip.start_frame && enemy.sound.prev_clip_finished;

    let step_ctx = footsteps::FootstepCtx {
        stage_id,
        pos,
        dist_to_player,
        is_3d_prio,
        clip_start: clip.start_frame,
        prev_clip_frame,
        curr_clip_frame: clip_frame,
        prev_clip_finished,
        curr_clip_finished: clip_finished,
        playback_rate,
        world_bone_matrices: &enemy.world_bone_matrices,
        collision,
    };

    if !is_dead {
        footsteps::step_enemy_footsteps_and_actions(
            &enemy.controller,
            &mut enemy.sound,
            &step_ctx,
            rng_state,
            out,
        );
    } else if matches!(enemy.controller, ActiveEnemy::Eddie(_)) {
        // Eddie death sequence (`enEDBCtrlDamage` `0x0014b9e0` / `sh2pc 0x004b1970`):
        // fires once upon entering `EdbState::Dead`.
        footsteps::emit_eddie_death_once(&mut enemy.sound, pos_arr, out);
    }

    ambient::step_enemy_ambient_and_vocals(
        &enemy.controller,
        &mut enemy.sound,
        stage_id,
        pos,
        is_3d_prio,
        is_dead,
        is_grappling,
        special_room_mute,
        is_insect_sound_owner,
        rng_state,
        dt,
        out,
    );

    enemy.sound.prev_clip_frame = Some(clip_frame);
    enemy.sound.prev_clip_start = clip.start_frame;
    enemy.sound.prev_clip_finished = clip_finished;
}
