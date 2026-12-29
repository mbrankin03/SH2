//! Per-frame input & side-effect command types exchanged between `sh2-core::campaign` and the
//! thin `sh2-app` runtime shell (`AGENTS.md` §1).

use crate::combat::WeaponGrip;
use crate::events::engine::EventPositionalSound;
use crate::events::stagemdl::StageModelInstance;
use crate::events::stageparts::MapPartVisibilityFilter;
use crate::lighting::DrawEnvBgSpotlight;
use crate::world::{ActiveRoomPickup, TileStreamingPlan};

use super::boat_state::CampaignBoatRenderState;
use super::cutscene_handoff::{DramaDemoTrigger, FmvTrigger};
use super::npc_spawns::CampaignNpcSpawn;
use super::stage_loader::RoomLoadManifest;
use super::stage_props::CampaignStagePropSpawn;
use super::state::OverlayMenuKind;

/// Room-connect companion synchronization command (`MariaInitOnConnect` `SLUS_202.28` `0x00227e30`,
/// `ConnectCharaWorkAdminOut/In` `0x001cafe0`/`0x001cb8c0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MariaConnectSync {
    /// Spawn or teleport companion Maria `500.0 mm` from James along `james_yaw` when `flag(15)` is set.
    SpawnOrTeleport { james_pos: [f32; 3], james_yaw: f32 },
    /// Despawn companion Maria when `flag(15)` is cleared or during Born From a Wish.
    Despawn,
}

/// Scripted mid-room enemy spawn emitted by a stage `ev_prog` / post-demo hook (`CharaWorkCreate`
/// `SLUS_202.28` `Event/chara_admin.c` `0x001cc350` / `sh2pc.exe` `FUN_0048f810` & `FUN_0048f890`,
/// e.g. Stage 5 `ev_prog[3]` `0x0059d4e3` transient silhouette `id=0, sub_type=0x11` and
/// `ev_prog[5]` `0x0059d939` hostile First Lying Figure `id=4, sub_type=0x10`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScriptedEnemySpawn {
    /// Team Silent creature kind ID (`0x0200` Lying Figure, etc.).
    pub kind: i16,
    /// Per-stage enemy instance ID (replaces any existing enemy with the same ID).
    pub id: i16,
    /// World position `[x, y, z]` in PS2 millimeters.
    pub position_mm: [f32; 3],
    /// Exact facing yaw in radians.
    pub yaw_rad: f32,
    /// Retail `sub_type` (`*(i32*)(chara + 0x100)`, e.g. `0x10` for the first Lying Figure,
    /// `0x11` for the transient `cb05` blood-trail silhouette).
    pub sub_type: i16,
}

/// Scripted mid-room player damage & knockback emitted by a stage `ev_prog` (`shBattleSetDamage`
/// / retail PC `sh2pc.exe` `FUN_00545330` `0x00545330`, e.g. Stage 47 `ev_prog[2]` `0x00575580`:
/// `attack_kind = 0x3e`, `hp_ratio = 0.05f`, `knockback_mm = [0.0, 0.0, -250.0]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScriptedPlayerDamage {
    /// Retail attack kind ID (`*(u16*)(player + 0x114)`, e.g. `0x3e` for `ru21` fire wall).
    pub attack_kind: u8,
    /// Fraction of `player->max_hp` (`*(f32*)(player + 0x140)`) dealt as damage (`0.05` = 5%).
    pub hp_ratio: f32,
    /// World-space knockback offset `[x, y, z]` in PS2 millimeters (`*(vec4*)(player + 0x104)`).
    pub knockback_mm: [f32; 3],
}

/// Scripted mid-room enemy despawn emitted by a stage `ev_prog` (`shCharacter_Manage_Delete`
/// `SLUS_202.28` `Chacter/sh2_character_manage.c` `0x001c6610` / `sh2pc.exe` `FUN_0053a700`
/// `0x0053a700`, e.g. Stage 5 `ev_prog[3]` step `0x0d` `0x0059d69b`:
/// `FUN_0053a700(0, 0x200, 0)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptedEnemyDespawn {
    /// Team Silent creature kind ID (`*(i16*)(chara + 0x10)`, e.g. `0x0200` Lying Figure).
    pub kind: i16,
    /// Per-stage enemy instance ID (`*(i16*)(chara + 0x12)`, e.g. `0` for transient `ev_prog[3]` SCU).
    pub id: i16,
}

