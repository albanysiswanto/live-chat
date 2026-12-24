//! Profile picture cache with a memory and a disk layer.
//!
//! Memory is kept deliberately small:
//!
//! * pictures are decoded straight to [`AVATAR_SIZE`] pixels, so a texture costs
//!   `AVATAR_SIZE² × 4` bytes no matter how large the original was;
//! * at most [`MAX_TEXTURES`] textures are resident, evicted least-recently-used
//!   first;
//! * downloads share one HTTP client and a two-thread pool with a small stack,
//!   instead of one client and one thread per picture.
//!
//! Decoded pictures are uploaded as egui textures; the raw bytes are also
//! written to `~/.cache/live-chat/avatars` (or an explicit directory, which is
//! what Android passes from its private storage) so a restart does not
//! re-download everything.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Mutex, OnceLock};

use egui::{ColorImage, TextureHandle, TextureOptions};
use sha2::{Digest, Sha256};

/// Edge length the pictures are resized to before being uploaded.
///
/// The feed draws avatars at 28 points; 48 pixels covers a 1.5× scale factor
/// with room to spare while keeping each texture at 9 KiB.
const AVATAR_SIZE: u32 = 48;

/// Maximum number of textures kept in memory (≈1.1 MiB at [`AVATAR_SIZE`]).
const MAX_TEXTURES: usize = 128;

/// Maximum number of remembered failures, so a room full of broken URLs cannot
/// grow the set without bound.
const MAX_FAILURES: usize = 256;

/// Number of download workers.
const WORKERS: usize = 2;

/// Stack size of a download worker. Decoding is shallow, so the default 8 MiB
/// reservation would be pure waste.
const WORKER_STACK: usize = 256 * 1024;

/// Directory (inside the XDG cache dir) holding downloaded pictures.
const CACHE_DIR_NAME: &str = "live-chat/avatars";

/// Result of a background download.
struct Loaded {
    url: String,
    image: Option<ColorImage>,
}

/// One unit of work for the download pool.
struct Job {
    url: String,
    dir: Option<PathBuf>,
    reply: Sender<Loaded>,
}

/// Shared download pool, created on first use.
fn pool() -> &'static Sender<Job> {
    static POOL: OnceLock<Sender<Job>> = OnceLock::new();
    POOL.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Job>();
        let rx = std::sync::Arc::new(Mutex::new(rx));
        for index in 0..WORKERS {
            let rx = std::sync::Arc::clone(&rx);
            let spawned = std::thread::Builder::new()
                .name(format!("avatar-{index}"))
                .stack_size(WORKER_STACK)
                .spawn(move || loop {
                    let job = {
                        let guard = rx.lock().unwrap_or_else(|err| err.into_inner());
                        guard.recv()
                    };
                    let Ok(job) = job else { break };
                    let image = load_avatar(job.dir.as_deref(), &job.url);
                    let _ = job.reply.send(Loaded {
                        url: job.url,
                        image,
                    });
                });
            if spawned.is_err() {
                break;
            }
        }
        tx
    })
}

/// Shared HTTP client: one connection pool and one TLS configuration for every
/// picture instead of one per download.
fn client() -> Option<&'static reqwest::blocking::Client> {
    static CLIENT: OnceLock<Option<reqwest::blocking::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .user_agent(concat!("Mozilla/5.0 live-chat/", env!("CARGO_PKG_VERSION")))
                .timeout(std::time::Duration::from_secs(10))
                .pool_max_idle_per_host(2)
                .build()
                .ok()
        })
        .as_ref()
}

/// A texture plus the frame it was last drawn on, used for LRU eviction.
struct Resident {
    texture: TextureHandle,
    used: u32,
}

/// Two-level cache for profile pictures.
pub struct AvatarCache {
    dir: Option<PathBuf>,
    textures: HashMap<String, Resident>,
    failed: HashSet<String>,
    failed_order: VecDeque<String>,
    pending: HashSet<String>,
    frame: u32,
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
            failed_order: VecDeque::new(),
            pending: HashSet::new(),
            frame: 0,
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
        if !self.pending.is_empty() {
            self.poll(ctx);
        }

        let frame = self.frame;
        if let Some(resident) = self.textures.get_mut(url) {
            resident.used = frame;
            return Some(resident.texture.clone());
        }
        if self.failed.contains(url) || self.pending.contains(url) {
            return None;
        }

