//! Interactive film: the list of stories and templates, a studio with the
//! story map and a scene inspector, and a player.

use crate::ui::theme::rgb;
use rustyvision::i18n::{t, tf};
use std::path::PathBuf;

use super::playback::{self, Playback};
use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use rustyvision::art;
use rustyvision::story::is_video;
use rustyvision::{
    api::Api,
    model::Model,
    staging,
    story::{Choice, Ending, Node, Play, Story, Waiting, issue_text},
};
use serde_json::{Value, json};

use super::theme::{self, ACTIVE, BG, BORDER, BORDER_STRONG, CARD, GREEN, MUTED, PANEL, RED, TEXT};

const CARD_WIDTH: f32 = 180.;
const CARD_HEIGHT: f32 = 64.;
const ROLES: [&str; 4] = ["main", "branch", "converge", "ending"];

/// A story in the list.
struct Summary {
    id: String,
    project: String,
    title: String,
    detail: String,
}

struct Template {
    id: String,
    title: String,
    detail: String,
}

struct Open {
    story: Story,
    root: PathBuf,
    selected: String,
    issues: Vec<(bool, String)>,
    unsaved: bool,
}

pub struct Interactive {
    api: Api,
    stories: Vec<Summary>,
    templates: Vec<Template>,
    open: Option<Open>,
    play: Option<Play>,
    /// The clip of the scene being played, by its path.
    playback: Option<(PathBuf, Entity<Playback>, Subscription)>,
    stagecraft: player::Stagecraft,
    keys: FocusHandle,
    title: Entity<InputState>,
    dialogue: Entity<InputState>,
    prompt: Entity<InputState>,
    labels: Vec<Entity<InputState>>,
    variable_names: Vec<Entity<InputState>>,
    script: Entity<TextareaState>,
    canvases: Vec<(String, String, String)>,
    images: Vec<Model>,
    videos: Vec<Model>,
    image_model: usize,
    video_model: usize,
    busy: Option<&'static str>,
    status: SharedString,
}

mod events;
mod player;
mod rules;

fn summaries(value: &[Value]) -> Vec<Summary> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    value
        .iter()
        .map(|s| Summary {
            id: text(&s["id"]),
            project: text(&s["projectId"]),
            title: text(&s["title"]),
            detail: tf(
                "{} scenes · {} endings · {}",
                &[
                    &s["nodeCount"],
                    &s["endingCount"],
                    &s["projectName"].as_str().unwrap_or_default(),
                ],
            ),
        })
        .collect()
}

