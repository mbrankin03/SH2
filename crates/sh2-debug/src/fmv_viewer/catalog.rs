//! Static catalog of Silent Hill 2 `.bik` FMV cutscenes and trailers (`SH2-10`).

use serde::{Deserialize, Serialize};

/// Category classification for entries in the FMV Cutscene & Movie Theater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FmvCategory {
    /// Opening & Prologue cinematics (`toilet.bik`, `open.bik`, `flash.bik`, `hakaba.bik`, `gero.bik`).
    Prologue,
    /// Mid-game story cutscenes (`deai.bik`, `knife.bik`, `hei.bik`, `saikai.bik`, `rouya.bik`, `korosu_a.bik`, `korosu_b.bik`, `murder.bik`).
    StoryCutscene,
    /// Scenario endings & credits (`end.bik`, `water.bik`, `end_dog.bik`, `end_wish.bik`, `credits.bik`).
    Ending,
    /// Bonus E3 & TGS exhibition trailers (`sh2e3.bik`, `sh3e3.bik`, `sh3tgs.bik`).
    BonusTrailer,
}

impl FmvCategory {
    /// Human-readable category label for the FMV Player HUD.
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Prologue => "PROLOGUE / INTRO",
            Self::StoryCutscene => "STORY CUTSCENE",
            Self::Ending => "ENDING / CREDITS",
            Self::BonusTrailer => "BONUS TRAILER",
        }
    }
}

/// Descriptor for an FMV movie entry in the Silent Hill 2 Cutscene Theater catalog.
#[derive(Debug, Clone)]
pub struct FmvCatalogEntry {
    /// Short movie stem / CLI identifier (e.g. `"open"`, `"toilet"`, `"deai"`).
    pub id: &'static str,
    /// Bink filename under `sh2e/movie/` and `data/movie/` (e.g. `"open.bik"`).
    pub filename: &'static str,
    /// Human-readable cutscene title and stage context.
    pub display_name: &'static str,
    /// Cutscene category classification.
    pub category: FmvCategory,
    /// Authentic story context / location description.
    pub description: &'static str,
}

