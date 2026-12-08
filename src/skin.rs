use anyhow::{bail, Context, Result};
use png::{BitDepth, ColorType, Decoder, Transformations};
use std::fs;
use std::io::Cursor;
use std::path::Path;
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const MAX_SKIN_BYTES: usize = 1024 * 1024;
pub struct Skin {
    pub variant: &'static str,
    pub width: u32,
    pub height: u32,
    pub downscaled: bool,
}
pub fn prepare(source: &Path, dest: &Path) -> Result<Skin> {
    let bytes = fs::read(source)
        .with_context(|| format!("failed to read skin {}", source.display()))?;
    if bytes.len() > MAX_SKIN_BYTES {
        bail!("skin is larger than 1 MB — Horizon won't accept it");
    }
    if bytes.len() < 24 || &bytes[..8] != PNG_SIGNATURE {
        bail!("not a PNG file");
    }
    let (width, height) = read_ihdr(&bytes)?;
    let legacy = width == 64 && (height == 64 || height == 32);
    let hd =
        width % 64 == 0 && width <= 1024 && (height == width || height * 2 == width) && width > 64;
    if !legacy && !hd {
        bail!(
            "skin size {}×{} is unsupported: use 64×64, 64×32, or an HD size that is a multiple of 64 (for example 128×128)",
            width,
            height
        );
    }
    let (rgba_w, rgba_h, rgba) = decode_rgba(&bytes)?;
    let (out_bytes, out_w, out_h) = if hd {
        let k = width / 64;
        let out_h = height / k;
        let mut out = vec![0u8; (64 * out_h * 4) as usize];
        for y in 0..out_h {
            for x in 0..64 {
                let src = (((y * k) * rgba_w + x * k) * 4) as usize;
                let dst = ((y * 64 + x) * 4) as usize;
                out[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
            }
        }
        (encode_rgba(64, out_h, &out)?, 64, out_h)
    } else {
        (bytes, rgba_w, rgba_h)
    };
    let variant = if out_h == 32 {
        "classic"
    } else {
        detect_variant(&rgba, out_w, out_h)
    };
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(dest, &out_bytes)
        .with_context(|| format!("failed to write {}", dest.display()))?;
    Ok(Skin {
        variant,
        width: out_w,
        height: out_h,
        downscaled: hd,
    })
}
fn read_ihdr(bytes: &[u8]) -> Result<(u32, u32)> {
    if &bytes[12..16] != b"IHDR" {
        bail!("PNG has no IHDR");
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    Ok((width, height))
}
fn decode_rgba(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let mut decoder = Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(Transformations::EXPAND);
    let mut reader = decoder
        .read_info()
        .with_context(|| "failed to read skin PNG")?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .with_context(|| "failed to decode skin PNG")?;
    buf.truncate(info.buffer_size());
    let width = info.width;
    let height = info.height;
    let pixels = (width as usize).saturating_mul(height as usize);
    let mut rgba = Vec::with_capacity(pixels * 4);
    match info.color_type {
        ColorType::Rgba => rgba.extend_from_slice(&buf),
        ColorType::Rgb => {
            for px in buf.as_chunks::<3>().0 {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
        }
        ColorType::Grayscale => {
            for &g in &buf {
                rgba.extend_from_slice(&[g, g, g, 255]);
            }
        }
        ColorType::GrayscaleAlpha => {
            for px in buf.as_chunks::<2>().0 {
                rgba.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
        }
        ColorType::Indexed => bail!("failed to parse skin PNG palette"),
    }
    if rgba.len() < pixels * 4 {
        bail!("skin PNG is truncated");
    }
    Ok((width, height, rgba))
}
fn encode_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(rgba)?;
    }
    Ok(out)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Area {
    Transparent,
    Black,
    White,
    Other,
}
fn area(rgba: &[u8], width: u32, x0: u32, y0: u32, w: u32, h: u32) -> Area {
    let mut all_black = true;
    let mut all_white = true;
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            if x >= width || (y as usize) * (width as usize) * 4 >= rgba.len() {
                return Area::Other;
            }
            let i = ((y * width + x) * 4) as usize;
            if i + 3 >= rgba.len() {
                return Area::Other;
            }
            if rgba[i + 3] != 255 {
                return Area::Transparent;
            }
            if !(rgba[i] == 0 && rgba[i + 1] == 0 && rgba[i + 2] == 0) {
                all_black = false;
            }
            if !(rgba[i] == 255 && rgba[i + 1] == 255 && rgba[i + 2] == 255) {
                all_white = false;
            }
        }
    }
    if all_black {
        Area::Black
    } else if all_white {
        Area::White
    } else {
        Area::Other
    }
}
fn detect_variant(rgba: &[u8], width: u32, height: u32) -> &'static str {
    if height < 64 || width < 64 {
        return "classic";
    }
    let regions = [
        (50, 16, 2, 4),
        (54, 20, 2, 12),
        (42, 48, 2, 4),
        (46, 52, 2, 12),
    ];
    let states: Vec<Area> = regions
        .iter()
        .map(|&(x, y, w, h)| area(rgba, width, x, y, w, h))
        .collect();
    let slim = states.contains(&Area::Transparent)
        || states.iter().all(|s| *s == Area::Black)
        || states.iter().all(|s| *s == Area::White);
    if slim {
        "slim"
    } else {
        "classic"
    }
}
