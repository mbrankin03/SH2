//! Authentic PS2/PC character animation clip tables (`pjames_anim[34]` at `0x6ceac4`, stage overlays, and Maria).
//!
//! # Ground Truth Reference
//! - PlayStation 2 Debug Prototype (`SLUS_202.28`, `Chacter/m3_play.c`) & PC Director's Cut (`sh2pc.exe`):
//!   - Base locomotion & action table `0x6ceac4` (`pjames_anim[34]`, IDs `101..133`).
//!   - Both James (`jms_basic1.anm`, `jms_wp*.anm`) and Maria (`xmar_wp*.anm`) share the exact same
//!     frame ranges and base fixed-point speeds for Clips `101..127`.

use super::clip::AnimationClip;

/// Default standard animation clips for James Sunderland in `jms_basic1.anm` (`pjames_anim[34]` at `0x6ceac4`).
///
/// Authentic frame ranges and fixed-point speeds (`2048 = 30.0 FPS`) matching original PS2/PC engine:
/// - `Clip 101` (`STAND` / `IDLE`): frames `1..=10` (speed `256` = `3.75 fps` subtle breathing, `SLUS_202.28` `pjames_anim[1]` @ `0x0038b24c`)
/// - `Clip 102` (`TURN_RIGHT`): frames `14..=28` (speed `1280` = `18.75 fps`, scaled by `tx`)
/// - `Clip 103` (`TURN_LEFT`): frames `34..=48` (speed `1280` = `18.75 fps`, scaled by `tx`)
/// - `Clip 104` (`WALK`): frames `51..=74` (speed `1408` = `20.625 fps`, scaled by `ty`)
/// - `Clip 105` (`BACK`): frames `75..=98` (speed `1536` = `22.5 fps`, scaled by `ty`)
/// - `Clip 106` (`RUN1`): frames `99..=122` (speed `1536` = `22.5 fps`)
/// - `Clip 107` (`RUN2`): frames `123..=146` (speed `1792` = `26.25 fps`)
/// - `Clip 108` (`RUN3`): frames `147..=170` (speed `2048` = `30.0 fps`)
/// - `Clip 109` (`QUICK_TURN_RIGHT`): frames `171..=190` (speed `2048` = `30.0 fps`, non-looping)
/// - `Clip 110` (`QUICK_TURN_LEFT`): frames `191..=210` (speed `2048` = `30.0 fps`, non-looping)
/// - `Clip 113` (`TIRED_1`): frames `281..=300` (speed `1024` = `15.0 fps`)
/// - `Clip 114` (`TIRED_2`): frames `301..=320` (speed `1024` = `15.0 fps`)
/// - `Clip 115..117` (`RELAX`): frames `321..=350`, `351..=380`, `381..=410` (speed `384` = `5.625 fps`, non-looping)
/// - `Clip 118` (`ALERT`): frames `411..=440` (speed `384` = `5.625 fps`, non-looping)
/// - `Clip 124` (`STRAFE_RIGHT_WALK`): frames `516..=539` (speed `1536` = `22.5 fps`)
/// - `Clip 125` (`STRAFE_LEFT_WALK`): frames `540..=563` (speed `1536` = `22.5 fps`)
/// - `Clip 126` (`STRAFE_RIGHT_RUN`): frames `564..=587` (speed `2048` = `30.0 fps`)
/// - `Clip 127` (`STRAFE_LEFT_RUN`): frames `588..=611` (speed `2048` = `30.0 fps`)
pub struct JamesBasicClips;

