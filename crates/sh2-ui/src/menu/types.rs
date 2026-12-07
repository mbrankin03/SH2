//! Shared title/menu enums, save-availability rules (`titleCreateMainMenu` `0x001c1a90` /
//! `sh2pc.exe` `0x00495520`), and Extra Riddle unlock logic (`sh2pc.exe` `0x0048aa20`).

use serde::{Deserialize, Serialize};
use sh2_core::config::RiddleDifficulty;
use sh2_core::scenario::ScenarioKind;

/// Authentic title sequence phases (`Event/title.c` `0x0033bea0` & `sh2pc.exe` `0x0088c350`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TitlePhase {
    /// Initial CESA / SCE / Konami / Splash boot sequence (`logo.c` `0x0020c910..0x0020d220`).
    #[default]
    SplashIntro,
    /// Silent Hill 2 main title logo screen (`start00.tex` + `start01.tex`).
    TitleLogo,
    /// Main interactive selection menu (`titleMainSelect` `0x001c1e40`).
    MainMenu,
    /// Scenario selection (`titleScenarioSelect` `sh2pc.exe` `0x00498080`: Main Scenario vs Born From a Wish).
    ScenarioSelect,
    /// Action combat difficulty selection (`titleBattleSelect` `0x001c2730` / `0x00498270`).
    ActionDifficultySelect,
    /// Riddle puzzle difficulty selection (`titleRiddleSelect` `0x001c2b60` / `0x00498660`).
    RiddleDifficultySelect,
    /// In-game options configuration menu (`Item/otn_option.c` `0x002108c0`).
    OptionsMenu,
    /// Multi-slot Memory Card Load screen (`titleExit` `0x001c3300` -> `mcLoadMenu` `0x00243e20`).
    LoadMenu,
    /// Test room / debug stage selection for volumetric fog and lighting calibration.
    TestRoomsSelect,
    /// Credits display screen.
    Credits,
    /// Confirmation prompt when selecting `EXIT` on the Main Menu ("Exit the game? Yes / No").
    ExitConfirm,
    /// Fade-out transition into the game world / opening FMV (`titleFadeOutNewGame` `0x001c2ec0`).
    TransitionToGame,
}

/// Primary options on the main title menu (`titleCreateMainMenu` `0x001c1a90` / `sh2pc.exe` `0x00495520`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MainMenuOption {
    /// Sprite ID `1` (`LOAD`) — shown when save slots exist (`SaveAvailability::LoadAndContinue | LoadOnly`).
    Load = 0,
    /// Sprite ID `2` (`CONTINUE`) — shown when a quick/recent save exists.
    Continue = 1,
    /// Sprite ID `3` (`NEW GAME`) — always visible.
    #[default]
    NewGame = 2,
    /// Sprite ID `4` (`OPTIONS`) — always visible.
    Options = 3,
    /// Sprite ID `22` (`0x16`, `MOVIES`) — Retail PC slot (`sh2pc.exe` `0x00495520`).
    Movies = 4,
    /// Ending movie + SH2:EE / Team Silent `credits.bik` roll (`SH2-256`).
    Credits = 6,
    /// Sprite ID `21` (`0x15`, `EXIT`) — Retail PC slot (`sh2pc.exe` `0x00495520`).
    Exit = 5,
}

/// Selectable entries inside the Title Screen `CREDITS` chooser modal (`SH2-256`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreditsMenuOption {
    /// Silent Hill 2: Enhanced Edition team credits in 4K AI VSR (`credits_4k_master.mp4`).
    Sh2eeCredits4k,
    /// Silent Hill 2: Enhanced Edition team credits in 1080p (`sh2e/movie/credits.bik`, 145 s).
    Sh2eeCredits1080p,
    /// Original 2002 PC port credits by Creature Labs & Team Silent (`data/movie/credits.bik`, 93 s).
    CreatureLabsCredits,
    /// Leave Ending in 4K AI VSR (`end_4k_master.mp4`, track 3).
    LeaveEnding4k,
    /// Original Leave Ending (`data/movie/end.bik`, track 3).
    LeaveEndingOriginal,
    /// Maria Ending in 4K AI VSR (`end_4k_master.mp4`, track 0).
    MariaEnding4k,
    /// Original Maria Ending (`data/movie/end.bik`, track 0).
    MariaEndingOriginal,
    /// In Water Ending in 4K AI VSR (`end_4k_master.mp4`, track 2).
    InWaterEnding4k,
    /// Original In Water Ending (`data/movie/end.bik`, track 2).
    InWaterEndingOriginal,
    /// Rebirth Ending in 4K AI VSR (`end_4k_master.mp4`, track 1).
    RebirthEnding4k,
    /// Original Rebirth Ending (`data/movie/end.bik`, track 1).
    RebirthEndingOriginal,
    /// Dog Ending in 4K AI VSR (`end_dog_4k_master.mp4`).
    DogEnding4k,
    /// Original Dog Ending (`data/movie/end_dog.bik`).
    DogEndingOriginal,
    /// Born From a Wish Ending in 4K AI VSR (`end_wish_4k_master.mp4`).
    BornFromAWishEnding4k,
    /// Original Born From a Wish Ending (`data/movie/end_wish.bik`).
    BornFromAWishEndingOriginal,
}

