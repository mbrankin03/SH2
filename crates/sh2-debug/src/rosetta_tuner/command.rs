//! Dev Console subcommand parser & applier for E3 2001 (`SLPM_123.45`) Rosetta Stone live tuners.
//!
//! Supported forms:
//! - `rosetta [on|off|reset|status]`
//! - `rosetta fog <near|far|min|max> <value>`
//! - `rosetta ambifog <on|off|rgb <r> <g> <b>|ambient <scale>>`
//! - `rosetta spot <cone <deg>|range <mm>|near <mm>|far <mm>|rgb <r> <g> <b>>`
//! - `rosetta gamma <on|off|rgb <r> <g> <b>>`
//! - `rosetta noise <on|off|intensity <0..255>>`

use super::{
    RosettaTunerState, ROSETTA_AMBIENT_SCALE_MAX, ROSETTA_AMBIENT_SCALE_MIN, ROSETTA_FOG_CLAMP_MAX,
    ROSETTA_FOG_CLAMP_MIN, ROSETTA_FOG_FAR_MAX_MM, ROSETTA_FOG_NEAR_MIN_MM, ROSETTA_GAMMA_BYTE_MAX,
    ROSETTA_GAMMA_BYTE_MIN, ROSETTA_GAMMA_MODE_ACTIVE, ROSETTA_SPOT_CONE_MAX_RAD,
    ROSETTA_SPOT_CONE_MIN_RAD, ROSETTA_SPOT_NEAR_MIN_MM, ROSETTA_SPOT_RANGE_MAX_MM,
    ROSETTA_SPOT_RANGE_MIN_MM,
};

/// Typed subcommand for the `rosetta` Dev Console command (`SLPM_123.45` `kari_handle_ctl2`).
#[derive(Debug, Clone, PartialEq)]
pub enum RosettaCommand {
    /// Print current Rosetta tuner status.
    Status,
    /// Enable or disable the master Rosetta override gate.
    SetActive(bool),
    /// Reset all Rosetta tuners to defaults and deactivate.
    Reset,
    /// `dbg_fogparm_ctl` (`0x0017cc20`): set fog near/far/min/max.
    FogNear(f32),
    FogFar(f32),
    FogMinClamp(f32),
    FogMaxClamp(f32),
    /// `dbg_ambifog_ctl` (`0x0017c4f0`): fog enable, fog RGB bytes, or ambient scale.
    AmbiFogEnable(bool),
    AmbiFogRgb([u8; 3]),
    AmbientScale(f32),
    /// `dbg_spotL_ctl` (`0x0017be80`): spotlight cone (deg), range, near, far, or RGB.
    SpotConeDeg(f32),
    SpotRange(f32),
    SpotNear(f32),
    SpotFar(f32),
    SpotRgb([f32; 3]),
    /// `dbg_gamma_ctl` (`0x0017da60`): gamma mode or RGB bytes (`1..=255`).
    GammaEnable(bool),
    GammaRgb([u8; 3]),
    /// `dbg_noise_set` (`0x0017d910`): noise enable or intensity byte (`0..=255`).
    NoiseEnable(bool),
    NoiseIntensity(u8),
}

fn parse_f32(tok: Option<&&str>, label: &str) -> Result<f32, String> {
    let raw = tok.ok_or_else(|| format!("Missing {label}"))?;
    raw.parse::<f32>()
        .map_err(|_| format!("Invalid {label} '{raw}'"))
}

fn parse_u8(tok: Option<&&str>, label: &str) -> Result<u8, String> {
    let raw = tok.ok_or_else(|| format!("Missing {label}"))?;
    raw.parse::<u8>()
        .map_err(|_| format!("Invalid {label} '{raw}' (expected 0..=255)"))
}

