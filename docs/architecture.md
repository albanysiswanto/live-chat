# Architecture

## Goals

* Keep the domain logic free of both the GUI toolkit and the TikTok protocol.
* Make the network layer swappable and testable without a network.
* Never let a malformed event take the application down.

## Crates

```
live-chat (desktop bin)          live-chat-android (cdylib, cargo-apk2)
├── live-chat-ui                 ├── live-chat-ui
│   ├── live-chat-config         ├── live-chat-config
│   └── live-chat-core           ├── live-chat-tiktok
├── live-chat-tiktok             └── live-chat-core
│   └── live-chat-core
└── live-chat-config
```

`live-chat-core` has no dependency on `egui`, `reqwest` or `prost`. That is
enforced by the manifest, not by convention.

### `live-chat-core`

| Module | Responsibility |
|---|---|
| `model` | `User`, `ChatMessage`, `GiftEvent`, `NoticeKind`, `Notice`, `FeedItem`, `Stats`, `ConnectionState` |
| `source` | `ChatSource` trait, `SourceEvent`, the event channel types |
| `state` | `SessionState` — folds `SourceEvent`s into view state; `NoticeFilter` |
| `feed` | `FeedBuffer`, a bounded ring buffer of `FeedItem`s (default 500) |
| `gift` | `GiftBook` — merges gift streaks and counts diamonds once |
| `backoff` | `Backoff` — exponential delay with jitter and a cap |
| `username` | `normalize_username` |
| `error` | `CoreError` via `thiserror` |

### `live-chat-tiktok`

| Module | Responsibility |
|---|---|
| `http` | room lookup, `ttwid` acquisition, shared `reqwest` client |
| `proto` | `prost` definitions for the webcast protobuf messages |
| `parse` | protobuf → `SourceEvent`, tolerant of unknown methods |
| `client` | `TikTokSource`: connect, heartbeat, ack, reconnect loop |
| `error` | `TikTokError` and its conversion into `CoreError` |

### `live-chat-config`

`AppConfig` with `ui`, `window` and `chat` sections. `load_from` sanitises every
value (clamps the font scale, opacity and split ratio, repairs the panel order)
so a hand-edited or corrupted file can never produce an unusable window.

### `live-chat-android`

A thin entry point compiled only for Android (`#![cfg(target_os = "android")]`).
It exports `android_main` for `android-activity`'s `NativeActivity`, initialises
`android_logger` (logcat tag `live-chat`, `Info`), derives the config and avatar
cache paths from the app's private files directory (`files/live-chat/`), forces
the desktop-only `overlay`/`opacity` settings off, defaults the first run to a
vertical layout, and calls `eframe::run_native` with `NativeOptions::android_app`
and no depth, stencil or MSAA buffers. `cargo-apk2` reads the manifest metadata
in `crates/android/Cargo.toml` (package id, SDK levels, permissions, launcher
activity, icon).

Platform TLS differs by target so the APK has no OpenSSL dependency: Android
crates enable `rustls` (+ webpki roots) on `reqwest` and `tokio-tungstenite`,
while desktop builds keep `native-tls`.

### `live-chat-ui`

| Module | Responsibility |
|---|---|
| `app` | `LiveChatApp` — header, settings window, `Arrangement`, overlay sync, autosave |
| `theme` | `BaseStyles`, theme preference, font scaling, panel alpha, per-user colours, the contrast guard (`legible`, `contrast_ratio`) |
| `fonts` | The font stack: bundled Noto Emoji, optional system fallbacks, glyph coverage |
| `glyphs` | Every glyph the UI draws, in one audited place |
| `widgets` | `chat_panel`, `gifts_panel`, `stat_card`, `stat_chip`, `panel_header`, `text_field`, `status_pill` |
| `avatar` | `AvatarCache` — memory textures + disk cache + placeholders |
| `connection` | `ConnectionController` — owns the Tokio runtime and the task |
| `demo` | `DemoSource` — scripted stream for `--demo` |
| `keyboard` | Android-only touch keyboard for the username field (compiled out on desktop) |

## Data flow

