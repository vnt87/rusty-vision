//! Drama adaptation: break a story or video down, draft a new script from one
//! of the suggested angles, then build a canvas that produces it.

use crate::ui::theme::rgb;
use rustyvision::i18n::{t, tf};
use std::path::PathBuf;

use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use rustyvision::{api::Api, model::Model};
use serde_json::{Value, json};

use super::home;
use super::theme::{self, ACTIVE, BG, BORDER, BORDER_STRONG, CARD, MUTED, TEXT};

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Story,
    Video,
    Link,
}

struct Shot {
    dialogue: Entity<TextareaState>,
    prompt: Entity<TextareaState>,
}

pub struct Adapt {
    api: Api,
    source: Source,
    story: Entity<TextareaState>,
    link: Entity<InputState>,
    video: Option<PathBuf>,
    aspect: &'static str,
    sessions: Vec<Value>,
    analysis: Option<Value>,
    suggestion: usize,
    direction: Entity<TextareaState>,
    draft: Option<Value>,
    shots: Vec<Shot>,
    models: Vec<Model>,
    /// Which image, video and audio model to build with.
    chosen: [usize; 3],
    busy: bool,
    status: SharedString,
}

impl EventEmitter<home::Event> for Adapt {}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

const KINDS: [&str; 3] = ["image", "video", "audio"];

