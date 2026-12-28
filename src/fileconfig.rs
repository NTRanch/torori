//! The server config file: `$XDG_CONFIG_HOME/torori/torori.toml`
//! (env-first, `~/.config` fallback), read under the flag and
//! environment overrides.
//!
//! Precedence, per setting: CLI flag > dedicated environment
//! variable (`TORORI_DATA_DIR`, `TORORI_ROOT`,
//! `TORORI_QWEN_DRIVER`) > this file > compiled-in default. A
//! missing file is not an error (defaults apply); a file that
//! exists but does not parse, or carries an unknown key, refuses
//! startup — configuration is never guessed at.

use std::path::PathBuf;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::error::{TororiError, TororiResult};

/// The behaviour settings the config file may carry. Every field
/// is optional; an absent field falls through to the default.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileConfig {
    /// Data root (shipped catalogue data); mirrors `TORORI_DATA_DIR`.
    pub data_dir: Option<String>,
    /// State root (writable runtime state); mirrors `TORORI_ROOT`.
    pub state_dir: Option<String>,
    /// Qwen3-TTS driver command prefix; mirrors `TORORI_QWEN_DRIVER`.
    pub qwen_driver: Option<String>,
    /// torori-enhance weights directory; mirrors
    /// `TORORI_ENHANCE_WEIGHTS`.
    pub enhance_weights: Option<String>,
    /// VC driver command prefix; mirrors `TORORI_VC_DRIVER`.
    pub vc_driver: Option<String>,
    /// VC converted-artefact directory; mirrors `TORORI_VC_MODELS`.
    pub vc_models: Option<String>,
}

/// The default config path for the given homes (pure, for tests):
/// `<config-home>/torori/torori.toml`, where the config home is
/// `$XDG_CONFIG_HOME` when set and non-empty, else `$HOME/.config`.
pub fn config_path(xdg: Option<&str>, home: Option<&str>) -> PathBuf {
    let base = match xdg {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => match home {
            Some(home) => PathBuf::from(home).join(".config"),
            None => PathBuf::from(".config"),
        },
    };
    base.join("torori").join("torori.toml")
}

/// Parse config text. Unknown keys and malformed TOML are refused.
pub fn parse(text: &str) -> TororiResult<FileConfig> {
    toml::from_str(text)
        .map_err(|e| TororiError::new("config", format!("torori.toml does not parse: {e}")))
}

/// Load the config file at the default location for this process.
/// The result is cached: the file is read at most once per run.
pub fn load() -> TororiResult<&'static FileConfig> {
    static CACHE: OnceLock<TororiResult<FileConfig>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let xdg = std::env::var("XDG_CONFIG_HOME").ok();
            let home = std::env::var("HOME").ok();
            let path = config_path(xdg.as_deref(), home.as_deref());
            if !path.is_file() {
                return Ok(FileConfig::default());
            }
            let text = std::fs::read_to_string(&path).map_err(|e| {
                TororiError::new("io", format!("cannot read {}: {e}", path.display()))
            })?;
            parse(&text)
        })
        .as_ref()
        .map_err(|e| TororiError {
            code: e.code,
            message: e.message.clone(),
        })
}

/// The resolved Qwen driver command: `TORORI_QWEN_DRIVER` wins;
/// the config file's `qwen_driver` is the fallback.
pub fn qwen_driver() -> TororiResult<Option<String>> {
    if let Some(value) = std::env::var_os("TORORI_QWEN_DRIVER") {
        return Ok(Some(value.to_string_lossy().into_owned()));
    }
    Ok(load()?.qwen_driver.clone())
}

/// The resolved VC driver command prefix: `TORORI_VC_DRIVER`
/// wins; the config file's `vc_driver` is the fallthrough.
pub fn vc_driver() -> TororiResult<Option<String>> {
    if let Some(value) = std::env::var_os("TORORI_VC_DRIVER") {
        return Ok(Some(value.to_string_lossy().into_owned()));
    }
    Ok(load()?.vc_driver.clone())
}

/// The resolved VC converted-artefact directory:
/// `TORORI_VC_MODELS` wins; the config file's `vc_models` is
/// the fallthrough.
pub fn vc_models() -> TororiResult<Option<String>> {
    if let Some(value) = std::env::var_os("TORORI_VC_MODELS") {
        return Ok(Some(value.to_string_lossy().into_owned()));
    }
    Ok(load()?.vc_models.clone())
}

/// The resolved torori-enhance weights directory:
/// `TORORI_ENHANCE_WEIGHTS` wins; the config file's
/// `enhance_weights` is the fallback.
pub fn enhance_weights() -> TororiResult<Option<String>> {
    if let Some(value) = std::env::var_os("TORORI_ENHANCE_WEIGHTS") {
        let value = value.to_string_lossy().into_owned();
        if !value.is_empty() {
            return Ok(Some(value));
        }
    }
    Ok(load()?.enhance_weights.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_path_prefers_xdg_home() {
        assert_eq!(
            config_path(Some("/xdg"), Some("/home/u")),
            PathBuf::from("/xdg/torori/torori.toml")
        );
    }

    #[test]
    fn config_path_falls_back_to_home_config() {
        let want = PathBuf::from("/home/u/.config/torori/torori.toml");
        assert_eq!(config_path(None, Some("/home/u")), want);
        assert_eq!(config_path(Some(""), Some("/home/u")), want);
    }

    #[test]
    fn parse_accepts_known_keys_and_refuses_unknown() {
        let cfg = parse("data_dir = \"/data\"\nqwen_driver = \"python3 drv.py\"\n").unwrap();
        assert_eq!(cfg.data_dir.as_deref(), Some("/data"));
        assert_eq!(cfg.qwen_driver.as_deref(), Some("python3 drv.py"));
        assert!(parse("bogus_key = 1\n").is_err());
        assert!(parse("not toml = =\n").is_err());
    }
}
