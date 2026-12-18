use crate::animation::AnimationClip;
use crate::combat::attack_list::SH2_ATTACK_LIST;

/// `enAnimeExec` (`SLUS_202.28` `0x001463e0` / `sh2pc.exe` `0x004a7d50`) fixed-point sub-frame
/// ticks per 30 Hz animation frame (`0x960 = 2400`).
pub const EN_ANIME_TICKS_PER_FRAME: u32 = 0x960;

/// Compute the inclusive absolute `.anm` hit-window `(start_frame, end_frame)` for `clip` directly
/// from `SH2_ATTACK_LIST[attack_list_index]` (`sh2pc.exe` `0x00629000` / `0x006ec380`).
///
/// In `SLUS_202.28` (`shBattleAttackByEnemySlash` `0x00122310`, `shBattleAttackByEnemyStrike`
/// `0x00122550`, `shBattleAttackByEnemyFog` `0x00122950`, `shBattleAttackByEnemyShot` `0x00122eb0`),
/// `sh2_attack_list[idx]` stores `first_hit_frame` (`+0x20`) and `last_hit_frame` (`+0x21`) as
/// inclusive clip-relative 30 Hz frames. Adding `clip.start_frame` yields the absolute `.anm`
/// frame bounds checked by [`super::CreatureAnimationController::is_in_hit_window`].
pub const fn attack_hit_window(clip: AnimationClip, attack_list_index: usize) -> (u32, u32) {
    let spec = &SH2_ATTACK_LIST[attack_list_index];
    (
        clip.start_frame + spec.first_hit_frame as u32,
        clip.start_frame + spec.last_hit_frame as u32,
    )
}

/// Clip definitions for Lying Figure (`chr/scu`, 30 bones, `EnSCUAnime` `0x002aaba0` / `scu_anim` `0x0038c8d0`).
pub struct LyingFigureAnimClips;

impl LyingFigureAnimClips {
    /// `slot 0x02` (`aid 5001`, `scu_anim[1]` @ `0x0038c8dc`: 15 frames, speed `2048` = 30 fps).
    pub const STAND: AnimationClip = AnimationClip::new(0, 14, 30.0, true);
    pub const WALK: AnimationClip = AnimationClip::new(15, 45, 30.0, true);
    pub const PRONE_CRAWL: AnimationClip = AnimationClip::new(46, 62, 30.0, true);
    pub const ACID_SPRAY: AnimationClip = AnimationClip::new(77, 100, 30.0, false);
    /// `slot 0x05` (`aid 5007`): light hit flinch (`101..=120`, 30 fps).
    pub const FLINCH: AnimationClip = AnimationClip::new(101, 120, 30.0, false);
    /// `slot 0x0e` (`aid 5015`): knockdown collapse fall (`315..=337`, 30 fps).
    pub const KNOCKDOWN: AnimationClip = AnimationClip::new(315, 337, 30.0, false);
    /// `slot 0x18` (`aid 5028`): downed floor-writhe loop face-down (`675..=689`, 30 fps).
    pub const WRITHING: AnimationClip = AnimationClip::new(675, 689, 30.0, true);
    /// `slot 0x16` (`aid 5024`): recovery get-up face-down (`537..=583`, 30 fps).
    pub const RECOVERY: AnimationClip = AnimationClip::new(537, 583, 30.0, false);
    /// `slot 0x1a` (`aid 5033`): static dead / downed-hit pose face-down (`367..=367`, 30 fps).
    pub const DEAD: AnimationClip = AnimationClip::new(367, 367, 30.0, false);

    /// Foot-planted walk stride per frame along local forward (+Z in PS2 world mm), measured from
    /// retail `scu.mdl` + `scu.anm` frames `15..=45` (31 frames) via `enSetTransWalk`
    /// (`SLUS_202.28` `0x00146850`) + `EnSkeletonData[1]` (`0x002a9b68`: foot bones `20, 21`):
    /// `389.49 mm / 31 frames = 12.564 mm/frame` (`376.92 mm/s` at 30 fps).
    pub const WALK_ROOT_MOTION_PER_FRAME: f32 = 389.49 / 31.0;
    /// Prone crawl forward displacement per frame (`enSCUGetCrawlSpeed` `SLUS_202.28` `0x00164740`,
    /// base speed `1500.0 mm/s` at 30 fps = `50.0 mm/frame`; difficulty table `0x002ab130`).
    pub const CRAWL_ROOT_MOTION_PER_FRAME: f32 = 1500.0 / Self::PRONE_CRAWL.fps;

