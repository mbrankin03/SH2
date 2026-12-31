//! Initial room map, protagonist models, simulation state, and startup FX texture bootstrap.

use std::sync::Arc;

use crate::assets::{
    find_cld_file_for_room, find_map_file_for_room_for_quality_with_fixes, load_character_asset,
    room_cam_id_for_test_room, CharacterAsset, EnemyAssetCache,
};
use sh2_assets::formats::TextureLoader;
use sh2_core::{ControlScheme, ScenarioKind, SimulationCore};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::{GpuMap, RenderContext};
use sh2_ui::menu::TestRoomKind;

use super::ui_and_fx::upload_startup_fx_textures;

pub(super) struct InitialSceneBootstrap {
    pub(super) gpu_map: Arc<GpuMap>,
    pub(super) map_texture_bind_groups: Vec<Arc<wgpu::BindGroup>>,
    pub(super) static_contact_bvh: Option<sh2_core::presentation::StaticMapContactBvh>,
    pub(super) character: Option<CharacterAsset>,
    pub(super) maria: Option<CharacterAsset>,
    pub(super) james_anm_cache:
        std::collections::HashMap<&'static str, Option<sh2_assets::formats::anm::AnimationFile>>,
    pub(super) enemy_assets: EnemyAssetCache,
    pub(super) combat_arena: sh2_core::combat::CombatArena,
    pub(super) sim_core: SimulationCore,
    pub(super) fog_uniforms: FogUniforms,
    pub(super) tex_loader: TextureLoader,
}

