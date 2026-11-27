//! Renders AudioSlim offscreen in light and dark mode, runs one real
//! conversion through the UI, and saves PNGs to `target/screenshots/`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use audioslim::app::{AudioSlim, FileStatus};
use audioslim::converter;
use audioslim::types::OutputFormat;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

const SIZE: (f32, f32) = (900., 700.);

fn main() {
    let out_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/screenshots");
    std::fs::create_dir_all(&out_dir).unwrap();

    let ffmpeg = converter::resolve_ffmpeg();
    if converter::check_ffmpeg().is_err() {
        eprintln!("skipping: ffmpeg not found");
        return;
    }
    let inputs = sample_inputs(&ffmpeg);

    let mut cx = VisualTestAppContext::with_asset_source(
        gpui_kit::platform::current_platform(false),
        Arc::new(gpui_kit::assets::Assets),
    );
    cx.update(|cx| {
        gpui_kit::init(cx);
        audioslim::theme::install(cx);
    });

    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        cx.update(|cx| Theme::change(mode, None, cx));
        let (window, view) = open(&mut cx);
        cx.run_until_parked();
        save(
            &mut cx,
            window,
            &out_dir.join(format!("empty-{}.png", mode.name())),
        );

        cx.update_window(window, |_, window, cx| {
            view.update(cx, |view, cx| {
                view.add_files(inputs.iter().cloned(), cx);
                view.set_format(OutputFormat::Ogg, window, cx);
            })
        })
        .unwrap();
        cx.run_until_parked();
        save(
            &mut cx,
            window,
            &out_dir.join(format!("files-{}.png", mode.name())),
        );

        cx.update_window(window, |_, window, cx| {
            view.update(cx, |view, cx| view.convert(window, cx))
        })
        .unwrap();
        cx.run_until_parked();
        save(
            &mut cx,
            window,
            &out_dir.join(format!("converted-{}.png", mode.name())),
        );

        cx.read(|cx| {
            for status in view.read(cx).statuses() {
                assert!(matches!(status, FileStatus::Done(_)), "{status:?}");
            }
        });
        for input in &inputs {
            std::fs::remove_file(converter::build_output_path(input, OutputFormat::Ogg)).unwrap();
        }
        cx.update_window(window, |_, window, _| window.remove_window())
            .unwrap();
    }

    std::fs::remove_dir_all(inputs[0].parent().unwrap()).unwrap();
    println!("screenshots written to {}", out_dir.display());
}

fn open(cx: &mut VisualTestAppContext) -> (AnyWindowHandle, Entity<AudioSlim>) {
    let mut view = None;
    let window = cx
        .open_offscreen_window(size(px(SIZE.0), px(SIZE.1)), |window, cx| {
            let audioslim = cx.new(|cx| AudioSlim::new(window, cx));
            view = Some(audioslim.clone());
            cx.new(|cx| gpui_kit::base::Root::new(audioslim, window, cx))
        })
        .unwrap();
    (window.into(), view.unwrap())
}

fn save(cx: &mut VisualTestAppContext, window: AnyWindowHandle, path: &Path) {
    cx.capture_screenshot(window).unwrap().save(path).unwrap();
}

/// Two short sine-wave WAVs in a fresh temp directory.
fn sample_inputs(ffmpeg: &Path) -> Vec<PathBuf> {
    let dir = std::env::temp_dir().join(format!("audioslim-screenshots-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    [("Morning Walk.wav", 440), ("Interview take 2.wav", 330)]
        .into_iter()
        .map(|(name, hz)| {
            let path = dir.join(name);
            let status = Command::new(ffmpeg)
                .args([
                    "-f",
                    "lavfi",
                    "-i",
                    &format!("sine=frequency={hz}:duration=2"),
                    "-y",
                ])
                .arg(&path)
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .unwrap();
            assert!(status.success());
            path
        })
        .collect()
}
