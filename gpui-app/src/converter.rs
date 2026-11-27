//! ffmpeg discovery and single-file conversion.
//!
//! Everything here is blocking; the UI runs it on GPUI's background executor.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::types::{ConversionOptions, OutputFormat};

/// Overrides every other ffmpeg location when set to an existing file.
pub const FFMPEG_ENV: &str = "AUDIOSLIM_FFMPEG_PATH";

/// Candidate ffmpeg binaries, most preferred first.
///
/// The bundled binary wins over system installs so packaged builds never
/// depend on the user's `$PATH`.
fn ffmpeg_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Some(path) = std::env::var_os(FFMPEG_ENV) {
        candidates.push(PathBuf::from(path));
    }

    // Packaged app: AudioSlim.app/Contents/MacOS/audioslim -> Contents/Resources/bin/ffmpeg
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        candidates.push(exe_dir.join("../Resources/bin/ffmpeg"));
    }

    if cfg!(target_os = "macos") {
        for path in [
            "/opt/homebrew/bin/ffmpeg",
            "/usr/local/bin/ffmpeg",
            "/opt/local/bin/ffmpeg",
        ] {
            candidates.push(PathBuf::from(path));
        }
    }

    candidates
}

/// The ffmpeg to run: the first existing candidate, else plain `ffmpeg`
/// resolved through `$PATH`.
pub fn resolve_ffmpeg() -> PathBuf {
    ffmpeg_candidates()
        .into_iter()
        .find(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("ffmpeg"))
}

/// Returns ffmpeg's version line, or an error explaining where it looked.
pub fn check_ffmpeg() -> Result<String, String> {
    let ffmpeg = resolve_ffmpeg();
    let not_found = || {
        format!(
            "ffmpeg not found. Tried: {}. You can also set {FFMPEG_ENV}.",
            ffmpeg.display()
        )
    };

    let output = Command::new(&ffmpeg)
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .map_err(|_| not_found())?;
    if !output.status.success() {
        return Err(not_found());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout.lines().next().unwrap_or("ffmpeg found").to_string())
}

/// `<dir>/<stem>.<ext>` next to the input, or `<stem>_converted.<ext>` when
/// that would be the input itself.
///
/// The extension comparison ignores case: on a case-insensitive volume
/// `song.MP3` and `song.mp3` are the same file.
pub fn build_output_path(input: &Path, format: OutputFormat) -> PathBuf {
    let ext = format.extension();
    let stem = input
        .file_stem()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| OsString::from("output"));
    let same_ext = input
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext));

    let mut name = stem;
    if same_ext {
        name.push("_converted");
    }
    name.push(".");
    name.push(ext);

    input.with_file_name(name)
}

pub fn build_ffmpeg_args(
    input: &Path,
    output: &Path,
    options: &ConversionOptions,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["-i".into(), input.into(), "-y".into()];

    if let Some(bitrate) = options.bitrate {
        args.extend(["-b:a".into(), bitrate.into()]);
    }
    if let Some(rate) = options.sample_rate {
        args.extend(["-ar".into(), rate.to_string().into()]);
    }
    if let Some(channels) = options.channels {
        args.extend(["-ac".into(), channels.to_string().into()]);
    }
    if let Some(quality) = options.quality {
        let flag = match options.format {
            OutputFormat::Mp3 | OutputFormat::Ogg => Some("-q:a"),
            OutputFormat::Flac => Some("-compression_level"),
            _ => None,
        };
        if let Some(flag) = flag {
            args.extend([flag.into(), quality.to_string().into()]);
        }
    }

    let codec: &[&str] = match options.format {
        OutputFormat::Aac | OutputFormat::M4a => &["-c:a", "aac"],
        OutputFormat::Mp4 => &["-c:a", "aac", "-vn"],
        OutputFormat::Ogg => &["-c:a", "libvorbis"],
        _ => &[],
    };
    args.extend(codec.iter().map(OsString::from));

    args.push(output.into());
    args
}

/// Output paths that already exist and would be overwritten.
pub fn find_overwrite_targets(inputs: &[PathBuf], format: OutputFormat) -> Vec<PathBuf> {
    inputs
        .iter()
        .map(|input| build_output_path(input, format))
        .filter(|output| output.exists())
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Converted {
    pub output_path: PathBuf,
    pub input_size: Option<u64>,
    pub output_size: Option<u64>,
}

/// Converts one file with the given ffmpeg. Returns ffmpeg's stderr on failure.
pub fn convert_file(
    ffmpeg: &Path,
    input: &Path,
    options: &ConversionOptions,
) -> Result<Converted, String> {
    let output_path = build_output_path(input, options.format);
    let input_size = file_size(input);

    let output = Command::new(ffmpeg)
        .args(build_ffmpeg_args(input, &output_path, options))
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("Failed to run {}: {err}", ffmpeg.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "ffmpeg returned an unknown error".to_string()
        } else {
            stderr
        });
    }

    Ok(Converted {
        output_size: file_size(&output_path),
        output_path,
        input_size,
    })
}

