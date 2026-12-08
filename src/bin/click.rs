use anyhow::{Context, Result};
use nixlauncher::{pipeline, platform};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
#[derive(Debug, Deserialize, Serialize)]
struct Config {
    nickname: String,
    #[serde(default)]
    skin: Option<String>,
    #[serde(default = "default_width")]
    width: u32,
    #[serde(default = "default_height")]
    height: u32,
}
fn default_width() -> u32 {
    854
}
fn default_height() -> u32 {
    480
}
fn config_path() -> Result<PathBuf> {
    if let Ok(path) = std::env::var("NIXLAUNCHER_CONFIG") {
        return Ok(PathBuf::from(path));
    }
    if let Ok(exe) = std::env::current_exe() {
        let beside = exe.parent().unwrap_or(&exe).join("config.json");
        if beside.is_file() {
            return Ok(beside);
        }
    }
    Ok(platform::data_root()?.join("config.json"))
}
fn load_config(path: &PathBuf) -> Result<Config> {
    if !path.is_file() {
        let cfg = Config {
            nickname: "Marsedev".to_owned(),
            skin: Some("companion.png".to_owned()),
            width: default_width(),
            height: default_height(),
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, serde_json::to_string_pretty(&cfg)?)?;
        println!("[настройки] создан {}", path.display());
        return Ok(cfg);
    }
    let text = fs::read_to_string(path)
        .with_context(|| format!("не удалось прочитать {}", path.display()))?;
    serde_json::from_str(&text)
        .with_context(|| format!("некорректный config.json: {}", path.display()))
}
fn resolve_skin(value: Option<String>, config: &Path) -> Option<PathBuf> {
    value.map(|raw| {
        let path = PathBuf::from(&raw);
        if path.is_absolute() {
            path
        } else {
            config.parent().unwrap_or(config).join(path)
        }
    })
}
fn main() {
    platform::clear_console();
    if let Err(err) = real_main() {
        println!();
        println!("[ОШИБКА] {err:#}");
        if let Ok(root) = platform::data_root() {
            let _ = fs::write(root.join("error.log"), format!("{err:#}\n"));
        }
        std::process::exit(1);
    }
}
fn real_main() -> Result<()> {
    let path = config_path()?;
    let config = load_config(&path)?;
    let skin = resolve_skin(config.skin, &path);
    println!(
        "[настройки] {} / {}",
        config.nickname,
        skin.as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "без скина".into())
    );
    let options = pipeline::Options {
        nickname: config.nickname,
        skin,
        width: config.width,
        height: config.height,
        game_dir: None,
        check: false,
        prepare_only: false,
        detached: true,
        msa_session: None,
    };
    pipeline::run(&options)
}
