use anyhow::{Context, Result};
use nixlauncher::{auth_msa, config::Ini, net, pipeline, platform};
use std::fs;
use std::path::{Path, PathBuf};

fn config_path() -> Result<PathBuf> {
    if let Ok(path) = std::env::var("NIXLAUNCHER_MSA_CONFIG") {
        return Ok(PathBuf::from(path));
    }
    if let Ok(exe) = std::env::current_exe() {
        let beside = exe.parent().unwrap_or(&exe).join("config-msa.ini");
        if beside.is_file() {
            return Ok(beside);
        }
    }
    Ok(platform::data_root()?.join("config-msa.ini"))
}

fn load_config(path: &Path) -> Result<Ini> {
    if !path.is_file() {
        Ini::write(path, &[("width", "854"), ("height", "480")])
            .with_context(|| format!("failed to create {}", path.display()))?;
        println!("[config] template created at {}", path.display());
    }
    let text = fs::read_to_string(path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    Ok(Ini::parse(&text))
}

fn main() {
    platform::clear_console();
    if let Err(err) = real_main() {
        println!();
        println!("[ERROR] {err:#}");
        if let Ok(root) = platform::data_root() {
            let _ = fs::write(root.join("error.log"), format!("{err:#}\n"));
        }
        std::process::exit(1);
    }
}

fn real_main() -> Result<()> {
    let path = config_path()?;
    let ini = load_config(&path)?;
    let width = ini
        .get("width")
        .and_then(|value| value.parse().ok())
        .unwrap_or(854);
    let height = ini
        .get("height")
        .and_then(|value| value.parse().ok())
        .unwrap_or(480);
    let root = platform::data_root()?;
    fs::create_dir_all(&root)?;
    let client = net::http_client();
    let session = auth_msa::session(&client, &root)?;

    let options = pipeline::Options {
        nickname: session.name.clone(),
        skin: None,
        width,
        height,
        game_dir: None,
        check: false,
        prepare_only: false,
        detached: true,
        msa_session: Some(session),
    };
    pipeline::run(&options)
}
