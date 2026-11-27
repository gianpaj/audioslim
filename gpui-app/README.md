# AudioSlim (GPUI)

A native Rust build of AudioSlim on [GPUI](https://www.gpui.rs), Zed's
GPU-accelerated UI framework, with components from
[GPUI Kit](https://gpui-kit.com). It does what the Electrobun app in the repo
root does, as a single 16 MB binary with no webview or JavaScript runtime.

![screenshot](./screenshot.webp)

## Prerequisites

- macOS with Xcode installed. GPUI compiles Metal shaders at build time.
- Rust 1.100 or newer. GPUI uses `std::hint::cold_path`, which Rust 1.94
  rejects as unstable.
- ffmpeg, for example `brew install ffmpeg`.

## Run

```bash
cargo run
```

AudioSlim looks for ffmpeg in this order: `$AUDIOSLIM_FFMPEG_PATH`, the copy
bundled in `AudioSlim.app`, `/opt/homebrew/bin`, `/usr/local/bin`,
`/opt/local/bin`, then `$PATH`.

## Test

```bash
cargo test                      # unit tests plus one real wav→mp3 conversion
cargo test --test screenshots   # renders the window offscreen to target/screenshots
```

The screenshot test opens the real window in light and dark mode, converts
two generated WAVs through the view, and fails if any row doesn't finish. It
needs a GPU session, so plain `cargo test` skips it.

## Package

```bash
./scripts/bundle-macos.sh
```

The script writes `dist/AudioSlim.app`. It copies ffmpeg into
`Contents/Resources/bin` and ad-hoc signs the bundle. That ffmpeg is the
Homebrew build, which links Homebrew's dylibs, so the app only runs on Macs
that have them.

## Layout

```
src/
├── main.rs        window, menus, Cmd+Q, system appearance
├── app.rs         the AudioSlim view and conversion loop
├── converter.rs   ffmpeg lookup, arguments, output paths
├── types.rs       formats and their options
├── theme.rs       loads theme.json as the light and dark themes
└── theme.json     the macOS palette from the Electrobun app
tests/
└── screenshots.rs offscreen render and end-to-end conversion
```

Design notes and trade-offs live in
[`.agents/notes/proposed/architecture/2026-11-27-gpui-native-port.md`](../.agents/notes/proposed/architecture/2026-11-27-gpui-native-port.md).
