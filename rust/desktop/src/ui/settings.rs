//! Providers and keys, generation defaults, and where data lives.

use crate::ui::theme::rgb;
use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::i18n::{self, t, tf};
use rustyvision::prefs;
use rustyvision::{
    api::Api,
    art,
    model::{Account, Model, Provider},
    sidecar::DataDirs,
};
use serde_json::{Value, json};
use std::time::Duration;

use super::theme::{self, ACTIVE, MUTED, TEXT};

/// Providers the server lists by itself; removing one would only confuse.
const BUILT_IN: [&str; 15] = [
    "codex",
    "elevenlabs",
    "chatgpt",
    "magnific",
    "atlascloud",
    "runway_upscale",
    "fal",
    "wavespeed",
    "openrouter",
    "new-api",
    "openai",
    "gemini",
    "deepseek",
    "comfyui",
    "openai-compatible",
];
const RATIOS: [&str; 5] = ["16:9", "9:16", "1:1", "4:3", "3:4"];
const RESOLUTIONS: [&str; 3] = ["480p", "720p", "1080p"];
const MODALITIES: [(&str, &str); 4] = [
    ("text", "Text"),
    ("image", "Image"),
    ("video", "Video"),
    ("audio", "Audio"),
];

#[derive(Clone, Copy, PartialEq)]
enum Section {
    Providers,
    Defaults,
    About,
}

struct Row {
    provider: Provider,
    key: Entity<InputState>,
    base_url: Entity<InputState>,
    /// The id and kind of a model being declared, for custom providers.
    model: Entity<InputState>,
    modality: &'static str,
    status: SharedString,
    /// Set for providers that are signed in to, once the server has answered.
    account: Option<Account>,
}

pub struct Settings {
    api: Api,
    dirs: DataDirs,
    section: Section,
    rows: Vec<Row>,
    models: Vec<Model>,
    settings: Value,
    new_name: Entity<InputState>,
    new_url: Entity<InputState>,
    status: SharedString,
}

/// The kinds of provider that are signed in to instead of given a key.
const SIGN_IN: [&str; 2] = ["mcp-account", "chatgpt-plan"];
const CHATGPT: &str = "chatgpt-plan";
/// Runs through a command-line tool, so it has no key or address.
const CODEX: &str = "codex-cli";
const CHATGPT_USAGE: &str = "https://chatgpt.com/settings/usage";
/// How often and how long to ask whether the browser sign-in has finished.
const POLL: Duration = Duration::from_secs(2);
const POLLS: u32 = 150;

