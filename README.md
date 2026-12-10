# Live Chat Reader (TikTok) for Linux

A small, native Linux desktop app that shows a TikTok LIVE stream in realtime:
viewer stats, the live chat and the gift feed. You only type a **username** —
there is no login, no cookie jar and no account of any kind.

![Screenshot of the live chat reader in dark mode](docs/screenshot.png)

<sub>Dark and light themes carry their own colour palettes — the same layout,
readable on either background.</sub>

![Screenshot of the live chat reader in light mode](docs/screenshot-light.png)

> **Disclaimer** — TikTok has no public, official API for reading live events.
> This app speaks the same private webcast protocol the web player uses. It is
> unofficial, it can break whenever TikTok changes the protocol, and using it
> may conflict with TikTok's Terms of Service. Use it for personal,
> low-volume viewing at your own risk. The app never sends chat, never logs in
> and never writes chat history to disk.

---

## Features

| | |
|---|---|
| **Connect by username** | `@name` or `name`, no login. Status shows *connecting*, *live*, *offline*, *reconnecting* and *error*. |
| **Auto-reconnect** | Exponential backoff with jitter (1 s → 60 s) so a flaky network or a rate limit never hammers TikTok. |
| **Stats header** | A four-card grid: current viewers, peak viewers, total likes and earned diamonds. Reset on every new connection. |
| **Live chat** | Avatar, username and message. Auto-scrolls, pauses while you scroll up, keeps the last 500 messages. |
| **Activity notices** | Viewers joining, likes and shares appear inline in the chat feed (`👋 Rina joined`, `❤ Budi liked ×12`, `🔗 Sinta shared`). Each kind can be switched off. |
| **Gifts** | Avatar, username, gift name, repeat (combo) count and diamond cost. A gift streak is merged into one row and updated in place. |
| **Layouts** | Horizontal (chat │ gifts) or vertical (chat over gifts). Panels can be hidden, swapped and resized. |
| **Chat-only / gifts-only** | One-click 💬 and 🎁 toggles in the toolbar. Hiding the chat panel also stops buffering messages, so gifts-only mode uses less memory. |
| **Refresh** | The ⟳ button restarts the connection immediately, so the status is re-checked on demand instead of waiting for the next backoff tick. |
| **Overlay** | The 📌 toggle floats the reader above every other window and lets mouse clicks pass through to the app underneath while it is unfocused — watch chat over a game on a single monitor. `Alt+Tab` brings it back for clicking and typing. |
| **Responsive** | No minimum window size. The toolbar wraps, the stat cards go 4 → 2 → 1 columns and then collapse into inline chips, and a window too small to split shows a single full-width panel. |
| **Themes** | Light, dark, or follow the system. Font size and window opacity are adjustable. |
| **Persistent settings** | Everything is stored in `~/.config/live-chat/config.toml` and restored on startup. |
| **Light on memory** | Virtualised feeds (only visible rows are laid out), a 128-texture LRU avatar cache, one shared HTTP client and a two-thread download pool. |
| **Demo mode** | `live-chat --demo` replays a scripted stream so you can explore the UI offline. |

### Notes on wording

* **repeat** is the number of times a gift was sent in one combo/streak. The
  diamond cost of a streak is `diamond_count × repeat`, and it is only added to
  the total once the streak finishes — so the counter never double-counts.
* **Viewers** is the number of people watching *right now*. The peak is kept
  separately so a dip does not hide how popular the stream got.

---

## Installation on Linux Mint

Tested on **Linux Mint 22.3 "Zena"** (Ubuntu 24.04 base), X11 and Wayland,
x86_64.

### Option 1 — `.deb` package (recommended)

```bash
# Download the .deb for your architecture from the Releases page, then:
sudo apt install ./live-chat_0.2.1-1_amd64.deb
live-chat
```

`apt` pulls in the runtime libraries automatically. To remove it:

```bash
sudo apt remove live-chat
```

### Option 2 — tarball

