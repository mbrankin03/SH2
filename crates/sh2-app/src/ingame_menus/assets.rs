//! Lazy retail texture and `.mes` asset loaders for [`super::InGameMenuState`].

use crate::state::AppState;
use sh2_assets::formats::mes::load_localized_mes_table;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_ui::map::{map_spec, CHIZU_CURSOR_TEX_PATH};
use sh2_ui::memo::DEFAULT_MEMO_BACKDROP_TEX;

fn mod_aware_loader(state: &AppState) -> TextureLoader {
    let resolver = AssetPathResolver::resolve();
    TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref())
        .with_mod_vfs(std::sync::Arc::clone(&state.menu_ctrl.mod_vfs))
}

fn quality_flags(state: &AppState) -> (bool, bool) {
    let q = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .texture_quality;
    (
        q != sh2_core::config::WorldTextureQuality::OriginalPs2,
        q.uses_4k_albedo(),
    )
}

pub(crate) fn ensure_map_sheet_loaded(state: &mut AppState, map_id: u8) {
    let Some(spec) = map_spec(map_id) else {
        return;
    };
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let loader = mod_aware_loader(state);

    if !state
        .ingame_menus
        .cached_map_sheet
        .as_ref()
        .is_some_and(|(id, _, _, _)| *id == map_id)
    {
        if let Ok(tex) = loader.load_texture_for_quality(spec.base_tex_path, prefer_sh2ee, apply_4k)
        {
            state.ingame_menus.cached_map_sheet = Some((map_id, tex.width, tex.height, tex.rgba));
        }
    }
    if !state
        .ingame_menus
        .cached_map_marks
        .as_ref()
        .is_some_and(|(id, _, _, _)| *id == map_id)
    {
        if let Ok(tex) = loader.load_texture_for_quality(spec.mark_tex_path, prefer_sh2ee, apply_4k)
        {
            state.ingame_menus.cached_map_marks = Some((map_id, tex.width, tex.height, tex.rgba));
        }
    }
    if state.ingame_menus.cached_map_cursor.is_none() {
        if let Ok(tex) =
            loader.load_texture_for_quality(CHIZU_CURSOR_TEX_PATH, prefer_sh2ee, apply_4k)
        {
            state.ingame_menus.cached_map_cursor = Some((tex.width, tex.height, tex.rgba));
        }
    }
}

pub(crate) fn ensure_memo_assets_loaded(
    state: &mut AppState,
    backdrop_path: &'static str,
    layer_path: Option<&'static str>,
) {
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let language = state.menu_ctrl.committed_config().game.language;
    let resolver = AssetPathResolver::resolve();
    if state.ingame_menus.memo_mes_lang != Some(language) {
        state.ingame_menus.memo_mes_lang = Some(language);
        let fallback_root =
            std::path::PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
        let roots = [resolver.game_root.as_path(), fallback_root.as_path()];
        state.ingame_menus.memo_messages = load_localized_mes_table(
            &roots,
            "etc/message/memo_x_msg_e.mes",
            language.code(),
            prefer_sh2ee,
        )
        .or_else(|| {
            load_localized_mes_table(
                &roots,
                "etc/message/memo_msg_e.mes",
                language.code(),
                prefer_sh2ee,
            )
        });
    }
    let loader = mod_aware_loader(state);
    if !state
        .ingame_menus
        .cached_memo_backdrop
        .as_ref()
        .is_some_and(|(p, _, _, _)| *p == backdrop_path)
    {
        if let Ok(tex) = loader
            .load_texture_for_quality(backdrop_path, prefer_sh2ee, apply_4k)
            .or_else(|_| {
                loader.load_texture_for_quality(DEFAULT_MEMO_BACKDROP_TEX, prefer_sh2ee, apply_4k)
            })
        {
            state.ingame_menus.cached_memo_backdrop =
                Some((backdrop_path, tex.width, tex.height, tex.rgba));
        }
    }
    match layer_path {
        Some(lp) => {
            if !state
                .ingame_menus
                .cached_memo_layer
                .as_ref()
                .is_some_and(|(p, _, _, _)| *p == lp)
            {
                if let Ok(tex) = loader.load_texture_for_quality(lp, prefer_sh2ee, apply_4k) {
                    state.ingame_menus.cached_memo_layer =
                        Some((lp, tex.width, tex.height, tex.rgba));
                }
            }
        }
        None => {
            state.ingame_menus.cached_memo_layer = None;
        }
    }
}

/// Lazily loads `etc/message/item_x_msg_<lang>.mes` (falling back to `item_msg_<lang>.mes`)
/// for the active [`sh2_core::config::GameLanguage`] and binds it to `InventoryScreen` (`SH2-263`).
pub(crate) fn ensure_item_messages_loaded(state: &mut AppState) {
    let language = state.menu_ctrl.committed_config().game.language;
    if state.ingame_menus.item_mes_lang == Some(language)
        && state.ingame_menus.inventory.localized_messages.is_some()
    {
        return;
    }
    state.ingame_menus.item_mes_lang = Some(language);
    let (prefer_sh2ee, _) = quality_flags(state);
    let resolver = AssetPathResolver::resolve();
    let fallback_root =
        std::path::PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    let roots = [resolver.game_root.as_path(), fallback_root.as_path()];
    let table = load_localized_mes_table(
        &roots,
        "etc/message/item_x_msg_e.mes",
        language.code(),
        prefer_sh2ee,
    )
    .or_else(|| {
        load_localized_mes_table(
            &roots,
            "etc/message/item_msg_e.mes",
            language.code(),
            prefer_sh2ee,
        )
    })
    .map(std::sync::Arc::new);
    state.ingame_menus.item_messages = table.clone();
    state.ingame_menus.inventory.localized_messages = table;
}

