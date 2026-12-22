//! The home screen: start a canvas, pick up a recent one, tell the agent what
//! to make, or begin from a template.

use crate::ui::theme::rgb;
use rustyvision::i18n::t;
use std::{collections::HashMap, path::PathBuf};

use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::art;
use rustyvision::{
    api::Api,
    edits::{Edit, new_node},
    model::{Position, Project, Template},
    ports,
};
use serde_json::json;

use super::{
    home::Event,
    templates,
    theme::{self, BORDER, BORDER_STRONG, CARD, MUTED, PANEL},
};

/// Starting points, as label and the prompt it fills in.
const IDEAS: [(&str, &str); 5] = [
    (
        "City mystery short",
        "Plan a six-shot vertical short drama: a late-night mystery in a rain-soaked city.",
    ),
    (
        "Fantasy comic",
        "Turn a mountain sword-master legend into a motion comic with consistent characters.",
    ),
    (
        "Product film",
        "Storyboard a 20-second product film for a ceramic coffee mug, warm morning light.",
    ),
    (
        "Epic opening",
        "Design a cinematic opening sequence for a fantasy series, four shots.",
    ),
    (
        "Shot comparison",
        "Make one keyframe and animate it three different ways so I can compare the motion.",
    ),
];

pub struct Start {
    api: Api,
    recent: Vec<Project>,
    covers: HashMap<String, PathBuf>,
    templates: Vec<Template>,
    category: String,
    input: Entity<TextareaState>,
    status: SharedString,
    _subscription: Subscription,
}

impl EventEmitter<Event> for Start {}

