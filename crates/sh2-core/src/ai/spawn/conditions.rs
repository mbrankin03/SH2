//! Retail `Enemy_List` spawn condition & room/defeat gating (`SH2-246`).
//!
//! Verified 1:1 against:
//! - Retail PC `sh2pc.exe` `FUN_0048f100` (`0x0048f100`, `sh2pc_00480000.c:9392-9600`) — all 24
//!   story-flag, item-possession (`0x01f7a7e0` / `0x01f7a7e4`), and `player.x`
//!   (`*(float *)(DAT_01fb7c80 + 0x1c)`) selectors (`0x0040..=0x0600`) plus difficulty exclusion
//!   bits (`DAT_01dbbff4`).
//! - PS2 prototype `SLUS_202.28` `CharaAdminEnemyEntryCheck` (`Event/chara_admin.c`
//!   `0x001cc7e0:795-822`) and `CharaAdminEnemyEntryCondition` (`0x001cc8b0:829-935`).
//!
//! # Prototype vs. Retail PC Drift
//! `SLUS_202.28` `0x001cc8b0` had only 17 selectors (`0x0040..=0x0440`) with shifted IDs
//! relative to retail PC. Retail `sh2pc.exe` `FUN_0048f100` expands this to 24 selectors
//! (`0x0040..=0x0600`), adds `0x0200` (Flashlight check), `0x0280`/`0x0580` (`player.x` gates),
//! `0x0380` (`flag(251) && !flag(619)`), and `0x05c0`/`0x0600` (*Born from a Wish*).

use crate::ai::sensory::DifficultyLevel;
use crate::campaign::room_name::room_name_for_stage_pos;
use crate::campaign::CampaignEnemySpawn;
use crate::events::EventFlags;
use crate::inventory::InventoryManager;

/// Bit offset of the enemy defeat bitmask inside `EventFlags` (`SH2-246`):
/// `SLUS_202.28` `0x01126830 - 0x01126430 = 0x400` bytes (`8192` bits);
/// `sh2pc.exe` `0x01f7ade0 - 0x01f7a9e0 = 0x400` bytes (`8192` bits).
pub const ENEMY_DEFEAT_FLAG_BASE: usize = 8192;

/// Retail PC `have_item` (`0x01f7a7e0`) bit index for Flashlight (`0x01f7a7e0 & 0x40000`,
/// `1 << 18`, `ITEM_CATALOG` `id == 18`, `sh2pc.exe` `FUN_0048f100:9481`).
pub const ENEMY_COND_ITEM_FLASHLIGHT: u8 = 18;

/// Retail PC `have_item` (`0x01f7a7e4`) bit index for Dry cell battery (`0x01f7a7e4 & 0x800000`,
/// `32 + 23 = 55`, `ITEM_CATALOG` `id == 55`, `sh2pc.exe` `FUN_0048f100:9415`).
pub const ENEMY_COND_ITEM_DRY_CELL_BATTERY: u8 = 55;

/// Player world X threshold in PS2 mm for selector `0x0280` (`sh2pc.exe` `FUN_0048f100:9472`:
/// `58600.0 <= *(float *)(DAT_01fb7c80 + 0x1c)`).
pub const ENEMY_COND_0280_MIN_PLAYER_X_MM: f32 = 58_600.0;

/// Player world X threshold in PS2 mm for selector `0x0580` (`sh2pc.exe` `FUN_0048f100:9531`:
/// `-24600.0 <= *(float *)(DAT_01fb7c80 + 0x1c)`).
pub const ENEMY_COND_0580_MIN_PLAYER_X_MM: f32 = -24_600.0;

/// Runtime context for evaluating `CharaAdminEnemyEntryCheck` (`0x001cc7e0`) and all 24 retail
/// `sh2pc.exe` `FUN_0048f100` (`0x0048f100`) enemy spawn condition selectors (`SH2-246`).
#[derive(Debug, Clone, Copy)]
pub struct EnemySpawnConditionContext<'a> {
    /// Active action difficulty (`DAT_01dbbff4`: Beginner/Easy/Normal/Hard).
    pub difficulty: DifficultyLevel,
    /// Global `16384`-bit `EventFlags` (`0x01f7a9e0`, including enemy defeat bits at `8192 + id`).
    pub flags: &'a EventFlags,
    /// Current player world X coordinate in PS2 mm (`*(float *)(DAT_01fb7c80 + 0x1c)`).
    pub player_pos_x_mm: f32,
    /// Current indoor `RoomName` ID (`0` disables room filtering, matching `param_2 == 0` in
    /// `CharaAdminEnemyEntryCheck` `SLUS_202.28` `0x001cc7e0:803` for outdoor stages).
    pub current_room_name: u16,
    /// `true` when player carries Flashlight (`0x01f7a7e0 & 0x40000`, `item_id == 18`).
    pub has_flashlight: bool,
    /// `true` when player carries Dry cell battery (`0x01f7a7e4 & 0x800000`, `item_id == 55`).
    pub has_dry_cell_battery: bool,
}

