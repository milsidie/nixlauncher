use crate::archive;
use crate::net::{self, Expected, Task};
use crate::platform;
use anyhow::{bail, Context, Result};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use reqwest::blocking::Client;
use serde_json::Value;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
const RELEASE_TAG: &str = "nightly-2026-11-22-f1bb66f";
const MAX_ASSET_BYTES: u64 = 160 * 1024 * 1024;
const RELEASE_KEY_HEX: &str = "314e2888841c0b1919bdbc128e35eced2c920ae33acb0450de719a258646d20c";
const RUNTIME_INDEX: &str =
    "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const RESOURCES_URL: &str = "https://resources.download.minecraft.net";
fn release_tag() -> String {
    std::env::var("NIXLAUNCHER_HORIZON_TAG")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| RELEASE_TAG.to_owned())
}
pub struct Paths {
    pub root: PathBuf,
    pub horizon: PathBuf,
    pub versions: PathBuf,
    pub minecraft: PathBuf,
    pub servers: PathBuf,
    pub game: PathBuf,
}
impl Paths {
    pub fn new(root: PathBuf) -> Self {
        let horizon = root.join("horizon");
        Self {
            root: root.clone(),
            versions: horizon.join("versions"),
            minecraft: horizon.join("minecraft"),
            servers: horizon.join("servers"),
            game: root.join("game"),
            horizon,
        }
    }
}
pub struct Build {
    pub tag: String,
    pub dir: PathBuf,
    pub client: PathBuf,
    pub prepare: PathBuf,
    pub resources: PathBuf,
}
pub fn signed_asset_hash(client: &Client) -> Result<(String, String)> {
    let sums = net::get_bytes(client, platform::SIGNED_SUMS_URL)?;
    let sigs = net::get_text(client, platform::SIGNED_SIG_URL)?;
    verify_signature(&release_tag(), &sums, &sigs)?;
    let asset = platform::game_asset_name()?;
    let text = String::from_utf8_lossy(&sums);
    let checksum = checksum_for(&text, asset)
        .with_context(|| format!("{asset} is missing from the signed list"))?
        .to_owned();
    Ok((checksum, asset.to_owned()))
}
fn verify_signature(tag: &str, sums: &[u8], sigs: &str) -> Result<()> {
    let raw_key: [u8; 32] = hex::decode(RELEASE_KEY_HEX)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("invalid Horizon release key"))?;
    let key = VerifyingKey::from_bytes(&raw_key)?;
    let mut message = format!("horizon release {tag}\n").into_bytes();
    message.extend_from_slice(sums);
    for line in sigs.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Ok(bytes) = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, line)
        {
            if bytes.len() != 64 {
                continue;
            }
            if let Ok(signature) = Signature::from_slice(&bytes) {
                if key.verify(&message, &signature).is_ok() {
                    return Ok(());
                }
            }
        }
    }
    bail!("Horizon release signature verification failed — installation stopped")
}
fn checksum_for<'a>(sums: &'a str, file: &str) -> Option<&'a str> {
    for line in sums.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(name)) = (parts.next(), parts.next()) else {
            continue;
        };
        let name = name.strip_prefix('*').unwrap_or(name);
        if name == file && hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash);
        }
    }
    None
}
fn tag_for_build(sha256: &str) -> String {
    format!("nightly-{}", &sha256[..12])
}
fn find_dir_with(root: &Path, file: &str, depth: u32) -> Option<PathBuf> {
    if root.join(file).is_file() {
        return Some(root.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    for entry in fs::read_dir(root).ok()?.flatten() {
        if !entry.file_type().ok()?.is_dir() {
            continue;
        }
        if let Some(found) = find_dir_with(&entry.path(), file, depth - 1) {
            return Some(found);
        }
    }
    None
}
fn find_java_home(root: &Path, depth: u32) -> Option<PathBuf> {
    if root.join(platform::JAVA_REL).is_file() {
        return Some(root.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    for entry in fs::read_dir(root).ok()?.flatten() {
        if !entry.file_type().ok()?.is_dir() {
            continue;
        }
        if let Some(found) = find_java_home(&entry.path(), depth - 1) {
            return Some(found);
        }
    }
    None
}
pub fn ensure_build(
    client: &Client,
    paths: &Paths,
    expected_hash: &str,
    asset_name: &str,
) -> Result<Build> {
    fs::create_dir_all(&paths.versions)?;
    if expected_hash.len() != 64 || !expected_hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        bail!("invalid signed build SHA-256");
    }
    let tag = tag_for_build(expected_hash);
    let dir = paths.versions.join(&tag);
    let client_exe = dir.join(platform::CLIENT_NAME);
    let prepare_exe = dir.join(platform::PREPARE_NAME);
    if dir.join(".installed").is_file() && client_exe.is_file() && prepare_exe.is_file() {
        println!("  build already installed: {tag}");
        let resources = resources_for(&dir, "26.3");
        return Ok(Build {
            tag,
            dir,
            client: client_exe,
            prepare: prepare_exe,
            resources,
        });
    }
    println!("  downloading {asset_name} from {}", platform::MIRROR);
    let archive = paths.versions.join(format!(".{asset_name}.download"));
    let _ = fs::remove_file(&archive);
    let progress = |loaded: u64, total: u64| {
        print!(
            "\r  downloading: {} / {} MB",
            loaded / 1_048_576,
            (total / 1_048_576).max(2)
        );
        let _ = std::io::stdout().flush();
    };
    net::download(
        client,
        &platform::asset_url(asset_name),
        &archive,
        Expected::Sha256(expected_hash),
        MAX_ASSET_BYTES,
        None,
        Some(&progress),
    )?;
    println!();
    println!("  unpacking Horizon ...");
    let tmp = paths.versions.join(format!(".{tag}.unpacking"));
    archive::extract_tar_gz(&archive, &tmp)?;
    let top = find_dir_with(&tmp, platform::CLIENT_NAME, 3)
        .with_context(|| format!("{} is missing from the archive", platform::CLIENT_NAME))?;
    fs::write(top.join(".installed"), b"")?;
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::rename(&top, &dir)?;
    let _ = fs::remove_dir_all(&tmp);
    let _ = fs::remove_file(&archive);
    println!("  installed build {tag}");
    let client = dir.join(platform::CLIENT_NAME);
    let prepare = dir.join(platform::PREPARE_NAME);
    let resources = resources_for(&dir, "26.3");
    Ok(Build {
        tag,
        dir,
        client,
        prepare,
        resources,
    })
}
fn resources_for(dir: &Path, minecraft: &str) -> PathBuf {
    dir.join(".local").join("horizon-client").join(minecraft)
}
fn run_collect(exe: &Path, args: &[&str]) -> Result<(i32, String)> {
    let output = Command::new(exe)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .with_context(|| format!("failed to start {}", exe.display()))?;
    Ok((
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}
pub fn prepare_info(prepare: &Path) -> Result<(String, u32)> {
    let (code, out) = run_collect(prepare, &["--launch-api"])?;
    if code != 0 {
        bail!("horizon-prepare --launch-api exited with code {code}");
    }
    let json: Value = serde_json::from_str(&out)
        .with_context(|| "horizon-prepare returned an unexpected --launch-api response")?;
    let api = json["launch_api"].as_str().unwrap_or("");
    if !api.starts_with("0.1.") {
        bail!("this Horizon build uses Launch API {api}, but the launcher supports 0.1.x");
    }
    let minecraft = json["minecraft"]
        .as_str()
        .map(str::to_owned)
        .context("horizon-prepare did not report a Minecraft version")?;
    if minecraft.is_empty()
        || minecraft.len() > 64
        || !minecraft
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-' | b'+'))
    {
        bail!("horizon-prepare reported an invalid Minecraft version: {minecraft}");
    }
    let java_major = json["java_major"]
        .as_u64()
        .context("horizon-prepare did not report a Java version")? as u32;
    Ok((minecraft, java_major))
}
fn rules_allow(rules: Option<&Value>) -> bool {
    let Some(array) = rules.and_then(Value::as_array) else {
        return true;
    };
    let mut allowed = false;
    for rule in array {
        let os = &rule["os"];
        if !os.is_null() {
            let name = os["name"].as_str().unwrap_or("");
            let arch = os["arch"].as_str().unwrap_or("");
            let matches = match platform::ARCH {
                "x86_64" => name == "linux" && matches!(arch, "" | "x86_64" | "amd64"),
                "aarch64" => name == "linux" && matches!(arch, "" | "arm64" | "aarch64"),
                _ => false,
            };
            if !matches {
                continue;
            }
        }
        if let Some(features) = rule["features"].as_object() {
            if features.values().any(|v| v.as_bool().unwrap_or(false)) {
                continue;
            }
        }
        match rule["action"].as_str().unwrap_or("") {
            "allow" => allowed = true,
            "disallow" => allowed = false,
            _ => {}
        }
    }
    allowed
}
fn add_task(tasks: &mut Vec<Task>, download: &Value, dest: &Path) {
    let (Some(url), Some(sha1)) = (download["url"].as_str(), download["sha1"].as_str()) else {
        return;
    };
    tasks.push(Task {
        url: url.to_owned(),
        dest: dest.to_path_buf(),
        sha1: sha1.to_owned(),
        size: download["size"].as_u64().unwrap_or(0),
    });
}
pub fn install_minecraft_files(
    client: &Client,
    paths: &Paths,
    build: &Build,
    version: &str,
) -> Result<Value> {
    let lock: Value = serde_json::from_slice(
        &fs::read(build.dir.join("research-lock.json"))
            .with_context(|| "research-lock.json is missing from the Horizon build")?,
    )?;
    let pinned = &lock["minecraft"];
    if pinned["version"].as_str() != Some(version) {
        bail!("this Horizon build targets a different Minecraft version");
    }
    let manifest_sha1 = pinned["manifest_sha1"]
        .as_str()
        .context("research-lock.json has no manifest_sha1")?;
    let version_dir = paths.minecraft.join("versions").join(version);
    let version_json = version_dir.join(format!("{version}.json"));
    let marker = paths.minecraft.join(format!("complete-{}.json", build.tag));
    if marker.is_file()
        && version_json.is_file()
        && version_dir.join(format!("{version}.jar")).is_file()
        && paths.servers.join(version).join("server.jar").is_file()
    {
        if let Ok(saved) = serde_json::from_str::<Value>(&fs::read_to_string(&marker)?) {
            if saved["version"].as_str() == Some(version)
                && saved["tag"].as_str() == Some(build.tag.as_str())
            {
                println!("  Minecraft files are already installed and verified");
                return Ok(serde_json::from_slice(&fs::read(&version_json)?)?);
            }
        }
    }
    let mut candidates = vec![format!(
        "https://piston-meta.mojang.com/v1/packages/{manifest_sha1}/{version}.json"
    )];
    let manifest: Value = net::get_json(client, MANIFEST_URL)?;
    if let Some(entry) = manifest["versions"]
        .as_array()
        .and_then(|list| list.iter().find(|v| v["id"].as_str() == Some(version)))
    {
        if let Some(url) = entry["url"].as_str() {
            candidates.push(url.to_owned());
        }
    }
    let mut last_error = None;
    for url in &candidates {
        match net::download(
            client,
            url,
            &version_json,
            Expected::Sha1(manifest_sha1),
            8 * 1024 * 1024,
            None,
            None,
        ) {
            Ok(_) => {
                last_error = None;
                break;
            }
            Err(err) => last_error = Some(err),
        }
    }
    if let Some(err) = last_error {
        bail!("failed to fetch version.json for {version}: {err}");
    }
    let meta: Value = serde_json::from_slice(&fs::read(&version_json)?)?;
    if let Some(want) = pinned["client_sha1"].as_str() {
        if meta["downloads"]["client"]["sha1"].as_str() != Some(want) {
            bail!("Mojang changed client.jar — wait for a new Horizon build");
        }
    }
    if let Some(want) = pinned["server_sha1"].as_str() {
        if meta["downloads"]["server"]["sha1"].as_str() != Some(want) {
            bail!("Mojang changed server.jar — wait for a new Horizon build");
        }
    }
    let mut tasks = Vec::new();
    add_task(
        &mut tasks,
        &meta["downloads"]["client"],
        &version_dir.join(format!("{version}.jar")),
    );
    add_task(
        &mut tasks,
        &meta["downloads"]["server"],
        &paths.servers.join(version).join("server.jar"),
    );
    for library in meta["libraries"].as_array().into_iter().flatten() {
        if !rules_allow(library.get("rules")) {
            continue;
        }
        let artifact = &library["downloads"]["artifact"];
        let Some(rel) = artifact["path"].as_str() else {
            continue;
        };
        let mut dest = paths.minecraft.join("libraries");
        for part in Path::new(rel).components() {
            if let Component::Normal(name) = part {
                dest.push(name);
            }
        }
        add_task(&mut tasks, artifact, &dest);
    }
    let index = &meta["assetIndex"];
    let index_id = index["id"]
        .as_str()
        .context("the Minecraft version has no assetIndex")?;
    let index_path = paths
        .minecraft
        .join("assets")
        .join("indexes")
        .join(format!("{index_id}.json"));
    let index_url = index["url"].as_str().context("assetIndex has no URL")?;
    net::download(
        client,
        index_url,
        &index_path,
        Expected::Sha1(index["sha1"].as_str().unwrap_or("")),
        8 * 1024 * 1024,
        Some(index["size"].as_u64().unwrap_or(0)),
        None,
    )?;
    let assets: Value = serde_json::from_slice(&fs::read(&index_path)?)?;
    for object in assets["objects"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
    {
        let Some(hash) = object["hash"].as_str() else {
            continue;
        };
        if hash.len() != 40 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let prefix = &hash[..2];
        add_task(
            &mut tasks,
            &serde_json::json!({
                "url": format!("{RESOURCES_URL}/{prefix}/{hash}"),
                "sha1": hash,
                "size": object["size"].as_u64().unwrap_or(0),
            }),
            &paths
                .minecraft
                .join("assets")
                .join("objects")
                .join(prefix)
                .join(hash),
        );
    }
    println!(
        "  Minecraft files: {} (SHA-1 verified for each)",
        tasks.len()
    );
    net::download_all(client, tasks, 16, "Minecraft")?;
    fs::write(
        &marker,
        serde_json::to_string(&serde_json::json!({ "tag": build.tag, "version": version }))?,
    )?;
    Ok(meta)
}
fn safe_join(root: &Path, rel: &str) -> Result<PathBuf> {
    let mut target = root.to_path_buf();
    for part in Path::new(rel).components() {
        match part {
            Component::Normal(name) => target.push(name),
            Component::CurDir => {}
            _ => bail!("unsafe path in the Java manifest: {rel}"),
        }
    }
    Ok(target)
}
pub fn ensure_java(
    client: &Client,
    paths: &Paths,
    component: Option<&str>,
    major: u32,
) -> Result<PathBuf> {
    if let (Some(component), Some(key)) = (component, platform::runtime_key()) {
        let dir = paths.horizon.join("runtime").join(component);
        if dir.join(".complete").is_file() && dir.join(platform::JAVA_REL).is_file() {
            println!("  Java {major} already installed (Mojang runtime {component})");
            return Ok(dir);
        }
        let index: Value = net::get_json(client, RUNTIME_INDEX)?;
        let maybe_url = index[key][component][0]["manifest"]["url"]
            .as_str()
            .map(str::to_owned);
        if let Some(url) = maybe_url {
            match managed_runtime_from(client, &dir, &url) {
                Ok(()) => {
                    println!("  Java {major} installed: Mojang runtime {component}");
                    return Ok(dir);
                }
                Err(err) => println!("  Mojang runtime unavailable: {err}; trying JDK"),
            }
        }
    }
    let cache = paths
        .horizon
        .join("java")
        .join(format!("microsoft-{major}"));
    if let Some(home) = find_java_home(&cache, 4) {
        println!("  Java {major} already installed: {}", home.display());
        return Ok(home);
    }
    let link = platform::jdk_url(major);
    let sidecar = net::get_text(client, &format!("{link}.sha256sum.txt"))?;
    let sum = sidecar
        .split_whitespace()
        .next()
        .context("no SHA-256 in Microsoft's response")?;
    if sum.len() != 64 || !sum.bytes().all(|c| c.is_ascii_hexdigit()) {
        bail!("invalid SHA-256 in Microsoft's response");
    }
    let archive_path = paths
        .horizon
        .join("java")
        .join(format!("microsoft-{major}.tar.gz"));
    let _ = fs::remove_file(&archive_path);
    net::download(
        client,
        &link,
        &archive_path,
        Expected::Sha256(sum),
        400 * 1024 * 1024,
        None,
        None,
    )?;
    archive::extract_tar_gz(&archive_path, &cache)?;
    let _ = fs::remove_file(&archive_path);
    find_java_home(&cache, 4).with_context(|| "downloaded Java has no bin/java")
}
fn managed_runtime_from(client: &Client, dir: &Path, url: &str) -> Result<()> {
    let manifest: Value = net::get_json(client, url)?;
    let mut tasks = Vec::new();
    for (rel, file) in manifest["files"].as_object().into_iter().flatten() {
        match file["type"].as_str().unwrap_or("") {
            "directory" => fs::create_dir_all(safe_join(dir, rel)?)?,
            "file" => {
                let raw = &file["downloads"]["raw"];
                let (Some(url), Some(sha1)) = (raw["url"].as_str(), raw["sha1"].as_str()) else {
                    continue;
                };
                tasks.push(Task {
                    url: url.to_owned(),
                    dest: safe_join(dir, rel)?,
                    sha1: sha1.to_owned(),
                    size: raw["size"].as_u64().unwrap_or(0),
                });
            }
            _ => {}
        }
    }
    fs::create_dir_all(dir)?;
    net::download_all(client, tasks, 12, "Java")?;
    fs::write(dir.join(".complete"), b"1")?;
    Ok(())
}
fn resources_ready(prepare: &Path, resources: &Path) -> bool {
    Command::new(prepare)
        .arg("--check")
        .arg("--output")
        .arg(resources)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}
pub fn prepare_resources(
    prepare: &Path,
    server_jar: &Path,
    minecraft_dir: &Path,
    java_home: &Path,
    resources: &Path,
) -> Result<()> {
    if resources_ready(prepare, resources) {
        println!("  prepared resources are already available");
        return Ok(());
    }
    let mut child = Command::new(prepare)
        .arg("--prepare")
        .arg("--server-jar")
        .arg(server_jar)
        .arg("--minecraft-dir")
        .arg(minecraft_dir)
        .arg("--java-home")
        .arg(java_home)
        .arg("--output")
        .arg(resources)
        .arg("--complete")
        .arg("--progress")
        .arg("json")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| "failed to start horizon-prepare")?;
    let stdout = child
        .stdout
        .take()
        .context("no stdout from horizon-prepare")?;
    let mut last_error = None;
    let mut last_percent = None;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(error) = value["error"].as_str() {
            last_error = Some(error.to_owned());
        }
        if let Some(fraction) = value["fraction"].as_f64() {
            let percent = (fraction * 100.0).round() as u32;
            if Some(percent) != last_percent {
                last_percent = Some(percent);
                let message = value["message"].as_str().unwrap_or("");
                print!("\r  preparing: {percent}% {message}");
                let _ = std::io::stdout().flush();
            }
        }
    }
    println!();
    let status = child.wait()?;
    if !status.success() {
        bail!(
            "horizon-prepare failed: {}",
            last_error.unwrap_or_else(|| format!("code {}", status.code().unwrap_or(-1)))
        );
    }
    Ok(())
}
fn client_args(
    build: &Build,
    game_dir: &Path,
    nickname: &str,
    width: u32,
    height: u32,
) -> Vec<String> {
    vec![
        "--resources".into(),
        build.resources.to_string_lossy().into_owned(),
        "--game-dir".into(),
        game_dir.to_string_lossy().into_owned(),
        "--home".into(),
        game_dir.to_string_lossy().into_owned(),
        "--width".into(),
        width.to_string(),
        "--height".into(),
        height.to_string(),
        "--name".into(),
        nickname.to_owned(),
    ]
}
fn command_for(
    build: &Build,
    game_dir: &Path,
    nickname: &str,
    skin_file: Option<&Path>,
    skin_model: Option<&str>,
    width: u32,
    height: u32,
) -> Command {
    let mut command = Command::new(&build.client);
    command.args(client_args(build, game_dir, nickname, width, height));
    command.current_dir(&build.dir);
    if let Some(file) = skin_file {
        command.env("HORIZON_OFFLINE_SKIN", file).env(
            "HORIZON_OFFLINE_SKIN_MODEL",
            skin_model.unwrap_or("classic"),
        );
    }
    command
}
pub fn launch(
    build: &Build,
    game_dir: &Path,
    nickname: &str,
    skin_file: Option<&Path>,
    skin_model: Option<&str>,
    width: u32,
    height: u32,
) -> Result<i32> {
    fs::create_dir_all(game_dir)?;
    let mut child = command_for(
        build, game_dir, nickname, skin_file, skin_model, width, height,
    )
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .with_context(|| format!("failed to start {}", build.client.display()))?;
    let stdout = child.stdout.take().context("no stdout from Horizon")?;
    let stderr = child.stderr.take().context("no stderr from Horizon")?;
    let out_thread = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            println!("[Horizon] {line}");
        }
    });
    let err_thread = std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            println!("[Horizon] {line}");
        }
    });
    let status = child.wait()?;
    let _ = out_thread.join();
    let _ = err_thread.join();
    Ok(status.code().unwrap_or(-1))
}
#[allow(clippy::too_many_arguments)]
pub fn launch_detached(
    build: &Build,
    game_dir: &Path,
    nickname: &str,
    skin_file: Option<&Path>,
    skin_model: Option<&str>,
    width: u32,
    height: u32,
    log: &Path,
) -> Result<()> {
    fs::create_dir_all(game_dir)?;
    if let Some(parent) = log.parent() {
        fs::create_dir_all(parent)?;
    }
    let stdout = File::create(log)?;
    let stderr = stdout.try_clone()?;
    command_for(
        build, game_dir, nickname, skin_file, skin_model, width, height,
    )
    .stdout(Stdio::from(stdout))
    .stderr(Stdio::from(stderr))
    .spawn()
    .with_context(|| format!("failed to start {}", build.client.display()))?;
    Ok(())
}

