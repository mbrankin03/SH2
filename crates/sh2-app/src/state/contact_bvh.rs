//! Lifecycle synchronization for lazy [`sh2_core::presentation::StaticMapContactBvh`] (`SH2-516`).

use sh2_core::presentation::{needs_static_contact_bvh, StaticMapContactBvh};
use sh2_ui::menu::TestRoomKind;

use crate::assets::{
    find_map_file_for_room_for_quality_with_fixes,
    load_indoor_companion_maps_for_quality_with_fixes, load_map_for_quality_from_roots_with_fixes,
};

use super::{ActiveMapSource, AppState};

/// Returns `true` when `room` is an indoor test room whose static `.map` geometry should build a
/// [`StaticMapContactBvh`] when opt-in contact features are enabled.
#[inline]
#[must_use]
pub(crate) const fn is_indoor_test_room(room: TestRoomKind) -> bool {
    !matches!(room, TestRoomKind::ObservationDeck)
}

impl AppState {
    /// Clears all presentation-only post-pose enemy caches/solvers (room load/exit or toggle off).
    pub(crate) fn clear_enemy_post_pose_caches(&mut self) {
        self.enemy_foot_ik_solvers.clear();
        self.enemy_corpse_settle_cache.clear();
        self.enemy_hit_react_system.clear();
        self.enemy_ragdoll_system.clear();
        self.enemy_pose_ik_scratch.clear();
    }

    /// Synchronizes [`Self::static_contact_bvh`] and [`Self::companion_contact_bvhs`] whenever
    /// opt-in contact options change mid-room (`config_apply.rs`) or after a room reload.
    ///
    /// Strictly leaves both fields `None` / empty (`0 B`) when disabled (`Ps2Authentic` / `Sh2ee`).
    pub(crate) fn sync_static_contact_bvh_for_active_room(&mut self) {
        let game = &self.menu_ctrl.options_menu.original_config.game;
        if !needs_static_contact_bvh(game) {
            self.static_contact_bvh = None;
            self.companion_contact_bvhs.clear();
            return;
        }
        if self.static_contact_bvh.is_some() {
            return;
        }

        let quality = self.loaded_texture_quality;
        let enable_sh2ee_world_fixes = self.loaded_sh2ee_world_fixes;
        self.companion_contact_bvhs.clear();

        match self.active_map_source {
            ActiveMapSource::None => {}
            ActiveMapSource::TestRoom(room) if is_indoor_test_room(room) => {
                let (map, _, _, _) = find_map_file_for_room_for_quality_with_fixes(
                    room,
                    quality,
                    enable_sh2ee_world_fixes,
                );
                self.static_contact_bvh = Some(StaticMapContactBvh::from_map(&map));
            }
            ActiveMapSource::TestRoom(_) => {}
            #[cfg(feature = "dev-tools")]
            ActiveMapSource::StoryCheckpoint(cp_idx) => {
                let cp = &crate::rooms::combat_arena::story_progression_3d::STORY_3D_CHECKPOINTS
                    [cp_idx
                        % crate::rooms::combat_arena::story_progression_3d::STORY_3D_CHECKPOINT_COUNT];
                if crate::rooms::combat_arena::story_stage_loader::is_indoor_story_checkpoint_room(
                    cp.room_id,
                ) {
                    let map = load_map_for_quality_from_roots_with_fixes(
                        cp.map_rel_path,
                        cp.room_id,
                        quality,
                        enable_sh2ee_world_fixes,
                    )
                    .unwrap_or_else(|| {
                        find_map_file_for_room_for_quality_with_fixes(
                            cp.target_room,
                            quality,
                            enable_sh2ee_world_fixes,
                        )
                        .0
                    });
                    self.static_contact_bvh = Some(StaticMapContactBvh::from_map(&map));
                }
            }
            ActiveMapSource::Campaign => {
                let Some((manifest, _)) = self.campaign_loaded_room.as_ref() else {
                    return;
                };
                if manifest.is_outdoor {
                    return;
                }
                if let Some(map) = load_map_for_quality_from_roots_with_fixes(
                    &manifest.map_rel_path,
                    &manifest.room_id,
                    quality,
                    enable_sh2ee_world_fixes,
                ) {
                    let companions = load_indoor_companion_maps_for_quality_with_fixes(
                        &map,
                        &manifest.map_rel_path,
                        &manifest.room_id,
                        quality,
                        enable_sh2ee_world_fixes,
                    );
                    self.static_contact_bvh = Some(StaticMapContactBvh::from_map(&map));
                    self.companion_contact_bvhs = companions
                        .iter()
                        .map(StaticMapContactBvh::from_map)
                        .collect();
                }
            }
        }
    }
}