impl JamesBasicClips {
    /// Authentic standing idle loop (`Clip 101`, frames `1..=10`, speed `256` = `3.75 fps`;
    /// `SLUS_202.28` `Chacter/m3_play.c` `pjames_anim[1]` at `0x0038b24c` / `sh2pc.exe` `0x6ceac4`).
    pub const IDLE: AnimationClip = AnimationClip::from_ps2_speed(1, 10, 256, true);
    /// Alias for [`Self::IDLE`] (`Clip 101`, frames `1..=10`, speed `256` = `3.75 fps`).
    pub const STAND_PS2: AnimationClip = Self::IDLE;
    /// Turn right on the spot (`Clip 102`, frames `14..=28`, speed `1280` = `18.75 fps`).
    pub const TURN_RIGHT: AnimationClip = AnimationClip::from_ps2_speed(14, 28, 1280, true);
    /// Turn left on the spot (`Clip 103`, frames `34..=48`, speed `1280` = `18.75 fps`).
    pub const TURN_LEFT: AnimationClip = AnimationClip::from_ps2_speed(34, 48, 1280, true);
    /// Forward walk cycle (`Clip 104`, frames `51..=74`, speed `1408` = `20.625 fps` base, 30.0 nominal).
    pub const WALK: AnimationClip = AnimationClip::from_ps2_speed(51, 74, 1408, true);
    /// Backward step cycle (`Clip 105`, frames `75..=98`, speed `1536` = `22.5 fps`).
    pub const BACK: AnimationClip = AnimationClip::from_ps2_speed(75, 98, 1536, true);
    /// Run stage 1 cycle (`Clip 106`, frames `99..=122`, speed `1536` = `22.5 fps`).
    pub const RUN1: AnimationClip = AnimationClip::from_ps2_speed(99, 122, 1536, true);
    /// Run stage 2 cycle (`Clip 107`, frames `123..=146`, speed `1792` = `26.25 fps`).
    pub const RUN2: AnimationClip = AnimationClip::from_ps2_speed(123, 146, 1792, true);
    /// Run stage 3 full sprint cycle (`Clip 108`, frames `147..=170`, speed `2048` = `30.0 fps`).
    pub const RUN3: AnimationClip = AnimationClip::from_ps2_speed(147, 170, 2048, true);
    /// Legacy alias for Run stage 1 (`Clip 106`, frames `99..=122` @ 22.5 fps).
    pub const RUN: AnimationClip = Self::RUN1;
    /// Quick 180° turn right (`Clip 109`, frames `171..=190`, speed `2048` = `30.0 fps`, non-looping).
    pub const QUICK_TURN_RIGHT: AnimationClip =
        AnimationClip::from_ps2_speed(171, 190, 2048, false);
    /// Quick 180° turn left (`Clip 110`, frames `191..=210`, speed `2048` = `30.0 fps`, non-looping).
    pub const QUICK_TURN_LEFT: AnimationClip = AnimationClip::from_ps2_speed(191, 210, 2048, false);
    /// Tired breathing loop stage 1 (`Clip 113`, frames `281..=300`, speed `1024` = `15.0 fps`).
    pub const TIRED_1: AnimationClip = AnimationClip::from_ps2_speed(281, 300, 1024, true);
    /// Tired heavy panting loop stage 2 (`Clip 114`, frames `301..=320`, speed `1024` = `15.0 fps`).
    pub const TIRED_2: AnimationClip = AnimationClip::from_ps2_speed(301, 320, 1024, true);
    /// Relax idle variant 1 (`Clip 115`, frames `321..=350`, speed `384` = `5.625 fps`, non-looping).
    pub const RELAX_1: AnimationClip = AnimationClip::from_ps2_speed(321, 350, 384, false);
    /// Relax idle variant 2 (`Clip 116`, frames `351..=380`, speed `384` = `5.625 fps`, non-looping).
    pub const RELAX_2: AnimationClip = AnimationClip::from_ps2_speed(351, 380, 384, false);
    /// Relax idle variant 3 (`Clip 117`, frames `381..=410`, speed `384` = `5.625 fps`, non-looping).
    pub const RELAX_3: AnimationClip = AnimationClip::from_ps2_speed(381, 410, 384, false);
    /// Alert look-around idle when enemy is nearby (`Clip 118`, frames `411..=440`, speed `384` = `5.625 fps`, non-looping).
    pub const ALERT: AnimationClip = AnimationClip::from_ps2_speed(411, 440, 384, false);
    /// Right strafe walk cycle (`Clip 124`, frames `516..=539`, speed `1536` = `22.5 fps`).
    pub const STRAFE_RIGHT_WALK: AnimationClip =
        AnimationClip::from_ps2_speed(516, 539, 1536, true);
    /// Left strafe walk cycle (`Clip 125`, frames `540..=563`, speed `1536` = `22.5 fps`).
    pub const STRAFE_LEFT_WALK: AnimationClip = AnimationClip::from_ps2_speed(540, 563, 1536, true);
    /// Right strafe run cycle (`Clip 126`, frames `564..=587`, speed `2048` = `30.0 fps`).
    pub const STRAFE_RIGHT_RUN: AnimationClip = AnimationClip::from_ps2_speed(564, 587, 2048, true);
    /// Left strafe run cycle (`Clip 127`, frames `588..=611`, speed `2048` = `30.0 fps`).
    pub const STRAFE_LEFT_RUN: AnimationClip = AnimationClip::from_ps2_speed(588, 611, 2048, true);

