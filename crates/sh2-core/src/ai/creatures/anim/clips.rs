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
    pub const STAND: AnimationClip = AnimationClip::from_ps2_speed(0, 14, 2048, true);
    /// `slot 0x01` (`aid 5002`, `scu_anim[2]` @ `0x0038c8e8`: 31 frames, speed `2048` = 30 fps).
    pub const WALK: AnimationClip = AnimationClip::from_ps2_speed(15, 45, 2048, true);
    /// `slot 0x03` (`aid 5003`, `scu_anim[3]` @ `0x0038c8f4`: 17 frames, speed `2048` = 30 fps).
    pub const PRONE_CRAWL: AnimationClip = AnimationClip::from_ps2_speed(46, 62, 2048, true);
    /// `slot 0x04` (`aid 5005`, `scu_anim[5]` @ `0x0038c90c`: 24 frames, speed `2048` = 30 fps).
    pub const ACID_SPRAY: AnimationClip = AnimationClip::from_ps2_speed(77, 100, 2048, false);
    /// `slot 0x05` (`aid 5007`, `scu_anim[7]` @ `0x0038c924`): light hit flinch (`101..=120`, `2048`).
    pub const FLINCH: AnimationClip = AnimationClip::from_ps2_speed(101, 120, 2048, false);
    /// `slot 0x0e` (`aid 5015`, `scu_anim[15]` @ `0x0038c984`): knockdown collapse fall (`315..=337`, `2048`).
    pub const KNOCKDOWN: AnimationClip = AnimationClip::from_ps2_speed(315, 337, 2048, false);
    /// `slot 0x18` (`aid 5028`, `scu_anim[28]` @ `0x0038ca20`): downed floor-writhe loop (`675..=689`, `2048`).
    pub const WRITHING: AnimationClip = AnimationClip::from_ps2_speed(675, 689, 2048, true);
    /// `slot 0x16` (`aid 5024`, `scu_anim[24]` @ `0x0038c9f0`): recovery get-up (`537..=583`, `2048`).
    pub const RECOVERY: AnimationClip = AnimationClip::from_ps2_speed(537, 583, 2048, false);
    /// `slot 0x1a` (`aid 5033`, `scu_anim[33]` @ `0x0038ca5c`): static dead pose (`367..=367`, `2048`).
    pub const DEAD: AnimationClip = AnimationClip::from_ps2_speed(367, 367, 2048, false);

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
    pub const STAY: AnimationClip = AnimationClip::from_ps2_speed(0, 23, 2048, true);
    /// `slot 0x01` (`aid 5102`, `mkn_anim[2]` @ `0x0038ae88`: 31 frames, speed `2048` = 30 fps).
    pub const WALK: AnimationClip = AnimationClip::from_ps2_speed(24, 54, 2048, true);
    /// `slot 0x03` (`aid 5103`, `mkn_anim[3]` @ `0x0038ae94`: 35 frames, speed `2048` = 30 fps).
    pub const ARM_SWING: AnimationClip = AnimationClip::from_ps2_speed(55, 89, 2048, false);
    /// `slot 0x04` (`aid 5104`, `mkn_anim[4]` @ `0x0038aea0`: 35 frames, speed `2048` = 30 fps).
    pub const KICK: AnimationClip = AnimationClip::from_ps2_speed(90, 124, 2048, false);
    /// `slot 0x05` (`aid 5105`, `mkn_anim[5]` @ `0x0038aeac`): light hit flinch (`125..=142`, `2048`).
    pub const FLINCH: AnimationClip = AnimationClip::from_ps2_speed(125, 142, 2048, false);
    /// `slot 0x0e` (`aid 5113`, `mkn_anim[13]` @ `0x0038af0c`): knockdown collapse fall (`324..=339`, `1500`).
    pub const KNOCKDOWN: AnimationClip = AnimationClip::from_ps2_speed(324, 339, 1500, false);
    /// `slot 0x18` (`aid 5126`, `mkn_anim[26]` @ `0x0038afa8`): downed floor-writhe loop (`662..=677`, `2048`).
    pub const WRITHING: AnimationClip = AnimationClip::from_ps2_speed(662, 677, 2048, true);
    /// `slot 0x16` (`aid 5122`, `mkn_anim[22]` @ `0x0038af78`): recovery get-up (`515..=564`, `2048`).
    pub const RECOVERY: AnimationClip = AnimationClip::from_ps2_speed(515, 564, 2048, false);
    /// `slot 0x1a` (`aid 5134`, `mkn_anim[34]` @ `0x0038b008`): static dead pose (`371..=371`, `2048`).
    pub const DEAD: AnimationClip = AnimationClip::from_ps2_speed(371, 371, 2048, false);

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
    pub const STAND: AnimationClip = AnimationClip::from_ps2_speed(0, 16, 2048, true);
    /// `slot 0x01` (`aid 5502`, `nse_anim[2]` @ `0x003965c8`): twitch walk (`17..=50`, `2048`).
    pub const TWITCH_WALK: AnimationClip = AnimationClip::from_ps2_speed(17, 50, 2048, true);
    /// `slot 0x03` (`aid 5503`, `nse_anim[3]` @ `0x003965d4`): pipe swing attack (`51..=82`, `2048`).
    pub const PIPE_SWING: AnimationClip = AnimationClip::from_ps2_speed(51, 82, 2048, false);
    /// `slot 0x04` (`aid 5504`, `nse_anim[4]` @ `0x003965e0`): lunge pipe swing attack (`83..=116`, `2048`).
    pub const LUNGE_SWING: AnimationClip = AnimationClip::from_ps2_speed(83, 116, 2048, false);
    /// `slot 0x05` (`aid 5505`, `nse_anim[5]` @ `0x003965ec`): light hit flinch (`117..=135`, `2048`).
    pub const FLINCH: AnimationClip = AnimationClip::from_ps2_speed(117, 135, 2048, false);
    /// `slot 0x0e` (`aid 5513`, `nse_anim[13]` @ `0x0039664c`): knockdown collapse fall (`347..=367`, `2048`).
    pub const KNOCKDOWN: AnimationClip = AnimationClip::from_ps2_speed(347, 367, 2048, false);
    /// `slot 0x18` (`aid 5524`, `nse_anim[24]` @ `0x003966d0`): downed floor-writhe loop (`643..=657`, `2048`).
    pub const WRITHING: AnimationClip = AnimationClip::from_ps2_speed(643, 657, 2048, true);
    /// `slot 0x16` (`aid 5522`, `nse_anim[22]` @ `0x003966b8`): recovery get-up (`593..=631`, `2048`).
    pub const RECOVERY: AnimationClip = AnimationClip::from_ps2_speed(593, 631, 2048, false);
    /// `slot 0x1a` (`aid 5526`, `nse_anim[26]` @ `0x003966e8`): static dead pose (`418..=418`, `2048`).
    pub const DEAD: AnimationClip = AnimationClip::from_ps2_speed(418, 418, 2048, false);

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
/// Keyframe ranges & speeds verified 1:1 with `SLUS_202.28` `EnREDAnime` (`0x002aa9a0`) /
/// `red_anim` (`0x0038c5f0`) and retail PC `sh2pc.exe` (`0x008903b8` / `0x006b2204`, 0 diffs).
pub struct PyramidHeadAnimClips;

