//! SH2:EE external installation detection, `d3d8.ini` preference parsing, and
//! detection-gated movie resolution (`SH2-256`).
//!
//! All Silent Hill 2: Enhanced Edition (`sh2e/`) assets and fixes are strictly opt-in and
//! gated on detecting the user's own external `sh2e/` installation so vanilla players run
//! strict 1:1 PS2/PC parity by default and users who want SH2:EE features are directed to
//! download the official pack from <https://enhanced.townofsilenthill.com/SH2/>.

use std::path::{Path, PathBuf};

use super::AssetPathResolver;

/// Official Silent Hill 2: Enhanced Edition project URL displayed in attribution and
/// detection-gated UI notices.
pub const SH2EE_PROJECT_URL: &str = "https://enhanced.townofsilenthill.com/SH2/";

/// Origin of a resolved `.bik` movie file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovieResolutionSource {
    /// User-supplied Silent Hill 2: Enhanced Edition override (`sh2e/movie/<name>`).
    Sh2eeOverride,
    /// Vanilla retail PC movie (`data/movie/<name>`).
    VanillaRetail,
}

/// Filesystem detection summary for a user-supplied Silent Hill 2: Enhanced Edition
/// (`sh2e/`) installation alongside the retail `data/` directory (`SH2-256`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sh2eeInstallStatus {
    /// `true` when `<game_root>/sh2e/` exists on disk.
    pub sh2e_dir_present: bool,
    /// Resolved path to `<game_root>/d3d8.ini`, if present.
    pub d3d8_ini_path: Option<PathBuf>,
    /// `true` when `sh2e/movie/credits.bik` (SH2:EE team credits FMV) is present.
    pub has_credits_bik: bool,
    /// `true` when `sh2e/movie/` exists and contains at least one `.bik` file.
    pub has_movie_pack: bool,
    /// `true` when `sh2e/pic/` (Image Enhancement Pack) is present.
    pub has_pic_pack: bool,
    /// `true` when `sh2e/sound/` (Audio Enhancement Pack) is present.
    pub has_sound_pack: bool,
    /// `true` when `sh2e/model/` (3D replacement `.glb` models) is present.
    pub has_model_pack: bool,
    /// `true` when `sh2e/effect/footmark.tbn2` (SH2:EE HD `256x256` loading footprint sprite) is present.
    pub has_footmark_hd: bool,
    /// Dynamically discovered subdirectories present inside `sh2e/` (sorted lowercase, e.g.
    /// `["bg", "chr", "effect", "etc", "font", "movie", "pic", "sound"]`, `SH2-302`).
    pub detected_subdirs: Vec<String>,
}

impl Sh2eeInstallStatus {
    /// Returns `true` when an external `sh2e/` directory is detected on disk.
    #[must_use]
    pub const fn is_installed(&self) -> bool {
        self.sh2e_dir_present
    }

    /// Returns `true` when `d3d8.ini` was found alongside the retail installation.
    #[must_use]
    pub const fn has_d3d8_ini(&self) -> bool {
        self.d3d8_ini_path.is_some()
    }

    /// Concise human-readable status label for the Options menu.
    #[must_use]
    pub const fn status_label(&self) -> &'static str {
        if self.sh2e_dir_present {
            "Detected (sh2e/)"
        } else {
            "Not Installed (Download SH2:EE)"
        }
    }

    /// Formats a dynamic summary of detected `sh2e/` sub-packs for the Options & Credits UI (`SH2-302`).
    #[must_use]
    pub fn pack_summary(&self) -> String {
        if !self.sh2e_dir_present {
            return "Not Installed (Download SH2:EE)".to_string();
        }
        if self.detected_subdirs.is_empty() {
            return "Detected (sh2e/)".to_string();
        }
        const MAX_SHOWN: usize = 6;
        if self.detected_subdirs.len() > MAX_SHOWN {
            let head = self.detected_subdirs[..MAX_SHOWN].join(", ");
            let rest = self.detected_subdirs.len() - MAX_SHOWN;
            format!("Detected sh2e/ ({head}, +{rest})")
        } else {
            format!("Detected sh2e/ ({})", self.detected_subdirs.join(", "))
        }
    }
}

