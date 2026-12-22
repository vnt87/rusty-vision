//! Ready-made canvases. Choosing one makes a new project from it.

use crate::ui::theme::rgb;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use rustyvision::i18n::{t, tf};
use rustyvision::{api::Api, art, model::Template};

use super::{
    home::Event,
    theme::{self, BORDER, CARD, MUTED},
};

/// The first and last colors of a CSS gradient string.
fn gradient(css: &str) -> (u32, u32) {
    let colors: Vec<u32> = css
        .split('#')
        .skip(1)
        .filter_map(|part| u32::from_str_radix(part.get(..6)?, 16).ok())
        .collect();
    let first = colors.first().copied().unwrap_or(0x1f2933);
    (first, colors.last().copied().unwrap_or(0x111111))
}

/// The benchmark template exists to compare vendor prices.
pub fn offered(template: &Template) -> bool {
    !template.id.contains("ab-compare")
}

/// `short-drama` as `Short drama`.
pub fn title(slug: &str) -> String {
    let mut words = slug.replace(['-', '_'], " ");
    if let Some(first) = words.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    crate::ui::theme::shared(words).to_string()
}

/// A template's poster, name and size. The caller says what a click does.
pub fn card(index: usize, template: &Template) -> Stateful<Div> {
    let (from, to) = gradient(&template.poster_gradient);
    div()
        .id(("template", index))
        .w(px(260.))
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded(px(12.))
        .overflow_hidden()
        .cursor_pointer()
        .hover(|style| style.border_color(rgb(MUTED)))
        .child(
            div()
                .h(px(150.))
                .bg(linear_gradient(
                    135.,
                    linear_color_stop(rgb(from), 0.),
                    linear_color_stop(rgb(to), 1.),
                ))
                .flex()
                .items_center()
                .justify_center()
                .map(|el| match art::canvas_template(&template.id) {
                    Some(path) => el.child(img(path).size_full().object_fit(ObjectFit::Cover)),
                    None => el.child(theme::icon("clapperboard").large()),
                }),
        )
        .child(
            div()
                .p_3()
                .v_flex()
                .gap_1()
                .child(
                    div()
                        .font_bold()
                        .text_sm()
                        .child(template.english_name().to_owned()),
                )
                .child(div().text_xs().text_color(rgb(MUTED)).child(tf(
                    "{} · {} · {} nodes",
                    &[
                        &title(&template.category),
                        &template.aspect_ratio,
                        &template.node_count,
                    ],
                ))),
        )
}

pub struct Templates {
    api: Api,
    templates: Vec<Template>,
    status: SharedString,
}

impl EventEmitter<Event> for Templates {}

impl Templates {
    pub fn new(api: Api, cx: &mut Context<Self>) -> Self {
        let this = Self {
            api: api.clone(),
            templates: Vec::new(),
            status: t("Loading…").into(),
        };
        cx.spawn(async move |this, cx| {
            let listed = cx.background_spawn(async move { api.templates() }).await;
            this.update(cx, |this, cx| {
                match listed {
                    Ok(mut templates) => {
                        templates.retain(offered);
                        this.templates = templates;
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

    fn open(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(template) = self.templates.get(index) else {
            return;
        };
        let (api, id, name) = (
            self.api.clone(),
            template.id.clone(),
            template.english_name().to_owned(),
        );
        self.status = t("Creating the project…").into();
        cx.spawn(async move |this, cx| {
            let created = cx
                .background_spawn(async move { api.create_from_template(&id, &name) })
                .await;
            this.update(cx, |this, cx| {
                match created {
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
}

impl Render for Templates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cards: Vec<_> = self
            .templates
            .iter()
            .enumerate()
            .map(|(index, template)| {
                card(index, template)
                    .on_click(cx.listener(move |this, _, _, cx| this.open(index, cx)))
            })
            .collect();
        div()
            .size_full()
            .v_flex()
            .gap_4()
            .p_7()
            .child(theme::header("Templates", []))
            .child(div().text_sm().child(self.status.clone()))
            .child(
                div()
                    .id("templates")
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