/// Parses tokens following `rosetta` into a [`RosettaCommand`].
pub fn parse_rosetta_command(args: &[&str]) -> Result<RosettaCommand, String> {
    let Some(&sub) = args.first() else {
        return Ok(RosettaCommand::Status);
    };
    match sub.to_ascii_lowercase().as_str() {
        "status" => Ok(RosettaCommand::Status),
        "on" | "1" | "enable" => Ok(RosettaCommand::SetActive(true)),
        "off" | "0" | "disable" => Ok(RosettaCommand::SetActive(false)),
        "reset" => Ok(RosettaCommand::Reset),
        "fog" => match args.get(1).map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("near") => Ok(RosettaCommand::FogNear(parse_f32(args.get(2), "near mm")?)),
            Some("far") => Ok(RosettaCommand::FogFar(parse_f32(args.get(2), "far mm")?)),
            Some("min") => Ok(RosettaCommand::FogMinClamp(parse_f32(
                args.get(2),
                "min clamp",
            )?)),
            Some("max") => Ok(RosettaCommand::FogMaxClamp(parse_f32(
                args.get(2),
                "max clamp",
            )?)),
            _ => Err("Usage: rosetta fog <near|far|min|max> <value>".into()),
        },
        "ambifog" | "ambi" => match args.get(1).map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("on" | "1") => Ok(RosettaCommand::AmbiFogEnable(true)),
            Some("off" | "0") => Ok(RosettaCommand::AmbiFogEnable(false)),
            Some("rgb" | "color") => Ok(RosettaCommand::AmbiFogRgb([
                parse_u8(args.get(2), "R")?,
                parse_u8(args.get(3), "G")?,
                parse_u8(args.get(4), "B")?,
            ])),
            Some("ambient" | "scale") => Ok(RosettaCommand::AmbientScale(parse_f32(
                args.get(2),
                "ambient scale",
            )?)),
            _ => Err("Usage: rosetta ambifog <on|off|rgb <r> <g> <b>|ambient <scale>>".into()),
        },
        "spot" | "spotl" => match args.get(1).map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("cone") => Ok(RosettaCommand::SpotConeDeg(parse_f32(
                args.get(2),
                "cone deg",
            )?)),
            Some("range") => Ok(RosettaCommand::SpotRange(parse_f32(
                args.get(2),
                "range mm",
            )?)),
            Some("near") => Ok(RosettaCommand::SpotNear(parse_f32(args.get(2), "near mm")?)),
            Some("far") => Ok(RosettaCommand::SpotFar(parse_f32(args.get(2), "far mm")?)),
            Some("rgb" | "color") => Ok(RosettaCommand::SpotRgb([
                parse_f32(args.get(2), "R")?,
                parse_f32(args.get(3), "G")?,
                parse_f32(args.get(4), "B")?,
            ])),
            _ => Err("Usage: rosetta spot <cone|range|near|far|rgb> <value...>".into()),
        },
        "gamma" => match args.get(1).map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("on" | "1" | "3") => Ok(RosettaCommand::GammaEnable(true)),
            Some("off" | "0") => Ok(RosettaCommand::GammaEnable(false)),
            Some("rgb") => Ok(RosettaCommand::GammaRgb([
                parse_u8(args.get(2), "R")?,
                parse_u8(args.get(3), "G")?,
                parse_u8(args.get(4), "B")?,
            ])),
            _ => Err("Usage: rosetta gamma <on|off|rgb <r> <g> <b>>".into()),
        },
        "noise" | "grain" => match args.get(1).map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("on" | "1") => Ok(RosettaCommand::NoiseEnable(true)),
            Some("off" | "0") => Ok(RosettaCommand::NoiseEnable(false)),
            Some("intensity" | "int") => Ok(RosettaCommand::NoiseIntensity(parse_u8(
                args.get(2),
                "intensity",
            )?)),
            _ => Err("Usage: rosetta noise <on|off|intensity <0..255>>".into()),
        },
        _ => {
            Err("Usage: rosetta <on|off|reset|status|fog|ambifog|spot|gamma|noise> ...".to_string())
        }
    }
}

