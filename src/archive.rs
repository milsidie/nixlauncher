use anyhow::{Context, Result};
use flate2::read::GzDecoder;
use std::fs::{self, File};
use std::io;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
pub fn extract_tar_gz(archive: &Path, dest: &Path) -> Result<()> {
    if dest.exists() {
        fs::remove_dir_all(dest)?;
    }
    fs::create_dir_all(dest)?;
    let file =
        File::open(archive).with_context(|| format!("не удалось открыть {}", archive.display()))?;
    let mut tar = tar::Archive::new(GzDecoder::new(file));
    for item in tar.entries()? {
        let mut entry = item?;
        let raw = entry.path()?.into_owned();
        let rel = safe_relative(&raw)?;
        let target = dest.join(&rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            fs::create_dir_all(&target)?;
            set_mode(&target, entry.header().mode()?);
        } else if kind.is_file() {
            let mut out = File::create(&target)?;
            io::copy(&mut entry, &mut out)?;
            set_mode(&target, entry.header().mode()?);
        } else if kind.is_symlink() {
            #[cfg(unix)]
            {
                let link = entry
                    .link_name()?
                    .context("в архиве симлинк без цели")?
                    .into_owned();
                let link_rel = safe_relative(&link)?;
                let _ = std::os::unix::fs::symlink(link_rel, &target);
            }
        }
    }
    Ok(())
}
fn safe_relative(path: &Path) -> Result<PathBuf> {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => result.push(name),
            Component::CurDir => {}
            _ => anyhow::bail!("небезопасный путь в архиве: {}", path.display()),
        }
    }
    if result.as_os_str().is_empty() {
        anyhow::bail!("пустой путь в архиве");
    }
    Ok(result)
}
#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o7777));
}
#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) {}
