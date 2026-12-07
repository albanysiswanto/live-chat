# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
  connect button, status pill, settings) and a four-column row of fixed-size
  stat cards. The username field is now exactly as tall as the buttons.
- **Panels** — every panel uses the same frame and inner margin, and the chat
  and gift rows are laid out on explicit column rectangles so avatars, names
  and the right-aligned gift cost line up across rows.
- **Settings** — the settings window is a two-column grid with aligned labels
  and controls.

### Fixed

- Stat cards no longer staircase downwards when the header is laid out inside
  an `egui::Grid`.
- Gift rows no longer collapse their columns to the content width, which left
  the diamond cost floating in the middle of the panel.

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

[Unreleased]: https://github.com/albanysiswanto/live-chat/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/albanysiswanto/live-chat/releases/tag/v0.1.0
