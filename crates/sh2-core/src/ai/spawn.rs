//! Retail `Enemy_List` spawn mapping and [`AiSubsystem`] spawn helpers.
//!
//! # Ground Truth:
//! - PS2 prototype unstripped: `src/Enemy/en_common.c` (`enInitData`), `connectRoomInit` (`0x0020be10`)
//! - PC executable `sh2pc.exe`: `0x4aa5e0` (`enInitData`)

use crate::ai::active_enemy::ActiveEnemy;
use crate::ai::creatures::abstract_daddy::AbstractDaddyController;
use crate::ai::creatures::creeper::CreeperController;
use crate::ai::creatures::eddie::EddieController;
use crate::ai::creatures::flesh_lips::FleshLipsController;
use crate::ai::creatures::insects::RoomInsectController;
use crate::ai::creatures::lying_figure::LyingFigureController;
use crate::ai::creatures::mandarin::MandarinController;
use crate::ai::creatures::mannequin::MannequinController;
use crate::ai::creatures::mary::MaryBossController;
use crate::ai::creatures::nurse::NurseController;
use crate::ai::creatures::pyramid_head::PyramidHeadController;
use crate::ai::creatures::twin_pyramid_head::TwinPyramidHeadController;
use crate::ai::creatures::EnemySpecies;
use crate::ai::enemy_actor::EnemyActor;
use crate::ai::sensory::DifficultyLevel;
use crate::ai::AiSubsystem;
use glam::Vec3;

/// Spawn variant flags derived from retail `Enemy_List` `kind` & `status`/`sub_type`
/// (`enNSEInitData` `0x001577b0`, `enREDInitData` `0x0015d410`, `enPAPInitData` `0x0015a060`,
/// `enEDBInitData` `0x001494c0`, `enBOSInitData` `0x0013fa10`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EnemySpawnVariant {
    /// `0x20b` Town Tough Nurse (`enNSEInitData` `0x001577b0`: `1.2x` HP/endurance).
    pub is_dark_nurse: bool,
    /// Retail `sub_type` (`*(i32*)(chara + 0x100)`):
    /// - `6` for Pyramid Head (Blue Creek stairwell boss), Abstract Daddy (Hotel boss), Eddie (Room 2)
    /// - `0xd` (`13`) for Mary Boss (Phase 2 floor)
    pub sub_type: i16,
}

impl EnemySpawnVariant {
    /// Map retail `Enemy_List` `(kind, status)` to `(EnemySpecies, EnemySpawnVariant)`.
    #[must_use]
    pub const fn from_kind_and_status(kind: i16, status: i16) -> Option<(EnemySpecies, Self)> {
        let (species, is_dark_nurse) = match kind {
            0x200 => (EnemySpecies::LyingFigure, false),
            0x201 => (EnemySpecies::Mannequin, false),
            0x202 => (EnemySpecies::Creeper, false),
            0x203 => (EnemySpecies::FleshLips, false),
            0x204 => (EnemySpecies::AbstractDaddy, false),
            0x205 => (EnemySpecies::Eddie, false),
            0x206 => (EnemySpecies::MaryBoss, false),
            0x207 => (EnemySpecies::Nurse, false),
            0x208 => (EnemySpecies::PyramidHead, false),
            0x209 => (EnemySpecies::TwinPyramidHead, false),
            0x20a => (EnemySpecies::Mandarin, false),
            0x20b => (EnemySpecies::Nurse, true),
            0x20f => (EnemySpecies::RoomInsect, false),
            _ => return None,
        };
        Some((
            species,
            Self {
                is_dark_nurse,
                sub_type: status,
            },
        ))
    }
}

impl AiSubsystem {
    /// Clear all enemies and reset when entering a new room (`enInitData`).
    pub fn clear_enemies(&mut self) {
        self.enemies.clear();
        self.tribe_bus.clear();
        self.spawned_manifest_indices.clear();
        self.spray_emitter.clear();
    }

    /// Spawn an enemy into the active world with authentic `enSetHP` (`0x001420c0`) stage scaling.
    pub fn spawn_enemy(&mut self, species: EnemySpecies, id: u32, position: Vec3, yaw: f32) {
        let default_variant = match species {
            EnemySpecies::PyramidHead => EnemySpawnVariant {
                sub_type: 6,
                ..Default::default()
            },
            _ => EnemySpawnVariant::default(),
        };
        self.spawn_enemy_with_variant(species, id, position, yaw, default_variant);
    }

