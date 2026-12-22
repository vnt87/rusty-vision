//! The 3D director: block a scene with mannequins, props and cameras, then
//! capture a frame or record a camera move for the canvas.

use crate::ui::theme::rgb;
use rustyvision::i18n::{t, tf};
use std::{
    f32::consts::{FRAC_PI_2, PI},
    path::PathBuf,
};

use std::{cell::Cell, rc::Rc};

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use rustyvision::{
    edits::new_id,
    scene,
    stage::{self, Actor, COLORS, Camera, LIGHTING, POSES, PROP_KINDS, Prop, Stage, View},
};

use super::theme::{self, ACTIVE, BG, BORDER, CARD, MUTED, TEXT};

const UNDO_LIMIT: usize = 50;
const CAPTURE: (usize, usize) = (1280, 720);

pub enum Event {
    Changed(Stage),
    /// A rendered file for the canvas, and what to call it.
    Captured(PathBuf, String),
    Close,
}

#[derive(Clone, PartialEq)]
enum Pick {
    Actor(String),
    Prop(String),
    Camera(String),
}

/// What dragging an actor or prop does.
#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Move,
    Turn,
    Size,
}

/// The fixed views: name, yaw and pitch in radians.
const VIEWS: [(&str, f32, f32); 7] = [
    ("+X", FRAC_PI_2, 0.),
    ("-X", -FRAC_PI_2, 0.),
    ("+Y", 0., 1.45),
    ("-Y", 0., -0.1),
    ("+Z", 0., 0.),
    ("-Z", PI, 0.),
    ("Reset", 0.7, 0.35),
];

pub struct Director {
    stage: Stage,
    selected: Option<Pick>,
    /// Looking through the active camera, not the free director's view.
    through_camera: bool,
    yaw: f32,
    pitch: f32,
    distance: f32,
    drag: Option<Point<Pixels>>,
    /// The actor or prop being slid along the floor, with the stage as it was
    /// and how far from the thing the pointer took hold.
    slide: Option<(Pick, Stage, [f32; 2])>,
    tool: Tool,
    /// Where a turn or size drag began, with what was held.
    shape: Option<(Pick, Stage, Pixels)>,
    /// Moves and turns go in whole steps.
    snap: bool,
    thirds: bool,
    prompt: Entity<InputState>,
    name: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
    /// Where the picture was last drawn.
    area: Rc<Cell<Bounds<Pixels>>>,
    undo: Vec<Stage>,
    redo: Vec<Stage>,
    recording: bool,
    status: SharedString,
    focus: FocusHandle,
}

impl EventEmitter<Event> for Director {}