impl CreditsMenuOption {
    /// Ordered 15-entry 2-column list displayed inside the `CREDITS` `look_board` modal.
    pub const ALL: [Self; 15] = [
        Self::Sh2eeCredits4k,
        Self::Sh2eeCredits1080p,
        Self::CreatureLabsCredits,
        Self::LeaveEnding4k,
        Self::LeaveEndingOriginal,
        Self::MariaEnding4k,
        Self::MariaEndingOriginal,
        Self::InWaterEnding4k,
        Self::InWaterEndingOriginal,
        Self::RebirthEnding4k,
        Self::RebirthEndingOriginal,
        Self::DogEnding4k,
        Self::DogEndingOriginal,
        Self::BornFromAWishEnding4k,
        Self::BornFromAWishEndingOriginal,
    ];

    /// Total number of visual rows (`0..8`) in the 2-column `CREDITS` modal grid.
    pub const GRID_ROWS: usize = 8;

    /// Primary display label (no raw file paths).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Sh2eeCredits4k => "SH2:EE Credits [4K]",
            Self::Sh2eeCredits1080p => "SH2:EE Credits [1080p]",
            Self::CreatureLabsCredits => "Creature Labs Credits",
            Self::LeaveEnding4k => "Leave Ending [4K]",
            Self::LeaveEndingOriginal => "Leave Ending [Original]",
            Self::MariaEnding4k => "Maria Ending [4K]",
            Self::MariaEndingOriginal => "Maria Ending [Original]",
            Self::InWaterEnding4k => "In Water Ending [4K]",
            Self::InWaterEndingOriginal => "In Water Ending [Original]",
            Self::RebirthEnding4k => "Rebirth Ending [4K]",
            Self::RebirthEndingOriginal => "Rebirth Ending [Original]",
            Self::DogEnding4k => "Dog Ending [4K]",
            Self::DogEndingOriginal => "Dog Ending [Original]",
            Self::BornFromAWishEnding4k => "Born From a Wish [4K]",
            Self::BornFromAWishEndingOriginal => "Born From a Wish [Original]",
        }
    }

    /// Returns `(row, col)` inside the 8-row × 2-column modal grid, where `col = Some(0)` is the
    /// left column, `col = Some(1)` is the right column, and `col = None` is centered full-width.
    #[must_use]
    pub const fn grid_pos(self) -> (usize, Option<usize>) {
        match self {
            Self::Sh2eeCredits4k => (0, Some(0)),
            Self::Sh2eeCredits1080p => (0, Some(1)),
            Self::CreatureLabsCredits => (1, None),
            Self::LeaveEnding4k => (2, Some(0)),
            Self::LeaveEndingOriginal => (2, Some(1)),
            Self::MariaEnding4k => (3, Some(0)),
            Self::MariaEndingOriginal => (3, Some(1)),
            Self::InWaterEnding4k => (4, Some(0)),
            Self::InWaterEndingOriginal => (4, Some(1)),
            Self::RebirthEnding4k => (5, Some(0)),
            Self::RebirthEndingOriginal => (5, Some(1)),
            Self::DogEnding4k => (6, Some(0)),
            Self::DogEndingOriginal => (6, Some(1)),
            Self::BornFromAWishEnding4k => (7, Some(0)),
            Self::BornFromAWishEndingOriginal => (7, Some(1)),
        }
    }

    /// Finds the [`Self::ALL`] index at `(row, preferred_col)` (falling back to centered row entry).
    #[must_use]
    pub fn index_at_grid(row: usize, preferred_col: usize) -> Option<usize> {
        let mut fallback = None;
        for (idx, opt) in Self::ALL.iter().enumerate() {
            let (r, c) = opt.grid_pos();
            if r == row {
                if c == Some(preferred_col) {
                    return Some(idx);
                }
                if c.is_none() {
                    fallback = Some(idx);
                }
            }
        }
        fallback
    }

    /// Returns `true` when this entry requires the optional 4K AI VSR FMV pack.
    #[must_use]
    pub const fn requires_4k_vsr(self) -> bool {
        matches!(
            self,
            Self::Sh2eeCredits4k
                | Self::LeaveEnding4k
                | Self::MariaEnding4k
                | Self::InWaterEnding4k
                | Self::RebirthEnding4k
                | Self::DogEnding4k
                | Self::BornFromAWishEnding4k
        )
    }

    /// Returns `true` when this entry requires an external `sh2e/` install (`sh2e/movie/credits.bik`).
    #[must_use]
    pub const fn requires_sh2ee(self) -> bool {
        matches!(self, Self::Sh2eeCredits1080p)
    }
}

