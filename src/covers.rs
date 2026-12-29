//! Cover art: a disk cache of downscaled JPEGs, and a small in-memory set of
//! GPU textures for the covers currently on screen.
//!
//! Covers are stored once per distinct image (keyed by a hash of the
//! original bytes), so an album's twelve tracks share one file. Textures
//! are loaded on a background thread at the size they are drawn at and
//! dropped when they have not been drawn for a while.

use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

const STORE_SIZE: u32 = 640;
const MAX_TEXTURES: usize = 220;

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub fn cover_path(key: &str) -> PathBuf {
    crate::paths::covers_dir().join(format!("{key}.jpg"))
}

/// `file://` URL for the OS media overlay. On Windows souvlaki strips the
/// scheme and opens the path, so `file://C:\...` is what it expects. macOS
/// needs a proper URL, and its data folder ("Application Support") has a space.
pub fn cover_url(key: &str) -> String {
    let path = cover_path(key);
    if cfg!(target_os = "macos") {
        format!("file://{}", percent_encode_path(&path.to_string_lossy()))
    } else {
        format!("file://{}", path.display())
    }
}

/// Escapes everything but slashes and the characters URLs allow as they are.
fn percent_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The square part of a video thumbnail. Thumbnails are 16:9, sometimes
/// letterboxed into 4:3; the middle square of the picture is kept.
pub fn square_region(w: u32, h: u32) -> (u32, u32, u32) {
    if w == 0 || h == 0 || (w as f32 / h as f32 - 1.0).abs() <= 0.05 {
        return (0, 0, w.min(h));
    }
    let side = h.min(w * 9 / 16).min(w).max(1);
    ((w - side) / 2, (h - side) / 2, side)
}

fn crop_square(img: image::DynamicImage) -> image::DynamicImage {
    let (x, y, side) = square_region(img.width(), img.height());
    img.crop_imm(x, y, side, side)
}

/// JPEG bytes for embedding: the square `(x, y, side)` in image pixels, or
/// the whole image when `region` is None. At most `max` pixels on a side.
pub fn prepare_embed_region(
    bytes: &[u8],
    region: Option<(u32, u32, u32)>,
    max: u32,
) -> Option<Vec<u8>> {
    let mut img = image::load_from_memory(bytes).ok()?;
    if let Some((x, y, side)) = region {
        let x = x.min(img.width().saturating_sub(1));
        let y = y.min(img.height().saturating_sub(1));
        let side = side.min(img.width() - x).min(img.height() - y).max(1);
        img = img.crop_imm(x, y, side, side);
    }
    if img.width() > max || img.height() > max {
        img = img.resize(max, max, image::imageops::FilterType::Lanczos3);
    }
    let mut out = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
    img.to_rgb8().write_with_encoder(enc).ok()?;
    Some(out)
}

/// JPEG bytes for embedding in a music file: optionally cropped square,
/// at most `max` pixels on a side.
pub fn prepare_embed(bytes: &[u8], square: bool, max: u32) -> Option<Vec<u8>> {
    let mut img = image::load_from_memory(bytes).ok()?;
    if square {
        img = crop_square(img);
    }
    if img.width() > max || img.height() > max {
        img = img.resize(max, max, image::imageops::FilterType::Lanczos3);
    }
    let mut out = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
    img.to_rgb8().write_with_encoder(enc).ok()?;
    Some(out)
}

/// Decodes, optionally crops to a centred square, downsizes and stores an
/// image. Returns its cache key.
pub fn store(bytes: &[u8], square: bool) -> Option<String> {
    let key = format!("{:016x}", fnv1a(bytes));
    let path = cover_path(&key);
    if path.exists() {
        return Some(key);
    }
    let mut img = image::load_from_memory(bytes).ok()?;
    if square {
        img = crop_square(img);
    }
    if img.width() > STORE_SIZE || img.height() > STORE_SIZE {
        img = img.resize(
            STORE_SIZE,
            STORE_SIZE,
            image::imageops::FilterType::Triangle,
        );
    }
    let rgb = img.to_rgb8();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&path).ok()?);
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88);
    if rgb.write_with_encoder(enc).is_err() {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    Some(key)
}

