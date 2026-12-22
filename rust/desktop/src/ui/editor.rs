//! The video editor: a media bin, a preview, clip settings and a timeline.
//! It edits one editor node's timeline and hands changes back to the canvas.

use crate::ui::theme::rgb;
use rustyvision::i18n::{t, tf};
use std::collections::HashMap;
use std::path::PathBuf;

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use rustyvision::{
    api::{Api, FilmReport, FilmWarning},
    timeline::{Clip, Grip, TRACKS, Timeline},
};
use rustyvision::{beats, thumbs};

use super::{
    posters,
    theme::{self, ACTIVE, BG, BORDER, BORDER_STRONG, CARD, MUTED, PANEL, RAISED, TEXT},
};

const ASPECTS: [&str; 4] = ["16:9", "9:16", "1:1", "4:3"];
const RESOLUTIONS: [&str; 2] = ["720p", "1080p"];
const SPEEDS: [f64; 5] = [0.5, 1., 1.25, 1.5, 2.];
const FILTERS: [&str; 6] = ["none", "cinema", "noir", "warm", "cool", "vivid"];
const TRANSITIONS: [&str; 4] = ["none", "fade", "dissolve", "wipeleft"];
const LABELS: f32 = 140.;
const TRACK_HEIGHT: f32 = 46.;
const UNDO_LIMIT: usize = 50;

/// A file that can go on the timeline.
#[derive(Clone)]
pub struct Media {
    pub label: String,
    pub relative: String,
    pub kind: String,
}

pub enum Event {
    Changed(Timeline),
    Export(Timeline),
    /// Look over the last exported video.
    Check,
    Close,
}

/// A block being dragged, from where the timeline stood before.
struct Drag {
    id: String,
    grip: Grip,
    from: Pixels,
    before: Timeline,
}

pub struct VideoEditor {
    api: Api,
    project: String,
    root: PathBuf,
    timeline: Timeline,
    media: Vec<Media>,
    selected: Option<String>,
    drag: Option<Drag>,
    playhead: f64,
    /// Pixels per second.
    zoom: f32,
    /// Whether dragged blocks stick to their neighbors.
    snap: bool,
    /// Loudness of the audio files on the timeline.
    waves: HashMap<String, Vec<f32>>,
    /// The beat of each audio file that has a clear one.
    beats: HashMap<String, Vec<f64>>,
    tempos: HashMap<String, f64>,
    undo: Vec<Timeline>,
    redo: Vec<Timeline>,
    text: Entity<InputState>,
    status: SharedString,
    /// The film check being shown.
    report: Option<FilmReport>,
    checking: bool,
    focus: FocusHandle,
    _subscription: Subscription,
}

impl EventEmitter<Event> for VideoEditor {}

fn warning_text(warning: &FilmWarning) -> String {
    let (from, to) = (
        warning.from.unwrap_or_default(),
        warning.to.unwrap_or_default(),
    );
    let value = warning.value.unwrap_or_default();
    match warning.kind.as_str() {
        "black-start" => tf("Black at the start, until {} s", &[&to]),
        "black" => tf("Black from {} s to {} s", &[&from, &to]),
        "still" => tf("Picture holds still from {} s to {} s", &[&from, &to]),
        "no-sound" => t("No sound").to_string(),
        "quiet" => tf("Quiet: {} LUFS", &[&value]),
        "loud" => tf("Loud: {} LUFS", &[&value]),
        "peak" => tf("Peaks at {} dBTP and may distort", &[&value]),
        other => other.to_owned(),
    }
}

fn timecode(seconds: f64) -> String {
    let whole = seconds.max(0.) as u64;
    let hundredths = ((seconds.max(0.) - whole as f64) * 100.) as u64;
    format!("{:02}:{:02}.{hundredths:02}", whole / 60, whole % 60)
}