/// Active sub-view inside [`TitlePhase::Credits`] (`SH2-256`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CreditsSubView {
    /// Interactive chooser menu allowing the player to pick which credits or ending FMV to view.
    #[default]
    ChooserMenu,
    /// Full-screen Credits & Attribution text overlay (`draw_attribution_credits_screen`).
    AttributionScreen,
    /// Playing the single selected credits or ending FMV.
    PlayingMovie {
        /// Selected entry driving the FMV id, audio track, and source.
        choice: CreditsMenuOption,
    },
}

impl MainMenuOption {
    /// Legacy 4-item default list preserved for existing callers (`NewGame`, `Continue`, `Options`, `Exit`).
    pub const ALL: [MainMenuOption; 4] = [
        MainMenuOption::NewGame,
        MainMenuOption::Continue,
        MainMenuOption::Options,
        MainMenuOption::Exit,
    ];

    /// User-facing uppercase label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Load => "LOAD",
            Self::Continue => "CONTINUE",
            Self::NewGame => "NEW GAME",
            Self::Options => "OPTIONS",
            Self::Movies => "MOVIES",
            Self::Credits => "CREDITS",
            Self::Exit => "EXIT",
        }
    }
}

/// Save-data availability code returned by `mcStartCheck2()` (`titleCreateMainMenu` `0x001c1a90` /
/// `sh2pc.exe` `0x00495520`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SaveAvailability {
    /// `0` = No save data: hides `LOAD` and `CONTINUE`, defaults cursor to `NEW GAME`.
    #[default]
    None = 0,
    /// `1` = Both `LOAD` and `CONTINUE` available; defaults cursor to `CONTINUE`.
    LoadAndContinue = 1,
    /// `2` = `CONTINUE` only; defaults cursor to `CONTINUE`.
    ContinueOnly = 2,
    /// `3` = `LOAD` only; defaults cursor to `LOAD`.
    LoadOnly = 3,
}

impl SaveAvailability {
    /// Builds the exact ordered main-menu slot list matching `titleCreateMainMenu` (`0x001c1a90`)
    /// and retail PC `sh2pc.exe` (`0x00495520`).
    #[must_use]
    pub fn visible_slots(self, include_pc_slots: bool) -> Vec<MainMenuOption> {
        let mut slots = Vec::with_capacity(7);
        match self {
            Self::None => {}
            Self::LoadAndContinue => {
                slots.push(MainMenuOption::Load);
                slots.push(MainMenuOption::Continue);
            }
            Self::ContinueOnly => {
                slots.push(MainMenuOption::Continue);
            }
            Self::LoadOnly => {
                slots.push(MainMenuOption::Load);
            }
        }
        slots.push(MainMenuOption::NewGame);
        slots.push(MainMenuOption::Options);
        if include_pc_slots {
            slots.push(MainMenuOption::Movies);
            slots.push(MainMenuOption::Credits);
            slots.push(MainMenuOption::Exit);
        }
        slots
    }

    /// Default cursor index inside [`Self::visible_slots`] matching `titleCreateMainMenu` (`0x001c1a90`).
    #[must_use]
    pub const fn default_cursor_index(self) -> usize {
        match self {
            Self::None => 0,            // NEW GAME
            Self::LoadAndContinue => 1, // CONTINUE
            Self::ContinueOnly => 0,    // CONTINUE
            Self::LoadOnly => 0,        // LOAD
        }
    }
}

