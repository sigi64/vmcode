use std::path::{Path, PathBuf};
use std::{env, fs};

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;

pub const EXAMPLE: &str = include_str!("../config.example.toml");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub host: String,
    pub roots: Vec<String>,
    #[serde(default)]
    pub folders: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default = "default_hidden_branches")]
    pub hidden_branches: Vec<String>,
    #[serde(default = "default_depth")]
    pub max_depth: u32,
}

fn default_hidden_branches() -> Vec<String> {
    vec!["backup/*".to_owned()]
}

fn default_depth() -> u32 {
    7
}

/// `$variable/vmcode`, or `~/fallback/vmcode` when the variable is not set.
pub fn xdg_dir(variable: &str, fallback: &str) -> Result<PathBuf> {
    let base = match env::var_os(variable).filter(|value| !value.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env::var_os("HOME").context("HOME is not set")?).join(fallback),
    };
    Ok(base.join("vmcode"))
}

fn config_path() -> Result<PathBuf> {
    Ok(xdg_dir("XDG_CONFIG_HOME", ".config")?.join("config.toml"))
}

/// Whether this is the VM, where vmcode opens files on the desktop.
pub fn inside_vm() -> Result<bool> {
    let Ok(text) = fs::read_to_string(config_path()?) else {
        return Ok(false);
    };
    let table: toml::Table = text.parse().context("invalid config.toml")?;
    Ok(table.get("inside_vm").and_then(toml::Value::as_bool) == Some(true))
}

/// Mark this machine as the VM unless it is configured already.
pub fn mark_vm() -> Result<()> {
    let path = config_path()?;
    if !path.exists() {
        create(
            &path,
            "# Files are opened on the desktop connected to this VM.\ninside_vm = true\n",
        )?;
    }
    Ok(())
}

impl Config {
    /// Load the configuration, creating it from the example on the first run.
    pub fn load() -> Result<Self> {
        let path = config_path()?;
        if !path.exists() {
            create(&path, EXAMPLE).with_context(|| format!("cannot create {}", path.display()))?;
            bail!("created {}, set your SSH host there", path.display());
        }
        let text =
            fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("invalid {}", path.display()))
    }

    fn parse(text: &str) -> Result<Self> {
        let config: Self = toml::from_str(text)?;
        ensure!(
            !config.host.is_empty() && !config.host.starts_with('-'),
            "host must be an SSH host name"
        );
        for path in config.roots.iter().chain(&config.folders) {
            ensure!(
                path == "~" || path.starts_with("~/") || path.starts_with('/'),
                "remote path {path:?} must start with ~/ or /"
            );
        }
        Ok(config)
    }
}

fn create(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_is_valid() {
        let config = Config::parse(EXAMPLE).expect("BUG: invalid example");
        assert_eq!(config.host, "my-vm");
        assert_eq!(config.max_depth, 7);
    }

    #[test]
    fn rejects_relative_paths_and_option_like_hosts() {
        assert!(Config::parse("host = 'vm'\nroots = ['work']").is_err());
        assert!(Config::parse("host = '-oProxyCommand=x'\nroots = ['~']").is_err());
    }
}
