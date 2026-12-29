//! Loads 2D PNG pictures embedded at build time, with optional overrides
//! from `--assets DIR` or an `assets/` folder beside the executable.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

static OVERRIDE: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Sets the optional override folder for PNG pictures. Call once at startup
/// before loading icons. Uses `dir` when `--assets DIR` is given, otherwise
/// an `assets` folder sitting beside the executable if one exists.
pub fn init(dir: Option<&Path>) {
    let chosen = match dir {
        Some(d) => {
            if d.is_dir() {
                Some(d.to_path_buf())
            } else {
                eprintln!("assets: {} is not a directory; using embedded pictures", d.display());
                None
            }
        }
        None => std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("assets")))
            .filter(|p| p.is_dir()),
    };
    let _ = OVERRIDE.set(chosen);
}

fn override_dir() -> Option<&'static Path> {
    OVERRIDE.get().and_then(|o| o.as_deref())
}

/// True when an external override folder is active (`--assets DIR` or sibling `assets/`).
pub fn has_override() -> bool {
    override_dir().is_some()
}

/// Embedded PNG bytes for relative path `path` (under `assets/`).
pub fn embedded(path: &str) -> Option<&'static [u8]> {
    EMBEDDED.binary_search_by_key(&path, |&(k, _)| k).ok().map(|i| EMBEDDED[i].1)
}

/// Every embedded asset path, in sorted order.
#[cfg(test)]
pub fn all_embedded() -> impl Iterator<Item = &'static str> {
    EMBEDDED.iter().map(|&(k, _)| k)
}

/// Decodes PNG `bytes` into tightly packed 8-bit RGBA and checks its size.
pub fn decode_rgba(bytes: &[u8], expected_w: u32, expected_h: u32) -> Result<Vec<u8>, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(|e| format!("PNG decode failed: {e}"))?;
    let buf_len = reader.output_buffer_size().ok_or_else(|| "PNG buffer too large".to_string())?;
    let mut buf = vec![0u8; buf_len];
    let info = reader.next_frame(&mut buf).map_err(|e| format!("PNG frame failed: {e}"))?;
    if info.width != expected_w || info.height != expected_h {
        return Err(format!("expected {expected_w}x{expected_h}, got {}x{}", info.width, info.height));
    }
    let raw = &buf[..info.buffer_size()];
    let count = (expected_w * expected_h) as usize;
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(count * 4);
            for px in raw.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(count * 4);
            for px in raw.chunks_exact(2) {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(count * 4);
            for &g in raw {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        other => return Err(format!("unsupported PNG colour type {other:?}")),
    };
    if rgba.len() != count * 4 {
        return Err(format!("unexpected decoded length {} bytes", rgba.len()));
    }
    Ok(rgba)
}

fn load_rgba_from(dir: Option<&Path>, path: &str, w: u32, h: u32) -> Result<Vec<u8>, String> {
    if let Some(root) = dir {
        let full = root.join(path);
        match std::fs::read(&full) {
            Ok(bytes) => match decode_rgba(&bytes, w, h) {
                Ok(rgba) => return Ok(rgba),
                Err(e) => eprintln!("assets: {path}: {e}; using embedded picture"),
            },
            Err(e) => eprintln!("assets: {path}: {e}; using embedded picture"),
        }
    }
    let bytes = embedded(path).ok_or_else(|| format!("missing embedded asset: {path}"))?;
    decode_rgba(bytes, w, h).map_err(|e| format!("{path}: {e}"))
}

/// Loads `path` as 8-bit RGBA of size `w` by `h`, checking any override folder
/// first and falling back to the embedded copy on error.
pub fn load_rgba(path: &str, w: u32, h: u32) -> Result<Vec<u8>, String> {
    load_rgba_from(override_dir(), path, w, h)
}

/// Verifies that `path` is embedded, decodes cleanly, and has size `w` by `h`.
#[cfg(test)]
pub fn check_embedded(path: &str, w: u32, h: u32) -> Result<(), String> {
    let bytes = embedded(path).ok_or_else(|| format!("missing embedded asset: {path}"))?;
    decode_rgba(bytes, w, h).map(|_| ()).map_err(|e| format!("{path}: {e}"))
}

/// Loads a `N` by `N` picture into `Option<[f32; 3]>` pixels (transparent when alpha < 128).
pub fn load_grid<const N: usize>(path: &str) -> Result<[[Option<[f32; 3]>; N]; N], String> {
    let rgba = load_rgba(path, N as u32, N as u32)?;
    let mut out = [[None; N]; N];
    for (y, row) in out.iter_mut().enumerate() {
        for (x, slot) in row.iter_mut().enumerate() {
            let px = &rgba[(y * N + x) * 4..][..4];
            if px[3] >= 128 {
                *slot = Some([px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0]);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_folder_replaces_valid_png_and_falls_back_on_missing_or_wrong_size() {
        let dir = std::env::temp_dir().join(format!("hexorb_assets_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let stone = "icons/blocks/stone.png";
        let dirt = "icons/blocks/dirt.png";
        let ember = "icons/items/cinder.png";
        std::fs::create_dir_all(dir.join("icons/blocks")).unwrap();
        std::fs::create_dir_all(dir.join("icons/items")).unwrap();

        // Valid 16x16 override: solid bright red.
        let red = [255u8, 0, 0, 255].repeat(16 * 16);
        crate::render::write_png(dir.join(stone).to_str().unwrap(), 16, 16, &red).unwrap();
        let loaded = load_rgba_from(Some(&dir), stone, 16, 16).unwrap();
        assert_eq!(&loaded[..4], &[255, 0, 0, 255]);

        // Wrong-sized 8x8 override falls back to embedded.
        let tiny = [0u8, 255, 0, 255].repeat(8 * 8);
        crate::render::write_png(dir.join(dirt).to_str().unwrap(), 8, 8, &tiny).unwrap();
        let fallback_size = load_rgba_from(Some(&dir), dirt, 16, 16).unwrap();
        assert_eq!(fallback_size, decode_rgba(embedded(dirt).unwrap(), 16, 16).unwrap());

        // Missing override file falls back to embedded.
        let fallback_missing = load_rgba_from(Some(&dir), ember, 16, 16).unwrap();
        assert_eq!(fallback_missing, decode_rgba(embedded(ember).unwrap(), 16, 16).unwrap());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
