//! Act 2 & *Born from a Wish* interactive puzzle `ev_prog` coroutines (`SH2-254`, `SH2-521`).
//!
//! Modularized by stage area (`AGENTS.md` §2):
//! - [`prison`]: Stage 30 `#4` Roach Room 3x3 Keypad, Stage 32 `#4` Toluca Prison 3-Tablet Gallows
//! - [`labyrinth`]: Stage 34 `#3` Labyrinth Rotating Face Cube (`0x00581c50`), Stage 36 `#1..#3`
//!   Labyrinth 6 Hanged Men (`0x0057f560`, `0x0057f780`, `0x0057fab0`)
//! - [`hotel`]: Stage 40 `#5` Lakeview Hotel Lobby 3 Music Boxes (`0x0057c2a0`), Stage 41 `#10`
//!   Room 204 4-Drum Briefcase (`0x0057adf0`), Stage 42 `#3` Room 312 VCR (`0x00577dd0`)

pub mod hotel;
pub mod labyrinth;
pub mod prison;

pub(crate) use hotel::{tick_hotel_briefcase, tick_hotel_music_box, tick_room312_vcr};
pub(crate) use labyrinth::{tick_labyrinth_cube, tick_labyrinth_hangman};
pub(crate) use prison::{tick_prison_gallows, tick_roach_keypad};