```
TikTokSource::run ──emit──▶ tokio mpsc channel ──drain──▶ SessionState ──▶ egui
        ▲                                                        │
        └──────────── ConnectionController (spawn/abort) ◀────────┘
```

1. `main` builds a `SourceFactory` (`Arc<dyn Fn() -> Box<dyn ChatSource>>`) and
   hands it to `LiveChatApp`.
2. `ConnectionController::connect` spawns `ChatSource::run` on a dedicated
   Tokio runtime and a forwarder task that calls `ctx.request_repaint()` for
   every event, so the UI wakes up without polling.
3. Each frame, `LiveChatApp` drains the channel into `SessionState`. All
   aggregation happens there, off the render path.
4. `disconnect` aborts both tasks. Dropping the receiver makes `emit` fail,
   which is how the source learns to stop.

## Why a push model

`ChatSource::run(self: Box<Self>, username, tx)` owns its own loop. That keeps
reconnect/backoff logic inside the adapter (where the protocol quirks live) and
gives the UI a single, uniform event stream. Cancellation is structural: drop
the receiver and the source exits at its next `emit`.

## State reset semantics

`SessionState` resets on `ConnectionState::Connecting`, which is emitted exactly
once at the start of a session. `Reconnecting` deliberately does **not** reset,
so a network blip does not wipe the viewer count, likes or diamonds.

## Rendering budget

* The chat feed is a bounded ring buffer (500 `FeedItem`s) holding both chat
  lines and activity notices — memory is constant. A notice is a single
  `LayoutJob` line, so it costs a fraction of a two-line chat row.
* Hiding the chat panel sets `capture_chat = false`, so incoming chat and
  notices are dropped instead of buffered. Gifts-only mode therefore retains no
  message strings at all.
* Gift lines are bounded too (200) and merged by streak id, so a 10 000-combo
  streak is still one row.
* Both feeds are virtualised with `ScrollArea::show_rows`: only the rows inside
  the viewport are laid out, so a full buffer costs the same per frame as an
  empty one. Rows are fixed-height and truncate with a hover tooltip.
* Avatars are 48×48 textures, capped at 128 in memory (≈1.2 MiB) and evicted
  least-recently-used first. Downloads run on a shared two-thread pool with
  256 KiB stacks behind one `reqwest::blocking::Client`, and the disk cache is
  keyed by SHA-256 of the URL. Failed URLs are remembered in a bounded set so a
  broken image is never retried in a loop.
* `ScrollArea::stick_to_bottom` handles the "pause while the user scrolls up"
  behaviour without any custom state.
* The window asks for no depth buffer, no stencil buffer and no multisampling,
  and the Tokio runtime uses 512 KiB thread stacks.
* The emoji font is `include_bytes!`d, so it lives in the executable's
  read-only pages: page-cache backed, shared between processes and free of
  anonymous RSS. Only the glyphs that are actually drawn are rasterised into
  the atlas, and the atlas grows on demand.
* Android font fallbacks are limited to the compact `/system/fonts` math and
  symbol faces; the CJK `.ttc` collections are deliberately skipped because
  loading one would add tens of megabytes of resident memory for a rare
  nickname.
* Android builds ask `eframe` for no depth, stencil or MSAA buffers just like
  the desktop build, and compile out the overlay/opacity controls.

## Layout rules

egui has two traps that cost real debugging time, so they are written down here:

* **Never put an `egui::Frame` inside an `egui::Grid` cell.** `Grid::advance`
  records the cell's `widget_rect.height()` as the row height and centres the
  next row's cells inside it, so the row grows a little every frame and the
  cells staircase downwards.
* **Never use `Ui::scope_builder` (or `allocate_ui_with_layout`) for a
  fixed-size cell.** Both end with `advance_cursor_after_rect(child.min_rect())`,
  and the child's `min_rect` only grows to the *content* extent — so the parent
  cursor advances by the content width, not the requested width, and the column
  silently shrinks. Use `ui.new_child(UiBuilder::new().max_rect(rect).layout(..))`
  instead: its `Drop` only unions `min_rect` into the parent and never moves the
  cursor.