    /// Acid spray poison-fog particle spawn start frame (`enSCUAnimeExec` `SLUS_202.28` `0x001642f0`
    /// / `sh2pc.exe` `0x004c4170`: timer threshold `24000` / `0x5dc0` divided by `0x960` = `10`
    /// clip-relative frames -> `77 + 10 = 87`).
    pub const ACID_SPRAY_SPAWN_FRAME_START: u32 =
        Self::ACID_SPRAY.start_frame + (0x5dc0 / EN_ANIME_TICKS_PER_FRAME);
    /// Acid spray poison-fog particle spawn end frame (`enSCUAnimeExec` `SLUS_202.28` `0x001642f0`
    /// / `sh2pc.exe` `0x004c4170`: timer threshold `48000` / `0xbb80` divided by `0x960` = `20`
    /// clip-relative frames -> `77 + 20 = 97`).
    pub const ACID_SPRAY_SPAWN_FRAME_END: u32 =
        Self::ACID_SPRAY.start_frame + (0xbb80 / EN_ANIME_TICKS_PER_FRAME);
    /// Acid spray damage window start frame (`SH2_ATTACK_LIST[42]` `0x00629000`: `77 + 9 = 86`).
    pub const ACID_SPRAY_DAMAGE_FRAME_START: u32 = attack_hit_window(Self::ACID_SPRAY, 42).0;
    /// Acid spray damage window end frame (`SH2_ATTACK_LIST[42]` `0x00629000`: `77 + 22 = 99`).
    pub const ACID_SPRAY_DAMAGE_FRAME_END: u32 = attack_hit_window(Self::ACID_SPRAY, 42).1;
}

/// Clip definitions for Mannequin (`chr/mkn`, 17 bones, `EnMKNAnime` `0x002aa400` / `mkn_anim` `0x0038ae70`).
pub struct MannequinAnimClips;

impl MannequinAnimClips {
    /// `slot 0x00` / `0x02` (`aid 5101`, `mkn_anim[1]` @ `0x0038ae7c`: 24 frames, speed `2048` = 30 fps).
    pub const STAY: AnimationClip = AnimationClip::new(0, 23, 30.0, true);
    pub const WALK: AnimationClip = AnimationClip::new(24, 54, 30.0, true);
    pub const ARM_SWING: AnimationClip = AnimationClip::new(55, 89, 30.0, false);
    pub const KICK: AnimationClip = AnimationClip::new(90, 124, 30.0, false);
    /// `slot 0x05` (`aid 5105`): light hit flinch (`125..=142`, 30 fps).
    pub const FLINCH: AnimationClip = AnimationClip::new(125, 142, 30.0, false);
    /// `slot 0x0e` (`aid 5113`): knockdown collapse fall (`324..=339`, speed `1500` = `21.97 fps`).
    pub const KNOCKDOWN: AnimationClip = AnimationClip::from_ps2_speed(324, 339, 1500, false);
    /// `slot 0x18` (`aid 5126`): downed floor-writhe loop (`662..=677`, 30 fps).
    pub const WRITHING: AnimationClip = AnimationClip::new(662, 677, 30.0, true);
    /// `slot 0x16` (`aid 5122`): recovery get-up (`515..=564`, 30 fps).
    pub const RECOVERY: AnimationClip = AnimationClip::new(515, 564, 30.0, false);
    /// `slot 0x1a` (`aid 5134`): static dead / downed-hit pose (`371..=371`, 30 fps).
    pub const DEAD: AnimationClip = AnimationClip::new(371, 371, 30.0, false);

    /// Foot-planted walk stride per frame in PS2 world mm, measured from retail `mkn.mdl` +
    /// `mkn.anm` frames `24..=54` (31 frames) via `enSetTransWalk` (`SLUS_202.28` `0x00146850`) +
    /// `EnSkeletonData[2]` (`0x002a9b70`: foot bones `15, 16`): `566.53 mm / 31 = 18.275 mm/frame`.
    pub const WALK_ROOT_MOTION_PER_FRAME: f32 = 566.53 / 31.0;

    /// Arm swing hit window start frame (`SH2_ATTACK_LIST[44]` `0x00629000`: `55 + 19 = 74`).
    pub const ARM_SWING_HIT_START: u32 = attack_hit_window(Self::ARM_SWING, 44).0;
    /// Arm swing hit window end frame (`SH2_ATTACK_LIST[44]` `0x00629000`: `55 + 22 = 77`).
    pub const ARM_SWING_HIT_END: u32 = attack_hit_window(Self::ARM_SWING, 44).1;
    /// Kick hit window start frame (`SH2_ATTACK_LIST[45]` `0x00629000`: `90 + 19 = 109`).
    pub const KICK_HIT_START: u32 = attack_hit_window(Self::KICK, 45).0;
    /// Kick hit window end frame (`SH2_ATTACK_LIST[45]` `0x00629000`: `90 + 22 = 112`).
    pub const KICK_HIT_END: u32 = attack_hit_window(Self::KICK, 45).1;
}