/// 3D / managed positional stage ambient or horror sound effect (`SeCallPos` `0x00192270` /
/// `sh2pc.exe` `0x00516e90`, `SePosMove` `0x00515910`, `SePosSet` `0x00515740`).
///
/// Uses full `u32` `se_id` so 3D stage cues `>= 0x8000` (e.g., `0x9c86`, `0x9c87`, `0x9c88`,
/// `0x9c70`, `0x9c73`) never truncate or sign-extend through `i16`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StagePositionalSound {
    /// Retail sound effect ID (`u32`, e.g., `0x9c88`, `0x4268`, `0x3e80`, `0x4682`, `0x3cf0`).
    pub se_id: u32,
    /// Optional world-space emitter position `[x, y, z]` in PS2 mm (`None` for `pos = NULL`
    /// `Se2dManager` slots such as Stage 38 Toluca Lake `0x3cf0`, which dynamically override
    /// position in `FUN_00516b90`).
    pub pos: Option<[f32; 3]>,
    /// Linear base volume in `[0.0, 1.0]`.
    pub volume: f32,
    /// PS2 `SeCallPos` flags (`1` = `SE_FLAG_PRIO_1`, `4` = `SE_FLAG_NO_DISTANCE`, `8` = `SE_FLAG_MANAGED_2D`).
    pub flags: u32,
}

/// Non-blocking in-gameplay ambient voice + 30 Hz subtitle stream command (`sh2pc.exe`
/// `FUN_004a02c0` `0x004a02c0` / `FUN_004a0300` `0x004a0300`, e.g. Stage 44 Room `0xba` `ru69`
/// James & Mary corridor conversation `0xead8` = `voice.afs[120]`, `0x005767e0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AmbientVoiceStream {
    /// `voice.afs` entry index (e.g. `120` for `0xead8`).
    pub voice_afs_index: usize,
    /// Original PS2/PC sound effect ID (e.g. `0xead8`).
    pub se_id: u32,
    /// Stage ID whose localized `.mes` table holds the subtitles (e.g. `44` -> `stage_hotel_1f_b_msg_<lang>.mes`).
    pub stage_id: u16,
    /// First `.mes` message ID (e.g. `17` = `0x11`).
    pub msg_start: u16,
    /// 30 Hz `(start_frame, end_frame)` subtitle window table (`sh2pc.exe` `0x008c8430`).
    pub subtitle_windows: &'static [(i16, i16)],
}

