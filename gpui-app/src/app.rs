//! The AudioSlim window: pick files, choose a format, convert.

use std::path::{Path, PathBuf};

use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::select::{Select, SelectEvent, SelectItem, SelectState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, IndexPath, Selectable as _, Sizable as _,
    StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::converter::{self, Converted};
use crate::types::{
    BITRATES, CHANNELS, ConversionOptions, DEFAULT_BITRATE, OutputFormat, SAMPLE_RATES,
    format_file_size, is_audio_path,
};

#[derive(Clone, Debug)]
pub enum FileStatus {
    Pending,
    Converting,
    Done(Converted),
    Error(String),
}

struct AudioFile {
    path: PathBuf,
    name: SharedString,
    status: FileStatus,
}

/// A labelled select option.
#[derive(Clone)]
struct Choice<V> {
    value: V,
    title: SharedString,
}

impl<V: Clone + PartialEq> SelectItem for Choice<V> {
    type Value = V;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &V {
        &self.value
    }
}

type ChoiceSelect<V> = Entity<SelectState<Vec<Choice<V>>>>;

pub struct AudioSlim {
    /// `None` until the startup ffmpeg check finishes.
    ffmpeg: Option<Result<String, String>>,
    files: Vec<AudioFile>,
    options: ConversionOptions,
    converting: bool,
    bitrate: ChoiceSelect<&'static str>,
    sample_rate: ChoiceSelect<Option<u32>>,
    channels: ChoiceSelect<Option<u32>>,
    quality: Entity<SliderState>,
    quality_subscription: Subscription,
    _subscriptions: Vec<Subscription>,
}

impl AudioSlim {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let options = ConversionOptions::default();

        let bitrate = choice_select(
            BITRATES.iter().map(|&b| Choice {
                value: b,
                title: b.into(),
            }),
            window,
            cx,
        );
        let sample_rate = choice_select(
            defaulted(
                SAMPLE_RATES
                    .iter()
                    .map(|&hz| (hz, format!("{hz} Hz").into())),
            ),
            window,
            cx,
        );
        let channels = choice_select(
            defaulted(CHANNELS.iter().map(|&(n, label)| (n, label.into()))),
            window,
            cx,
        );
        bitrate.update(cx, |select, cx| {
            select.set_selected_value(&DEFAULT_BITRATE, window, cx)
        });

        let subscriptions = vec![
            cx.subscribe_in(
                &bitrate,
                window,
                |this, _, SelectEvent::Confirm(value), _, cx| {
                    if let Some(value) = value {
                        this.options.bitrate = Some(*value);
                        cx.notify();
                    }
                },
            ),
            cx.subscribe_in(
                &sample_rate,
                window,
                |this, _, SelectEvent::Confirm(value), _, cx| {
                    this.options.sample_rate = value.flatten();
                    cx.notify();
                },
            ),
            cx.subscribe_in(
                &channels,
                window,
                |this, _, SelectEvent::Confirm(value), _, cx| {
                    this.options.channels = value.flatten();
                    cx.notify();
                },
            ),
        ];

        let (quality, quality_subscription) = quality_slider(options.format, cx);

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async { converter::check_ffmpeg() })
                .await;
            this.update(cx, |this, cx| {
                this.ffmpeg = Some(result);
                cx.notify();
            })
        })
        .detach();

        Self {
            ffmpeg: None,
            files: Vec::new(),
            options,
            converting: false,
            bitrate,
            sample_rate,
            channels,
            quality,
            quality_subscription,
            _subscriptions: subscriptions,
        }
    }

    /// Adds audio files, skipping duplicates and anything that isn't audio.
    pub fn add_files(&mut self, paths: impl IntoIterator<Item = PathBuf>, cx: &mut Context<Self>) {
        for path in paths {
            if !is_audio_path(&path) || self.files.iter().any(|f| f.path == path) {
                continue;
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            self.files.push(AudioFile {
                path,
                name: name.into(),
                status: FileStatus::Pending,
            });
        }
        cx.notify();
    }

    fn pick_files(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                this.update(cx, |this, cx| this.add_files(paths, cx)).ok();
            }
        })
        .detach();
    }

    pub fn set_format(
        &mut self,
        format: OutputFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if format == self.options.format {
            return;
        }
        self.options = ConversionOptions::for_format(format);

        self.bitrate.update(cx, |select, cx| {
            select.set_selected_value(&DEFAULT_BITRATE, window, cx)
        });
        for select in [&self.sample_rate, &self.channels] {
            select.update(cx, |select, cx| {
                select.set_selected_index(Some(IndexPath::new(0)), window, cx)
            });
        }
        (self.quality, self.quality_subscription) = quality_slider(format, cx);
        cx.notify();
    }

    fn set_status(&mut self, path: &Path, status: FileStatus, cx: &mut Context<Self>) {
        if let Some(file) = self.files.iter_mut().find(|f| f.path == path) {
            file.status = status;
            cx.notify();
        }
    }

    pub fn statuses(&self) -> impl Iterator<Item = &FileStatus> {
        self.files.iter().map(|file| &file.status)
    }

    /// Converts every listed file, asking first if any output already exists.
    pub fn convert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.files.is_empty() || self.converting {
            return;
        }

        let inputs: Vec<PathBuf> = self.files.iter().map(|f| f.path.clone()).collect();
        let options = self.options.clone();
        let confirm = overwrite_prompt(&inputs, options.format, window, cx);

        self.converting = true;
        cx.notify();

        cx.spawn(async move |this, cx| {
            if let Some(answer) = confirm
                && answer.await != Some(1)
            {
                return this.update(cx, |this, cx| {
                    this.converting = false;
                    cx.notify();
                });
            }

            this.update(cx, |this, cx| {
                for file in &mut this.files {
                    file.status = FileStatus::Pending;
                }
                cx.notify();
            })?;

            let ffmpeg = converter::resolve_ffmpeg();
            for input in inputs {
                this.update(cx, |this, cx| {
                    this.set_status(&input, FileStatus::Converting, cx)
                })?;

                let result = cx
                    .background_executor()
                    .spawn({
                        let (ffmpeg, input, options) =
                            (ffmpeg.clone(), input.clone(), options.clone());
                        async move { converter::convert_file(&ffmpeg, &input, &options) }
                    })
                    .await;
                let status = match result {
                    Ok(converted) => FileStatus::Done(converted),
                    Err(error) => FileStatus::Error(error),
                };
                this.update(cx, |this, cx| this.set_status(&input, status, cx))?;
            }

            this.update(cx, |this, cx| {
                this.converting = false;
                cx.notify();
            })
        })
        .detach();
    }
}