impl<'a> EnemySpawnConditionContext<'a> {
    /// Constructs a minimal context from `(difficulty, flags)` with room filtering disabled (`0`),
    /// `player_pos_x_mm = 0.0`, and inventory item flags cleared.
    #[must_use]
    pub const fn from_flags(difficulty: DifficultyLevel, flags: &'a EventFlags) -> Self {
        Self {
            difficulty,
            flags,
            player_pos_x_mm: 0.0,
            current_room_name: 0,
            has_flashlight: false,
            has_dry_cell_battery: false,
        }
    }

    /// Sets `player_pos_x_mm` (`*(float *)(DAT_01fb7c80 + 0x1c)`).
    #[must_use]
    pub const fn with_player_x(mut self, player_pos_x_mm: f32) -> Self {
        self.player_pos_x_mm = player_pos_x_mm;
        self
    }

    /// Sets the active indoor `RoomName` filter (`0` = outdoor/unfiltered).
    #[must_use]
    pub const fn with_room_name(mut self, current_room_name: u16) -> Self {
        self.current_room_name = current_room_name;
        self
    }

    /// Populates `has_flashlight` (`item_id == 18`) and `has_dry_cell_battery` (`item_id == 55`)
    /// from [`InventoryManager`].
    #[must_use]
    pub fn with_inventory(mut self, inventory: &InventoryManager) -> Self {
        self.has_flashlight = inventory.has_item(ENEMY_COND_ITEM_FLASHLIGHT);
        self.has_dry_cell_battery = inventory.has_item(ENEMY_COND_ITEM_DRY_CELL_BATTERY);
        self
    }
}