impl Start {
    pub fn new(api: Api, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 6)
                .placeholder(t(
                    "Say what you want to make, and the agent will build the canvas…",
                ))
        });
        let subscription = cx.subscribe(&input, |this, _, event, cx| {
            if let InputEvent::PressEnter {
                secondary: false, ..
            } = event
            {
                this.ask(cx);
            }
        });
        let mut this = Self {
            api,
            recent: Vec::new(),
            covers: HashMap::new(),
            templates: Vec::new(),
            category: String::new(),
            input,
            status: "".into(),
            _subscription: subscription,
        };
        this.reload(cx);
        this
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let listed = cx
                .background_spawn(async move {
                    Ok::<_, anyhow::Error>((api.projects()?, api.all_assets()?, api.templates()?))
                })
                .await;
            this.update(cx, |this, cx| {
                match listed {
                    Ok((mut projects, assets, mut templates)) => {
                        this.covers.clear();
                        for asset in assets.iter().filter(|a| a.kind == "image") {
                            if let Some(project) =
                                projects.iter().find(|p| p.id == asset.project_id)
                            {
                                this.covers
                                    .entry(project.id.clone())
                                    .or_insert_with(|| asset.path(&project.root_dir));
                            }
                        }
                        projects.truncate(3);
                        this.recent = projects;
                        templates.retain(templates::offered);
                        this.templates = templates;
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    /// Makes a project, then hands it on with `then`.
    fn start(
        &mut self,
        name: String,
        cx: &mut Context<Self>,
        work: impl FnOnce(&Api, &Project) -> anyhow::Result<()> + Send + 'static,
        then: impl FnOnce(Project) -> Event + 'static,
    ) {
        let api = self.api.clone();
        self.status = t("Creating the project…").into();
        cx.spawn(async move |this, cx| {
            let made = cx
                .background_spawn(async move {
                    let project = api.create_project(&name)?;
                    work(&api, &project)?;
                    Ok::<_, anyhow::Error>(project)
                })
                .await;
            this.update(cx, |this, cx| {
                match made {
                    Ok(project) => {
                        this.status = "".into();
                        cx.emit(then(project));
                        this.reload(cx);
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
        cx.notify();
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        let prompt = self.input.read(cx).value().trim().to_owned();
        if prompt.is_empty() {
            return;
        }
        let name: String = prompt.chars().take(32).collect();
        self.start(
            name,
            cx,
            |_, _| Ok(()),
            move |project| Event::Ask(project, prompt),
        );
    }

    /// A new project with the chosen files already on its canvas.
    fn import_files(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Import".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(name) = paths
                .first()
                .and_then(|p| p.file_stem())
                .map(|n| n.to_string_lossy().into_owned())
            else {
                return;
            };
            this.update(cx, |this, cx| {
                let work = move |api: &Api, project: &Project| {
                    let id = project.active_canvas_id.clone().unwrap_or_default();
                    let canvas = api.canvas(&project.id, &id)?;
                    let mut edits = Vec::new();
                    for (index, path) in paths.iter().enumerate() {
                        let asset = api.upload_asset(&project.id, path)?;
                        if !ports::KINDS.contains(&asset.kind.as_str()) {
                            continue;
                        }
                        let mut node = new_node(
                            &asset.kind,
                            Position {
                                x: (index % 4) as f64 * 420.,
                                y: (index / 4) as f64 * 300.,
                            },
                        );
                        node.data.insert("label".into(), json!(asset.name));
                        node.data.insert("outputAssets".into(), json!([asset]));
                        edits.push(Edit::Add(node));
                    }
                    api.save_edits(&project.id, &canvas, &edits).map(drop)
                };
                this.start(name, cx, work, Event::Open);
            })
            .ok();
        })
        .detach();
    }

    fn open_template(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(template) = self.templates.iter().find(|t| t.id == id) else {
            return;
        };
        let (api, id, name) = (
            self.api.clone(),
            template.id.clone(),
            template.english_name().to_owned(),
        );
        self.status = t("Creating the project…").into();
        cx.spawn(async move |this, cx| {
            let made = cx
                .background_spawn(async move { api.create_from_template(&id, &name) })
                .await;
            this.update(cx, |this, cx| {
                match made {
                    Ok(project) => {
                        this.status = "".into();
                        cx.emit(Event::Open(project));
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
        cx.notify();
    }

    fn strip(&self, cx: &mut Context<Self>) -> Div {
        let tile = |id: ElementId| {
            div()
                .id(id)
                .h(px(136.))
                .flex_1()
                .max_w(px(300.))
                .min_w_0()
                .rounded(px(14.))
                .overflow_hidden()
                .border_1()
                .border_color(rgb(BORDER))
                .bg(rgb(CARD))
                .cursor_pointer()
                .hover(|style| style.border_color(rgb(BORDER_STRONG)))
        };
        let action = |id: &'static str, icon: &str, label: &'static str| {
            tile(id.into())
                .v_flex()
                .items_center()
                .justify_center()
                .gap_2()
                .child(theme::icon(icon).large())
                .child(
                    div()
                        .text_sm()
                        .font_bold()
                        .child(crate::ui::theme::shared(label)),
                )
        };
        let recent: Vec<_> = self
            .recent
            .iter()
            .enumerate()
            .map(|(index, project)| {
                let open = project.clone();
                tile(("recent", index).into())
                    .relative()
                    .children(
                        self.covers
                            .get(&project.id)
                            .cloned()
                            .or_else(|| art::project(index))
                            .map(|path| img(path).size_full().object_fit(ObjectFit::Cover)),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .p_3()
                            .bg(rgba(0x000000a0))
                            .text_color(gpui_kit::white())
                            .child(
                                div()
                                    .text_sm()
                                    .font_bold()
                                    .truncate()
                                    .child(project.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgba(0xffffffb0))
                                    .child(project.updated_at.get(..10).unwrap_or("").to_owned()),
                            ),
                    )
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Event::Open(open.clone()))))
            })
            .collect();
        div()
            .flex()
            .gap_3()
            .w_full()
            .child(
                action("new-canvas", "square-plus", "New canvas").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.start("Untitled".into(), cx, |_, _| Ok(()), Event::Open);
                    },
                )),
            )
            .child(
                action("import-local", "folder-open", "Start from local files")
                    .on_click(cx.listener(|this, _, _, cx| this.import_files(cx))),
            )
            .children(recent)
    }

    fn composer(&self, cx: &mut Context<Self>) -> Div {
        let ideas: Vec<_> = IDEAS
            .iter()
            .enumerate()
            .map(|(index, &(label, prompt))| {
                theme::chip(("idea", index), label, false).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.input
                            .update(cx, |input, cx| input.set_value(prompt, window, cx));
                        cx.notify();
                    },
                ))
            })
            .collect();
        div()
            .v_flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .w_full()
                    .max_w(px(760.))
                    .p_3()
                    .rounded(px(18.))
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(BORDER_STRONG))
                    .child(Textarea::new(&self.input).appearance(false))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child(t("The agent asks before it generates anything.")),
                            )
                            .child(
                                theme::tool("ask", "send", "Start (Enter)")
                                    .on_click(cx.listener(|this, _, _, cx| this.ask(cx))),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_2()
                    .children(ideas),
            )
    }

    fn featured(&self, cx: &mut Context<Self>) -> Div {
        let mut categories: Vec<&str> =
            self.templates.iter().map(|t| t.category.as_str()).collect();
        categories.sort_unstable();
        categories.dedup();
        let tabs: Vec<_> = std::iter::once("")
            .chain(categories)
            .enumerate()
            .map(|(index, category)| {
                let label = if category.is_empty() {
                    t("Recommended").to_owned()
                } else {
                    templates::title(category)
                };
                let category = category.to_owned();
                theme::chip(("category", index), label, self.category == category).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.category = category.clone();
                        cx.notify();
                    }),
                )
            })
            .collect();
        let cards: Vec<_> = self
            .templates
            .iter()
            .filter(|t| self.category.is_empty() || t.category == self.category)
            .enumerate()
            .map(|(index, template)| {
                let id = template.id.clone();
                templates::card(index, template)
                    .on_click(cx.listener(move |this, _, _, cx| this.open_template(&id, cx)))
            })
            .collect();
        div()
            .v_flex()
            .gap_3()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(div().font_bold().child(t("Featured templates")))
                    .child(
                        theme::chip("all-templates", "All templates  →", false)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Templates))),
                    ),
            )
            .child(div().flex().gap_2().children(tabs))
            .child(div().flex().flex_wrap().gap_4().children(cards))
    }
}

impl Render for Start {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let strip = self.strip(cx);
        let composer = self.composer(cx);
        let featured = self.featured(cx);
        div().id("start").size_full().overflow_y_scroll().child(
            div()
                .v_flex()
                .gap_7()
                .p_7()
                .child(strip)
                .child(composer)
                .children((!self.status.is_empty()).then(|| {
                    div()
                        .text_sm()
                        .text_color(rgb(MUTED))
                        .child(self.status.clone())
                }))
                .child(featured),
        )
    }
}