impl Interactive {
    pub fn new(api: Api, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                InputState::new(window, cx).placeholder(crate::ui::theme::shared(placeholder))
            })
        };
        let title = input("Scene title", window, cx);
        let dialogue = input("What is said", window, cx);
        let prompt = input("What the shot looks like", window, cx);
        let script = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 8)
                .placeholder(t("Paste a script to turn it into a branching story"))
        });
        let mut this = Self {
            api,
            stories: Vec::new(),
            templates: Vec::new(),
            open: None,
            play: None,
            playback: None,
            stagecraft: player::Stagecraft::default(),
            keys: cx.focus_handle(),
            title,
            dialogue,
            prompt,
            labels: Vec::new(),
            variable_names: Vec::new(),
            script,
            canvases: Vec::new(),
            images: Vec::new(),
            videos: Vec::new(),
            image_model: 0,
            video_model: 0,
            busy: None,
            status: "".into(),
        };
        this.refresh(cx);
        this
    }

    /// Runs a request off the UI thread and applies its result.
    fn run<T: Send + 'static>(
        &mut self,
        label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(Api) -> anyhow::Result<T> + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(label);
        self.status = label.into();
        let api = self.api.clone();
        cx.spawn_in(window, async move |this, cx| {
            let done = cx.background_spawn(async move { work(api) }).await;
            this.update_in(cx, |this, window, cx| {
                this.busy = None;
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

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_spawn(async move {
                    let stories = api.stories()?;
                    let templates = api.story_templates()?;
                    let canvases = api.story_canvases()?;
                    let models = api.models()?;
                    anyhow::Ok((stories, templates, canvases, models))
                })
                .await;
            this.update(cx, |this, cx| {
                match loaded {
                    Ok((stories, templates, canvases, models)) => {
                        this.stories = summaries(&stories);
                        let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
                        this.templates = templates
                            .iter()
                            .map(|t| Template {
                                id: text(&t["id"]),
                                title: text(&t["title"]),
                                detail: text(&t["description"]).replace("OpenTV", "RustyVision"),
                            })
                            .collect();
                        this.canvases = canvases;
                        let of = |kind: &str| -> Vec<Model> {
                            models
                                .iter()
                                .filter(|m| m.modality == kind)
                                .cloned()
                                .collect()
                        };
                        this.images = of("image");
                        this.videos = of("video");
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    /// Makes a project to hold a new story, then the story.
    fn create(&mut self, name: String, body: Value, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            "Creating the story…",
            window,
            cx,
            move |api| {
                let project = api.create_project(&name)?;
                let story = api.create_story(&project.id, &body)?;
                Ok((story, project.root_dir))
            },
            |this, (story, root), window, cx| this.show(story, root, window, cx),
        );
    }

    fn open_story(
        &mut self,
        project: String,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run(
            "Opening…",
            window,
            cx,
            move |api| {
                let story = api.story(&project, &id)?;
                let root = api.project(&project)?.root_dir;
                Ok((story, root))
            },
            |this, (story, root), window, cx| this.show(story, root, window, cx),
        );
    }

    fn show(&mut self, story: Story, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let selected = story.start_node_id.clone();
        self.open = Some(Open {
            story,
            root,
            selected: selected.clone(),
            issues: Vec::new(),
            unsaved: false,
        });
        self.select(selected, window, cx);
    }

    /// Copies the text boxes into the selected scene.
    fn collect(&mut self, cx: &App) {
        let title = self.title.read(cx).value().to_string();
        let dialogue = self.dialogue.read(cx).value().to_string();
        let prompt = self.prompt.read(cx).value().to_string();
        let labels: Vec<String> = self
            .labels
            .iter()
            .map(|l| l.read(cx).value().to_string())
            .collect();
        let Some(open) = &mut self.open else {
            return;
        };
        let Some(node) = open.story.node_mut(&open.selected) else {
            return;
        };
        let before = node.clone();
        if !title.trim().is_empty() {
            node.title = title;
        }
        node.dialogue = (!dialogue.is_empty()).then_some(dialogue);
        node.visual_prompt = (!prompt.is_empty()).then_some(prompt);
        for (choice, label) in node.choices.iter_mut().zip(labels) {
            if !label.trim().is_empty() {
                choice.label = label;
            }
        }
        open.unsaved |= *node != before;
        for (variable, input) in open.story.variables.iter_mut().zip(&self.variable_names) {
            let name = input.read(cx).value().to_string();
            if !name.trim().is_empty() && variable.name != name {
                variable.name = name;
                open.unsaved = true;
            }
        }
    }

    fn select(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else {
            return;
        };
        open.selected = id.clone();
        let node = open.story.node(&id).cloned().unwrap_or_default();
        self.variable_names = open
            .story
            .variables
            .iter()
            .map(|variable| {
                let name = variable.name.clone();
                cx.new(|cx| InputState::new(window, cx).default_value(name))
            })
            .collect();
        let set = |input: &Entity<InputState>, text: String, window: &mut Window, cx: &mut App| {
            input.update(cx, |input, cx| input.set_value(text, window, cx));
        };
        set(&self.title, node.title, window, cx);
        set(
            &self.dialogue,
            node.dialogue.unwrap_or_default(),
            window,
            cx,
        );
        set(
            &self.prompt,
            node.visual_prompt.unwrap_or_default(),
            window,
            cx,
        );
        self.labels = node
            .choices
            .iter()
            .map(|choice| {
                let label = choice.label.clone();
                cx.new(|cx| InputState::new(window, cx).default_value(label))
            })
            .collect();
        cx.notify();
    }

    /// Takes the text boxes in, makes one change and shows the scene again.
    fn change(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Story, &mut String),
    ) {
        self.collect(cx);
        let Some(open) = &mut self.open else {
            return;
        };
        let mut selected = open.selected.clone();
        edit(&mut open.story, &mut selected);
        open.unsaved = true;
        self.select(selected, window, cx);
    }

    /// Saves, then runs `work` on the saved story.
    fn saved<T: Send + 'static>(
        &mut self,
        label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&Api, Story) -> anyhow::Result<T> + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.collect(cx);
        let Some(open) = &self.open else {
            return;
        };
        let (story, unsaved) = (open.story.clone(), open.unsaved);
        self.run(
            label,
            window,
            cx,
            move |api| {
                let story = if unsaved {
                    api.save_story(&story)?
                } else {
                    story
                };
                work(&api, story)
            },
            then,
        );
    }

    fn replace(&mut self, story: Story, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else {
            return;
        };
        open.story = story;
        open.unsaved = false;
        let selected = open.selected.clone();
        self.select(selected, window, cx);
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.saved(
            "Saving…",
            window,
            cx,
            |_, story| Ok(story),
            |this, story, window, cx| {
                this.replace(story, window, cx);
                this.status = t("Saved.").into();
            },
        );
    }

    fn validate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.saved(
            "Checking the story…",
            window,
            cx,
            |api, story| {
                let report = api.validate_story(&story)?;
                Ok((story, report))
            },
            |this, (story, report), window, cx| {
                this.replace(story, window, cx);
                let story = this
                    .open
                    .as_ref()
                    .map(|o| o.story.clone())
                    .unwrap_or_default();
                let issues: Vec<(bool, String)> = report["issues"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|i| {
                        let text = issue_text(i["code"].as_str().unwrap_or_default());
                        let scene = i["nodeId"].as_str().and_then(|id| story.node(id));
                        let text = scene
                            .map_or_else(|| text.to_owned(), |n| format!("{}: {text}", n.title));
                        (i["severity"] == "error", text)
                    })
                    .collect();
                if issues.is_empty() {
                    this.status = t("No problems found.").into();
                }
                if let Some(open) = &mut this.open {
                    open.issues = issues;
                }
            },
        );
    }

    fn generate(&mut self, video: bool, window: &mut Window, cx: &mut Context<Self>) {
        let model = if video {
            self.videos.get(self.video_model % self.videos.len().max(1))
        } else {
            self.images.get(self.image_model % self.images.len().max(1))
        };
        let Some(model) = model.cloned() else {
            self.status = t("Add a provider key in Settings to generate media.").into();
            cx.notify();
            return;
        };
        let Some(node) = self.open.as_ref().map(|o| o.selected.clone()) else {
            return;
        };
        self.saved(
            "Generating. This can take a few minutes…",
            window,
            cx,
            move |api, story| {
                let body = json!({
                    "nodeId": node, "target": if video { "video" } else { "image" },
                    "model": model.id, "providerId": model.provider_id,
                });
                api.generate_story_media(&story, &body)
            },
            |this, story, window, cx| this.replace(story, window, cx),
        );
    }

    /// Renders preview clips from the stills, with FFmpeg.
    fn render_videos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.saved(
            "Rendering preview clips…",
            window,
            cx,
            |api, story| api.render_story_videos(&story),
            |this, story, window, cx| this.replace(story, window, cx),
        );
    }

    fn export(&mut self, format: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.open else {
            return;
        };
        let name = format!("story.{format}");
        let chosen = cx.prompt_for_new_path(&open.root, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return Ok(());
            };
            this.update_in(cx, |this, window, cx| {
                this.saved(
                    "Exporting…",
                    window,
                    cx,
                    move |api, story| {
                        std::fs::write(&path, api.export_story(&story, format)?)?;
                        Ok((story, path))
                    },
                    |this, (story, path), window, cx| {
                        this.replace(story, window, cx);
                        this.status = tf("Saved {}", &[&path.display()]).into();
                    },
                );
            })
        })
        .detach();
    }

    fn hub(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let start =
            |id: &'static str, icon: &str, label: &'static str| theme::pill(id, icon, label);
        let actions =
            div()
                .flex()
                .gap_2()
                .child(
                    start("new-blank", "plus", "New blank")
                        .primary()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.create(
                                t("Interactive film").to_owned(),
                                json!({ "mode": "blank" }),
                                window,
                                cx,
                            );
                        })),
                );
        let from_canvas: Vec<_> = self
            .canvases
            .iter()
            .take(6)
            .enumerate()
            .map(|(index, (project, canvas, name))| {
                let (project, canvas) = (project.clone(), canvas.clone());
                theme::chip(("from-canvas", index), name.clone(), false).on_click(cx.listener(
                    move |this, _, window, cx| {
                        let (project, canvas) = (project.clone(), canvas.clone());
                        this.run(
                            "Importing the canvas…",
                            window,
                            cx,
                            move |api| {
                                let story = api.story_from_canvas(&project, &canvas)?;
                                let root = api.project(&project)?.root_dir;
                                Ok((story, root))
                            },
                            |this, (story, root), window, cx| this.show(story, root, window, cx),
                        );
                    },
                ))
            })
            .collect();
        let stories: Vec<_> = self
            .stories
            .iter()
            .enumerate()
            .map(|(index, story)| {
                let (project, id) = (story.project.clone(), story.id.clone());
                let (gone_project, gone_id) = (project.clone(), id.clone());
                theme::panel()
                    .id(("story", index))
                    .w(px(280.))
                    .p_3()
                    .v_flex()
                    .gap_1()
                    .cursor_pointer()
                    .hover(|style| style.border_color(rgb(BORDER_STRONG)))
                    .child(div().font_bold().truncate().child(story.title.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(story.detail.clone()),
                    )
                    .child(
                        div().flex().justify_end().child(
                            theme::tool(("delete-story", index), "trash", "Delete story")
                                .xsmall()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    let (project, id) = (gone_project.clone(), gone_id.clone());
                                    this.run(
                                        "Deleting…",
                                        window,
                                        cx,
                                        move |api| api.delete_story(&project, &id),
                                        |this, (), _, cx| this.refresh(cx),
                                    );
                                })),
                        ),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_story(project.clone(), id.clone(), window, cx);
                    }))
            })
            .collect();
        let templates: Vec<_> = self
            .templates
            .iter()
            .enumerate()
            .map(|(index, template)| {
                let (id, title) = (template.id.clone(), template.title.clone());
                theme::panel()
                    .w(px(280.))
                    .p_3()
                    .v_flex()
                    .gap_2()
                    .children(art::story_template(&template.id).map(|path| {
                        div().h(px(140.)).rounded(px(8.)).overflow_hidden().child(
                            img(path)
                                .size_full()
                                .rounded(px(8.))
                                .object_fit(ObjectFit::Cover),
                        )
                    }))
                    .child(div().font_bold().child(template.title.clone()))
                    .child(
                        div()
                            .h(px(60.))
                            .overflow_hidden()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(template.detail.clone()),
                    )
                    .child(div().flex().child(
                        theme::pill(("try", index), "play", "Try it").on_click(cx.listener(
                            move |this, _, window, cx| {
                                let body = json!({ "mode": "template", "templateId": id });
                                this.create(title.clone(), body, window, cx);
                            },
                        )),
                    ))
            })
            .collect();
        let heading = |text: &'static str| {
            div()
                .pt_2()
                .font_bold()
                .child(crate::ui::theme::shared(text))
        };
        div()
            .id("interactive-hub")
            .size_full()
            .overflow_y_scroll()
            .p_8()
            .v_flex()
            .gap_3()
            .child(
                theme::hero(
                    &[
                        "ig-midnight-station",
                        "ig-game-cyber-boss",
                        "ig-palace-reborn",
                        "ig-neon-rain",
                        "ig-game-anime-mystery",
                        "ig-game-fantasy-fork",
                        "ig-rooftop-sunset",
                    ],
                    "Interactive Film",
                    "Branching stories with choices, variables and endings, played here or exported as a web page.",
                )
                .child(div().absolute().bottom_4().w_full().flex().justify_center().child(actions)),
            )
            .child(
                theme::panel()
                    .p_3()
                    .v_flex()
                    .gap_2()
                    .child(Textarea::new(&self.script))
                    .child(div().flex().child(
                        theme::pill("import-script", "file-text", "Import script").on_click(
                            cx.listener(|this, _, window, cx| {
                                let text = this.script.read(cx).value().trim().to_owned();
                                if text.is_empty() {
                                    this.status = t("Paste a script first.").into();
                                    cx.notify();
                                    return;
                                }
                                this.create(
                                    t("Scripted story").to_owned(),
                                    json!({ "mode": "script", "scriptText": text }),
                                    window,
                                    cx,
                                );
                            }),
                        ),
                    )),
            )
            .when(!from_canvas.is_empty(), |el| {
                el.child(heading("Import from a canvas"))
                    .child(div().flex().flex_wrap().gap_2().children(from_canvas))
            })
            .child(div().text_sm().text_color(rgb(MUTED)).child(self.status.clone()))
            .when(!stories.is_empty(), |el| {
                el.child(heading("Your stories"))
                    .child(div().flex().flex_wrap().gap_3().children(stories))
            })
            .child(heading("Templates"))
            .child(div().flex().flex_wrap().gap_3().children(templates))
    }

    fn map(&self, open: &Open, cx: &mut Context<Self>) -> Stateful<Div> {
        let story = &open.story;
        // Stored positions are spread wider than these cards need.
        let at = |node: &Node| (node.position.x as f32 * 0.8, node.position.y as f32 * 0.8);
        let links: Vec<((f32, f32), (f32, f32))> = story
            .nodes
            .iter()
            .flat_map(|node| {
                let from = at(node);
                story
                    .targets(node)
                    .into_iter()
                    .filter_map(|id| story.node(id))
                    .map(move |to| (from, at(to)))
            })
            .collect();
        let width = story.nodes.iter().map(|n| at(n).0).fold(0., f32::max) + CARD_WIDTH + 80.;
        let height = story.nodes.iter().map(|n| at(n).1).fold(0., f32::max) + CARD_HEIGHT + 80.;
        let lines = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                for &(from, to) in &links {
                    let start = bounds.origin
                        + point(px(from.0 + CARD_WIDTH), px(from.1 + CARD_HEIGHT / 2.));
                    let end = bounds.origin + point(px(to.0), px(to.1 + CARD_HEIGHT / 2.));
                    let bend = px(((to.0 - from.0 - CARD_WIDTH) / 2.).abs().max(30.));
                    let mut path = PathBuilder::stroke(px(1.5));
                    path.move_to(start);
                    path.cubic_bezier_to(
                        end,
                        point(start.x + bend, start.y),
                        point(end.x - bend, end.y),
                    );
                    if let Ok(path) = path.build() {
                        window.paint_path(path, rgb(0x6b6b6b));
                    }
                }
            },
        )
        .absolute()
        .size_full();
        let cards: Vec<_> = story
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| {
                let (x, y) = at(node);
                let on = node.id == open.selected;
                let id = node.id.clone();
                let kind = if node.id == story.start_node_id {
                    "start"
                } else {
                    node.role.as_str()
                };
                div()
                    .id(("scene", index))
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(CARD_WIDTH))
                    .h(px(CARD_HEIGHT))
                    .p_2()
                    .v_flex()
                    .rounded(px(10.))
                    .bg(rgb(if on { ACTIVE } else { CARD }))
                    .border_1()
                    .border_color(rgb(if on { TEXT } else { BORDER_STRONG }))
                    .cursor_pointer()
                    .child(div().text_sm().truncate().child(node.title.clone()))
                    .child(div().text_xs().text_color(rgb(MUTED)).child(format!(
                        "{} · {kind} · {} choices",
                        node.code,
                        node.choices.len()
                    )))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.collect(cx);
                        this.select(id.clone(), window, cx);
                    }))
            })
            .collect();
        div()
            .id("story-map")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_scroll()
            .bg(rgb(PANEL))
            .child(
                div()
                    .relative()
                    .m_6()
                    .w(px(width))
                    .h(px(height))
                    .child(lines)
                    .children(cards),
            )
    }

    fn inspector(&self, open: &Open, cx: &mut Context<Self>) -> Stateful<Div> {
        let story = &open.story;
        let panel = div()
            .id("scene-inspector")
            .w(px(340.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .v_flex()
            .gap_2()
            .p_3()
            .border_l_1()
            .border_color(rgb(BORDER));
        let Some(node) = story.node(&open.selected) else {
            return panel;
        };
        let label = |text: &'static str| {
            div()
                .pt_1()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(crate::ui::theme::shared(text))
        };
        let picture = node.media.picture().map(|p| open.root.join(p));
        let roles: Vec<_> = ROLES
            .iter()
            .enumerate()
            .map(|(index, &role)| {
                theme::chip(("role", index), role, node.role == role).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.change(window, cx, |story, id| {
                            if let Some(node) = story.node_mut(id) {
                                node.role = role.to_owned();
                                if role == "ending" && node.ending.is_none() {
                                    node.ending = Some(Ending {
                                        id: format!("ending-{id}"),
                                        title: node.title.clone(),
                                        kind: "neutral".to_owned(),
                                        ..Ending::default()
                                    });
                                }
                            }
                        });
                    },
                ))
            })
            .collect();
        // A link button steps through the scenes it could lead to, then none.
        let title_of = |target: Option<&str>| {
            target
                .and_then(|id| story.node(id))
                .map_or_else(|| "nowhere".to_owned(), |n| n.title.clone())
        };
        let choices: Vec<_> = node
            .choices
            .iter()
            .zip(&self.labels)
            .enumerate()
            .map(|(index, (choice, input))| {
                let rules = self.rules_of(story, index, choice, cx);
                div()
                    .v_flex()
                    .gap_1()
                    .p_2()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .child(Input::new(input).small())
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(
                                theme::chip(
                                    ("target", index),
                                    format!("→ {}", title_of(choice.target_node_id.as_deref())),
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.change(window, cx, |story, id| {
                                            let next = next_target(story, id, |n| {
                                                n.choices[index].target_node_id.as_deref()
                                            });
                                            if let Some(node) = story.node_mut(id) {
                                                node.choices[index].target_node_id = next;
                                            }
                                        });
                                    },
                                )),
                            )
                            .child(
                                theme::tool(("drop-choice", index), "trash", "Remove choice")
                                    .xsmall()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.change(window, cx, |story, id| {
                                            if let Some(node) = story.node_mut(id) {
                                                node.choices.remove(index);
                                            }
                                        });
                                    })),
                            ),
                    )
                    .child(rules)
            })
            .collect();
        let model_chip = |id: &'static str, models: &[Model], index: usize| {
            let name = models
                .get(index % models.len().max(1))
                .map_or_else(|| t("no model").to_owned(), Model::label);
            theme::chip(id, name, false)
        };
        let start = node.id == story.start_node_id;
        panel
            .children(picture.map(|p| {
                div()
                    .h(px(180.))
                    .flex_none()
                    .rounded(px(8.))
                    .overflow_hidden()
                    .bg(rgb(0x000000))
                    .child(img(p).size_full().object_fit(ObjectFit::Contain))
            }))
            .children(node.media.file().map(|file| {
                let path = open.root.join(file);
                div().flex().child(
                    theme::pill("open-media", "play", "Open media")
                        .on_click(move |_, _, cx| cx.open_with_system(&path)),
                )
            }))
            .child(label("Title"))
            .child(Input::new(&self.title))
            .child(label("Role"))
            .child(div().flex().flex_wrap().gap_1().children(roles))
            .child(label("Dialogue"))
            .child(Input::new(&self.dialogue))
            .child(label("Visual prompt"))
            .child(Input::new(&self.prompt))
            .child(label("Generate media"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(theme::pill("scene-image", "image", "Image").on_click(
                        cx.listener(|this, _, window, cx| this.generate(false, window, cx)),
                    ))
                    .child(
                        model_chip("image-model", &self.images, self.image_model).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.image_model += 1;
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(theme::pill("scene-video", "film", "Video").on_click(
                        cx.listener(|this, _, window, cx| this.generate(true, window, cx)),
                    ))
                    .child(
                        model_chip("video-model", &self.videos, self.video_model).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.video_model += 1;
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(label("Choices"))
            .when(!node.choices.is_empty(), |el| {
                let current = staging::of(story, node).mode;
                let modes: Vec<_> = staging::MODES
                    .iter()
                    .enumerate()
                    .map(|(index, &(code, name))| {
                        theme::chip(("staging", index), name, current == code).on_click(
                            cx.listener(move |this, _, window, cx| {
                                this.change(window, cx, |story, id| {
                                    let Some(node) = story.node_mut(id) else {
                                        return;
                                    };
                                    let config = node
                                        .rest
                                        .entry("branchInteraction")
                                        .or_insert_with(|| json!({}));
                                    config["mode"] = code.into();
                                });
                            }),
                        )
                    })
                    .collect();
                el.child(label("Staged as"))
                    .child(div().flex().flex_wrap().gap_1().children(modes))
            })
            .children(choices)
            .child(div().flex().gap_1().flex_wrap().child(
                theme::chip("add-choice", "+ Choice", false).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.change(window, cx, |story, id| {
                            if let Some(node) = story.node_mut(id) {
                                let number = node.choices.len() + 1;
                                node.choices.push(Choice {
                                    id: rustyvision::edits::new_id("choice"),
                                    label: tf("Choice {}", &[&number]),
                                    ..Choice::default()
                                });
                            }
                        });
                    },
                )),
            ))
            .when(node.choices.is_empty() && node.role != "ending", |el| {
                el.child(label("Without choices, continue to")).child(
                    div().flex().child(
                        theme::chip(
                            "next",
                            format!("→ {}", title_of(node.next_node_id.as_deref())),
                            false,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.change(window, cx, |story, id| {
                                let next = next_target(story, id, |n| n.next_node_id.as_deref());
                                if let Some(node) = story.node_mut(id) {
                                    node.next_node_id = next;
                                }
                            });
                        })),
                    ),
                )
            })
            .when(node.role != "ending", |el| {
                el.child(self.events_of(story, node, cx))
            })
            .child(
                div()
                    .pt_2()
                    .flex()
                    .gap_2()
                    .child(
                        theme::pill("make-start", "flag", "Start here")
                            .disabled(start)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.change(window, cx, |story, id| {
                                    story.start_node_id = id.clone();
                                });
                            })),
                    )
                    .child(
                        theme::pill("drop-scene", "trash", "Delete scene")
                            .disabled(start)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.change(window, cx, |story, id| {
                                    story.remove_node(id);
                                    *id = story.start_node_id.clone();
                                });
                            })),
                    ),
            )
            .child(self.variables(story, cx))
    }

    fn studio(&self, open: &Open, cx: &mut Context<Self>) -> Div {
        let issues: Vec<_> = open
            .issues
            .iter()
            .take(6)
            .map(|(error, message)| {
                div()
                    .text_xs()
                    .text_color(rgb(if *error { RED } else { MUTED }))
                    .child(message.clone())
            })
            .collect();
        div()
            .size_full()
            .v_flex()
            .child(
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
                            .min_w_0()
                            .child(
                                theme::tool("close-story", "arrow-left", "All stories").on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.collect(cx);
                                        if this.open.as_ref().is_some_and(|o| o.unsaved) {
                                            this.save(window, cx);
                                        }
                                        this.open = None;
                                        this.refresh(cx);
                                        cx.notify();
                                    }),
                                ),
                            )
                            .child(div().font_bold().truncate().child(open.story.title.clone()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(if open.unsaved { MUTED } else { GREEN }))
                                    .child(if open.unsaved { "Not saved" } else { "Saved" }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                theme::pill("add-scene", "plus", "Scene").on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.change(window, cx, |story, id| *id = story.add_node());
                                    },
                                )),
                            )
                            .child(theme::pill("check", "list-checks", "Check").on_click(
                                cx.listener(|this, _, window, cx| this.validate(window, cx)),
                            ))
                            .child(
                                theme::pill("clips", "clapperboard", "Preview clips").on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.render_videos(window, cx)
                                    }),
                                ),
                            )
                            .child(
                                theme::pill("save-story", "save", "Save").on_click(
                                    cx.listener(|this, _, window, cx| this.save(window, cx)),
                                ),
                            )
                            .child(theme::pill("html", "download", "HTML").on_click(
                                cx.listener(|this, _, window, cx| this.export("html", window, cx)),
                            ))
                            .child(theme::pill("zip", "package", "ZIP").on_click(
                                cx.listener(|this, _, window, cx| this.export("zip", window, cx)),
                            ))
                            .child(
                                theme::pill("play-story", "play", "Play")
                                    .primary()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.collect(cx);
                                        this.play =
                                            this.open.as_ref().map(|o| Play::start(&o.story));
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .px_3()
                    .py_1()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(self.status.clone())
                    .children(issues),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.map(open, cx))
                    .child(self.inspector(open, cx)),
            )
    }

    /// Starts the clip of the scene being played, and drops any other.
    fn sync_playback(&mut self, cx: &mut Context<Self>) {
        let wanted = self
            .open
            .as_ref()
            .zip(self.play.as_ref())
            .and_then(|(open, play)| {
                let file = open.story.node(&play.node_id)?.media.file()?;
                is_video(file).then(|| open.root.join(file))
            });
        if wanted.as_ref() == self.playback.as_ref().map(|(path, ..)| path) {
            return;
        }
        self.playback = wanted.map(|path| {
            let playback = cx.new(|cx| Playback::new(&path, cx));
            let subscription = cx.subscribe(&playback, |this, _, _: &playback::Finished, cx| {
                if this
                    .play
                    .as_ref()
                    .is_some_and(|p| p.waiting == Waiting::Clip)
                {
                    this.act(Play::finish_clip, cx);
                }
            });
            (path, playback, subscription)
        });
    }

    fn act(&mut self, action: impl FnOnce(&mut Play, &Story), cx: &mut Context<Self>) {
        if let (Some(play), Some(open)) = (&mut self.play, &self.open) {
            action(play, &open.story);
            cx.notify();
        }
    }
}

/// The scene after the current target in the list, or none past the last.
fn next_target(
    story: &Story,
    from: &str,
    current: impl Fn(&Node) -> Option<&str>,
) -> Option<String> {
    let node = story.node(from)?;
    let others: Vec<&str> = story
        .nodes
        .iter()
        .map(|n| n.id.as_str())
        .filter(|id| *id != from)
        .collect();
    let next = match current(node).and_then(|id| others.iter().position(|o| *o == id)) {
        Some(index) => index + 1,
        None => 0,
    };
    others.get(next).map(|id| (*id).to_owned())
}

impl Render for Interactive {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_playback(cx);
        self.follow(cx);
        if self.play.is_some() && !self.keys.contains_focused(window, cx) {
            window.focus(&self.keys, cx);
        }
        let body = match (&self.open, &self.play) {
            (Some(open), Some(play)) => self.player(open, play, window, cx).into_any_element(),
            (Some(open), None) => self.studio(open, cx).into_any_element(),
            (None, _) => self.hub(cx).into_any_element(),
        };
        div()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .child(body)
    }
}