/// Evaluates all 24 retail PC `sh2pc.exe` `FUN_0048f100` (`0x0048f100`,
/// `sh2pc_00480000.c:9392-9600`) enemy spawn condition predicates (`SH2-246`).
#[must_use]
pub fn evaluate_enemy_entry_condition(
    condition: u16,
    ctx: &EnemySpawnConditionContext<'_>,
) -> bool {
    // Difficulty exclusion bits (`sh2pc.exe` `FUN_0048f100:9399-9411`):
    // `DAT_01dbbff4 == 0 | 1` (Beginner/Easy) -> bit 0 (`& 1`),
    // `DAT_01dbbff4 == 2` (Normal) -> bit 1 (`& 2`),
    // `DAT_01dbbff4 == 3` (Hard) -> bit 2 (`& 4`).
    match ctx.difficulty {
        DifficultyLevel::Beginner | DifficultyLevel::Easy if (condition & 1) != 0 => return false,
        DifficultyLevel::Normal if (condition & 2) != 0 => return false,
        DifficultyLevel::Hard if (condition & 4) != 0 => return false,
        _ => {}
    }

    let f = ctx.flags;
    // Story-flag / item / position condition selector (`condition & 0xffc0`,
    // `sh2pc.exe` `FUN_0048f100:9412-9599`, base `EventFlags` = `0x01f7a9e0`):
    match condition & 0xffc0 {
        // `0x0040` (`0x0048f100:9467,9511`): `DAT_01f7a9e4 & 0x800` (flag 43) && !(DAT_01f7a9fc & 0x8000000) (!flag 251).
        0x0040 => f.get(43) && !f.get(251),
        // `0x0080` (`0x0048f100:9453`): `DAT_01f7a9e8 & 8` (flag 67).
        0x0080 => f.get(67),
        // `0x00c0` (`0x0048f100:9462`): `(byte)DAT_01f7aa1c & 8` (flag 483).
        0x00c0 => f.get(483),
        // `0x0100` (`0x0048f100:9447`): `DAT_01f7a9e8 & 0x8000000` (flag 91).
        0x0100 => f.get(91),
        // `0x0140` (`0x0048f100:9432`): `DAT_01f7a9f0 & 0x40000` (flag 146).
        0x0140 => f.get(146),
        // `0x0180` (`0x0048f100:9440-9444`): `flag(68) && !flag(70)` (`ap50` Pyramid Head behind bars).
        0x0180 => f.get(68) && !f.get(70),
        // `0x01c0` (`0x0048f100:9421-9428`): `!flag(68) || flag(70)`.
        0x01c0 => !f.get(68) || f.get(70),
        // `0x0200` (`0x0048f100:9477-9484`): `(!flag(68) || flag(70)) && (DAT_01f7a7e0 & 0x40000 != 0)` (Flashlight).
        0x0200 => (!f.get(68) || f.get(70)) && ctx.has_flashlight,
        // `0x0240` (`0x0048f100:9489`): `(char)(DAT_01f7aa08 >> 8) < 0` (flag 335).
        0x0240 => f.get(335),
        // `0x0280` (`0x0048f100:9471-9475`): `flag(365)` (`DAT_01f7aa0c & 0x2000`) && `player.x >= 58600.0`.
        0x0280 => f.get(365) && ctx.player_pos_x_mm >= ENEMY_COND_0280_MIN_PLAYER_X_MM,
        // `0x02c0` (`0x0048f100:9494-9501`): `!flag(329) || flag(330)` (`DAT_01f7aa08 & 0x200 / 0x400`).
        0x02c0 => !f.get(329) || f.get(330),
        // `0x0300` (`0x0048f100:9506-9512`): `flag(154)` (`DAT_01f7a9f0 & 0x4000000`) && `!flag(251)`.
        0x0300 => f.get(154) && !f.get(251),
        // `0x0340` (`0x0048f100:9414-9418`): `(DAT_01f7a7e4 & 0x800000) == 0` (Dry cell battery consumed in Bug Room).
        0x0340 => !ctx.has_dry_cell_battery,
        // `0x0380` (`0x0048f100:9558-9562`): `flag(251) && !flag(619)` (`DAT_01f7aa2c & 0x800`).
        0x0380 => f.get(251) && !f.get(619),
        // `0x03c0` (`0x0048f100:9567`): `((byte)DAT_01f7aa1c & 4) == 0` (`!flag(482)`).
        0x03c0 => !f.get(482),
        // `0x0400` (`0x0048f100:9572-9594`): `flag(154) && (!flag(156) || flag(157)) && !flag(162)`.
        0x0400 => f.get(154) && (!f.get(156) || f.get(157)) && !f.get(162),
        // `0x0440` (`0x0048f100:9588-9594`): `flag(154) && !flag(162)`.
        0x0440 => f.get(154) && !f.get(162),
        // `0x0480` (`0x0048f100:9585`): `((byte)DAT_01f7a9ec & 0x28) == 0` (`!flag(99) && !flag(101)`).
        0x0480 => !f.get(99) && !f.get(101),
        // `0x04c0` (`0x0048f100:9551`): `DAT_01f7aa10 & 0x800` (flag 395).
        0x04c0 => f.get(395),
        // `0x0500` (`0x0048f100:9537`): `DAT_01f7aa10 & 0x20000000` (flag 413).
        0x0500 => f.get(413),
        // `0x0540` (`0x0048f100:9545`): `DAT_01f7aa14 & 0x40000000` (flag 446).
        0x0540 => f.get(446),
        // `0x0580` (`0x0048f100:9530-9534`): `-24600.0 <= *(float *)(DAT_01fb7c80 + 0x1c)` (`player.x`).
        0x0580 => ctx.player_pos_x_mm >= ENEMY_COND_0580_MIN_PLAYER_X_MM,
        // `0x05c0` (`0x0048f100:9517`): `(char)DAT_01f7aa38 < 0` (flag 711, *Born from a Wish*).
        0x05c0 => f.get(711),
        // `0x0600` (`0x0048f100:9525`): `(DAT_01f7aa38._2_1_ & 1) != 0` (flag 720, *Born from a Wish*).
        0x0600 => f.get(720),
        _ => true,
    }
}

/// Evaluates `CharaAdminEnemyEntryCheck` (`SLUS_202.28` `Event/chara_admin.c` `0x001cc7e0:795-822`)
/// for a single [`CampaignEnemySpawn`]:
/// 1. Defeat bitmask (`EventFlags[8192 + spawn.id]`): already-defeated enemies never respawn.
/// 2. Indoor `RoomName` gate: when `ctx.current_room_name != 0`, requires
///    `RoomName(spawn.x, spawn.z) == ctx.current_room_name`.
/// 3. Difficulty + story-flag/item/position predicate ([`evaluate_enemy_entry_condition`]).
#[must_use]
pub fn enemy_entry_check(
    stage_id: u16,
    spawn: &CampaignEnemySpawn,
    ctx: &EnemySpawnConditionContext<'_>,
) -> bool {
    if spawn.id >= 0 && ctx.flags.get(ENEMY_DEFEAT_FLAG_BASE + spawn.id as usize) {
        return false;
    }
    if ctx.current_room_name != 0
        && room_name_for_stage_pos(stage_id, spawn.position_mm) != ctx.current_room_name
    {
        return false;
    }
    evaluate_enemy_entry_condition(spawn.condition, ctx)
}