/// Complete catalog of all 21 Silent Hill 2 `.bik` FMV movies in narrative and bonus order.
pub const FMV_CATALOG: &[FmvCatalogEntry] = &[
    // 1. Prologue & Intro Cutscenes
    FmvCatalogEntry {
        id: "open",
        filename: "open.bik",
        display_name: "Opening Attract Montage - Theme of Laura (open.bik)",
        category: FmvCategory::Prologue,
        description: "Iconic Akira Yamaoka 'Theme of Laura' attract sequence (1080p60)",
    },
    FmvCatalogEntry {
        id: "toilet",
        filename: "toilet.bik",
        display_name: "Prologue: Observation Deck Restroom Mirror (toilet.bik)",
        category: FmvCategory::Prologue,
        description: "James stares into the filthy mirror at the Toluca Lake overlook",
    },
    FmvCatalogEntry {
        id: "flash",
        filename: "flash.bik",
        display_name: "Mary's Silent Flashback (flash.bik)",
        category: FmvCategory::Prologue,
        description: "Brief memory flash of Mary lying in bed",
    },
    FmvCatalogEntry {
        id: "hakaba",
        filename: "hakaba.bik",
        display_name: "Toluca Graveyard: Meeting Angela Orosco (hakaba.bik)",
        category: FmvCategory::Prologue,
        description: "James asks Angela for directions in the fog-shrouded cemetery",
    },
    FmvCatalogEntry {
        id: "gero",
        filename: "gero.bik",
        display_name: "Wood Side Apartments: Meeting Eddie Dombrowski (gero.bik)",
        category: FmvCategory::Prologue,
        description: "James discovers Eddie vomiting in the Room 101 bathroom",
    },
    // 2. Story Cutscenes
    FmvCatalogEntry {
        id: "hei",
        filename: "hei.bik",
        display_name: "Blue Creek Apartments: Laura Steps on James's Hand (hei.bik)",
        category: FmvCategory::StoryCutscene,
        description: "Laura kicks the key away and mocks James atop the courtyard wall",
    },
    FmvCatalogEntry {
        id: "knife",
        filename: "knife.bik",
        display_name: "Blue Creek Room 109: Angela's Mirror & Knife (knife.bik)",
        category: FmvCategory::StoryCutscene,
        description: "Angela contemplates suicide before handing her knife to James",
    },
    FmvCatalogEntry {
        id: "deai",
        filename: "deai.bik",
        display_name: "Rosewater Park: First Meeting with Maria (deai.bik)",
        category: FmvCategory::StoryCutscene,
        description: "'Do I look like your girlfriend? My name... is Maria.'",
    },
    FmvCatalogEntry {
        id: "saikai",
        filename: "saikai.bik",
        display_name: "Brookhaven Hospital Basement: Reunion with Maria (saikai.bik)",
        category: FmvCategory::StoryCutscene,
        description: "Maria confronts James after Pyramid Head's elevator chase",
    },
    FmvCatalogEntry {
        id: "rouya",
        filename: "rouya.bik",
        display_name: "Labyrinth Cell: Maria Behind the Bars (rouya.bik)",
        category: FmvCategory::StoryCutscene,
        description: "Maria speaks with Mary's memories from inside the labyrinth cell",
    },
    FmvCatalogEntry {
        id: "korosu_a",
        filename: "korosu_a.bik",
        display_name: "Labyrinth Execution A: Pyramid Head & Maria (korosu_a.bik)",
        category: FmvCategory::StoryCutscene,
        description: "James reaches the cell door too late to save Maria",
    },
    FmvCatalogEntry {
        id: "korosu_b",
        filename: "korosu_b.bik",
        display_name: "Lakeview Hotel Lobby: Dual Pyramid Heads & Maria (korosu_b.bik)",
        category: FmvCategory::StoryCutscene,
        description: "Two Pyramid Heads execute Maria before the final showdown",
    },
    FmvCatalogEntry {
        id: "murder",
        filename: "murder.bik",
        display_name: "Lakeview Hotel Room 312: The Videotape Truth (murder.bik)",
        category: FmvCategory::StoryCutscene,
        description: "James watches the VHS tape in Room 312 and remembers the truth",
    },
    // 3. Endings & Credits
    FmvCatalogEntry {
        id: "end",
        filename: "end.bik",
        display_name: "Leave / Maria / Rebirth Ending Sequence (end.bik)",
        category: FmvCategory::Ending,
        description: "Main scenario ending cinematic at Toluca Lake",
    },
    FmvCatalogEntry {
        id: "water",
        filename: "water.bik",
        display_name: "In Water Ending & Mary's Full Letter (water.bik)",
        category: FmvCategory::Ending,
        description: "James drives into Toluca Lake as Mary reads her final letter",
    },
    FmvCatalogEntry {
        id: "end_dog",
        filename: "end_dog.bik",
        display_name: "Dog Ending: Mira the Shiba Inu Control Room (end_dog.bik)",
        category: FmvCategory::Ending,
        description: "Secret Joke Ending: James discovers Mira operating the levers",
    },
    FmvCatalogEntry {
        id: "end_wish",
        filename: "end_wish.bik",
        display_name: "Born from a Wish Ending: Maria's Resolve (end_wish.bik)",
        category: FmvCategory::Ending,
        description: "Sub-scenario conclusion as Maria sets out to find James",
    },
    FmvCatalogEntry {
        id: "credits",
        filename: "credits.bik",
        display_name: "Staff Roll & Ending Credits (credits.bik)",
        category: FmvCategory::Ending,
        description: "Team Silent staff credits roll with montage portraits",
    },
    // 4. Bonus Trailers
    FmvCatalogEntry {
        id: "sh2e3",
        filename: "sh2e3.bik",
        display_name: "Bonus: Silent Hill 2 E3 2001 Trailer (sh2e3.bik)",
        category: FmvCategory::BonusTrailer,
        description: "Original E3 2001 promotional trailer",
    },
    FmvCatalogEntry {
        id: "sh3e3",
        filename: "sh3e3.bik",
        display_name: "Bonus: Silent Hill 3 E3 2002 Teaser (sh3e3.bik)",
        category: FmvCategory::BonusTrailer,
        description: "Silent Hill 3 E3 teaser included on Restless Dreams disc",
    },
    FmvCatalogEntry {
        id: "sh3tgs",
        filename: "sh3tgs.bik",
        display_name: "Bonus: Silent Hill 3 TGS 2002 Trailer (sh3tgs.bik)",
        category: FmvCategory::BonusTrailer,
        description: "Silent Hill 3 Tokyo Game Show trailer",
    },
];
