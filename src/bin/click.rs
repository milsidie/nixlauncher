use anyhow::{bail, Context, Result};
use nixlauncher::{config::Ini, pipeline, platform};
use std::fs;
use std::path::{Path, PathBuf};

fn config_path() -> Result<PathBuf> {
    if let Ok(path) = std::env::var("NIXLAUNCHER_CONFIG") {
        return Ok(PathBuf::from(path));
    }
    if let Ok(exe) = std::env::current_exe() {
        let beside = exe.parent().unwrap_or(&exe).join("config.ini");
        if beside.is_file() {
            return Ok(beside);
        }
    }
    Ok(platform::data_root()?.join("config.ini"))
}

fn load_config(path: &Path) -> Result<Ini> {
    if !path.is_file() {
        Ini::write(
            path,
            &[
                ("nickname", ""),
                ("skin", ""),
                ("width", "854"),
                ("height", "480"),
            ],
        )
        .with_context(|| format!("failed to create {}", path.display()))?;
        println!("[config] template created at {}", path.display());
        bail!("set nickname and skin in {} and run again", path.display());
    }
    let text = fs::read_to_string(path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    Ok(Ini::parse(&text))
}

fn resolve_skin(value: Option<&str>, config: &Path) -> Option<PathBuf> {
    value
        .filter(|raw| !raw.is_empty())
        .map(|raw| {
            let path = PathBuf::from(raw);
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
    let nickname = ini.get("nickname").unwrap_or("").trim().to_owned();
    if nickname.is_empty() {
        bail!("nickname is empty in {}", path.display());
    }
    let skin = resolve_skin(ini.get("skin"), &path);
    let width = ini
        .get("width")
        .and_then(|value| value.parse().ok())
        .unwrap_or(854);
    let height = ini
        .get("height")
        .and_then(|value| value.parse().ok())
        .unwrap_or(480);
    println!(
        "[config] {} / {}",
        nickname,
        skin
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "no skin".into())
    );
    let options = pipeline::Options {
        nickname,
        skin,
        width,
        height,
        game_dir: None,
        check: false,
        prepare_only: false,
        detached: true,
        msa_session: None,
    };
    pipeline::run(&options)
}