    /// Spawn an enemy with explicit retail `Enemy_List` variant flags (`0x20b` dark nurse,
    /// `sub_type == 6` boss/room2, `sub_type == 0xd` Mary Phase 2).
    pub fn spawn_enemy_with_variant(
        &mut self,
        species: EnemySpecies,
        id: u32,
        position: Vec3,
        yaw: f32,
        variant: EnemySpawnVariant,
    ) {
        let twin_count = self
            .enemies
            .iter()
            .filter(|e| matches!(e.controller, ActiveEnemy::TwinPyramidHead(_)))
            .count();
        let insect_count = self
            .enemies
            .iter()
            .filter(|e| matches!(e.controller, ActiveEnemy::RoomInsect(_)))
            .count();

        let enemy = match species {
            EnemySpecies::LyingFigure => {
                ActiveEnemy::LyingFigure(LyingFigureController::new_for_stage_with_subtype(
                    id,
                    position,
                    yaw,
                    self.difficulty,
                    self.stage_place,
                    variant.sub_type,
                ))
            }
            EnemySpecies::Mannequin => {
                ActiveEnemy::Mannequin(MannequinController::new_with_subtype(
                    id,
                    position,
                    yaw,
                    self.difficulty,
                    variant.sub_type.max(0) as u32,
                    self.stage_place,
                ))
            }
            EnemySpecies::Nurse => ActiveEnemy::Nurse(NurseController::new_for_stage(
                id,
                position,
                yaw,
                self.difficulty,
                variant.is_dark_nurse,
                self.stage_place,
            )),
            EnemySpecies::Creeper => ActiveEnemy::Creeper(CreeperController::new_with_difficulty(
                id,
                position,
                yaw,
                self.difficulty,
            )),
            EnemySpecies::PyramidHead => {
                ActiveEnemy::PyramidHead(PyramidHeadController::new_with_difficulty(
                    id,
                    position,
                    yaw,
                    self.difficulty,
                    variant.sub_type == 6,
                ))
            }
            EnemySpecies::AbstractDaddy => {
                ActiveEnemy::AbstractDaddy(AbstractDaddyController::new(
                    id,
                    position,
                    yaw,
                    variant.sub_type == 6,
                    self.difficulty,
                ))
            }
            EnemySpecies::FleshLips => {
                ActiveEnemy::FleshLips(FleshLipsController::new(id, position, yaw, self.difficulty))
            }
            EnemySpecies::Mandarin => {
                ActiveEnemy::Mandarin(MandarinController::new(id, position, yaw, self.difficulty))
            }
            EnemySpecies::Eddie => ActiveEnemy::Eddie(EddieController::new(
                id,
                position,
                yaw,
                variant.sub_type == 6,
                self.difficulty,
            )),
            EnemySpecies::TwinPyramidHead => ActiveEnemy::TwinPyramidHead(
                TwinPyramidHeadController::new(id, position, yaw, twin_count, self.difficulty),
            ),
            EnemySpecies::MaryBoss => ActiveEnemy::MaryBoss(MaryBossController::new(
                id,
                position,
                yaw,
                variant.sub_type == 0xd,
                self.difficulty,
            )),
            EnemySpecies::RoomInsect => ActiveEnemy::RoomInsect(RoomInsectController::new(
                id,
                position,
                yaw,
                insect_count == 0,
            )),
        };
        let sub_type = variant.sub_type.clamp(0, u8::MAX as i16) as u8;
        self.enemies
            .push(EnemyActor::new(enemy).with_sub_type(sub_type));
    }

    /// Applies a scripted mid-room enemy spawn/replacement emitted by a stage `ev_prog`
    /// (`CharaWorkCreate` / `sh2pc.exe` `FUN_0048f890`), removing any prior instance with the
    /// same `(species, id)` (`FUN_0053a700(0, kind, id)` at `0x0048f890`).
    pub fn apply_scripted_enemy_spawn(&mut self, spawn: &crate::campaign::ScriptedEnemySpawn) {
        let Some((species, variant)) =
            EnemySpawnVariant::from_kind_and_status(spawn.kind, spawn.sub_type)
        else {
            return;
        };
        let id = u32::try_from(spawn.id.max(0)).unwrap_or(0);
        self.enemies
            .retain(|e| !(e.species() == species && e.id() == id));
        let pos = Vec3::from_array(spawn.position_mm);
        self.spawn_enemy_with_variant(species, id, pos, spawn.yaw_rad, variant);
    }