/// Clip definitions for Bubble Head Nurse (`chr/nse`, 30 bones, `EnNSEAnime` `0x002aa610` / `nse_anim` `0x003965b0`).
pub struct NurseAnimClips;

impl NurseAnimClips {
    /// `slot 0x00` / `0x02` (`aid 5501`, `nse_anim[1]` @ `0x003965bc`: 17 frames, speed `2048` = 30 fps).
    pub const STAND: AnimationClip = AnimationClip::new(0, 16, 30.0, true);
    /// `slot 0x01` (`aid 5502`): twitch walk (`17..=50`, 30 fps).
    pub const TWITCH_WALK: AnimationClip = AnimationClip::new(17, 50, 30.0, true);
    /// `slot 0x03` (`aid 5503`, `nse_anim[3]` @ `0x003965b0`): pipe swing attack (`51..=82`, 30 fps).
    pub const PIPE_SWING: AnimationClip = AnimationClip::new(51, 82, 30.0, false);
    /// `slot 0x04` (`aid 5504`, `nse_anim[4]` @ `0x003965b0`): lunge pipe swing attack (`83..=116`, 30 fps).
    pub const LUNGE_SWING: AnimationClip = AnimationClip::new(83, 116, 30.0, false);
    /// `slot 0x05` (`aid 5505`): light hit flinch (`117..=135`, 30 fps).
    pub const FLINCH: AnimationClip = AnimationClip::new(117, 135, 30.0, false);
    /// `slot 0x0e` (`aid 5513`): knockdown collapse fall (`347..=367`, 30 fps).
    pub const KNOCKDOWN: AnimationClip = AnimationClip::new(347, 367, 30.0, false);
    /// `slot 0x18` (`aid 5524`): downed floor-writhe loop (`643..=657`, 30 fps).
    pub const WRITHING: AnimationClip = AnimationClip::new(643, 657, 30.0, true);
    /// `slot 0x16` (`aid 5522`): recovery get-up (`593..=631`, 30 fps).
    pub const RECOVERY: AnimationClip = AnimationClip::new(593, 631, 30.0, false);
    /// `slot 0x1a` (`aid 5526`): static dead / downed-hit pose (`418..=418`, 30 fps).
    pub const DEAD: AnimationClip = AnimationClip::new(418, 418, 30.0, false);

    /// Foot-planted twitch-walk stride per frame in PS2 world mm, measured from retail `nse.mdl` +
    /// `nse.anm` frames `17..=50` (34 frames) via `enSetTransWalk` (`SLUS_202.28` `0x00146850`) +
    /// `EnSkeletonData[6]` (`0x002a9b90`: foot bones `12, 13`): `343.57 mm / 34 = 10.105 mm/frame`.
    pub const WALK_ROOT_MOTION_PER_FRAME: f32 = 343.57 / 34.0;

    /// Pipe swing hit window start frame (`SH2_ATTACK_LIST[46]` `0x00629000`: `51 + 15 = 66`; `[48]` identical).
    pub const PIPE_SWING_HIT_START: u32 = attack_hit_window(Self::PIPE_SWING, 46).0;
    /// Pipe swing hit window end frame (`SH2_ATTACK_LIST[46]` `0x00629000`: `51 + 18 = 69`; `[48]` identical).
    pub const PIPE_SWING_HIT_END: u32 = attack_hit_window(Self::PIPE_SWING, 46).1;
    /// Lunge pipe swing hit window start frame (`SH2_ATTACK_LIST[47]` `0x00629000`: `83 + 13 = 96`; `[49]` identical).
    pub const LUNGE_SWING_HIT_START: u32 = attack_hit_window(Self::LUNGE_SWING, 47).0;
    /// Lunge pipe swing hit window end frame (`SH2_ATTACK_LIST[47]` `0x00629000`: `83 + 16 = 99`; `[49]` identical).
    pub const LUNGE_SWING_HIT_END: u32 = attack_hit_window(Self::LUNGE_SWING, 47).1;
}

/// Clip definitions for Maria companion (`chr/mar`, 36 bones, `lll_mar.anm`,
/// `SLUS_202.28` `pmaria_anim` `0x00397090` / `MariaCheckAnime` `0x00227600`).
pub struct MariaAnimClips;

