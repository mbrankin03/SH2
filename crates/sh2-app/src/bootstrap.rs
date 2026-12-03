//! Application initialization and asset bootstrap for `AppState` (`bootstrap_app_state`).

use std::sync::Arc;
use std::time::Instant;
use wgpu::util::DeviceExt;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

#[cfg(feature = "dev-tools")]
use crate::assets::load_viewer_entry_asset;
use crate::assets::{
    find_cld_file_for_room, find_map_file_for_room_for_quality, load_character_asset,
    room_cam_id_for_test_room, EnemyAssetCache,
};
use crate::cli::CliArgs;
use crate::rooms;
#[cfg(feature = "dev-tools")]
use crate::rooms::fmv_room::open_viewer_fmv_session;
use crate::state::{ActiveMapSource, AppState};
use sh2_app::gamepad::GilrsGamepadPoller;
use sh2_app::AppMenuController;
use sh2_assets::formats::TextureLoader;
use sh2_audio::{AudioEngine, BgmManager, MenuAudioBank};
use sh2_core::{ControlScheme, ScenarioKind, SimulationCore};
#[cfg(feature = "dev-tools")]
use sh2_debug::{FmvViewerState, GrappleViewerState, ModelViewerState};
use sh2_renderer::{FmvVideoPipeline, RenderContext, RendererConfig, SurfaceBlitter};
use sh2_ui::menu::TestRoomKind;
#[cfg(feature = "dev-tools")]
use sh2_ui::menu::TitlePhase;
use sh2_ui::{ButtonSpriteSheet, TextRasterizer};

