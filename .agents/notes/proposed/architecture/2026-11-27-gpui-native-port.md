# Agent Note: GPUI native port

Status: proposed — built on the `port/gpui` branch in `gpui-app/`; the Electrobun app is still the shipped one

## Problem

AudioSlim ships as an Electrobun app: a Bun main process, a React UI in
WKWebView, and a typed RPC bridge between them. A one-window converter carries
two runtimes, a bundler, a CSS toolchain, and an RPC contract that exists only
to cross the process boundary.

## Proposal

Rebuild the app as one Rust binary on GPUI, Zed's GPU-accelerated UI
framework, in `gpui-app/`. The Electrobun source stays in place so the two apps
can be compared side by side.

**UI kit.** `gpui-kit` 0.11, Longbridge's GPUI Component library behind one
crate. It pins a matching GPUI snapshot (`gpui-pre` 0.3.14) and re-exports it.
The app uses its `Button`, `ButtonGroup`, `Select`, `Slider`, `Tooltip`, theme
registry and Lucide icons.

**No RPC layer.** `app.rs` calls `converter.rs` directly. Each ffmpeg run is a
blocking `std::process::Command` on GPUI's background executor. The batch loop
in `cx.spawn` updates the file's row before and after each run, so per-file
progress needs no channel.

**Native dialogs.** `cx.prompt_for_paths` is the file picker. `window.prompt`
shows an NSAlert for the overwrite confirmation, like the Electrobun app's
native message box. Buttons are `[Cancel, Overwrite]`, so Return and Escape
both cancel.

**Drag and drop.** GPUI's `ExternalPaths` payload carries real file paths, so
the `file://` URI parsing in `DropZone.tsx` has no counterpart.

**Theme.** `src/theme.json` holds the Electrobun palette (system blue, Apple
grays) as a GPUI Kit light and dark theme. `theme::install` registers both,
and the window re-syncs on every system appearance change. Keys the file
leaves out fall back to GPUI Kit's defaults.

**Visual check.** `tests/screenshots.rs` uses GPUI's `VisualTestAppContext` to
open the real view offscreen with Metal rendering. It converts two generated
WAVs through the view, asserts every row ends `Done`, and saves light and dark
PNGs. It is a `harness = false` test with `test = false` because the macOS
platform must own the main thread and needs a GPU session.

**Packaging.** `scripts/bundle-macos.sh` builds `dist/AudioSlim.app` with
ffmpeg in `Contents/Resources/bin` and an ad-hoc signature. The bundle ID is
`it.gianpaolo.audioslim.gpui`, so it does not share preferences with the
Electrobun build.

### Behavior that differs from the Electrobun app

- An input whose extension matches the target in any case (`song.MP3` to
  MP3) writes `song_converted.mp3`. The TypeScript version compared full paths
  case-sensitively. On a case-insensitive volume, ffmpeg would then read and
  write the same file.
- The quality shown in the slider is always passed to ffmpeg. In the
  Electrobun app the initial MP3 quality of 2 was displayed but not sent until
  the user changed format.
- While a batch runs, the drop zone, Choose Files, Clear All and per-row
  remove are disabled. Progress is keyed by path, and the list cannot change
  under the running batch.
- Closing the window quits the app.
- The menu bar has the AudioSlim menu only (Services, Hide, Hide Others, Show
  All, Quit with `Cmd+Q`). There is no Edit menu because the window has no
  text fields.
- There is no `openOutputPath` equivalent. The Electrobun RPC existed, but no
  UI called it.

### Size and memory against Electrobun

Measured on 2026-11-27 on an Apple Silicon Mac. The Electrobun column is the
installed 0.2.0 release (`/Applications/audioslim.app`). The GPUI column is
`scripts/bundle-macos.sh` output. Memory is read six seconds after launch with
an empty file list.

| | Electrobun 0.2.0 | GPUI |
| --- | --- | --- |
| `.app` on disk | 70 MB | 17 MB |
| `.app` zipped | 24.4 MB | 7.1 MB |
| DMG | 17.8 MB (release asset) | 7.3 MB (`hdiutil` ULFO) |
| Largest file | `bun` runtime, 57.5 MB | `audioslim`, 16.4 MB |
| Processes | 5: launcher, bun, 3 WebKit | 1 |
| Memory footprint | 153 MB | 54 MB |
| Resident memory | 219 MB | 115 MB |
| Declared macOS floor | 13.0 (`bun`) | 11.0 (Rust default) |
| Source lines | 1,731 | 1,589 |
| Locked dependencies | about 230 npm packages | 853 crates |

Both bundles carry a 0.4 MB Homebrew ffmpeg that loads Homebrew's dylibs. The
GPUI cost moves to the developer: `target/` reaches 9.7 GB, and a release
rebuild after an app change takes 31 seconds (thin LTO, one codegen unit).
The 11.0 floor is what the binary declares. Nobody has run it on macOS 11.

