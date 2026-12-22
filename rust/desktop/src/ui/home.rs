//! All projects: cards with a cover, search, import, export, rename, delete.

use crate::ui::theme::rgb;
use rustyvision::i18n::{t, tf};
use std::{collections::HashMap, path::PathBuf};

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::art;
use rustyvision::{api::Api, model::Project};

use super::theme::{self, BORDER, CARD, MUTED, RAISED};

pub enum Event {
    Open(Project),
    /// Open the project and send this to its agent.
    Ask(Project, String),
    /// Open the project with a prompt and skill ready, not yet sent.
    Draft(Project, String, String),
    Templates,
    Projects,
    Skills,
}

enum Dialog {
    Rename(String),
    Delete(String),
}

const KINDS: [(&str, &str); 4] = [
    ("", "All"),
    ("short-drama", "Short drama"),
    ("comic-drama", "Comic drama"),
    ("video", "Video"),
];

pub struct Home {
    api: Api,
    projects: Vec<Project>,
    covers: HashMap<String, PathBuf>,
    /// The project type shown; empty means all.
    kind: &'static str,
    search: Entity<InputState>,
    name: Entity<InputState>,
    dialog: Option<Dialog>,
    status: SharedString,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Event> for Home {}

impl Home {
    pub fn new(api: Api, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search projects")));
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(t("Project name")));
        let subscriptions = vec![
            cx.subscribe(&search, |_, _, event, cx| {
                if let InputEvent::Change = event {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&name, window, |this, _, event, _, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.rename(cx);
                }
            }),
        ];
        let mut this = Self {
            api,
            projects: Vec::new(),
            covers: HashMap::new(),
            kind: "",
            search,
            name,
            dialog: None,
            status: t("Loading…").into(),
            _subscriptions: subscriptions,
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
                        this.projects = projects;
                        this.status = "".into();
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    /// Runs one request, then reloads the list.
    fn run(
        &mut self,
        label: &'static str,
        cx: &mut Context<Self>,
        work: impl FnOnce(Api) -> anyhow::Result<()> + Send + 'static,
    ) {
        let api = self.api.clone();
        self.status = format!("{}…", crate::ui::theme::shared(label)).into();
        cx.spawn(async move |this, cx| {
            let done = cx.background_spawn(async move { work(api) }).await;
            this.update(cx, |this, cx| match done {
                Ok(()) => this.reload(cx),
                Err(error) => {
                    this.status = tf("{} failed: {}", &[&label, &format!("{:#}", error)]).into();
                    cx.notify();
                }
            })
        })
        .detach();
        cx.notify();
    }

    fn create(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let name = tf("Untitled {}", &[&(self.projects.len() + 1)]);
        cx.spawn(async move |this, cx| {
            let created = cx
                .background_spawn(async move { api.create_project(&name) })
                .await;
            this.update(cx, |this, cx| match created {
                Ok(project) => {
                    cx.emit(Event::Open(project));
                    this.reload(cx);
                }
                Err(error) => {
                    this.status = format!("{error:#}").into();
                    cx.notify();
                }
            })
        })
        .detach();
    }

    fn connect_folder(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Connect".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            this.update(cx, |this, cx| {
                this.run("Connecting", cx, move |api| {
                    paths.iter().try_for_each(|folder| {
                        let name = folder.file_name().map(|n| n.to_string_lossy());
                        api.link_folder(folder, name.as_deref().unwrap_or("Folder"))
                            .map(drop)
                    })
                });
            })
            .ok();
        })
        .detach();
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            this.update(cx, |this, cx| {
                this.run("Importing", cx, move |api| {
                    paths.iter().try_for_each(|zip| api.import_project(zip))
                });
            })
            .ok();
        })
        .detach();
    }

    fn export(&mut self, id: String, name: &str, cx: &mut Context<Self>) {
        let folder = std::env::var_os("USERPROFILE").map(PathBuf::from);
        let folder = folder.unwrap_or_default().join("Downloads");
        let file: String = name
            .chars()
            .map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c })
            .collect();
        let picked = cx.prompt_for_new_path(&folder, Some(&format!("{file}.zip")));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(target))) = picked.await else {
                return;
            };
            this.update(cx, |this, cx| {
                this.run("Exporting", cx, move |api| api.export_project(&id, &target));
            })
            .ok();
        })
        .detach();
    }

    fn rename(&mut self, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().trim().to_owned();
        let Some(Dialog::Rename(id)) = &self.dialog else {
            return;
        };
        if name.is_empty() {
            return;
        }
        let id = id.clone();
        self.dialog = None;
        self.run("Renaming", cx, move |api| api.rename_project(&id, &name));
    }

    fn card(
        &self,
        index: usize,
        project: &Project,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let cover = match self.covers.get(&project.id) {
            Some(path) => img(path.clone())
                .size_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => match art::project(index) {
                Some(path) => img(path)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
                None => theme::icon("clapperboard")
                    .large()
                    .text_color(rgb(MUTED))
                    .into_any_element(),
            },
        };
        let updated = project.updated_at.get(..16).unwrap_or("").replace('T', " ");
        let open = project.clone();
        let (export_id, export_name) = (project.id.clone(), project.name.clone());
        let (rename_id, rename_name) = (project.id.clone(), project.name.clone());
        let delete_id = project.id.clone();
        div()
            .w(px(348.))
            .bg(rgb(CARD))
            .border_1()
            .border_color(rgb(BORDER))
            .rounded(px(12.))
            .overflow_hidden()
            .child(
                div()
                    .id(("open", index))
                    .relative()
                    .h(px(200.))
                    .bg(rgb(RAISED))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .overflow_hidden()
                    .child(cover)
                    .children((!project.aspect_ratio.is_empty()).then(|| {
                        div()
                            .absolute()
                            .top_2()
                            .left_2()
                            .px_2()
                            .rounded_full()
                            .bg(rgba(0x000000b0))
                            .text_color(gpui_kit::white())
                            .text_xs()
                            .child(project.aspect_ratio.clone())
                    }))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Event::Open(open.clone())))),
            )
            .child(
                div()
                    .p_3()
                    .v_flex()
                    .gap_1()
                    .child(div().font_bold().truncate().child(project.name.clone()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child(tf("Updated {} UTC", &[&updated])),
                            )
                            .child(
                                div()
                                    .flex()
                                    .child(
                                        theme::tool(("rename", index), "pencil", "Rename")
                                            .xsmall()
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                let value = rename_name.clone();
                                                this.name.update(cx, |input, cx| {
                                                    input.set_value(value, window, cx);
                                                });
                                                this.dialog =
                                                    Some(Dialog::Rename(rename_id.clone()));
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        theme::tool(("export", index), "download", "Export")
                                            .xsmall()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.export(export_id.clone(), &export_name, cx);
                                            })),
                                    )
                                    .child(
                                        theme::tool(("delete", index), "trash", "Delete")
                                            .xsmall()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.dialog =
                                                    Some(Dialog::Delete(delete_id.clone()));
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    ),
            )
    }

    fn dialog_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.dialog.as_ref()?;
        let cancel = Button::new("cancel")
            .label(t("Cancel"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.dialog = None;
                cx.notify();
            }));
        let body = match dialog {
            Dialog::Rename(_) => div()
                .v_flex()
                .gap_3()
                .child(div().font_bold().child(t("Rename project")))
                .child(Input::new(&self.name))
                .child(
                    div().flex().justify_end().gap_2().child(cancel).child(
                        Button::new("confirm")
                            .primary()
                            .label(t("Rename"))
                            .on_click(cx.listener(|this, _, _, cx| this.rename(cx))),
                    ),
                ),
            Dialog::Delete(id) => {
                let id = id.clone();
                let project = self.projects.iter().find(|p| p.id == id)?.clone();
                let (name, linked) = (project.name.clone(), project.linked_external);
                let (title, warning, confirm) = if linked {
                    (
                        tf("Remove “{}”?", &[&name]),
                        "It leaves the list. The folder and its files stay where they are.",
                        "Disconnect",
                    )
                } else {
                    (
                        tf("Delete “{}”?", &[&name]),
                        "Its folder and every file in it are removed. This cannot be undone.",
                        "Delete",
                    )
                };
                div()
                    .v_flex()
                    .gap_3()
                    .child(div().font_bold().child(crate::ui::theme::shared(title)))
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(MUTED))
                            .child(crate::ui::theme::shared(warning)),
                    )
                    .child(
                        div().flex().justify_end().gap_2().child(cancel).child(
                            Button::new("confirm")
                                .danger()
                                .label(crate::ui::theme::shared(confirm))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.dialog = None;
                                    let project = project.clone();
                                    this.run("Deleting", cx, move |api| {
                                        api.delete_project(&project)
                                    });
                                })),
                        ),
                    )
            }
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .bg(rgba(0x000000a0))
                .flex()
                .items_center()
                .justify_center()
                .child(theme::panel().w(px(420.)).p_5().child(body))
                .into_any_element(),
        )
    }
}

