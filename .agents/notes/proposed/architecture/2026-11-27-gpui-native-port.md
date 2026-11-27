# Agent Note: GPUI native port

Status: proposed — implemented on the `port/gpui` branch in `gpui-app/`, not yet replacing the Electrobun app

## Problem

AudioSlim ships as an Electrobun app: a Bun main process, a React UI in
WKWebView, and a typed RPC bridge between them. A one-window converter carries
two runtimes, a bundler, a CSS toolchain, and an RPC contract that only exists
to cross the process boundary.

## Proposal

Rebuild the app as one Rust binary on GPUI (Zed's GPU-accelerated UI
framework), in `gpui-app/` on the `port/gpui` branch. The Electrobun source
stays untouched so both apps can be compared side by side.

- **UI kit:** `gpui-kit` 0.11 (Longbridge's GPUI Component). One dependency
  pins a matching GPUI snapshot (`gpui-pre`), re-exports it, and supplies the
  styled controls this app needs: `Button`/`ButtonGroup`, `Select`, `Slider`,
  `Label`, theme tokens, and Lucide icons.
- **No RPC layer:** the view calls `converter.rs` directly. Each ffmpeg run is
  a blocking `std::process::Command` on GPUI's background executor, and the
  batch loop in `cx.spawn` updates the file row after every file. Per-file
  progress needs no channel.
- **Native dialogs:** `cx.prompt_for_paths` for the file picker and
  `window.prompt` (NSAlert) for the overwrite confirmation, matching the
  Electrobun app's native message box.
- **Drag and drop:** GPUI's `ExternalPaths` drop payload delivers real file
  paths, so the `file://` URI parsing in `DropZone.tsx` has no counterpart.

## Alternatives considered

- **gpui-component directly instead of gpui-kit.** Same code, but the app
  would have to pin the matching `gpui-pre` version by hand. gpui-kit exists to
  do that pinning.
- **Upstream `gpui` 0.2.x from crates.io with hand-built widgets.** It lags
  far behind the snapshot GPUI Kit targets, and a select menu, slider and
  segmented control would be written from scratch.
- **Smaller kits from awesome-gpui** (gpuicn, guise, Ely GPUI Components,
  adabraka-ui). Younger and less used; none is backed by a shipped commercial
  app the way GPUI Kit is by Longbridge Pro.
- **Freya** (the `port/freya` branch). A different Rust GUI stack; this note
  does not choose between the two ports.
- **In-window `Dialog` for overwrite confirmation.** A styled modal, but it
  means an extra open-state field and a dialog layer, and the original app used
  a native alert.

## Acceptance criteria

- Same features as the Electrobun app: drop or pick files, seven output
  formats, format-aware bitrate, sample rate, channel and quality options,
  per-file status with before/after sizes, overwrite confirmation, dark mode
  that follows the system, and `Cmd+Q`.
- ffmpeg resolution order: `AUDIOSLIM_FFMPEG_PATH`, the bundled
  `Contents/Resources/bin/ffmpeg`, Homebrew/MacPorts paths, then `$PATH`.
- `cargo test` covers argument building, output paths, overwrite detection,
  and one real wav→mp3 conversion (skipped without ffmpeg).

## Risks

- **Toolchain floor.** `gpui-pre` 0.3.14 uses `std::hint::cold_path`, which
  Rust 1.94 rejects as unstable; the port builds on Rust 1.100.
- **Pre-release GPUI.** `gpui-pre` is a snapshot of Zed's in-repo crate, and
  GPUI Kit pins it exactly (`=0.3.14`). Upgrades move in lockstep with GPUI Kit
  releases.
- **Bundled ffmpeg is the Homebrew binary.** It links Homebrew dylibs, so the
  packaged app only runs where those exist. The Electrobun build copies the
  same binary and shares this limit.