fn msa_command(build: &Build, game_dir: &Path, width: u32, height: u32) -> Command {
    let mut command = Command::new(&build.client);
    command
        .arg("--resources")
        .arg(&build.resources)
        .arg("--game-dir")
        .arg(game_dir)
        .arg("--home")
        .arg(game_dir)
        .arg("--width")
        .arg(width.to_string())
        .arg("--height")
        .arg(height.to_string())
        .arg("--session-stdin")
        .current_dir(&build.dir);
    command
}

fn write_session(mut stdin: std::process::ChildStdin, session_json: &str) -> Result<()> {
    stdin.write_all(session_json.as_bytes())?;
    stdin.flush()?;
    Ok(())
}

pub fn launch_msa(
    build: &Build,
    game_dir: &Path,
    session_json: &str,
    width: u32,
    height: u32,
) -> Result<i32> {
    fs::create_dir_all(game_dir)?;
    let mut child = msa_command(build, game_dir, width, height)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("failed to start {}", build.client.display()))?;
    let stdin = child.stdin.take().context("no stdin from Horizon")?;
    write_session(stdin, session_json)?;
    let stdout = child.stdout.take().context("no stdout from Horizon")?;
    let stderr = child.stderr.take().context("no stderr from Horizon")?;
    let out_thread = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            println!("[Horizon] {line}");
        }
    });
    let err_thread = std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            println!("[Horizon] {line}");
        }
    });
    let status = child.wait()?;
    let _ = out_thread.join();
    let _ = err_thread.join();
    Ok(status.code().unwrap_or(-1))
}

pub fn launch_msa_detached(
    build: &Build,
    game_dir: &Path,
    session_json: &str,
    width: u32,
    height: u32,
    log: &Path,
) -> Result<()> {
    fs::create_dir_all(game_dir)?;
    if let Some(parent) = log.parent() {
        fs::create_dir_all(parent)?;
    }
    let stdout = File::create(log)?;
    let stderr = stdout.try_clone()?;
    let mut child = msa_command(build, game_dir, width, height)
        .stdin(Stdio::piped())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .with_context(|| format!("failed to start {}", build.client.display()))?;
    let stdin = child.stdin.take().context("no stdin from Horizon")?;
    write_session(stdin, session_json)?;
    Ok(())
}