/// Resolves the effective [`RiddleDifficulty`] on starting a Main Scenario New Game, matching
/// retail PC `sh2pc.exe` `0x0048aa20` (`sh2pc_00480000.c:6493-6497`).
///
/// Extra Riddle (`DAT_01dbbff5 == 3`) is not a 4th visible menu option; when the player selects
/// `Hard` (`2`) after clearing Easy (`bit 0`), Normal (`bit 1`), and Hard (`bit 2`) (`clear_mask & 7 == 7`),
/// the engine silently upgrades `Hard` to `Extra` unless Extra was already cleared (`bit 3`) with
/// the alternate toggle bit set.
#[must_use]
pub const fn resolve_effective_riddle(
    scenario: ScenarioKind,
    selected: RiddleDifficulty,
    riddle_clear_mask: u8,
    extra_toggle_bit: bool,
) -> RiddleDifficulty {
    if matches!(scenario, ScenarioKind::LetterFromSilentHeaven)
        && matches!(selected, RiddleDifficulty::Hard)
        && (riddle_clear_mask & 0x07) == 0x07
        && ((riddle_clear_mask & 0x08) == 0 || !extra_toggle_bit)
    {
        RiddleDifficulty::Extra
    } else {
        selected
    }
}

/// Identifiers for test rooms / sandbox stages selectable from the debug menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TestRoomKind {
    /// Authentic outdoor Toluca Lake Observation Deck (`ob01.map` + `ob01.cld`, R_OBSV_DECK = 0x02).
    #[default]
    ObservationDeck,
    /// Authentic opening story start restroom overlook (`er01.map` + `er01.cld`, R_BEGIN_BATHROOM = 0x01).
    RestroomStart,
    /// Authentic Lakeview Hotel Basement Boiler Room (`rr21.map` + `rr21.cld`, R_HTL_BOILER_RM = 0xA7).
    HotelBoilerRoom,
    /// Synthetic extended fog test runway with calibrated distance crossbars (5m, 10m, 25m, 50m, 75m, 100m).
    SyntheticFogRunway,
    /// Built-in enclosed room fallback sandbox with interior lighting, collision columns, and mesh skinning.
    FallbackSandbox,
    /// Interactive 3D Model, Animation, and Texture Viewer / Bestiary inspection stage (`SH2-36`).
    ModelAndTextureViewer,
    /// Interactive 1080p60 FMV Cutscene Player / Theater (`SH2-10`).
    FmvCutsceneViewer,
    /// Interactive Animated Footstep Loading Screen Test Chamber (`SH2-44`).
    LoadingScreenTest,
    /// Interactive Combat & Weapon Mechanics Arena (`SH2-13`).
    CombatArena,
    /// Interactive Creature Grapple Animation & Elevation Debug Room (`SH2-57`).
    GrappleAnimationRoom,
    /// Interactive BGM Streaming, Multi-Channel AIX Spatial Mixing & SFX Sound Studio (`SH2-60`).
    AudioDebugRoom,
    /// Interactive 8-Material Acoustic Surface Footstep & 3D SFX Attenuation Test Chamber (`SH2-61`).
    SurfaceSfxTestRoom,
    /// Interactive 85-Item Catalog, 3D `.mdl` / 2D `.tex` Inspect, Combinations & Healing Debug Room (`SH2-15`).
    InventoryAndItemsRoom,
    /// Interactive Puzzle State Machines, Stage Event (`ev_prog`) & Cutaway Sprite Overlay Debug Room (`SH2-15`).
    PuzzleAndCutawayRoom,
    /// Interactive Scripted Sequence System, `ev_pos` Trigger Zones & Environmental Horror Triggers Chamber (`SH2-47`).
    HorrorTriggersRoom,
    /// Interactive Act 1 & Act 2 Story Stage Tables (`1..=58`), Riddles, Live Ending Judge, 10-Star Ranking, UFO Comic & Mary's Letter Studio (`SH2-65`).
    StoryStagesAndEndingsRoom,
}

