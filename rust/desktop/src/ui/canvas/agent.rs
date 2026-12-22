//! The chat with the server's agent about this canvas. The agent asks before
//! it runs anything that can spend money.

use crate::ui::theme::rgb;
use rustyvision::i18n::{t, tf};
use rustyvision::prefs;
use std::time::Duration;

use gpui_kit::component::button::*;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::text::TextView;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rustyvision::{
    api::{Api, Turn},
    model::{Model, Session, Skill},
    voice::Recording,
};

use serde_json::Value;

use crate::ui::theme::{self, ACTIVE, BORDER_STRONG, MUTED, RAISED, RED};

const POLL: Duration = Duration::from_secs(1);
const SUGGESTIONS: [&str; 4] = [
    "Plan a storyboard from one sentence",
    "Design the characters and locations",
    "Fill in the canvas and prepare every shot",
    "Read my local scripts and assets",
];

/// `opentv_run_node` as `Run node`.
fn tool_label(name: &str) -> String {
    let name = name.strip_prefix("opentv_").unwrap_or(name);
    crate::ui::templates::title(name)
}

/// Which list the composer has open.
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Model,
    Skill,
}

/// The agent may have changed the canvas.
pub struct Changed;

pub struct Agent {
    api: Api,
    project: String,
    canvas: String,
    sessions: Vec<Session>,
    session: Option<Session>,
    /// The selected node's id and label, sent with each message.
    selection: Option<(String, String)>,
    input: Entity<TextareaState>,
    show_sessions: bool,
    polling: bool,
    /// A request is on its way. The first one starts the agent and is slow.
    waiting: bool,
    models: Vec<Model>,
    skills: Vec<Skill>,
    /// What the next message carries besides its text.
    model: Option<String>,
    skill: Option<String>,
    attachments: Vec<Value>,
    auto_run: bool,
    /// The microphone, while it is on.
    recording: Option<Recording>,
    pick: Option<Pick>,
    error: SharedString,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

impl EventEmitter<Changed> for Agent {}

impl Agent {
    pub fn new(
        api: Api,
        project: &str,
        canvas: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 6)
                .placeholder(t("Describe what you need"))
        });
        let subscription = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter {
                secondary: false, ..
            } = event
            {
                this.send(window, cx);
            }
        });
        let this = Self {
            api: api.clone(),
            project: project.to_owned(),
            canvas: canvas.to_owned(),
            sessions: Vec::new(),
            session: None,
            selection: None,
            input,
            show_sessions: false,
            polling: false,
            waiting: false,
            models: Vec::new(),
            skills: Vec::new(),
            model: None,
            skill: None,
            attachments: Vec::new(),
            recording: None,
            auto_run: false,
            pick: None,
            error: "".into(),
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        };
        let choices = api.clone();
        cx.spawn(async move |this, cx| {
            let listed = cx
                .background_spawn(async move {
                    Ok::<_, anyhow::Error>((choices.models()?, choices.skills()?))
                })
                .await;
            this.update(cx, |this, cx| {
                match listed {
                    Ok((mut models, mut skills)) => {
                        models.retain(|m| m.modality == "text");
                        skills.retain(|s| s.enabled);
                        this.models = models;
                        this.skills = skills;
                    }
                    Err(error) => this.error = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
        let (project, canvas) = (project.to_owned(), canvas.to_owned());
        cx.spawn(async move |this, cx| {
            let listed = cx
                .background_spawn(async move {
                    let mut sessions = api.sessions(&project, &canvas)?;
                    sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
                    let latest = match sessions.first() {
                        Some(first) => Some(api.session(&project, &first.id)?),
                        None => None,
                    };
                    Ok::<_, anyhow::Error>((sessions, latest))
                })
                .await;
            this.update(cx, |this, cx| {
                match listed {
                    Ok((sessions, latest)) => {
                        this.sessions = sessions;
                        this.session = latest;
                        this.poll(cx);
                    }
                    Err(error) => this.error = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
        this
    }

    pub fn set_selection(&mut self, selection: Option<(String, String)>, cx: &mut Context<Self>) {
        if self.selection != selection {
            self.selection = selection;
            cx.notify();
        }
    }

    /// Follows a working session until it goes quiet.
    fn poll(&mut self, cx: &mut Context<Self>) {
        if self.polling || !self.session.as_ref().is_some_and(Session::busy) {
            return;
        }
        self.polling = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let Ok(Some((api, project, id))) = this.update(cx, |this, _| {
                    let id = this.session.as_ref()?.id.clone();
                    Some((this.api.clone(), this.project.clone(), id))
                }) else {
                    break;
                };
                let read = cx
                    .background_spawn(async move { api.session(&project, &id) })
                    .await;
                let again = this.update(cx, |this, cx| {
                    cx.emit(Changed);
                    cx.notify();
                    match read {
                        Ok(session) => {
                            let busy = session.busy();
                            // Another chat may have been opened meanwhile.
                            if this.session.as_ref().is_some_and(|s| s.id == session.id) {
                                this.session = Some(session);
                                this.scroll.scroll_to_bottom();
                            }
                            busy
                        }
                        Err(error) => {
                            this.error = format!("{error:#}").into();
                            false
                        }
                    }
                });
                if !matches!(again, Ok(true)) {
                    break;
                }
            }
            this.update(cx, |this, _| this.polling = false).ok();
        })
        .detach();
    }

    /// Runs a request that answers with the session to show.
    fn request(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(Api, String) -> anyhow::Result<Session> + Send + 'static,
    ) {
        let (api, project) = (self.api.clone(), self.project.clone());
        self.error = "".into();
        self.waiting = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let done = cx.background_spawn(async move { work(api, project) }).await;
            this.update(cx, |this, cx| {
                this.waiting = false;
                match done {
                    Ok(session) => {
                        if this.sessions.iter().all(|s| s.id != session.id) {
                            this.sessions.insert(0, session.clone());
                        }
                        this.session = Some(session);
                        this.scroll.scroll_to_bottom();
                        this.poll(cx);
                        cx.emit(Changed);
                    }
                    Err(error) => this.error = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let content = self.input.read(cx).value().trim().to_owned();
        if content.is_empty() || self.waiting {
            return;
        }
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        let (canvas, current) = (
            self.canvas.clone(),
            self.session.as_ref().map(|s| s.id.clone()),
        );
        let turn = Turn {
            content,
            selected: self.selection.iter().map(|(id, _)| id.clone()).collect(),
            auto_run: self.auto_run,
            model: self.model.clone(),
            skills: self.skill.take().into_iter().collect(),
            attachments: std::mem::take(&mut self.attachments),
            follow_up: prefs::get("follow-up", "steer"),
        };
        self.pick = None;
        self.request(cx, move |api, project| {
            let id = match current {
                Some(id) => id,
                None => api.create_session(&project, &canvas)?.id,
            };
            api.send_message(&project, &id, &canvas, &turn)?;
            api.session(&project, &id)
        });
    }

    /// Fills the composer from outside. Without a skill the text is sent.
    pub fn prepare(
        &mut self,
        prompt: &str,
        skill: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let send = skill.is_none();
        self.skill = skill;
        let prompt = prompt.to_owned();
        self.input
            .update(cx, |input, cx| input.set_value(prompt, window, cx));
        if send {
            self.send(window, cx);
        }
        cx.notify();
    }

    /// Starts the microphone, or stops it and writes what was said.
    fn speak(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut recording) = self.recording.take() else {
            match Recording::start() {
                Ok(recording) => {
                    self.recording = Some(recording);
                    self.error = "".into();
                }
                Err(error) => self.error = format!("{error:#}").into(),
            }
            cx.notify();
            return;
        };
        let api = self.api.clone();
        cx.spawn_in(window, async move |this, cx| {
            let heard = cx
                .background_spawn(async move { api.transcribe(recording.stop()?) })
                .await;
            this.update_in(cx, |this, window, cx| {
                match heard {
                    Ok(text) => {
                        let written = this.input.read(cx).value().to_string();
                        let joined = format!("{written} {}", text.trim()).trim().to_owned();
                        this.input
                            .update(cx, |input, cx| input.set_value(joined, window, cx));
                    }
                    Err(error) => this.error = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
        cx.notify();
    }

    fn attach(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach".into()),
        });
        let (api, project) = (self.api.clone(), self.project.clone());
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let uploaded = cx
                .background_spawn(async move {
                    paths
                        .iter()
                        .map(|path| Ok(serde_json::to_value(api.upload_asset(&project, path)?)?))
                        .collect::<anyhow::Result<Vec<Value>>>()
                })
                .await;
            this.update(cx, |this, cx| {
                match uploaded {
                    Ok(added) => this.attachments.extend(added),
                    Err(error) => this.error = format!("{error:#}").into(),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn picker(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = |id: ElementId, label: String| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded(px(6.))
                .cursor_pointer()
                .text_sm()
                .hover(|style| style.bg(rgb(ACTIVE)))
                .child(crate::ui::theme::shared(label))
        };
        let rows: Vec<_> = match self.pick? {
            Pick::Model => self
                .models
                .iter()
                .enumerate()
                .map(|(index, model)| {
                    let id = model.id.clone();
                    let label = format!("{} · {}", model.label(), model.provider_id);
                    row(("agent-model", index).into(), label).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.model = Some(id.clone());
                            this.pick = None;
                            cx.notify();
                        },
                    ))
                })
                .collect(),
            Pick::Skill => self
                .skills
                .iter()
                .enumerate()
                .map(|(index, skill)| {
                    let id = skill.id.clone();
                    row(("agent-skill", index).into(), skill.title().to_owned()).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.skill = Some(id.clone());
                            this.pick = None;
                            cx.notify();
                        }),
                    )
                })
                .collect(),
        };
        Some(
            theme::panel()
                .id("agent-picker")
                .max_h(px(220.))
                .overflow_y_scroll()
                .p_1()
                .v_flex()
                .children(rows)
                .into_any_element(),
        )
    }

    /// Attach, skill, model and approval choices under the text box.
    fn composer_bar(&self, busy: bool, cx: &mut Context<Self>) -> Div {
        let current = self
            .model
            .clone()
            .or_else(|| self.session.as_ref().map(|s| s.model_id.clone()))
            .unwrap_or_default();
        let model = self
            .models
            .iter()
            .find(|m| m.id == current)
            .map_or_else(|| t("Model").to_owned(), |m| m.label());
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                theme::tool("attach", "plus", "Attach files")
                    .xsmall()
                    .on_click(cx.listener(|this, _, _, cx| this.attach(cx))),
            )
            .child(
                theme::tool(
                    "speak",
                    if self.recording.is_some() {
                        "square"
                    } else {
                        "mic"
                    },
                    "Speak (sent to your transcription provider)",
                )
                .xsmall()
                .on_click(cx.listener(|this, _, window, cx| this.speak(window, cx))),
            )
            .children(self.recording.is_some().then(|| {
                div()
                    .text_xs()
                    .text_color(rgb(theme::RED))
                    .child(t("Recording…"))
            }))
            .child(
                theme::tool("skill", "sparkles", "Use a skill")
                    .xsmall()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pick = (this.pick != Some(Pick::Skill)).then_some(Pick::Skill);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("agent-model")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .px_1()
                    .text_xs()
                    .cursor_pointer()
                    .child(format!("{model} ⌄"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pick = (this.pick != Some(Pick::Model)).then_some(Pick::Model);
                        cx.notify();
                    })),
            )
            .children(busy.then(|| {
                theme::tool("stop", "square", "Stop")
                    .on_click(cx.listener(|this, _, _, cx| this.stop(cx)))
            }))
            .child(
                theme::tool("send", "send", "Send (Enter)")
                    .on_click(cx.listener(|this, _, window, cx| this.send(window, cx))),
            )
    }

    fn chips(&self, cx: &mut Context<Self>) -> Div {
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
                        .max_w(px(180.))
                        .truncate()
                        .child(crate::ui::theme::shared(label)),
                )
        };
        let files: Vec<_> = self
            .attachments
            .iter()
            .enumerate()
            .map(|(index, file)| {
                chip(file["name"].as_str().unwrap_or("file").to_owned()).child(
                    theme::tool(("unattach", index), "x", "Remove")
                        .xsmall()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if index < this.attachments.len() {
                                this.attachments.remove(index);
                            }
                            cx.notify();
                        })),
                )
            })
            .collect();
        let skill = self.skill.as_ref().map(|id| {
            let name = self
                .skills
                .iter()
                .find(|s| &s.id == id)
                .map_or_else(|| id.clone(), |s| s.title().to_owned());
            chip(format!("✦ {name}")).child(
                theme::tool("drop-skill", "x", "Remove")
                    .xsmall()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.skill = None;
                        cx.notify();
                    })),
            )
        });
        let auto = self.auto_run;
        div()
            .flex()
            .flex_wrap()
            .gap_1()
            .child(
                theme::chip(
                    "permission",
                    if auto {
                        "Runs without asking"
                    } else {
                        "Asks before running"
                    },
                    auto,
                )
                .text_xs()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.auto_run = !this.auto_run;
                    cx.notify();
                })),
            )
            .children(skill)
            .children(files)
    }

    fn queued(&mut self, id: String, send: bool, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_ref().map(|s| s.id.clone()) else {
            return;
        };
        self.request(cx, move |api, project| {
            api.queued(&project, &session, &id, send)?;
            api.session(&project, &session)
        });
    }

    /// The messages waiting their turn, above the composer.
    fn queue(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let waiting = self
            .session
            .as_ref()
            .and_then(|s| s.queued_messages.as_deref())
            .unwrap_or_default();
        waiting
            .iter()
            .enumerate()
            .map(|(index, message)| {
                let (send, drop) = (message.id.clone(), message.id.clone());
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_xs()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(MUTED))
                            .child(message.content.clone()),
                    )
                    .child(
                        theme::tool(("send-now", index), "corner-down-left", "Send now")
                            .xsmall()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.queued(send.clone(), true, cx);
                            })),
                    )
                    .child(
                        theme::tool(("unqueue", index), "x", "Remove")
                            .xsmall()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.queued(drop.clone(), false, cx);
                            })),
                    )
            })
            .collect()
    }

    fn answer(&mut self, approval: String, allow: bool, cx: &mut Context<Self>) {
        let Some(id) = self.session.as_ref().map(|s| s.id.clone()) else {
            return;
        };
        self.request(cx, move |api, project| {
            api.answer_approval(&project, &id, &approval, allow)?;
            api.session(&project, &id)
        });
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.session.as_ref().map(|s| s.id.clone()) else {
            return;
        };
        self.request(cx, move |api, project| {
            api.stop_session(&project, &id)?;
            api.session(&project, &id)
        });
    }

    fn messages(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(session) = self.session.as_ref().filter(|s| !s.messages.is_empty()) else {
            let ideas: Vec<_> = SUGGESTIONS
                .iter()
                .enumerate()
                .map(|(index, &idea)| {
                    let idea = t(idea);
                    div()
                        .id(("idea", index))
                        .py_1()
                        .text_sm()
                        .cursor_pointer()
                        .hover(|style| style.text_color(rgb(MUTED)))
                        .child(format!("•  {idea}"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.input
                                .update(cx, |input, cx| input.set_value(idea, window, cx));
                        }))
                })
                .collect();
            return vec![
                div()
                    .v_flex()
                    .gap_2()
                    .pt(px(140.))
                    .child(theme::icon("sparkles").large())
                    .child(
                        div()
                            .font_bold()
                            .child(t("The agent can plan your whole film")),
                    )
                    .children(ideas)
                    .into_any_element(),
            ];
        };
        session
            .messages
            .iter()
            .filter_map(|message| {
                let tools: Vec<_> = message
                    .tool_calls
                    .iter()
                    .filter_map(|call| {
                        let name = call["name"].as_str()?;
                        let state = call["status"].as_str().unwrap_or("");
                        Some(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child(format!("⚙ {} · {state}", tool_label(name))),
                        )
                    })
                    .collect();
                let mine = message.role == "user";
                let text = matches!(message.role.as_str(), "user" | "assistant" | "system")
                    && !message.content.is_empty();
                (text || !tools.is_empty()).then(|| {
                    div()
                        .v_flex()
                        .gap_1()
                        .children(tools)
                        .children(text.then(|| {
                            let id = ElementId::Name(format!("message-{}", message.id).into());
                            div()
                                .text_sm()
                                .when(mine, |style| {
                                    style.ml_6().p_2().rounded(px(10.)).bg(rgb(RAISED))
                                })
                                .child(TextView::markdown(id, message.content.clone()))
                        }))
                        .into_any_element()
                })
            })
            .collect()
    }
}