impl VideoEditor {
    pub fn new(
        api: Api,
        project: String,
        root: PathBuf,
        timeline: Timeline,
        media: Vec<Media>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = cx.new(|cx| InputState::new(window, cx).placeholder(t("Subtitle text")));
        let subscription = cx.subscribe(&text, |this, input, event, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            let value = input.read(cx).value().to_string();
            let selected = this.selected.clone();
            if let Some(line) = this
                .timeline
                .subtitles
                .iter_mut()
                .find(|s| Some(&s.id) == selected.as_ref())
                && line.text != value
            {
                line.text = value;
                cx.emit(Event::Changed(this.timeline.clone()));
                cx.notify();
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut this = Self {
            api,
            project,
            root,
            timeline,
            media,
            selected: None,
            drag: None,
            playhead: 0.,
            zoom: 60.,
            snap: true,
            waves: HashMap::new(),
            beats: HashMap::new(),
            tempos: HashMap::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            text,
            status: "".into(),
            report: None,
            checking: false,
            focus,
            _subscription: subscription,
        };
        this.load_waves(cx);
        this
    }

    /// Reads the loudness and beat of any audio file not yet read.
    fn load_waves(&mut self, cx: &mut Context<Self>) {
        let wanted: Vec<String> = self
            .timeline
            .clips
            .iter()
            .filter(|c| c.kind == "audio" && !self.waves.contains_key(&c.asset_path))
            .map(|c| c.asset_path.clone())
            .collect();
        for asset in wanted {
            // Holds the place so the same file is not read twice.
            self.waves.insert(asset.clone(), Vec::new());
            let path = self.root.join(&asset);
            cx.spawn(async move |this, cx| {
                let (read, beat) = cx
                    .background_spawn(async move { (thumbs::waveform(&path), beats::read(&path)) })
                    .await;
                this.update(cx, |this, cx| {
                    match beat {
                        Ok(Some(beat)) => {
                            this.tempos.insert(asset.clone(), beat.bpm);
                            this.beats.insert(asset.clone(), beat.times);
                        }
                        Ok(None) => {}
                        Err(error) => this.status = format!("{error:#}").into(),
                    }
                    match read {
                        Ok(wave) => {
                            this.waves.insert(asset, wave);
                        }
                        Err(error) => this.status = format!("{error:#}").into(),
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    fn import_srt(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t("Import subtitles").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let read = cx
                .background_spawn(async move { std::fs::read_to_string(path) })
                .await;
            this.update(cx, |this, cx| match read {
                Ok(text) => {
                    let mut added = 0;
                    this.change(cx, |line| added = line.add_srt(&text));
                    this.status = tf("Subtitles added: {}", &[&added]).into();
                }
                Err(error) => this.set_status(error.to_string().into(), cx),
            })
            .ok();
        })
        .detach();
    }

    fn export_srt(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_new_path(&self.root, Some("subtitles.srt"));
        let text = self.timeline.to_srt();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = picked.await else {
                return;
            };
            let written = cx
                .background_spawn(async move { std::fs::write(path, text) })
                .await;
            this.update(cx, |this, cx| {
                let status = match written {
                    Ok(()) => t("Subtitles saved.").into(),
                    Err(error) => error.to_string().into(),
                };
                this.set_status(status, cx);
            })
            .ok();
        })
        .detach();
    }

    pub fn status(&self) -> &SharedString {
        &self.status
    }

    pub fn set_status(&mut self, status: SharedString, cx: &mut Context<Self>) {
        self.status = status;
        cx.notify();
    }

    /// Checks the exported video at `relative`, if there is one.
    pub fn check_film(&mut self, relative: Option<String>, cx: &mut Context<Self>) {
        let Some(relative) = relative else {
            self.set_status(t("Export the video first.").into(), cx);
            return;
        };
        if self.checking {
            return;
        }
        self.checking = true;
        self.set_status(t("Checking the film…").into(), cx);
        let (api, project) = (self.api.clone(), self.project.clone());
        cx.spawn(async move |this, cx| {
            let checked = cx
                .background_spawn(async move { api.check_film(&project, &relative) })
                .await;
            this.update(cx, |this, cx| {
                this.checking = false;
                this.status = "".into();
                match checked {
                    Ok(report) => this.report = Some(report),
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn report_panel(&self, report: &FilmReport, cx: &mut Context<Self>) -> Div {
        let mut lines: Vec<String> = report.warnings.iter().map(warning_text).collect();
        if lines.is_empty() {
            lines.push(t("Nothing stood out.").to_string());
        }
        if let Some(loudness) = report.loudness_lufs {
            lines.push(tf("Loudness {} LUFS", &[&loudness]));
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .v_flex()
            .gap_2()
            .p_4()
            .bg(rgb(BG))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(div().font_bold().child(t("Film check")))
                    .child(
                        theme::tool("close-report", "x", "Close").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.report = None;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .child(
                div().flex_1().min_h_0().child(
                    img(report.sheet_path.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                ),
            )
            .child(
                div()
                    .id("report-lines")
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .v_flex()
                    .gap_1()
                    .text_sm()
                    .children(lines.into_iter().map(|line| div().child(line))),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(t("These are places to look, not failures.")),
            )
    }

    /// Makes one change that can be undone, and saves it.
    fn change(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Timeline)) {
        let before = self.timeline.clone();
        edit(&mut self.timeline);
        self.load_waves(cx);
        if before != self.timeline {
            self.undo.push(before);
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
            self.redo.clear();
            cx.emit(Event::Changed(self.timeline.clone()));
        }
        cx.notify();
    }

    fn drag_to(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let by = f64::from(f32::from(event.position.x - drag.from) / self.zoom);
        let mut next = drag.before.clone();
        // A press that barely moves only selects.
        if by.abs() * f64::from(self.zoom) >= 3. {
            let snap = if self.snap {
                8. / f64::from(self.zoom)
            } else {
                0.
            };
            let points = if self.snap {
                next.beat_times(&self.beats, Some(&drag.id))
            } else {
                Vec::new()
            };
            next.drag(&drag.id, drag.grip, by, snap, &points);
        }
        if next != self.timeline {
            self.timeline = next;
            cx.notify();
        }
    }

    /// Ends a drag as one undoable change.
    fn drop_block(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        let after = std::mem::replace(&mut self.timeline, drag.before);
        self.change(cx, |line| *line = after);
    }

    fn travel(&mut self, back: bool, cx: &mut Context<Self>) {
        let from = if back { &mut self.undo } else { &mut self.redo };
        let Some(next) = from.pop() else {
            return;
        };
        let current = std::mem::replace(&mut self.timeline, next);
        if back {
            self.redo.push(current);
        } else {
            self.undo.push(current);
        }
        cx.emit(Event::Changed(self.timeline.clone()));
        cx.notify();
    }

    /// Appends a file, asking the server how long it runs.
    fn add(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(media) = self.media.get(index).cloned() else {
            return;
        };
        let (api, project) = (self.api.clone(), self.project.clone());
        cx.spawn(async move |this, cx| {
            let probe_path = media.relative.clone();
            let still = media.kind == "image";
            let seconds = cx
                .background_spawn(async move {
                    if still {
                        Ok(None)
                    } else {
                        api.media_seconds(&project, &probe_path).map(Some)
                    }
                })
                .await;
            this.update(cx, |this, cx| match seconds {
                Ok(seconds) => {
                    let mut added = None;
                    this.change(cx, |line| {
                        added = Some(line.add(&media.label, &media.relative, &media.kind, seconds));
                    });
                    this.selected = added;
                }
                Err(error) => this.set_status(format!("{error:#}").into(), cx),
            })
        })
        .detach();
    }

    fn select(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let text = self
            .timeline
            .subtitles
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.text.clone());
        self.selected = Some(id);
        if let Some(text) = text {
            self.text
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
        cx.notify();
    }

    fn remove_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.selected.take() {
            self.change(cx, |line| line.remove(&id));
        }
    }

    fn split(&mut self, cx: &mut Context<Self>) {
        let at = self.playhead;
        let Some(id) = self.selected.clone() else {
            return;
        };
        let mut cut = false;
        self.change(cx, |line| cut = line.split(&id, at));
        if !cut {
            self.status = t("Move the playhead inside the selected clip to split it.").into();
            cx.notify();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Keys belong to the subtitle box while it has the focus.
        if !self.focus.is_focused(window) {
            return;
        }
        let key = event.keystroke.key.as_str();
        let control = event.keystroke.modifiers.control;
        match key {
            "z" if control => self.travel(true, cx),
            "y" if control => self.travel(false, cx),
            "s" => self.split(cx),
            "delete" | "backspace" => self.remove_selected(cx),
            "left" => self.playhead = (self.playhead - 0.1).max(0.),
            "right" => self.playhead += 0.1,
            _ => return,
        }
        cx.notify();
    }

    /// The video-track clip under the playhead.
    fn shown(&self) -> Option<&Clip> {
        self.timeline
            .clips
            .iter()
            .find(|c| c.track == "video" && c.start_sec <= self.playhead && self.playhead < c.end())
            .or_else(|| {
                self.timeline
                    .clips
                    .iter()
                    .filter(|c| c.track == "video")
                    .min_by(|a, b| a.start_sec.total_cmp(&b.start_sec))
            })
    }

    fn top_bar(&self, cx: &mut Context<Self>) -> Div {
        let aspects: Vec<_> = ASPECTS
            .iter()
            .enumerate()
            .map(|(index, &aspect)| {
                theme::chip(
                    ("aspect", index),
                    aspect,
                    self.timeline.aspect_ratio == aspect,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(cx, |line| line.aspect_ratio = aspect.to_owned());
                }))
            })
            .collect();
        let resolutions: Vec<_> = RESOLUTIONS
            .iter()
            .enumerate()
            .map(|(index, &size)| {
                theme::chip(("size", index), size, self.timeline.resolution == size).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.change(cx, |line| line.resolution = size.to_owned());
                    }),
                )
            })
            .collect();
        div()
            .h(px(52.))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px_3()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        theme::tool("close-editor", "x", "Back to the canvas")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Close))),
                    )
                    .child(div().font_bold().child(t("Video Editor"))),
            )
            .child(
                div()
                    .flex()
                    .gap_4()
                    .child(div().flex().gap_1().children(aspects))
                    .child(div().flex().gap_1().children(resolutions)),
            )
            .child(
                theme::pill("check-film", "scan-eye", "Check film")
                    .disabled(self.checking)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Check))),
            )
            .child(
                theme::pill("export-timeline", "download", "Export video")
                    .primary()
                    .disabled(!self.timeline.clips.iter().any(|c| c.track == "video"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.emit(Event::Export(this.timeline.clone()));
                    })),
            )
    }

    fn bin(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let rows: Vec<_> = self
            .media
            .iter()
            .enumerate()
            .map(|(index, media)| {
                let path = self.root.join(&media.relative);
                let picture = match media.kind.as_str() {
                    "image" => Some(path),
                    "video" => posters::poster(&path, cx),
                    _ => None,
                };
                let thumb = div()
                    .w(px(64.))
                    .h(px(40.))
                    .flex_none()
                    .rounded(px(6.))
                    .overflow_hidden()
                    .bg(rgb(RAISED))
                    .flex()
                    .items_center()
                    .justify_center();
                let thumb = match picture {
                    Some(picture) => {
                        thumb.child(img(picture).size_full().object_fit(ObjectFit::Cover))
                    }
                    None => thumb.child(theme::icon("audio-lines")),
                };
                div()
                    .id(("media", index))
                    .flex()
                    .items_center()
                    .gap_2()
                    .p_1()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(ACTIVE)))
                    .child(thumb)
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_xs()
                            .child(media.label.clone()),
                    )
                    .child(theme::icon("plus").small())
                    .on_click(cx.listener(move |this, _, _, cx| this.add(index, cx)))
            })
            .collect();
        let empty = rows.is_empty().then(|| {
            div().p_3().text_sm().text_color(rgb(MUTED)).child(t(
                "Generate or import video, images or audio first. They appear here.",
            ))
        });
        div()
            .id("bin")
            .w(px(260.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .v_flex()
            .gap_1()
            .p_2()
            .border_r_1()
            .border_color(rgb(BORDER))
            .child(div().px_1().text_sm().font_bold().child(t("Media")))
            .children(rows)
            .children(empty)
    }

    fn preview(&self, cx: &mut Context<Self>) -> Div {
        let (wide, tall): (f32, f32) = match self.timeline.aspect_ratio.as_str() {
            "9:16" => (9., 16.),
            "1:1" => (1., 1.),
            "4:3" => (4., 3.),
            _ => (16., 9.),
        };
        let height = 270.;
        let width = height * wide / tall;
        let clip = self.shown().cloned();
        let picture = clip.as_ref().and_then(|clip| {
            let path = self.root.join(&clip.asset_path);
            if clip.kind == "image" {
                return Some(path);
            }
            // A frame a tenth of a second apart is close enough to preview.
            let into = (self.playhead - clip.start_sec).clamp(0., clip.duration_sec);
            let at = clip.trim_start_sec.unwrap_or(0.) + into * clip.speed();
            posters::frame(&path, (at * 10.).round() as u64, cx)
        });
        let subtitle = self
            .timeline
            .subtitles
            .iter()
            .find(|s| s.start_sec <= self.playhead && self.playhead < s.end_sec)
            .map(|s| s.text.clone());
        let screen = div()
            .relative()
            .w(px(width))
            .h(px(height))
            .rounded(px(10.))
            .overflow_hidden()
            .border_1()
            .border_color(rgb(BORDER_STRONG))
            .bg(rgb(0x000000))
            .flex()
            .items_center()
            .justify_center();
        let screen = match picture {
            Some(picture) => screen.child(img(picture).size_full().object_fit(ObjectFit::Contain)),
            None => screen.child(
                div()
                    .px_4()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(t("Add clips from the media list.")),
            ),
        };
        let screen = screen.children(subtitle.map(|text| {
            div()
                .absolute()
                .bottom_3()
                .left_2()
                .right_2()
                .flex()
                .justify_center()
                .child(
                    div()
                        .px_2()
                        .rounded(px(4.))
                        .bg(rgba(0x000000b0))
                        .text_color(gpui_kit::white())
                        .text_sm()
                        .child(crate::ui::theme::shared(text)),
                )
        }));
        let play = clip.map(|clip| self.root.join(&clip.asset_path));
        div()
            .flex_1()
            .min_w_0()
            .v_flex()
            .items_center()
            .justify_center()
            .gap_3()
            .child(screen)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        theme::tool("start", "skip-back", "Go to the start").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.playhead = 0.;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        theme::tool("back", "chevron-left", "Back 0.5 s").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.playhead = (this.playhead - 0.5).max(0.);
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        theme::pill("play", "play", "Play clip")
                            .disabled(play.is_none())
                            .on_click(move |_, _, cx| {
                                if let Some(path) = &play {
                                    cx.open_with_system(path);
                                }
                            }),
                    )
                    .child(
                        theme::tool("forward", "chevron-right", "Forward 0.5 s").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.playhead += 0.5;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(div().text_sm().child(format!(
                        "{} / {}",
                        timecode(self.playhead),
                        timecode(self.timeline.duration())
                    ))),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(self.status.clone()),
            )
    }

    fn inspector(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let panel = div()
            .id("inspector")
            .w(px(300.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .v_flex()
            .gap_3()
            .p_3()
            .border_l_1()
            .border_color(rgb(BORDER));
        let selected = self.selected.as_deref();
        let heading = |text: &'static str| {
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(crate::ui::theme::shared(text))
        };
        if self
            .timeline
            .subtitles
            .iter()
            .any(|s| Some(s.id.as_str()) == selected)
        {
            return panel
                .child(div().font_bold().child(t("Subtitle")))
                .child(Input::new(&self.text))
                .child(self.stepper("length", "On screen", cx, |line, id, by| {
                    if let Some(s) = line.subtitles.iter_mut().find(|s| s.id == id) {
                        s.end_sec = (s.end_sec + by).max(s.start_sec + 0.2);
                    }
                }));
        }
        let Some(clip) = selected.and_then(|id| self.timeline.clip(id)) else {
            return panel
                .child(div().font_bold().child(t("Project settings")))
                .child(div().text_sm().text_color(rgb(MUTED)).child(tf(
                    "{} clips, {} s. Click a clip to trim it, change its speed or grade it.",
                    &[
                        &self.timeline.clips.len(),
                        &format!("{:.1}", self.timeline.duration()),
                    ],
                )))
                .child(
                    Switch::new("keep-audio")
                        .label(t("Keep clip sound"))
                        .checked(self.timeline.keep_clip_audio.unwrap_or(true))
                        .on_click(cx.listener(|this, on: &bool, _, cx| {
                            let on = *on;
                            this.change(cx, |line| line.keep_clip_audio = Some(on));
                        })),
                )
                .child(
                    Switch::new("burn-subtitles")
                        .label(t("Burn subtitles into the video"))
                        .checked(self.timeline.burn_subtitles.unwrap_or(true))
                        .on_click(cx.listener(|this, on: &bool, _, cx| {
                            let on = *on;
                            this.change(cx, |line| line.burn_subtitles = Some(on));
                        })),
                )
                .child(
                    Switch::new("level-audio")
                        .label(t("Balance sound on export"))
                        .checked(self.timeline.level_audio.unwrap_or(true))
                        .on_click(cx.listener(|this, on: &bool, _, cx| {
                            let on = *on;
                            this.change(cx, |line| line.level_audio = Some(on));
                        })),
                )
                .child(
                    theme::pill("import-srt", "upload", "Import subtitles")
                        .on_click(cx.listener(|this, _, _, cx| this.import_srt(cx))),
                )
                .child(
                    theme::pill("export-srt", "download", "Export subtitles")
                        .disabled(self.timeline.subtitles.is_empty())
                        .on_click(cx.listener(|this, _, _, cx| this.export_srt(cx))),
                );
        };
        let speeds: Vec<_> = SPEEDS
            .iter()
            .enumerate()
            .map(|(index, &speed)| {
                let id = clip.id.clone();
                theme::chip(("speed", index), format!("{speed}×"), clip.speed() == speed).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.change(cx, |line| line.set_speed(&id, speed));
                    }),
                )
            })
            .collect();
        let filters = self.options(
            "filter",
            &FILTERS,
            clip.filter_preset.as_deref(),
            cx,
            |c, v| {
                c.filter_preset = v;
            },
        );
        let transitions = self.options(
            "transition",
            &TRANSITIONS,
            clip.transition_in.as_deref(),
            cx,
            |c, v| c.transition_in = v,
        );
        let muted = clip.muted.unwrap_or(false);
        let mute_id = clip.id.clone();
        let (earlier, later) = (clip.id.clone(), clip.id.clone());
        let video = clip.kind == "video";
        let timed = clip.kind != "image";
        panel
            .child(div().font_bold().truncate().child(clip.label.clone()))
            .child(div().text_sm().text_color(rgb(MUTED)).child(tf(
                "Starts {} · lasts {} s",
                &[
                    &timecode(clip.start_sec),
                    &format!("{:.1}", clip.duration_sec),
                ],
            )))
            .children(timed.then(|| {
                self.stepper("in", "Trim the start", cx, |line, id, by| {
                    line.trim(id, false, by);
                })
            }))
            .child(self.stepper(
                "out",
                if timed {
                    "Trim the end"
                } else {
                    "Time on screen"
                },
                cx,
                |line, id, by| line.trim(id, true, by),
            ))
            .children(timed.then(|| {
                div()
                    .v_flex()
                    .gap_1()
                    .child(heading("Speed"))
                    .child(div().flex().flex_wrap().gap_1().children(speeds))
            }))
            .children((video || clip.kind == "audio").then(|| {
                theme::chip("mute", if muted { "Muted" } else { "Sound on" }, muted).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.change(cx, |line| {
                            if let Some(c) = line.clips.iter_mut().find(|c| c.id == mute_id) {
                                c.muted = Some(!muted);
                            }
                        });
                    }),
                )
            }))
            .children((clip.track == "video").then(|| {
                div()
                    .v_flex()
                    .gap_2()
                    .child(heading("Colour"))
                    .child(filters)
                    .child(heading("Transition in"))
                    .child(transitions)
            }))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        theme::pill("earlier", "arrow-left", "Earlier").on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.change(cx, |line| line.shift(&earlier, false));
                            },
                        )),
                    )
                    .child(
                        theme::pill("later", "arrow-right", "Later").on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.change(cx, |line| line.shift(&later, true));
                            },
                        )),
                    ),
            )
    }

    /// A row of named choices for one clip setting; `none` clears it.
    fn options(
        &self,
        name: &'static str,
        values: &'static [&'static str],
        current: Option<&str>,
        cx: &mut Context<Self>,
        set: fn(&mut Clip, Option<String>),
    ) -> Div {
        let current = current.unwrap_or("none");
        let chips: Vec<_> = values
            .iter()
            .enumerate()
            .map(|(index, &value)| {
                theme::chip((name, index), value, current == value).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let selected = this.selected.clone();
                        this.change(cx, |line| {
                            if let Some(clip) = line
                                .clips
                                .iter_mut()
                                .find(|c| Some(&c.id) == selected.as_ref())
                            {
                                set(clip, (value != "none").then(|| value.to_owned()));
                            }
                        });
                    },
                ))
            })
            .collect();
        div().flex().flex_wrap().gap_1().children(chips)
    }

    /// Minus and plus half a second for the selected item.
    fn stepper(
        &self,
        name: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
        step: fn(&mut Timeline, &str, f64),
    ) -> Div {
        let button = |index: usize, text: &'static str, by: f64, cx: &mut Context<Self>| {
            Button::new((name, index))
                .small()
                .label(crate::ui::theme::shared(text))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(id) = this.selected.clone() {
                        this.change(cx, |line| step(line, &id, by));
                    }
                }))
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(div().text_sm().child(crate::ui::theme::shared(label)))
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(button(0, "−0.5 s", -0.5, cx))
                    .child(button(1, "+0.5 s", 0.5, cx)),
            )
    }

    fn tempo(&self) -> Option<f64> {
        let mut music = self
            .timeline
            .clips
            .iter()
            .filter(|c| c.track == "audio-bgm");
        // A faster or slower clip is heard at another tempo.
        music.find_map(|c| Some(self.tempos.get(&c.asset_path)? * c.speed()))
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let none = self.selected.is_none();
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(rgb(BORDER))
            .child(
                theme::pill("split", "scissors", "Split")
                    .disabled(none)
                    .on_click(cx.listener(|this, _, _, cx| this.split(cx))),
            )
            .child(
                theme::pill("duplicate", "copy", "Duplicate")
                    .disabled(none)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(id) = this.selected.clone() {
                            this.change(cx, |line| {
                                line.duplicate(&id);
                            });
                        }
                    })),
            )
            .child(
                theme::pill("remove", "trash", "Delete")
                    .disabled(none)
                    .on_click(cx.listener(|this, _, _, cx| this.remove_selected(cx))),
            )
            .child(
                theme::pill("gaps", "align-horizontal-space-around", "Close gaps")
                    .on_click(cx.listener(|this, _, _, cx| this.change(cx, Timeline::close_gaps))),
            )
            .child(
                theme::pill("subtitle", "captions", "Subtitle").on_click(cx.listener(
                    |this, _, window, cx| {
                        let at = this.playhead;
                        let mut id = String::new();
                        this.change(cx, |line| id = line.add_subtitle(at, "Subtitle"));
                        this.select(id, window, cx);
                    },
                )),
            )
            .child(
                theme::tool("undo-timeline", "undo-2", "Undo (Ctrl+Z)")
                    .disabled(self.undo.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| this.travel(true, cx))),
            )
            .child(
                theme::tool("redo-timeline", "redo-2", "Redo (Ctrl+Y)")
                    .disabled(self.redo.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| this.travel(false, cx))),
            )
            .child(div().flex_1())
            .when_some(self.tempo(), |el, bpm| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(rgb(MUTED))
                        .child(format!("{bpm:.0} BPM")),
                )
            })
            .child(
                theme::pill("snap", "magnet", "Snap")
                    .when(self.snap, |el| el.primary())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.snap = !this.snap;
                        cx.notify();
                    })),
            )
            .child(
                theme::tool("fit-timeline", "maximize", "Fit").on_click(cx.listener(
                    |this, _, window, cx| {
                        let width = f32::from(window.viewport_size().width) - LABELS - 60.;
                        let seconds = this.timeline.duration().max(1.) as f32;
                        this.zoom = (width / seconds).clamp(12., 200.);
                        cx.notify();
                    },
                )),
            )
            .child(
                theme::tool("zoom-out", "zoom-out", "Zoom out").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.zoom = (this.zoom / 1.5).max(12.);
                        cx.notify();
                    },
                )),
            )
            .child(
                theme::tool("zoom-in", "zoom-in", "Zoom in").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.zoom = (this.zoom * 1.5).min(200.);
                        cx.notify();
                    },
                )),
            )
    }

    fn tracks(&self, cx: &mut Context<Self>) -> Div {
        let zoom = self.zoom;
        // Seconds between ruler labels, so they never overlap.
        let step = if zoom >= 45. { 1 } else { 5 };
        let cells = (self.timeline.duration() as usize + 20).div_ceil(step);
        let width = cells as f32 * step as f32 * zoom;
        let ruler: Vec<_> = (0..cells)
            .map(|index| {
                let second = index * step;
                div()
                    .id(("second", index))
                    .w(px(step as f32 * zoom))
                    .h_full()
                    .flex_none()
                    .border_l_1()
                    .border_color(rgb(BORDER_STRONG))
                    .px_1()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .cursor_pointer()
                    .child(format!("{}:{:02}", second / 60, second % 60))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.playhead = second as f64;
                        cx.notify();
                    }))
            })
            .collect();
        let beat_marks: Vec<_> = self
            .timeline
            .beat_times(&self.beats, None)
            .into_iter()
            .map(|at| {
                div()
                    .absolute()
                    .bottom_0()
                    .left(px(at as f32 * zoom))
                    .w(px(1.))
                    .h(px(6.))
                    .bg(rgb(0xff7a59))
            })
            .collect();
        let block = |id: &str,
                     label: String,
                     start: f64,
                     length: f64,
                     index: usize,
                     cx: &mut Context<Self>| {
            let on = self.selected.as_deref() == Some(id);
            let press = |grip: Grip| {
                let id = id.to_owned();
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus, cx);
                    this.select(id.clone(), window, cx);
                    this.drag = Some(Drag {
                        id: id.clone(),
                        grip,
                        from: event.position.x,
                        before: this.timeline.clone(),
                    });
                    cx.notify();
                })
            };
            let handle = |key: &'static str| {
                div()
                    .id((key, index))
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w(px(7.))
                    .cursor_col_resize()
                    .hover(|style| style.bg(rgb(BORDER_STRONG)))
            };
            div()
                .id(("block", index))
                .absolute()
                .left(px(start as f32 * zoom))
                .top(px(4.))
                .w(px((length as f32 * zoom - 2.).max(16.)))
                .h(px(TRACK_HEIGHT - 8.))
                .px_2()
                .overflow_hidden()
                .rounded(px(6.))
                .border_1()
                .border_color(rgb(if on { TEXT } else { BORDER_STRONG }))
                .bg(rgb(if on { ACTIVE } else { RAISED }))
                .text_xs()
                .cursor_pointer()
                .child(crate::ui::theme::shared(label))
                .on_mouse_down(MouseButton::Left, press(Grip::Move))
                .child(
                    handle("in")
                        .left_0()
                        .on_mouse_down(MouseButton::Left, press(Grip::Start)),
                )
                .child(
                    handle("out")
                        .right_0()
                        .on_mouse_down(MouseButton::Left, press(Grip::End)),
                )
        };
        let row = |blocks: Vec<Stateful<Div>>| {
            div()
                .relative()
                .h(px(TRACK_HEIGHT))
                .w(px(width))
                .border_b_1()
                .border_color(rgb(BORDER))
                .children(blocks)
        };
        let label = |text: &'static str, height: f32| {
            div()
                .h(px(height))
                .flex()
                .items_center()
                .px_3()
                .text_xs()
                .border_b_1()
                .border_color(rgb(BORDER))
                .child(crate::ui::theme::shared(text))
        };
        let mut index = 0;
        let mut rows = Vec::new();
        let mut names = vec![label("Time", 22.)];
        for (track, name) in TRACKS {
            let mut blocks = Vec::new();
            let on_track =
                self.timeline.clips.iter().filter(|c| {
                    c.track == track || (track == "audio-bgm" && c.track == "audio-sfx")
                });
            for clip in on_track {
                index += 1;
                let label = clip.label.clone();
                let (start, length) = (clip.start_sec, clip.duration_sec);
                let wave = (clip.kind == "audio")
                    .then(|| self.waves.get(&clip.asset_path))
                    .flatten();
                let bars = wave.map(|wave| {
                    let from = (clip.trim_start_sec.unwrap_or(0.) * 10.) as usize;
                    let span = (length * clip.speed() * 10.) as usize;
                    let shown: Vec<f32> = wave.iter().skip(from).take(span).copied().collect();
                    // One bar for every few pixels of the block.
                    let count = ((length as f32 * zoom / 4.) as usize).clamp(1, 240);
                    let bars = (0..count).filter_map(|i| {
                        let a = i * shown.len() / count;
                        let b = ((i + 1) * shown.len() / count).max(a + 1);
                        let loud = shown.get(a..b.min(shown.len()))?;
                        let peak = loud.iter().copied().fold(0., f32::max);
                        Some(div().flex_1().h(px(2. + peak * 22.)).bg(rgb(MUTED)))
                    });
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(px(2.))
                        .flex()
                        .items_end()
                        .gap(px(1.))
                        .children(bars)
                });
                blocks.push(block(&clip.id, label, start, length, index, cx).children(bars));
            }
            rows.push(row(blocks));
            let silent = self.timeline.muted(track);
            names.push(
                label(name, TRACK_HEIGHT).justify_between().child(
                    theme::tool(
                        ("mute", names.len()),
                        if silent { "volume-x" } else { "volume-2" },
                        if silent { "Muted" } else { "Sound on" },
                    )
                    .xsmall()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change(cx, |timeline| timeline.toggle_mute(track));
                    })),
                ),
            );
        }
        let mut subtitles = Vec::new();
        for line in &self.timeline.subtitles {
            index += 1;
            let text = line.text.clone();
            let length = line.end_sec - line.start_sec;
            subtitles.push(block(&line.id, text, line.start_sec, length, index, cx));
        }
        rows.push(row(subtitles));
        let burned = self.timeline.burn_subtitles.unwrap_or(true);
        names.push(
            label("T1 Subtitles", TRACK_HEIGHT).justify_between().child(
                theme::tool(
                    "burn",
                    if burned { "eye" } else { "eye-off" },
                    "Burn subtitles into the video",
                )
                .xsmall()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(cx, |timeline| timeline.burn_subtitles = Some(!burned));
                })),
            ),
        );
        div()
            .flex_none()
            .flex()
            .bg(rgb(PANEL))
            .border_t_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .w(px(LABELS))
                    .flex_none()
                    .v_flex()
                    .bg(rgb(CARD))
                    .children(names),
            )
            .child(
                div()
                    .id("timeline")
                    .flex_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .child(
                        div()
                            .relative()
                            .w(px(width))
                            .v_flex()
                            .child(
                                div()
                                    .relative()
                                    .flex()
                                    .h(px(22.))
                                    .children(ruler)
                                    .children(beat_marks),
                            )
                            .children(rows)
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(px(self.playhead as f32 * zoom))
                                    .w(px(2.))
                                    .bg(rgb(0xff7a59)),
                            ),
                    ),
            )
    }
}

impl Render for VideoEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .v_flex()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::drag_to))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::drop_block))
            .child(self.top_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.bin(cx))
                    .child(self.preview(cx))
                    .child(self.inspector(cx)),
            )
            .child(self.toolbar(cx))
            .child(self.tracks(cx))
            .when_some(self.report.clone(), |el, report| {
                el.child(self.report_panel(&report, cx))
            })
    }
}