```bash
tar -xzf live-chat-0.2.1-x86_64-unknown-linux-gnu.tar.gz
sudo install -Dm755 live-chat /usr/local/bin/live-chat
live-chat
```

The tarball contains the binary, `README.md` and `LICENSE-MIT` /
`LICENSE-APACHE`.

### Option 3 — build from source

System dependencies (Linux Mint / Ubuntu / Debian):

```bash
sudo apt update
sudo apt install -y build-essential pkg-config libssl-dev \
    libxkbcommon-dev libwayland-dev libx11-dev libxcb1-dev \
    libgl1-mesa-dev
```

Then:

```bash
git clone https://github.com/albanysiswanto/live-chat.git
cd live-chat
cargo build --release
sudo install -Dm755 target/release/live-chat /usr/local/bin/live-chat
```

Rust 1.82 or newer is required (`rustup` is the easiest way to get it).

#### Wayland notes

The binary is built with both the `wayland` and `x11` backends. On a Wayland
session it runs natively; if you hit driver problems, force XWayland:

```bash
WINIT_UNIX_BACKEND=x11 live-chat
```

#### Window transparency

The opacity slider needs a compositor. Cinnamon, MATE (with compositing on),
KDE and GNOME all provide one. Without a compositor the window simply stays
opaque.

---

## Updating an installed copy

Your settings are never part of the package: they live in
`~/.config/live-chat/config.toml`, so an update keeps the layout, theme,
opacity and last username exactly as you left them.

### `.deb` install (e.g. `0.2.0-3` → `0.2.1-1`)

```bash
# What is installed right now?
dpkg-query -W -f='${Version}\n' live-chat

# Close the app, download the newer .deb, then let apt replace the old one:
sudo apt install ./live-chat_0.2.1-1_amd64.deb
```

`apt install ./file.deb` treats a higher version as an upgrade, so `0.2.1-1`
cleanly replaces `0.2.0-3` (or `0.2.0-2`, or `0.1.0-1`) — no `remove` first,
and no `--reinstall`. Quit the app before updating: Linux will swap the file on disk
under a running process, but that process keeps executing the old code until
it is restarted.

If you would rather use `dpkg` directly:

```bash
sudo dpkg -i ./live-chat_0.2.1-1_amd64.deb
sudo apt --fix-broken install   # only if dpkg reported missing dependencies
```

Confirm both numbers:

```bash
live-chat --version                          # live-chat 0.2.1
dpkg-query -W -f='${Version}\n' live-chat   # 0.2.1-1
```

`--version` reports the upstream version; the `-1` suffix is the packaging
revision and only shows up in the package manager.

> **`0.2.0-3` was withdrawn.** That build leaked the glibc of the CI runner it
> was compiled on and declares `Depends: libc6 (>= 2.43)`, which no current
> Mint or Ubuntu release satisfies. `apt` answers it with
> *"live-chat : Depends: libc6 (>= 2.43) but 2.39-0ubuntu8.12 is to be
> installed"* and refuses to proceed. Nothing is broken on your machine — just
> skip that version: `0.2.1-1` is built against glibc 2.35 and installs
> normally over `0.2.0-2` or `0.2.0-3`.

To go back to an earlier package, install its `.deb` the same way — `apt`
asks for confirmation before downgrading, `dpkg -i` does it silently.

### tarball or source build

Overwrite the binary; nothing else changes:

```bash
sudo install -Dm755 live-chat /usr/local/bin/live-chat
```

---

## Usage

1. Start the app: `live-chat`. Run `live-chat --help` for the flags, or
   `live-chat --demo` to explore the UI with a scripted stream.
2. Type the streamer's username (with or without `@`) and press **Connect** (or
   <kbd>Enter</kbd>).
3. Watch the header for stats and the two panels for chat and gifts.
4. Use the **💬** and **🎁** buttons in the toolbar to show only chat or only
   gifts.
5. Press **⟳** to re-check the status straight away (the status pill shows
   *Connecting* until the answer arrives).
