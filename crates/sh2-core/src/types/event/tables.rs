//! Static PS2 stage event lookup tables (`ITEM_KIND_TABLE`, `DOOR_SE_TABLE`, `CONNECT_STAGE_PAIRS`).

/// 8-byte pickup kind descriptor (`eei_data_2043[8]` at `SLUS_202.28` `0x002b97e0`,
/// `DAT_0088a0b8` in `sh2pc.exe`).
///
/// Prototype vs retail PC drift:
/// - `SLUS_202.28` (`0x002b97e0`) has `[7] = { 0, 0, 0 }` (sentinel) because *Born from a Wish*
///   did not exist yet.
/// - `sh2pc.exe` (`0x0088a0b8`) populates `[7] = { 11, 23, 0x0749 }` (Revolver bullets,
///   `data/chr2/item/x_bullt_revolver.mdl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemKindEntry {
    /// Inventory item ID granted by `ItemGet` (`0` = none).
    pub item_id: i16,
    /// Common `.mes` message ID displayed on pickup (`0` = none).
    pub msg_id: u16,
    /// 3D character/prop model ID (`0x07xx`) spawned in room and deleted on pickup.
    pub chr_id: i32,
}

/// Canonical retail `eei_data` pickup table (`SLUS_202.28` `0x002b97e0`, `sh2pc.exe` `0x0088a0b8`).
///
/// Indexed directly by `ItemListEntry::item_kind_index()` (`(flag >> 29) & 7`, `1..=7`; `0` = null).
pub const ITEM_KIND_TABLE: [ItemKindEntry; 8] = [
    ItemKindEntry {
        item_id: 0,
        msg_id: 0,
        chr_id: 0x0000,
    }, // 0: Null / unused
    ItemKindEntry {
        item_id: 5,
        msg_id: 9,
        chr_id: 0x0703,
    }, // 1: Handgun bullets (`data/chr/item/x_handbul.mdl`, `SLUS_202.28` `0x0034dbb0`)
    ItemKindEntry {
        item_id: 7,
        msg_id: 10,
        chr_id: 0x0724,
    }, // 2: Shotgun shells (`data/chr/item/x_shotbul.mdl`, `SLUS_202.28` `0x0034dbb8`)
    ItemKindEntry {
        item_id: 9,
        msg_id: 11,
        chr_id: 0x0723,
    }, // 3: Rifle shells (`data/chr/item/x_riflebul.mdl`, `SLUS_202.28` `0x0034dbc0`)
    ItemKindEntry {
        item_id: 1,
        msg_id: 12,
        chr_id: 0x0700,
    }, // 4: Health drink (`data/chr/item/x_drink.mdl`, `SLUS_202.28` `0x0034dbc8`)
    ItemKindEntry {
        item_id: 2,
        msg_id: 13,
        chr_id: 0x0701,
    }, // 5: First-aid kit (`data/chr/item/x_firstaid.mdl`, `SLUS_202.28` `0x0034dbd0`)
    ItemKindEntry {
        item_id: 3,
        msg_id: 14,
        chr_id: 0x0733,
    }, // 6: Ampoule (`data/chr/item/x_ample.mdl`, `SLUS_202.28` `0x0034dbd8`)
    ItemKindEntry {
        item_id: 11,
        msg_id: 23,
        chr_id: 0x0749,
    }, // 7: Revolver bullets (`data/chr2/item/x_bullt_revolver.mdl`, `sh2pc.exe` `0x0088a0b8+0x38`)
];

/// Resolves the relative `.mdl` path under `data/` for a 3D room pickup `chr_id` (`0x07xx`).
///
/// Verified 1:1 against `SLUS_202.28` `0x0034dbb0..0x0034dbdf` and `sh2pc.exe` `STRINGS.tsv`.
#[must_use]
pub const fn pickup_model_rel_path(chr_id: i32) -> Option<&'static str> {
    match chr_id {
        0x0703 => Some("chr/item/x_handbul.mdl"),
        0x0724 => Some("chr/item/x_shotbul.mdl"),
        0x0723 => Some("chr/item/x_riflebul.mdl"),
        0x0700 => Some("chr/item/x_drink.mdl"),
        0x0701 => Some("chr/item/x_firstaid.mdl"),
        0x0733 => Some("chr/item/x_ample.mdl"),
        0x0749 => Some("chr2/item/x_bullt_revolver.mdl"),
        _ => None,
    }
}

/// 12-byte door sound effect entry (`door_se[25]` at `sh2pc.exe` `0x00889f88`,
/// prototype `door_se[22]` at `SLUS_202.28` `0x002b96d0`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventDoorSound {
    pub open: i16,
    pub close: i16,
    pub lock: i16,
    pub unlock: i16,
    pub broken: i16,
    pub pad: i16,
}

