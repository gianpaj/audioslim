//! Output formats, their tunable options, and small display helpers.

use std::path::Path;

/// Input extensions accepted from the file picker and drag-and-drop.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "wav", "mp3", "ogg", "flac", "aac", "m4a", "mp4", "wma", "aiff",
];

pub const BITRATES: &[&str] = &["64k", "128k", "192k", "256k", "320k"];
pub const SAMPLE_RATES: &[u32] = &[22050, 44100, 48000, 96000];
pub const CHANNELS: &[(u32, &str)] = &[(1, "Mono"), (2, "Stereo")];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputFormat {
    #[default]
    Mp3,
    Wav,
    Aac,
    Ogg,
    Flac,
    M4a,
    Mp4,
}

/// The quality knob a format exposes, if any.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QualityConfig {
    pub label: &'static str,
    pub min: i32,
    pub max: i32,
    pub default: i32,
}

impl OutputFormat {
    pub const ALL: [OutputFormat; 7] = [
        Self::Mp3,
        Self::Wav,
        Self::Aac,
        Self::Ogg,
        Self::Flac,
        Self::M4a,
        Self::Mp4,
    ];

    /// File extension, also used as the ffmpeg output suffix.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Wav => "wav",
            Self::Aac => "aac",
            Self::Ogg => "ogg",
            Self::Flac => "flac",
            Self::M4a => "m4a",
            Self::Mp4 => "mp4",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mp3 => "MP3",
            Self::Wav => "WAV",
            Self::Aac => "AAC",
            Self::Ogg => "OGG",
            Self::Flac => "FLAC",
            Self::M4a => "M4A",
            Self::Mp4 => "MP4",
        }
    }

    pub fn supports_bitrate(self) -> bool {
        !matches!(self, Self::Wav | Self::Flac)
    }

    pub fn quality(self) -> Option<QualityConfig> {
        match self {
            Self::Mp3 => Some(QualityConfig {
                label: "VBR Quality (0=best, 9=worst)",
                min: 0,
                max: 9,
                default: 2,
            }),
            Self::Ogg => Some(QualityConfig {
                label: "Quality (-1 to 10, higher=better)",
                min: -1,
                max: 10,
                default: 5,
            }),
            Self::Flac => Some(QualityConfig {
                label: "Compression Level (0=fast, 8=small)",
                min: 0,
                max: 8,
                default: 5,
            }),
            _ => None,
        }
    }
}

pub const DEFAULT_BITRATE: &str = "192k";

/// Everything ffmpeg needs besides the input and output paths.
#[derive(Debug, Clone, PartialEq)]
pub struct ConversionOptions {
    pub format: OutputFormat,
    pub bitrate: Option<&'static str>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub quality: Option<i32>,
}

impl ConversionOptions {
    /// Defaults for a format: its default bitrate and quality, and the
    /// source's own sample rate and channel layout.
    pub fn for_format(format: OutputFormat) -> Self {
        Self {
            format,
            bitrate: format.supports_bitrate().then_some(DEFAULT_BITRATE),
            sample_rate: None,
            channels: None,
            quality: format.quality().map(|q| q.default),
        }
    }
}

impl Default for ConversionOptions {
    fn default() -> Self {
        Self::for_format(OutputFormat::default())
    }
}

pub fn is_audio_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| AUDIO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

pub fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{:.1} MB", b / MB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_follow_format() {
        let mp3 = ConversionOptions::for_format(OutputFormat::Mp3);
        assert_eq!(mp3.bitrate, Some("192k"));
        assert_eq!(mp3.quality, Some(2));

        let wav = ConversionOptions::for_format(OutputFormat::Wav);
        assert_eq!(wav.bitrate, None);
        assert_eq!(wav.quality, None);

        let flac = ConversionOptions::for_format(OutputFormat::Flac);
        assert_eq!(flac.bitrate, None);
        assert_eq!(flac.quality, Some(5));
    }

    #[test]
    fn audio_paths_match_case_insensitively() {
        assert!(is_audio_path(Path::new("/a/song.MP3")));
        assert!(is_audio_path(Path::new("take.aiff")));
        assert!(!is_audio_path(Path::new("notes.txt")));
        assert!(!is_audio_path(Path::new("no_extension")));
    }

    #[test]
    fn file_sizes_are_human_readable() {
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(1536), "1.5 KB");
        assert_eq!(format_file_size(5 * 1024 * 1024), "5.0 MB");
    }
}