impl PyramidHeadAnimClips {
    /// Authentic standing idle (`EnREDAnime[2]` `aid 5310`, frames `306..=323`, speed `2048` = `30.0` fps).
    pub const STAND: AnimationClip = AnimationClip::from_ps2_speed(306, 323, 2048, true);
    /// Authentic walking stride (`EnREDAnime[1]` `aid 5302`, frames `0..=29`, speed `1280` = `18.75` fps).
    pub const WALK: AnimationClip = AnimationClip::from_ps2_speed(0, 29, 1280, true);
    /// Great Knife heavy horizontal/cleave swing (`EnREDAnime[3]` `aid 5303`, frames `30..=96`, `30.0` fps).
    pub const KNIFE_SWING: AnimationClip = AnimationClip::from_ps2_speed(30, 96, 2048, false);
    /// Great Knife overhead execution swing (`EnREDAnime[4]` `aid 5304`, frames `97..=216`, `30.0` fps).
    pub const OVERHEAD_EXECUTION: AnimationClip =
        AnimationClip::from_ps2_speed(97, 216, 2048, false);
    /// Close-range shove / quick-swing (`EnREDAnime[5]` `aid 5305`, frames `217..=244`, `30.0` fps).
    pub const SHOVE: AnimationClip = AnimationClip::from_ps2_speed(217, 244, 2048, false);
    /// Seize grab reach-out (`EnREDAnime[6]` `aid 5306`, frames `245..=255`, `30.0` fps; `enREDCtrlSeize sub 0/1`).
    pub const SEIZE_REACH: AnimationClip = AnimationClip::from_ps2_speed(245, 255, 2048, false);
    /// One-handed neck grab lift (`EnREDAnime[7]` `aid 5307`, frames `256..=270`, speed `1024` = `15.0` fps).
    pub const CHOKE_LIFT: AnimationClip = AnimationClip::from_ps2_speed(256, 270, 1024, false);
    /// Authentic looping choke hold while James struggles (`EnREDAnime[8]` `aid 5308`, frames `271..=294`, `30.0` fps).
    pub const CHOKE_HOLD: AnimationClip = AnimationClip::from_ps2_speed(271, 294, 2048, true);
    /// Release after grab/struggle breakout (`EnREDAnime[9]` `aid 5309`, frames `295..=305`, `30.0` fps).
    pub const CHOKE_RELEASE: AnimationClip = AnimationClip::from_ps2_speed(295, 305, 2048, false);
    /// Event idle behind bars (`EnREDAnime[10]` `aid 5311`, frames `324..=372`, `30.0` fps; `enREDCtrlEvent`).
    pub const EVENT_IDLE_BARS: AnimationClip = AnimationClip::from_ps2_speed(324, 372, 2048, true);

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
    /// Close-range shove hit window (`SH2_ATTACK_LIST[52]` `0x34` `0x00629000`: `217 + 7..=10 = 224..=227`).
    pub const SHOVE_HIT_START: u32 = attack_hit_window(Self::SHOVE, 52).0;
    pub const SHOVE_HIT_END: u32 = attack_hit_window(Self::SHOVE, 52).1;
    /// Seize grab reach hit window (`SH2_ATTACK_LIST[53]` `0x35` `0x00629000`: `245 + 8..=10 = 253..=255`).
    pub const SEIZE_HIT_START: u32 = attack_hit_window(Self::SEIZE_REACH, 53).0;
    pub const SEIZE_HIT_END: u32 = attack_hit_window(Self::SEIZE_REACH, 53).1;
}

