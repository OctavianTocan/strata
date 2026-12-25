//! Settings the person can edit: `~/.strata/config.json`.
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, os::unix::fs::OpenOptionsExt, path::{Path, PathBuf}};

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    /// Shown on the phone next to entries from this computer.
    pub name: String,
    /// A server that passes the lines on when two routers don't let them through. Not needed, and empty unless the person has one.
    #[serde(default)]
    pub relay: String,
    #[serde(default)]
    pub relay_token: String,
    /// Take screenshots (Mac only).
    pub screen: bool,
    /// Bundle ids of apps that are left out of every screenshot.
    pub hide_apps: Vec<String>,
    /// Which conversations may be read: "codex", "claude", "t3".
    pub conversations: Vec<String>,
    /// Conversations that ended before this time (unix seconds) are ignored.
    pub conversations_since: i64,
}

pub const HIDE_APPS: &[&str] = &[
    "com.apple.Passwords", "com.apple.keychainaccess", "com.1password.1password", "com.agilebits.onepassword7",
    "com.bitwarden.desktop", "org.keepassxc.keepassxc", "com.dashlane.dashlanephonefinal", "com.lastpass.LastPass",
    "me.proton.pass.electron",
];

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").expect("HOME is not set"))
}

pub fn dir() -> PathBuf {
    let dir = home().join(".strata");
    if !dir.exists() {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).expect("cannot create ~/.strata");
    }
    dir
}

/// The name of the home folder, which is not the name of anything the person works on.
pub fn user() -> String {
    home().file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Writes a file only this person can read, replacing the old one in a single step.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(fs::rename(tmp, path)?)
}

impl Config {
    fn path() -> PathBuf {
        dir().join("config.json")
    }

    pub fn load() -> Result<Self> {
        let bytes = fs::read(Self::path()).context("Strata is not set up yet. Run: strata setup")?;
        serde_json::from_slice(&bytes).context("~/.strata/config.json cannot be read")
    }

    pub fn save(&self) -> Result<()> {
        write_private(&Self::path(), &serde_json::to_vec_pretty(self)?)
    }

    pub fn reads(&self, source: &str) -> bool {
        self.conversations.iter().any(|s| s == source)
    }
}
