use super::super::OptionsTab;

/// Contextual description for an option row based on active tab and item name.
pub(crate) fn option_help_text(tab: OptionsTab, name: &str) -> &'static str {
    match (tab, name) {
        (OptionsTab::Root, "Game Options") => "View extra gameplay options",
        (OptionsTab::Root, "Advanced Options") => "View graphic and enhanced options",
        (OptionsTab::Root, "Audio Options") => "View audio and sound options",
        (OptionsTab::Root, "Control Options") => "View controller and camera options",
        (OptionsTab::Root, "Control Type") => "Select character movement control type",
        (OptionsTab::Root, "Vibration") => "Adjust controller vibration level",
        (OptionsTab::Root, "Language") => "Select game language",
        (OptionsTab::Root, "Subtitles") => "Display spoken dialogue subtitles on screen",
        (OptionsTab::Root, "Master Volume") => "Overall master sound and music volume level",
        (OptionsTab::Root, "BGM Volume") => "Background music volume level",
        (OptionsTab::Root, "SFX Volume") => "Sound effects and monster audio volume level",

        (OptionsTab::Video, "Enhanced Options") => {
            "Configure 1:1 PS2, SH2:EE, and Native Enhanced toggles"
        }
        (OptionsTab::Video, "Mod Manager") => {
            "Enable, disable, and reorder installed mods in mods/"
        }
        (OptionsTab::Video, "Title Screen Style") => {
            "Switch between SH2:EE title logo and original SILENT HILL 2 splash screen"
        }
        (OptionsTab::Video, "Resolution") => {
            "Internal rendering resolution for 3D world [Applies on Save]"
        }
        (OptionsTab::Video, "Display Mode") => {
            "Display window mode (Windowed, Borderless, Fullscreen) [Applies on Save]"
        }
        (OptionsTab::Video, "Display / Monitor") => {
            "Target display monitor (Borderless/Fullscreen on Wayland; Windowed on X11/Win) [Applies on Save]"
        }
        (OptionsTab::Video, "V-Sync") => "Synchronize frame rate with display refresh rate",
        (OptionsTab::Video, "Frame Rate Cap") => "Maximum frame rate limit for game simulation",
        (OptionsTab::Video, "Low-Latency Pacing") => {
            "Reduce input lag (1-frame queue, Mailbox/Immediate) vs default (2-frame)"
        }
        (OptionsTab::Video, "Fog Quality") => "Volumetric 3D fog raymarching and density quality",
        (OptionsTab::Video, "Film Grain / Noise") => "Authentic film grain noise filter intensity",
        (OptionsTab::Video, "Volumetric Lighting") => {
            "Dynamic volumetric light scattering from streetlamps and flashlight"
        }
        (OptionsTab::Video, "Lens Flare") => "Camera lens flare effects on bright light sources",
        (OptionsTab::Video, "Depth of Field") => {
            "Cinematic camera focal blur and distance depth of field"
        }
        (OptionsTab::Video, "World & Character Textures") => {
            "4-tier world & character textures (4K Neural / 4K Sobel / SH2:EE / PS2) [Applies on Save]"
        }
        (OptionsTab::Video, "FMV Cutscene Viewer") => {
            "Launch the interactive 1080p60 cutscene theater"
        }
        (OptionsTab::Video, "FMV Cutscene Source") => {
            "Select FMV source (Auto, 4K AI VSR, SH2:EE 1080p60, OG HQ PS2, or 2001 PC)"
        }
        (OptionsTab::Video, "Brightness Calibration") => {
            "Open PS2 20-bar brightness calibration screen (bright_main 0..7)"
        }
        (OptionsTab::Video, "ACES Tonemapping") => {
            "Modern ACES filmic HDR tonemapping (Native) vs strict PS2 linear clamp (1:1)"
        }
        (OptionsTab::Video, "Contact GTAO") => {
            "Subtle tight-radius grime contact ambient occlusion (Native) vs strict PS2 (1:1)"
        }
        (OptionsTab::Video, "Anti-Aliasing") => {
            "Pre-grain SMAA or 4x/8x MSAA + A2C for foliage & edges, or OFF (PS2 1:1)"
        }
        (OptionsTab::Video, "Film Grain Style") => {
            "PS2 448p grain (1:1), SH2:EE warm 4K virtual, or fine 128px"
        }
        (OptionsTab::Video, "HDR Output (scRGB)") => {
            "16-bit scRGB HDR on supported OLED displays (auto SDR fallback)"
        }
        (OptionsTab::Video, "HDR Peak Brightness") => {
            "Peak highlight luminance (400-1600 nits) with 0.000 nit blacks"
        }
        (OptionsTab::Video, "HDR UI Paper-White") => {
            "Subtitles and menu luminance (100-300 nits) for dark rooms"
        }
        (OptionsTab::Video, "QD-OLED Care Mode") => {
            "Auto-dims idle HUD (100% -> 25%) with subtle +-2 px pixel orbit"
        }
        (OptionsTab::Video, "OLED 4:3 Pillarbar Guard") => {
            "Subtle dark 4:3 pillarbar fill to reduce differential OLED wear"
        }
        (OptionsTab::Video, "HDR & Display Wizard") => {
            "4-step visual wizard for OLED black floor, peak nits & UI white"
        }
        (OptionsTab::Video, "Font Renderer") => {
            "1:1 PS2/SH2:EE bitmap atlas (font000) vs crisp 4K vector Palatino"
        }
        (OptionsTab::Video, "UI Aspect Layout") => {
            "4:3 pillarboxed PS2 UI or responsive anchor-aware widescreen layout"
        }
        (OptionsTab::Video, "Outdoor Tile Streaming") => {
            "Outdoor .map streaming: PS2 2x2 LoadBg, Native 5x5, or Whole-Town"
        }
        (OptionsTab::Video, "Seamless Door Streaming") => {
            "Preloaded indoor door warm transition & fog/light cross-fade (OFF = PS2 1:1)"
        }
        (OptionsTab::Video, "Bullet Spark Flash Lights") => {
            "Bullet spark micro-light flash (needs Clustered Multi-Light) vs PS2 1:1"
        }
        (OptionsTab::Video, "FMV Film Grain") => {
            "Procedural FMV grain scaled by Film Grain % (OFF on 2001 PC / PS2 1:1)"
        }
        (OptionsTab::Video, "FMV Sharpening") => {
            "CAS sharpening over enhanced FMVs (OFF on 2001 PC / PS2 1:1)"
        }
        (OptionsTab::Video, "Decouple Baked Map Lighting") => {
            "Bypass baked PS2 v5 radiance on modes 4/5/7 (PT prep) vs PS2 1:1"
        }
        (OptionsTab::Video, "Cutscene Framing") => {
            "Cutscene framing: 4:3 Pillarbox (PS2 1:1), SH2:EE Zoom, or Hor+ Cull"
        }
        (OptionsTab::Video, "Cutscene Letterbox") => {
            "Cutscene top/bottom letterbox bars: Enabled (PS2 1:1), Auto, or Off"
        }

        (OptionsTab::Audio, "Master Volume") => "Overall master sound and music volume level",
        (OptionsTab::Audio, "BGM Volume") => "Background music volume level",
        (OptionsTab::Audio, "SFX Volume") => "Sound effects and monster audio volume level",
        (OptionsTab::Audio, "Dialogue Volume") => {
            "Spoken character dialogue and voice volume level"
        }
        (OptionsTab::Audio, "Output Device") => {
            "Select active audio hardware output device (Speakers, Headphones, Interface)"
        }
        (OptionsTab::Audio, "Speaker Config") => {
            "Audio channel configuration (Stereo, Surround, Headphones)"
        }
        (OptionsTab::Audio, "3D Spatial Audio") => {
            "Binaural HRTF 3D headphone spatialization (ITD/ILD/elevation) vs Classic PS2 Stereo"
        }
        (OptionsTab::Audio, "Wall Occlusion") => {
            "Real-time .cld wall/door/slab LPF muffling + corridor reverb vs Original PS2"
        }
        (OptionsTab::Audio, "Mute in Background") => "Silence audio when game window loses focus",
        (OptionsTab::Audio, "Restored Cut Audio") => {
            "Restore cut audio cues (Mary's Laura letter voiceover, closet & street bonus SFX)"
        }
        (OptionsTab::Audio, "Dynamic Room Acoustics") => {
            "Dynamic .cam room-volume reverb presets (Native) vs dry Original PS2 mix"
        }
        (OptionsTab::Audio, "Chainsaw Sound Fix") => {
            "SH2:EE 0x1642 loop slice, 0x2B24 crossfade & hit debounce vs Vanilla PS2/PC"
        }
        (OptionsTab::Audio, "Audio Pack") => {
            "Select BGM & SFX audio source (Auto, SH2:EE 48 kHz Lossless, or Original PS2/PC)"
        }

        (OptionsTab::Controls, "Movement Style") => {
            "3D Tank (Character-Relative) vs 2D Modern (Camera-Relative)"
        }
        (OptionsTab::Controls, "Button Prompt Glyphs") => {
            "Gamepad button prompt style (PlayStation, Xbox, Keyboard)"
        }
        (OptionsTab::Controls, "Stick Deadzone") => "Analog stick center deadzone threshold",
        (OptionsTab::Controls, "Stick Sensitivity") => {
            "Analog stick camera and rotation sensitivity"
        }
        (OptionsTab::Controls, "Vibration Intensity") => {
            "Gamepad haptic vibration and rumble intensity"
        }
        (OptionsTab::Controls, "Camera Mode") => {
            "Default camera (Classic PS2 Rail, Over-the-Shoulder 3D, or First-Person)"
        }
        (OptionsTab::Controls, "R3 Camera Cycle") => {
            "Camera modes cycled live in-game when pressing R3"
        }
        (OptionsTab::Controls, "OTS Shoulder") => {
            "Over-the-Shoulder framing side (Right or Left shoulder)"
        }
        (OptionsTab::Controls, "Aiming Reticle") => {
            "Diegetic aiming reticle visibility (Aim Only, Subtle Always, or Off)"
        }
        (OptionsTab::Controls, "First-Person FOV") => {
            "Vertical field of view in degrees for First-Person mode (55 to 100 deg)"
        }
        (OptionsTab::Controls, "First-Person Sway") => {
            "Subtle footstep and stride head-bob sway in First-Person mode"
        }
        (OptionsTab::Controls, "Controller Config (PS2)") => {
            "Open PS2 Controller Type 1/2/3 presets & 13-action remapping (config_main)"
        }
        (OptionsTab::Controls, "Widescreen Rail Clearance") => {
            "Scale PS2 .cam rail wall margins for 16:9/21:9 viewports (OFF = authentic 4:3 PS2)"
        }
        (OptionsTab::Controls, "Modern FPS Aiming") => {
            "FPS L2 ADS / R2 fire, smooth strafe, arm pitch & muzzle aim"
        }
        (OptionsTab::Controls, "FPS Event Head Tracking") => {
            "Lower FPS camera with James's head during pickup animations"
        }

        (OptionsTab::Game, "Action Difficulty") => {
            "Combat challenge and monster durability difficulty"
        }
        (OptionsTab::Game, "Riddle Difficulty") => {
            "Puzzle complexity and riddle challenge difficulty"
        }
        (OptionsTab::Game, "Subtitles") => "Display spoken dialogue subtitles on screen",
        (OptionsTab::Game, "Bullet Multiplier") => {
            "Multiplier for ammunition acquired from pickups"
        }
        (OptionsTab::Game, "Save Anywhere") => {
            "Allow saving anytime via pause menu (PC) or restrict to Red Squares (PS2)"
        }
        (OptionsTab::Game, "Delayed Fade-In (SH2:EE)") => {
            "Hold black ~4 frames after room transitions (SH2:EE) or fade immediately (PS2 1:1)"
        }
        (OptionsTab::Game, "Test Rooms") => {
            "Select debug sandbox stage, fog calibration, or model viewer"
        }
        (OptionsTab::Game, "Auto Load") => {
            "Automatically load the latest saved game on startup (PS2 Main Options)"
        }
        (OptionsTab::Game, "Blood Color") => {
            "Change blood splatter color: Normal, Green, Violet, or Black (PS2 Extra Options)"
        }
        (OptionsTab::Game, "View Control") => {
            "Search camera vertical/control inversion mode: Normal or Reverse (PS2 Extra Options)"
        }
        (OptionsTab::Game, "Retreat Turn") => {
            "Quick-turn retreat input direction: Normal or Reverse (PS2 Extra Options)"
        }
        (OptionsTab::Game, "Walk/Run Control") => {
            "Default movement speed: Normal (Walk), Reverse (Run), or Analog (PS2/PC Extra Options)"
        }
        (OptionsTab::Game, "Low-Health Red Cross") => {
            "Show pulsing bottom-right Red Cross icon when HP is low (PC) or hide (PS2 1:1)"
        }
        (OptionsTab::Game, "Loading Screen") => {
            "Select loading screen style: Retail 64x64, SH2:EE HD 256x256, PS2 Prototype, or Instant"
        }
        (OptionsTab::Game, "Audio Options") => {
            "Configure 3D spatial audio, wall occlusion, and output device"
        }

        (OptionsTab::Enhanced, "Version Preset") => {
            "Instantly swap ALL enhanced toggles between PS2 Authentic, SH2:EE, and Native Enhanced"
        }
        (OptionsTab::Enhanced, "Textures") => {
            "4-tier world (.map) & character (.mdl) textures (4K Neural PBR / 4K Sobel / SH2:EE / PS2)"
        }
        (OptionsTab::Enhanced, "Fog Engine") => {
            "Modern 3D volumetric compute raymarched fog vs Classic PS2 atmospheric fog"
        }
        (OptionsTab::Enhanced, "Volumetric Lighting") => {
            "Dynamic volumetric flashlight god-rays & streetlamp scattering"
        }
        (OptionsTab::Enhanced, "Shadow Mode") => {
            "Native PCSS soft self-shadows vs SH2:EE soft stencil vs Classic PS2 .kg1/.kg2 stencil"
        }
        (OptionsTab::Enhanced, "Lighting Profile") => {
            "PS2 Authentic DrawEnvData vs SH2:EE lighting fixes vs Native Enhanced"
        }
        (OptionsTab::Enhanced, "3D Spatial Audio") => {
            "Binaural HRTF 3D headphone spatialization vs Classic PS2 Stereo panning"
        }
        (OptionsTab::Enhanced, "Wall Occlusion") => {
            "Real-time .cld wall/door/slab LPF muffling + corridor reverb vs Original PS2"
        }
        (OptionsTab::Enhanced, "Restored Cut Audio") => {
            "Restore cut audio cues (Mary's Laura letter voiceover, closet & street bonus SFX)"
        }
        (OptionsTab::Enhanced, "Camera Mode") => {
            "Classic PS2 Rail camera vs Over-the-Shoulder 3D vs First-Person immersion"
        }
        (OptionsTab::Enhanced, "Secondary Cloth Physics") => {
            "Native procedural spring-damper jacket/skirt physics vs Original PS2 keyframed cloth"
        }
        (OptionsTab::Enhanced, "Foot IK (Stairs)") => {
            "Analytical 2-bone Foot IK on .cld stairs & slopes (Native) vs Original PS2"
        }
        (OptionsTab::Enhanced, "Hit-Reaction Springs") => {
            "Presentation-only damped hit-reaction flinch impulses (Native) vs Original PS2"
        }
        (OptionsTab::Enhanced, "Corpse Ragdoll (Dead)") => {
            "Opt-in XPBD ragdoll settling strictly for dead nse/xoo/scu/mkn corpses (OFF default)"
        }
        (OptionsTab::Enhanced, "Persistent Blood Decals") => {
            "Preserve & coagulate floor blood pools/footprints across rooms (Native) vs PS2 blood_clear"
        }
        (OptionsTab::Enhanced, "ACES Tonemapping") => {
            "Modern ACES filmic HDR tonemapping (Native) vs strict PS2 linear clamp (1:1)"
        }
        (OptionsTab::Enhanced, "Dynamic Room Acoustics") => {
            "Dynamic .cam room-volume reverb presets (Native) vs dry Original PS2 mix"
        }
        (OptionsTab::Enhanced, "Unlimited Save Slots") => {
            "Unlimited save slots & JSON/binary export (Native) vs PS2 2 cards x 15 files (1:1)"
        }
        (OptionsTab::Enhanced, "Quicksave & Autosave") => {
            "Enable Quicksave/Autosave slots (Native) vs manual Red Square / Pause save (1:1)"
        }
        (OptionsTab::Enhanced, "Save Thumbnails") => {
            "Live 3D save thumbnails & Ending Tracker (Native) vs classic PS2 savebg (1:1)"
        }
        (OptionsTab::Enhanced, "Free 3D Item Orbit") => {
            "Free 3D item orbit & zoom during Examine (Native) vs fixed PS2 Examine (1:1)"
        }
        (OptionsTab::Enhanced, "Cutscene Unequip") => {
            "Auto-hide James's equipped weapon during cutscenes (SH2:EE) vs Original PS2"
        }
        (OptionsTab::Enhanced, "Font Renderer") => {
            "1:1 PS2/SH2:EE bitmap atlas (font000) vs crisp 4K vector Palatino"
        }
        (OptionsTab::Enhanced, "World Fixes (SH2:EE)") => {
            "Opt-in SH2:EE world/puzzle/event fixes & sh2e/ .mes text overrides vs strict PS2 1:1"
        }
        (OptionsTab::Enhanced, "Audio Pack") => {
            "Select BGM & SFX audio source (Auto, SH2:EE 48 kHz Lossless, or Original PS2/PC)"
        }

        (OptionsTab::Debug, "Instant Room Cuts") => {
            "Speedrunner mode: cut instantly between rooms without loading screen"
        }
        (OptionsTab::Debug, "Min Loading Display") => {
            "Minimum duration to hold animated footstep loading screen (seconds)"
        }
        (OptionsTab::Debug, "Prompt To Continue") => {
            "Require pressing Enter / A to continue once loading completes"
        }
        (OptionsTab::Debug, "Loading Screen Preview") => {
            "Preview and test authentic PS2 animated footstep loading screen"
        }
        (OptionsTab::Debug, "Test Rooms Launcher") => {
            "Select debug sandbox stage, fog calibration, or model viewer"
        }
        (OptionsTab::Debug, "Collision Wireframe") => {
            "Render authentic CLD collision polygons and wall segments in world"
        }
        (OptionsTab::Debug, "Playtest Debug Overlay") => {
            "Toggle compact playtest telemetry HUD (F3): stage, coords, camera, fog, audio, FPS"
        }
        (OptionsTab::Debug, "Developer Console & Cheats") => {
            "Enable Dev Console GUI (`), checkpoint warper, & hotkeys (F4 Noclip, F6 God, F7 Speed, F8 Keys, F9 Skip)"
        }
        (OptionsTab::Debug, "Bug Report Upload (Opt-In)") => {
            "Opt-in E2E-encrypted background upload of F10 playtest bundles (OFF = strictly local, zero network)"
        }
        (OptionsTab::Debug, "Crash Dump Upload (Opt-In)") => {
            "Opt-in next-launch E2E-encrypted upload of saved panic crash bundles (OFF by default)"
        }
        (OptionsTab::Debug, "Keep Local Reports") => {
            "Keep local report bundles on disk after confirmed upload, or auto-delete to save disk space"
        }

        _ => "Adjust option settings",
    }
}