/// Lazily loads `pic/etc/itemmenu2.tex` (honoring active `WorldTextureQuality`)
/// for the 1:1 PS2 `TgsItemPitureDraw` item carousel.
pub(crate) fn ensure_item_atlas_loaded(state: &mut AppState) {
    if state.ingame_menus.item_atlas_loaded {
        return;
    }
    state.ingame_menus.item_atlas_loaded = true;
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let loader = mod_aware_loader(state);
    if let Ok(tex) =
        loader.load_texture_for_quality("pic/etc/itemmenu2.tex", prefer_sh2ee, apply_4k)
    {
        tracing::info!(
            "Loaded authentic itemmenu2.tex sprite atlas ({}x{}).",
            tex.width,
            tex.height
        );
        state.ingame_menus.cached_item_atlas = Some((tex.width, tex.height, tex.rgba));
    }
}

/// Lazily loads the close-up 2D inspection still (`meta.inspect_texture_path`, or retail PC
/// `data/pic/item/x_coin*_ura.tex` back-side texture when `coin_side == 1` per `sh2pc_00460000.c:4874-4876`).
pub(crate) fn ensure_examine_tex_loaded(state: &mut AppState, item_id: u8, coin_side: u8) {
    if state
        .ingame_menus
        .cached_examine_tex
        .as_ref()
        .is_some_and(|(id, side, _, _, _)| *id == item_id && *side == coin_side)
    {
        return;
    }
    let back_coin_path = if coin_side == 1 {
        match item_id {
            0x32 => Some("pic/item/x_coinsnake_ura.tex"),
            0x33 => Some("pic/item/x_coinelder_ura.tex"),
            0x34 => Some("pic/item/x_coinprisoner_ura.tex"),
            _ => None,
        }
    } else {
        None
    };
    let Some(tex_path) = back_coin_path
        .or_else(|| sh2_core::item_metadata(item_id).and_then(|m| m.inspect_texture_path))
    else {
        return;
    };
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let loader = mod_aware_loader(state);
    if let Ok(cut) = loader.load_cutaway_texture_for_quality(tex_path, prefer_sh2ee, apply_4k) {
        state.ingame_menus.cached_examine_backdrop_gpu = None;
        state.ingame_menus.cached_examine_tex = Some((
            item_id,
            coin_side,
            cut.texture.width,
            cut.texture.height,
            cut.texture.rgba,
        ));
    }
}

/// Lazily loads `pic/etc/gameover1.tex` for `GameoverMain` (`0x001c4c70` / `0x00497ad0`).
pub(crate) fn ensure_gameover_tex_loaded(state: &mut AppState) {
    if state.ingame_menus.gameover_tex_loaded {
        return;
    }
    state.ingame_menus.gameover_tex_loaded = true;
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let loader = mod_aware_loader(state);
    if let Ok(tex) =
        loader.load_texture_for_quality(sh2_ui::GAMEOVER_TEX_PATH, prefer_sh2ee, apply_4k)
    {
        state.ingame_menus.cached_gameover_tex = Some((tex.width, tex.height, tex.rgba));
    }
}

/// Lazily loads `pic/etc/RedCrossIcon.png` (`sh2pc.exe` `0x004f6380`).
pub(crate) fn ensure_red_cross_tex_loaded(state: &mut AppState) {
    if state.ingame_menus.red_cross_tex_loaded {
        return;
    }
    state.ingame_menus.red_cross_tex_loaded = true;
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let loader = mod_aware_loader(state);
    if let Ok(tex) =
        loader.load_texture_for_quality(sh2_ui::RED_CROSS_ICON_PATH, prefer_sh2ee, apply_4k)
    {
        state.ingame_menus.cached_red_cross_tex = Some((tex.width, tex.height, tex.rgba));
    }
}

/// Lazily loads `pic/etc/carsol.tex` (`SLUS_202.28` `0x003a1c20`, `sh2pc.exe` `0x0068ffc4`)
/// for interactive puzzle & elevator cutaway pointers (`SH2-350`), reusing `cached_map_cursor`.
pub(crate) fn ensure_carsol_tex_loaded(state: &mut AppState) {
    if state.ingame_menus.cached_map_cursor.is_some() {
        return;
    }
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let loader = mod_aware_loader(state);
    if let Ok(tex) = loader.load_texture_for_quality(CHIZU_CURSOR_TEX_PATH, prefer_sh2ee, apply_4k)
    {
        state.ingame_menus.cached_map_cursor = Some((tex.width, tex.height, tex.rgba));
    }
}

/// Lazily loads `menu/mc/savebg.tbn2` (Main) or `menu/mc/savebg2.tbn2` (Born from a Wish, `0x0044b3e0`).
pub(crate) fn ensure_savebg_loaded(
    state: &mut AppState,
    scenario: sh2_core::scenario::ScenarioKind,
) {
    if state.ingame_menus.savebg_tex_loaded == Some(scenario) {
        return;
    }
    state.ingame_menus.savebg_tex_loaded = Some(scenario);
    let path = match scenario {
        sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven => sh2_ui::SAVEBG_TBN2_PATH,
        sh2_core::scenario::ScenarioKind::BornFromAWish => sh2_ui::SAVEBG2_TBN2_PATH,
    };
    let (prefer_sh2ee, apply_4k) = quality_flags(state);
    let loader = mod_aware_loader(state);
    if let Ok(tex) = loader.load_texture_for_quality(path, prefer_sh2ee, apply_4k) {
        state.ingame_menus.cached_savebg_tex = Some((tex.width, tex.height, tex.rgba));
    }
}
