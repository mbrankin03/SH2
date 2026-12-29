//! Interactive Guided QA Tour playlists (`--qa-tour <playlist>`, `SH2-379`).
//!
//! Pure, UI-independent playlist catalogs and navigation state machine in `sh2-debug`
//! (`AGENTS.md` §1). Every stage ID, room code, DramaDemo cutscene ID, boss spawn, item ID,
//! and story flag is derived 1:1 from verified `sh2-core` tables (`AGENTS.md` §3).

mod catalog_bosses;
mod catalog_campaign;
mod catalog_chapters_act1;
mod catalog_chapters_act2;
mod catalog_cutaways;
mod catalog_cutscenes;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cutaways;

use std::fmt;
use std::str::FromStr;

use sh2_core::campaign::{resolve_canonical_stage_entry_pose, ScriptedEnemySpawn};
use sh2_core::room_loader::stage_room_descriptor;

pub use catalog_bosses::STOPS_BOSSES;
pub use catalog_campaign::STOPS_CAMPAIGN;
pub use catalog_chapters_act1::{STOPS_BLUECREEK, STOPS_HOSPITAL, STOPS_TOWN, STOPS_WOODSIDE};
pub use catalog_chapters_act2::{STOPS_HOTEL, STOPS_LABYRINTH, STOPS_PRISON};
pub use catalog_cutaways::STOPS_CUTAWAYS;
pub use catalog_cutscenes::STOPS_CUTSCENES;

/// Selectable guided QA tour playlist (`--qa-tour <playlist>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QaTourPlaylistKind {
    /// Full-game curated campaign tour from Observation Deck to Lakeview Hotel Otherworld.
    Campaign,
    /// Opening & outdoor town chapters (Observation Deck, Forest Trail, Town East/West, Bowling).
    Town,
    /// Wood Side Apartments 1F/2F/3F & Courtyard (incl. Room 205 Mannequin, Room 202 moths, Room 307 PH closet).
    WoodSide,
    /// Blue Creek Apartments 1F, 2F, and Stairwell.
    BlueCreek,
    /// Brookhaven Hospital Normal & Otherworld floors.
    Hospital,
    /// Historical Society, Underground Well/Bug Room, and Toluca Prison.
    Prison,
    /// Labyrinth West, East, and North.
    Labyrinth,
    /// Toluca Lake and Lakeview Hotel Normal & Otherworld.
    Hotel,
    /// Curated in-game real-time 3D DramaDemo cutscenes with post-cutscene gameplay drop-in.
    Cutscenes,
    /// Interactive puzzles, `carsol.tex` cursor cutaways, elevators, and wall-map / examine stops.
    Cutaways,
    /// Direct drop-in to every major boss encounter with stage-appropriate loadout.
    Bosses,
}

/// All available [`QaTourPlaylistKind`] variants in canonical display order.
pub const ALL_QA_TOUR_PLAYLISTS: &[QaTourPlaylistKind] = &[
    QaTourPlaylistKind::Campaign,
    QaTourPlaylistKind::Town,
    QaTourPlaylistKind::WoodSide,
    QaTourPlaylistKind::BlueCreek,
    QaTourPlaylistKind::Hospital,
    QaTourPlaylistKind::Prison,
    QaTourPlaylistKind::Labyrinth,
    QaTourPlaylistKind::Hotel,
    QaTourPlaylistKind::Cutscenes,
    QaTourPlaylistKind::Bosses,
    QaTourPlaylistKind::Cutaways,
];

