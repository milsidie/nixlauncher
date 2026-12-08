use crate::{auth_msa, horizon, net, platform, skin};
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
#[derive(Clone, Debug)]
pub struct Options {
    pub nickname: String,
    pub skin: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub game_dir: Option<PathBuf>,
    pub check: bool,
    pub prepare_only: bool,
    pub detached: bool,
    pub msa_session: Option<auth_msa::Session>,
}
fn print_header(options: &Options) {
    println!("============================================================");
    println!("  NixLauncher — Minecraft 26.3 via Horizon (Rust, Linux)");
    println!("============================================================");
    println!(
        "  Nick    : {} ({})",
        options.nickname,
        if options.msa_session.is_some() {
            "licensed"
        } else {
            "offline"
        }
    );
    println!(
        "  Skin    : {}",
        options
            .skin
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "not set".into())
    );
    println!(
        "  Mode    : {}",
        if options.check {
            "check"
        } else if options.prepare_only {
            "install only"
        } else if options.detached {
            "quick launch"
        } else {
            "install + launch"
        }
    );
    println!();
}
pub fn run(options: &Options) -> Result<()> {
    print_header(options);
    if options.msa_session.is_none() {
        validate_nickname(&options.nickname)?;
    }
    let width = options.width.clamp(320, 7680);
    let height = options.height.clamp(240, 4320);
    let paths = horizon::Paths::new(platform::data_root()?);
    std::fs::create_dir_all(&paths.root)?;
    if let Some(file) = &options.skin {
        if !file.is_file() {
            bail!("skin file not found: {}", file.display());
        }
    }
    let client = net::http_client();
    if options.check {
        println!("[CHECK] 1/3  Verifying Horizon signature from the mirror ...");
        let (sha, asset) = horizon::signed_asset_hash(&client)?;
        println!("[CHECK]      signature valid, {asset}: {sha}");
        println!("[CHECK] 2/3  Checking skin ...");
        if let Some(file) = &options.skin {
            let result = skin::prepare(file, &paths.root.join("skin").join("skin.png"))?;
            println!(
                "[CHECK]      {}×{}, model {}, {}",
                result.width,
                result.height,
                result.variant,
                if result.downscaled {
                    "HD skin will be downscaled"
                } else {
                    "size is valid"
                }
            );
        } else {
            println!("[CHECK]      no skin set — using the default");
        }
        println!("[CHECK] 3/3  Done.");
        return Ok(());
    }
    println!("[1/6] Verifying Horizon signature and installing the build ...");
    let (expected_hash, asset_name) = horizon::signed_asset_hash(&client)?;
    let mut build = horizon::ensure_build(&client, &paths, &expected_hash, &asset_name)?;
    let (minecraft, java_major) = horizon::prepare_info(&build.prepare)?;
    build.resources = build
        .dir
        .join(".local")
        .join("horizon-client")
        .join(&minecraft);
    println!("      Launch API: Minecraft {minecraft}, Java {java_major}");
    println!("[2/6] Installing Minecraft {minecraft} files (Mojang) ...");
    let meta = horizon::install_minecraft_files(&client, &paths, &build, &minecraft)?;
    println!("[3/6] Checking Java {java_major} ...");
    let component = meta["javaVersion"]["component"].as_str();
    let component = if meta["javaVersion"]["majorVersion"].as_u64() == Some(java_major as u64) {
        component
    } else {
        None
    };
    let java_home = horizon::ensure_java(&client, &paths, component, java_major)?;
    println!("      JAVA_HOME: {}", java_home.display());
    println!("[4/6] Preparing Horizon resources (first time takes a few minutes) ...");
    let server_jar = paths.servers.join(&minecraft).join("server.jar");
    horizon::prepare_resources(
        &build.prepare,
        &server_jar,
        &paths.minecraft,
        &java_home,
        &build.resources,
    )?;
    println!("[5/6] Installing skin ...");
    let skin_dest = paths.root.join("skin").join("skin.png");
    let (skin_file, skin_model) = if options.msa_session.is_some() {
        println!("      skin and cape come from Mojang");
        (None, None)
    } else if let Some(file) = &options.skin {
        let result = skin::prepare(file, &skin_dest)?;
        println!(
            "      {}×{}, model {}, file: {}",
            result.width,
            result.height,
            result.variant,
            skin_dest.display()
        );
        if result.downscaled {
            println!("      HD skin downscaled to 64×64 (every k-th pixel)");
        }
        (Some(skin_dest.as_path()), Some(result.variant))
    } else {
        println!("      no skin set — Horizon will use the default");
        (None, None)
    };
    if options.prepare_only {
        println!();
        println!("[DONE] Everything is installed and prepared. Launch skipped.");
        return Ok(());
    }
    let game_dir = options
        .game_dir
        .as_deref()
        .unwrap_or_else(|| Path::new(&paths.game));
    let session_json = options.msa_session.as_ref().map(|session| {
        serde_json::json!({
            "name": session.name,
            "uuid": session.uuid,
            "access_token": session.access_token,
            "user_type": "msa",
        })
        .to_string()
    });

    if let Some(json) = &session_json {
        if options.detached {
            let log = paths.root.join("run.log");
            horizon::launch_msa_detached(&build, game_dir, json, width, height, &log)?;
            println!("[6/6] Licensed account: game started, launcher is exiting.");
            println!("      game log: {}", log.display());
            return Ok(());
        }
        println!(
            "[6/6] Starting {} with a licensed account ({}) ...",
            platform::CLIENT_NAME,
            options.nickname
        );
        let code = horizon::launch_msa(&build, game_dir, json, width, height)?;
        println!();
        if code == 0 {
            println!("[DONE] Horizon exited normally.");
        } else {
            println!("[DONE] Horizon exited with code {code}.");
        }
        return Ok(());
    }

    if options.detached {
        let log = paths.root.join("run.log");
        horizon::launch_detached(
            &build,
            game_dir,
            &options.nickname,
            skin_file,
            skin_model,
            width,
            height,
            &log,
        )?;
        println!("[6/6] Game started as a separate process, launcher is exiting.");
        println!("      game log: {}", log.display());
        return Ok(());
    }
    println!(
        "[6/6] Starting {} (nick: {}) ...",
        platform::CLIENT_NAME,
        options.nickname
    );
    println!("      skin is passed via HORIZON_OFFLINE_SKIN");
    let code = horizon::launch(
        &build,
        game_dir,
        &options.nickname,
        skin_file,
        skin_model,
        width,
        height,
    )?;
    println!();
    if code == 0 {
        println!("[DONE] Horizon exited normally.");
    } else {
        println!("[DONE] Horizon exited with code {code}.");
    }
    Ok(())
}
pub fn validate_nickname(nickname: &str) -> Result<()> {
    let valid = nickname.len() >= 3
        && nickname.len() <= 16
        && nickname
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !valid {
        bail!("nickname \"{nickname}\" is invalid: 3–16 Latin letters, digits, or _");
    }
    Ok(())
}