6. Open **⚙** to change the layout, theme, font size, opacity, the overlay,
   panel visibility, the notice filters and the split ratio. Changes are saved
   automatically.

The window can be resized down to whatever the window manager allows; the
layout adapts instead of clipping.

If the streamer is not live the status shows **Offline** and the app keeps
polling with backoff, so it starts showing data by itself once the stream
begins.

### Overlay mode

This is an overlay for your own desktop, not an OBS browser source: the window
stays on top of whatever you are doing, and it ignores the mouse so the game
underneath keeps receiving every click.

1. Turn it on with the **📌** toolbar button or **⚙ → Overlay → Float on top**.
2. The reader now floats above other windows. Clicking on it does nothing —
   the click goes to the window below. Lower the opacity in **⚙** so you can
   read chat over your game.
3. To interact with the reader again, switch to it with <kbd>Alt</kbd>+<kbd>Tab</kbd>:
   for as long as it has focus, clicks and scrolling work normally.
4. As soon as you focus another window it goes back to floating and
   click-through on its own. The setting survives a restart.

Both parts need a compositor that supports always-on-top windows and input
regions, which X11 and GNOME/KDE Wayland do. On a bare (non-composited)
session the window may keep receiving clicks; turn the overlay off in that
case.

### Configuration

`~/.config/live-chat/config.toml` (respects `$XDG_CONFIG_HOME`):

```toml
[ui]
font_scale = 1.0

[ui.layout]
mode = "horizontal"        # or "vertical"
order = ["chat", "gifts"]  # panel order, first one is on the left/top
split_ratio = 0.62         # 0.15 .. 0.85
show_chat = true
show_gifts = true

[ui.theme]
mode = "dark"              # "system", "light" or "dark"

[ui.notices]
join = true                # show "X joined" notices
like = true                # show "X liked xN" notices
share = true               # show "X shared" notices

[window]
width = 1100.0
height = 720.0
opacity = 1.0              # 0.3 .. 1.0
remember_size = true
overlay = false            # float above other windows, clicks pass through

[chat]
last_username = "someone"
auto_connect = false
buffer_capacity = 500
```

Avatar images are cached in `~/.cache/live-chat/avatars/`. Delete that folder
to reclaim the space; it is rebuilt on demand.

### Logging

```bash
LIVE_CHAT_LOG=debug live-chat
```

---

## Troubleshooting

