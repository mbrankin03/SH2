# Stage Event Engine & Environmental Horror Triggers (`SH2-47`)

This document records the reverse-engineered ground truth for the **Silent Hill 2** stage event dispatch pipeline (`src/Event/event.c`) and the per-stage environmental horror triggers implemented across the PS2 Debug Prototype (`SLUS_202.28` + `/GX/*.BIN` stage overlays) and Retail PC v1.0 (`sh2pc.exe`).

---

## 1. Core Event Dispatch Pipeline (`src/Event/event.c`)

Every active stage binds a 52-byte [`Stage_Data`](../include/sh2/sh2_event.h) descriptor (`stg_data`, DWARF DIE `@0xc4a2`) that links declarative trigger tables (`ev_list`, `ev_pos`, `ev_dest`, `itm_list`, `mdl_list`, `enm_list`) with five lifecycle hooks:

| Lifecycle Hook | PS2 Caller (`SLUS_202.28`) | Address | Responsibility |
| :--- | :--- | :--- | :--- |
| `EvStageInit` | `EventStageInit` | `0x1cdf10` | One-time stage setup when transitioning into a new stage ID (`stage->stage_init()`). |
| `EvRoomInit` | `EventRoomInit` | `0x1cdf80` | Room-entry initialization when transitioning rooms (`stage->room_init()`), seeding randomized horror thresholds (`frand()`) and arming room state. |
| `EvSoundCallAfterLoad` | `EventCheck` (`event_step == 1`) | `0x1ce000` | Ambient looping SE startup immediately after room assets finish loading (`stage->sound_call_after_load()`). |
| `EvAllTimeFunc` | `EventMainStandard` (`event_step == 0`) | `0x1cdbf0` | Per-frame environmental horror evaluation (`stage->alltime_func()`), driving moving 3D emitters, randomized jumpscares, and dynamic collision/model overrides. |
| `ev_prog[idx]` | `EventExecProg` | `0x1cf130` | Multi-step scripted cutscene / event program state machine (`EvProg*`). |

### `EventMainStandard` State Machine (`0x1cdbf0`)
During normal gameplay (`event_step == 0`):
1. `LightSpotOnOffCheck` (`0x1d06d0`) updates the flashlight state and emits switch sound `0x2719` if toggled via the quick-button while possessing item `1` (Flashlight) without dead-battery flag `269`.
2. `EventProgressCheck` (`0x1d0670`) suppresses standard triggers when the player is dying or in menu/pause overlays.
3. `EventCheck` (`0x1ce000`) iterates `stage->ev_list` and `stage->itm_list` to find the first matching trigger entry.
4. `stage->alltime_func()` executes per-frame room horror logic whenever no modal event was triggered (`ev_kind == 0`).
5. When `ev_kind != 0`, `EventMainStandard` dispatches to the corresponding `EventExec*` handler (`EventExecFlag`, `EventExecMessage`, `EventExecDoor`, `EventExecItem`, `EventExecMove`, `EventExecSave`, `EventExecProg`).

---

## 2. `Event_List` (16B) & `Item_List` (16B) Bitfield Layouts

### `Event_List_Element` (`0x1cf330` in `SLUS_202.28`)
`Event_List` is 16 bytes (`[i32 flag, i16 id_or_msg, u8 pos_no, u8 pos_bno, u32 status_packed, u32 exec_packed]`):