    /// Applies a scripted mid-room enemy despawn emitted by a stage `ev_prog`
    /// (`shCharacter_Manage_Delete` `SLUS_202.28` `Chacter/sh2_character_manage.c` `0x001c6610` /
    /// `sh2pc.exe` `FUN_0053a700(0, kind, id)` `0x0053a700`), removing any active enemy matching
    /// `(kind, id)` (e.g. Stage 5 `ev_prog[3]` step `0x0d` `0x0059d69b`: `FUN_0053a700(0, 0x200, 0)`).
    pub fn apply_scripted_enemy_despawn(
        &mut self,
        despawn: &crate::campaign::ScriptedEnemyDespawn,
    ) {
        let Some((species, _)) = EnemySpawnVariant::from_kind_and_status(despawn.kind, 0) else {
            return;
        };
        let id = u32::try_from(despawn.id.max(0)).unwrap_or(0);
        self.enemies
            .retain(|e| !(e.species() == species && e.id() == id));
    }

    /// Evaluates `CharaAdminEnemyEntryCondition` (`SLUS_202.28` `Event/chara_admin.c` `0x001cc8b0`,
    /// retail PC `sh2pc.exe` `FUN_0048f100`) for an `Enemy_List` entry against `difficulty` and `flags`.
    #[must_use]
    pub fn enemy_entry_condition_met(
        condition: u16,
        difficulty: DifficultyLevel,
        flags: &crate::events::EventFlags,
    ) -> bool {
        // Difficulty exclusion bits (`sh2pc.exe` `FUN_0048f100:9399`:
        // `(DAT_01dbbff4 == 0 || DAT_01dbbff4 == 1) && (condition & 1) != 0` excludes Beginner & Easy,
        // Normal = bit 1, Hard = bit 2).
        match difficulty {
            DifficultyLevel::Beginner | DifficultyLevel::Easy if (condition & 1) != 0 => {
                return false
            }
            DifficultyLevel::Normal if (condition & 2) != 0 => return false,
            DifficultyLevel::Hard if (condition & 4) != 0 => return false,
            _ => {}
        }
        // Story-flag condition selector (`condition & 0xffc0`, `sh2pc.exe` `FUN_0048f100` / `SLUS_202.28` `0x001cc8b0`):
        match condition & 0xffc0 {
            // `0x0040` (`0x001cc8b0:930..933`): Daytime Town East street enemies spawn only
            // after Vachss Rd tunnel exit (`flag(43)`) and before Night Town East (`!flag(251)`).
            0x0040 => flags.get(crate::events::STG5_FLAG_TUNNEL_EXIT_DONE) && !flags.get(251),
            // `0x0380` (`sh2pc.exe` `FUN_0048f100:9558-9562`, `ACT1_TOWN_EAST_ENEMY_LIST[58..=91]`):
            // Retail PC gates Night Town East enemies on `flag(251)` (`DAT_01f7a9fc & 0x8000000 != 0`)
            // AND `!flag(619)` (`DAT_01f7aa2c & 0x800 == 0`), refined from prototype `SLUS_202.28` `0x001cc8b0:848`.
            0x0380 => flags.get(251) && !flags.get(619),
            _ => true,
        }
    }

    /// Populate enemies from a [`crate::campaign::RoomLoadManifest`] `enemy_spawns` list
    /// (`connectRoomInit` `0x0020be10` / `ConnectCharaWorkAdminIn` `0x001cb8c0`), applying
    /// `CharaAdminEnemyEntryCondition` (`0x001cc8b0`) and Stage 5 First Lying Figure state.
    pub fn spawn_from_manifest_with_flags(
        &mut self,
        spawns: &[crate::campaign::CampaignEnemySpawn],
        difficulty: DifficultyLevel,
        stage_id: u16,
        flags: &crate::events::EventFlags,
    ) {
        self.clear_enemies();
        self.difficulty = difficulty;
        let _ = self.sync_manifest_spawns_with_flags(spawns, difficulty, stage_id, flags);
    }