| Symptom | What to do |
|---|---|
| **"user not found"** | Check the spelling. The username is the `@handle`, not the display name. |
| **Stuck on "Offline"** | The account is not broadcasting right now. The app retries automatically. |
| **"Reconnecting (try N)"** | Network hiccup or a temporary block. Backoff grows to 60 s; leave it running. |
| **No avatars** | The image CDN may be blocked. Chat and gifts still work; a coloured placeholder is shown. |
| **`error while loading shared libraries: libxkbcommon.so.0`** | `sudo apt install libxkbcommon0 libwayland-client0 libx11-6`. |
| **`Depends: libc6 (>= 2.43) but 2.39-... is to be installed`** | You have the withdrawn `0.2.0-3` package. Delete it and install `0.2.1-1` instead; see [Updating an installed copy](#updating-an-installed-copy). |
| **`failed to find a renderer` / blank window** | Install Mesa GL: `sudo apt install libgl1-mesa-dri`. |
| **Window is not transparent** | Your desktop needs a compositor; see the Wayland notes above. |
| **Overlay still catches clicks, or is not on top** | The compositor does not honour always-on-top or input regions. Turn the overlay off, or use a compositing window manager. |
| **Everything is huge / tiny** | Adjust the font size in **⚙**, or set `WINIT_X11_SCALE_FACTOR=1`. |
| **Protocol broke after a TikTok update** | The adapter is isolated in `crates/tiktok`; open an issue with the `LIVE_CHAT_LOG=debug` output. |

---

## Architecture

```
live-chat/
├── crates/
│   ├── core/     # domain models, aggregation, ChatSource trait — no UI, no TikTok
│   ├── tiktok/   # ChatSource implementation for TikTok (HTTP + WebSocket + protobuf)
│   ├── config/   # TOML load/save with sanitising
│   └── ui/       # egui: layout, theme, widgets, avatar cache
├── src/main.rs   # wiring: config + adapter + UI
├── tests/        # integration tests with a scripted ChatSource
└── docs/
```

`core` knows nothing about egui or TikTok. The `ChatSource` trait is the seam:
the UI receives a stream of `SourceEvent`s over a Tokio channel and folds them
into a `SessionState`. Adding another platform means writing one more adapter.

### Keeping it light

The UI is built to stay small and smooth on a modest laptop:

* **Virtualised feeds** — `ScrollArea::show_rows` lays out only the rows that
  are actually on screen, so a full 500-message buffer costs the same per frame
  as an empty one.
* **Bounded avatar cache** — at most 128 textures of 48×48 px (≈1.2 MiB) are
  kept, evicted least-recently-used first. Failed downloads are remembered in a
  bounded set so a broken URL is never retried in a loop.
* **One HTTP client, two threads** — avatars are fetched by a shared
  `reqwest::blocking::Client` on a two-thread pool with 256 KiB stacks, instead
  of a fresh client and an 8 MiB-stack thread per image.
* **No wasted GPU buffers** — the window requests no depth buffer, no stencil
  buffer and no multisampling, and the Tokio runtime uses 512 KiB stacks.
* **Notices are one line** — a join/like/share notice is a single `LayoutJob`
  line, not a two-line chat row, and hiding the chat panel stops the feed from
  buffering at all.
* **The emoji font costs no RAM** — the 867 KiB Noto Emoji is `include_bytes!`d
  into the executable, so it is served from the binary's read-only pages
  (page-cache backed, shared between processes) instead of being copied into
  the heap. Only the glyphs that are actually used are rasterised into the font
  atlas.

See [`docs/architecture.md`](docs/architecture.md) and
[`docs/protocol.md`](docs/protocol.md) for details.

---

## Development

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release
```

Tests that need the real TikTok endpoints are `#[ignore]`d and never run in CI.
`LIVE_CHAT_TEST_USER` must name a streamer who is **currently live**, otherwise
the event test reports that the account was offline:

```bash
LIVE_CHAT_TEST_USER=some_live_streamer \
  cargo test -p live-chat-tiktok -- --ignored --nocapture
```

Coverage for the domain layer:

```bash
cargo install cargo-llvm-cov
cargo llvm-cov -p live-chat-core --summary-only
```

### Contributing

1. Branch off `main` (`feat/…`, `fix/…`, `docs/…`).
2. Use [Conventional Commits](https://www.conventionalcommits.org/):
   `feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `ci:`, `chore:`.
3. Make sure `fmt`, `clippy -D warnings` and `test` pass.
4. Open a pull request. CI must be green.

Versioning follows [SemVer](https://semver.org/); the project stays in the
`0.x` range until the protocol handling is stable. `CHANGELOG.md` follows
[Keep a Changelog](https://keepachangelog.com/).

---

## License

Dual-licensed under either of

* Apache License, Version 2.0 ([`LICENSE-APACHE`](LICENSE-APACHE))
* MIT license ([`LICENSE-MIT`](LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution
intentionally submitted for inclusion in this project shall be dual-licensed as
above, without any additional terms or conditions.

### Third-party assets

`crates/ui/assets/NotoEmoji-Regular.ttf` is a monochrome instance of
[Noto Emoji](https://github.com/googlefonts/noto-emoji), Copyright 2013 Google
LLC, distributed under the [SIL Open Font License 1.1](https://openfontlicense.org/).
The licence text ships in the repository and in the `.deb` as
`crates/ui/assets/NotoEmoji-OFL.txt` and `/usr/share/doc/live-chat/NotoEmoji-OFL.txt`.
