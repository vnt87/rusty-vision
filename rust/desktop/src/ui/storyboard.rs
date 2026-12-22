//! The storyboard of a script node: its shots, and every file on the canvas.

use crate::ui::theme::rgb;
use rustyvision::i18n::{t, tf};
use std::path::PathBuf;

use gpui_kit::component::button::*;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::model::{Canvas, Node};
use serde_json::{Value, json};

use super::posters;
use super::theme::{self, ACTIVE, BG, BORDER, CARD, FAINT, MUTED};

/// The shot fields a person edits, with their labels.
const FIELDS: [(&str, &str); 7] = [
    ("title", "Title"),
    ("scene", "Scene"),
    ("camera", "Camera"),
    ("visualPrompt", "Picture prompt"),
    ("motionPrompt", "Motion prompt"),
    ("dialogue", "Dialogue"),
    ("durationSec", "Seconds"),
];

pub enum Event {
    /// The script node's shots were edited.
    Shots(Vec<Value>),
    CreateNodes,
    Characters,
    /// Show this node on the canvas.
    Locate(String),
    Close,
}

pub struct Storyboard {
    root: PathBuf,
    canvas: Canvas,
    /// The script or director node whose shots are listed.
    node: Option<String>,
    shots: Vec<Value>,
    selected: usize,
    media: bool,
    fields: Vec<Entity<TextareaState>>,
    status: SharedString,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Event> for Storyboard {}

fn text_of(shot: &Value, key: &str) -> String {
    match &shot[key] {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

impl Storyboard {
    pub fn new(
        root: PathBuf,
        canvas: Canvas,
        node: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let fields: Vec<_> = FIELDS
            .iter()
            .map(|_| cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 4)))
            .collect();
        let subscriptions = fields
            .iter()
            .enumerate()
            .map(|(index, field)| {
                cx.subscribe(field, move |this: &mut Self, field, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        let value = field.read(cx).value().to_string();
                        this.edit(index, value, cx);
                    }
                })
            })
            .collect();
        let media = node.is_none();
        let mut this = Self {
            root,
            canvas,
            node,
            shots: Vec::new(),
            selected: 0,
            media,
            fields,
            status: "".into(),
            _subscriptions: subscriptions,
        };
        this.shots = this.stored_shots();
        this.show(0, window, cx);
        this
    }

    fn stored_shots(&self) -> Vec<Value> {
        let node = self.node.as_ref().and_then(|id| self.find(id));
        node.and_then(|n| n.data.get("scriptShots")?.as_array().cloned())
            .unwrap_or_default()
    }

    fn find(&self, id: &str) -> Option<&Node> {
        self.canvas.nodes.iter().find(|n| n.id == id)
    }

    /// Takes in a newer canvas, such as one a run has just written.
    pub fn sync(
        &mut self,
        canvas: &Canvas,
        status: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if &self.status != status {
            self.status = status.clone();
            cx.notify();
        }
        if &self.canvas == canvas {
            return;
        }
        self.canvas = canvas.clone();
        let shots = self.stored_shots();
        if shots != self.shots {
            self.shots = shots;
            self.show(self.selected, window, cx);
        }
        cx.notify();
    }

    fn show(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = index.min(self.shots.len().saturating_sub(1));
        let shot = self.shots.get(self.selected).cloned().unwrap_or_default();
        for (field, (key, _)) in self.fields.iter().zip(FIELDS) {
            let value = text_of(&shot, key);
            if field.read(cx).value() != value.as_str() {
                field.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
        cx.notify();
    }

    fn edit(&mut self, index: usize, value: String, cx: &mut Context<Self>) {
        let key = FIELDS[index].0;
        let Some(shot) = self.shots.get_mut(self.selected) else {
            return;
        };
        if text_of(shot, key) == value {
            return;
        }
        if key == "durationSec" {
            // Keep the last number while the field is being retyped.
            let Ok(seconds) = value.trim().parse::<f64>() else {
                return;
            };
            shot[key] = json!(seconds);
        } else {
            shot[key] = json!(value);
        }
        cx.emit(Event::Shots(self.shots.clone()));
        cx.notify();
    }

    /// Renumbers and saves after the list changed.
    fn changed(&mut self, selected: usize, window: &mut Window, cx: &mut Context<Self>) {
        for (index, shot) in self.shots.iter_mut().enumerate() {
            shot["index"] = json!(index + 1);
        }
        cx.emit(Event::Shots(self.shots.clone()));
        self.show(selected, window, cx);
    }

    fn add_shot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let number = self.shots.len() + 1;
        self.shots.push(json!({
            "id": rustyvision::edits::new_id("shot"),
            "title": tf("Shot {}", &[&number]),
            "scene": "",
            "visualPrompt": "",
            "dialogue": "",
            "durationSec": 5,
        }));
        self.changed(number - 1, window, cx);
    }

    fn move_shot(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let to = self.selected.saturating_add_signed(step);
        if to < self.shots.len() && to != self.selected {
            self.shots.swap(self.selected, to);
            self.changed(to, window, cx);
        }
    }

    fn remove_shot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected < self.shots.len() {
            self.shots.remove(self.selected);
            self.changed(self.selected, window, cx);
        }
    }

    /// The picture that stands for a node: its image, or a frame of its video.
    fn picture(&self, node: &Node, cx: &mut Context<Self>) -> Option<AnyElement> {
        let path = self.root.join(node.output()?);
        let picture = match node.kind.as_str() {
            "image" => img(path),
            "video" | "editor" => img(posters::poster(&path, cx)?),
            _ => return None,
        };
        Some(
            picture
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
        )
    }

    fn thumbnail(&self, node: Option<&Node>, cx: &mut Context<Self>) -> Div {
        let picture = node.and_then(|n| self.picture(n, cx)).unwrap_or_else(|| {
            theme::icon("image")
                .text_color(rgb(FAINT))
                .into_any_element()
        });
        div()
            .w(px(96.))
            .h(px(54.))
            .flex_none()
            .rounded(px(6.))
            .overflow_hidden()
            .bg(rgb(BG))
            .flex()
            .items_center()
            .justify_center()
            .child(picture)
    }

    fn shot_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows: Vec<_> = self
            .shots
            .iter()
            .enumerate()
            .map(|(index, shot)| {
                let linked = |key: &str| shot[key].as_str().and_then(|id| self.find(id));
                let node = linked("videoNodeId")
                    .filter(|n| n.output().is_some())
                    .or_else(|| linked("imageNodeId"));
                let thumbnail = self.thumbnail(node, cx);
                let title = format!(
                    "{}. {}  ·  {}s",
                    index + 1,
                    text_of(shot, "title"),
                    text_of(shot, "durationSec")
                );
                div()
                    .id(("shot", index))
                    .flex()
                    .gap_3()
                    .p_2()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(if index == self.selected { ACTIVE } else { CARD }))
                    .cursor_pointer()
                    .child(thumbnail)
                    .child(
                        div()
                            .min_w_0()
                            .v_flex()
                            .child(crate::ui::theme::shared(title))
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .text_color(rgb(MUTED))
                                    .child(text_of(shot, "scene")),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show(index, window, cx);
                    }))
            })
            .collect();
        div()
            .id("shots")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .v_flex()
            .gap_2()
            .children(rows)
            .children(self.shots.is_empty().then(|| {
                div().p_6().text_color(rgb(MUTED)).child(t(
                    "No shots yet. Generate the script node to write them, or add one by hand.",
                ))
            }))
    }

    fn inspector(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let shot = self.shots.get(self.selected)?;
        let locate: Vec<_> = [
            ("imageNodeId", "Show picture node"),
            ("videoNodeId", "Show clip node"),
        ]
        .into_iter()
        .filter_map(|(key, label)| {
            let id = shot[key].as_str()?.to_owned();
            self.find(&id)?;
            Some(
                theme::pill(key, "link", label)
                    .xsmall()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(Event::Locate(id.clone()));
                    })),
            )
        })
        .collect();
        let fields: Vec<_> = self
            .fields
            .iter()
            .zip(FIELDS)
            .map(|(field, (_, label))| {
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(crate::ui::theme::shared(label)),
                    )
                    .child(Textarea::new(field))
            })
            .collect();
        let buttons = div()
            .flex()
            .gap_2()
            .child(
                theme::tool("shot-up", "arrow-up", "Move earlier")
                    .on_click(cx.listener(|this, _, window, cx| this.move_shot(-1, window, cx))),
            )
            .child(
                theme::tool("shot-down", "arrow-down", "Move later")
                    .on_click(cx.listener(|this, _, window, cx| this.move_shot(1, window, cx))),
            )
            .child(
                theme::tool("shot-delete", "trash", "Delete shot")
                    .on_click(cx.listener(|this, _, window, cx| this.remove_shot(window, cx))),
            );
        Some(
            div()
                .id("shot-fields")
                .w(px(420.))
                .flex_none()
                .h_full()
                .overflow_y_scroll()
                .v_flex()
                .gap_3()
                .pr_2()
                .children(fields)
                .child(div().flex().flex_wrap().gap_2().children(locate))
                .child(buttons),
        )
    }

    fn media_grid(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let cards: Vec<_> = self
            .canvas
            .nodes
            .iter()
            .filter(|n| n.output().is_some())
            .enumerate()
            .map(|(index, node)| {
                let id = node.id.clone();
                let path = node.output().map(|p| self.root.join(p));
                let picture = self.picture(node, cx).unwrap_or_else(|| {
                    theme::icon("audio-lines")
                        .text_color(rgb(FAINT))
                        .into_any_element()
                });
                let open = Button::new(("open", index))
                    .label(t("Open"))
                    .xsmall()
                    .on_click(move |_, _, cx| {
                        if let Some(path) = &path {
                            cx.open_with_system(path);
                        }
                    });
                let show = Button::new(("locate", index))
                    .label(t("Show on canvas"))
                    .xsmall()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(Event::Locate(id.clone()));
                    }));
                div()
                    .w(px(240.))
                    .v_flex()
                    .gap_1()
                    .p_2()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(CARD))
                    .child(
                        div()
                            .h(px(135.))
                            .rounded(px(6.))
                            .overflow_hidden()
                            .bg(rgb(BG))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(picture),
                    )
                    .child(div().truncate().child(node.text("label").to_owned()))
                    .child(div().flex().gap_1().child(open).child(show))
            })
            .collect();
        let empty = cards.is_empty();
        div()
            .id("media")
            .size_full()
            .overflow_y_scroll()
            .child(div().flex().flex_wrap().gap_3().children(cards))
            .children(empty.then(|| {
                div()
                    .p_6()
                    .text_color(rgb(MUTED))
                    .child(t("No files on this canvas yet."))
            }))
    }
}

