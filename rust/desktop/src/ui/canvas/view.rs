//! Drawing the canvas: bars, rail, nodes, edges and the floating controls.

use crate::ui::theme::rgb;
use rustyvision::i18n::{t, tf};
use rustyvision::prefs;
use std::collections::HashMap;
use std::{cell::Cell, rc::Rc};

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::{
    edits,
    model::{Node, Position},
    ports,
};

use super::{CanvasChange, CanvasScreen, Drag, Event, Menu, NODE_HEIGHT, NODE_WIDTH, WHOLE};
use crate::ui::posters;
use crate::ui::theme::{
    self, ACTIVE, BG, BORDER, BORDER_STRONG, CARD, FAINT, GREEN, MUTED, PANEL, RAISED, RED, TEXT,
};

fn kind_icon(kind: &str) -> &'static str {
    match kind {
        "text" => "file-text",
        "script" | "director" => "list",
        "image" => "image",
        "video" => "film",
        "audio" => "audio-lines",
        _ => "layout-template",
    }
}

/// A floating strip of controls that does not let clicks reach the canvas.
fn floating() -> Div {
    theme::panel().occlude().flex().items_center().gap_1().p_1()
}

/// The help menu: an icon, the keys or gestures, and what they do.
const SHORTCUTS: [(&str, &[&str], &str); 8] = [
    ("hand", &["Drag"], "Pan the canvas"),
    ("mouse", &["Scroll"], "Zoom"),
    ("circle-plus", &["Drag +"], "Connect nodes"),
    ("undo-2", &["Ctrl", "Z"], "Undo"),
    ("redo-2", &["Ctrl", "Y"], "Redo"),
    ("copy", &["Ctrl", "D"], "Duplicate"),
    ("trash-2", &["Delete"], "Remove"),
    ("x", &["Esc"], "Clear the selection"),
];