/// Initializes the Vulkan window surface, `RenderContext`, audio engine, character skeletons,
/// bestiary models, and UI pipelines into a ready-to-run [`AppState`].
pub(crate) fn bootstrap_app_state(event_loop: &ActiveEventLoop, cli: &CliArgs) -> AppState {
    let startup_config = sh2_core::config::AppConfig::load_from_file("config.json");
    let mut window_attributes = Window::default_attributes()
        .with_title("Silent Hill 2 Open Port - Interactive Character & Skeletal Animation")
        .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0))
        .with_visible(true);
    if matches!(
        startup_config.video.display_mode,
        sh2_core::config::WindowDisplayMode::BorderlessFullscreen
            | sh2_core::config::WindowDisplayMode::ExclusiveFullscreen
    ) {
        window_attributes =
            window_attributes.with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
    }

    let window = Arc::new(event_loop.create_window(window_attributes).unwrap());
    let size = window.inner_size();

    // Use Vulkan instance explicitly for desktop Linux Wayland
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });

    // Create surface safely bound to the window
    let surface = instance
        .create_surface(Arc::clone(&window))
        .expect("Failed to create window surface");

    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
    }))
    .expect("Failed to find suitable Vulkan GPU adapter compatible with window surface");

    let adapter_features = adapter.features();
    let mut required_features = wgpu::Features::empty();
    if adapter_features.contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
        required_features |= wgpu::Features::TEXTURE_COMPRESSION_BC;
    }
    if adapter_features.contains(wgpu::Features::TEXTURE_COMPRESSION_ASTC) {
        required_features |= wgpu::Features::TEXTURE_COMPRESSION_ASTC;
    }

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("SH2 Render Device"),
            required_features,
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to acquire Vulkan logical device");

    let device = Arc::new(device);
    let queue = Arc::new(queue);

    let surface_caps = surface.get_capabilities(&adapter);
    let surface_format = surface_caps
        .formats
        .iter()
        .copied()
        .find(|f| f.is_srgb())
        .unwrap_or(surface_caps.formats[0]);

    let surface_usage = if surface_caps.usages.contains(wgpu::TextureUsages::COPY_SRC) {
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC
    } else {
        wgpu::TextureUsages::RENDER_ATTACHMENT
    };
    let surface_config = wgpu::SurfaceConfiguration {
        usage: surface_usage,
        format: surface_format,
        width: size.width.max(1),
        height: size.height.max(1),
        present_mode: crate::menu_events::present_mode_for_vsync(startup_config.video.vsync),
        alpha_mode: surface_caps.alpha_modes[0],
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };
    surface.configure(&device, &surface_config);

    let render_config = RendererConfig {
        width: size.width.max(1),
        height: size.height.max(1),
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    };

    let mut render_ctx = RenderContext::from_device(
        instance,
        adapter,
        Arc::clone(&device),
        Arc::clone(&queue),
        render_config,
    );

    let initial_room = cli
        .initial_test_room
        .unwrap_or(TestRoomKind::ObservationDeck);
    let initial_tex_quality = startup_config.video.texture_quality;
    let (map_file, player_pos, player_yaw, fog_uniforms) =
        find_map_file_for_room_for_quality(initial_room, initial_tex_quality);

    // Upload ONLY the active `WorldTextureQuality` tier instead of triple-parsing `.map`s and
    // keeping Vanilla + SH2:EE + 4K all resident in VRAM simultaneously (`SH2-181`).
    let map_assets = crate::assets::MapTierAssets::from_map_for_quality(
        &render_ctx,
        map_file,
        initial_tex_quality,
    );
    let gpu_map = map_assets.gpu_map;
    let map_texture_bind_groups = map_assets.texture_bind_groups;
    let blitter = SurfaceBlitter::new(&device, surface_format);
    let blit_bind_group = blitter.create_bind_group(&device, &render_ctx.ldr_output_view);

    // Load James Sunderland retail gameplay model (`SLUS_202.28` `CharaDataLoadStage` `0x00235fe0`,
    // `Event/chara_data_load.c:203-210`: 41-bone `hll_jms.mdl` when `_stage+0x28 == 1`, `lll_jms.mdl`
    // otherwise; cutscene-only 71-bone `hhh_jms.mdl` is never used in gameplay and lacks the
    // `pose_index 3..=13` weapon-grip hand submeshes required by `PlayerCheckModelParts` `0x001098d0`,
    // `SH2-223`). Stage-specific `james_anm_cache` `.anm` files are lazy-loaded on demand (`SH2-181`).
    let character = load_character_asset(
        &render_ctx,
        "James Sunderland",
        &["data/chr/jms/hll_jms.mdl", "data/chr/jms/lll_jms.mdl"],
        &["data/chr/jms/jms_basic1.anm"],
        initial_tex_quality,
    );
    let james_anm_cache = std::collections::HashMap::new();

    // Load Maria character model & animations at the single active texture tier.
    let maria = load_character_asset(
        &render_ctx,
        "Maria",
        &["data/chr/mar/lll_mar.mdl", "data/chr/mar/hhh_mar.mdl"],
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
        sim_core.transition_to_room(room_id, player_pos, player_yaw, true);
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

    // Preload authentic 2D UI / Title screen textures (with active mods/ overlay) honoring `startup_config.video.texture_quality` (`SH2-142`)
    let boot_resolver = sh2_assets::AssetPathResolver::resolve();
    let boot_config_path = ["config.json", "../config.json", "../../config.json"]
        .iter()
        .find(|p| std::path::Path::new(p).exists())
        .unwrap_or(&"config.json");
    let boot_cfg = sh2_core::config::AppConfig::load_from_file(boot_config_path);
    let boot_mods = sh2_assets::discover_mods(
        &boot_resolver.resolve_mods_dir(),
        &boot_cfg.mods.as_discovery_tuples(),
    );
    let boot_mod_vfs = std::sync::Arc::new(sh2_assets::ModVfs::from_packages(
        &boot_mods,
        boot_resolver.sh2e_dir.clone(),
        boot_resolver.data_dir.clone(),
    ));
    let tex_loader = TextureLoader::new(
        "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data",
        Some("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/sh2e"),
    )
    .with_mod_vfs(boot_mod_vfs);
    let startup_prefer_sh2ee =
        startup_config.video.texture_quality != sh2_core::config::WorldTextureQuality::OriginalPs2;
    let startup_apply_4k = startup_config.video.texture_quality.uses_4k_albedo();

    // Upload authentic retail PS2/PC fog noise texture (`data/pic/effect/fog.tex` or 4K override) if present (`SH2-32`)
    if let Ok(fog_tex) = tex_loader.load_texture_for_quality(
        "pic/effect/fog.tex",
        startup_prefer_sh2ee,
        startup_apply_4k,
    ) {
        render_ctx.upload_fog_noise_texture(
            &fog_tex.rgba,
            fog_tex.width as u32,
            fog_tex.height as u32,
        );
        tracing::info!(
            "Uploaded fog.tex ({}x{}) to volumetric fog & particle pipelines.",
            fog_tex.width,
            fog_tex.height
        );
    }

    // Upload authentic retail PS2/PC Effect2 dust atlas (`data/pic/effect/playable0.tbn2` or 4K override) (`SH2-98`)
    if let Ok(dust_tex) = tex_loader.load_texture_for_quality(
        "pic/effect/playable0.tbn2",
        startup_prefer_sh2ee,
        startup_apply_4k,
    ) {
        render_ctx.upload_dust_texture(
            &dust_tex.rgba,
            dust_tex.width as u32,
            dust_tex.height as u32,
        );
        tracing::info!(
            "Uploaded playable0.tbn2 ({}x{}) to airborne dust mote pipeline.",
            dust_tex.width,
            dust_tex.height
        );
    }

    // Upload authentic retail PS2/PC Effect2 blood atlas (`data/pic/effect/bloodtex0.tbn2` or `sh2e` override) (`SH2-79`)
    if let Ok(blood_tex) = tex_loader.load_blood_texture(startup_prefer_sh2ee, startup_apply_4k) {
        render_ctx.upload_blood_texture(
            &blood_tex.rgba,
            blood_tex.width as u32,
            blood_tex.height as u32,
        );
        tracing::info!(
            "Uploaded bloodtex0.tbn2 ({}x{}) to Effect2 blood pipeline.",
            blood_tex.width,
            blood_tex.height
        );
    }

    // Upload authentic retail `data/pic/effect/poison.tbn2` (fallback `data/etc/effect/poison.tbn2`,
    // `sh2pc.exe` `0x00690d0c` / `0x00692f74`, `enEfctSetPoisonTex` `0x0014f400`) to the Lying Figure
    // acid-spit / Hyper Spray billboard mist pipeline (`SH2-220`).
    let poison_tex_res = tex_loader
        .load_texture_for_quality(
            "pic/effect/poison.tbn2",
            startup_prefer_sh2ee,
            startup_apply_4k,
        )
        .or_else(|_| {
            tex_loader.load_texture_for_quality(
                "etc/effect/poison.tbn2",
                startup_prefer_sh2ee,
                startup_apply_4k,
            )
        });
    match poison_tex_res {
        Ok(poison_tex) => {
            render_ctx.upload_spray_mist_texture(
                &poison_tex.rgba,
                poison_tex.width as u32,
                poison_tex.height as u32,
            );
            tracing::info!(
                "Uploaded poison.tbn2 ({}x{}) to SprayMistPipeline.",
                poison_tex.width,
                poison_tex.height
            );
        }
        Err(err) => {
            tracing::warn!(
                "Failed to load retail poison.tbn2 for SprayMistPipeline (using fallback): {}",
                err
            );
        }
    }

    // Upload authentic retail `data/pic/effect/glas03.tbn2` (`512x512`) to Billboard FX Glass slot (`SH2-119`)
    if let Ok(glas_tex) = tex_loader.load_texture_for_quality(
        "pic/effect/glas03.tbn2",
        startup_prefer_sh2ee,
        startup_apply_4k,
    ) {
        render_ctx.upload_billboard_fx_texture(
            sh2_renderer::effects::FxTextureSlot::Glass,
            &glas_tex.rgba,
            glas_tex.width as u32,
            glas_tex.height as u32,
        );
        tracing::info!(
            "Uploaded glas03.tbn2 ({}x{}) to Billboard FX Glass slot.",
            glas_tex.width,
            glas_tex.height
        );
    }

    // Upload authentic retail `data/pic/effect/lens_flare.tbn2` (`128x128`) to Lens Flare pipeline (`SH2-119`)
    if let Ok(flare_tex) = tex_loader.load_texture_for_quality(
        "pic/effect/lens_flare.tbn2",
        startup_prefer_sh2ee,
        startup_apply_4k,
    ) {
        render_ctx.upload_lens_flare_texture(
            &flare_tex.rgba,
            flare_tex.width as u32,
            flare_tex.height as u32,
        );
        tracing::info!(
            "Uploaded lens_flare.tbn2 ({}x{}) to Lens Flare pipeline.",
            flare_tex.width,
            flare_tex.height
        );
    }

    let initial_uniforms = [1.0f32, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0];
    let menu_uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Menu Blit Uniform Buffer"),
        contents: bytemuck::cast_slice(&initial_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let title_bg_uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Title Background Uniform Buffer"),
        contents: bytemuck::cast_slice(&initial_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let dim_scrim_uniform_buffers = std::array::from_fn(|i| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(if i == 0 {
                "Fullscreen Dim Scrim Uniform Buffer 0"
            } else {
                "Fullscreen Dim Scrim Uniform Buffer 1"
            }),
            contents: bytemuck::cast_slice(&initial_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        })
    });
    let dim_scrim_texture = device.create_texture_with_data(
        &queue,
        &wgpu::TextureDescriptor {
            label: Some("Fullscreen Dim Scrim 1x1 Black Texture"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &[0u8, 0, 0, 255],
    );
    let dim_scrim_view = dim_scrim_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let dim_scrim_bind_groups = std::array::from_fn(|i| {
        blitter.create_bind_group_with_uniform_buffer(
            &device,
            &dim_scrim_view,
            &dim_scrim_uniform_buffers[i],
        )
    });

    let splash_konami_bg = tex_loader
        .load_texture_for_quality(
            "pic/etc/konami2048x2048.tex",
            startup_prefer_sh2ee,
            startup_apply_4k,
        )
        .or_else(|_| {
            tex_loader.load_texture_for_quality(
                "pic/etc/start00.tex",
                startup_prefer_sh2ee,
                startup_apply_4k,
            )
        })
        .ok()
        .map(|t| {
            render_ctx.create_blitter_bind_group(
                &blitter,
                t.width as u32,
                t.height as u32,
                &t.rgba,
                &menu_uniform_buffer,
                Some("Konami Splash Texture"),
            )
        });

    let load_boot_logo = |path: &str, label: &str| {
        tex_loader
            .load_texture_for_quality(path, startup_prefer_sh2ee, startup_apply_4k)
            .ok()
            .map(|t| {
                render_ctx.create_blitter_bind_group(
                    &blitter,
                    t.width as u32,
                    t.height as u32,
                    &t.rgba,
                    &menu_uniform_buffer,
                    Some(label),
                )
            })
    };
    let boot_logo_bgs = [
        load_boot_logo(
            sh2_ui::menu::BootLogoKind::CesaWarning.asset_path(),
            "CESA Warning Texture",
        ),
        load_boot_logo(
            sh2_ui::menu::BootLogoKind::SceWarning.asset_path(),
            "SCE Warning Texture",
        ),
        load_boot_logo(
            sh2_ui::menu::BootLogoKind::KonamiLogo.asset_path(),
            "Konami Boot Logo Texture",
        )
        .or_else(|| splash_konami_bg.clone()),
        load_boot_logo(
            sh2_ui::menu::BootLogoKind::SplashLogo.asset_path(),
            "Splash Logo Texture",
        ),
    ];

    let splash_title_bg = tex_loader
        .load_texture("pic/etc/start00.tex")
        .ok()
        .map(|t| {
            render_ctx.create_blitter_bind_group(
                &blitter,
                t.width as u32,
                t.height as u32,
                &t.rgba,
                &title_bg_uniform_buffer,
                Some("Title Background Texture"),
            )
        });

    // Dynamic UI overlay texture and text rasterizer for Authentic Menus & HUD
    let text_w = 1280u32;
    let text_h = 720u32;
    let menu_rasterizer = TextRasterizer::new(text_w as usize, text_h as usize);

    let menu_text_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Menu Text Overlay Texture"),
        size: wgpu::Extent3d {
            width: text_w,
            height: text_h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // 2D UI rasterizer buffers are sRGB-encoded; upload as Rgba8UnormSrgb to match sRGB swapchain.
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let menu_text_view = menu_text_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let menu_text_bind_group = blitter.create_bind_group_with_uniform_buffer(
        &device,
        &menu_text_view,
        &menu_uniform_buffer,
    );

    // Dedicated exact 4:3 (`1920x1440`) software rasterizer & texture for authentic PS2 UI screens
    // (Title, Difficulty, Pause, Options, Loading, Inventory) so `AtlasFont` glyphs and `.tex`
    // sprites stay 4K-sharp with 1:1 square pixels and zero horizontal squish when blitted into
    // `ps2_ui_canvas_rect` on any monitor aspect ratio (16:9, 16:10, 21:9, 32:9, 4K, resized).
    let inv_w = 1920u32;
    let inv_h = 1440u32;
    let inventory_rasterizer = TextRasterizer::new(inv_w as usize, inv_h as usize);
    let inventory_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Inventory 4:3 Overlay Texture"),
        size: wgpu::Extent3d {
            width: inv_w,
            height: inv_h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // 2D UI rasterizer buffers are sRGB-encoded; upload as Rgba8UnormSrgb to match sRGB swapchain.
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let inventory_view = inventory_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let inventory_bind_group = blitter.create_bind_group_with_uniform_buffer(
        &device,
        &inventory_view,
        &menu_uniform_buffer,
    );

    // Preload authentic 1:1 button sprite atlas from start01e.tex / start01.tex and Original PS2 title background
    // from the 4K AI Texture Pack (`mods/sh2_4k_textures/ps2/etc/start00.dds`, falling back to `sh2e/ps2/etc/start00.tex`)
    // only when `WorldTextureQuality::Ai4kMaster` is active (strict 1:1 Vanilla PS2 toggleability).
    let use_4k_title_pack = startup_config.video.texture_quality.uses_4k_albedo();
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let ps2_etc_dir = resolver.game_root.join("sh2e/ps2");
    let ps2_tex_loader = sh2_assets::TextureLoader::new(&ps2_etc_dir, None::<&std::path::Path>);
    let splash_title_bg_original = if use_4k_title_pack {
        tex_loader
            .load_4k_named_override("ps2", "etc/start00")
            .or_else(|| ps2_tex_loader.load_texture("etc/start00.tex").ok())
    } else {
        ps2_tex_loader.load_texture("etc/start00.tex").ok()
    }
    .map(|t| {
        render_ctx.create_blitter_bind_group(
            &blitter,
            t.width as u32,
            t.height as u32,
            &t.rgba,
            &title_bg_uniform_buffer,
            Some("Original PS2 Title Background Texture"),
        )
    });
    let mut button_sprites = tex_loader
        .load_texture("pic/etc/start01e.tex")
        .or_else(|_| tex_loader.load_texture("pic/etc/start01.tex"))
        .ok()
        .map(|t| ButtonSpriteSheet::new(t.width, t.height, t.rgba));
    let orig_s1 = if use_4k_title_pack {
        tex_loader
            .load_4k_named_override("ps2", "etc/start01")
            .or_else(|| ps2_tex_loader.load_texture("etc/start01.tex").ok())
    } else {
        ps2_tex_loader.load_texture("etc/start01.tex").ok()
    };
    if let (Some(ref mut sheet), Some(orig_s1)) = (&mut button_sprites, orig_s1) {
        sheet.set_original_title_logo(orig_s1.width, orig_s1.height, orig_s1.rgba);
    }

    let data_dir = resolver.data_dir.clone();
    let ee_dir = resolver.sh2e_dir.clone();
    let detected_audio_packs =
        sh2_core::AudioPackDetectionStatus::detect_from_root(&resolver.game_root);
    tracing::info!(
        "[Audio Pack Detection] {} (SH2:EE Lossless: {}, PS2 Original: {}, SH2:EE Extra: {})",
        detected_audio_packs.status_label(),
        detected_audio_packs.sh2ee_lossless_present,
        detected_audio_packs.ps2_original_present,
        detected_audio_packs.sh2ee_extra_present
    );

    let host_devices = AudioEngine::enumerate_output_devices();
    let config_candidates = ["config.json", "../config.json"];
    let chosen_config_path = config_candidates
        .iter()
        .find(|p| std::path::Path::new(p).exists())
        .unwrap_or(&"config.json");
    let mut menu_ctrl =
        AppMenuController::new_with_audio_packs(chosen_config_path, detected_audio_packs);
    tracing::info!(
        "Save directory resolved to {:?} (config: {:?})",
        menu_ctrl.save_dir,
        menu_ctrl.config_path
    );
    menu_ctrl
        .options_menu
        .set_audio_devices(host_devices.clone());
    sim_core.apply_control_options(&menu_ctrl.options_menu.original_config.controls);
    sim_core.modern_camera.reset_to_player(
        sim_core.scenario.character,
        sim_core.scenario.player_position,
        sim_core.scenario.player_yaw,
        &sim_core.camera.curr_snapshot,
    );

    let initial_audio_pack = menu_ctrl.resolved_audio_pack_source();
    let audio_bank = Some(MenuAudioBank::load_from_dirs_for_source(
        &data_dir,
        ee_dir.as_deref(),
        initial_audio_pack,
    ));

    let audio_cfg = &menu_ctrl.options_menu.original_config.audio;
    let target_audio_device = audio_cfg.selected_output_device.clone();

    let audio_engine = match AudioEngine::new_with_device(target_audio_device.as_deref()) {
        Ok(mut engine) => {
            engine.set_master_volume(audio_cfg.master_volume);
            engine.set_bgm_volume(audio_cfg.bgm_volume);
            engine.set_sfx_volume(audio_cfg.sfx_volume);
            engine.set_voice_volume(audio_cfg.dialogue_volume);
            engine.set_spatial_audio_mode(audio_cfg.spatial_audio_mode);
            engine.set_acoustic_occlusion_enabled(audio_cfg.enable_acoustic_occlusion);
            engine.set_dynamic_room_acoustics_enabled(audio_cfg.enable_dynamic_room_acoustics);
            tracing::info!(
                "Audio engine successfully initialized with Kira runtime (Device: {:?}, Spatial: {:?}, Occlusion: {}).",
                target_audio_device.as_deref().unwrap_or("Default"),
                audio_cfg.spatial_audio_mode,
                audio_cfg.enable_acoustic_occlusion,
            );
            Some(engine)
        }
        Err(e) => {
            tracing::warn!("Audio device initialization warning: {:?}", e);
            None
        }
    };

    tracing::info!(
        "Simulation, Character Models, and Renderer initialized successfully on Vulkan!"
    );
    tracing::info!(
        "Controls: WASD: Move | Shift: Run | V/R3: Camera Mode (PS2 Rail / OTS / FPS) | X/L3: OTS Shoulder | Mouse/IJKL: Look | Q: Quick Turn | F: Flashlight | C: James/Maria"
    );

    #[cfg(feature = "dev-tools")]
    {
        if let Some(room) = cli.initial_test_room {
            menu_ctrl.title_sm.selected_test_room = room;
            if let Some(idx) = TestRoomKind::ALL.iter().position(|r| *r == room) {
                menu_ctrl.title_sm.test_room_index = idx;
            }
        }
        if cli.initial_test_room.is_some() || cli.initial_fog_debug {
            // Immediate boot into the requested test room if specified via CLI
            menu_ctrl.in_game_active = true;
            menu_ctrl.title_sm.phase = TitlePhase::TransitionToGame;
            menu_ctrl.title_sm.fade_alpha = 0.0;
            menu_ctrl.title_sm.is_fading_in = false;
            menu_ctrl.title_sm.is_fading_out = false;
        }
    }
    #[cfg(not(feature = "dev-tools"))]
    if cli.initial_test_room.is_some() || cli.initial_fog_debug {
        tracing::warn!(
            "CLI test-room flag ignored in shipping build (compile with `--features dev-tools` to enable dev rooms); booting to Title Screen."
        );
    }

    #[cfg(feature = "dev-tools")]
    let (model_viewer, viewer_asset, loaded_viewer_model_idx, loaded_viewer_anm_idx) = {
        let mut model_viewer = ModelViewerState::new();
        if let Some(ref model_query) = cli.initial_viewer_model {
            if model_viewer.select_by_name(model_query) {
                tracing::info!(
                    "Model Viewer selected initial model from CLI: '{}' -> {}",
                    model_query,
                    model_viewer.current_entry().display_name
                );
            } else {
                tracing::warn!(
                    "Model Viewer could not match '{}' in Bestiary catalog; defaulting to '{}'",
                    model_query,
                    model_viewer.current_entry().display_name
                );
            }
        }

        let viewer_asset = if initial_room == TestRoomKind::ModelAndTextureViewer {
            let asset = load_viewer_entry_asset(
                &render_ctx,
                model_viewer.current_entry(),
                model_viewer.selected_anm_index,
                initial_tex_quality,
            );
            if let Some(ref a) = asset {
                model_viewer.set_total_frames(a.anm.frames.len());
            }
            asset
        } else {
            None
        };
        let loaded_viewer_model_idx = model_viewer.selected_model_index;
        let loaded_viewer_anm_idx = model_viewer.selected_anm_index;
        (
            model_viewer,
            viewer_asset,
            loaded_viewer_model_idx,
            loaded_viewer_anm_idx,
        )
    };

    let fmv_pipeline = FmvVideoPipeline::new(&device, RenderContext::OUTPUT_FORMAT);
    let initial_fps_cap = menu_ctrl.options_menu.original_config.video.framerate_cap;
    let resolved_fmv_source = rooms::fmv_player::FmvPlaybackSource::from_config(
        menu_ctrl.options_menu.original_config.video.fmv_source,
        resolver.has_4k_vsr_fmv_pack(),
    );
    #[allow(unused_mut)]
    let mut fmv_playback = rooms::fmv_player::FmvPlaybackState {
        video_source: resolved_fmv_source,
        enable_restored_cut_audio: menu_ctrl
            .options_menu
            .original_config
            .audio
            .enable_restored_cut_audio,
        ..Default::default()
    };

    #[cfg(feature = "dev-tools")]
    let (fmv_viewer, fmv_session, loaded_fmv_movie_idx, loaded_fmv_source, audio_engine) = {
        let mut fmv_viewer = FmvViewerState::new();
        fmv_viewer.enable_restored_cut_audio = fmv_playback.enable_restored_cut_audio;
        if let Some(ref movie_query) = cli.initial_fmv_movie {
            if fmv_viewer.select_by_name(movie_query) {
                tracing::info!(
                    "FMV Viewer selected initial movie from CLI: '{}' -> {}",
                    movie_query,
                    fmv_viewer.current_entry().display_name
                );
            } else {
                tracing::warn!(
                    "FMV Viewer could not match '{}' in FMV catalog; defaulting to '{}'",
                    movie_query,
                    fmv_viewer.current_entry().display_name
                );
            }
        }
        fmv_viewer.video_source = resolved_fmv_source.to_debug_source();
        fmv_viewer.prefer_hd_source = !matches!(
            resolved_fmv_source,
            rooms::fmv_player::FmvPlaybackSource::VanillaPc
        );
        let mut audio_engine = audio_engine;
        let current_fmv_entry = fmv_viewer.current_entry();
        let source_pref = fmv_viewer.video_source;
        let fmv_session = if initial_room == TestRoomKind::FmvCutsceneViewer {
            open_viewer_fmv_session(
                &device,
                &queue,
                &fmv_pipeline,
                &mut audio_engine,
                &mut fmv_viewer,
                &mut fmv_playback,
                current_fmv_entry,
                source_pref,
                initial_audio_pack,
            )
        } else {
            None
        };
        let loaded_fmv_movie_idx = fmv_viewer.selected_movie_index;
        let loaded_fmv_source = fmv_viewer.video_source;
        (
            fmv_viewer,
            fmv_session,
            loaded_fmv_movie_idx,
            loaded_fmv_source,
            audio_engine,
        )
    };
    #[cfg(not(feature = "dev-tools"))]
    let fmv_session = None;

    let mut bgm_manager = BgmManager::new(&resolver.game_root, initial_audio_pack);
    bgm_manager.event_flags.enable_restored_cut_audio = menu_ctrl
        .options_menu
        .original_config
        .audio
        .enable_restored_cut_audio;

    let configured_tex_quality = menu_ctrl.options_menu.draft_config.video.texture_quality;
    #[cfg(feature = "dev-tools")]
    let initial_playtest_overlay = menu_ctrl
        .options_menu
        .original_config
        .debug
        .show_playtest_overlay;
    #[cfg(feature = "dev-tools")]
    let initial_dev_console = menu_ctrl
        .options_menu
        .original_config
        .debug
        .enable_dev_console
        || cli.enable_dev_console;
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let outdoor_tile_pool = sh2_renderer::GpuOutdoorTilePool::with_roots(
        resolver.data_dir.clone(),
        resolver.sh2e_dir.clone(),
        initial_tex_quality,
        render_ctx.supports_bc_compression(),
    );
    let mut state = AppState {
        window,
        surface,
        surface_config,
        render_ctx,
        blitter,
        blit_bind_group,
        splash_konami_bg,
        splash_title_bg,
        splash_title_bg_original,
        boot_logo_bgs,
        menu_uniform_buffer,
        title_bg_uniform_buffer,
        dim_scrim_uniform_buffers,
        dim_scrim_bind_groups,
        dim_scrim_slot: 0,
        menu_text_texture,
        menu_text_bind_group,
        inventory_rasterizer,
        inventory_texture,
        inventory_bind_group,
        inventory_overlay_fingerprint: None,
        menu_rasterizer,
        menu_overlay_fingerprint: None,
        button_sprites,
        audio_bank,
        audio_engine,
        bgm_manager,
        se_pool: sh2_audio::SePoolManager::with_retail_change_list(),
        standalone_stage_audio: sh2_core::campaign::StageAudioCoordinator::new(),
        standalone_horror_triggers: sh2_core::events::horror_triggers::StageEventDispatcher::new(),
        standalone_stage_rng: sh2_core::events::Sh2Rng::new(0x2001_0924),
        bgm_stage_override: None,
        #[cfg(feature = "dev-tools")]
        audio_debug: rooms::audio_room::AudioDebugState::default(),
        #[cfg(feature = "dev-tools")]
        surface_sfx_room: rooms::surface_sfx_room::SurfaceSfxRoomState::default(),
        #[cfg(feature = "dev-tools")]
        inventory_room: rooms::inventory_room::InventoryDebugRoomState::default(),
        #[cfg(feature = "dev-tools")]
        puzzle_cutaway_room: rooms::puzzle_cutaway_room::PuzzleCutawayRoomState::default(),
        #[cfg(feature = "dev-tools")]
        horror_triggers_room: rooms::horror_triggers_room::HorrorTriggersRoomState::default(),
        #[cfg(feature = "dev-tools")]
        story_progression_room: rooms::story_progression_room::StoryProgressionRoomState::default(),
        #[cfg(feature = "dev-tools")]
        loading_screen_test: rooms::loading_screen_room::LoadingScreenTestState::default(),
        sim_core,
        gamepad: GilrsGamepadPoller::new(),
        frame_gamepad_snapshot: None,
        gpu_map,
        map_texture_bind_groups,
        outdoor_tile_pool,
        active_map_source: ActiveMapSource::TestRoom(initial_room),
        loaded_texture_quality: initial_tex_quality,
        async_loader: crate::async_loader::AsyncLoadCoordinator::default(),
        character,
        maria,
        james_anm_cache,
        weapon_assets: std::collections::HashMap::new(),
        last_combat_anim_key: None,
        last_combat_anim_frame: 0.0,
        upper_body_animation: sh2_core::animation::CharacterAnimationController::default(),
        upper_body_split_active: false,
        upper_frame_scratch_a: sh2_assets::formats::anm::AnimationFrame { bones: Vec::new() },
        upper_frame_scratch_b: sh2_assets::formats::anm::AnimationFrame { bones: Vec::new() },
        active_maria: false,
        active_test_room: initial_room,
        active_launch_target: sh2_ui::menu::LaunchTarget::TestRoom(initial_room),
        campaign_orchestrator: None,
        campaign_loaded_room: None,
        campaign_pending_input: sh2_core::campaign::CampaignTickInput::default(),
        campaign_messages: Default::default(),
        campaign_npcs: crate::rooms::campaign_room::npcs::CampaignNpcAssetCache::new(),
        campaign_stage_props: crate::rooms::campaign_room::props::CampaignStagePropCache::new(),
        campaign_pickups: crate::rooms::campaign_room::pickups::CampaignPickupCache::new(),
        fog_uniforms,
        fog_particles: sh2_core::fog::FogParticleVolume::new(
            sh2_core::fog::PS2_DEFAULT_FOG_PARTICLE_COUNT,
            sh2_core::fog::PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM,
            sh2_core::fog::PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM,
        ),
        cached_stage_fcl: None,
        fog_particle_scratch: Vec::with_capacity(sh2_renderer::fog::MAX_GPU_FOG_PARTICLES),
        screen_fog_state: sh2_renderer::fog::ScreenFogState::default(),
        last_screen_fog_cam: glam::Vec3::ZERO,
        fog_blow_system: sh2_renderer::fog::FogBlowSystem::new(),
        dust_system: sh2_core::lighting::DustSystem::new(),
        dust_particle_scratch: Vec::with_capacity(sh2_renderer::effects::MAX_GPU_DUST_PARTICLES),
        dust_spotlight: sh2_core::lighting::DustSpotlightParams::default(),
        blood_system: sh2_core::effects::BloodEffectSystem::new(),
        rain_system: sh2_core::effects::RainDropSystem::default(),
        glass_system: sh2_core::effects::GlassBreakSystem::default(),
        fx_rng: sh2_core::effects::FxRng::new(0x5348_3201),
        rain_segment_scratch: Vec::with_capacity(sh2_renderer::effects::MAX_GPU_RAIN_SEGMENTS),
        gpu_rain_scratch: Vec::with_capacity(sh2_renderer::effects::MAX_GPU_RAIN_SEGMENTS),
        glass_quad_scratch: Vec::with_capacity(sh2_core::effects::BROKEN_GLASS_PARTICLE_COUNT),
        lens_flare_scratch: Vec::with_capacity(sh2_core::lighting::LENS_FLARE_4LAYER_QUAD_COUNT),
        gpu_lens_flare_scratch: Vec::with_capacity(
            sh2_core::lighting::LENS_FLARE_4LAYER_QUAD_COUNT,
        ),
        forest_water_sim: sh2_core::effects::ForestPondWaterSim::new(),
        blood_item_scratch: Vec::with_capacity(sh2_renderer::effects::MAX_GPU_BLOOD_QUADS),
        blood_quad_scratch: Vec::with_capacity(sh2_renderer::effects::MAX_GPU_BLOOD_QUADS),
        jms_spot_man: sh2_renderer::light::JmsSpotManager::new(),
        char_light_pool: sh2_renderer::light::CharacterLightPool::new(),
        last_fog_time: 0.0,
        last_fog_blow_tick: 0,
        fog_event_clock_accum_secs: 0.0,
        last_dust_tick: 0,
        last_blood_tick: 0,
        last_forest_water_tick: 0,
        menu_ctrl,
        ingame_menus: crate::ingame_menus::InGameMenuState::default(),
        campaign_credits_seq: None,
        combat_arena,
        enemy_assets,
        key_ready_held: false,
        key_attack_pressed: false,
        key_attack_held: false,
        key_guard_pressed: false,
        combat_enemy_idx: 0,
        struggle_button_press_count: 0,
        #[cfg(feature = "dev-tools")]
        model_viewer,
        #[cfg(feature = "dev-tools")]
        grapple_viewer: GrappleViewerState::new(),
        #[cfg(feature = "dev-tools")]
        viewer_asset,
        #[cfg(feature = "dev-tools")]
        loaded_viewer_model_idx,
        #[cfg(feature = "dev-tools")]
        loaded_viewer_anm_idx,
        fmv_pipeline,
        fmv_playback,
        #[cfg(feature = "dev-tools")]
        fmv_viewer,
        fmv_session,
        #[cfg(feature = "dev-tools")]
        loaded_fmv_movie_idx,
        #[cfg(feature = "dev-tools")]
        loaded_fmv_source,
        drama_demo_session: None,
        selected_drama_demo_idx: 0,
        mouse_left_pressed: false,
        mouse_right_pressed: false,
        last_cursor_pos: None,
        key_forward: false,
        key_backward: false,
        key_left: false,
        key_right: false,
        key_run_held: false,
        key_look_up: false,
        key_look_down: false,
        key_look_left: false,
        key_look_right: false,
        key_zoom_in: false,
        key_zoom_out: false,
        key_pan_up: false,
        key_pan_down: false,
        window_focused: true,
        cursor_grabbed_for_camera: false,
        last_cursor_visible: None,
        native_cutaway_surface: None,
        cutaway_cache: rooms::cutaway_cache::CutawayLruCache::default(),
        last_menu_state_log: String::new(),
        last_menu_revision: u64::MAX,
        active_audio_device: target_audio_device,
        loading_screen: None,
        debug_collision_overlay: false,
        debug_camera_hud: true,
        #[cfg(feature = "dev-tools")]
        playtest_overlay: sh2_debug::PlaytestOverlayState::new(initial_playtest_overlay),
        #[cfg(feature = "dev-tools")]
        playtest_overlay_surface: None,
        #[cfg(feature = "dev-tools")]
        dev_console: sh2_debug::DevConsoleState::new(initial_dev_console),
        #[cfg(feature = "dev-tools")]
        cli_force_dev_console: cli.enable_dev_console,
        #[cfg(feature = "dev-tools")]
        dev_console_surface: None,
        #[cfg(feature = "dev-tools")]
        active_fog_telemetry: crate::playtest_hud::ActiveFogTelemetry::default(),
        #[cfg(feature = "dev-tools")]
        frame_phase_telemetry: crate::playtest_hud::FramePhaseTelemetry::default(),
        #[cfg(feature = "dev-tools")]
        bug_reporter: sh2_debug::BugReporterModalState::new(),
        #[cfg(feature = "dev-tools")]
        bug_reporter_hud: crate::bug_reporter_hud::BugReporterHudState::default(),
        skin_matrices_scratch: Vec::with_capacity(128),
        mirror_skin_matrices_scratch: Vec::with_capacity(128),
        look_candidates_scratch: Vec::with_capacity(16),
        last_map_geo_vis_key: None,
        frame_encoder: None,
        frame_pacer: sh2_core::FramePacer::new(initial_fps_cap),
        last_frame: Instant::now(),
        frame_counter: 0,
        sim_time: 0.0,
        cockroach_swarm: sh2_core::CockroachSwarmState::default(),
        dog_room_levers: sh2_core::DogRoomLeversState::default(),
        sh2ee_ty3_glb: None,
        sh2ee_mon_glb: None,
    };
    state.apply_texture_quality(configured_tex_quality);
    #[cfg(feature = "dev-tools")]
    {
        if let Some(ref cp_query) = cli.initial_checkpoint {
            crate::dev_console_hud::execute_dev_command(
                &mut state,
                sh2_debug::DevCommand::Checkpoint(cp_query.clone()),
            );
        } else if let Some(stage_id) = cli.initial_stage_id {
            crate::dev_console_hud::execute_dev_command(
                &mut state,
                sh2_debug::DevCommand::WarpStage {
                    stage_id,
                    pos_override: None,
                },
            );
        }
    }
    state
}