    /// Damage / hurt flinch reaction (`SLUS_202.28` `pjames_anim[21]` @ `0x0038b33c`, `aid 121`,
    /// frames `453..=470`, speed `1024` = `15.0 fps`, non-looping).
    pub const HURT: AnimationClip = AnimationClip::from_ps2_speed(453, 470, 1024, false);
    /// Authentic PS2/PC James struggle clip against overhead neck chokes (`SLUS_202.28`
    /// `pjames_anim[21]` @ `0x0038b33c`, `aid 121`, frames `453..=470`, speed `1024` = `15.0 fps`,
    /// looping in `lower_hold`).
    pub const STRUGGLE_OVERHEAD: AnimationClip =
        AnimationClip::from_ps2_speed(453, 470, 1024, true);
    /// Generic struggle held animation (`SLUS_202.28` `pjames_anim[21]` @ `0x0038b33c`, `aid 121`,
    /// frames `453..=470`, speed `1024` = `15.0 fps`, looping).
    pub const STRUGGLE_HELD: AnimationClip = Self::STRUGGLE_OVERHEAD;
    /// Authentic PS2/PC James struggle clip against leg attacks / Creepers (`SLUS_202.28`
    /// `pjames_anim[27]` @ `0x0038b384`, `aid 127`, frames `588..=611`, speed `2048` = `30.0 fps`).
    pub const STRUGGLE_LEG: AnimationClip = AnimationClip::from_ps2_speed(588, 611, 2048, true);
    /// Authentic PS2/PC James struggle clip against torso grabs (`SLUS_202.28` `pjames_anim[28]`
    /// @ `0x0038b390`, `aid 128`, frames `612..=629`, speed `1024` = `15.0 fps`).
    pub const STRUGGLE_TORSO: AnimationClip = AnimationClip::from_ps2_speed(612, 629, 1024, true);
    /// Authentic PS2/PC James struggle clip against standing throat / tentacle choke holds
    /// (`SLUS_202.28` `pjames_anim[29]` @ `0x0038b39c`, `aid 129`, frames `632..=649`,
    /// speed `1024` = `15.0 fps`).
    pub const STRUGGLE_CHOKE_MARY: AnimationClip =
        AnimationClip::from_ps2_speed(632, 649, 1024, true);
    /// Authentic PS2/PC James breakout release push when breaking free from grab (`SLUS_202.28`
    /// `pjames_anim[30]` @ `0x0038b3a8`, `aid 130`, frames `652..=670`, speed `1024` = `15.0 fps`,
    /// non-looping).
    pub const STRUGGLE_RELEASE: AnimationClip =
        AnimationClip::from_ps2_speed(652, 670, 1024, false);
    /// Authentic PS2/PC James struggle clip against torso pinning (`SLUS_202.28` `pjames_anim[28]`
    /// @ `0x0038b390`, `aid 128`, frames `612..=629`, speed `1024` = `15.0 fps`).
    pub const STRUGGLE_DADDY: AnimationClip = Self::STRUGGLE_TORSO;
    /// Authentic PS2/PC James struggle clip against Flesh Lips / Mary Boss choke (`SLUS_202.28`
    /// `pjames_anim[29]` @ `0x0038b39c`, `aid 129`, frames `632..=649`, speed `1024` = `15.0 fps`).
    pub const STRUGGLE_FLESH_LIPS: AnimationClip = Self::STRUGGLE_CHOKE_MARY;
    /// Authentic PS2/PC James struggle clip against Pyramid Head overhead choke lift (`SLUS_202.28`
    /// `pjames_anim[21]` @ `0x0038b33c`, `aid 121`, frames `453..=470`, speed `1024` = `15.0 fps`).
    pub const STRUGGLE_CHOKE_LIFT: AnimationClip = Self::STRUGGLE_OVERHEAD;
    /// Authentic PS2/PC James breakout release push (`SLUS_202.28` `pjames_anim[30]` @ `0x0038b3a8`,
    /// `aid 130`, frames `652..=670`, speed `1024` = `15.0 fps`, non-looping).
    pub const STRUGGLE_CHOKE_RELEASE: AnimationClip = Self::STRUGGLE_RELEASE;
    /// Authentic PS2/PC James downed enemy kick action (`SLUS_202.28` `pjames_anim[32]`
    /// @ `0x0038b3c0`, `aid 132`, frames `682..=701`, speed `768` = `11.25 fps`).
    pub const KICK_DOWNED: AnimationClip = AnimationClip::from_ps2_speed(682, 701, 768, false);
    /// Authentic PS2/PC James downed enemy weapon stomp action (`SLUS_202.28` `pjames_anim[33]`
    /// @ `0x0038b3cc`, `aid 133`, frames `702..=719`, speed `512` = `7.5 fps`).
    pub const STOMP_DOWNED: AnimationClip = AnimationClip::from_ps2_speed(702, 719, 512, false);
    /// Forward ledge drop / fall (`Clip 111`, frames `221..=245`, speed `1024` = `15.0 fps`, non-looping;
    /// `SLUS_202.28` `pjames_anim[11]` @ `0x0038b2c4` / `sh2pc.exe` `0x237bd4 + 10*12`).
    pub const FALL_FORWARD: AnimationClip = AnimationClip::from_ps2_speed(221, 245, 1024, false);
    /// Backward ledge drop / collapse fall (`Clip 112`, frames `256..=280`, speed `1024` = `15.0 fps`, non-looping;
    /// `SLUS_202.28` `pjames_anim[12]` @ `0x0038b2d0` / `sh2pc.exe` `0x237bd4 + 11*12`).
    pub const FALL: AnimationClip = AnimationClip::from_ps2_speed(256, 280, 1024, false);
    /// Head-on sprint wall recoil (`Clip 128`, frames `612..=629`, speed `1024` = `15.0 fps`, non-looping;
    /// `SLUS_202.28` `pjames_anim[28]` @ `0x0038b390`, `m3_play.c:2171` `case 0x11`).
    pub const WALL_F: AnimationClip = AnimationClip::from_ps2_speed(612, 629, 1024, false);
    /// Strafe-left sprint wall recoil (`Clip 129`, frames `632..=649`, speed `1024` = `15.0 fps`, non-looping;
    /// `SLUS_202.28` `pjames_anim[29]` @ `0x0038b39c`, `m3_play.c:2162` `case 0x11`).
    pub const WALL_F_LEFT: AnimationClip = AnimationClip::from_ps2_speed(632, 649, 1024, false);
    /// Strafe-right sprint wall recoil (`Clip 130`, frames `652..=670`, speed `1024` = `15.0 fps`, non-looping;
    /// `SLUS_202.28` `pjames_anim[30]` @ `0x0038b3a8`, `m3_play.c:2159` `case 0x11`).
    pub const WALL_F_RIGHT: AnimationClip = AnimationClip::from_ps2_speed(652, 670, 1024, false);
}

