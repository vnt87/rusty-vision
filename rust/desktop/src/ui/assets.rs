//! Every project's files in one grid, with kind filters and search.

use crate::ui::theme::rgb;
use rustyvision::i18n::{t, tf};
use std::path::PathBuf;

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::{
    api::Api,
    model::{Asset, Project},
};

use super::{
    home::Event,
    posters,
    theme::{self, BORDER, CARD, MUTED, RAISED},
};

const KINDS: [(&str, &str); 5] = [
    ("", "All"),
    ("image", "Image"),
    ("video", "Video"),
    ("audio", "Audio"),
    ("script", "Script"),
];

pub struct Assets {
    api: Api,
    projects: Vec<Project>,
    assets: Vec<Asset>,
    kind: &'static str,
    search: Entity<InputState>,
    status: SharedString,
    _subscription: Subscription,
}

impl EventEmitter<Event> for Assets {}

impl Assets {
    pub fn new(api: Api, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search assets")));
        let subscription = cx.subscribe(&search, |_, _, event, cx| {
            if let InputEvent::Change = event {
                cx.notify();
            }
        });
        let mut this = Self {
            api,
            projects: Vec::new(),
            assets: Vec::new(),
            kind: "",
            search,
            status: t("Loading…").into(),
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
                    let projects = api.projects()?;
                    Ok::<_, anyhow::Error>((projects, api.all_assets()?))
                })
                .await;
            this.update(cx, |this, cx| {
                match listed {
                    Ok((projects, assets)) => {
                        this.projects = projects;
                        this.assets = assets;
                        this.status = "".into();
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    /// Imports files into the most recently used project.
    fn import(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.projects.first() else {
            self.status = t("Create a project first.").into();
            cx.notify();
            return;
        };
        let (api, id) = (self.api.clone(), project.id.clone());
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
            let uploaded = cx
                .background_spawn(async move {
                    paths
                        .iter()
                        .try_for_each(|path| api.upload_asset(&id, path).map(drop))
                })
                .await;
            this.update(cx, |this, cx| {
                this.reload(cx);
                if let Err(error) = uploaded {
                    this.status = tf("Import failed: {}", &[&format!("{:#}", error)]).into();
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn file(&self, asset: &Asset) -> Option<(PathBuf, &Project)> {
        let project = self.projects.iter().find(|p| p.id == asset.project_id)?;
        Some((asset.path(&project.root_dir), project))
    }
}

impl Render for Assets {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value().to_lowercase();
        let chips: Vec<_> = KINDS
            .iter()
            .map(|&(kind, label)| {
                let count = self
                    .assets
                    .iter()
                    .filter(|a| kind.is_empty() || a.kind == kind)
                    .count();
                theme::chip(
                    label,
                    format!("{}  {count}", crate::ui::theme::shared(label)),
                    self.kind == kind,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.kind = kind;
                    cx.notify();
                }))
            })
            .collect();
        let shown = self.assets.iter().filter(|a| {
            (self.kind.is_empty() || a.kind == self.kind) && a.name.to_lowercase().contains(&query)
        });
        let shown: Vec<Asset> = shown.cloned().collect();
        let tiles: Vec<_> = shown
            .iter()
            .enumerate()
            .filter_map(|(index, asset)| {
                let (path, project) = self.file(asset)?;
                let picture = match asset.kind.as_str() {
                    "image" => Some(path.clone()),
                    "video" => posters::poster(&path, cx),
                    _ => None,
                };
                let preview = match picture {
                    Some(picture) => img(picture)
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .into_any_element(),
                    None => theme::icon(match asset.kind.as_str() {
                        "video" => "film",
                        "audio" => "audio-lines",
                        _ => "file-text",
                    })
                    .large()
                    .text_color(rgb(MUTED))
                    .into_any_element(),
                };
                let open = project.clone();
                let folder = path.clone();
                Some(
                    div()
                        .w(px(260.))
                        .bg(rgb(CARD))
                        .border_1()
                        .border_color(rgb(BORDER))
                        .rounded(px(12.))
                        .overflow_hidden()
                        .child(
                            div()
                                .id(("asset", index))
                                .relative()
                                .h(px(160.))
                                .bg(rgb(RAISED))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .overflow_hidden()
                                .child(preview)
                                .child(
                                    div()
                                        .absolute()
                                        .top_2()
                                        .left_2()
                                        .px_2()
                                        .rounded_full()
                                        .bg(rgba(0x000000b0))
                                        .text_color(gpui_kit::white())
                                        .text_xs()
                                        .child(asset.kind.clone()),
                                )
                                .on_click(move |_, _, cx| cx.open_with_system(&path)),
                        )
                        .child(
                            div()
                                .p_3()
                                .v_flex()
                                .gap_1()
                                .child(div().text_sm().truncate().child(asset.name.clone()))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(MUTED))
                                        .truncate()
                                        .child(project.name.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .justify_between()
                                        .child(
                                            Button::new(("goto", index))
                                                .ghost()
                                                .xsmall()
                                                .label(t("Open project ↗"))
                                                .on_click(cx.listener(move |_, _, _, cx| {
                                                    cx.emit(Event::Open(open.clone()));
                                                })),
                                        )
                                        .child(
                                            theme::tool(
                                                ("folder", index),
                                                "folder-open",
                                                "Show in folder",
                                            )
                                            .xsmall()
                                            .on_click(move |_, _, cx| cx.reveal_path(&folder)),
                                        ),
                                ),
                        ),
                )
            })
            .collect();
        let empty = (tiles.is_empty() && self.status.is_empty())
            .then(|| div().text_color(rgb(MUTED)).child(t("No assets here yet.")));
        let import = theme::pill("import", "upload", "Import files")
            .on_click(cx.listener(|this, _, _, cx| this.import(cx)))
            .into_any_element();
        div()
            .size_full()
            .v_flex()
            .gap_4()
            .p_7()
            .child(theme::header("Assets", [import]))
            .child(div().text_sm().text_color(rgb(MUTED)).child(t(
                "All local images, clips, voiceovers and videos across projects.",
            )))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().flex().gap_2().children(chips))
                    .child(
                        div()
                            .w(px(240.))
                            .child(Input::new(&self.search).prefix(theme::icon("search"))),
                    ),
            )
            .child(div().text_sm().child(self.status.clone()))
            .children(empty)
            .child(
                div()
                    .id("tiles")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_wrap()
                    .content_start()
                    .gap_4()
                    .children(tiles),
            )
    }
}
