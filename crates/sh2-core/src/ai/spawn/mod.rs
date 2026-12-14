//! Retail `Enemy_List` spawn mapping and [`AiSubsystem`] spawn helpers (`SH2-246`).
//!
//! # Ground Truth
//! - PS2 prototype unstripped: `src/Enemy/en_common.c` (`enInitData`), `connectRoomInit`
//!   (`0x0020be10`), `ConnectCharaWorkAdminIn` (`0x001cb8c0`), `CharaAdminEnemyEntryCheck`
//!   (`0x001cc7e0`).
//! - PC executable `sh2pc.exe`: `FUN_0048f100` (`0x0048f100`), `enSCUInitData` (`0x004c4b50`),
//!   `enPAPInitData` (`0x004b6874`), `enONIInitData` (`0x004bc2e0`).

pub mod conditions;
#[cfg(test)]
mod tests;

pub use conditions::{
    enemy_entry_check, evaluate_enemy_entry_condition, EnemySpawnConditionContext,
    ENEMY_COND_0280_MIN_PLAYER_X_MM, ENEMY_COND_0580_MIN_PLAYER_X_MM,
    ENEMY_COND_ITEM_DRY_CELL_BATTERY, ENEMY_COND_ITEM_FLASHLIGHT, ENEMY_DEFEAT_FLAG_BASE,
};

use crate::ai::active_enemy::ActiveEnemy;
use crate::ai::creatures::abstract_daddy::AbstractDaddyController;
use crate::ai::creatures::creeper::CreeperController;
use crate::ai::creatures::eddie::EddieController;
use crate::ai::creatures::flesh_lips::FleshLipsController;
use crate::ai::creatures::insects::{
    RoomInsectController, APART_E2F_INSECT_COUNT, APART_E2F_INSECT_HOME_POS_MM,
    ROOM_APART_E2F_BUTTERFLY_ID, STAGE_APART_E2F_ID,
};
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
/// `enONIInitData` `0x00228b00`, `enMKNInitData` `0x00153410`, `enTYUInitData` `0x00165000`,
/// `enTY2InitData` `0x00167ee0`, `enTY3InitData` `0x001683e0`, `enSCUInitData` `0x001603b0`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EnemySpawnVariant {
    /// `0x20b` Town Tough Nurse (`enNSEInitData` `0x001577b0`: `1.2x` HP/endurance).
    pub is_dark_nurse: bool,
    /// Retail `sub_type` (`*(i32*)(chara + 0x100)`).
    pub sub_type: i16,
    /// Original retail `Enemy_List::kind` (`0x200..=0x20f`, preserving `0x20c` `enTY2` vs `0x20d`
    /// `enTY3` Bug Room creepers).
    pub raw_kind: i16,
}

impl EnemySpawnVariant {
    /// Map retail `Enemy_List` `(kind, status)` to `(EnemySpecies, EnemySpawnVariant)`.
    #[must_use]
    pub const fn from_kind_and_status(kind: i16, status: i16) -> Option<(EnemySpecies, Self)> {
        let (species, is_dark_nurse) = match kind {
            0x200 => (EnemySpecies::LyingFigure, false),
            0x201 => (EnemySpecies::Mannequin, false),
            0x202 | 0x20c | 0x20d => (EnemySpecies::Creeper, false),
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
                raw_kind: kind,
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
            EnemySpecies::PyramidHead | EnemySpecies::TwinPyramidHead => EnemySpawnVariant {
                sub_type: 6,
                ..Default::default()
            },
            _ => EnemySpawnVariant::default(),
        };
        self.spawn_enemy_with_variant(species, id, position, yaw, default_variant);
    }