impl QaTourPlaylistKind {
    /// Canonical lowercase CLI identifier accepted by `--qa-tour <playlist>`.
    #[must_use]
    pub const fn cli_name(self) -> &'static str {
        match self {
            Self::Campaign => "campaign",
            Self::Town => "town",
            Self::WoodSide => "woodside",
            Self::BlueCreek => "bluecreek",
            Self::Hospital => "hospital",
            Self::Prison => "prison",
            Self::Labyrinth => "labyrinth",
            Self::Hotel => "hotel",
            Self::Cutscenes => "cutscenes",
            Self::Cutaways => "cutaways",
            Self::Bosses => "bosses",
        }
    }

    /// Human-readable title displayed in the QA Tour HUD banner and `--qa-tour-list`.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Campaign => "Campaign",
            Self::Town => "Town & Intro",
            Self::WoodSide => "Wood Side",
            Self::BlueCreek => "Blue Creek",
            Self::Hospital => "Brookhaven",
            Self::Prison => "Society & Prison",
            Self::Labyrinth => "Labyrinth",
            Self::Hotel => "Lakeview Hotel",
            Self::Cutscenes => "Cutscenes",
            Self::Cutaways => "Cutaways & Puzzles",
            Self::Bosses => "Boss Fights",
        }
    }

    /// Ordered slice of [`QaTourStop`] entries belonging to this playlist.
    #[must_use]
    pub const fn stops(self) -> &'static [QaTourStop] {
        match self {
            Self::Campaign => STOPS_CAMPAIGN,
            Self::Town => STOPS_TOWN,
            Self::WoodSide => STOPS_WOODSIDE,
            Self::BlueCreek => STOPS_BLUECREEK,
            Self::Hospital => STOPS_HOSPITAL,
            Self::Prison => STOPS_PRISON,
            Self::Labyrinth => STOPS_LABYRINTH,
            Self::Hotel => STOPS_HOTEL,
            Self::Cutscenes => STOPS_CUTSCENES,
            Self::Cutaways => STOPS_CUTAWAYS,
            Self::Bosses => STOPS_BOSSES,
        }
    }

    /// Formats a human-readable table of all playlists and their stop counts for `--qa-tour-list`.
    #[must_use]
    pub fn format_playlist_list() -> String {
        let mut out = String::from("Available --qa-tour playlists:\n");
        for &kind in ALL_QA_TOUR_PLAYLISTS {
            let count = kind.stops().len();
            out.push_str(&format!(
                "  {:<12} {:<18} ({} stop{})\n",
                kind.cli_name(),
                kind.display_name(),
                count,
                if count == 1 { "" } else { "s" }
            ));
        }
        out
    }
}

impl fmt::Display for QaTourPlaylistKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Error returned when parsing an unknown `--qa-tour` playlist identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseQaTourPlaylistError {
    /// Raw user-supplied playlist string.
    pub input: String,
}

impl fmt::Display for ParseQaTourPlaylistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown QA tour playlist '{}' (expected one of: campaign, town, woodside, bluecreek, hospital, prison, labyrinth, hotel, cutscenes, cutaways, bosses)",
            self.input
        )
    }
}

impl std::error::Error for ParseQaTourPlaylistError {}

impl FromStr for QaTourPlaylistKind {
    type Err = ParseQaTourPlaylistError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let normalized = s.trim().to_ascii_lowercase().replace(['-', '_', ' '], "");
        match normalized.as_str() {
            "campaign" | "all" | "full" => Ok(Self::Campaign),
            "town" | "intro" | "towneast" | "townwest" => Ok(Self::Town),
            "woodside" | "apartments" | "apt" => Ok(Self::WoodSide),
            "bluecreek" | "bc" => Ok(Self::BlueCreek),
            "hospital" | "brookhaven" => Ok(Self::Hospital),
            "prison" | "society" | "toluca" => Ok(Self::Prison),
            "labyrinth" | "lab" => Ok(Self::Labyrinth),
            "hotel" | "lakeview" => Ok(Self::Hotel),
            "cutscenes" | "cutscene" | "demos" | "dramademo" => Ok(Self::Cutscenes),
            "cutaways" | "cutaway" | "puzzles" | "puzzle" => Ok(Self::Cutaways),
            "bosses" | "boss" => Ok(Self::Bosses),
            _ => Err(ParseQaTourPlaylistError {
                input: s.to_string(),
            }),
        }
    }
}

/// Single curated stop inside a guided QA tour playlist (`SH2-379`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QaTourStop {
    /// Short unique identifier slug (e.g. `"woodside-room-205"`, `"boss-eddie-1"`).
    pub id: &'static str,
    /// Human-readable stop title shown in the HUD banner.
    pub title: &'static str,
    /// Concise checklist describing what the QA tester should verify at this stop.
    pub what_to_check: &'static str,
    /// Verified retail stage ID (`1..=58`, `StgOverlayGetStageData` `0x00228670` / `0x00494ec0`).
    pub stage_id: u16,
    /// Optional explicit room code override (e.g. `Some("ap30")`); `None` uses the stage default.
    pub room_id: Option<&'static str>,
    /// Optional binary-verified spawn `(pos_mm, yaw_rad)` override in PS2 world millimeters & radians.
    pub spawn_pos_override: Option<([f32; 3], f32)>,
    /// Optional `DramaDemoPlayInfo::id` to launch immediately upon entering this stop.
    pub cutscene_id: Option<&'static str>,
    /// When `cutscene_id` is `Some`, drops James directly into live gameplay at this stop after EOF/skip.
    pub drop_into_gameplay_after_cutscene: bool,
    /// Verified `ITEM_CATALOG` `(item_id, quantity)` pairs granted on stop entry.
    pub pre_grant_items: &'static [(u8, u16)],
    /// Verified `EventFlags` indices set on stop entry.
    pub pre_set_flags: &'static [usize],
    /// Optional explicit flashlight power state (`Some(true)` ON, `Some(false)` OFF, `None` default).
    pub flashlight_on: Option<bool>,
    /// Optional verified `ITEM_CATALOG` weapon ID to auto-equip on stop entry (e.g. `4` Handgun, `6` Shotgun).
    pub weapon_equip: Option<u8>,
    /// Optional binary-verified scripted boss spawns injected directly into `AiSubsystem` on stop entry.
    pub scripted_boss_spawns: &'static [ScriptedEnemySpawn],
}