/// Clip definitions for Twin Pyramid Heads / Spear PH (`chr/oni`, `oni.anm`, 360 frames).
///
/// Keyframe ranges & speeds verified 1:1 from `SLUS_202.28` `EnONIAnime` (`0x0034c690`) /
/// `oni_anim` (`0x00396ea0`) and retail PC `sh2pc.exe` (`0x00890270` / `0x006b22ec`, 0 diffs).
pub struct TwinPyramidHeadAnimClips;

impl TwinPyramidHeadAnimClips {
    /// Standing idle (`EnONIAnime[0/2]` `aid 5401`, frames `0..=17`, `30.0` fps, looping).
    pub const STAND: AnimationClip = AnimationClip::from_ps2_speed(0, 17, 2048, true);
    /// Forward spear march (`EnONIAnime[1]` `aid 5402`, frames `18..=63`, `30.0` fps, looping).
    pub const WALK: AnimationClip = AnimationClip::from_ps2_speed(18, 63, 2048, true);
    /// Spear thrust (`EnONIAnime[3]` `aid 5403`, frames `64..=102`, `30.0` fps, single-shot).
    pub const SPEAR_THRUST: AnimationClip = AnimationClip::from_ps2_speed(64, 102, 2048, false);
    /// Flinch damage: Shotgun/Rifle back (`EnONIAnime[7]` `aid 5404`, frames `103..=127`, `30.0` fps).
    pub const DAMAGE: AnimationClip = AnimationClip::from_ps2_speed(103, 127, 2048, false);
    /// Flinch damage: Shotgun/Rifle front (`EnONIAnime[8]` `aid 5405`, frames `128..=149`, `30.0` fps).
    pub const DAMAGE_SHOT_FRONT: AnimationClip =
        AnimationClip::from_ps2_speed(128, 149, 2048, false);
    /// Flinch damage: Plank/Pipe heavy (`EnONIAnime[9]` `aid 5406`, frames `150..=171`, `30.0` fps).
    pub const DAMAGE_MELEE_HEAVY: AnimationClip =
        AnimationClip::from_ps2_speed(150, 171, 2048, false);
    /// Flinch damage: Pipe stab back (`EnONIAnime[10]` `aid 5407`, frames `172..=200`, `30.0` fps).
    pub const DAMAGE_STAB_BACK: AnimationClip =
        AnimationClip::from_ps2_speed(172, 200, 2048, false);
    /// Flinch damage: Pipe stab front (`EnONIAnime[11]` `aid 5408`, frames `201..=222`, `30.0` fps).
    pub const DAMAGE_STAB_FRONT: AnimationClip =
        AnimationClip::from_ps2_speed(201, 222, 2048, false);
    /// Spear spin wind-up (`EnONIAnime[5]` `aid 5409`, frames `223..=235`, `30.0` fps, single-shot).
    pub const SPIN_START: AnimationClip = AnimationClip::from_ps2_speed(223, 235, 2048, false);
    /// Spear spin loop (`EnONIAnime[4]` `aid 5410`, frames `236..=264`, `30.0` fps).
    pub const SPIN_LOOP: AnimationClip = AnimationClip::from_ps2_speed(236, 264, 2048, false);
    /// Spear spin recovery (`EnONIAnime[6]` `aid 5411`, frames `265..=277`, `30.0` fps, single-shot).
    pub const SPIN_END: AnimationClip = AnimationClip::from_ps2_speed(265, 277, 2048, false);
    /// Flinch damage: Great Knife horiz left (`EnONIAnime[12]` `aid 5412`, frames `278..=306`).
    pub const DAMAGE_KNIFE_LEFT: AnimationClip =
        AnimationClip::from_ps2_speed(278, 306, 2048, false);
    /// Flinch damage: Great Knife horiz right (`EnONIAnime[13]` `aid 5413`, frames `307..=335`).
    pub const DAMAGE_KNIFE_RIGHT: AnimationClip =
        AnimationClip::from_ps2_speed(307, 335, 2048, false);
    /// Flinch damage: Great Knife overhead (`EnONIAnime[14]` `aid 5414`, frames `336..=357`).
    pub const DAMAGE_KNIFE_OVERHEAD: AnimationClip =
        AnimationClip::from_ps2_speed(336, 357, 2048, false);
    /// Suicide arrival stand (`EnONIAnime[2]` `aid 5401`, frames `0..=17`, `enONICtrlSuicide` `0x0022ac80:1170`).
    pub const SUICIDE: AnimationClip = Self::STAND;
    /// Dead static pose (`EnONIAnime[15]` `aid 5415`, frames `358..=359`, `30.0` fps).
    pub const DEAD: AnimationClip = AnimationClip::from_ps2_speed(358, 359, 2048, false);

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
/// Verified 1:1 with `SLUS_202.28` `EnPAPAnime` (`0x002aa7b0`) / `pap_anim` (`0x0038b080`)
/// and retail PC `sh2pc.exe` (`0x00890070` / `0x006b2704`, all 28 clips `speed = 2048` = `30.0` fps).
pub struct AbstractDaddyAnimClips;

impl AbstractDaddyAnimClips {
    /// Authentic standing idle breathing (`EnPAPAnime[2]` `aid 5701`, frames `0..=21`, `30.0` fps).
    pub const STAND: AnimationClip = AnimationClip::from_ps2_speed(0, 21, 2048, true);
    /// Authentic forward walk / stalk (`EnPAPAnime[1]` `aid 5702`, frames `22..=49`, `30.0` fps).
    pub const WALK: AnimationClip = AnimationClip::from_ps2_speed(22, 49, 2048, true);
    /// Forward lunge attack grab (`EnPAPAnime[0x1c]` `aid 5703`, frames `50..=69`, `30.0` fps).
    pub const LUNGE_GRAB: AnimationClip = AnimationClip::from_ps2_speed(50, 69, 2048, false);
    /// Authentic looping struggle hold (`EnPAPAnime[3]` `aid 5704`, frames `70..=93`, `30.0` fps).
    pub const STRUGGLE_HOLD: AnimationClip = AnimationClip::from_ps2_speed(70, 93, 2048, true);
    /// Breakout recoil / release (`EnPAPAnime[0x1d]` `aid 5705`, frames `94..=113`, `30.0` fps).
    pub const STRUGGLE_RELEASE: AnimationClip = AnimationClip::from_ps2_speed(94, 113, 2048, false);
    /// Flinch from light weapon impact (`aid 5706`, frames `114..=126`, `30.0` fps).
    pub const FLINCH: AnimationClip = AnimationClip::from_ps2_speed(114, 126, 2048, false);
    /// Stagger / heavy flinch (`aid 5707`, frames `127..=155`, `30.0` fps).
    pub const HEAVY_FLINCH: AnimationClip = AnimationClip::from_ps2_speed(127, 155, 2048, false);
    /// Knockdown collapse onto floor (`frames 294..=325`, `30.0` fps).
    pub const KNOCKDOWN: AnimationClip = AnimationClip::from_ps2_speed(294, 325, 2048, false);
    /// Get-up recovery from floor (`EnPAPAnime[0x17]` `aid 5722`, frames `522..=554`, `30.0` fps).
    pub const GET_UP: AnimationClip = AnimationClip::from_ps2_speed(522, 554, 2048, false);
    /// Floor writhe / Angela-room event pose (`EnPAPAnime[0x19]` `aid 5723`, frames `555..=572`, `30.0` fps).
    pub const FLOOR_WRITHE: AnimationClip = AnimationClip::from_ps2_speed(555, 572, 2048, true);
    /// 180° quick-turn (`EnPAPAnime[0x1e]` `aid 5724`, frames `573..=603`, `30.0` fps).
    pub const QUICK_TURN: AnimationClip = AnimationClip::from_ps2_speed(573, 603, 2048, false);
    /// Final death collapse (`EnPAPAnime[0x1b]` `aid 5725`, frames `604..=621`, `30.0` fps).
    pub const DEATH: AnimationClip = AnimationClip::from_ps2_speed(604, 621, 2048, false);
    /// Rear lunge grab (`EnPAPAnime[0x1f]` `aid 5726`, frames `622..=641`, `30.0` fps).
    pub const REAR_LUNGE_GRAB: AnimationClip = AnimationClip::from_ps2_speed(622, 641, 2048, false);
    /// Rear smother hold (`EnPAPAnime[4]` `aid 5727`, frames `642..=665`, `30.0` fps).
    pub const REAR_STRUGGLE_HOLD: AnimationClip =
        AnimationClip::from_ps2_speed(642, 665, 2048, true);
    /// Rear smother release (`EnPAPAnime[0x20]` `aid 5728`, frames `666..=685`, `30.0` fps).
    pub const REAR_STRUGGLE_RELEASE: AnimationClip =
        AnimationClip::from_ps2_speed(666, 685, 2048, false);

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
/// Verified 1:1 with `SLUS_202.28` `EnIKEAnime` (`0x002aa2a0`) / `ike_anim` (`0x0038aac0`)
/// and retail PC `sh2pc.exe` (`0x008900f8` / `0x006b2574`).
pub struct FleshLipsAnimClips;

impl FleshLipsAnimClips {
    /// Authentic hanging idle with swaying legs (`EnIKEAnime[0/1]` `aid 5601`, frames `0..=22`, `30.0` fps).
    pub const HANG_IDLE: AnimationClip = AnimationClip::from_ps2_speed(0, 22, 2048, true);
    /// Ceiling rail gliding approach (`EnIKEAnime[1]` `aid 5601`, frames `0..=22`, `30.0` fps).
    pub const GLIDE_ADVANCE: AnimationClip = AnimationClip::from_ps2_speed(0, 22, 2048, true);
    /// Attack grab: legs descend to grab James (`EnIKEAnime[2]` `aid 5602`, frames `23..=54`, `30.0` fps).
    pub const GRAB_DESCEND: AnimationClip = AnimationClip::from_ps2_speed(23, 54, 2048, false);
    /// Grab latch / lift (`EnIKEAnime[3]` `aid 5603`, PC frames `55..=69`, speed `1024` = `15.0` fps).
    pub const GRAB_LATCH: AnimationClip = AnimationClip::from_ps2_speed(55, 69, 1024, false);
    /// Grab miss / whiff recovery (`EnIKEAnime[6]` `aid 5604`, frames `71..=86`, `30.0` fps).
    pub const GRAB_WHIFF: AnimationClip = AnimationClip::from_ps2_speed(71, 86, 2048, false);
    /// Authentic looping choke hold (`EnIKEAnime[4]` `aid 5605`, frames `87..=110`, `30.0` fps).
    pub const CHOKE_HOLD: AnimationClip = AnimationClip::from_ps2_speed(87, 110, 2048, true);
    /// Release after struggle breakout (`EnIKEAnime[5]` `aid 5606`, frames `111..=125`, `30.0` fps).
    pub const RELEASE: AnimationClip = AnimationClip::from_ps2_speed(111, 125, 2048, false);
    /// Ceiling kick thrash (`EnIKEAnime[7]` `aid 5619`, frames `466..=493`, `30.0` fps; `IkeState::Attack2`).
    pub const KICK_THRASH: AnimationClip = AnimationClip::from_ps2_speed(466, 493, 2048, false);
    /// Flinch from gunfire (`EnIKEAnime[8]` `aid 5607`, frames `126..=144`, `30.0` fps).
    pub const FLINCH: AnimationClip = AnimationClip::from_ps2_speed(126, 144, 2048, false);
    /// Falling death from ceiling rails (`EnIKEAnime[0x14]` `aid 5620`, frames `494..=516`, `30.0` fps).
    pub const FALL_DEATH: AnimationClip = AnimationClip::from_ps2_speed(494, 516, 2048, false);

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
/// Keyframe ranges & speeds verified 1:1 with `SLUS_202.28` `EnARMAnime` (`0x0034e9d0`) /
/// `arm_anim` (`0x00399080`) and retail PC `sh2pc.exe` `arm_anim` (`0x006b29e4`, 0 diffs).
pub struct MandarinAnimClips;

impl MandarinAnimClips {
    /// Hanging idle below floor grates (`EnARMAnime[1]` `aid 5251`, `0..=48`, speed `2048` = `30.0` fps, looping).
    pub const HANG_IDLE: AnimationClip = AnimationClip::from_ps2_speed(0, 48, 2048, true);
    /// Left-hand under-grate crawl step (`EnARMAnime[2]` `aid 5252`, `49..=65`, `30.0` fps, non-looping;
    /// `enARMCtrlWander` `0x00239a00` & `enARMCtrlTurn` `0x00239d50` advance on `*(i32*)(work+0x14) == -1`).
    pub const CRAWL: AnimationClip = AnimationClip::from_ps2_speed(49, 65, 2048, false);
    /// Right-hand under-grate crawl step (`EnARMAnime[3]` `aid 5253`, `66..=82`, `30.0` fps, non-looping).
    pub const CRAWL_RIGHT: AnimationClip = AnimationClip::from_ps2_speed(66, 82, 2048, false);
    /// Left-hand tentacle strike upwards through floor grate (`EnARMAnime[4]` `aid 5254`, `83..=99`, `30.0` fps).
    pub const TENTACLE_STRIKE: AnimationClip = AnimationClip::from_ps2_speed(83, 99, 2048, false);
    /// Right-hand tentacle strike upwards through floor grate (`EnARMAnime[5]` `aid 5255`, `100..=116`, `30.0` fps).
    pub const TENTACLE_STRIKE_RIGHT: AnimationClip =
        AnimationClip::from_ps2_speed(100, 116, 2048, false);
    /// Flinch (`EnARMAnime[6]` `aid 5256`, `117..=132`, `30.0` fps).
    pub const FLINCH: AnimationClip = AnimationClip::from_ps2_speed(117, 132, 2048, false);
    /// Death fall / drop (`EnARMAnime[12]` `aid 5262`, `273..=338`, `30.0` fps).
    pub const KNOCKDOWN: AnimationClip = AnimationClip::from_ps2_speed(273, 338, 2048, false);

