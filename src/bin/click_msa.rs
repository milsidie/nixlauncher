use anyhow::{Context, Result};
use nixlauncher::{auth_msa, net, pipeline, platform};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Deserialize, Serialize)]
struct Config {
    #[serde(default)]
    nickname: String,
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
    if let Ok(path) = std::env::var("NIXLAUNCHER_MSA_CONFIG") {
        return Ok(PathBuf::from(path));
    }
    if let Ok(exe) = std::env::current_exe() {
        let beside = exe.parent().unwrap_or(&exe).join("config-msa.json");
        if beside.is_file() {
            return Ok(beside);
        }
    }
    Ok(platform::data_root()?.join("config-msa.json"))
}

fn load_config(path: &PathBuf) -> Result<Config> {
    if path.is_file() {
        let text = fs::read_to_string(path)
            .with_context(|| format!("не удалось прочитать {}", path.display()))?;
        return serde_json::from_str(&text)
            .with_context(|| format!("некорректный config-msa.json: {}", path.display()));
    }
    let cfg = Config {
        nickname: String::new(),
        width: default_width(),
        height: default_height(),
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_string_pretty(&cfg)?)?;
    println!("[настройки] создан {}", path.display());
    Ok(cfg)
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
    let root = platform::data_root()?;
    fs::create_dir_all(&root)?;
    let client = net::http_client();
    let session = auth_msa::session(&client, &root)?;

    let options = pipeline::Options {
        nickname: session.name.clone(),
        skin: None,
        width: config.width,
        height: config.height,
        game_dir: None,
        check: false,
        prepare_only: false,
        detached: true,
        msa_session: Some(session),
    };
    pipeline::run(&options)
}