## Alternatives considered

- **gpui-component directly instead of gpui-kit.** Same components, but the
  app would have to pin the matching `gpui-pre` version by hand. gpui-kit
  exists to do that pinning.
- **Upstream `gpui` 0.2.x from crates.io with hand-built widgets.** It lags far
  behind the snapshot GPUI Kit targets. A select menu, slider and segmented
  control would be written from scratch.
- **Smaller kits listed in awesome-gpui** (gpuicn, guise, Ely GPUI Components,
  adabraka-ui). They are younger and less used. None is backed by a shipped
  commercial app the way GPUI Kit is by Longbridge Pro.
- **Upgrading Electrobun instead of porting.** The shipped app uses
  Electrobun 1.15.1 with Bun 1.3.9. Electrobun 2.0.7, the latest stable on
  2026-11-27, ships Bun 1.4.4.
  - Size: Bun's darwin-arm64 executable grows from 60.3 MB to 88.7 MB, so
    the app would gain about 28 MB.
  - macOS floor: Electrobun 2.0.5 raises the minimum to macOS 14.
  - Migration: 2.0 replaces the CLI with Hutch and changes the config.
  - Memory: Bun 1.4 claims up to 35% less memory. That shrinks only the
    96 MB Bun process, not the 57 MB of WebKit processes.

  Electrobun 1.16.0 fixes an RPC listener leak and adds API-key
  notarization, so 1.18.1 is the cheapest Electrobun upgrade if that app
  stays. Electrobun 2's Rust main process drops Bun but keeps the webview,
  and needs a Rust rewrite of the back end anyway.
- **Freya** (the `port/freya` branch). A different Rust GUI stack. This note
  does not choose between the two ports.
- **In-window `Dialog` for overwrite confirmation.** A styled modal costs an
  open-state field and a dialog layer, and the original used a native alert.
- **Mutating theme colors in code after each appearance change.** It works,
  but colors would be scattered through Rust. GPUI Kit's theme file format
  keeps them in one JSON file that its loader validates.
- **A screenshot mode inside the app binary** (env var plus
  `Window::render_to_image`). It ships test-only code in the product and needs
  the `test-support` feature in release builds. The separate test keeps that
  feature in dev-dependencies.

## Acceptance criteria

- Feature parity with the Electrobun app: drop or pick files, seven output
  formats, format-aware bitrate, sample rate, channel and quality options,
  per-file status with before/after sizes, overwrite confirmation, dark mode
  that follows the system, and `Cmd+Q`.
- ffmpeg lookup order: `AUDIOSLIM_FFMPEG_PATH`, the bundled
  `Contents/Resources/bin/ffmpeg`, Homebrew and MacPorts paths, then `$PATH`.
  A unit test pins the bundled copy ahead of system installs.
- `cargo test` covers argument building, output paths, overwrite detection,
  lookup order and one real wav→mp3 conversion (skipped without ffmpeg).
- `cargo test --test screenshots` passes and its PNGs match the Electrobun
  layout.

## Risks

- **Toolchain floor.** `gpui-pre` 0.3.14 calls `std::hint::cold_path`, which
  Rust 1.94 rejects as unstable. The port builds on Rust 1.100.
- **Pre-release GPUI.** `gpui-pre` is a snapshot of Zed's in-repo crate, and
  GPUI Kit pins it exactly (`=0.3.14`). Upgrades move with GPUI Kit releases.
- **Bundled ffmpeg still needs Homebrew.** `bundle-macos.sh` copies
  Homebrew's ffmpeg to `Contents/Resources/bin/ffmpeg`. It is a separate
  program that the app runs as a child process, not part of the `audioslim`
  binary. The copy is 452 KB because the audio code lives in 32 Homebrew
  dylibs under `/opt/homebrew`, linked directly, and the bundle carries none
  of them. On a Mac without Homebrew's ffmpeg, the bundled copy fails to
  start. The Electrobun build bundles a 0.4 MB Homebrew ffmpeg with the same
  limit. Two fixes would make the app run on any Mac:
  1. Bundle a statically linked ffmpeg, one larger file with no outside
     libraries.
  2. Copy the dylibs into the bundle and rewrite ffmpeg's load paths to them.

  Either makes the app noticeably larger than 17 MB. Nobody has measured by
  how much.
- **No DMG or notarization.** The script stops at an ad-hoc signed `.app`. The
  Homebrew cask expects a release DMG, which this branch does not produce.
- **Select and slider interactions are not covered by tests.** The screenshot
  test drives files, format and conversion through the view's methods. It
  does not click the select menus or drag the slider.