impl MariaAnimClips {
    /// `pmaria_anim[1]` (`0x0039709c`, `id = 0x0b`): Stand (`0..=9`, `speed = 384`, loop).
    pub const STAND: AnimationClip = AnimationClip::from_ps2_speed(0, 9, 384, true);
    /// `pmaria_anim[2]` (`0x003970a8`, `id = 0x0c`): Walk (`10..=33`, `speed = 1536`, loop).
    pub const WALK: AnimationClip = AnimationClip::from_ps2_speed(10, 33, 1536, true);
    /// `pmaria_anim[3]` (`0x003970b4`, `id = 0x0d`): Run (`34..=57`, `speed = 1792`, loop).
    pub const RUN: AnimationClip = AnimationClip::from_ps2_speed(34, 57, 1792, true);
    /// `pmaria_anim[4]` (`0x003970c0`, `id = 0x0e`): Tired (`58..=77`, `speed = 1024`, loop).
    pub const TIRED: AnimationClip = AnimationClip::from_ps2_speed(58, 77, 1024, true);
    /// `pmaria_anim[5]` (`0x003970cc`, `id = 0x0f`): Afraid / Panic (`78..=108`, `speed = 512`, one-shot).
    pub const COWER_PANIC: AnimationClip = AnimationClip::from_ps2_speed(78, 108, 512, false);
    /// `pmaria_anim[10]` (`0x00397108`, `id = 0x14`): Front damage flinch (`204..=218`, `speed = 1024`, one-shot).
    pub const FLINCH_DOWNED: AnimationClip = AnimationClip::from_ps2_speed(204, 218, 1024, false);
    /// `pmaria_anim[14]` (`0x00397138`, `id = 0x18`): Heavy damage / downed (`264..=293`, `speed = 512`, one-shot).
    pub const DOWNED_HEAVY: AnimationClip = AnimationClip::from_ps2_speed(264, 293, 512, false);

    /// Maria companion walk displacement per frame in PS2 world mm (`mar_sub_walk` `SLUS_202.28`
    /// `0x002253d0`: target `speed = 1.4` × `500.0` in `MariaUpdatePosition` `0x00227a30` =
    /// `700.0 mm/s`, divided by `WALK.fps = 22.5`).
    pub const WALK_ROOT_MOTION_PER_FRAME: f32 = (1.4 * 500.0) / Self::WALK.fps;
    /// Maria companion run displacement per frame in PS2 world mm (`mar_sub_run` `SLUS_202.28`
    /// `0x00225540`: target `speed = 3.5` × `500.0` in `MariaUpdatePosition` `0x00227a30` =
    /// `1750.0 mm/s`, divided by `RUN.fps = 26.25`).
    pub const RUN_ROOT_MOTION_PER_FRAME: f32 = (3.5 * 500.0) / Self::RUN.fps;
}

/// Clip definitions for Pyramid Head (`chr/red`, 45 bones, `red.anm`).
/// Keyframe ranges correspond 1:1 with authentic PS2/PC `RED_ANIM` (0x892fa0, `red_anim` 0x6dfc70).
pub struct PyramidHeadAnimClips;

impl PyramidHeadAnimClips {
    /// Authentic standing idle (frames 306..=323, 15 fps).
    pub const STAND: AnimationClip = AnimationClip::new(306, 323, 15.0, true);
    /// Authentic walking stride (frames 0..=29, 30 fps).
    pub const WALK: AnimationClip = AnimationClip::new(0, 29, 30.0, true);
    /// Great Knife heavy horizontal/cleave swing (frames 30..=96, 30 fps).
    pub const KNIFE_SWING: AnimationClip = AnimationClip::new(30, 96, 30.0, false);
    /// Great Knife overhead execution swing (frames 97..=216, 30 fps).
    pub const OVERHEAD_EXECUTION: AnimationClip = AnimationClip::new(97, 216, 30.0, false);
    /// One-handed neck grab lift (frames 256..=270, 15 fps).
    pub const CHOKE_LIFT: AnimationClip = AnimationClip::new(256, 270, 15.0, false);
    /// Authentic looping choke hold while James struggles (frames 271..=294, 30 fps, looping).
    pub const CHOKE_HOLD: AnimationClip = AnimationClip::new(271, 294, 30.0, true);
    /// Release after grab/struggle breakout (frames 295..=305, 30 fps).
    pub const CHOKE_RELEASE: AnimationClip = AnimationClip::new(295, 305, 30.0, false);

