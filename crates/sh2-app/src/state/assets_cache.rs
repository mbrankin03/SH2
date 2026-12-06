//! Lazy character, weapon, and enemy asset cache methods on [`AppState`].

use crate::assets::{load_anm_file, CharacterAsset, EnemyAssetSlot};
use sh2_assets::formats::anm::AnimationFile;
#[cfg(feature = "dev-tools")]
use sh2_debug::JamesAnmSource;

use super::AppState;

impl AppState {
    /// Lazy-loads a James stage `.anm` entry by relative path into [`Self::james_anm_cache`]
    /// on first demand instead of loading all 15 `.anm` files eagerly at startup (`SH2-181`).
    pub fn ensure_james_anm_path(&mut self, rel_path: &'static str) -> Option<&AnimationFile> {
        if rel_path == "chr/james/p_james.anm" {
            return self.character.as_ref().map(|c| &c.anm);
        }
        if !self.james_anm_cache.contains_key(rel_path) {
            let loaded = self
                .character
                .as_ref()
                .and_then(|c| load_anm_file(rel_path, c.model.bone_count, &c.model.parents));
            self.james_anm_cache.insert(rel_path, loaded);
        }
        self.james_anm_cache
            .get(rel_path)
            .and_then(|opt| opt.as_ref())
    }

    /// Ensures James's gameplay `.mdl` matches `stage_id` (`hll_jms.mdl` vs `lll_jms.mdl` in
    /// strict Vanilla PS2 mode per `SLUS_202.28` `CharaDataLoadStage` `0x00235fe0` and `sh2pc.exe`
    /// `FUN_00494ec0` `0x00494ec0` `_stage+0x28`, `SH2-223`).
    pub(crate) fn sync_james_stage_gameplay_model(&mut self, stage_id: u16) {
        let strict_vanilla = self
            .menu_ctrl
            .options_menu
            .original_config
            .detect_enhanced_preset()
            == sh2_core::config::EnhancedPreset::Ps2Authentic;
        let desired_path =
            sh2_core::animation::stage_james_gameplay_model_path(stage_id, strict_vanilla);
        let already_loaded = self
            .character
            .as_ref()
            .and_then(|c| c.texture_source.as_ref())
            .is_some_and(|src| src.mdl_rel_path.eq_ignore_ascii_case(desired_path));
        if already_loaded {
            return;
        }
        let quality = self.target_texture_quality();
        if let Some(loaded) = crate::assets::load_character_asset(
            &self.render_ctx,
            "James Sunderland",
            &[
                desired_path,
                "data/chr/jms/hll_jms.mdl",
                "data/chr/jms/lll_jms.mdl",
            ],
            &["data/chr/jms/jms_basic1.anm"],
            quality,
        ) {
            self.character = Some(loaded);
            self.james_anm_cache.clear();
        }
    }

    /// Lazy-loads a *Born from a Wish* Maria weapon `.anm` (`data/chr2/mar/xmar_wp{none,colt,knif}.anm`)
    /// into [`Self::james_anm_cache`] using Maria's loaded skeleton.
    pub fn ensure_maria_anm_path(&mut self, rel_path: &'static str) -> Option<&AnimationFile> {
        if !self.james_anm_cache.contains_key(rel_path) {
            let loaded = self
                .maria
                .as_ref()
                .and_then(|c| load_anm_file(rel_path, c.model.bone_count, &c.model.parents));
            self.james_anm_cache.insert(rel_path, loaded);
        }
        self.james_anm_cache
            .get(rel_path)
            .and_then(|opt| opt.as_ref())
    }

    /// Lazy-loads James's or Maria's equipped weapon `.mdl` (`data/chr/wp/wp_*.mdl` or
    /// `data/chr2/wp/{wp_colt,wp_chinanife}.mdl`) into [`Self::weapon_assets`] (`SH2-216`, `SH2-252`).
    pub fn ensure_james_weapon_asset_mut(
        &mut self,
        weapon: sh2_core::combat::WeaponGrip,
    ) -> Option<&mut CharacterAsset> {
        let spec = sh2_core::animation::player_weapon_asset_spec(weapon)?;
        if !self.weapon_assets.contains_key(&weapon) {
            let loaded = crate::assets::load_character_asset(
                &self.render_ctx,
                spec.weapon_mdl_rel_path,
                &[spec.weapon_mdl_rel_path],
                &[],
                self.loaded_texture_quality,
            );
            self.weapon_assets.insert(weapon, loaded);
        }
        self.weapon_assets.get_mut(&weapon).and_then(Option::as_mut)
    }

    /// Returns an immutable reference to a loaded James weapon `.mdl` if resident (`SH2-216`).
    pub fn james_weapon_asset(
        &self,
        weapon: sh2_core::combat::WeaponGrip,
    ) -> Option<&CharacterAsset> {
        self.weapon_assets.get(&weapon).and_then(Option::as_ref)
    }

    /// Lazy-loads a James stage `.anm` entry from a [`JamesAnmSource`] (`dev-tools`).
    #[cfg(feature = "dev-tools")]
    pub fn ensure_james_anm(&mut self, src: JamesAnmSource) -> Option<&AnimationFile> {
        self.ensure_james_anm_path(src.rel_path())
    }

    /// Returns an immutable reference to a loaded creature asset by its Bestiary ID (`1..=9`).
    pub fn enemy_asset(&self, creature_id: u32) -> Option<&CharacterAsset> {
        let slot = EnemyAssetSlot::from_creature_id(creature_id)?;
        self.enemy_assets.get(slot)
    }

    /// Ensures the creature asset for Bestiary ID (`1..=9`) is lazy-loaded at the active
    /// texture quality tier and returns a mutable reference (`SH2-181`).
    #[cfg(feature = "dev-tools")]
    pub fn ensure_enemy_asset_mut(&mut self, creature_id: u32) -> Option<&mut CharacterAsset> {
        let slot = EnemyAssetSlot::from_creature_id(creature_id)?;
        self.enemy_assets
            .ensure_loaded(&self.render_ctx, slot, self.loaded_texture_quality)
    }

    /// Returns an immutable reference to a loaded creature asset by [`EnemySpecies`] (`0x200..=0x20b`).
    pub fn enemy_asset_for_species(
        &self,
        species: sh2_core::ai::creatures::EnemySpecies,
        is_dark_nurse: bool,
    ) -> Option<&CharacterAsset> {
        let slot = EnemyAssetSlot::from_species(species, is_dark_nurse)?;
        self.enemy_assets.get(slot)
    }

    /// Ensures the creature asset for [`EnemySpecies`] (`0x200..=0x20b`) is lazy-loaded at the
    /// active texture quality tier and returns a mutable reference (`SH2-181`).
    pub fn ensure_enemy_asset_for_species_mut(
        &mut self,
        species: sh2_core::ai::creatures::EnemySpecies,
        is_dark_nurse: bool,
    ) -> Option<&mut CharacterAsset> {
        let slot = EnemyAssetSlot::from_species(species, is_dark_nurse)?;
        self.enemy_assets
            .ensure_loaded(&self.render_ctx, slot, self.loaded_texture_quality)
    }
}