impl CanvasScreen {
    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tabs: Vec<_> = self
            .canvases
            .iter()
            .enumerate()
            .map(|(index, canvas)| {
                let id = canvas.id.clone();
                theme::chip(
                    ("canvas", index),
                    canvas.label(),
                    canvas.id == self.canvas_id,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.open_canvas(id.clone(), cx)))
            })
            .collect();
        let (dot, sync) = if !self.loaded {
            (MUTED, "Loading")
        } else if self.saving || !self.pending.is_empty() {
            (MUTED, "Saving")
        } else {
            (GREEN, "Saved")
        };
        let busy = self.jobs.contains_key(WHOLE);
        div()
            .flex()
            .items_center()
            .gap_2()
            .h(px(48.))
            .px_3()
            .flex_none()
            .child(
                theme::tool("home", "house", "All projects").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.save_now();
                        cx.emit(Event::Close);
                    },
                )),
            )
            .child(
                div()
                    .font_bold()
                    .max_w(px(220.))
                    .truncate()
                    .child(self.project.name.clone()),
            )
            .child(div().w(px(1.)).h(px(18.)).bg(rgb(BORDER_STRONG)))
            .child(
                div()
                    .id("canvas-tabs")
                    .flex()
                    .gap_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .children(tabs),
            )
            .child(
                theme::tool("new-canvas", "plus", "New canvas").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.change_canvas(CanvasChange::New, cx);
                    },
                )),
            )
            .child(
                theme::tool("copy-canvas", "copy", "Duplicate canvas").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.change_canvas(CanvasChange::Duplicate, cx);
                    },
                )),
            )
            .children((self.canvases.len() > 1).then(|| {
                theme::tool("drop-canvas", "trash", "Delete canvas").on_click(cx.listener(
                    |_, _, window, cx| {
                        let answer = window.prompt(
                            PromptLevel::Warning,
                            "Delete this canvas?",
                            Some("Its nodes and connections are removed."),
                            &["Delete", "Cancel"],
                            cx,
                        );
                        cx.spawn(async move |this, cx| {
                            if let Ok(0) = answer.await {
                                this.update(cx, |this, cx| {
                                    this.change_canvas(CanvasChange::Delete, cx);
                                })
                                .ok();
                            }
                        })
                        .detach();
                    },
                ))
            }))
            .child(div().flex_1())
            .child(
                theme::tool("undo", "undo-2", "Undo (Ctrl+Z)")
                    .disabled(self.undo.is_empty())
                    .on_click(cx.listener(|this, _, window, cx| this.travel(true, window, cx))),
            )
            .child(
                theme::tool("redo", "redo-2", "Redo (Ctrl+Y)")
                    .disabled(self.redo.is_empty())
                    .on_click(cx.listener(|this, _, window, cx| this.travel(false, window, cx))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(div().size(px(7.)).rounded_full().bg(rgb(dot)))
                    .child(theme::shared(sync)),
            )
            .child(
                theme::pill(
                    "film",
                    "clapperboard",
                    if busy { "Working…" } else { "Export film" },
                )
                .primary()
                .disabled(busy || !self.loaded)
                .on_click(cx.listener(|this, _, _, cx| this.export_film(cx))),
            )
            .child(
                theme::tool("share", "download", "Export project")
                    .on_click(cx.listener(|this, _, _, cx| this.export_project(cx))),
            )
            .child(
                theme::tool("agent", "bot", "Agent")
                    .selected(self.show_agent)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_agent = !this.show_agent;
                        cx.notify();
                    })),
            )
    }

    fn rail(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let item = |id: &'static str, icon: &str, label: &'static str, on: bool| {
            div()
                .id(id)
                .w(px(52.))
                .py_2()
                .v_flex()
                .items_center()
                .gap_1()
                .rounded(px(8.))
                .cursor_pointer()
                .bg(if on { rgb(ACTIVE) } else { rgba(0) })
                .hover(|style| style.bg(rgb(RAISED)))
                .child(theme::icon(icon))
                .child(
                    div()
                        .text_size(px(10.))
                        .child(crate::ui::theme::shared(label)),
                )
        };
        div()
            .w(px(60.))
            .flex_none()
            .v_flex()
            .items_center()
            .gap_1()
            .child(
                item(
                    "rail-add",
                    "square-plus",
                    "Add node",
                    self.menu == Some(Menu::Add),
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle(Menu::Add, cx))),
            )
            .child(
                item(
                    "rail-nodes",
                    "list",
                    "Nodes",
                    self.menu == Some(Menu::Nodes),
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle(Menu::Nodes, cx))),
            )
            .child(
                item(
                    "rail-library",
                    "images",
                    "Library",
                    self.menu == Some(Menu::Library),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle(Menu::Library, cx);
                    this.load_library(cx);
                })),
            )
            .child(
                item("rail-board", "layout-grid", "Storyboard", false)
                    .on_click(cx.listener(|this, _, window, cx| this.open_board(None, window, cx))),
            )
            .child(
                item("rail-editor", "clapperboard", "Editor", false).on_click(
                    cx.listener(|this, _, window, cx| this.open_editor(None, window, cx)),
                ),
            )
            .child(
                item("rail-stage", "box", "3D scene", false).on_click(
                    cx.listener(|this, _, window, cx| this.open_director(None, window, cx)),
                ),
            )
            .child(
                item("rail-fit", "maximize", "Fit", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.fit();
                        cx.notify();
                    },
                )),
            )
            .child(div().flex_1())
            .child(
                item("rail-settings", "settings", "Settings", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.save_now();
                        cx.emit(Event::Settings);
                    },
                )),
            )
            .child(
                item("rail-help", "info", "Keys", self.menu == Some(Menu::Help))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle(Menu::Help, cx))),
            )
    }

    pub(super) fn toggle(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.menu = (self.menu != Some(menu)).then_some(menu);
        cx.notify();
    }

    /// The panel opened from the rail.
    fn rail_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = |id: ElementId, icon: &str, label: String| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .rounded(px(8.))
                .cursor_pointer()
                .text_sm()
                .hover(|style| style.bg(rgb(ACTIVE)))
                .child(theme::icon(icon))
                .child(div().truncate().child(crate::ui::theme::shared(label)))
        };
        let rows: Vec<AnyElement> = match self.menu? {
            Menu::Add => ports::KINDS
                .iter()
                .enumerate()
                .map(|(index, &kind)| {
                    let label = ["Text", "Image", "Video", "Audio", "Script"][index];
                    row(("add", index).into(), kind_icon(kind), label.to_owned())
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.add(kind, window, cx)),
                        )
                        .into_any_element()
                })
                .collect(),
            Menu::Nodes => std::iter::once(
                row("list-all".into(), "check", t("Select all").to_owned())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.menu = None;
                        let all = this.view.nodes.iter().map(|n| n.id.clone()).collect();
                        this.select_all_of(all, window, cx);
                    }))
                    .into_any_element(),
            )
            .chain(self.view.nodes.iter().enumerate().map(|(index, node)| {
                let id = node.id.clone();
                let label = match node.text("prompt") {
                    "" => node.text("label").to_owned(),
                    prompt => format!("{} · {prompt}", node.text("label")),
                };
                let at = node.position;
                row(("list", index).into(), kind_icon(&node.kind), label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        // Bring the node to the middle.
                        let size = this.bounds.get().size;
                        this.pan = (
                            f32::from(size.width) / 2.
                                - (at.x as f32 + NODE_WIDTH / 2.) * this.zoom,
                            f32::from(size.height) / 3.
                                - (at.y as f32 + NODE_HEIGHT / 2.) * this.zoom,
                        );
                        this.select(Some(id.clone()), window, cx);
                    }))
                    .into_any_element()
            }))
            .collect(),
            Menu::Library => {
                let rows: Vec<_> = self
                    .library
                    .iter()
                    .enumerate()
                    .map(|(index, asset)| {
                        row(
                            ("asset", index).into(),
                            kind_icon(&asset.kind),
                            asset.name.clone(),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.use_asset(index, window, cx);
                        }))
                        .into_any_element()
                    })
                    .collect();
                if rows.is_empty() {
                    vec![
                        div()
                            .p_3()
                            .text_sm()
                            .child(t("No files in this project yet."))
                            .into_any_element(),
                    ]
                } else {
                    rows
                }
            }
            Menu::Help => SHORTCUTS
                .iter()
                .map(|(icon, keys, what)| {
                    let caps = keys.iter().map(|key| {
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .px_1p5()
                            .rounded(px(5.))
                            .border_1()
                            .border_b_2()
                            .border_color(rgb(theme::BORDER))
                            .bg(rgb(theme::RAISED))
                            .text_xs()
                            .child(t(key))
                    });
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_2()
                        .py_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_sm()
                                .child(theme::icon(icon).xsmall())
                                .child(t(what)),
                        )
                        .child(div().flex().flex_none().gap_1().children(caps))
                        .into_any_element()
                })
                .collect(),
            _ => return None,
        };
        Some(
            theme::panel()
                .id("rail-menu")
                .occlude()
                .absolute()
                .left_2()
                .top_2()
                .w(px(300.))
                .max_h(px(420.))
                .overflow_y_scroll()
                .p_1()
                .v_flex()
                .children(rows)
                .into_any_element(),
        )
    }

    fn render_node(&self, index: usize, node: &Node, cx: &mut Context<Self>) -> AnyElement {
        let zoom = self.zoom;
        let id = node.id.clone();
        let selected = self.is_selected(&id);
        let status = match self.jobs.get(&id) {
            Some(job) if job.progress > 0. => format!("{} {:.0}%", job.status, job.progress),
            Some(job) => job.status.clone(),
            None => match node.text("status") {
                "idle" | "" | "completed" => String::new(),
                other => other.to_owned(),
            },
        };
        let error = node.text("error").to_owned();
        let failed = node.text("status") == "error" || node.text("status") == "failed";
        let placeholder = |name: &str| {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    theme::icon(name)
                        .size(px(36. * zoom))
                        .text_color(rgb(FAINT)),
                )
        };
        let output = node
            .output()
            .or_else(|| {
                node.inputs()
                    .first()
                    .cloned()
                    .filter(|_| node.kind == "image")
            })
            .map(|relative| self.project.root_dir.join(relative));
        let poster = output
            .as_deref()
            .filter(|_| node.kind == "video" || node.kind == "editor")
            .and_then(|path| posters::poster(path, cx));
        let body = match output {
            Some(path) if node.kind == "image" => img(path)
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            Some(path) => {
                let play = Button::new(("play", index))
                    .icon(theme::icon("play"))
                    .label(t("Play"))
                    .on_click(move |_, _, cx| cx.open_with_system(&path));
                match poster {
                    Some(picture) => div()
                        .size_full()
                        .relative()
                        .child(img(picture).size_full().object_fit(ObjectFit::Contain))
                        .children(
                            (zoom > 0.6).then(|| div().absolute().bottom_2().left_2().child(play)),
                        )
                        .into_any_element(),
                    None => placeholder(kind_icon(&node.kind))
                        .v_flex()
                        .gap_2()
                        .child(play)
                        .into_any_element(),
                }
            }
            None => {
                let text = match node.text("outputText") {
                    "" => node.text("prompt"),
                    result => result,
                };
                if node.kind == "text" && !text.is_empty() {
                    div()
                        .size_full()
                        .p(px(16. * zoom))
                        .child(text.chars().take(600).collect::<String>())
                        .into_any_element()
                } else {
                    let ideas = self.quick_actions(index, node, cx);
                    placeholder(kind_icon(&node.kind))
                        .v_flex()
                        .gap(px(10. * zoom))
                        .children(ideas)
                        .into_any_element()
                }
            }
        };
        // Ports: the right one starts a connection, the left one finishes it.
        let port = |name: &'static str| {
            div()
                .id((name, index))
                .absolute()
                .top(px((NODE_HEIGHT / 2. - 11.) * zoom))
                .size(px(22. * zoom))
                .rounded_full()
                .bg(rgb(RAISED))
                .border_1()
                .border_color(rgb(BORDER_STRONG))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(rgb(ACTIVE)))
                .child(theme::icon("plus").size(px(12. * zoom)))
        };
        let (source_id, target_id, press_id) = (id.clone(), id.clone(), id.clone());
        let release_id = id.clone();
        let from = node.position;
        // The card and the ports are siblings, so the card's border is not
        // drawn over them.
        let card = div()
            .id(("node", index))
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(rgb(CARD))
            .border_1()
            .border_color(rgb(if selected {
                0xbdbdbd
            } else if failed {
                RED
            } else {
                BORDER
            }))
            .rounded(px(14. * zoom))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus, cx);
                    this.menu = None;
                    if this.connecting.is_some() {
                        this.finish_connection(&press_id, cx);
                        this.connecting = None;
                        this.select(Some(press_id.clone()), window, cx);
                        return;
                    }
                    if event.modifiers.control || event.modifiers.shift {
                        this.toggle_selected(&press_id, window, cx);
                        return;
                    }
                    // Pressing a node of a group keeps the group, to drag it.
                    if !this.is_selected(&press_id) {
                        this.select(Some(press_id.clone()), window, cx);
                    }
                    let moving = if this.is_selected(&press_id) && !this.also.is_empty() {
                        this.selection()
                            .into_iter()
                            .map(|n| (n.id, n.position))
                            .collect()
                    } else {
                        vec![(press_id.clone(), from)]
                    };
                    this.drag = Some(Drag::Nodes {
                        start: event.position,
                        from: moving,
                    });
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| this.finish_connection(&release_id, cx)),
            )
            .child(body)
            .children((failed && !error.is_empty()).then(|| {
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .p(px(8. * zoom))
                    .bg(rgba(0x000000d0))
                    .text_color(gpui_kit::rgb(RED))
                    .child(error.chars().take(160).collect::<String>())
            }));
        div()
            .absolute()
            .left(px(self.pan.0 + node.position.x as f32 * zoom))
            .top(px(self.pan.1 + node.position.y as f32 * zoom))
            .w(px(NODE_WIDTH * zoom))
            .h(px(NODE_HEIGHT * zoom))
            .text_size(px(13. * zoom))
            .child(
                div()
                    .absolute()
                    .top(px(-24. * zoom))
                    .left_0()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(theme::icon(kind_icon(&node.kind)).size(px(13. * zoom)))
                    .child(div().truncate().child(node.text("label").to_owned()))
                    .child(div().flex_1())
                    .child(div().text_color(rgb(MUTED)).child(status)),
            )
            .child(card)
            .child(port("in").left(px(-30. * zoom)).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.finish_connection(&target_id, cx);
                }),
            ))
            .child(port("out").right(px(-30. * zoom)).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.connecting = Some(source_id.clone());
                    this.status = t("Click another node to connect it.").into();
                    cx.notify();
                }),
            ))
            .into_any_element()
    }

    /// The ways to begin an empty image or video node.
    fn quick_actions(&self, index: usize, node: &Node, cx: &mut Context<Self>) -> Option<Div> {
        if matches!(node.kind.as_str(), "script" | "director") {
            let id = node.id.clone();
            let shots = node.data.get("scriptShots").and_then(|s| s.as_array());
            let titles = shots.into_iter().flatten().take(4).enumerate();
            let rows: Vec<_> = titles
                .map(|(number, shot)| {
                    let title = shot["title"].as_str().unwrap_or("");
                    div()
                        .truncate()
                        .max_w(px((NODE_WIDTH - 32.) * self.zoom))
                        .child(format!("{}. {title}", number + 1))
                })
                .collect();
            let open = div()
                .id(("open-board", index))
                .px(px(10. * self.zoom))
                .rounded(px(6. * self.zoom))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(ACTIVE)))
                .child(match shots.map_or(0, Vec::len) {
                    0 => t("Open storyboard").to_owned(),
                    count => tf("Open storyboard · {} shots", &[&count]),
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_board(Some(id.clone()), window, cx);
                    }),
                );
            return Some(
                div()
                    .v_flex()
                    .items_center()
                    .text_size(px(12. * self.zoom))
                    .text_color(rgb(MUTED))
                    .children(rows)
                    .child(open),
            );
        }
        if node.kind == "editor" {
            let id = node.id.clone();
            let open = div()
                .id(("open-editor", index))
                .px(px(10. * self.zoom))
                .rounded(px(6. * self.zoom))
                .cursor_pointer()
                .text_size(px(12. * self.zoom))
                .hover(|style| style.bg(rgb(ACTIVE)))
                .child(t("Open video editor"))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_editor(Some(id.clone()), window, cx);
                    }),
                );
            return Some(div().child(open));
        }
        if node.kind == "stage3d" {
            let id = node.id.clone();
            let open = div()
                .id(("open-stage", index))
                .px(px(10. * self.zoom))
                .rounded(px(6. * self.zoom))
                .cursor_pointer()
                .text_size(px(12. * self.zoom))
                .hover(|style| style.bg(rgb(ACTIVE)))
                .child(t("Open 3D director"))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_director(Some(id.clone()), window, cx);
                    }),
                );
            return Some(div().child(open));
        }
        let actions: &[(&str, &str, &'static str)] = match node.kind.as_str() {
            "image" => &[("image", "Image from a reference", "image-to-image")],
            "video" => &[
                ("film", "From first and last frames", "first-last-frame"),
                ("image", "From a first frame", "image-to-video"),
                ("sparkles", "From reference images", "reference-to-video"),
            ],
            _ => return None,
        };
        let zoom = self.zoom;
        let rows: Vec<_> = actions
            .iter()
            .enumerate()
            .map(|(row, &(icon, label, mode))| {
                let id = node.id.clone();
                div()
                    .id(("quick", index * 8 + row))
                    .flex()
                    .items_center()
                    .gap(px(6. * zoom))
                    .px(px(8. * zoom))
                    .rounded(px(6. * zoom))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(ACTIVE)))
                    .child(theme::icon(icon).size(px(12. * zoom)))
                    .child(crate::ui::theme::shared(label.to_owned()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.quick_start(&id, mode, window, cx);
                        }),
                    )
            })
            .collect();
        Some(
            div()
                .v_flex()
                .text_size(px(12. * zoom))
                .text_color(rgb(MUTED))
                .children(rows),
        )
    }

    fn render_edges(&self) -> impl IntoElement + use<> {
        let drawing = self.connecting.as_ref().and_then(|id| {
            let node = self.view.nodes.iter().find(|n| &n.id == id)?;
            let from = point(
                px(self.pan.0 + (node.position.x as f32 + NODE_WIDTH) * self.zoom),
                px(self.pan.1 + (node.position.y as f32 + NODE_HEIGHT / 2.) * self.zoom),
            );
            Some((from, self.cursor - self.bounds.get().origin))
        });
        let at: HashMap<&str, Position> = self
            .view
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), n.position))
            .collect();
        let (pan, zoom) = (self.pan, self.zoom);
        let selected = self.selected.clone().unwrap_or_default();
        let mut lines: Vec<_> = self
            .view
            .edges
            .iter()
            .filter_map(|edge| {
                let from = at.get(edge.source.as_str())?;
                let to = at.get(edge.target.as_str())?;
                let screen = |x: f32, y: f32| point(px(pan.0 + x * zoom), px(pan.1 + y * zoom));
                Some((
                    screen(from.x as f32 + NODE_WIDTH, from.y as f32 + NODE_HEIGHT / 2.),
                    screen(to.x as f32, to.y as f32 + NODE_HEIGHT / 2.),
                    edge.source == selected || edge.target == selected,
                ))
            })
            .collect();
        lines.extend(drawing.map(|(from, to)| (from, to, true)));
        let bounds = self.bounds.clone();
        canvas(
            move |area, _, _| bounds.set(area),
            move |area, (), window, _| {
                for (from, to, lit) in lines {
                    let (from, to) = (area.origin + from, area.origin + to);
                    let bend = point((to.x - from.x).abs() / 2. + px(30.), px(0.));
                    let mut path = PathBuilder::stroke(px(1.5));
                    path.move_to(from);
                    path.cubic_bezier_to(to, from + bend, to - bend);
                    if let Ok(path) = path.build() {
                        window.paint_path(path, rgb(if lit { 0x60a5fa } else { FAINT }));
                    }
                }
            },
        )
        .absolute()
        .size_full()
    }

    /// What can be done with several nodes at once.
    fn group_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        floating()
            .absolute()
            .top_2()
            .left_2()
            .px_3()
            .text_sm()
            .child(tf("{} selected", &[&(self.also.len() + 1)]))
            .child(
                theme::tool("group-run", "play", "Run selected")
                    .on_click(cx.listener(|this, _, _, cx| this.run_selected(cx))),
            )
            .child(
                theme::tool("group-copy", "copy", "Duplicate selected").on_click(
                    cx.listener(|this, _, window, cx| this.duplicate_selected(window, cx)),
                ),
            )
            .child(
                theme::tool("group-delete", "trash", "Delete selected")
                    .on_click(cx.listener(|this, _, window, cx| this.remove_selected(window, cx))),
            )
    }

    /// Run, duplicate and delete, floating above the selected node.
    fn node_toolbar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let node = self.selected_node()?;
        let id = node.id.clone();
        let running = self.jobs.contains_key(&id);
        let ready = self.model_of(node).is_some();
        let left = self.pan.0 + (node.position.x as f32 + NODE_WIDTH / 2.) * self.zoom - 70.;
        let top = self.pan.1 + node.position.y as f32 * self.zoom - 72.;
        let run = if running {
            theme::tool("node-stop", "square", "Stop")
                .on_click(cx.listener(move |this, _, _, cx| this.cancel(&id, cx)))
        } else {
            theme::tool("node-run", "play", "Generate")
                .disabled(!ready)
                .on_click(cx.listener(move |this, _, _, cx| this.run(id.clone(), cx)))
        };
        Some(
            floating()
                .absolute()
                .left(px(left.max(8.)))
                .top(px(top.max(8.)))
                .child(run)
                .child(
                    theme::tool("node-copy", "copy", "Duplicate (Ctrl+D)").on_click(
                        cx.listener(|this, _, window, cx| this.duplicate_selected(window, cx)),
                    ),
                )
                .child(
                    theme::tool("node-delete", "trash", "Delete (Del)").on_click(
                        cx.listener(|this, _, window, cx| this.remove_selected(window, cx)),
                    ),
                )
                .into_any_element(),
        )
    }

    fn bottom_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let runnable = self.runnable().len();
        let running = self.jobs.contains_key(WHOLE);
        let run_all = if running {
            theme::pill("stop-all", "square", "Stop")
                .on_click(cx.listener(|this, _, _, cx| this.cancel(WHOLE, cx)))
                .into_any_element()
        } else {
            theme::pill("run-all", "play", "Run all")
                .disabled(runnable == 0)
                .on_click(cx.listener(|this, _, _, cx| {
                    let ids = this.view.nodes.iter().map(|n| n.id.clone()).collect();
                    this.open_review(ids, cx);
                    cx.notify();
                }))
                .into_any_element()
        };
        floating()
            .absolute()
            .left_3()
            .bottom_3()
            .child(
                theme::tool("zoom-out", "zoom-out", "Zoom out")
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_center(1. / 1.2, cx))),
            )
            .child(
                div()
                    .w(px(44.))
                    .text_sm()
                    .text_center()
                    .child(format!("{:.0}%", self.zoom * 100.)),
            )
            .child(
                theme::tool("zoom-in", "zoom-in", "Zoom in")
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_center(1.2, cx))),
            )
            .child(
                theme::tool("arrange", "layout-grid", "Arrange nodes").on_click(cx.listener(
                    |this, _, _, cx| {
                        let step = (f64::from(NODE_WIDTH) + 90., f64::from(NODE_HEIGHT) + 70.);
                        let moves = edits::arrange(&this.view, step);
                        this.act("", moves, cx);
                        this.fit();
                        cx.notify();
                    },
                )),
            )
            .child(
                theme::tool("minimap", "map", "Minimap").on_click(cx.listener(|this, _, _, cx| {
                    let shown = prefs::get("minimap", "off") == "on";
                    if let Err(error) = prefs::set("minimap", if shown { "off" } else { "on" }) {
                        this.status = error.to_string().into();
                    }
                    cx.notify();
                })),
            )
            .child(run_all)
    }

    /// Every node in small, with the part now in view. A click goes there.
    fn minimap(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        const SIZE: (f32, f32) = (200., 130.);
        if prefs::get("minimap", "off") != "on" || self.view.nodes.is_empty() {
            return None;
        }
        let size = self.bounds.get().size;
        let seen = (
            -self.pan.0 / self.zoom,
            -self.pan.1 / self.zoom,
            f32::from(size.width) / self.zoom,
            f32::from(size.height) / self.zoom,
        );
        let boxes: Vec<(f32, f32)> = self
            .view
            .nodes
            .iter()
            .map(|n| (n.position.x as f32, n.position.y as f32))
            .collect();
        let mut low = (seen.0, seen.1);
        let mut high = (seen.0 + seen.2, seen.1 + seen.3);
        for &(x, y) in &boxes {
            low = (low.0.min(x), low.1.min(y));
            high = (high.0.max(x + NODE_WIDTH), high.1.max(y + NODE_HEIGHT));
        }
        let scale = (SIZE.0 / (high.0 - low.0)).min(SIZE.1 / (high.1 - low.1));
        let place = move |x: f32, y: f32, w: f32, h: f32| {
            div()
                .absolute()
                .left(px((x - low.0) * scale))
                .top(px((y - low.1) * scale))
                .w(px(w * scale))
                .h(px(h * scale))
                .rounded(px(2.))
        };
        let area = Rc::new(Cell::new(Bounds::default()));
        let measured = area.clone();
        Some(
            floating()
                .absolute()
                .left_3()
                .bottom(px(60.))
                .p_1()
                .child(
                    div()
                        .id("map")
                        .relative()
                        .w(px(SIZE.0))
                        .h(px(SIZE.1))
                        .overflow_hidden()
                        .cursor_pointer()
                        .child(
                            canvas(move |bounds, _, _| measured.set(bounds), |_, (), _, _| {})
                                .absolute()
                                .inset_0(),
                        )
                        .children(boxes.into_iter().map(|(x, y)| {
                            place(x, y, NODE_WIDTH, NODE_HEIGHT).bg(rgb(BORDER_STRONG))
                        }))
                        .child(
                            place(seen.0, seen.1, seen.2, seen.3)
                                .border_1()
                                .border_color(rgb(TEXT)),
                        )
                        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                            let at = event.position() - area.get().origin;
                            let x = low.0 + f32::from(at.x) / scale;
                            let y = low.1 + f32::from(at.y) / scale;
                            let size = this.bounds.get().size;
                            this.pan = (
                                f32::from(size.width) / 2. - x * this.zoom,
                                f32::from(size.height) / 2. - y * this.zoom,
                            );
                            cx.notify();
                        })),
                )
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
        )
    }
}