/// Retail PC `door_se[25]` table (`sh2pc.exe` `0x00889f88`, used by `EventExecDoor` `FUN_0048bd10`
/// and `EventExecMove` `FUN_0048dd70`).
///
/// # Prototype (`SLUS_202.28`) vs. Retail PC (`sh2pc.exe`) Drift
/// Prototype `SLUS_202.28` (`0x002b96d0`, 22 entries) used sequential IDs `11000..11142` that were
/// renumbered in retail `sddata.bin` (72 of 92 prototype IDs do not exist in retail, and 20 collide
/// with unrelated SFX such as footsteps `11000`/`11001`). Every non-zero ID below resolves in retail
/// `sddata.bin` / `voice.afs`.
pub const DOOR_SE_TABLE: [EventDoorSound; 25] = [
    // [0] Silent / none
    EventDoorSound {
        open: 0,
        close: 0,
        lock: 0,
        unlock: 0,
        broken: 0,
        pad: 0,
    },
    // [1] Standard wooden door
    EventDoorSound {
        open: 19000,
        close: 19001,
        lock: 19003,
        unlock: 19002,
        broken: 19004,
        pad: 0,
    },
    // [2] Standard wooden door (open only)
    EventDoorSound {
        open: 19000,
        close: 0,
        lock: 0,
        unlock: 0,
        broken: 0,
        pad: 0,
    },
    // [3] Standard wooden door (close only)
    EventDoorSound {
        open: 0,
        close: 19001,
        lock: 0,
        unlock: 0,
        broken: 0,
        pad: 0,
    },
    // [4] Heavy/metal door
    EventDoorSound {
        open: 19023,
        close: 19024,
        lock: 19025,
        unlock: 19026,
        broken: 19027,
        pad: 0,
    },
    // [5] Heavy/metal door (open only)
    EventDoorSound {
        open: 19023,
        close: 0,
        lock: 0,
        unlock: 0,
        broken: 0,
        pad: 0,
    },
    // [6] Heavy/metal door (close only)
    EventDoorSound {
        open: 0,
        close: 19024,
        lock: 0,
        unlock: 0,
        broken: 0,
        pad: 0,
    },
    // [7] Hospital/interior door
    EventDoorSound {
        open: 19005,
        close: 19006,
        lock: 19009,
        unlock: 19008,
        broken: 19007,
        pad: 0,
    },
    // [8] Restroom/wood door
    EventDoorSound {
        open: 11057,
        close: 11058,
        lock: 11060,
        unlock: 11059,
        broken: 11061,
        pad: 0,
    },
    // [9] Chain-link gate (Stage 4 -> Stage 5)
    EventDoorSound {
        open: 11062,
        close: 11063,
        lock: 11065,
        unlock: 11064,
        broken: 11066,
        pad: 0,
    },
    // [10] Elevator / sliding door
    EventDoorSound {
        open: 19900,
        close: 19897,
        lock: 0,
        unlock: 19028,
        broken: 0,
        pad: 0,
    },
    // [11] Elevator / sliding door (close only)
    EventDoorSound {
        open: 0,
        close: 19897,
        lock: 0,
        unlock: 0,
        broken: 0,
        pad: 0,
    },
    // [12] Special transition (open only)
    EventDoorSound {
        open: 18011,
        close: 0,
        lock: 0,
        unlock: 0,
        broken: 0,
        pad: 0,
    },
    // [13] Special transition (open only)
    EventDoorSound {
        open: 18011,
        close: 0,
        lock: 0,
        unlock: 0,
        broken: 0,
        pad: 0,
    },
    // [14] Wood Side Apartments gate
    EventDoorSound {
        open: 16500,
        close: 16501,
        lock: 16502,
        unlock: 11059,
        broken: 16503,
        pad: 0,
    },
    // [15] Unlock-only special door
    EventDoorSound {
        open: 0,
        close: 0,
        lock: 0,
        unlock: 17018,
        broken: 0,
        pad: 0,
    },
    // [16] Graveyard iron gates (Stage 4)
    EventDoorSound {
        open: 10052,
        close: 10053,
        lock: 0,
        unlock: 0,
        broken: 0,
        pad: 0,
    },
    // [17] Iron gate / shutter
    EventDoorSound {
        open: 16504,
        close: 16505,
        lock: 0,
        unlock: 0,
        broken: 0,
        pad: 0,
    },
    // [18] Iron gate / shutter (close only)
    EventDoorSound {
        open: 0,
        close: 16505,
        lock: 0,
        unlock: 0,
        broken: 0,
        pad: 0,
    },
    // [19] Apartment interior door
    EventDoorSound {
        open: 15000,
        close: 15001,
        lock: 19003,
        unlock: 19002,
        broken: 19004,
        pad: 0,
    },
    // [20] Hospital/Labyrinth heavy door
    EventDoorSound {
        open: 18819,
        close: 18820,
        lock: 19009,
        unlock: 19008,
        broken: 19007,
        pad: 0,
    },
    // [21] Prison / Labyrinth door
    EventDoorSound {
        open: 18029,
        close: 18030,
        lock: 0,
        unlock: 15603,
        broken: 0,
        pad: 0,
    },
    // [22] Unlock-only special
    EventDoorSound {
        open: 0,
        close: 0,
        lock: 0,
        unlock: 17005,
        broken: 0,
        pad: 0,
    },
    // [23] Unlock-only special
    EventDoorSound {
        open: 0,
        close: 0,
        lock: 0,
        unlock: 17020,
        broken: 0,
        pad: 0,
    },
    // [24] Hotel / special open-only
    EventDoorSound {
        open: 17036,
        close: 0,
        lock: 0,
        unlock: 0,
        broken: 0,
        pad: 0,
    },
];

/// Connected stage pairs (`SLUS_202.28` `0x002b9820`) that share seamless sub-stage assets
/// during `EventExecMove` (setting transition flag bit `0x08`).
pub const CONNECT_STAGE_PAIRS: [(i16, i16); 11] = [
    (6, 7),   // Apart E1F <-> E2F
    (8, 9),   // Apart E3FW <-> E3FE
    (10, 11), // Apart W1F <-> W2F
    (16, 17), // Hospital 1F <-> 2F
    (18, 19), // Hospital 3F <-> RF
    (21, 22), // Hospital B1F <-> B2F
    (29, 30), // Labyrinth W <-> E
    (36, 37), // Hotel 1F <-> 2F
    (38, 39), // Hotel 3F <-> B1F
    (42, 43), // Hotel Fire 1F <-> 2F
    (0, 0),   // Sentinel
];