impl Director {
    pub fn new(stage: Stage, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let selected = stage.actors.first().map(|a| Pick::Actor(a.id.clone()));
        let prompt = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t("Describe a 3D set, e.g. neon street standoff, low angle"))
        });
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(t("Name")));
        let subscriptions = vec![
            cx.subscribe_in(&prompt, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.build(cx);
                }
            }),
            cx.subscribe(&name, |this, input, event, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value().to_string();
                    this.rename(text, cx);
                }
            }),
        ];
        let mut this = Self {
            stage,
            selected,
            through_camera: false,
            yaw: 0.7,
            pitch: 0.35,
            distance: 6.,
            tool: Tool::Move,
            shape: None,
            snap: false,
            thirds: false,
            prompt,
            name,
            _subscriptions: subscriptions,
            drag: None,
            slide: None,
            area: Rc::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            recording: false,
            status: "".into(),
            focus,
        };
        this.show_name(window, cx);
        this
    }

    fn selected_label(&self) -> Option<&str> {
        match self.selected.as_ref()? {
            Pick::Actor(id) => self
                .stage
                .actors
                .iter()
                .find(|a| &a.id == id)
                .map(|a| &a.label),
            Pick::Prop(id) => self
                .stage
                .props
                .iter()
                .find(|p| &p.id == id)
                .map(|p| &p.label),
            Pick::Camera(id) => self
                .stage
                .cameras
                .iter()
                .find(|c| &c.id == id)
                .map(|c| &c.label),
        }
        .map(String::as_str)
    }

    fn show_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let label = self.selected_label().unwrap_or_default().to_owned();
        self.name
            .update(cx, |input, cx| input.set_value(label, window, cx));
    }

    fn rename(&mut self, text: String, cx: &mut Context<Self>) {
        let Some(selected) = self.selected.clone() else {
            return;
        };
        if text.is_empty() || self.selected_label() == Some(text.as_str()) {
            return;
        }
        self.change(cx, |stage| {
            let label = match &selected {
                Pick::Actor(id) => stage
                    .actors
                    .iter_mut()
                    .find(|a| &a.id == id)
                    .map(|a| &mut a.label),
                Pick::Prop(id) => stage
                    .props
                    .iter_mut()
                    .find(|p| &p.id == id)
                    .map(|p| &mut p.label),
                Pick::Camera(id) => stage
                    .cameras
                    .iter_mut()
                    .find(|c| &c.id == id)
                    .map(|c| &mut c.label),
            };
            if let Some(label) = label {
                *label = text;
            }
        });
    }

    fn build(&mut self, cx: &mut Context<Self>) {
        let prompt = self.prompt.read(cx).value().to_string();
        if prompt.trim().is_empty() {
            return;
        }
        self.change(cx, |stage| scene::build(stage, &prompt));
        self.selected = None;
        self.status = t("Set built. Undo brings the old one back.").into();
    }

    /// Turns or sizes what is held by how far the pointer went sideways.
    fn reshape(&mut self, at: Pixels, cx: &mut Context<Self>) {
        let Some((pick, before, from)) = &self.shape else {
            return;
        };
        let across = f32::from(at - *from);
        let turn = if self.snap {
            (across / 30.).round() * PI / 12.
        } else {
            across * 0.01
        };
        let factor = (1. + across * 0.005).clamp(0.1, 5.);
        let size = |value: f32| ((value * factor).clamp(0.1, 5.) * 100.).round() / 100.;
        let mut next = before.clone();
        match pick {
            Pick::Actor(id) => {
                if let Some(actor) = next.actors.iter_mut().find(|a| &a.id == id) {
                    match self.tool {
                        Tool::Turn => actor.rotation_y += turn,
                        _ => actor.uniform_scale = Some(size(actor.uniform_scale.unwrap_or(1.))),
                    }
                }
            }
            Pick::Prop(id) => {
                if let Some(prop) = next.props.iter_mut().find(|p| &p.id == id) {
                    match self.tool {
                        Tool::Turn => prop.rotation[1] += turn,
                        _ => prop.scale = prop.scale.map(size),
                    }
                }
            }
            Pick::Camera(_) => {}
        }
        self.stage = next;
        cx.notify();
    }

    fn view(&self) -> View {
        match self.stage.active_camera() {
            Some(camera) if self.through_camera => View::of(camera),
            _ => View::orbit([0., 0.9, 0.], self.yaw, self.pitch, self.distance),
        }
    }

    fn change(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Stage)) {
        let before = self.stage.clone();
        edit(&mut self.stage);
        if before != self.stage {
            self.undo.push(before);
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
            self.redo.clear();
            cx.emit(Event::Changed(self.stage.clone()));
        }
        cx.notify();
    }

    fn travel(&mut self, back: bool, cx: &mut Context<Self>) {
        let from = if back { &mut self.undo } else { &mut self.redo };
        let Some(next) = from.pop() else {
            return;
        };
        let current = std::mem::replace(&mut self.stage, next);
        if back {
            self.redo.push(current);
        } else {
            self.undo.push(current);
        }
        cx.emit(Event::Changed(self.stage.clone()));
        cx.notify();
    }

    /// Moves the selected actor, prop or camera by metres.
    fn nudge(&mut self, by: [f32; 3], cx: &mut Context<Self>) {
        let Some(selected) = self.selected.clone() else {
            return;
        };
        self.change(cx, |stage| {
            let position = match &selected {
                Pick::Actor(id) => stage
                    .actors
                    .iter_mut()
                    .find(|a| &a.id == id)
                    .map(|a| &mut a.position),
                Pick::Prop(id) => stage
                    .props
                    .iter_mut()
                    .find(|p| &p.id == id)
                    .map(|p| &mut p.position),
                Pick::Camera(id) => stage
                    .cameras
                    .iter_mut()
                    .find(|c| &c.id == id)
                    .map(|c| &mut c.position),
            };
            if let Some(position) = position {
                for (value, step) in position.iter_mut().zip(by) {
                    // Keep the saved numbers short.
                    *value = ((*value + step) * 100.).round() / 100.;
                }
            }
        });
    }

    /// The picture's size and the pointer's place within it.
    fn on_picture(&self, at: Point<Pixels>) -> (f32, f32, [f32; 2]) {
        let area = self.area.get();
        let local = at - area.origin;
        (
            f32::from(area.size.width),
            f32::from(area.size.height),
            [f32::from(local.x), f32::from(local.y)],
        )
    }

    /// Takes hold of the actor or prop under the pointer.
    fn grab(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let (width, height, pointer) = self.on_picture(at);
        let view = self.view();
        // Actors are taken by the body, props near their middle.
        let actors = self.stage.actors.iter().map(|a| {
            let [x, y, z] = a.position;
            (Pick::Actor(a.id.clone()), [x, y + 0.9, z], a.position)
        });
        let props = self.stage.props.iter().map(|p| {
            let [x, y, z] = p.position;
            (Pick::Prop(p.id.clone()), [x, y + 0.3, z], p.position)
        });
        let nearest = actors
            .chain(props)
            .filter_map(|(pick, middle, position)| {
                let [x, y] = stage::project(view, width, height, middle)?;
                let far = (x - pointer[0]).hypot(y - pointer[1]);
                (far < 45.).then_some((far, pick, position))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let (Some((_, pick, position)), Some(floor)) =
            (nearest, stage::floor_point(view, width, height, pointer))
        else {
            return false;
        };
        let offset = [position[0] - floor[0], position[2] - floor[1]];
        self.selected = Some(pick.clone());
        if self.tool == Tool::Move {
            self.slide = Some((pick, self.stage.clone(), offset));
        } else {
            self.shape = Some((pick, self.stage.clone(), at.x));
        }
        cx.notify();
        true
    }

    fn slide_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let (width, height, pointer) = self.on_picture(at);
        let Some((pick, _, offset)) = self.slide.clone() else {
            return;
        };
        let Some(floor) = stage::floor_point(self.view(), width, height, pointer) else {
            return;
        };
        let position = match &pick {
            Pick::Actor(id) => self
                .stage
                .actors
                .iter_mut()
                .find(|a| &a.id == id)
                .map(|a| &mut a.position),
            Pick::Prop(id) => self
                .stage
                .props
                .iter_mut()
                .find(|p| &p.id == id)
                .map(|p| &mut p.position),
            Pick::Camera(_) => None,
        };
        if let Some(position) = position {
            let step = if self.snap { 4. } else { 100. };
            let round = |v: f32| (v * step).round() / step;
            position[0] = round(floor[0] + offset[0]);
            position[2] = round(floor[1] + offset[1]);
            cx.notify();
        }
    }

    /// Ends a slide as one undoable change.
    fn release(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        let held = self.slide.take().map(|held| held.1);
        if let Some(before) = held.or_else(|| self.shape.take().map(|held| held.1)) {
            let after = std::mem::replace(&mut self.stage, before);
            self.change(cx, |stage| *stage = after);
        }
    }

    fn remove(&mut self, target: Pick, cx: &mut Context<Self>) {
        if self.selected.as_ref() == Some(&target) {
            self.selected = None;
        }
        self.change(cx, |stage| match &target {
            Pick::Actor(id) => stage.actors.retain(|a| &a.id != id),
            Pick::Prop(id) => stage.props.retain(|p| &p.id != id),
            Pick::Camera(id) => {
                if stage.cameras.len() > 1 {
                    stage.cameras.retain(|c| &c.id != id);
                }
            }
        });
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) {
            return;
        }
        let control = event.keystroke.modifiers.control;
        match event.keystroke.key.as_str() {
            "z" if control => self.travel(true, cx),
            "y" if control => self.travel(false, cx),
            "left" => self.nudge([-0.1, 0., 0.], cx),
            "right" => self.nudge([0.1, 0., 0.], cx),
            "up" => self.nudge([0., 0., -0.1], cx),
            "down" => self.nudge([0., 0., 0.1], cx),
            "w" => self.set_tool(Tool::Move, cx),
            "e" => self.set_tool(Tool::Turn, cx),
            "r" => self.set_tool(Tool::Size, cx),
            "delete" => {
                if let Some(selected) = self.selected.clone() {
                    self.remove(selected, cx);
                }
            }
            _ => {}
        }
    }

    fn set_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.tool = tool;
        cx.notify();
    }

    fn capture(&mut self, cx: &mut Context<Self>) {
        let view = self
            .stage
            .active_camera()
            .filter(|_| self.through_camera)
            .map_or_else(|| self.view(), View::of);
        let target = std::env::temp_dir().join(format!("{}.png", new_id("stage")));
        let written = stage::png(&self.stage, view, CAPTURE.0, CAPTURE.1)
            .and_then(|bytes| Ok(std::fs::write(&target, bytes)?));
        match written {
            Ok(()) => {
                cx.emit(Event::Captured(target, t("Stage frame").to_owned()));
                self.status = t("Frame added to the canvas.").into();
            }
            Err(error) => self.status = format!("{error:#}").into(),
        }
        cx.notify();
    }

    /// Renders the move from the start camera to the end camera.
    fn record(&mut self, cx: &mut Context<Self>) {
        let find = |id: &Option<String>| {
            self.stage
                .cameras
                .iter()
                .find(|c| Some(&c.id) == id.as_ref())
                .map(View::of)
        };
        let (Some(from), Some(to)) = (
            find(&self.stage.start_camera_id),
            find(&self.stage.end_camera_id),
        ) else {
            self.status = t("Choose a start and an end camera first.").into();
            cx.notify();
            return;
        };
        let stage = self.stage.clone();
        let target = std::env::temp_dir().join(format!("{}.mp4", new_id("move")));
        self.recording = true;
        self.status = t("Recording the camera move…").into();
        cx.spawn(async move |this, cx| {
            let file = target.clone();
            let done = cx
                .background_spawn(
                    async move { stage::record(&stage, from, to, (960, 540), 4., &file) },
                )
                .await;
            this.update(cx, |this, cx| {
                this.recording = false;
                match done {
                    Ok(()) => {
                        cx.emit(Event::Captured(target, t("Camera move").to_owned()));
                        this.status = t("Camera move added to the canvas.").into();
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
        cx.notify();
    }

    fn top_bar(&self, cx: &mut Context<Self>) -> Div {
        let mode = |id: &'static str, label: &'static str, camera: bool, cx: &mut Context<Self>| {
            theme::chip(id, label, self.through_camera == camera).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.through_camera = camera;
                    cx.notify();
                },
            ))
        };
        div()
            .h(px(52.))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px_3()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        theme::tool("close-director", "x", "Back to the canvas")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Close))),
                    )
                    .child(div().font_bold().child(t("3D Director Desk")))
                    .child(
                        theme::tool("undo-stage", "undo-2", "Undo (Ctrl+Z)")
                            .disabled(self.undo.is_empty())
                            .on_click(cx.listener(|this, _, _, cx| this.travel(true, cx))),
                    )
                    .child(
                        theme::tool("redo-stage", "redo-2", "Redo (Ctrl+Y)")
                            .disabled(self.redo.is_empty())
                            .on_click(cx.listener(|this, _, _, cx| this.travel(false, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(mode("director-view", "Director View", false, cx))
                    .child(mode("camera-view", "Camera View", true, cx)),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        theme::pill("record", "film", "Record A→B")
                            .disabled(self.recording)
                            .on_click(cx.listener(|this, _, _, cx| this.record(cx))),
                    )
                    .child(
                        theme::pill("capture", "camera", "Capture → Canvas")
                            .primary()
                            .on_click(cx.listener(|this, _, _, cx| this.capture(cx))),
                    ),
            )
    }

    fn row(
        &self,
        index: usize,
        target: Pick,
        label: String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let on = self.selected.as_ref() == Some(&target);
        let pick = target.clone();
        div()
            .id(("item", index))
            .flex()
            .items_center()
            .justify_between()
            .pl_2()
            .rounded(px(8.))
            .cursor_pointer()
            .text_sm()
            .bg(if on { rgb(ACTIVE) } else { rgba(0) })
            .hover(|style| style.bg(rgb(ACTIVE)))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(crate::ui::theme::shared(label)),
            )
            .child(
                theme::tool(("delete", index), "trash", "Delete")
                    .xsmall()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.remove(target.clone(), cx);
                    })),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.focus, cx);
                if let Pick::Camera(id) = &pick {
                    let id = id.clone();
                    this.change(cx, |stage| stage.active_camera_id = Some(id));
                }
                this.selected = Some(pick.clone());
                this.show_name(window, cx);
                cx.notify();
            }))
    }

    fn hierarchy(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let heading = |text: String| {
            div()
                .pt_2()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(crate::ui::theme::shared(text))
        };
        let mut index = 0;
        let mut rows = |items: Vec<(Pick, String)>, cx: &mut Context<Self>| -> Vec<Stateful<Div>> {
            items
                .into_iter()
                .map(|(target, label)| {
                    index += 1;
                    self.row(index, target, label, cx)
                })
                .collect()
        };
        let actors = rows(
            self.stage
                .actors
                .iter()
                .map(|a| (Pick::Actor(a.id.clone()), a.label.clone()))
                .collect(),
            cx,
        );
        let props = rows(
            self.stage
                .props
                .iter()
                .map(|p| (Pick::Prop(p.id.clone()), p.label.clone()))
                .collect(),
            cx,
        );
        let cameras = rows(
            self.stage
                .cameras
                .iter()
                .map(|c| (Pick::Camera(c.id.clone()), c.label.clone()))
                .collect(),
            cx,
        );
        let add_props: Vec<_> = PROP_KINDS
            .iter()
            .enumerate()
            .map(|(index, &kind)| {
                theme::chip(("add-prop", index), format!("+ {kind}"), false)
                    .text_xs()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let id = new_id("prop");
                        this.selected = Some(Pick::Prop(id.clone()));
                        this.change(cx, |stage| {
                            stage.props.push(Prop {
                                id,
                                label: format!("{kind} {}", stage.props.len() + 1),
                                kind: kind.to_owned(),
                                position: [0., 0., -1.2],
                                rotation: [0.; 3],
                                scale: [1.; 3],
                                color: "#8b93a7".to_owned(),
                                ..Prop::default()
                            });
                        });
                    }))
            })
            .collect();
        div()
            .id("hierarchy")
            .w(px(260.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .v_flex()
            .gap_1()
            .p_3()
            .border_r_1()
            .border_color(rgb(BORDER))
            .child(div().font_bold().text_sm().child(t("Scene")))
            .child(heading(tf("Actors ({})", &[&self.stage.actors.len()])))
            .children(actors)
            .child(
                div().flex().child(
                    theme::chip("add-actor", "+ Actor", false)
                        .text_xs()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let id = new_id("actor");
                            this.selected = Some(Pick::Actor(id.clone()));
                            this.change(cx, |stage| {
                                let count = stage.actors.len();
                                let letter = char::from(b'A' + (count % 26) as u8);
                                stage.actors.push(Actor {
                                    id,
                                    label: tf("Actor {}", &[&letter]),
                                    color: COLORS[count % COLORS.len()].to_owned(),
                                    position: [0., 0., 1.],
                                    ..Actor::default()
                                });
                            });
                        })),
                ),
            )
            .child(heading(tf("Props & sets ({})", &[&self.stage.props.len()])))
            .children(props)
            .child(div().flex().flex_wrap().gap_1().children(add_props))
            .child(heading(tf("Cameras ({})", &[&self.stage.cameras.len()])))
            .children(cameras)
            .child(
                div().flex().child(
                    theme::chip("add-camera", "+ Camera from this view", false)
                        .text_xs()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let view = this.view();
                            let id = new_id("cam");
                            this.selected = Some(Pick::Camera(id.clone()));
                            this.change(cx, |stage| {
                                stage.cameras.push(Camera {
                                    id: id.clone(),
                                    label: tf("Cam {}", &[&(stage.cameras.len() + 1)]),
                                    position: view.eye,
                                    target: view.target,
                                    fov: Some(view.fov),
                                    ..Camera::default()
                                });
                                stage.active_camera_id = Some(id);
                            });
                        })),
                ),
            )
    }

    fn stepper(
        &self,
        name: &'static str,
        label: String,
        cx: &mut Context<Self>,
        step: impl Fn(&mut Self, f32, &mut Context<Self>) + Clone + 'static,
    ) -> Div {
        let button = |index: usize, text: &'static str, sign: f32, cx: &mut Context<Self>| {
            let step = step.clone();
            Button::new((name, index))
                .small()
                .label(crate::ui::theme::shared(text))
                .on_click(cx.listener(move |this, _, _, cx| step(this, sign, cx)))
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(div().text_sm().child(crate::ui::theme::shared(label)))
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(button(0, "−", -1., cx))
                    .child(button(1, "+", 1., cx)),
            )
    }

    fn colours(&self, current: &str, cx: &mut Context<Self>) -> Div {
        let dots: Vec<_> = COLORS
            .iter()
            .enumerate()
            .map(|(index, &color)| {
                let [r, g, b] = stage::parse_color(color);
                div()
                    .id(("color", index))
                    .size_5()
                    .rounded_full()
                    .cursor_pointer()
                    .border_2()
                    .border_color(if current == color {
                        rgb(TEXT)
                    } else {
                        rgb(CARD)
                    })
                    .bg(Rgba {
                        r: f32::from(r) / 255.,
                        g: f32::from(g) / 255.,
                        b: f32::from(b) / 255.,
                        a: 1.,
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let selected = this.selected.clone();
                        this.change(cx, |stage| match &selected {
                            Some(Pick::Actor(id)) => {
                                if let Some(a) = stage.actors.iter_mut().find(|a| &a.id == id) {
                                    a.color = color.to_owned();
                                }
                            }
                            Some(Pick::Prop(id)) => {
                                if let Some(p) = stage.props.iter_mut().find(|p| &p.id == id) {
                                    p.color = color.to_owned();
                                }
                            }
                            _ => {}
                        });
                    }))
            })
            .collect();
        div().flex().gap_2().children(dots)
    }

    /// Changes one actor, if it is the selection.
    fn actor(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Actor)) {
        let Some(Pick::Actor(id)) = self.selected.clone() else {
            return;
        };
        self.change(cx, |stage| {
            if let Some(actor) = stage.actors.iter_mut().find(|a| a.id == id) {
                edit(actor);
            }
        });
    }

    fn prop(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Prop)) {
        let Some(Pick::Prop(id)) = self.selected.clone() else {
            return;
        };
        self.change(cx, |stage| {
            if let Some(prop) = stage.props.iter_mut().find(|p| p.id == id) {
                edit(prop);
            }
        });
    }

    fn position_rows(&self, position: [f32; 3], cx: &mut Context<Self>) -> Div {
        let axes: Vec<_> = [("x", "X"), ("y", "Height"), ("z", "Z")]
            .into_iter()
            .enumerate()
            .map(|(axis, (name, label))| {
                self.stepper(
                    name,
                    tf("{}  {} m", &[&label, &format!("{:.2}", position[axis])]),
                    cx,
                    move |this, sign, cx| {
                        let mut by = [0.; 3];
                        by[axis] = sign * 0.2;
                        this.nudge(by, cx);
                    },
                )
            })
            .collect();
        div().v_flex().gap_2().children(axes)
    }

    fn inspector(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let panel = div()
            .id("transform")
            .w(px(300.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .v_flex()
            .gap_3()
            .p_3()
            .border_l_1()
            .border_color(rgb(BORDER));
        let title = |_: &str| Input::new(&self.name);
        match &self.selected {
            Some(Pick::Actor(id)) => {
                let Some(actor) = self.stage.actors.iter().find(|a| &a.id == id) else {
                    return panel;
                };
                let yaw = (actor.rotation_y * 180. / PI).round();
                let scale = actor.uniform_scale.unwrap_or(1.);
                let hidden = actor.visible == Some(false);
                let current = actor.pose_preset.as_deref().unwrap_or("idle");
                let poses: Vec<_> = POSES
                    .iter()
                    .enumerate()
                    .map(|(index, &name)| {
                        theme::chip(("pose", index), name, current == name).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.actor(cx, |a| a.pose_preset = Some(name.to_owned()));
                            },
                        ))
                    })
                    .collect();
                panel
                    .child(title(&actor.label))
                    .child(self.position_rows(actor.position, cx))
                    .child(self.stepper(
                        "yaw",
                        tf("Facing  {}°", &[&yaw]),
                        cx,
                        |this, sign, cx| {
                            this.actor(cx, |a| a.rotation_y += sign * PI / 12.);
                        },
                    ))
                    .child(self.stepper(
                        "scale",
                        tf("Size  {}×", &[&format!("{:.2}", scale)]),
                        cx,
                        |this, sign, cx| {
                            this.actor(cx, |a| {
                                let next = a.uniform_scale.unwrap_or(1.) + sign * 0.1;
                                a.uniform_scale = Some(next.clamp(0.2, 3.));
                            });
                        },
                    ))
                    .child(div().text_xs().text_color(rgb(MUTED)).child(t("Pose")))
                    .child(div().flex().flex_wrap().gap_1().children(poses))
                    .child(self.colours(&actor.color, cx))
                    .child(div().flex().child(
                        theme::chip("hide", if hidden { "Show" } else { "Hide" }, hidden).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.actor(cx, |a| a.visible = Some(hidden));
                            }),
                        ),
                    ))
            }
            Some(Pick::Prop(id)) => {
                let Some(prop) = self.stage.props.iter().find(|p| &p.id == id) else {
                    return panel;
                };
                let yaw = (prop.rotation[1] * 180. / PI).round();
                panel
                    .child(title(&prop.label))
                    .child(self.position_rows(prop.position, cx))
                    .child(self.stepper(
                        "turn",
                        tf("Turned  {}°", &[&yaw]),
                        cx,
                        |this, sign, cx| this.prop(cx, |p| p.rotation[1] += sign * PI / 12.),
                    ))
                    .child(self.stepper(
                        "size",
                        tf("Size  {}×", &[&format!("{:.2}", prop.scale[0])]),
                        cx,
                        |this, sign, cx| {
                            this.prop(cx, |p| {
                                p.scale = p.scale.map(|s| (s + sign * 0.1).clamp(0.1, 5.));
                            });
                        },
                    ))
                    .child(self.colours(&prop.color, cx))
            }
            Some(Pick::Camera(id)) => {
                let Some(camera) = self.stage.cameras.iter().find(|c| &c.id == id) else {
                    return panel;
                };
                let is_start = self.stage.start_camera_id.as_ref() == Some(id);
                let is_end = self.stage.end_camera_id.as_ref() == Some(id);
                let (start, end, from_view) = (id.clone(), id.clone(), id.clone());
                panel
                    .child(title(&camera.label))
                    .child(self.position_rows(camera.position, cx))
                    .child(self.stepper(
                        "fov",
                        tf("Lens angle  {}°", &[&camera.fov.unwrap_or(45.).round()]),
                        cx,
                        |this, sign, cx| {
                            let Some(Pick::Camera(id)) = this.selected.clone() else {
                                return;
                            };
                            this.change(cx, |stage| {
                                if let Some(c) = stage.cameras.iter_mut().find(|c| c.id == id) {
                                    let next = c.fov.unwrap_or(45.) + sign * 3.;
                                    c.fov = Some(next.clamp(12., 100.));
                                }
                            });
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                theme::chip("as-start", "Move start (A)", is_start).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        let id = start.clone();
                                        this.change(cx, |s| s.start_camera_id = Some(id));
                                    }),
                                ),
                            )
                            .child(theme::chip("as-end", "Move end (B)", is_end).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    let id = end.clone();
                                    this.change(cx, |s| s.end_camera_id = Some(id));
                                }),
                            )),
                    )
                    .child(
                        theme::pill("set-from-view", "camera", "Set from director view").on_click(
                            cx.listener(move |this, _, _, cx| {
                                if this.through_camera {
                                    this.status = t("Switch to Director View first.").into();
                                    cx.notify();
                                    return;
                                }
                                let view = this.view();
                                let id = from_view.clone();
                                this.change(cx, |stage| {
                                    if let Some(c) = stage.cameras.iter_mut().find(|c| c.id == id) {
                                        (c.position, c.target, c.fov) =
                                            (view.eye, view.target, Some(view.fov));
                                    }
                                });
                            }),
                        ),
                    )
            }
            None => panel.child(
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(t("Select an actor, prop or camera in the list.")),
            ),
        }
    }

    fn viewport(&self, cx: &mut Context<Self>) -> Div {
        let stage = self.stage.clone();
        let view = self.view();
        let area = self.area.clone();
        let picture = canvas(
            move |bounds, window, _| {
                // The name labels need the size, which the first frame lacks.
                if area.replace(bounds) != bounds {
                    window.request_animation_frame();
                }
            },
            move |bounds, (), window, _| {
                let (x, y) = (bounds.origin.x, bounds.origin.y);
                let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    for shape in stage::render(&stage, view, width, height) {
                        let mut path = PathBuilder::fill();
                        let mut points = shape
                            .points
                            .iter()
                            .map(|p| point(x + px(p[0]), y + px(p[1])));
                        let Some(first) = points.next() else {
                            continue;
                        };
                        path.move_to(first);
                        points.for_each(|p| path.line_to(p));
                        path.close();
                        if let Ok(path) = path.build() {
                            let [r, g, b] = shape.color;
                            window.paint_path(
                                path,
                                Rgba {
                                    r: f32::from(r) / 255.,
                                    g: f32::from(g) / 255.,
                                    b: f32::from(b) / 255.,
                                    a: 1.,
                                },
                            );
                        }
                    }
                });
            },
        )
        .size_full();
        div()
            .flex_1()
            .min_w_0()
            .relative()
            .bg({
                let [r, g, b] = stage::mood(&self.stage).backdrop;
                gpui_kit::rgb(u32::from_be_bytes([0, r, g, b]))
            })
            .child(picture)
            .children(self.labels())
            .children(self.thirds.then(guides))
            .child(self.view_bar(cx))
            .child(
                div()
                    .absolute()
                    .bottom_2()
                    .left_3()
                    .right_3()
                    .flex()
                    .justify_between()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(t(if self.through_camera {
                        "Looking through the selected camera."
                    } else {
                        match self.tool {
                            Tool::Move => {
                                "Drag an actor or prop to move it, the floor to orbit. Scroll to zoom."
                            }
                            Tool::Turn => "Drag an actor or prop sideways to turn it.",
                            Tool::Size => "Drag an actor or prop sideways to size it.",
                        }
                    }))
                    .child(self.status.clone()),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    if this.grab(event.position, cx) {
                        this.show_name(window, cx);
                    } else {
                        this.drag = Some(event.position);
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.slide.is_some() && event.pressed_button == Some(MouseButton::Left) {
                    return this.slide_to(event.position, cx);
                }
                if this.shape.is_some() && event.pressed_button == Some(MouseButton::Left) {
                    return this.reshape(event.position.x, cx);
                }
                let Some(from) = this.drag else {
                    return;
                };
                if this.through_camera || event.pressed_button != Some(MouseButton::Left) {
                    return;
                }
                this.yaw -= f32::from(event.position.x - from.x) * 0.008;
                let tilt = f32::from(event.position.y - from.y) * 0.006;
                this.pitch = (this.pitch + tilt).clamp(-0.1, 1.45);
                this.drag = Some(event.position);
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.release(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.release(cx)),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let turn = f32::from(event.delta.pixel_delta(px(20.)).y);
                this.distance = (this.distance - turn * 0.01).clamp(2., 20.);
                cx.notify();
            }))
    }
}

