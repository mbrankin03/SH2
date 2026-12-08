//! Safe binary parser for Silent Hill 2 Skeletal Animations (`.anm`).
//!
//! # Format Architecture & Memory Layout
//! Silent Hill 2 `.anm` files contain keyframed joint transformations (rotation and translation)
//! compressed into sequential 8-bone blocks.
//!
//! ### Animation Block Structure
//! The animation stream consists of repeated chunks corresponding to groups of 8 bones:
//! - **Block Header (4 bytes)**: A 32-bit bitfield containing 8 nibbles (4 bits per bone).
//!   Each 4-bit track code indicates the transform data stored for that bone:
//!   - `1`: Fixed-point Euler rotation (3 $\times$ `i16`, scaled by $1 / 4096.0$ radians).
//!   - `2`: Translation followed by Euler rotation.
//!     If root bone: translation is 3 x `f32` (12 bytes).
//!     If non-root bone: translation is 3 x `f16` half-precision floats (6 bytes).
//!   - `3`: Extended Euler rotation (`3h` + 10-byte padding).
//!   - `4` / `5`: Extended translation and rotation tracks.
//!   - `6`: Dual translation and rotation tracks (used for root trajectories and complex joints).
//! - **Frame Boundaries**:
//!   When `(block * 8)` wraps across the aligned `per_frame = (bone_count + 7) & !7` boundary,
//!   a complete [`AnimationFrame`] has been decoded.

mod math;
mod parser;
mod skinning;

pub use math::{
    euler_to_matrix, euler_to_quat, mat4_inverse, mat4_mul, quat_align_hemisphere, quat_conjugate,
    quat_hermite_slerp, quat_mul, quat_normalize, quat_slerp, quat_to_euler, quat_to_matrix,
    vec3_hermite_catmull_rom,
};
pub use parser::parse_anm;
pub use skinning::{
    apply_axis_angle_delta, blend_frame_in_place, compute_bind_locals, compute_skin_matrices,
    compute_skin_matrices_with_inv, compute_skin_matrices_with_inv_into, evaluate_pose,
    evaluate_pose_into, evaluate_split_body_pose, evaluate_split_body_pose_into,
    hermite_slerp_euler_zyx, interpolate_frames, interpolate_frames_hermite,
    interpolate_frames_hermite_into, interpolate_frames_into, rodrigues_matrix, slerp_euler_zyx,
};

/// Transform track encoding types declared in the 4-bit nibbles of block headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationTrackType {
    /// 3 x `i16` rotation angles (Euler radians / 4096).
    RotationOnly,
    /// Vector translation (3xf32 or 3xf16) and 3 x `i16` rotation.
    TranslationAndRotation,
    /// Rotation track with trailing metadata padding.
    ExtendedRotation,
    /// Extended translation (single-precision root or half-precision joint) and rotation.
    ExtendedTranslationAndRotation1,
    /// Alternate extended translation layout with padding.
    ExtendedTranslationAndRotation2,
    /// Dual translation vectors and rotation (used for complex root motion).
    DualTranslationAndRotation,
    /// Unrecognized track code.
    Unknown(u8),
}

impl From<u8> for AnimationTrackType {
    fn from(val: u8) -> Self {
        match val {
            1 => AnimationTrackType::RotationOnly,
            2 => AnimationTrackType::TranslationAndRotation,
            3 => AnimationTrackType::ExtendedRotation,
            4 => AnimationTrackType::ExtendedTranslationAndRotation1,
            5 => AnimationTrackType::ExtendedTranslationAndRotation2,
            6 => AnimationTrackType::DualTranslationAndRotation,
            other => AnimationTrackType::Unknown(other),
        }
    }
}