/// Subset of user preferences parsed from an external SH2:EE `d3d8.ini` file (`SH2-256`, `SH2-302`).
///
/// Key names are audited 1:1 against the official SH2:EE `d3d8.ini` schema
/// (<https://enhanced.townofsilenthill.com/SH2/config.htm> & `Common/Settings.h`;
/// see `docs/SH2EE_D3D8_INI_AUDIT.md` for the full mapped vs. intentionally ignored matrix).
/// Unknown or newly introduced keys in future SH2:EE releases are logged at `tracing::debug!`
/// and recorded in [`Self::unknown_keys`] without failing import.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sh2eeD3d8IniPrefs {
    /// `EnableTexAddrHack` (1 = use `sh2e/` HD textures & title screen).
    pub enable_tex_addr_hack: Option<bool>,
    /// `EnableSFXAddrHack` (1 = use `sh2e/sound/` lossless audio).
    pub enable_sfx_addr_hack: Option<bool>,
    /// `EnableSoftShadows` (1 = SH2:EE soft stencil shadows).
    pub enable_soft_shadows: Option<bool>,
    /// `SpecularFix` (1 = SH2:EE specular & lighting fixes).
    pub specular_fix: Option<bool>,
    /// `WaterEnhancedRender` (1 = SH2:EE DuDv + caustics water shader).
    pub water_enhanced_render: Option<bool>,
    /// `PS2StyleNoiseFilter` (1 = SH2:EE PS2-scaled film grain).
    pub ps2_style_noise_filter: Option<bool>,
    /// `EnableSMAA` (1 = SMAA anti-aliasing).
    pub enable_smaa: Option<bool>,
    /// `FullscreenImages` (`0` = Disabled, `1` = Fit 4:3, `2` = Fill 16:9, `3` = Auto).
    pub fullscreen_images: Option<u8>,
    /// `FullscreenVideos` (`0` = Vanilla/Disabled, `1..=3` = SH2:EE 1080p60 FMVs).
    pub fullscreen_videos: Option<u8>,
    /// `DelayedFadeIn` (1 = SH2:EE delayed room transition fade-in).
    pub delayed_fade_in: Option<bool>,
    /// `CutsceneUnequip` (1 = hide equipped weapon during `.dds` cutscenes).
    pub cutscene_unequip: Option<bool>,
    /// `RainParticles` (1 = SH2:EE enhanced rain particle streaks).
    pub rain_particles: Option<bool>,
    /// `DisableCutsceneBorders` (`0` = Enabled/Pillarbox, `1..=3` = Auto/Disabled).
    pub disable_cutscene_borders: Option<u8>,
    /// `PlayUnusedAudio` (1 = restore cut audio cues).
    pub play_unused_audio: Option<bool>,
    /// `ChainsawSoundFix` (1 = fix chainsaw idle audio loop).
    pub chainsaw_sound_fix: Option<bool>,
    /// `DisableRedCross` (1 = hide low-health red cross; 0 = show PC red cross).
    pub disable_red_cross: Option<bool>,
    /// `SwapLightHeavyAttack` (1 = SH2:EE tap/hold melee combat input mode).
    pub swap_light_heavy_attack: Option<bool>,
    /// Aggregate of SH2:EE world/room/event fix toggles (`CatacombsMeatRoomFix`,
    /// `FixAptClockFlashlight`, `FixFinalBossRoom`, `WoodsideRoom205Fix`, `PistonRoomFix`,
    /// `FlashlightReflection`, `BFaWAtticFix`, `OldManCoinFix`, `FireEscapeKeyFix`, etc.).
    pub enable_world_fixes: Option<bool>,
    /// Unknown or future `d3d8.ini` keys encountered during parsing (never causes failure).
    pub unknown_keys: Vec<String>,
}

