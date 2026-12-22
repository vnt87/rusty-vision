//! A scene's timed events: clickable spots, quick prompts and variable
//! changes, with when they happen and where they lead.

use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::{
    edits::new_id,
    i18n::{t, tf},
    story::{Node, Story},
};
use serde_json::{Value, json};

use super::Interactive;
use crate::ui::theme::{self, BORDER, MUTED, rgb};

const KINDS: [(&str, &str); 3] = [
    ("hotspot", "+ Spot"),
    ("qte", "+ Quick prompt"),
    ("variable_adjust", "+ Change"),
];

fn new_event(kind: &str, story: &Story) -> Value {
    let mut event = json!({ "id": new_id("event"), "kind": kind, "triggerAtMs": 1000 });
    match kind {
        "hotspot" => {
            event["hotspot"] = json!({ "label": t("Look"), "xPct": 50, "yPct": 50 });
        }
        "qte" => {
            event["qte"] = json!({
                "prompt": t("Quick!"), "key": "e", "requiredTaps": 3, "windowMs": 3000,
                "successTargetNodeId": null, "failTargetNodeId": null,
            });
        }
        _ => {
            let effects: Vec<Value> = story
                .variables
                .first()
                .map(|v| {
                    if v.r#type == "boolean" {
                        json!({ "variableId": v.id, "op": "set", "value": true })
                    } else {
                        json!({ "variableId": v.id, "op": "add", "value": 1 })
                    }
                })
                .into_iter()
                .collect();
            event["effects"] = effects.into();
        }
    }
    event
}

/// The scene after `current` in the list of others, or none past the last.
fn following(story: &Story, from: &str, current: &Value) -> Value {
    let others: Vec<&str> = story
        .nodes
        .iter()
        .map(|n| n.id.as_str())
        .filter(|id| *id != from)
        .collect();
    let next = current
        .as_str()
        .and_then(|id| others.iter().position(|o| *o == id))
        .map_or(0, |index| index + 1);
    others.get(next).map_or(Value::Null, |id| json!(id))
}

type EventEdit = fn(&Story, &str, &mut Value);

impl Interactive {
    fn event_chip(
        &self,
        id: impl Into<ElementId>,
        label: String,
        event: usize,
        edit: EventEdit,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        theme::chip(id, label, false).on_click(cx.listener(move |this, _, window, cx| {
            this.change(window, cx, |story, id| {
                let before = story.clone();
                if let Some(event) = story.node_mut(id).and_then(|n| n.events.get_mut(event)) {
                    edit(&before, id, event);
                }
            });
        }))
    }