pub(super) fn init_initial_scene_and_fx(
    render_ctx: &mut RenderContext,
    boot_resolver: &sh2_assets::AssetPathResolver,
    boot_sh2ee_installed: bool,
    startup_config: &sh2_core::config::AppConfig,
    initial_room: TestRoomKind,
) -> InitialSceneBootstrap {
    let initial_tex_quality = startup_config.video.texture_quality;
    let initial_sh2ee_world_fixes = startup_config.game.enable_sh2ee_world_fixes;
    let (map_file, player_pos, player_yaw, fog_uniforms) =
        find_map_file_for_room_for_quality_with_fixes(
            initial_room,
            initial_tex_quality,
            initial_sh2ee_world_fixes,
        );

    // Upload ONLY the active `WorldTextureQuality` tier instead of triple-parsing `.map`s and
    // keeping Vanilla + SH2:EE + 4K all resident in VRAM simultaneously (`SH2-181`).
    let build_contact_bvh = crate::state::contact_bvh::is_indoor_test_room(initial_room)
        && sh2_core::presentation::needs_static_contact_bvh(&startup_config.game);
    let static_contact_bvh =
        build_contact_bvh.then(|| sh2_core::presentation::StaticMapContactBvh::from_map(&map_file));
    let map_assets = crate::assets::MapTierAssets::from_map_for_quality(
        render_ctx,
        map_file,
        initial_tex_quality,
    );
    let gpu_map = map_assets.gpu_map;
    let map_texture_bind_groups = map_assets.texture_bind_groups;

    // Load James Sunderland retail gameplay model (`SLUS_202.28` `CharaDataLoadStage` `0x00235fe0`,
    // `Event/chara_data_load.c:203-210`: 41-bone `hll_jms.mdl` when `_stage+0x28 == 1`, `lll_jms.mdl`
    // otherwise; cutscene-only 71-bone `hhh_jms.mdl` is never used in gameplay and lacks the
    // `pose_index 3..=13` weapon-grip hand submeshes required by `PlayerCheckModelParts` `0x001098d0`,
    // `SH2-223`). Stage-specific `james_anm_cache` `.anm` files are lazy-loaded on demand (`SH2-181`).
    let character = load_character_asset(
        render_ctx,
        "James Sunderland",
        &["data/chr/jms/hll_jms.mdl", "data/chr/jms/lll_jms.mdl"],
        &["data/chr/jms/jms_basic1.anm"],
        initial_tex_quality,
    );
    let james_anm_cache = std::collections::HashMap::new();

    // Load playable Maria gameplay model (`data/chr2/mar/lxx_mar.mdl` `0x10e` — matches gameplay
    // skeleton bone count of `xmar_wp{none,colt,knif}.anm`, whereas 73-bone `hhh_mar.mdl` `0x106`
    // is the cutscene model) & base unarmed `.anm` (`data/chr2/mar/xmar_wpnone.anm`).
    let maria = load_character_asset(
        render_ctx,
        "Maria",
        &[
            "data/chr2/mar/lxx_mar.mdl",
            "data/chr/mar/lll_mar.mdl",
            "data/chr2/mar/hhh_mar.mdl",
            "data/chr/mar/hhh_mar.mdl",
        ],
        &["data/chr2/mar/xmar_wpnone.anm", "data/chr/mar/lll_mar.anm"],
        initial_tex_quality,
    );

    // Enemy models/animations are lazy-loaded on demand when a room/manifest spawns them and
    // evicted on stage transitions (`SH2-181`).
    let enemy_assets = EnemyAssetCache::new();

    let mut combat_arena = sh2_core::combat::CombatArena::new();
    // Only pre-equip the Wooden Plank inside the CombatArena test room; Campaign starts unarmed.
    combat_arena.player.weapon = if initial_room == TestRoomKind::CombatArena {
        combat_arena.player.hyper_spray_color = sh2_core::combat::HyperSprayColor::Green;
        sh2_core::combat::WeaponGrip::WoodenPlank
    } else {
        sh2_core::combat::WeaponGrip::None
    };

    let mut sim_core = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim_core.collision = find_cld_file_for_room(initial_room);
    sim_core.input.set_control_scheme(ControlScheme::Tank);
    if initial_room == TestRoomKind::CombatArena {
        crate::rooms::combat_arena::populate_combat_arena_inventory(
            &mut sim_core.scenario.inventory_mgr,
        );
        sim_core.scenario.sync_legacy_views();
    }
    if initial_room != TestRoomKind::RestroomStart {
        sim_core.scenario.acquire_flashlight(true);
    }
    if let Some(room_id) = room_cam_id_for_test_room(initial_room) {
        sim_core.transition_to_room(room_id, player_pos, player_yaw, false);
    } else {
        sim_core.camera.set_cam_file(None);
        sim_core.snap_player_transform(player_pos, player_yaw);
        sim_core.reset_cameras_to_player(
            sim_core.scenario.player_position,
            sim_core.scenario.player_yaw,
        );
    }

    // Atmospheric Silent Hill lighting & fog (calibrated for current room)
    render_ctx.update_fog(&fog_uniforms);

    // Preload authentic 2D UI / Title screen textures (with active mods/ overlay) honoring `startup_config.video.texture_quality` (`SH2-142`, `SH2-256`)
    let boot_mods = sh2_assets::discover_mods(
        &boot_resolver.resolve_mods_dir(),
        &startup_config.mods.as_discovery_tuples(),
    );
    let boot_sh2e_dir = if boot_sh2ee_installed {
        boot_resolver.sh2e_dir.clone()
    } else {
        None
    };
    let boot_sh2ee_enabled = startup_config.sh2ee_effectively_enabled(boot_sh2ee_installed);
    let boot_mod_vfs = Arc::new(
        sh2_assets::ModVfs::from_packages(
            &boot_mods,
            boot_sh2e_dir.clone(),
            boot_resolver.data_dir.clone(),
        )
        .with_sh2ee_enabled(boot_sh2ee_enabled),
    );
    let tex_loader = TextureLoader::new(&boot_resolver.data_dir, boot_sh2e_dir.as_deref())
        .with_mod_vfs(boot_mod_vfs);
    let startup_prefer_sh2ee = boot_sh2ee_installed
        && startup_config.video.texture_quality
            != sh2_core::config::WorldTextureQuality::OriginalPs2;
    let startup_apply_4k = startup_config.video.texture_quality.uses_4k_albedo();

    upload_startup_fx_textures(
        render_ctx,
        &tex_loader,
        startup_prefer_sh2ee,
        startup_apply_4k,
    );

    InitialSceneBootstrap {
        gpu_map,
        map_texture_bind_groups,
        static_contact_bvh,
        character,
        maria,
        james_anm_cache,
        enemy_assets,
        combat_arena,
        sim_core,
        fog_uniforms,
        tex_loader,
    }
}