impl Render for CanvasScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((director, ..)) = &self.director {
            return director.clone().into_any_element();
        }
        if let Some((editor, ..)) = &self.editor {
            let status = self.status.clone();
            if editor.read(cx).status() != &status {
                editor.update(cx, |editor, cx| editor.set_status(status, cx));
            }
            return editor.clone().into_any_element();
        }
        if let Some((board, ..)) = &self.board {
            let (canvas, status) = (self.view.clone(), self.status.clone());
            board.update(cx, |board, cx| board.sync(&canvas, &status, window, cx));
            return board.clone().into_any_element();
        }
        if self.needs_fit {
            if f32::from(self.bounds.get().size.width) > 0. {
                self.needs_fit = false;
                self.fit();
            } else {
                // The size is known after the first paint.
                window.request_animation_frame();
            }
        }
        let nodes: Vec<_> = self
            .view
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| self.render_node(index, node, cx))
            .collect();
        let origin = self.bounds.get().origin;
        let lasso = match &self.drag {
            Some(Drag::Box { start }) => {
                let (from, to) = (*start - origin, self.cursor - origin);
                Some(
                    div()
                        .absolute()
                        .left(from.x.min(to.x))
                        .top(from.y.min(to.y))
                        .w((to.x - from.x).abs())
                        .h((to.y - from.y).abs())
                        .border_1()
                        .border_color(rgb(0x60a5fa))
                        .bg(rgba(0x60a5fa22)),
                )
            }
            _ => None,
        };
        let group = (!self.also.is_empty()).then(|| self.group_bar(cx));
        let dragging = self.drag.is_some() || group.is_some();
        let toolbar = (!dragging).then(|| self.node_toolbar(cx)).flatten();
        let dock = (!dragging).then(|| self.dock(cx)).flatten();
        let empty = (self.loaded && self.view.nodes.is_empty()).then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(MUTED))
                .child(t("An empty canvas. Choose Add node on the left to begin."))
        });
        let status = (!self.status.is_empty()).then(|| {
            floating()
                .absolute()
                .top_2()
                .right_2()
                .max_w(px(460.))
                .px_3()
                .py_1()
                .text_sm()
                .child(div().min_w_0().child(self.status.clone()))
                .child(
                    theme::tool("dismiss", "x", "Dismiss")
                        .xsmall()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.status = "".into();
                            cx.notify();
                        })),
                )
        });
        let surface = div()
            .id("surface")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(BORDER))
            .rounded(px(14.))
            .text_color(rgb(TEXT))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    this.connecting = None;
                    this.menu = None;
                    if event.modifiers.shift {
                        this.cursor = event.position;
                        this.drag = Some(Drag::Box {
                            start: event.position,
                        });
                        return;
                    }
                    this.drag = Some(Drag::Pan {
                        start: event.position,
                        from: this.pan,
                    });
                    this.select(None, window, cx);
                }),
            )
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::scroll))
            .child(self.render_edges())
            .children(nodes)
            .children(empty)
            .children(lasso)
            .children(group)
            .children(toolbar)
            .children(dock)
            .children(self.rail_menu(cx))
            .children(self.review_dialog(cx))
            .children(self.minimap(cx))
            .child(self.bottom_bar(cx))
            .children(status);
        div()
            .size_full()
            .v_flex()
            .bg(rgb(BG))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(self.top_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap_2()
                    .pb_2()
                    .pr_2()
                    .child(self.rail(cx))
                    .child(surface)
                    .children(self.show_agent.then(|| {
                        div()
                            .w(px(320.))
                            .flex_none()
                            .h_full()
                            .child(self.agent.clone())
                    })),
            )
            .into_any_element()
    }
}