impl Adapt {
    pub fn new(api: Api, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let area = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(4, 14)
                    .placeholder(crate::ui::theme::shared(placeholder))
            })
        };
        let story = area("Paste a short story or a plot outline…", window, cx);
        let direction = area("Or describe your own angle (optional)", window, cx);
        let link = cx.new(|cx| InputState::new(window, cx).placeholder("https://…"));
        let mut this = Self {
            api,
            source: Source::Story,
            story,
            link,
            video: None,
            aspect: "9:16",
            sessions: Vec::new(),
            analysis: None,
            suggestion: 0,
            direction,
            draft: None,
            shots: Vec::new(),
            models: Vec::new(),
            chosen: [0; 3],
            busy: false,
            status: "".into(),
        };
        this.refresh(cx);
        this
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_spawn(async move { anyhow::Ok((api.adapt_sessions()?, api.models()?)) })
                .await;
            this.update(cx, |this, cx| {
                match loaded {
                    Ok((sessions, models)) => (this.sessions, this.models) = (sessions, models),
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    fn run<T: Send + 'static>(
        &mut self,
        label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(Api) -> anyhow::Result<T> + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = label.into();
        let api = self.api.clone();
        cx.spawn_in(window, async move |this, cx| {
            let done = cx.background_spawn(async move { work(api) }).await;
            this.update_in(cx, |this, window, cx| {
                this.busy = false;
                this.status = "".into();
                match done {
                    Ok(value) => then(this, value, window, cx),
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
        cx.notify();
    }

    fn analyze(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut fields = vec![("aspectRatio", self.aspect.to_owned())];
        let mut file = None;
        match self.source {
            Source::Story => fields.push(("storyText", self.story.read(cx).value().to_string())),
            Source::Link => fields.push(("videoUrl", self.link.read(cx).value().to_string())),
            Source::Video => file = self.video.clone(),
        }
        let empty = self.source != Source::Video && fields[1].1.trim().is_empty();
        if empty || (self.source == Source::Video && file.is_none()) {
            self.status = t("Give a story, a video file or a link first.").into();
            cx.notify();
            return;
        }
        self.run(
            "Breaking it down. This can take a few minutes…",
            window,
            cx,
            move |api| api.adapt_analyze(&fields, file.as_deref()),
            |this, analysis, _, _| {
                this.analysis = Some(analysis);
                this.draft = None;
                this.suggestion = 0;
            },
        );
    }

    fn open_session(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            "Opening…",
            window,
            cx,
            move |api| api.adapt_session(&id),
            |this, session, window, cx| {
                this.analysis = Some(session["analysis"].clone());
                this.suggestion = 0;
                if session["draft"].is_object() {
                    this.show_draft(session["draft"].clone(), window, cx);
                } else {
                    this.draft = None;
                }
            },
        );
    }

    fn show_draft(&mut self, draft: Value, window: &mut Window, cx: &mut Context<Self>) {
        let mut area = |value: String, cx: &mut Context<Self>| {
            cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(1, 5)
                    .default_value(value)
            })
        };
        self.shots = list(&draft["shots"])
            .iter()
            .map(|shot| Shot {
                dialogue: area(text(&shot["dialogue"]), cx),
                prompt: area(text(&shot["visualPrompt"]), cx),
            })
            .collect();
        self.draft = Some(draft);
    }

    fn write_script(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(analysis) = &self.analysis else {
            return;
        };
        let direction = self.direction.read(cx).value().trim().to_owned();
        let mut body = json!({
            "analysisId": analysis["id"], "aspectRatio": self.aspect,
        });
        if let Some(id) = list(&analysis["suggestions"])
            .get(self.suggestion)
            .map(|s| s["id"].clone())
        {
            body["suggestionId"] = id;
        }
        let videos = self.of_kind(1);
        if let Some(model) = videos.get(self.chosen[1] % videos.len().max(1)) {
            body["videoModel"] = json!(model.id);
        }
        if !direction.is_empty() {
            body["customDirection"] = json!(direction);
        }
        self.run(
            "Writing the script…",
            window,
            cx,
            move |api| api.adapt_draft(&body),
            |this, draft, window, cx| this.show_draft(draft, window, cx),
        );
    }

    fn of_kind(&self, kind: usize) -> Vec<&Model> {
        self.models
            .iter()
            .filter(|m| m.modality == KINDS[kind])
            .collect()
    }

    /// Saves the edited script, builds the canvas and opens it.
    fn build(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut draft) = self.draft.clone() else {
            return;
        };
        for (index, shot) in self.shots.iter().enumerate() {
            draft["shots"][index]["dialogue"] = json!(shot.dialogue.read(cx).value().to_string());
            draft["shots"][index]["visualPrompt"] = json!(shot.prompt.read(cx).value().to_string());
        }
        let mut body = json!({ "analysisId": draft["analysisId"], "draft": draft });
        if let Some(run) = draft["runId"].as_str() {
            body["runId"] = json!(run);
        }
        for (kind, name) in ["imageModel", "videoModel", "audioModel"]
            .iter()
            .enumerate()
        {
            let models = self.of_kind(kind);
            if let Some(model) = models.get(self.chosen[kind] % models.len().max(1)) {
                body[*name] = json!(model.id);
            }
        }
        self.run(
            "Building the canvas…",
            window,
            cx,
            move |api| {
                let workflow = api.adapt_build(&body)?;
                let id = workflow["projectId"].as_str().unwrap_or_default();
                api.project(id)
            },
            |_, project, _, cx| cx.emit(home::Event::Open(project)),
        );
    }

    fn choose_video(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return Ok(());
            };
            this.update(cx, |this, cx| {
                this.video = paths.into_iter().next();
                cx.notify();
            })
        })
        .detach();
    }

    fn start(&mut self, cx: &mut Context<Self>) -> Div {
        let tab =
            |id: &'static str, label: &'static str, source: Source, cx: &mut Context<Self>| {
                theme::chip(id, label, self.source == source).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.source = source;
                        cx.notify();
                    },
                ))
            };
        let aspects: Vec<_> = ["9:16", "16:9", "1:1"]
            .into_iter()
            .enumerate()
            .map(|(index, aspect)| {
                theme::chip(("adapt-aspect", index), aspect, self.aspect == aspect).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.aspect = aspect;
                        cx.notify();
                    }),
                )
            })
            .collect();
        let sessions: Vec<_> = self
            .sessions
            .iter()
            .enumerate()
            .map(|(index, session)| {
                let id = text(&session["analysisId"]);
                theme::panel()
                    .id(("session", index))
                    .w(px(280.))
                    .p_3()
                    .v_flex()
                    .gap_1()
                    .cursor_pointer()
                    .hover(|style| style.border_color(rgb(BORDER_STRONG)))
                    .child(
                        div()
                            .font_bold()
                            .truncate()
                            .child(text(&session["sourceTitle"])),
                    )
                    .child(div().text_xs().text_color(rgb(MUTED)).child(format!(
                        "{} · {}",
                        text(&session["stage"]),
                        text(&session["aspectRatio"])
                    )))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_session(id.clone(), window, cx);
                    }))
            })
            .collect();
        let entry = match self.source {
            Source::Story => Textarea::new(&self.story).into_any_element(),
            Source::Link => Input::new(&self.link).into_any_element(),
            Source::Video => div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    theme::pill("choose-video", "upload", "Choose a video")
                        .on_click(cx.listener(|this, _, _, cx| this.choose_video(cx))),
                )
                .child(div().text_sm().text_color(rgb(MUTED)).child(
                    self.video.as_ref().and_then(|p| p.file_name()).map_or_else(
                        || t("No file chosen").to_owned(),
                        |n| n.to_string_lossy().into_owned(),
                    ),
                ))
                .into_any_element(),
        };
        div()
            .v_flex()
            .gap_3()
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(tab("tab-story", "Story", Source::Story, cx))
                    .child(tab("tab-video", "Upload", Source::Video, cx))
                    .child(tab("tab-link", "Video link", Source::Link, cx)),
            )
            .child(
                theme::panel().p_3().v_flex().gap_2().child(entry).child(
                    div()
                        .flex()
                        .justify_between()
                        .child(div().flex().gap_1().children(aspects))
                        .child(
                            theme::pill("analyze", "sparkles", "Break it down").on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.analyze(window, cx);
                                }),
                            ),
                        ),
                ),
            )
            .child(div().pt_2().font_bold().child(t("Breakdowns")))
            .child(if sessions.is_empty() {
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(t("No breakdowns yet"))
            } else {
                div().flex().flex_wrap().gap_3().children(sessions)
            })
    }

    fn breakdown(&mut self, analysis: &Value, cx: &mut Context<Self>) -> Div {
        let formula = &analysis["viralFormula"];
        let points = [
            ("Opening hook", &formula["openingHook"]),
            ("Core conflict", &formula["coreConflict"]),
            ("Turning point", &formula["turningPoint"]),
            ("Pacing", &formula["pacingNote"]),
        ];
        let row = |name: &str, value: String| {
            div()
                .flex()
                .gap_3()
                .text_sm()
                .child(
                    div()
                        .w(px(120.))
                        .flex_none()
                        .text_color(rgb(MUTED))
                        .child(name.to_owned()),
                )
                .child(div().flex_1().min_w_0().child(value))
        };
        let suggestions: Vec<_> = list(&analysis["suggestions"])
            .iter()
            .enumerate()
            .map(|(index, s)| {
                let on = self.suggestion == index;
                div()
                    .id(("suggestion", index))
                    .w(px(280.))
                    .p_3()
                    .v_flex()
                    .gap_1()
                    .rounded(px(12.))
                    .bg(rgb(if on { ACTIVE } else { CARD }))
                    .border_1()
                    .border_color(rgb(if on { TEXT } else { BORDER }))
                    .cursor_pointer()
                    .child(div().font_bold().child(text(&s["title"])))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(text(&s["genreTag"])),
                    )
                    .child(div().text_sm().child(text(&s["hookPitch"])))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.suggestion = index;
                        cx.notify();
                    }))
            })
            .collect();
        div()
            .v_flex()
            .gap_3()
            .child(div().text_lg().child(text(&analysis["logline"])))
            .child(
                theme::panel()
                    .p_3()
                    .v_flex()
                    .gap_1()
                    .children(points.map(|(name, value)| row(name, text(value)))),
            )
            .child(div().font_bold().child(t("Characters")))
            .child(theme::panel().p_3().v_flex().gap_1().children(
                list(&analysis["characters"]).iter().map(|c| {
                    row(
                        &text(&c["name"]),
                        format!("{} {}", text(&c["archetype"]), text(&c["appearance"])),
                    )
                }),
            ))
            .child(div().font_bold().child(t("Beats")))
            .child(
                theme::panel().p_3().v_flex().gap_1().children(
                    list(&analysis["beats"])
                        .iter()
                        .map(|b| row(&text(&b["timeRange"]), text(&b["summary"]))),
                ),
            )
            .child(div().font_bold().child(t("Angles")))
            .child(div().flex().flex_wrap().gap_3().children(suggestions))
            .child(Textarea::new(&self.direction))
            .child(
                div().flex().child(
                    theme::pill("write-script", "pen-line", "Draft the script")
                        .on_click(cx.listener(|this, _, window, cx| this.write_script(window, cx))),
                ),
            )
    }

    fn script(&mut self, draft: &Value, cx: &mut Context<Self>) -> Div {
        let shots: Vec<_> = list(&draft["shots"])
            .iter()
            .zip(&self.shots)
            .map(|(shot, inputs)| {
                theme::panel()
                    .p_3()
                    .v_flex()
                    .gap_2()
                    .child(div().font_bold().child(format!(
                        "{}. {} · {} s · {}",
                        shot["index"],
                        text(&shot["title"]),
                        shot["durationSec"],
                        text(&shot["camera"])
                    )))
                    .child(div().text_xs().text_color(rgb(MUTED)).child(t("Dialogue")))
                    .child(Textarea::new(&inputs.dialogue))
                    .child(div().text_xs().text_color(rgb(MUTED)).child(t("Picture")))
                    .child(Textarea::new(&inputs.prompt))
            })
            .collect();
        let pickers: Vec<_> = (0..3)
            .map(|kind| {
                let models = self.of_kind(kind);
                let name = models
                    .get(self.chosen[kind] % models.len().max(1))
                    .map_or_else(|| "default".to_owned(), |m| m.label());
                theme::chip(
                    ("adapt-model", kind),
                    format!("{}: {name}", KINDS[kind]),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.chosen[kind] += 1;
                    cx.notify();
                }))
            })
            .collect();
        let cast = list(&draft["characters"])
            .iter()
            .map(|c| format!("{} ({})", text(&c["name"]), text(&c["role"])))
            .collect::<Vec<_>>()
            .join(", ");
        div()
            .v_flex()
            .gap_3()
            .child(
                div()
                    .text_lg()
                    .font_bold()
                    .child(text(&draft["adaptedTitle"])),
            )
            .child(div().text_color(rgb(MUTED)).child(text(&draft["logline"])))
            .child(div().text_sm().child(tf("Cast: {}", &[&cast])))
            .children(shots)
            .child(div().flex().flex_wrap().gap_2().children(pickers))
            .child(
                div().flex().child(
                    theme::pill("build", "workflow", "Build the canvas")
                        .on_click(cx.listener(|this, _, window, cx| this.build(window, cx))),
                ),
            )
    }
}