    /// Foot-planted walk stride per frame in PS2 world mm, measured from retail `red.mdl` +
    /// `red.anm` frames `0..=29` (30 frames) via `enSetTransWalk` (`SLUS_202.28` `0x00146850`) +
    /// `EnSkeletonData[4]` (`0x002a9b80`: foot bones `12, 13`): `410.63 mm / 30 = 13.688 mm/frame`.
    pub const WALK_ROOT_MOTION_PER_FRAME: f32 = 410.63 / 30.0;
    /// Great Knife horizontal swing hit window start frame (`SH2_ATTACK_LIST[50]` `0x00629000`: `30 + 21 = 51`).
    pub const ATTACK_HIT_START: u32 = attack_hit_window(Self::KNIFE_SWING, 50).0;
    /// Great Knife horizontal swing hit window end frame (`SH2_ATTACK_LIST[50]` `0x00629000`: `30 + 27 = 57`).
    pub const ATTACK_HIT_END: u32 = attack_hit_window(Self::KNIFE_SWING, 50).1;
    /// Great Knife overhead execution hit window start frame (`SH2_ATTACK_LIST[51]` `0x00629000`: `97 + 67 = 164`).
    pub const OVERHEAD_HIT_START: u32 = attack_hit_window(Self::OVERHEAD_EXECUTION, 51).0;
    /// Great Knife overhead execution hit window end frame (`SH2_ATTACK_LIST[51]` `0x00629000`: `97 + 71 = 168`).
    pub const OVERHEAD_HIT_END: u32 = attack_hit_window(Self::OVERHEAD_EXECUTION, 51).1;
}

/// Clip definitions for Twin Pyramid Heads / Spear PH (`chr/oni`, `oni.anm`, 360 frames).
///
/// Keyframe ranges extracted 1:1 from `SLUS_202.28` `EnONIAnime` (`0x0034c690`) -> `oni_anim`
/// (`0x00396ea0`, `enONIAnimeSet` `0x0022b970`, `m3_oni.c:133`).
pub struct TwinPyramidHeadAnimClips;

impl TwinPyramidHeadAnimClips {
    /// Standing idle (`EnONIAnime[0]` `0x1519`, frames `0..=17`, 30 fps, looping).
    pub const STAND: AnimationClip = AnimationClip::new(0, 17, 30.0, true);
    /// Forward spear march (`EnONIAnime[1]` `0x151a`, frames `18..=63`, 30 fps, looping).
    pub const WALK: AnimationClip = AnimationClip::new(18, 63, 30.0, true);
    /// Spear thrust (`EnONIAnime[3]` `0x151b`, frames `64..=102`, 30 fps, single-shot).
    pub const SPEAR_THRUST: AnimationClip = AnimationClip::new(64, 102, 30.0, false);
    /// Flinch damage (`EnONIAnime[7]` `0x151c`, frames `103..=127`, 30 fps, single-shot).
    pub const DAMAGE: AnimationClip = AnimationClip::new(103, 127, 30.0, false);
    /// Spear spin wind-up (`EnONIAnime[5]` `0x1521`, frames `223..=235`, 30 fps, single-shot).
    pub const SPIN_START: AnimationClip = AnimationClip::new(223, 235, 30.0, false);
    /// Spear spin loop (`EnONIAnime[4]` `0x1522`, frames `236..=264`, 30 fps, single-shot per loop).
    pub const SPIN_LOOP: AnimationClip = AnimationClip::new(236, 264, 30.0, false);
    /// Spear spin recovery (`EnONIAnime[6]` `0x1523`, frames `265..=277`, 30 fps, single-shot).
    pub const SPIN_END: AnimationClip = AnimationClip::new(265, 277, 30.0, false);
    /// Suicide pose (`EnONIAnime[12]` `0x1524`, frames `278..=306`, 30 fps, single-shot).
    pub const SUICIDE: AnimationClip = AnimationClip::new(278, 306, 30.0, false);
    /// Dead pose (`EnONIAnime[15]` `0x1527`, frames `358..=359`, 30 fps, single-shot).
    pub const DEAD: AnimationClip = AnimationClip::new(358, 359, 30.0, false);

    /// Foot-planted walk stride per frame in PS2 world mm (`WALK` 46 frames).
    pub const WALK_ROOT_MOTION_PER_FRAME: f32 = PyramidHeadAnimClips::WALK_ROOT_MOTION_PER_FRAME;
    /// Spear thrust hit window (`SH2_ATTACK_LIST[55]` `0x37` `0x00629000`: `64 + 17..=23`).
    pub const THRUST_HIT_START: u32 = attack_hit_window(Self::SPEAR_THRUST, 55).0;
    pub const THRUST_HIT_END: u32 = attack_hit_window(Self::SPEAR_THRUST, 55).1;
    /// Spear spin hit window (`SH2_ATTACK_LIST[56]` `0x38` `0x00629000`: `236 + 0..=28`).
    pub const SPIN_HIT_START: u32 = attack_hit_window(Self::SPIN_LOOP, 56).0;
    pub const SPIN_HIT_END: u32 = attack_hit_window(Self::SPIN_LOOP, 56).1;
}

/// Clip definitions for Abstract Daddy (`chr/pap`, 29 bones, `pap.anm`, 686 frames).
/// Keyframe ranges correspond 1:1 with authentic PS2/PC `PAP_ANIM` (0x892d90, `pap_anim` 0x6e0018).
pub struct AbstractDaddyAnimClips;