/// Rotation and translation for a specific bone in an animation frame.
///
/// Decoded 1:1 from `SLUS_202.28` `shExec` (`0x001002c0`, `Chacter/anime.c:180-393`) and
/// `sh2pc.exe` `FUN_0054fdc0` (`0x0054fdc0`, `sh2pc_00540000.c:8506-8668`).
/// Rotations are stored in Euler radians (scaled from original Q12 `1 / 4096.0` units/radian).
#[derive(Debug, Clone, PartialEq)]
pub struct BoneTransform {
    /// Euler rotation angles $(R_x, R_y, R_z)$ in radians (`3x i16 / 4096.0`), if present.
    pub rotation: Option<[f32; 3]>,
    /// Current-frame translation offset $(T_x, T_y, T_z)$ (`param_2[0x14..0x16]` in `shExec`), if present.
    pub translation: Option<[f32; 3]>,
    /// Next-keyframe translation target $(T_x, T_y, T_z)$ (`param_2[0x28..0x2a]` in `shExec`,
    /// populated by track types `4`, `5`, and `6` for inter-keyframe interpolation).
    pub next_translation: Option<[f32; 3]>,
    /// 10-byte axis-angle interpolation payload (`[axis_x, axis_y, axis_z, angle_rad]`) present in
    /// track types `3..=6` (`shExec` `0x001002c0` lines 372-393 / `sh2pc.exe` `FUN_0054fdc0` lines 8658-8668):
    /// `3x i16` Q15 unit axis (`* 1/32768.0`, `_vitof15`) + `i16` Q12 angle delta (`* 1/4096.0`, `_vitof12`).
    pub axis_angle_delta: Option<[f32; 4]>,
    /// High bit (bit 3, `nibble & 8`) of the 4-bit block header nibble (`param_2 + 0xe2` in `shExec` /
    /// `param_1 + 0xda` in `FUN_0054fdc0`).
    pub nibble_flag: bool,
    /// Encoding descriptor (`nibble & 7`) from the frame block header.
    pub track_type: AnimationTrackType,
}

/// A complete animation frame containing transform entries for each bone.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimationFrame {
    /// Array of bone transforms indexed by skeleton bone ID.
    pub bones: Vec<Option<BoneTransform>>,
}

/// Parsed skeletal animation sequence.
#[derive(Debug, Clone)]
pub struct AnimationFile {
    /// Total number of bones animated by this sequence.
    pub bone_count: usize,
    /// Ordered sequence of decoded animation frames.
    pub frames: Vec<AnimationFrame>,
    /// For each decoded frame `i` (`0..frames.len()`), the span `[prev_keyframe, next_keyframe]`
    /// enclosing `i` across sparse hold frames (`t == 0` for all bones in the frame).
    ///
    /// In Silent Hill 2 cutscene `.anm` files (`haka_agl`, `knife_agl`, `papa_agl`, `mar_deai`,
    /// `gero_edi`, `piano_lau`, `room312`, `fire_agl`, `mry_yarinaoshi_a`, `fukatsu_a`), the 30 FPS
    /// frame stream stores explicit bone keyframes every 3 frames (10 Hz) separated by 2 hold frames
    /// (`t == 0` for all bones). On PS2/PC (`shAnime3d` / `shExec`), the engine interpolates smoothly
    /// across the 3-frame span `[prev_keyframe, next_keyframe]` at 30/60 Hz rather than stepping in
    /// a staircase of 1-frame lerps followed by 2 frozen hold frames.
    pub keyframe_spans: Vec<(usize, usize)>,
}

impl AnimationFile {
    /// Evaluates the continuous keyframe interpolation pair `(f0, f1, frac)` for a continuous 30 FPS
    /// `actor_frame`, automatically bridging sparse hold frames (`t == 0`) so 10/15 Hz keyframed
    /// cutscene tracks interpolate smoothly at full 30/60+ FPS instead of freezing for 2 out of every 3 frames.
    #[inline]
    pub fn sample_span_at(&self, actor_frame: f32) -> (usize, usize, f32) {
        let n = self.frames.len();
        if n == 0 {
            return (0, 0, 0.0);
        }
        let clamped = actor_frame.clamp(0.0, (n - 1) as f32);
        let idx = (clamped.floor() as usize).min(n - 1);
        if let Some(&(k0, k1)) = self.keyframe_spans.get(idx) {
            if k1 > k0 && k1 < n {
                let span = (k1 - k0) as f32;
                let frac = ((clamped - (k0 as f32)) / span).clamp(0.0, 1.0);
                return (k0, k1, frac);
            }
        }
        let f1 = (idx + 1).min(n - 1);
        (idx, f1, clamped.fract())
    }
}