`widgets::stat_card` and the feed rows therefore allocate an exact rectangle and
paint into it with `new_child`, which keeps every column on a rigid grid. The
`stat_cards_form_a_rigid_grid` test renders three frames and asserts the cards
do not move.

### Responsive degradation

The window has no minimum size, so the layout has to survive very small
viewports. It degrades in a fixed order, each step decided by a pure function
that is unit-tested without a GPU:

| Step | Trigger | Effect |
|---|---|---|
| Toolbar | width < 560 pt | two rows: icon-only panel toggles + status + ⚙, then the username field and Connect |
| Stat cards | width < 4 × 96 pt + gaps | 4 → 2 → 1 columns (`widgets::stat_columns`) |
| Stat chips | card grid would take > 40 % of the height | one wrapped row of inline chips (`widgets::use_compact_stats`) |
| Panels | width < 2 × 120 pt + 24 pt gap | `Arrangement::Single` — one full-width panel instead of two slivers |

`Arrangement` (`Horizontal` → `Vertical` → `Single`) is computed by
`app::arrangement(mode, width, height)` and covered by
`arrangement_falls_back_when_the_window_is_narrow`,
`arrangement_shows_one_panel_when_nothing_fits` and
`renders_across_a_range_of_window_sizes`.

## Overlay mode

The overlay reuses two existing egui viewport commands instead of touching the
window handle directly (eframe exposes no `winit` window, and `main.rs` forbids
unsafe code):

| Command | `egui-winit` effect |
|---|---|
| `ViewportCommand::WindowLevel(AlwaysOnTop \| Normal)` | `winit` window level, applied by the window manager |
| `ViewportCommand::MousePassthrough(bool)` | `window.set_cursor_hittest(!passthrough)` — an empty X11 input shape / Wayland input region |

The state machine is a pure function,

```rust
fn passthrough(overlay: bool, focused: bool) -> bool { overlay && !focused }
```

so the window swallows clicks exactly while the overlay is on *and* the window
is not focused. `ctx.input(|i| i.focused)` is updated from `WindowEvent::Focused`,
which also schedules a repaint, so `Alt+Tab` turns click-through off within one
frame and focusing anything else turns it back on. The applied state is cached in
`OverlayState` so the two commands are only sent when they change — hit-testing
round-trips to the display server otherwise.

X11 restores the full input shape on resize, so the overlay can still be resized
while it is click-through. On a compositor that refuses either operation `winit`
logs a warning and the window keeps normal behaviour; nothing panics.

## Android specifics

* **Storage** — Android has no XDG paths. `LiveChatApp` receives the config path
  and cache directory through `set_config_path` / `set_cache_dir`, so the UI
  crate never hard-codes a platform path. On Android they resolve to
  `<app files dir>/live-chat/config.toml` and `.../avatars/`.
* **Touch keyboard** — the window toolkit (`winit` 0.30's Android backend) emits
  touch, key and resize events but no `WindowEvent::Ime` or `InputConnection`
  text, so the username field uses a `Button` that toggles an in-app egui
  keyboard (`TOUCH_KEYBOARD = cfg!(target_os = "android")`) instead of a
  `TextEdit`. Desktop builds keep the native `TextEdit`.
* **Desktop-only features** — `DESKTOP_WINDOW_FEATURES` gates the opacity slider
  and the overlay toggle, and the overlay state sync is skipped on Android.
  Theme selection, layouts, chat/gifts feeds, refresh, notices and statistics
  work identically.
* **Signing** — release APKs are signed by `cargo-apk2` from the
  `CARGO_APK_RELEASE_KEYSTORE` / `CARGO_APK_RELEASE_KEYSTORE_PASSWORD`
  environment variables (GitHub secrets in the release workflow). The keystore
  is never committed.

## Error handling

* Parsing never panics: unknown methods, undecodable frames and corrupt gzip
  streams are logged at `debug` and skipped.
* `TikTokError::UserNotFound` stops the loop and shows an error.
* `TikTokError::NotLive` reports *offline* and keeps polling with backoff.
* Everything else retries with exponential backoff up to 60 s.