impl AbstractDaddyAnimClips {
    /// Authentic standing idle breathing (frames 0..=21, 15 fps).
    pub const STAND: AnimationClip = AnimationClip::new(0, 21, 15.0, true);
    /// Authentic forward walk / stalk (frames 22..=49, 30 fps).
    pub const WALK: AnimationClip = AnimationClip::new(22, 49, 30.0, true);
    /// Forward lunge attack grab (frames 50..=69, 30 fps).
    pub const LUNGE_GRAB: AnimationClip = AnimationClip::new(50, 69, 30.0, false);
    /// Authentic looping struggle hold while smothering/strangling James (frames 70..=93, 30 fps, looping).
    pub const STRUGGLE_HOLD: AnimationClip = AnimationClip::new(70, 93, 30.0, true);
    /// Breakout recoil / release after James breaks free (frames 94..=113, 30 fps).
    pub const STRUGGLE_RELEASE: AnimationClip = AnimationClip::new(94, 113, 30.0, false);
    /// Flinch from light weapon impact (frames 114..=126, 30 fps).
    pub const FLINCH: AnimationClip = AnimationClip::new(114, 126, 30.0, false);
    /// Stagger / heavy flinch (frames 127..=155, 30 fps).
    pub const HEAVY_FLINCH: AnimationClip = AnimationClip::new(127, 155, 30.0, false);
    /// Knockdown collapse onto floor (frames 294..=325, 30 fps).
    pub const KNOCKDOWN: AnimationClip = AnimationClip::new(294, 325, 30.0, false);
    /// Final death collapse (frames 604..=621, 30 fps).
    pub const DEATH: AnimationClip = AnimationClip::new(604, 621, 30.0, false);

    /// Foot-planted walk stride per frame in PS2 world mm, measured from retail `pap.mdl` +
    /// `pap.anm` frames `22..=49` (28 frames) via `enSetTransWalk` (`SLUS_202.28` `0x00146850`) +
    /// `EnSkeletonData[8]` (`0x002a9ba0`: foot bones `20, 24`): `563.99 mm / 28 = 20.142 mm/frame`.
    pub const WALK_ROOT_MOTION_PER_FRAME: f32 = 563.99 / 28.0;
    /// Forward lunge grab hit window start frame (`SH2_ATTACK_LIST[63]` `0x00629000`: `50 + 0 = 50`).
    pub const ATTACK_HIT_START: u32 = attack_hit_window(Self::LUNGE_GRAB, 63).0;
    /// Forward lunge grab hit window end frame (`SH2_ATTACK_LIST[63]` `0x00629000`: `50 + 19 = 69`).
    pub const ATTACK_HIT_END: u32 = attack_hit_window(Self::LUNGE_GRAB, 63).1;
}

/// Clip definitions for Flesh Lips (`chr/ike`, 16 bones, `ike.anm`, 541 frames).
/// Keyframe ranges correspond 1:1 with authentic PS2/PC `IKE_ANIM` (0x892ce0, `ike_anim` 0x6de2a8).
pub struct FleshLipsAnimClips;

impl FleshLipsAnimClips {
    /// Authentic hanging idle with swaying legs (frames 0..=22, 15 fps).
    pub const HANG_IDLE: AnimationClip = AnimationClip::new(0, 22, 15.0, true);
    /// Ceiling rail gliding approach (frames 0..=22, 30 fps).
    pub const GLIDE_ADVANCE: AnimationClip = AnimationClip::new(0, 22, 30.0, true);
    /// Attack grab: legs descend to grab James by the throat (frames 23..=54, 30 fps).
    pub const GRAB_DESCEND: AnimationClip = AnimationClip::new(23, 54, 30.0, false);
    /// Authentic looping choke hold while straddling and strangling James (frames 87..=110, 30 fps, looping).
    pub const CHOKE_HOLD: AnimationClip = AnimationClip::new(87, 110, 30.0, true);
    /// Release after struggle breakout (frames 111..=125, 30 fps).
    pub const RELEASE: AnimationClip = AnimationClip::new(111, 125, 30.0, false);
    /// Ceiling kick thrash (frames 466..=493, 30 fps).
    pub const KICK_THRASH: AnimationClip = AnimationClip::new(466, 493, 30.0, false);
    /// Flinch from gunfire (frames 126..=144, 30 fps).
    pub const FLINCH: AnimationClip = AnimationClip::new(126, 144, 30.0, false);
    /// Falling death from ceiling rails (frames 494..=516, 30 fps).
    pub const FALL_DEATH: AnimationClip = AnimationClip::new(494, 516, 30.0, false);