fn file_size(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|m| m.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(args: Vec<OsString>) -> Vec<String> {
        args.into_iter().map(|a| a.into_string().unwrap()).collect()
    }

    #[test]
    fn mp3_args_map_every_option() {
        let options = ConversionOptions {
            format: OutputFormat::Mp3,
            bitrate: Some("192k"),
            sample_rate: Some(44100),
            channels: Some(2),
            quality: Some(2),
        };
        let args = build_ffmpeg_args(
            Path::new("/tmp/in.wav"),
            Path::new("/tmp/out.mp3"),
            &options,
        );
        assert_eq!(
            strings(args),
            [
                "-i",
                "/tmp/in.wav",
                "-y",
                "-b:a",
                "192k",
                "-ar",
                "44100",
                "-ac",
                "2",
                "-q:a",
                "2",
                "/tmp/out.mp3"
            ]
        );
    }

    #[test]
    fn container_formats_pick_codecs() {
        let args = |format| {
            strings(build_ffmpeg_args(
                Path::new("in.wav"),
                Path::new("out"),
                &ConversionOptions::for_format(format),
            ))
        };
        assert_eq!(args(OutputFormat::Mp4)[5..], ["-c:a", "aac", "-vn", "out"]);
        assert_eq!(args(OutputFormat::Ogg)[7..], ["-c:a", "libvorbis", "out"]);
        assert_eq!(
            args(OutputFormat::Flac),
            ["-i", "in.wav", "-y", "-compression_level", "5", "out"]
        );
        assert_eq!(args(OutputFormat::Wav), ["-i", "in.wav", "-y", "out"]);
    }

    #[test]
    fn bundled_ffmpeg_wins_over_system_installs() {
        let candidates = ffmpeg_candidates();
        let position = |suffix: &str| candidates.iter().position(|p| p.ends_with(suffix));
        let bundled = position("Resources/bin/ffmpeg").unwrap();
        assert!(bundled < position("/opt/homebrew/bin/ffmpeg").unwrap());
    }

    #[test]
    fn output_path_sits_next_to_input() {
        assert_eq!(
            build_output_path(Path::new("/music/a.wav"), OutputFormat::Mp3),
            Path::new("/music/a.mp3")
        );
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("audioslim-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn detects_overwrite_targets() {
        let dir = temp_dir("overwrite");
        let input = dir.join("track.wav");
        let existing = dir.join("track.mp3");
        std::fs::write(&input, "fake-wav").unwrap();
        std::fs::write(&existing, "fake-mp3").unwrap();

        assert_eq!(
            find_overwrite_targets(std::slice::from_ref(&input), OutputFormat::Mp3),
            [existing]
        );
        assert!(find_overwrite_targets(&[input], OutputFormat::Ogg).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Runs real ffmpeg; skipped when none is installed.
    #[test]
    fn converts_wav_to_mp3_end_to_end() {
        let Ok(version) = check_ffmpeg() else {
            eprintln!("skipping: ffmpeg not found");
            return;
        };
        assert!(version.to_lowercase().contains("ffmpeg"));

        let ffmpeg = resolve_ffmpeg();
        let dir = temp_dir("e2e");
        let input = dir.join("sample.wav");
        let status = Command::new(&ffmpeg)
            .args([
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1",
                "-c:a",
                "pcm_s16le",
                "-y",
            ])
            .arg(&input)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());

        let converted = convert_file(&ffmpeg, &input, &ConversionOptions::default()).unwrap();
        assert_eq!(converted.output_path, dir.join("sample.mp3"));
        assert!(converted.output_size.unwrap() > 0);
        assert!(converted.output_size < converted.input_size);

        let missing = convert_file(
            &ffmpeg,
            &dir.join("missing.wav"),
            &ConversionOptions::default(),
        );
        assert!(missing.unwrap_err().contains("missing.wav"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn output_path_never_targets_the_input() {
        assert_eq!(
            build_output_path(Path::new("/music/a.mp3"), OutputFormat::Mp3),
            Path::new("/music/a_converted.mp3")
        );
        assert_eq!(
            build_output_path(Path::new("/music/a.MP3"), OutputFormat::Mp3),
            Path::new("/music/a_converted.mp3")
        );
    }
}
