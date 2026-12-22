//! Playing a story: the clip's clock, what appears over the picture, and the
//! ways of answering it.

use std::{
    cell::Cell,
    collections::HashSet,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use rustyvision::{
    i18n::{t, tf},
    staging::{self, Staging, Walker},
    story::{Play, Story, Waiting, event},
};
use serde_json::Value;

use super::{Interactive, Open};
use crate::ui::theme::{self, MUTED, rgb};

const TICK: Duration = Duration::from_millis(30);
const KEYS: [(&str, &str, f64, f64); 4] = [
    ("up", "w", 0., -1.),
    ("left", "a", -1., 0.),
    ("down", "s", 0., 1.),
    ("right", "d", 1., 0.),
];

/// What the player keeps besides the story's own state.
#[derive(Default)]
pub struct Stagecraft {
    /// The scene and moment the fields below belong to.
    scene: Option<(String, usize)>,
    walker: Walker,
    held: HashSet<String>,
    /// Time left to choose, and taps and time left for a quick prompt.
    countdown: Option<f64>,
    taps: u64,
    window_ms: f64,
    last: Option<Instant>,
    ticking: bool,
    area: Rc<Cell<Bounds<Pixels>>>,
}

/// A prop card being dragged.
#[derive(Clone)]
struct Prop(String);

struct Carried(SharedString);

impl Render for Carried {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        theme::panel()
            .px_3()
            .py_2()
            .text_sm()
            .text_color(gpui_kit::white())
            .bg(rgba(0x000000d0))
            .child(self.0.clone())
    }
}

/// The stage, sized to the story's shape within what the window leaves.
fn size(aspect: &str, window: &Window) -> (f32, f32) {
    let ratio = aspect
        .split_once(':')
        .and_then(|(w, h)| Some(w.parse::<f32>().ok()? / h.parse::<f32>().ok()?))
        .unwrap_or(16. / 9.);
    let view = window.viewport_size();
    let width = (f32::from(view.width) - 280.).max(320.);
    let height = (f32::from(view.height) - 294.).max(200.);
    if width / height > ratio {
        (height * ratio, height)
    } else {
        (width, width / ratio)
    }
}

/// Puts a box of `width` by `height` with its middle at a percent of the stage.
fn at(x: f64, y: f64, width: f32, height: f32) -> Div {
    div()
        .absolute()
        .left(relative(x as f32 / 100.))
        .top(relative(y as f32 / 100.))
        .ml(px(-width / 2.))
        .mt(px(-height / 2.))
        .w(px(width))
        .h(px(height))
        .flex()
        .items_center()
        .justify_center()
}

fn marker(text: String, open: bool, progress: f64) -> Div {
    div()
        .px_3()
        .py_1()
        .rounded_full()
        .border_2()
        .border_color(if progress > 0. {
            gpui_kit::rgb(0xff7a59)
        } else {
            gpui_kit::rgb(0xffffff)
        })
        .bg(rgba(0x000000b0))
        .text_color(if open {
            gpui_kit::white()
        } else {
            rgba(0xffffff70).into()
        })
        .text_sm()
        .child(if progress > 0. && progress < 1. {
            format!("{text} {}%", (progress * 100.) as u32)
        } else {
            text
        })
}

impl Interactive {
    fn staging(&self) -> Option<Staging> {
        let (open, play) = self.open.as_ref().zip(self.play.as_ref())?;
        let node = open.story.node(&play.node_id)?;
        Some(staging::of(&open.story, node))
    }

