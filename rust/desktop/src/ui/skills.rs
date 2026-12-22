//! The server's skills: what each does, whether the agent may use it, and a
//! way to start a project from one.

use crate::ui::theme::rgb;
use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::i18n::t;
use rustyvision::{api::Api, art, model::Skill};

use super::{
    home::Event,
    templates,
    theme::{self, BORDER, CARD, MUTED},
};

pub struct Skills {
    api: Api,
    skills: Vec<Skill>,
    category: String,
    search: Entity<InputState>,
    status: SharedString,
    _subscription: Subscription,
}

impl EventEmitter<Event> for Skills {}

impl Skills {
    pub fn new(api: Api, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search skills")));
        let subscription = cx.subscribe(&search, |_, _, event, cx| {
            if let InputEvent::Change = event {
                cx.notify();
            }
        });
        let this = Self {
            api: api.clone(),
            skills: Vec::new(),
            category: String::new(),
            search,
            status: t("Loading…").into(),
            _subscription: subscription,
        };
        cx.spawn(async move |this, cx| {
            let listed = cx.background_spawn(async move { api.skills() }).await;
            this.update(cx, |this, cx| {
                match listed {
                    Ok(skills) => {
                        this.skills = skills;
                        this.status = "".into();
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
        this
    }

    fn set_enabled(&mut self, id: String, on: bool, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let request = id.clone();
            let done = cx
                .background_spawn(async move { api.set_skill(&request, on) })
                .await;
            this.update(cx, |this, cx| {
                match done {
                    Ok(()) => {
                        if let Some(skill) = this.skills.iter_mut().find(|s| s.id == id) {
                            skill.enabled = on;
                        }
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Import skill".into()),
        });
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(folder) = paths.into_iter().next() else {
                return;
            };
            let listed = cx
                .background_spawn(async move {
                    api.import_skill(&folder)?;
                    api.skills()
                })
                .await;
            this.update(cx, |this, cx| {
                match listed {
                    Ok(skills) => {
                        this.skills = skills;
                        this.status = t("Skill imported.").into();
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A new project with the skill's starting prompt waiting in the agent.
    fn try_skill(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(skill) = self.skills.iter().find(|s| s.id == id) else {
            return;
        };
        let (api, name, prompt, skill_id) = (
            self.api.clone(),
            skill.title().to_owned(),
            skill.starter_prompt().to_owned(),
            skill.id.clone(),
        );
        self.status = t("Creating the project…").into();
        cx.spawn(async move |this, cx| {
            let made = cx
                .background_spawn(async move { api.create_project(&name) })
                .await;
            this.update(cx, |this, cx| {
                match made {
                    Ok(project) => {
                        this.status = "".into();
                        cx.emit(Event::Draft(project, prompt, skill_id));
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
        cx.notify();
    }
}

impl Render for Skills {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value().to_lowercase();
        let mut categories: Vec<&str> = self.skills.iter().map(|s| s.category.as_str()).collect();
        categories.sort_unstable();
        categories.dedup();
        let tabs: Vec<_> = std::iter::once("")
            .chain(categories)
            .enumerate()
            .map(|(index, category)| {
                let label = if category.is_empty() {
                    t("All").to_owned()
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
            .skills
            .iter()
            .filter(|s| {
                (self.category.is_empty() || s.category == self.category)
                    && format!("{} {}", s.title(), s.summary())
                        .to_lowercase()
                        .contains(&query)
            })
            .enumerate()
            .map(|(index, skill)| {
                let (toggle, open) = (skill.id.clone(), skill.id.clone());
                div()
                    .w(px(348.))
                    .p_4()
                    .v_flex()
                    .gap_2()
                    .bg(rgb(CARD))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .rounded(px(12.))
                    .children(art::skill(&skill.id).map(|path| {
                        div().h(px(180.)).rounded(px(8.)).overflow_hidden().child(
                            img(path)
                                .size_full()
                                .rounded(px(8.))
                                .object_fit(ObjectFit::Cover),
                        )
                    }))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .gap_2()
                            .child(div().min_w_0().font_bold().child(skill.title().to_owned()))
                            .child(
                                Switch::new(("skill", index))
                                    .checked(skill.enabled)
                                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                        this.set_enabled(toggle.clone(), *on, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .h(px(69.))
                            .line_height(px(23.))
                            .overflow_hidden()
                            .text_sm()
                            .text_color(rgb(MUTED))
                            .child(skill.summary().to_owned()),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child(templates::title(&skill.category)),
                            )
                            .child(
                                Button::new(("try", index))
                                    .small()
                                    .label(t("Use"))
                                    .disabled(!skill.enabled)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.try_skill(&open, cx);
                                    })),
                            ),
                    )
            })
            .collect();
        div()
            .size_full()
            .v_flex()
            .gap_4()
            .p_7()
            .child(theme::header(
                "Skills",
                [theme::pill("import-skill", "upload", "Import")
                    .on_click(cx.listener(|this, _, _, cx| this.import(cx)))
                    .into_any_element()],
            ))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .child(div().flex().flex_wrap().gap_2().children(tabs))
                    .child(
                        div()
                            .w(px(240.))
                            .flex_none()
                            .child(Input::new(&self.search).prefix(theme::icon("search"))),
                    ),
            )
            .child(div().text_sm().child(self.status.clone()))
            .child(
                div()
                    .id("skills")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_wrap()
                    .content_start()
                    .gap_4()
                    .children(cards),
            )
    }
}