/// Stage-specific animation clips for James Sunderland (boss grapple sequences).
/// In authentic retail Silent Hill 2 (`SLUS_202.28`), James's stage-specific struggle animations
/// (`aid=20029..20057`) are loaded from each stage overlay's `.anm` file via `PlayerGetStageAnime`:
/// - Pyramid Head (`gx_ast`): `jms_stg_apart_stair.anm` (`440..=538`, `aid=20029..20032`)
/// - Flesh Lips (`gy_hxw`): `jms_stg_hospital_1fw_b.anm` (`230..=328`, `aid=20038..20041` — byte-identical 99-frame sequence to Pyramid Head)
/// - Abstract Daddy (`gz_lre`): `jms_stg_labyrinth_e.anm` (`298..=465`, `aid=20042..20049`)
/// - Mary Final Boss (`gz_erc`): `jms_stg_end_recovery.anm` (`218..=301`, `aid=20054..20057`)
pub struct JamesStageClips;

impl JamesStageClips {
    /// Canonical universal stage `.anm` overlay containing James's common stage event clips
    /// (`0x4e21` crouch item pickup at frames `0..=19` and universal 41-bone death collapse
    /// clips `aid=20007..20028`; `SLUS_202.28` `pjames_stage_anim` @ `0x0034f2a0`,
    /// `PlayerGetStageAnime` `0x00109f30`).
    pub const STAGE_COMMON_ANM_REL_PATH: &'static str = "data/chr/jms/jms_stg_town_east.anm";

    /// Canonical stage `.anm` overlay containing James's universal 41-bone death collapse
    /// clips (`SLUS_202.28` `pjames_stage_anim` @ `0x0034f2a0`, `aid=20007..20028`).
    pub const DEATH_COLLAPSE_ANM_REL_PATH: &'static str = Self::STAGE_COMMON_ANM_REL_PATH;

    /// PS2/PC `PlayerEventAnimeSet` (`0x00283950`) animation ID for crouching item pickup
    /// (`EventExecItem` `SLUS_202.28` `0x001aa260` / `EvSubItemGetAndAnim` `0x001ac470`,
    /// `aid = 20001`).
    pub const ITEM_PICKUP_CROUCH_ANIM_ID: u16 = 0x4e21;

    /// PS2/PC `PlayerEventAnimeSet` (`0x00283950`) animation ID for standing item pickup
    /// (`EventExecItem` `SLUS_202.28` `0x001aa260` / `EvSubItemGetAndAnim` `0x001ac470`,
    /// `aid = 101`, `JamesBasicClips::IDLE`).
    pub const ITEM_PICKUP_STAND_ANIM_ID: u16 = 0x0065;

    /// Stage 7 (`stg_apart_e2f.c`) stage `.anm` overlay containing James's Wood Side 2F hallway
    /// scream reaction clip (`0x4e22` / `aid = 20002`, `sh2pc.exe` `_AnimeInfo` at `0x008e15dc`).
    pub const APART_E2F_ANM_REL_PATH: &'static str = "data/chr/jms/jms_stg_apart_e2f.anm";

    /// PS2/PC `PlayerEventAnimeSet` (`sh2pc.exe` `0x0053b160`, called from `EvProgAnyoneCry`
    /// `0x0059b1f0` at `0x0059b22a`) animation ID for James's Wood Side 2F hallway (`ap50`)
    /// scream reaction (`aid = 20002` / `0x4e22`).
    pub const APART_E2F_SCREAM_REACT_ANIM_ID: u16 = 0x4e22;

    /// Authentic retail PC (`sh2pc.exe` `0x008e15dc`, `jms_stg_apart_e2f.anm`) James scream
    /// reaction clip for `EvProgAnyoneCry` (`0x0059b1f0`):
    /// `aid = 0x4e22` (`20002`), frames `1044..=1111` -> relative `20..=87` (`len = 68`),
    /// speed `2048` (`30.0 fps`, `2.267 s`), non-looping (`b10 = 0`).
    pub const APART_E2F_SCREAM_REACT: AnimationClip =
        AnimationClip::from_ps2_speed(20, 87, 2048, false);

    /// Authentic PS2/PC James crouching item pickup clip (`aid = 20001` / `0x4e21`):
    /// frames `0..=19` (`len = 20`), speed `1024` (`15.0 fps`), non-looping (`b9 = 4`),
    /// stored in [`Self::STAGE_COMMON_ANM_REL_PATH`] (`SLUS_202.28` `pjames_stage_anim[0]`
    /// @ `0x0034f2a0`; retail PC `sh2pc.exe` `0x007afc68`, `0x007b0978`, `0x007b1690`,
    /// `0x007f4030`, `0x0088a5e0`).
    pub const ITEM_PICKUP_CROUCH: AnimationClip = AnimationClip::from_ps2_speed(0, 19, 1024, false);

    /// Retail PC (`sh2pc.exe`) `PlayerEventAnimeSuccessFrame` (`b11`) threshold for
    /// [`Self::ITEM_PICKUP_CROUCH`] (`0x4e21`): frame `9` (`sh2pc.exe` `0x007afc68`,
    /// `0x007b0978`, `0x007b1690`, `0x007f4030`, `0x0088a5e0`).
    ///
    /// **Prototype vs. Retail PC Drift:** `SLUS_202.28` (`0x0034f2a0`) used `b11 = 10`
    /// ([`Self::ITEM_PICKUP_CROUCH_SUCCESS_FRAME_PROTO`]); retail PC `sh2pc.exe` tightened
    /// the crouch-pause frame to `9`.
    pub const ITEM_PICKUP_CROUCH_SUCCESS_FRAME_PC: u32 = 9;

    /// PS2 Jul 13, 2001 prototype (`SLUS_202.28` `pjames_stage_anim[0]` @ `0x0034f2a0`)
    /// `PlayerEventAnimeSuccessFrame` (`b11`) threshold for [`Self::ITEM_PICKUP_CROUCH`]:
    /// frame `10`.
    pub const ITEM_PICKUP_CROUCH_SUCCESS_FRAME_PROTO: u32 = 10;