    /// Keeps the player's own state in step with the story's, and the clock
    /// running while there is a story on screen.
    pub(super) fn follow(&mut self, cx: &mut Context<Self>) {
        let Some((open, play)) = self.open.as_ref().zip(self.play.as_ref()) else {
            self.stagecraft.scene = None;
            return;
        };
        let node = open.story.node(&play.node_id);
        let now = Some((play.node_id.clone(), play.path.len()));
        if self.stagecraft.scene != now {
            self.stagecraft.scene = now;
            self.stagecraft.walker = self.staging().map(|s| Walker::new(&s)).unwrap_or_default();
            self.stagecraft.held.clear();
            self.stagecraft.countdown = None;
            self.stagecraft.taps = 0;
            self.stagecraft.window_ms = 0.;
        } else {
            let trigger = node.and_then(|n| n.rest.get("choiceTrigger"));
            if play.waiting != Waiting::Choice {
                self.stagecraft.countdown = None;
            } else if self.stagecraft.countdown.is_none() {
                self.stagecraft.countdown = trigger
                    .and_then(|t| t["countdownMs"].as_f64())
                    .filter(|&ms| ms > 0.);
            }
            if let Waiting::Qte(id) = &play.waiting
                && self.stagecraft.window_ms <= 0.
            {
                self.stagecraft.window_ms = node
                    .and_then(|n| event(n, id))
                    .and_then(|e| e["qte"]["windowMs"].as_f64())
                    .unwrap_or(3000.);
            }
        }
        if !self.stagecraft.ticking {
            self.stagecraft.ticking = true;
            self.stagecraft.last = Some(Instant::now());
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    let Ok(true) = this.update(cx, |this, cx| this.tick(cx)) else {
                        break;
                    };
                }
            })
            .detach();
        }
    }

    /// Moves the clock on. False once nothing is being played.
    fn tick(&mut self, cx: &mut Context<Self>) -> bool {
        let now = Instant::now();
        let elapsed = self
            .stagecraft
            .last
            .replace(now)
            .map_or(0., |last| now.duration_since(last).as_secs_f64() * 1000.)
            .min(200.);
        let Some(staging) = self.staging() else {
            self.stagecraft.ticking = false;
            return false;
        };
        let video = self.playback.as_ref().map(|(_, view, _)| view.clone());
        let (Some(open), Some(play)) = (&self.open, &mut self.play) else {
            return false;
        };
        let story = &open.story;
        match play.waiting.clone() {
            Waiting::Clip if !play.held => {
                // A video keeps its own time; a still runs on this clock.
                let time = video.as_ref().map_or(play.time_ms + elapsed, |view| {
                    view.read(cx).position * 1000.
                });
                let length = story
                    .node(&play.node_id)
                    .map_or(0., |n| n.media.duration_ms);
                if video.is_some() {
                    play.advance(story, time, false);
                } else {
                    play.advance(story, time, time >= length);
                }
                cx.notify();
            }
            Waiting::Choice => {
                if let Some(left) = &mut self.stagecraft.countdown {
                    *left -= elapsed;
                    if *left <= 0. {
                        play.timeout(story);
                        self.stagecraft.countdown = None;
                    }
                    cx.notify();
                }
                if staging.mode == "character_walk" {
                    let direction = KEYS.iter().fold((0., 0.), |sum, &(arrow, letter, x, y)| {
                        let on = self.stagecraft.held.contains(arrow)
                            || self.stagecraft.held.contains(letter);
                        if on { (sum.0 + x, sum.1 + y) } else { sum }
                    });
                    let open_zones = open_zones(play, story);
                    let before = self.stagecraft.walker.clone();
                    let taken =
                        self.stagecraft
                            .walker
                            .step(&staging, &open_zones, direction, elapsed);
                    if let Some(zone) = taken.and_then(|index| staging.zones.get(index)) {
                        play.choose(story, &zone.choice_id);
                    }
                    let walker = &self.stagecraft.walker;
                    if (before.x, before.y, before.waiting) != (walker.x, walker.y, walker.waiting)
                    {
                        cx.notify();
                    }
                }
            }
            Waiting::Qte(_) if self.stagecraft.window_ms > 0. => {
                self.stagecraft.window_ms -= elapsed;
                if self.stagecraft.window_ms <= 0. {
                    play.answer_qte(story, false);
                    self.stagecraft.taps = 0;
                }
                cx.notify();
            }
            _ => {}
        }
        // A clip waiting on the viewer is held where it is.
        if let Some(view) = video {
            let paused = self
                .play
                .as_ref()
                .is_some_and(|p| p.held || p.waiting != Waiting::Clip);
            view.update(cx, |view, cx| view.set_paused(paused, cx));
        }
        true
    }

    fn tap(&mut self, cx: &mut Context<Self>) {
        let (Some(open), Some(play)) = (&self.open, &mut self.play) else {
            return;
        };
        let Waiting::Qte(id) = &play.waiting else {
            return;
        };
        let needed = open
            .story
            .node(&play.node_id)
            .and_then(|n| event(n, id))
            .and_then(|e| e["qte"]["requiredTaps"].as_u64())
            .unwrap_or(1);
        self.stagecraft.taps += 1;
        if self.stagecraft.taps >= needed {
            play.answer_qte(&open.story, true);
            self.stagecraft.taps = 0;
            self.stagecraft.window_ms = 0.;
        }
        cx.notify();
    }

    fn press(&mut self, event_: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = event_.keystroke.key.to_lowercase();
        let Some((open, play)) = self.open.as_ref().zip(self.play.as_ref()) else {
            return;
        };
        if let Waiting::Qte(id) = &play.waiting {
            let wanted = open
                .story
                .node(&play.node_id)
                .and_then(|n| event(n, id))
                .and_then(|e| e["qte"]["key"].as_str())
                .unwrap_or("space")
                .to_lowercase();
            let pressed = if key == "space" { " " } else { key.as_str() };
            if !event_.is_held && (pressed == wanted || key == wanted) {
                self.tap(cx);
            }
            return;
        }
        // Number keys take the choices in order.
        if play.waiting == Waiting::Choice
            && let Ok(number) = key.parse::<usize>()
            && let Some((choice, true)) = play.choices(&open.story).get(number.wrapping_sub(1))
        {
            let id = choice.id.clone();
            return self.act(move |play, story| play.choose(story, &id), cx);
        }
        self.stagecraft.held.insert(key);
    }

    /// What lies over the picture: hotspots, zones, the character, prompts.
    fn overlay(&self, open: &Open, play: &Play, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let story = &open.story;
        let Some(node) = story.node(&play.node_id) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(hotspot) = play.hotspot.as_ref().and_then(|id| event(node, id)) {
            let data = &hotspot["hotspot"];
            let x = data["xPct"].as_f64().unwrap_or(50.);
            let y = data["yPct"].as_f64().unwrap_or(50.);
            let label = data["label"].as_str().unwrap_or("?").to_owned();
            out.push(
                at(x, y, 240., 40.)
                    .child(
                        marker(label, true, 0.)
                            .id("hotspot")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.act(|play, story| play.click_hotspot(story), cx);
                            })),
                    )
                    .into_any_element(),
            );
        }
        if play.waiting != Waiting::Choice {
            return out;
        }
        let staging = staging::of(story, node);
        let choices = play.choices(story);
        let find = |id: &str| choices.iter().find(|(c, _)| c.id == id);
        match staging.mode.as_str() {
            "scene_hotspots" | "character_walk" => {
                for (index, zone) in staging.zones.iter().enumerate() {
                    let Some(&(choice, enabled)) = find(&zone.choice_id) else {
                        continue;
                    };
                    let progress = self
                        .stagecraft
                        .walker
                        .waiting
                        .filter(|w| w.0 == index)
                        .map_or(0., |w| w.1);
                    let id = choice.id.clone();
                    let walking = staging.mode == "character_walk";
                    let (x, y) = (zone.x, zone.y);
                    out.push(
                        at(x, y, 260., 40.)
                            .child(
                                marker(choice.label.clone(), enabled, progress)
                                    .id(("zone", index))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if walking {
                                            this.stagecraft.walker.target = Some((x, y));
                                        } else {
                                            let id = id.clone();
                                            this.act(
                                                move |play, story| play.choose(story, &id),
                                                cx,
                                            );
                                        }
                                    })),
                            )
                            .into_any_element(),
                    );
                }
                if staging.mode == "character_walk" {
                    let walker = &self.stagecraft.walker;
                    let name = staging.name.clone().unwrap_or_else(|| t("You").into());
                    out.push(
                        at(walker.x, walker.y, 120., 66.)
                            .v_flex()
                            .child(
                                div()
                                    .size(px(38.))
                                    .rounded_full()
                                    .border_2()
                                    .border_color(gpui_kit::white())
                                    .bg(gpui_kit::rgb(0x22d3ee))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        theme::icon("person-standing")
                                            .text_color(gpui_kit::rgb(0x111111)),
                                    ),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .rounded_full()
                                    .bg(rgba(0x000000a0))
                                    .text_color(gpui_kit::white())
                                    .text_xs()
                                    .child(name),
                            )
                            .into_any_element(),
                    );
                }
            }
            "prop_drag" => {
                let (x, y) = staging.target;
                let label = staging
                    .target_label
                    .clone()
                    .unwrap_or_else(|| t("Drop here").into());
                out.push(
                    at(x, y, 170., 110.)
                        .child(
                            div()
                                .id("drop")
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(16.))
                                .border_2()
                                .border_dashed()
                                .border_color(gpui_kit::white())
                                .bg(rgba(0x00000070))
                                .text_color(gpui_kit::white())
                                .text_sm()
                                .drag_over::<Prop>(|style, _, _, _| style.bg(rgba(0xff7a5970)))
                                .on_drop(cx.listener(|this, prop: &Prop, _, cx| {
                                    let id = prop.0.clone();
                                    this.act(move |play, story| play.choose(story, &id), cx);
                                }))
                                .child(label),
                        )
                        .into_any_element(),
                );
            }
            _ => {}
        }
        out
    }

    /// The buttons and cards under the picture.
    fn answers(&self, open: &Open, play: &Play, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let story = &open.story;
        let Some(node) = story.node(&play.node_id) else {
            return Vec::new();
        };
        match &play.waiting {
            Waiting::Clip => vec![
                theme::pill("continue", "skip-forward", "Continue")
                    .primary()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.act(
                            |play, story| {
                                if play.held {
                                    play.resume();
                                } else {
                                    play.finish_clip(story);
                                }
                            },
                            cx,
                        );
                    }))
                    .into_any_element(),
            ],
            Waiting::Choice => {
                let staging = staging::of(story, node);
                let cards = staging.mode == "prop_drag";
                if !staging.buttons && !cards {
                    return Vec::new();
                }
                play.choices(story)
                    .into_iter()
                    .enumerate()
                    .map(|(index, (choice, enabled))| {
                        let id = choice.id.clone();
                        let label = match (&choice.locked_hint, enabled) {
                            (Some(hint), false) => format!("{} ({hint})", choice.label),
                            _ => choice.label.clone(),
                        };
                        if cards && enabled {
                            let carried: SharedString = label.clone().into();
                            return theme::panel()
                                .id(("card", index))
                                .px_4()
                                .py_3()
                                .cursor_grab()
                                .text_sm()
                                .child(label)
                                .on_drag(Prop(id.clone()), move |_, _, _, cx| {
                                    cx.new(|_| Carried(carried.clone()))
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let id = id.clone();
                                    this.act(move |play, story| play.choose(story, &id), cx);
                                }))
                                .into_any_element();
                        }
                        Button::new(("choice", index))
                            .label(theme::shared(label))
                            .disabled(!enabled)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let id = id.clone();
                                this.act(move |play, story| play.choose(story, &id), cx);
                            }))
                            .into_any_element()
                    })
                    .collect()
            }
            Waiting::Qte(id) => {
                let qte = event(node, id).map_or(&Value::Null, |e| &e["qte"]);
                let prompt = qte["prompt"].as_str().unwrap_or("!");
                let key = match qte["key"].as_str().unwrap_or("Space") {
                    " " => "Space",
                    key => key,
                };
                let needed = qte["requiredTaps"].as_u64().unwrap_or(1);
                vec![
                    Button::new("qte")
                        .primary()
                        .label(format!(
                            "{prompt}  [{}]  {}/{needed}  {:.1}s",
                            key.to_uppercase(),
                            self.stagecraft.taps,
                            (self.stagecraft.window_ms / 1000.).max(0.)
                        ))
                        .on_click(cx.listener(|this, _, _, cx| this.tap(cx)))
                        .into_any_element(),
                ]
            }
            Waiting::Ended => vec![
                div()
                    .font_bold()
                    .child(node.ending.as_ref().map_or_else(
                        || t("The end").to_owned(),
                        |e| tf("Ending: {}", &[&e.title]),
                    ))
                    .into_any_element(),
            ],
        }
    }

    pub(super) fn player(
        &self,
        open: &Open,
        play: &Play,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let story: &Story = &open.story;
        let node = story.node(&play.node_id).cloned().unwrap_or_default();
        let staging = staging::of(story, &node);
        let picture = node.media.picture().map(|p| open.root.join(p));
        let variables: Vec<_> = story
            .variables
            .iter()
            .map(|v| {
                let value = play.variables.get(&v.id).cloned().unwrap_or(Value::Null);
                let shown = value
                    .as_f64()
                    .map_or_else(|| value.to_string(), |n| format!("{n}"));
                theme::panel()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .child(format!("{}: {shown}", v.name))
            })
            .collect();
        let (width, height) = size(&story.aspect_ratio, window);
        let area = self.stagecraft.area.clone();
        let walking = staging.mode == "character_walk" && play.waiting == Waiting::Choice;
        let question = (play.waiting == Waiting::Choice).then(|| {
            let prompt = staging.prompt.clone().unwrap_or_else(|| {
                t(match staging.mode.as_str() {
                    "character_walk" => "Walk with WASD, the arrows or a click.",
                    "prop_drag" => "Drag a card onto the target.",
                    "scene_hotspots" => "Click a spot on the picture.",
                    _ => "Choose.",
                })
                .into()
            });
            match self.stagecraft.countdown {
                Some(left) => format!("{prompt}  {:.0}s", (left / 1000.).ceil().max(0.)),
                None => prompt,
            }
        });
        let scene = div()
            .id("stage")
            .relative()
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .rounded(px(12.))
            .bg(gpui_kit::black())
            .map(|el| match picture {
                _ if self.playback.is_some() => {
                    el.children(self.playback.as_ref().map(|(_, view, _)| view.clone()))
                }
                Some(p) => el.child(img(p).size_full().object_fit(ObjectFit::Cover)),
                None => el.child(
                    div()
                        .p_4()
                        .text_color(rgb(MUTED))
                        .child(t("This scene has no picture yet.")),
                ),
            })
            .child(
                canvas(move |bounds, _, _| area.set(bounds), |_, (), _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .children(self.overlay(open, play, cx))
            .when(walking, |el| {
                el.on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                    let area = this.stagecraft.area.get();
                    let local = event.position() - area.origin;
                    let percent = |v: Pixels, of: Pixels| {
                        f64::from(f32::from(v) / f32::from(of).max(1.) * 100.)
                    };
                    this.stagecraft.walker.target = Some((
                        percent(local.x, area.size.width),
                        percent(local.y, area.size.height),
                    ));
                    cx.notify();
                }))
            });
        div()
            .size_full()
            .v_flex()
            .items_center()
            .p_4()
            .gap_3()
            .track_focus(&self.keys)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| this.press(event, cx)))
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, _| {
                this.stagecraft
                    .held
                    .remove(&event.keystroke.key.to_lowercase());
            }))
            .child(
                div()
                    .w_full()
                    .flex()
                    .justify_between()
                    .child(
                        theme::pill("stop", "x", "Back to the studio").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.play = None;
                                cx.notify();
                            },
                        )),
                    )
                    .child(div().flex().gap_2().children(variables))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                theme::pill("rewind", "undo-2", "Back one scene")
                                    .disabled(play.path.len() < 2)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.playback = None;
                                        this.act(Play::rewind, cx);
                                    })),
                            )
                            .child(theme::pill("restart", "rotate-ccw", "Restart").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.playback = None;
                                    this.stagecraft.scene = None;
                                    this.act(|play, story| *play = Play::start(story), cx);
                                }),
                            )),
                    ),
            )
            .child(div().text_lg().font_bold().child(node.title.clone()))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(scene),
            )
            .children(node.dialogue.clone().map(|d| div().text_center().child(d)))
            .children(
                play.feedback
                    .clone()
                    .map(|f| div().text_sm().text_color(rgb(MUTED)).child(f)),
            )
            .children(question.map(|q| div().text_sm().text_color(rgb(MUTED)).child(q)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .justify_center()
                    .children(self.answers(open, play, cx)),
            )
    }
}

/// Which of the scene's zones can be taken, in the zones' order.
fn open_zones(play: &Play, story: &Story) -> Vec<bool> {
    let choices = play.choices(story);
    story
        .node(&play.node_id)
        .map(|node| {
            node.choices
                .iter()
                .map(|c| choices.iter().any(|(open, can)| open.id == c.id && *can))
                .collect()
        })
        .unwrap_or_default()
}