| Selector | Field Name | Source Offset | Bit Range | Description |
| :--- | :--- | :--- | :--- | :--- |
| `0` | `status` | `+0x08` | `bits [0..=7]` | Trigger condition kind (`0` = disabled, `1` = action rising edge, `2` = action held, `3` = item menu use, `4..6` = spatial zone entry, `7` = auto-trigger rising edge, `8` = unconditional). |
| `1` | `on_flag` | `+0x08` | `bits [8..=19]` | Event flag (`1..=4095`) that must be ON (or `0` = none). |
| `2` | `off_flag` | `+0x08` | `bits [20..=31]` | Event flag (`1..=4095`) that must be OFF (or `0` = none). |
| `3` | `rslt_status` | `+0x0C` | `bits [0..=3]` | Execution result kind (`1` = flag, `2` = message, `3` = door, `4` = item, `5` = room move, `6` = stage move, `7` = save, `8..9` = map/record, `10..15` = stage `ev_prog`). |
| `4` | `use_item` | `+0x0C` | `bits [4..=7]` | Required inventory/key item ID (`0` = none, `15` = unconditionally locked). |
| `5` | `xz_attr` | `+0x0C` | `bits [8..=11]` | `ev_pos` geometric shape kind (`0..=13`). |
| `6` | `work_flag` | `+0x0C` | `bits [12..=23]` | Work/completion event flag automatically set on activation. |
| `7` | `use_icon` | `+0x0C` | `bits [24..=28]` | Index into `door_se[22]` (`0x241bc8`) or failure message selector. |
| `8` | `look_height` | `+0x0C` | `bit [29]` | Height band selector (`0` = `[-1700, 0]`, `1` = `[-900, 0]`). |
| `9` | `pos_atype` | `+0x0C` | `bits [30..=31]` | Destination `ev_dest` shape kind (`0` = X/Z/rotY, `1` = X/Y/Z/rotY, `2` = relative offset, `3` = keep current). |

---

## 3. `ev_pos` Geometric Trigger Shapes (`xz_attr` `0..=13`)

Verified against `EventCheckLookPoint` (`0x1ce6e0`), `EventCheckLookLine` (`0x1ce7b0`), `EventCheckLook` (`0x1ce9f0`), `EventCheckIn` (`0x1ceb50`), and `EventPositionSet` (`0x1ceeb0`):

| `xz_attr` | Byte Size | Encoding in `ev_pos` | Geometric Evaluation |
| :--- | :--- | :--- | :--- |
| `0` | `0B` | None | Unconditional pass (used with `status == 8` auto-events). |
| `1` | `8B` | `[f32 x, f32 z]` | Point at `(x, y=0, z)`, `radius = 0`, `angle_tol = PI/4`, `dist_limit = 750`. |
| `2` | `10B` | `[f32 x, f32 z, i16 y]` | Point with explicit height `y`, `radius = 0`, `angle_tol = PI/4`, `dist_limit = 750`. |
| `3` | `9B` | `[f32 x, f32 z, i8 r]` | Point with `radius = char_to_float2(r)`, `angle_tol = PI/4`, `dist_limit = 750`. |
| `4` | `10B` | `[f32 x, f32 z, i8 r, u8 d]` | Point with `radius = char_to_float2(r)` and `dist_limit = char_to_float4(d)`. |
| `5` | `11B` | `[f32 x, f32 z, i16 y, i8 r]` | Point with height `y` and `radius = char_to_float2(r)`. |
| `6` | `12B` | `[f32 x, f32 z, i16 y, i8 r, u8 d]` | Point with height `y`, `radius = char_to_float2(r)`, and `dist_limit = char_to_float4(d)`. |
| `7` | `9B` | `[f32 x, f32 z, i8 rot]` | Oriented point (`rot = i8 * PI / 128`, `rot_tol = PI / 3`, `dist_limit = 550`). |
| `8` | `11B` | `[f32 x, f32 z, i16 y, i8 rot]` | Oriented point with height `y` (`rot = i8 * PI / 128`, `rot_tol = PI / 3`, `dist_limit = 550`). |
| `9` | `16B` | `[f32 x1, f32 z1, f32 x2, f32 z2]` | Directed line segment `(x1,z1)->(x2,z2)` with front-side normal `atan2(x2-x1, z2-z1) - PI/2`, `angle_tol = 0.6981317` (`40 deg`), `dist_limit = 650`. |
| `10` | `18B` | `[f32 x1, f32 z1, f32 x2, f32 z2, i16 y]` | Directed line segment with height `y`. |
| `11` | `16B` | `[f32 cx, f32 cz, f32 hx, f32 hz]` | Axis-aligned rectangle containment (`abs(px - cx) <= hx && abs(pz - cz) <= hz`). |
| `12` | `24B` | `3 x [f32 x, f32 z]` | 2D triangle containment (consistent cross-product winding sign across all 3 edges). |
| `13` | `32B` | `4 x [f32 x, f32 z]` | 2D convex quad containment (consistent cross-product winding sign across all 4 edges). |