/// Asks before overwriting existing outputs. `None` when nothing would be overwritten.
fn overwrite_prompt(
    inputs: &[PathBuf],
    format: OutputFormat,
    window: &mut Window,
    cx: &mut App,
) -> Option<impl Future<Output = Option<usize>> + use<>> {
    let targets = converter::find_overwrite_targets(inputs, format);
    if targets.is_empty() {
        return None;
    }

    let count = targets.len();
    let mut detail: Vec<String> = targets
        .iter()
        .take(3)
        .map(|path| format!("• {}", path.display()))
        .collect();
    if count > 3 {
        detail.push(format!("• ...and {} more", count - 3));
    }

    let answer = window.prompt(
        PromptLevel::Warning,
        &format!(
            "AudioSlim is about to overwrite {count} existing file{}.",
            if count == 1 { "" } else { "s" }
        ),
        Some(&detail.join("\n")),
        &[
            PromptButton::cancel("Cancel"),
            PromptButton::new("Overwrite"),
        ],
        cx,
    );
    Some(async move { answer.await.ok() })
}

/// Prefixes choices with a "Default" entry meaning "keep the source's value".
fn defaulted(
    choices: impl Iterator<Item = (u32, SharedString)>,
) -> impl Iterator<Item = Choice<Option<u32>>> {
    std::iter::once(Choice {
        value: None,
        title: "Default".into(),
    })
    .chain(choices.map(|(value, title)| Choice {
        value: Some(value),
        title,
    }))
}

fn choice_select<V: Clone + PartialEq + 'static>(
    choices: impl Iterator<Item = Choice<V>>,
    window: &mut Window,
    cx: &mut Context<AudioSlim>,
) -> ChoiceSelect<V> {
    let choices: Vec<_> = choices.collect();
    cx.new(|cx| SelectState::new(choices, Some(IndexPath::new(0)), window, cx))
}