impl QaTourStop {
    /// Resolves the binary-derived spawn pose `(pos_mm, yaw_rad)` for this stop.
    #[must_use]
    pub fn resolve_spawn_pose(&self) -> ([f32; 3], f32) {
        self.spawn_pos_override
            .unwrap_or_else(|| resolve_canonical_stage_entry_pose(self.stage_id))
    }

    /// Returns the canonical retail stage name from `stage_room_descriptor`.
    #[must_use]
    pub fn stage_name(&self) -> &'static str {
        stage_room_descriptor(self.stage_id)
            .map(|d| d.stage_name)
            .unwrap_or("Unknown Stage")
    }
}

/// Interactive stateful session cursor stepping through a [`QaTourPlaylistKind`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QaTourSession {
    /// Active playlist kind.
    pub playlist: QaTourPlaylistKind,
    /// Zero-based index of the active stop within `playlist.stops()`.
    pub current_index: usize,
}

impl QaTourSession {
    /// Creates a new QA tour session starting at Stop 1 (`index = 0`).
    #[must_use]
    pub const fn new(playlist: QaTourPlaylistKind) -> Self {
        Self {
            playlist,
            current_index: 0,
        }
    }

    /// Returns the full ordered slice of stops in the active playlist.
    #[must_use]
    pub const fn stops(&self) -> &'static [QaTourStop] {
        self.playlist.stops()
    }

    /// Returns the total number of stops in the active playlist.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.stops().len()
    }

    /// Returns `true` if the active playlist contains zero stops.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.stops().is_empty()
    }

    /// Returns the currently active [`QaTourStop`].
    #[must_use]
    pub fn current(&self) -> &'static QaTourStop {
        let stops = self.stops();
        &stops[self.current_index % stops.len()]
    }

    /// Advances to the next stop (wrapping cleanly from the last stop back to Stop 1).
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> &'static QaTourStop {
        let len = self.len();
        self.current_index = (self.current_index + 1) % len;
        self.current()
    }

    /// Moves to the previous stop (wrapping cleanly from Stop 1 back to the last stop).
    pub fn prev(&mut self) -> &'static QaTourStop {
        let len = self.len();
        self.current_index = (self.current_index + len - 1) % len;
        self.current()
    }

    /// Jumps directly to 0-based stop `idx`, returning `None` if out of bounds.
    pub fn jump(&mut self, idx: usize) -> Option<&'static QaTourStop> {
        if idx < self.len() {
            self.current_index = idx;
            Some(self.current())
        } else {
            None
        }
    }

    /// Formats the single-line progress banner:
    /// `[i/N] <Playlist>: <Stop Title> — <What to verify> (PgUp/PgDn)`.
    #[must_use]
    pub fn progress_label(&self) -> String {
        let stop = self.current();
        format!(
            "[{}/{}] {}: {} — {} (PgUp/PgDn)",
            self.current_index + 1,
            self.len(),
            self.playlist.display_name(),
            stop.title,
            stop.what_to_check
        )
    }

    /// Formats a compact 2-line HUD banner `(header_line, detail_line)` for corner overlay rendering.
    #[must_use]
    pub fn banner_lines(&self) -> (String, String) {
        let stop = self.current();
        let header = format!(
            "[{}/{}] {}: {} (PgUp/PgDn)",
            self.current_index + 1,
            self.len(),
            self.playlist.display_name(),
            stop.title
        );
        let detail = format!("Check: {}", stop.what_to_check);
        (header, detail)
    }
}