impl Render for Home {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value().to_lowercase();
        let shown: Vec<Project> = self
            .projects
            .iter()
            .filter(|p| self.kind.is_empty() || p.kind == self.kind)
            .filter(|p| p.name.to_lowercase().contains(&query))
            .cloned()
            .collect();
        let cards: Vec<_> = shown
            .iter()
            .enumerate()
            .map(|(index, project)| self.card(index, project, cx))
            .collect();
        let empty = (shown.is_empty() && self.status.is_empty()).then(|| {
            div()
                .text_color(rgb(MUTED))
                .child(t("No projects here yet. Create one with New."))
        });
        let kinds: Vec<_> = KINDS
            .iter()
            .enumerate()
            .map(|(index, &(kind, label))| {
                let count = self
                    .projects
                    .iter()
                    .filter(|p| kind.is_empty() || p.kind == kind)
                    .count();
                theme::chip(
                    ("kind", index),
                    format!("{}  {count}", crate::ui::theme::shared(label)),
                    self.kind == kind,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.kind = kind;
                    cx.notify();
                }))
            })
            .collect();
        let actions = [
            theme::pill("connect", "folder-plus", "Connect folder")
                .on_click(cx.listener(|this, _, _, cx| this.connect_folder(cx)))
                .into_any_element(),
            theme::pill("import", "upload", "Import")
                .on_click(cx.listener(|this, _, _, cx| this.import(cx)))
                .into_any_element(),
            theme::pill("new", "plus", "New")
                .primary()
                .on_click(cx.listener(|this, _, _, cx| this.create(cx)))
                .into_any_element(),
        ];
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .size_full()
                    .v_flex()
                    .gap_4()
                    .p_7()
                    .child(theme::header("All projects", actions))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().flex().gap_1().children(kinds))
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
                            .id("cards")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .flex()
                            .flex_wrap()
                            .content_start()
                            .gap_4()
                            .children(cards),
                    ),
            )
            .children(self.dialog_view(cx))
    }
}