/// Per-frame gameplay & UI inputs supplied by the thin `sh2-app` shell to
/// [`CampaignOrchestrator::step`](super::CampaignOrchestrator::step).
#[derive(Debug, Clone, Default)]
pub struct CampaignTickInput {
    /// Action/interact button newly pressed this frame (`EventCheck` button triggers).
    pub action_pressed: bool,
    /// Cancel/skip button newly pressed this frame (skips FMV/DramaDemo or dismisses message).
    pub cancel_pressed: bool,
    /// Directional keys newly pressed this frame (`PROG_KEY_UP | PROG_KEY_DOWN | PROG_KEY_LEFT | PROG_KEY_RIGHT`)
    /// forwarded to interactive `StageProgramRunner` puzzles (e.g. Room 208 Grandfather Clock).
    pub prog_dir_down: u32,
    /// Directional keys currently held this frame (`PROG_KEY_UP | PROG_KEY_DOWN | PROG_KEY_LEFT | PROG_KEY_RIGHT`)
    /// forwarded to interactive `StageProgramRunner` puzzles (e.g. `step_clock_needles`).
    pub prog_dir_held: u32,
    /// Active dialog message dismissed by player.
    pub message_dismissed: bool,
    /// Player requested toggling an in-game overlay menu (`Map`, `Inventory`, `Options`, `Memo`, `Pause`).
    pub overlay_toggle: Option<OverlayMenuKind>,
    /// Set to `true` when the active `.dds` `DramaDemoPlayer` finished playing this frame.
    pub drama_demo_finished: bool,
    /// Current playback frame of the active `.dds` `DramaDemoPlayer` (`0x01f7a7b8`), used for
    /// mid-cutscene stage hooks such as `tenbou`'s `1400.0` BGM switch (`sh2pc.exe` `0x005a0936`).
    pub drama_demo_frame: Option<f32>,
    /// `true` when `DramaDemoPlayer::piston_fix.doorway_piston_culled` is latched during
    /// `CS_PS_ANGELA_BOSS_FINISH` (`demo_no == 68`, `PistonRoom.cpp:35..58`, `SH2-474`).
    pub retract_doorway_piston: bool,
    /// Active cutscene delta time in seconds for Stage 35 (`ps97` `cda.mdl` pistons), so walls
    /// keep animating during `CS_PS_ANGELA_BOSS_FINISH` while non-Stage-35 props stay frozen (`SH2-474`).
    pub drama_demo_dt_secs: Option<f32>,
    /// Set to `true` when the active `.bik` FMV finished playing this frame.
    pub fmv_finished: bool,
    /// Set to `true` when the player confirmed exit from `GameOver` or `EndingCredits`.
    pub confirm_terminal_exit: bool,
    /// Set to `true` while James's death collapse animation is still playing (`DAT_003c8410 == 1`,
    /// `CombatMode::Dying`), so `EventMain` (`0x001a7810`) locks input/menus and waits for
    /// `PlayerEventDeadAnimeFinish` (`0x00283820`, `DAT_003c8410 == 2`) before fading to Game Over.
    pub player_death_anim_in_progress: bool,
    /// Set to `true` once `GameOverScreen` (`GameoverMain` `0x001c4c70` / `draw_opd_wowk_main`
    /// `0x001c4de0`) reaches `GameOverPhase::Done` and should return to the Title Screen.
    pub gameover_finished: bool,
    /// Optional item ID actively used from inventory this frame (`used_item_id`).
    pub item_use_id: u8,
    /// Prefer SH2:EE `.cam` rail overrides (`false` in gameplay for strict 1:1 retail PC/PS2
    /// camera rail parity, `SH2-273`; defaults to `false`).
    pub prefer_sh2ee: bool,
    /// Enable SH2:EE world & event fixes (`FlashlightClockPush`, `ElevatorCursorColorFix`,
    /// `HospitalChase`, `CreatureVehicleSpawn`). `false` in strict 1:1 Vanilla PS2 mode.
    pub enable_sh2ee_world_fixes: bool,
    /// Optional distance in PS2 mm between James and Maria when Maria is accompanying
    /// (`flag 15`, `sh2pc.exe` `0x0048ed1e..0x0048ed8c` `EndingPointTracker::tick_maria_escort`).
    pub maria_distance_mm: Option<f32>,
    /// `true` when James bumped/shoved Maria on this tick (`0x0048ed72`).
    pub maria_bumped: bool,
    /// `true` when companion Maria died (`PlayerEventMariaDeadly` `SLUS_202.28` `0x00283880`,
    /// `Event/event.c:258`), triggering `GameOverFadeOut` + `SE_GAME_OVER` (`0x3f4`).
    pub maria_dead: bool,
    /// Currently playing stage ambient / horror SE IDs reported by `sh2-app` for `SeCheck`
    /// (`sh2pc.exe` `0x00515890`) queries in `ForestAmbientState` and `StageEventDispatcher`.
    pub active_stage_se_ids: Vec<u32>,
    /// `--dev` Skeleton Key playtest assist (`SH2-380`): bypasses locked progression door checks
    /// in `EventCheck` when `true`. Always `false` in normal Vanilla PS2 gameplay.
    pub dev_skeleton_key: bool,
}