impl TestRoomKind {
    pub const ALL: [TestRoomKind; 16] = [
        TestRoomKind::ObservationDeck,
        TestRoomKind::RestroomStart,
        TestRoomKind::HotelBoilerRoom,
        TestRoomKind::SyntheticFogRunway,
        TestRoomKind::FallbackSandbox,
        TestRoomKind::ModelAndTextureViewer,
        TestRoomKind::FmvCutsceneViewer,
        TestRoomKind::LoadingScreenTest,
        TestRoomKind::CombatArena,
        TestRoomKind::GrappleAnimationRoom,
        TestRoomKind::AudioDebugRoom,
        TestRoomKind::SurfaceSfxTestRoom,
        TestRoomKind::InventoryAndItemsRoom,
        TestRoomKind::PuzzleAndCutawayRoom,
        TestRoomKind::HorrorTriggersRoom,
        TestRoomKind::StoryStagesAndEndingsRoom,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::ObservationDeck => "Observation Deck (ob01.map)",
            Self::RestroomStart => "Restroom Start (er01.map)",
            Self::HotelBoilerRoom => "Hotel Boiler Room (rr21.map)",
            Self::SyntheticFogRunway => "Synthetic Fog Runway",
            Self::FallbackSandbox => "Fallback Sandbox Room",
            Self::ModelAndTextureViewer => "Model & Texture Viewer",
            Self::FmvCutsceneViewer => "FMV Cutscene Player",
            Self::LoadingScreenTest => "Loading Screen Preview",
            Self::CombatArena => "Combat & Weapon Testing Arena",
            Self::GrappleAnimationRoom => "Grapple Animation Room",
            Self::AudioDebugRoom => "Audio & AIX Mixing Debug Room",
            Self::SurfaceSfxTestRoom => "Surface Footstep & 3D SFX Room",
            Self::InventoryAndItemsRoom => "Inventory & 3D/2D Item Inspect Room",
            Self::PuzzleAndCutawayRoom => "Puzzle Logic & Cutaway Overlays Room",
            Self::HorrorTriggersRoom => "Stage Events & Horror Triggers Room",
            Self::StoryStagesAndEndingsRoom => "Story Stages, Riddles & Endings (SH2-65)",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::ObservationDeck => "Toluca Lake Observation Deck with outdoor volumetric fog",
            Self::RestroomStart => {
                "Prologue restroom overlook with mirror reflections & ambient audio"
            }
            Self::HotelBoilerRoom => "Lakeview Hotel basement boiler room with complex geometry",
            Self::SyntheticFogRunway => {
                "Calibrated distance crossbars (5m, 10m, 25m, 50m, 75m, 100m)"
            }
            Self::FallbackSandbox => "Internal test chamber with lighting columns & mesh skinning",
            Self::ModelAndTextureViewer => "Inspect 3D character models, animations, and textures",
            Self::FmvCutsceneViewer => "Launch the 1080p60 cutscene theater player",
            Self::LoadingScreenTest => {
                "Test authentic animated PS2 footstep loading screen & transition"
            }
            Self::CombatArena => {
                "Real-time melee & firearm combat arena with Lying Figure & Mannequin targets"
            }
            Self::GrappleAnimationRoom => {
                "Pairwise creature grapple animation viewer with free orbit/flight camera"
            }
            Self::AudioDebugRoom => {
                "Test SH2:EE 48kHz vs PS2 BGM, 7-layer AIX room areas, situations & SFX"
            }
            Self::SurfaceSfxTestRoom => {
                "Walk across all 8 collision floor materials (Concrete/Wood/Metal/Carpet/Water/Grass/Gravel/Blood) & 3D SFX"
            }
            Self::InventoryAndItemsRoom => {
                "Browse all 85 items (3D .mdl + 2D .tex), test 999 cap, Bullet Adjust, healing & 11 combinations"
            }
            Self::PuzzleAndCutawayRoom => {
                "Interactive Clock, Safe, Coin Desk, Hospital Box, Hotel Drum & Baldwin Board cutaway overlays"
            }
            Self::HorrorTriggersRoom => {
                "Prison bathroom stall jumpscare (0x427D), Room 209 orbiting whisper (0x9C70), 3F footsteps & ev_pos zones"
            }
            Self::StoryStagesAndEndingsRoom => {
                "Stages 1-58 tables, Act 1/2 Riddles, Ending Judge, 10-Star Rank, Chainsaw/Spray, UFO Comic & Mary's Letter"
            }
        }
    }
}

/// Audio cues emitted by the title menu state machine (`Event/title.c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuSoundCue {
    None,
    /// Cursor move sound (`shSdCall(0x2710)` / `10000`).
    CursorMove,
    /// Confirm selection sound (`shSdCall(0x2712)` / `10002`).
    Confirm,
    /// Cancel / back sound (`shSdCall(0x2713)` / `10003`).
    Cancel,
    /// Game start audio fadeout cue (`SeCall(1.0f, 0x3a9a)` / `15002`).
    GameStartTransition,
}

/// Navigation directional action from gamepad or keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuNavAction {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
}

/// Target runtime session launched when exiting [`TitlePhase::TransitionToGame`] (`SH2-112`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchTarget {
    /// Unified start-to-credits Campaign Game Loop (`gamemain.c` / `connect.c`).
    Campaign {
        /// Selected scenario (`LetterFromSilentHeaven` or `BornFromAWish`).
        scenario: ScenarioKind,
        /// `true` when launched via `Continue` / `Load` (save resume), `false` for `NewGame`.
        is_continue: bool,
    },
    /// Isolated per-subsystem debug / inspection test room.
    TestRoom(TestRoomKind),
}

impl Default for LaunchTarget {
    fn default() -> Self {
        Self::TestRoom(TestRoomKind::ObservationDeck)
    }
}