impl Sh2eeD3d8IniPrefs {
    /// Parses a `d3d8.ini` text payload into [`Sh2eeD3d8IniPrefs`].
    #[must_use]
    pub fn parse_str(contents: &str) -> Self {
        let mut prefs = Self::default();
        let mut world_fix_any_true = false;
        let mut world_fix_seen = false;

        for raw_line in contents.lines() {
            let line = raw_line.trim();
            if line.is_empty()
                || line.starts_with(';')
                || line.starts_with('#')
                || line.starts_with('[')
            {
                continue;
            }
            let Some((raw_key, raw_val)) = line.split_once('=') else {
                continue;
            };
            let trimmed_key = raw_key.trim();
            let key = trimmed_key.to_ascii_lowercase();
            // Strip inline trailing comments (`; ...` or `# ...`).
            let val_str = raw_val.split([';', '#']).next().unwrap_or("").trim();

            match key.as_str() {
                "enabletexaddrhack" => prefs.enable_tex_addr_hack = parse_ini_bool(val_str),
                "enablesfxaddrhack" => prefs.enable_sfx_addr_hack = parse_ini_bool(val_str),
                "enablesoftshadows" => prefs.enable_soft_shadows = parse_ini_bool(val_str),
                "specularfix" => prefs.specular_fix = parse_ini_bool(val_str),
                "waterenhancedrender" => prefs.water_enhanced_render = parse_ini_bool(val_str),
                "ps2stylenoisefilter" => prefs.ps2_style_noise_filter = parse_ini_bool(val_str),
                "enablesmaa" => prefs.enable_smaa = parse_ini_bool(val_str),
                "fullscreenimages" => prefs.fullscreen_images = val_str.parse::<u8>().ok(),
                "fullscreenvideos" => prefs.fullscreen_videos = val_str.parse::<u8>().ok(),
                "delayedfadein" => prefs.delayed_fade_in = parse_ini_bool(val_str),
                "cutsceneunequip" => prefs.cutscene_unequip = parse_ini_bool(val_str),
                "rainparticles" => prefs.rain_particles = parse_ini_bool(val_str),
                "disablecutsceneborders" => {
                    prefs.disable_cutscene_borders = val_str.parse::<u8>().ok();
                }
                "playunusedaudio" => prefs.play_unused_audio = parse_ini_bool(val_str),
                "chainsawsoundfix" => prefs.chainsaw_sound_fix = parse_ini_bool(val_str),
                "disableredcross" => prefs.disable_red_cross = parse_ini_bool(val_str),
                "swaplightheavyattack" => prefs.swap_light_heavy_attack = parse_ini_bool(val_str),
                "catacombsmeatroomfix"
                | "fixaptclockflashlight"
                | "fixfinalbossroom"
                | "woodside205fix"
                | "woodsideroom205fix"
                | "pistonroomfix"
                | "flashlightreflection"
                | "bfawatticfix"
                | "oldmancoinfix"
                | "fireescapekeyfix"
                | "teddybearlookfix"
                | "showerroomflashlightfix"
                | "fixelevatorcursorcolor"
                | "changeclosetspawn"
                | "closetcutscenefix"
                | "closetroomenhanced"
                | "cockroachesreplacement"
                | "dogroomenhanced"
                | "hospitalchasefix"
                | "fixcreaturevehiclespawn"
                | "increasedrawdistance"
                | "observationdeckfogfix"
                | "room312shadowfix"
                | "halogenlightfix"
                | "lightingfix"
                | "lightingtransitionfix"
                | "roomlightingfix"
                | "enemyreveallighting"
                | "ps2flashlightbrightness"
                | "hotelwaterfix"
                | "rowboatanimationfix"
                | "rowboatspawnfix"
                | "mariacutscenereplacement"
                | "mariaspawnfix"
                | "fixtowngateevents"
                | "fixchainsawspawn"
                | "fixmissingwallchunks"
                | "puzzlealignmentfixes" => {
                    if let Some(b) = parse_ini_bool(val_str) {
                        world_fix_seen = true;
                        world_fix_any_true |= b;
                    }
                }
                _ => {
                    if !trimmed_key.is_empty() {
                        tracing::debug!(
                            key = trimmed_key,
                            value = val_str,
                            "Ignoring unmapped or future SH2:EE d3d8.ini key"
                        );
                        prefs.unknown_keys.push(trimmed_key.to_string());
                    }
                }
            }
        }

        if world_fix_seen {
            prefs.enable_world_fixes = Some(world_fix_any_true);
        }

        prefs
    }

    /// Reads and parses `d3d8.ini` from disk, returning `None` if missing or unreadable.
    #[must_use]
    pub fn load_from_path(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        Some(Self::parse_str(&text))
    }
}

fn parse_ini_bool(val: &str) -> Option<bool> {
    match val.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => val.parse::<i32>().ok().map(|n| n != 0),
    }
}