/// Pure side-effect commands emitted by [`CampaignOrchestrator::step`](super::CampaignOrchestrator::step)
/// for the thin `sh2-app` shell to execute on GPU, audio, video, and UI subsystems.
#[derive(Debug, Clone, Default)]
pub struct CampaignEffects {
    /// When `Some`, the shell must load the room's `.map`, `.cld`, `.cam`, textures, and BGM bank,
    /// then call [`CampaignOrchestrator::notify_room_assets_loaded`](super::CampaignOrchestrator::notify_room_assets_loaded).
    pub load_room: Option<RoomLoadManifest>,
    /// When `Some`, the shell should launch a `.dds` real-time 3D cutscene session.
    pub start_drama_demo: Option<DramaDemoTrigger>,
    /// When `Some`, the shell should launch a `.bik` FMV playback session.
    pub start_fmv: Option<FmvTrigger>,
    /// When `Some(label)`, activate the PS2 footstep loading screen (`NowLoadingEnable` `0x00298fa0`).
    pub show_loading_screen: Option<String>,
    /// `true` when the PS2 footstep loading screen should be dismissed.
    pub hide_loading_screen: bool,
    /// Current screen black overlay alpha in `[0.0, 1.0]` (`0.0` = clear, `1.0` = black).
    pub fade_alpha: f32,
    /// Non-positional 2D sound effects to trigger (`shSdCall` / `SeCall`).
    pub sound_effects: Vec<u32>,
    /// Looping 2D ambient sound effects to start idempotently `(se_id, initial_volume)`
    /// (`EvSoundCallAfterLoad` `SeCallPos` with `pos = NULL`, `flags & 8 != 0`).
    pub looping_se_starts: Vec<(u32, f32)>,
    /// Live volume modulations `(se_id, volume)` for active looping 2D ambient SEs (`SeVolume` `0x00516d50`).
    pub looping_se_volumes: Vec<(u32, f32)>,
    /// Direct ADXT-gated looping 2D SE starts `(se_id, initial_volume)` (`SeCall` `0x00515580` +
    /// `ADXT_SetOutVol` `0x00514ca0` -> `0x0055cc60`, e.g. Room 208 clock `0x3E83`), bypassing
    /// `Se2dManager`'s 2.0s `duck_fade` & `SE_2D_SLEW_RATE_PER_SEC` ramp (`SH2-369`).
    pub adxt_looping_se_starts: Vec<(u32, f32)>,
    /// Instantaneous ADXT-gated looping 2D SE volume updates `(se_id, volume)` (`ADXT_SetOutVol`,
    /// `SH2-369`).
    pub adxt_looping_se_volumes: Vec<(u32, f32)>,
    /// Sound effect IDs to stop (`SeStop` `0x00193a80` / `0x00515f10`, e.g. `0x4268`, `0x9c86`).
    pub stop_sound_effects: Vec<u32>,
    /// 3D positional sound effects emitted by `EventEngine` (`SeCallPos`).
    pub positional_sounds: Vec<EventPositionalSound>,
    /// 3D / managed positional stage ambient & horror SE spawns (`u32` `se_id`).
    pub stage_positional_sounds: Vec<StagePositionalSound>,
    /// Live 3D / managed positional SE world-space position & volume updates (`SePosMove` / `SePosSet`).
    pub updated_positional_sounds: Vec<StagePositionalSound>,
    /// When `true`, fade out all active stage looping 2D and 3D ambient SEs (e.g. stage/room exit).
    pub stop_all_stage_ambient_se: bool,
    /// Stage ID for BGM manager synchronization whenever a stage load completes.
    pub bgm_stage_id: Option<u32>,
    /// Active `EvBgmControl` (`Stage_Data::bgm_control`) channel bitmask for the current stage
    /// and demo state (e.g. `stg_ovservation` `0x005a1390`: `0x04` -> `0x0e` during `tenbou`,
    /// `0`/`1` in gameplay).
    pub bgm_control_mask: Option<u32>,
    /// Outdoor `.map` multi-tile streaming plan (`LoadBgSync` `0x0020b240`) when outdoors.
    pub outdoor_plan: Option<TileStreamingPlan>,
    /// Common `.mes` message ID emitted by `EventMainStandard`.
    pub common_message: Option<u16>,
    /// Stage `.mes` message ID emitted by `EventMainStandard`.
    pub stage_message: Option<u16>,
    /// Dynamic `fontSetMes(0..=9, str)` (`SLUS_202.28` `0x001b9850`) variable slots for
    /// `0xFFE0..=0xFFE9` substitution in the active message.
    pub message_var_slots: [Option<String>; 10],
    /// `true` when the active dialog message should be cleared.
    pub clear_message: bool,
    /// `true` when `GameOver` or `EndingCredits` completed and the app should return to Title.
    pub return_to_title: bool,
    /// Active 3D `Item_List` (`0x07xx`) room pickups for the current stage/room.
    pub active_room_pickups: Vec<ActiveRoomPickup>,
    /// Active live campaign NPCs (`EvRoomInit` `0x0048f810`, e.g. Angela `0x0107` in Stage 4).
    pub active_npcs: Vec<CampaignNpcSpawn>,
    /// Active stage `Model_List` (`Stage_Data::mdl_list`) 3D props (`ConnectCharaWorkAdminOut`
    /// `0x001cafe0` / `ConnectCharaWorkAdminIn` `0x001cb8c0`, e.g. Stage 4 `0x055d` `mal.mdl`
    /// stacked log pile, `0x0746` `x_wp_csaw.mdl` NG+ chainsaw, `0x0300`/`0x0303` cars).
    pub active_stage_props: Vec<CampaignStagePropSpawn>,
    /// Optional weapon grip to auto-equip on the active player combat controller
    /// (e.g. Stage 5 `ev_prog[5]` `0x0059d8c2`: `mov byte ptr [0x01f7a809], 0x0d` Wooden Plank).
    pub equip_weapon: Option<WeaponGrip>,
    /// Scripted enemy spawns/replacements to apply immediately into `AiSubsystem`
    /// (e.g. Stage 5 `ev_prog[3]` `0x0059d4e3` `FUN_0048f810(0x200, 0, ..., 0x11)` and
    /// `ev_prog[5]` `0x0059d939` `FUN_0048f890(0x200, 4, ..., 0x10)`).
    pub scripted_enemy_spawns: Vec<ScriptedEnemySpawn>,
    /// Scripted enemy despawns to apply immediately into `AiSubsystem`
    /// (`shCharacter_Manage_Delete` `0x001c6610` / `sh2pc.exe` `FUN_0053a700`, e.g. Stage 5
    /// `ev_prog[3]` step `0x0d` `0x0059d69b`: `FUN_0053a700(0, 0x200, 0)`).
    pub scripted_enemy_despawns: Vec<ScriptedEnemyDespawn>,
    /// Scripted player damage & knockback command (`FUN_00545330` `0x00545330`, e.g. Stage 47
    /// `ru21` `ev_prog[2]` `0x00575580` flame-wall hit).
    pub scripted_player_damage: Option<ScriptedPlayerDamage>,
    /// Unified per-frame `.map` sub-mesh visibility filter merged from `stageparts_tick`,
    /// Act 1 `door_overrides`, and `horror_triggers` `model_states` (`EvDispControlModelExec`
    /// `0x001ad5e0` / `sh2pc.exe` `0x004a2f60` / `SetDispOnOffMask` `0x005b4760`).
    pub map_visibility_filter: Option<MapPartVisibilityFilter>,
    /// Active animated stage-placed `.mdl` props (`stagemdl.c`: Hotel Music Box, Labyrinth Cube,
    /// Labyrinth Elevator Gate, Old Man Coin, Maria Resting S3) with per-bone transform overrides.
    pub active_stage_models: Vec<StageModelInstance>,
    /// Per-room world-space translation overrides (`FUN_0047d260`, e.g. `ps67..=ps69` elevator shaft).
    pub room_translations: Vec<crate::events::stagemdl::RoomTranslationOverride>,
    /// Active dynamic `DrawEnvData` background / fake spotlight (`sh2gde_CheckSpot_JmsOrBG`
    /// `0x00175700`, `sh2pc.exe` `0x0059bae0` Room 205 `ap30` glowing dress beam + permanent
    /// `ru05`/`ru09` spotlights `0x0047c910`).
    pub room_fake_spot: Option<DrawEnvBgSpotlight>,
    /// Room-connect Maria companion spawn/teleport/despawn command (`MariaInitOnConnect` `0x00227e30`).
    pub maria_connect_sync: Option<MariaConnectSync>,
    /// Active Stage 38 Toluca Lake rowboat render/lifecycle state (`sh2pc.exe` `0x0057e5d0`/`0x0057db50`/`0x0057dc70`).
    pub boat_state: Option<CampaignBoatRenderState>,
    /// World pickup sub-character ID (`item_to_chara[id]` at `sh2pc.exe` `0x0088fa58`) deleted by
    /// `EvSubItemGet` (`0x004a23a0`) / `EvSubItemGetAndAnim` (`0x004a2440`).
    pub deleted_item_model: Option<i32>,
    /// Scripted enemy wake command `(kind, arg)` emitted by `FUN_004a8be0(kind, arg)` (e.g.
    /// `Some((2, 1))` waking the dormant Room 205 Mannequin in Stage 7 #14 `0x0059b2f0`).
    pub enemy_wake_kind: Option<(u8, u8)>,
    /// Non-blocking ambient voice + 30 Hz subtitle stream to start (`FUN_004a02c0` `0x004a02c0`,
    /// e.g. Stage 44 Room `0xba` `ru69` James & Mary corridor monologue `voice.afs[120]`).
    pub ambient_voice_stream: Option<AmbientVoiceStream>,
    /// `true` when an active ambient voice stream should stop immediately (e.g. player exited
    /// Room `0xba` `ru69` early before completing the 2400-frame monologue).
    pub stop_ambient_voice: bool,
    /// `true` when gameplay simulation ticks (`SimulationCore::update`) are permitted this frame.
    pub allow_gameplay_sim: bool,
}