/// A fresh slider for the format's quality range. Formats without a quality
/// setting get an unused one so the field is never empty.
fn quality_slider(
    format: OutputFormat,
    cx: &mut Context<AudioSlim>,
) -> (Entity<SliderState>, Subscription) {
    let config = format.quality();
    let slider = cx.new(|_| {
        let state = SliderState::new().step(1.);
        match config {
            Some(q) => state
                .min(q.min as f32)
                .max(q.max as f32)
                .default_value(q.default as f32),
            None => state,
        }
    });
    let subscription = cx.subscribe(&slider, |this, _, event: &SliderEvent, cx| {
        let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
        let quality = Some(value.start().round() as i32);
        if this.options.quality != quality {
            this.options.quality = quality;
            cx.notify();
        }
    });
    (slider, subscription)
}

// MARK: Rendering

impl Render for AudioSlim {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (background, foreground, muted) =
            (theme.background, theme.foreground, theme.muted_foreground);
        let version = match &self.ffmpeg {
            Some(Ok(version)) => Some(version.clone()),
            _ => None,
        };
        let body = match &self.ffmpeg {
            Some(Err(error)) => self.render_ffmpeg_error(error, cx).into_any_element(),
            _ => v_flex()
                .gap_5()
                .child(self.render_drop_zone(cx))
                .when(!self.files.is_empty(), |this| {
                    this.child(self.render_file_list(cx))
                })
                .child(self.render_format_selector(cx))
                .child(self.render_options(cx))
                .child(self.render_convert_button(cx))
                .into_any_element(),
        };

        div()
            .id("root")
            .size_full()
            .overflow_y_scroll()
            .bg(background)
            .text_color(foreground)
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(700.))
                    .mx_auto()
                    .px_6()
                    .py_8()
                    .gap_5()
                    .child(
                        v_flex()
                            .child(div().text_2xl().font_bold().child("AudioSlim"))
                            .when_some(version, |this, version| {
                                this.child(div().text_xs().text_color(muted).child(version))
                            }),
                    )
                    .child(body),
            )
    }
}

impl AudioSlim {
    fn render_ffmpeg_error(&self, error: &str, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .items_center()
            .gap_2()
            .p_6()
            .rounded_xl()
            .border_1()
            .border_color(theme.danger)
            .bg(theme.danger.opacity(0.1))
            .child("ffmpeg is required but was not found.")
            .child(
                div()
                    .text_xs()
                    .font_family("Menlo")
                    .text_color(theme.danger)
                    .child(error.to_string()),
            )
            .child("Please install ffmpeg and restart the application.")
    }