    /// Authentic PS2/PC James death collapse clip (`SLUS_202.28` `pjames_stage_anim[4]`
    /// @ `0x0034f2d0`, `aid=20010`, `start=1104..=1133` -> frames `80..=109` in
    /// `jms_stg_town_east.anm`, `len=30`, speed `768` = `11.25 fps`, non-looping; selected by
    /// `PlayerDamageMotionNo` `0x00107510` table `@1218` `0x002a8a80` for Lying Figure `0x24`/`0x25`
    /// fatal hits).
    pub const DEATH_COLLAPSE: AnimationClip = AnimationClip::from_ps2_speed(80, 109, 768, false);

    /// Authentic Flesh Lips overhead ceiling choke struggle loop (`aid=20039` / `0x4e47`, `spd=2048`,
    /// `sh2pc.exe` `0x008d6c84`, loaded from `jms_stg_hospital_1fw_b.anm` frames `245..=268` @ `30.0 fps`, looping).
    pub const FLESH_LIPS_CHOKE_LOOP: AnimationClip =
        AnimationClip::from_ps2_speed(245, 268, 2048, true);

    /// Flesh Lips initial ceiling choke grab hit (`aid=20038` / `0x4e46`, `spd=1024`,
    /// `sh2pc.exe` `0x008d6c78`, loaded from `jms_stg_hospital_1fw_b.anm` frames `230..=244` @ `15.0 fps`).
    pub const FLESH_LIPS_CHOKE_GRAB: AnimationClip =
        AnimationClip::from_ps2_speed(230, 244, 1024, false);

    /// Flesh Lips ceiling choke death drop (`aid=20040` / `0x4e48`, `spd=1024`,
    /// `SLUS_202.28` `m3_play.c:2229` & `sh2pc.exe` `0x008d6c90`, loaded from
    /// `jms_stg_hospital_1fw_b.anm` frames `269..=298` @ `15.0 fps`).
    pub const FLESH_LIPS_CHOKE_DEATH: AnimationClip =
        AnimationClip::from_ps2_speed(269, 298, 1024, false);

    /// Flesh Lips ceiling choke release / breakout drop (`aid=20041` / `0x4e49`, `spd=1024`,
    /// `SLUS_202.28` `m3_play.c:2231` & `sh2pc.exe` `0x008d6c9c`, loaded from
    /// `jms_stg_hospital_1fw_b.anm` frames `299..=328` @ `15.0 fps`).
    pub const FLESH_LIPS_CHOKE_RELEASE: AnimationClip =
        AnimationClip::from_ps2_speed(299, 328, 1024, false);

    /// Full Flesh Lips choke sequence including grab entry and struggle loop
    /// (`jms_stg_hospital_1fw_b.anm` frames `230..=268`, `spd=1024` = `15.0 fps`).
    pub const FLESH_LIPS_CHOKE_FULL: AnimationClip =
        AnimationClip::from_ps2_speed(230, 268, 1024, true);

    /// Authentic Flesh Lips overhead ceiling choke struggle loop alias (`aid=20039`, `245..=268` @ `2048`).
    pub const FLESH_LIPS_CEILING_CHOKE_LOOP: AnimationClip = Self::FLESH_LIPS_CHOKE_LOOP;

    /// Authentic Mary Final Boss moth swarm initial grab (`aid=20050` / `0x4e52`, `spd=1024`,
    /// `sh2pc.exe` `0x007afcb0`, `0x00530000:2166`, loaded from `jms_stg_end_recovery.anm`
    /// frames `140..=144` @ `15.0 fps`, non-looping).
    pub const MARY_MOTH_GRAB: AnimationClip = AnimationClip::from_ps2_speed(140, 144, 1024, false);

    /// Authentic Mary Final Boss moth swarm breakout release (`aid=20051` / `0x4e53`, `spd=1024`,
    /// `SLUS_202.28` `m3_play.c:2201` & `sh2pc.exe` `0x007afcbc`, loaded from
    /// `jms_stg_end_recovery.anm` frames `147..=169` @ `15.0 fps`, non-looping).
    pub const MARY_MOTH_RELEASE: AnimationClip =
        AnimationClip::from_ps2_speed(147, 169, 1024, false);

    /// Authentic Mary Final Boss moth swarm struggle loop A (`aid=20052` / `0x4e54`, `spd=2048`,
    /// `SLUS_202.28` `m3_play.c:3351` & `sh2pc.exe` `0x007afcc8`, loaded from
    /// `jms_stg_end_recovery.anm` frames `170..=193` @ `30.0 fps`, looping).
    pub const MARY_MOTH_LOOP: AnimationClip = AnimationClip::from_ps2_speed(170, 193, 2048, true);

    /// Authentic Mary Final Boss moth swarm struggle loop B (`aid=20053` / `0x4e55`, `spd=2048`,
    /// `SLUS_202.28` `m3_play.c:3353` & `sh2pc.exe` `0x007afcd4`, loaded from
    /// `jms_stg_end_recovery.anm` frames `194..=217` @ `30.0 fps`, looping).
    pub const MARY_MOTH_LOOP_B: AnimationClip = AnimationClip::from_ps2_speed(194, 217, 2048, true);