    /// Spawn an enemy with explicit retail `Enemy_List` variant flags (`0x20b` dark nurse,
    /// `0x20c`/`0x20d` Bug Room creepers, and full species `sub_type` initial states).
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
            EnemySpecies::Nurse => ActiveEnemy::Nurse(NurseController::new_for_stage_with_subtype(
                id,
                position,
                yaw,
                self.difficulty,
                variant.is_dark_nurse,
                self.stage_place,
                variant.sub_type,
            )),
            EnemySpecies::Creeper => {
                ActiveEnemy::Creeper(CreeperController::new_for_kind_and_subtype(
                    id,
                    position,
                    yaw,
                    self.difficulty,
                    variant.raw_kind,
                    variant.sub_type.clamp(0, u8::MAX as i16) as u8,
                ))
            }
            EnemySpecies::PyramidHead => {
                ActiveEnemy::PyramidHead(PyramidHeadController::new_with_subtype(
                    id,
                    position,
                    yaw,
                    self.difficulty,
                    variant.sub_type,
                ))
            }
            EnemySpecies::AbstractDaddy => {
                ActiveEnemy::AbstractDaddy(AbstractDaddyController::new_with_subtype(
                    id,
                    position,
                    yaw,
                    variant.sub_type,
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
            EnemySpecies::TwinPyramidHead => {
                ActiveEnemy::TwinPyramidHead(TwinPyramidHeadController::new_with_subtype(
                    id,
                    position,
                    yaw,
                    twin_count,
                    variant.sub_type,
                    self.difficulty,
                ))
            }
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
    /// (`shCharacter_Manage_Delete` `SLUS_202.28` `0x001c6610` / `sh2pc.exe` `FUN_0053a700`).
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

    /// Evaluates `sh2pc.exe` `FUN_0048f100` (`0x0048f100`) with full [`EnemySpawnConditionContext`].
    #[must_use]
    pub fn enemy_entry_condition_met_with_context(
        condition: u16,
        ctx: &EnemySpawnConditionContext<'_>,
    ) -> bool {
        evaluate_enemy_entry_condition(condition, ctx)
    }

    /// Convenience wrapper evaluating `FUN_0048f100` with `(difficulty, flags)` only.
    #[must_use]
    pub fn enemy_entry_condition_met(
        condition: u16,
        difficulty: DifficultyLevel,
        flags: &crate::events::EventFlags,
    ) -> bool {
        let ctx = EnemySpawnConditionContext::from_flags(difficulty, flags);
        evaluate_enemy_entry_condition(condition, &ctx)
    }

    /// Populate enemies from a [`crate::campaign::RoomLoadManifest`] using full
    /// `CharaAdminEnemyEntryCheck` (`0x001cc7e0`: defeat bit + `RoomName` + all 24 `FUN_0048f100`
    /// selectors).
    pub fn spawn_from_manifest_with_context(
        &mut self,
        spawns: &[crate::campaign::CampaignEnemySpawn],
        stage_id: u16,
        ctx: &EnemySpawnConditionContext<'_>,
    ) {
        self.clear_enemies();
        self.difficulty = ctx.difficulty;
        let _ = self.sync_manifest_spawns_with_context(spawns, stage_id, ctx);
        self.apply_room_init_insects(stage_id, ctx.current_room_name);
    }

    /// Removes all active `RoomInsect` (`0x0f`) entries from the enemy table
    /// (`SLUS_202.28` `enKillAllInsect` `0x0027d3d0`, retail PC `sh2pc.exe` `FUN_004ab650`
    /// `0x004ab650`).
    pub fn en_kill_all_insect(&mut self) {
        self.enemies
            .retain(|e| !matches!(e.controller, ActiveEnemy::RoomInsect(_)));
    }

    /// Spawns `count` ambient `Stay` room moths scattered by `±500.0` mm around `stay_pos`
    /// (`SLUS_202.28` `enSetInsect` `0x0027d210`, retail PC `sh2pc.exe` `0x004ab8c0`),
    /// respecting the 32-slot `enLocalWork` table ceiling (`0x20`).
    pub fn en_set_insect(&mut self, stay_pos: Vec3, count: usize) {
        const MAX_EN_LOCAL_WORK_SLOTS: usize = 0x20;
        let available = MAX_EN_LOCAL_WORK_SLOTS.saturating_sub(self.enemies.len());
        let to_spawn = count.min(available);
        if to_spawn == 0 {
            return;
        }
        let base_id = self
            .enemies
            .iter()
            .map(EnemyActor::id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        for ctrl in RoomInsectController::spawn_en_set_insect_swarm(base_id, stay_pos, to_spawn) {
            self.enemies
                .push(EnemyActor::new(ActiveEnemy::RoomInsect(ctrl)));
        }
    }

    /// Applies retail `EvRoomInit` ambient moth spawning / cleanup
    /// (`sh2pc.exe` `0x0059b9d0..0x0059ba76` for Stage 7 `ApartE2f`):
    /// - Entering Room 202 / Butterfly Room (`stage_id == 7`, `room_id == 0x16` / `ap34`):
    ///   clears stale insects and calls `enSetInsect([-22800.0, -700.0, 59200.0], 5)`
    ///   (`0x0059ba61..0x0059ba72`, home vector at `0x008e3254`).
    /// - Entering any other room: calls `enKillAllInsect()` (`0x0059ba1a -> 0x004ab650`).
    pub fn apply_room_init_insects(&mut self, stage_id: u16, room_id: u16) {
        self.en_kill_all_insect();
        if stage_id == STAGE_APART_E2F_ID && room_id == ROOM_APART_E2F_BUTTERFLY_ID {
            self.en_set_insect(
                Vec3::from_array(APART_E2F_INSECT_HOME_POS_MM),
                APART_E2F_INSECT_COUNT,
            );
        }
    }

    /// Convenience wrapper populating enemies with `(difficulty, stage_id, flags)` only.
    pub fn spawn_from_manifest_with_flags(
        &mut self,
        spawns: &[crate::campaign::CampaignEnemySpawn],
        difficulty: DifficultyLevel,
        stage_id: u16,
        flags: &crate::events::EventFlags,
    ) {
        let ctx = EnemySpawnConditionContext::from_flags(difficulty, flags);
        self.spawn_from_manifest_with_context(spawns, stage_id, &ctx);
    }

    /// Incrementally spawns any manifest enemies whose `CharaAdminEnemyEntryCheck` (`0x001cc7e0`)
    /// conditions have become satisfied since the room/stage was loaded.
    pub fn sync_manifest_spawns_with_context(
        &mut self,
        spawns: &[crate::campaign::CampaignEnemySpawn],
        stage_id: u16,
        ctx: &EnemySpawnConditionContext<'_>,
    ) -> Vec<EnemySpecies> {
        if self.spawned_manifest_indices.len() == spawns.len() {
            return Vec::new();
        }
        let mut newly_spawned_species = Vec::new();
        for (manifest_idx, spawn) in spawns.iter().enumerate() {
            if self.spawned_manifest_indices.contains(&manifest_idx) {
                continue;
            }
            if !enemy_entry_check(stage_id, spawn, ctx) {
                continue;
            }
            self.spawned_manifest_indices.insert(manifest_idx);
            // Stage 5 (`stg_town_east.c`) First Lying Figure (`id == 4`, `sub_type == 0x0f`):
            if stage_id == 5
                && spawn.kind == crate::events::STG5_FIRST_SCU_KIND
                && spawn.id == crate::events::STG5_FIRST_SCU_ID
                && spawn.status == crate::events::STG5_PRE_DEMO_SCU_SUBTYPE
            {
                if ctx.flags.get(crate::events::STG5_FLAG_FIRST_SCU_DEFEATED) {
                    continue;
                }
                if ctx.flags.get(crate::events::STG5_FLAG_FIRST_BATTLE_STARTED) {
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
                // `ConnectCharaWorkAdminIn` (`0x001cb8c0:497`): `rot_y = (float)(short)rot_y_raw / 4096.0`.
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

    /// Convenience wrapper syncing manifest spawns with `(difficulty, stage_id, flags)` only.
    pub fn sync_manifest_spawns_with_flags(
        &mut self,
        spawns: &[crate::campaign::CampaignEnemySpawn],
        difficulty: DifficultyLevel,
        stage_id: u16,
        flags: &crate::events::EventFlags,
    ) -> Vec<EnemySpecies> {
        let ctx = EnemySpawnConditionContext::from_flags(difficulty, flags);
        self.sync_manifest_spawns_with_context(spawns, stage_id, &ctx)
    }

    /// Populate enemies from a [`crate::campaign::RoomLoadManifest`] unconditionally.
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