/// Lines at the thirds of the picture, for framing.
fn guides() -> Div {
    let line = || div().absolute().bg(rgba(0xffffff40));
    div()
        .absolute()
        .inset_0()
        .child(line().top_0().bottom_0().left(relative(1. / 3.)).w(px(1.)))
        .child(line().top_0().bottom_0().left(relative(2. / 3.)).w(px(1.)))
        .child(line().left_0().right_0().top(relative(1. / 3.)).h(px(1.)))
        .child(line().left_0().right_0().top(relative(2. / 3.)).h(px(1.)))
}

impl Director {
    /// Each actor's name over its head.
    fn labels(&self) -> Vec<Div> {
        let (width, height, _) = self.on_picture(Point::default());
        let view = self.view();
        self.stage
            .actors
            .iter()
            .filter(|a| a.visible != Some(false))
            .filter_map(|actor| {
                let [x, y, z] = actor.position;
                let above = y + 1.95 * actor.uniform_scale.unwrap_or(1.);
                let [left, top] = stage::project(view, width, height, [x, above, z])?;
                (left > 0. && left < width && top > 20. && top < height).then(|| {
                    div()
                        .absolute()
                        .left(px(left - 60.))
                        .top(px(top - 18.))
                        .w(px(120.))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .px_2()
                                .rounded_full()
                                .bg(rgba(0x000000a0))
                                .text_color(gpui_kit::white())
                                .text_xs()
                                .child(actor.label.clone()),
                        )
                })
            })
            .collect()
    }

    /// Tools, guides and fixed views over the picture.
    fn view_bar(&self, cx: &mut Context<Self>) -> Div {
        let tools = [
            (Tool::Move, "move", "Move (W)"),
            (Tool::Turn, "rotate-3d", "Rotate (E)"),
            (Tool::Size, "scaling", "Scale (R)"),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (tool, icon, label))| {
            theme::tool(("tool", index), icon, label)
                .when(self.tool == tool, |el| el.primary())
                .on_click(cx.listener(move |this, _, _, cx| this.set_tool(tool, cx)))
        });
        let toggle = |id: &'static str, label: &'static str, on: bool| theme::chip(id, label, on);
        let views = VIEWS
            .into_iter()
            .enumerate()
            .map(|(index, (label, yaw, pitch))| {
                theme::chip(("view", index), label, false).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.through_camera = false;
                        (this.yaw, this.pitch) = (yaw, pitch);
                        if label == "Reset" {
                            this.distance = 6.;
                        }
                        cx.notify();
                    },
                ))
            });
        div()
            .absolute()
            .top_2()
            .left_2()
            .right_2()
            .flex()
            .flex_wrap()
            .justify_between()
            .gap_2()
            // A press here is not a press on the scene.
            .child(
                div()
                    .flex()
                    .gap_1()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(tools)
                    .child(
                        toggle("grid", "Grid", self.stage.show_grid).on_click(cx.listener(
                            |this, _, _, cx| this.change(cx, |s| s.show_grid = !s.show_grid),
                        )),
                    )
                    .child(
                        toggle("thirds", "Thirds", self.thirds).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.thirds = !this.thirds;
                                cx.notify();
                            },
                        )),
                    )
                    .child(toggle("snap", "Snap", self.snap).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.snap = !this.snap;
                            cx.notify();
                        },
                    ))),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(views),
            )
    }

    fn build_bar(&self, cx: &mut Context<Self>) -> Div {
        let current = self.stage.lighting().to_owned();
        let lights = LIGHTING.into_iter().enumerate().map(|(index, name)| {
            theme::chip(("light", index), name, current == name).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.change(cx, |stage| {
                        stage.rest.insert("lightingPreset".into(), name.into());
                    });
                },
            ))
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(rgb(BORDER))
            .child(div().flex_1().child(Input::new(&self.prompt)))
            .child(
                theme::pill("build", "wand-sparkles", "Build")
                    .on_click(cx.listener(|this, _, _, cx| this.build(cx))),
            )
            .children(lights)
    }
}

impl Render for Director {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .v_flex()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(self.top_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.hierarchy(cx))
                    .child(self.viewport(cx))
                    .child(self.inspector(cx)),
            )
            .child(self.build_bar(cx))
    }
}
