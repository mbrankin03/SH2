//! Argument parsing helpers for `cli_trainer`.

#[cfg(target_os = "linux")]
use std::net::SocketAddr;

use crate::{BridgeError, Result};

/// Parse a `x,y,z` comma-separated 3D vector in PS2 millimeters.
pub fn parse_vec3(raw: &str) -> Result<[f32; 3]> {
    let parts: Vec<&str> = raw.split(',').collect();
    if parts.len() != 3 {
        return Err(BridgeError::InvalidArgs(format!(
            "expected `x,y,z`, got `{raw}`"
        )));
    }
    let x = parts[0]
        .trim()
        .parse::<f32>()
        .map_err(|_| BridgeError::InvalidArgs(format!("invalid x float `{}`", parts[0])))?;
    let y = parts[1]
        .trim()
        .parse::<f32>()
        .map_err(|_| BridgeError::InvalidArgs(format!("invalid y float `{}`", parts[1])))?;
    let z = parts[2]
        .trim()
        .parse::<f32>()
        .map_err(|_| BridgeError::InvalidArgs(format!("invalid z float `{}`", parts[2])))?;
    Ok([x, y, z])
}

/// Parse a decimal or `0x`-prefixed hexadecimal flag bit index.
pub fn parse_bit_index(raw: &str) -> Result<usize> {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        usize::from_str_radix(hex, 16)
            .map_err(|_| BridgeError::InvalidArgs(format!("invalid hex bit `{raw}`")))
    } else {
        trimmed
            .parse::<usize>()
            .map_err(|_| BridgeError::InvalidArgs(format!("invalid bit index `{raw}`")))
    }
}

/// Parse a boolean flag (`0`/`1`/`true`/`false`/`on`/`off`).
pub fn parse_bool_flag(raw: &str) -> Result<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" => Ok(true),
        "0" | "false" | "off" => Ok(false),
        _ => Err(BridgeError::InvalidArgs(format!(
            "expected 0|1|true|false, got `{raw}`"
        ))),
    }
}

#[cfg(target_os = "linux")]
pub(super) fn parse_u32_arg(arg: Option<&String>, flag: &str) -> Result<u32> {
    let v = arg.ok_or_else(|| BridgeError::InvalidArgs(format!("{flag} requires a value")))?;
    v.parse::<u32>()
        .map_err(|_| BridgeError::InvalidArgs(format!("invalid {flag} value `{v}`")))
}

#[cfg(target_os = "linux")]
pub(super) fn parse_f32_arg(arg: Option<&String>, flag: &str) -> Result<f32> {
    let v = arg.ok_or_else(|| BridgeError::InvalidArgs(format!("{flag} requires a float")))?;
    v.parse::<f32>()
        .map_err(|_| BridgeError::InvalidArgs(format!("invalid {flag} value `{v}`")))
}

#[cfg(target_os = "linux")]
pub(super) fn parse_socket_arg(arg: Option<&String>, flag: &str) -> Result<SocketAddr> {
    let v = arg.ok_or_else(|| BridgeError::InvalidArgs(format!("{flag} requires host:port")))?;
    v.parse::<SocketAddr>()
        .map_err(|_| BridgeError::InvalidArgs(format!("invalid {flag} address `{v}`")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vec3_and_bit_indices() {
        assert_eq!(
            parse_vec3("-1250.5, 0, 4320.25").unwrap(),
            [-1250.5, 0.0, 4320.25]
        );
        assert!(parse_vec3("1,2").is_err());
        assert_eq!(parse_bit_index("37").unwrap(), 37);
        assert_eq!(parse_bit_index("0x25").unwrap(), 37);
        assert!(parse_bool_flag("1").unwrap());
        assert!(!parse_bool_flag("off").unwrap());
    }
}