    /// Left hand-planted displacement per frame in PS2 world mm, measured from retail `arm.mdl` +
    /// `arm.anm` frames `49..=65` (`CRAWL`) and `83..=99` (`TENTACLE_STRIKE`) (17 frames each) via
    /// `enARMTrans` (`SLUS_202.28` `0x00144730`) + `enARMGetHandPos` (`0x0023aa10`, bone `11`,
    /// local `x = 550.0 mm`): `597.42 mm / 17 = 35.142 mm/frame`.
    pub const CRAWL_ROOT_MOTION_PER_FRAME: f32 = 597.42 / 17.0;
    /// Right hand-planted displacement per frame in PS2 world mm, measured from retail `arm.mdl` +
    /// `arm.anm` frames `66..=82` (`CRAWL_RIGHT`) and `100..=116` (`TENTACLE_STRIKE_RIGHT`)
    /// (17 frames each) via `enARMTrans` (`0x00144730`) + `enARMGetHandPos` (`0x0023aa10`,
    /// bone `12`, local `x = 550.0 mm`): `579.13 mm / 17 = 34.066 mm/frame`.
    pub const CRAWL_RIGHT_ROOT_MOTION_PER_FRAME: f32 = 579.13 / 17.0;
    /// Left tentacle strike hit window start frame (`SH2_ATTACK_LIST[70]` `0x00629000`, `en_arm.c:337`: `83 + 0 = 83`).
    pub const ATTACK_HIT_START: u32 = attack_hit_window(Self::TENTACLE_STRIKE, 70).0;
    /// Left tentacle strike hit window end frame (`SH2_ATTACK_LIST[70]` `0x00629000`, `en_arm.c:337`: `83 + 16 = 99`).
    pub const ATTACK_HIT_END: u32 = attack_hit_window(Self::TENTACLE_STRIKE, 70).1;
    /// Right tentacle strike hit window start frame (`SH2_ATTACK_LIST[71]` `0x00629000`, `en_arm.c:340`: `100 + 0 = 100`).
    pub const ATTACK_RIGHT_HIT_START: u32 = attack_hit_window(Self::TENTACLE_STRIKE_RIGHT, 71).0;
    /// Right tentacle strike hit window end frame (`SH2_ATTACK_LIST[71]` `0x00629000`, `en_arm.c:340`: `100 + 16 = 116`).
    pub const ATTACK_RIGHT_HIT_END: u32 = attack_hit_window(Self::TENTACLE_STRIKE_RIGHT, 71).1;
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
/// Verified 1:1 with `SLUS_202.28` `EnBOSAnime` (`0x002a9a60`) / `bos_anim` (`0x00396d20`)
/// and retail PC `sh2pc.exe` (`0x00890028` / `0x006b2a9c`).
pub struct MaryBossAnimClips;

impl MaryBossAnimClips {
    /// Authentic hovering idle in cage (`EnBOSAnime[0/1]` `aid 5801`, frames `0..=58`, `30.0` fps).
    pub const HOVER_IDLE: AnimationClip = AnimationClip::from_ps2_speed(0, 58, 2048, true);
    /// Forward lunge to catch James (`EnBOSAnime[2]` `aid 5802`, frames `59..=73`, `30.0` fps).
    pub const LUNGE_CATCH: AnimationClip = AnimationClip::from_ps2_speed(59, 73, 2048, false);
    /// Lift / carry James upward (`EnBOSAnime[3]` `aid 5803`, frames `74..=88`, PC speed `1536` = `22.5` fps).
    pub const LIFT_CARRY: AnimationClip = AnimationClip::from_ps2_speed(74, 88, 1536, false);
    /// Authentic looping choke hold (`EnBOSAnime[4]` `aid 5804`, frames `89..=112`, `30.0` fps).
    pub const CHOKE_HOLD: AnimationClip = AnimationClip::from_ps2_speed(89, 112, 2048, true);
    /// Release after struggle breakout (`EnBOSAnime[5]` `aid 5805`, frames `113..=136`, `30.0` fps).
    pub const RELEASE: AnimationClip = AnimationClip::from_ps2_speed(113, 136, 2048, false);
    /// Strangle miss recovery (`EnBOSAnime[6]` `aid 5806`, frames `137..=145`, `30.0` fps; `enBOSCtrlAttack sub 1 miss`).
    pub const MISS_RECOVERY: AnimationClip = AnimationClip::from_ps2_speed(137, 145, 2048, false);
    /// Damage flinch & Phase 1 death (`EnBOSAnime[8]` `aid 5807`, frames `146..=172`, `30.0` fps; `enBOSCheckDamage` / PC `enBOSCtrlDead`).
    pub const FLINCH: AnimationClip = AnimationClip::from_ps2_speed(146, 172, 2048, false);
    /// Alias for `EnBOSAnime[8]` (`aid 5807`, frames `146..=172`, `30.0` fps).
    pub const STAGGER: AnimationClip = Self::FLINCH;
    /// Phase 1 death animation (`EnBOSAnime[8]` `aid 5807`, frames `146..=172`, `30.0` fps).
    pub const DEATH_FALL: AnimationClip = Self::FLINCH;
    /// Tentacle whip attack (`EnBOSAnime[7]` `aid 5808`, frames `173..=196`, `30.0` fps; `enBOSCtrlAttack2` `0x00140720`).
    pub const TENTACLE_WHIP: AnimationClip = AnimationClip::from_ps2_speed(173, 196, 2048, false);
    /// Defeated Phase 2 body on floor (`EnBOSAnime[9]` `aid 5809`, frames `197..=227`, `30.0` fps).
    pub const FLOOR_BODY: AnimationClip = AnimationClip::from_ps2_speed(197, 227, 2048, true);

