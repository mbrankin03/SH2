# Silent Hill 2 Open Port — Repo-Wide 1:1 Binary Parity Audit (v2)

**Date:** 2026-11-26  
**Codebase Audited:** `/home/matthewb/dev/SH2` @ `c07f748` (post-PR #138; +69 PRs since `PARITY_AUDIT_2026-11-20.md`)  
**Ground-Truth Sources (`docs/decomp/`):**
- `SLUS_202.28` (Jul 13, 2001 PS2 Prototype, `docs/decomp/slus/`): 5,195 functions / 335 `.c` files
- `SLPM_123.45` (E3 2001 Trial PS2, `docs/decomp/slpm/`): 3,751 functions / 292 `.c` files
- `sh2pc.exe` (Retail PC Director's Cut x86 PE, `docs/decomp/sh2pc/`): 4,843 functions / 29 shards

---

## Executive Summary — Audit Delta Since 2026-11-20

The Nov 20–26 sprint (PRs #70–#138) resolved the vast majority of the foundational math, parser, table, and visual parity gaps from `PARITY_AUDIT_2026-11-20.md`. Core math primitives across `.cam`/`.cld`/`.cls`/`.kg`/`.mes`/`.dds`, `sh2_attack_list[72]`, `vw_calc.c` kinematics, `cl_main.c` wall/column resolution, `SeCallPosDistanceF`/`Direction`, `RadioNoise`, `ChizuSelect`/908 map markers, Memo overlays, Inventory widgets, and `OB_DrawEnvData` fog are now verified **1:1**.

This systematic audit uncovered **22 CRITICAL** and **21 HIGH** remaining discrepancies — mostly concentrated in **runtime pipeline wiring, matrix/handedness mismatches, inverted binary decoders, and stubbed campaign/AI loops**:

| # | Domain | Critical | High | Top Blockers |
|---|---|---:|---:|---|
| 1 | **Assets & Parsers** (`sh2-assets`) | 1 | 4 | `anm.rs` root track types `4`/`5` inverted; `decode_ps2_tex` doubles RGB; `parse_texture_container` ignores `ds`; `anm.rs` skips 10B axis-angle payload. |
| 2 | **Collision, Locomotion, Anim & Boat** | 1 | 3 | `head_tracking.rs` & `secondary_physics` corrupt row-major bone matrices & get overwritten by `evaluate_pose_into`; `Fall`/`WallF` map to `Idle`; `fall_velocity` never integrated; `CollisionWorld::merge` destroys outdoor 4×4 grids & `disable`. |
| 3 | **Combat, Weapons, Grapple & AI** | 3 | 3 | `EnemyActor::active_attack_id()` hardcodes wrong IDs (Mannequin->43, Creeper->44/18AP!) & discards boss attack IDs; Guard blocks 100% instead of 90% (10% chip); downed hitbox `2.25×` radius; LOS/pathfinding/tribe alerts & Hyper Spray `Confuse` unwired. |
| 4 | **Camera, Cutscenes & Widescreen** | 3 | 3 | `vcExecCamera` pipeline ordering broken (`FarWatch`/`SelfView`/`Boat` bypass kinematics); `ThroughDoorSession` teleports; Classic PS2 `camera_yaw` uses origin azimuth (`eye.x.atan2(eye.z)`); `.cam` `lim_sw` AABB-only & ignores Y/enemy flags. |
| 5 | **Events, Stages, Campaign & Endings** | 4 | 5 | `EventTriggerKind` (`0..=10`) & `EventResultKind` (`3..=6`) fabricated/swapped; 3D `Item_List` `pos_y`/bitfields corrupted across all 58 stages; `campaign/retail_events.rs` drops `UseItemArea`/`Always`/`consume_item`/`MovePlusProgram`; `ClearData` swaps Maria/In Water & Dog/UFO; `StageProgramRunner` ~90% stubbed. |
| 6 | **Rendering, Lighting, Fog, Shadows & Post** | 3 | 5 | Double-scaled dark-room ambient (`c19`/`c21`/`c22`/`char_global_ambient`); PCSS + `0.5×` `SpecularFix` + volumetric shadow pass default ON; water planar reflection backface-culls inside-out; demo point lights dropped in `VS[1..8]`; `screen_fog` 2× UV leak; water double-fogged. |
| 7 | **Audio, BGM, SFX & Pocket Radio** | 3 | 3 | `Mat4::look_at_rh` (`-Z` fwd) passed to `SeCallPosDirection` (`+Z` fwd `VbWvsMatrix`) -> front sounds pan `±140°`; `dispatch_se_pool_actions` collapses dual-distance attenuation & breaks 2D updates; Pocket Radio audio & Chainsaw SFX completely unwired; BGM double-ducked (`0.35 × 0.7`) during cutscenes. |
| 8 | **UI, Menus, Inventory, Map, Memo & Results** | 2 | 5 | 3-item Inventory combine impossible (Toluca Prison Hatch softlock); `UseKeyOrPuzzleItem` & `CombinedItems` broken in `sh2-app`; 10-Star Results shows cumulative bitmask & breaks `(+2)`; Title `LOAD` bypasses `SaveLoadScreen`; `look_hp` scanlines shifted 16px up. |

---

## Domain 1: Assets & Binary Parsers (`crates/sh2-assets/src/formats/`)

### Verified 1:1
- **`cam/`**: 128B `_VC_ROAD_DATA`, `vcConvertCamFile` (`0x001a6c20`) sentinels, oriented `RoadArea` transforms (`vcTransRotRoadArea`/`vcRotTransRoadArea`).
- **`cld.rs`**: 372B `_CL_CLDHEADER`, 80B planes, 48B columns, `clCalcPlaneEquation` (`0x00131590`).
- **`cls.rs`**: `0x29843918`/`0x29853918`, Q4.12 `Calc1` (`0x00125920`).
- **`kg.rs`**: 96B part header, Q15 normals, strip-type `3|4|10` termination (`0x001a0920`, `0x0018c130`).
- **`mes.rs`**: `u16` offset table, `0x8000` byte-packed switch, `0xFF` opcodes (`fontPrintStrMain` `0x001b4a10`).
- **`demo.rs` + `demo/evaluator.rs`**: `"dds\0"`, `dds_f16_to_f32`, key/camera/light/character evaluators, `DEMO_SCR_Z_SCALE = 1.14702`.
- **`map.rs`**, **`mdls.rs`**, **`sound.rs`**, **`enemy_rig.rs`**: Core retail PC `.map` (`0x20010510`), `.mdl` (`0x30`/`0x48` strides, morph clusters), `.sdb`/`SOUND.DAT`/`AFS`/RIFF `smpl`, and all 12 `Enemy_List` rigs.

### Discrepancies

| Sev | Location | Rust Behavior | Binary Ground Truth |
|---|---|---|---|
| **CRITICAL** | `formats/anm.rs:386-403` | Root track `t == 4` reads `3×f32`; `t == 5` reads `3×f16`. | **Inverted:** `SLUS_202.28` `shExec` (`0x001002c0`, `Chacter/anime.c:273-344`) & `sh2pc.exe` `FUN_0054fdc0` (`0x0054fdc0`): Case 4 reads `3×f16` (`GetSF`), Case 5 reads `3×f32`. |
| **HIGH** | `formats/texture/container.rs:173-194` | Advances cursor by computed `exp` instead of declared `ds`; ignores per-sprite `w`/`h`. | Sprite headers (`0x19990901`) declare `w, h` at `+8, +10` and byte length `ds` at `+16`; advancing by `exp` desynchronizes padded/mipped containers. |
| **HIGH** | `formats/texture/cutaway.rs:375-419` | `decode_ps2_tex` doubles R, G, B, and A (`* 2`). | PS2 GS only uses `0..=0x80` for **Alpha**; RGB channels are `0..=255` (doubling clips `> 127` to `255`). |
| **HIGH** | `formats/map.rs:293-308` | Skips `MapMaterial::color` (`c26`) on textured `mode 1/2/6` materials. | `sh2pc.exe` `FUN_005b4940` (`0x005b4940`) uploads `c26` unconditionally; `VS[5]`/`VS[7]` multiply lit diffuse by `c26` and double (`add oD0.xyz, r3, r3`). |
| **HIGH** | `formats/sound.rs:711-776` | Fabricated `SDM1`/`SDB1` parser with 32B doc vs 28B code mismatch. | Neither binary has `SDM1`/`SDB1` (real PS2 `.sdb` is 64B `_SOUND_DATA`; SFX is `IECSsreV`). |
| **MEDIUM** | `formats/map.rs:615-618` | Clamps `index_mult.max(3)` / `.max(1)`. | `sh2pc.exe` `FUN_005b4940:2256-2261` multiplies `index_mult * strip_len` directly. |
| **MEDIUM** | `formats/map.rs:903-940` | `parse_textures_subfile` overwrites `map.textures[tex_id]` when `sprite_count > 1`. | Multi-sprite/mip blocks overwrite earlier sprites. |
| **MEDIUM** | `formats/mdls.rs:954-971` | Ignores `ctex.is_compressed`; always invokes `decode_dxt`. | Fails on uncompressed `BGRA8` (`fmt == 0x20`) embedded textures. |
| **MEDIUM** | `formats/sound.rs:212` | SPU2 ADPCM clamps `shift > 12` to `12`. | PS2 SPU2 hardware maps `shift > 12` to `9`. |
| **LOW** | `formats/cls.rs:6`, `demo.rs:5-8`, `kg.rs:233`, `demo/evaluator.rs:110-121` | Off-by-offset doc comments (`cls.rs`/`demo.rs`), `u32` vs `u16` `part_count` in `kg.rs`, non-zero `DemoKeyframeState::default()` vs `shQzero`. | Verify against `clani.c`, `demoview.c`, `sh2shd_outdoor.c`. |

### Omitted Fields & Uncited Constants
- **`anm.rs`:** Skips 10-byte axis-angle payload (`3×i16` Q15 axis + `i16` Q12 angle delta) in track types `3..=6` (`anm.rs:377,387,445`), discards nibble bit 3 (`uVar4 & 8`, `:327`), and skips track type `6` `next_trans` (`:422-439`). Also contains stride-guessing list (`:271`) and `(k1-k0) <= 6` hold heuristic (`:490`).
- **`map.rs` / `mdls.rs` / `kg.rs` / `mes.rs`:** Skips mesh/decal 32B culling bounds (`map.rs:565,654`), `pcms_ofs` pair matrices (`mdls.rs:372`), `end_ctrl` wait/auto-advance bits (`0x1000`/`0x2000`/`0x3000`, `mes.rs:180,240`), and `MAP_UV_CLAMP_EPSILON = 0.005` (`map.rs:354`).

---

## Domain 2: Collision, Locomotion, Animation & Boat (`sh2-core/{collision,locomotion,animation,boat,secondary_physics}`)

### Verified 1:1
- **Collision:** `SpatialGrid::query_move_cells_array`, `cl_check_column_to_wall_hit`, `cl_check_column_to_bg_column_hit`, all 5 passes of `cl_make_wall_hit_collect_vector` (`89°/75°/2°/90°/120°`), `cl_collect_chara_all` 5-iter loop + `CL_WEIGHT_DIFF_TABLE`, `PlayerColumnState` (`175/150` mm, `+25` fwd, `[-50..-850]`), `clCheckHitEyes*` `Thru` masks, `PlayerSetHeight` + `shAtan2(dz, dx)`, `PlayerCheckSideLine`/`FootLine`.
- **Locomotion & Animation:** Speeds, water scalars (`0.65×`/`1.3×`), Great Knife `*_nata` tables, Aim+Run, `WallF`, `Fall`, `cos²` slope scaling, Ampoule stamina, `JamesBasicClips`/`MariaLocomotionClips` Q12 speeds & Mode 2/4/10 blends.
- **Boat:** `LakeWaveSystem`, `WaterGridSim`, `BoatCheckKeyInput`, `BoatCheckControl`, `BoatCheckRollEnergy`, `BoatCheckAnimeSpeed`, `BoatPlayerCheckControl`.
- **`native-upgrade` Gating:** `enable_foot_ik`, `enable_secondary_physics`, and `enable_analog_trigger_rowing` all default `false` and are properly gated in Options & Vanilla PS2 mode.

### Discrepancies

| Sev | Location | Rust Behavior | Binary Ground Truth |
|---|---|---|---|
| **CRITICAL** | `animation/head_tracking.rs:284-292`, `secondary_physics/mod.rs:289-291`, `sh2-app/.../skinning.rs:202-227` | Loads **row-major** `sh2-assets` bone matrices with `Mat4::from_cols_array_2d` (transposing rotation + rotating local translation), AND runs before `evaluate_pose_into` which overwrites `loc[0..3][0..3]`. | `SLUS_202.28` `PlayerCheckNeckAngle` (`0x00108e10`, `Chacter/m3_play.c`) composes additive neck/head angles on top of evaluated keyframed rotations without corrupting translation. |
| **HIGH** | `animation/gait_sync.rs:228-230` | Maps `LocomotionState::WallF \| Fall => clips.idle`. | `lower_fall` (`0x0021f5c0`) plays `FALL` (`Clip 112`); `lower_wall_f_3d` (`0x0011a170`) plays wall-recoil clip (looping `Idle` breaks `lower_anim_finished` exit). |
| **HIGH** | `locomotion/mod.rs:500`, `collision/probes.rs:176-189` | `fall_velocity` is accumulated in `PlayerSetHeight`, but `locomotion/mod.rs:500` hardcodes `delta_position.y = 0.0`. | `PlayerUpdatePosition3D` (`0x0011c340`, `m3_play_3d.c:3038-3044`) integrates `fall_velocity * 500.0` into Y position. |
| **HIGH** | `collision/controller.rs:278-308` | `CollisionWorld::merge` merges `.cld` arrays into a single `origin=[0,0]`, `disable=0`, empty-grid `CldFile`, destroying outdoor 4×4 grids and re-enabling disabled blocks. | `clGetHitSectListMOVEOutDoor` (`0x00138bc0`) iterates each `.cld` independently with its own `disable` (`+0x1c`), `(sx, sz)`, and 4×4 `b0ofs..clofs`. |
| **MEDIUM** | `collision/controller.rs:756-759` | `frame_init` only clears `extra_walls`; does not reset `dynamic_walls`, `dynamic_floors`, or `characters`. | `clFrameInitCollisionData` (`0x00132120`) double-buffers and zeroes all per-frame lists. |
| **MEDIUM** | `collision/controller.rs:806-878` | Runs BG pushback separately before `cl_collect_chara_all`, passing `move_vec = ZERO`, `chara_type = 1`, `post_flag_timer = 0`. | `clCollectCharaALL` (`0x00132e20`) integrates `move_vec` inside the 5-iter loop with per-actor `chara_type` & freefall `post_flag_timer`. |
| **MEDIUM** | `animation/tables.rs:83-86` | `AIM` (`200..=230`) & `ATTACK` (`231..=270`) overlap `QUICK_TURN_LEFT` & `FALL`. | Weapon animations live in `jms_wp*.anm`, not `jms_basic1.anm`. |
| **LOW** | `collision/solver.rs:213-216`, `boat/wave.rs:163-168`, `boat/physics.rs:190-231`, `collision/character.rs:53,63` | Redundant Z AABB check; `LakeWaveSystem` skips `newest_wave`; 60 Hz boat decay (PC parity, 2× PS2); weapon 8 comment mislabel. | Minor / verify `sh2pc.exe` `0x0052f110`. |

### Omitted Functions & Uncited Constants
- **Omitted:** `clGetHitSectListVECHIT` (`0x00138170`) ray cell-culling; `clPermitColumnExpansion` (`0x0013a750`); `PlayerSearchVIewButtonCheck` manual neck look; `PlayerCheckBothArmsAngle` (`0x00109260`).
- **Uncited:** `CollisionConfig::default().max_step_down = 350.0` (`controller.rs:177`); `AIM`/`ATTACK` placeholder frame ranges (`tables.rs:84,86`).

---

## Domain 3: Combat, Weapons, Grapple & Enemy/Boss/NPC AI (`sh2-core/{combat,ai}`)

### Verified 1:1
- **`sh2_attack_list[72]` (`combat/attack_list.rs`)**: **0 diffs** across all 72 entries vs `sh2pc.exe` (`0x00629000` / `0x006ec380`), including +6 BFW shift.
- **Weapon hitboxes, PS2 pressure (`0xC1`), targeting (`shBattleCheckTargetChara`), Grapple tables (`PS2_HUGGING_POS`, retail `PS2_HURIHODOKI_TIMER`, 6.0/1.5 DPS, 0 passive decay), `en_common.c` (`enSetHP`, `enReduceHP`, `enAddEnduranceDT`, `enCheckDamage`, `enSetHitBack`, `enSetSize`), Boss FSMs (`en_oni`, `en_edb`, `en_ike`, `en_pap`, `en_arm`, `en_bos`, `en_insect`/`en_fly`), and `enSetPath` (`0x00144ae0` + PC `0x004aadf0`)**.

### Discrepancies

| Sev | Location | Rust Behavior | Binary Ground Truth |
|---|---|---|---|
| **CRITICAL** | `ai/enemy_actor.rs:331-352` | `active_attack_id()` hardcodes wrong IDs (**Mannequin `43` [SCU crawl]**, **Creeper `44` [MKN 18 AP punch!]**, **RoomInsect `45`**) and discards `active_attack_id` on Twin PH (`56`), Flesh Lips (`61/62`), Mary (`66..69`), Abstract Daddy (`64`), Mandarin (`71`), Nurse (`47..49`). | Must return each creature's actual retail attack ID (`en_mkn.c` `44/45`, `en_tyu.c` `57`, boss `active_attack_id`). |
| **CRITICAL** | `combat/enemy_attack.rs:332-359`, `combat/arena.rs:475` | Guard sets `damage_ap = 0.0` (100% block) and passes `guard_triggered = guard_armed`, `player_can_guard = true`. | `SLUS_202.28` `Chacter/m3_play.c:1440-1448` (`PlayerChectGuardSuccess`): successful guard takes **10% chip damage** (`incoming * 0.1`) and checks Normal/Hard rising-edge trigger + `player_can_guard`. |
| **CRITICAL** | `ai/enemy_actor.rs:250-258`, `combat/hitboxes.rs:218-227` | `EnemySize::battle_radius(_, true)` multiplies radius `× 1.5`, then `CombatHitbox::new_downed()` multiplies `× 1.5` again (`2.25×` total) and shrinks height to `60 mm` (`200 × 0.3`). | `enSetHitColumn` (`0x001440c0`): single `1.5×` radius, `200 mm` downed height. |
| **HIGH** | `ai/mod.rs`, `ai/creatures/*.rs` | Every creature calls `evaluate_sensory()` (`&[]` walls) instead of `evaluate_sensory_with_los()`; `EnemyPathState::set_path`, `RoomForbiddenAreas`, and `tribe_bus.post/query_nearest` are never called by any creature. | Enemies currently see through `.cld` walls and never invoke pathfinding or tribe alerts despite primitives being ported. |
| **HIGH** | `ai/enemy_actor.rs:448-489` | `receive_hyper_spray_hit()` never transitions creatures into `Confuse`. | `en*CtrlConfuse` must trigger on Hyper Spray hits. |
| **HIGH** | `combat/enemy_attack.rs`, `ai/creatures/common.rs:351-398` | Missing instant-kill (`hp = -1.0`) for PH overhead chop (`shBattleDamageRevise` `0x001205a0`, retail `51`) and friendly-fire immunities (SCU vs `42`, Creeper vs `57`, `enCheckDamage` `0x001423a0`). | Required for 1:1 damage rules. |
| **MEDIUM** | `ai/maria.rs:117-121`, `combat/enemy_attack.rs:278`, `ai/creatures/common.rs` vs `ai/pathfinding/comm.rs` | Maria follow thresholds `3000/1600` vs `2000/1000` (`mar_main_close_to` `0x00224bd0`); Needle SFX hardcoded `0x2fdc` vs `0x2fdc/0x2fdd` (`0x00122d10`); duplicate sleep/tribe-comm code. | Align to decomp & deduplicate. |
| **LOW** | `combat/grapple/tables.rs:169-250` | `GrappleSpec.grab_range` (`450/530/600/400`) vs `sh2_attack_list.max_range` (`250/400/300/250`). | Align to `sh2_attack_list`. |

### Simplified Stubs & Uncited Constants
- **Simplified FSMs:** `creeper.rs` (103 LOC vs 61.5 KB `en_tyu.c`, insta-kills ignoring HP), `maria.rs` (372 LOC vs 63.5 KB `m3_maria_sub.c`), `nurse.rs` (single 1.1s attack vs 4-attack combo), and core `Wander`/`Precaution`/`Chase`/`Attack` synthetic timers in `lying_figure.rs` / `mannequin.rs`.
- **Uncited constants:** `combat/controller.rs` (`health_recovery_pool` `30.0*dt`, `invulnerability_timer = 1.0`, `muzzle_flash_timer = 0.06`, hardcoded `clip_length`), `combat/arena.rs` (static muzzle offsets instead of `shGetHumanAttackStartPos` bone sockets), `grapple/session.rs` (`flinch_timer = 0.5`, pushback `250.0`), and synthetic leash/twitch/turn timers in `nurse.rs`, `lying_figure.rs`, `mannequin.rs`, `maria.rs`.

---

## Domain 4: Camera, Cutscenes & Widescreen Rail (`sh2-core/{camera,event_camera,cutscene,modern_camera,widescreen_rail}`)

### Verified 1:1
- `_VC_WORK` / `_VC_CAM_MV_PARAM` / `_VC_WATCH_MV_PARAM` / `_VC_THROUGH_DOOR_CAM_PARAM` byte layouts; all `vw_calc.c` & `vc_main.c` kinematics functions; Chase, FixedAngle, Exclusion, LocusCircle, ThroughDoor (retail `-300/375/475/425`), `vcRetPrioStgEvnt`, `vcMakeFarWatchTgtPos` (retail boat `10200.0`), `vcCamMatNoise`; `DramaDemoMain` `0.9999` snap, stream `0x80`/`0x100` stall, Q12 letterbox.

### Discrepancies

| Sev | Location | Rust Behavior | Binary Ground Truth |
|---|---|---|---|
| **CRITICAL** | `camera/step.rs:55-63,222-359`, `camera/tick.rs:244-324` | `step.rs` hardcodes `self_view_rate=0, far_watch_rate=0, is_on_boat=false`; `tick.rs` computes FarWatch/SelfView **after** `vcRenewalCamMatAng` and overwrites `look` directly (instant snap, skips screen-bounds/forcible-angle clamp, never triggers `vcWarpForFixAngCam`). | `SLUS_202.28` `vcExecCamera` (`0x00195f90`, `vc_main.c:415-441`): evaluate `FarWatch`/`SelfView` **first**, pass into `vcGetUseWatchAndCamMvParam`, renew watch target **before** `vcRenewalCamMatAng`, compute `vcRetSmoothCamMvF` last. |
| **CRITICAL** | `camera/tick.rs:66-82` | `ThroughDoorSession` teleports `cam_pos = td_eye` and snaps `cam_mat_ang` with hardcoded `-450.0` Y offset. | `vcRetCurCamMvType` (`0x00196540`) routes `mv_type = 5` through `vcRenewalCamData` + `vcRenewalCamMatAng`. |
| **CRITICAL** | `modern_camera/sim_bridge.rs:106-112` | Classic PS2 rail computes `camera_yaw = eye.x.atan2(eye.z)` (world origin azimuth, not camera facing yaw!). | Breaks 2D/AnalogDirectional movement in Classic PS2 mode; must use `cam_mat_ang[1]` / `(target - eye)`. |
| **HIGH** | `camera/road_priority.rs:304-337`, `camera/tick.rs:89-127` | `signed_xz_dist_from_lim_sw` uses AABB bounds instead of `world_to_local_xz`; ignores `flags & 0x80` (`VC_RD_MARGE_ROAD_F`); hard-rejects Y-out-of-bounds instead of adding Y-excess; ignores `0x40`/`0x20` enemy flags in `tick.rs`. | `vcSetNearRoadAryByCharaPos` (`0x00197310`, `vc_main.c:998-1138`) + `vcGetXZSumDistFromLimArea` (`0x0019d980`). |
| **HIGH** | `camera/chase.rs:378-407` | `vcMakeNormalWatchTgtPos` omits Stage 1 (`x >= -20000`) `1.75×` scale and Toluca Lake boat override (`2550/5610` retail PC). | `vcMakeNormalWatchTgtPos` (`0x00198d80`, `vc_main.c:1962-1977`). |
| **HIGH** | `camera/kinematics.rs:342-378` | `vcGetUseWatchAndCamMvParam` omits `stage_id != 5` outdoor check. | `vc_main.c:3342,3357,3377`. |
| **MEDIUM** | `camera/{chase,mod,locus_door,tick,step}.rs`, `event_camera/script_kinematics.rs`, `cutscene/player/playback.rs` | `chara_top_y` split (`-925.0` vs `-937.5`) + `crouch_rate = 0.0`; `watch_tgt_ang_z` roll & 6-element matrix noise dropped (`up = (0,-1,0)`); `vcChangeProjectionValue` ramp omitted on gameplay road switch; `224.0` vs `256.0` FOV half-height; cutscene voice starts 1 tick early. | Unify to retail `sh2pc.exe` & `vc_main.c` / `demoview.c`. |

### `native-upgrade` Gating & Omissions
- **Gating Gap (MEDIUM):** `CameraCyclePreset` (`modern_camera/handoff.rs:79-89`) defaults to `AllThree` with no `ClassicOnly` variant, so pressing `R3` in `ClassicPs2` mode still cycles into OTS/FPS. `AspectRailConfig` defaults to authentic 4:3 but has no Options UI toggle. `DramaDemoPlayer::new(..., false)` defaults to `UltrawideHorPlusSmartCull` + `Auto` borders.
- **Omitted:** `vcMakeHeroHeadPos` (`0x0019e320`, bone 8 + `-150.0` Y); `vcChangeProjectionValue` in `step.rs`; `vcSetAllNpcDeadTimer`/`vcSetNearestEnemyDataInVC_WORK` wiring into `tick.rs`.

---

## Domain 5: Events, Stage Scripts, Puzzles, World Objects, Campaign & Endings (`sh2-core/{events,campaign,world,endings}`, `campaign_room`)

### Verified 1:1
- `ev_pos` 10-byte header & shape `0..=13` decoders; `EventCheckLookPoint` (`400mm`/`±30°`/`[-500,+100]` + `>=45000` bypass), `EventCheckLookLine`, `ItemCheckLookPoint` (`[-750,+100]`); `EventPositionSet` / `EventResultMovePosition`; `check_event_flag_conditions` & `event_exec_sub_flag_set`; all 23 `event_sub.c` + 2 `picture.c` coroutines; `FlagInit` puzzle RNG; `EvProgEndingJudge` & 10-Star ranking; `world/` cockroach/elevator/pushable SH2:EE logic.

### Discrepancies

| Sev | Location | Rust Behavior | Binary Ground Truth |
|---|---|---|---|
| **CRITICAL** | `types/event/enums.rs:7-50`, `events/triggers/mod.rs:181-358`, `events/engine/mod.rs:269-275` | `EventTriggerKind` (`(cond>>28)&0xf`) is fabricated (`0=TouchContinuous..10=MapDisabled`) with invented edge latches and priority weights; item consume restricted to `6\|8`. | `EventCheck` (`0x001a7ed0` / `0x0048e070`): `0/1`=Uncond, `2`=Action+Look/In, `3`=PassiveLook, `4`=PassiveIn, `5`=UseItem+Look, `6`=UseItem+In, `7`=Action+HasItem, `8`=PassiveHasItem+Look, `9`=PassiveHasItem+In, `10`=(Action+HasItem)\|(UseItem). First-match-wins; `consume_item` applies to `5..=10`. |
| **CRITICAL** | `types/event/enums.rs:167-205` | `EventResultKind` swaps `3..=6` (`3=Move, 4=Message, 5=Program, 6=MovePlusProgram`). | `EventMainStandard` (`0x001a7b50` / `0x0048e610`): `3=Program, 4=Move, 5=MovePlusProgram, 6=Message`. |
| **CRITICAL** | `events/stages_act2/retail_decode.rs:92-155`, `campaign/stage_loader.rs:183-218` | Act 1 casts raw `f16` `pos_y as f32` (signed int!); Act 2 decodes `pos_y`/`rot_y` as bfloat16 (`<< 16`) instead of `CharToFloat2`; Act 2 reads `item_kind_index` from `>>26` (difficulty!) and `difficulty_filter` from `>>20` (extra_cond!). | `ItemListElement` (`0x001a9320` / `0x0048b480`): `+0x08`/`+0x0A` are `CharToFloat2` `f16`; `>>29` = kind, `(>>26)&7` = difficulty, `(>>20)&0x1f` = extra_cond. |
| **CRITICAL** | `campaign/retail_events.rs:55-124,181-304` | Drops `UseItemArea` (`6`), `Always` (`0/1`), `consume_item` on key-doors (`7/10`), `Message` result flags, and `MovePlusProgram` programs; evaluates passive Look (`3/8`) omnidirectionally. | Unify onto a single 1:1 `EventEngine` matching `EventCheck` (`0x001a7ed0`) / `EventExecMessage` / `EventExecMove`. |
| **HIGH** | `events.rs:267-280,371-395` | `ClearData` swaps `ENDING_IN_WATER (0x02)` / `ENDING_MARIA (0x04)` and `ENDING_UFO (0x10)` / `ENDING_DOG (0x20)` vs `ClearEndKind` & `sh2pc.exe`, corrupting NG+ ending bias flags `7/8/9`. | `sh2pc.exe` `0x0048d330`: `0x02=Maria, 0x04=In Water, 0x10=Dog, 0x20=UFO`. |
| **HIGH** | `types/event/entries.rs:22-24` | `is_sentinel()` checks `(flag & 0x3fff) == 0x3fff`. | `EventCheck` (`0x001a8020` / `0x0048e1a2`): `cond == 0 && rslt0 == 0`. |
| **HIGH** | `types/event/entries.rs:127-131`, `events/triggers/mod.rs:169` | `(cond >> 2) & 1` treated as `disabled_in_demo` and omitted in campaign/items. | `EventCheck` (`0x001a80ec`): blocks interaction in dark/night rooms when `LightSpotOnOffCheck() == 0`. |
| **HIGH** | `events/runner.rs:331` vs `world/pushable_objects.rs:6,31` | Room 208 clock sets `flag 72`, while pushable clock gates on `FLAG_APART_CLOCK_SOLVED = 81`. | Align solved flag ID across runner & pushable object. |
| **HIGH** | `campaign/gameplay.rs:176-190` | Drops `PROG_KEY_UP/DOWN/LEFT/RIGHT` when feeding `StageProgramRunner` (interactive puzzles like Room 208 clock cannot be controlled). | Pass directional inputs into `StageProgramRunner`. |
| **MEDIUM** | `events/engine/mod.rs:226-438`, `world/room_pickups.rs:64-66`, `campaign/retail_events.rs:205,265` | Single-iter tick vs 16-iter `EventMainStandard` loop; `active_prog_completion_flag` unset in `EventEngine`; `room_pickups` drops `extra_condition` (`EventItemConditionCheck`); door SFX hardcoded `[0,-500,0]` & missing close SFX. | Align to `event.c`. |

### Stage Script Coverage & Unwired Campaign Subsystems
- **Static binary tables:** **58/58 stages** extracted (`Event_List`, `Pos_List`, `Item_List`, `Enemy_List`, `ev_prog_vas`).
- **Runtime `StageProgramRunner` (`ev_prog`) coverage:** Only **Stage 3** (`6/6`) is complete; Stage 2 (`3`), Stage 7 (`5`), Stage 19 (`1`), Stage 20 (`2`), and BFW (`11` simplified stubs) are partial; **48 of 58 stages are 0% (fall into `_ => true`)**.
- **Unwired in `campaign/`:** `connectStageInit` (`stage_init_fn`) & `connectRoomInit` (`room_init_fn`); `EndingPointTracker`; `ClearData` + `effective_riddle` + `init_new_game_wish` in `run_prologue` (`campaign/gameplay.rs:62-72` hardcodes seed `0x1999_0901` & `ClearData::default()`); `MultiFloorElevatorPanel`, `PushableObjectKind`, `CockroachSwarmState` draw calls, and almost all standalone riddle state machines.

---

## Domain 6: Rendering, Lighting, Fog, Shadows, Water, Effects & Post-FX (`sh2-renderer`, `sh2-core/{fog,lighting,effects}`)

### Verified 1:1
- Linear & hyperbolic attenuation (`UpdateFParam` `0x00126170`); `JmsSpotManager` flashlight ramp, LCG flicker, gun muzzle flash, `DARK_Hosei = 0.5`; depth fog `FA/z + FB` & `OB_DrawEnvData`; `fog_blow` steam vents; stencil `Check_DrawOrder`, map shadow overrides, James self-shadow exclusion, 4-pass GS blur math; 64×64 `pow(sqrt(1-r^2), 8)` sphere-map specular & `TEST_1` cutout; water specular (`Specular_Calculator`); `Effect2` dust motes; 8-level brightness LUT, 128×128 LCG 30 Hz noise, room clear colors, ACES tonemap OFF by default.

### Discrepancies

| Sev | Location | Rust/WGSL Behavior | Binary Ground Truth |
|---|---|---|---|
| **CRITICAL** | `light/uniforms.rs:352-403` | Multiplies `map_ambient_c19`, `c21`, `c22`, and `char_global_ambient` by `dark_scale` (`0.5 + 0.25*flash`), even though `c19`'s `(ambient*4 + trim*2*ambient)*0.125` **already is** `dark_scale` (squares darkening!). | `sh2pc.exe` `FUN_0047a090` (`0x0047a090:7972-8009`) & `FUN_0050dd00` (`0x0050dd00`): no extra `* dark_scale` on `c19`, `c22`, or `char_global_ambient`. |
| **CRITICAL** | `context/init.rs:549,552`, `shadow/pcss.rs:65` | `RenderContext::new()` defaults `pcss_enabled = true`, `volumetric_god_rays_enabled = true`, and `PcssShadowUniforms::default()` sets `0.5×` SH2:EE `SpecularFix`. | Vanilla PS2 must default to `pcss_enabled = false`, `volumetric_god_rays_enabled = false`, `1.0×` specular. |
| **CRITICAL** | `scene/water_pass.rs:38,98,103` | Water planar reflection uses negative-determinant matrix with standard CCW back-face-culled pipelines. | Reflected geometry is inside-out culled; must use front-culled/CW reflection pipelines like `mirror_pass.rs`. |
| **HIGH** | `pipeline/geometry.wgsl:140,174-200` | `VS[1..8]` `.map` path (`map_ambient_c19.w > 0.5`) ignores `point_diffuse`. | Drops dynamic cutscene point lights (`sh2gfw_Set_DemoPointLight` `0x0017d600`) on world geometry. |
| **HIGH** | `fog/shader.wgsl:233-241,321-323`, `sh2-core/src/fog/mod.rs:222-224` | `screen_fog` in `ClassicPs2` overrides `0.125` UV half-span with SH2:EE `[0.250, 0.125]` and multiplies vertex alpha by `tex.r`. | `fog_view_screen_fog` (`0x0016c1c0`, `Fog/fog.c:2695-2704`): square `±0.125` UV window, pure vertex alpha (`ALPHA_1 = 0x44`). |
| **HIGH** | `water/shader.wgsl:140-143` + `scene/mod.rs:265-270,496-505` | Toluca Lake water applies linear fog in Pass 1 AND gets fogged a second time by `FogComputePipeline`. | Water receives a single depth-fog pass (`sh2gfw_Set_DepthFog`). |
| **HIGH** | `skeletal/shader.rs:266-272` | Character `gun_boost` bypasses `material.ambient` and omits `sh2gfw_Get_JmsGunLight()` (`+0.075` James floor, `0x0028e240`). | Multiply by `material.ambient` and apply James floor. |
| **HIGH** | `post/ps2_filters.rs:274-320`, `post/shader.wgsl:189-204` | `sh2gfw_Filter_Retain` (`0x00179b10`) has no GPU feedback texture; `motion_blur_strength` is a spatial 2×2 box blur. | Requires temporal previous-frame retain pass (`ALPHA_1 = 0x8000000062`/`0x44`). |
| **MEDIUM** | `draw_env.rs:83-86`, `post/shader.wgsl:115-184`, `light/character_pool.rs:164-182,456-478`, `post/mod.rs:80` | `DrawEnvData` omits per-room `fog_min`/`fog_max`; `Swap_GlowSoft` uses `max(rgb)` instead of GS `AREF` & single-pass 2×2; `CharacterLightPool` unwired in gameplay `skeletal_pass.rs`; `PostUniforms::default().grain_intensity = 0.65` (uncited). | Wire per-room fog bounds, `CharacterLightPool`, and `grain_intensity = 1.0`. |

---

## Domain 7: Audio, BGM, SFX, Spatialization & Pocket Radio (`sh2-audio`, `ai/radio`, `audio_dispatch.rs`)

### Verified 1:1
- `SeCallPosDistanceF` (`0x00192bc0`) dual-distance linear product & `SeCallPosDirection` (`0x00192990`) math; `Se2dManager`/`Se3dManager`/`SeStop`/2D↔3D pools; `SeBgmCall` fade-out override & `SeBgmManager` 7-track FSM + `0.5`/`0.7`/`1.0` ducking + retail 27-entry demo exemption + Stage 3 `tenbou` `EvBgmControl`; `RadioNoise` core math; Menu SFX IDs & Chainsaw WAV slice math; **`acoustics.rs`, `hrtf.rs`, `occlusion.rs` all properly gated OFF in Vanilla PS2 mode**.

### Discrepancies

| Sev | Location | Rust Behavior | Binary Ground Truth |
|---|---|---|---|
| **CRITICAL** | `sh2-app/.../simulation.rs:352`, `campaign_room/mod.rs:184`, `camera/controller.rs:281` | Passes `Mat4::look_at_rh` (**`-Z` forward**) into `SeCallPosDirection`. | `SeCallPosDirection` (`0x00192990` / `0x00515e60`) expects PS2 `VbWvsMatrix` (**`+Z` forward**). Sounds straight ahead evaluate `nz = -1.0` -> **`±140°` hard L/R pan** instead of `0°` center! |
| **CRITICAL** | `sh2-app/src/audio_dispatch.rs:37-88` | `Play2d` drops `direction_deg` & never stores handle (making `Update2d` a silent no-op); `Play3d`/`Update3d` discard `SePoolManager`'s spatial output and pass `player_pos` as both camera and player (`d_cam = 0`), collapsing dual-distance attenuation. | Route `SePoolManager`'s computed `(direction_deg, attenuation_byte)` directly to `AudioEngine` and track 2D handles. |
| **CRITICAL** | `sh2-core/src/ai/mod.rs:410-427`, `sh2-app/src/ingame_menus/actions.rs:251-259` | Pocket Radio audio (`0x2B22` / `shSdRadio`) is completely unwired in `sh2-app`; `AiSubsystem` feeds `camera_pos = player_pos`, `Mat4::IDENTITY`, `sub_type = 0`, no menu ducking, and never syncs `inventory.radio_volume`. | Wire 4-track `0x2B22` playback + live camera/WVS/menu-ducking/volume into `RadioEvaluator`. |
| **HIGH** | `sh2-audio/src/engine/{mod.rs:225, voice.rs:72,133-149}` | `play_cutscene_voice` multiplies BGM by uncited `0.35` (`200ms` tween) **on top of** `BgmManager`'s `0.7` (`DramaDemo`) ducking -> `0.245`. | Neither binary has a separate `0.35` voice ducking scalar; remove or gate off in Vanilla PS2. |
| **HIGH** | `sh2-app/src/rooms/{story_progression_room/mod.rs:291, combat_arena/story_progression_3d.rs:224}` | `ChainsawSoundController` is unwired in live gameplay audio (only stored for debug HUD). | Dispatch `0x2B24`/`0x1642`/`0x2B25`/`0x2B26` & `compute_chainsaw_wav_slice` to `AudioEngine`. |
| **HIGH** | `sh2-audio/src/se_manager/pools.rs:31-53` | Omits retail `sh2pc.exe` `FUN_00516b90` room/SE overrides (`0xa7/0x44c6`, `0x3cf0`), `shSdSeChange == -1` auto-stop, and `±dt*0.5` ramp. | Align `Se2dManager` with retail `sh2pc.exe` `0x00516b90`. |
| **MEDIUM** | `bgm_manager/{mod.rs,selection.rs}`, `ai/radio/mod.rs`, `dialogue.rs` | Omits retail Bowling delay (`DAT_01f80bd0`) & `game_mode == 0xb` situation `15`; linear float BGM gain vs `0..127`/dB LUT; `RadioNoise` uses SLUS proto rather than retail `sh2pc.exe` `FUN_0048c710`. | Track retail PC audio refinements. |

---

## Domain 8: UI, Menus, Inventory, Map, Memo, Options, Save/Load, Results, Font & Subtitles (`sh2-ui`, `sh2-app/{ingame_menus,menu_controller}`)

### Verified 1:1
- Inventory visual widgets (`item_allay`, `lookline`, `sprite`, `look_command`, `look_volume`, `stock_line`, `look_combine`, `look_hp` sweep/pulse, inline examine flip-collapse); Paper Map (`ChizuSelect` 214 rooms, all 908 retail markers, zoom/pan, connect arrows, arrow shadow, `0x2b17` SFX); Memo Reader (all 5 PS2 + 2 PC puzzle overlays, dynamic code substitution, 3-mode dimming); Title/Boot/Difficulty/Pause/GameOver/Loading/Font/Subtitles.

### Discrepancies

| Sev | Location | Rust Behavior | Binary Ground Truth |
|---|---|---|---|
| **CRITICAL** | `sh2-ui/src/inventory/state.rs:1066-1088` | `handle_combine_nav` clears `combine_slots` after the 2nd item and calls `combine_items(a, b, 0)`. **3-item combinations are impossible** (softlocks Toluca Prison Hatch: Wax Doll + Horseshoe + Lighter). | `SLUS_202.28` `combine_item_use` (`0x001d38d0`, `otn_itemmain.c:1624-1656`) stages partial 2-item matches to accept a 3rd item. |
| **CRITICAL** | `sh2-app/src/ingame_menus/actions.rs:261-275` | `UseKeyOrPuzzleItem` unconditionally shows `"Can't use this here."`; `CombinedItems` checks `inventory_mgr.has_item(result_id)` on a pseudo-item that was never added (always `false`). | Wire `UseKeyOrPuzzleItem` to `EventEngine` (`event_item_use` `0x001d3840`) and grant/consume combined items directly. |
| **HIGH** | `sh2-ui/src/results/state.rs:79-100` | Displays cumulative `clear_end_kind` bitmask instead of current run's ending (`DAT_0122b314`) and caps extra endings at `(+1)` even when both Dog & UFO are cleared. | `SH2_common/result.c` `ResultMain` (`0x00293e40:199-227`): display current run ending + separate main (`0x0f`) and extra `(+1)`/`(+2)` counts. |
| **HIGH** | `sh2-ui/src/menu/state.rs:296-304` | Title `LOAD` jumps straight into `Campaign { is_continue: true }` instead of opening `SaveLoadScreen`. | `Event/title.c` `titleExit` (`0x001c3300`) -> `mcLoadMenu` (`0x00243e20`). |
| **HIGH** | `sh2-app/src/ingame_menus/actions.rs:258-260` | `SetRadioVolume(vol)` never forwards to `AudioEngine` / `RadioEvaluator`. | Write global radio volume used by radio playback (`0x001cf9e0`). |
| **HIGH** | `sh2-app/src/ingame_menus/actions.rs:116-130` | Inventory -> Options subscreen Enter omits `handle_subscreen_confirm()`. | Subscreens opened from Inventory cannot confirm `EXIT` / `Type 1-3` / `RESET`. |
| **HIGH** | `sh2-ui/src/inventory/health_ecg.rs:282` | Glitch scanlines omit retail PC `+ 16.0` overscan offset used on line 231. | Shifts glitch scanlines 16 virtual pixels above the `Status` snapshot box. |
| **MEDIUM** | `menu/state.rs:251-259`, `options/{mod,subscreens}.rs`, `credits.rs:273-282` | `SplashIntro` skip bypasses `BootSequenceState::handle_skip`; individual button remapping (`key_conf`) omitted in `ControllerConfig`; UFO slideshow renders filename text instead of slide textures. | Align to `logo.c`, `otn_option.c`, `EvProgUfoMado`. |
| **LOW** | `inventory/widgets.rs:315-344`, `options/tabs.rs:392`, `ingame_menus/save_load.rs:52-61` | `look_zanzo` drawn as 2 outline rects instead of filled `TRISTRIP`; Extra Options not hidden behind `L1+R1`; save snapshot metadata (`save_point_name_id`, `thumbnail_rgba`) hardcoded. | Polish items. |

---

## Prioritized Fix Roadmap (Recommended Ticket Order)

### Wave 1 — Immediate Gameplay & Visual Correctness (Quick, High-Impact Fixes)
1. **Events & Campaign Binary Alignment (Critical):** Fix `EventTriggerKind` (`0..=10`), `EventResultKind` (`3..=6`), `Item_List` `CharToFloat2` + bitfield shifts (`>>29`/`>>26`/`>>20`), `ClearData` ending bitmask (`0x02=Maria, 0x04=InWater, 0x10=Dog, 0x20=UFO`), `is_sentinel`, dark-room `cond` bit 2, Room 208 clock flag `72`/`81`, and `StageProgramRunner` D-pad input. Consolidate `campaign/retail_events.rs` onto `EventEngine`.
2. **Inventory Gameplay Softlock & UI Wiring (Critical):** Fix 3-item combination staging (`state.rs`), wire `UseKeyOrPuzzleItem` & `CombinedItems` + `SetRadioVolume` + Inventory Options subscreen confirm (`actions.rs`), fix Title `LOAD` -> `SaveLoadScreen`, 10-Star Results current ending & `(+2)`, and `look_hp` `+16.0` scanline Y offset.
3. **Audio Spatialization & Pocket Radio Wiring (Critical):** Convert `Mat4::look_at_rh` to PS2 `+Z`-forward `VbWvsMatrix` before `SeCallPosDirection`, fix `dispatch_se_pool_actions` 2D handle storage & 3D dual-distance passthrough, remove uncited `0.35` double-ducking in `play_cutscene_voice`, and wire Pocket Radio `0x2B22` + `ChainsawSoundController` into `sh2-app`.
4. **Renderer Vanilla PS2 Baseline & Lighting Fixes (Critical):** Remove double `* dark_scale` on `c19`/`c21`/`c22`/`char_global_ambient`, default `pcss_enabled`/`volumetric_god_rays_enabled`/`SpecularFix` OFF in `RenderContext::new()`, fix water planar reflection front-face culling & double-fogging, restore `point_diffuse` in `VS[1..8]`, fix `ClassicPs2` `screen_fog` `±0.125` UV & alpha, and set `PostUniforms::default().grain_intensity = 1.0`.

### Wave 2 — Core Simulation Parity (Camera, Animation, Collision, Combat)
5. **Camera Pipeline Ordering & Classic Yaw (Critical):** Reorder `vcExecCamera` in `step.rs`/`tick.rs` (FarWatch/SelfView/Boat before `vcRenewalCamMatAng`, `ThroughDoorSession` through kinematics), fix `ClassicPs2Rail` `camera_yaw` (`sim_bridge.rs:106`), fix oriented `lim_sw` + Y-excess + enemy flags + Stage 1/Boat watch overrides, and add `CameraCyclePreset::ClassicOnly`.
6. **Animation, Head Tracking & Collision Fixes (Critical):** Fix `anm.rs` root track `4`/`5` inversion + 10B axis-angle payload; fix row-major matrix multiplication & post-`evaluate_pose_into` order in `head_tracking.rs`/`secondary_physics`/`skinning.rs`; map `Fall`/`WallF` to proper clips; integrate `fall_velocity` in `locomotion/mod.rs`; preserve per-block grids & `disable` in `CollisionWorld::merge`.
7. **Combat & Enemy AI Wiring (Critical):** Fix `EnemyActor::active_attack_id()` across all species/bosses, restore 10% Guard chip damage + rising-edge/eligibility checks, fix `2.25×` downed hitbox double-scaling, wire `.cld` LOS (`evaluate_sensory_with_los`), `EnemyPathState`, `RoomForbiddenAreas`, `tribe_bus`, Hyper Spray `Confuse`, PH instant-kill (`51`), and friendly-fire immunities.
8. **Asset Texture & Map Parser Fixes (High):** Fix `decode_ps2_tex` RGB doubling (`cutaway.rs`), `parse_texture_container` `ds` cursor advance (`container.rs`), `map.rs` `c26` textured diffuse + multi-sprite overwrite, and `mdls.rs` uncompressed embedded texture support.

### Wave 3 — Full Campaign Completion & Polish
9. **Campaign `ev_prog` & Riddle Wiring:** Wire `connectStageInit`/`connectRoomInit`, `EndingPointTracker`, `ClearData` NG+ & BFW `init_new_game_wish`, and systematically port `StageProgramRunner` coroutines across the remaining 48 stages (Act 1 Town/Apartments/Hospital -> Act 2 Prison/Labyrinth/Hotel/Endings).
10. **Renderer & AI Polish:** Wire `CharacterLightPool` into gameplay `skeletal_pass.rs`, add GPU feedback texture for `sh2gfw_Filter_Retain`, upgrade simplified `creeper.rs`/`maria.rs`/`nurse.rs` FSMs to full `SLUS_202.28` parity, and implement UFO ending slide texture blitting.

---

## Jira Tracking (`SH2-164`)

- **Epic:** **SH2-164** — *1:1 Binary Parity Audit v2 — Wiring, Accuracy & Vanilla Baseline Fixes (2026-11-26)*
  - **Wave 1 (`Highest`):** `SH2-165`, `SH2-166`, `SH2-167`, `SH2-168`
  - **Wave 2 (`High`):** `SH2-169`, `SH2-170`, `SH2-171`, `SH2-172`
  - **Wave 3 (`Medium`):** `SH2-173`, `SH2-174`
