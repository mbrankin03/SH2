//! `SH2-445` headless Layer 4 visual proofs:
//! - `neck_seam`: `cb03` (`note_20261229_130710`) `hll_jms.mdl` UV-seam normal welding check.
//! - `ps01_ru25`: `ps01` (`note_20261229_132416`) & `ru25` (`note_20261229_131518`) room point-light
//!   shadow direction, attached Hunting Rifle (`0x806`), and 2-pass separable bilateral blur.
//! - `ps97_cc77`: `ps97` (`note_20261229_131147` / `131228`) Abstract Daddy culling + 1.0 s
//!   flashlight opacity fade-in strip, and `cc77` (`note_20261229_132103`) grounded drop shadow.

mod harness;
mod neck_seam;
mod ps01_ru25;
mod ps97_cc77;