    /// Ceiling rail glide displacement per frame in PS2 world mm (`enIKEGetMoveSpeed` `SLUS_202.28`
    /// `0x00153280`: base speed `500.0 mm/s` divided by `GLIDE_ADVANCE.fps = 30.0`; difficulty
    /// table `0x002aa3e0`).
    pub const SWING_ROOT_MOTION_PER_FRAME: f32 = 500.0 / Self::GLIDE_ADVANCE.fps;
    /// Grab descend hit window start frame (`SH2_ATTACK_LIST[60]` `0x00629000`: `23 + 28 = 51`).
    pub const ATTACK_HIT_START: u32 = attack_hit_window(Self::GRAB_DESCEND, 60).0;
    /// Grab descend hit window end frame (`SH2_ATTACK_LIST[60]` `0x00629000`: `23 + 31 = 54`).
    pub const ATTACK_HIT_END: u32 = attack_hit_window(Self::GRAB_DESCEND, 60).1;
    /// Ceiling kick/lunge hit window start frame (`SH2_ATTACK_LIST[62]` `0x00629000`, `en_ike.c:739`: `466 + 11 = 477`).
    pub const KICK_HIT_START: u32 = attack_hit_window(Self::KICK_THRASH, 62).0;
    /// Ceiling kick/lunge hit window end frame (`SH2_ATTACK_LIST[62]` `0x00629000`, `en_ike.c:739`: `466 + 14 = 480`).
    pub const KICK_HIT_END: u32 = attack_hit_window(Self::KICK_THRASH, 62).1;
}

/// Clip definitions for Mandarin (`chr/arm`, 15 bones, `arm.anm`, 405 frames).
/// Keyframe ranges correspond 1:1 with authentic PS2/PC `ARM_ANIM` (0x892e20, `arm_anim` 0x6df9a0).
pub struct MandarinAnimClips;

impl MandarinAnimClips {
    /// Hanging idle below floor grates (frames 0..=48, 15 fps).
    pub const HANG_IDLE: AnimationClip = AnimationClip::new(0, 48, 15.0, true);
    /// Hand-over-hand under-grate crawl step 1 (frames 49..=65, 30 fps).
    pub const CRAWL: AnimationClip = AnimationClip::new(49, 65, 30.0, true);
    /// Tentacle strike upwards through floor grate (frames 83..=99, 30 fps).
    pub const TENTACLE_STRIKE: AnimationClip = AnimationClip::new(83, 99, 30.0, false);
    /// Flinch (frames 117..=132, 30 fps).
    pub const FLINCH: AnimationClip = AnimationClip::new(117, 132, 30.0, false);
    /// Death fall / drop (frames 273..=338, 30 fps).
    pub const KNOCKDOWN: AnimationClip = AnimationClip::new(273, 338, 30.0, false);

    /// Hand-planted crawl displacement per frame in PS2 world mm, measured from retail `arm.mdl` +
    /// `arm.anm` frames `49..=65` (17 frames) via `enARMTrans` (`SLUS_202.28` `0x00144730`) +
    /// `enARMGetHandPos` (`0x0023aa10`, bones `11, 12`, local `x = 550.0 mm`): `597.42 mm / 17 = 35.142 mm/frame`.
    pub const CRAWL_ROOT_MOTION_PER_FRAME: f32 = 597.42 / 17.0;
    /// Tentacle strike hit window start frame (`SH2_ATTACK_LIST[70]` / `[71]` `0x00629000`,
    /// `en_arm.c:337,340`: `83 + 0 = 83`; note `[62]` is Flesh Lips, not Mandarin).
    pub const ATTACK_HIT_START: u32 = attack_hit_window(Self::TENTACLE_STRIKE, 70).0;
    /// Tentacle strike hit window end frame (`SH2_ATTACK_LIST[70]` / `[71]` `0x00629000`,
    /// `en_arm.c:337,340`: `83 + 16 = 99`).
    pub const ATTACK_HIT_END: u32 = attack_hit_window(Self::TENTACLE_STRIKE, 70).1;
}

/// Clip definitions for Creeper cockroach swarm (`chr/tyu`, 22 bones, `tyu.anm`, 8 frames;
/// `SLUS_202.28` `EnTYUAnime` `0x002ab298` & `tyu_anim` `0x00396cf0` [12-byte zero sentinel at
/// `[0]`, `aid 5201` at `[1]` `0x00396cfc`, `aid 5202` at `[2]` `0x00396d08`]; retail PC
/// `sh2pc.exe` `0x006b21d4` / `0x006eacc8` omits the sentinel with `5201` at `[0]` and `5202` at `[1]`).
pub struct CreeperAnimClips;