struct Loaded {
    id: String,
    image: Option<egui::ColorImage>,
}

pub struct CoverCache {
    textures: HashMap<String, (egui::TextureHandle, u64)>,
    failed: HashSet<String>,
    pending: HashSet<String>,
    tx: crossbeam_channel::Sender<(String, String, u32)>,
    rx: crossbeam_channel::Receiver<Loaded>,
    frame: u64,
}

impl CoverCache {
    pub fn new(ctx: egui::Context) -> Self {
        let (req_tx, req_rx) = crossbeam_channel::unbounded::<(String, String, u32)>();
        let (done_tx, done_rx) = crossbeam_channel::unbounded();
        // Two small decoder threads keep scrolling smooth without hogging cores.
        for n in 0..2 {
            let rx = req_rx.clone();
            let tx = done_tx.clone();
            let ctx = ctx.clone();
            std::thread::Builder::new()
                .name(format!("covers-{n}"))
                .spawn(move || {
                    while let Ok((id, key, size)) = rx.recv() {
                        let image = std::fs::read(cover_path(&key))
                            .ok()
                            .and_then(|b| image::load_from_memory(&b).ok())
                            .map(|img| {
                                let img = if img.width() > size || img.height() > size {
                                    img.resize(size, size, image::imageops::FilterType::Triangle)
                                } else {
                                    img
                                };
                                let rgba = img.to_rgba8();
                                egui::ColorImage::from_rgba_unmultiplied(
                                    [rgba.width() as usize, rgba.height() as usize],
                                    rgba.as_raw(),
                                )
                            });
                        if tx.send(Loaded { id, image }).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                })
                .expect("spawn cover thread");
        }
        Self {
            textures: HashMap::new(),
            failed: HashSet::new(),
            pending: HashSet::new(),
            tx: req_tx,
            rx: done_rx,
            frame: 0,
        }
    }

    /// Call once per frame.
    pub fn begin_frame(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        while let Ok(l) = self.rx.try_recv() {
            self.pending.remove(&l.id);
            match l.image {
                Some(img) => {
                    let tex = ctx.load_texture(&l.id, img, egui::TextureOptions::LINEAR);
                    self.textures.insert(l.id, (tex, self.frame));
                }
                None => {
                    self.failed.insert(l.id);
                }
            }
        }
        if self.textures.len() > MAX_TEXTURES {
            let mut ages: Vec<(u64, String)> = self
                .textures
                .iter()
                .map(|(k, (_, f))| (*f, k.clone()))
                .collect();
            ages.sort();
            let excess = self.textures.len() - MAX_TEXTURES * 3 / 4;
            for (f, k) in ages.into_iter().take(excess) {
                if f + 2 < self.frame {
                    self.textures.remove(&k);
                }
            }
        }
    }

    /// Texture for `key` at roughly `px` physical pixels, if ready.
    pub fn get(&mut self, key: &str, px: f32) -> Option<egui::TextureId> {
        let bucket: u32 = if px <= 72.0 {
            72
        } else if px <= 280.0 {
            280
        } else {
            STORE_SIZE
        };
        let id = format!("{key}@{bucket}");
        if let Some((tex, used)) = self.textures.get_mut(&id) {
            *used = self.frame;
            return Some(tex.id());
        }
        if !self.failed.contains(&id) && self.pending.insert(id.clone()) {
            let _ = self.tx.send((id, key.to_string(), bucket));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn cover_paths_become_urls() {
        assert_eq!(
            super::percent_encode_path("/Users/Zoé/Application Support/a-1.jpg"),
            "/Users/Zo%C3%A9/Application%20Support/a-1.jpg"
        );
    }
}
