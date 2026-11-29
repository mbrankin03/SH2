//! Retail `.bik` FMV stream metadata catalog (unconditional across shipping and dev builds).

/// Lightweight metadata identifying a retail `.bik` FMV stream.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FmvStreamMeta {
    pub id: &'static str,
    pub filename: &'static str,
    pub display_name: &'static str,
}

const RETAIL_FMV_TABLE: &[FmvStreamMeta] = &[
    FmvStreamMeta {
        id: "open",
        filename: "open.bik",
        display_name: "Opening Attract Montage (open.bik)",
    },
    FmvStreamMeta {
        id: "toilet",
        filename: "toilet.bik",
        display_name: "Prologue: Observation Deck Restroom Mirror (toilet.bik)",
    },
    FmvStreamMeta {
        id: "flash",
        filename: "flash.bik",
        display_name: "Mary's Silent Flashback (flash.bik)",
    },
    FmvStreamMeta {
        id: "hakaba",
        filename: "hakaba.bik",
        display_name: "Toluca Graveyard: Meeting Angela (hakaba.bik)",
    },
    FmvStreamMeta {
        id: "gero",
        filename: "gero.bik",
        display_name: "Wood Side Apartments: Meeting Eddie (gero.bik)",
    },
    FmvStreamMeta {
        id: "hei",
        filename: "hei.bik",
        display_name: "Blue Creek Apartments: Laura on the Wall (hei.bik)",
    },
    FmvStreamMeta {
        id: "knife",
        filename: "knife.bik",
        display_name: "Blue Creek Room 109: Angela's Mirror (knife.bik)",
    },
    FmvStreamMeta {
        id: "deai",
        filename: "deai.bik",
        display_name: "Rosewater Park: Meeting Maria (deai.bik)",
    },
    FmvStreamMeta {
        id: "saikai",
        filename: "saikai.bik",
        display_name: "Brookhaven Basement: Reunion with Maria (saikai.bik)",
    },
    FmvStreamMeta {
        id: "rouya",
        filename: "rouya.bik",
        display_name: "Labyrinth Cell: Maria Behind Bars (rouya.bik)",
    },
    FmvStreamMeta {
        id: "korosu_a",
        filename: "korosu_a.bik",
        display_name: "Hospital Corridor: Pyramid Head Pursuit (korosu_a.bik)",
    },
    FmvStreamMeta {
        id: "korosu_b",
        filename: "korosu_b.bik",
        display_name: "Hospital Elevator: Maria's Death (korosu_b.bik)",
    },
    FmvStreamMeta {
        id: "murder",
        filename: "murder.bik",
        display_name: "Lakeview Hotel Room 312: The Videotape (murder.bik)",
    },
    FmvStreamMeta {
        id: "end",
        filename: "end.bik",
        display_name: "Ending: Leave / Maria (end.bik)",
    },
    FmvStreamMeta {
        id: "water",
        filename: "water.bik",
        display_name: "Ending: In Water (water.bik)",
    },
    FmvStreamMeta {
        id: "end_dog",
        filename: "end_dog.bik",
        display_name: "Ending: Dog (end_dog.bik)",
    },
    FmvStreamMeta {
        id: "end_wish",
        filename: "end_wish.bik",
        display_name: "Born From a Wish Ending (end_wish.bik)",
    },
    FmvStreamMeta {
        id: "credits",
        filename: "credits.bik",
        display_name: "End Credits (credits.bik)",
    },
    FmvStreamMeta {
        id: "sh2e3",
        filename: "sh2e3.bik",
        display_name: "Silent Hill 2 E3 Trailer (sh2e3.bik)",
    },
    FmvStreamMeta {
        id: "sh3e3",
        filename: "sh3e3.bik",
        display_name: "Silent Hill 3 E3 Trailer (sh3e3.bik)",
    },
    FmvStreamMeta {
        id: "sh3tgs",
        filename: "sh3tgs.bik",
        display_name: "Silent Hill 3 TGS Trailer (sh3tgs.bik)",
    },
];

/// Resolves a retail FMV movie stem (e.g. `"open"`, `"toilet"`, `"murder"`) to its [`FmvStreamMeta`].
#[must_use]
pub(crate) fn lookup_retail_fmv_meta(movie_id: &str) -> Option<FmvStreamMeta> {
    RETAIL_FMV_TABLE
        .iter()
        .copied()
        .find(|m| m.id.eq_ignore_ascii_case(movie_id))
}
