//! Reusable Headless Golden-Path Campaign Test Harness (`SH2-247`).
//!
//! Steps [`CampaignOrchestrator`](super::CampaignOrchestrator), [`SimulationCore`](crate::SimulationCore),
//! and [`AiSubsystem`](crate::ai::AiSubsystem) deterministically at 60 Hz while loading real retail
//! `.cld`, `.cam`, `.fcl`, and `.mes` files via [`sh2_assets::AssetPathResolver`] on every
//! `CampaignEffects::load_room` transition.
//!
//! Zero GPU/audio/windowing dependencies (`AGENTS.md` §1) — designed for Act 1A/1B/2A/2B/BFaW
//! golden-path regression suites (`SH2-248`..`SH2-252`).

pub mod assertions;
pub mod runner;

pub use assertions::{GoldenPathAssertion, GoldenPathError};
pub use runner::{GoldenPathAction, GoldenPathReport, GoldenPathRunner, GOLDEN_PATH_DT_60HZ};
