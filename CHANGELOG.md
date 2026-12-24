# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.0] - 2026-12-24

### Added

- **Android APK release** — a new `live-chat-android` crate packages the same
  core, config, TikTok adapter and egui UI as an Android `NativeActivity`
  (`cdylib`), built with `cargo-apk2` into one signed universal APK
  (`live-chat-0.3.0-android.apk`) for Android 7.0+ (API 24, target SDK 34)
  containing `arm64-v8a`, `armeabi-v7a` and `x86_64` native libraries.
  Package id: `io.github.albanysiswanto.livechat`.
- **Android touch keyboard** — Android's `winit` backend does not deliver
  system soft-keyboard text events to egui, so tapping the username field
  opens a compact in-app keyboard (letters, digits, `_`, `.`, `Del`, `Clear`,
  `Done`). It is compiled in only for Android (`TOUCH_KEYBOARD`) and has its
  own unit tests.
- **Android private storage** — settings are stored under the app's private
  files directory (`files/live-chat/config.toml`) and avatars are cached in
  `files/live-chat/avatars/`; no external storage permission is requested.
  A first run on Android defaults to the vertical layout for phone screens.
- **Android logging** — `tracing` is routed through `android_logger` to logcat
  with the tag `live-chat` at `Info` level.
- **Android fonts** — the font stack falls back to `/system/fonts` math and
  symbol faces (skipping the multi-megabyte CJK collections to keep RAM small).
- **CI Android job** — `ci.yml` installs the three Android Rust targets and
  JDK 17, runs Android-target `clippy -D warnings`, builds a debug APK and
  verifies it with `scripts/check-android-apk.sh`.
- **Signed release APK** — `release.yml` builds and signs the release APK with
  keystore secrets, verifies manifest/version/signature/ABIs, publishes it to
  GitHub Releases alongside the Linux tarball, `.deb` and AppImage, and combines
  all artefacts in one `SHA256SUMS.txt`.
- **Application icon** — `docs/icon.png` (Linux `.deb` and AppImage) and
  mipmap launcher icons (`mdpi` to `xxxhdpi`) for Android.

### Changed

- **`0.3.0` / Debian revision `1`** — `0.3.0-1` supersedes `0.2.2-1` on Linux;
  installing it over an old copy keeps the existing settings.
- **TLS per platform** — Android builds use `rustls` (with webpki roots) for
  both HTTP and WebSocket traffic instead of OpenSSL/native-tls, so the APK
  needs no system TLS libraries. Desktop builds keep native-tls.
- **Overlay and opacity are desktop-only** — they rely on window-manager
  features Android does not expose, so Android hides those controls and forces
  `overlay = false`, `opacity = 1.0`.
- **README** — documents Android install (`adb` and sideloading), updating an
  already-installed APK, app-private configuration paths, Android build from
  source, permissions and troubleshooting.

### Fixed

- Release workflows now explicitly select the signed APK and ignore the
  intermediate `*-unaligned.apk`, so `apksigner` verification cannot pick an
  unsigned file.
- Android builds pin JDK 17 because build-tools 34's D8 rejects Java 21 class
  files (`Unsupported class file major version 65`).

## [0.2.2] - 2026-12-10

### Added

- **Refresh button** — next to *Disconnect*, the ⟳ button restarts the
  connection for the current username so the status (`live`, `offline`,
  `reconnecting`, `error`) is checked again on demand instead of waiting for the
  next backoff tick. Pressing it while disconnected connects the name in the
  field.
- **Overlay mode** — the 📌 toggle (toolbar and *Settings → Overlay*) keeps the
  reader above every other window and lets the mouse pass straight through it
  while it is unfocused, so a single-monitor setup can watch chat over a game
  without the window swallowing clicks. `Alt+Tab` brings it back to the front
  and clicks work again; switching away returns it to floating. The setting is
  stored as `[window] overlay` in `config.toml`, and the window opens at the
  right level on start-up so it never flashes behind other windows.

### Changed

