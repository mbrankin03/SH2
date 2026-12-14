use std::path::{Path, PathBuf};

use super::AssetPathResolver;

impl AssetPathResolver {
    /// Resolves a room camera trigger volume file (`.cam`) from a room identifier (`"er01"`, `"ob01"`,
    /// `"rr21"`, `"ap01"`, `"ma61"`) or relative path (`"bg/er/er01.cam"`, `"bg2/ma/ma61.cam"`),
    /// prioritizing SH2:EE overrides (`sh2e/bg/<area>/<room>.cam` or `sh2e/bg2/<area>/<room>.cam`)
    /// when `prefer_sh2ee` is `true` before falling back to vanilla retail `data/bg/...` (`SH2-50`).
    ///
    /// Returns `(resolved_path, source_kind, canonical_room_id, canonical_rel_path)`.
    pub fn resolve_cam_file(
        &self,
        room_or_rel_path: &str,
        prefer_sh2ee: bool,
    ) -> Option<(PathBuf, crate::formats::cam::CamSourceKind, String, String)> {
        let (room_id, rel_path) =
            crate::formats::cam::normalize_room_cam_rel_path(room_or_rel_path)?;
        let (resolved_path, is_sh2ee) =
            crate::formats::texture::resolve_path_with_preference_in_dirs(
                &self.data_dir,
                self.sh2e_dir.as_deref(),
                Path::new(&rel_path),
                prefer_sh2ee,
            )?;
        let source = if is_sh2ee {
            crate::formats::cam::CamSourceKind::Sh2eeOverride
        } else {
            crate::formats::cam::CamSourceKind::VanillaRetail
        };
        Some((resolved_path, source, room_id, rel_path))
    }

    /// Resolves and parses ONLY the requested single `.cam` trigger volume file (`room_or_rel_path`)
    /// without implicitly appending `<area>GB.cam`.
    ///
    /// Used by `Ps2CameraController`'s multi-slot `OutdoorCamBank` (`SH2-184`), which keeps
    /// `<area>GB.cam` resident in Slot 0 (`SLUS_202.28` `loadBgCAM_ReplaceG` `0x00271d20` /
    /// `sh2pc.exe` `FUN_005132c0` `0x005132c0`) separately from active per-tile `.cam` slots
    /// (`loadBgCAM_Replace` `0x00271e10`).
    pub fn load_single_cam_file(
        &self,
        room_or_rel_path: &str,
        prefer_sh2ee: bool,
    ) -> Result<Option<crate::formats::cam::ResolvedCamAsset>, crate::error::AssetError> {
        let Some((resolved_path, source, room_id, relative_path)) =
            self.resolve_cam_file(room_or_rel_path, prefer_sh2ee)
        else {
            return Ok(None);
        };

        let (resolved_path, source, cam_file) =
            self.read_and_parse_cam_with_fallback(&resolved_path, source, &relative_path)?;

        Ok(Some(crate::formats::cam::ResolvedCamAsset {
            room_id,
            relative_path,
            resolved_path,
            source,
            cam_file,
        }))
    }

    /// Reads and parses a `.cam` file, logging a structured `tracing::warn!` and falling back
    /// cleanly to retail `data/` if an SH2:EE override in `sh2e/` is malformed or unreadable (`SH2-302`).
    fn read_and_parse_cam_with_fallback(
        &self,
        resolved_path: &Path,
        source: crate::formats::cam::CamSourceKind,
        relative_path: &str,
    ) -> Result<
        (
            PathBuf,
            crate::formats::cam::CamSourceKind,
            crate::formats::cam::CamFile,
        ),
        crate::error::AssetError,
    > {
        let primary = std::fs::read(resolved_path)
            .map_err(crate::error::AssetError::from)
            .and_then(|bytes| crate::formats::cam::parse_cam(&bytes));
        match primary {
            Ok(cam_file) => Ok((resolved_path.to_path_buf(), source, cam_file)),
            Err(err) if source == crate::formats::cam::CamSourceKind::Sh2eeOverride => {
                tracing::warn!(
                    path = %resolved_path.display(),
                    error = %err,
                    "SH2:EE .cam override is corrupt or unsupported; falling back to retail data/"
                );
                if let Some((vanilla_path, vanilla_src, _, _)) =
                    self.resolve_cam_file(relative_path, false)
                {
                    let bytes = std::fs::read(&vanilla_path)?;
                    let cam_file = crate::formats::cam::parse_cam(&bytes)?;
                    return Ok((vanilla_path, vanilla_src, cam_file));
                }
                Err(err)
            }
            Err(err) => Err(err),
        }
    }

    /// Resolves and parses the `.cam` trigger volume file for `room_or_rel_path`, prioritizing
    /// SH2:EE widescreen/high-framerate overrides (`sh2e/bg/...` / `sh2e/bg2/...`) when
    /// `prefer_sh2ee` is `true` before falling back to vanilla retail (`data/bg/...` / `data/bg2/...`).
    ///
    /// For town outdoor rooms (`ca*`, `cb*`, `cc*`, `cd*`), if the area's global `*GB.cam` file is
    /// present on disk, its supplementary road records are automatically appended after the room's
    /// primary records (`SH2-50`).
    pub fn load_cam_for_room(
        &self,
        room_or_rel_path: &str,
        prefer_sh2ee: bool,
    ) -> Result<Option<crate::formats::cam::ResolvedCamAsset>, crate::error::AssetError> {
        let Some((resolved_path, source, room_id, relative_path)) =
            self.resolve_cam_file(room_or_rel_path, prefer_sh2ee)
        else {
            return Ok(None);
        };

        let (resolved_path, source, mut cam_file) =
            self.read_and_parse_cam_with_fallback(&resolved_path, source, &relative_path)?;

        // If this is an outdoor town room (ca/cb/cc/cd), append global area `<area>GB.cam` fallback records if present
        if let Some(gb_rel) = crate::formats::cam::global_area_cam_rel_path(&room_id) {
            if let Some((gb_path, gb_src, _, _)) = self.resolve_cam_file(&gb_rel, prefer_sh2ee) {
                if gb_path != resolved_path {
                    if let Ok((_, _, gb_cam)) =
                        self.read_and_parse_cam_with_fallback(&gb_path, gb_src, &gb_rel)
                    {
                        cam_file.extend_records(gb_cam);
                    }
                }
            }
        }

        Ok(Some(crate::formats::cam::ResolvedCamAsset {
            room_id,
            relative_path,
            resolved_path,
            source,
            cam_file,
        }))
    }
}