    /// Authentic Mary Final Boss tentacle choke struggle loop (`aid=20054` / `0x4e56`, `spd=2048`,
    /// `sh2pc.exe` `0x007afce0`, loaded from `jms_stg_end_recovery.anm` frames `218..=241` @ `30.0 fps`, looping).
    pub const MARY_TENTACLE_CHOKE_LOOP: AnimationClip =
        AnimationClip::from_ps2_speed(218, 241, 2048, true);

    /// Mary Final Boss tentacle choke death collapse (`aid=20055` / `0x4e57`, `spd=512`,
    /// `SLUS_202.28` `m3_play.c:2206` & `sh2pc.exe` `0x007afcec`, loaded from
    /// `jms_stg_end_recovery.anm` frames `242..=271` @ `7.5 fps`, non-looping).
    pub const MARY_TENTACLE_CHOKE_DEATH: AnimationClip =
        AnimationClip::from_ps2_speed(242, 271, 512, false);

    /// Authentic Mary Final Boss Phase 1 initial tentacle catch & lift (`aid=20056` / `0x4e58`, `spd=1024`,
    /// `sh2pc.exe` `0x007afcf8`, `0x00530000:2150`, loaded from `jms_stg_end_recovery.anm`
    /// frames `272..=286` @ `15.0 fps`, non-looping).
    pub const MARY_TENTACLE_CHOKE_FULL: AnimationClip =
        AnimationClip::from_ps2_speed(272, 286, 1024, false);

    /// Mary Final Boss tentacle choke breakout release (`aid=20057` / `0x4e59`, `spd=1024`,
    /// `SLUS_202.28` `m3_play.c:2208` & `sh2pc.exe` `0x007afd04`, loaded from
    /// `jms_stg_end_recovery.anm` frames `287..=301` @ `15.0 fps`, non-looping).
    pub const MARY_TENTACLE_CHOKE_RELEASE: AnimationClip =
        AnimationClip::from_ps2_speed(287, 301, 1024, false);

    /// Authentic Pyramid Head staircase one-handed choke lift hold (`aid=20030` / `0x4e3e`, `spd=2048`,
    /// `sh2pc.exe` `0x008debd8`, loaded from `jms_stg_apart_stair.anm` frames `455..=478` @ `30.0 fps`, looping).
    pub const PYRAMID_HEAD_STAIR_CHOKE_LOOP: AnimationClip =
        AnimationClip::from_ps2_speed(455, 478, 2048, true);

    /// Pyramid Head staircase initial neck grab hit (`aid=20029` / `0x4e3d`, `spd=1024`,
    /// `sh2pc.exe` `0x008debcc`, loaded from `jms_stg_apart_stair.anm` frames `440..=454` @ `15.0 fps`).
    pub const PYRAMID_HEAD_STAIR_CHOKE_GRAB: AnimationClip =
        AnimationClip::from_ps2_speed(440, 454, 1024, false);

    /// Pyramid Head staircase choke death drop (`aid=20031` / `0x4e3f`, `spd=1024`,
    /// `SLUS_202.28` `m3_play.c:2236` & `sh2pc.exe` `0x008debe4`, loaded from
    /// `jms_stg_apart_stair.anm` frames `479..=508` @ `15.0 fps`).
    pub const PYRAMID_HEAD_STAIR_CHOKE_DEATH: AnimationClip =
        AnimationClip::from_ps2_speed(479, 508, 1024, false);

    /// Pyramid Head staircase choke release drop (`aid=20032` / `0x4e40`, `spd=1024`,
    /// `SLUS_202.28` `m3_play.c:2238` & `sh2pc.exe` `0x008debf0`, loaded from
    /// `jms_stg_apart_stair.anm` frames `509..=538` @ `15.0 fps`).
    pub const PYRAMID_HEAD_STAIR_CHOKE_RELEASE: AnimationClip =
        AnimationClip::from_ps2_speed(509, 538, 1024, false);

    /// Pyramid Head apartment 2F/3F choke lift reaction (`spd=1024`,
    /// loaded from `jms_stg_apart_w2f.anm` frames `351..=357` @ `15.0 fps`, looping).
    pub const PYRAMID_HEAD_APART_CHOKE_LOOP: AnimationClip =
        AnimationClip::from_ps2_speed(351, 357, 1024, true);

    /// Authentic Abstract Daddy Labyrinth East front smother hold loop (`aid=20043` / `0x4e4b`, `spd=2048`,
    /// `sh2pc.exe` `0x008cf528`, loaded from `jms_stg_labyrinth_e.anm` frames `313..=336` @ `30.0 fps`, looping).
    pub const ABSTRACT_DADDY_STRUGGLE_LIFT: AnimationClip =
        AnimationClip::from_ps2_speed(313, 336, 2048, true);

    /// Abstract Daddy Labyrinth East front grab entry (`aid=20042` / `0x4e4a`, `spd=1536`,
    /// `sh2pc.exe` `0x008cf51c`, loaded from `jms_stg_labyrinth_e.anm` frames `298..=312` @ `22.5 fps`).
    pub const ABSTRACT_DADDY_FRONT_GRAB: AnimationClip =
        AnimationClip::from_ps2_speed(298, 312, 1536, false);

    /// Abstract Daddy Labyrinth East front breakout release (`aid=20044` / `0x4e4c`, `spd=1024`,
    /// `SLUS_202.28` `m3_play.c:2215` & `sh2pc.exe` `0x008cf534`, loaded from
    /// `jms_stg_labyrinth_e.anm` frames `337..=351` @ `15.0 fps`).
    pub const ABSTRACT_DADDY_FRONT_RELEASE: AnimationClip =
        AnimationClip::from_ps2_speed(337, 351, 1024, false);