- **No memory cost for the new features** — keeping the window floating only
  sends a command to the compositor when the overlay state actually changes, and
  the per-frame work the toolbar and layout gained was moved off the hot path:
  - the panel order/size computation no longer allocates a `Vec` every frame
    (the layout is `Copy` and matched directly),
  - the toggle labels are built once and reused (`LazyLock` statics) instead of
    being formatted 60 times a second,
  - *Refresh* reuses the connection instead of cloning the username `String`.
  Measured on Linux Mint 22.3 with `--demo`, resident set after 12 s:
  `0.2.1` = 95.7 MB, `0.2.2` = 95.2 MB (mean of three runs), and a 90 s soak
  stays flat at ~94.8 MB while events keep arriving.

### Notes

- Turning the overlay on requires a compositor that supports always-on-top and
  input regions; both are standard on X11 and on GNOME/KDE Wayland.
- Refresh starts a new session, so the statistics and feeds reset just like a
  fresh *Connect* — TikTok offers no way to resume them.

### Tests

- New `tests/memory.rs` guard: it floods a scripted source with 6 000 events,
  renders 800 frames and fails if the resident set grows by more than 1 MiB
  after the buffers are full, so an unbounded feed or avatar cache cannot ship
  silently.

### Packaging

- Version bumped to `0.2.2` with Debian revision `1`: `0.2.2-1` supersedes
  `0.2.1`. Installing it over an existing copy is enough — see
  [Updating an installed copy](README.md#updating-an-installed-copy).

## [0.2.1] - 2026-12-08

### Fixed

- **The `.deb` could not be installed on Linux Mint** — the v0.2.0-3 package
  was built on a runner whose glibc had moved to 2.43, so it declared
  `Depends: libc6 (>= 2.43)` while Linux Mint 22.3 ships glibc 2.39. `apt`
  refused with *"live-chat : Depends: libc6 (>= 2.43) but 2.39-0ubuntu8.12 is
  to be installed"*. Release artefacts are now built inside a pinned
  `ubuntu:22.04` container, which targets glibc 2.35 — the oldest distribution
  this project supports.
- **Release builds no longer drift with the runner image** — the workflows pin
  `ubuntu-24.04` instead of `ubuntu-latest`, and a new
  `scripts/check-glibc-floor.sh` step fails the build if either the binary or
  the `.deb` needs a glibc newer than the floor. `ci.yml` runs the same check
  on every push, so the packaging bug cannot reach a tag again.
- **Dependabot proposed unmergeable `egui` bumps** — every `egui`/`eframe` 0.x
  minor release is a breaking change (0.33 renamed `eframe::App::update` to
  `ui`), so the automated 0.33 → 0.38 pull requests could only open with red
  CI. Those crates are now excluded from automatic minor bumps and are upgraded
  deliberately instead.

### Packaging

- Version bumped to `0.2.1` with Debian revision `1`: the release artefacts
  change, so the crate version moves as well.
- `0.2.1-1` supersedes `0.2.0-3`; installing it over an existing copy is enough.

## [0.2.0] - 2026-12-08

### Added

- **Activity notices** — the chat feed now also shows viewers joining, likes
  and shares, interleaved with the chat lines in arrival order. Each notice is
  a single compact line (`👋 Rina joined`, `❤ Budi liked ×12`, `🔗 Sinta
  shared`) so it costs far less memory than a full chat row.
- **Notice filters** — join, like and share notices can each be switched off in
  the settings window.
- **Panel toggles** — one-click 💬/🎁 buttons in the toolbar hide or show the
  chat and gift panels, so the reader can watch only chat or only gifts.
  Hiding the chat panel also stops the feed from buffering, which is the
  cheapest way to read gifts only: no message strings are retained at all.
- **Command line** — `--help`/`-h` and `--version`/`-V` now work, so a
  packaged binary can be identified without opening a window.
- **Responsive layout** — the window has no minimum size any more. The toolbar
  wraps, the stat cards drop from four columns to two and then to one, and
  below that they collapse into a single row of inline chips. When the window
  is too small to split, the two panels fall back to a single full-width panel
  instead of two unusable slivers.

### Changed

- **Memory footprint** — the avatar cache is now a hard-bounded LRU of 128
  textures at 48×48 px (≈1.2 MiB) instead of 400 at 64×64 px (≈6.5 MiB), and
  the failure set is capped at 256 entries with FIFO eviction instead of
  growing without limit.
- **Avatar downloads** — a single shared HTTP client and a two-thread pool with
  256 KiB stacks replace one `reqwest::Client` and one 8 MiB-stack OS thread
  per avatar.
- **Rendering** — the chat and gift feeds are virtualised with
  `ScrollArea::show_rows`, so only the visible rows are laid out each frame
  instead of all 500 messages and 200 gifts.
- **Window** — the depth buffer, stencil buffer and multisampling are disabled,
  and the Tokio runtime uses 512 KiB thread stacks.
- **Header** — rebuilt as a two-row grid: a toolbar row (brand, username field,
  connect button, panel toggles, status pill, settings) and a four-column row
  of fixed-size stat cards. The username field is now exactly as tall as the
  buttons. Narrow windows switch to a two-row compact toolbar with icon-only
  toggles.
- **Panels** — every panel uses the same frame and inner margin, and the chat
  and gift rows are laid out on explicit column rectangles so avatars, names
  and the right-aligned gift cost line up across rows.
- **Settings** — the settings window is a two-column grid with aligned labels
  and controls, including the new notice filters.
- **Protocol** — `WebcastMemberMessage` and `WebcastSocialMessage` are decoded
  alongside the existing messages, and `decode_events` now reuses the caller's
  buffer instead of allocating a `Vec` per event.

### Fixed

- **Emoji in chat** — egui bundles only a subset of Noto Emoji, so a comment
  containing an emoji outside that subset (🍿, 🥺, 🪿, and many others) was
  drawn as a blank square. The system emoji font cannot be used instead: on
  Debian and Ubuntu it is `NotoColorEmoji.ttf`, a colour-bitmap font that the
  rasteriser cannot read. A monochrome Noto Emoji (SIL OFL 1.1, 1662
  code points) is now compiled into the binary, so emoji render identically on
  every distribution without reading a font file at startup.
- **Square avatars** — the initial-letter placeholder was a circle, but a
  decoded profile picture was painted into the full square rect, so a row
  visibly changed shape the moment the download finished. Pictures are now
  masked to a circle when they are decoded.
- **Decorative nicknames** — nicknames written with "fancy fonts"
  (`𝓝𝓸𝓿𝓪`, `𝕹𝖔𝖛𝖆`) live in the Mathematical Alphanumeric Symbols block,
  which the bundled text fonts do not cover at all. The math, DejaVu and Noto
  Sans system fonts are now appended as fallbacks when they exist, taking that
  block from 0 % to 97 % coverage.
- **Missing glyphs** — the join notice used `→`, which only exists in the
  monospace font, so it rendered as an invisible tofu box; it is now `👋`. The
  `⤓ Latest` and `⇄ Swap` buttons had the same problem and are now `⬇` and
  `↔`. All UI glyphs live in `crates/ui/src/glyphs.rs` and a test proves each
  one has a real bitmap instead of the shared missing-glyph cell.
- **Light theme** — choosing *Light* used to keep the dark visuals, because the
  light style was rebuilt from the captured dark style. Both themes are now
  captured and scaled independently, so switching repaints correctly.
- **Light theme contrast** — everything that *uses a colour* (usernames, avatar
  circles, gift repeats, like counters, the status pill) was generated as a
  pastel, which reads on a dark panel and vanishes on a light one: the
  usernames measured a 1.1–1.8 contrast ratio against the panel, far below the
  4.5:1 that WCAG AA asks for. Hues are now chosen per theme and every one of
  them is pushed through a luminance guard, so a colour is only painted once it
  clears 4.5:1 — 6:1 for the small status pill, whose antialiased strokes lose
  about a fifth of their ink. Secondary text also gets a higher alpha on light
  backgrounds, where egui's default faded out to roughly 3:1. Six tests assert
  the ratios instead of eyeballing them.
- **Window size** — the window could not be shrunk below 640 × 420 because of
  a hard `with_min_inner_size` clamp; it now resizes freely down to whatever
  the window manager allows.
- Stat cards no longer staircase downwards when the header is laid out inside
  an `egui::Grid`.
- Gift rows no longer collapse their columns to the content width, which left
  the diamond cost floating in the middle of the panel.
- A test replays every string the demo emits and fails if any of them would be
  drawn as the missing-glyph square, so an uncovered emoji cannot slip into a
  release again.

### Packaging

- **Debian revision 3** — this build is published as `0.2.0-3`. The crate
  version stays `0.2.0` because nothing in the public API changed, but the
  package revision moves so `apt` and `dpkg` treat it as a newer version than
  the `0.2.0-2` that was already handed out.
- `NotoEmoji-OFL.txt` is installed to `/usr/share/doc/live-chat/` to satisfy
  the SIL Open Font License.
- The README now shows the same layout in both themes
  (`docs/screenshot.png`, `docs/screenshot-light.png`).

## [0.1.0] - 2026-12-07

First public release. Everything below is new.

### Added

- **Connection** — connect to a TikTok LIVE stream by username (with or without
  `@`), no login and no cookies. Connection states: connecting, live, offline,
  reconnecting and error.
- **Auto-reconnect** — exponential backoff with jitter, capped at 60 s, so a
  flaky network or a temporary rate limit does not hammer TikTok. A streamer
  who is not broadcasting is reported as *offline* and polled until the stream
  starts.
- **Stats header** — current viewers, peak viewers, total likes and earned
  diamonds, reset on every new connection.
- **Live chat** — avatar, username and message, with auto-scroll that pauses
  while the user scrolls up and a bounded 500-message buffer.
- **Gifts** — avatar, username, gift name, repeat (combo) count and diamond
  cost. Gift streaks are merged into a single row and updated in place; the
  diamond cost is counted once, when the streak finishes.
- **Layouts** — horizontal (chat │ gifts) and vertical (chat over gifts), with
  hideable, swappable and resizable panels.
- **Themes** — light, dark or follow the system, plus adjustable font size and
  window opacity.
- **Persistent configuration** — `~/.config/live-chat/config.toml`, restored on
  startup and sanitised on load.
- **Avatar cache** — in-memory textures backed by a disk cache in
  `~/.cache/live-chat/avatars/`, with a coloured placeholder when an image
  cannot be loaded.
- **Demo mode** — `live-chat --demo` replays a scripted stream for offline
  exploration and screenshots.
- **Workspace layout** — `core` (domain, no UI and no TikTok), `tiktok`
  (adapter), `config` (TOML) and `ui` (egui), wired together in `src/main.rs`.
- **Tests** — unit tests for stats aggregation, gift streak merging, the chat
  buffer, username normalisation, backoff and config serialisation; protobuf
  parser tests built from anonymised real TikTok fixtures; integration tests
  driving a scripted `ChatSource`; layout and theme state tests.
- **CI** — `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`,
  `cargo build --release` and `cargo audit` on Ubuntu LTS.
- **Release automation** — on a `v*.*.*` tag: version check against
  `Cargo.toml`, tarball, `.deb` via `cargo-deb`, optional AppImage, SHA256
  checksums, published to GitHub Releases.
- **Dependabot** — weekly updates for Cargo and GitHub Actions.

### Known limitations

- TikTok only. No other platform in this release.
- Reading only: the app cannot send chat.
- The TikTok webcast protocol is unofficial and may break without notice.

[Unreleased]: https://github.com/albanysiswanto/live-chat/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/albanysiswanto/live-chat/releases/tag/v0.3.0
[0.2.2]: https://github.com/albanysiswanto/live-chat/releases/tag/v0.2.2
[0.2.1]: https://github.com/albanysiswanto/live-chat/releases/tag/v0.2.1
[0.2.0]: https://github.com/albanysiswanto/live-chat/releases/tag/v0.2.0
[0.1.0]: https://github.com/albanysiswanto/live-chat/releases/tag/v0.1.0
