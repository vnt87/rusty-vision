//! The panel under the selected node: presets, references, prompt, model and
//! output settings, and Generate.

use crate::ui::theme::rgb;
use gpui_kit::component::button::*;
use gpui_kit::component::input::Textarea;
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::i18n::{t, tf};
use rustyvision::{edits::Edit, model::Node, ports};
use serde_json::{Value, json};

use super::{CanvasScreen, Menu, NODE_HEIGHT, NODE_WIDTH};
use crate::ui::theme::{self, ACTIVE, BORDER_STRONG, MUTED, RAISED};

const WIDTH: f32 = 620.;
const HEIGHT: f32 = 262.;

const PRESETS: [(&str, &str); 5] = [
    ("style", "Style"),
    ("palette", "Palette"),
    ("composition", "Composition"),
    ("camera", "Camera"),
    ("character", "Character"),
];

fn modes(kind: &str) -> &'static [(&'static str, &'static str)] {
    match kind {
        "image" => &[
            ("text-to-image", "Text to image"),
            ("image-to-image", "Image to image"),
        ],
        "video" => &[
            ("text-to-video", "Text to video"),
            ("image-to-video", "Image to video"),
            ("first-last-frame", "First and last frame"),
            ("reference-to-video", "Reference to video"),
        ],
        "audio" => &[
            ("text-to-speech", "Speech"),
            ("text-to-sfx", "Sound effect"),
            ("text-to-music", "Music"),
        ],
        _ => &[],
    }
}

/// A selector button in the dock.
fn select(id: &'static str, label: String, open: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_1()
        .px_2()
        .py_1()
        .rounded(px(8.))
        .cursor_pointer()
        .text_sm()
        .bg(if open { rgb(ACTIVE) } else { rgba(0) })
        .hover(|style| style.bg(rgb(ACTIVE)))
        .child(
            div()
                .max_w(px(190.))
                .truncate()
                .child(crate::ui::theme::shared(label)),
        )
        .child(theme::icon("chevron-down").xsmall().text_color(rgb(MUTED)))
}

fn option(id: impl Into<ElementId>, label: String, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3()
        .py_1()
        .rounded(px(6.))
        .cursor_pointer()
        .text_sm()
        .hover(|style| style.bg(rgb(ACTIVE)))
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(crate::ui::theme::shared(label)),
        )
        .children(on.then(|| theme::icon("check").xsmall()))
}