impl Render for Adapt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let analysis = self.analysis.clone();
        let draft = self.draft.clone();
        let back = analysis.is_some();
        let body = match (&analysis, &draft) {
            (_, Some(draft)) => self.script(draft, cx),
            (Some(analysis), None) => self.breakdown(analysis, cx),
            (None, None) => self.start(cx),
        };
        let banner = analysis.is_none() && draft.is_none();
        div()
            .id("adapt")
            .size_full()
            .overflow_y_scroll()
            .p_8()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .v_flex()
            .gap_3()
            .when(banner, |el| {
                el.child(theme::hero(
                    &[
                        "xianxia-sword",
                        "twist-revenge",
                        "cyber-changan",
                        "ab-compare",
                        "neon-rain",
                        "midnight-call",
                        "mecha-wasteland",
                    ],
                    "Drama Adaptation",
                    "Turn a story or a reference video into a script and a canvas that shoots it.",
                ))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(banner, |el| el.h_0())
                    .when(back, |el| {
                        el.child(theme::tool("adapt-back", "arrow-left", "Back").on_click(
                            cx.listener(|this, _, _, cx| {
                                if this.draft.take().is_none() {
                                    this.analysis = None;
                                    this.refresh(cx);
                                }
                                cx.notify();
                            }),
                        ))
                    })
                    .when(!banner, |el| {
                        el.child(div().text_2xl().font_bold().child(t("Drama Adaptation")))
                    }),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(self.status.clone()),
            )
            .child(body)
    }
}