    /// Hover glide displacement per frame in PS2 world mm (`enBOSGetMoveSpeed` `SLUS_202.28`
    /// `0x00141270`: base speed `500.0 mm/s` divided by `HOVER_IDLE.fps = 30.0`; difficulty table
    /// `0x002a9b10`).
    pub const HOVER_ROOT_MOTION_PER_FRAME: f32 = 500.0 / Self::HOVER_IDLE.fps;
    /// Strangle lunge catch hit window start frame (`SH2_ATTACK_LIST[65]` `0x00629000`: `59 + 11 = 70`).
    pub const ATTACK_HIT_START: u32 = attack_hit_window(Self::LUNGE_CATCH, 65).0;
    /// Strangle lunge catch hit window end frame (`SH2_ATTACK_LIST[65]` `0x00629000`: `59 + 14 = 73`).
    pub const ATTACK_HIT_END: u32 = attack_hit_window(Self::LUNGE_CATCH, 65).1;
    /// Tentacle whip hit window (`SH2_ATTACK_LIST[67]` `0x43` `0x00629000`: `173 + 7..=9 = 180..=182`).
    pub const TENTACLE_HIT_START: u32 = attack_hit_window(Self::TENTACLE_WHIP, 67).0;
    pub const TENTACLE_HIT_END: u32 = attack_hit_window(Self::TENTACLE_WHIP, 67).1;
}
