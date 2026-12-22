//! Story variables, and what each choice requires and changes.

use crate::ui::theme::rgb;
use gpui_kit::component::input::*;
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::i18n::t;
use rustyvision::story::{Choice, Story};

use super::Interactive;
use crate::ui::theme::{self, BORDER, MUTED};

fn sign(op: &str) -> &'static str {
    match op {
        "eq" => "is",
        "neq" => "is not",
        "gt" => ">",
        "gte" => "≥",
        "lt" => "<",
        "lte" => "≤",
        "set" => "set to",
        "add" => "add",
        "sub" => "take away",
        _ => "flip",
    }
}

/// One edit to a choice of the selected scene.
type ChoiceEdit = Box<dyn Fn(&Story, &mut Choice)>;

impl Interactive {
    fn choice_chip(
        &self,
        id: impl Into<ElementId>,
        label: String,
        choice: usize,
        edit: impl Fn(&Story, &mut Choice) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let edit: std::rc::Rc<ChoiceEdit> = std::rc::Rc::new(Box::new(edit));
        theme::chip(id, label, false).on_click(cx.listener(move |this, _, window, cx| {
            let edit = edit.clone();
            this.change(window, cx, move |story, node| {
                let before = story.clone();
                if let Some(choice) = story.node_mut(node).and_then(|n| n.choices.get_mut(choice)) {
                    edit(&before, choice);
                }
            });
        }))
    }