impl CreeperAnimClips {
    /// Slot `0` (`aid 5201` / `0x1451`): static 1-frame pose (`0..=0`, speed `2048` = `30.0 fps`,
    /// non-looping; `SLUS_202.28` `tyu_anim[1]` `0x00396cfc` / `sh2pc.exe` `0x006eacc8`).
    /// Used when `enTYUInitData` (`0x00165000` L82-85) spawns `subtype == 5` (`Dead`) without
    /// calling `enTYUAnimeSet(work, 1)`.
    pub const IDLE: AnimationClip = AnimationClip::from_ps2_speed(0, 0, 2048, false);
    /// Slot `1` (`aid 5202` / `0x1452`): 8-frame scuttle loop (`0..=7`, speed `2048` = `30.0 fps`,
    /// looping; `SLUS_202.28` `tyu_anim[2]` `0x00396d08` / `sh2pc.exe` `0x006eacd4`).
    pub const SCUTTLE: AnimationClip = AnimationClip::from_ps2_speed(0, 7, 2048, true);
    /// Non-looping 8-frame bite clip alias (`0..=7`, speed `2048` = `30.0 fps`).
    pub const BITE: AnimationClip = AnimationClip::from_ps2_speed(0, 7, 2048, false);

    /// Scuttle displacement per frame in PS2 world mm (`enTYUGetSpeed` `SLUS_202.28` `0x00167bf0`:
    /// base speed `1250.0 mm/s` divided by `SCUTTLE.fps = 30.0`; difficulty table `0x002ab350`).
    pub const SCUTTLE_ROOT_MOTION_PER_FRAME: f32 = 1250.0 / Self::SCUTTLE.fps;
}

/// Clip definitions for Mary / Maria Final Boss (`chr/bos`, 45 bones, `bos.anm`, 228 frames).
/// Keyframe ranges correspond 1:1 with authentic PS2/PC `BOS_ANIM` (0x892e80, `bos_anim` 0x6de5b8).
pub struct MaryBossAnimClips;

impl MaryBossAnimClips {
    /// Authentic hovering idle in cage (frames 0..=58, 15 fps).
    pub const HOVER_IDLE: AnimationClip = AnimationClip::new(0, 58, 15.0, true);
    /// Forward lunge to catch James (frames 59..=73, 30 fps, PS2 aid 5802).
    pub const LUNGE_CATCH: AnimationClip = AnimationClip::new(59, 73, 30.0, false);
    /// Lift / carry James upward (frames 74..=88, 15 fps, speed 1024, PS2 aid 5803).
    pub const LIFT_CARRY: AnimationClip = AnimationClip::new(74, 88, 15.0, false);
    /// Authentic looping choke hold while strangling James (frames 89..=112, 30 fps, looping, PS2 aid 5804).
    pub const CHOKE_HOLD: AnimationClip = AnimationClip::new(89, 112, 30.0, true);
    /// Release after struggle breakout (frames 113..=136, 30 fps, PS2 aid 5805).
    pub const RELEASE: AnimationClip = AnimationClip::new(113, 136, 30.0, false);
    /// Flinch reaction (frames 137..=145, 30 fps, PS2 aid 5806).
    pub const FLINCH: AnimationClip = AnimationClip::new(137, 145, 30.0, false);
    /// Stagger reaction (frames 146..=172, 30 fps, PS2 aid 5807).
    pub const STAGGER: AnimationClip = AnimationClip::new(146, 172, 30.0, false);
    /// Death fall (frames 173..=196, 30 fps, PS2 aid 5808).
    pub const DEATH_FALL: AnimationClip = AnimationClip::new(173, 196, 30.0, false);
    /// Defeated body on floor (frames 197..=227, 30 fps, PS2 aid 5809).
    pub const FLOOR_BODY: AnimationClip = AnimationClip::new(197, 227, 30.0, true);

    /// Hover glide displacement per frame in PS2 world mm (`enBOSGetMoveSpeed` `SLUS_202.28`
    /// `0x00141270`: base speed `500.0 mm/s` divided by `HOVER_IDLE.fps = 15.0`; difficulty table
    /// `0x002a9b10`).
    pub const HOVER_ROOT_MOTION_PER_FRAME: f32 = 500.0 / Self::HOVER_IDLE.fps;
    /// Strangle lunge catch hit window start frame (`SH2_ATTACK_LIST[65]` `0x00629000`: `59 + 11 = 70`).
    pub const ATTACK_HIT_START: u32 = attack_hit_window(Self::LUNGE_CATCH, 65).0;
    /// Strangle lunge catch hit window end frame (`SH2_ATTACK_LIST[65]` `0x00629000`: `59 + 14 = 73`).
    pub const ATTACK_HIT_END: u32 = attack_hit_window(Self::LUNGE_CATCH, 65).1;
}