    pub(super) fn events_of(&self, story: &Story, node: &Node, cx: &mut Context<Self>) -> Div {
        let title = |id: &Value| {
            id.as_str()
                .and_then(|id| story.node(id))
                .map_or_else(|| t("nowhere").to_owned(), |n| n.title.clone())
        };
        let mut rows = Vec::new();
        for (index, event) in node.events.iter().enumerate() {
            let seconds = event["triggerAtMs"].as_f64().unwrap_or(0.) / 1000.;
            let mut chips = vec![
                self.event_chip(
                    ("earlier", index),
                    "−".into(),
                    index,
                    |_, _, e| {
                        let at = e["triggerAtMs"].as_f64().unwrap_or(0.);
                        e["triggerAtMs"] = json!((at - 500.).max(0.));
                    },
                    cx,
                ),
                self.event_chip(
                    ("later", index),
                    tf("at {} s  +", &[&format!("{seconds:.1}")]),
                    index,
                    |_, _, e| {
                        let at = e["triggerAtMs"].as_f64().unwrap_or(0.);
                        e["triggerAtMs"] = json!(at + 500.);
                    },
                    cx,
                ),
            ];
            let name = match event["kind"].as_str() {
                Some("hotspot") => {
                    let spot = &event["hotspot"];
                    chips.push(self.event_chip(
                        ("spot-to", index),
                        format!("→ {}", title(&spot["targetNodeId"])),
                        index,
                        |story, id, e| {
                            let next = following(story, id, &e["hotspot"]["targetNodeId"]);
                            e["hotspot"]["targetNodeId"] = next;
                        },
                        cx,
                    ));
                    chips.push(
                        self.event_chip(
                            ("holds", index),
                            t(if event["pauseClip"] == true {
                                "Holds the clip"
                            } else {
                                "Clip runs on"
                            })
                            .into(),
                            index,
                            |_, _, e| e["pauseClip"] = json!(e["pauseClip"] != true),
                            cx,
                        ),
                    );
                    chips.push(self.event_chip(
                        ("across", index),
                        tf("across {}%", &[&spot["xPct"].as_f64().unwrap_or(50.)]),
                        index,
                        |_, _, e| {
                            let x = e["hotspot"]["xPct"].as_f64().unwrap_or(50.);
                            e["hotspot"]["xPct"] = json!(if x >= 90. { 10. } else { x + 10. });
                        },
                        cx,
                    ));
                    chips.push(self.event_chip(
                        ("down", index),
                        tf("down {}%", &[&spot["yPct"].as_f64().unwrap_or(50.)]),
                        index,
                        |_, _, e| {
                            let y = e["hotspot"]["yPct"].as_f64().unwrap_or(50.);
                            e["hotspot"]["yPct"] = json!(if y >= 90. { 10. } else { y + 10. });
                        },
                        cx,
                    ));
                    spot["label"].as_str().unwrap_or("?").to_owned()
                }
                Some("qte") => {
                    let qte = &event["qte"];
                    chips.push(self.event_chip(
                        ("win", index),
                        format!("✓ {}", title(&qte["successTargetNodeId"])),
                        index,
                        |story, id, e| {
                            let next = following(story, id, &e["qte"]["successTargetNodeId"]);
                            e["qte"]["successTargetNodeId"] = next;
                        },
                        cx,
                    ));
                    chips.push(self.event_chip(
                        ("lose", index),
                        format!("✗ {}", title(&qte["failTargetNodeId"])),
                        index,
                        |story, id, e| {
                            let next = following(story, id, &e["qte"]["failTargetNodeId"]);
                            e["qte"]["failTargetNodeId"] = next;
                        },
                        cx,
                    ));
                    chips.push(self.event_chip(
                        ("taps", index),
                        tf("{} taps", &[&qte["requiredTaps"].as_u64().unwrap_or(1)]),
                        index,
                        |_, _, e| {
                            let taps = e["qte"]["requiredTaps"].as_u64().unwrap_or(1);
                            e["qte"]["requiredTaps"] = json!(taps % 10 + 1);
                        },
                        cx,
                    ));
                    qte["prompt"].as_str().unwrap_or("?").to_owned()
                }
                Some("variable_adjust") => t("Changes a variable").to_owned(),
                _ => event["label"]
                    .as_str()
                    .unwrap_or(t("Condition route"))
                    .to_owned(),
            };
            rows.push(
                div()
                    .v_flex()
                    .gap_1()
                    .py_1()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
                            .child(
                                theme::tool(("drop-event", index), "trash", "Remove")
                                    .xsmall()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.change(window, cx, |story, id| {
                                            if let Some(node) = story.node_mut(id)
                                                && index < node.events.len()
                                            {
                                                node.events.remove(index);
                                            }
                                        });
                                    })),
                            ),
                    )
                    .child(div().flex().flex_wrap().gap_1().children(chips)),
            );
        }
        let adds = KINDS.iter().enumerate().map(|(index, &(kind, name))| {
            theme::chip(("add-event", index), name, false).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.change(window, cx, |story, id| {
                        let event = new_event(kind, story);
                        if let Some(node) = story.node_mut(id) {
                            node.events.push(event);
                        }
                    });
                },
            ))
        });
        div()
            .v_flex()
            .gap_1()
            .child(
                div()
                    .pt_1()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(t("Timed events")),
            )
            .children(rows)
            .child(div().flex().flex_wrap().gap_1().children(adds))
    }
}
