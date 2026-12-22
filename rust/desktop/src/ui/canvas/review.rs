//! Before a batch run: what will be generated, and any setting a model does
//! not offer. A choice made here applies to this run only.

use crate::ui::theme::rgb;
use std::collections::HashMap;

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use rustyvision::{
    edits::{self, Unsupported},
    i18n::{t, tf},
    model::Node,
};
use serde_json::Value;

use super::{CanvasScreen, WHOLE};
use crate::ui::theme::{self, BORDER, MUTED, RED};

#[derive(Default)]
pub(super) struct Review {
    pub ids: Vec<String>,
    /// Replacement settings, by node and field.
    pub choices: HashMap<(String, &'static str), Value>,
}

fn shown(value: &Value) -> String {
    match value.as_str() {
        Some(text) => text.to_owned(),
        None => format!("{value}s"),
    }
}

impl CanvasScreen {
    pub(super) fn open_review(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let nodes: Vec<Node> = self
            .view
            .nodes
            .iter()
            .filter(|n| ids.contains(&n.id))
            .cloned()
            .collect();
        for node in &nodes {
            self.load_specs_for(node, cx);
        }
        self.menu = None;
        self.review = Some(Review {
            ids,
            ..Review::default()
        });
        cx.notify();
    }

    /// The settings still to be chosen for a node.
    fn open_questions(&self, node: &Node, review: &Review) -> Vec<Unsupported> {
        let specs = self.specs.get(&Self::spec_key(node));
        specs.map_or_else(Vec::new, |specs| {
            edits::unsupported(node, specs)
                .into_iter()
                .filter(|u| !review.choices.contains_key(&(node.id.clone(), u.key)))
                .collect()
        })
    }

    fn confirm_review(&mut self, cx: &mut Context<Self>) {
        let Some(review) = self.review.take() else {
            return;
        };
        self.approved = Some(review);
        self.run(WHOLE.to_owned(), cx);
    }

    pub(super) fn review_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let review = self.review.as_ref()?;
        let mut count = 0;
        let mut unresolved = 0;
        let rows: Vec<_> = review
            .ids
            .iter()
            .filter_map(|id| self.view.nodes.iter().find(|n| &n.id == id))
            // Editors and captured pictures have nothing to generate.
            .filter(|n| self.model_of(n).is_some() || !n.text("prompt").is_empty())
            .enumerate()
            .map(|(row, node)| {
                let model = self.model_of(node);
                let questions = self.open_questions(node, review);
                count += usize::from(model.is_some());
                unresolved += usize::from(model.is_some() && !questions.is_empty());
                let (state, color) = match (model, questions.is_empty()) {
                    (None, _) => (t("Skipped: no model"), MUTED),
                    (Some(_), false) => (t("Blocked"), RED),
                    (Some(_), true) => (t("Will run"), MUTED),
                };
                let fixes = questions.into_iter().enumerate().map(|(q, question)| {
                    let chips = question.offered.into_iter().enumerate().map(|(o, value)| {
                        let (node, key) = (node.id.clone(), question.key);
                        theme::chip(("fix", row * 100 + q * 30 + o), shown(&value), false).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if let Some(review) = &mut this.review {
                                    review.choices.insert((node.clone(), key), value.clone());
                                }
                                cx.notify();
                            }),
                        )
                    });
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .child(tf("Unsupported setting: {}", &[&question.current])),
                        )
                        .child(div().flex().flex_wrap().gap_1().children(chips))
                });
                div()
                    .v_flex()
                    .gap_1()
                    .py_2()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_bold()
                                    .child(node.text("label").to_owned()),
                            )
                            .child(div().text_xs().text_color(rgb(color)).child(state)),
                    )
                    .when_some(model, |el, model| {
                        el.child(div().text_xs().text_color(rgb(MUTED)).child(model.label()))
                    })
                    .children(fixes)
            })
            .collect();
        let buttons = div()
            .flex()
            .justify_end()
            .gap_2()
            .child(
                Button::new("review-cancel")
                    .label(t("Back to canvas"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.review = None;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("review-run")
                    .primary()
                    .label(tf("Run ({})", &[&count]))
                    .disabled(count == 0 || unresolved > 0)
                    .on_click(cx.listener(|this, _, _, cx| this.confirm_review(cx))),
            );
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .bg(rgba(0x000000a0))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    theme::panel()
                        .w(px(440.))
                        .p_5()
                        .v_flex()
                        .gap_3()
                        .child(div().font_bold().child(t("Review before running")))
                        .child(div().text_xs().text_color(rgb(MUTED)).child(t(
                            "Generating may cost money. Choices made here apply to this run only.",
                        )))
                        .child(
                            div()
                                .id("review-rows")
                                .max_h(px(360.))
                                .overflow_y_scroll()
                                .v_flex()
                                .children(rows),
                        )
                        .child(buttons),
                )
                .into_any_element(),
        )
    }
}