impl AssetPathResolver {
    /// Inspects `self.game_root` and `self.sh2e_dir` to report whether the user has an
    /// external Silent Hill 2: Enhanced Edition (`sh2e/`) installation on disk (`SH2-256`).
    #[must_use]
    pub fn detect_sh2ee_install(&self) -> Sh2eeInstallStatus {
        let sh2e_dir_present = self.sh2e_dir.as_deref().is_some_and(Path::is_dir);
        let d3d8_cand = self.game_root.join("d3d8.ini");
        let d3d8_ini_path = if d3d8_cand.is_file() {
            Some(d3d8_cand)
        } else {
            None
        };

        let (has_credits_bik, has_movie_pack, has_model_pack, has_footmark_hd, detected_subdirs) =
            if let Some(sh2e) = self.sh2e_dir.as_deref().filter(|p| p.is_dir()) {
                let movie_dir = sh2e.join("movie");
                let has_credits = movie_dir.join("credits.bik").is_file();
                let has_movies = movie_dir.is_dir()
                    && std::fs::read_dir(&movie_dir).ok().is_some_and(|mut it| {
                        it.any(|e| {
                            e.ok().is_some_and(|ent| {
                                ent.path()
                                    .extension()
                                    .and_then(|ext| ext.to_str())
                                    .is_some_and(|ext| {
                                        ext.eq_ignore_ascii_case("bik")
                                            || ext.eq_ignore_ascii_case("mp4")
                                    })
                            })
                        })
                    });
                let has_models =
                    sh2e.join("model").is_dir() || !self.discover_sh2e_models().is_empty();
                let has_footmark = sh2e.join("effect").join("footmark.tbn2").is_file()
                    || sh2e.join("effect").join("footmark.png").is_file()
                    || sh2e.join("effect").join("footmark.dds").is_file();
                let mut subdirs = Vec::new();
                if let Ok(entries) = std::fs::read_dir(sh2e) {
                    for entry in entries.flatten() {
                        if entry.path().is_dir() {
                            if let Some(name) = entry.file_name().to_str() {
                                subdirs.push(name.to_ascii_lowercase());
                            }
                        }
                    }
                }
                subdirs.sort();
                (has_credits, has_movies, has_models, has_footmark, subdirs)
            } else {
                (false, false, false, false, Vec::new())
            };

        Sh2eeInstallStatus {
            sh2e_dir_present,
            d3d8_ini_path,
            has_credits_bik,
            has_movie_pack,
            has_pic_pack: sh2e_dir_present && self.has_sh2ee_pic_pack(),
            has_sound_pack: sh2e_dir_present && self.has_sh2ee_sound_pack(),
            has_model_pack,
            has_footmark_hd,
            detected_subdirs,
        }
    }

    /// Returns `true` when the user's external `sh2e/` directory is present on disk (`SH2-256`).
    #[must_use]
    pub fn has_sh2ee_install(&self) -> bool {
        self.sh2e_dir.as_deref().is_some_and(Path::is_dir)
    }

    /// Resolves a `.bik` movie file honoring `prefer_sh2ee` with strict Vanilla isolation (`SH2-256`):
    ///
    /// - When `prefer_sh2ee == true` and `sh2e/movie/<movie_name>` exists, returns it as
    ///   [`MovieResolutionSource::Sh2eeOverride`], otherwise falls back to `data/movie/<movie_name>`.
    /// - When `prefer_sh2ee == false`, checks **only** `data/movie/<movie_name>` and never
    ///   reads from `sh2e/`.
    #[must_use]
    pub fn resolve_movie_file_with_preference(
        &self,
        movie_name: &str,
        prefer_sh2ee: bool,
    ) -> Option<(PathBuf, MovieResolutionSource)> {
        if prefer_sh2ee {
            if let Some(sh2e) = self.sh2e_dir.as_deref().filter(|p| p.is_dir()) {
                let cand = sh2e.join("movie").join(movie_name);
                if cand.is_file() {
                    return Some((cand, MovieResolutionSource::Sh2eeOverride));
                }
            }
        }
        let vanilla = self.data_dir.join("movie").join(movie_name);
        if vanilla.is_file() {
            return Some((vanilla, MovieResolutionSource::VanillaRetail));
        }
        None
    }

    /// Resolves `credits.bik` (`sh2e/movie/credits.bik` when `sh2ee_enabled && sh2e/` is
    /// present, cleanly falling back to vanilla `data/movie/credits.bik`).
    #[must_use]
    pub fn resolve_credits_bik(
        &self,
        sh2ee_enabled: bool,
    ) -> Option<(PathBuf, MovieResolutionSource)> {
        self.resolve_movie_file_with_preference("credits.bik", sh2ee_enabled)
    }

    /// Loads and parses `<game_root>/d3d8.ini` if present.
    #[must_use]
    pub fn load_sh2ee_d3d8_ini(&self) -> Option<Sh2eeD3d8IniPrefs> {
        let ini_path = self.game_root.join("d3d8.ini");
        Sh2eeD3d8IniPrefs::load_from_path(&ini_path)
    }
}