    /// The conditions and effects of one choice.
    pub(super) fn rules_of(
        &self,
        story: &Story,
        index: usize,
        choice: &Choice,
        cx: &mut Context<Self>,
    ) -> Div {
        let name = |id: &str| {
            story
                .variables
                .iter()
                .find(|v| v.id == id)
                .map_or_else(|| "?".to_owned(), |v| v.name.clone())
        };
        let shown = |value: &serde_json::Value| value.to_string();
        // Each rule is a row of chips; a click steps its part on.
        let mut rows = Vec::new();
        let clauses = choice.condition.iter().flat_map(|c| &c.clauses);
        for (at, clause) in clauses.enumerate() {
            let key = index * 100 + at;
            rows.push(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .child(div().text_xs().text_color(rgb(MUTED)).child("if"))
                    .child(self.choice_chip(
                        ("if-var", key),
                        name(&clause.variable_id),
                        index,
                        move |story, choice| story.next_clause_variable(choice, at),
                        cx,
                    ))
                    .child(self.choice_chip(
                        ("if-op", key),
                        sign(&clause.op).to_owned(),
                        index,
                        move |story, choice| story.next_clause_op(choice, at),
                        cx,
                    ))
                    .child(self.choice_chip(
                        ("if-down", key),
                        "−".to_owned(),
                        index,
                        move |story, choice| story.step_clause(choice, at, -1.),
                        cx,
                    ))
                    .child(div().text_sm().child(shown(&clause.value)))
                    .child(self.choice_chip(
                        ("if-up", key),
                        "+".to_owned(),
                        index,
                        move |story, choice| story.step_clause(choice, at, 1.),
                        cx,
                    ))
                    .child(self.choice_chip(
                        ("if-drop", key),
                        "×".to_owned(),
                        index,
                        move |_, choice| {
                            if let Some(group) = &mut choice.condition {
                                group.clauses.remove(at);
                                if group.clauses.is_empty() {
                                    choice.condition = None;
                                }
                            }
                        },
                        cx,
                    )),
            );
        }
        for (at, effect) in choice.effects.iter().enumerate() {
            let key = index * 100 + at;
            let value = effect.value.as_ref().map(shown);
            rows.push(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .child(div().text_xs().text_color(rgb(MUTED)).child("then"))
                    .child(self.choice_chip(
                        ("fx-var", key),
                        name(&effect.variable_id),
                        index,
                        move |story, choice| story.next_effect_variable(choice, at),
                        cx,
                    ))
                    .child(self.choice_chip(
                        ("fx-op", key),
                        sign(&effect.op).to_owned(),
                        index,
                        move |story, choice| story.next_effect_op(choice, at),
                        cx,
                    ))
                    .children(value.map(|value| {
                        div()
                            .flex()
                            .items_center()
                            .child(self.choice_chip(
                                ("fx-down", key),
                                "−".to_owned(),
                                index,
                                move |story, choice| story.step_effect(choice, at, -1.),
                                cx,
                            ))
                            .child(div().text_sm().child(value))
                            .child(self.choice_chip(
                                ("fx-up", key),
                                "+".to_owned(),
                                index,
                                move |story, choice| story.step_effect(choice, at, 1.),
                                cx,
                            ))
                    }))
                    .child(self.choice_chip(
                        ("fx-drop", key),
                        "×".to_owned(),
                        index,
                        move |_, choice| {
                            choice.effects.remove(at);
                        },
                        cx,
                    )),
            );
        }
        let locked = (choice.condition.is_some()).then(|| {
            let hidden = choice.locked_mode.as_deref() == Some("hidden");
            self.choice_chip(
                ("locked", index),
                if hidden {
                    "Hidden when not met"
                } else {
                    "Greyed out when not met"
                }
                .to_owned(),
                index,
                move |_, choice| {
                    let next = if hidden { "disabled" } else { "hidden" };
                    choice.locked_mode = Some(next.to_owned());
                },
                cx,
            )
        });
        let add = (!story.variables.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .child(self.choice_chip(
                    ("add-if", index),
                    t("+ Condition").to_owned(),
                    index,
                    |story, choice| story.add_clause(choice),
                    cx,
                ))
                .child(self.choice_chip(
                    ("add-fx", index),
                    t("+ Effect").to_owned(),
                    index,
                    |story, choice| story.add_effect(choice),
                    cx,
                ))
        });
        div()
            .v_flex()
            .gap_1()
            .children(rows)
            .children(locked)
            .children(add)
    }

    /// The story's variables, shown under the scene fields.
    pub(super) fn variables(&self, story: &Story, cx: &mut Context<Self>) -> Div {
        let rows: Vec<_> = story
            .variables
            .iter()
            .zip(&self.variable_names)
            .enumerate()
            .map(|(index, (variable, input))| {
                let id = variable.id.clone();
                let step =
                    |key: &'static str, label: &'static str, by: f64, cx: &mut Context<Self>| {
                        theme::chip((key, index), label, false).on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.change(window, cx, move |story, _| {
                                    story.step_initial(index, by);
                                });
                            },
                        ))
                    };
                let kind = theme::chip(("kind", index), variable.r#type.clone(), false).on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.change(window, cx, move |story, _| story.switch_kind(index));
                    }),
                );
                let remove = theme::tool(("drop-variable", index), "trash", "Remove variable")
                    .xsmall()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let id = id.clone();
                        this.change(window, cx, move |story, _| story.remove_variable(&id));
                    }));
                let down = step("initial-down", "−", -1., cx);
                let up = step("initial-up", "+", 1., cx);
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
                            .items_center()
                            .child(kind)
                            .child(div().text_xs().text_color(rgb(MUTED)).child(t("starts at")))
                            .child(down)
                            .child(div().text_sm().child(variable.initial_value.to_string()))
                            .child(up)
                            .child(div().flex_1())
                            .child(remove),
                    )
            })
            .collect();
        div()
            .v_flex()
            .gap_2()
            .child(
                div()
                    .pt_2()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(t("Story variables")),
            )
            .children(rows)
            .child(
                div()
                    .flex()
                    .child(
                        theme::chip("add-variable", "+ Variable", false).on_click(cx.listener(
                            |this, _, window, cx| {
                                this.change(window, cx, |story, _| story.add_variable());
                            },
                        )),
                    ),
            )
    }
}