impl RosettaTunerState {
    /// Applies a parsed [`RosettaCommand`] with authentic `SLPM_123.45` clamping and returns a
    /// human-readable confirmation string for the Dev Console.
    pub fn apply_command(&mut self, cmd: RosettaCommand) -> String {
        match cmd {
            RosettaCommand::Status => return self.status_summary(),
            RosettaCommand::SetActive(on) => self.active = on,
            RosettaCommand::Reset => self.reset(),
            RosettaCommand::FogNear(v) => {
                self.active = true;
                self.fog.fog_near_mm =
                    Some(v.clamp(ROSETTA_FOG_NEAR_MIN_MM, ROSETTA_FOG_FAR_MAX_MM - 5.0));
            }
            RosettaCommand::FogFar(v) => {
                self.active = true;
                self.fog.fog_far_mm =
                    Some(v.clamp(ROSETTA_FOG_NEAR_MIN_MM + 5.0, ROSETTA_FOG_FAR_MAX_MM));
            }
            RosettaCommand::FogMinClamp(v) => {
                self.active = true;
                self.fog.fog_min_clamp =
                    Some(v.clamp(ROSETTA_FOG_CLAMP_MIN, ROSETTA_FOG_CLAMP_MAX - 0.1));
            }
            RosettaCommand::FogMaxClamp(v) => {
                self.active = true;
                self.fog.fog_max_clamp =
                    Some(v.clamp(ROSETTA_FOG_CLAMP_MIN + 0.1, ROSETTA_FOG_CLAMP_MAX));
            }
            RosettaCommand::AmbiFogEnable(on) => {
                self.active = true;
                self.ambifog.fog_enable = Some(on);
            }
            RosettaCommand::AmbiFogRgb(rgb) => {
                self.active = true;
                self.ambifog.fog_color_rgb = Some(rgb);
            }
            RosettaCommand::AmbientScale(s) => {
                self.active = true;
                self.ambifog.ambient_scale =
                    Some(s.clamp(ROSETTA_AMBIENT_SCALE_MIN, ROSETTA_AMBIENT_SCALE_MAX));
            }
            RosettaCommand::SpotConeDeg(deg) => {
                self.active = true;
                self.spot_light.outer_cone_rad = Some(
                    deg.to_radians()
                        .clamp(ROSETTA_SPOT_CONE_MIN_RAD, ROSETTA_SPOT_CONE_MAX_RAD),
                );
            }
            RosettaCommand::SpotRange(r) => {
                self.active = true;
                self.spot_light.range_mm =
                    Some(r.clamp(ROSETTA_SPOT_RANGE_MIN_MM, ROSETTA_SPOT_RANGE_MAX_MM));
            }
            RosettaCommand::SpotNear(n) => {
                self.active = true;
                self.spot_light.spot_near_mm = Some(n.max(ROSETTA_SPOT_NEAR_MIN_MM));
            }
            RosettaCommand::SpotFar(f) => {
                self.active = true;
                self.spot_light.spot_far_mm = Some(f.max(ROSETTA_SPOT_NEAR_MIN_MM + 50.0));
            }
            RosettaCommand::SpotRgb([r, g, b]) => {
                self.active = true;
                self.spot_light.color_rgb = Some([r.max(0.0), g.max(0.0), b.max(0.0)]);
            }
            RosettaCommand::GammaEnable(on) => {
                self.active = true;
                self.gamma.mode = if on { ROSETTA_GAMMA_MODE_ACTIVE } else { 0 };
            }
            RosettaCommand::GammaRgb([r, g, b]) => {
                self.active = true;
                self.gamma.mode = ROSETTA_GAMMA_MODE_ACTIVE;
                self.gamma.rgb = [
                    r.clamp(ROSETTA_GAMMA_BYTE_MIN, ROSETTA_GAMMA_BYTE_MAX),
                    g.clamp(ROSETTA_GAMMA_BYTE_MIN, ROSETTA_GAMMA_BYTE_MAX),
                    b.clamp(ROSETTA_GAMMA_BYTE_MIN, ROSETTA_GAMMA_BYTE_MAX),
                ];
            }
            RosettaCommand::NoiseEnable(on) => {
                self.active = true;
                self.noise.enabled = Some(on);
            }
            RosettaCommand::NoiseIntensity(u) => {
                self.active = true;
                self.noise.enabled = Some(true);
                self.noise.intensity_u8 = Some(u);
            }
        }
        self.status_summary()
    }
}
