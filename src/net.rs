use anyhow::{anyhow, bail, Context, Result};
use reqwest::blocking::Client;
use reqwest::header::CONTENT_LENGTH;
use serde::de::DeserializeOwned;
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
static PART_COUNTER: AtomicU64 = AtomicU64::new(0);
const CHUNK: usize = 64 * 1024;
const RETRIES: usize = 3;
pub fn http_client() -> Client {
    Client::builder()
        .user_agent("CliLauncher/0.1")
        .timeout(Duration::from_secs(120))
        .build()
        .expect("failed to build HTTP client")
}
pub fn get_bytes(client: &Client, url: &str) -> Result<Vec<u8>> {
    let response = client
        .get(url)
        .send()
        .with_context(|| format!("не удалось получить {url}"))?
        .error_for_status()
        .with_context(|| format!("сервер вернул ошибку для {url}"))?;
    Ok(response.bytes()?.to_vec())
}
pub fn get_text(client: &Client, url: &str) -> Result<String> {
    let bytes = get_bytes(client, url)?;
    String::from_utf8(bytes).with_context(|| format!("некорректный текст по адресу {url}"))
}
pub fn get_json<T: DeserializeOwned>(client: &Client, url: &str) -> Result<T> {
    let bytes = get_bytes(client, url)?;
    serde_json::from_slice(&bytes).with_context(|| format!("некорректный JSON по адресу {url}"))
}
#[derive(Clone, Copy)]
pub enum Expected<'a> {
    None,
    Sha1(&'a str),
    Sha256(&'a str),
}
impl<'a> Expected<'a> {
    fn label(&self) -> &'static str {
        match self {
            Expected::None => "нет",
            Expected::Sha1(_) => "SHA-1",
            Expected::Sha256(_) => "SHA-256",
        }
    }
}
fn file_matches(path: &Path, expected: Expected<'_>) -> bool {
    if matches!(expected, Expected::None) {
        return false;
    }
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut sha1 = Sha1::new();
    let mut sha256 = Sha256::new();
    let mut buf = [0u8; CHUNK];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                sha1.update(&buf[..n]);
                sha256.update(&buf[..n]);
            }
            Err(_) => return false,
        }
    }
    match expected {
        Expected::None => false,
        Expected::Sha1(want) => hex::encode(sha1.finalize()) == want.to_ascii_lowercase(),
        Expected::Sha256(want) => hex::encode(sha256.finalize()) == want.to_ascii_lowercase(),
    }
}
pub fn download(
    client: &Client,
    url: &str,
    dest: &Path,
    expected: Expected<'_>,
    max_bytes: u64,
    expected_size: Option<u64>,
    on_progress: Option<&dyn Fn(u64, u64)>,
) -> Result<bool> {
    if let Some(size) = expected_size {
        if fs::metadata(dest).map(|m| m.len() == size).unwrap_or(false)
            && file_matches(dest, expected)
        {
            return Ok(false);
        }
    } else if dest.is_file() && file_matches(dest, expected) {
        return Ok(false);
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("не удалось создать папку {}", parent.display()))?;
    }
    let part = dest.with_file_name(format!(
        "{}.part-{}",
        dest.file_name().unwrap_or_default().to_string_lossy(),
        PART_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let mut last_error = None;
    for attempt in 0..RETRIES {
        match download_once(client, url, &part, expected, max_bytes, on_progress) {
            Ok(()) => {
                fs::rename(&part, dest)
                    .with_context(|| format!("не удалось сохранить {}", dest.display()))?;
                return Ok(true);
            }
            Err(err) => {
                let _ = fs::remove_file(&part);
                last_error = Some(err);
                if attempt + 1 < RETRIES {
                    std::thread::sleep(Duration::from_millis(400 * (attempt as u64 + 1)));
                }
            }
        }
    }
    Err(last_error.unwrap_or_else(|| anyhow!("не удалось скачать {url}")))
}
fn download_once(
    client: &Client,
    url: &str,
    part: &Path,
    expected: Expected<'_>,
    max_bytes: u64,
    on_progress: Option<&dyn Fn(u64, u64)>,
) -> Result<()> {
    let mut response = client
        .get(url)
        .send()
        .with_context(|| format!("нет соединения с {url}"))?
        .error_for_status()
        .with_context(|| format!("{url} вернул ошибку"))?;
    if response.url().scheme() != "https" {
        bail!("загрузка ушла с https на незащищённый адрес");
    }
    let total = response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    if total > max_bytes {
        bail!("файл слишком большой ({total} байт)");
    }
    let mut file = File::create(part)?;
    let mut sha1 = Sha1::new();
    let mut sha256 = Sha256::new();
    let mut buf = [0u8; CHUNK];
    let mut loaded = 0u64;
    let mut last_report = Instant::now();
    loop {
        let n = response.read(&mut buf)?;
        if n == 0 {
            break;
        }
        loaded += n as u64;
        if loaded > max_bytes {
            bail!("файл слишком большой");
        }
        sha1.update(&buf[..n]);
        sha256.update(&buf[..n]);
        file.write_all(&buf[..n])?;
        if let Some(report) = on_progress {
            if last_report.elapsed() >= Duration::from_millis(150) {
                last_report = Instant::now();
                report(loaded, total);
            }
        }
    }
    file.flush()?;
    drop(file);
    let digest_ok = match expected {
        Expected::None => true,
        Expected::Sha1(want) => hex::encode(sha1.finalize()) == want.to_ascii_lowercase(),
        Expected::Sha256(want) => hex::encode(sha256.finalize()) == want.to_ascii_lowercase(),
    };
    if !digest_ok {
        bail!("контрольная сумма {} не совпала", expected.label());
    }
    if let Some(report) = on_progress {
        report(loaded, total.max(loaded));
    }
    Ok(())
}
#[derive(Clone)]
pub struct Task {
    pub url: String,
    pub dest: PathBuf,
    pub sha1: String,
    pub size: u64,
}
pub fn download_all(
    client: &Client,
    tasks: Vec<Task>,
    concurrency: usize,
    label: &str,
) -> Result<()> {
    let total = tasks.len();
    if total == 0 {
        return Ok(());
    }
    let queue: VecDeque<Task> = tasks.into();
    let queue = Arc::new(Mutex::new(queue));
    let done = Arc::new(AtomicUsize::new(0));
    let errors: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let workers = concurrency.min(total);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let queue = Arc::clone(&queue);
            let done = Arc::clone(&done);
            let errors = Arc::clone(&errors);
            let client = client.clone();
            scope.spawn(move || loop {
                let task = queue.lock().unwrap().pop_front();
                let Some(task) = task else { break };
                let result = download(
                    &client,
                    &task.url,
                    &task.dest,
                    Expected::Sha1(&task.sha1),
                    512 * 1024 * 1024,
                    Some(task.size),
                    None,
                );
                if let Err(err) = result {
                    errors
                        .lock()
                        .unwrap()
                        .push(format!("{}: {err}", task.dest.display()));
                }
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                if n.is_multiple_of(50) || n == total {
                    println!("  [{label}] {n}/{total} файлов");
                }
            });
        }
    });
    let errors = errors.lock().unwrap();
    if errors.is_empty() {
        Ok(())
    } else {
        bail!(
            "{} файлов не удалось скачать:\n{}",
            errors.len(),
            errors
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        )
    }
}
