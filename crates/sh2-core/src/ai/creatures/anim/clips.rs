use crate::animation::AnimationClip;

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

    /// Authentic root motion per frame in units along local forward (+Z in model space).
    pub const WALK_ROOT_MOTION_PER_FRAME: f32 = 13.4;
    pub const CRAWL_ROOT_MOTION_PER_FRAME: f32 = 50.0; // 1500 units/s at 30 fps

    /// Keyframe ranges for acid spray particle spawning and combat damage window.
    pub const ACID_SPRAY_SPAWN_FRAME_START: u32 = 84;
    pub const ACID_SPRAY_SPAWN_FRAME_END: u32 = 92;
    pub const ACID_SPRAY_DAMAGE_FRAME_START: u32 = 85;
    pub const ACID_SPRAY_DAMAGE_FRAME_END: u32 = 94;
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

    /// Authentic root motion per frame: 19.2 units/frame (576 units/s at 30 fps).
    pub const WALK_ROOT_MOTION_PER_FRAME: f32 = 19.2;

    /// Keyframe ranges for arm swing and kick attacks.
    pub const ARM_SWING_HIT_START: u32 = 65;
    pub const ARM_SWING_HIT_END: u32 = 75;
    pub const KICK_HIT_START: u32 = 100;
    pub const KICK_HIT_END: u32 = 112;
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

    /// Authentic root motion per frame average for twitch walk: 16.0 units/frame (480 units/s).
    pub const WALK_ROOT_MOTION_PER_FRAME: f32 = 16.0;

    /// Keyframe range for pipe swing attack strike (`slot 0x03`, frames `51..=82`).
    pub const PIPE_SWING_HIT_START: u32 = 62;
    pub const PIPE_SWING_HIT_END: u32 = 74;
    /// Keyframe range for lunge pipe swing strike (`slot 0x04`, `SH2_ATTACK_LIST[47]` frames `13..=16` -> `96..=99`).
    pub const LUNGE_SWING_HIT_START: u32 = 96;
    pub const LUNGE_SWING_HIT_END: u32 = 99;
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

    pub const WALK_ROOT_MOTION_PER_FRAME: f32 = 10.0; // 300 units/s
    pub const RUN_ROOT_MOTION_PER_FRAME: f32 = 20.0; // 600 units/s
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

    pub const WALK_ROOT_MOTION_PER_FRAME: f32 = 14.3; // 429 units/s
    pub const ATTACK_HIT_START: u32 = 45;
    pub const ATTACK_HIT_END: u32 = 70;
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

    pub const WALK_ROOT_MOTION_PER_FRAME: f32 = 20.8; // 624 units/s
    pub const ATTACK_HIT_START: u32 = 56;
    pub const ATTACK_HIT_END: u32 = 68;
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

    pub const SWING_ROOT_MOTION_PER_FRAME: f32 = 12.0; // 360 units/s
    pub const ATTACK_HIT_START: u32 = 28;
    pub const ATTACK_HIT_END: u32 = 32;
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

    pub const CRAWL_ROOT_MOTION_PER_FRAME: f32 = 19.5; // ~590 units/step
    pub const ATTACK_HIT_START: u32 = 88;
    pub const ATTACK_HIT_END: u32 = 96;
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

    pub const SCUTTLE_ROOT_MOTION_PER_FRAME: f32 = 40.0; // 1200 units/s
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

    pub const HOVER_ROOT_MOTION_PER_FRAME: f32 = 14.0; // 420 units/s
    pub const ATTACK_HIT_START: u32 = 64;
    pub const ATTACK_HIT_END: u32 = 72;
}
