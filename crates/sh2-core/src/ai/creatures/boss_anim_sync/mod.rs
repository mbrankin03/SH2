//! Per-species boss & special-enemy animation synchronization helpers (`E-C3`).
//!
//! Split by encounter group to keep every module cohesive and well below the 600 LOC ceiling.
//!
//! # Ground Truth & Binary References
//! - `enMoveExec` (`SLUS_202.28` `0x00143aa0`): advances skeletal clips and applies root-motion
//!   displacement scaled by Q12 animation playback speed (`*(i16*)(work + 0xc) / 4096.0`).
//! - `en*AnimeExec` completion signal (`*(i32*)(work + 0x14) == -1`):
//!   - `enPAPAnimeExec` (`en_pap.c`), `enARMAnimeExec` (`en_arm.c`), `enIKEAnimeExec` (`en_ike.c`),
//!   - `enREDAnimeExec` (`en_red.c`), `enONIAnimeExec` (`en_oni.c`), `enBOSAnimeExec` (`en_bos.c`),
//!   - `enEDBAnimeExec` (`en_edb.c`).

mod eddie_mary;
mod flesh_lips_daddy;
mod pyramid_head;
