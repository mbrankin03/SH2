//! Startup Effect2/fog texture uploads and 2D UI overlay/splash GPU resource initialization.

use std::sync::Arc;
use wgpu::util::DeviceExt;

use sh2_assets::formats::TextureLoader;
use sh2_renderer::{RenderContext, SurfaceBlitter};
use sh2_ui::{ButtonSpriteSheet, TextRasterizer};

pub(super) struct UiOverlayResources {
    pub(super) splash_konami_bg: Option<Arc<wgpu::BindGroup>>,
    pub(super) splash_title_bg: Option<Arc<wgpu::BindGroup>>,
    pub(super) splash_title_bg_original: Option<Arc<wgpu::BindGroup>>,
    pub(super) boot_logo_bgs: [Option<Arc<wgpu::BindGroup>>; 4],
    pub(super) menu_uniform_buffer: wgpu::Buffer,
    pub(super) title_bg_uniform_buffer: wgpu::Buffer,
    pub(super) dim_scrim_uniform_buffers: [wgpu::Buffer; 2],
    pub(super) dim_scrim_bind_groups: [wgpu::BindGroup; 2],
    pub(super) menu_text_texture: wgpu::Texture,
    pub(super) menu_text_bind_group: wgpu::BindGroup,
    pub(super) inventory_rasterizer: TextRasterizer,
    pub(super) inventory_texture: wgpu::Texture,
    pub(super) inventory_bind_group: wgpu::BindGroup,
    pub(super) menu_rasterizer: TextRasterizer,
    pub(super) button_sprites: Option<ButtonSpriteSheet>,
}

pub(super) fn upload_startup_fx_textures(
    render_ctx: &mut RenderContext,
    tex_loader: &TextureLoader,
    startup_prefer_sh2ee: bool,
    startup_apply_4k: bool,
) {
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
        // Same 8x8 retail atlas (`EFCTSetAlphaEnvironment` `0x0013d710`, `_TextureInfomeation_Table[0]`)
        // powers `Effect/ef_stage.c` GunFire & GunSmoke (`SH2-268`) and `ef_smoke.c`.
        render_ctx.upload_billboard_fx_texture(
            sh2_renderer::effects::GUN_FX_TEXTURE_SLOT,
            &dust_tex.rgba,
            dust_tex.width as u32,
            dust_tex.height as u32,
        );
        tracing::info!(
            "Uploaded playable0.tbn2 ({}x{}) to dust mote & stage GunFire/GunSmoke FX pipelines.",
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

    // Upload authentic retail `data/pic/effect/fly1.tbn2` (fallback `data/etc/effect/fly1.tbn2`,
    // `enEfctSetInsectTex` `SLUS_202.28 0x0014fa30`) to Billboard FX Insect slot (`SH2-102`).
    let fly_tex_res = tex_loader
        .load_texture_for_quality(
            "pic/effect/fly1.tbn2",
            startup_prefer_sh2ee,
            startup_apply_4k,
        )
        .or_else(|_| {
            tex_loader.load_texture_for_quality(
                "etc/effect/fly1.tbn2",
                startup_prefer_sh2ee,
                startup_apply_4k,
            )
        });
    match fly_tex_res {
        Ok(fly_tex) => {
            render_ctx.upload_billboard_fx_texture(
                sh2_renderer::effects::FxTextureSlot::Insect,
                &fly_tex.rgba,
                fly_tex.width as u32,
                fly_tex.height as u32,
            );
            tracing::info!(
                "Uploaded fly1.tbn2 ({}x{}) to Billboard FX Insect slot.",
                fly_tex.width,
                fly_tex.height
            );
        }
        Err(err) => {
            tracing::warn!("Failed to load retail fly1.tbn2 for Insect billboards: {err}");
        }
    }

    // Upload retail Fire, WaterPool, WaterSplash, Spark, and Boatmask `.tbn2` sheets (`SH2-283`).
    super::vfx_textures::upload_vfx_sheets_and_boatmask(
        render_ctx,
        tex_loader,
        startup_prefer_sh2ee,
        startup_apply_4k,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn init_ui_overlay_resources(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    render_ctx: &RenderContext,
    blitter: &SurfaceBlitter,
    tex_loader: &TextureLoader,
    startup_config: &sh2_core::config::AppConfig,
    resolver: &sh2_assets::AssetPathResolver,
    swapchain_size: (u32, u32),
) -> UiOverlayResources {
    sh2_ui::AtlasFont::shared(Some(&resolver.game_root))
        .set_renderer(startup_config.video.font_renderer);
    let startup_prefer_sh2ee =
        startup_config.video.texture_quality != sh2_core::config::WorldTextureQuality::OriginalPs2;
    let startup_apply_4k = startup_config.video.texture_quality.uses_4k_albedo();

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
        queue,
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
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &[0u8, 0, 0, 255],
    );
    let dim_scrim_view = dim_scrim_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let dim_scrim_bind_groups = std::array::from_fn(|i| {
        blitter.create_bind_group_with_uniform_buffer(
            device,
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
                blitter,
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
                    blitter,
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
                blitter,
                t.width as u32,
                t.height as u32,
                &t.rgba,
                &title_bg_uniform_buffer,
                Some("Title Background Texture"),
            )
        });

    // Dynamic native-resolution UI overlay textures and software text rasterizers (`SH2-124`, `SH2-510`).
    let ((text_w, text_h), (inv_w, inv_h)) = crate::state::compute_ui_overlay_sizes(
        swapchain_size.0,
        swapchain_size.1,
        startup_config.video.handheld_low_ram_mode,
    );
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
        texture_binding_view_dimension: None,
    });
    let menu_text_view = menu_text_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let menu_text_bind_group = blitter.create_bind_group_with_uniform_buffer(
        device,
        &menu_text_view,
        &menu_uniform_buffer,
    );

    // Dedicated exact 4:3 native-height software rasterizer & texture for authentic PS2 UI screens
    // (Title, Difficulty, Pause, Options, Loading, Inventory) so `AtlasFont` glyphs and `.tex`
    // sprites stay 4K-sharp with 1:1 square pixels and zero horizontal squish when blitted into
    // `ps2_ui_canvas_rect` on any monitor aspect ratio (16:9, 16:10, 21:9, 32:9, 4K, resized).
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
        texture_binding_view_dimension: None,
    });
    let inventory_view = inventory_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let inventory_bind_group = blitter.create_bind_group_with_uniform_buffer(
        device,
        &inventory_view,
        &menu_uniform_buffer,
    );

    // Preload authentic 1:1 button sprite atlas from start01e.tex / start01.tex and Original PS2 title background
    // from the 4K AI Texture Pack (`mods/sh2_4k_textures/ps2/etc/start00.dds`, falling back to `sh2e/ps2/etc/start00.tex`)
    // only when `WorldTextureQuality::Ai4kMaster` is active (strict 1:1 Vanilla PS2 toggleability).
    let use_4k_title_pack = startup_config.video.texture_quality.uses_4k_albedo();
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
            blitter,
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

    UiOverlayResources {
        splash_konami_bg,
        splash_title_bg,
        splash_title_bg_original,
        boot_logo_bgs,
        menu_uniform_buffer,
        title_bg_uniform_buffer,
        dim_scrim_uniform_buffers,
        dim_scrim_bind_groups,
        menu_text_texture,
        menu_text_bind_group,
        inventory_rasterizer,
        inventory_texture,
        inventory_bind_group,
        menu_rasterizer,
        button_sprites,
    }
}
