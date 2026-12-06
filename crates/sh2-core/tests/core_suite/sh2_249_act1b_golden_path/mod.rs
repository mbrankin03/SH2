//! Automated Act 1B (`Stages 14..=27`) Headless Golden-Path & Parity Test Suite (`SH2-249`).
//!
//! Split cleanly into focused submodules (each <= 450 LOC, `AGENTS.md` §2):
//! - `town_bowling_hospital_normal`: All 29 Act 1B cutscenes, Stage 14–17 Town West / Bowling /
//!   Heaven's Night, and Stages 18–21 Brookhaven Hospital Normal across all 4 riddle difficulties.
//! - `hospital_otherworld_and_riddles`: Stages 22–27 Brookhaven Hospital Otherworld (Flesh Lips
//!   boss + `flesh_lips_battle_cleared`, Refrigerator, Angel Door rings, Elevator + Trick-or-Treat
//!   Radio Quiz, Quiz Chest, Basement Corridor PH Chase), Night Town Wrench -> Old Bronze Key ->
//!   Stage 28 handoff, and live `GoldenPathRunner` retail-asset checks.

mod hospital_otherworld_and_riddles;
mod town_bowling_hospital_normal;
