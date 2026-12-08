use anyhow::{bail, Result};
use std::io::Write;
use std::path::PathBuf;
pub const ARCH: &str = if cfg!(target_arch = "x86_64") {
    "x86_64"
} else if cfg!(target_arch = "aarch64") {
    "aarch64"
} else {
    "unsupported"
};
pub fn game_asset_name() -> Result<&'static str> {
    match ARCH {
        "x86_64" => Ok("horizon-linux-x86_64.tar.gz"),
        "aarch64" => Ok("horizon-linux-aarch64.tar.gz"),
        other => bail!("Horizon не собирается под архитектуру {other}"),
    }
}
pub const SIGNED_SUMS_URL: &str = "https://dl.playhorizon.dev/nightly/SHA256SUMS";
pub const SIGNED_SIG_URL: &str = "https://dl.playhorizon.dev/nightly/SHA256SUMS.v2.sig";
pub const MIRROR: &str = "https://dl.playhorizon.dev";
pub fn asset_url(name: &str) -> String {
    format!("{MIRROR}/nightly/{name}")
}
pub const CLIENT_NAME: &str = "horizon-client";
pub const PREPARE_NAME: &str = "horizon-prepare";
pub const JAVA_REL: &str = "bin/java";
pub fn runtime_key() -> Option<&'static str> {
    match ARCH {
        "x86_64" => Some("linux"),
        _ => None,
    }
}
pub fn jdk_arch() -> &'static str {
    match ARCH {
        "aarch64" => "aarch64",
        _ => "x64",
    }
}
pub fn jdk_url(major: u32) -> String {
    format!(
        "https://aka.ms/download-jdk/microsoft-jdk-{major}-linux-{}.tar.gz",
        jdk_arch()
    )
}
pub fn data_root() -> Result<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| {
                PathBuf::from(home).join(".local").join("share")
            })
        })
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .ok_or_else(|| anyhow::anyhow!("не заданы XDG_DATA_HOME и HOME"))?;
    Ok(base.join("nixlauncher"))
}
pub fn clear_console() {
    print!("\x1b[2J\x1b[H");
    let _ = std::io::stdout().flush();
    let _ = std::process::Command::new("clear").status();
}