    fn render_drop_zone(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .id("drop-zone")
            .items_center()
            .gap_2()
            .p_8()
            .rounded_xl()
            .border_2()
            .border_dashed()
            .border_color(theme.border)
            .bg(theme.secondary)
            .text_color(theme.muted_foreground)
            .when(!self.converting, |this| {
                this.drag_over::<ExternalPaths>(|style, _, _, cx| {
                    style
                        .border_color(cx.theme().primary)
                        .bg(cx.theme().primary.opacity(0.08))
                })
                .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                    this.add_files(paths.paths().iter().cloned(), cx)
                }))
            })
            .child(div().text_3xl().child("♫"))
            .child("Drag and drop audio files here")
            .child(div().text_xs().child("or"))
            .child(
                Button::new("choose-files")
                    .primary()
                    .label("Choose Files")
                    .disabled(self.converting)
                    .on_click(cx.listener(Self::pick_files)),
            )
    }

    fn render_file_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let count = self.files.len();

        v_flex()
            .p_3()
            .gap_2()
            .rounded_xl()
            .bg(theme.secondary)
            .child(
                h_flex()
                    .px_1()
                    .justify_between()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(format!(
                        "{count} file{} selected",
                        if count == 1 { "" } else { "s" }
                    ))
                    .child(
                        Button::new("clear-files")
                            .ghost()
                            .xsmall()
                            .text_color(theme.danger)
                            .label("Clear All")
                            .disabled(self.converting)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.files.clear();
                                cx.notify();
                            })),
                    ),
            )
            .child(
                v_flex()
                    .id("file-list")
                    .max_h(px(200.))
                    .overflow_y_scroll()
                    .gap_1()
                    .children(
                        self.files
                            .iter()
                            .enumerate()
                            .map(|(ix, file)| self.render_file_row(ix, file, cx)),
                    ),
            )
    }

    fn render_file_row(&self, ix: usize, file: &AudioFile, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (status, color, sizes) = match &file.status {
            FileStatus::Pending => ("Ready", theme.muted_foreground, None),
            FileStatus::Converting => ("Converting...", theme.primary, None),
            FileStatus::Done(converted) => (
                "Done",
                theme.success,
                converted
                    .input_size
                    .zip(converted.output_size)
                    .map(|(before, after)| {
                        format!(
                            "({} → {})",
                            format_file_size(before),
                            format_file_size(after)
                        )
                    }),
            ),
            FileStatus::Error(_) => ("Error", theme.danger, None),
        };
        let removable = matches!(file.status, FileStatus::Pending) && !self.converting;

        h_flex()
            .id(("file", ix))
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded_lg()
            .bg(theme.background)
            .text_sm()
            .child(div().flex_1().min_w_0().truncate().child(file.name.clone()))
            .child(
                h_flex()
                    .gap_1()
                    .text_xs()
                    .child(div().text_color(color).child(status))
                    .when_some(sizes, |this, sizes| {
                        this.child(div().text_color(theme.muted_foreground).child(sizes))
                    }),
            )
            .when_some(
                match &file.status {
                    FileStatus::Error(error) => Some(error.clone()),
                    _ => None,
                },
                |this, error| {
                    this.tooltip(move |window, cx| Tooltip::new(error.clone()).build(window, cx))
                },
            )
            .when(removable, |this| {
                this.child(
                    Button::new(("remove", ix))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .accessibility_label(format!("Remove {}", file.name))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.files.remove(ix);
                            cx.notify();
                        })),
                )
            })
    }

    fn render_format_selector(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.options.format;
        v_flex()
            .gap_2()
            .child(section_label("Output Format", cx))
            .child(
                ButtonGroup::new("formats")
                    .small()
                    .children(OutputFormat::ALL.map(|format| {
                        let is_selected = format == selected;
                        let button = Button::new(format.extension())
                            .label(format.label())
                            .selected(is_selected);
                        if is_selected {
                            button.primary()
                        } else {
                            button.outline()
                        }
                    }))
                    .on_click(cx.listener(|this, clicked: &Vec<usize>, window, cx| {
                        if let Some(&ix) = clicked.first() {
                            this.set_format(OutputFormat::ALL[ix], window, cx);
                        }
                    })),
            )
    }

    fn render_options(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let format = self.options.format;
        let field = |label: &'static str, control: AnyElement, cx: &Context<Self>| {
            v_flex()
                .gap_1()
                .flex_basis(relative(0.45))
                .flex_grow(1.)
                .child(section_label(label, cx))
                .child(control)
        };

        h_flex()
            .flex_wrap()
            .items_start()
            .gap_3()
            .p_4()
            .rounded_xl()
            .bg(cx.theme().secondary)
            .when(format.supports_bitrate(), |this| {
                this.child(field(
                    "Bitrate",
                    Select::new(&self.bitrate)
                        .small()
                        .accessibility_label("Bitrate")
                        .into_any_element(),
                    cx,
                ))
            })
            .child(field(
                "Sample Rate",
                Select::new(&self.sample_rate)
                    .small()
                    .accessibility_label("Sample Rate")
                    .into_any_element(),
                cx,
            ))
            .child(field(
                "Channels",
                Select::new(&self.channels)
                    .small()
                    .accessibility_label("Channels")
                    .into_any_element(),
                cx,
            ))
            .when_some(format.quality(), |this, quality| {
                let value = self.options.quality.unwrap_or(quality.default);
                this.child(field(
                    quality.label,
                    h_flex()
                        .gap_3()
                        .child(
                            div().flex_1().child(
                                Slider::new(&self.quality).accessibility_label(quality.label),
                            ),
                        )
                        .child(
                            div()
                                .w_6()
                                .text_sm()
                                .font_semibold()
                                .child(value.to_string()),
                        )
                        .into_any_element(),
                    cx,
                ))
            })
    }

    fn render_convert_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.files.len();
        let label = if self.converting {
            "Converting...".to_string()
        } else {
            format!("Convert {count} file{}", if count == 1 { "" } else { "s" })
        };
        Button::new("convert")
            .primary()
            .large()
            .w_full()
            .label(label)
            .loading(self.converting)
            .disabled(count == 0 || self.converting)
            .on_click(cx.listener(|this, _, window, cx| this.convert(window, cx)))
    }
}

fn section_label(text: &'static str, cx: &App) -> impl IntoElement {
    div()
        .text_xs()
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}