    /// Incrementally spawns any manifest enemies whose `Enemy_List::condition` flags have become
    /// satisfied since the room/stage was loaded (`SLUS_202.28` `ConnectCharaWorkAdminOut`
    /// `0x001cafe0` / `sh2pc.exe` `0x0059dbf3..0x0059dc02`, e.g. Stage 5 `flag(43)` unlocking the
    /// 57 daytime Town East street enemies after exiting the Vachss Rd tunnel).
    ///
    /// Already-spawned or intentionally skipped manifest indices are tracked in
    /// `spawned_manifest_indices` so defeated enemies never respawn and live enemies are never
    /// duplicated. Returns the unique [`EnemySpecies`] newly spawned on this call so the caller
    /// can preload their GPU assets.
    pub fn sync_manifest_spawns_with_flags(
        &mut self,
        spawns: &[crate::campaign::CampaignEnemySpawn],
        difficulty: DifficultyLevel,
        stage_id: u16,
        flags: &crate::events::EventFlags,
    ) -> Vec<EnemySpecies> {
        if self.spawned_manifest_indices.len() == spawns.len() {
            return Vec::new();
        }
        let mut newly_spawned_species = Vec::new();
        for (manifest_idx, spawn) in spawns.iter().enumerate() {
            if self.spawned_manifest_indices.contains(&manifest_idx) {
                continue;
            }
            if !Self::enemy_entry_condition_met(spawn.condition, difficulty, flags) {
                continue;
            }
            self.spawned_manifest_indices.insert(manifest_idx);
            // Stage 5 (`stg_town_east.c`) First Lying Figure (`id == 4`, `sub_type == 0x0f`):
            // - After `flag(41)` (defeated), do not respawn.
            // - After `flag(40)` (`ev_prog[5]` completed) and before `flag(41)`, spawn the hostile
            //   `sub_type == 0x10` instance at `STG5_FIRST_SCU_SPAWN_POS` (`0x008e6c28`).
            if stage_id == 5
                && spawn.kind == crate::events::STG5_FIRST_SCU_KIND
                && spawn.id == crate::events::STG5_FIRST_SCU_ID
                && spawn.status == crate::events::STG5_PRE_DEMO_SCU_SUBTYPE
            {
                if flags.get(crate::events::STG5_FLAG_FIRST_SCU_DEFEATED) {
                    continue;
                }
                if flags.get(crate::events::STG5_FLAG_FIRST_BATTLE_STARTED) {
                    self.apply_scripted_enemy_spawn(&crate::campaign::ScriptedEnemySpawn {
                        kind: crate::events::STG5_FIRST_SCU_KIND,
                        id: crate::events::STG5_FIRST_SCU_ID,
                        position_mm: crate::events::STG5_FIRST_SCU_SPAWN_POS,
                        yaw_rad: crate::events::STG5_FIRST_SCU_SPAWN_YAW,
                        sub_type: crate::events::STG5_FIRST_SCU_SUBTYPE,
                    });
                    if !newly_spawned_species.contains(&EnemySpecies::LyingFigure) {
                        newly_spawned_species.push(EnemySpecies::LyingFigure);
                    }
                    continue;
                }
            }
            if let Some((species, variant)) =
                EnemySpawnVariant::from_kind_and_status(spawn.kind, spawn.status)
            {
                // `ConnectCharaWorkAdminIn` (`0x001cb8c0:497`): `rot_y = (float)(short)rot_y_raw / 4096.0` (Q12 radians).
                let yaw = f32::from(spawn.rot_y_raw) / 4096.0;
                let pos = Vec3::from_array(spawn.position_mm);
                let id = u32::try_from(spawn.id.max(0)).unwrap_or(0);
                self.spawn_enemy_with_variant(species, id, pos, yaw, variant);
                if !newly_spawned_species.contains(&species) {
                    newly_spawned_species.push(species);
                }
            }
        }
        newly_spawned_species
    }

    /// Populate enemies from a [`crate::campaign::RoomLoadManifest`] `enemy_spawns` list
    /// (`connectRoomInit` `0x0020be10` / `enInitData`).
    pub fn spawn_from_manifest(
        &mut self,
        spawns: &[crate::campaign::CampaignEnemySpawn],
        difficulty: DifficultyLevel,
    ) {
        self.clear_enemies();
        self.difficulty = difficulty;
        for spawn in spawns {
            if let Some((species, variant)) =
                EnemySpawnVariant::from_kind_and_status(spawn.kind, spawn.status)
            {
                let yaw = f32::from(spawn.rot_y_raw) / 4096.0;
                let pos = Vec3::from_array(spawn.position_mm);
                let id = u32::try_from(spawn.id.max(0)).unwrap_or(0);
                self.spawn_enemy_with_variant(species, id, pos, yaw, variant);
            }
        }
    }
}
