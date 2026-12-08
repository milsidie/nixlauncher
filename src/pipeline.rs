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
    println!("  NixLauncher — Minecraft 26.3 через Horizon (Rust, Linux)");
    println!("============================================================");
    println!(
        "  Ник    : {} ({})",
        options.nickname,
        if options.msa_session.is_some() {
            "лицензионный"
        } else {
            "офлайн"
        }
    );
    println!(
        "  Скин   : {}",
        options
            .skin
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "не указан".into())
    );
    println!(
        "  Режим  : {}",
        if options.check {
            "проверка"
        } else if options.prepare_only {
            "установка без запуска"
        } else if options.detached {
            "быстрый запуск"
        } else {
            "установка + запуск"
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
            bail!("файл скина не найден: {}", file.display());
        }
    }
    let client = net::http_client();
    if options.check {
        println!("[ПРОВЕРКА] 1/3  Проверяю подпись Horizon на зеркале ...");
        let (sha, asset) = horizon::signed_asset_hash(&client)?;
        println!("[ПРОВЕРКА]      подпись верна, {asset}: {sha}");
        println!("[ПРОВЕРКА] 2/3  Проверяю скин ...");
        if let Some(file) = &options.skin {
            let result = skin::prepare(file, &paths.root.join("skin").join("skin.png"))?;
            println!(
                "[ПРОВЕРКА]      {}×{}, модель {}, {}",
                result.width,
                result.height,
                result.variant,
                if result.downscaled {
                    "HD скин будет уменьшен"
                } else {
                    "размер подходит"
                }
            );
        } else {
            println!("[ПРОВЕРКА]      скин не указан — будет стандартный");
        }
        println!("[ПРОВЕРКА] 3/3  Готово.");
        return Ok(());
    }
    println!("[1/6] Проверяю подпись Horizon и устанавливаю сборку ...");
    let (expected_hash, asset_name) = horizon::signed_asset_hash(&client)?;
    let mut build = horizon::ensure_build(&client, &paths, &expected_hash, &asset_name)?;
    let (minecraft, java_major) = horizon::prepare_info(&build.prepare)?;
    build.resources = build
        .dir
        .join(".local")
        .join("horizon-client")
        .join(&minecraft);
    println!("      Launch API: Minecraft {minecraft}, Java {java_major}");
    println!("[2/6] Устанавливаю файлы Minecraft {minecraft} (Mojang) ...");
    let meta = horizon::install_minecraft_files(&client, &paths, &build, &minecraft)?;
    println!("[3/6] Проверяю Java {java_major} ...");
    let component = meta["javaVersion"]["component"].as_str();
    let component = if meta["javaVersion"]["majorVersion"].as_u64() == Some(java_major as u64) {
        component
    } else {
        None
    };
    let java_home = horizon::ensure_java(&client, &paths, component, java_major)?;
    println!("      JAVA_HOME: {}", java_home.display());
    println!("[4/6] Подготавливаю ресурсы Horizon (первый раз — несколько минут) ...");
    let server_jar = paths.servers.join(&minecraft).join("server.jar");
    horizon::prepare_resources(
        &build.prepare,
        &server_jar,
        &paths.minecraft,
        &java_home,
        &build.resources,
    )?;
    println!("[5/6] Устанавливаю скин ...");
    let skin_dest = paths.root.join("skin").join("skin.png");
    let (skin_file, skin_model) = if options.msa_session.is_some() {
        println!("      скин и плащ приходят от Mojang");
        (None, None)
    } else if let Some(file) = &options.skin {
        let result = skin::prepare(file, &skin_dest)?;
        println!(
            "      {}×{}, модель {}, файл: {}",
            result.width,
            result.height,
            result.variant,
            skin_dest.display()
        );
        if result.downscaled {
            println!("      HD-скин уменьшен до 64×64 (каждый k-й пиксель)");
        }
        (Some(skin_dest.as_path()), Some(result.variant))
    } else {
        println!("      скин не указан — Horizon покажет стандартный");
        (None, None)
    };
    if options.prepare_only {
        println!();
        println!("[ГОТОВО] Всё установлено и подготовлено. Запуск пропущен.");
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
            println!("[6/6] Лицензионный аккаунт: игра запущена, лаунчер завершается.");
            println!("      журнал игры: {}", log.display());
            return Ok(());
        }
        println!(
            "[6/6] Запускаю {} с лицензионным аккаунтом ({}) ...",
            platform::CLIENT_NAME,
            options.nickname
        );
        let code = horizon::launch_msa(&build, game_dir, json, width, height)?;
        println!();
        if code == 0 {
            println!("[ГОТОВО] Horizon закрылся нормально.");
        } else {
            println!("[ГОТОВО] Horizon завершился с кодом {code}.");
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
        println!("[6/6] Игра запущена отдельным процессом, лаунчер завершается.");
        println!("      журнал игры: {}", log.display());
        return Ok(());
    }
    println!(
        "[6/6] Запускаю {} (ник: {}) ...",
        platform::CLIENT_NAME,
        options.nickname
    );
    println!("      скин передаётся через HORIZON_OFFLINE_SKIN");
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
        println!("[ГОТОВО] Horizon закрылся нормально.");
    } else {
        println!("[ГОТОВО] Horizon завершился с кодом {code}.");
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
        bail!("ник «{nickname}» не подходит: 3–16 латинских букв, цифр или _");
    }
    Ok(())
}