    /// Abstract Daddy Labyrinth East front death collapse (`aid=20045` / `0x4e4d`, `spd=512`,
    /// `SLUS_202.28` `m3_play.c:2222` & `sh2pc.exe` `0x008cf540`, loaded from
    /// `jms_stg_labyrinth_e.anm` frames `352..=381` @ `7.5 fps`).
    pub const ABSTRACT_DADDY_FRONT_DEATH: AnimationClip =
        AnimationClip::from_ps2_speed(352, 381, 512, false);

    /// Abstract Daddy Labyrinth East rear grab entry (`aid=20046` / `0x4e4e`, `spd=1536`,
    /// `sh2pc.exe` `0x008cf54c`, `0x00530000:2183`, loaded from
    /// `jms_stg_labyrinth_e.anm` frames `382..=396` @ `22.5 fps`).
    pub const ABSTRACT_DADDY_BACK_GRAB: AnimationClip =
        AnimationClip::from_ps2_speed(382, 396, 1536, false);

    /// Abstract Daddy Labyrinth East rear smother hold loop (`aid=20047` / `0x4e4f`, `spd=2048`,
    /// `sh2pc.exe` `0x008cf558`, loaded from `jms_stg_labyrinth_e.anm` frames `397..=420` @ `30.0 fps`, looping).
    pub const ABSTRACT_DADDY_BACK_LOOP: AnimationClip =
        AnimationClip::from_ps2_speed(397, 420, 2048, true);

    /// Abstract Daddy Labyrinth East rear breakout release (`aid=20048` / `0x4e50`, `spd=1024`,
    /// `SLUS_202.28` `m3_play.c:2218` & `sh2pc.exe` `0x008cf564`, loaded from
    /// `jms_stg_labyrinth_e.anm` frames `421..=435` @ `15.0 fps`).
    pub const ABSTRACT_DADDY_BACK_RELEASE: AnimationClip =
        AnimationClip::from_ps2_speed(421, 435, 1024, false);

    /// Abstract Daddy Labyrinth East rear death collapse (`aid=20049` / `0x4e51`, `spd=512`,
    /// `SLUS_202.28` `m3_play.c:2225` & `sh2pc.exe` `0x008cf570`, loaded from
    /// `jms_stg_labyrinth_e.anm` frames `436..=465` @ `7.5 fps`).
    pub const ABSTRACT_DADDY_BACK_DEATH: AnimationClip =
        AnimationClip::from_ps2_speed(436, 465, 512, false);
}

/// Standard locomotion animation clips for Maria in `xmar_wpnone.anm` (*Born From a Wish*).
///
/// Maria's playable `.anm` files (`xmar_wpnone.anm`, `xmar_wpcolt.anm`, `xmar_wpknif.anm`) hold
/// the exact same base moves at the exact same frames and fixed-point speeds as James (`0x531a00`).
pub struct MariaLocomotionClips;

impl MariaLocomotionClips {
    /// Standing idle loop (`Clip 101`, frames `1..=10`).
    pub const IDLE: AnimationClip = JamesBasicClips::IDLE;
    /// Turn right on the spot (`Clip 102`, frames `14..=28`, `18.75 fps`).
    pub const TURN_RIGHT: AnimationClip = JamesBasicClips::TURN_RIGHT;
    /// Turn left on the spot (`Clip 103`, frames `34..=48`, `18.75 fps`).
    pub const TURN_LEFT: AnimationClip = JamesBasicClips::TURN_LEFT;
    /// Forward walk cycle (`Clip 104`, frames `51..=74`, `20.625 fps`).
    pub const WALK: AnimationClip = JamesBasicClips::WALK;
    /// Backward step cycle (`Clip 105`, frames `75..=98`, `22.5 fps`).
    pub const BACK: AnimationClip = JamesBasicClips::BACK;
    /// Run stage 1 cycle (`Clip 106`, frames `99..=122`, `22.5 fps`).
    pub const RUN1: AnimationClip = JamesBasicClips::RUN1;
    /// Run stage 2 cycle (`Clip 107`, frames `123..=146`, `26.25 fps`).
    pub const RUN2: AnimationClip = JamesBasicClips::RUN2;
    /// Run stage 3 cycle (`Clip 108`, frames `147..=170`, `30.0 fps`).
    pub const RUN3: AnimationClip = JamesBasicClips::RUN3;
    /// Legacy alias for Run stage 1 (`Clip 106`).
    pub const RUN: AnimationClip = JamesBasicClips::RUN1;
    /// Quick 180° turn right (`Clip 109`, frames `171..=190`, `30.0 fps`).
    pub const QUICK_TURN_RIGHT: AnimationClip = JamesBasicClips::QUICK_TURN_RIGHT;
    /// Quick 180° turn left (`Clip 110`, frames `191..=210`, `30.0 fps`).
    pub const QUICK_TURN_LEFT: AnimationClip = JamesBasicClips::QUICK_TURN_LEFT;
    /// Tired breathing loop (`Clip 113`, frames `281..=300`, `15.0 fps`).
    pub const TIRED: AnimationClip = JamesBasicClips::TIRED_1;
    /// Relax idle (`Clip 115`, frames `321..=350`, `5.625 fps`).
    pub const RELAX: AnimationClip = JamesBasicClips::RELAX_1;
    /// Alert look-around (`Clip 118`, frames `411..=440`, `5.625 fps`).
    pub const ALERT: AnimationClip = JamesBasicClips::ALERT;
    /// Right strafe walk (`Clip 124`, frames `516..=539`, `22.5 fps`).
    pub const STRAFE_RIGHT_WALK: AnimationClip = JamesBasicClips::STRAFE_RIGHT_WALK;
    /// Left strafe walk (`Clip 125`, frames `540..=563`, `22.5 fps`).
    pub const STRAFE_LEFT_WALK: AnimationClip = JamesBasicClips::STRAFE_LEFT_WALK;
    /// Right strafe run (`Clip 126`, frames `564..=587`, `30.0 fps`).
    pub const STRAFE_RIGHT_RUN: AnimationClip = JamesBasicClips::STRAFE_RIGHT_RUN;
    /// Left strafe run (`Clip 127`, frames `588..=611`, `30.0 fps`).
    pub const STRAFE_LEFT_RUN: AnimationClip = JamesBasicClips::STRAFE_LEFT_RUN;
    /// Backward ledge drop / collapse fall (`Clip 112`, frames `256..=280`, `15.0 fps`, non-looping).
    pub const FALL: AnimationClip = JamesBasicClips::FALL;
    /// Head-on sprint wall recoil (`Clip 128`, frames `612..=629`, `15.0 fps`, non-looping).
    pub const WALL_F: AnimationClip = JamesBasicClips::WALL_F;
}

