//! Cutscene actor runtime state and `.anm`/`.cls` frame offset initialization (`Event/demoview.c`).

use glam::Vec3;

use super::super::anim_info::{
    derive_demo_actor_anm_and_cls_paths, find_drama_demo_anim_info, DramaDemoAnimInfo,
};
use super::super::catalog::DramaDemoPlayInfo;
use super::super::culling::ActorBoundingSphere;

/// Runtime state of a single actor inside an active `.dds` cutscene (`SubCharacter` in `Event/demoview.c`).
#[derive(Debug, Clone)]
pub struct CutsceneActorRuntime {
    /// Actor slot index (`0..n_chars`).
    pub slot_index: usize,
    /// Raw actor name from `.dds` header (e.g. `"hhh_jms_pos"`).
    pub actor_name: String,
    /// Resolved `DramaDemo_AnimInfo` entry if present in the 84-entry table.
    pub anim_info: Option<&'static DramaDemoAnimInfo>,
    /// Derived `.anm` relative asset path for this demo folder.
    pub anm_path: String,
    /// Derived `.cls` facial morph animation relative asset path if applicable.
    pub cls_path: Option<String>,
    /// Raw visibility flag authored in the `.dds` script (`status & 1`).
    pub script_visible: bool,
    /// Whether this actor is currently culled because it is parked outside the authored `4:3`
    /// camera frustum on a widescreen/ultrawide viewport or despawned by a scene-specific fix (`SH2-77`).
    pub culled_offscreen_4x3: bool,
    /// Effective visibility (`script_visible && !culled_offscreen_4x3`).
    pub visible: bool,
    /// World-space bounding sphere used for `4:3` off-screen frustum culling (`SH2-77`).
    pub bounding_sphere: ActorBoundingSphere,
    /// Current world-space position (`pos + offset`).
    pub position: Vec3,
    /// Current Y rotation in radians (`PI` during `DdsPlay`).
    pub yaw_radians: f32,
    /// Current animation ID (`aid`, initialized to `start_aid` and incremented on each `Key 0x11` after the first).
    pub current_aid: u16,
    /// Number of `Key 0x11` (`DramaDemoAnimationStart`) triggers processed for this actor.
    pub subclip_index: usize,
    /// Continuous 30 FPS animation frame within the current sub-clip (`scene_frame - subclip_start_frame`).
    pub local_anm_frame: f32,
    /// Optional scene-specific animation frame override (e.g. James's smooth widescreen pre-roll walk cycle
    /// in `hei_lau` during frames `172.0..240.0`, `SH2-77`).
    pub anm_frame_override: Option<f32>,
    /// Starting 30 FPS frame offset inside the actor's `.anm` file (accounts for multi-part
    /// cutscenes such as `mar_deai_e`, `papa_agl`, `piano_lau_e`, Laura's 226-frame `piano_lau_a` prefix,
    /// and NPC gameplay base clips prepended to `agl.anm`, `hhh_edi.anm`, `hhh_mar.anm`, `mry.anm`, `bos.anm`).
    pub anm_frame_offset: u16,
    /// Starting 30 FPS frame offset inside the actor's `.cls` facial morph cluster file.
    /// Unlike `.anm` files (which prepend NPC gameplay clips), `.cls` files only contain facial
    /// cutscene sub-clips (`clani_adr_list`).
    pub cls_frame_offset: u16,
    /// Starting byte offset inside the actor's `.anm` file when a retail demo `.anm` prepends a
    /// different-format gameplay `.anm` block before the cutscene sub-clip header (e.g.
    /// `data/demo/boat1/boat.anm` prepends `data/chr/boat/boat.anm` `0x2222 0x0002` at
    /// `0..0x819c`, so the `boat1` `0xaaaa 0x000a` clip begins at byte `0x819c` = `33_180`;
    /// `SLUS_202.28` `shCharacterHumanBOTAnimeSet` `0x0026ed40`, `sh2pc.exe` `0x00540480` +
    /// `DAT_008bb790[1]`).
    pub anm_byte_offset: usize,
    /// Optional `(subclip_start_scene_frame, anm_frame_delta)` applied to `.anm` sampling once
    /// `base_frame >= subclip_start_scene_frame`, without affecting `.cls` facial morph timing.
    ///
    /// Gated directly on `base_frame >= start_frame` (rather than `subclip_index >= 1`) because
    /// `DemoDdsEvaluator::sample_at` pre-loads `floor(scene_frame) + 1` for interpolation, which
    /// increments `subclip_index` one frame early at `start_frame - 1`.
    ///
    /// Used by `reizouko` (`demo_no == 47`, `data/demo/reizouko/reizouko.dds`), where sub-clip 1
    /// starts at scene frame `758` and retail `sh2pc.exe` advances both `hhh_mar.anm`
    /// (`0x008bbb40 = 0x0`, `0x008bbb44 = 0x413dc` -> frame `778`) and `i_lring.anm`
    /// (`0x008bac7c = 0x0`, `0x008bac80 = 0x1560` -> frame `778`) by `+20` frames while `.cls`
    /// stays aligned at `0`/`758` (`SH2-536`).
    pub anm_subclip_delta: Option<(u16, u16)>,
}