impl Render for Agent {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.session.as_ref().is_some_and(Session::busy);
        let working = busy || self.waiting;
        let title = self
            .session
            .as_ref()
            .map(|s| s.title.clone())
            .filter(|t| !t.is_empty() && t != "New director chat" && t != "New Session")
            .unwrap_or_else(|| t("New chat").to_owned());
        let sessions: Vec<_> = self
            .sessions
            .iter()
            .enumerate()
            .map(|(index, session)| {
                let id = session.id.clone();
                let label = format!(
                    "Chat {} · {}",
                    self.sessions.len() - index,
                    session.updated_at.get(..16).unwrap_or("").replace('T', " ")
                );
                div()
                    .id(("session", index))
                    .px_3()
                    .py_1()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_sm()
                    .hover(|style| style.bg(rgb(ACTIVE)))
                    .child(crate::ui::theme::shared(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.show_sessions = false;
                        let id = id.clone();
                        this.request(cx, move |api, project| api.session(&project, &id));
                    }))
            })
            .collect();
        let approvals: Vec<_> = self
            .session
            .iter()
            .flat_map(|s| s.approvals.iter().flatten())
            .enumerate()
            .map(|(index, approval)| {
                let (allow, deny) = (approval.id.clone(), approval.id.clone());
                theme::panel()
                    .p_2()
                    .v_flex()
                    .gap_1()
                    .border_color(rgb(BORDER_STRONG))
                    .child(div().text_sm().font_bold().child(approval.title.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(approval.detail.chars().take(400).collect::<String>()),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new(("allow", index))
                                    .primary()
                                    .small()
                                    .label(t("Allow"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.answer(allow.clone(), true, cx);
                                    })),
                            )
                            .child(
                                Button::new(("deny", index))
                                    .small()
                                    .label(t("Deny"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.answer(deny.clone(), false, cx);
                                    })),
                            ),
                    )
            })
            .collect();
        let turn_error = self
            .session
            .as_ref()
            .and_then(|s| s.turn_error.as_ref())
            .and_then(|e| e["message"].as_str())
            .map(str::to_owned);
        theme::panel()
            .size_full()
            .v_flex()
            .gap_2()
            .p_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_bold()
                            .child(crate::ui::theme::shared(title)),
                    )
                    .child(
                        theme::tool("sessions", "list", "Chat history")
                            .xsmall()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_sessions = !this.show_sessions;
                                cx.notify();
                            })),
                    )
                    .child(
                        theme::tool("new-chat", "plus", "New chat")
                            .xsmall()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.session = None;
                                this.error = "".into();
                                cx.notify();
                            })),
                    ),
            )
            .children(self.show_sessions.then(|| {
                div()
                    .id("session-list")
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .v_flex()
                    .children(sessions)
            }))
            .child(
                div()
                    .id("messages")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .v_flex()
                    .gap_3()
                    .children(self.messages(cx)),
            )
            .children(approvals)
            .children(
                turn_error
                    .into_iter()
                    .chain((!self.error.is_empty()).then(|| self.error.to_string()))
                    .map(|error| div().text_xs().text_color(rgb(RED)).child(error)),
            )
            .children(working.then(|| div().text_xs().text_color(rgb(MUTED)).child(t("Working…"))))
            .children(self.selection.as_ref().map(|(_, label)| {
                div()
                    .text_xs()
                    .text_color(rgb(theme::GREEN))
                    .child(tf("Selected: {}", &[&label]))
            }))
            .children(self.picker(cx))
            .children(self.queue(cx))
            .child(self.chips(cx))
            .child(
                div()
                    .border_1()
                    .border_color(rgb(BORDER_STRONG))
                    .rounded(px(12.))
                    .p_1()
                    .child(Textarea::new(&self.input).appearance(false))
                    .child(self.composer_bar(busy, cx)),
            )
    }
}