/// Complete locomotion clip set configuration for the active playable character (`0x6ceac4`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharacterLocomotionClips {
    pub idle: AnimationClip,
    pub relax: AnimationClip,
    pub alert: AnimationClip,
    pub tired: AnimationClip,
    pub turn_left: AnimationClip,
    pub turn_right: AnimationClip,
    pub walk: AnimationClip,
    pub back: AnimationClip,
    pub strafe_left_walk: AnimationClip,
    pub strafe_right_walk: AnimationClip,
    pub run: AnimationClip,
    pub run2: AnimationClip,
    pub run3: AnimationClip,
    pub strafe_left_run: AnimationClip,
    pub strafe_right_run: AnimationClip,
    pub quick_turn_left: AnimationClip,
    pub quick_turn_right: AnimationClip,
    /// Ledge drop / fall animation (`Clip 112`, `lower_fall` `0x0021f5c0`).
    pub fall: AnimationClip,
    /// Head-on sprint wall recoil animation (`Clip 128`, `lower_wall_f_3d` `0x0011a170`).
    pub wall_f: AnimationClip,
}

impl Default for CharacterLocomotionClips {
    fn default() -> Self {
        Self::JAMES
    }
}

impl CharacterLocomotionClips {
    /// James Sunderland standard locomotion clips (`jms_basic1.anm`).
    pub const JAMES: Self = Self {
        idle: JamesBasicClips::IDLE,
        relax: JamesBasicClips::RELAX_1,
        alert: JamesBasicClips::ALERT,
        tired: JamesBasicClips::TIRED_1,
        turn_left: JamesBasicClips::TURN_LEFT,
        turn_right: JamesBasicClips::TURN_RIGHT,
        walk: JamesBasicClips::WALK,
        back: JamesBasicClips::BACK,
        strafe_left_walk: JamesBasicClips::STRAFE_LEFT_WALK,
        strafe_right_walk: JamesBasicClips::STRAFE_RIGHT_WALK,
        run: JamesBasicClips::RUN1,
        run2: JamesBasicClips::RUN2,
        run3: JamesBasicClips::RUN3,
        strafe_left_run: JamesBasicClips::STRAFE_LEFT_RUN,
        strafe_right_run: JamesBasicClips::STRAFE_RIGHT_RUN,
        quick_turn_left: JamesBasicClips::QUICK_TURN_LEFT,
        quick_turn_right: JamesBasicClips::QUICK_TURN_RIGHT,
        fall: JamesBasicClips::FALL,
        wall_f: JamesBasicClips::WALL_F,
    };

    /// Maria playable locomotion clips (`xmar_wpnone.anm`).
    pub const MARIA: Self = Self {
        idle: MariaLocomotionClips::IDLE,
        relax: MariaLocomotionClips::RELAX,
        alert: MariaLocomotionClips::ALERT,
        tired: MariaLocomotionClips::TIRED,
        turn_left: MariaLocomotionClips::TURN_LEFT,
        turn_right: MariaLocomotionClips::TURN_RIGHT,
        walk: MariaLocomotionClips::WALK,
        back: MariaLocomotionClips::BACK,
        strafe_left_walk: MariaLocomotionClips::STRAFE_LEFT_WALK,
        strafe_right_walk: MariaLocomotionClips::STRAFE_RIGHT_WALK,
        run: MariaLocomotionClips::RUN1,
        run2: MariaLocomotionClips::RUN2,
        run3: MariaLocomotionClips::RUN3,
        strafe_left_run: MariaLocomotionClips::STRAFE_LEFT_RUN,
        strafe_right_run: MariaLocomotionClips::STRAFE_RIGHT_RUN,
        quick_turn_left: MariaLocomotionClips::QUICK_TURN_LEFT,
        quick_turn_right: MariaLocomotionClips::QUICK_TURN_RIGHT,
        fall: MariaLocomotionClips::FALL,
        wall_f: MariaLocomotionClips::WALL_F,
    };
}