---

## 4. Environmental Horror Triggers & Directional 3D Audio Catalog

All stage environmental horror triggers were extracted from the PS2 stage overlays (`/GX/*.BIN`) and cross-checked against retail PC `sh2pc.exe`:

| Stage (`StageId`) | PS2 Source / PC Addr | Room ID | Trigger Condition & State Flags | Directional 3D Audio / Effects |
| :--- | :--- | :--- | :--- | :--- |
| **Toluca Prison North** (`PrisonN`) | `stg_prison_n.c` (`0x5859a0..0x585b21`) | `0x73` (Women's Bathroom) | `EvRoomInit` seeds `s_thr = frand()*800 - 20000` and with 70% probability (`frand() > 0.3`) clears flags `648` & `649`. Inspecting the closed stall door sets flag `648`. Walking toward the exit (`pos.z > s_thr`) while `flag(648) && !flag(649)` has a **60% chance** (`frand() > 0.4`) to fire the jumpscare and set `flag(649)` (or 40% chance to disarm `flag(648)`). | Calls `SeCallPos(0x427d, 1.0, [-138700.0, -50.0, -21000.0], 0)` at the bathroom stall door. |
| **Toluca Prison North** (`PrisonN`) | `stg_prison_n.c` (`0x585b21..0x585d50`) | `0x62`, `0x64` | Room `0x62`: ambient sound `0x4679` while `!flag(192)`. Room `0x64`: randomized metallic clang `0x467c` every `10..25s` at `[-21200, -1600, -14000]`. | `SeCall(0x4679)` (`0x62`); `SeCallPos(0x467c, vol, [-21200.0, -1600.0, -14000.0], 0)` (`0x64`). |
| **Toluca Prison South** (`PrisonS`) | `stg_prison_s.c` (`0x5845f0..0x5847aa`) | `0x72` (Cell Block) | **Invisible Prisoner ("Ritual...")**: `EvRoomInit` initializes countdown `frand()*5 + 10s`. Every frame updates emitter via `SePosSet(0x4682)`; when countdown reaches `0`, randomizes position inside `X in [-146000, -134000]`, `Y = -500`, `Z in [10400, 32000]`, resets timer to `5..15s`, and calls `SeCallPos(0x4682)`. | `SePosSet` + `SeCallPos(0x4682, 1.0, pos, 0)` moving across cell block. |
| **Toluca Prison Basement** (`PrisonBf`) | `stg_prison_bf.c` (`0x583b40..0x583ca0`) | `0x76` | Steam/machinery loop while `flag(642) && !flag(643)`, modulating volume `min((pos.z + 25800) / 5700, 1.0)`. | `SeCallPos` / `SePosSet(0x466d, vol, [19600.0, 0.0, -20600.0], 0)`. |
| **Historical Society** (`Society`) | `stg_society.c` (`0x586fc0..0x587110`) | `0x5d` (Long Staircase) | Activates collision wall `0` when `flag(174)`. Plays deep abyssal drone along the staircase when `!flag(634)` and `pos.x > -23500`, with volume `min((pos.x + 23500) / 10000, 1.0)`. | `clChangeWall(0, 1)`; `SeCallPos(0x4668, vol, [300.0, 13400.0, -15500.0], 0)`. |
| **Blue Creek Apartments 2F** (`ApartW2f`) | `stg_apart_w2f.c` (`0x597376..0x59749f`) | `0x28` (Room 209) | **Apartment Whisper**: `EvRoomInit` seeds `s_thr = 21200.0 - frand()*1200.0`. In `EvAllTimeFunc`, when `!flag(547)` and `pos.x < s_thr`, initializes `s_angle = frand()*(PI/4) + PI/2`, sets `flag(547)`, and starts `0x9c70` on slot `6`. While `SeCheck(0x9c70)` is active, advances `s_angle` at `PI/8 rad/s` and orbits player at radius `2500.0` relative to `player.rot.y`. | `SeCallPos(0x9c70, 1.0, [0,0,0], 6)` + per-frame `SePosMove(0x9c70, 1.0, [px + sin(a)*2500, py, pz + cos(a)*2500])`. |
| **Blue Creek Apartments 2F** (`ApartW2f`) | `stg_apart_w2f.c` (`0x5974a3..0x597532`) | `0x26` (2F Corridor) | Hysteresis trigger: arms (`corridor_armed = 1`) when `pos.z > -6500.0`, then fires when `pos.z < -6800.0 && !flag(553) && !flag(114)`, setting `flag(553)`. | `SeCallPos(0x9c6c, 1.0, [100807.1, -500.0, -6053.4854], 2)`. |
| **Wood Side Apartments 3F** (`ApartE3fe`) | `stg_apart_e3fe.c` (`0x599339..0x599414`) | `0x1f` (3F Corridor) | **Moving Footsteps**: Triggers when `!flag(552) && pos.z < 17000.0`, setting `flag(552)` and starting `0x9c51` on slot `2`. While `SeCheck(0x9c51)` is active, moves emitter along `-X` at `700.0 units/s`. | `SeCallPos(0x9c51, 1.0, [60000.0, 0.0, 11350.0], 2)` + `SePosMove(0x9c51, 1.0, [60000.0 - t*700.0, 0.0, 11350.0])`. |
| **Wood Side Apartments 2F** (`ApartE2f`) | `stg_apart_e2f.c` (`0x59a640..0x59afa0`) | `0x10`, `0x18`, `0x15` | **Distant Scream (`EvProgAnyoneCry`, `(7, 1)`)**: Sets `flag(71)`, plays `0x9c46` at `[61700, -1000, 18500]`, shifts camera when `pos.z < 37000`, sets `flag(72)`. **Room 205 TV (`0x18`)**: Plays `0x9c60` at `[21740, -700, 19830]` while `!flag(98)`. **Room 206 (`EvProgMonkeyKick206`, `(7, 17)`)**: Plays `0x9c4b` at `[20340, -600, 29450]` and sets `flag(91)` (or `flag(544)` on repeat). | `SeCallPos(0x9c46)`, `SeCallPos(0x9c60)`, `SeCallPos(0x9c4b)`. |
| **Wood Side Apartments 1F / Stair / Out** (`ApartE1f`, `ApartStair`, `ApartOut`) | `stg_apart_e1f.c`, `stg_apart_stair.c`, `stg_apart_out.c` | `0x05`, `0x0b`, `0x02`, `0x01` | **1F Corridor (`0x05`)**: Plays `0x9c6a` at `[52639, -625, 29392]` when `flag(82) && !flag(550)`. **1F Room 104 (`0x0b`)**: Plays `0x9c6b` at `[28750, -500, 13000]` when `flag(72) && !flag(551) && pos.x > 20500 && pos.z > 20700`. **North Staircase (`0x02`)**: Plays `0x9c53` at `[59224, -1723, 10851]` when `flag(123) && !flag(548)`. **Courtyard Pool (`0x01`)**: Plays `0x9c69` at `[-20600, 0, -21000]` while `!flag(69)`. | `SeCallPos(0x9c6a)`, `SeCallPos(0x9c6b)`, `SeCallPos(0x9c53)`, `SeCallPos(0x9c69)`. |