/// The provider's mark on a white tile, which keeps dark marks visible on any
/// theme. One without a mark shows its initial.
fn logo(provider: &Provider) -> Div {
    let tile = div()
        .size(px(28.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(7.))
        .bg(gpui_kit::white());
    match art::provider(&provider.id) {
        Some(path) => tile.child(img(path).size(px(18.))),
        None => tile
            .text_sm()
            .font_bold()
            .text_color(gpui_kit::black())
            .child(
                provider
                    .name
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_default(),
            ),
    }
}

fn status_line(row: &Row) -> Option<Div> {
    (!row.status.is_empty()).then(|| {
        div()
            .text_sm()
            .text_color(rgb(MUTED))
            .child(row.status.clone())
    })
}

/// A choice kept by this app alone.
fn local(
    title: &'static str,
    key: &'static str,
    otherwise: &str,
    options: &[(&'static str, &'static str)],
    cx: &mut Context<Settings>,
) -> Div {
    let current = prefs::get(key, otherwise);
    let chips: Vec<_> = options
        .iter()
        .enumerate()
        .map(|(index, &(value, name))| {
            theme::chip((key, index), name, current == value).on_click(cx.listener(
                move |this, _, _, cx| {
                    if let Err(error) = prefs::set(key, value) {
                        this.status = error.to_string().into();
                    }
                    cx.notify();
                },
            ))
        })
        .collect();
    div()
        .v_flex()
        .gap_2()
        .child(div().font_bold().child(crate::ui::theme::shared(title)))
        .child(div().flex().flex_wrap().gap_2().children(chips))
}

impl Settings {
    pub fn new(api: Api, dirs: DataDirs, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let new_name = cx.new(|cx| InputState::new(window, cx).placeholder(t("Name")));
        let new_url = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t("Base URL, such as https://host/v1"))
        });
        let mut this = Self {
            api,
            dirs,
            section: Section::Providers,
            rows: Vec::new(),
            models: Vec::new(),
            settings: Value::Null,
            new_name,
            new_url,
            status: t("Loading…").into(),
        };
        this.reload(window, cx);
        this
    }

    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn_in(window, async move |this, cx| {
            let listed = cx
                .background_spawn(async move {
                    Ok::<_, anyhow::Error>((api.providers()?, api.models()?, api.settings()?))
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                match listed {
                    Ok((providers, models, settings)) => {
                        this.status = "".into();
                        this.models = models;
                        this.settings = settings;
                        this.rows = providers
                            .into_iter()
                            .map(|provider| {
                                let url = provider.base_url.clone().unwrap_or_default();
                                let hint = if provider.has_api_key {
                                    "Key saved. Type to replace it."
                                } else {
                                    "API key"
                                };
                                Row {
                                    key: cx.new(|cx| {
                                        InputState::new(window, cx)
                                            .masked(true)
                                            .placeholder(crate::ui::theme::shared(hint))
                                    }),
                                    base_url: cx.new(|cx| {
                                        InputState::new(window, cx)
                                            .placeholder(t("Base URL"))
                                            .default_value(url)
                                    }),
                                    model: cx.new(|cx| {
                                        InputState::new(window, cx).placeholder(t(
                                            "Model id the server does not recognise",
                                        ))
                                    }),
                                    modality: "video",
                                    account: None,
                                    status: provider
                                        .credential_error
                                        .clone()
                                        .unwrap_or_default()
                                        .into(),
                                    provider,
                                }
                            })
                            .collect();
                        this.load_accounts(cx);
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    fn load_accounts(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .rows
            .iter()
            .filter(|row| SIGN_IN.contains(&row.provider.kind.as_str()))
            .map(|row| row.provider.id.clone())
            .collect();
        for id in ids {
            let api = self.api.clone();
            cx.spawn(async move |this, cx| {
                let asked = id.clone();
                let answer = cx
                    .background_spawn(async move { api.account(&asked) })
                    .await;
                this.update(cx, |this, cx| this.show_account(&id, answer, cx))
            })
            .detach();
        }
    }

    fn show_account(&mut self, id: &str, answer: anyhow::Result<Account>, cx: &mut Context<Self>) {
        let Some(row) = self.rows.iter_mut().find(|row| row.provider.id == id) else {
            return;
        };
        match answer {
            Ok(account) => {
                row.status = account.error.clone().unwrap_or_default().into();
                row.account = Some(account);
            }
            Err(error) => row.status = format!("{error:#}").into(),
        }
        cx.notify();
    }

    /// Opens the provider's sign-in page, then waits for the server to hear back.
    fn sign_in(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn_in(window, async move |this, cx| {
            let (asking, asked) = (api.clone(), id.clone());
            let page = cx
                .background_spawn(async move { asking.sign_in(&asked) })
                .await;
            let page = match page {
                Ok(page) => page,
                Err(error) => {
                    return this.update(cx, |this, cx| this.show_account(&id, Err(error), cx));
                }
            };
            this.update(cx, |this, cx| {
                cx.open_url(&page);
                let waiting = Account {
                    pending: true,
                    ..Default::default()
                };
                this.show_account(&id, Ok(waiting), cx);
            })?;
            for _ in 0..POLLS {
                cx.background_executor().timer(POLL).await;
                let (asking, asked) = (api.clone(), id.clone());
                let answer = cx
                    .background_spawn(async move { asking.account(&asked) })
                    .await;
                if !matches!(&answer, Ok(account) if account.pending) {
                    let done = matches!(&answer, Ok(account) if account.signed_in);
                    return this.update_in(cx, |this, window, cx| {
                        // Signing in turns the provider on and adds its models.
                        if done {
                            this.reload(window, cx);
                        } else {
                            this.show_account(&id, answer, cx);
                        }
                    });
                }
            }
            Ok(())
        })
        .detach();
    }

    fn account_row(&self, index: usize, row: &Row, cx: &mut Context<Self>) -> Div {
        let id = row.provider.id.clone();
        let line = div().flex().gap_2().items_center();
        let note = |text: SharedString| div().text_sm().text_color(rgb(MUTED)).child(text);
        let Some(account) = &row.account else {
            return line.child(note(t("Loading…").into()));
        };
        if account.pending {
            return line
                .child(note(t("Waiting for the browser…").into()))
                .child(
                    Button::new(("sign-in", index))
                        .label(t("Try again"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.sign_in(id.clone(), window, cx)
                        })),
                );
        }
        let chatgpt = row.provider.kind == CHATGPT;
        if !account.signed_in {
            let (hint, label) = if chatgpt {
                (
                    t("Sign in to use your ChatGPT plan for text."),
                    tf("Continue with {}", &[&row.provider.name]),
                )
            } else {
                (
                    t("Sign in to use the credits on your own account."),
                    tf("Sign in with {}", &[&row.provider.name]),
                )
            };
            return line.child(div().flex_1().child(note(hint.into()))).child(
                Button::new(("sign-in", index))
                    .primary()
                    .label(label)
                    .on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.sign_in(id.clone(), window, cx)
                        }),
                    ),
            );
        }
        let sign_out = Button::new(("sign-out", index))
            .label(t("Sign out"))
            .on_click(cx.listener({
                let id = id.clone();
                move |this, _, window, cx| {
                    let id = id.clone();
                    this.run(window, cx, move |api| api.sign_out(&id));
                }
            }));
        if chatgpt {
            return line
                .child(div().flex_1().child(note(
                    t("Text requests count against your ChatGPT plan.").into(),
                )))
                .child(
                    Button::new(("usage", index))
                        .label(t("Usage"))
                        .on_click(|_, _, cx| cx.open_url(CHATGPT_USAGE)),
                )
                .child(sign_out);
        }
        let balance = account.credits.map(|credits| {
            let credits = format!("{credits:.0}");
            match &account.plan {
                Some(plan) => tf("{} · {} credits left", &[plan, &credits]),
                None => tf("{} credits left", &[&credits]),
            }
        });
        line.child(
            div()
                .flex_1()
                .child(note(balance.unwrap_or_default().into())),
        )
        .child(note(t("Show all models").into()))
        .child(
            Switch::new(("show-all", index))
                .checked(row.provider.show_all_models)
                .on_click(cx.listener(move |this, on: &bool, window, cx| {
                    let (id, on) = (id.clone(), *on);
                    this.run(window, cx, move |api| api.set_show_all_models(&id, on));
                })),
        )
        .child(
            Button::new(("refresh", index))
                .label(t("Refresh"))
                .on_click(cx.listener(|this, _, _, cx| this.load_accounts(cx))),
        )
        .child(sign_out)
    }

    /// Runs one request, then reloads everything.
    fn run(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(Api) -> anyhow::Result<()> + Send + 'static,
    ) {
        let api = self.api.clone();
        cx.spawn_in(window, async move |this, cx| {
            let done = cx.background_spawn(async move { work(api) }).await;
            this.update_in(cx, |this, window, cx| match done {
                Ok(()) => this.reload(window, cx),
                Err(error) => {
                    this.status = format!("{error:#}").into();
                    cx.notify();
                }
            })
        })
        .detach();
    }

    /// Saves the row's key and URL, then optionally tests the connection.
    fn save(&mut self, index: usize, test: bool, window: &mut Window, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let Some(row) = self.rows.get_mut(index) else {
            return;
        };
        let id = row.provider.id.clone();
        let key = row.key.read(cx).value().trim().to_owned();
        let url = row.base_url.read(cx).value().trim().to_owned();
        row.status = if test { "Testing…" } else { "Saving…" }.into();
        row.key
            .update(cx, |input, cx| input.set_value("", window, cx));
        let typed_key = !key.is_empty();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    api.save_provider(&id, &key, &url)?;
                    let message = if test {
                        api.test_provider(&id)?
                    } else {
                        t("Saved").to_owned()
                    };
                    Ok::<_, anyhow::Error>((message, api.models()?))
                })
                .await;
            this.update(cx, |this, cx| {
                let Some(row) = this.rows.get_mut(index) else {
                    return;
                };
                match result {
                    Ok((message, models)) => {
                        row.provider.enabled = true;
                        row.provider.has_api_key |= typed_key;
                        row.status = message.into();
                        this.models = models;
                    }
                    Err(error) => row.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
        cx.notify();
    }

    fn declare(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let model = row.model.read(cx).value().trim().to_owned();
        if model.is_empty() {
            return;
        }
        let (provider, modality) = (row.provider.id.clone(), row.modality);
        self.run(window, cx, move |api| {
            api.declare_model(&provider, &model, modality)
        });
    }

    fn model_row(&self, index: usize, row: &Row, cx: &mut Context<Self>) -> Div {
        let kinds: Vec<_> = MODALITIES
            .iter()
            .map(|&(kind, label)| {
                theme::chip((kind, index), label, row.modality == kind).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Some(row) = this.rows.get_mut(index) {
                            row.modality = kind;
                        }
                        cx.notify();
                    },
                ))
            })
            .collect();
        let declared: Vec<String> = row
            .provider
            .custom_models
            .iter()
            .filter_map(|m| {
                Some(format!(
                    "{} ({})",
                    m["id"].as_str()?,
                    m["modality"].as_str()?
                ))
            })
            .collect();
        div()
            .v_flex()
            .gap_1()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(Input::new(&row.model)))
                    .children(kinds)
                    .child(
                        Button::new(("declare", index))
                            .label(t("Add model"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.declare(index, window, cx)
                            })),
                    ),
            )
            .children((!declared.is_empty()).then(|| {
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(tf("Declared: {}", &[&declared.join(", ")]))
            }))
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_name.read(cx).value().trim().to_owned();
        let url = self.new_url.read(cx).value().trim().to_owned();
        if name.is_empty() || url.is_empty() {
            self.status = t("A custom provider needs a name and a base URL.").into();
            cx.notify();
            return;
        }
        let id: String = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        for input in [&self.new_name, &self.new_url] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.run(window, cx, move |api| api.add_provider(&id, &name, &url));
    }

    fn set(&mut self, patch: Value, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, move |api| api.save_settings(&patch).map(drop));
    }

    fn providers_view(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let heading = |title: &'static str, hint: &'static str| {
            div()
                .v_flex()
                .gap_1()
                .pt_2()
                .child(div().font_bold().child(t(title)))
                .child(div().text_sm().text_color(rgb(MUTED)).child(t(hint)))
                .into_any_element()
        };
        let mut out = vec![heading(
            "Sign-in providers (OAuth)",
            "Use the plan or credits on your own account. No key to paste.",
        )];
        for (index, row) in self.rows.iter().enumerate() {
            if SIGN_IN.contains(&row.provider.kind.as_str()) {
                out.push(self.sign_in_card(index, row, cx));
            }
        }
        out.push(heading(
            "API key providers (pay as you go)",
            "Keys are encrypted for your Windows account. Keys set in your environment variables, such as GEMINI_API_KEY, are used too. Using a provider may cost money on your account with them.",
        ));
        for (index, row) in self.rows.iter().enumerate() {
            let kind = row.provider.kind.as_str();
            if !SIGN_IN.contains(&kind) && kind != CODEX {
                out.push(self.key_card(index, row, cx));
            }
        }
        out.push(
            theme::panel()
                .p_4()
                .v_flex()
                .gap_2()
                .child(
                    div()
                        .font_bold()
                        .child(t("Add an OpenAI-compatible provider")),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(div().w(px(200.)).child(Input::new(&self.new_name)))
                        .child(div().flex_1().child(Input::new(&self.new_url)))
                        .child(
                            Button::new("add")
                                .label(t("Add"))
                                .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                        ),
                )
                .into_any_element(),
        );
        out
    }

    fn enabled_switch(&self, index: usize, row: &Row, cx: &mut Context<Self>) -> Switch {
        let id = row.provider.id.clone();
        Switch::new(("enabled", index))
            .checked(row.provider.enabled)
            .on_click(cx.listener(move |this, on: &bool, window, cx| {
                let (id, on) = (id.clone(), *on);
                this.run(window, cx, move |api| api.set_provider_enabled(&id, on));
            }))
    }

    /// A provider that is signed in to. ChatGPT's card also holds its images,
    /// which come through Codex CLI and so are a provider of their own.
    fn sign_in_card(&self, index: usize, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let signed_in = row.account.as_ref().map(|a| a.signed_in);
        let chatgpt = row.provider.kind == CHATGPT;
        let codex = chatgpt
            .then(|| {
                self.rows
                    .iter()
                    .enumerate()
                    .find(|(_, row)| row.provider.kind == CODEX)
            })
            .flatten();
        let part = |title: &'static str| div().text_sm().font_bold().child(t(title));
        theme::panel()
            .p_4()
            .v_flex()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .items_center()
                            .child(logo(&row.provider))
                            .child(div().font_bold().child(row.provider.name.clone()))
                            .children(signed_in.map(|on| {
                                div()
                                    .text_xs()
                                    .text_color(rgb(if on { theme::GREEN } else { MUTED }))
                                    .child(t(if on { "● Connected" } else { "Not connected" }))
                            })),
                    )
                    .children(
                        (signed_in == Some(true)).then(|| self.enabled_switch(index, row, cx)),
                    ),
            )
            .children(chatgpt.then(|| part("Text and agent")))
            .child(self.account_row(index, row, cx))
            .children(status_line(row))
            .children(codex.map(|(index, row)| {
                div()
                    .v_flex()
                    .gap_2()
                    .pt_3()
                    .border_t_1()
                    .border_color(rgb(theme::BORDER))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .items_center()
                                    .child(logo(&row.provider))
                                    .child(part("Images, through Codex CLI")),
                            )
                            .child(self.enabled_switch(index, row, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .items_center()
                            .child(div().flex_1().text_sm().text_color(rgb(MUTED)).child(t(
                                "Uses your ChatGPT plan. Sign in to Codex CLI itself; the sign-in above does not cover images.",
                            )))
                            .child(Button::new(("test", index)).label(t("Test")).on_click(
                                cx.listener(move |this, _, window, cx| {
                                    this.save(index, true, window, cx);
                                }),
                            )),
                    )
                    .children(status_line(row))
            }))
            .into_any_element()
    }

    fn key_card(&self, index: usize, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let delete_id = row.provider.id.clone();
        let custom = !BUILT_IN.contains(&row.provider.id.as_str());
        theme::panel()
            .p_4()
            .v_flex()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .items_center()
                            .child(logo(&row.provider))
                            .child(div().font_bold().child(row.provider.name.clone()))
                            .children(row.provider.has_api_key.then(|| {
                                div()
                                    .text_xs()
                                    .text_color(rgb(theme::GREEN))
                                    .child(t("● Key saved"))
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .items_center()
                            .children(custom.then(|| {
                                theme::tool(("remove", index), "trash", "Remove")
                                    .xsmall()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let id = delete_id.clone();
                                        this.run(window, cx, move |api| api.delete_provider(&id));
                                    }))
                            }))
                            .child(self.enabled_switch(index, row, cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&row.key)))
                    .child(div().flex_1().child(Input::new(&row.base_url)))
                    .child(
                        Button::new(("save", index))
                            .primary()
                            .label(t("Save"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.save(index, false, window, cx);
                            })),
                    )
                    .child(
                        Button::new(("test", index))
                            .label(t("Test"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.save(index, true, window, cx);
                            })),
                    ),
            )
            .children((custom && row.provider.enabled).then(|| self.model_row(index, row, cx)))
            .children(status_line(row))
            .into_any_element()
    }

    fn choices(
        &self,
        key: &'static str,
        title: &'static str,
        options: &[&'static str],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = self.settings[key].as_str().unwrap_or("");
        let chips: Vec<_> = options
            .iter()
            .enumerate()
            .map(|(index, &value)| {
                theme::chip((key, index), value, current == value).on_click(cx.listener(
                    move |this, _, window, cx| {
                        let mut patch = json!({});
                        patch[key] = json!(value);
                        this.set(patch, window, cx);
                    },
                ))
            })
            .collect();
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(crate::ui::theme::shared(title))
            .child(div().flex().gap_1().children(chips))
            .into_any_element()
    }

    fn defaults_view(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let chosen = i18n::saved(&self.dirs.root);
        let languages: Vec<_> = i18n::CHOICES
            .iter()
            .enumerate()
            .map(|(index, &(code, name))| {
                theme::chip(("language", index), name, chosen == code).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Err(error) = i18n::save(&this.dirs.root, code) {
                            this.status = error.to_string().into();
                        }
                        cx.refresh_windows();
                        cx.notify();
                    },
                ))
            })
            .collect();
        let look = theme::saved(&self.dirs.root);
        let looks: Vec<_> = theme::CHOICES
            .iter()
            .enumerate()
            .map(|(index, &(code, name))| {
                theme::chip(("theme", index), name, look == code).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Err(error) = theme::save(&this.dirs.root, code) {
                            this.status = error.to_string().into();
                        }
                        theme::apply(code, cx);
                        cx.refresh_windows();
                        cx.notify();
                    },
                ))
            })
            .collect();
        let mut out = vec![
            theme::panel()
                .p_4()
                .v_flex()
                .gap_2()
                .child(div().font_bold().child(t("Appearance")))
                .child(div().flex().flex_wrap().gap_2().children(looks))
                .into_any_element(),
            theme::panel()
                .p_4()
                .v_flex()
                .gap_2()
                .child(div().font_bold().child(t("Language")))
                .child(div().flex().flex_wrap().gap_2().children(languages))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(t("Text boxes update after a restart.")),
                )
                .into_any_element(),
            theme::panel()
                .p_4()
                .v_flex()
                .gap_3()
                .child(local(
                    "While the agent is working, a new message",
                    "follow-up",
                    "steer",
                    &[("steer", "Steers it"), ("queue", "Waits its turn")],
                    cx,
                ))
                .child(local(
                    "The wheel on the canvas",
                    "wheel",
                    "zoom",
                    &[("zoom", "Zooms (mouse)"), ("pan", "Moves (trackpad)")],
                    cx,
                ))
                .into_any_element(),
            theme::panel()
                .p_4()
                .v_flex()
                .gap_3()
                .child(self.choices("defaultAspectRatio", "Aspect ratio", &RATIOS, cx))
                .child(self.choices("defaultResolution", "Video resolution", &RESOLUTIONS, cx))
                .into_any_element(),
        ];
        for (modality, title) in MODALITIES {
            let current = self.settings["defaultModels"][modality]
                .as_str()
                .unwrap_or("");
            let chips: Vec<_> = self
                .models
                .iter()
                .filter(|m| m.modality == modality)
                .take(24)
                .enumerate()
                .map(|(index, model)| {
                    let id = model.id.clone();
                    theme::chip((modality, index), model.label(), current == model.id).on_click(
                        cx.listener(move |this, _, window, cx| {
                            let mut models = this.settings["defaultModels"].clone();
                            models[modality] = json!(id);
                            this.set(json!({ "defaultModels": models }), window, cx);
                        }),
                    )
                })
                .collect();
            let none = chips.is_empty().then(|| {
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(t("Add a provider key to choose a model."))
            });
            out.push(
                theme::panel()
                    .p_4()
                    .v_flex()
                    .gap_2()
                    .child(div().font_bold().child(tf("Default {} model", &[&title])))
                    .children(none)
                    .child(div().flex().flex_wrap().gap_1().children(chips))
                    .into_any_element(),
            );
        }
        out
    }

    fn about_view(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let folder = |id: &'static str, title: &'static str, path: std::path::PathBuf| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div().v_flex().child(crate::ui::theme::shared(title)).child(
                        div()
                            .text_sm()
                            .text_color(rgb(MUTED))
                            .child(path.display().to_string()),
                    ),
                )
                .child(
                    theme::pill(id, "folder-open", "Show")
                        .on_click(move |_, _, cx| cx.reveal_path(&path)),
                )
        };
        let _ = cx;
        vec![
            theme::panel()
                .p_4()
                .v_flex()
                .gap_3()
                .child(div().font_bold().child(concat!("RustyVision ", env!("CARGO_PKG_VERSION"))))
                .child(div().text_sm().text_color(rgb(MUTED)).child(t("A Windows client built with GPUI on the Apache-2.0 licensed OpenTV server. See LICENSE and NOTICE in the source folder. No accounts, telemetry, ads or automatic updates.")))
                .into_any_element(),
            theme::panel()
                .p_4()
                .v_flex()
                .gap_3()
                .child(folder("data", "Settings and logs", self.dirs.root.clone()))
                .child(folder("projects", "Projects", self.dirs.projects.clone()))
                .into_any_element(),
        ]
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sections = [
            (Section::Providers, "Model providers", "key-round"),
            (Section::Defaults, "Defaults", "sliders-horizontal"),
            (Section::About, "About", "info"),
        ];
        let nav: Vec<_> = sections
            .into_iter()
            .map(|(section, label, icon)| {
                let on = self.section == section;
                div()
                    .id(label)
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .text_sm()
                    .bg(if on { rgb(ACTIVE) } else { rgba(0) })
                    .text_color(rgb(if on { TEXT } else { MUTED }))
                    .child(theme::icon(icon))
                    .child(crate::ui::theme::shared(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.section = section;
                        cx.notify();
                    }))
            })
            .collect();
        let title = sections
            .iter()
            .find(|s| s.0 == self.section)
            .map_or("Settings", |s| s.1);
        let body = match self.section {
            Section::Providers => self.providers_view(cx),
            Section::Defaults => self.defaults_view(cx),
            Section::About => self.about_view(cx),
        };
        div()
            .size_full()
            .flex()
            .child(
                div()
                    .w(px(200.))
                    .flex_none()
                    .v_flex()
                    .gap_1()
                    .p_3()
                    .children(nav),
            )
            .child(
                div()
                    .id(("settings", self.section as usize))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .flex()
                    .justify_center()
                    .items_start()
                    .child(
                        div()
                            .w(px(760.))
                            .v_flex()
                            .gap_3()
                            .py_7()
                            .child(
                                div()
                                    .text_xl()
                                    .font_bold()
                                    .child(crate::ui::theme::shared(title)),
                            )
                            .child(div().text_sm().child(self.status.clone()))
                            .children(body),
                    ),
            )
    }
}
