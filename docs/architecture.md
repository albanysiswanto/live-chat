# Architecture

## Goals

* Keep the domain logic free of both the GUI toolkit and the TikTok protocol.
* Make the network layer swappable and testable without a network.
* Never let a malformed event take the application down.

## Crates

```
live-chat (bin)
├── live-chat-ui      egui front-end
│   ├── live-chat-config
│   └── live-chat-core
├── live-chat-tiktok  TikTok adapter
│   └── live-chat-core
└── live-chat-config
```

`live-chat-core` has no dependency on `egui`, `reqwest` or `prost`. That is
enforced by the manifest, not by convention.

### `live-chat-core`

| Module | Responsibility |
|---|---|
| `model` | `User`, `ChatMessage`, `GiftEvent`, `Stats`, `ConnectionState` |
| `source` | `ChatSource` trait, `SourceEvent`, the event channel types |
| `state` | `SessionState` — folds `SourceEvent`s into view state |
| `buffer` | `ChatBuffer`, a bounded ring buffer (default 500) |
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

### `live-chat-ui`

| Module | Responsibility |
|---|---|
| `app` | `LiveChatApp` — header, settings window, panel layout, autosave |
| `theme` | theme preference, font scaling, panel alpha, per-user colours |
| `widgets` | `chat_panel`, `gifts_panel`, `stat`, `status_pill`, `avatar` |
| `avatar` | `AvatarCache` — memory textures + disk cache + placeholders |
| `connection` | `ConnectionController` — owns the Tokio runtime and the task |
| `demo` | `DemoSource` — scripted stream for `--demo` |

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

* Chat is a bounded ring buffer (500 messages) — memory is constant.
* Gift lines are bounded too (200) and merged by streak id, so a 10 000-combo
  streak is still one row.
* Avatars are 64×64 textures, capped at 400 in memory, downloaded on background
  threads and cached on disk by SHA-256 of the URL.
* `ScrollArea::stick_to_bottom` handles the "pause while the user scrolls up"
  behaviour without any custom state.

## Error handling

* Parsing never panics: unknown methods, undecodable frames and corrupt gzip
  streams are logged at `debug` and skipped.
* `TikTokError::UserNotFound` stops the loop and shows an error.
* `TikTokError::NotLive` reports *offline* and keeps polling with backoff.
* Everything else retries with exponential backoff up to 60 s.
