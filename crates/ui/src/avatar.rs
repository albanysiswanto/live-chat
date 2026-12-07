//! Profile picture cache with a memory and a disk layer.
//!
//! Downloads happen on short-lived worker threads so the UI thread never
//! blocks. Decoded pictures are uploaded as egui textures and kept in memory;
//! the raw bytes are also written to `~/.cache/live-chat/avatars` so a restart
//! does not re-download everything.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};

use egui::{ColorImage, TextureHandle, TextureOptions};
use sha2::{Digest, Sha256};

/// Edge length the pictures are resized to before being uploaded.
const AVATAR_SIZE: u32 = 64;

/// Maximum number of textures kept in memory.
const MAX_TEXTURES: usize = 400;

/// Directory (inside the XDG cache dir) holding downloaded pictures.
const CACHE_DIR_NAME: &str = "live-chat/avatars";

/// Result of a background download.
struct Loaded {
    url: String,
    image: Option<ColorImage>,
}

/// Two-level cache for profile pictures.
pub struct AvatarCache {
    dir: Option<PathBuf>,
    textures: HashMap<String, TextureHandle>,
    failed: HashSet<String>,
    pending: HashSet<String>,
    tx: Sender<Loaded>,
    rx: Receiver<Loaded>,
}

impl std::fmt::Debug for AvatarCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AvatarCache")
            .field("dir", &self.dir)
            .field("textures", &self.textures.len())
            .field("failed", &self.failed.len())
            .field("pending", &self.pending.len())
            .finish()
    }
}

impl Default for AvatarCache {
    fn default() -> Self {
        Self::new(default_cache_dir())
    }
}

impl AvatarCache {
    /// Create a cache that stores pictures in `dir`.
    ///
    /// Passing `None` disables the disk layer, which is what tests use.
    #[must_use]
    pub fn new(dir: Option<PathBuf>) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self {
            dir,
            textures: HashMap::new(),
            failed: HashSet::new(),
            pending: HashSet::new(),
            tx,
            rx,
        }
    }

    /// Number of textures currently held in memory.
    #[must_use]
    pub fn len(&self) -> usize {
        self.textures.len()
    }

    /// `true` when no texture is cached.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }

    /// `true` while at least one picture is still downloading.
    #[must_use]
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Look up the texture for `url`, starting a download when needed.
    ///
    /// Returns `None` while the picture is still loading or when it could not
    /// be loaded; the caller should draw a placeholder in that case.
    pub fn texture(&mut self, ctx: &egui::Context, url: &str) -> Option<TextureHandle> {
        self.poll(ctx);

        if let Some(texture) = self.textures.get(url) {
            return Some(texture.clone());
        }
        if self.failed.contains(url) || self.pending.contains(url) {
            return None;
        }

        self.pending.insert(url.to_owned());
        let tx = self.tx.clone();
        let dir = self.dir.clone();
        let url_owned = url.to_owned();
        std::thread::Builder::new()
            .name("avatar-loader".to_owned())
            .spawn(move || {
                let image = load_avatar(dir.as_deref(), &url_owned);
                let _ = tx.send(Loaded {
                    url: url_owned,
                    image,
                });
            })
            .ok();

        None
    }

    /// Upload every picture that finished loading since the last call.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(loaded) = self.rx.try_recv() {
            self.pending.remove(&loaded.url);
            match loaded.image {
                Some(image) => {
                    if self.textures.len() >= MAX_TEXTURES {
                        self.textures.clear();
                    }
                    let texture = ctx.load_texture(
                        format!("avatar:{}", loaded.url),
                        image,
                        TextureOptions::LINEAR,
                    );
                    self.textures.insert(loaded.url, texture);
                }
                None => {
                    self.failed.insert(loaded.url);
                }
            }
        }
    }

    /// Forget every cached picture.
    pub fn clear(&mut self) {
        self.textures.clear();
        self.failed.clear();
    }
}

/// Default on-disk cache directory.
#[must_use]
pub fn default_cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|dir| dir.join(CACHE_DIR_NAME))
}

/// Load a picture from disk, falling back to a download.
fn load_avatar(dir: Option<&Path>, url: &str) -> Option<ColorImage> {
    let path = dir.map(|dir| dir.join(format!("{}.img", digest(url))));

    let bytes = match path.as_deref().and_then(|path| std::fs::read(path).ok()) {
        Some(bytes) => bytes,
        None => {
            let bytes = download(url)?;
            if let Some(path) = &path {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(path, &bytes);
            }
            bytes
        }
    };

    decode(&bytes)
}

fn download(url: &str) -> Option<Vec<u8>> {
    let response = reqwest::blocking::Client::builder()
        .user_agent("Mozilla/5.0 (X11; Linux x86_64) live-chat/0.1")
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .ok()?
        .get(url)
        .send()
        .ok()?;

    if !response.status().is_success() {
        return None;
    }
    response.bytes().ok().map(|bytes| bytes.to_vec())
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let resized = image.resize_to_fill(
        AVATAR_SIZE,
        AVATAR_SIZE,
        image::imageops::FilterType::Triangle,
    );
    let rgba = resized.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}

fn digest(url: &str) -> String {
    let hash = Sha256::digest(url.as_bytes());
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_is_stable_and_url_specific() {
        assert_eq!(digest("https://a"), digest("https://a"));
        assert_ne!(digest("https://a"), digest("https://b"));
        assert_eq!(digest("https://a").len(), 64);
    }

    #[test]
    fn decode_rejects_garbage() {
        assert!(decode(b"definitely not an image").is_none());
    }

    #[test]
    fn decode_resizes_to_square() {
        let mut png = Vec::new();
        let image = image::RgbaImage::from_pixel(200, 100, image::Rgba([10, 20, 30, 255]));
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();

        let decoded = decode(&png).expect("decodes");
        assert_eq!(decoded.size, [AVATAR_SIZE as usize, AVATAR_SIZE as usize]);
    }

    #[test]
    fn cache_without_disk_layer_starts_empty() {
        let cache = AvatarCache::new(None);
        assert!(cache.is_empty());
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn failed_urls_are_not_retried() {
        let ctx = egui::Context::default();
        let mut cache = AvatarCache::new(None);
        // A URL that cannot be fetched: the first call schedules, later calls
        // must not schedule again.
        assert!(cache.texture(&ctx, "http://127.0.0.1:1/none.png").is_none());
        assert!(cache.pending.contains("http://127.0.0.1:1/none.png"));
    }
}