impl CanvasScreen {
    pub(super) fn dock(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let node = self.selected_node()?;
        if !matches!(
            node.kind.as_str(),
            "text" | "image" | "video" | "audio" | "script" | "director"
        ) {
            return None;
        }
        let size = self.bounds.get().size;
        let (area_width, area_height) = (f32::from(size.width), f32::from(size.height));
        let width = WIDTH.min(area_width - 16.);
        let center = self.pan.0 + (node.position.x as f32 + NODE_WIDTH / 2.) * self.zoom;
        let below = self.pan.1 + (node.position.y as f32 + NODE_HEIGHT) * self.zoom + 14.;
        let left = (center - width / 2.).min(area_width - width - 8.).max(8.);
        let top = below.min(area_height - HEIGHT - 8.).max(8.);
        let id = node.id.clone();

        let presets: Vec<_> = PRESETS
            .iter()
            .filter(|_| node.kind == "image" || node.kind == "video")
            .map(|&(category, label)| {
                let count = node.preset_ids(category).len();
                let label = if count > 0 {
                    format!("{} · {count}", crate::ui::theme::shared(label))
                } else {
                    label.to_owned()
                };
                select(category, label, self.menu == Some(Menu::Preset(category))).on_click(
                    cx.listener(move |this, _, _, cx| this.toggle(Menu::Preset(category), cx)),
                )
            })
            .collect();

        Some(
            theme::panel()
                .occlude()
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(width))
                .border_color(rgb(BORDER_STRONG))
                .p_3()
                .v_flex()
                .gap_2()
                .child(div().flex().flex_wrap().gap_1().children(presets))
                .child(self.references(node, cx))
                .child(Textarea::new(&self.prompt).appearance(false))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(node.text("prompt").chars().count().to_string()),
                )
                .child(self.controls(node, id, cx))
                .children(self.dock_menu(node, cx))
                .into_any_element(),
        )
    }

    /// Upload, attached files, connected inputs and earlier takes.
    fn references(&self, node: &Node, cx: &mut Context<Self>) -> Div {
        let id = node.id.clone();
        let chip = |label: String| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .pl_2()
                .rounded(px(8.))
                .bg(rgb(RAISED))
                .text_xs()
                .child(
                    div()
                        .max_w(px(140.))
                        .truncate()
                        .child(crate::ui::theme::shared(label)),
                )
        };
        let linked: Vec<_> = self
            .view
            .edges
            .iter()
            .filter(|e| e.target == node.id)
            .enumerate()
            .map(|(index, edge)| {
                let from = self
                    .view
                    .nodes
                    .iter()
                    .find(|n| n.id == edge.source)
                    .map_or("?", |n| n.text("label"));
                let edge = edge.id.clone();
                chip(format!("← {from}")).child(
                    theme::tool(("unlink", index), "x", "Disconnect")
                        .xsmall()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.act("", vec![Edit::Disconnect(edge.clone())], cx);
                        })),
                )
            })
            .collect();
        let attached: Vec<_> = node
            .inputs()
            .into_iter()
            .enumerate()
            .map(|(index, path)| {
                let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
                let node_id = node.id.clone();
                chip(name).child(
                    theme::tool(("detach", index), "x", "Remove")
                        .xsmall()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let Some(node) = this.selected_node() else {
                                return;
                            };
                            let mut all = node
                                .data
                                .get("inputAssets")
                                .and_then(Value::as_array)
                                .cloned()
                                .unwrap_or_default();
                            if index < all.len() {
                                all.remove(index);
                            }
                            let edit = Edit::Set(node_id.clone(), "inputAssets", json!(all));
                            this.act("", vec![edit], cx);
                        })),
                )
            })
            .collect();
        let takes = (node.take_count() > 1).then(|| {
            let count = node.take_count();
            let now = node
                .number("activeTakeIndex")
                .map_or(count - 1, |i| i as usize);
            let (back, next) = (id.clone(), id.clone());
            div()
                .flex()
                .items_center()
                .text_xs()
                .child(
                    Button::new("take-back")
                        .ghost()
                        .xsmall()
                        .label("‹")
                        .on_click(cx.listener(move |this, _, _, cx| this.show_take(&back, -1, cx))),
                )
                .child(tf("Take {}/{}", &[&(now + 1), &count]))
                .child(
                    Button::new("take-next")
                        .ghost()
                        .xsmall()
                        .label("›")
                        .on_click(cx.listener(move |this, _, _, cx| this.show_take(&next, 1, cx))),
                )
        });
        let upload = id.clone();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(
                theme::pill("upload", "upload", "Upload")
                    .small()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.upload_reference(upload.clone(), cx);
                    })),
            )
            .child(
                theme::tool("mention", "at-sign", "Mention a node or file")
                    .small()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle(Menu::Mention, cx);
                        this.load_library(cx);
                    })),
            )
            .children(linked)
            .children(attached)
            .child(div().flex_1())
            .children(takes)
    }

    fn controls(&self, node: &Node, id: String, cx: &mut Context<Self>) -> Div {
        let model = self.model_of(node);
        let model_label = model.map_or_else(|| t("Select model").to_owned(), |m| m.label());
        let mode = node.text("mode");
        let mode_label = modes(&node.kind)
            .iter()
            .find(|m| m.0 == mode)
            .map_or("Auto mode", |m| m.1)
            .to_owned();
        let specs = self.selected_specs();
        let spec_label: Vec<String> = [
            (!specs.ratios.is_empty()).then(|| {
                match node.text("aspectRatio") {
                    "" => "Ratio",
                    ratio => ratio,
                }
                .to_owned()
            }),
            (!specs.resolutions.is_empty()).then(|| {
                match node.text("resolution") {
                    "" => "Size",
                    size => size,
                }
                .to_owned()
            }),
            node.number("duration")
                .filter(|_| !specs.durations.is_empty())
                .map(|d| format!("{d}s")),
            node.number("batchCount")
                .filter(|&n| n > 1.)
                .map(|n| format!("×{n}")),
        ]
        .into_iter()
        .flatten()
        .collect();
        let voices = model.map(|m| m.voices()).unwrap_or_default();
        let voice = match node.text("voiceId") {
            "" => t("Default voice").to_owned(),
            voice => model.map_or_else(|| voice.to_owned(), |m| m.voice_name(voice)),
        };
        let running = self.jobs.contains_key(&node.id);
        let generate = if running {
            let id = id.clone();
            theme::pill("generate", "square", "Stop")
                .on_click(cx.listener(move |this, _, _, cx| this.cancel(&id, cx)))
        } else {
            // A run can spend money, so it needs a model the user can see.
            theme::pill("generate", "zap", "Generate")
                .primary()
                .disabled(model.is_none())
                .on_click(cx.listener(move |this, _, _, cx| this.run(id.clone(), cx)))
        };
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                select("model", model_label, self.menu == Some(Menu::Model))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle(Menu::Model, cx))),
            )
            .children((!modes(&node.kind).is_empty()).then(|| {
                select("mode", mode_label, self.menu == Some(Menu::Mode))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle(Menu::Mode, cx)))
            }))
            .children(
                (model.is_some() && matches!(node.kind.as_str(), "image" | "video")).then(|| {
                    let label = if spec_label.is_empty() {
                        t("Output").to_owned()
                    } else {
                        spec_label.join(" · ")
                    };
                    select("spec", label, self.menu == Some(Menu::Spec))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle(Menu::Spec, cx)))
                }),
            )
            .children((!voices.is_empty()).then(|| {
                select("voice", voice, self.menu == Some(Menu::Voice))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle(Menu::Voice, cx)))
            }))
            .child(div().flex_1())
            .child(generate)
    }

    /// Sets one field of the selected node, or clears it with `Value::Null`.
    fn set(&mut self, key: &'static str, value: Value, cx: &mut Context<Self>) {
        if let Some(id) = self.selected.clone() {
            self.act("", vec![Edit::Set(id, key, value)], cx);
        }
    }

    /// The list opened by one of the dock's selectors.
    fn dock_menu(&self, node: &Node, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rows: Vec<AnyElement> = match self.menu? {
            Menu::Model => {
                let rows: Vec<_> = self
                    .models
                    .iter()
                    .filter(|m| m.modality == ports::modality(&node.kind))
                    .enumerate()
                    .map(|(index, model)| {
                        let on = model.id == node.text("model")
                            && model.provider_id == node.text("providerId");
                        let (id, provider) = (model.id.clone(), model.provider_id.clone());
                        option(
                            ("model-option", index),
                            format!("{}  ·  {}", model.label(), model.provider_id),
                            on,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let Some(node) = this.selected.clone() else {
                                return;
                            };
                            this.menu = None;
                            this.act(
                                "",
                                vec![
                                    Edit::Set(node.clone(), "model", json!(id)),
                                    Edit::Set(node, "providerId", json!(provider)),
                                ],
                                cx,
                            );
                        }))
                        .into_any_element()
                    })
                    .collect();
                if rows.is_empty() {
                    vec![
                        div()
                            .p_3()
                            .text_sm()
                            .child(t(
                                "No models for this node. Add a provider key in Settings.",
                            ))
                            .into_any_element(),
                    ]
                } else {
                    rows
                }
            }
            Menu::Mode => {
                let supported = self
                    .model_of(node)
                    .map(|m| m.supported_modes.clone())
                    .unwrap_or_default();
                std::iter::once(("", "Auto mode"))
                    .chain(modes(&node.kind).iter().copied())
                    .filter(|(mode, _)| {
                        mode.is_empty()
                            || supported.is_empty()
                            || supported.iter().any(|s| s == mode)
                    })
                    .enumerate()
                    .map(|(index, (mode, label))| {
                        option(
                            ("mode-option", index),
                            label.to_owned(),
                            node.text("mode") == mode,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.menu = None;
                            let value = if mode.is_empty() {
                                Value::Null
                            } else {
                                json!(mode)
                            };
                            this.set("mode", value, cx);
                        }))
                        .into_any_element()
                    })
                    .collect()
            }
            Menu::Spec => self.spec_rows(node, cx),
            Menu::Voice => {
                let model = self.model_of(node)?;
                model
                    .voices()
                    .into_iter()
                    .enumerate()
                    .map(|(index, voice)| {
                        let on = node.text("voiceId") == voice;
                        option(("voice-option", index), model.voice_name(&voice), on)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.menu = None;
                                this.set("voiceId", json!(voice), cx);
                            }))
                            .into_any_element()
                    })
                    .collect()
            }
            Menu::Preset(category) => {
                let chosen = node.preset_ids(category);
                self.materials
                    .iter()
                    .filter(|m| m.category == category)
                    .enumerate()
                    .map(|(index, material)| {
                        let id = material.id.clone();
                        option(
                            ("preset-option", index),
                            material.label().to_owned(),
                            chosen.contains(&material.id),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_preset(category, &id, cx);
                        }))
                        .into_any_element()
                    })
                    .collect()
            }
            Menu::Mention => {
                let nodes = self
                    .view
                    .nodes
                    .iter()
                    .filter(|other| other.id != node.id)
                    .enumerate()
                    .map(|(index, other)| {
                        let id = other.id.clone();
                        option(
                            ("mention-node", index),
                            other.text("label").to_owned(),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.mention_node(&id, cx);
                        }))
                        .into_any_element()
                    });
                let files = self.library.iter().enumerate().map(|(index, asset)| {
                    let label = format!("{}  ·  {}", asset.name, asset.kind);
                    option(("mention-asset", index), label, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.mention_asset(index, cx);
                        }))
                        .into_any_element()
                });
                let rows: Vec<AnyElement> = nodes.chain(files).collect();
                if rows.is_empty() {
                    vec![
                        div()
                            .p_3()
                            .text_sm()
                            .child(t("Nothing to mention yet."))
                            .into_any_element(),
                    ]
                } else {
                    rows
                }
            }
            Menu::Add | Menu::Nodes | Menu::Library | Menu::Help => return None,
        };
        Some(
            theme::panel()
                .id("dock-menu")
                .occlude()
                .absolute()
                .left_3()
                .bottom(px(52.))
                .w(px(380.))
                .max_h(px(230.))
                .overflow_y_scroll()
                .border_color(rgb(BORDER_STRONG))
                .p_1()
                .v_flex()
                .children(rows)
                .into_any_element(),
        )
    }

    fn spec_rows(&self, node: &Node, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let specs = self.selected_specs();
        let mut rows = Vec::new();
        let mut group = |title: &'static str,
                         key: &'static str,
                         options: Vec<(String, Value)>,
                         current: Option<&Value>,
                         cx: &mut Context<Self>| {
            if options.is_empty() {
                return;
            }
            let chips: Vec<_> = options
                .into_iter()
                .enumerate()
                .map(|(index, (label, value))| {
                    let on = current.is_some_and(|c| {
                        c == &value || c.as_f64() == value.as_f64() && value.is_number()
                    });
                    theme::chip((key, index), label, on).on_click(
                        cx.listener(move |this, _, _, cx| this.set(key, value.clone(), cx)),
                    )
                })
                .collect();
            rows.push(
                div()
                    .px_2()
                    .py_1()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(crate::ui::theme::shared(title)),
                    )
                    .child(div().flex().flex_wrap().gap_1().children(chips))
                    .into_any_element(),
            );
        };
        let text =
            |values: Vec<String>| values.into_iter().map(|v| (v.clone(), json!(v))).collect();
        group(
            "Aspect ratio",
            "aspectRatio",
            text(specs.ratios),
            node.data.get("aspectRatio"),
            cx,
        );
        group(
            "Resolution",
            "resolution",
            text(specs.resolutions),
            node.data.get("resolution"),
            cx,
        );
        group(
            "Duration",
            "duration",
            specs
                .durations
                .iter()
                .map(|&d| (format!("{d}s"), json!(d)))
                .collect(),
            node.data.get("duration"),
            cx,
        );
        group(
            "Variations",
            "batchCount",
            (1..=4).map(|n| (n.to_string(), json!(n))).collect(),
            node.data.get("batchCount"),
            cx,
        );
        if node.kind == "video" {
            group(
                "Sound",
                "generateAudio",
                vec![
                    (t("Off").into(), json!(false)),
                    (t("On").into(), json!(true)),
                ],
                node.data.get("generateAudio"),
                cx,
            );
        }
        rows
    }
}
