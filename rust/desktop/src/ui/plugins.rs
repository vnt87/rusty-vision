//! Plugins: the built-in pipelines, and the ways to bring work in.

use crate::ui::theme::rgb;
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::i18n::t;
use rustyvision::{api::Api, model::Skill};

use super::{
    home::Event,
    theme::{self, BORDER, CARD, GREEN, MUTED},
};

/// The skills the original ships as its own plugins, with their short names.
const BUILT_IN: [(&str, &str); 4] = [
    ("opentv-director", "Canvas Director"),
    ("opentv-short-drama", "9:16 Vertical Short Drama"),
    ("opentv-comic-drama", "Motion Comic Playbook"),
    ("opentv-3d-sculta", "3D Scene Blocking (Sculta)"),
];

pub struct Plugins {
    skills: Vec<Skill>,
    status: SharedString,
}

impl EventEmitter<Event> for Plugins {}

impl Plugins {
    pub fn new(api: Api, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            let listed = cx.background_spawn(async move { api.skills() }).await;
            this.update(cx, |this, cx| {
                match listed {
                    Ok(skills) => this.skills = skills,
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
        Self {
            skills: Vec::new(),
            status: "".into(),
        }
    }
}

fn card() -> Div {
    theme::panel().p_4().v_flex().gap_2()
}

impl Render for Plugins {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cards: Vec<_> = BUILT_IN
            .iter()
            .enumerate()
            .filter_map(|(index, &(id, title))| {
                let skill = self.skills.iter().find(|s| s.id == id)?;
                let prompt = skill.starter_prompt().to_owned();
                Some(
                    card()
                        .w(px(440.))
                        .child(div().font_bold().child(crate::ui::theme::shared(title)))
                        .child(
                            div()
                                .h(px(46.))
                                .overflow_hidden()
                                .line_height(px(23.))
                                .text_sm()
                                .text_color(rgb(MUTED))
                                .child(skill.summary().to_owned()),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .items_center()
                                .child(div().text_xs().text_color(rgb(MUTED)).child(id))
                                .child(
                                    theme::pill(("prompt", index), "copy", "Copy prompt").on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                prompt.clone(),
                                            ));
                                            this.status = t("Prompt copied.").into();
                                            cx.notify();
                                        }),
                                    ),
                                ),
                        ),
                )
            })
            .collect();
        let projects = theme::pill("to-projects", "arrow-right", "Open Projects")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Projects)));
        let browse = theme::chip("browse", "Browse skills  →", false)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Skills)));
        div().id("plugins").size_full().overflow_y_scroll().child(
            div()
                .v_flex()
                .gap_4()
                .p_7()
                .child(theme::header("Plugins & built-in skills", []))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(div().font_bold().child(t("Built-in skills")))
                        .child(browse),
                )
                .child(div().flex().flex_wrap().gap_4().children(cards))
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(GREEN))
                        .child(self.status.clone()),
                )
                .child(div().font_bold().child(t("Workspace & importers")))
                .child(
                    card()
                        .border_color(rgb(BORDER))
                        .bg(rgb(CARD))
                        .child(div().font_bold().child(t("Local folders and project bundles")))
                        .child(div().text_sm().text_color(rgb(MUTED)).child(t("Connect a folder of your own, or import a project zip. Both are on the Projects screen.")))
                        .child(div().flex().child(projects)),
                ),
        )
    }
}