impl CutsceneActorRuntime {
    /// Returns the continuous global 30 FPS frame index inside the actor's `.anm` file
    /// (`base_frame + anm_frame_offset + subclip_delta`).
    #[inline]
    pub fn global_anm_frame(&self, scene_frame: f32) -> f32 {
        let base_frame = self.anm_frame_override.unwrap_or(scene_frame.max(0.0));
        let subclip_delta = match self.anm_subclip_delta {
            Some((start_frame, delta)) if base_frame >= (start_frame as f32) => delta as f32,
            _ => 0.0,
        };
        base_frame + (self.anm_frame_offset as f32) + subclip_delta
    }

    /// Returns the continuous global 30 FPS frame index inside the actor's `.cls` facial morph file
    /// (`base_frame + cls_frame_offset`).
    #[inline]
    pub fn global_cls_frame(&self, scene_frame: f32) -> f32 {
        let base_frame = self.anm_frame_override.unwrap_or(scene_frame.max(0.0));
        base_frame + (self.cls_frame_offset as f32)
    }

    /// Computes the 4x4 row-major world transformation matrix for this cutscene actor (`rot_y = PI`, `pos = position`).
    pub fn world_matrix_row_major(&self) -> [[f32; 4]; 4] {
        let (s, c) = self.yaw_radians.sin_cos();
        [
            [c, 0.0, s, self.position.x],
            [0.0, 1.0, 0.0, self.position.y],
            [-s, 0.0, c, self.position.z],
            [0.0, 0.0, 0.0, 1.0],
        ]
    }
}