impl Render for Storyboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = |id: &'static str, label: &'static str, media: bool, cx: &mut Context<Self>| {
            theme::chip(id, label, self.media == media).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.media = media;
                    cx.notify();
                },
            ))
        };
        let shots_tab = tab("tab-shots", "Shots", false, cx);
        let media_tab = tab("tab-media", "Media", true, cx);
        let shot_actions = (!self.media && self.node.is_some()).then(|| {
            div()
                .flex()
                .gap_2()
                .child(
                    theme::pill("add-shot", "plus", "Add shot")
                        .on_click(cx.listener(|this, _, window, cx| this.add_shot(window, cx))),
                )
                .child(
                    theme::pill("characters", "users", "Extract characters")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Characters))),
                )
                .child(
                    theme::pill("create-nodes", "plus", "Create nodes")
                        .disabled(self.shots.is_empty())
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::CreateNodes))),
                )
        });
        let body = if self.media {
            self.media_grid(cx).into_any_element()
        } else {
            div()
                .size_full()
                .flex()
                .gap_3()
                .child(self.shot_list(cx))
                .children(self.inspector(cx))
                .into_any_element()
        };
        div()
            .size_full()
            .v_flex()
            .gap_3()
            .p_4()
            .bg(rgb(BG))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        theme::tool("board-back", "arrow-left", "Back to canvas")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Close))),
                    )
                    .child(div().text_lg().font_bold().child(t("Storyboard")))
                    .child(shots_tab)
                    .child(media_tab)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .text_color(rgb(MUTED))
                            .child(self.status.clone()),
                    )
                    .children(shot_actions),
            )
            .child(div().flex_1().min_h_0().child(body))
    }
}