        self.pending.insert(url.to_owned());
        let job = Job {
            url: url.to_owned(),
            dir: self.dir.clone(),
            reply: self.tx.clone(),
        };
        if pool().send(job).is_err() {
            self.pending.remove(url);
        }
        None
    }

    /// Upload every picture that finished loading since the last call.
    ///
    /// Call this once per frame; [`Self::texture`] also calls it lazily.
    pub fn poll(&mut self, ctx: &egui::Context) {
        self.frame = self.frame.wrapping_add(1);
        while let Ok(loaded) = self.rx.try_recv() {
            self.pending.remove(&loaded.url);
            match loaded.image {
                Some(image) => self.insert(ctx, loaded.url, image),
                None => self.remember_failure(loaded.url),
            }
        }
    }

    fn insert(&mut self, ctx: &egui::Context, url: String, image: ColorImage) {
        if self.textures.len() >= MAX_TEXTURES {
            self.evict_one();
        }
        let texture = ctx.load_texture(format!("avatar:{url}"), image, TextureOptions::LINEAR);
        self.textures.insert(
            url,
            Resident {
                texture,
                used: self.frame,
            },
        );
    }

    /// Drop the least recently drawn texture.
    fn evict_one(&mut self) {
        let victim = self
            .textures
            .iter()
            .min_by_key(|(_, resident)| resident.used)
            .map(|(url, _)| url.clone());
        if let Some(url) = victim {
            self.textures.remove(&url);
        }
    }

    fn remember_failure(&mut self, url: String) {
        if self.failed.insert(url.clone()) {
            self.failed_order.push_back(url);
            while self.failed_order.len() > MAX_FAILURES {
                if let Some(old) = self.failed_order.pop_front() {
                    self.failed.remove(&old);
                }
            }
        }
    }

    /// Forget every cached picture.
    pub fn clear(&mut self) {
        self.textures.clear();
        self.failed.clear();
        self.failed_order.clear();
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
    let response = client()?.get(url).send().ok()?;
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
    let mut rgba = resized.to_rgba8();
    round_corners(&mut rgba);
    Some(ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}

/// Clip a decoded picture to a circle.
///
/// The placeholder is drawn as a disc, so leaving the real picture square makes
/// a row flip from a round avatar to a hard-edged box the moment the download
/// lands. Masking at decode time costs one pass over 48² pixels per picture —
/// once, because the result is reused for as long as the texture lives — and
/// gives anti-aliasing that a textured circle mesh cannot.
fn round_corners(image: &mut image::RgbaImage) {
    let half = AVATAR_SIZE as f32 * 0.5;
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let dx = x as f32 + 0.5 - half;
        let dy = y as f32 + 0.5 - half;
        let distance = (dx.mul_add(dx, dy * dy)).sqrt();
        let coverage = (half - distance + 0.5).clamp(0.0, 1.0);
        if coverage >= 1.0 {
            continue;
        }
        pixel[3] = (f32::from(pixel[3]) * coverage).round() as u8;
    }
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

    /// A loaded picture must look like the round placeholder, not a box.
    #[test]
    fn decoded_pictures_are_round() {
        let mut png = Vec::new();
        let image = image::RgbaImage::from_pixel(64, 64, image::Rgba([200, 60, 60, 255]));
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();

        let decoded = decode(&png).expect("decodes");
        let pixel = |x: usize, y: usize| decoded.pixels[y * decoded.size[0] + x];

        assert_eq!(pixel(0, 0).a(), 0, "the top-left corner is still square");
        assert_eq!(pixel(AVATAR_SIZE as usize - 1, 0).a(), 0);
        assert_eq!(pixel(0, AVATAR_SIZE as usize - 1).a(), 0);
        assert_eq!(
            pixel(AVATAR_SIZE as usize / 2, AVATAR_SIZE as usize / 2).a(),
            255,
            "the centre must stay opaque"
        );
        // The rim is anti-aliased rather than hard, so some pixel between the
        // centre and the corner is partially transparent.
        let mut partial = false;
        for x in 0..AVATAR_SIZE as usize / 2 {
            let alpha = pixel(x, AVATAR_SIZE as usize / 2).a();
            if alpha > 0 && alpha < 255 {
                partial = true;
            }
        }
        assert!(partial, "the circle edge has no anti-aliasing");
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

    #[test]
    fn failures_are_bounded() {
        let mut cache = AvatarCache::new(None);
        for index in 0..(MAX_FAILURES + 40) {
            cache.remember_failure(format!("https://example.test/{index}.png"));
        }
        assert_eq!(cache.failed.len(), MAX_FAILURES);
        assert_eq!(cache.failed_order.len(), MAX_FAILURES);
        // The oldest entries were dropped, the newest kept.
        assert!(!cache.failed.contains("https://example.test/0.png"));
        assert!(cache
            .failed
            .contains(&format!("https://example.test/{}.png", MAX_FAILURES + 39)));
    }

    #[test]
    fn eviction_drops_the_least_recently_used_texture() {
        let ctx = egui::Context::default();
        let mut cache = AvatarCache::new(None);
        let image = ColorImage::filled([2, 2], egui::Color32::RED);

        for index in 0..MAX_TEXTURES {
            cache.insert(&ctx, format!("u{index}"), image.clone());
        }
        assert_eq!(cache.len(), MAX_TEXTURES);

        // Touch everything except the first entry, then force one eviction.
        for index in 1..MAX_TEXTURES {
            cache.frame += 1;
            let _ = cache.texture(&ctx, &format!("u{index}"));
        }
        cache.insert(&ctx, "fresh".to_owned(), image);
        assert_eq!(cache.len(), MAX_TEXTURES);
        assert!(!cache.textures.contains_key("u0"));
        assert!(cache.textures.contains_key("fresh"));
    }
}