/// Initializes per-actor runtime descriptors and `.anm`/`.cls` frame offsets from a `.dds` header.
pub(super) fn build_cutscene_actors(
    info: &DramaDemoPlayInfo,
    character_names: &[String],
) -> Vec<CutsceneActorRuntime> {
    let mut actors = Vec::with_capacity(character_names.len());
    for (idx, name) in character_names.iter().enumerate() {
        let anim_info = find_drama_demo_anim_info(name);
        let (anm_path, cls_path) = derive_demo_actor_anm_and_cls_paths(info.dds_path, name);
        let start_aid = anim_info.map(|a| a.start_aid).unwrap_or(0);
        let clean_actor = name.trim_matches('\0').trim();
        // 1. Sub-clip prefix shared by BOTH `.anm` and `.cls` (e.g. in `data/demo/piano_lau/`,
        // `lau.anm`, `lau.cls`, and `i_letter.anm` prepend the 226-frame `piano_lau_a` sub-clip
        // before the 3,221-frame `piano_lau_b` + `piano_lau_e` tracks `[226, 243, 720, 716, 781, 761]`).
        let extra_subclip_offset = if (info.dds_path.ends_with("piano_lau_b.dds")
            || info.dds_path.ends_with("piano_lau_e.dds")
            || info.dds_path.ends_with("piano_lau.dds"))
            && (clean_actor.eq_ignore_ascii_case("lau_pos")
                || clean_actor.eq_ignore_ascii_case("i_letter_pos"))
        {
            226u16
        } else if info.dds_path.ends_with("saisho_c.dds")
            && (clean_actor.eq_ignore_ascii_case("hhh_jms_pos")
                || clean_actor.eq_ignore_ascii_case("i_kakuzai_pos")
                || clean_actor.eq_ignore_ascii_case("scu_pos"))
        {
            // In `data/demo/saisho/` (`sh2pc.exe` `0x0059e03e..0x0059e07f`), `hhh_jms.anm`,
            // `hhh_jms.cls`, `i_kakuzai.anm`, and `scu.anm` concatenate `saisho.dds` (1434 frames)
            // followed by `saisho_c.dds` (343 frames).
            1434u16
        } else if info.dds_path.ends_with("saisho_d.dds") {
            // In `data/demo/saisho/`, `hhh_jms.anm` + `hhh_jms.cls` concatenate `saisho` (1434) +
            // `saisho_c` (343) + `saisho_d` (1102), while `i_radio.anm` is absent from `saisho_c`
            // and concatenates `saisho` (1434) + `saisho_d` (1102).
            if clean_actor.eq_ignore_ascii_case("hhh_jms_pos") {
                1777u16
            } else if clean_actor.eq_ignore_ascii_case("i_radio_pos") {
                1434u16
            } else {
                0u16
            }
        } else if info.dds_path.contains("/sankaku1/")
            && clean_actor.eq_ignore_ascii_case("mkn_2_pos")
        {
            // In `data/demo/sankaku1/mkn.anm` (5,152 frames = 2,576 * 2), `mkn_1_pos` uses
            // frames [0..2576) and `mkn_2_pos` uses frames [2576..5152).
            2576u16
        } else if info.dds_path.contains("/red_taiketsu/")
            && clean_actor.eq_ignore_ascii_case("oni_2_pos")
        {
            // Retail `sh2pc.exe` `*_anime_adr_list` (`0x008bb030 = 0x28458`), `red_taiketsu.dds`
            // `n_frames = 2441`: `oni_1_pos` uses [0..2441), `oni_2_pos` uses [2441..4882).
            2441u16
        } else if info.dds_path.contains("/red_ceo/")
            && clean_actor.eq_ignore_ascii_case("oni_2_pos")
        {
            // Retail `sh2pc.exe` `*_anime_adr_list` (`0x008bb038 = 0xbc24`), `red_ceo.dds`
            // `n_frames = 170`: `oni_1_pos` uses [0..170), `oni_2_pos` uses [170..340).
            170u16
        } else if info.dds_path.contains("/lau_damasu2/")
            && clean_actor.eq_ignore_ascii_case("ike_2_pos")
        {
            // Retail `sh2pc.exe` `*_anime_adr_list` (`0x008bb058 = 0xfcd4`), `lau_damasu_2.dds`
            // `n_frames = 2207`: `ike_1_pos` uses [0..2207), `ike_2_pos` uses [2207..4414).
            2207u16
        } else if info.dds_path.contains("/mar_hagureru/")
            && clean_actor.eq_ignore_ascii_case("i_mtablet_2_pos")
        {
            // Retail `sh2pc.exe` `*_anime_adr_list` (`0x008bad38 = 0x0`, `0x008bad3c = 0x1450`,
            // `0x008bad40 = 0x1c88`, `0x008bad44 = 0x30e4`); `i_mtablet.anm` (`0x3924` bytes)
            // repeats its header at file offset `0x1c8c` (after 4 pad bytes at `0x1c88`, before
            // the 12-byte trailer), `hagureru.dds` `n_frames = 1423`: `i_mtablet_1_pos` uses
            // [0..1423), `i_mtablet_2_pos` uses [1423..2846).
            1423u16
        } else if info.dds_path.ends_with("gekijou_b.dds")
            && (clean_actor.eq_ignore_ascii_case("hhh_mar_pos")
                || clean_actor.eq_ignore_ascii_case("hhl_jms_pos"))
        {
            // In `data/demo/gekijou_a/`, `hhh_mar.{anm,cls}` and `hhl_jms.{anm,cls}` (1,398 frames)
            // concatenate `gekijou_a` (560) + `gekijou_b` (838), whereas `i_keyspe.anm` (838 frames)
            // is absent from `gekijou_a` and starts at frame `0` (`sh2pc.exe` `0x008bbb64 = 0x24c64`,
            // `0x008bbf9c = 0x253ac`, `0x008bacd4 = 0x0`, `SH2-536`).
            560u16
        } else if info.dds_path.ends_with("killer_edi_2.dds")
            && clean_actor.eq_ignore_ascii_case("b_d06_pos")
        {
            // `#73 killer_edi_2` (`SH2-523`): `data/demo/killer_edi/b_d06.anm` (2,948f) concatenates
            // `killer_edi.dds` (2,872f) + `killer_edi_2.dds` (76f). Retail `sh2pc.exe` `0x008cd210`
            // `aid = 0x27ba`, `FUN_0053bbd0` (`DAT_008badf8 = 0x002d1c` -> frame 2872).
            2872u16
        } else if info.dds_path.ends_with("killer_edi_4.dds")
            && (clean_actor.eq_ignore_ascii_case("b_d10_pos")
                || clean_actor.eq_ignore_ascii_case("hhh_edi_pos")
                || clean_actor.eq_ignore_ascii_case("i_colt_pos"))
        {
            // `#75 killer_edi_4` (`SH2-523`): `data/demo/killer_edi_e/{b_d10.anm, hhh_edi.{anm,cls}, i_colt.anm}`
            // concatenate `#74 killer_edi_3` (2,570f = 670+779+470+651) followed by `#75 killer_edi_4`
            // (1,482f = 211+1271). Retail `sh2pc.exe` `0x008cd3e8`:
            // - `b_d10_pos` (`aid 0x27f2`, `DAT_008baed8 = 0x0028fc` -> f2570)
            // - `hhh_edi_pos` (`aid 0x11ae`, `ModelLoadInfo 0x008cd328`/`0x008cd460`,
            //   `.cls` `DAT_008bb8e0 = 0x000578` -> f2570, `.anm` `DAT_008bb870 = 0x01f990` -> f2572 = 2570+2)
            // - `i_colt_pos` (`aid 0x27ca`, `DAT_008bae38 = 0x00342c` -> f2572 = 2570+2)
            // (`hhh_jms_pos` uses `data/demo/killer_edi_i/hhh_jms.{anm,cls}` starting at f0.)
            2570u16
        } else {
            0u16
        };

        // 2. Gameplay base-clip prefix stored ONLY at the start of NPC/boss `.anm` files
        // (`dangela_anime_adr_list`, `deddie_anime_adr_list`, `dlaura_anime_adr_list`,
        // `dmaria_anime_adr_list`, `dmary_anime_adr_list`, `dboss_anime_adr_list`), which is
        // absent from `.cls` facial morph files (`clani_adr_list`).
        let anm_gameplay_prefix = if clean_actor.eq_ignore_ascii_case("agl_pos") {
            if info.dds_path.contains("/haka_agl/") {
                156u16
            } else if info.dds_path.contains("/papa_agl/") {
                69u16
            } else if info.dds_path.contains("/fire_agl/") {
                165u16
            } else {
                0u16
            }
        } else if clean_actor.eq_ignore_ascii_case("hhh_edi_pos") {
            if info.dds_path.contains("/gero_edi/") {
                72u16
            } else if info.dds_path.contains("/bp_edi_2/") {
                71u16
            } else if info.dds_path.contains("/killer_edi_e/") {
                // `#74 killer_edi_3` & `#75 killer_edi_4` (`SH2-523`): `data/demo/killer_edi_e/hhh_edi.anm`
                // (4,054f) prepends a 2-frame base clip absent from `hhh_edi.cls` (4,052f).
                // Retail `sh2pc.exe` `FUN_00540970`: `aid 0x11aa` `DAT_008bb860 = 0x000658` (f2) vs
                // `.cls` `DAT_008bb8d0 = 0x0` (f0); `aid 0x11ae` `DAT_008bb870 = 0x01f990` (f2572) vs
                // `.cls` `DAT_008bb8e0 = 0x000578` (f2570).
                2u16
            } else {
                0u16
            }
        } else if clean_actor.eq_ignore_ascii_case("lll_edi_pos")
            && info.dds_path.ends_with("killer_edi_2.dds")
        {
            // `#73 killer_edi_2` (`SH2-523`): `data/demo/killer_edi_d/lll_edi.anm` (513f) prepends
            // 437 gameplay/defeat frames before the 76-frame escape clip (`[437..513)`).
            // Retail `sh2pc.exe` `0x008cd210` `aid = 0x1a91`, `FUN_0053c360` (`DAT_008bb010 = 0x030394` -> f437).
            437u16
        } else if clean_actor.eq_ignore_ascii_case("i_colt_pos")
            && info.dds_path.contains("/killer_edi_e/")
        {
            // `#74 killer_edi_3` & `#75 killer_edi_4` (`SH2-523`): `data/demo/killer_edi_e/i_colt.anm`
            // (4,054f) prepends a 2-frame base clip before `#74` (2,570f) + `#75` (1,482f).
            // Retail `sh2pc.exe` `FUN_0053bbd0`: `aid 0x27c6` `DAT_008bae28 = 0x00002c` (f2);
            // `aid 0x27ca` `DAT_008bae38 = 0x00342c` (f2572 = 2570 + 2).
            2u16
        } else if clean_actor.eq_ignore_ascii_case("b_piz_pos")
            && info.dds_path.contains("/bp_edi_2/")
        {
            71u16
        } else if clean_actor.eq_ignore_ascii_case("hhh_mar_pos") {
            if info.dds_path.contains("/mar_deai/") {
                15u16
            } else if info.dds_path.contains("/mar_hagureru/") {
                72u16
            } else if info.dds_path.contains("/mar_ikiteruka/") {
                168u16
            } else {
                0u16
            }
        } else if clean_actor.eq_ignore_ascii_case("b_rei_pos")
            && info.dds_path.contains("/reizouko/")
        {
            // `data/demo/reizouko/b_rei.anm` (1,068 frames) prepends a 4-frame gameplay base clip:
            // `sh2pc.exe` `0x008bac6c = 0xa0` (frame `4`), `0x008bac70 = 0xf78` (frame `762 = 758 + 4`, `SH2-536`).
            4u16
        } else if clean_actor.eq_ignore_ascii_case("lau_pos")
            || clean_actor.eq_ignore_ascii_case("i_letter_pos")
        {
            if info.dds_path.contains("/hei_lau/") {
                73u16
            } else if info.dds_path.contains("/lau_damasu/") {
                91u16
            } else {
                0u16
            }
        } else if clean_actor.eq_ignore_ascii_case("mry_pos") {
            if info.dds_path.contains("/mry_yarinaoshi_a/")
                || info.dds_path.contains("/fukatsu_a/")
                || info.dds_path.contains("/jisatsu_a/")
            {
                67u16
            } else if info.dds_path.contains("/mar_isho_a/") {
                68u16
            } else {
                0u16
            }
        } else if clean_actor.eq_ignore_ascii_case("bos_pos")
            && (info.dds_path.contains("/mry_yarinaoshi_a/")
                || info.dds_path.contains("/fukatsu_a/")
                || info.dds_path.contains("/jisatsu_a/")
                || info.dds_path.contains("/mar_isho_a/"))
        {
            627u16
        } else {
            0u16
        };

        // 3. Byte offset where the cutscene `.anm` sub-clip header starts when the retail file
        // prepends a gameplay `.anm` using a DIFFERENT bone/compression format header (`0x2222`
        // vs `0xaaaa`): `data/demo/boat1/boat.anm` embeds `data/chr/boat/boat.anm` at `0..0x819c`
        // (`33,180` B, 474 frames), whereas `boat2/boat.anm` and `fukatsu_d/boat.anm` start
        // directly at byte `0` (`SLUS_202.28` `shCharacterHumanBOTAnimeSet` `0x0026ed40`,
        // `sh2pc.exe` `0x00540480`, `DAT_008bb790[1] = 0x819c`).
        let anm_byte_offset =
            if clean_actor.eq_ignore_ascii_case("boat_pos") && info.dds_path.contains("/boat1/") {
                0x819c
            } else {
                0
            };

        // 4. Per-subclip `.anm` frame delta when a cutscene's second `Key 0x11` sub-clip skips
        // extra frames inside `.anm` that are absent from `.cls`: in `data/demo/reizouko/`,
        // sub-clip 0 (`0..758`) starts at frame `0` (`0x008bbb40 = 0x0`, `0x008bac7c = 0x0`), while
        // sub-clip 1 (`scene_frame >= 758`, `subclip_index >= 1`) starts at frame `778 = 758 + 20`
        // (`sh2pc.exe` `0x008bbb44 = 0x413dc` for `hhh_mar.anm`, `0x008bac80 = 0x1560` for
        // `i_lring.anm`; `.cls` stays aligned at `0`/`758`, `SH2-536`).
        let anm_subclip_delta = if info.dds_path.contains("/reizouko/")
            && (clean_actor.eq_ignore_ascii_case("hhh_mar_pos")
                || clean_actor.eq_ignore_ascii_case("i_lring_pos"))
        {
            Some((758u16, 20u16))
        } else {
            None
        };

        let cls_frame_offset = info.anm_frame_offset.saturating_add(extra_subclip_offset);
        let anm_frame_offset = cls_frame_offset.saturating_add(anm_gameplay_prefix);
        let bounding_sphere = ActorBoundingSphere::for_actor(name, anim_info);
        actors.push(CutsceneActorRuntime {
            slot_index: idx,
            actor_name: name.clone(),
            anim_info,
            anm_path,
            cls_path,
            script_visible: false,
            culled_offscreen_4x3: false,
            visible: false,
            bounding_sphere,
            position: Vec3::ZERO,
            yaw_radians: std::f32::consts::PI,
            current_aid: start_aid,
            subclip_index: 0,
            local_anm_frame: 0.0,
            anm_frame_override: None,
            anm_frame_offset,
            cls_frame_offset,
            anm_byte_offset,
            anm_subclip_delta,
        });
    }
    actors
}
